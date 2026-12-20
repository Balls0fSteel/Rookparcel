//! The transfer cap (D108) in every client: what the engine last reported
//! ([`rookparcel_core::CapStatus`] and the daily history), the amount's unit on the page, the
//! status bar's text, the page's usage lines, the notices, and the chart's model, which each
//! toolkit only draws. The engine counts and stops; nothing here decides.

use std::sync::Mutex;

use rookparcel_core::{Alert, CapEvent, CapProblem, CapScope, CapStatus, DayUsage, SessionStats, Settings};

use crate::lang::S;
use crate::{fmt, tr};

/// The page's switch, period and scope (Preferences keys, named like the settings).
pub const CAP_ENABLE: &str = "transfer_cap_enabled";
pub const CAP_PERIOD: &str = "transfer_cap_period";
pub const CAP_SCOPE: &str = "transfer_cap_scope";
/// The amount's unit beside it: MB (`0`) or GB (`1`).
pub const CAP_UNIT: &str = "transfer_cap.unit";

#[derive(Default)]
struct Known {
    status: CapStatus,
    history: Vec<DayUsage>,
}

static KNOWN: Mutex<Option<Known>> = Mutex::new(None);

fn known<R>(f: impl FnOnce(&mut Known) -> R) -> R {
    let mut k = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    f(k.get_or_insert_with(Known::default))
}

/// Keeps what the engine reports: called with every alert ([`crate::network::on_alert`]).
pub fn on_alert(a: &Alert) {
    match a {
        Alert::SessionStats(s) => known(|k| k.status = s.transfer_cap),
        Alert::UsageHistory(d) => known(|k| k.history = d.clone()),
        _ => {}
    }
}

/// The cap as last reported.
pub fn status() -> CapStatus {
    known(|k| k.status)
}

/// The daily history as last reported (ask with `post_usage_history`), oldest first.
pub fn history() -> Vec<DayUsage> {
    known(|k| k.history.clone())
}

// --- the amount and its unit ------------------------------------------------------------------

/// The page's amount and unit for a cap of `mib`: GB when it is a whole number of them.
pub fn amount_of(mib: i32) -> (i64, bool) {
    let mib = i64::from(mib.max(0));
    if mib > 0 && mib % 1024 == 0 { (mib / 1024, true) } else { (mib, false) }
}

/// The cap for `amount` of MB or GB, held to what the setting stores.
pub fn mib_for(amount: i64, gb: bool) -> i32 {
    amount.saturating_mul(if gb { 1024 } else { 1 }).clamp(0, i64::from(i32::MAX)) as i32
}

thread_local! {
    /// The amount last typed on the page and the cap it gave: the unit applied after it reads
    /// that number, as 2048 MB would otherwise read back as 2 (GB) from the stored cap.
    static TYPED: std::cell::Cell<Option<(i64, i32)>> = const { std::cell::Cell::new(None) };
}

/// The cap for an `amount` typed while the cap was `mib` (its unit unchanged so far).
pub fn mib_for_typed(mib: i32, amount: i64) -> i32 {
    let new = mib_for(amount, amount_of(mib).1);
    TYPED.with(|t| t.set(Some((amount, new))));
    new
}

/// The cap after the unit was set to `gb`: the number shown stays, its unit changes (as the
/// page shows them, so an amount typed with the unit is read the same either way round).
pub fn mib_for_unit(mib: i32, gb: bool) -> i32 {
    let amount = match TYPED.with(|t| t.take()) {
        Some((typed, gave)) if gave == mib => typed,
        _ => amount_of(mib).0,
    };
    mib_for(amount, gb)
}

/// The unit drop-down's `(value, text)` choices.
pub fn unit_choices() -> Vec<(String, String)> {
    vec![("0".into(), tr!(UnitMb).to_owned()), ("1".into(), tr!(UnitGb).to_owned())]
}

/// Limit type's choices: the setting's value and its text.
pub fn type_choices() -> Vec<(String, String)> {
    vec![
        ("0".into(), tr!(CapTypeUp).to_owned()),
        ("1".into(), tr!(CapTypeDown).to_owned()),
        ("2".into(), tr!(CapTypeBoth).to_owned()),
    ]
}

/// Time period's choices.
pub fn period_choices() -> Vec<(String, String)> {
    vec![("0".into(), tr!(CapPeriodRolling).to_owned()), ("1".into(), tr!(CapPeriodMonthly).to_owned())]
}

/// Count traffic's value for the settings: `0`, `1`, or the adapter's rule (`adapter:<id>`).
pub fn scope_of(s: &Settings) -> String {
    match s.transfer_cap_scope {
        1 => "1".into(),
        2 if !s.transfer_cap_adapter.is_empty() => s.transfer_cap_adapter.clone(),
        2 => "2".into(),
        _ => "0".into(),
    }
}

/// The settings after Count traffic was set to `v` ([`scope_of`]'s values).
pub fn set_scope(s: &mut Settings, v: &str) {
    match v {
        "0" => s.transfer_cap_scope = 0,
        "1" => s.transfer_cap_scope = 1,
        "2" => s.transfer_cap_scope = 2,
        rule => {
            s.transfer_cap_scope = 2;
            s.transfer_cap_adapter = rule.to_owned();
        }
    }
}

/// Count traffic's choices: always, on metered connections, then each adapter (loopback left
/// out). An adapter the setting names that is not there now is listed too, as not connected.
pub fn scope_choices(s: &Settings) -> Vec<(String, String)> {
    let mut out = vec![
        ("0".to_owned(), tr!(CapScopeAlways).to_owned()),
        ("1".to_owned(), tr!(CapScopeMetered).to_owned()),
    ];
    for a in crate::network::adapters() {
        if a.addresses.iter().all(|ip| ip.is_loopback()) && !a.addresses.is_empty() {
            continue;
        }
        out.push((format!("adapter:{}", a.id), tr!(CapScopeAdapter, name = a.name)));
    }
    let current = scope_of(s);
    if !out.iter().any(|(v, _)| *v == current) {
        let name = current.strip_prefix("adapter:").unwrap_or(&current).to_owned();
        let name = tr!(NetAdapterMissing, name);
        out.push((current, tr!(CapScopeAdapter, name)));
    }
    out
}

/// Why the cap's settings cannot be stored: the field to fix and why.
pub fn check(s: &Settings) -> Result<(), (&'static str, String)> {
    if s.transfer_cap_enabled && s.transfer_cap_mib <= 0 {
        return Err(("transfer_cap_mib", tr!(CapBadAmount).to_owned()));
    }
    if s.transfer_cap_enabled && s.transfer_cap_scope == 2 && s.transfer_cap_adapter.trim().is_empty() {
        return Err((CAP_SCOPE, tr!(CapBadAdapter).to_owned()));
    }
    Ok(())
}

// --- texts ------------------------------------------------------------------------------------

/// `used` as a share of `limit`, like `4.0 %`; past 100 % once over the cap.
fn share(used: u64, limit: u64) -> String {
    let tenths = if limit == 0 { 0 } else { u128::from(used) * 1000 / u128::from(limit) };
    format!("{}.{} %", tenths / 10, tenths % 10)
}

/// `1.20 GB of 30.0 GB used (4.0 %)`.
pub fn used_text(c: &CapStatus) -> String {
    tr!(CapUsedOf, used = fmt::size(c.used), cap = fmt::size(c.limit), percent = share(c.used, c.limit))
}

/// The status bar's notice: "Stopped by transfer cap", or "Over the transfer cap" after Resume
/// Anyway; `None` otherwise. It comes before the network's own notice
/// ([`crate::network::status_text`]).
pub fn status_text(s: &SessionStats) -> Option<String> {
    let c = &s.transfer_cap;
    if c.stopped {
        Some(tr!(CapStopped).to_owned())
    } else if c.overridden && c.enabled && c.used >= c.limit {
        Some(tr!(CapOverridden).to_owned())
    } else {
        None
    }
}

/// A line for the status bar's tooltip while the cap is on: "Stopped by transfer cap: click..."
/// or the usage.
pub fn tooltip(s: &SessionStats) -> Option<String> {
    let c = &s.transfer_cap;
    if c.stopped {
        Some(format!("{} ({})", used_text(c), tr!(CapStoppedTip)))
    } else {
        c.enabled.then(|| used_text(c))
    }
}

/// The notice and Logger line for a [`Alert::TransferCap`].
pub fn alert_text(event: CapEvent, used: u64, limit: u64) -> String {
    let (u, c) = (fmt::size(used), fmt::size(limit));
    match event {
        CapEvent::Warning => tr!(CapWarning, percent = share(used, limit), used = u, cap = c),
        CapEvent::Reached => tr!(CapReached, used = u, cap = c),
        CapEvent::Cleared => tr!(CapCleared).to_owned(),
    }
}

/// The page's lines under "Usage history for selected period": the usage, the period's
/// uploads and downloads (from `history`, the days counted toward the cap), its dates, and
/// any notice about the scope or the history file. `s` is the engine's settings (whose
/// period says whether a next start is worth naming).
pub fn usage_lines(c: &CapStatus, history: &[DayUsage], s: &Settings) -> Vec<String> {
    let mut out = Vec::new();
    if !c.enabled {
        out.push(tr!(CapOff).to_owned());
    } else {
        out.push(used_text(c));
        let (up, down) =
            history.iter().filter(|d| d.day >= c.window_start).fold((0u64, 0u64), |(u, d), x| {
                (u.saturating_add(x.scoped_uploaded), d.saturating_add(x.scoped_downloaded))
            });
        out.push(format!(
            "{}    {}",
            tr!(CapUploaded, size = fmt::size(up)),
            tr!(CapDownloaded, size = fmt::size(down))
        ));
        let mut dates = tr!(CapSince, date = fmt::date(c.window_start));
        // a rolling period moves on every day: only a monthly one has a next start worth saying
        if s.transfer_cap_period == 1 {
            dates = format!("{dates}; {}", tr!(CapNextStart, date = fmt::date(c.next_window)));
        }
        out.push(dates);
    }
    match c.scope {
        CapScope::Unknown => out.push(tr!(CapScopeUnknown).to_owned()),
        CapScope::DoesNotApply => out.push(tr!(CapScopeOff).to_owned()),
        CapScope::Always | CapScope::Applies => {}
    }
    match c.problem {
        CapProblem::Damaged => out.push(tr!(CapProblemDamaged).to_owned()),
        CapProblem::CannotSave => out.push(tr!(CapProblemSave).to_owned()),
        CapProblem::None => {}
    }
    out
}

/// Help > Statistics' Today and Transfer Cap groups ([`crate::statistics::rows`]).
pub fn statistics(s: &SessionStats) -> [(String, String); 4] {
    let c = &s.transfer_cap;
    [
        (tr!(GenUploaded).to_owned(), fmt::size(c.today_uploaded)),
        (tr!(GenDownloaded).to_owned(), fmt::size(c.today_downloaded)),
        (tr!(StatsCapUsed).to_owned(), if c.enabled { used_text(c) } else { tr!(CapOff).to_owned() }),
        (tr!(StatsCapSince).to_owned(), if c.enabled { fmt::date(c.window_start) } else { String::new() }),
    ]
}

// --- the chart --------------------------------------------------------------------------------

/// One day's bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChartDay {
    pub day: i64,
    /// The bytes counted toward the cap that day.
    pub up: u64,
    pub down: u64,
    /// The day is in the cap's current period.
    pub in_period: bool,
    /// The period's total up to and including this day (the cap's kind); 0 outside it.
    pub running: u64,
}

/// What the chart shows: the last `days` days, the cap, and the tallest value to scale to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chart {
    pub days: Vec<ChartDay>,
    /// The cap in bytes; 0 when it is off (no cap line).
    pub limit: u64,
    /// The tallest bar or running total, or the cap if higher: the chart's top.
    pub top: u64,
}

impl Chart {
    /// Text equivalent of the totals for the displayed days, including days before the cap period.
    pub fn summary(&self) -> String {
        let (up, down) = self
            .days
            .iter()
            .fold((0u64, 0u64), |(u, d), day| (u.saturating_add(day.up), d.saturating_add(day.down)));
        format!("{}, {}", tr!(CapUploaded, size = fmt::size(up)), tr!(CapDownloaded, size = fmt::size(down)))
    }
}

/// The chart of the `days` days up to `today` (a local day number; days without traffic are
/// empty bars), with the cap's period marked and its running total for the cap line. `kind`
/// is the setting `transfer_cap_type` (which bytes the running total counts).
pub fn chart(history: &[DayUsage], c: &CapStatus, kind: i32, today: i64, days: usize) -> Chart {
    let first = today - days.max(1) as i64 + 1;
    let mut out = Vec::with_capacity(days);
    let mut running = 0u64;
    let mut top = 0u64;
    for day in first..=today {
        let (up, down) = history
            .iter()
            .find(|d| d.day == day)
            .map_or((0, 0), |d| (d.scoped_uploaded, d.scoped_downloaded));
        let in_period = c.enabled && day >= c.window_start;
        if in_period {
            let counted = match kind {
                0 => up,
                1 => down,
                _ => up.saturating_add(down),
            };
            running = running.saturating_add(counted);
        }
        top = top.max(up.saturating_add(down)).max(if in_period { running } else { 0 });
        out.push(ChartDay { day, up, down, in_period, running: if in_period { running } else { 0 } });
    }
    let limit = if c.enabled { c.limit } else { 0 };
    Chart { days: out, limit, top: top.max(limit).max(1) }
}

// --- the Speed tab's graph --------------------------------------------------------------------

/// What the Speed tab's graph shows (µTorrent 2.2.1's drop-down, the entries Rookparcel has).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SpeedGraph {
    /// The rates of the last ten minutes, as before.
    #[default]
    Rates,
    /// The cap's period against the cap: [`speed_chart`].
    Cap,
    /// Every byte, a bar a day for [`HISTORY_DAYS`] days: [`speed_chart`].
    History,
}

impl SpeedGraph {
    /// In the drop-down's order.
    pub const ALL: [SpeedGraph; 3] = [SpeedGraph::Rates, SpeedGraph::Cap, SpeedGraph::History];

    /// The drop-down's text (translated, with any `&` mnemonic left in for the toolkit).
    pub fn label(self) -> &'static str {
        crate::lang::text(match self {
            SpeedGraph::Rates => S::CapTypeBoth,
            SpeedGraph::Cap => S::PageTransferCap,
            SpeedGraph::History => S::SpeedGraphHistory,
        })
    }
}

/// The days Transfer History shows.
pub const HISTORY_DAYS: usize = 60;

/// The Speed tab's chart for `g` (`None` for the rates, and for Transfer Cap while the cap is
/// off: the tab shows [`status_text`]'s CapOff then). Transfer Cap draws the period so far (at
/// least a week, at most 62 days) as the page's chart does; Transfer History draws every byte
/// counted, in or out of the cap's scope, with no period and no cap line.
pub fn speed_chart(
    g: SpeedGraph,
    history: &[DayUsage],
    c: &CapStatus,
    kind: i32,
    today: i64,
) -> Option<Chart> {
    match g {
        SpeedGraph::Rates => None,
        SpeedGraph::Cap if !c.enabled => None,
        SpeedGraph::Cap => {
            let days = (today - c.window_start + 1).clamp(7, 62) as usize;
            Some(chart(history, c, kind, today, days))
        }
        SpeedGraph::History => {
            let first = today - HISTORY_DAYS as i64 + 1;
            let days: Vec<ChartDay> = (first..=today)
                .map(|day| {
                    let (up, down) =
                        history.iter().find(|d| d.day == day).map_or((0, 0), |d| (d.uploaded, d.downloaded));
                    ChartDay { day, up, down, in_period: false, running: 0 }
                })
                .collect();
            let top = days.iter().map(|d| d.up.saturating_add(d.down)).max().unwrap_or(0).max(1);
            Some(Chart { days, limit: 0, top })
        }
    }
}

/// Today's local day number in the clients' time zone ([`fmt::utc_offset`]).
pub fn today() -> i64 {
    rookparcel_core::local_day(rookparcel_core::util::time::unix_now(), fmt::utc_offset())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_speed_tabs_graphs() {
        let day = |d: i64, all: u64, scoped: u64| DayUsage {
            day: d,
            uploaded: all,
            downloaded: all,
            scoped_uploaded: scoped,
            scoped_downloaded: scoped,
        };
        let history = [day(80, 5, 1), day(95, 7, 7), day(100, 3, 0)];
        let off = CapStatus::default();
        assert_eq!(speed_chart(SpeedGraph::Rates, &history, &off, 2, 100), None);
        assert_eq!(speed_chart(SpeedGraph::Cap, &history, &off, 2, 100), None);
        // every byte, in scope or not, over 60 days; no period, no cap
        let h = speed_chart(SpeedGraph::History, &history, &off, 2, 100).unwrap();
        assert_eq!(h.days.len(), HISTORY_DAYS);
        assert_eq!((h.days[0].day, h.days[59].day), (41, 100));
        assert_eq!((h.days[39].up, h.days[39].down), (5, 5));
        assert_eq!((h.limit, h.top), (0, 14));
        assert!(h.summary().contains(&tr!(CapUploaded, size = fmt::size(15))));
        assert!(h.summary().contains(&tr!(CapDownloaded, size = fmt::size(15))));
        assert!(h.days.iter().all(|d| !d.in_period && d.running == 0));
        // the cap: its period so far (at least a week), scoped bytes against the limit
        let on = CapStatus { enabled: true, limit: 100, window_start: 95, ..CapStatus::default() };
        let c = speed_chart(SpeedGraph::Cap, &history, &on, 2, 100).unwrap();
        assert_eq!(c.days.len(), 7);
        assert_eq!(c.days.last().map(|d| d.running), Some(14));
        assert_eq!(c.limit, 100);
        let long = CapStatus { window_start: 0, ..on };
        assert_eq!(speed_chart(SpeedGraph::Cap, &history, &long, 2, 100).unwrap().days.len(), 62);
        assert_eq!(SpeedGraph::ALL[0], SpeedGraph::default());
    }

    #[test]
    fn the_unit_is_gb_for_whole_gigabytes() {
        assert_eq!(amount_of(30 * 1024), (30, true));
        assert_eq!(amount_of(1500), (1500, false));
        assert_eq!(amount_of(0), (0, false));
        assert_eq!(amount_of(-3), (0, false));
        assert_eq!(mib_for(30, true), 30 * 1024);
        assert_eq!(mib_for(500, false), 500);
        assert_eq!(mib_for(i64::MAX, true), i32::MAX);
        assert_eq!(mib_for(-1, false), 0);
    }

    /// The page applies the amount, then the unit: either order of the user's edits gives the
    /// number shown with the unit shown.
    #[test]
    fn amount_then_unit_reads_as_shown() {
        // 30 GB, typed 500 and switched to MB: 500 MB
        let mib = mib_for(500, amount_of(30 * 1024).1);
        assert_eq!(mib_for_unit(mib, false), 500);
        // 1500 MB, typed 2 and switched to GB: 2 GB
        let mib = mib_for(2, amount_of(1500).1);
        assert_eq!(mib_for_unit(mib, true), 2048);
        // a whole number of GB typed in MB stays MB: 500 MB, typed 2048 with MB
        let mib = mib_for_typed(500, 2048);
        assert_eq!(mib_for_unit(mib, false), 2048);
        // and typed in GB: 2048 GB
        let mib = mib_for_typed(500, 2048);
        assert_eq!(mib_for_unit(mib, true), 2048 * 1024);
        // only the unit: 30 GB becomes 30 MB
        assert_eq!(mib_for_unit(30 * 1024, false), 30);
        assert_eq!(mib_for_unit(30, true), 30 * 1024);
    }

    #[test]
    fn the_scope_choice_carries_the_adapter() {
        let mut s = Settings::default();
        assert_eq!(scope_of(&s), "0");
        set_scope(&mut s, "adapter:wwan0");
        assert_eq!((s.transfer_cap_scope, s.transfer_cap_adapter.as_str()), (2, "adapter:wwan0"));
        assert_eq!(scope_of(&s), "adapter:wwan0");
        // a missing adapter is still offered, so the setting shows as it is
        assert!(scope_choices(&s).iter().any(|(v, _)| v == "adapter:wwan0"));
        set_scope(&mut s, "1");
        assert_eq!((s.transfer_cap_scope, scope_of(&s).as_str()), (1, "1"));
        // the adapter is kept for a later switch back
        assert_eq!(s.transfer_cap_adapter, "adapter:wwan0");
    }

    #[test]
    fn check_refuses_a_zero_cap_and_a_missing_adapter() {
        let s = Settings { transfer_cap_enabled: true, ..Settings::default() };
        assert!(check(&s).is_ok());
        assert_eq!(check(&Settings { transfer_cap_mib: 0, ..s.clone() }).unwrap_err().0, "transfer_cap_mib");
        assert_eq!(check(&Settings { transfer_cap_scope: 2, ..s.clone() }).unwrap_err().0, CAP_SCOPE);
        // switched off, nothing is asked
        assert!(check(&Settings { transfer_cap_enabled: false, transfer_cap_mib: 0, ..s }).is_ok());
    }

    fn cap(used: u64, stopped: bool) -> CapStatus {
        CapStatus {
            enabled: true,
            used,
            limit: 1000 << 20,
            window_start: 100,
            next_window: 131,
            stopped,
            ..CapStatus::default()
        }
    }

    #[test]
    fn the_status_bar_names_the_stop() {
        let mut s = SessionStats::default();
        assert_eq!(status_text(&s), None);
        assert_eq!(tooltip(&s), None);
        s.transfer_cap = cap(1000 << 20, true);
        assert_eq!(status_text(&s).as_deref(), Some("Stopped by transfer cap"));
        assert!(tooltip(&s).unwrap().contains("Click"));
        s.transfer_cap = CapStatus { overridden: true, ..cap(1200 << 20, false) };
        assert_eq!(status_text(&s).as_deref(), Some("Over the transfer cap"));
        s.transfer_cap = cap(10 << 20, false);
        assert_eq!(status_text(&s), None);
        // 1000 MB shows as 0.98 GB, as every size does past 999.5 of a unit
        assert_eq!(tooltip(&s).as_deref(), Some("10.0 MB of 0.98 GB used (1.0 %)"));
    }

    #[test]
    fn the_page_lines_sum_the_period() {
        let history = [
            DayUsage { day: 99, scoped_uploaded: 1 << 30, scoped_downloaded: 1 << 30, ..DayUsage::default() },
            DayUsage {
                day: 100,
                scoped_uploaded: 1 << 20,
                scoped_downloaded: 2 << 20,
                ..DayUsage::default()
            },
            DayUsage {
                day: 105,
                scoped_uploaded: 1 << 20,
                scoped_downloaded: 2 << 20,
                ..DayUsage::default()
            },
        ];
        let monthly = Settings { transfer_cap_period: 1, ..Settings::default() };
        let lines = usage_lines(&cap(6 << 20, false), &history, &monthly);
        assert_eq!(lines[1], "Uploaded: 2.00 MB    Downloaded: 4.00 MB");
        assert!(lines[2].starts_with("Since 1970-04-11; Starts again on 1970-05-12"), "{lines:?}");
        // rolling: no next start
        let rolling = CapStatus { next_window: 106, window_start: 76, ..cap(0, false) };
        assert!(!usage_lines(&rolling, &history, &Settings::default())[2].contains("again"));
        let c =
            CapStatus { scope: CapScope::Unknown, problem: CapProblem::CannotSave, ..CapStatus::default() };
        let off = usage_lines(&c, &[], &monthly);
        assert_eq!(off.len(), 3);
        assert_eq!(off[0], "The transfer cap is off.");
    }

    #[test]
    fn the_chart_runs_up_through_the_period() {
        let history = [
            DayUsage { day: 98, scoped_uploaded: 5, scoped_downloaded: 5, ..DayUsage::default() },
            DayUsage { day: 100, scoped_uploaded: 1, scoped_downloaded: 2, ..DayUsage::default() },
            DayUsage { day: 102, scoped_uploaded: 3, scoped_downloaded: 4, ..DayUsage::default() },
        ];
        let c = CapStatus { limit: 8, ..cap(0, false) };
        let ch = chart(&history, &c, 2, 102, 5);
        assert_eq!(ch.days.iter().map(|d| d.day).collect::<Vec<_>>(), [98, 99, 100, 101, 102]);
        assert_eq!(ch.days.iter().map(|d| d.running).collect::<Vec<_>>(), [0, 0, 3, 3, 10]);
        assert_eq!(ch.days.iter().map(|d| d.in_period).collect::<Vec<_>>(), [false, false, true, true, true]);
        assert_eq!((ch.limit, ch.top), (8, 10));
        // downloads only
        assert_eq!(chart(&history, &c, 1, 102, 5).days[4].running, 6);
        // off: no period, no cap line
        let off = chart(&history, &CapStatus::default(), 2, 102, 5);
        assert!(off.days.iter().all(|d| !d.in_period && d.running == 0));
        assert_eq!((off.limit, off.top), (0, 10));
    }

    #[test]
    fn the_notices_read_well() {
        assert_eq!(alert_text(CapEvent::Warning, 900, 1000), "Transfer cap: 90.0 % used (900 B of 1000 B).");
        assert!(
            alert_text(CapEvent::Reached, 1 << 30, 1 << 30)
                .starts_with("Transfer cap reached (1.00 GB of 1.00 GB)")
        );
        assert_eq!(alert_text(CapEvent::Cleared, 0, 0), "Transfer cap: transfers run again.");
    }
}
