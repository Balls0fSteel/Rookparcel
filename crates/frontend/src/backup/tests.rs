//! The backup's way out and back in: export, the checks, the restores.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rookparcel_core::library::{self, LibraryTorrent, TorrentRecord};
use rookparcel_core::metainfo::{CreateFlags, CreateTorrent, FileFlags, FileStorage, TorrentInfo};
use rookparcel_core::{InfoHashes, Sha1Hash, TorrentSource};

use super::export::{self, Options};
use super::read::{from_files, from_zip};
use super::report::Report;
use super::*;
use crate::prefs::Prefs;

mod exchange;

pub(crate) fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("rookparcel-backup-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A two-file torrent of 3 pieces: its `.torrent` and its hashes.
fn torrent(name: &str) -> (Vec<u8>, InfoHashes) {
    let mut fs = FileStorage::new();
    for f in ["a", "b"] {
        fs.add_file(&format!("{name}/{f}.bin"), 20_000, FileFlags::empty(), 0, "", None).unwrap();
    }
    let mut ct = CreateTorrent::new(fs, 16384, CreateFlags::V1_ONLY).unwrap();
    for p in 0..ct.num_pieces() {
        ct.set_hash(p, Sha1Hash([p as u8 + 1; 20])).unwrap();
    }
    let bytes = ct.generate_buf().unwrap();
    let h = TorrentInfo::from_bytes(&bytes).unwrap().info_hashes();
    (bytes, h)
}

fn record(h: InfoHashes, name: &str, save: &str, extra: &str) -> TorrentRecord {
    let text = format!(
        "{}\ninfo_hash={}\nname={name}\nsave_path={save}\n{extra}",
        library::RECORD_HEADER,
        h.v1.unwrap().to_hex()
    );
    TorrentRecord::from_text(&text).unwrap().0
}

/// A Windows-layout profile in `dir`: settings with a secret, a label, a theme, a remote
/// window, an RSS file; a library of one torrent with metadata (all pieces claimed) and one
/// magnet still waiting for it. Returns the torrent's and the magnet's keys.
fn profile(dir: &Path) -> (String, String) {
    profile_in(dir, &dir.join("state"), "/data/tv", "/data/new")
}

fn profile_in(dir: &Path, state: &Path, tv: &str, new: &str) -> (String, String) {
    std::fs::create_dir_all(dir).unwrap();
    let (bytes, h) = torrent("show");
    let (_, magnet) = torrent("other");
    let parts = library::parse_torrent_file(&bytes).unwrap();
    let t = record(h, "show", tv, "num_pieces=3\npiece_length=16384\npieces=all\nfile=1 /etc/passwd\n");
    let m = record(magnet, "other", new, "tracker=0 udp://t:80\npaused=1\nauto_managed=0\n");
    let (tk, mk) = (t.key(), m.key());
    let lib = vec![
        LibraryTorrent { key: tk.clone(), record: t, info: Some(parts.info), layers: None },
        LibraryTorrent { key: mk.clone(), record: m, info: None, layers: None },
    ];
    library::write(state, None, &lib).unwrap();
    let ini = format!(
        "dir.download={tv}\nadd.recent_dirs={tv}|{new}\nlt.proxy_password=hunter2\nwebui.password=pw\n\
         trackers.url=https://user:pass@lists.example/t.txt\ntorrent.{tk}.label=TV\ntorrent.{mk}.tags=x,y\n\
         torrent.{}.label=gone\nui.lock_pin=1234\n",
        "0".repeat(40)
    );
    std::fs::write(dir.join("rookparcel.ini"), ini).unwrap();
    std::fs::write(dir.join("rss.dat"), crate::rss::RssDownloader::default().to_bencode()).unwrap();
    std::fs::create_dir_all(dir.join("webui/themes")).unwrap();
    std::fs::write(dir.join("webui/themes/blue.css"), "body{}").unwrap();
    std::fs::write(dir.join("webui/themes/notes.txt"), "not a theme").unwrap();
    std::fs::create_dir_all(dir.join("remote/nas_8080")).unwrap();
    std::fs::write(dir.join("remote/nas_8080/rookparcel.ini"), "ui.theme=dark\nwebui.password=x\n").unwrap();
    std::fs::write(dir.join("remote.ini"), "remote.host=nas\n").unwrap();
    std::fs::write(dir.join("dht_state.dat"), "cache").unwrap();
    (tk, mk)
}

fn export_of(dir: &Path, secrets: bool) -> Backup {
    let layout = Layout::win32(dir.to_path_buf(), None, None);
    export_layout(&layout, secrets)
}

fn export_layout(layout: &Layout, secrets: bool) -> Backup {
    let prefs = Prefs::from_text(&std::fs::read_to_string(layout.settings.join("rookparcel.ini")).unwrap());
    let lib = library::read(&layout.library, None).unwrap();
    export::collect(layout, &prefs, lib, Options { secrets }, 1_797_000_000)
}

fn files_of(zip: &[u8]) -> BTreeMap<String, Vec<u8>> {
    rookparcel_core::util::zip::read(zip, rookparcel_core::util::zip::Limits::DEFAULT)
        .unwrap()
        .into_iter()
        .map(|e| (e.name, e.data))
        .collect()
}

fn text_of(files: &BTreeMap<String, Vec<u8>>, name: &str) -> String {
    String::from_utf8(files[name].clone()).unwrap()
}

#[test]
fn export_holds_what_it_should() {
    let dir = temp("export");
    let (tk, mk) = profile(&dir);
    let zip = export::to_zip(&export_of(&dir, false)).unwrap();
    let files = files_of(&zip);
    let names: Vec<&str> = files.keys().map(String::as_str).collect();
    let want = [
        README.to_owned(),
        MANIFEST.to_owned(),
        "settings/remote.ini".to_owned(),
        "settings/remote/nas_8080/rookparcel.ini".to_owned(),
        SETTINGS.to_owned(),
        "settings/rss.dat".to_owned(),
        "settings/webui/themes/blue.css".to_owned(),
        format!("torrents/{mk}.ini"),
        format!("torrents/{tk}.ini"),
        format!("torrents/{tk}.torrent"),
    ];
    let mut want: Vec<&str> = want.iter().map(String::as_str).collect();
    want.sort();
    assert_eq!(names, want);
    let settings = text_of(&files, SETTINGS);
    // no secrets, no per-torrent values, no subscription password; paths as they are
    for gone in ["hunter2", "webui.password", "ui.lock_pin", "torrent.", "user:pass"] {
        assert!(!settings.contains(gone), "{gone} in\n{settings}");
    }
    assert!(
        settings.contains("dir.download=/data/tv\n")
            && settings.contains("trackers.url=https://lists.example/t.txt"),
        "{settings}"
    );
    assert!(!text_of(&files, "settings/remote/nas_8080/rookparcel.ini").contains("webui.password"));
    let rec = text_of(&files, &format!("torrents/{tk}.ini"));
    assert!(rec.contains("pref.label=TV\n") && rec.contains("pieces=all\n"), "{rec}");
    assert!(text_of(&files, &format!("torrents/{mk}.ini")).contains("pref.tags=x,y\n"));
    let manifest = text_of(&files, MANIFEST);
    assert!(
        manifest.contains("format=rookparcel-backup\nversion=1\n")
            && manifest.contains("secrets=0\ntorrents=2\n"),
        "{manifest}"
    );
    assert!(manifest.contains(&format!("sha256.{SETTINGS}=")), "{manifest}");
    // the same profile gives the same bytes
    assert_eq!(export::to_zip(&export_of(&dir, false)).unwrap(), zip);
    // with secrets, in plain text
    let with = files_of(&export::to_zip(&export_of(&dir, true)).unwrap());
    let settings = text_of(&with, SETTINGS);
    assert!(
        settings.contains("lt.proxy_password=hunter2\n") && settings.contains("ui.lock_pin=1234\n"),
        "{settings}"
    );
    assert!(text_of(&with, MANIFEST).contains("secrets=1\n"));
}

#[test]
fn a_backup_reads_back_as_it_was_written() {
    let dir = temp("round-trip");
    let (tk, mk) = profile(&dir);
    let b = export_of(&dir, true);
    let zip = export::to_zip(&b).unwrap();
    let (back, report) = from_zip(&zip).unwrap();
    assert!(report.is_clean(), "{}", report.text(""));
    assert_eq!(back.settings, b.settings);
    assert_eq!(back.files, b.files);
    assert_eq!(back.torrents.len(), 2);
    let t = back.torrents.iter().find(|t| t.key() == tk).unwrap();
    assert_eq!(t.prefs, [("label".to_owned(), "TV".to_owned())]);
    assert!(t.info.is_some() && t.record.is_complete());
    assert!(back.torrents.iter().find(|t| t.key() == mk).unwrap().info.is_none());
    // and makes the same zip again
    assert_eq!(export::to_zip(&back).unwrap(), zip);
}

#[test]
fn zips_packed_again_by_other_tools_still_read() {
    let dir = temp("repacked");
    profile(&dir);
    let files = export::zip_files(&export_of(&dir, true));
    // in a folder, with Archive Utility's and Explorer's extras
    let mut z = rookparcel_core::util::zip::ZipWriter::new();
    for (name, data) in &files {
        z.add(&format!("Rookparcel-backup/{name}"), data).unwrap();
    }
    for extra in [
        "__MACOSX/Rookparcel-backup/._rookparcel-backup.ini",
        "Rookparcel-backup/.DS_Store",
        "Rookparcel-backup/torrents/Thumbs.db",
    ] {
        z.add(extra, b"junk").unwrap();
    }
    let (b, report) = from_zip(&z.finish()).unwrap();
    assert!(report.is_clean(), "{}", report.text(""));
    assert_eq!(b.torrents.len(), 2);
}

/// The backup's files with `edit` applied, read: the report's errors as `file:line: message`.
fn refused(edit: impl FnOnce(&mut BTreeMap<String, Vec<u8>>)) -> Vec<String> {
    let dir = temp("refused");
    profile(&dir);
    let mut files: BTreeMap<String, Vec<u8>> =
        export::zip_files(&export_of(&dir, true)).into_iter().collect();
    edit(&mut files);
    let mut report = Report::default();
    from_files(files, &mut report);
    assert!(!report.is_ok(), "accepted");
    report.errors.iter().map(|e| format!("{}:{}: {}", e.file, e.line, e.message)).collect()
}

fn set_text(files: &mut BTreeMap<String, Vec<u8>>, name: &str, f: impl FnOnce(String) -> String) {
    let t = String::from_utf8(files[name].clone()).unwrap();
    files.insert(name.to_owned(), f(t).into_bytes());
}

fn torrent_key(files: &BTreeMap<String, Vec<u8>>) -> String {
    files.keys().find_map(|k| k.strip_prefix("torrents/")?.strip_suffix(".torrent")).unwrap().to_owned()
}

#[test]
fn broken_backups_are_refused_with_the_place_named() {
    let e = refused(|f| {
        f.remove(MANIFEST);
    });
    assert!(e[0].contains("not a Rookparcel backup"), "{e:?}");

    let e = refused(|f| set_text(f, MANIFEST, |t| t.replace("version=1", "version=2")));
    assert!(e.iter().any(|e| e.contains("newer Rookparcel")), "{e:?}");

    // a duplicate key and a line without =, by line number
    let e = refused(|f| set_text(f, SETTINGS, |t| format!("{t}dir.download=/x\njust words\n")));
    assert!(e.iter().any(|e| e.contains("dir.download is set twice (first on line")), "{e:?}");
    assert!(e.iter().any(|e| e.ends_with("not a key=value line") && e.starts_with(SETTINGS)), "{e:?}");

    // a value the engine cannot read
    let e = refused(|f| set_text(f, SETTINGS, |t| format!("{t}lt.connections_limit=lots\n")));
    assert!(e.iter().any(|e| e.contains("lt.connections_limit")), "{e:?}");

    // a record renamed, a record broken, a .torrent alone
    let e = refused(|f| {
        let k = torrent_key(f);
        let rec = f.remove(&format!("torrents/{k}.ini")).unwrap();
        f.insert(format!("torrents/{}.ini", "1".repeat(40)), rec);
    });
    assert!(e.iter().any(|e| e.contains("has no record beside it")), "{e:?}");
    assert!(e.iter().any(|e| e.contains("but its info_hash is")), "{e:?}");

    let e = refused(|f| {
        let k = torrent_key(f);
        set_text(f, &format!("torrents/{k}.ini"), |t| t.replace("num_pieces=3", "num_pieces=4"));
    });
    assert!(e.iter().any(|e| e.contains("num_pieces is 4, the torrent has 3")), "{e:?}");

    let e = refused(|f| {
        let k = torrent_key(f);
        set_text(f, &format!("torrents/{k}.ini"), |t| t.replace("name=show", "nmae=show"));
    });
    assert!(e.iter().any(|e| e.contains(":4: ") || e.contains("nmae")), "{e:?}");

    let e = refused(|f| {
        let k = torrent_key(f);
        f.insert(format!("torrents/{k}.torrent"), b"d4:infoi1ee".to_vec());
    });
    assert!(e.iter().any(|e| e.contains("not a .torrent that can be read")), "{e:?}");

    let e = refused(|f| {
        f.insert("settings/rss.dat".to_owned(), b"feeds=1".to_vec());
    });
    assert!(e.iter().any(|e| e.starts_with("settings/rss.dat")), "{e:?}");

    let e = refused(|f| {
        f.insert("library/stats.dat".to_owned(), b"uploaded=1".to_vec());
    });
    assert!(e.iter().any(|e| e.contains("not a statistics file")), "{e:?}");

    let e = refused(|f| {
        f.insert(SETTINGS.to_owned(), vec![0xff, 0x00, 0xc3]);
    });
    assert!(e.iter().any(|e| e.contains("not text")), "{e:?}");

    // not a zip at all
    let r = from_zip(b"PK\x03\x04 not really").unwrap_err();
    assert_eq!(r.errors[0].file, "zip");
}

#[test]
fn what_needs_a_look_is_a_warning() {
    let dir = temp("warnings");
    profile(&dir);
    let mut files: BTreeMap<String, Vec<u8>> =
        export::zip_files(&export_of(&dir, false)).into_iter().collect();
    // edited by hand: UTF-16 with a BOM and CRLF, as Notepad's "Unicode"; an extra file
    let t = String::from_utf8(files[SETTINGS].clone()).unwrap().replace('\n', "\r\n");
    let mut utf16 = vec![0xff, 0xfe];
    utf16.extend(t.encode_utf16().flat_map(u16::to_le_bytes));
    files.insert(SETTINGS.to_owned(), utf16);
    files.insert("notes.txt".to_owned(), b"mine".to_vec());
    let mut report = Report::default();
    let b = from_files(files, &mut report);
    assert!(report.is_ok(), "{}", report.text(""));
    assert_eq!(b.setting("dir.download"), Some("/data/tv"));
    let text = report.text("Check these.");
    assert!(text.starts_with("Check these.\n\nWarnings:\n"), "{text}");
    assert!(text.contains(&format!("- {SETTINGS}: edited since the export")), "{text}");
    assert!(text.contains("- notes.txt: not part of a Rookparcel backup: ignored"), "{text}");
    assert!(text.contains("exported without passwords and keys"), "{text}");
}

#[test]
fn a_new_profile_is_made_from_a_backup_and_distrusted() {
    let dir = temp("new-from");
    let (tk, mk) = profile(&dir);
    let (b, _) = from_zip(&export::to_zip(&export_of(&dir, true)).unwrap()).unwrap();
    let target = temp("new-to");
    let layout = Layout::win32(target.join("profiles").join("copy"), None, Some("copy".into()));
    restore::into_new_profile(&b, &layout).unwrap();
    // never over a profile
    assert!(restore::into_new_profile(&b, &layout).unwrap_err().contains("already holds a profile"));
    let prefs = Prefs::load_in(layout.settings.join("rookparcel.ini"), None);
    assert_eq!(prefs.get(&format!("torrent.{tk}.label")), Some("TV"));
    assert_eq!(prefs.get(&format!("torrent.{mk}.tags")), Some("x,y"));
    assert_eq!(prefs.get("lt.proxy_password"), Some("hunter2"));
    assert!(layout.settings.join("webui/themes/blue.css").is_file());
    assert!(layout.settings.join("remote/nas_8080/rookparcel.ini").is_file());
    let lib = library::read(&layout.library, None).unwrap();
    assert_eq!(lib.torrents.len(), 2);
    let t = lib.torrents.iter().find(|t| t.key == tk).unwrap();
    // its pieces are checked again, its renamed file stays inside the save folder (D36)
    assert!(!t.record.is_complete());
    assert_eq!(t.record.mapped_files().get(&1).map(String::as_str), Some("etc/passwd"));
}

#[test]
fn add_only_adds_the_new_torrents() {
    let dir = temp("add");
    let (tk, mk) = profile(&dir);
    let (b, _) = from_zip(&export::to_zip(&export_of(&dir, false)).unwrap()).unwrap();
    let mut prefs = Prefs::from_text("tags.list=old\n");
    let added = restore::add_torrents(&b, &mut prefs, |k| k == mk);
    assert_eq!(added.skipped, ["other"]);
    assert_eq!(added.add.len(), 1);
    assert_eq!(prefs.get(&format!("torrent.{tk}.label")), Some("TV"));
    let TorrentSource::Resume(r) = &added.add[0].source else { panic!("not a resume record") };
    assert!(rookparcel_core::bencode::bdecode(r).is_ok());
    assert!(added.add[0].flags.contains(rookparcel_core::TorrentFlags::DUPLICATE_IS_ERROR));
    // the magnet by its info-hash, with its trackers and paused state
    let added = restore::add_torrents(&b, &mut prefs, |k| k == tk);
    let p = &added.add[0];
    assert!(matches!(p.source, TorrentSource::InfoHash(_)));
    assert_eq!(p.trackers, ["udp://t:80"]);
    assert!(p.flags.contains(rookparcel_core::TorrentFlags::PAUSED));
    assert_eq!(prefs.get(&format!("torrent.{mk}.tags")), Some("x,y"));
    assert!(
        prefs.get("tags.list").is_some_and(|l| l.contains('x') && l.contains("old")),
        "{:?}",
        prefs.get("tags.list")
    );
}

/// GTK's split folders: Replace's Logger line names both folders of old files.
#[test]
fn replace_names_both_folders_of_old_files() {
    let config = temp("replace-split");
    profile(&config);
    let data = temp("replace-split-data");
    std::fs::remove_dir_all(&data).ok();
    std::fs::rename(config.join("state"), &data).unwrap();
    let b = export_of(&config, false);
    let layout = Layout {
        gui: crate::backup::Gui::Gtk,
        settings: config.clone(),
        library: data.clone(),
        portable: None,
        profile: None,
    };
    restore::stage(&b, &layout, "2026-12-19_101500").unwrap();
    let text = crate::backup::wizard::after_start(&layout).unwrap().unwrap();
    let name = "before-restore-2026-12-19_101500";
    assert!(text.contains(&config.join(name).display().to_string()), "{text}");
    assert!(text.contains(&data.join(name).display().to_string()), "{text}");
}

#[test]
fn replace_stages_then_applies_at_the_next_start() {
    let live = temp("replace");
    profile(&live);
    let (b, _) = {
        let src = temp("replace-src");
        profile(&src);
        std::fs::write(src.join("rookparcel.ini"), "dir.download=/new\n").unwrap();
        std::fs::remove_file(src.join("remote.ini")).unwrap();
        from_zip(&export::to_zip(&export_of(&src, true)).unwrap()).unwrap()
    };
    let layout = Layout::win32(live.clone(), None, None);
    let old_ini = std::fs::read(live.join("rookparcel.ini")).unwrap();
    restore::stage(&b, &layout, "2026-12-19_101500").unwrap();
    assert!(restore::is_pending(&layout));
    // nothing live has changed yet
    assert_eq!(std::fs::read(live.join("rookparcel.ini")).unwrap(), old_ini);
    let before = restore::apply_pending(&layout).unwrap().unwrap();
    assert_eq!(before, live.join("before-restore-2026-12-19_101500"));
    assert_eq!(std::fs::read(before.join("rookparcel.ini")).unwrap(), old_ini);
    assert!(before.join("remote.ini").is_file() && !live.join("remote.ini").exists());
    assert!(before.join("webui/themes/blue.css").is_file() && live.join("webui/themes/blue.css").is_file());
    assert_eq!(Prefs::load_in(live.join("rookparcel.ini"), None).get("dir.download"), Some("/new"));
    assert!(live.join("state/before-restore-2026-12-19_101500/resume.log").is_file());
    assert_eq!(library::read(&live.join("state"), None).unwrap().torrents.len(), 2);
    // a cache stays; the staging is gone; nothing more to do
    assert!(live.join("dht_state.dat").is_file());
    assert!(!live.join(restore::PENDING).exists() && !live.join("state").join(restore::PENDING).exists());
    assert_eq!(restore::apply_pending(&layout).unwrap(), None);
}

#[test]
fn a_restore_cut_short_finishes_at_the_next_start() {
    let live = temp("resume");
    profile(&live);
    let (b, _) = from_zip(&export::to_zip(&export_of(&live, true)).unwrap()).unwrap();
    let layout = Layout::win32(live.clone(), None, None);
    restore::stage(&b, &layout, "x").unwrap();
    // the power went while the live files were being moved away
    let journal = live.join(restore::PENDING).join(restore::JOURNAL);
    let text = std::fs::read_to_string(&journal).unwrap().replace("phase=staged", "phase=old");
    std::fs::write(&journal, text).unwrap();
    std::fs::create_dir_all(live.join("before-restore-x")).unwrap();
    std::fs::rename(live.join("rookparcel.ini"), live.join("before-restore-x/rookparcel.ini")).unwrap();
    // a new staging is refused while it is halfway
    assert!(restore::stage(&b, &layout, "y").unwrap_err().contains("halfway"));
    restore::apply_pending(&layout).unwrap().unwrap();
    assert!(live.join("rookparcel.ini").is_file() && live.join("before-restore-x/rookparcel.ini").is_file());
    assert!(live.join("before-restore-x/rss.dat").is_file() && live.join("rss.dat").is_file());
    assert_eq!(library::read(&live.join("state"), None).unwrap().torrents.len(), 2);
    // a staging that never got its journal is cleared away
    std::fs::create_dir_all(live.join(restore::PENDING)).unwrap();
    std::fs::write(live.join(restore::PENDING).join("rookparcel.ini"), "x=1").unwrap();
    assert_eq!(restore::apply_pending(&layout).unwrap(), None);
    assert!(!live.join(restore::PENDING).exists());
    // cancelled before the restart
    restore::stage(&b, &layout, "z").unwrap();
    restore::cancel(&layout).unwrap();
    assert!(!restore::is_pending(&layout) && !live.join("before-restore-z").exists());
}

#[test]
fn the_store_copy_is_found_and_read_in_place() {
    let local = temp("store");
    let root = local.join("Packages/Rookparcel_abc123/LocalCache/Roaming/Rookparcel");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(local.join("Packages/Other_x/LocalCache/Roaming")).unwrap();
    assert_eq!(sources::store_copy(&local), None);
    let (tk, _) = profile(&root);
    profile(&root.join("profiles/work"));
    assert_eq!(sources::store_copy(&local).as_deref(), Some(root.as_path()));
    assert_eq!(sources::store_profiles(&root), [None, Some("work".to_owned())]);
    let before = std::fs::read(root.join("state/resume.log")).ok();
    let (b, report) = sources::read_folder(&sources::store_layout(&root, None), true, 1).unwrap();
    assert!(report.is_ok(), "{}", report.text(""));
    assert!(b.manifest.store && b.manifest.secrets);
    assert_eq!(b.setting("lt.proxy_password"), Some("hunter2"));
    assert!(b.torrents.iter().any(|t| t.key() == tk));
    // read only
    assert_eq!(std::fs::read(root.join("state/resume.log")).ok(), before);
    // refused while that copy runs
    let _lock =
        rookparcel_core::util::lockfile::Lock::take(&root.join(rookparcel_core::util::lockfile::FILE_NAME))
            .unwrap();
    assert!(matches!(
        sources::read_folder(&sources::store_layout(&root, None), true, 1),
        Err(sources::FolderError::InUse)
    ));
}

#[test]
fn paths_move_with_the_torrents() {
    let dir = temp("paths");
    let (tk, _) = profile(&dir);
    let (mut b, _) = from_zip(&export::to_zip(&export_of(&dir, false)).unwrap()).unwrap();
    let roots = paths::roots(&b, true);
    assert_eq!(roots.len(), 1, "{roots:?}");
    assert_eq!(roots[0].from, "/data");
    assert!(roots[0].foreign);
    paths::apply(&mut b, &[("/data".to_owned(), r"D:\Media".to_owned())], true);
    assert_eq!(b.setting("dir.download"), Some(r"D:\Media\tv"));
    assert_eq!(b.setting("add.recent_dirs"), Some(r"D:\Media\tv|D:\Media\new"));
    let t = b.torrents.iter().find(|t| t.key() == tk).unwrap();
    assert_eq!(t.record.save_path(), r"D:\Media\tv");
    assert!(paths::roots(&b, true).iter().all(|r| !r.foreign));
}

#[test]
fn manifest_round_trip() {
    let m = Manifest {
        gui: Some(Gui::Gtk),
        profile: "work".into(),
        portable_root: Some("/media/u/stick/Rookparcel".into()),
        created: 5,
        secrets: true,
        torrents: 2,
        sha256: [("a".to_owned(), "0".repeat(64))].into(),
        ..Manifest::default()
    };
    let mut r = Report::default();
    assert_eq!(Manifest::parse(&m.to_text(), &mut r), m);
    assert!(r.is_clean(), "{r:?}");
    let mut r = Report::default();
    Manifest::parse("format=rookparcel-backup\nversion=1\napp=99.0.0\nfuture=1\n", &mut r);
    assert!(r.is_ok());
    assert_eq!(r.warnings.len(), 2, "{r:?}");
    assert!(
        manifest::newer("1.10.0", "1.9.9")
            && !manifest::newer("1.3.52", "1.3.52")
            && !manifest::newer("x", "1")
    );
}
