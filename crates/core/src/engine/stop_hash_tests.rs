//! A piece whose last block is still being written when the torrent stops: the disk thread
//! hashes it behind the stop and the engine learns it has the piece then. The partial piece the
//! stop saved (its other blocks) must go with it, or the blocks count twice in the bytes done
//! and the next resume check drops one restored block (the macOS CI flake of
//! `a_download_stopped_midway_resumes_with_its_names_and_pieces`). The engine is driven by hand,
//! so the completions come exactly where the race puts them.

use super::*;
use crate::disk::tests::{make_torrent, temp_dir};
use crate::disk::{CheckResult, Storage};
use crate::session::Session;

const PIECE: u32 = 32 * 1024;

fn check_ok(have: Bitfield) -> Result<CheckResult, (String, Error)> {
    Ok(CheckResult {
        have,
        resume_failed: false,
        inconsistent: None,
        missing: Vec::new(),
        names: Vec::new(),
        allocated: Vec::new(),
    })
}

fn with_download(name: &str, body: impl FnOnce(&mut Engine, TorrentId, &std::path::Path) + Send + 'static) {
    let (torrent, _) = make_torrent(&[("a.bin", 3 * PIECE as usize)], PIECE);
    let dir = temp_dir(name);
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
    let path = dir.join("test/a.bin");
    let session = Session::spawn(settings, Box::new(|| {}), move |rx, shared, settings| {
        let poll = Poll::new().unwrap();
        let waker = Arc::new(Waker::new(poll.registry(), WAKER_TOKEN).unwrap());
        let mut e = Engine::new(poll, waker, rx, shared, settings);
        let mut p = crate::params::AddTorrentParams::new(
            crate::params::TorrentSource::TorrentFile(torrent),
            save_path,
        );
        p.flags = crate::params::TorrentFlags::empty();
        e.add_torrent(p);
        let id = e
            .out
            .iter()
            .find_map(|a| match a {
                Alert::TorrentAdded { id, .. } => Some(*id),
                _ => None,
            })
            .expect("added");
        body(&mut e, id, &path);
        done_tx.send(()).unwrap();
    });
    let finished = done_rx.recv_timeout(Duration::from_secs(30));
    drop(session);
    let _ = std::fs::remove_dir_all(dir);
    finished.expect("the engine thread ran (a panic there is printed above)");
}

#[test]
fn imported_resume_data_cannot_supply_a_local_file_record() {
    with_download("delete-import", |e, id, _| {
        let t = e.torrent(id).unwrap();
        let mut r = t.resume_data();
        r.info = Some(t.ti.as_ref().unwrap().info_section().to_vec());
        r.file_marks = crate::disk::FileRecord::decode(&[1; 112]);
        r.folder_marks = crate::disk::FolderMark::decode(&[1; 48]);
        let bytes = r.encode();
        let decoded = ResumeData::decode(&bytes).unwrap();
        assert!(decoded.file_marks[1].is_some());
        assert_eq!(decoded.folder_marks, r.folder_marks);
        e.remove_torrent(id, RemoveFlags::empty());
        let mut add = AddTorrentParams::new(TorrentSource::Resume(bytes), r.save_path);
        add.flags = TorrentFlags::PAUSED;
        e.add_torrent(add);
        let ids = e.torrent_ids();
        assert_eq!(ids.len(), 1);
        let t = e.torrent(ids[0]).unwrap();
        assert!(t.resume_data().file_marks.iter().all(Option::is_none));
        assert!(t.resume_data().folder_marks.is_empty());
    });
}

#[test]
fn deleting_a_running_torrent_drops_held_blocks_without_writing_into_a_replacement() {
    with_download("delete-held", |e, id, path| {
        let next = |e: &Engine| e.disk_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        while e.torrent(id).unwrap().checking {
            e.on_disk(next(e));
        }
        let storage = e.torrent(id).unwrap().storage.clone().unwrap();
        e.disk.set_write_cache(true, 64);
        e.disk.async_write(&storage, 0, 0, vec![7; BLOCK_SIZE as usize]);
        while !matches!(next(e), Completion::Write { error: None, .. }) {}
        assert!(!path.exists(), "the first block should still be buffered");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"my file").unwrap();
        e.remove_torrent(id, RemoveFlags::DELETE_FILES);
        loop {
            if let Completion::Fenced { storage: s, action, error, log } = next(e) {
                assert_eq!(s, storage.id);
                assert_eq!(action, FenceAction::Delete);
                assert!(error.is_none(), "{error:?}");
                assert!(log.iter().any(|l| l.contains("kept")), "{log:?}");
                break;
            }
        }
        assert_eq!(std::fs::read(path).unwrap(), b"my file");
    });
}

fn hash_behind_the_stop(verdict: HashVerdict) {
    with_download("stop-hash", move |e, id, _| {
        let storage_of =
            |e: &mut Engine| e.torrent(id).and_then(|t| t.storage.as_ref()).map(|s| s.id).unwrap();
        let old = storage_of(e);
        e.on_disk(Completion::Checked { storage: old, result: check_ok(Bitfield::new(3, false)) });
        assert!(e.torrent(id).unwrap().checked);

        // piece 1: block 0 on disk, block 1 still being written when the torrent stops
        let peer = SocketAddr::from(([127, 0, 0, 2], 6881));
        let picker = e.torrent(id).unwrap().picker.as_mut().unwrap();
        assert!(picker.mark_as_writing(1, 0, peer));
        assert!(picker.mark_as_writing(1, 1, peer));
        e.on_disk(Completion::Write { storage: old, piece: 1, offset: 0, error: None });
        assert_eq!(e.torrent(id).unwrap().total_done(), BLOCK_SIZE as u64);
        e.stop_torrent(id, false);
        let t = e.torrent(id).unwrap();
        assert_eq!(t.unfinished.len(), 1, "the block on disk is saved; the one in flight is not");
        assert_eq!(t.total_done(), BLOCK_SIZE as u64);

        // behind the stop: the last write, and the piece's hash
        e.on_disk(Completion::Write { storage: old, piece: 1, offset: BLOCK_SIZE, error: None });
        e.on_disk(Completion::Hashed { storage: old, piece: 1, verdict });
        let passed = verdict == HashVerdict::Passed;
        let t = e.torrent(id).unwrap();
        let want = if passed { PIECE as u64 } else { 0 };
        assert_eq!(t.total_done(), want, "the piece's blocks count once");
        let saved = t.resume_data();
        assert!(saved.unfinished.is_empty(), "{:?}", saved.unfinished);
        assert_eq!(saved.pieces.as_ref().map(|p| p.get(1)), Some(passed));

        // the restart's resume check finds what the stop left: the bytes done stay as they were
        e.start_torrent(id);
        let new = storage_of(e);
        assert_ne!(new, old);
        let have = saved.pieces.clone().unwrap();
        e.on_disk(Completion::Checked { storage: new, result: check_ok(have) });
        let t = e.torrent(id).unwrap();
        assert!(t.checked);
        assert_eq!(t.total_done(), want, "after the check");
    });
}

#[test]
fn a_piece_hashed_behind_the_stop_is_had_not_partial() {
    hash_behind_the_stop(HashVerdict::Passed);
}

#[test]
fn a_piece_failed_behind_the_stop_is_downloaded_again_whole() {
    hash_behind_the_stop(HashVerdict::Failed);
}

/// Resume data written so by 1.2.73 and earlier: the piece had and partial too counts once.
#[test]
fn resume_data_with_a_had_piece_partial_too_counts_it_once() {
    let (bytes, _) = make_torrent(&[("a.bin", 3 * PIECE as usize)], PIECE);
    let ti = Arc::new(TorrentInfo::from_bytes(&bytes).unwrap());
    let mut t = Torrent::new(
        TorrentId::default(),
        ti.info_hashes(),
        String::new(),
        "/x".into(),
        TorrentFlags::DEFAULT,
    );
    t.set_metadata(ti);
    let mut r = ResumeData::default();
    let mut have = Bitfield::new(3, false);
    have.set(1, true);
    r.pieces = Some(have);
    r.unfinished = vec![(1, Bitfield::new(2, true)), (2, Bitfield::from_bytes(&[0b1000_0000], 2).unwrap())];
    apply_resume(&mut t, &r);
    assert_eq!(t.unfinished, [(2, Bitfield::from_bytes(&[0b1000_0000], 2).unwrap())]);
    assert_eq!(t.total_done(), PIECE as u64 + BLOCK_SIZE as u64);
}

/// A piece that fails its hash after a restart is not blamed on its peers when some of its
/// blocks came from the resume data: the write hold reports held blocks as written, so after a
/// crash those may never have reached the file. Downloaded whole, the peer is blamed.
fn hashfails_after_a_failed_piece(restored: bool) -> u8 {
    let (torrent, _) = make_torrent(&[("a.bin", 3 * PIECE as usize)], PIECE);
    let dir = temp_dir("restored-blame");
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
    let session = Session::spawn(settings, Box::new(|| {}), move |rx, shared, settings| {
        let poll = Poll::new().unwrap();
        let waker = Arc::new(Waker::new(poll.registry(), WAKER_TOKEN).unwrap());
        let mut e = Engine::new(poll, waker, rx, shared, settings);
        let mut p = crate::params::AddTorrentParams::new(
            crate::params::TorrentSource::TorrentFile(torrent),
            save_path,
        );
        p.flags = crate::params::TorrentFlags::empty();
        e.add_torrent(p);
        let id = e
            .out
            .iter()
            .find_map(|a| match a {
                Alert::TorrentAdded { id, .. } => Some(*id),
                _ => None,
            })
            .expect("added");
        let storage = e.torrent(id).and_then(|t| t.storage.as_ref()).map(|s| s.id).unwrap();
        e.on_disk(Completion::Checked { storage, result: check_ok(Bitfield::new(3, false)) });
        let peer = SocketAddr::from(([127, 0, 0, 2], 6881));
        let t = e.torrent(id).unwrap();
        t.peer_list.add(peer, PeerSource::TRACKER, ExternalIp::default(), usize::MAX);
        let picker = t.picker.as_mut().unwrap();
        if restored {
            assert!(picker.restore_partial(1, &Bitfield::from_bytes(&[0b1000_0000], 2).unwrap()).is_some());
        } else {
            assert!(picker.mark_as_writing(1, 0, peer));
        }
        assert!(picker.mark_as_writing(1, 1, peer));
        for offset in [0, BLOCK_SIZE].into_iter().skip(usize::from(restored)) {
            e.on_disk(Completion::Write { storage, piece: 1, offset, error: None });
        }
        e.on_disk(Completion::Hashed { storage, piece: 1, verdict: HashVerdict::Failed });
        let t = e.torrent(id).unwrap();
        done_tx.send(t.peer_list.get(&peer).map_or(u8::MAX, |p| p.trust.hashfails)).unwrap();
    });
    let hashfails = done_rx.recv_timeout(Duration::from_secs(30));
    drop(session);
    let _ = std::fs::remove_dir_all(dir);
    hashfails.expect("the engine thread ran (a panic there is printed above)")
}

#[test]
fn a_failed_piece_with_restored_blocks_blames_no_peer() {
    assert_eq!(hashfails_after_a_failed_piece(true), 0);
    assert_eq!(hashfails_after_a_failed_piece(false), 1);
}

/// D92: the allocation list (`rp-allocated`) survives a stop that overtakes the
/// check or priority change. Upload mode suppresses pre-allocation.
#[test]
fn preallocated_files_are_recorded_behind_a_stop_and_held_in_upload_mode() {
    let (torrent, _) = make_torrent(&[("a.bin", PIECE as usize), ("b.bin", PIECE as usize)], PIECE);
    let dir = temp_dir("prealloc-behind-stop");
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
    let session = Session::spawn(settings, Box::new(|| {}), move |rx, shared, settings| {
        let poll = Poll::new().unwrap();
        let waker = Arc::new(Waker::new(poll.registry(), WAKER_TOKEN).unwrap());
        let mut e = Engine::new(poll, waker, rx, shared, settings);
        let mut p = crate::params::AddTorrentParams::new(
            crate::params::TorrentSource::TorrentFile(torrent),
            save_path,
        );
        p.flags = crate::params::TorrentFlags::UPLOAD_MODE;
        e.add_torrent(p);
        let id = e
            .out
            .iter()
            .find_map(|a| match a {
                Alert::TorrentAdded { id, .. } => Some(*id),
                _ => None,
            })
            .expect("added");
        let storage = e.torrent(id).and_then(|t| t.storage.clone()).unwrap();
        let held = |s: &Storage| s.upload_mode.load(std::sync::atomic::Ordering::Relaxed);
        assert!(held(&storage), "added in upload mode");
        e.set_flags(id, TorrentFlags::empty(), TorrentFlags::UPLOAD_MODE);
        assert!(!held(&storage), "out of it");
        e.set_flags(id, TorrentFlags::UPLOAD_MODE, TorrentFlags::UPLOAD_MODE);
        assert!(held(&storage), "in it again");

        // the stop takes the storage before the check's answer comes
        e.stop_torrent(id, false);
        assert!(e.torrent(id).unwrap().storage.is_none());
        let mut result = check_ok(Bitfield::new(2, false));
        if let Ok(r) = result.as_mut() {
            r.allocated = vec![0];
        }
        e.on_disk(Completion::Checked { storage: storage.id, result });
        assert_eq!(e.torrent(id).unwrap().allocated(), [0], "recorded behind the stop");
        assert!(!e.torrent(id).unwrap().checked, "the stale answer is not the check's");
        e.on_disk(Completion::FilePriority { storage: storage.id, error: None, allocated: vec![1] });
        assert_eq!(e.torrent(id).unwrap().allocated(), [0, 1]);
        assert_eq!(e.torrent(id).unwrap().resume_data().allocated, [0, 1]);
        done_tx.send(()).unwrap();
    });
    let finished = done_rx.recv_timeout(Duration::from_secs(30));
    drop(session);
    let _ = std::fs::remove_dir_all(dir);
    finished.expect("the engine thread ran (a panic there is printed above)");
}
