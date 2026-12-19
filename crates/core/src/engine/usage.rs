// Rookparcel's own (µTorrent 2.2.1's Transfer Cap; libtorrent has no counterpart).

//! The transfer cap's ledger (D108): the bytes Rookparcel sent and received, per local
//! calendar day, kept in `usage.dat` beside the session store for 400 days.
//!
//! Each day keeps all bytes, and apart from them the bytes counted while the cap's scope
//! applied (a metered connection, or the chosen adapter connected): the cap is measured on
//! those. Bytes go to the date as the host's clock and time zone give it now; a clock set back
//! or a zone change adds to that date and moves nothing already counted.
//!
//! The file also remembers, per cap window, that the 90 % warning was given and that the user
//! chose to go on past the cap, so a restart neither repeats the one nor stops transfers again.
//! A missing or unreadable file never stops the session: the ledger starts again.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::util::private_file;
use crate::util::time::{civil_from_days, days_from_civil};

/// The file's name in the session's state folder.
pub(crate) const FILE: &str = "usage.dat";

/// Days of history kept.
pub const KEEP_DAYS: i64 = 400;

/// A file larger than this is not ours (400 days of five numbers is about 40 KB).
const MAX_FILE: u64 = 256 * 1024;

const HEADER: &str = "rookparcel-usage 1";

/// One local calendar day's bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DayUsage {
    /// Days since 1970-01-01 in the host's time zone.
    pub day: i64,
    pub uploaded: u64,
    pub downloaded: u64,
    /// Uploaded while the cap's scope applied.
    pub scoped_uploaded: u64,
    /// Downloaded while the cap's scope applied.
    pub scoped_downloaded: u64,
}

/// Which direction a cap counts (µTorrent's Limit Type).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CapKind {
    Upload,
    Download,
    /// Uploads + Downloads.
    #[default]
    Both,
}

impl CapKind {
    /// The bytes of `up` and `down` this kind counts.
    pub fn of(self, up: u64, down: u64) -> u64 {
        match self {
            CapKind::Upload => up,
            CapKind::Download => down,
            CapKind::Both => up.saturating_add(down),
        }
    }
}

/// The span a cap covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapPeriod {
    /// Today and the `days − 1` days before it (µTorrent's Time Period, 1-31 days).
    Rolling { days: u8 },
    /// From local midnight on `day` of each month (a billing date, 1-31; past a shorter
    /// month's end, its last day).
    Monthly { day: u8 },
}

impl Default for CapPeriod {
    fn default() -> Self {
        CapPeriod::Rolling { days: 31 }
    }
}

impl CapPeriod {
    /// The first day (a local day number) of the window that holds `today`.
    pub fn window_start(self, today: i64) -> i64 {
        match self {
            CapPeriod::Rolling { days } => today - i64::from(days.clamp(1, 31)) + 1,
            CapPeriod::Monthly { day } => {
                let day = u32::from(day.clamp(1, 31));
                let (y, m, d) = civil_from_days(today);
                let start_in =
                    |y: i64, m: u32| days_from_civil(y, m.into(), day.min(month_days(y, m)).into());
                if d >= day.min(month_days(y, m)) {
                    start_in(y, m)
                } else if m == 1 {
                    start_in(y - 1, 12)
                } else {
                    start_in(y, m - 1)
                }
            }
        }
    }

    /// The first day of the next window: when a monthly window resets, or for a rolling one
    /// tomorrow (its oldest day leaves).
    pub fn next_start(self, today: i64) -> i64 {
        match self {
            CapPeriod::Rolling { .. } => today + 1,
            CapPeriod::Monthly { .. } => {
                // the first day past `today` whose window starts on it
                let mut d = today + 1;
                while self.window_start(d) != d {
                    d += 1;
                }
                d
            }
        }
    }
}

/// Days in month `m` (1-12) of year `y`.
fn month_days(y: i64, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        _ => 28,
    }
}

/// The local day number of `unix` in a zone `utc_offset` seconds east of UTC.
pub fn local_day(unix: i64, utc_offset: i32) -> i64 {
    (unix + i64::from(utc_offset)).div_euclid(86_400)
}

/// The bytes on the wire since the last [`Meter::take`], counted where the engine's sockets
/// read and write: peers over TCP, every datagram on the UDP sockets (uTP, the DHT, UDP
/// trackers), HTTP trackers and web seeds. Each packet's IP and TCP or UDP header is estimated
/// on top, as an ISP's meter would see it. LSD, UPnP and NAT-PMP stay on the LAN and are not
/// counted. Shared with the parts of the engine that own sockets.
#[derive(Debug, Default)]
pub(crate) struct Meter {
    sent: AtomicU64,
    received: AtomicU64,
}

impl Meter {
    /// `bytes` of a TCP stream (one IP + TCP header per 1460 bytes or part).
    pub fn tcp(&self, sent: bool, bytes: usize, ipv6: bool) {
        if bytes > 0 {
            self.add(sent, bytes + super::peer_class::ip_overhead(bytes, ipv6, false));
        }
    }

    /// One datagram of `bytes` (one IP + UDP header).
    pub fn datagram(&self, sent: bool, bytes: usize, ipv6: bool) {
        self.add(sent, bytes + if ipv6 { 48 } else { 28 });
    }

    fn add(&self, sent: bool, bytes: usize) {
        let c = if sent { &self.sent } else { &self.received };
        c.fetch_add(bytes as u64, Ordering::Relaxed);
    }

    /// (sent, received) since the last call.
    pub fn take(&self) -> (u64, u64) {
        (self.sent.swap(0, Ordering::Relaxed), self.received.swap(0, Ordering::Relaxed))
    }
}

/// What [`Usage::load`] found.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Loaded {
    File,
    /// No file: nothing counted yet.
    New,
    /// The file is there and is not readable as ours: the ledger starts again.
    Damaged(String),
}

#[derive(Debug, Default)]
pub(crate) struct Usage {
    path: Option<PathBuf>,
    days: BTreeMap<i64, DayUsage>,
    /// The window (its first day) the 90 % warning was given for.
    pub warned: Option<i64>,
    /// The window (its first day) the user chose to go on past the cap in.
    pub overridden: Option<i64>,
    /// Something changed since the last save.
    dirty: bool,
}

impl Usage {
    /// Reads `dir`'s file.
    pub(crate) fn load(dir: &Path) -> (Usage, Loaded) {
        let path = dir.join(FILE);
        let mut u = Usage { path: Some(path.clone()), ..Usage::default() };
        let text = match std::fs::metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (u, Loaded::New),
            Err(e) => return (u, Loaded::Damaged(e.to_string())),
            Ok(m) if m.len() > MAX_FILE => return (u, Loaded::Damaged("too large".into())),
            Ok(_) => match std::fs::read_to_string(&path) {
                Ok(t) => t,
                Err(e) => return (u, Loaded::Damaged(e.to_string())),
            },
        };
        match parse(&text) {
            Some(p) => {
                (u.days, u.warned, u.overridden) = p;
                (u, Loaded::File)
            }
            None => (u, Loaded::Damaged("not a usage file".into())),
        }
    }

    /// Counts bytes on local day `day`; `scoped` when the cap's scope applies.
    pub(crate) fn add(&mut self, day: i64, up: u64, down: u64, scoped: bool) {
        if up == 0 && down == 0 {
            return;
        }
        let d = self.days.entry(day).or_insert(DayUsage { day, ..DayUsage::default() });
        d.uploaded = d.uploaded.saturating_add(up);
        d.downloaded = d.downloaded.saturating_add(down);
        if scoped {
            d.scoped_uploaded = d.scoped_uploaded.saturating_add(up);
            d.scoped_downloaded = d.scoped_downloaded.saturating_add(down);
        }
        self.dirty = true;
        // days beyond the history are dropped as new ones come
        while self.days.len() as i64 > KEEP_DAYS {
            self.days.pop_first();
        }
        let oldest = day - KEEP_DAYS + 1;
        while self.days.first_key_value().is_some_and(|(&k, _)| k < oldest) {
            self.days.pop_first();
        }
    }

    /// The scoped (uploaded, downloaded) of days `from..=to`.
    pub(crate) fn scoped_between(&self, from: i64, to: i64) -> (u64, u64) {
        self.days.range(from..=to).fold((0, 0), |(u, d), (_, x)| {
            (u.saturating_add(x.scoped_uploaded), d.saturating_add(x.scoped_downloaded))
        })
    }

    /// All (uploaded, downloaded) of days `from..=to`.
    pub(crate) fn between(&self, from: i64, to: i64) -> (u64, u64) {
        self.days
            .range(from..=to)
            .fold((0, 0), |(u, d), (_, x)| (u.saturating_add(x.uploaded), d.saturating_add(x.downloaded)))
    }

    /// The days from `from` on that have any bytes, oldest first.
    pub(crate) fn history(&self, from: i64) -> Vec<DayUsage> {
        self.days.range(from..).map(|(_, d)| *d).collect()
    }

    /// Reset History: every day, the warning and the override are forgotten.
    pub(crate) fn reset(&mut self) {
        self.days.clear();
        self.warned = None;
        self.overridden = None;
        self.dirty = true;
    }

    /// Something to write: [`Usage::save`] would write the file.
    pub(crate) fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    /// Writes the file if anything changed since the last save.
    pub(crate) fn save(&mut self) -> std::io::Result<()> {
        let Some(path) = &self.path else { return Ok(()) };
        if !self.dirty {
            return Ok(());
        }
        private_file::write(path, format(&self.days, self.warned, self.overridden).as_bytes())?;
        self.dirty = false;
        Ok(())
    }
}

fn format(days: &BTreeMap<i64, DayUsage>, warned: Option<i64>, overridden: Option<i64>) -> String {
    let mut s = String::with_capacity(64 + days.len() * 48);
    s.push_str(HEADER);
    s.push('\n');
    if let Some(w) = warned {
        s.push_str(&format!("warned={w}\n"));
    }
    if let Some(o) = overridden {
        s.push_str(&format!("overridden={o}\n"));
    }
    for d in days.values() {
        s.push_str(&format!(
            "day={} {} {} {} {}\n",
            d.day, d.uploaded, d.downloaded, d.scoped_uploaded, d.scoped_downloaded
        ));
    }
    s
}

type Parsed = (BTreeMap<i64, DayUsage>, Option<i64>, Option<i64>);

/// A file's days and markers; `None` when it is not ours or a line is malformed. Unknown keys
/// are skipped, for later versions.
pub(crate) fn parse(text: &str) -> Option<Parsed> {
    let mut lines = text.lines();
    if lines.next()?.trim() != HEADER {
        return None;
    }
    let (mut days, mut warned, mut overridden) = (BTreeMap::new(), None, None);
    for line in lines {
        let Some((key, value)) = line.split_once('=') else { continue };
        let value = value.trim();
        match key.trim() {
            "warned" => warned = Some(value.parse::<i64>().ok()?),
            "overridden" => overridden = Some(value.parse::<i64>().ok()?),
            "day" => {
                let mut f = value.split_ascii_whitespace();
                let day = f.next()?.parse::<i64>().ok()?;
                let mut n = || f.next().and_then(|v| v.parse::<u64>().ok());
                let d = DayUsage {
                    day,
                    uploaded: n()?,
                    downloaded: n()?,
                    scoped_uploaded: n()?,
                    scoped_downloaded: n()?,
                };
                if d.scoped_uploaded > d.uploaded || d.scoped_downloaded > d.downloaded {
                    return None;
                }
                days.insert(day, d);
            }
            _ => {}
        }
    }
    // only the newest days count when a file holds more than are kept
    while days.len() as i64 > KEEP_DAYS {
        days.pop_first();
    }
    Some((days, warned, overridden))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rp-usage-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn day(y: i64, m: i64, d: i64) -> i64 {
        days_from_civil(y, m, d)
    }

    #[test]
    fn rolling_windows_end_today() {
        let today = day(2026, 3, 10);
        assert_eq!(CapPeriod::Rolling { days: 1 }.window_start(today), today);
        assert_eq!(CapPeriod::Rolling { days: 7 }.window_start(today), day(2026, 3, 4));
        assert_eq!(CapPeriod::Rolling { days: 31 }.window_start(today), day(2026, 2, 8));
        // out-of-range values are held to µTorrent's 1-31
        assert_eq!(CapPeriod::Rolling { days: 0 }.window_start(today), today);
        assert_eq!(CapPeriod::Rolling { days: 99 }.window_start(today), day(2026, 2, 8));
        assert_eq!(CapPeriod::Rolling { days: 7 }.next_start(today), today + 1);
    }

    #[test]
    fn monthly_windows_start_on_the_billing_day() {
        let p = CapPeriod::Monthly { day: 15 };
        assert_eq!(p.window_start(day(2026, 3, 15)), day(2026, 3, 15));
        assert_eq!(p.window_start(day(2026, 3, 20)), day(2026, 3, 15));
        assert_eq!(p.window_start(day(2026, 3, 14)), day(2026, 2, 15));
        assert_eq!(p.window_start(day(2026, 1, 3)), day(2025, 12, 15));
        assert_eq!(p.next_start(day(2026, 3, 14)), day(2026, 3, 15));
        assert_eq!(p.next_start(day(2026, 3, 15)), day(2026, 4, 15));
        assert_eq!(p.next_start(day(2025, 12, 31)), day(2026, 1, 15));
    }

    #[test]
    fn a_billing_day_past_a_short_month_is_its_last_day() {
        let p = CapPeriod::Monthly { day: 31 };
        // February 2026 has 28 days: its window starts on the 28th
        assert_eq!(p.window_start(day(2026, 2, 27)), day(2026, 1, 31));
        assert_eq!(p.window_start(day(2026, 2, 28)), day(2026, 2, 28));
        assert_eq!(p.window_start(day(2026, 3, 1)), day(2026, 2, 28));
        assert_eq!(p.window_start(day(2026, 3, 31)), day(2026, 3, 31));
        assert_eq!(p.window_start(day(2026, 4, 30)), day(2026, 4, 30));
        // a leap year
        assert_eq!(p.window_start(day(2028, 2, 29)), day(2028, 2, 29));
        assert_eq!(p.window_start(day(2028, 2, 28)), day(2028, 1, 31));
        assert_eq!(p.next_start(day(2026, 2, 1)), day(2026, 2, 28));
        assert_eq!(p.next_start(day(2026, 2, 28)), day(2026, 3, 31));
        // the 1st: calendar months
        let p = CapPeriod::Monthly { day: 1 };
        assert_eq!(p.window_start(day(2026, 12, 31)), day(2026, 12, 1));
        assert_eq!(p.next_start(day(2026, 12, 31)), day(2027, 1, 1));
    }

    #[test]
    fn local_days_follow_the_zone() {
        let midnight_utc = day(2026, 6, 1) * 86_400;
        assert_eq!(local_day(midnight_utc, 0), day(2026, 6, 1));
        assert_eq!(local_day(midnight_utc - 1, 0), day(2026, 5, 31));
        // 23:30 UTC is already tomorrow in Budapest (summer, +2 h) and still today in New York
        assert_eq!(local_day(midnight_utc - 1800, 7200), day(2026, 6, 1));
        assert_eq!(local_day(midnight_utc + 1800, -4 * 3600), day(2026, 5, 31));
        // a half-hour zone (India, +5:30)
        assert_eq!(local_day(midnight_utc - 5 * 3600, 19_800), day(2026, 6, 1));
        // before 1970
        assert_eq!(local_day(-1, 0), -1);
    }

    #[test]
    fn days_add_up_and_scoped_bytes_are_kept_apart() {
        let mut u = Usage::default();
        let d = day(2026, 5, 1);
        u.add(d, 100, 1000, true);
        u.add(d, 10, 10, false);
        u.add(d + 1, 5, 7, true);
        u.add(d + 2, 0, 0, true);
        assert_eq!(u.between(d, d + 1), (115, 1017));
        assert_eq!(u.scoped_between(d, d + 1), (105, 1007));
        assert_eq!(u.scoped_between(d + 1, d + 9), (5, 7));
        assert_eq!(u.history(d).len(), 2, "a day without bytes is not kept");
        assert_eq!(CapKind::Both.of(3, 4), 7);
        assert_eq!(CapKind::Upload.of(3, 4), 3);
        assert_eq!(CapKind::Download.of(3, 4), 4);
        assert_eq!(CapKind::Both.of(u64::MAX, 4), u64::MAX);
    }

    #[test]
    fn old_days_are_dropped() {
        let mut u = Usage::default();
        let first = day(2025, 1, 1);
        for i in 0..KEEP_DAYS + 30 {
            u.add(first + i, 1, 1, true);
        }
        assert_eq!(u.history(i64::MIN).len() as i64, KEEP_DAYS);
        assert_eq!(u.history(i64::MIN)[0].day, first + 30);
        // a day far ahead (a clock set forward) drops what is older than its history
        u.add(first + 10_000, 1, 1, true);
        assert_eq!(u.history(i64::MIN).len(), 1);
    }

    #[test]
    fn the_file_round_trips_with_its_markers() {
        let dir = temp("round");
        let (mut u, how) = Usage::load(&dir);
        assert_eq!(how, Loaded::New);
        // nothing counted: nothing written
        u.save().unwrap();
        assert!(!dir.join(FILE).exists());
        let d = day(2026, 7, 4);
        u.add(d, 1, 2, true);
        u.add(d + 1, 3, 4, false);
        u.warned = Some(d);
        u.overridden = Some(d - 3);
        u.save().unwrap();
        let (u2, how) = Usage::load(&dir);
        assert_eq!(how, Loaded::File);
        assert_eq!(u2.history(i64::MIN), u.history(i64::MIN));
        assert_eq!((u2.warned, u2.overridden), (Some(d), Some(d - 3)));
        // unchanged: not written again
        std::fs::remove_file(dir.join(FILE)).unwrap();
        u.save().unwrap();
        assert!(!dir.join(FILE).exists());
        u.mark_dirty();
        u.save().unwrap();
        assert!(dir.join(FILE).exists());
        // Reset History empties the file
        u.reset();
        u.save().unwrap();
        let (u3, _) = Usage::load(&dir);
        assert!(u3.history(i64::MIN).is_empty());
        assert_eq!((u3.warned, u3.overridden), (None, None));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_damaged_file_starts_again() {
        let dir = temp("damaged");
        for bad in [
            "",
            "<html>",
            "rookparcel-usage 1\nday=5 1 2 3\n",
            "rookparcel-usage 1\nday=5 1 2 3 x\n",
            "rookparcel-usage 1\nday=5 1 2 3 4\n",
            "rookparcel-usage 1\nwarned=soon\n",
            "rookparcel-usage 1\nday=5 -1 2 0 0\n",
        ] {
            std::fs::write(dir.join(FILE), bad).unwrap();
            let (u, how) = Usage::load(&dir);
            assert!(matches!(how, Loaded::Damaged(_)), "{bad:?}");
            assert!(u.history(i64::MIN).is_empty(), "{bad:?}");
        }
        std::fs::write(dir.join(FILE), vec![b'1'; 300_000]).unwrap();
        assert!(matches!(Usage::load(&dir).1, Loaded::Damaged(_)));
        // unknown keys from a later version are skipped
        std::fs::write(dir.join(FILE), "rookparcel-usage 1\nlater=x\nday=5 4 3 2 1\n").unwrap();
        let (u, how) = Usage::load(&dir);
        assert_eq!(how, Loaded::File);
        assert_eq!(u.scoped_between(5, 5), (2, 1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_meter_adds_headers_and_empties_on_take() {
        let m = Meter::default();
        m.tcp(true, 1460, false);
        m.tcp(false, 0, false);
        m.datagram(true, 100, false);
        m.datagram(false, 100, true);
        assert_eq!(m.take(), (1460 + 40 + 128, 148));
        assert_eq!(m.take(), (0, 0));
    }

    #[test]
    fn without_a_state_folder_nothing_is_written() {
        let mut u = Usage::default();
        u.add(1, 2, 3, true);
        u.save().unwrap();
        assert_eq!(u.between(1, 1), (2, 3));
    }
}
