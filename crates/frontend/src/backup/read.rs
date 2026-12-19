//! Import Backup's first step: a zip as a [`Backup`], every file checked ([`from_zip`]).
//!
//! Nothing is guessed: an unreadable file, a record that does not parse or does not match its
//! `.torrent`, settings Preferences would refuse, a damaged `rss.dat` or statistics file is an
//! error, and any error refuses the whole backup. What only needs the user's eye (a file edited
//! by hand, missing passwords, a newer version, files that are not part of a backup) is a
//! warning. A zip packed again by Explorer, Archive Utility or 7-Zip reads the same: their own
//! extra files are skipped and one folder around everything is taken off.

use std::collections::{BTreeMap, HashMap};

use rookparcel_core::crypto::sha256::Sha256;
use rookparcel_core::library::{self, TorrentRecord};
use rookparcel_core::util::zip::{self, Limits};

use super::export::{LIBRARY_FILES, SETTINGS_FILES};
use super::report::Report;
use super::{Backup, BackupTorrent, MANIFEST, Manifest, README, SETTINGS, TORRENTS, torrent_pref};
use crate::prefs::{Prefs, is_sealed_key};

/// The zip as a backup, and its warnings; `Err` with the report when anything is wrong.
pub fn from_zip(bytes: &[u8]) -> Result<(Backup, Report), Report> {
    let mut report = Report::default();
    let entries = match zip::read(bytes, Limits::DEFAULT) {
        Ok(e) => e,
        Err(e) => {
            report.error("zip", 0, "", &format!("the zip cannot be read: {e}"));
            return Err(report);
        }
    };
    let files =
        unwrap_folder(entries.into_iter().filter(|e| !is_junk(&e.name)).map(|e| (e.name, e.data)).collect());
    let backup = from_files(files, &mut report);
    if report.is_ok() { Ok((backup, report)) } else { Err(report) }
}

/// The files (by path in the zip) as a backup; problems go to `report`.
pub fn from_files(mut files: BTreeMap<String, Vec<u8>>, report: &mut Report) -> Backup {
    let Some(manifest) = files.remove(MANIFEST) else {
        report.error(
            MANIFEST,
            0,
            "",
            "the zip has no rookparcel-backup.ini: it is not a Rookparcel backup (made with File > Export/Import > Export Backup...)",
        );
        return Backup::default();
    };
    let Some(manifest_text) = text(MANIFEST, &manifest, report) else { return Backup::default() };
    let manifest = Manifest::parse(&manifest_text, report);
    for (path, want) in &manifest.sha256 {
        match files.get(path) {
            Some(data) if Sha256::digest(data).to_hex() != *want => {
                report.warning(
                    path,
                    0,
                    "",
                    "edited since the export (its SHA-256 is not the one in rookparcel-backup.ini)",
                );
            }
            Some(_) => {}
            None => report.warning(path, 0, "", "in rookparcel-backup.ini, but not in the zip"),
        }
    }
    files.remove(README);
    let mut b = Backup { manifest, ..Backup::default() };
    let mut torrent_prefs: Vec<(String, String, String)> = Vec::new();
    match files.remove(SETTINGS) {
        Some(data) => {
            if let Some(t) = text(SETTINGS, &data, report) {
                (b.settings, torrent_prefs) = settings(&t, report);
            }
        }
        None => report.error(SETTINGS, 0, "", "missing: every backup has its settings"),
    }
    // the torrents: a record per torrent, a .torrent beside it unless it waits for metadata
    // by key: the record and the .torrent
    type Pair = (Option<Vec<u8>>, Option<Vec<u8>>);
    let mut records: BTreeMap<String, Pair> = BTreeMap::new();
    let mut others = BTreeMap::new();
    for (path, data) in std::mem::take(&mut files) {
        let Some(name) = path.strip_prefix(TORRENTS) else {
            others.insert(path, data);
            continue;
        };
        let (key, ext) = match name.rsplit_once('.') {
            Some((k, e)) if !k.contains('/') => (k.to_ascii_lowercase(), e.to_ascii_lowercase()),
            _ => {
                report.warning(&path, 0, "", "not a torrent's .ini or .torrent: ignored");
                continue;
            }
        };
        let slot = records.entry(key).or_default();
        match ext.as_str() {
            "ini" => slot.0 = Some(data),
            "torrent" => slot.1 = Some(data),
            _ => report.warning(&path, 0, "", "not a torrent's .ini or .torrent: ignored"),
        }
    }
    let mut by_hash: HashMap<String, String> = HashMap::new();
    for (key, (ini, file)) in records {
        let ini_path = format!("{TORRENTS}{key}.ini");
        let torrent_path = format!("{TORRENTS}{key}.torrent");
        let Some(ini) = ini else {
            report.error(
                &torrent_path,
                0,
                "",
                &format!("has no record beside it ({ini_path}): add the record or remove the .torrent"),
            );
            continue;
        };
        if let Some(t) = torrent(&key, &ini_path, &torrent_path, &ini, file.as_deref(), report) {
            // a hybrid torrent saved under both its hashes would be added twice
            for h in
                [t.record.info_hashes().v1.map(|h| h.to_hex()), t.record.info_hashes().v2.map(|h| h.to_hex())]
                    .into_iter()
                    .flatten()
            {
                if let Some(first) = by_hash.insert(h.clone(), ini_path.clone()) {
                    report.error(
                        &ini_path,
                        0,
                        "",
                        &format!("the same torrent as {first} (info-hash {h}): keep one of them"),
                    );
                }
            }
            b.torrents.push(t);
        }
    }
    // the torrents' own settings, if a hand-edited rookparcel.ini still holds some
    for (hash, suffix, value) in torrent_prefs {
        match b.torrents.iter_mut().find(|t| t.key() == hash) {
            Some(t) if !t.prefs.iter().any(|(s, _)| *s == suffix) => t.prefs.push((suffix, value)),
            Some(_) => {}
            None => report.warning(
                SETTINGS,
                0,
                "",
                &format!("torrent.{hash}.{suffix} is for a torrent not in the backup: ignored"),
            ),
        }
    }
    if b.manifest.torrents != b.torrents.len() && report.is_ok() {
        report.warning(
            MANIFEST,
            0,
            "",
            &format!("says {} torrents, the zip holds {}", b.manifest.torrents, b.torrents.len()),
        );
    }
    // the other files: each known one checked, anything else left out
    for (path, data) in others {
        let known_settings = path.strip_prefix("settings/").is_some_and(|n| {
            SETTINGS_FILES.contains(&n)
                || is_remote_settings(n)
                || n.strip_prefix("webui/themes/")
                    .is_some_and(|t| !t.contains('/') && t.to_ascii_lowercase().ends_with(".css"))
        });
        let known_library = path.strip_prefix("library/").is_some_and(|n| LIBRARY_FILES.contains(&n));
        if !(known_settings || known_library) {
            report.warning(&path, 0, "", "not part of a Rookparcel backup: ignored");
            continue;
        }
        check_file(&path, &data, report);
        b.files.insert(path, data);
    }
    if !b.manifest.secrets {
        report.warning(
            MANIFEST,
            0,
            "",
            "exported without passwords and keys: type them again afterwards (the proxy, the Web UI login, the search sources, the UI lock PIN)",
        );
    }
    b
}

/// `settings/remote/<host>_<port>/rookparcel.ini`.
fn is_remote_settings(n: &str) -> bool {
    let Some(rest) = n.strip_prefix(&format!("{}/", crate::remote::DIR_NAME)) else { return false };
    matches!(rest.split_once('/'), Some((dir, "rookparcel.ini")) if !dir.is_empty())
}

/// A file Explorer, Archive Utility or a file manager adds to a zip, not the user.
fn is_junk(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let base = lower.rsplit('/').next().unwrap_or(&lower);
    lower.starts_with("__macosx/")
        || lower.contains("/__macosx/")
        || base.starts_with("._")
        || [".ds_store", "thumbs.db", "desktop.ini", ".directory"].contains(&base)
}

/// One folder around everything (a zip of the unpacked folder) taken off, when the manifest
/// is in it rather than at the top.
fn unwrap_folder(files: BTreeMap<String, Vec<u8>>) -> BTreeMap<String, Vec<u8>> {
    if files.contains_key(MANIFEST) {
        return files;
    }
    let tops: std::collections::BTreeSet<&str> =
        files.keys().map(|k| k.split('/').next().unwrap_or("")).collect();
    match tops.into_iter().collect::<Vec<_>>()[..] {
        [top] if files.contains_key(&format!("{top}/{MANIFEST}")) => {
            let prefix = format!("{top}/");
            files.into_iter().map(|(k, v)| (k[prefix.len()..].to_owned(), v)).collect()
        }
        _ => files,
    }
}

/// A file's text: UTF-8 (a BOM is fine) or UTF-16 with its BOM, as Notepad may save it.
fn text(path: &str, data: &[u8], report: &mut Report) -> Option<String> {
    match crate::prefs::decode_text(data) {
        Some(t) => Some(t.strip_prefix('\u{feff}').map(str::to_owned).unwrap_or(t)),
        None => {
            report.error(path, 0, "", "not text: save it as UTF-8 (or UTF-16 with a byte order mark)");
            None
        }
    }
}

/// `rookparcel.ini`'s lines, checked: every line `key=value`, no key twice, the engine's
/// values readable and the whole as Preferences would accept it. Returns the values without
/// the torrents' own ones, and those apart (hash, suffix, value).
#[allow(clippy::type_complexity)]
fn settings(t: &str, report: &mut Report) -> (Vec<(String, String)>, Vec<(String, String, String)>) {
    let mut values = Vec::new();
    let mut torrents = Vec::new();
    let mut lines_of: HashMap<String, (usize, String)> = HashMap::new();
    for (n, raw) in t.split('\n').enumerate() {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            report.error(SETTINGS, n + 1, line, "not a key=value line");
            continue;
        };
        let k = k.trim();
        if k.is_empty() {
            report.error(SETTINGS, n + 1, line, "the key before = is empty");
            continue;
        }
        if let Some((first, _)) = lines_of.insert(k.to_owned(), (n + 1, line.to_owned())) {
            report.error(
                SETTINGS,
                n + 1,
                line,
                &format!("{k} is set twice (first on line {first}): keep one"),
            );
            continue;
        }
        if is_sealed_key(k) && crate::secret::is_sealed(v) && crate::secret::open(v).is_empty() {
            report.warning(
                SETTINGS,
                n + 1,
                &format!("{k}=dpapi:..."),
                "sealed for another Windows account or computer: it will be empty, type it again",
            );
        }
        match torrent_pref(k) {
            Some((hash, suffix)) => {
                torrents.push((hash.to_ascii_lowercase(), suffix.to_owned(), v.to_owned()))
            }
            None => values.push((k.to_owned(), v.to_owned())),
        }
    }
    let prefs = Prefs::from_text(t);
    for (entry, line) in crate::settings::unreadable(&prefs) {
        let key = crate::settings::pref_key(entry.name);
        let n = lines_of.get(&key).map_or(0, |(n, _)| *n);
        report.error(SETTINGS, n, &line, &format!("{key}: not a value this setting takes"));
    }
    let options = crate::options::Options::load(&prefs, "Downloads");
    if let Err((field, message)) = crate::pref_pages::check(&options) {
        let line = lines_of.get(field).or_else(|| lines_of.get(&crate::settings::pref_key(field)));
        let (n, text) = line.cloned().unwrap_or_default();
        report.error(SETTINGS, n, &text, &format!("Preferences would refuse this ({field}): {message}"));
    }
    (values, torrents)
}

/// One torrent's record and `.torrent`, checked against each other and the file names.
fn torrent(
    key: &str,
    ini_path: &str,
    torrent_path: &str,
    ini: &[u8],
    file: Option<&[u8]>,
    report: &mut Report,
) -> Option<BackupTorrent> {
    let hex = (key.len() == 40 || key.len() == 64) && key.bytes().all(|c| c.is_ascii_hexdigit());
    if !hex {
        report.error(ini_path, 0, "", "a record is named after its info-hash: 40 or 64 hexadecimal digits");
        return None;
    }
    let t = text(ini_path, ini, report)?;
    let (record, prefs) = match TorrentRecord::from_text(&t) {
        Ok(r) => r,
        Err(errors) => {
            for e in errors {
                report.error(ini_path, e.line, &e.text, &e.message);
            }
            return None;
        }
    };
    let mut ok = true;
    if record.key() != key {
        let h = record.info_hashes();
        let named = h.v1.map(|x| x.to_hex()) == Some(key.to_owned())
            || h.v2.map(|x| x.to_hex()) == Some(key.to_owned());
        if !named {
            report.error(
                ini_path,
                0,
                "",
                &format!("the file is named {key}, but its info_hash is {}", record.key()),
            );
            ok = false;
        }
    }
    let (info, layers) = match file {
        Some(bytes) => match library::parse_torrent_file(bytes) {
            Ok(parts) => {
                if let Err(errors) = record.check_metadata(&parts.info) {
                    for e in errors {
                        report.error(ini_path, 0, "", &format!("{e} ({torrent_path})"));
                    }
                    ok = false;
                }
                (Some(parts.info), parts.layers)
            }
            Err(e) => {
                report.error(torrent_path, 0, "", &format!("not a .torrent that can be read: {e}"));
                return None;
            }
        },
        None => (None, None),
    };
    for (suffix, value) in &prefs {
        if value.chars().any(char::is_control) {
            report.error(ini_path, 0, "", &format!("pref.{suffix} holds a control character"));
            ok = false;
        }
    }
    ok.then_some(BackupTorrent { record, prefs, info, layers })
}

/// Checks a carried file the way its reader would load it.
fn check_file(path: &str, data: &[u8], report: &mut Report) {
    let name = path.rsplit('/').next().unwrap_or(path);
    match name {
        "rss.dat" => {
            if crate::rss::RssDownloader::from_bencode(data).is_none() {
                report.error(path, 0, "", "not an RSS file Rookparcel can read (it is bencoded, not text: take it from another backup, or leave it out)");
            }
        }
        "stats.dat" | "usage.dat" => match std::str::from_utf8(data) {
            Ok(t) => {
                let checked = if name == "stats.dat" {
                    library::check_stats_file(t)
                } else {
                    library::check_usage_file(t)
                };
                if let Err(e) = checked {
                    report.error(path, 0, "", &e);
                }
            }
            Err(_) => report.error(path, 0, "", "not UTF-8 text"),
        },
        "remote.ini" | "rookparcel.ini" => {
            if let Some(t) = text(path, data, report) {
                for (n, raw) in t.split('\n').enumerate() {
                    let line = raw.strip_suffix('\r').unwrap_or(raw);
                    let blank = line.trim().is_empty() || line.trim_start().starts_with('#');
                    if !blank && !line.contains('=') {
                        report.error(path, n + 1, line, "not a key=value line");
                    }
                }
            }
        }
        _ => {}
    }
}
