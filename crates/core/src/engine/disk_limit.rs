//! Slowing down for the disk (`docs/DISKIO.md`). Downloads (D103, `disk_slow_downloads`):
//! while a drive falls behind the data written to it (`disk/pace.rs`), the download is capped a
//! little under the rate the drive takes, or at half its own rate until that is measured.
//! Uploads (D48 part 4, `disk_slow_uploads`): while a drive's reads for peers take clearly
//! longer than its usual, as the disk threads time them, the upload is capped at half its rate.
//! Either is cut again every few seconds while the drive stays behind or slow. Once it is not,
//! the cap grows 5% a second and goes after half a minute without a busy second. The caps share
//! the global class with keep ping low's (`auto_limit`): the lowest applies, and the user's
//! own limits are never changed.
//!
//! The drives also report themselves here when they are first seen, for the Logger.

use std::time::{Duration, Instant};

use super::Engine;
use super::peer_class::{DOWNLOAD, UPLOAD};
use crate::alert::Alert;

const STEP: Duration = Duration::from_secs(1);
/// Seconds after a cut before the next one: the drive's queue needs time to drain.
const HOLD_AFTER_CUT: u32 = 3;
/// Quiet seconds before a cap goes.
const RELEASE_SECS: u32 = 30;
/// The lowest cap, bytes a second.
const MIN_CAP: u32 = 50_000;
/// D103 part B: the window of pieces picked first, after the first one still wanted.
const ORDER_WINDOW_BYTES: u64 = 128 << 20;

/// One direction's cap.
#[derive(Default)]
struct Controller {
    cap: Option<u32>,
    hold: u32,
    quiet: u32,
}

impl Controller {
    /// One second: `busy` says whether the drive this direction uses is slow or behind, `rate`
    /// is the direction's rate over the last second, `takes` the rate the drive is known to take
    /// (D103: the cap goes a tenth under it).
    fn step(&mut self, busy: bool, rate: u32, takes: Option<u32>) {
        self.hold = self.hold.saturating_sub(1);
        if busy {
            self.quiet = 0;
            if self.hold == 0 {
                let cap = match takes {
                    Some(t) => t - t / 10,
                    None => self.cap.map_or(rate, |c| c.min(rate.max(MIN_CAP))) / 2,
                };
                self.cap = Some(cap.max(MIN_CAP));
                self.hold = HOLD_AFTER_CUT;
            }
        } else if let Some(cap) = self.cap {
            self.quiet += 1;
            // D103: caught up, so at least what the drive is measured to take
            let grown = cap.saturating_add(cap / 20).saturating_add(1).max(takes.map_or(0, |t| t - t / 10));
            self.cap = if self.quiet >= RELEASE_SECS { None } else { Some(grown) };
        }
    }
}

#[derive(Default)]
pub(super) struct DiskLimit {
    ctl: [Controller; 2],
    next_step: Option<Instant>,
    totals: [u64; 2],
    /// What the Logger was last told per direction: busy or not.
    logged: [bool; 2],
    /// D103 part B: the drive (key) the download is capped for, while it is.
    capped_drive: Option<String>,
    /// Some picker was put in disk order.
    in_order: bool,
    /// D103: the rate the drive the download is capped for was last measured to take, for the
    /// seconds it is not behind (a drive is reported only while it is).
    capped_takes: Option<u32>,
}

impl DiskLimit {
    pub(super) fn caps(&self) -> [Option<u32>; 2] {
        [self.ctl[0].cap, self.ctl[1].cap]
    }
}

impl Engine {
    fn disk_log(&mut self, message: String) {
        self.alert(Alert::Log { id: None, message: format!("Disk I/O: {message}") });
    }

    /// Once a second, moves the caps by the drives' state; logs drives seen for the first time.
    pub(super) fn update_disk_limit(&mut self, now: Instant) {
        for d in self.disk.drives_found() {
            self.disk_log(d);
        }
        let next = *self.disk_limit.next_step.get_or_insert(now + STEP);
        if now < next {
            return;
        }
        let elapsed = now.duration_since(next - STEP).as_secs_f64().max(0.001);
        self.disk_limit.next_step = Some(now + STEP);
        let mut totals = [0; 2];
        totals[UPLOAD] = self.stat.total_upload();
        totals[DOWNLOAD] = self.stat.total_download();
        let enabled = {
            let mut e = [false; 2];
            e[UPLOAD] = self.settings.disk_slow_uploads;
            e[DOWNLOAD] = self.settings.disk_slow_downloads;
            e
        };
        let had = self.disk_limit.caps();
        let busy = if enabled[UPLOAD] { self.disk.busy_drives(now) } else { [None, None] };
        let paced = if enabled[DOWNLOAD] { self.disk.paced_drive() } else { None };
        // a drive behind its writes slows the download, slow reads the upload
        let mut drive = [None, None];
        let mut takes = [None, None];
        let paced_key = paced.as_ref().map(|(k, _, _)| k.clone());
        if let Some((_, d, rate)) = paced {
            drive[DOWNLOAD] = Some(d);
            takes[DOWNLOAD] = rate.map(|r| r.min(u64::from(u32::MAX)) as u32);
            if takes[DOWNLOAD].is_some() {
                self.disk_limit.capped_takes = takes[DOWNLOAD];
            }
        } else {
            // caught up: the cap grows at least to what the drive was measured to take
            takes[DOWNLOAD] = self.disk_limit.capped_takes;
        }
        drive[UPLOAD] = busy[1].clone();
        let mut log = Vec::new();
        for (ch, name) in [(UPLOAD, "uploads"), (DOWNLOAD, "downloads")] {
            let rate =
                ((totals[ch] - self.disk_limit.totals[ch]) as f64 / elapsed).min(u32::MAX as f64) as u32;
            let c = &mut self.disk_limit.ctl[ch];
            if !enabled[ch] {
                *c = Controller::default();
            } else {
                c.step(drive[ch].is_some(), rate, takes[ch]);
            }
            let slowed = c.cap.is_some();
            if slowed != self.disk_limit.logged[ch] {
                self.disk_limit.logged[ch] = slowed;
                log.push(match (&drive[ch], c.cap) {
                    (Some(d), Some(cap)) if ch == DOWNLOAD => {
                        format!("{d} cannot keep up: {name} limited to {} kB/s", cap / 1000)
                    }
                    (Some(d), Some(cap)) => format!("{d} is busy: {name} limited to {} kB/s", cap / 1000),
                    _ => format!("{name} no longer limited for the disk"),
                });
            }
        }
        self.disk_limit.totals = totals;
        // the drive the download cap is for: the one behind now, else the one it was cut for
        self.disk_limit.capped_drive = match self.disk_limit.ctl[DOWNLOAD].cap {
            Some(_) => paced_key.or(self.disk_limit.capped_drive.take()),
            None => None,
        };
        if self.disk_limit.capped_drive.is_none() {
            self.disk_limit.capped_takes = None;
        }
        for m in log {
            self.disk_log(m);
        }
        if self.disk_limit.caps() != had {
            let ping = self.ping_caps();
            self.apply_auto_caps(ping);
        }
        self.apply_disk_order();
    }

    /// D103 part B: with `disk_in_order`, the running torrents on the drive the download is
    /// capped for pick their pieces mostly in order; the others, and all of them once the cap
    /// goes, as before. A torrent whose drive no disk thread has looked up yet is left as it is.
    fn apply_disk_order(&mut self) {
        let target = self.disk_limit.capped_drive.clone().filter(|_| self.settings.disk_in_order);
        if target.is_none() && !self.disk_limit.in_order {
            return;
        }
        self.disk_limit.in_order = target.is_some();
        for id in self.active_ids() {
            let key = match (&target, self.torrent_ref(id).and_then(|t| t.storage.as_ref())) {
                (Some(_), Some(s)) => self.disk.known_drive_key(s),
                _ => None,
            };
            let Some(t) = self.torrent(id) else { continue };
            let window =
                (ORDER_WINDOW_BYTES / u64::from(t.piece_length.max(1))).clamp(4, u64::from(u32::MAX)) as u32;
            let on = key.is_some() && key == target;
            if let Some(p) = t.picker.as_mut() {
                p.set_disk_order(on.then_some(window));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_busy_drive_halves_the_rate_then_lets_it_grow_back() {
        let mut c = Controller::default();
        c.step(false, 10_000_000, None);
        assert_eq!(c.cap, None, "an idle drive caps nothing");
        c.step(true, 10_000_000, None);
        assert_eq!(c.cap, Some(5_000_000));
        // held: the queue drains first
        c.step(true, 5_000_000, None);
        c.step(true, 5_000_000, None);
        assert_eq!(c.cap, Some(5_000_000));
        c.step(true, 5_000_000, None);
        assert_eq!(c.cap, Some(2_500_000));
        c.step(false, 2_500_000, None);
        assert_eq!(c.cap, Some(2_625_001));
        for _ in 0..RELEASE_SECS {
            c.step(false, 2_500_000, None);
        }
        assert_eq!(c.cap, None);
    }

    #[test]
    fn a_drive_behind_caps_the_download_under_its_rate() {
        let mut c = Controller::default();
        c.step(true, 80_000_000, Some(20_000_000));
        assert_eq!(c.cap, Some(18_000_000));
        // held, then set again from the rate measured since
        c.step(true, 18_000_000, Some(10_000_000));
        c.step(true, 18_000_000, Some(10_000_000));
        assert_eq!(c.cap, Some(18_000_000));
        c.step(true, 18_000_000, Some(10_000_000));
        assert_eq!(c.cap, Some(9_000_000));
        // caught up: grows back
        c.step(false, 9_000_000, Some(10_000_000));
        assert_eq!(c.cap, Some(9_450_001));
        // a cap cut far under what the drive turns out to take goes straight up to it
        let mut c = Controller { cap: Some(MIN_CAP), ..Controller::default() };
        c.step(false, 50_000, Some(30_000_000));
        assert_eq!(c.cap, Some(27_000_000));
    }

    #[test]
    fn caps_stop_at_the_floor() {
        let mut c = Controller::default();
        for _ in 0..40 {
            c.step(true, 60_000, None);
        }
        assert_eq!(c.cap, Some(MIN_CAP));
    }

    /// A cap near `u32::MAX` grows without overflowing (a sync of data written back already
    /// can measure a drive at GB/s).
    #[test]
    fn a_huge_cap_grows_without_overflow() {
        let mut c = Controller { cap: Some(u32::MAX - 10), hold: 0, quiet: 0 };
        c.step(false, 0, Some(u32::MAX));
        assert_eq!(c.cap, Some(u32::MAX));
    }
}
