//! Writing at the disk's pace (D103, `docs/DISKIO.md`): what the disk threads write to a drive
//! is synced to it in batches by a thread of the drive's own, so the system's cache never holds
//! more than a few seconds of the drive's writing. A writer that finds two batches waiting
//! waits too. The batches' times give the rate the drive really takes, which the engine caps the
//! download at while the drive is behind (`engine/disk_limit.rs`).
//!
//! Without it a memory card took gigabytes into the cache at the network's speed, then wrote
//! them back in the order they came, which is random, at a few MB/s, while every write waited
//! for minutes (measured in DISKIO.md).

use std::fs::File;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

/// The first batch, before the drive's rate is known.
const FIRST_BATCH: u64 = 16 << 20;
/// Batches hold about this long of the drive's writing ...
const BATCH_TIME: f64 = 1.0;
/// ... within these sizes. Larger batches let the system sort more writes into order.
const MIN_BATCH: u64 = 8 << 20;
const MAX_BATCH: u64 = 256 << 20;
/// Written data waits at most this long for its batch to fill.
const BATCH_WAIT: Duration = Duration::from_secs(1);
/// A writer waits while this many batches are written and not synced.
const BACKLOG_BATCHES: u64 = 2;
/// A writer waits at most this long at a time, then looks again (a sync that never ends must
/// not stop the disk thread for good).
const WRITER_WAIT: Duration = Duration::from_secs(1);
/// The syncing thread ends after this long without writes (made again by the next write).
const IDLE_EXIT: Duration = Duration::from_secs(30);
/// A sync that starts within this of the one before it had its batch waiting: the drive was
/// behind, so the time between them is its rate.
const BACKLOGGED: Duration = Duration::from_millis(50);
/// Files with less than this in a batch are not synced: a few bytes say nothing about the
/// drive's pace, and thousands of tiny files would each cost a sync (a journal commit on Linux
/// with `fdatasync`, the drive's own cache on Windows).
const MIN_SYNC_BYTES: u64 = 256 << 10;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A drive's pacing; shared by its disk threads and its syncing thread.
#[derive(Default)]
pub(crate) struct Pace {
    state: Mutex<State>,
    /// Wakes the syncing thread (a batch is full) and writers (a sync ended).
    changed: Condvar,
}

#[derive(Default)]
struct State {
    /// Files written since the last sync started, with the bytes counted for each. Weak: the
    /// file pool owns the handles, so a file it closes (to rename it, D77; or past its limit)
    /// is not held open here, and is not synced.
    files: Vec<(Weak<File>, u64)>,
    /// Each open file's end as far as known (by handle): a write past it makes the file
    /// system fill the gap first on FAT, exFAT and NTFS without sparse files, so the gap is
    /// counted as written. Where the gap is a hole it is counted all the same: a rate taken
    /// too high only lets the writers' wait (the backlog) do the limiting.
    ends: Vec<(usize, u64)>,
    /// Bytes written since the last sync started, and when the first of them was.
    pending: u64,
    first_at: Option<Instant>,
    /// Bytes the running sync covers.
    syncing: u64,
    /// The batch size now; 0 until the first write.
    batch: u64,
    /// The drive's rate, bytes a second, from syncs it was behind for (a moving average).
    rate: Option<f64>,
    /// The syncing thread runs.
    running: bool,
    /// Since the engine last asked: a writer waited, or a batch was waiting when a sync ended.
    behind: bool,
    last_end: Option<Instant>,
}

/// What the engine reads once a second ([`Pace::poll`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PaceState {
    /// The drive fell behind since the last poll.
    pub behind: bool,
    /// The rate it takes, bytes a second, once measured.
    pub rate: Option<u64>,
}

impl Pace {
    /// `bytes` were written to `file` at `offset`. Starts the syncing thread if it is not
    /// running; waits while the drive has [`BACKLOG_BATCHES`] batches to write.
    pub fn wrote(self: &Arc<Pace>, file: &Arc<File>, offset: u64, bytes: u64) {
        let key = Arc::as_ptr(file) as usize;
        let end = offset + bytes;
        let known = lock(&self.state).ends.iter().find(|(k, _)| *k == key).map(|e| e.1);
        // a handle seen first: its length before this write is not known, so a write that
        // ends the file now is taken to have extended it from the start
        let before = match known {
            Some(e) => e,
            None => match file.metadata() {
                Ok(m) if m.len() > end => m.len(),
                _ => 0,
            },
        };
        let bytes = bytes.max(end.saturating_sub(before));
        let mut st = lock(&self.state);
        match st.ends.iter_mut().find(|(k, _)| *k == key) {
            Some(e) => e.1 = e.1.max(end),
            None => st.ends.push((key, before.max(end))),
        }
        if st.batch == 0 {
            st.batch = FIRST_BATCH;
        }
        match st.files.iter_mut().find(|(f, _)| f.as_ptr() == Arc::as_ptr(file)) {
            Some(e) => e.1 += bytes,
            None => st.files.push((Arc::downgrade(file), bytes)),
        }
        st.pending += bytes;
        // the first bytes of a batch start its one-second wait: the syncing thread may be
        // asleep for its idle time
        let first = st.first_at.is_none();
        st.first_at.get_or_insert_with(Instant::now);
        if !st.running {
            st.running = true;
            let pace = self.clone();
            let spawned = std::thread::Builder::new().name("lt-sync".into()).spawn(move || pace.run());
            if spawned.is_err() {
                // no thread: written as before, unpaced
                st.running = false;
                st.files.clear();
                st.pending = 0;
                st.first_at = None;
                return;
            }
        }
        if first || st.pending >= st.batch {
            self.changed.notify_all();
        }
        while st.running && st.pending + st.syncing > BACKLOG_BATCHES * st.batch {
            st.behind = true;
            st = self.changed.wait_timeout(st, WRITER_WAIT).unwrap_or_else(|e| e.into_inner()).0;
        }
    }

    /// Whether the drive fell behind since the last call, and its rate.
    pub fn poll(&self) -> PaceState {
        let mut st = lock(&self.state);
        let behind = std::mem::take(&mut st.behind) || st.pending + st.syncing > st.batch.max(1);
        PaceState { behind, rate: st.rate.map(|r| r as u64) }
    }

    /// The syncing thread: a batch at a time, until the drive has been idle a while.
    fn run(self: Arc<Pace>) {
        let mut st = lock(&self.state);
        loop {
            // a full batch, or one that waited long enough
            let due = st.first_at.map(|t| t + BATCH_WAIT);
            if st.pending < st.batch {
                let now = Instant::now();
                match due {
                    Some(due) if due > now => {
                        st = self.changed.wait_timeout(st, due - now).unwrap_or_else(|e| e.into_inner()).0;
                        continue;
                    }
                    Some(_) => {}
                    None => {
                        let (s, timeout) =
                            self.changed.wait_timeout(st, IDLE_EXIT).unwrap_or_else(|e| e.into_inner());
                        st = s;
                        if timeout.timed_out() && st.pending == 0 {
                            st.running = false;
                            st.last_end = None;
                            return;
                        }
                        continue;
                    }
                }
            }
            let files = std::mem::take(&mut st.files);
            // handles closed since may be reused: their ends are learned again
            st.ends.retain(|(k, _)| files.iter().any(|(f, _)| f.as_ptr() as usize == *k));
            let bytes = std::mem::take(&mut st.pending);
            st.first_at = None;
            st.syncing = bytes;
            let waited = st.last_end.is_some_and(|t| t.elapsed() < BACKLOGGED);
            let since = st.last_end;
            drop(st);

            let start = Instant::now();
            for (f, n) in &files {
                if *n >= MIN_SYNC_BYTES {
                    if let Some(f) = f.upgrade() {
                        // a failure is the next write's to report
                        let _ = sync(&f);
                    }
                }
            }
            drop(files);
            let end = Instant::now();

            st = lock(&self.state);
            st.syncing = 0;
            // behind: the batch was waiting, so the drive wrote `bytes` since the last sync ended;
            // otherwise the sync's own time is all we know, which may be short (the system wrote
            // some of it already): only a rate above the one known is taken from it
            let took = match since.filter(|_| waited) {
                Some(t) => end.duration_since(t),
                None => end.duration_since(start),
            };
            let sample = bytes as f64 / took.as_secs_f64().max(0.001);
            st.rate = Some(match st.rate {
                Some(r) if waited => r * 0.7 + sample * 0.3,
                Some(r) => r.max(sample.min(r * 2.0)),
                None => sample,
            });
            if waited {
                st.behind = true;
            }
            let rate = st.rate.unwrap_or(0.0);
            st.batch = ((rate * BATCH_TIME) as u64).clamp(MIN_BATCH, MAX_BATCH);
            st.last_end = Some(end);
            self.changed.notify_all();
        }
    }
}

/// Writes `file`'s data to the drive and waits for it (not the drive's own cache, nor the file
/// system's journal: neither is what fills here). `sync_file_range`, which `fdatasync` would
/// follow with a journal commit per file.
#[cfg(target_os = "linux")]
fn sync(file: &File) -> std::io::Result<()> {
    use std::os::fd::AsRawFd;
    const WAIT_BEFORE: std::ffi::c_uint = 1;
    const WRITE: std::ffi::c_uint = 2;
    const WAIT_AFTER: std::ffi::c_uint = 4;
    unsafe extern "C" {
        fn sync_file_range(
            fd: std::ffi::c_int,
            offset: i64,
            nbytes: i64,
            flags: std::ffi::c_uint,
        ) -> std::ffi::c_int;
    }
    // SAFETY: an open descriptor; offset 0 and length 0 mean the whole file.
    let r = unsafe { sync_file_range(file.as_raw_fd(), 0, 0, WAIT_BEFORE | WRITE | WAIT_AFTER) };
    if r == 0 { Ok(()) } else { Err(std::io::Error::last_os_error()) }
}

/// `fsync`: `std`'s `sync_data` on Apple is `F_FULLFSYNC`, which empties the drive's own cache
/// as well and costs far more.
#[cfg(all(unix, not(target_os = "linux")))]
fn sync(file: &File) -> std::io::Result<()> {
    use std::os::fd::AsRawFd;
    unsafe extern "C" {
        fn fsync(fd: std::ffi::c_int) -> std::ffi::c_int;
    }
    // SAFETY: an open descriptor.
    if unsafe { fsync(file.as_raw_fd()) } == 0 { Ok(()) } else { Err(std::io::Error::last_os_error()) }
}

/// `FlushFileBuffers`.
#[cfg(not(unix))]
fn sync(file: &File) -> std::io::Result<()> {
    file.sync_data()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str) -> (std::path::PathBuf, Arc<File>) {
        let dir = std::env::temp_dir().join(format!("rp-pace-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join("f"))
            .unwrap();
        (dir, Arc::new(f))
    }

    #[test]
    fn writes_are_synced_in_batches_and_the_rate_is_measured() {
        let (dir, f) = temp_file("batches");
        let pace = Arc::new(Pace::default());
        let block = vec![7u8; 1 << 20];
        for i in 0..40u64 {
            crate::disk::file_pool::write_at(&f, &block, i << 20).unwrap();
            pace.wrote(&f, i << 20, 1 << 20);
        }
        // the syncing thread takes the full batches; the rest goes within a second
        let deadline = Instant::now() + Duration::from_secs(20);
        while {
            let st = lock(&pace.state);
            st.pending + st.syncing > 0
        } {
            assert!(Instant::now() < deadline, "not synced");
            std::thread::sleep(Duration::from_millis(20));
        }
        let st = pace.poll();
        assert!(st.rate.is_some_and(|r| r > 0), "{st:?}");
        assert!(lock(&pace.state).batch >= MIN_BATCH);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A sync so fast that the batch grows to its largest: the next, smaller batch still goes
    /// within about a second (the syncing thread was asleep for its idle time and missed it).
    #[test]
    fn a_small_batch_after_a_fast_sync_goes_within_a_second() {
        let (dir, f) = temp_file("small");
        let pace = Arc::new(Pace::default());
        crate::disk::file_pool::write_at(&f, &[1; 4096], 0).unwrap();
        pace.wrote(&f, 0, 4096);
        // the first batch synced, its size now the largest
        let deadline = Instant::now() + Duration::from_secs(5);
        while lock(&pace.state).last_end.is_none() {
            assert!(Instant::now() < deadline, "first batch not synced");
            std::thread::sleep(Duration::from_millis(10));
        }
        lock(&pace.state).batch = MAX_BATCH;
        std::thread::sleep(Duration::from_millis(100));
        crate::disk::file_pool::write_at(&f, &[1; 4096], 4096).unwrap();
        pace.wrote(&f, 4096, 4096);
        let deadline = Instant::now() + Duration::from_secs(5);
        while lock(&pace.state).pending > 0 {
            assert!(Instant::now() < deadline, "the second batch waited for the idle time");
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_write_past_the_end_counts_the_gap() {
        let (dir, f) = temp_file("gap");
        let pace = Arc::new(Pace::default());
        lock(&pace.state).running = true; // no syncing thread: the counts stay
        crate::disk::file_pool::write_at(&f, &[1; 10], 1000).unwrap();
        pace.wrote(&f, 1000, 10);
        assert_eq!(lock(&pace.state).pending, 1010, "a new file is filled up to the write");
        pace.wrote(&f, 500, 10);
        assert_eq!(lock(&pace.state).pending, 1020, "inside: just the write");
        pace.wrote(&f, 5000, 10);
        assert_eq!(lock(&pace.state).pending, 1020 + 4000, "the gap from the end");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A file the pool has closed is not held open by its batch, nor synced.
    #[test]
    fn a_closed_file_is_not_held_open() {
        let (dir, f) = temp_file("closed");
        let pace = Arc::new(Pace::default());
        lock(&pace.state).running = true; // no syncing thread: the batch stays
        pace.wrote(&f, 0, 1 << 20);
        let weak = Arc::downgrade(&f);
        drop(f);
        assert!(weak.upgrade().is_none(), "only the pool held it");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_writer_waits_while_two_batches_are_unsynced() {
        let pace = Arc::new(Pace::default());
        // a syncing thread that does not come: the state as if it were stuck in a sync
        {
            let mut st = lock(&pace.state);
            st.running = true;
            st.batch = MIN_BATCH;
            st.syncing = 2 * MIN_BATCH;
        }
        let (dir, f) = temp_file("waits");
        let p = pace.clone();
        let writer = std::thread::spawn(move || p.wrote(&f, 0, 1));
        std::thread::sleep(Duration::from_millis(100));
        assert!(!writer.is_finished(), "waits for the sync");
        assert!(pace.poll().behind);
        {
            let mut st = lock(&pace.state);
            st.syncing = 0;
        }
        pace.changed.notify_all();
        writer.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
