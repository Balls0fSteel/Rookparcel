//! D83: a check that hashes the files continues where an earlier one stopped. The engine is
//! driven by hand on its own thread with the real disk threads, so the checks run on real files.

use super::*;
use crate::disk::tests::{make_torrent, temp_dir};
use crate::disk::{Checkpoint, FileStamp};
use crate::session::Session;

const PIECE: u32 = 16 * 1024;
const FILES: &[(&str, usize)] = &[("a.bin", 200_000), ("b.bin", 70_000)];

/// Runs `body` on an engine with `FILES` on disk, added stopped.
fn with_engine(name: &str, body: impl FnOnce(&mut Engine, TorrentId, &std::path::Path) + Send + 'static) {
    let (torrent, contents) = make_torrent(FILES, PIECE);
    let dir = temp_dir(name);
    std::fs::create_dir_all(dir.join("test")).unwrap();
    for ((name, _), data) in FILES.iter().zip(&contents) {
        std::fs::write(dir.join("test").join(name), data).unwrap();
    }
    let settings = Settings {
        listen_interfaces: "127.0.0.1:0".into(),
        enable_dht: false,
        enable_lsd: false,
        enable_upnp: false,
        enable_natpmp: false,
        ..Settings::default()
    };
    let (done_tx, done_rx) = mpsc::channel();
    let save_path = dir.to_string_lossy().into_owned();
    let files = dir.join("test");
    let session = Session::spawn(settings, Box::new(|| {}), move |rx, shared, settings| {
        let poll = Poll::new().unwrap();
        let waker = Arc::new(Waker::new(poll.registry(), WAKER_TOKEN).unwrap());
        let mut e = Engine::new(poll, waker, rx, shared, settings);
        let mut p = crate::params::AddTorrentParams::new(
            crate::params::TorrentSource::TorrentFile(torrent),
            save_path,
        );
        p.flags = TorrentFlags::PAUSED;
        e.add_torrent(p);
        let id = e
            .out
            .iter()
            .find_map(|a| match a {
                Alert::TorrentAdded { id, .. } => Some(*id),
                _ => None,
            })
            .expect("added");
        body(&mut e, id, &files);
        done_tx.send(()).unwrap();
    });
    let finished = done_rx.recv_timeout(Duration::from_secs(60));
    drop(session);
    let _ = std::fs::remove_dir_all(dir);
    finished.expect("the engine thread ran (a panic there is printed above)");
}

/// The completions of the running check, up to its result; the Logger lines it sent.
fn run_check(e: &mut Engine, id: TorrentId) -> Vec<String> {
    e.out.clear();
    let deadline = Instant::now() + Duration::from_secs(30);
    while e.torrent(id).unwrap().checking {
        assert!(Instant::now() < deadline, "the check did not finish");
        if let Ok(c) = e.disk_rx.recv_timeout(Duration::from_millis(100)) {
            e.on_disk(c);
        }
    }
    e.out
        .iter()
        .filter_map(|a| match a {
            Alert::Log { message, .. } => Some(message.clone()),
            _ => None,
        })
        .collect()
}

/// The first `n` pieces hashed and passed, as a check of the files on disk would leave them.
fn first_pieces(files: &std::path::Path, n: usize) -> Checkpoint {
    let num_pieces = FILES.iter().map(|f| f.1).sum::<usize>().div_ceil(PIECE as usize) as u32;
    let mut cp = Checkpoint::new(num_pieces, FILES.len());
    for p in 0..n {
        cp.done.set(p, true);
        cp.have.set(p, true);
    }
    // pieces 0 to 11 (196,608 bytes) are all in a.bin; piece 12 reaches into b.bin
    cp.stamps[0] = Some(FileStamp::of(&files.join("a.bin")));
    if n > 12 {
        cp.stamps[1] = Some(FileStamp::of(&files.join("b.bin")));
    }
    cp
}

/// A torrent with an unfinished check (from its resume data) starts by continuing it: the
/// pieces hashed before are taken, the rest hashed, and the progress is gone once done.
#[test]
fn a_started_torrent_continues_its_check() {
    with_engine("cp-continue", |e, id, files| {
        let cp = first_pieces(files, 10);
        let mut rec = e.torrent(id).unwrap().resume_data();
        rec.check_point = Some(cp.clone());
        let rec = ResumeData::decode(&rec.encode()).unwrap();
        apply_resume(e.torrent(id).unwrap(), &rec);
        assert_eq!(e.torrent(id).unwrap().check_point.as_deref(), Some(&cp));

        e.start_torrent(id);
        let log = run_check(e, id);
        assert!(log.iter().any(|l| l.starts_with("check continued: 10 of 17 pieces")), "{log:?}");
        let t = e.torrent(id).unwrap();
        assert!(t.checked && t.is_seed());
        assert!(t.check_point.is_none());
        assert!(t.resume_data().check_point.is_none());
    });
}

/// The user's Recheck hashes every piece again, whatever an earlier check got through.
#[test]
fn the_users_recheck_starts_from_the_first_piece() {
    with_engine("cp-recheck", |e, id, files| {
        e.torrent(id).unwrap().check_point = Some(Box::new(first_pieces(files, 10)));
        e.start_torrent(id);
        e.force_recheck(id);
        assert!(e.torrent(id).unwrap().check_point.is_none());
        let log = run_check(e, id);
        assert!(!log.iter().any(|l| l.starts_with("check continued")), "{log:?}");
        assert!(e.torrent(id).unwrap().is_seed());
    });
}

/// A stop while the check waits or runs keeps its progress (at least what it was to
/// continue) for the next start, and in the resume data.
#[test]
fn a_stop_keeps_the_checks_progress() {
    with_engine("cp-stop", |e, id, files| {
        let cp = first_pieces(files, 13);
        e.torrent(id).unwrap().check_point = Some(Box::new(cp));
        e.start_torrent(id);
        e.stop_torrent(id, false);
        let t = e.torrent(id).unwrap();
        assert!(!t.checked);
        let kept = t.check_point.as_deref().expect("kept").clone();
        assert!(kept.num_done() >= 13);
        assert_eq!(t.resume_data().check_point.as_ref(), Some(&kept));
        assert_eq!(t.resume_data().pieces, None, "nothing is taken as had before it is checked");
        assert!(!t.is_finished() && t.total_done() == 0, "nor counted as had");

        // the stopped torrent shows the good pieces it found, and so does its next check
        // until the disk reports (no 0 % between)
        let good = kept.have.count() as u32;
        let st = t.status(0, 0, (0, 0, 0, 0), Instant::now());
        assert_eq!(st.num_pieces, good);
        assert!(
            st.total_done > 0
                && st.progress_ppm == (st.total_wanted_done * 1_000_000 / st.total_wanted) as u32
        );
        // the piece map and the Files tab too
        e.out.clear();
        e.handle(Command::PostPieceInfo(id));
        e.handle(Command::PostFileProgress(id));
        e.handle(Command::PostPieceHave(id));
        let (mut map, mut files, mut bars) = (None, None, None);
        for a in e.out.drain(..) {
            match a {
                Alert::PieceInfo { have, .. } => map = Some(have),
                Alert::FileProgress { done, .. } => files = Some(done),
                Alert::PieceHave { have, .. } => bars = Some(have),
                _ => {}
            }
        }
        assert_eq!(map, Some(kept.have.clone()));
        // and the Files tab's piece bars (D84)
        assert_eq!(bars, Some(kept.have.clone()));
        let files = files.expect("file progress");
        assert_eq!(files.iter().sum::<u64>(), good as u64 * PIECE as u64, "{files:?}");
        assert!(files[0] >= 12 * PIECE as u64, "{files:?}");
        e.start_torrent(id);
        let t = e.torrent(id).unwrap();
        assert_eq!(t.checked_pieces, torrent::CHECK_QUEUED);
        let st = t.status(0, 0, (0, 0, 0, 0), Instant::now());
        assert_eq!(st.progress_ppm, (kept.num_done() as u64 * 1_000_000 / 17) as u32);
        e.stop_torrent(id, false);

        // a progress of another torrent's shape is dropped at the start
        e.torrent(id).unwrap().check_point = Some(Box::new(Checkpoint::new(3, 1)));
        e.start_torrent(id);
        assert!(e.torrent(id).unwrap().check_point.is_none());
        let log = run_check(e, id);
        assert!(!log.iter().any(|l| l.starts_with("check continued")), "{log:?}");
    });
}

/// An add posts the torrent's real status right behind its `TorrentAdded`, so a front end
/// that makes a row there never shows a default one (no flags: read as forced, at 0 %). Here
/// nox's start: `--import` adds again a restored torrent, stopped mid-check.
#[test]
fn an_add_posts_the_real_status_with_it() {
    with_engine("cp-added", |e, id, files| {
        let added_then_status = |out: &[Alert]| {
            let i = out.iter().position(|a| matches!(a, Alert::TorrentAdded { id: x, .. } if *x == id));
            let i = i.expect("TorrentAdded");
            match out.get(i + 1) {
                Some(Alert::StateUpdate(v)) if v.len() == 1 && v[0].id == id => v[0].clone(),
                other => panic!("no status behind TorrentAdded: {other:?}"),
            }
        };
        // the first add (made stopped by with_engine)
        let st = added_then_status(&e.out);
        assert!(st.flags.contains(TorrentFlags::PAUSED), "{:?}", st.flags);

        // stopped mid-check, then added again
        e.torrent(id).unwrap().check_point = Some(Box::new(first_pieces(files, 10)));
        e.out.clear();
        let (torrent, _) = make_torrent(FILES, PIECE);
        let mut p = crate::params::AddTorrentParams::new(
            crate::params::TorrentSource::TorrentFile(torrent),
            files.parent().unwrap().to_string_lossy().into_owned(),
        );
        p.flags = TorrentFlags::PAUSED;
        e.add_torrent(p);
        let st = added_then_status(&e.out);
        assert!(st.flags.contains(TorrentFlags::PAUSED), "{:?}", st.flags);
        assert_eq!(st.num_pieces, 10, "the checkpoint's good pieces, not 0");
        assert!(st.progress_ppm > 0);
    });
}
