//! `write-disk`: what a write cache would change for downloads, without the network.
//!
//! The engine writes every 16 KiB block with its own `pwrite` as it arrives (the OS's file
//! cache in between); a write cache would hold a piece's blocks and write the piece with one
//! call. This replays a download's write pattern both ways into one file in `--dir` (put it on
//! the disk to measure): `--inflight` pieces are downloaded at once, in random piece order, each
//! piece's blocks in order, the pieces' blocks interleaved at random as several peers' would be.
//! Blocks go to `--threads` writer threads by `piece % threads`, as the engine's disk threads.
//!
//! Modes (`--modes`, comma separated):
//! * `block`: one write per 16 KiB block, as the engine does today.
//! * `piece`: the blocks are kept until the piece is complete, then written with one call.
//! * `piece-wt` (Windows): as `piece`, on a handle opened with `FILE_FLAG_WRITE_THROUGH`.
//! * `piece-lt21` (Windows): libtorrent 2.1's default `write_through` on Windows: as
//!   `piece-wt`, and `FlushFileBuffers` after each write (its `sync_file`).
//! * `piece-nb` (Windows): as `piece`, unbuffered (`FILE_FLAG_NO_BUFFERING`), the
//!   "Disable Windows caching of disk writes" of µTorrent 2.2.1.
//! * `block-alloc`, `piece-alloc`: as `block` / `piece` into a file allocated in full first: on
//!   Windows made that long (not sparse), elsewhere with the engine's `preallocate` (D92).
//!
//! Each run reports: the time until every write returned (what the download sees), the time
//! until the data is on the disk (a flush at the end), the process CPU time, the file's extents
//! (fragments; Windows: `fsutil file queryextents`, Linux: `filefrag`), and the speed of
//! reading the file back sequentially from the disk (what fragmentation costs a later seed or
//! player). The file is sparse on Windows, as the engine's files are.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const BLOCK: usize = 16 << 10;

pub struct Options {
    pub dir: PathBuf,
    pub mb: u64,
    pub piece_kib: u64,
    pub inflight: usize,
    pub threads: usize,
    pub modes: Vec<String>,
    /// Arrival rate in MB/s (0: as fast as the writers take them).
    pub rate: u64,
    /// Threads writing another file on the same disk, as another program would.
    pub load: usize,
    pub rounds: usize,
    pub seed: u64,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            dir: PathBuf::new(),
            mb: 4096,
            piece_kib: 1024,
            inflight: 32,
            threads: 10,
            modes: vec!["block".into(), "piece".into()],
            rate: 0,
            load: 0,
            rounds: 1,
            seed: 1,
        }
    }
}

struct RunResult {
    issue_s: f64,
    durable_s: f64,
    cpu_s: f64,
    writes: u64,
    extents: Option<u64>,
    read_mb_s: f64,
    load_mb_s: f64,
}

pub fn run(o: &Options) -> ExitCode {
    if let Err(e) = std::fs::create_dir_all(&o.dir) {
        eprintln!("{}: {e}", o.dir.display());
        return ExitCode::FAILURE;
    }
    for k in ["dir", "mb", "piece_kib", "inflight", "threads", "rate", "load", "rounds"] {
        let v = match k {
            "dir" => o.dir.display().to_string(),
            "mb" => o.mb.to_string(),
            "piece_kib" => o.piece_kib.to_string(),
            "inflight" => o.inflight.to_string(),
            "threads" => o.threads.to_string(),
            "rate" => o.rate.to_string(),
            "load" => o.load.to_string(),
            _ => o.rounds.to_string(),
        };
        println!("{k}={v}");
    }
    if !cfg!(windows) {
        let unix = |m: &str| matches!(m, "block" | "piece" | "block-alloc" | "piece-alloc");
        if let Some(m) = o.modes.iter().find(|m| !unix(m)) {
            eprintln!("mode {m} is Windows only (block, piece and their -alloc run everywhere)");
            return ExitCode::from(2);
        }
    }
    let mut all: Vec<(String, RunResult)> = Vec::new();
    for round in 0..o.rounds {
        // the order turns each round, so no mode always runs first on a fresh disk
        let n = o.modes.len();
        for mode in (0..n).map(|i| &o.modes[(i + round) % n]) {
            let seed = o.seed + round as u64;
            match run_once(o, mode, seed) {
                Ok(r) => {
                    let t = format!("{mode}_r{round}");
                    println!("{t}_issue_s={:.2}", r.issue_s);
                    println!("{t}_durable_s={:.2}", r.durable_s);
                    println!("{t}_mb_s={:.1}", o.mb as f64 * 1.048576 / r.durable_s);
                    println!("{t}_cpu_s={:.2}", r.cpu_s);
                    println!("{t}_writes={}", r.writes);
                    println!("{t}_extents={}", r.extents.map_or("?".into(), |e| e.to_string()));
                    println!("{t}_read_mb_s={:.1}", r.read_mb_s);
                    if o.load > 0 {
                        println!("{t}_load_mb_s={:.1}", r.load_mb_s);
                    }
                    all.push((mode.clone(), r));
                }
                Err(e) => {
                    eprintln!("{mode}: {e}");
                    return ExitCode::FAILURE;
                }
            }
        }
    }
    println!();
    println!(
        "{:<9} {:>8} {:>9} {:>8} {:>7} {:>9} {:>8} {:>9}{}",
        "mode",
        "issue s",
        "durable s",
        "MB/s",
        "CPU s",
        "writes",
        "extents",
        "read MB/s",
        if o.load > 0 { "   load MB/s" } else { "" }
    );
    for (mode, r) in &all {
        println!(
            "{:<9} {:>8.2} {:>9.2} {:>8.1} {:>7.2} {:>9} {:>8} {:>9.1}{}",
            mode,
            r.issue_s,
            r.durable_s,
            o.mb as f64 * 1.048576 / r.durable_s,
            r.cpu_s,
            r.writes,
            r.extents.map_or("?".into(), |e| e.to_string()),
            r.read_mb_s,
            if o.load > 0 { format!(" {:>11.1}", r.load_mb_s) } else { String::new() },
        );
    }
    ExitCode::SUCCESS
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

enum Msg {
    Block { piece: u32, index: u32 },
    Done,
}

fn run_once(o: &Options, mode: &str, seed: u64) -> Result<RunResult, String> {
    let path = o.dir.join("lt-swarm-write-disk.bin");
    let _ = std::fs::remove_file(&path);
    let size = o.mb << 20;
    let piece = (o.piece_kib << 10) as usize;
    let pieces = size.div_ceil(piece as u64) as u32;
    let file = Arc::new(open_for(mode, &path).map_err(|e| format!("{}: {e}", path.display()))?);
    let t_alloc = Instant::now();
    if mode.ends_with("-alloc") && cfg!(windows) {
        // allocated up front, not sparse (the clusters are reserved; NTFS zero-fills below the
        // valid data length on a write past it)
        file.set_len(size).map_err(|e| format!("allocate: {e}"))?;
    } else if mode.ends_with("-alloc") {
        // the engine's "Pre-allocate all files" (D92): the file system's own call
        let t = Instant::now();
        match rookparcel_core::preallocate(&file, size).map_err(|e| format!("allocate: {e}"))? {
            rookparcel_core::Allocation::Reserved => {
                eprintln!("{mode}: reserved {} MiB in {:.3} s", size >> 20, t.elapsed().as_secs_f64())
            }
            rookparcel_core::Allocation::Unsupported => {
                return Err("this file system cannot pre-allocate".into());
            }
        }
    } else {
        set_sparse(&file);
    }

    // another program on the same disk
    let stop = Arc::new(AtomicBool::new(false));
    let loaded = Arc::new(AtomicU64::new(0));
    let load: Vec<_> = (0..o.load)
        .map(|i| {
            let (p, stop, loaded) =
                (o.dir.join(format!("lt-swarm-write-load{i}.bin")), stop.clone(), loaded.clone());
            std::thread::spawn(move || load_thread(&p, &stop, &loaded))
        })
        .collect();

    let cpu0 = cpu_seconds();
    let t0 = t_alloc;
    let writes = Arc::new(AtomicU64::new(0));
    let mut senders = Vec::new();
    let mut handles = Vec::new();
    for _ in 0..o.threads {
        // a small queue: the producer waits for the writers, as the engine's back-pressure does
        let (tx, rx) = mpsc::sync_channel::<Msg>(256);
        senders.push(tx);
        let (file, writes, mode) = (file.clone(), writes.clone(), mode.to_string());
        handles.push(std::thread::spawn(move || writer(&file, &rx, &mode, piece, size, &writes)));
    }

    // the download: a random piece order, `inflight` pieces at once, their blocks interleaved
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15 ^ seed.wrapping_mul(0xbf58_476d_1ce4_e5b9));
    let mut order: Vec<u32> = (0..pieces).collect();
    for i in (1..order.len()).rev() {
        order.swap(i, rng.below(i + 1));
    }
    let blocks_in = |p: u32| -> u32 {
        let len = (size - p as u64 * piece as u64).min(piece as u64);
        len.div_ceil(BLOCK as u64) as u32
    };
    let mut next_piece = 0usize;
    let mut active: Vec<(u32, u32)> = Vec::new();
    let mut sent_bytes = 0u64;
    loop {
        while active.len() < o.inflight && next_piece < order.len() {
            active.push((order[next_piece], 0));
            next_piece += 1;
        }
        if active.is_empty() {
            break;
        }
        let i = rng.below(active.len());
        let (p, b) = active[i];
        senders[p as usize % o.threads].send(Msg::Block { piece: p, index: b }).map_err(|e| e.to_string())?;
        sent_bytes += BLOCK as u64;
        if b + 1 == blocks_in(p) {
            active.swap_remove(i);
        } else {
            active[i].1 += 1;
        }
        if o.rate > 0 {
            let due = Duration::from_secs_f64(sent_bytes as f64 / (o.rate as f64 * 1e6));
            let el = t0.elapsed();
            if due > el + Duration::from_millis(2) {
                std::thread::sleep(due - el);
            }
        }
    }
    for tx in &senders {
        tx.send(Msg::Done).map_err(|e| e.to_string())?;
    }
    for h in handles {
        h.join().map_err(|_| "a writer panicked")??;
    }
    let issue_s = t0.elapsed().as_secs_f64();
    file.sync_all().map_err(|e| format!("flush: {e}"))?;
    let durable_s = t0.elapsed().as_secs_f64();
    let cpu_s = cpu_seconds() - cpu0;
    stop.store(true, Ordering::Relaxed);
    for t in load {
        let _ = t.join();
    }
    let load_mb_s = loaded.load(Ordering::Relaxed) as f64 / durable_s / 1e6;
    for i in 0..o.load {
        let _ = std::fs::remove_file(o.dir.join(format!("lt-swarm-write-load{i}.bin")));
    }
    drop(file);
    let extents = count_extents(&path);
    let read_mb_s = read_back(&path, size).map_err(|e| format!("read back: {e}"))?;
    let _ = std::fs::remove_file(&path);
    eprintln!(
        "{mode}: issue {issue_s:.1} s, durable {durable_s:.1} s, extents {}, read {read_mb_s:.1} MB/s",
        extents.map_or("?".into(), |e| e.to_string())
    );
    Ok(RunResult {
        issue_s,
        durable_s,
        cpu_s,
        writes: writes.load(Ordering::Relaxed),
        extents,
        read_mb_s,
        load_mb_s,
    })
}

/// Fills a block with bytes that differ per block (nothing compresses or deduplicates them).
fn fill(buf: &mut [u8], piece: u32, index: u32) {
    let mut x = (u64::from(piece) << 32 | u64::from(index)) | 1;
    for chunk in buf.chunks_mut(8) {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        chunk.copy_from_slice(&x.to_le_bytes()[..chunk.len()]);
    }
}

fn writer(
    file: &File,
    rx: &mpsc::Receiver<Msg>,
    mode: &str,
    piece: usize,
    size: u64,
    writes: &AtomicU64,
) -> Result<(), String> {
    let whole = !mode.starts_with("block");
    // piece -> (buffer, blocks received); the buffer is page aligned for unbuffered writes
    let mut pending: std::collections::HashMap<u32, (AlignedBuf, u32)> = std::collections::HashMap::new();
    let mut block = vec![0u8; BLOCK];
    while let Ok(msg) = rx.recv() {
        let Msg::Block { piece: p, index } = msg else { break };
        let start = p as u64 * piece as u64;
        let len = (size - start).min(piece as u64) as usize;
        let blocks = len.div_ceil(BLOCK) as u32;
        let off = index as usize * BLOCK;
        let blen = (len - off).min(BLOCK);
        if !whole {
            fill(&mut block[..blen], p, index);
            write_at(file, &block[..blen], start + off as u64).map_err(|e| e.to_string())?;
            writes.fetch_add(1, Ordering::Relaxed);
            continue;
        }
        let e = pending.entry(p).or_insert_with(|| (AlignedBuf::new(len), 0));
        fill(&mut e.0.as_mut()[off..off + blen], p, index);
        e.1 += 1;
        if e.1 == blocks {
            let (buf, _) = pending.remove(&p).expect("present");
            // unbuffered writes need whole sectors (`--mb` keeps the last piece whole)
            let n = if mode == "piece-nb" { len.next_multiple_of(4096) } else { len };
            write_at(file, &buf.as_ref()[..n], start).map_err(|e| e.to_string())?;
            if mode == "piece-lt21" {
                file.sync_data().map_err(|e| e.to_string())?;
            }
            writes.fetch_add(1, Ordering::Relaxed);
        }
    }
    Ok(())
}

struct AlignedBuf {
    raw: Vec<u8>,
    at: usize,
    len: usize,
}

impl AlignedBuf {
    fn new(len: usize) -> AlignedBuf {
        let cap = len.next_multiple_of(4096);
        let raw = vec![0u8; cap + 4096];
        let at = raw.as_ptr().align_offset(4096);
        AlignedBuf { raw, at, len: cap }
    }
    fn as_mut(&mut self) -> &mut [u8] {
        &mut self.raw[self.at..self.at + self.len]
    }
    fn as_ref(&self) -> &[u8] {
        &self.raw[self.at..self.at + self.len]
    }
}

/// Appends 1 MiB writes to its own file until `stop` (another program writing the disk).
pub(crate) fn load_thread(path: &Path, stop: &AtomicBool, loaded: &AtomicU64) {
    let Ok(f) = File::create(path) else { return };
    let mut buf = vec![0u8; 1 << 20];
    fill(&mut buf, u32::MAX, 0);
    let mut at = 0u64;
    while !stop.load(Ordering::Relaxed) {
        if write_at(&f, &buf, at).is_err() {
            return;
        }
        at += buf.len() as u64;
        loaded.fetch_add(buf.len() as u64, Ordering::Relaxed);
        // keep it to the disk, not the cache: flush every 64 MiB
        if at % (64 << 20) == 0 {
            let _ = f.sync_data();
        }
    }
}

/// Reads the file sequentially in 1 MiB steps, past the OS cache: MB/s.
pub(crate) fn read_back(path: &Path, size: u64) -> std::io::Result<f64> {
    const CHUNK: usize = 1 << 20;
    let f = open_uncached(path)?;
    let mut buf = AlignedBuf::new(CHUNK);
    let t = Instant::now();
    let mut at = 0u64;
    while at < size {
        let n = read_at(&f, buf.as_mut(), at)?;
        if n == 0 {
            break;
        }
        at += n as u64;
    }
    Ok(at as f64 / t.elapsed().as_secs_f64() / 1e6)
}

#[cfg(windows)]
mod os {
    use super::*;
    use std::os::windows::fs::{FileExt, OpenOptionsExt};

    pub const FILE_FLAG_NO_BUFFERING: u32 = 0x2000_0000;
    pub const FILE_FLAG_WRITE_THROUGH: u32 = 0x8000_0000;

    pub fn open_for(mode: &str, path: &Path) -> std::io::Result<File> {
        let flags = match mode {
            "piece-wt" | "piece-lt21" => FILE_FLAG_WRITE_THROUGH,
            "piece-nb" => FILE_FLAG_NO_BUFFERING | FILE_FLAG_WRITE_THROUGH,
            _ => 0,
        };
        std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .custom_flags(flags)
            .open(path)
    }

    pub fn open_uncached(path: &Path) -> std::io::Result<File> {
        std::fs::OpenOptions::new().read(true).custom_flags(FILE_FLAG_NO_BUFFERING).open(path)
    }

    pub fn write_at(f: &File, mut buf: &[u8], mut at: u64) -> std::io::Result<()> {
        while !buf.is_empty() {
            let n = f.seek_write(buf, at)?;
            buf = &buf[n..];
            at += n as u64;
        }
        Ok(())
    }

    pub fn read_at(f: &File, buf: &mut [u8], at: u64) -> std::io::Result<usize> {
        f.seek_read(buf, at)
    }

    pub fn set_sparse(f: &File) {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::IO::DeviceIoControl;
        const FSCTL_SET_SPARSE: u32 = 0x0009_00c4;
        let mut ret = 0u32;
        // SAFETY: a valid handle; no buffers.
        unsafe {
            DeviceIoControl(
                f.as_raw_handle() as _,
                FSCTL_SET_SPARSE,
                std::ptr::null(),
                0,
                std::ptr::null_mut(),
                0,
                &mut ret,
                std::ptr::null_mut(),
            );
        }
    }

    pub fn count_extents(path: &Path) -> Option<u64> {
        let out =
            std::process::Command::new("fsutil").args(["file", "queryextents"]).arg(path).output().ok()?;
        let text = String::from_utf8_lossy(&out.stdout);
        // one line per allocated extent; sparse holes would say "LCN: 0xffffffffffffffff"
        Some(text.lines().filter(|l| l.contains("LCN:") && !l.contains("0xffffffffffffffff")).count() as u64)
    }

    pub fn cpu_seconds() -> f64 {
        use windows_sys::Win32::Foundation::FILETIME;
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
        let z = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let (mut c, mut e, mut k, mut u) = (z, z, z, z);
        // SAFETY: the current process's pseudo-handle and valid out pointers.
        unsafe { GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u) };
        let t = |f: FILETIME| (u64::from(f.dwHighDateTime) << 32 | u64::from(f.dwLowDateTime)) as f64 / 1e7;
        t(k) + t(u)
    }
}

#[cfg(not(windows))]
mod os {
    use super::*;
    use std::os::unix::fs::FileExt;

    pub fn open_for(_mode: &str, path: &Path) -> std::io::Result<File> {
        std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(true).open(path)
    }

    pub fn open_uncached(path: &Path) -> std::io::Result<File> {
        let f = File::open(path)?;
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        {
            use std::os::fd::AsRawFd;
            unsafe extern "C" {
                fn posix_fadvise(fd: i32, offset: i64, len: i64, advice: i32) -> i32;
            }
            // SAFETY: a valid descriptor; drops clean cached pages only.
            unsafe { posix_fadvise(f.as_raw_fd(), 0, 0, 4) };
        }
        Ok(f)
    }

    pub fn write_at(f: &File, buf: &[u8], at: u64) -> std::io::Result<()> {
        f.write_all_at(buf, at)
    }

    pub fn read_at(f: &File, buf: &mut [u8], at: u64) -> std::io::Result<usize> {
        f.read_at(buf, at)
    }

    pub fn set_sparse(_f: &File) {}

    pub fn count_extents(path: &Path) -> Option<u64> {
        let out = std::process::Command::new("filefrag").arg(path).output().ok()?;
        let text = String::from_utf8_lossy(&out.stdout);
        // "<path>: N extents found"
        text.split(": ").last()?.split_whitespace().next()?.parse().ok()
    }

    pub fn cpu_seconds() -> f64 {
        // `suseconds_t` is 32 bits on macOS (then padded), `long` elsewhere
        #[cfg(target_os = "macos")]
        type Usec = i32;
        #[cfg(not(target_os = "macos"))]
        type Usec = i64;
        #[repr(C)]
        #[derive(Clone, Copy)]
        struct Timeval {
            sec: i64,
            usec: Usec,
        }
        #[repr(C)]
        struct Rusage {
            utime: Timeval,
            stime: Timeval,
            rest: [i64; 14],
        }
        unsafe extern "C" {
            fn getrusage(who: i32, usage: *mut Rusage) -> i32;
        }
        let mut r =
            Rusage { utime: Timeval { sec: 0, usec: 0 }, stime: Timeval { sec: 0, usec: 0 }, rest: [0; 14] };
        // SAFETY: RUSAGE_SELF and a buffer of struct rusage's size.
        unsafe { getrusage(0, &mut r) };
        let t = |v: &Timeval| v.sec as f64 + v.usec as f64 / 1e6;
        t(&r.utime) + t(&r.stime)
    }
}

pub(crate) use os::{count_extents, cpu_seconds};
use os::{open_for, open_uncached, read_at, set_sparse, write_at};
