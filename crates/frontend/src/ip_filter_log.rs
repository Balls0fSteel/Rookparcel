//! The IP filter in the Logger (issue #42), for every frontend: the lines written when a block
//! list is loaded or left unused, and [`BlockLog`], which turns the engine's blocked-peer alerts
//! into one line per address per period and a summary at the period's end.
//!
//! The engine posts an [`Alert::PeerBlocked`] each time it refuses a peer, and the same address
//! comes back with every announce, DHT reply and PEX message; a new list can block hundreds of
//! known peers at once. A line for each would push everything else out of the Logger. So within
//! a period (`Settings::ip_filter_log_minutes`, at most [`MAX_MINUTES`]) an address is logged
//! the first time it is blocked, at most [`FIRST_LINES`] of them, and the period ends with the
//! count of the addresses blocked in it. Nothing is kept past a period, and an idle filter logs
//! nothing.

use std::collections::HashSet;
use std::fmt::Display;
use std::net::IpAddr;
use std::path::Path;
use std::time::{Duration, Instant};

use rookparcel_core::{Alert, BlockReason, IpFilterCounts};

use crate::ip_filter_list::redact;
use crate::options::GuiOptions;
use crate::tr;

/// The longest period: the summary never covers more than an hour.
pub const MAX_MINUTES: u32 = 60;
/// The most "blocked" lines in a period; the summary counts the rest.
pub const FIRST_LINES: usize = 20;
/// The most addresses remembered in a period; past it each block counts as a new address.
pub const MAX_ADDRESSES: usize = 10_000;

/// The Logger's lines for a block list read into the engine: the rule count, and the lines
/// skipped when there were any; or the error.
pub fn load_lines(path: impl Display, r: &Result<IpFilterCounts, String>) -> Vec<String> {
    match r {
        Ok(c) => {
            let mut lines = vec![tr!(LogIpFilterRules, count = c.rules, path = &path)];
            lines.extend(skipped_line(&path, c.invalid));
            lines
        }
        Err(e) => vec![tr!(LogIpFilterError, path = path, error = e)],
    }
}

/// The line for the lines of a list that were not rules, when there were any.
pub fn skipped_line(path: impl Display, invalid: usize) -> Option<String> {
    (invalid > 0).then(|| tr!(LogIpFilterSkipped, path = path, count = invalid))
}

/// The line at start for a filter that is off while a list is there to load: the address it
/// would come from, or the file when it exists. `None` when the filter is on or there is no list.
pub fn unused_line(gui: &GuiOptions, settings_dir: &Path) -> Option<String> {
    if gui.ip_filter {
        return None;
    }
    if gui.ip_filter_from_url {
        let url = gui.ip_filter_url.trim();
        return (!url.is_empty()).then(|| tr!(LogIpFilterUnused, path = redact(url)));
    }
    let file = gui.ip_filter_file(settings_dir);
    file.is_file().then(|| tr!(LogIpFilterUnused, path = file.display()))
}

/// The address of a peer the IP filter blocked (not the port filter or a transport switched
/// off, which keep the alert's own line).
pub fn blocked_ip(alert: &Alert) -> Option<IpAddr> {
    match alert {
        Alert::PeerBlocked { addr, reason: BlockReason::IpFilter, .. } => Some(addr.ip().to_canonical()),
        _ => None,
    }
}

/// The blocked peers of the current period (see the module's notes).
#[derive(Debug)]
pub struct BlockLog {
    minutes: u32,
    /// When the period began: at its first block, so no period runs while nothing is blocked.
    start: Option<Instant>,
    seen: HashSet<IpAddr>,
    /// Addresses blocked in the period.
    count: usize,
    /// "Blocked" lines written in the period.
    lines: usize,
}

impl Default for BlockLog {
    fn default() -> Self {
        BlockLog::new(MAX_MINUTES)
    }
}

impl BlockLog {
    pub fn new(minutes: u32) -> BlockLog {
        BlockLog { minutes: minutes.min(MAX_MINUTES), start: None, seen: HashSet::new(), count: 0, lines: 0 }
    }

    pub fn minutes(&self) -> u32 {
        self.minutes
    }

    /// A new period length (0 to [`MAX_MINUTES`]; more counts as the most). A different one
    /// ends the period under way, with its summary (as long as it ran) if anything was blocked.
    pub fn set_minutes(&mut self, minutes: u32, now: Instant) -> Option<String> {
        let minutes = minutes.min(MAX_MINUTES);
        if minutes == self.minutes {
            return None;
        }
        let ran = self.start.map(|s| now.saturating_duration_since(s).as_secs().div_ceil(60));
        let line = self.summary(ran.unwrap_or(0).clamp(1, MAX_MINUTES as u64));
        self.reset();
        self.minutes = minutes;
        line
    }

    /// A blocked peer: the summary of a period that ended unseen, then the "blocked" line when
    /// the address is new in this period and fewer than [`FIRST_LINES`] were written.
    pub fn on_blocked(&mut self, ip: IpAddr, now: Instant) -> Vec<String> {
        let mut out: Vec<String> = self.tick(now).into_iter().collect();
        if self.minutes == 0 {
            return out;
        }
        self.start.get_or_insert(now);
        let new =
            if self.seen.len() < MAX_ADDRESSES { self.seen.insert(ip) } else { !self.seen.contains(&ip) };
        if new {
            self.count += 1;
            if self.lines < FIRST_LINES {
                self.lines += 1;
                out.push(tr!(LogIpFilterBlocked, addr = ip));
            }
        }
        out
    }

    /// The period's summary once it has ended, if anything was blocked in it.
    pub fn tick(&mut self, now: Instant) -> Option<String> {
        let start = self.start?;
        if now.saturating_duration_since(start) < self.period() {
            return None;
        }
        let line = self.summary(self.minutes as u64);
        self.reset();
        line
    }

    fn period(&self) -> Duration {
        Duration::from_secs(self.minutes as u64 * 60)
    }

    fn summary(&self, minutes: u64) -> Option<String> {
        (self.count > 0).then(|| tr!(LogIpFilterBlockedSummary, minutes = minutes, count = self.count))
    }

    fn reset(&mut self) {
        self.start = None;
        self.seen = HashSet::new();
        self.count = 0;
        self.lines = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rookparcel_core::TorrentId;
    use std::net::{Ipv4Addr, SocketAddr};

    const MIN: Duration = Duration::from_secs(60);

    fn ip(n: u32) -> IpAddr {
        IpAddr::V4(Ipv4Addr::from(0x0a00_0000 + n))
    }

    fn blocked(log: &str) -> bool {
        log.starts_with(&tr!(LogIpFilterBlocked, addr = ""))
    }

    #[test]
    fn an_address_is_logged_once_per_period_and_summed_up_at_its_end() {
        let t = Instant::now();
        let mut b = BlockLog::new(60);
        assert_eq!(b.on_blocked(ip(1), t), [tr!(LogIpFilterBlocked, addr = ip(1))]);
        assert!(b.on_blocked(ip(1), t + MIN).is_empty(), "a repeat is quiet");
        assert_eq!(b.on_blocked(ip(2), t + 2 * MIN), [tr!(LogIpFilterBlocked, addr = ip(2))]);
        assert_eq!(b.tick(t + 59 * MIN), None, "the period is not over");
        assert_eq!(b.tick(t + 60 * MIN), Some(tr!(LogIpFilterBlockedSummary, minutes = 60, count = 2)));
        assert_eq!(b.tick(t + 200 * MIN), None, "nothing blocked since: no summary, no period");
        // a new period starts at its first block, and the address is new in it
        assert_eq!(b.on_blocked(ip(1), t + 300 * MIN), [tr!(LogIpFilterBlocked, addr = ip(1))]);
        assert_eq!(b.tick(t + 359 * MIN), None);
        assert!(b.tick(t + 360 * MIN).is_some());
    }

    #[test]
    fn a_period_that_ended_unseen_is_summed_up_before_the_next_block() {
        let t = Instant::now();
        let mut b = BlockLog::new(5);
        b.on_blocked(ip(1), t);
        let lines = b.on_blocked(ip(1), t + 6 * MIN);
        assert_eq!(
            lines,
            [tr!(LogIpFilterBlockedSummary, minutes = 5, count = 1), tr!(LogIpFilterBlocked, addr = ip(1))]
        );
    }

    #[test]
    fn the_blocked_lines_stop_at_the_cap_and_the_summary_counts_the_rest() {
        let t = Instant::now();
        let mut b = BlockLog::new(10);
        let lines: Vec<String> = (0..50).flat_map(|n| b.on_blocked(ip(n), t)).collect();
        assert_eq!(lines.len(), FIRST_LINES);
        assert!(lines.iter().all(|l| blocked(l)));
        assert_eq!(b.tick(t + 10 * MIN), Some(tr!(LogIpFilterBlockedSummary, minutes = 10, count = 50)));
    }

    #[test]
    fn the_address_set_is_capped() {
        let t = Instant::now();
        let mut b = BlockLog::new(60);
        for n in 0..MAX_ADDRESSES as u32 + 5 {
            b.on_blocked(ip(n), t);
        }
        assert_eq!(b.seen.len(), MAX_ADDRESSES);
        // a remembered address is still a repeat; one past the cap counts each time
        b.on_blocked(ip(0), t);
        b.on_blocked(ip(MAX_ADDRESSES as u32 + 1), t);
        assert_eq!(b.count, MAX_ADDRESSES + 6);
    }

    #[test]
    fn zero_logs_nothing() {
        let t = Instant::now();
        let mut b = BlockLog::new(0);
        assert!(b.on_blocked(ip(1), t).is_empty());
        assert_eq!(b.tick(t + 1000 * MIN), None);
    }

    #[test]
    fn a_new_period_length_ends_the_one_under_way() {
        let t = Instant::now();
        let mut b = BlockLog::new(60);
        assert_eq!(b.set_minutes(60, t), None, "the same length changes nothing");
        b.on_blocked(ip(1), t);
        b.on_blocked(ip(2), t);
        // it ran 4 minutes and a bit: 5, rounded up
        let line = b.set_minutes(5, t + 4 * MIN + Duration::from_secs(1));
        assert_eq!(line, Some(tr!(LogIpFilterBlockedSummary, minutes = 5, count = 2)));
        assert_eq!(b.minutes(), 5);
        assert_eq!(b.on_blocked(ip(1), t + 5 * MIN).len(), 1, "a new period");
        assert_eq!(
            b.set_minutes(0, t + 5 * MIN),
            Some(tr!(LogIpFilterBlockedSummary, minutes = 1, count = 1))
        );
        assert_eq!(b.set_minutes(1000, t).as_deref(), None);
        assert_eq!(b.minutes(), MAX_MINUTES);
    }

    #[test]
    fn only_the_ip_filter_counts_and_by_address_without_the_port() {
        let at = |a: &str, reason| Alert::PeerBlocked {
            id: Some(TorrentId::from_raw(1)),
            addr: a.parse::<SocketAddr>().unwrap(),
            reason,
        };
        assert_eq!(blocked_ip(&at("10.0.0.1:6881", BlockReason::IpFilter)), Some(ip(1)));
        assert_eq!(blocked_ip(&at("10.0.0.1:51413", BlockReason::IpFilter)), Some(ip(1)));
        // an IPv4-mapped IPv6 address is the IPv4 one
        assert_eq!(blocked_ip(&at("[::ffff:10.0.0.1]:6881", BlockReason::IpFilter)), Some(ip(1)));
        assert_eq!(blocked_ip(&at("10.0.0.1:6881", BlockReason::PortFilter)), None);
        assert_eq!(blocked_ip(&Alert::DhtBootstrap), None);
    }

    #[test]
    fn load_and_unused_lines() {
        let ok = load_lines("f.dat", &Ok(IpFilterCounts { rules: 3, invalid: 0 }));
        assert_eq!(ok, [tr!(LogIpFilterRules, count = 3, path = "f.dat")]);
        let skipped = load_lines("f.dat", &Ok(IpFilterCounts { rules: 0, invalid: 7 }));
        assert_eq!(
            skipped,
            [
                tr!(LogIpFilterRules, count = 0, path = "f.dat"),
                tr!(LogIpFilterSkipped, path = "f.dat", count = 7)
            ]
        );
        let err = load_lines("f.dat", &Err("gone".into()));
        assert_eq!(err, [tr!(LogIpFilterError, path = "f.dat", error = "gone")]);

        let dir = std::env::temp_dir().join(format!("rp-ip-filter-log-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut gui = crate::options::Options::load(&crate::prefs::Prefs::default(), "/dl").gui;
        assert!(!gui.ip_filter, "off by default");
        assert_eq!(unused_line(&gui, dir.as_path()), None, "no file: nothing to say");
        let file = dir.as_path().join("ipfilter.dat");
        std::fs::write(&file, "1.2.3.4\n").unwrap();
        assert_eq!(unused_line(&gui, dir.as_path()), Some(tr!(LogIpFilterUnused, path = file.display())));
        gui.ip_filter = true;
        assert_eq!(unused_line(&gui, dir.as_path()), None, "on: the load says it");
        gui.ip_filter = false;
        gui.ip_filter_from_url = true;
        assert_eq!(unused_line(&gui, dir.as_path()), None, "no address yet");
        gui.ip_filter_url = "https://user:pw@lists.example/level1.gz".into();
        assert_eq!(
            unused_line(&gui, dir.as_path()),
            Some(tr!(LogIpFilterUnused, path = "https://lists.example/level1.gz"))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
