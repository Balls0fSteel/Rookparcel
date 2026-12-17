// Rookparcel's own (µTorrent 2.2.1's Transfer Cap; libtorrent has no counterpart).

//! The transfer cap (D108): the engine stops every transfer once the bytes in the cap's window
//! reach the cap, and lets them run again when the window drops below it, the cap changes, its
//! scope stops applying or the user resumes anyway. It is checked on every tick, whether or
//! not a frontend is attached, so the cap is passed by at most a tick's transfer.
//!
//! While stopped, torrents are halted as the scheduler's Turn off halts them
//! (`session_halted`), incoming connections are refused, and the DHT is stopped: it would keep
//! answering other nodes otherwise. The scheduler switching the DHT on again does not start it
//! while the cap holds.

use super::Engine;
use super::usage::{self, CapKind, CapPeriod, Usage};
use crate::alert::Alert;
use crate::net::enum_net::IpInterface;
use crate::settings::Settings;
use crate::status::{CapEvent, CapProblem, CapScope, CapStatus};
use crate::util::time::{local_utc_offset, unix_now};

/// The cap's state beside its ledger.
#[derive(Debug, Default)]
pub(super) struct CapState {
    /// Transfers are stopped by the cap.
    pub stopped: bool,
    /// The host's connection is metered (`None`: it cannot tell).
    pub metered: Option<bool>,
    /// The adapter `transfer_cap_adapter` names is connected.
    pub adapter_present: bool,
    /// The ledger could not be read or saved.
    pub problem: CapProblem,
}

/// The cap the settings ask for; `None` when it is off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CapRule {
    pub kind: CapKind,
    /// Bytes.
    pub limit: u64,
    pub period: CapPeriod,
    pub warn: bool,
}

impl CapRule {
    pub fn of(s: &Settings) -> Option<CapRule> {
        if !s.transfer_cap_enabled || s.transfer_cap_mib <= 0 {
            return None;
        }
        let kind = match s.transfer_cap_type {
            0 => CapKind::Upload,
            1 => CapKind::Download,
            _ => CapKind::Both,
        };
        let period = if s.transfer_cap_period == 1 {
            CapPeriod::Monthly { day: s.transfer_cap_reset_day.clamp(1, 31) as u8 }
        } else {
            CapPeriod::Rolling { days: s.transfer_cap_days.clamp(1, 31) as u8 }
        };
        Some(CapRule { kind, limit: (s.transfer_cap_mib as u64) << 20, period, warn: s.transfer_cap_warn })
    }
}

/// Whether any of the cap's settings differ.
pub(crate) fn cap_settings_changed(a: &Settings, b: &Settings) -> bool {
    a.transfer_cap_enabled != b.transfer_cap_enabled
        || a.transfer_cap_type != b.transfer_cap_type
        || a.transfer_cap_mib != b.transfer_cap_mib
        || a.transfer_cap_period != b.transfer_cap_period
        || a.transfer_cap_days != b.transfer_cap_days
        || a.transfer_cap_reset_day != b.transfer_cap_reset_day
        || a.transfer_cap_scope != b.transfer_cap_scope
        || a.transfer_cap_adapter != b.transfer_cap_adapter
        || a.transfer_cap_warn != b.transfer_cap_warn
}

/// What the cap decides for a window that holds `used` bytes.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Verdict {
    pub stop: bool,
    pub warn: bool,
    /// The override ends: the window is below the cap.
    pub clear_override: bool,
    /// The warning re-arms: the window is below 80 %.
    pub rearm_warning: bool,
    /// The warning counts as given (the cap was reached without one).
    pub mark_warned: bool,
}

/// The cap's decision: pure, for the tests.
pub(crate) fn judge(rule: CapRule, used: u64, applies: bool, warned: bool, overridden: bool) -> Verdict {
    let over = used >= rule.limit;
    let below_80 = u128::from(used) * 10 < u128::from(rule.limit) * 8;
    let at_90 = u128::from(used) * 10 >= u128::from(rule.limit) * 9;
    let warned_now = warned && !below_80;
    Verdict {
        stop: applies && over && !overridden,
        warn: rule.warn && !over && at_90 && !warned_now,
        clear_override: overridden && !over,
        rearm_warning: warned && below_80,
        mark_warned: over && !warned_now,
    }
}

/// What [`step`] decided.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Step {
    pub stop: bool,
    /// Warn now (90 %).
    pub warn: bool,
    /// The window's bytes and the cap; 0 and 0 when the cap is off.
    pub used: u64,
    pub limit: u64,
}

/// The cap applied to `usage` on local day `today`: the override and the warning are updated
/// in the ledger. The engine's and the mock's.
pub(crate) fn step(usage: &mut Usage, settings: &Settings, applies: bool, today: i64) -> Step {
    let Some(rule) = CapRule::of(settings) else {
        if usage.overridden.take().is_some() {
            usage.mark_dirty();
        }
        return Step::default();
    };
    let (up, down) = usage.scoped_between(rule.period.window_start(today), today);
    let used = rule.kind.of(up, down);
    let v = judge(rule, used, applies, usage.warned.is_some(), usage.overridden.is_some());
    if v.clear_override {
        usage.overridden = None;
        usage.mark_dirty();
    }
    if v.rearm_warning {
        usage.warned = None;
        usage.mark_dirty();
    }
    if v.warn || v.mark_warned {
        usage.warned = Some(today);
        usage.mark_dirty();
    }
    Step { stop: v.stop, warn: v.warn, used, limit: rule.limit }
}

/// [`crate::SessionStats::transfer_cap`] of `usage` on local day `today`.
pub(crate) fn status(
    usage: &Usage,
    settings: &Settings,
    today: i64,
    stopped: bool,
    scope: CapScope,
) -> CapStatus {
    let (today_uploaded, today_downloaded) = usage.between(today, today);
    let mut st = CapStatus {
        stopped,
        overridden: usage.overridden.is_some(),
        scope,
        today_uploaded,
        today_downloaded,
        ..CapStatus::default()
    };
    if let Some(rule) = CapRule::of(settings) {
        let start = rule.period.window_start(today);
        let (up, down) = usage.scoped_between(start, today);
        st.enabled = true;
        st.used = rule.kind.of(up, down);
        st.limit = rule.limit;
        st.window_start = start;
        st.next_window = rule.period.next_start(today);
    }
    st
}

/// Today's local day number.
pub(crate) fn local_today() -> i64 {
    let now = unix_now();
    usage::local_day(now, local_utc_offset(now))
}

impl Engine {
    /// Whether bytes count toward the cap now.
    fn cap_scope(&self) -> CapScope {
        match self.settings.transfer_cap_scope {
            1 => match self.cap.metered {
                Some(true) => CapScope::Applies,
                Some(false) => CapScope::DoesNotApply,
                None => CapScope::Unknown,
            },
            2 if self.cap.adapter_present => CapScope::Applies,
            2 => CapScope::DoesNotApply,
            _ => CapScope::Always,
        }
    }

    fn cap_applies(&self) -> bool {
        self.cap_scope() != CapScope::DoesNotApply
    }

    /// Moves the meter's bytes into the ledger on today's local date (D108); in scope or not.
    pub(super) fn count_usage(&mut self) {
        let (up, down) = self.meter.take();
        if up == 0 && down == 0 {
            return;
        }
        let applies = self.cap_applies();
        self.usage.add(local_today(), up, down, applies);
    }

    /// Looks again at the cap: stops or lets go, warns. On every tick and on every change
    /// that can move it.
    pub(super) fn update_transfer_cap(&mut self) {
        let applies = self.cap_applies();
        let s = step(&mut self.usage, &self.settings, applies, local_today());
        if s.warn {
            self.alert(Alert::TransferCap { event: CapEvent::Warning, used: s.used, limit: s.limit });
        }
        self.set_cap_stop(s.stop, s.used, s.limit);
    }

    fn set_cap_stop(&mut self, stop: bool, used: u64, limit: u64) {
        if self.cap.stopped == stop {
            return;
        }
        self.cap.stopped = stop;
        let event = if stop { CapEvent::Reached } else { CapEvent::Cleared };
        self.alert(Alert::TransferCap { event, used, limit });
        if stop {
            // a restart must find it stopped
            self.save_usage();
            self.stop_dht();
        } else {
            self.start_dht();
        }
        for id in self.torrent_ids() {
            if let Some(t) = self.torrent(id) {
                t.status_dirty = true;
            }
            self.update_running(id);
        }
    }

    /// Writes the ledger if it changed; a failure shows in [`CapStatus::problem`].
    pub(super) fn save_usage(&mut self) {
        match self.usage.save() {
            Ok(()) => {
                if self.cap.problem == CapProblem::CannotSave {
                    self.cap.problem = CapProblem::None;
                }
            }
            Err(e) => {
                if self.cap.problem != CapProblem::CannotSave {
                    let message = format!("transfer cap: cannot save {}: {e}", usage::FILE);
                    self.out.push(Alert::Log { id: None, message });
                    self.cap.problem = CapProblem::CannotSave;
                }
            }
        }
    }

    /// The adapter of `transfer_cap_adapter` among `ifs`.
    pub(super) fn update_cap_adapter(&mut self, ifs: &[IpInterface]) {
        use crate::net::bind;
        use crate::settings::NetworkRule;
        self.cap.adapter_present = self.settings.transfer_cap_scope == 2
            && NetworkRule::parse(&self.settings.transfer_cap_adapter)
                .ok()
                .and_then(|r| bind::match_rule(&r, ifs))
                .is_some_and(|b| !b.is_empty());
    }

    /// The cap's settings changed: the override ends (D108: the scheduler re-sends the
    /// settings every hour, so only a change of the cap's own clears it).
    pub(super) fn transfer_cap_settings_changed(&mut self) {
        self.count_usage();
        if self.usage.overridden.take().is_some() {
            self.usage.mark_dirty();
        }
        if let Ok(ifs) = self.net_interfaces() {
            self.update_cap_adapter(&ifs);
        }
        self.update_transfer_cap();
        self.save_usage();
    }

    pub(super) fn set_metered(&mut self, metered: Option<bool>) {
        if self.cap.metered == metered {
            return;
        }
        // the bytes so far belong to the old state
        self.count_usage();
        self.cap.metered = metered;
        let message = match metered {
            Some(true) => "the connection is metered",
            Some(false) => "the connection is not metered",
            None => "cannot tell whether the connection is metered",
        };
        self.out.push(Alert::Log { id: None, message: message.into() });
        self.update_transfer_cap();
    }

    /// "Resume anyway": transfers run past the cap until the window drops below it or the
    /// cap's settings change.
    pub(super) fn ignore_transfer_cap(&mut self) {
        if !self.cap.stopped {
            return;
        }
        self.usage.overridden = Some(local_today());
        self.usage.mark_dirty();
        self.save_usage();
        self.update_transfer_cap();
    }

    /// Reset History.
    pub(super) fn reset_usage(&mut self) {
        let _ = self.meter.take();
        self.usage.reset();
        self.out.push(Alert::Log { id: None, message: "transfer cap: the history was reset".into() });
        self.save_usage();
        self.update_transfer_cap();
    }

    pub(super) fn post_usage_history(&mut self) {
        self.count_usage();
        let from = local_today() - usage::KEEP_DAYS + 1;
        self.alert(Alert::UsageHistory(self.usage.history(from)));
    }

    /// [`crate::SessionStats::transfer_cap`].
    pub(super) fn cap_status(&self) -> CapStatus {
        let st = status(&self.usage, &self.settings, local_today(), self.cap.stopped, self.cap_scope());
        CapStatus { problem: self.cap.problem, ..st }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(warn: bool) -> CapRule {
        CapRule { kind: CapKind::Both, limit: 1000, period: CapPeriod::default(), warn }
    }

    #[test]
    fn the_rule_follows_the_settings() {
        let s = Settings::default();
        assert_eq!(CapRule::of(&s), None, "off by default");
        let s = Settings { transfer_cap_enabled: true, ..s };
        assert_eq!(
            CapRule::of(&s),
            Some(CapRule {
                kind: CapKind::Both,
                limit: 30 << 30,
                period: CapPeriod::Rolling { days: 31 },
                warn: true
            })
        );
        let s = Settings {
            transfer_cap_type: 0,
            transfer_cap_mib: 1,
            transfer_cap_period: 1,
            transfer_cap_reset_day: 99,
            transfer_cap_warn: false,
            ..s
        };
        let r = CapRule::of(&s).unwrap();
        assert_eq!(
            (r.kind, r.limit, r.period, r.warn),
            (CapKind::Upload, 1 << 20, CapPeriod::Monthly { day: 31 }, false)
        );
        assert_eq!(CapRule::of(&Settings { transfer_cap_mib: 0, ..s.clone() }), None, "a zero cap is off");
        assert_eq!(CapRule::of(&Settings { transfer_cap_mib: -5, ..s.clone() }), None);
        let r = CapRule::of(&Settings { transfer_cap_period: 0, transfer_cap_days: 0, ..s }).unwrap();
        assert_eq!(r.period, CapPeriod::Rolling { days: 1 });
    }

    #[test]
    fn only_the_caps_settings_count_as_a_change() {
        let a = Settings::default();
        assert!(!cap_settings_changed(
            &a,
            &Settings { download_rate_limit: 5, enable_dht: false, ..a.clone() }
        ));
        assert!(cap_settings_changed(&a, &Settings { transfer_cap_mib: 5, ..a.clone() }));
        assert!(cap_settings_changed(&a, &Settings { transfer_cap_adapter: "x".into(), ..a.clone() }));
    }

    #[test]
    fn the_cap_stops_at_the_limit_and_only_where_it_applies() {
        let r = rule(true);
        assert!(!judge(r, 999, true, true, false).stop);
        assert!(judge(r, 1000, true, true, false).stop);
        assert!(!judge(r, 5000, false, true, false).stop, "out of scope");
        assert!(!judge(r, 5000, true, true, true).stop, "resumed anyway");
    }

    #[test]
    fn the_override_ends_below_the_cap() {
        let r = rule(true);
        assert!(!judge(r, 1200, true, true, true).clear_override);
        assert!(judge(r, 999, true, true, true).clear_override);
        assert!(!judge(r, 999, true, true, false).clear_override);
    }

    #[test]
    fn the_warning_comes_once_at_90_and_again_after_80() {
        let r = rule(true);
        assert!(!judge(r, 899, true, false, false).warn);
        let v = judge(r, 900, true, false, false);
        assert!(v.warn && !v.stop);
        assert!(!judge(r, 950, true, true, false).warn, "given already");
        assert!(!judge(r, 850, true, true, false).rearm_warning, "still at 85 %");
        let v = judge(r, 799, true, true, false);
        assert!(v.rearm_warning && !v.warn);
        // re-armed, a later climb warns again
        assert!(judge(r, 900, true, false, false).warn);
        // switched off, it never warns
        assert!(!judge(rule(false), 900, true, false, false).warn);
        // even out of scope the warning is about the window
        assert!(judge(r, 900, false, false, false).warn);
    }

    #[test]
    fn reaching_the_cap_without_a_warning_gives_none_afterwards() {
        let r = rule(true);
        // the cap lowered below what was used: stopped, no warning first
        let v = judge(r, 5000, true, false, false);
        assert!(v.stop && !v.warn && v.mark_warned);
        assert!(!judge(r, 1200, true, true, false).mark_warned);
        // a huge window does not overflow
        let big = CapRule { limit: u64::MAX, ..r };
        assert!(judge(big, u64::MAX - 1, true, false, false).warn);
    }

    /// A real session with a state folder: the ledger read at the start stops it before any
    /// torrent runs, "Resume anyway" survives a restart, a change of the cap clears it, and
    /// Reset History empties the window.
    mod session {
        use std::path::PathBuf;
        use std::time::{Duration, Instant};

        use crate::alert::Alert;
        use crate::session::{Session, SessionHandle, SessionParams};
        use crate::settings::Settings;
        use crate::status::{CapEvent, CapStatus};

        use super::super::local_today;

        fn temp(name: &str) -> PathBuf {
            let dir = std::env::temp_dir().join(format!("rp-cap-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            dir
        }

        fn settings(mib: i32) -> Settings {
            Settings {
                listen_interfaces: "127.0.0.1:0".into(),
                tick_interval: 100,
                aio_threads: 2,
                enable_dht: false,
                enable_lsd: false,
                enable_upnp: false,
                enable_natpmp: false,
                alert_mask: u32::MAX,
                transfer_cap_enabled: true,
                transfer_cap_mib: mib,
                transfer_cap_type: 1,
                ..Settings::default()
            }
        }

        fn start(dir: &std::path::Path, mib: i32) -> Session {
            let params = SessionParams {
                settings: settings(mib),
                state_dir: Some(dir.to_path_buf()),
                ..Default::default()
            };
            Session::start(params).expect("session starts")
        }

        /// Takes alerts until `f` returns `Some`, failing after five seconds.
        fn wait<T>(h: &SessionHandle, what: &str, mut f: impl FnMut(&Alert) -> Option<T>) -> T {
            let deadline = Instant::now() + Duration::from_secs(5);
            let mut alerts = Vec::new();
            loop {
                h.pop_alerts(&mut alerts);
                for a in alerts.drain(..) {
                    if let Some(v) = f(&a) {
                        return v;
                    }
                }
                assert!(Instant::now() < deadline, "timed out waiting for {what}");
                std::thread::sleep(Duration::from_millis(20));
            }
        }

        fn cap(h: &SessionHandle) -> CapStatus {
            h.post_session_stats();
            wait(h, "session stats", |a| match a {
                Alert::SessionStats(s) => Some(s.transfer_cap),
                _ => None,
            })
        }

        /// Polls the cap's status until `f` holds.
        fn cap_until(h: &SessionHandle, what: &str, f: impl Fn(&CapStatus) -> bool) -> CapStatus {
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                let st = cap(h);
                if f(&st) {
                    return st;
                }
                assert!(Instant::now() < deadline, "timed out waiting for {what}: {st:?}");
            }
        }

        #[test]
        fn the_cap_stops_resumes_and_resets() {
            let dir = temp("session");
            let today = local_today();
            // 2 MiB downloaded today, 1 MiB yesterday, all of it on a capped connection
            std::fs::write(
                dir.join("usage.dat"),
                format!(
                    "rookparcel-usage 1\nday={} 9 {} 9 {}\nday={today} 5 {} 5 {}\n",
                    today - 1,
                    1 << 20,
                    1 << 20,
                    2 << 20,
                    2 << 20
                ),
            )
            .unwrap();
            let s = start(&dir, 3);
            let h = s.handle();
            let (used, limit) = wait(&h, "the cap reached", |a| match a {
                Alert::TransferCap { event: CapEvent::Reached, used, limit } => Some((*used, *limit)),
                _ => None,
            });
            assert_eq!((used >= 3 << 20, limit), (true, 3 << 20));
            let st = cap(&h);
            assert!(st.enabled && st.stopped, "{st:?}");
            assert!(st.used >= 3 << 20 && st.limit == 3 << 20, "{st:?}");
            assert_eq!((st.today_downloaded >= 2 << 20, st.overridden), (true, false));

            // Resume anyway, kept across a restart
            h.ignore_transfer_cap();
            cap_until(&h, "resumed anyway", |c| !c.stopped && c.overridden);
            drop(s);
            assert!(std::fs::read_to_string(dir.join("usage.dat")).unwrap().contains("overridden="));
            let s = start(&dir, 3);
            let h = s.handle();
            let st = cap(&h);
            assert!(!st.stopped && st.overridden, "{st:?}");

            // the scheduler's hourly settings do not clear the override; a change of the cap does
            h.apply_settings(Settings { download_rate_limit: 5, ..settings(3) });
            assert!(!cap(&h).stopped);
            h.apply_settings(settings(2));
            cap_until(&h, "stopped again", |c| c.stopped && !c.overridden);
            // raised past the window: transfers run again
            h.apply_settings(settings(100));
            wait(&h, "the cap cleared", |a| match a {
                Alert::TransferCap { event: CapEvent::Cleared, .. } => Some(()),
                _ => None,
            });
            assert!(!cap(&h).stopped);

            // the history: yesterday and today
            h.post_usage_history();
            let days = wait(&h, "the history", |a| match a {
                Alert::UsageHistory(d) => Some(d.clone()),
                _ => None,
            });
            assert_eq!(days.iter().map(|d| d.day).collect::<Vec<_>>(), [today - 1, today]);

            // Reset History empties the window
            h.reset_usage();
            cap_until(&h, "reset", |c| c.used < 1 << 20);
            drop(s);
            let after = std::fs::read_to_string(dir.join("usage.dat")).unwrap();
            assert!(!after.contains(&format!("day={}", today - 1)), "{after}");
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[test]
        fn switched_off_the_cap_never_stops() {
            let dir = temp("off");
            let today = local_today();
            std::fs::write(
                dir.join("usage.dat"),
                format!("rookparcel-usage 1\nday={today} 0 {0} 0 {0}\n", 50u64 << 20),
            )
            .unwrap();
            let s = Session::start(SessionParams {
                settings: Settings { transfer_cap_enabled: false, ..settings(1) },
                state_dir: Some(dir.clone()),
                ..Default::default()
            })
            .unwrap();
            let st = cap(&s.handle());
            assert!(!st.enabled && !st.stopped, "{st:?}");
            assert!(st.today_downloaded >= 50 << 20);
            // the scope: not metered, nothing counts and nothing stops
            let h = s.handle();
            h.apply_settings(Settings { transfer_cap_scope: 1, ..settings(1) });
            cap_until(&h, "unknown counts", |c| c.stopped && c.scope == crate::status::CapScope::Unknown);
            h.set_metered(Some(false));
            cap_until(&h, "not metered", |c| !c.stopped && c.scope == crate::status::CapScope::DoesNotApply);
            h.set_metered(Some(true));
            cap_until(&h, "metered", |c| c.stopped && c.scope == crate::status::CapScope::Applies);
            drop(s);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}
