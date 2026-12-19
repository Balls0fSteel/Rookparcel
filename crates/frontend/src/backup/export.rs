//! Export Backup: a profile as a [`Backup`] ([`collect`]), then as the zip ([`to_zip`]).
//!
//! The GUI first has the engine write every torrent's resume data
//! (`SessionHandle::save_resume_data`, then `Alert::ResumeDataSaved`), saves its settings and
//! `rss.dat`, and reads the library with `rookparcel_core::library::read`; the Store copy's
//! folder is read the same way while nothing runs there ([`super::sources`]).

use std::collections::BTreeMap;
use std::path::Path;

use rookparcel_core::crypto::sha256::Sha256;
use rookparcel_core::library::{Library, PREF_PREFIX};
use rookparcel_core::util::zip::ZipWriter;

use super::{Backup, BackupTorrent, Layout, MANIFEST, Manifest, README, SETTINGS, TORRENTS, torrent_pref};
use crate::prefs::{Prefs, address_without_secrets, is_address_key, is_sealed_key, is_secret_key};

/// What the export dialog asks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// "Include passwords and keys": the secrets go into the zip, unsealed.
    pub secrets: bool,
}

/// The settings folder's files a backup carries besides `rookparcel.ini` (names in the zip
/// below `settings/`), and the library folder's (below `library/`).
pub const SETTINGS_FILES: &[&str] = &["rss.dat", "remote.ini", "ipfilter.dat"];
pub const LIBRARY_FILES: &[&str] = &["stats.dat", "usage.dat"];

/// The most one carried file may be (a theme, an IP filter list): larger ones are left out.
const MAX_FILE: u64 = 64 << 20;

/// The profile in `layout` as a backup: `prefs` (its `rookparcel.ini` as loaded), `library`
/// (its torrents), the files named above as they are on disk, the remote windows' settings and
/// the Web UI themes. `now` is the Unix time.
pub fn collect(layout: &Layout, prefs: &Prefs, library: Library, options: Options, now: i64) -> Backup {
    let keys: std::collections::HashSet<String> = library.torrents.iter().map(|t| t.key.clone()).collect();
    let mut per_torrent: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    let mut settings = Vec::new();
    for (k, value) in plain_values(prefs, options) {
        match torrent_pref(&k) {
            // a torrent's own values travel with it; those of torrents no longer there are dropped
            Some((hash, suffix)) => {
                let hash = hash.to_ascii_lowercase();
                if keys.contains(&hash) {
                    per_torrent.entry(hash).or_default().push((suffix.to_owned(), value));
                }
            }
            None => settings.push((k, value)),
        }
    }
    let mut files = BTreeMap::new();
    let mut read = |zip_path: String, path: &Path| {
        if std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() <= MAX_FILE) {
            if let Ok(bytes) = std::fs::read(path) {
                files.insert(zip_path, bytes);
            }
        }
    };
    for f in SETTINGS_FILES {
        read(format!("settings/{f}"), &layout.settings.join(f));
    }
    for f in LIBRARY_FILES {
        read(format!("library/{f}"), &layout.library.join(f));
    }
    for (dir, ext) in [("webui/themes", "css")] {
        for e in sorted_dir(&layout.settings.join(dir)) {
            let name = e.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if Path::new(&name).extension().is_some_and(|x| x.eq_ignore_ascii_case(ext)) {
                read(format!("settings/{dir}/{name}"), &e);
            }
        }
    }
    // each remote window's own settings (`remote/<host>_<port>/rookparcel.ini`)
    for e in sorted_dir(&layout.settings.join(crate::remote::DIR_NAME)) {
        let ini = e.join("rookparcel.ini");
        let Some(name) = e.file_name().map(|n| n.to_string_lossy().into_owned()) else { continue };
        if let Ok(bytes) = std::fs::read(&ini) {
            let Some(text) = crate::prefs::decode_text(&bytes) else { continue };
            let remote = Prefs::from_text(&text);
            files.insert(
                format!("settings/{}/{name}/rookparcel.ini", crate::remote::DIR_NAME),
                settings_text(&plain_values(&remote, options)).into_bytes(),
            );
        }
    }
    let torrents: Vec<BackupTorrent> = library
        .torrents
        .into_iter()
        .map(|t| BackupTorrent {
            prefs: per_torrent.remove(&t.key).unwrap_or_default(),
            record: t.record,
            info: t.info,
            layers: t.layers,
        })
        .collect();
    let manifest = Manifest {
        gui: Some(layout.gui),
        profile: layout.profile.clone().unwrap_or_default(),
        portable_root: layout.portable.as_ref().map(|p| p.to_string_lossy().into_owned()),
        created: now,
        secrets: options.secrets,
        torrents: torrents.len(),
        ..Manifest::default()
    };
    Backup { manifest, settings, files, torrents }
}

/// The values of `prefs` as a backup holds them: secrets plain (DPAPI's seal opens only on
/// this account), or left out with the list addresses' user names and passwords (D66, D75)
/// unless [`Options::secrets`].
fn plain_values(prefs: &Prefs, options: Options) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (k, stored) in prefs.entries() {
        if !options.secrets && is_secret_key(k) {
            continue;
        }
        let mut value =
            if is_sealed_key(k) { prefs.get(k).unwrap_or_default().to_owned() } else { stored.to_owned() };
        if !options.secrets && is_address_key(k) {
            if let Some(clean) = address_without_secrets(&value) {
                value = clean;
            }
        }
        out.push((k.to_owned(), value));
    }
    out
}

/// The entries of `dir`, by name; none when it is not there.
fn sorted_dir(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut v: Vec<_> = std::fs::read_dir(dir)
        .map(|r| r.filter_map(Result::ok).map(|e| e.path()).collect())
        .unwrap_or_default();
    v.sort();
    v
}

/// The settings as `rookparcel.ini` text.
pub fn settings_text(settings: &[(String, String)]) -> String {
    let mut s =
        String::from("# Rookparcel preferences (from a backup; the torrents' own values are in torrents/)\n");
    for (k, v) in settings {
        s.push_str(k);
        s.push('=');
        s.push_str(&v.replace(['\r', '\n'], " "));
        s.push('\n');
    }
    s
}

/// The files of the zip, by path, in the order they go in: the settings, the other files,
/// the torrents, then the manifest (with every other file's SHA-256) and the README.
pub fn zip_files(b: &Backup) -> Vec<(String, Vec<u8>)> {
    let mut out: Vec<(String, Vec<u8>)> =
        vec![(SETTINGS.to_owned(), settings_text(&b.settings).into_bytes())];
    out.extend(b.files.iter().map(|(k, v)| (k.clone(), v.clone())));
    for t in &b.torrents {
        let key = t.key();
        let prefs: Vec<(String, String)> = t.prefs.clone();
        out.push((format!("{TORRENTS}{key}.ini"), t.record.to_text(&prefs).into_bytes()));
        if let Some(info) = &t.info {
            out.push((format!("{TORRENTS}{key}.torrent"), t.record.torrent_file(info, t.layers.as_deref())));
        }
    }
    let mut manifest = b.manifest.clone();
    manifest.torrents = b.torrents.len();
    manifest.sha256 = out.iter().map(|(k, v)| (k.clone(), Sha256::digest(v).to_hex())).collect();
    out.insert(0, (MANIFEST.to_owned(), manifest.to_text().into_bytes()));
    out.insert(1, (README.to_owned(), readme().into_bytes()));
    out
}

/// The backup as a zip.
pub fn to_zip(b: &Backup) -> Result<Vec<u8>, String> {
    let mut z = ZipWriter::new().with_time(b.manifest.created);
    for (name, data) in zip_files(b) {
        z.add(&name, &data).map_err(|e| e.to_string())?;
    }
    Ok(z.finish())
}

/// The zip's suggested file name: `Rookparcel-backup-<profile>-<YYYY-MM-DD>.zip` (no profile
/// part for the default one), `today` as (year, month, day).
pub fn file_name(profile: Option<&str>, today: (i32, u32, u32)) -> String {
    let (y, m, d) = today;
    match profile {
        Some(p) => format!("Rookparcel-backup-{p}-{y:04}-{m:02}-{d:02}.zip"),
        None => format!("Rookparcel-backup-{y:04}-{m:02}-{d:02}.zip"),
    }
}

/// README.txt: in English, as the file formats' names and keys are.
pub fn readme() -> String {
    format!(
        "Rookparcel backup
=================

This zip holds one Rookparcel profile: its settings and its torrent list. It does not
hold the downloaded files. Import it with File > Export/Import > Import Backup... in
Rookparcel on Windows, Linux or macOS.

You may edit the text files and zip them again. Rookparcel checks every file before it
imports anything, and stops with a list of what is wrong (file, line and why) if a file
cannot be read: fix the file, or ask someone (or an AI) to, and import again.

{MANIFEST}   what this backup is: format, version, the computer it came from.
                       The sha256.<file> lines only tell whether a file was edited.
{SETTINGS}   the settings, one key=value per line, as in rookparcel.ini.
settings/rss.dat       RSS feeds and filters (bencoded, not text).
settings/remote.ini    remote connections; settings/remote/ holds each one's window settings.
settings/ipfilter.dat  your IP filter list, if you have one in the settings folder.
settings/webui/themes/ your Web UI themes.
library/stats.dat      Help > Statistics' totals.
library/usage.dat      the transfer cap's daily history.
{TORRENTS}<hash>.torrent   the torrent's metadata (any BitTorrent client opens it).
{TORRENTS}<hash>.ini       the torrent's state: one key=value per line. The value is the rest of
                       the line after the first =. The keys:
    info_hash, info_hash2  the torrent's v1 and v2 info-hashes (hex); the file is named after one
    name, save_path        its name and the folder its files are in
    paused, auto_managed   0 or 1: paused=1 auto_managed=0 is Stopped
    added, completed, creation_date   Unix times
    uploaded, downloaded, active_time, finished_time, seeding_time   totals (bytes, seconds)
    num_pieces, piece_length, total_size, file_size, selected_size   sizes
    pieces                 all, none, or the pieces it has (hex, 8 pieces per byte)
    wanted_pieces          the pieces the wanted files touch (hex)
    unfinished             <piece> <hex>: a partly downloaded piece's blocks (repeated)
    file_priority          one number per file, 0 (skip) to 7 (high), 4 is normal
    file                   <index> <path>: a file stored under another name (repeated)
    allocated              files made at their full length
    tracker                <tier> <url> (repeated, in order); url_seed, http_seed (repeated)
    sequential, super_seeding, first_last, disable_dht, disable_lsd, disable_pex,
    extra_trackers_pending, private   0 or 1
    upload_limit, download_limit   bytes per second, 0 for none
    max_connections, max_uploads   -1 for none; queue_position
    comment, created_by    from the .torrent
    {PREF_PREFIX}<name>             Rookparcel's own values for the torrent (label, tags, ...)

Passwords and keys are in it only when \"Include passwords and keys\" was ticked at export
(secrets=1 in {MANIFEST}); they are then written in plain text, so keep such a zip safe.
"
    )
}
