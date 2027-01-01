//! A torrent library as plain parts, for backups (D109, `docs/work/backup.md`): each torrent's
//! resume record as [`TorrentRecord`], readable and writable as `key=value` text, with its info
//! dictionary and v2 piece layers beside it.
//!
//! * [`read`] reads a session folder's store without changing it (the Store copy's folder, or
//!   this session's after [`crate::SessionHandle::save_resume_data`] has written it).
//! * [`write`] makes a new store from parts (a restored backup).
//! * [`TorrentRecord::to_text`] and [`TorrentRecord::from_text`] are the backup's
//!   `torrents/<key>.ini`; [`TorrentRecord::torrent_file`] and [`parse_torrent_file`] its
//!   `torrents/<key>.torrent`.
//!
//! The text is strict: an unknown key, a malformed value or a missing `save_path` is an error
//! naming its line, so a backup edited by hand is refused rather than half read. Keys starting
//! with `pref.` belong to the frontend and are handed back as they are.
//!
//! New code.

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

use crate::bencode::{Entry, bdecode};
use crate::error::Error;
use crate::metainfo::{LoadLimits, TorrentInfo};
use crate::resume::ResumeData;
use crate::types::{InfoHashes, Sha1Hash, Sha256Hash};
use crate::util::bitfield::Bitfield;
use crate::util::hex;

/// The first line [`TorrentRecord::to_text`] writes.
pub const RECORD_HEADER: &str =
    "# Rookparcel torrent record, backup format 1 (README.txt says how to edit it)";

/// The prefix of the frontend's keys in a record: `pref.label` is `torrent.<key>.label`.
pub const PREF_PREFIX: &str = "pref.";

/// A torrent's resume record: what the session saves for it, without its peers, its info
/// dictionary or an unfinished check (D109).
#[derive(Clone, Debug, PartialEq)]
pub struct TorrentRecord(ResumeData);

/// One torrent of a library.
#[derive(Clone, Debug)]
pub struct LibraryTorrent {
    /// The store key: the v1 info-hash in hex, else the v2 one ([`InfoHashes::key_hex`]).
    pub key: String,
    pub record: TorrentRecord,
    /// The bencoded info dictionary, `None` for a magnet still waiting for it.
    pub info: Option<Vec<u8>>,
    /// A v2 torrent's bencoded `piece layers` dictionary, when saved.
    pub layers: Option<Vec<u8>>,
}

/// A record's frontend values (`pref.*` keys without the prefix, with their values), in file order.
pub type PrefLines = Vec<(String, String)>;

/// What [`read`] found.
#[derive(Debug, Default)]
pub struct Library {
    pub torrents: Vec<LibraryTorrent>,
    /// What could not be read (a damaged record, a torn journal or pack tail), one line each.
    pub problems: Vec<String>,
}

/// Reads the store in the session folder `dir` without changing anything; `root` is its
/// portable folder, if any (`./` paths resolve against it).
pub fn read(dir: &Path, root: Option<&Path>) -> Result<Library, Error> {
    let r = crate::store::read_only(dir, root)?;
    let torrents = r
        .torrents
        .into_iter()
        .map(|(key, rec, info, layers)| LibraryTorrent {
            key,
            record: TorrentRecord(clean(rec)),
            info,
            layers,
        })
        .collect();
    Ok(Library { torrents, problems: r.problems })
}

/// Writes `torrents` as a new store in `dir`, which must hold none yet; `root` is the new
/// session's portable folder, if any (paths inside it are stored relative to it).
pub fn write(dir: &Path, root: Option<&Path>, torrents: &[LibraryTorrent]) -> Result<(), Error> {
    let parts: Vec<_> = torrents
        .iter()
        .map(|t| (t.key.clone(), t.record.0.clone(), t.info.clone(), t.layers.clone()))
        .collect();
    crate::store::write_new(dir, root, &parts)
}

/// Leave peers, check progress, local file identities and the info dictionary out of backups.
fn clean(mut r: ResumeData) -> ResumeData {
    r.peers = Default::default();
    r.check_point = None;
    r.file_marks.clear();
    r.folder_marks.clear();
    r.folders_checked = false;
    r.info = None;
    r
}

/// Whether `text` is a session's `stats.dat` (Help > Statistics' totals) that loads as it is;
/// the reason when not.
pub fn check_stats_file(text: &str) -> Result<(), String> {
    match crate::engine::lifetime::parse(text) {
        Some(_) => Ok(()),
        None => Err("not a statistics file: the first line must be rookparcel-stats 1, then uploaded=, downloaded= and since= with whole numbers".to_owned()),
    }
}

/// Whether `text` is a session's `usage.dat` (the transfer cap's daily history) that loads as
/// it is; the reason when not.
pub fn check_usage_file(text: &str) -> Result<(), String> {
    match crate::engine::usage::parse(text) {
        Some(_) => Ok(()),
        None => {
            Err("not a usage file: the first line must be rookparcel-usage 1, then one day= line per day"
                .to_owned())
        }
    }
}

/// A line of a record that could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineError {
    /// 1-based; 0 for the record as a whole (a missing key).
    pub line: usize,
    /// The line as it was (without its line break).
    pub text: String,
    pub message: String,
}

impl fmt::Display for LineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.line == 0 {
            f.write_str(&self.message)
        } else {
            write!(f, "line {}: {} (the line: {})", self.line, self.message, self.text)
        }
    }
}

/// The parts of a `.torrent` a library keeps.
#[derive(Clone, Debug)]
pub struct TorrentFileParts {
    /// The info dictionary, verbatim.
    pub info: Vec<u8>,
    /// The `piece layers` dictionary, verbatim, if the file has one.
    pub layers: Option<Vec<u8>>,
}

/// Reads a `.torrent` for its info dictionary and piece layers, checked as any added
/// `.torrent` is (`TorrentInfo::from_bytes`).
pub fn parse_torrent_file(bytes: &[u8]) -> Result<TorrentFileParts, String> {
    let ti = TorrentInfo::from_bytes(bytes).map_err(|e| e.to_string())?;
    let doc = bdecode(bytes).map_err(|e| e.kind.message().to_owned())?;
    let root = doc.root().ok_or("empty file")?;
    let layers = root.dict_find_dict("piece layers").map(|l| l.data_section().to_vec());
    Ok(TorrentFileParts { info: ti.info_section().to_vec(), layers })
}

impl TorrentRecord {
    pub fn info_hashes(&self) -> InfoHashes {
        self.0.info_hashes
    }

    /// The store key ([`InfoHashes::key_hex`]).
    pub fn key(&self) -> String {
        self.0.info_hashes.key_hex()
    }

    pub fn name(&self) -> &str {
        &self.0.name
    }

    pub fn save_path(&self) -> &str {
        &self.0.save_path
    }

    pub fn set_save_path(&mut self, path: impl Into<String>) {
        self.0.save_path = path.into();
    }

    /// The files stored under another name, by file index: relative to the save folder, or
    /// absolute (a file moved elsewhere).
    pub fn mapped_files(&self) -> &BTreeMap<u32, String> {
        &self.0.mapped_files
    }

    pub fn set_mapped_file(&mut self, file: u32, path: impl Into<String>) {
        self.0.mapped_files.insert(file, path.into());
    }

    /// Whether every piece is there (a seed, or a finished download).
    pub fn is_complete(&self) -> bool {
        self.0.num_pieces > 0
            && self.0.pieces.as_ref().is_some_and(|p| p.count() >= self.0.num_pieces as usize)
    }

    /// A magnet still waiting for its metadata, to add by its info-hash: its name, save
    /// folder, trackers, web seeds, limits and paused state.
    pub fn magnet_params(&self) -> crate::AddTorrentParams {
        use crate::{AddTorrentParams, TorrentFlags, TorrentSource};
        let r = &self.0;
        let mut p = AddTorrentParams::new(TorrentSource::InfoHash(r.info_hashes), r.save_path.clone());
        p.name = (!r.name.is_empty()).then(|| r.name.clone());
        for (tier, urls) in r.trackers.iter().enumerate() {
            for u in urls {
                p.trackers.push(u.clone());
                p.tracker_tiers.push(tier as u32);
            }
        }
        p.url_seeds = r.url_seeds.clone();
        p.http_seeds = r.http_seeds.clone();
        p.download_limit = r.download_rate_limit;
        p.upload_limit = r.upload_rate_limit;
        p.max_connections = r.max_connections;
        p.max_uploads = r.max_uploads;
        p.flags.set(TorrentFlags::PAUSED, r.paused);
        p.flags.set(TorrentFlags::AUTO_MANAGED, r.auto_managed);
        p.flags.set(TorrentFlags::STOP_WHEN_READY, r.stop_when_ready);
        p
    }

    /// What a restored record may not decide (D36, SEC-16): a zip from anywhere could claim
    /// pieces of any file of the right length and get it seeded, or put files anywhere. The
    /// claimed and partial pieces go, so the engine checks the files, and each renamed file's
    /// path is cleaned like a torrent's file names and stays inside the save folder. A torrent
    /// the user had stopped runs that check, then stops again (`stop_when_ready`): stopped, it
    /// would never check and show 0 %.
    pub fn distrust(&mut self) {
        let r = &mut self.0;
        // (one with nothing to check, a magnet waiting for its metadata, stays stopped)
        let claimed = r.pieces.as_ref().is_some_and(|p| !p.none_set()) || !r.unfinished.is_empty();
        if r.paused && !r.auto_managed && claimed {
            r.paused = false;
            r.stop_when_ready = true;
        }
        r.pieces = None;
        r.unfinished.clear();
        r.check_point = None;
        r.file_marks.clear();
        r.folder_marks.clear();
        r.folders_checked = false;
        for path in r.mapped_files.values_mut() {
            let mut out = String::new();
            for part in path.split(['/', '\\']).filter(|p| !p.is_empty()) {
                crate::metainfo::sanitize::sanitize_append_path_element(&mut out, part.as_bytes());
            }
            *path = out;
        }
        r.mapped_files.retain(|_, p| !p.is_empty());
    }

    /// The record as fast-resume data with `info` embedded, for
    /// [`TorrentSource::Resume`](crate::TorrentSource::Resume).
    pub fn to_resume(&self, info: &[u8]) -> Vec<u8> {
        let mut r = self.0.clone();
        r.info = Some(info.to_vec());
        r.encode()
    }

    /// Checks the record against its info dictionary: the info-hashes, the piece count and
    /// length, and that the file priorities, renamed files and pre-allocated files name files
    /// the torrent has. Each problem is one line.
    pub fn check_metadata(&self, info: &[u8]) -> Result<(), Vec<String>> {
        let ti = match TorrentInfo::from_info_section(info, LoadLimits::default()) {
            Ok(ti) => ti,
            Err(e) => return Err(vec![format!("the info dictionary cannot be read: {e}")]),
        };
        let r = &self.0;
        let mut errors = Vec::new();
        let have = ti.info_hashes();
        if r.info_hashes.v1.is_some_and(|h| have.v1 != Some(h))
            || r.info_hashes.v2.is_some_and(|h| have.v2 != Some(h))
        {
            errors.push(format!(
                "the .torrent's info-hash ({}) is not the record's ({})",
                hashes_text(have),
                hashes_text(r.info_hashes)
            ));
        }
        if r.num_pieces != 0 && r.num_pieces != ti.num_pieces() {
            errors.push(format!("num_pieces is {}, the torrent has {}", r.num_pieces, ti.num_pieces()));
        }
        if r.piece_length != 0 && r.piece_length != ti.piece_length() {
            errors.push(format!(
                "piece_length is {}, the torrent's is {}",
                r.piece_length,
                ti.piece_length()
            ));
        }
        let files = ti.num_files();
        if !r.file_priority.is_empty() && r.file_priority.len() != files {
            errors.push(format!(
                "file_priority has {} entries, the torrent has {files} files",
                r.file_priority.len()
            ));
        }
        if let Some(&i) = r.mapped_files.keys().find(|&&i| i as usize >= files) {
            errors.push(format!("file {i} is renamed, but the torrent has only {files} files"));
        }
        if let Some(&i) = r.allocated.iter().find(|&&i| i as usize >= files) {
            errors.push(format!("allocated names file {i}, but the torrent has only {files} files"));
        }
        if errors.is_empty() { Ok(()) } else { Err(errors) }
    }

    /// A `.torrent` file for the record and its metadata: the info dictionary and piece layers
    /// as they are, the trackers, web seeds, comment, creator and date from the record.
    pub fn torrent_file(&self, info: &[u8], layers: Option<&[u8]>) -> Vec<u8> {
        let r = &self.0;
        let s = |v: &str| Entry::Bytes(v.as_bytes().to_vec());
        let mut e = Entry::new_dict();
        if let Some(first) = r.trackers.iter().flatten().next() {
            *e.key("announce") = s(first);
        }
        if r.trackers.iter().flatten().nth(1).is_some() {
            *e.key("announce-list") = Entry::List(
                r.trackers.iter().map(|t| Entry::List(t.iter().map(|u| s(u)).collect())).collect(),
            );
        }
        if !r.comment.is_empty() {
            *e.key("comment") = s(&r.comment);
        }
        if !r.created_by.is_empty() {
            *e.key("created by") = s(&r.created_by);
        }
        if let Some(d) = r.creation_date {
            *e.key("creation date") = Entry::Int(d);
        }
        *e.key("info") = Entry::Preformatted(info.to_vec());
        if let Some(l) = layers {
            *e.key("piece layers") = Entry::Preformatted(l.to_vec());
        }
        if !r.url_seeds.is_empty() {
            *e.key("url-list") = Entry::List(r.url_seeds.iter().map(|u| s(u)).collect());
        }
        if !r.http_seeds.is_empty() {
            *e.key("httpseeds") = Entry::List(r.http_seeds.iter().map(|u| s(u)).collect());
        }
        e.bencode()
    }

    /// The record as `torrents/<key>.ini` text, `extra` (the frontend's `pref.*` lines, keys
    /// without the prefix) at the end. Lines end in `\n`.
    pub fn to_text(&self, extra: &[(String, String)]) -> String {
        let r = &self.0;
        let mut out = String::new();
        let mut line = |k: &str, v: &str| {
            out.push_str(k);
            out.push('=');
            out.push_str(&printable(v));
            out.push('\n');
        };
        let b = |v: bool| if v { "1" } else { "0" };
        line("info_hash", &r.info_hashes.v1.map(|h| h.to_hex()).unwrap_or_default());
        line("info_hash2", &r.info_hashes.v2.map(|h| h.to_hex()).unwrap_or_default());
        line("name", &r.name);
        line("save_path", &r.save_path);
        line("paused", b(r.paused));
        line("auto_managed", b(r.auto_managed));
        if r.stop_when_ready {
            line("stop_when_ready", "1");
        }
        line("added", &r.added_time.to_string());
        line("completed", &r.completed_time.to_string());
        line("uploaded", &r.total_uploaded.to_string());
        line("downloaded", &r.total_downloaded.to_string());
        line("active_time", &r.active_time.to_string());
        line("finished_time", &r.finished_time.to_string());
        line("seeding_time", &r.seeding_time.to_string());
        line("num_pieces", &r.num_pieces.to_string());
        line("piece_length", &r.piece_length.to_string());
        line("total_size", &r.total_size.to_string());
        if let Some(fs) = r.file_sizes {
            line("file_size", &fs.total.to_string());
            line("selected_size", &fs.selected.to_string());
        }
        line("pieces", &pieces_text(r.pieces.as_ref(), r.num_pieces));
        if let Some(w) = &r.wanted_pieces {
            line("wanted_pieces", &hex::encode(w.as_bytes()));
        }
        for (piece, blocks) in &r.unfinished {
            line("unfinished", &format!("{piece} {}", hex::encode(blocks.as_bytes())));
        }
        if !r.file_priority.is_empty() {
            line("file_priority", &join(r.file_priority.iter()));
        }
        for (i, path) in &r.mapped_files {
            line("file", &format!("{i} {path}"));
        }
        if !r.allocated.is_empty() {
            line("allocated", &join(r.allocated.iter()));
        }
        for (tier, urls) in r.trackers.iter().enumerate() {
            for url in urls {
                line("tracker", &format!("{tier} {url}"));
            }
        }
        for u in &r.url_seeds {
            line("url_seed", u);
        }
        for u in &r.http_seeds {
            line("http_seed", u);
        }
        line("sequential", b(r.sequential_download));
        line("super_seeding", b(r.super_seeding));
        line("first_last", b(r.first_last_pieces));
        line("disable_dht", b(r.disable_dht));
        line("disable_lsd", b(r.disable_lsd));
        line("disable_pex", b(r.disable_pex));
        line("extra_trackers_pending", b(r.extra_trackers_pending));
        if let Some(p) = r.private {
            line("private", b(p));
        }
        line("upload_limit", &r.upload_rate_limit.to_string());
        line("download_limit", &r.download_rate_limit.to_string());
        line("max_connections", &r.max_connections.map_or("-1".to_owned(), |v| v.to_string()));
        line("max_uploads", &r.max_uploads.map_or("-1".to_owned(), |v| v.to_string()));
        if let Some(q) = r.queue_position {
            line("queue_position", &q.to_string());
        }
        if !r.comment.is_empty() {
            line("comment", &r.comment);
        }
        if !r.created_by.is_empty() {
            line("created_by", &r.created_by);
        }
        if let Some(d) = r.creation_date {
            line("creation_date", &d.to_string());
        }
        for (k, v) in extra {
            line(&format!("{PREF_PREFIX}{k}"), v);
        }
        format!("{RECORD_HEADER}\n{out}")
    }

    /// Reads [`to_text`](Self::to_text)'s text: the record and the `pref.*` lines (keys without
    /// the prefix, in file order). A BOM, CRLF line ends, blank lines and `#` comments are fine;
    /// every other problem is an error naming its line.
    pub fn from_text(text: &str) -> Result<(TorrentRecord, PrefLines), Vec<LineError>> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let mut r = ResumeData { max_connections: None, max_uploads: None, ..Default::default() };
        let mut extra = Vec::new();
        let mut errors = Vec::new();
        let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
        let mut tiers: BTreeMap<u32, Vec<String>> = BTreeMap::new();
        let mut pieces: Option<(usize, String)> = None;
        let mut wanted: Option<(usize, String)> = None;
        let mut unfinished: Vec<(usize, String)> = Vec::new();
        let (mut file_size, mut selected_size) = (None, None);
        for (n, raw) in text.split('\n').enumerate() {
            let n = n + 1;
            let line = raw.strip_suffix('\r').unwrap_or(raw);
            if line.trim().is_empty() || line.trim_start().starts_with('#') {
                continue;
            }
            let err = |m: String| LineError { line: n, text: line.to_owned(), message: m };
            let Some((key, value)) = line.split_once('=') else {
                errors.push(err("not a key=value line".to_owned()));
                continue;
            };
            let key = key.trim();
            if let Some(k) = key.strip_prefix(PREF_PREFIX) {
                if k.is_empty() {
                    errors.push(err("pref. needs a name after it".to_owned()));
                } else {
                    extra.push((k.to_owned(), value.to_owned()));
                }
                continue;
            }
            const REPEATED: &[&str] = &["unfinished", "file", "tracker", "url_seed", "http_seed"];
            if !REPEATED.contains(&key) {
                if let Some(first) = seen.insert(key, n) {
                    errors.push(err(format!("{key} is given twice (first on line {first})")));
                    continue;
                }
            }
            if value.chars().any(|c| c.is_control()) {
                errors.push(err("the value holds a control character".to_owned()));
                continue;
            }
            let v = value.trim();
            let result: Result<(), String> = (|| {
                match key {
                    "info_hash" => r.info_hashes.v1 = opt_hash::<20>(v)?.map(Sha1Hash),
                    "info_hash2" => r.info_hashes.v2 = opt_hash::<32>(v)?.map(Sha256Hash),
                    "name" => r.name = value.to_owned(),
                    "save_path" => {
                        if v.is_empty() {
                            return Err("save_path is empty".to_owned());
                        }
                        r.save_path = value.to_owned();
                    }
                    "paused" => r.paused = flag(v)?,
                    "auto_managed" => r.auto_managed = flag(v)?,
                    "stop_when_ready" => r.stop_when_ready = flag(v)?,
                    "added" => r.added_time = int(v)?,
                    "completed" => r.completed_time = int(v)?,
                    "uploaded" => r.total_uploaded = int(v)?,
                    "downloaded" => r.total_downloaded = int(v)?,
                    "active_time" => r.active_time = int(v)?,
                    "finished_time" => r.finished_time = int(v)?,
                    "seeding_time" => r.seeding_time = int(v)?,
                    "num_pieces" => r.num_pieces = int(v)?,
                    "piece_length" => r.piece_length = int(v)?,
                    "total_size" => r.total_size = int(v)?,
                    "file_size" => file_size = Some(int::<u64>(v)?),
                    "selected_size" => selected_size = Some(int::<u64>(v)?),
                    "pieces" => pieces = Some((n, v.to_owned())),
                    "wanted_pieces" => wanted = Some((n, v.to_owned())),
                    "unfinished" => unfinished.push((n, v.to_owned())),
                    "file_priority" => {
                        r.file_priority = list::<u8>(v)?;
                        if let Some(p) = r.file_priority.iter().find(|&&p| p > 7) {
                            return Err(format!("a file priority is 0 to 7, not {p}"));
                        }
                    }
                    "file" => {
                        let (i, path) = split_number(value.trim_start())?;
                        if path.is_empty() {
                            return Err("the file's new name is empty".to_owned());
                        }
                        if relative_escapes(path) {
                            return Err("a relative file name may not leave the save folder (..)".to_owned());
                        }
                        if r.mapped_files.insert(i, path.to_owned()).is_some() {
                            return Err(format!("file {i} is renamed twice"));
                        }
                    }
                    "allocated" => r.allocated = list::<u32>(v)?,
                    "tracker" => {
                        let (tier, url) = split_number(v)?;
                        if url.is_empty() {
                            return Err("the tracker's address is empty".to_owned());
                        }
                        tiers.entry(tier).or_default().push(url.to_owned());
                    }
                    "url_seed" => r.url_seeds.push(v.to_owned()),
                    "http_seed" => r.http_seeds.push(v.to_owned()),
                    "sequential" => r.sequential_download = flag(v)?,
                    "super_seeding" => r.super_seeding = flag(v)?,
                    "first_last" => r.first_last_pieces = flag(v)?,
                    "disable_dht" => r.disable_dht = flag(v)?,
                    "disable_lsd" => r.disable_lsd = flag(v)?,
                    "disable_pex" => r.disable_pex = flag(v)?,
                    "extra_trackers_pending" => r.extra_trackers_pending = flag(v)?,
                    "private" => r.private = Some(flag(v)?),
                    "upload_limit" => r.upload_rate_limit = int(v)?,
                    "download_limit" => r.download_rate_limit = int(v)?,
                    "max_connections" => r.max_connections = limit(v)?,
                    "max_uploads" => r.max_uploads = limit(v)?,
                    "queue_position" => r.queue_position = Some(int(v)?),
                    "comment" => r.comment = value.to_owned(),
                    "created_by" => r.created_by = value.to_owned(),
                    "creation_date" => r.creation_date = Some(int(v)?),
                    _ => return Err(format!("unknown key {key}")),
                }
                Ok(())
            })();
            if let Err(m) = result {
                errors.push(err(m));
            }
        }
        let whole = |m: String| LineError { line: 0, text: String::new(), message: m };
        if r.info_hashes.v1.is_none() && r.info_hashes.v2.is_none() {
            errors.push(whole("the record has no info_hash or info_hash2".to_owned()));
        }
        if !seen.contains_key("save_path") {
            errors.push(whole("the record has no save_path".to_owned()));
        }
        let lines: Vec<&str> = text.split('\n').collect();
        let at = |n: usize| lines.get(n - 1).map_or("", |l| l.strip_suffix('\r').unwrap_or(l)).to_owned();
        let num_pieces = r.num_pieces;
        let bits = |n: usize, v: &str, what: &str| -> Result<Bitfield, LineError> {
            let bytes = hex_bytes(v).map_err(|m| LineError { line: n, text: at(n), message: m })?;
            let want = (num_pieces as usize).div_ceil(8);
            if num_pieces > 0 && bytes.len() != want {
                return Err(LineError {
                    line: n,
                    text: at(n),
                    message: format!("{what} has {} bytes; {num_pieces} pieces need {want}", bytes.len()),
                });
            }
            let len = if num_pieces > 0 { num_pieces as usize } else { bytes.len() * 8 };
            Ok(Bitfield::from_bytes(&bytes, len).expect("length checked"))
        };
        if let Some((n, v)) = pieces {
            match v.as_str() {
                "none" => {}
                "all" if r.num_pieces > 0 => r.pieces = Some(Bitfield::new(r.num_pieces as usize, true)),
                "all" => errors.push(LineError {
                    line: n,
                    text: at(n),
                    message: "pieces=all needs num_pieces".to_owned(),
                }),
                _ => match bits(n, &v, "pieces") {
                    Ok(bf) => r.pieces = (!bf.is_empty()).then_some(bf),
                    Err(e) => errors.push(e),
                },
            }
        }
        if let Some((n, v)) = wanted {
            match bits(n, &v, "wanted_pieces") {
                Ok(bf) => r.wanted_pieces = Some(bf),
                Err(e) => errors.push(e),
            }
        }
        for (n, v) in unfinished {
            let parsed = split_number(&v).and_then(|(piece, mask)| Ok((piece, hex_bytes(mask)?)));
            match parsed {
                Ok((piece, mask)) if !mask.is_empty() && (r.num_pieces == 0 || piece < r.num_pieces) => {
                    r.unfinished
                        .push((piece, Bitfield::from_bytes(&mask, mask.len() * 8).expect("whole bytes")));
                }
                Ok((piece, _)) => errors.push(LineError {
                    line: n,
                    text: at(n),
                    message: format!("piece {piece} is past the last piece, or its block mask is empty"),
                }),
                Err(m) => errors.push(LineError { line: n, text: at(n), message: m }),
            }
        }
        match (file_size, selected_size) {
            (Some(total), Some(selected)) if selected <= total => {
                r.file_sizes = Some(crate::FileSizes { total, selected });
            }
            (None, None) => {}
            _ => errors.push(whole(
                "file_size and selected_size come together, selected_size not over file_size".to_owned(),
            )),
        }
        r.trackers = tiers.into_values().collect();
        if errors.is_empty() { Ok((TorrentRecord(r), extra)) } else { Err(errors) }
    }
}

fn hashes_text(h: InfoHashes) -> String {
    match (h.v1, h.v2) {
        (Some(a), Some(b)) => format!("{} / {}", a.to_hex(), b.to_hex()),
        (Some(a), None) => a.to_hex(),
        (None, Some(b)) => b.to_hex(),
        (None, None) => "none".to_owned(),
    }
}

/// `v` without control characters (a line break would end the value): each becomes U+FFFD.
fn printable(v: &str) -> std::borrow::Cow<'_, str> {
    if v.chars().any(char::is_control) {
        v.chars().map(|c| if c.is_control() { '\u{fffd}' } else { c }).collect::<String>().into()
    } else {
        v.into()
    }
}

/// `pieces`: `all` for a complete torrent, `none` for none known, else the bytes in hex.
fn pieces_text(p: Option<&Bitfield>, num_pieces: u32) -> String {
    match p {
        None => "none".to_owned(),
        Some(p) if num_pieces > 0 && *p == Bitfield::new(num_pieces as usize, true) => "all".to_owned(),
        Some(p) => hex::encode(p.as_bytes()),
    }
}

fn join<T: ToString>(v: impl Iterator<Item = T>) -> String {
    v.map(|x| x.to_string()).collect::<Vec<_>>().join(",")
}

fn flag(v: &str) -> Result<bool, String> {
    match v {
        "0" => Ok(false),
        "1" => Ok(true),
        _ => Err(format!("expected 0 or 1, not {v:?}")),
    }
}

fn int<T: std::str::FromStr>(v: &str) -> Result<T, String> {
    v.parse().map_err(|_| format!("expected a whole number in range, not {v:?}"))
}

/// `-1` for none, else a count.
fn limit(v: &str) -> Result<Option<u32>, String> {
    if v == "-1" { Ok(None) } else { int(v).map(Some) }
}

fn list<T: std::str::FromStr>(v: &str) -> Result<Vec<T>, String> {
    if v.is_empty() {
        return Ok(Vec::new());
    }
    v.split(',').map(|x| int(x.trim())).collect()
}

/// `"<number> <rest>"`.
fn split_number(v: &str) -> Result<(u32, &str), String> {
    let (n, rest) =
        v.split_once(' ').ok_or_else(|| format!("expected a number, a space and the rest, not {v:?}"))?;
    Ok((int(n)?, rest))
}

fn opt_hash<const N: usize>(v: &str) -> Result<Option<[u8; N]>, String> {
    if v.is_empty() {
        return Ok(None);
    }
    let mut out = [0u8; N];
    if v.len() != N * 2 || !hex::decode_into(&v.to_ascii_lowercase(), &mut out) {
        return Err(format!("expected {} hexadecimal digits", N * 2));
    }
    Ok(Some(out))
}

fn hex_bytes(v: &str) -> Result<Vec<u8>, String> {
    if v.len() % 2 != 0 {
        return Err("expected an even number of hexadecimal digits".to_owned());
    }
    let mut out = vec![0u8; v.len() / 2];
    if !hex::decode_into(&v.to_ascii_lowercase(), &mut out) {
        return Err("expected hexadecimal digits".to_owned());
    }
    Ok(out)
}

/// Whether a relative path (`/` or `\` separated) climbs out of its folder with `..`.
fn relative_escapes(path: &str) -> bool {
    let absolute = path.starts_with(['/', '\\']) || path.as_bytes().get(1) == Some(&b':');
    !absolute && path.split(['/', '\\']).any(|c| c == "..")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A restored torrent the user had stopped checks its files, then stops (D109); a queued
    /// one (auto-managed) is left to the queue; both survive the text form and resume data.
    #[test]
    fn a_stopped_torrent_is_checked_then_stopped_again() {
        let mut t = sample();
        t.0.paused = true;
        t.0.auto_managed = false;
        assert!(t.0.pieces.as_ref().is_some_and(|p| !p.none_set()), "the sample claims pieces");
        let mut nothing = t.clone();
        nothing.0.pieces = None;
        nothing.0.unfinished.clear();
        nothing.distrust();
        assert!(nothing.0.paused && !nothing.0.stop_when_ready);
        t.0.file_marks = crate::disk::FileRecord::decode(&[1; 56]);
        t.0.folder_marks = crate::disk::FolderMark::decode(&[1; 48]);
        t.distrust();
        assert!(t.0.file_marks.is_empty());
        assert!(t.0.folder_marks.is_empty());
        assert!(!t.0.paused && t.0.stop_when_ready && t.0.pieces.is_none());
        let p = t.magnet_params();
        assert!(
            p.flags.contains(crate::TorrentFlags::STOP_WHEN_READY)
                && !p.flags.contains(crate::TorrentFlags::PAUSED)
        );
        let (back, _) = TorrentRecord::from_text(&t.to_text(&[])).unwrap();
        assert!(back.0.stop_when_ready);
        assert!(ResumeData::decode(&t.0.encode()).unwrap().stop_when_ready);
        let mut q = sample();
        q.0.paused = true;
        q.0.auto_managed = true;
        q.distrust();
        assert!(q.0.paused && !q.0.stop_when_ready);
        assert!(!ResumeData::decode(&q.0.encode()).unwrap().stop_when_ready);
    }

    fn sample() -> TorrentRecord {
        let mut r = ResumeData {
            info_hashes: InfoHashes { v1: Some(Sha1Hash([0xab; 20])), v2: Some(Sha256Hash([0xcd; 32])) },
            name: "Ünï name".into(),
            save_path: r"C:\Users\u\Downloads".into(),
            total_uploaded: 5,
            total_downloaded: 7,
            added_time: 1_700_000_000,
            completed_time: -1,
            paused: true,
            auto_managed: false,
            num_pieces: 10,
            piece_length: 16384,
            total_size: 160_000,
            file_sizes: Some(crate::FileSizes { total: 160_000, selected: 100_000 }),
            file_priority: vec![4, 0, 7],
            mapped_files: [(1, "sub/b.bin".to_owned()), (2, "/elsewhere/c.bin".to_owned())].into(),
            trackers: vec![
                vec!["http://a/announce".into(), "http://b/announce".into()],
                vec!["udp://c:80".into()],
            ],
            url_seeds: vec!["http://seed/".into()],
            max_connections: Some(50),
            max_uploads: None,
            queue_position: Some(3),
            comment: "c".into(),
            creation_date: Some(1_600_000_000),
            private: Some(true),
            allocated: vec![0, 2],
            ..Default::default()
        };
        let mut p = Bitfield::new(10, false);
        p.set(0, true);
        p.set(9, true);
        r.pieces = Some(p);
        r.wanted_pieces = Some(Bitfield::new(10, true));
        r.unfinished = vec![(3, Bitfield::from_bytes(&[0xf0], 8).unwrap())];
        TorrentRecord(r)
    }

    #[test]
    fn text_round_trip() {
        let rec = sample();
        let extra = vec![("label".to_owned(), "tv".to_owned()), ("tags".to_owned(), "a,b".to_owned())];
        let text = rec.to_text(&extra);
        assert!(text.starts_with(RECORD_HEADER), "{text}");
        assert!(text.contains("save_path=C:\\Users\\u\\Downloads\n"), "{text}");
        assert!(text.contains("tracker=1 udp://c:80\n") && text.contains("pref.tags=a,b\n"), "{text}");
        let (back, back_extra) = TorrentRecord::from_text(&text).unwrap();
        assert_eq!(back, rec);
        assert_eq!(back_extra, extra);
        // CRLF and a BOM, as Notepad may save it
        let crlf = format!("\u{feff}{}", text.replace('\n', "\r\n"));
        assert_eq!(TorrentRecord::from_text(&crlf).unwrap().0, rec);
    }

    #[test]
    fn complete_and_unknown_pieces() {
        let mut rec = sample();
        rec.0.pieces = Some(Bitfield::new(10, true));
        let text = rec.to_text(&[]);
        assert!(text.contains("pieces=all\n"));
        assert!(TorrentRecord::from_text(&text).unwrap().0.is_complete());
        rec.0.pieces = None;
        let text = rec.to_text(&[]);
        assert!(text.contains("pieces=none\n"));
        assert_eq!(TorrentRecord::from_text(&text).unwrap().0, rec);
    }

    #[test]
    fn errors_name_their_lines() {
        let text = sample().to_text(&[]);
        let edit = |from: &str, to: &str| {
            assert!(text.contains(from), "{from}");
            TorrentRecord::from_text(&text.replace(from, to)).unwrap_err()
        };
        let e = edit("paused=1", "paused=yes");
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].text, "paused=yes");
        assert!(e[0].message.contains("0 or 1"));
        assert!(e[0].line > 1);
        assert!(edit("paused=1", "pasued=1")[0].message.contains("unknown key pasued"));
        assert!(edit("info_hash=abab", "info_hash=zzab")[0].message.contains("hexadecimal"));
        assert!(edit("\npieces=", "\npieces=ff")[0].message.contains("10 pieces need 2"));
        assert!(edit("file_priority=4,0,7", "file_priority=4,0,9")[0].message.contains("0 to 7"));
        assert!(edit("file=1 sub/b.bin", "file=1 ../../etc/x")[0].message.contains(".."));
        assert!(edit("name=", "name=x\nname=")[0].message.contains("twice"));
        assert!(edit("tracker=1 udp://c:80", "tracker=x udp://c:80")[0].message.contains("whole number"));
        assert!(edit("file_size=160000\n", "")[0].message.contains("come together"));
        let no_path = text.lines().filter(|l| !l.starts_with("save_path=")).collect::<Vec<_>>().join("\n");
        let e = TorrentRecord::from_text(&no_path).unwrap_err();
        assert!(e.iter().any(|e| e.line == 0 && e.message.contains("save_path")), "{e:?}");
        let e = TorrentRecord::from_text("save_path=/x\nnot a line\n").unwrap_err();
        assert!(e.iter().any(|e| e.line == 2 && e.message.contains("key=value")), "{e:?}");
        assert!(e.iter().any(|e| e.message.contains("no info_hash")), "{e:?}");
    }

    #[test]
    fn control_characters_never_reach_a_line() {
        let mut rec = sample();
        rec.0.name = "a\nb".into();
        let text = rec.to_text(&[]);
        assert!(text.contains("name=a\u{fffd}b\n"));
        assert_eq!(TorrentRecord::from_text(&text).unwrap().0.name(), "a\u{fffd}b");
    }

    #[test]
    fn metadata_checks_and_torrent_file() {
        let info = b"d6:lengthi160000e4:name1:x12:piece lengthi16384e6:pieces200:".to_vec();
        let mut info = info;
        info.extend_from_slice(&[7u8; 200]);
        info.push(b'e');
        let ti = TorrentInfo::from_info_section(&info, LoadLimits::default()).unwrap();
        let mut rec = sample();
        rec.0.info_hashes = ti.info_hashes();
        rec.0.file_priority = vec![4];
        rec.0.mapped_files.clear();
        rec.0.allocated.clear();
        assert_eq!(rec.check_metadata(&info), Ok(()));
        let file = rec.torrent_file(&info, None);
        let parts = parse_torrent_file(&file).unwrap();
        assert_eq!(parts.info, info);
        assert!(parts.layers.is_none());
        let back = TorrentInfo::from_bytes(&file).unwrap();
        assert_eq!(back.info_hashes(), ti.info_hashes());
        rec.0.file_priority = vec![4, 4];
        rec.0.num_pieces = 11;
        rec.0.info_hashes.v1 = Some(Sha1Hash([1; 20]));
        let e = rec.check_metadata(&info).unwrap_err();
        assert_eq!(e.len(), 3, "{e:?}");
        assert!(rec.check_metadata(b"de").is_err());
        assert!(parse_torrent_file(b"not bencode").is_err());
    }

    #[test]
    fn read_and_write_a_library() {
        let dir = crate::disk::tests::temp_dir("library-rw");
        let rec = sample();
        let mut t = LibraryTorrent {
            key: rec.key(),
            record: rec.clone(),
            info: Some(b"d4:name1:xe".to_vec()),
            layers: Some(b"de".to_vec()),
        };
        // The local store has a file record. The exported library must omit it.
        t.record.0.file_marks = crate::disk::FileRecord::decode(&[1; 112]);
        t.record.0.folder_marks = crate::disk::FolderMark::decode(&[1; 48]);
        write(&dir, None, std::slice::from_ref(&t)).unwrap();
        // a second write into the same folder is refused
        assert!(write(&dir, None, std::slice::from_ref(&t)).is_err());
        let lib = read(&dir, None).unwrap();
        assert!(lib.problems.is_empty(), "{:?}", lib.problems);
        assert_eq!(lib.torrents.len(), 1);
        let got = &lib.torrents[0];
        assert_eq!(got.key, t.key);
        assert_eq!(got.record, rec);
        assert_eq!(got.info, t.info);
        assert_eq!(got.layers, t.layers);
        // reading changes nothing, and a torn journal tail is reported, not cut
        let log = dir.join("resume.log");
        let mut bytes = std::fs::read(&log).unwrap();
        bytes.extend_from_slice(b"LTR1\x05");
        std::fs::write(&log, &bytes).unwrap();
        let lib = read(&dir, None).unwrap();
        assert_eq!(lib.torrents.len(), 1);
        assert!(lib.problems[0].contains("torn"), "{:?}", lib.problems);
        assert_eq!(std::fs::read(&log).unwrap(), bytes);
        // an empty folder is an empty library
        let empty = crate::disk::tests::temp_dir("library-empty");
        let lib = read(&empty, None).unwrap();
        assert!(lib.torrents.is_empty() && lib.problems.is_empty());
        // not a resume database
        std::fs::write(empty.join("resume.db"), b"d3:fooi1ee").unwrap();
        assert!(read(&empty, None).is_err());
        std::fs::remove_dir_all(empty).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }
}
