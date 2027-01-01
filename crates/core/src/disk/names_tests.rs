//! D77: incomplete files under `<name>.!ut`, on the disk threads alone: the names the storage
//! gives its files, finding files left under another name (ours, µTorrent's `.!ut`,
//! qBittorrent's `.!qB`), renames that fail, and the jobs that must keep working with them
//! (reads, writes, checks, user renames, moves, deletes, the part file).

use super::tests::{make_torrent, temp_dir};
use super::*;
use crate::bencode::Entry;
use crate::engine::torrent::{HaveRef, incomplete_files};

/// 16 KiB pieces: a is pieces 0..=2, b 2..=5, c 5..=7 (pieces 2 and 5 are shared).
const FILES: &[(&str, usize)] = &[("a", 40_000), ("b", 50_000), ("c", 30_000)];

struct Rig {
    disk: DiskIo,
    rx: mpsc::Receiver<Completion>,
    storage: Arc<Storage>,
    info: Arc<TorrentInfo>,
    dir: PathBuf,
    all: Vec<u8>,
    contents: Vec<Vec<u8>>,
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn rig_from(name: &str, bytes: Vec<u8>, contents: Vec<Vec<u8>>, priorities: Vec<u8>) -> Rig {
    let info = Arc::new(TorrentInfo::from_bytes(&bytes).unwrap());
    let dir = temp_dir(name);
    let (tx, rx) = mpsc::channel();
    let mut disk = DiskIo::new(3, 8, tx, Arc::new(|| {}));
    let storage = disk.new_storage(dir.to_string_lossy().into_owned(), info.clone(), priorities);
    let all = info_bytes(&info, &contents);
    Rig { disk, rx, storage, info, dir, all, contents }
}

fn rig(name: &str, files: &[(&str, usize)], priorities: Vec<u8>) -> Rig {
    let (bytes, contents) = make_torrent(files, BLOCK_SIZE);
    rig_from(name, bytes, contents, priorities)
}

/// The torrent's bytes in piece order, pad files as zeros.
fn info_bytes(info: &TorrentInfo, contents: &[Vec<u8>]) -> Vec<u8> {
    let fs = info.files();
    let mut all = Vec::new();
    let mut next = contents.iter();
    for f in 0..fs.num_files() {
        if fs.pad_file_at(f) {
            all.extend(std::iter::repeat_n(0u8, fs.file_size(f) as usize));
        } else {
            all.extend_from_slice(next.next().expect("contents"));
        }
    }
    all
}

/// The names of the files under `root` (and its subfolders), `/`-separated and sorted.
fn files_in(root: &Path) -> Vec<String> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(root, &p, out);
            } else {
                out.push(p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out.sort();
    out
}

/// The next completion, past a check's start (which only the engine's status needs).
fn next(rx: &mpsc::Receiver<Completion>) -> Completion {
    loop {
        match rx.recv_timeout(std::time::Duration::from_secs(10)).expect("disk completion") {
            Completion::CheckStarted { .. } => {}
            c => return c,
        }
    }
}

impl Rig {
    fn path(&self, rel: &str) -> PathBuf {
        self.dir.join("test").join(rel)
    }

    /// The names of the files in `test/` (and its subfolders), sorted.
    fn listing(&self) -> Vec<String> {
        files_in(&self.dir.join("test"))
    }

    fn check(&self, mode: CheckMode) -> CheckResult {
        self.disk.async_check(&self.storage, mode);
        loop {
            if let Completion::Checked { result, .. } = next(&self.rx) {
                break result.unwrap();
            }
        }
    }

    /// Writes `pieces` (whole) and waits for each to pass.
    fn write(&self, pieces: &[u32]) {
        let pl = self.info.piece_length() as usize;
        for &p in pieces {
            let start = p as usize * pl;
            let end = (start + pl).min(self.all.len());
            for (i, block) in self.all[start..end].chunks(BLOCK_SIZE as usize).enumerate() {
                self.disk.async_write(&self.storage, p, i as u32 * BLOCK_SIZE, block.to_vec());
            }
        }
        let mut left: std::collections::HashSet<u32> = pieces.iter().copied().collect();
        while !left.is_empty() {
            match next(&self.rx) {
                Completion::Hashed { piece, verdict, .. } => {
                    assert_eq!(verdict, HashVerdict::Passed, "piece {piece}");
                    left.remove(&piece);
                }
                Completion::Write { error: None, .. } | Completion::FilePriority { error: None, .. } => {}
                c => panic!("unexpected {c:?}"),
            }
        }
    }

    fn read(&self, piece: u32) -> Vec<u8> {
        let size = self.info.piece_size(piece);
        self.disk.async_read(&self.storage, piece, 0, size.min(BLOCK_SIZE), 7);
        loop {
            match next(&self.rx) {
                Completion::Read { result, .. } => break result.unwrap(),
                Completion::Write { error: None, .. } => {}
                c => panic!("unexpected {c:?}"),
            }
        }
    }

    fn piece_data(&self, piece: u32) -> Vec<u8> {
        let pl = self.info.piece_length() as usize;
        let size = self.info.piece_size(piece).min(BLOCK_SIZE) as usize;
        self.all[piece as usize * pl..][..size].to_vec()
    }

    /// Sends the names for `incomplete` and waits for the answer: the failures reported and
    /// whether any is pending.
    fn names(&mut self, incomplete: &[bool]) -> (Vec<NameFailure>, bool) {
        self.disk.async_set_names(&self.storage, incomplete.to_vec());
        loop {
            match next(&self.rx) {
                Completion::Names { failed, pending, .. } => break (failed, pending),
                Completion::Write { error: None, .. } | Completion::Hashed { .. } => {}
                c => panic!("unexpected {c:?}"),
            }
        }
    }

    /// The names the engine would send for the pieces in `have` with the option on.
    fn incomplete(&self, have: &Bitfield) -> Vec<bool> {
        incomplete_files(&self.info, Some(HaveRef::Bits(have)))
    }

    fn have(&self, pieces: &[u32]) -> Bitfield {
        let mut b = Bitfield::new(self.info.num_pieces() as usize, false);
        for &p in pieces {
            b.set(p as usize, true);
        }
        b
    }

    /// A new storage for the same files, as a restart makes, with `incomplete` as its names.
    fn restart(&mut self, incomplete: &[bool]) {
        let prio = self.storage.lock_files().priority.clone();
        self.restart_with(incomplete, prio);
    }

    /// [`Rig::restart`] with these file priorities (changed while stopped).
    fn restart_with(&mut self, incomplete: &[bool], prio: Vec<u8>) {
        self.disk.async_fence(&self.storage, FenceAction::Release);
        while !matches!(next(&self.rx), Completion::Fenced { .. }) {}
        self.storage = self.disk.storage_with_history(
            self.storage.save_path(),
            self.info.clone(),
            prio,
            self.storage.history.clone(),
        );
        self.storage.init_names(incomplete);
    }

    /// Deletes the files with the storage; the Logger lines.
    fn delete(&self) -> Vec<String> {
        self.disk.async_fence(&self.storage, FenceAction::Delete);
        loop {
            if let Completion::Fenced { error, log, .. } = next(&self.rx) {
                assert!(error.is_none(), "{error:?}");
                break log;
            }
        }
    }
}

#[test]
fn incomplete_files_carry_ut_until_every_piece_passed() {
    let mut r = rig("names-download", FILES, Vec::new());
    r.storage.init_names(&[true; 3]);
    assert!(r.check(CheckMode::Full).have.none_set());
    assert!(r.listing().is_empty(), "nothing is created by the check");

    // a's first pieces: a.!ut
    r.write(&[0, 1]);
    assert_eq!(r.listing(), ["a.!ut"]);
    assert_eq!(r.read(0), r.piece_data(0));
    // piece 2 completes a and starts b; the names follow the pieces
    r.write(&[2]);
    let have = r.have(&[0, 1, 2]);
    assert_eq!(r.incomplete(&have), [false, true, true]);
    assert_eq!(r.listing(), ["a.!ut", "b.!ut"]);
    let (failed, pending) = r.names(&r.incomplete(&have));
    assert!(failed.is_empty() && !pending);
    assert_eq!(r.listing(), ["a", "b.!ut"]);
    assert_eq!(std::fs::read(r.path("a")).unwrap(), r.contents[0]);
    // reads and writes after the rename use the new names (the handles were closed for it)
    assert_eq!(r.read(0), r.piece_data(0));
    assert_eq!(r.read(2), r.piece_data(2));
    r.write(&[3, 4, 5, 6, 7]);
    assert_eq!(r.listing(), ["a", "b.!ut", "c.!ut"]);
    assert_eq!(r.names(&[false; 3]), (Vec::new(), false));
    assert_eq!(r.listing(), ["a", "b", "c"]);
    for (i, n) in ["a", "b", "c"].iter().enumerate() {
        assert_eq!(std::fs::read(r.path(n)).unwrap(), r.contents[i], "{n}");
    }
    assert!(r.check(CheckMode::Full).have.all_set());

    // incomplete again (a failed piece, a recheck that finds a file short): .!ut comes back
    let mut have = Bitfield::new(8, true);
    have.set(6, false);
    assert!(r.names(&r.incomplete(&have)).0.is_empty());
    assert_eq!(r.listing(), ["a", "b", "c.!ut"]);
    assert_eq!(r.read(6), r.piece_data(6), "seeding works from the suffixed file");
    // the option off: plain again
    assert!(r.names(&[false; 3]).0.is_empty());
    assert_eq!(r.listing(), ["a", "b", "c"]);
}

/// PartialEq for the asserts above.
impl PartialEq for NameFailure {
    fn eq(&self, o: &NameFailure) -> bool {
        (&self.from, &self.to) == (&o.from, &o.to)
    }
}

#[test]
fn files_already_complete_on_disk_are_not_renamed_back_and_forth() {
    let mut r = rig("names-complete", FILES, Vec::new());
    for (i, n) in ["a", "b", "c"].iter().enumerate() {
        std::fs::create_dir_all(r.dir.join("test")).unwrap();
        std::fs::write(r.path(n), &r.contents[i]).unwrap();
    }
    // a new torrent: nothing known, so every file should carry .!ut until the check says more
    r.storage.init_names(&[true; 3]);
    let res = r.check(CheckMode::Full);
    assert!(res.have.all_set());
    assert_eq!(r.listing(), ["a", "b", "c"], "found under the plain names, not renamed");
    assert_eq!(res.names.len(), 3, "{:?}", res.names);
    // the check's answer: every file complete, no names job is needed
    assert!(!r.storage.names_differ(&r.incomplete(&res.have)));
    assert!(r.storage.names_differ(&[true, false, false]));

    // seed mode / resume data with every piece: the plain names are expected and found
    let all = res.have.clone();
    r.restart(&r.incomplete(&all));
    let res = r.check(CheckMode::Resume(all));
    assert!(res.have.all_set() && !res.resume_failed && res.names.is_empty());
    assert_eq!(r.listing(), ["a", "b", "c"]);
}

#[test]
fn files_of_ours_and_of_other_clients_are_picked_up_under_their_names() {
    let mut r = rig("names-adopt", FILES, Vec::new());
    std::fs::create_dir_all(r.dir.join("test")).unwrap();
    // qBittorrent's whole a, µTorrent's partial b (its first 20,000 bytes), our plain c
    std::fs::write(r.path("a.!qB"), &r.contents[0]).unwrap();
    std::fs::write(r.path("b.!ut"), &r.contents[1][..20_000]).unwrap();
    std::fs::write(r.path("c"), &r.contents[2]).unwrap();
    // the option off: the plain names are expected
    r.storage.init_names(&[false; 3]);
    let res = r.check(CheckMode::Full);
    assert_eq!(wanted(&res.have), [0, 1, 2, 6, 7], "only b's missing part is to download");
    assert!(res.names.iter().any(|l| l.contains("a.!qB")), "{:?}", res.names);
    assert_eq!(r.storage.suffix(0), Suffix::Qb);
    assert_eq!(r.storage.suffix(1), Suffix::Ut);
    assert_eq!(r.read(0), r.piece_data(0), "read under the name found");
    // the names the pieces call for with the option off: all plain
    assert!(r.names(&[false; 3]).0.is_empty());
    assert_eq!(r.listing(), ["a", "b", "c"]);
    r.write(&[3, 4, 5]);
    assert_eq!(std::fs::read(r.path("b")).unwrap(), r.contents[1], "b completed in place");

    // with the option on, a partial qBittorrent file becomes ours
    let mut r = rig("names-adopt-on", FILES, Vec::new());
    std::fs::create_dir_all(r.dir.join("test")).unwrap();
    std::fs::write(r.path("b.!qB"), &r.contents[1][..45_000]).unwrap();
    r.storage.init_names(&[true; 3]);
    let res = r.check(CheckMode::Full);
    assert_eq!(wanted(&res.have), [3, 4]);
    let inc = r.incomplete(&res.have);
    assert!(r.names(&inc).0.is_empty());
    assert_eq!(r.listing(), ["b.!ut"]);
    r.write(&[0, 1, 2, 5, 6, 7]);
    assert!(r.names(&[false; 3]).0.is_empty());
    assert_eq!(r.listing(), ["a", "b", "c"]);
    assert!(r.check(CheckMode::Full).have.all_set());
}

fn wanted(have: &Bitfield) -> Vec<usize> {
    (0..have.len()).filter(|&p| have.get(p)).collect()
}

#[test]
fn a_restart_heals_names_that_disagree_with_the_pieces() {
    // As a crash leaves it: a was renamed to its plain name, but the resume data saved before
    // says it is incomplete; b was given .!ut, the resume data says complete.
    let mut r = rig("names-crash", FILES, Vec::new());
    std::fs::create_dir_all(r.dir.join("test")).unwrap();
    std::fs::write(r.path("a"), &r.contents[0]).unwrap();
    std::fs::write(r.path("b.!ut"), &r.contents[1]).unwrap();
    std::fs::write(r.path("c.!ut"), &r.contents[2][..10_000]).unwrap();
    let resume = r.have(&[0, 1, 3, 4]);
    r.storage.init_names(&r.incomplete(&resume));
    assert_eq!(r.storage.suffix(0), Suffix::Ut);
    assert_eq!(r.storage.suffix(1), Suffix::Ut);
    let res = r.check(CheckMode::Resume(resume.clone()));
    assert!(!res.resume_failed, "every file is found, under the name it has");
    assert_eq!(res.have, resume);
    assert_eq!(r.storage.suffix(0), Suffix::Plain);
    // the engine's names for that set
    assert!(r.names(&r.incomplete(&resume)).0.is_empty());
    assert_eq!(r.listing(), ["a.!ut", "b.!ut", "c.!ut"]);
    r.write(&[2, 5, 6, 7]);
    assert!(r.names(&[false; 3]).0.is_empty());
    assert_eq!(r.listing(), ["a", "b", "c"]);
    assert!(r.check(CheckMode::Full).have.all_set());
}

#[test]
fn an_existing_file_is_never_overwritten_and_a_failed_rename_is_reported_once() {
    let mut r = rig("names-taken", FILES, Vec::new());
    std::fs::create_dir_all(r.dir.join("test")).unwrap();
    std::fs::write(r.path("a"), &r.contents[0]).unwrap();
    std::fs::write(r.path("a.!ut"), b"someone else's").unwrap();
    r.storage.init_names(&[false; 3]);
    let res = r.check(CheckMode::Full);
    assert!(res.names.iter().any(|l| l.contains("left alone")), "{:?}", res.names);
    assert_eq!(wanted(&res.have), [0, 1]);
    // a should get .!ut (piece 2 is missing), but the name is taken: it stays a, in use, and
    // a name taken by another file is not tried again on a timer (not pending)
    let inc = r.incomplete(&res.have);
    let (failed, pending) = r.names(&inc);
    assert!(!pending);
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert!(failed[0].to.ends_with("a.!ut") && !failed[0].retry, "{failed:?}");
    // the Logger's paths have one separator throughout (Windows: `\`, not the torrent's `/`)
    let other = if cfg!(windows) { '/' } else { '\\' };
    assert!(!failed[0].from.contains(other) && !failed[0].to.contains(other), "{failed:?}");
    assert_eq!(std::fs::read(r.path("a.!ut")).unwrap(), b"someone else's");
    assert_eq!(r.read(0), r.piece_data(0));
    // tried again with the next names job: still refused, not reported again
    let (failed, pending) = r.names(&inc);
    assert!(failed.is_empty() && !pending);
    // the other file gone: the rename works, and a later failure is reported anew
    std::fs::remove_file(r.path("a.!ut")).unwrap();
    assert_eq!(r.names(&inc), (Vec::new(), false));
    assert_eq!(r.storage.suffix(0), Suffix::Ut);
    std::fs::write(r.path("a"), b"in the way").unwrap();
    r.write(&[2]);
    let (failed, pending) = r.names(&[false; 3]);
    assert!(!pending && failed.len() == 1, "{failed:?}");
    assert_eq!(std::fs::read(r.path("a")).unwrap(), b"in the way");
    assert_eq!(std::fs::read(r.path("a.!ut")).unwrap(), r.contents[0]);
}

/// Another program holds the file open without sharing deletion (a media player, a virus
/// scanner): the rename fails, the file keeps being used under its name, and the next try after
/// the program let go works.
#[cfg(windows)]
#[test]
fn a_file_held_by_another_program_keeps_its_name_until_it_is_let_go() {
    use std::os::windows::fs::OpenOptionsExt;
    let mut r = rig("names-held", FILES, Vec::new());
    r.storage.init_names(&[true; 3]);
    r.check(CheckMode::Full);
    r.write(&[0, 1, 2]);
    // FILE_SHARE_READ | FILE_SHARE_WRITE, not FILE_SHARE_DELETE
    let held = std::fs::OpenOptions::new().read(true).share_mode(1 | 2).open(r.path("a.!ut")).unwrap();
    let inc = r.incomplete(&r.have(&[0, 1, 2]));
    let (failed, pending) = r.names(&inc);
    assert!(pending && failed.len() == 1 && failed[0].retry, "a sharing violation passes: {failed:?}");
    assert_eq!(r.listing(), ["a.!ut", "b.!ut"]);
    assert_eq!(r.read(1), r.piece_data(1), "seeding from the suffixed file");
    r.write(&[3]);
    drop(held);
    assert_eq!(r.names(&inc), (Vec::new(), false));
    assert_eq!(r.listing(), ["a", "b.!ut"]);
    assert_eq!(r.read(1), r.piece_data(1));
}

#[test]
fn empty_and_pad_files_stay_plain_and_long_names_and_paths_work() {
    // an empty file, a pad file, a long name, a path past MAX_PATH
    let long = format!("{}.bin", "n".repeat(250));
    let deep = format!("{}/{}/f.bin", "d".repeat(120), "e".repeat(120));
    let sizes = [20_000usize, 0, 12_768, 30_000, 25_000];
    let names: [&str; 5] = ["first.bin", "empty", ".pad/12768", &long, &deep];
    let mut info = Entry::new_dict();
    let mut list = Entry::new_list();
    let mut contents = Vec::new();
    let mut all = Vec::new();
    for (i, (&name, &size)) in names.iter().zip(&sizes).enumerate() {
        let mut f = Entry::new_dict();
        *f.key("length") = Entry::Int(size as i64);
        *f.key("path") = Entry::List(name.split('/').map(|p| Entry::Bytes(p.as_bytes().to_vec())).collect());
        if name.starts_with(".pad") {
            *f.key("attr") = Entry::Bytes(b"p".to_vec());
            all.extend(std::iter::repeat_n(0u8, size));
        } else {
            let data: Vec<u8> = (0..size).map(|j| ((j * 13 + i) % 251) as u8).collect();
            all.extend_from_slice(&data);
            contents.push(data);
        }
        list.list_mut().push(f);
    }
    let pl = 32 * 1024;
    let pieces: Vec<u8> = all.chunks(pl).flat_map(|c| Sha1::digest(c).0).collect();
    *info.key("files") = list;
    *info.key("name") = Entry::Bytes(b"test".to_vec());
    *info.key("piece length") = Entry::Int(pl as i64);
    *info.key("pieces") = Entry::Bytes(pieces);
    let mut t = Entry::new_dict();
    *t.key("info") = info;
    let mut r = rig_from("names-odd", t.bencode(), contents, Vec::new());
    let fs = r.info.files();
    assert!(fs.pad_file_at(2) && fs.file_size(1) == 0);
    r.storage.init_names(&[true; 5]);
    assert_eq!(r.incomplete(&r.have(&[])), [true, false, false, true, true]);
    assert_eq!(r.storage.suffix(1), Suffix::Plain, "an empty file");
    assert_eq!(r.storage.suffix(2), Suffix::Plain, "a pad file");
    // a name from the metadata is cut to 240 bytes and its extension (libtorrent's
    // sanitizing): `.!ut` would fit it, but not with the part file's export name after it
    // (`.pa-export`, for a file unskipped later), so it stays plain
    let cut = Path::new(&fs.file_path(3, "")).file_name().unwrap().to_string_lossy().into_owned();
    assert!(cut.len() < long.len() && cut.len() + 4 <= NAME_MAX, "{}", cut.len());
    assert!(cut.len() + 4 + EXPORT_EXT.len() > NAME_MAX, "{}", cut.len());
    assert_eq!(r.storage.suffix(3), Suffix::Plain);
    assert_eq!(r.storage.suffix(4), Suffix::Ut);
    r.check(CheckMode::Full);
    let n = r.info.num_pieces();
    r.write(&(0..n - 1).collect::<Vec<_>>());
    let mut listing = r.listing();
    listing.sort();
    let mut want = vec!["empty".to_owned(), "first.bin.!ut".into(), cut.clone(), format!("{deep}.!ut")];
    want.sort();
    assert_eq!(listing, want, "no pad file on disk, the empty one plain");
    assert!(r.path(&deep).as_os_str().len() > 260);
    r.write(&[n - 1]);
    assert_eq!(r.names(&[false; 5]), (Vec::new(), false));
    assert_eq!(std::fs::read(r.path(&deep)).unwrap(), r.contents[3], "renamed past MAX_PATH");
    assert_eq!(std::fs::read(r.path(&cut)).unwrap(), r.contents[2]);
    assert!(r.check(CheckMode::Full).have.all_set());
}

#[test]
fn a_single_file_torrent() {
    let data: Vec<u8> = (0..70_000).map(|j| (j % 249) as u8).collect();
    let mut info = Entry::new_dict();
    *info.key("length") = Entry::Int(data.len() as i64);
    *info.key("name") = Entry::Bytes(b"single.iso".to_vec());
    *info.key("piece length") = Entry::Int(BLOCK_SIZE as i64);
    *info.key("pieces") =
        Entry::Bytes(data.chunks(BLOCK_SIZE as usize).flat_map(|c| Sha1::digest(c).0).collect());
    let mut t = Entry::new_dict();
    *t.key("info") = info;
    let mut r = rig_from("names-single", t.bencode(), vec![data.clone()], Vec::new());
    r.storage.init_names(&[true]);
    r.check(CheckMode::Full);
    r.write(&[0, 1, 2]);
    assert!(r.dir.join("single.iso.!ut").exists() && !r.dir.join("single.iso").exists());
    r.write(&[3, 4]);
    assert_eq!(r.names(&[false]), (Vec::new(), false));
    assert_eq!(std::fs::read(r.dir.join("single.iso")).unwrap(), data);
    assert!(!r.dir.join("single.iso.!ut").exists());
}

fn renamed(rx: &mpsc::Receiver<Completion>) -> (String, Option<(String, Error)>) {
    loop {
        if let Completion::Renamed { name, error, .. } = next(rx) {
            break (name, error);
        }
    }
}

#[test]
fn a_user_rename_keeps_the_suffix_on_top_of_the_new_name() {
    let mut r = rig("names-user-rename", FILES, Vec::new());
    r.storage.init_names(&[true; 3]);
    r.check(CheckMode::Full);
    r.write(&[0, 1, 2]);
    assert!(r.names(&r.incomplete(&r.have(&[0, 1, 2]))).0.is_empty());
    assert_eq!(r.listing(), ["a", "b.!ut"]);

    // an incomplete file: the new name gets the suffix, the alert the name without it
    r.disk.async_rename_file(&r.storage, 1, "test/sub/b2".into());
    assert_eq!(renamed(&r.rx), ("test/sub/b2".into(), None));
    assert_eq!(r.listing(), ["a", "sub/b2.!ut"]);
    // a complete one: plain
    r.disk.async_rename_file(&r.storage, 0, "test/a2".into());
    assert!(renamed(&r.rx).1.is_none());
    assert_eq!(r.listing(), ["a2", "sub/b2.!ut"]);
    // a file not on disk yet changes its name only, and is created with the suffix
    r.disk.async_rename_file(&r.storage, 2, "test/c2".into());
    assert!(renamed(&r.rx).1.is_none());
    r.write(&[5]);
    assert_eq!(r.listing(), ["a2", "c2.!ut", "sub/b2.!ut"]);
    // a name a file already has, with or without the suffix: refused, nothing moves
    std::fs::write(r.path("taken"), b"x").unwrap();
    r.disk.async_rename_file(&r.storage, 1, "test/taken".into());
    let (_, e) = renamed(&r.rx);
    assert!(e.is_some_and(|(p, e)| p.ends_with("taken") && e.to_string().contains("exists")));
    std::fs::rename(r.path("taken"), r.path("taken.!ut")).unwrap();
    r.disk.async_rename_file(&r.storage, 1, "test/taken".into());
    assert!(renamed(&r.rx).1.is_some());
    std::fs::remove_file(r.path("taken.!ut")).unwrap();
    assert_eq!(r.listing(), ["a2", "c2.!ut", "sub/b2.!ut"]);
    // a new name too long for the suffix: plain, and it stays so
    let long = format!("test/{}", "x".repeat(253));
    r.disk.async_rename_file(&r.storage, 2, long.clone());
    assert!(renamed(&r.rx).1.is_none());
    assert_eq!(r.storage.suffix(2), Suffix::Plain);
    assert!(r.dir.join(&long).exists());
    // the rest of the pieces, then the names: every file under its new plain name
    r.write(&[3, 4, 6, 7]);
    assert_eq!(r.names(&[false; 3]), (Vec::new(), false));
    assert_eq!(r.listing(), ["a2".to_owned(), "sub/b2".into(), "x".repeat(253)]);
    assert_eq!(std::fs::read(r.path("sub/b2")).unwrap(), r.contents[1]);
    assert!(r.check(CheckMode::Full).have.all_set());
}

/// Windows file systems ignore case: a rename that only changes the case of a suffixed file
/// works, as it does for a plain one.
#[cfg(windows)]
#[test]
fn a_change_of_case_only_renames_a_suffixed_file() {
    let mut r = rig("names-case", FILES, Vec::new());
    r.storage.init_names(&[true; 3]);
    r.check(CheckMode::Full);
    r.write(&[0, 1]);
    r.disk.async_rename_file(&r.storage, 0, "test/A".into());
    assert!(renamed(&r.rx).1.is_none());
    assert_eq!(r.listing(), ["A.!ut"]);
    assert_eq!(r.read(0), r.piece_data(0));
    // a suffix in another case is the same file for the probe
    let mut r2 = rig("names-case-qb", FILES, Vec::new());
    std::fs::create_dir_all(r2.dir.join("test")).unwrap();
    std::fs::write(r2.path("a.!QB"), &r2.contents[0]).unwrap();
    r2.storage.init_names(&[false; 3]);
    assert_eq!(wanted(&r2.check(CheckMode::Full).have), [0, 1]);
    assert_eq!(r2.names(&[false; 3]), (Vec::new(), false));
    assert_eq!(r2.listing(), ["a"]);
}

fn moved(rx: &mpsc::Receiver<Completion>) -> (MoveStatus, String, Option<MoveError>) {
    loop {
        if let Completion::Moved { status, save_path, error, .. } = next(rx) {
            break (status, save_path, error);
        }
    }
}

#[test]
fn moves_take_the_files_under_the_names_they_have() {
    let mut r = rig("names-move", FILES, Vec::new());
    r.storage.init_names(&[true; 3]);
    r.check(CheckMode::Full);
    r.write(&[0, 1, 2, 3]);
    assert!(r.names(&r.incomplete(&r.have(&[0, 1, 2, 3]))).0.is_empty());
    assert_eq!(r.listing(), ["a", "b.!ut"]);
    let to = r.dir.join("moved");
    r.disk.async_move_storage(&r.storage, to.to_string_lossy().into_owned(), MoveFlags::AlwaysReplaceFiles);
    assert_eq!(moved(&r.rx).0, MoveStatus::NoError);
    assert!(to.join("test/a").exists() && to.join("test/b.!ut").exists());
    assert!(!r.path("b.!ut").exists());
    assert_eq!(r.read(3), r.piece_data(3));
    r.write(&[4, 5, 6, 7]);
    assert_eq!(r.names(&[false; 3]), (Vec::new(), false));
    for (i, n) in ["a", "b", "c"].iter().enumerate() {
        assert_eq!(std::fs::read(to.join("test").join(n)).unwrap(), r.contents[i]);
    }

    // a stopped torrent's move (a storage made for it): the names come from the disk
    let back = r.dir.join("back");
    std::fs::rename(to.join("test/c"), to.join("test/c.!ut")).unwrap();
    r.restart(&[false; 3]);
    r.disk.async_move_storage(&r.storage, back.to_string_lossy().into_owned(), MoveFlags::AlwaysReplaceFiles);
    assert_eq!(moved(&r.rx).0, MoveStatus::NoError);
    assert!(back.join("test/c.!ut").exists(), "found under its name and moved with it");
    assert!(!to.join("test").exists(), "nothing left behind");

    // the download location changed by hand (reset, unchecked): the files there by their names
    let elsewhere = r.dir.join("elsewhere");
    std::fs::create_dir_all(elsewhere.join("test")).unwrap();
    std::fs::rename(back.join("test/a"), elsewhere.join("test/a.!ut")).unwrap();
    std::fs::rename(back.join("test/b"), elsewhere.join("test/b")).unwrap();
    std::fs::rename(back.join("test/c.!ut"), elsewhere.join("test/c")).unwrap();
    r.disk.async_move_storage(
        &r.storage,
        elsewhere.to_string_lossy().into_owned(),
        MoveFlags::ResetSavePathUnchecked,
    );
    assert_eq!(moved(&r.rx).0, MoveStatus::NoError);
    assert_eq!(r.storage.suffix(0), Suffix::Ut);
    assert_eq!(r.storage.suffix(2), Suffix::Plain);
    assert_eq!(r.read(0), r.piece_data(0));
    assert!(r.check(CheckMode::Full).have.all_set());
}

fn set_mtime(path: &Path, time: std::time::SystemTime) {
    std::fs::File::options().write(true).open(path).unwrap().set_modified(time).unwrap();
}

#[test]
fn deleting_checks_identity_length_and_exact_time_independently() {
    let names = ["replaced", "edited", "truncated", "appended", "unchanged", "desktop.ini"];
    let sizes: Vec<_> = names.iter().map(|name| (*name, 8)).collect();
    let r = rig("delete-evidence", &sizes, Vec::new());
    r.write(&[0]);
    r.disk.pool.release(r.storage.id);
    for name in ["replaced", "desktop.ini"] {
        let path = r.path(name);
        let time = path.metadata().unwrap().modified().unwrap();
        std::fs::rename(&path, r.dir.join(name)).unwrap();
        std::fs::write(&path, b"my files").unwrap();
        set_mtime(&path, time);
        assert_eq!(path.metadata().unwrap().modified().unwrap(), time);
    }
    let edited = r.path("edited");
    std::fs::write(&edited, b"my files").unwrap();
    set_mtime(&edited, std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000));
    for (name, data) in [("truncated", "short"), ("appended", "more than eight")] {
        let path = r.path(name);
        let time = path.metadata().unwrap().modified().unwrap();
        std::fs::write(&path, data).unwrap();
        set_mtime(&path, time);
    }
    std::fs::write(r.path(".DS_Store"), b"keep").unwrap();

    let log = r.delete();
    assert_eq!(log.len(), 5, "{log:?}");
    assert!(log.iter().all(|l| l.contains("changed or was replaced") && l.contains("kept")), "{log:?}");
    assert!(!r.path("unchanged").exists());
    for name in ["replaced", "edited", "desktop.ini"] {
        assert_eq!(std::fs::read(r.path(name)).unwrap(), b"my files");
    }
    assert_eq!(std::fs::read(r.path("truncated")).unwrap(), b"short");
    assert_eq!(std::fs::read(r.path("appended")).unwrap(), b"more than eight");
    assert!(r.path(".DS_Store").is_file());
}

#[test]
fn deleting_never_adopts_an_existing_or_replaced_empty_file_on_recheck() {
    // A torrent has no hash covering a zero-length file. Its name and
    // length alone cannot establish that an existing entry is ours.
    let r =
        rig("delete-empty-origin", &[("existing", 0), ("replaced", 0), ("ours", 0), ("data", 4)], Vec::new());
    std::fs::create_dir_all(r.path("")).unwrap();
    std::fs::write(r.path("existing"), []).unwrap();
    std::fs::write(r.path("data"), &r.contents[3]).unwrap();
    assert!(r.check(CheckMode::Full).have.all_set());
    std::fs::rename(r.path("replaced"), r.dir.join("original")).unwrap();
    std::fs::write(r.path("replaced"), []).unwrap();
    assert!(r.check(CheckMode::Full).have.all_set());
    let log = r.delete();
    assert_eq!(r.listing(), ["existing", "replaced"], "{log:?}");
    assert_eq!(log.len(), 2, "{log:?}");
}

#[test]
fn deleting_removes_an_unchanged_empty_file_but_keeps_new_data_in_another() {
    let r = rig("delete-empty", &[("empty", 0), ("filled", 0), ("data", 4)], Vec::new());
    r.check(CheckMode::Full);
    r.write(&[0]);
    std::fs::write(r.path("filled"), b"mine").unwrap();
    let log = r.delete();
    assert_eq!(r.listing(), ["filled"], "{log:?}");
    assert_eq!(std::fs::read(r.path("filled")).unwrap(), b"mine");
}

#[cfg(windows)]
#[test]
fn deleting_keeps_a_file_open_for_writing_even_with_delete_sharing() {
    let r = rig("delete-open", &[("editing", 4), ("other", 5)], Vec::new());
    r.write(&[0]);
    let writer = std::fs::File::options().write(true).open(r.path("editing")).unwrap();
    let log = r.delete();
    assert_eq!(r.listing(), ["editing"], "{log:?}");
    assert!(log.iter().any(|l| l.contains("in use") && l.contains("kept")), "{log:?}");
    drop(writer);
}

#[test]
fn deleting_cannot_reclassify_a_changed_listed_metadata_file() {
    let r = rig("delete-listed", &[("desktop.ini", 4), ("other", 5)], Vec::new());
    r.write(&[0]);
    std::fs::write(r.path("desktop.ini"), b"my settings").unwrap();
    std::fs::write(r.path("Thumbs.db"), b"keep").unwrap();
    r.delete();
    assert!(!r.path("other").exists());
    assert_eq!(std::fs::read(r.path("desktop.ini")).unwrap(), b"my settings");
    assert!(r.path("Thumbs.db").is_file());
}

#[test]
fn deleting_respects_the_latest_full_check_even_if_the_timestamp_was_restored() {
    for restored in [false, true] {
        let r = rig("delete-recheck", &[("file", 8)], Vec::new());
        r.write(&[0]);
        r.disk.pool.release(r.storage.id);
        let path = r.path("file");
        let time = path.metadata().unwrap().modified().unwrap();
        std::fs::write(&path, b"my files").unwrap();
        set_mtime(&path, time);
        assert!(r.check(CheckMode::Full).have.none_set());
        if restored {
            std::fs::write(&path, &r.contents[0]).unwrap();
            assert!(r.check(CheckMode::Full).have.all_set());
        }
        let log = r.delete();
        if restored {
            assert!(!path.exists(), "{log:?}");
        } else {
            assert_eq!(std::fs::read(path).unwrap(), b"my files");
        }
    }
}

#[test]
fn deleting_trusts_only_fully_checked_files_and_rejects_extra_bytes() {
    let b = BLOCK_SIZE as usize;
    let r = rig("delete-full-check", &[("partial", b * 2), ("extra", b), ("good", b)], Vec::new());
    std::fs::create_dir_all(r.path("")).unwrap();
    let mut partial = r.contents[0].clone();
    partial[b] ^= 1;
    let mut extra = r.contents[1].clone();
    extra.extend_from_slice(b"mine");
    std::fs::write(r.path("partial"), &partial).unwrap();
    std::fs::write(r.path("extra"), &extra).unwrap();
    std::fs::write(r.path("good"), &r.contents[2]).unwrap();
    assert_eq!(wanted(&r.check(CheckMode::Full).have), [0, 2, 3]);
    let log = r.delete();
    assert_eq!(log.len(), 2, "{log:?}");
    assert_eq!(std::fs::read(r.path("partial")).unwrap(), partial);
    assert_eq!(std::fs::read(r.path("extra")).unwrap(), extra);
    assert!(!r.path("good").exists());
}

#[test]
fn deleting_protects_a_partial_file_replaced_before_or_between_writes() {
    for overwrite in [false, true] {
        let mut r = rig("delete-replaced-partial", FILES, Vec::new());
        r.storage.init_names(&[true; 3]);
        r.write(&[0, 3]);
        r.restart(&[true; 3]);
        let partial = r.path("a.!ut");
        let time = partial.metadata().unwrap().modified().unwrap();
        std::fs::rename(&partial, r.dir.join("original")).unwrap();
        std::fs::write(&partial, vec![7; BLOCK_SIZE as usize]).unwrap();
        set_mtime(&partial, time);
        if overwrite {
            r.write(&[1]);
        }
        let log = r.delete();
        assert!(log.iter().any(|l| l.contains("a.!ut") && l.contains("kept")), "{log:?}");
        assert_eq!(r.listing(), ["a.!ut"]);
        assert!(std::fs::read(partial).unwrap()[..BLOCK_SIZE as usize].iter().all(|&b| b == 7));
    }
}

#[test]
fn deleting_removes_lone_ds_store_files_up_to_the_save_folder() {
    let r = rig("delete-finder", &[("sub/file", 1)], Vec::new());
    r.write(&[0]);
    for dir in [r.dir.clone(), r.path(""), r.path("sub")] {
        std::fs::write(dir.join(".DS_Store"), b"Finder").unwrap();
    }

    r.delete();
    assert!(!r.path("").exists(), "both the subfolder and the torrent folder should go");
    assert_eq!(std::fs::read(r.dir.join(".DS_Store")).unwrap(), b"Finder");
}

#[test]
fn deleting_removes_explorer_metadata_alone_or_with_finder_metadata() {
    for names in [
        &["Thumbs.db"][..],
        &["desktop.ini"],
        &["THUMBS.DB", "Desktop.ini"],
        &[".DS_Store", "Thumbs.db", "desktop.ini"],
    ] {
        let r = rig("delete-explorer", &[("sub/file", 1)], Vec::new());
        r.write(&[0]);
        for name in names {
            std::fs::write(r.path("sub").join(name), b"metadata").unwrap();
        }
        std::fs::write(r.dir.join("desktop.ini"), b"save folder").unwrap();

        r.delete();
        assert!(!r.path("sub/file").exists());
        assert!(!r.path("").exists(), "left behind with {names:?}");
        assert_eq!(std::fs::read(r.dir.join("desktop.ini")).unwrap(), b"save folder");
    }
}

#[cfg(windows)]
#[test]
fn deleting_checks_readonly_explorer_folders_without_changing_their_attributes() {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_SYSTEM,
    };

    let r = rig("delete-readonly", &[("clean/file", 1), ("mixed/file", 1)], Vec::new());
    std::fs::create_dir_all(r.path("mixed")).unwrap();
    let original = r.path("mixed").metadata().unwrap().permissions();
    r.write(&[0]);
    for sub in ["clean", "mixed"] {
        let dir = r.path(sub);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::File::options()
            .write(true)
            .create_new(true)
            .attributes(FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM | FILE_ATTRIBUTE_READONLY)
            .open(dir.join("desktop.ini"))
            .unwrap();
        let mut attrs = dir.metadata().unwrap().permissions();
        attrs.set_readonly(true);
        std::fs::set_permissions(dir, attrs).unwrap();
    }
    std::fs::write(r.path("mixed/keep.txt"), b"mine").unwrap();

    r.delete();
    assert!(!r.path("clean").exists());
    assert!(!r.path("mixed/file").exists());
    assert_eq!(std::fs::read(r.path("mixed/keep.txt")).unwrap(), b"mine");
    assert!(r.path("mixed/desktop.ini").is_file());
    assert!(r.path("mixed").metadata().unwrap().permissions().readonly());
    std::fs::set_permissions(r.path("mixed"), original).unwrap();
    std::fs::remove_file(r.path("mixed/desktop.ini")).unwrap();
}

#[test]
fn deleting_keeps_all_metadata_beside_other_files_or_folders() {
    let r = rig("delete-mixed", &[("sub/file", 1), ("other/file", 1)], Vec::new());
    r.write(&[0]);
    let metadata = [".DS_Store", "Thumbs.db", "desktop.ini"];
    for sub in ["sub", "other"] {
        std::fs::create_dir_all(r.path(sub)).unwrap();
        for name in metadata {
            std::fs::write(r.path(sub).join(name), b"metadata").unwrap();
        }
    }
    std::fs::write(r.path("sub/desktop.ini.bak"), b"mine").unwrap();
    std::fs::create_dir(r.path("other/empty")).unwrap();
    std::fs::write(r.path(".DS_Store"), b"Finder").unwrap();

    r.delete();
    for sub in ["sub", "other"] {
        assert!(!r.path(sub).join("file").exists());
        for name in metadata {
            assert_eq!(std::fs::read(r.path(sub).join(name)).unwrap(), b"metadata");
        }
    }
    assert_eq!(std::fs::read(r.path(".DS_Store")).unwrap(), b"Finder");
    assert_eq!(std::fs::read(r.path("sub/desktop.ini.bak")).unwrap(), b"mine");
    assert!(r.path("other/empty").is_dir());
}

#[test]
fn deleting_only_recognizes_the_exact_ds_store_file() {
    let r = rig("delete-lookalikes", &[("sub/file", 1), ("other/file", 1)], Vec::new());
    std::fs::create_dir_all(r.path("sub/.DS_Store")).unwrap();
    std::fs::create_dir_all(r.path("other")).unwrap();
    std::fs::write(r.path("other/.ds_store"), b"mine").unwrap();

    r.delete();
    assert!(r.path("sub/.DS_Store").is_dir());
    assert_eq!(std::fs::read(r.path("other/.ds_store")).unwrap(), b"mine");
}

#[test]
fn deleting_keeps_unlisted_folders_and_renamed_files() {
    let r = rig("delete-user", &[("clean/file", 1), ("renamed/file", 1), ("file", 1)], Vec::new());
    for sub in ["unlisted", "empty", "desktop.ini"] {
        std::fs::create_dir_all(r.path(sub)).unwrap();
    }
    r.write(&[0]);
    std::fs::rename(r.path("renamed/file"), r.path("renamed/old-name")).unwrap();
    std::fs::write(r.path("clean/Thumbs.db"), b"x").unwrap();
    let keep =
        ["renamed/old-name", "renamed/Thumbs.db", "unlisted/.DS_Store", "unlisted/desktop.ini", "Thumbs.db"];
    for name in keep {
        std::fs::write(r.path(name), b"keep").unwrap();
    }

    r.delete();
    assert!(!r.path("clean").exists());
    assert!(!r.path("file").exists());
    assert!(r.path("empty").is_dir());
    assert!(r.path("desktop.ini").is_dir());
    for name in keep {
        assert_eq!(std::fs::read(r.path(name)).unwrap(), b"keep", "{name}");
    }
}

#[test]
fn deleting_does_not_guess_at_other_junk_names() {
    for name in [".directory", "notes~", "._.DS_Store", "Thumbs.db.bak", ".hidden", "desktop.ini.old"] {
        let r = rig("delete-similar", &[("file", 1)], Vec::new());
        r.write(&[0]);
        std::fs::write(r.path("Thumbs.db"), b"keep").unwrap();
        std::fs::write(r.path(name), b"mine").unwrap();

        r.delete();
        assert!(!r.path("file").exists());
        assert_eq!(std::fs::read(r.path(name)).unwrap(), b"mine", "{name}");
        assert_eq!(std::fs::read(r.path("Thumbs.db")).unwrap(), b"keep", "{name}");
    }
}

#[test]
fn deleting_uses_the_mapped_paths_and_never_cleans_above_the_save_folder() {
    let mut r = rig("delete-relocate", &[("a", 1), ("b", 1), ("c", 1)], Vec::new());
    let save = r.dir.join("save");
    let outside = r.dir.join("elsewhere");
    std::fs::create_dir_all(&save).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    r.storage = r.disk.new_storage(save.to_string_lossy().into_owned(), r.info.clone(), Vec::new());
    for (i, path) in
        [PathBuf::from("moved/file"), outside.join("listed"), PathBuf::from("../elsewhere/unlisted")]
            .iter()
            .enumerate()
    {
        r.disk.async_rename_file(&r.storage, i as u32, path.to_string_lossy().into_owned());
        assert!(renamed(&r.rx).1.is_none());
    }
    r.write(&[0]);
    for dir in [&save, &outside, &save.join("moved")] {
        std::fs::write(dir.join("Thumbs.db"), b"metadata").unwrap();
    }
    std::fs::write(outside.join("unlisted"), b"y").unwrap();

    r.delete();
    assert!(!save.join("moved").exists());
    assert!(save.join("Thumbs.db").is_file());
    assert!(!outside.join("listed").exists());
    assert!(outside.join("Thumbs.db").is_file());
    assert_eq!(std::fs::read(outside.join("unlisted")).unwrap(), b"y");
}

pub(super) fn link_directory(target: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
    #[cfg(windows)]
    {
        // A junction works even on Windows machines without permission to create symlinks.
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
        let output = std::process::Command::new("cmd.exe")
            .args(["/d", "/c", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
    }
}

#[test]
fn deleting_respects_the_chosen_symlinked_save_folder_and_unknown_names() {
    let mut r = rig("delete-save-link", &[("sub/file", 1), ("other/file", 1)], Vec::new());
    let save = r.dir.join("save-link");
    let data = r.dir.join("chosen");
    std::fs::create_dir_all(data.join("test/other")).unwrap();
    link_directory(&data, &save);
    r.storage = r.disk.new_storage(save.to_string_lossy().into_owned(), r.info.clone(), Vec::new());
    // APFS requires valid UTF-8. Exercise a non-UTF-8 name on Linux.
    #[cfg(target_os = "linux")]
    let name = <std::ffi::OsStr as std::os::unix::ffi::OsStrExt>::from_bytes(b"desktop.ini\xff");
    #[cfg(all(unix, not(target_os = "linux")))]
    let name = "desktop.inı"; // dotless i
    #[cfg(windows)]
    let name = "desktop.ini.copy";
    let unknown = data.join("test/other").join(name);
    std::fs::write(&unknown, b"mine").unwrap();
    r.write(&[0]);
    for sub in ["sub", "other"] {
        let dir = data.join("test").join(sub);
        std::fs::write(dir.join("desktop.ini"), b"metadata").unwrap();
    }

    r.delete();
    assert!(save.read_link().is_ok());
    assert!(!data.join("test/sub").exists());
    assert!(data.join("test/other/desktop.ini").is_file());
    assert!(!data.join("test/other/file").exists());
    assert_eq!(std::fs::read(unknown).unwrap(), b"mine");
}

#[test]
fn deleting_does_not_reclassify_a_kept_plain_file_as_metadata() {
    let r = rig("delete-plain-metadata", &[("desktop.ini", 50)], Vec::new());
    r.storage.init_names(&[true]);
    r.write(&[0]);
    std::fs::write(r.path("desktop.ini"), b"other file").unwrap();
    std::fs::write(r.path("Thumbs.db"), b"keep").unwrap();

    r.delete();
    assert!(!r.path("desktop.ini.!ut").exists());
    assert_eq!(std::fs::read(r.path("desktop.ini")).unwrap(), b"other file");
    assert!(r.path("Thumbs.db").is_file());
}

#[cfg(windows)]
#[test]
fn deleting_keeps_all_metadata_if_windows_has_one_file_locked() {
    use std::os::windows::fs::OpenOptionsExt;
    let r = rig("delete-locked", &[("file", 1)], Vec::new());
    r.write(&[0]);
    std::fs::write(r.path("desktop.ini"), b"keep").unwrap();
    std::fs::write(r.path("Thumbs.db"), b"busy").unwrap();
    let lock = std::fs::File::options().read(true).share_mode(0).open(r.path("Thumbs.db")).unwrap();

    r.delete();
    drop(lock);
    assert!(!r.path("file").exists());
    assert!(r.path("desktop.ini").is_file());
    assert!(r.path("Thumbs.db").is_file());
}

#[cfg(unix)]
#[test]
fn deleting_never_changes_permissions_to_remove_metadata() {
    use std::os::unix::fs::PermissionsExt;

    let r = rig("delete-permissions", &[("sub/file", 1)], Vec::new());
    let dir = r.path("sub");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(".DS_Store"), b"cache").unwrap();
    let original = dir.metadata().unwrap().permissions();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
    // A privileged account can still unlink files in a read-only directory.
    if std::fs::File::create(dir.join("probe")).is_err() {
        r.delete();
        assert_eq!(dir.metadata().unwrap().permissions().mode() & 0o777, 0o555);
        assert!(dir.join(".DS_Store").is_file());
    }
    std::fs::set_permissions(&dir, original).unwrap();
}

#[test]
fn deleting_preserves_metadata_with_another_hard_link() {
    let r = rig("delete-linked-metadata", &[("file", 1)], Vec::new());
    r.write(&[0]);
    std::fs::write(r.path("desktop.ini"), b"keep").unwrap();
    let other = r.dir.join("shared");
    std::fs::write(&other, b"mine").unwrap();
    std::fs::hard_link(&other, r.path("Thumbs.db")).unwrap();

    r.delete();
    assert!(!r.path("file").exists());
    assert_eq!(std::fs::read(other).unwrap(), b"mine");
    assert_eq!(std::fs::read(r.path("Thumbs.db")).unwrap(), b"mine");
    assert_eq!(std::fs::read(r.path("desktop.ini")).unwrap(), b"keep");
}

#[test]
fn deleting_distinguishes_existing_directories_from_original_data_on_the_first_check() {
    let b = BLOCK_SIZE as usize;
    let files = [
        ("seed/file", b),
        ("preexisting/file", b),
        ("later/file", b),
        ("new/file", b),
        ("mixed/a", b),
        ("mixed/b", b),
        ("empty/file", 0),
    ];
    let mut r = rig("delete-first-check", &files, Vec::new());
    for name in ["seed", "preexisting", "later", "mixed", "empty"] {
        std::fs::create_dir_all(r.path(name)).unwrap();
        std::fs::write(r.path(name).join("desktop.ini"), b"original").unwrap();
    }
    std::fs::write(r.path("seed/file"), &r.contents[0]).unwrap();
    std::fs::write(r.path("mixed/a"), &r.contents[4]).unwrap();
    assert_eq!(wanted(&r.check(CheckMode::Full).have), [0, 4]);
    r.write(&[1, 3, 5]);
    std::fs::write(r.path("new/Thumbs.db"), b"cache").unwrap();
    std::fs::write(r.path("later/file"), &r.contents[2]).unwrap();
    r.restart(&[false; 7]);
    assert!(r.check(CheckMode::Full).have.all_set());
    r.delete();
    assert!(!r.path("seed").exists(), "verified at the first check");
    assert!(!r.path("new").exists(), "created by us");
    for name in ["preexisting", "later", "mixed", "empty"] {
        assert_eq!(std::fs::read(r.path(name).join("desktop.ini")).unwrap(), b"original");
    }
    assert_eq!(
        r.listing(),
        ["empty/desktop.ini", "later/desktop.ini", "mixed/desktop.ini", "preexisting/desktop.ini"]
    );
}

#[test]
fn deleting_does_not_adopt_a_replacement_on_a_later_recheck_or_creation() {
    for recheck in [true, false] {
        let b = BLOCK_SIZE as usize;
        let mut r = rig("delete-recheck-parent", &[("sub/a", b), ("sub/b", b)], Vec::new());
        r.check(CheckMode::Full);
        r.write(&[0]);
        r.disk.pool.release(r.storage.id);
        std::fs::rename(r.path("sub"), r.dir.join("saved")).unwrap();
        std::fs::create_dir(r.path("sub")).unwrap();
        std::fs::write(r.path("sub/desktop.ini"), b"personal").unwrap();
        if recheck {
            for (f, name) in ["sub/a", "sub/b"].iter().enumerate() {
                std::fs::write(r.path(name), &r.contents[f]).unwrap();
            }
            r.restart(&[false; 2]);
            assert!(r.check(CheckMode::Full).have.all_set());
        } else {
            r.write(&[1]);
        }
        r.delete();
        assert_eq!(std::fs::read(r.path("sub/desktop.ini")).unwrap(), b"personal");
        if recheck {
            assert_eq!(std::fs::read(r.path("sub/a")).unwrap(), r.contents[0]);
        }
    }
}

#[test]
fn retargeting_the_save_link_cannot_remove_a_link_to_the_original_payload() {
    let mut r = rig("delete-save-retargeted", &[("item", 4)], Vec::new());
    let save = r.dir.join("chosen");
    let data = r.dir.join("data");
    let other = r.dir.join("other");
    std::fs::create_dir(&data).unwrap();
    std::fs::create_dir(&other).unwrap();
    link_directory(&data, &save);
    r.storage = r.disk.new_storage(save.to_string_lossy().into_owned(), r.info.clone(), Vec::new());
    r.disk.async_rename_file(&r.storage, 0, "direct".to_owned());
    assert!(renamed(&r.rx).1.is_none());
    r.write(&[0]);
    r.disk.pool.release(r.storage.id);
    std::fs::hard_link(data.join("direct"), other.join("direct")).unwrap();
    #[cfg(unix)]
    std::fs::remove_file(&save).unwrap();
    #[cfg(windows)]
    std::fs::remove_dir(&save).unwrap();
    link_directory(&other, &save);
    r.delete();
    assert_eq!(std::fs::read(other.join("direct")).unwrap(), r.contents[0]);
    assert!(data.join("direct").is_file());
}

#[test]
fn a_link_replacing_an_absolute_relocated_parent_cannot_redirect_deletion() {
    let mut r = rig("delete-outside-parent", &[("file", 4)], Vec::new());
    let save = r.dir.join("save");
    let parent = r.dir.join("external");
    let other = r.dir.join("other");
    std::fs::create_dir_all(&save).unwrap();
    std::fs::create_dir(&other).unwrap();
    r.storage = r.disk.new_storage(save.to_string_lossy().into_owned(), r.info.clone(), Vec::new());
    r.disk.async_rename_file(&r.storage, 0, parent.join("file").to_string_lossy().into_owned());
    assert!(renamed(&r.rx).1.is_none());
    r.write(&[0]);
    r.disk.pool.release(r.storage.id);
    std::fs::hard_link(parent.join("file"), other.join("file")).unwrap();
    std::fs::rename(&parent, r.dir.join("saved")).unwrap();
    link_directory(&other, &parent);
    r.delete();
    assert_eq!(std::fs::read(other.join("file")).unwrap(), r.contents[0]);
    assert!(parent.read_link().is_ok());
}

#[test]
fn deleting_only_cleans_known_directories_even_when_the_payload_was_moved_out() {
    for restarted in [false, true] {
        let cases = [("original/file", 1), ("replaced/file", 1), ("empty/file", 1), ("missing/file", 1)];
        let mut r = rig("delete-original-folders", &cases, Vec::new());
        r.write(&[0]);
        r.disk.pool.release(r.storage.id);
        for dir in ["replaced", "empty"] {
            std::fs::rename(r.path(dir), r.dir.join(dir)).unwrap();
            std::fs::create_dir(r.path(dir)).unwrap();
        }
        std::fs::remove_file(r.path("missing/file")).unwrap();
        for dir in ["original", "replaced", "missing"] {
            std::fs::write(r.path(dir).join("desktop.ini"), b"metadata").unwrap();
        }
        if restarted {
            r.restart(&[false; 4]);
        }
        r.delete();
        assert!(!r.path("original").exists());
        assert!(!r.path("missing").exists(), "original folder, payload already gone");
        assert!(r.path("empty").is_dir(), "new empty folder");
        assert_eq!(std::fs::read(r.path("replaced/desktop.ini")).unwrap(), b"metadata");
    }
}

#[test]
fn deleting_never_cleans_user_folders_for_a_torrent_that_never_started() {
    let r = rig("delete-never-started", &[("new/file", 1), ("empty/file", 1)], Vec::new());
    std::fs::create_dir_all(r.path("new")).unwrap();
    std::fs::create_dir_all(r.path("empty")).unwrap();
    std::fs::write(r.path("new/Thumbs.db"), b"mine").unwrap();
    r.delete();
    assert!(r.path("empty").is_dir());
    assert_eq!(std::fs::read(r.path("new/Thumbs.db")).unwrap(), b"mine");
}

#[test]
fn deleting_after_a_restart_distinguishes_the_recorded_name_from_a_new_partial_link() {
    for (incomplete, recheck) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut r = rig("delete-link-after-restart", &[("item", 4)], Vec::new());
        r.storage.init_names(&[incomplete]);
        r.write(&[0]);
        r.disk.pool.release(r.storage.id);
        let (original, alias) = if incomplete { ("item.!ut", "item") } else { ("item", "item.!ut") };
        std::fs::hard_link(r.path(original), r.path(alias)).unwrap();
        // An option change makes the name probe prefer the user's link.
        r.restart(&[!incomplete]);
        if recheck {
            assert!(r.check(CheckMode::Full).have.all_set());
        }
        r.delete();
        assert_eq!(std::fs::read(r.path(alias)).unwrap(), r.contents[0]);
        assert!(!r.path(original).exists());
    }
}

#[test]
fn deleting_keeps_a_users_rename_to_a_partial_name() {
    for name in ["file.!ut", "file.!qB"] {
        let mut r = rig("delete-renamed-as-partial", &[("file", 4)], Vec::new());
        r.write(&[0]);
        r.disk.pool.release(r.storage.id);
        std::fs::rename(r.path("file"), r.path(name)).unwrap();
        r.restart(&[false]);
        r.delete();
        assert_eq!(std::fs::read(r.path(name)).unwrap(), r.contents[0]);
    }
}

#[test]
fn deleting_does_not_take_a_second_link_under_a_partial_or_metadata_name() {
    for name in ["file.!ut", "Thumbs.db", ".DS_Store", "desktop.ini"] {
        let r = rig("delete-alias", &[("file", 4)], Vec::new());
        r.write(&[0]);
        r.disk.pool.release(r.storage.id);
        std::fs::hard_link(r.path("file"), r.path(name)).unwrap();
        r.delete();
        assert!(!r.path("file").exists(), "torrent entry");
        assert!(r.path(name).exists(), "user link {name}");
        assert_eq!(std::fs::read(r.path(name)).unwrap(), r.contents[0]);
    }
}

#[test]
fn deleting_does_not_follow_a_payload_link_into_a_replacement_folder() {
    let r = rig("delete-link-new-parent", &[("old/file", 4)], Vec::new());
    r.write(&[0]);
    r.disk.pool.release(r.storage.id);
    std::fs::rename(r.path("old"), r.dir.join("saved")).unwrap();
    std::fs::create_dir(r.path("old")).unwrap();
    std::fs::hard_link(r.dir.join("saved/file"), r.path("old/file")).unwrap();
    let log = r.delete();
    assert_eq!(std::fs::read(r.path("old/file")).unwrap(), r.contents[0]);
    assert!(log.iter().any(|line| line.contains("file") && line.contains("kept")), "{log:?}");
}

#[test]
fn deleting_does_not_clean_a_folder_renamed_to_another_torrent_path() {
    let r = rig("delete-swapped-folders", &[("one/a", 4), ("two/b", 4)], Vec::new());
    r.write(&[0]);
    r.disk.pool.release(r.storage.id);
    std::fs::rename(r.path("one"), r.dir.join("saved")).unwrap();
    std::fs::rename(r.path("two"), r.path("one")).unwrap();
    std::fs::rename(r.path("one/b"), r.dir.join("saved/b")).unwrap();
    std::fs::write(r.path("one/desktop.ini"), b"mine").unwrap();
    r.delete();
    assert_eq!(std::fs::read(r.path("one/desktop.ini")).unwrap(), b"mine");
}

#[test]
fn deleting_keeps_a_regular_file_that_replaced_a_parent_directory() {
    for verified in [false, true] {
        let r = rig("delete-parent", &[("folder/file", 1)], Vec::new());
        std::fs::create_dir_all(r.path("")).unwrap();
        if verified {
            r.write(&[0]);
            r.disk.pool.release(r.storage.id);
            std::fs::rename(r.path("folder"), r.dir.join("original")).unwrap();
        }
        std::fs::write(r.path("folder"), b"mine").unwrap();
        r.delete();
        assert_eq!(std::fs::read(r.path("folder")).unwrap(), b"mine");
    }
}

#[test]
fn deleting_preserves_a_folder_in_place_of_a_file() {
    let r = rig("delete-changed", &[("file", 1), ("sibling", 1)], Vec::new());
    r.write(&[0]);
    std::fs::rename(r.path("file"), r.dir.join("original")).unwrap();
    std::fs::create_dir_all(r.path("file")).unwrap();
    std::fs::write(r.path("file/desktop.ini"), b"mine").unwrap();
    std::fs::write(r.path("Thumbs.db"), b"keep").unwrap();

    r.delete();
    assert!(!r.path("sibling").exists());
    assert_eq!(std::fs::read(r.path("file/desktop.ini")).unwrap(), b"mine");
    assert!(r.path("Thumbs.db").exists());
}

#[cfg(any(unix, windows))]
#[test]
fn deleting_preserves_a_linked_parent_and_its_contents() {
    let r = rig("delete-redirect", &[("link/deeper/file", 1), ("link/empty/file", 1)], Vec::new());
    r.write(&[0]);
    r.disk.pool.release(r.storage.id);
    std::fs::rename(r.path("link"), r.dir.join("old")).unwrap();
    let elsewhere = r.dir.join("elsewhere");
    std::fs::create_dir_all(elsewhere.join("deeper")).unwrap();
    std::fs::create_dir_all(elsewhere.join("empty")).unwrap();
    std::fs::write(elsewhere.join("deeper/file"), b"z").unwrap();
    std::fs::write(elsewhere.join("deeper/desktop.ini"), b"mine").unwrap();
    std::fs::create_dir_all(r.path("")).unwrap();
    link_directory(&elsewhere, &r.path("link"));

    r.delete();
    assert!(r.path("link").exists());
    assert!(elsewhere.join("empty").is_dir());
    assert_eq!(std::fs::read(elsewhere.join("deeper/file")).unwrap(), b"z");
    assert_eq!(std::fs::read(elsewhere.join("deeper/desktop.ini")).unwrap(), b"mine");
}

#[cfg(unix)]
#[test]
fn deleting_does_not_follow_links_to_remove_ds_store() {
    use std::os::unix::fs::symlink;

    let r = rig("delete-links", &[("sub/file", 1), ("link/deeper/file", 1)], Vec::new());
    std::fs::create_dir_all(r.dir.join("elsewhere/deeper")).unwrap();
    r.write(&[0]);
    std::fs::rename(r.path("link"), r.dir.join("old")).unwrap();
    std::fs::remove_file(r.path("sub/file")).unwrap();
    let finder = r.dir.join("elsewhere/deeper/.DS_Store");
    std::fs::write(&finder, b"elsewhere").unwrap();
    symlink(&finder, r.path("sub/.DS_Store")).unwrap();
    symlink(&finder, r.path("sub/file")).unwrap();
    symlink("missing", r.path("sub/desktop.ini")).unwrap();
    std::fs::write(r.path("sub/Thumbs.db"), b"keep").unwrap();
    symlink(r.dir.join("elsewhere"), r.path("link")).unwrap();

    r.delete();
    assert!(r.path("sub/file").is_symlink());
    assert!(r.path("sub/.DS_Store").is_symlink());
    assert!(r.path("sub/desktop.ini").is_symlink());
    assert!(r.path("sub/Thumbs.db").is_file());
    assert_eq!(std::fs::read(finder).unwrap(), b"elsewhere");
}

#[test]
fn deleting_only_removes_the_known_file_among_partial_and_plain_names() {
    let r = rig("names-delete", FILES, Vec::new());
    r.storage.init_names(&[true, false, false]);
    r.write(&[0, 3, 6]);
    std::fs::write(r.path("c.!ut"), b"left over").unwrap();
    std::fs::write(r.dir.join("keep.txt"), b"not the torrent's").unwrap();
    let log = r.delete();
    assert_eq!(r.listing(), ["c.!ut"]);
    assert_eq!(std::fs::read(r.path("c.!ut")).unwrap(), b"left over");
    assert!(r.dir.join("keep.txt").exists());
    assert_eq!(log.len(), 2, "{log:?}");
    assert!(log.iter().any(|l| l.contains("a.!ut") && l.starts_with("deleted")), "{log:?}");
    assert!(log.iter().any(|l| l.contains("c.!ut") && l.contains("kept")), "{log:?}");
}

/// Security review 2026-11-16: a torrent that never wrote anything, removed with its data,
/// leaves another client's partial files of the same names (`y.!qB`, `z.!ut`) alone: the probe
/// takes them for the torrent's, but nothing says they are. This also protects plain names.
#[test]
fn deleting_keeps_suffixed_files_not_known_to_be_ours() {
    let r = rig("names-delete-foreign", FILES, Vec::new());
    std::fs::create_dir_all(r.dir.join("test")).unwrap();
    std::fs::write(r.path("a.!qB"), b"another client's partial").unwrap();
    std::fs::write(r.path("b.!ut"), b"another client's partial").unwrap();
    std::fs::write(r.path("c"), b"a plain file of the name").unwrap();
    std::fs::write(r.path("c.!ut"), b"another client's partial").unwrap();
    r.storage.init_names(&[false; 3]);
    let log = r.delete();
    assert_eq!(r.listing(), ["a.!qB", "b.!ut", "c", "c.!ut"]);
    assert_eq!(log.len(), 4, "{log:?}");
    assert!(log.iter().all(|l| l.contains("kept")), "{log:?}");

    // the option on, a storage made for the delete: the same
    let r = rig("names-delete-foreign-on", FILES, Vec::new());
    std::fs::create_dir_all(r.dir.join("test")).unwrap();
    std::fs::write(r.path("a.!ut"), b"another client's partial").unwrap();
    r.storage.init_names(&[true; 3]);
    r.delete();
    assert_eq!(r.listing(), ["a.!ut"]);
}

/// Old records can claim pieces or allocations without identifying a file.
#[test]
fn deleting_keeps_unverified_plain_and_partial_files_after_a_fast_resume() {
    let r = rig("names-delete-legacy", FILES, Vec::new());
    std::fs::create_dir_all(r.path("")).unwrap();
    for (i, name) in ["a.!ut", "b.!qB", "c"].iter().enumerate() {
        std::fs::write(r.path(name), &r.contents[i]).unwrap();
    }
    let all = Bitfield::new(r.info.num_pieces() as usize, true);
    assert!(!r.check(CheckMode::Resume(all)).resume_failed);
    let log = r.delete();
    assert_eq!(r.listing(), ["a.!ut", "b.!qB", "c"]);
    assert_eq!(log.len(), 3);
    assert!(log.iter().all(|l| l.contains("no verified file record") && l.contains("kept")), "{log:?}");
}

/// Our own partial files go with the data, including after a stop and restart.
#[test]
fn our_own_partial_files_are_deleted_with_the_data() {
    // written by this storage (nothing passed for c yet: one block of piece 5 is c's)
    let r = rig("names-delete-ours", FILES, Vec::new());
    r.storage.init_names(&[true; 3]);
    r.check(CheckMode::Full);
    r.write(&[0, 1]);
    let block = r.all[6 * BLOCK_SIZE as usize..7 * BLOCK_SIZE as usize].to_vec();
    r.disk.async_write(&r.storage, 6, 0, block);
    assert!(matches!(next(&r.rx), Completion::Write { error: None, .. }));
    assert_eq!(r.listing(), ["a.!ut", "c.!ut"]);
    std::fs::write(r.path("b.!qB"), b"another client's").unwrap();
    let log = r.delete();
    assert_eq!(r.listing(), ["b.!qB"], "{log:?}");
    assert_eq!(log.iter().filter(|l| l.starts_with("deleted")).count(), 2, "{log:?}");

    // A storage made for deletion uses the records of the one that wrote them.
    let mut r = rig("names-delete-ours-later", FILES, Vec::new());
    r.storage.init_names(&[true; 3]);
    r.check(CheckMode::Full);
    r.write(&[0, 1, 6]);
    assert_eq!(r.listing(), ["a.!ut", "c.!ut"]);
    r.restart(&[true; 3]);
    r.delete();
    assert!(r.listing().is_empty());

    // a check that matched a file: it is ours
    let r = rig("names-delete-checked", &[("a", 32768), ("c", 30_000)], Vec::new());
    std::fs::create_dir_all(r.dir.join("test")).unwrap();
    std::fs::write(r.path("a.!qB"), &r.contents[0]).unwrap();
    std::fs::write(r.path("c.!qB"), b"not c's data").unwrap();
    r.storage.init_names(&[false; 2]);
    assert_eq!(wanted(&r.check(CheckMode::Full).have), [0, 1]);
    r.delete();
    assert_eq!(r.listing(), ["c.!qB"]);
}

/// The torrent's paths in `r` as the file systems compare them: no two files at one, and
/// none at a directory of the torrent.
fn assert_distinct(r: &Rig, when: &str) {
    let fs = r.info.files();
    let mut seen = std::collections::HashMap::new();
    let mut dirs = std::collections::HashSet::new();
    for f in 0..fs.num_files() {
        let mut d = r.storage.base_path(f);
        while d.pop() && d.starts_with(&r.dir) {
            dirs.insert(fold_key(&d));
        }
    }
    for f in 0..fs.num_files() {
        if fs.pad_file_at(f) {
            continue;
        }
        let key = fold_key(&r.storage.file_path(f));
        assert!(!dirs.contains(&key), "{when}: file {f} at a directory: {key}");
        if let Some(g) = seen.insert(key.clone(), f) {
            panic!("{when}: files {g} and {f} both at {key}");
        }
    }
}

/// The reviewer's reproductions: files `x` and `x.!ut` (and `X.!UT`, one name on Windows and
/// macOS) of one torrent. `x`, incomplete, may not take `.!ut`, which is the other file's name:
/// it stays plain, whichever completes first, and nothing is written over the other.
#[test]
fn a_file_never_takes_another_files_name_with_the_suffix() {
    for other in ["x.!ut", "X.!UT", "x.!ut.pa-export"] {
        let mut r = rig("names-sibling", &[("x", 32768), (other, 32768)], Vec::new());
        r.storage.init_names(&[true, true]);
        assert_eq!(r.storage.suffix(0), Suffix::Plain, "{other}");
        assert_eq!(r.storage.suffix(1), Suffix::Ut);
        assert!(r.check(CheckMode::Full).have.none_set());
        // the second file completes first; x has nothing on disk yet
        r.write(&[2, 3]);
        assert_eq!(r.listing(), [format!("{other}.!ut")]);
        assert_eq!(r.names(&[true, false]), (Vec::new(), false));
        assert_eq!(r.listing(), [other]);
        assert_distinct(&r, other);
        // now x's pieces: under its plain name, beside the other
        r.write(&[0, 1]);
        let mut both = vec!["x", other];
        both.sort();
        assert_eq!(r.listing(), both);
        assert_eq!(r.read(2), r.piece_data(2), "{other}: the other file is intact");
        assert_eq!(r.read(0), r.piece_data(0));
        assert_eq!(r.names(&[false, false]), (Vec::new(), false));
        assert_eq!(std::fs::read(r.path("x")).unwrap(), r.contents[0]);
        assert_eq!(std::fs::read(r.path(other)).unwrap(), r.contents[1]);
        assert!(r.check(CheckMode::Full).have.all_set());
    }
}

/// The same at a restart: resume data with `x.!ut` complete and `x` not gave both files one
/// name at once.
#[test]
fn a_restart_never_gives_two_files_one_name() {
    let r = rig("names-sibling-restart", &[("x", 32768), ("x.!ut", 32768)], Vec::new());
    std::fs::create_dir_all(r.dir.join("test")).unwrap();
    std::fs::write(r.path("x.!ut"), &r.contents[1]).unwrap();
    r.storage.init_names(&[true, false]);
    assert_ne!(r.storage.file_path(0), r.storage.file_path(1));
    let have = r.have(&[2, 3]);
    let res = r.check(CheckMode::Resume(have.clone()));
    assert!(!res.resume_failed && res.have == have, "{:?}", res.missing);
    assert_distinct(&r, "after the check");
    r.write(&[0, 1]);
    assert_eq!(r.read(2), r.piece_data(2), "the other file is intact");
    assert_eq!(r.listing(), ["x", "x.!ut"]);
    assert!(r.check(CheckMode::Full).have.all_set());
}

/// With the option off (the default), a file not on disk is never found under another file's
/// name: `x.!qB`, a complete file of the torrent, is not taken for `x`'s partial and renamed to
/// `x`. Nor under a directory's.
#[test]
fn the_probe_never_takes_another_files_name() {
    let mut r = rig("names-sibling-qb", &[("x", 32768), ("x.!qB", 32768)], Vec::new());
    std::fs::create_dir_all(r.dir.join("test")).unwrap();
    std::fs::write(r.path("x.!qB"), &r.contents[1]).unwrap();
    r.storage.init_names(&[false, false]);
    let have = r.have(&[2, 3]);
    let res = r.check(CheckMode::Resume(have.clone()));
    assert_eq!(res.have, have);
    assert_eq!(r.storage.suffix(0), Suffix::Plain);
    assert_eq!(r.names(&[false, false]), (Vec::new(), false));
    assert_eq!(r.listing(), ["x.!qB"]);
    assert_eq!(std::fs::read(r.path("x.!qB")).unwrap(), r.contents[1]);
    // a full check: the same
    r.restart(&[false, false]);
    assert_eq!(wanted(&r.check(CheckMode::Full).have), [2, 3]);
    assert_eq!(r.storage.suffix(0), Suffix::Plain);
    r.write(&[0, 1]);
    assert_eq!(r.listing(), ["x", "x.!qB"]);

    // a directory named like the suffixed file
    let mut r = rig("names-sibling-dir", &[("x", 32768), ("x.!ut/y", 32768)], Vec::new());
    r.storage.init_names(&[true, true]);
    assert_eq!(r.storage.suffix(0), Suffix::Plain);
    r.check(CheckMode::Full);
    r.write(&[0, 2, 3]);
    assert_eq!(r.listing(), ["x", "x.!ut/y.!ut"]);
    assert_eq!(r.names(&[true, false]), (Vec::new(), false));
    r.write(&[1]);
    assert_eq!(r.names(&[false, false]), (Vec::new(), false));
    assert_eq!(r.listing(), ["x", "x.!ut/y"]);
    assert!(r.check(CheckMode::Full).have.all_set());
}

#[test]
fn an_export_preserves_unlisted_files_in_its_temporary_names() {
    for name in ["b.pa-export", ".1.pa-export"] {
        let mut files = vec![("a", 40_000), ("b", 50_000), ("c", 30_000)];
        if name.starts_with('.') {
            files[2].0 = "b.pa-export";
        }
        let mut r = rig("names-export-unlisted", &files, vec![4, 0, 4]);
        r.check(CheckMode::Full);
        r.write(&[0, 1, 2, 5, 6, 7]);
        std::fs::write(r.path(name), b"user file").unwrap();
        r.disk.async_set_file_priority(&r.storage, vec![4, 4, 4]);
        r.write(&[3, 4]);
        assert_eq!(std::fs::read(r.path("b")).unwrap(), r.contents[1]);
        r.delete();
        assert_eq!(r.listing(), [name]);
        assert_eq!(std::fs::read(r.path(name)).unwrap(), b"user file");
    }
}

/// A temporary export must avoid reserved torrent paths too.
#[test]
fn an_export_never_takes_another_files_name() {
    let files: &[(&str, usize)] = &[("a", 40_000), ("b", 50_000), ("b.pa-export", 30_000)];
    let mut r = rig("names-export-sibling", files, vec![4, 0, 4]);
    r.storage.init_names(&[false; 3]);
    r.check(CheckMode::Full);
    r.write(&[0, 1, 2, 5, 6, 7]);
    assert_eq!(r.listing(), ["a", "b.pa-export"]);
    r.disk.async_set_file_priority(&r.storage, vec![4, 4, 4]);
    r.write(&[3, 4]);
    assert_eq!(r.listing(), ["a", "b", "b.pa-export"]);
    assert_eq!(std::fs::read(r.path("b.pa-export")).unwrap(), r.contents[2]);
    assert_eq!(std::fs::read(r.path("b")).unwrap(), r.contents[1]);
    assert!(r.check(CheckMode::Full).have.all_set());
}

/// A user's rename to a name whose `.!ut` is another file of the torrent: the file goes plain;
/// to another file's name (the one it has now, or its plain one): refused, and never taken
/// for the file's.
#[test]
fn a_user_rename_never_takes_another_files_name() {
    let files: &[(&str, usize)] = &[("a", 40_000), ("b", 50_000), ("z.!ut", 30_000)];
    let mut r = rig("names-rename-sibling", files, Vec::new());
    r.storage.init_names(&[true; 3]);
    r.check(CheckMode::Full);
    r.write(&[0, 1, 6]);
    assert_eq!(r.listing(), ["a.!ut", "z.!ut.!ut"]);
    // a, incomplete, renamed to z: `z.!ut` is file 2's name, so it is plain
    r.disk.async_rename_file(&r.storage, 0, "test/z".into());
    assert!(renamed(&r.rx).1.is_none());
    assert_eq!(r.storage.suffix(0), Suffix::Plain);
    assert_eq!(r.listing(), ["z", "z.!ut.!ut"]);
    assert_distinct(&r, "renamed");
    // b (not on disk) to file 2's plain name, or to the name it has now: refused
    for name in ["test/z.!ut", "test/Z.!UT", "test/z.!ut.!ut"] {
        r.disk.async_rename_file(&r.storage, 1, name.into());
        let (_, e) = renamed(&r.rx);
        assert!(e.is_some_and(|(_, e)| e.to_string().contains("another file")), "{name}");
    }
    // file 2 renamed to y: z may carry `.!ut` again (the names job gives it)
    r.disk.async_rename_file(&r.storage, 2, "test/y".into());
    assert!(renamed(&r.rx).1.is_none());
    assert_eq!(r.listing(), ["y.!ut", "z"]);
    assert!(r.storage.may_suffix(0, &r.storage.base_path(0)));
    assert_eq!(r.names(&[true, true, true]), (Vec::new(), false));
    assert_eq!(r.listing(), ["y.!ut", "z.!ut"]);
    r.write(&[2, 3, 4, 5, 7]);
    assert_eq!(r.names(&[false; 3]), (Vec::new(), false));
    assert_eq!(r.listing(), ["b", "y", "z"]);
    for (i, n) in ["z", "b", "y"].iter().enumerate() {
        assert_eq!(std::fs::read(r.path(n)).unwrap(), r.contents[i], "{n}");
    }
}

#[test]
fn paths_are_compared_as_the_file_systems_do() {
    assert_eq!(fold_key(Path::new("A/B.!UT")), "a/b.!ut");
    assert_eq!(fold_key(Path::new("a\\B")), "a/b");
    assert_eq!(fold_key(Path::new("/x/ΣΑ/straße")), "/x/σα/strasse");
    assert_eq!(fold_key(Path::new("x.!ut. .")), if cfg!(windows) { "x.!ut" } else { "x.!ut. ." });
    assert!(looks_suffixed("x.!qb") && looks_suffixed("x.!ut.pa-export") && !looks_suffixed("x.ut"));
    assert!(any_looks_suffixed("d.!UT/x") && any_looks_suffixed("c:\\d\\X.PA-EXPORT"));
    assert!(!any_looks_suffixed("d/x!") && !any_looks_suffixed("a-b/c") && !any_looks_suffixed(""));
}

/// xorshift64*: a fixed sequence for the property test, without a dependency.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// Security review 2026-11-16, property style: torrents of files named like each other's
/// suffixed names (`n`, `n.!ut`, `n.!qB`, `n.!ut.pa-export`, other cases, directories named so),
/// with files of other clients under those names on disk, the option on and off, downloaded with
/// names jobs in between and restarted with names that disagree with the pieces: at every step
/// no two files are at one path and none is at a directory, and every file ends with its data.
#[test]
fn files_named_like_suffixed_ones_never_share_a_path() {
    const POOL: &[&str] = &[
        "n",
        "n.!ut",
        "n.!qB",
        "n.!ut.pa-export",
        "n.pa-export",
        "N.!UT",
        "n.!QB",
        "n.!ut.!ut",
        "n.!ut.!qB",
        "n.!qB.pa-export",
        "n.!ut/m",
        "n.!qB/m.!ut",
        "d/n",
        "d/n.!ut",
        "D/N.!Ut",
        "d.!ut/n",
        "m",
        "m.!ut",
    ];
    let mut rng = Rng(0x5eed_d77f_1e5a_0001);
    for case in 0..40 {
        let on = case % 2 == 0;
        let mut names: Vec<&str> = Vec::new();
        for _ in 0..2 + rng.below(5) {
            let n = POOL[rng.below(POOL.len())];
            if !names.contains(&n) {
                names.push(n);
            }
        }
        let files: Vec<(&str, usize)> = names.iter().map(|&n| (n, 1 + rng.below(40_000))).collect();
        let when = |s: &str| format!("case {case} {files:?} on {on}: {s}");
        let mut r = rig("names-prop", &files, Vec::new());
        let fs = r.info.files();
        let n = fs.num_files();
        let flags = |r: &Rig, have: &Bitfield| if on { r.incomplete(have) } else { vec![false; n] };
        r.storage.init_names(&flags(&r, &r.have(&[])));
        assert_distinct(&r, &when("new"));

        // another client's files (or this one's) under the names, some whole, some not
        let mut dirs = std::collections::HashSet::new();
        for f in 0..n {
            let mut d = r.storage.base_path(f);
            while d.pop() {
                dirs.insert(fold_key(&d));
            }
        }
        let mut placed = Vec::new();
        for f in 0..n {
            if rng.below(3) != 0 {
                continue;
            }
            let s = [Suffix::Plain, Suffix::Ut, Suffix::Qb][rng.below(3)];
            let p = with_suffix(r.storage.base_path(f), s);
            if dirs.contains(&fold_key(&p)) || found(&p) {
                continue;
            }
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            let data = &r.contents[f];
            std::fs::write(&p, &data[..if rng.below(2) == 0 { data.len() } else { data.len() / 2 }]).unwrap();
            placed.push(p);
        }
        let res = r.check(CheckMode::Full);
        assert_distinct(&r, &when("checked"));
        let mut have = res.have.clone();
        r.names(&flags(&r, &have));
        assert_distinct(&r, &when("names after the check"));

        // the rest of the pieces in a random order, names jobs now and then
        let mut missing: Vec<u32> = (0..r.info.num_pieces()).filter(|&p| !have.get(p as usize)).collect();
        while !missing.is_empty() {
            let p = missing.swap_remove(rng.below(missing.len()));
            r.write(&[p]);
            have.set(p as usize, true);
            if rng.below(2) == 0 {
                r.names(&flags(&r, &have));
                assert_distinct(&r, &when(&format!("names after piece {p}")));
            }
        }
        r.names(&vec![false; n]);
        assert_distinct(&r, &when("complete"));
        let data_ok = |r: &Rig, s: &str| {
            for f in 0..n {
                let on_disk = std::fs::read(r.storage.file_path(f)).unwrap();
                assert!(on_disk.len() >= files[f].1, "{}", when(s));
                assert_eq!(&on_disk[..files[f].1], &r.contents[f][..], "{}: file {f}", when(s));
            }
        };
        data_ok(&r, "complete");
        // (a file put there that no file of the torrent took is gone before the restarts: one
        // under the name a restart expects is taken first, as it should be)
        let used: Vec<String> = (0..n).map(|f| fold_key(&r.storage.file_path(f))).collect();
        for p in placed.iter().filter(|p| !used.contains(&fold_key(p))) {
            let _ = std::fs::remove_file(p);
        }

        // restarts with names that disagree with the pieces (a crash, the option turned)
        for _ in 0..2 {
            let guess: Vec<bool> = (0..n).map(|_| rng.below(2) == 0).collect();
            r.restart(&guess);
            assert_distinct(&r, &when("restarted"));
            let res = r.check(CheckMode::Resume(have.clone()));
            assert!(!res.resume_failed && res.have.all_set(), "{}", when("resume"));
            assert_distinct(&r, &when("resume checked"));
            r.names(&guess);
            assert_distinct(&r, &when("names after a restart"));
            data_ok(&r, "restarted");
        }
        r.names(&vec![false; n]);
        assert!(r.check(CheckMode::Full).have.all_set(), "{}", when("full check"));
    }
}

#[test]
fn a_skipped_file_unskipped_mid_download_is_exported_under_its_name() {
    let mut r = rig("names-part", FILES, vec![4, 0, 4]);
    r.storage.init_names(&[true; 3]);
    r.check(CheckMode::Full);
    // the pieces shared with b go to the part file as before
    r.write(&[0, 1, 2, 5, 6, 7]);
    let have = r.have(&[0, 1, 2, 5, 6, 7]);
    assert!(r.names(&r.incomplete(&have)).0.is_empty());
    let part = format!(".{}.parts", r.info.info_hash().to_hex());
    assert!(r.dir.join(&part).exists());
    assert_eq!(r.listing(), ["a", "c"], "b, skipped, has no file");
    // 0 -> normal: b's blocks leave the part file into b.!ut
    r.disk.async_set_file_priority(&r.storage, vec![4, 4, 4]);
    r.write(&[3]);
    assert_eq!(r.listing(), ["a", "b.!ut", "c"]);
    r.write(&[4]);
    assert_eq!(r.names(&[false; 3]), (Vec::new(), false));
    assert_eq!(std::fs::read(r.path("b")).unwrap(), r.contents[1]);
    assert!(!r.dir.join(&part).exists());
    assert!(r.check(CheckMode::Full).have.all_set());
}

/// The review's F1, on the disk threads: a new storage's check runs on a checking thread and is
/// not ordered against the old storage's barriers on the I/O threads, so the engine starts the
/// new storage only once the old one's names job has answered (`Engine::start_torrent`). What
/// that relies on: the answer comes once the rename is done, before the release's, however many
/// writes the job waited behind, and a storage made after it finds the file under its new name
/// (made before it, it found `a.!ut`, which the old storage then renamed away).
#[test]
fn a_storage_made_after_the_names_answer_finds_the_new_names() {
    let mut r = rig("names-race", FILES, Vec::new());
    r.storage.init_names(&[true; 3]);
    r.check(CheckMode::Full);
    r.write(&[0, 1, 2]);
    assert_eq!(r.listing(), ["a.!ut", "b.!ut"]);
    // a backlog of writes (b's piece 3, again and again), a's name, the release
    let block = r.all[3 * BLOCK_SIZE as usize..4 * BLOCK_SIZE as usize].to_vec();
    for _ in 0..6000 {
        r.disk.async_write(&r.storage, 3, 0, block.clone());
    }
    let have = r.have(&[0, 1, 2]);
    r.disk.async_set_names(&r.storage, r.incomplete(&have));
    r.disk.async_fence(&r.storage, FenceAction::Release);
    loop {
        match next(&r.rx) {
            Completion::Names { failed, pending, .. } => {
                assert!(failed.is_empty() && !pending, "{failed:?}");
                break;
            }
            Completion::Fenced { .. } => panic!("released before the names answer"),
            _ => {}
        }
    }
    assert!(r.path("a").exists() && !r.path("a.!ut").exists());
    // the start the engine held back: a is complete in the pieces it saved
    let prio = r.storage.lock_files().priority.clone();
    r.storage = r.disk.new_storage(r.storage.save_path(), r.info.clone(), prio);
    r.storage.init_names(&r.incomplete(&have));
    r.disk.async_check(&r.storage, CheckMode::Resume(have.clone()));
    let (mut res, mut released) = (None, false);
    while res.is_none() || !released {
        match next(&r.rx) {
            Completion::Checked { result, .. } => res = Some(result.unwrap()),
            // (the old storage's writes end before its release)
            Completion::Fenced { .. } => released = true,
            _ => {}
        }
    }
    let res = res.unwrap();
    assert!(!res.resume_failed && res.missing.is_empty() && res.names.is_empty(), "{:?}", res.names);
    assert_eq!(res.have, have);
    assert_eq!(r.storage.suffix(0), Suffix::Plain);
    assert!(!r.storage.names_differ(&r.incomplete(&have)));
    assert_eq!(r.read(0), r.piece_data(0));
    assert_eq!(r.listing(), ["a", "b.!ut"]);
}

/// The review's F2: Relocate of a file that is not on disk points the torrent at the file the
/// user picked, under the name it has there (plain, or another client's partial); a check
/// counts it, and it ends under the plain name with nothing beside it.
#[test]
fn relocating_a_file_not_on_disk_onto_an_existing_file_uses_it() {
    let mut r = rig("names-relocate", FILES, Vec::new());
    r.storage.init_names(&[true; 3]);
    r.check(CheckMode::Full);
    let other = r.dir.join("other");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("a-copy"), &r.contents[0]).unwrap();
    std::fs::write(other.join("c-copy.!qB"), &r.contents[2]).unwrap();
    for (f, name) in [(0, "a-copy"), (2, "c-copy")] {
        r.disk.async_rename_file(&r.storage, f, other.join(name).to_string_lossy().into_owned());
        assert!(renamed(&r.rx).1.is_none());
    }
    assert_eq!(r.storage.suffix(0), Suffix::Plain, "the plain file there is used");
    assert_eq!(r.storage.suffix(2), Suffix::Qb);
    // Force Re-Check: a's pieces and c's (piece 2 and 5 also need b's)
    let res = r.check(CheckMode::Full);
    assert_eq!(wanted(&res.have), [0, 1, 6, 7]);
    assert!(r.names(&r.incomplete(&res.have)).0.is_empty());
    assert_eq!(files_in(&other), ["a-copy.!ut", "c-copy.!ut"]);
    r.write(&[2, 3, 4, 5]);
    assert_eq!(r.names(&[false; 3]), (Vec::new(), false));
    assert_eq!(files_in(&other), ["a-copy", "c-copy"], "nothing beside them");
    assert_eq!(r.listing(), ["b"]);
    assert_eq!(std::fs::read(other.join("a-copy")).unwrap(), r.contents[0]);
    assert_eq!(std::fs::read(other.join("c-copy")).unwrap(), r.contents[2]);
    assert!(r.check(CheckMode::Full).have.all_set());
}

/// The review's F4: a move that replaces files takes the place of a plain file of the same name
/// with our `.!ut` one (as it replaced it before `.!ut`), a file not on disk here is used under
/// the name it has there, and one that does not replace keeps a file there under any name.
#[test]
fn moves_replace_files_of_the_same_name_and_use_those_they_keep() {
    let mut r = rig("names-move-replace", FILES, Vec::new());
    r.storage.init_names(&[true; 3]);
    r.check(CheckMode::Full);
    r.write(&[0, 1]);
    assert_eq!(r.listing(), ["a.!ut"]);
    let to = r.dir.join("to");
    std::fs::create_dir_all(to.join("test")).unwrap();
    std::fs::write(to.join("test/a"), b"replaced").unwrap();
    std::fs::write(to.join("test/c"), &r.contents[2]).unwrap();
    let path = to.to_string_lossy().into_owned();
    r.disk.async_move_storage(&r.storage, path, MoveFlags::AlwaysReplaceFiles);
    assert_eq!(moved(&r.rx).0, MoveStatus::NoError);
    assert_eq!(files_in(&to.join("test")), ["a.!ut", "c"]);
    assert_eq!((r.storage.suffix(0), r.storage.suffix(2)), (Suffix::Ut, Suffix::Plain));
    assert_eq!(r.read(0), r.piece_data(0));
    assert_eq!(wanted(&r.check(CheckMode::Full).have), [0, 1, 6, 7]);
    r.write(&[2, 3, 4, 5]);
    assert_eq!(r.names(&[false; 3]), (Vec::new(), false));
    assert_eq!(files_in(&to.join("test")), ["a", "b", "c"]);
    assert!(r.check(CheckMode::Full).have.all_set());

    // not replacing: a file there under its plain name is kept (ours stays behind) and used
    let mut r = rig("names-move-keep", FILES, Vec::new());
    r.storage.init_names(&[true; 3]);
    r.check(CheckMode::Full);
    r.write(&[0, 1]);
    let to = r.dir.join("to");
    std::fs::create_dir_all(to.join("test")).unwrap();
    std::fs::write(to.join("test/a"), &r.contents[0]).unwrap();
    let path = to.to_string_lossy().into_owned();
    r.disk.async_move_storage(&r.storage, path, MoveFlags::DontReplace);
    assert_eq!(moved(&r.rx).0, MoveStatus::NeedFullCheck);
    assert_eq!(files_in(&to.join("test")), ["a"]);
    assert_eq!(r.storage.suffix(0), Suffix::Plain);
    assert_eq!(wanted(&r.check(CheckMode::Full).have), [0, 1]);

    // failing if anything exists: a plain file there counts
    let mut r = rig("names-move-fail", FILES, Vec::new());
    r.storage.init_names(&[true; 3]);
    r.check(CheckMode::Full);
    r.write(&[0, 1]);
    let to = r.dir.join("to");
    std::fs::create_dir_all(to.join("test")).unwrap();
    std::fs::write(to.join("test/a"), b"someone's").unwrap();
    let path = to.to_string_lossy().into_owned();
    r.disk.async_move_storage(&r.storage, path, MoveFlags::FailIfExist);
    let (status, _, error) = moved(&r.rx);
    assert_eq!(status, MoveStatus::FileExist);
    assert!(error.is_some_and(|e| e.file.ends_with('a')));
    assert_eq!(r.listing(), ["a.!ut"]);
}

#[cfg(unix)]
#[test]
fn finishing_a_rename_does_not_authorize_deleting_a_users_link() {
    for (incomplete, recheck) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut r = rig("names-linked-alias", &[("item", 4)], Vec::new());
        r.storage.init_names(&[incomplete]);
        r.write(&[0]);
        r.disk.pool.release(r.storage.id);
        let (original, alias) = if incomplete { ("item.!ut", "item") } else { ("item", "item.!ut") };
        std::fs::hard_link(r.path(original), r.path(alias)).unwrap();
        r.restart(&[true]);
        assert_eq!(r.names(&[false]), (Vec::new(), false));
        if recheck {
            r.restart(&[false]);
            assert!(r.check(CheckMode::Full).have.all_set());
        }
        r.delete();
        assert_eq!(std::fs::read(r.path(alias)).unwrap(), r.contents[0]);
        assert!(!r.path(original).exists());
    }
}

/// A Unix rename to the name a file should have is a hard link plus an unlink: one cut short
/// between them (a crash) leaves both names on one file. The next names job finishes it.
#[cfg(unix)]
#[test]
fn a_rename_cut_short_between_link_and_unlink_is_finished() {
    let mut r = rig("names-link", &[("a", BLOCK_SIZE as usize * 2)], Vec::new());
    r.storage.init_names(&[true]);
    r.write(&[0, 1]);
    r.disk.pool.release(r.storage.id);
    std::fs::hard_link(r.path("a.!ut"), r.path("a")).unwrap();
    // Resume still has the verified incomplete name before the interrupted rename.
    r.restart(&[true]);
    assert_eq!(r.storage.suffix(0), Suffix::Ut);
    assert_eq!(r.names(&[false]), (Vec::new(), false));
    assert_eq!(r.listing(), ["a"]);
    assert_eq!(std::fs::read(r.path("a")).unwrap(), r.contents[0]);
    // a different file of the name: refused as before, not deleted
    std::fs::write(r.path("a.!ut"), b"another").unwrap();
    r.storage.set_suffix(0, Suffix::Ut);
    let (failed, pending) = r.names(&[false]);
    assert!(!pending && failed.len() == 1, "{failed:?}");
    assert_eq!(std::fs::read(r.path("a.!ut")).unwrap(), b"another");
}

/// The review's F6: the probe's look at each file serves the check of the resume data, but a
/// file the probe did not find is looked at again: one unskipped while the torrent was stopped
/// is taken out of the part file between the two, and counts.
#[test]
fn a_file_unskipped_while_stopped_counts_for_the_resume_data() {
    let mut r = rig("names-unskip-stopped", FILES, vec![4, 0, 4]);
    r.storage.init_names(&[true; 3]);
    r.check(CheckMode::Full);
    r.write(&[0, 1, 2, 5, 6, 7]);
    let have = r.have(&[0, 1, 2, 5, 6, 7]);
    assert!(r.names(&r.incomplete(&have)).0.is_empty());
    assert_eq!(r.listing(), ["a", "c"]);
    r.restart_with(&r.incomplete(&have), vec![4, 4, 4]);
    let res = r.check(CheckMode::Resume(have.clone()));
    assert!(!res.resume_failed && res.missing.is_empty(), "{:?}", res.missing);
    assert_eq!(res.have, have);
    assert_eq!(r.listing(), ["a", "b.!ut", "c"]);
    r.write(&[3, 4]);
    assert_eq!(r.names(&[false; 3]), (Vec::new(), false));
    assert_eq!(std::fs::read(r.path("b")).unwrap(), r.contents[1]);
}

/// The review's F7: a file is taken out of the part file under its name plus `.pa-export`, so a
/// name too long for that after `.!ut` (here a user's 243-byte one) stays plain.
#[test]
fn a_long_name_unskipped_is_exported_within_the_name_limit() {
    let mut r = rig("names-long-export", FILES, vec![4, 0, 4]);
    r.storage.init_names(&[true; 3]);
    r.check(CheckMode::Full);
    let long = format!("test/{}.bin", "l".repeat(239));
    r.disk.async_rename_file(&r.storage, 1, long.clone());
    assert!(renamed(&r.rx).1.is_none());
    assert_eq!(r.storage.suffix(1), Suffix::Plain);
    r.write(&[0, 1, 2, 5, 6, 7]);
    r.disk.async_set_file_priority(&r.storage, vec![4, 4, 4]);
    r.write(&[3, 4]);
    assert_eq!(std::fs::read(r.dir.join(&long)).unwrap(), r.contents[1]);
    // a `.!ut` partial of such a name (another client's) is still found, and loses it once complete
    let mut r = rig("names-long-found", FILES, Vec::new());
    std::fs::create_dir_all(r.dir.join("test")).unwrap();
    let name = format!("{}.bin", "m".repeat(240));
    r.disk.async_rename_file(&r.storage, 0, format!("test/{name}"));
    assert!(renamed(&r.rx).1.is_none());
    std::fs::write(r.path(&format!("{name}.!ut")), &r.contents[0]).unwrap();
    r.storage.probed.store(false, Ordering::Relaxed);
    let res = r.check(CheckMode::Full);
    assert_eq!(wanted(&res.have), [0, 1]);
    assert_eq!(r.storage.suffix(0), Suffix::Ut);
    assert!(r.names(&r.incomplete(&res.have)).0.is_empty());
    assert_eq!(r.listing(), [format!("{name}.!ut")], "kept while incomplete");
    r.write(&[2]);
    assert!(r.names(&r.incomplete(&r.have(&[0, 1, 2]))).0.is_empty());
    assert_eq!(r.listing(), ["b.!ut".to_owned(), name]);
}
