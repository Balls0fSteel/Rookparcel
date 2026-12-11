//! `download-disk`: the real engine downloading onto the disk to measure.
//!
//! `--seeds` seeding sessions serve one file from the system's temporary folder (a fast disk,
//! warm in the OS cache) over 127.0.0.1; one downloading session saves it into `--dir`. With
//! every seed holding every piece, the downloader picks pieces in random order, so the file is
//! written all over, as in a real swarm. Reported: the time to the finished alert (what the
//! user sees), the time until the data is on the disk (a flush after it), the process CPU time
//! (seeds included), the file's extents and the speed of reading it back from the disk.
//! `--rate` limits the download (MB/s), `--load` adds threads writing another file on the
//! same disk, `--write-cache` runs the downloader with the write hold off, on or both (the order
//! turns each round).

use std::net::SocketAddr;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use rookparcel_core::{
    AddTorrentParams, Alert, Session, SessionParams, TorrentFlags, TorrentSource, TorrentState,
};

use crate::engine::{settings, temp_dir, wait};

pub struct Options {
    pub dir: std::path::PathBuf,
    pub mb: u64,
    pub piece_kib: u64,
    pub seeds: usize,
    pub rate: u64,
    pub load: usize,
    pub rounds: usize,
    /// The downloader's `use_write_cache`, one run each per round.
    pub write_cache: Vec<bool>,
    /// The downloader's `disk_slow_downloads` (D103, writing at the disk's pace; on by default).
    pub pace: bool,
    /// A line a second: the download rate, the bytes done and how long the engine took to
    /// answer a status request.
    pub trace: bool,
    /// Download the pieces in order.
    pub sequential: bool,
    /// The downloader's `disk_in_order` (D103 part B).
    pub in_order: bool,
}

pub fn run(o: &Options) -> ExitCode {
    let src = temp_dir("download-disk-src");
    let torrent = match crate::seed_disk::prepare(&src, o.mb << 20, o.piece_kib << 10) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("{}: {e}", src.display());
            return ExitCode::FAILURE;
        }
    };
    println!("dir={}", o.dir.display());
    println!("size_mb={}", o.mb);
    println!("piece_kib={}", o.piece_kib);
    println!("seeds={}", o.seeds);
    println!("rate={}", o.rate);
    println!("load={}", o.load);
    let mut code = ExitCode::SUCCESS;
    'rounds: for round in 0..o.rounds {
        let n = o.write_cache.len();
        for hold in (0..n).map(|i| o.write_cache[(i + round) % n]) {
            if let Err(e) = run_once(o, &src, &torrent, round, hold) {
                eprintln!("{e}");
                code = ExitCode::FAILURE;
                break 'rounds;
            }
        }
    }
    let _ = std::fs::remove_dir_all(&src);
    code
}

fn run_once(o: &Options, src: &Path, torrent: &[u8], round: usize, hold: bool) -> Result<(), String> {
    let dest = o.dir.join(format!("lt-swarm-download-disk-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dest);
    std::fs::create_dir_all(&dest).map_err(|e| format!("{}: {e}", dest.display()))?;

    let mut ports = Vec::new();
    let mut seeds = Vec::new();
    for _ in 0..o.seeds {
        let s = Session::start(SessionParams { settings: settings(), state_dir: None, ..Default::default() })
            .map_err(|e| e.to_string())?;
        let h = s.handle();
        let port = wait(&h, Duration::from_secs(5), |a| match a {
            Alert::ListenSucceeded { address, .. } => Some(address.port()),
            _ => None,
        })
        .ok_or("a seed is not listening")?;
        let mut p =
            AddTorrentParams::new(TorrentSource::TorrentFile(torrent.to_vec()), src.to_string_lossy());
        p.flags = TorrentFlags::SEED_MODE;
        h.add_torrent(p);
        let id = wait(&h, Duration::from_secs(5), |a| match a {
            Alert::TorrentAdded { id, .. } => Some(*id),
            _ => None,
        })
        .ok_or("a seed did not add the torrent")?;
        wait(&h, Duration::from_secs(60), |a| match a {
            Alert::StateUpdate(v) => {
                v.iter().find(|s| s.id == id && s.state == TorrentState::Seeding).map(|_| ())
            }
            _ => None,
        })
        .ok_or("a seed is not seeding")?;
        ports.push(port);
        seeds.push(s);
    }

    let mut ls = settings();
    ls.use_write_cache = hold;
    ls.disk_slow_downloads = o.pace;
    ls.disk_in_order = o.in_order;
    if o.rate > 0 {
        ls.download_rate_limit = (o.rate * 1_000_000).min(u64::from(u32::MAX)) as u32;
    }
    let l = Session::start(SessionParams { settings: ls, state_dir: None, ..Default::default() })
        .map_err(|e| e.to_string())?;
    let lh = l.handle();
    let mut p = AddTorrentParams::new(TorrentSource::TorrentFile(torrent.to_vec()), dest.to_string_lossy());
    p.flags = if o.sequential { TorrentFlags::SEQUENTIAL_DOWNLOAD } else { TorrentFlags::empty() };
    lh.add_torrent(p);
    let id = wait(&lh, Duration::from_secs(5), |a| match a {
        Alert::TorrentAdded { id, .. } => Some(*id),
        _ => None,
    })
    .ok_or("the downloader did not add the torrent")?;

    let stop = Arc::new(AtomicBool::new(false));
    let loaded = Arc::new(AtomicU64::new(0));
    let load: Vec<_> = (0..o.load)
        .map(|i| {
            let (p, stop, loaded) =
                (o.dir.join(format!("lt-swarm-download-load{i}.bin")), stop.clone(), loaded.clone());
            std::thread::spawn(move || crate::write_disk::load_thread(&p, &stop, &loaded))
        })
        .collect();

    let cpu0 = crate::write_disk::cpu_seconds();
    let t0 = Instant::now();
    for port in &ports {
        lh.torrent(id).connect_peer(SocketAddr::from(([127, 0, 0, 1], *port)));
    }
    let deadline = t0 + Duration::from_secs(3600);
    let mut alerts = Vec::new();
    let mut done = false;
    let mut next = t0 + Duration::from_secs(5);
    let mut asked: Option<Instant> = None;
    let mut next_ask = t0;
    let mut slowest_answer = Duration::ZERO;
    while !done && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
        if o.trace && asked.is_none() && Instant::now() >= next_ask {
            lh.post_torrent_updates();
            asked = Some(Instant::now());
            next_ask += Duration::from_secs(1);
        }
        lh.pop_alerts(&mut alerts);
        done = alerts.iter().any(|a| matches!(a, Alert::TorrentFinished { id: i } if *i == id));
        for a in &alerts {
            match a {
                Alert::StateUpdate(v) if o.trace => {
                    let answer = asked.take().map_or(Duration::ZERO, |t| t.elapsed());
                    slowest_answer = slowest_answer.max(answer);
                    if let Some(s) = v.iter().find(|s| s.id == id) {
                        println!(
                            "trace t={:.0} dl_mb_s={:.1} done_mb={} peers={} answer_ms={}",
                            t0.elapsed().as_secs_f64(),
                            f64::from(s.download_payload_rate) / 1e6,
                            s.total_payload_download >> 20,
                            s.num_peers,
                            answer.as_millis()
                        );
                    }
                }
                Alert::Log { message, .. } if o.trace && message.starts_with("Disk I/O") => {
                    println!("trace t={:.0} log {message}", t0.elapsed().as_secs_f64());
                }
                _ => {}
            }
        }
        if Instant::now() >= next {
            next += Duration::from_secs(5);
            eprint!("\r{:>4} s ", t0.elapsed().as_secs());
        }
    }
    eprintln!();
    if !done {
        return Err("the download did not finish within an hour".into());
    }
    let finished_s = t0.elapsed().as_secs_f64();
    let cpu_finished = crate::write_disk::cpu_seconds() - cpu0;
    let file = dest.join(crate::seed_disk::NAME);
    std::fs::OpenOptions::new()
        .write(true)
        .open(&file)
        .and_then(|f| f.sync_all())
        .map_err(|e| format!("flush: {e}"))?;
    let durable_s = t0.elapsed().as_secs_f64();
    stop.store(true, Ordering::Relaxed);
    for t in load {
        let _ = t.join();
    }
    let load_mb_s = loaded.load(Ordering::Relaxed) as f64 / durable_s / 1e6;
    for i in 0..o.load {
        let _ = std::fs::remove_file(o.dir.join(format!("lt-swarm-download-load{i}.bin")));
    }
    l.shutdown();
    for s in seeds {
        s.shutdown();
    }
    let extents = crate::write_disk::count_extents(&file);
    let read_mb_s = crate::write_disk::read_back(&file, o.mb << 20).map_err(|e| format!("read back: {e}"))?;
    let _ = std::fs::remove_dir_all(&dest);

    let mb = o.mb as f64 * 1.048576;
    let t = format!("{}_r{round}", if hold { "hold" } else { "nohold" });
    println!("{t}_finished_s={finished_s:.2}");
    println!("{t}_finished_mb_s={:.1}", mb / finished_s);
    println!("{t}_durable_s={durable_s:.2}");
    println!("{t}_durable_mb_s={:.1}", mb / durable_s);
    println!("{t}_cpu_s={cpu_finished:.2}");
    println!("{t}_extents={}", extents.map_or("?".into(), |e| e.to_string()));
    println!("{t}_read_mb_s={read_mb_s:.1}");
    if o.load > 0 {
        println!("{t}_load_mb_s={load_mb_s:.1}");
    }
    if o.trace {
        println!("{t}_slowest_answer_ms={}", slowest_answer.as_millis());
    }
    eprintln!(
        "{t}: finished {finished_s:.1} s ({:.1} MB/s), durable {durable_s:.1} s ({:.1} MB/s), CPU {cpu_finished:.1} s, extents {}, read back {read_mb_s:.1} MB/s",
        mb / finished_s,
        mb / durable_s,
        extents.map_or("?".into(), |e| e.to_string())
    );
    Ok(())
}
