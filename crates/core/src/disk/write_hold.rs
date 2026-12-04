// Not in libtorrent 2.0.11, whose disk backends write every block as it comes (mmap: into the
// mapped page; posix: one pwrite each). Modelled on libtorrent 2.1's pread disk cache
// (`disk_cache.cpp`: a piece's blocks wait in memory, hashed as they arrive in order, and the
// complete, hashed piece is flushed first, a run of adjacent blocks per write call) and on
// libtorrent 1.2's write cache (`cache_expiry`: blocks no one touched for a while are written
// out). Changes: a block counts as written as soon as it is held, so the engine's
// `max_queued_disk_bytes` back-pressure only covers blocks not yet taken by a disk thread, and
// this budget bounds the rest (when it is exceeded, the thread that took a block writes its
// pieces with the most held bytes until it is back under 7/8 of it); a piece is always written
// before its hash verdict is reported, so every piece the engine has is in the files (smart ban
// and peers read it from there); stops, moves, renames, priority changes and shutdown write the
// storage's held blocks first; libtorrent 2.1 writes through the OS cache only on non-Windows
// systems (`write_through` with a flush after each write is its Windows default), this writes
// through the OS cache everywhere (on a USB hard disk, 2.1's way left a 4 GiB file in one
// fragment per piece and read back at 63 MB/s against 114: `lt-swarm write-disk`, DISKIO.md).

//! The write hold: a piece's downloaded blocks wait in memory until the piece is complete and
//! are then written with one call per run of adjacent blocks. Blocks written as they come, one
//! piece among many downloading at once, put a slowly downloaded file all over a hard disk.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

/// Blocks no new block of their piece has joined for this long are written out (µTorrent's
/// "Write out untouched blocks every 2 minutes"; libtorrent 1.2's `cache_expiry` default).
pub(crate) const HOLD_EXPIRY: Duration = Duration::from_secs(120);

/// The budget, shared by the disk threads and set by the network thread.
#[derive(Default)]
pub(crate) struct HoldLimits {
    /// Bytes all threads may hold together; 0 turns the hold off.
    limit: AtomicUsize,
    /// Bytes held now, by all threads.
    held: AtomicUsize,
}

impl HoldLimits {
    pub fn set(&self, limit: usize) {
        self.limit.store(limit, Ordering::Relaxed);
    }

    pub fn enabled(&self) -> bool {
        self.limit.load(Ordering::Relaxed) > 0
    }

    pub fn add(&self, n: usize) {
        self.held.fetch_add(n, Ordering::Relaxed);
    }

    pub fn sub(&self, n: usize) {
        self.held.fetch_sub(n, Ordering::Relaxed);
    }

    pub fn held(&self) -> usize {
        self.held.load(Ordering::Relaxed)
    }

    /// Over the budget: the thread that just held a block writes some of its own out.
    pub fn over(&self) -> bool {
        self.held() > self.limit.load(Ordering::Relaxed)
    }

    /// Where writing out stops: 7/8 of the budget (libtorrent 2.1's flush watermarks are 7/8
    /// and 3/4 of its cache), so one more block does not set off another write at once.
    pub fn relieved(&self) -> bool {
        self.held() <= self.limit.load(Ordering::Relaxed) / 8 * 7
    }
}
