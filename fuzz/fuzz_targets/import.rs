//! Importing from qBittorrent (`BT_backup/*.fastresume` next to a `.torrent`) and µTorrent
//! (`resume.dat`): the records are read from a scratch folder the way the importer reads a
//! folder the user picked, then `prepare` hands them on. The first byte picks the client, the
//! torrent that goes with the record (none, two test torrents, or the rest of the input) and
//! whether the record is wrapped in a dictionary of the shape the importer wants (so the input
//! reaches the code behind the first checks). Every imported torrent must carry valid, ordered
//! tags and a key that is a hash in hex.
#![no_main]

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use libfuzzer_sys::fuzz_target;
use rookparcel_frontend::import::{Client, prepare, read};
use rookparcel_frontend::prefs::Prefs;
use rookparcel_frontend::tags;

const V1: &[u8] = include_bytes!("../../crates/core/tests/fixtures/torrents/base.torrent");
const HYBRID: &[u8] = include_bytes!("../../crates/core/tests/fixtures/torrents/v2_hybrid.torrent");

/// One scratch folder per process, reused by every run.
fn scratch() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let d = std::env::temp_dir().join(format!("rookparcel-fuzz-import-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    })
}

fuzz_target!(|data: &[u8]| {
    let Some((&mode, rest)) = data.split_first() else { return };
    let dir = scratch();
    for f in ["a.fastresume", "a.torrent", "resume.dat"] {
        let _ = std::fs::remove_file(dir.join(f));
    }
    // the record, and the part of the input left for a torrent file
    let (record, extra) = if mode & 8 != 0 && rest.len() >= 2 {
        let n = (usize::from(rest[0]) | usize::from(rest[1]) << 8).min(rest.len() - 2);
        (&rest[2..2 + n], &rest[2 + n..])
    } else {
        (rest, &rest[..0])
    };
    let mut body = Vec::new();
    let client = if mode & 1 == 0 { Client::QBittorrent } else { Client::UTorrent };
    let wrapped = mode & 4 != 0;
    match (client, wrapped) {
        // a dictionary of records, the first named after the torrent file next to it
        (Client::UTorrent, true) => {
            body.extend_from_slice(b"d9:a.torrentd");
            body.extend_from_slice(record);
            body.extend_from_slice(b"ee");
        }
        (Client::QBittorrent, true) => {
            body.push(b'd');
            body.extend_from_slice(record);
            body.push(b'e');
        }
        (_, false) => body.extend_from_slice(record),
    }
    // `resume.dat`'s keys name the torrent files and may be absolute (as µTorrent writes them):
    // a record with no separator cannot name a file outside the scratch folder (`/dev/zero`), not
    // even a wrapped one that closes its dictionary early and adds keys of its own
    if client == Client::UTorrent && body.iter().any(|&b| b == b'/' || b == b'\\') {
        return;
    }
    let (resume, torrent) = match client {
        Client::QBittorrent => (dir.join("a.fastresume"), dir.join("a.torrent")),
        Client::UTorrent => (dir.join("resume.dat"), dir.join("a.torrent")),
    };
    std::fs::write(&resume, &body).unwrap();
    match (mode >> 1) & 3 {
        0 => {}
        1 => std::fs::write(&torrent, V1).unwrap(),
        2 => std::fs::write(&torrent, HYBRID).unwrap(),
        _ => std::fs::write(&torrent, extra).unwrap(),
    }

    let Ok(mut found) = read(client, dir) else { return };
    for t in &found.torrents {
        for tag in &t.tags {
            assert_eq!(tags::normalize(tag).as_deref(), Ok(tag.as_str()));
        }
        assert!(t.tags.windows(2).all(|w| tags::cmp(&w[0], &w[1]) != std::cmp::Ordering::Greater));
        assert!(!t.key.is_empty() && t.key.bytes().all(|b| b.is_ascii_hexdigit()), "{:?}", t.key);
    }
    let mut prefs = Prefs::default();
    let n = found.torrents.len() + found.skipped.len();
    let added = prepare(&mut found, &mut prefs, |_| false);
    assert_eq!(added.len() + found.skipped.len(), n);
});
