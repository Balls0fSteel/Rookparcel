//! Frontend preferences in a small `key=value` text file (values verbatim, one per line) (window layout, columns, default save
//! folder). Unknown keys are kept, so older and newer builds can share one file. The engine's
//! own settings are kept here too, as `lt.<name>` lines (see [`crate::settings`]).
//!
//! The keys [`is_sealed_key`] names (the proxy password, the search sources' API keys) are
//! secrets: [`Prefs::get`] gives their plain
//! value, while [`Prefs::entries`] and the file hold them sealed ([`crate::secret`]: DPAPI on
//! Windows, plain elsewhere). Every frontend's store (the GUIs' `rookparcel.ini`, nox's
//! `webui.json` `options`) goes through `set` / `entries`, so each gets the sealed form.
//!
//! A file that is there but cannot be read is never taken for a first start (D70): see
//! [`LoadProblem`].

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rookparcel_core::util::private_file;

use crate::columns::Column;

/// The fixed keys whose values are secrets, sealed in the file ([`crate::secret`]).
/// The search helper's generated API key and admin password are kept in its own `helper.ini`
/// ([`crate::search::helper::config`]) under the last two.
pub const SEALED: &[&str] = &["lt.proxy_password", "helper.api_key", "helper.password"];

/// Whether `key`'s value is a secret, sealed in the file: the [`SEALED`] keys and every
/// search source's API key (`search.source.<n>.key`, [`crate::search::source`]).
pub fn is_sealed_key(key: &str) -> bool {
    SEALED.contains(&key)
        || key
            .strip_prefix("search.source.")
            .and_then(|rest| rest.strip_suffix(".key"))
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()))
}

/// Whether `key`'s value is a secret or stands for one: the sealed keys ([`is_sealed_key`]),
/// and the salted hashes of the Web UI's password and API key (a GUI's hosted Web UI, nox's
/// options) and of the UI lock's PIN. The copies kept beside the file (a version change's
/// `.bak`, a damaged file's `.damaged-`) leave them out, so a password changed since does not
/// live on there ([`without_secret_lines`], `guard`). The lines go whole, never emptied. Copied
/// back by hand, such a file has none of them: the proxy and the search sources need theirs
/// typed again, a GUI's Web UI does not start without a login and nox makes a temporary
/// password, there is no API key, and the windows' lock is off until a PIN is set again. The
/// lists' addresses keep their lines, cleaned of credentials ([`is_address_key`]).
pub fn is_secret_key(key: &str) -> bool {
    is_sealed_key(key) || ["webui.password", "webui.api_key", crate::ui_lock::PIN_KEY].contains(&key)
}

/// The keys of the addresses lists are fetched from (the trackers' list, D66; the IP filter's,
/// D75): a subscription's user name, password or PIN may be part of them. The copies kept beside
/// the file keep such an address as the Logger shows it ([`crate::ip_filter_list::redact`]:
/// without the user name and password, the query and the fragment), not whole.
pub fn is_address_key(key: &str) -> bool {
    ["trackers.url", "ipfilter.url"].contains(&key)
}

/// A list address as the copies kept beside the file hold it ([`is_address_key`]): `None` when
/// it is fine as it is (nothing [`crate::ip_filter_list::redact`] would take out).
pub fn address_without_secrets(url: &str) -> Option<String> {
    let url = url.trim();
    let clean = crate::ip_filter_list::redact(url);
    (clean != url).then_some(clean)
}

/// A `key=value` line whose key [`is_secret_key`] names (read as [`parse`] reads it).
fn is_secret_line(line: &str) -> bool {
    let line = line.trim_start_matches('\u{feff}');
    !line.trim_start().starts_with('#') && line.split_once('=').is_some_and(|(k, _)| is_secret_key(k.trim()))
}

/// A `key=value` line of a list address that holds more than [`address_without_secrets`] keeps:
/// the line with the address cleaned, every other character (the key, the blanks around the
/// value, the line's end) as it was. `None` for any other line.
fn address_line_without_secrets(line: &str) -> Option<String> {
    let body = line.trim_start_matches('\u{feff}');
    if body.trim_start().starts_with('#') {
        return None;
    }
    let (key, value) = line.split_once('=')?;
    if !is_address_key(key.trim_start_matches('\u{feff}').trim()) {
        return None;
    }
    let url = value.trim();
    let clean = address_without_secrets(url)?;
    let lead = value.len() - value.trim_start().len();
    Some(format!("{key}={}{clean}{}", &value[..lead], &value[lead + url.len()..]))
}

/// What becomes of one line in the copies: `None` when it goes (a secret, [`is_secret_key`]; an
/// address with credentials that does not read as text, so it cannot be cleaned), else the line,
/// a list address cleaned ([`address_line_without_secrets`]).
fn copy_line(text: &str, valid: bool) -> Option<Option<String>> {
    if is_secret_line(text) {
        return None;
    }
    match address_line_without_secrets(text) {
        Some(_) if !valid => None,
        clean => Some(clean),
    }
}

/// The bytes of a `key=value` file without the lines of secrets ([`is_secret_key`]) and with
/// the list addresses cleaned ([`is_address_key`]), every other byte as it was: UTF-8 or 8-bit
/// text line by line, UTF-16 (with its byte order mark, a stray last byte kept) unit by unit, so
/// a damaged file's copy keeps its damage. A list address with credentials on a line that does
/// not read as text goes with its line.
pub fn without_secret_lines(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    match utf16_units(bytes) {
        Some((units, odd)) => {
            let big = bytes[0] == 0xFE;
            out.extend_from_slice(&bytes[..2]);
            let mut put = |units: &mut dyn Iterator<Item = u16>| {
                for u in units {
                    out.extend(if big { u.to_be_bytes() } else { u.to_le_bytes() });
                }
            };
            for line in units.split_inclusive(|&u| u == u16::from(b'\n')) {
                let valid = String::from_utf16(line).is_ok();
                match copy_line(&String::from_utf16_lossy(line), valid) {
                    None => {}
                    Some(None) => put(&mut line.iter().copied()),
                    Some(Some(clean)) => put(&mut clean.encode_utf16()),
                }
            }
            if odd {
                out.extend(bytes.last());
            }
        }
        None => {
            for line in bytes.split_inclusive(|&b| b == b'\n') {
                let valid = std::str::from_utf8(line).is_ok();
                match copy_line(&String::from_utf8_lossy(line), valid) {
                    None => {}
                    Some(None) => out.extend_from_slice(line),
                    Some(Some(clean)) => out.extend_from_slice(clean.as_bytes()),
                }
            }
        }
    }
    out
}

/// Why the preferences file was not read as it is (D70, [`Prefs::problem`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadProblem {
    /// The file is there but could not be read (the error): the preferences are empty, and
    /// this run never saves over the file.
    Unreadable(String),
    /// The file was not valid text (UTF-8, or UTF-16 with its byte order mark), or had text but
    /// no setting in it (zeroes after a crash): it was read with the bad bytes replaced, after a
    /// copy of it was kept at `copy`. Without a copy this run never saves over the file.
    Damaged { copy: Option<PathBuf> },
    /// No settings (no file, or an empty one) beside an engine library with torrents in it: the
    /// settings were lost, so this is no first start ([`crate::guard::on_start`]).
    NoSettings,
}

#[derive(Debug, Default)]
pub struct Prefs {
    path: Option<PathBuf>,
    /// Plain values.
    values: BTreeMap<String, String>,
    /// The stored (file) form of the sealed keys ([`is_sealed_key`]) that are set.
    sealed: BTreeMap<String, String>,
    /// Every `set` and `remove` since [`Prefs::take_changes`], once [`Prefs::track_changes`]
    /// turned it on: for a copy kept elsewhere (the Web UI a GUI hosts mirrors its
    /// preferences, D40).
    journal: Option<Vec<Change>>,
    /// The portable folder (D42): the path keys ([`crate::profile::is_path_key`]) inside it are
    /// written relative to it and read back absolute, so in memory every path is absolute.
    root: Option<PathBuf>,
    /// How the file was read, when not as it is.
    problem: Option<LoadProblem>,
    /// Whether [`Prefs::save`] stamps the file (D70, [`crate::guard::on_start`] sets it).
    stamp: Stamp,
}

/// What [`Prefs::save`] writes of the D70 stamp (`check.version`, `check.guard`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Stamp {
    /// Nothing: preferences no start check looked at (a remote window's, a helper's file).
    #[default]
    Off,
    /// This version's own reading of the settings, at every save.
    On,
    /// The stamp as the file had it: its reading awaits the user's confirmation, so the next
    /// start compares again.
    Kept,
}

/// One recorded change: the key and its new plain value, `None` once removed.
pub type Change = (String, Option<String>);

impl Clone for Prefs {
    /// A copy starts with an empty journal (tracking stays on): the original's pending changes
    /// are the original's to hand on.
    fn clone(&self) -> Prefs {
        Prefs {
            path: self.path.clone(),
            values: self.values.clone(),
            sealed: self.sealed.clone(),
            journal: self.journal.as_ref().map(|_| Vec::new()),
            root: self.root.clone(),
            problem: self.problem.clone(),
            stamp: self.stamp,
        }
    }
}

impl Prefs {
    /// Loads `path`; a missing file gives empty preferences that save to `path`, and a file
    /// that cannot be read as it is gives a [`Prefs::problem`]. In portable mode its paths are
    /// relative to the portable folder ([`Prefs::in_root`]).
    pub fn load(path: impl Into<PathBuf>) -> Prefs {
        Prefs::load_in(path, crate::profile::current().portable_root.as_deref())
    }

    /// [`Prefs::load`] with the paths inside `root` written relative to it (`None`: absolute).
    pub fn load_in(path: impl Into<PathBuf>, root: Option<&Path>) -> Prefs {
        let path = path.into();
        let (text, problem) = read(&path);
        let mut p = Prefs::from_raw(Some(path), parse(&text), root);
        p.problem = problem;
        p
    }

    /// How the file was read, when not as it is (D70).
    pub fn problem(&self) -> Option<&LoadProblem> {
        self.problem.as_ref()
    }

    /// Whether [`Prefs::save`] writes: not over a file this run could not read, nor over a
    /// damaged one it could not keep a copy of.
    pub fn may_save(&self) -> bool {
        !matches!(self.problem, Some(LoadProblem::Unreadable(_) | LoadProblem::Damaged { copy: None }))
    }

    pub(crate) fn set_problem(&mut self, problem: LoadProblem) {
        self.problem = Some(problem);
    }

    pub(crate) fn clear_problem(&mut self) {
        self.problem = None;
    }

    /// Preferences from `key=value` text, as [`Prefs::to_text`] writes it, with no file.
    pub fn from_text(text: &str) -> Prefs {
        Prefs::from_raw(None, parse(text), None)
    }

    fn from_raw(path: Option<PathBuf>, raw: BTreeMap<String, String>, root: Option<&Path>) -> Prefs {
        let mut p = Prefs { path, root: root.map(Path::to_path_buf), ..Prefs::default() };
        for (k, v) in raw {
            let v = p.path_value(&k, &v, rookparcel_core::util::portable::load);
            p.set(&k, v);
        }
        p
    }

    /// The portable folder its paths are written relative to, if any.
    pub fn in_root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    /// `value` of `key` through `convert` (each `|`-separated part of the recent folders) when
    /// it is a path key and there is a portable folder; as it is otherwise.
    fn path_value(&self, key: &str, value: &str, convert: fn(Option<&Path>, &str) -> String) -> String {
        match &self.root {
            Some(root) if crate::profile::is_path_key(key) => {
                value.split('|').map(|part| convert(Some(root), part)).collect::<Vec<_>>().join("|")
            }
            _ => value.to_owned(),
        }
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Writes the file (through a temporary file, so a crash never leaves half of it), readable
    /// by its owner only on Unix, where the proxy password is plain ([`private_file`]). Nothing
    /// is written when [`Prefs::may_save`] says no: an error then, so the caller's "could not
    /// save" line tells the user that the settings of this run are not kept. A file that already
    /// holds these settings is left as it is ([`private_file::write_if_changed`]): each added
    /// torrent saves, and most change nothing.
    pub fn save(&self) -> std::io::Result<()> {
        let Some(path) = &self.path else { return Ok(()) };
        if !self.may_save() {
            return Err(std::io::Error::other(
                "the file could not be read at start, so nothing is saved over it in this run",
            ));
        }
        if let Some(dir) = path.parent() {
            private_file::create_dir_all(dir)?;
        }
        let stamp = crate::guard::stamp_lines(self);
        if stamp.is_empty() {
            return private_file::write_if_changed(path, self.to_text().as_bytes()).map(drop);
        }
        let mut stamped = self.clone();
        for (k, v) in stamp {
            stamped.set(k, v);
        }
        private_file::write_if_changed(path, stamped.to_text().as_bytes()).map(drop)
    }

    pub(crate) fn stamp(&self) -> Stamp {
        self.stamp
    }

    pub(crate) fn set_stamp(&mut self, stamp: Stamp) {
        self.stamp = stamp;
    }

    pub fn to_text(&self) -> String {
        let mut s = String::from("# Rookparcel preferences\n");
        for (k, v) in self.entries() {
            let v = self.path_value(k, v, rookparcel_core::util::portable::store);
            s.push_str(k);
            s.push('=');
            // Verbatim, so Windows paths stay readable and hand-editable. Line breaks cannot
            // be represented and become spaces.
            s.push_str(&v.replace(['\r', '\n'], " "));
            s.push('\n');
        }
        s
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }

    /// Every key and value as stored (the [`is_sealed_key`] keys sealed), sorted by key. [`Prefs::set`]
    /// takes these back.
    pub fn entries(&self) -> impl Iterator<Item = (&str, &str)> {
        self.values.iter().map(|(k, v)| {
            let v = self.sealed.get(k).unwrap_or(v);
            (k.as_str(), v.as_str())
        })
    }

    pub fn get_i32(&self, key: &str) -> Option<i32> {
        self.get(key)?.trim().parse().ok()
    }

    pub fn get_bool(&self, key: &str, default: bool) -> bool {
        match self.get(key) {
            Some("1" | "true") => true,
            Some("0" | "false") => false,
            _ => default,
        }
    }

    /// Sets a key. For a sealed key ([`is_sealed_key`]) the value is the plain one or a sealed one (as
    /// [`Prefs::entries`] gives it); a sealed one that does not open here (another account's,
    /// corrupt) reads as empty.
    pub fn set(&mut self, key: &str, value: impl ToString) {
        let value = value.to_string();
        if is_sealed_key(key) {
            let plain = crate::secret::open(&value);
            let stored = if crate::secret::is_sealed(&value) {
                value
            } else if self.values.get(key) == Some(&plain) && self.sealed.contains_key(key) {
                // unchanged: no new DPAPI call, and the file does not change at every save
                return;
            } else {
                crate::secret::seal(&plain)
            };
            self.sealed.insert(key.to_owned(), stored);
            self.record(key, Some(&plain));
            self.values.insert(key.to_owned(), plain);
            return;
        }
        self.record(key, Some(&value));
        self.values.insert(key.to_owned(), value);
    }

    pub fn remove(&mut self, key: &str) {
        self.record(key, None);
        self.values.remove(key);
        self.sealed.remove(key);
    }

    /// Records a change for [`Prefs::take_changes`] when it is one (a value set to what it is
    /// already is not).
    fn record(&mut self, key: &str, value: Option<&str>) {
        let Some(j) = &mut self.journal else { return };
        if self.values.get(key).map(String::as_str) != value {
            j.push((key.to_owned(), value.map(str::to_owned)));
        }
    }

    /// Starts recording every change for a copy kept elsewhere ([`Prefs::take_changes`]).
    pub fn track_changes(&mut self) {
        if self.journal.is_none() {
            self.journal = Some(Vec::new());
        }
    }

    /// Stops recording (and drops what was recorded).
    pub fn stop_tracking(&mut self) {
        self.journal = None;
    }

    /// The changes since the last call, oldest first (empty unless [`Prefs::track_changes`]
    /// was called): the plain values, for the same process.
    pub fn take_changes(&mut self) -> Vec<Change> {
        self.journal.as_mut().map(std::mem::take).unwrap_or_default()
    }

    /// Takes another copy's changes without recording them (they came from there).
    pub fn apply_changes(&mut self, changes: &[Change]) {
        let journal = self.journal.take();
        for (k, v) in changes {
            match v {
                Some(v) => self.set(k, v),
                None => self.remove(k),
            }
        }
        self.journal = journal;
    }

    pub fn set_bool(&mut self, key: &str, value: bool) {
        self.set(key, if value { "1" } else { "0" });
    }

    /// The torrent list's columns: `order` lists every column in display order with its width
    /// (96-DPI pixels, negative = hidden).
    pub fn columns(&self) -> Vec<(Column, i32)> {
        let mut out: Vec<(Column, i32)> = Vec::new();
        if let Some(s) = self.get("list.columns") {
            for item in s.split(',') {
                let Some((key, w)) = item.split_once(':') else { continue };
                let (Some(c), Ok(w)) = (Column::from_key(key.trim()), w.trim().parse::<i32>()) else {
                    continue;
                };
                if !out.iter().any(|(d, _)| *d == c) && w != 0 {
                    out.push((c, w));
                }
            }
        }
        // Columns added since the file was written go at the end with their defaults.
        for c in Column::ALL {
            if !out.iter().any(|(d, _)| *d == c) {
                let w = c.default_width();
                out.push((c, if c.default_visible() { w } else { -w }));
            }
        }
        out
    }

    pub fn set_columns(&mut self, cols: &[(Column, i32)]) {
        let s: Vec<String> = cols.iter().map(|(c, w)| format!("{}:{w}", c.key())).collect();
        self.set("list.columns", s.join(","));
    }

    /// `(column, descending)`.
    pub fn sort(&self) -> Option<(Column, bool)> {
        let s = self.get("list.sort")?;
        let (key, dir) = s.split_once(':').unwrap_or((s, "asc"));
        Some((Column::from_key(key)?, dir == "desc"))
    }

    pub fn set_sort(&mut self, sort: Option<(Column, bool)>) {
        match sort {
            Some((c, desc)) => {
                self.set("list.sort", format!("{}:{}", c.key(), if desc { "desc" } else { "asc" }))
            }
            None => self.remove("list.sort"),
        }
    }
}

/// The file's text and what went wrong reading it: empty and no problem when there is no file.
/// A file another program holds for a moment (a virus scanner, a sync client) is tried again a
/// few times.
fn read(path: &Path) -> (String, Option<LoadProblem>) {
    let mut tries = 0;
    let bytes = loop {
        match std::fs::read(path) {
            Ok(b) => break b,
            // a link to a file that is gone is no missing file: the first save would replace it
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && std::fs::symlink_metadata(path).is_ok() => {
                return (String::new(), Some(LoadProblem::Unreadable(e.to_string())));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (String::new(), None),
            Err(e) => {
                tries += 1;
                if tries == 5 {
                    return (String::new(), Some(LoadProblem::Unreadable(e.to_string())));
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }
    };
    let text = match decode(&bytes) {
        // text with no setting in it (zeroes or another encoding after a crash) is damage too;
        // an empty file, or one of comments only, is not (a new portable folder's marker)
        Some(text) if !has_setting_or_nothing(&text) => text,
        Some(text) => return (text, None),
        None => match utf16_units(&bytes) {
            Some((units, _)) => String::from_utf16_lossy(&units),
            None => String::from_utf8_lossy(&bytes).into_owned(),
        },
    };
    (text, Some(LoadProblem::Damaged { copy: keep_damaged(path, &bytes) }))
}

/// Whether `text` has a `key=value` line, or nothing but blank and comment lines.
fn has_setting_or_nothing(text: &str) -> bool {
    let mut lines = text.lines().map(|l| l.trim_start_matches('\u{feff}').trim()).filter(|l| !l.is_empty());
    let mut any = false;
    for l in lines.by_ref() {
        if l.starts_with('#') {
            continue;
        }
        any = true;
        if l.contains('=') {
            return true;
        }
    }
    !any
}

/// A copy of the damaged file's `bytes` beside it, without its secrets' lines
/// ([`without_secret_lines`]): an earlier copy with the same bytes when there is one (a file
/// read again and again while it stays damaged makes one copy), else a new one.
fn keep_damaged(path: &Path, bytes: &[u8]) -> Option<PathBuf> {
    let bytes = without_secret_lines(bytes);
    if let Some(same) = damaged_copies(path).into_iter().find(|c| std::fs::read(c).is_ok_and(|b| b == bytes))
    {
        return Some(same);
    }
    let copy = damaged_copy(path);
    private_file::write(&copy, &bytes).is_ok().then_some(copy)
}

/// The `<name>.damaged-<unix seconds>` copies beside `path` ([`damaged_copy`]).
pub(crate) fn damaged_copies(path: &Path) -> Vec<PathBuf> {
    let (Some(name), Some(dir)) = (path.file_name(), path.parent()) else { return Vec::new() };
    let prefix = format!("{}.damaged-", name.to_string_lossy());
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    entries
        .filter_map(Result::ok)
        .filter(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            n.strip_prefix(&prefix).is_some_and(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()))
        })
        .map(|e| e.path())
        .collect()
}

/// `bytes` as text: UTF-8 (`parse` drops a byte order mark), or UTF-16 with its byte order
/// mark, as Windows Notepad's "Unicode" saves it; `None` when it is neither.
fn decode(bytes: &[u8]) -> Option<String> {
    match utf16_units(bytes) {
        Some((units, false)) => String::from_utf16(&units).ok(),
        Some((_, true)) => None,
        None => std::str::from_utf8(bytes).ok().map(str::to_owned),
    }
}

/// The UTF-16 units after a UTF-16 byte order mark, and whether a byte was left over; `None`
/// without the mark.
fn utf16_units(bytes: &[u8]) -> Option<(Vec<u16>, bool)> {
    let read: fn([u8; 2]) -> u16 = match bytes {
        [0xFF, 0xFE, ..] => u16::from_le_bytes,
        [0xFE, 0xFF, ..] => u16::from_be_bytes,
        _ => return None,
    };
    let rest = &bytes[2..];
    Some((rest.chunks_exact(2).map(|c| read([c[0], c[1]])).collect(), rest.len() % 2 != 0))
}

/// Where a damaged file's copy goes: `<name>.damaged-<unix seconds>` beside it.
fn damaged_copy(path: &Path) -> PathBuf {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(format!(".damaged-{secs}"));
    path.with_file_name(name)
}

fn parse(text: &str) -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim_start_matches('\u{feff}');
        if line.trim_start().starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            m.insert(k.trim().to_owned(), v.to_owned());
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let mut p = Prefs::default();
        p.set("save_path", r"C:\Users\x\Downloads");
        p.set("multi", "a\nb");
        p.set_bool("tray", true);
        p.set("w", 640);
        let q = Prefs::from_text(&p.to_text());
        assert_eq!(q.get("save_path"), Some(r"C:\Users\x\Downloads"));
        assert_eq!(q.get("multi"), Some("a b"));
        // Hand-written files use single backslashes, including before letters like `n`.
        let hand = parse(r"dir=\\server\new\x");
        assert_eq!(hand.get("dir").map(String::as_str), Some(r"\\server\new\x"));
        assert!(q.get_bool("tray", false));
        assert_eq!(q.get_i32("w"), Some(640));
    }

    /// A portable folder (D42): its paths are written relative to it and read back absolute;
    /// paths outside it and other keys stay as they are.
    #[test]
    fn paths_inside_a_portable_folder_are_written_relative() {
        let dir = std::env::temp_dir().join(format!("pa-prefs-{}", std::process::id()));
        let root = dir.join("Stick");
        let path = root.join("rookparcel.ini");
        let inside = |rest: &str| root.join(rest).to_string_lossy().into_owned();
        let outside = std::env::temp_dir().join("other").to_string_lossy().into_owned();
        let mut p = Prefs::load_in(&path, Some(&root));
        p.set("dir.download", inside("Downloads"));
        p.set("dir.completed", &outside);
        p.set("add.recent_dirs", format!("{}|{outside}", inside("TV")));
        p.set("torrent.abc.awaiting", inside("Movies"));
        p.set("list.sort", inside("not a path key"));
        p.save().unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("dir.download=./Downloads\n"), "{text}");
        assert!(text.contains(&format!("dir.completed={outside}\n")), "{text}");
        assert!(text.contains(&format!("add.recent_dirs=./TV|{outside}\n")), "{text}");
        assert!(text.contains("torrent.abc.awaiting=./Movies\n"), "{text}");
        assert!(text.contains(&format!("list.sort={}\n", inside("not a path key"))), "{text}");
        // the folder moved: the paths follow it
        let moved = dir.join("Moved");
        std::fs::create_dir_all(&moved).unwrap();
        std::fs::rename(&path, moved.join("rookparcel.ini")).unwrap();
        let q = Prefs::load_in(moved.join("rookparcel.ini"), Some(&moved));
        assert_eq!(q.get("dir.download"), Some(moved.join("Downloads").to_string_lossy().as_ref()));
        assert_eq!(q.get("dir.completed"), Some(outside.as_str()));
        assert_eq!(
            q.get("add.recent_dirs").unwrap(),
            format!("{}|{outside}", moved.join("TV").to_string_lossy())
        );
        // not portable: the relative text is kept as it is
        assert_eq!(
            Prefs::load_in(moved.join("rookparcel.ini"), None).get("dir.download"),
            Some("./Downloads")
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_proxy_password_is_sealed() {
        let mut p = Prefs::default();
        p.set("lt.proxy_password", "s3cret");
        p.set("lt.proxy_username", "me");
        assert_eq!(p.get("lt.proxy_password"), Some("s3cret"));
        let text = p.to_text();
        assert!(
            text.contains(
                "lt.proxy_username=me
"
            ),
            "{text}"
        );
        let stored = p.entries().find(|(k, _)| *k == "lt.proxy_password").unwrap().1.to_owned();
        if cfg!(windows) {
            assert!(stored.starts_with("dpapi:"), "{stored}");
            assert!(!text.contains("s3cret"), "{text}");
        } else {
            assert_eq!(stored, "s3cret");
        }
        // read back from the text, and from the entries (nox's webui.json)
        let q = Prefs::from_text(&text);
        assert_eq!(q.get("lt.proxy_password"), Some("s3cret"));
        let mut r = Prefs::default();
        for (k, v) in q.entries() {
            r.set(k, v);
        }
        assert_eq!(r.get("lt.proxy_password"), Some("s3cret"));
        // setting the same value again keeps the stored form
        r.set("lt.proxy_password", "s3cret");
        assert_eq!(r.entries().find(|(k, _)| *k == "lt.proxy_password").unwrap().1, stored);
        r.remove("lt.proxy_password");
        assert!(!r.to_text().contains("proxy_password"));
    }

    #[test]
    fn search_source_keys_are_sealed_too() {
        assert!(is_sealed_key("lt.proxy_password"));
        assert!(is_sealed_key("search.source.0.key") && is_sealed_key("search.source.17.key"));
        for k in ["search.source.0.url", "search.source..key", "search.source.x.key", "search.source.0.keys"]
        {
            assert!(!is_sealed_key(k), "{k}");
        }
        let mut p = Prefs::default();
        p.set("search.source.3.key", "0123abcd");
        p.set("search.source.3.url", "http://localhost:9696/1/api");
        assert_eq!(p.get("search.source.3.key"), Some("0123abcd"));
        let text = p.to_text();
        if cfg!(windows) {
            assert!(!text.contains("0123abcd"), "{text}");
        }
        assert_eq!(Prefs::from_text(&text).get("search.source.3.key"), Some("0123abcd"));
    }

    #[test]
    fn a_plain_legacy_password_is_read_and_a_bad_blob_is_empty() {
        let p = Prefs::from_text(
            "lt.proxy_password=old plain
",
        );
        assert_eq!(p.get("lt.proxy_password"), Some("old plain"));
        if cfg!(windows) {
            assert!(!p.to_text().contains("old plain"), "sealed at the next save");
        }
        // another account's blob, or a corrupt one: empty, no error
        let q = Prefs::from_text(
            "lt.proxy_password=dpapi:AQIDBAUGBwgJCgsMDQ4PEA==
x=1
",
        );
        assert_eq!(q.get("lt.proxy_password"), Some(""));
        assert_eq!(q.get("x"), Some("1"));
        let q = Prefs::from_text(
            "lt.proxy_password=dpapi:%%%
",
        );
        assert_eq!(q.get("lt.proxy_password"), Some(""));
    }

    #[test]
    fn columns_and_sort() {
        let mut p = Prefs::default();
        let cols = p.columns();
        assert_eq!(cols.len(), Column::ALL.len());
        assert!(cols.iter().any(|&(c, w)| c == Column::Wasted && w < 0));

        p.set("list.columns", "status:100,name:300,bogus:5,name:7");
        let cols = p.columns();
        assert_eq!(cols[0], (Column::Status, 100));
        assert_eq!(cols[1], (Column::Name, 300));
        assert_eq!(cols.len(), Column::ALL.len());
        p.set_columns(&cols);
        assert_eq!(p.columns(), cols);

        p.set_sort(Some((Column::DownSpeed, true)));
        assert_eq!(p.sort(), Some((Column::DownSpeed, true)));
        p.set_sort(None);
        assert_eq!(p.sort(), None);
    }

    /// A layout saved before newer columns existed (Tags, D76; Seeding Time, issue #20) keeps
    /// its order and widths; the missing ones are added at the end, hidden, in their order.
    #[test]
    fn a_layout_from_before_the_newer_columns() {
        for missing in [&[Column::Tags, Column::SeedingTime][..], &[Column::SeedingTime]] {
            let mut p = Prefs::default();
            let old: Vec<String> = Column::ALL
                .iter()
                .filter(|c| !missing.contains(c))
                .rev()
                .map(|c| format!("{}:77", c.key()))
                .collect();
            p.set("list.columns", old.join(","));
            let cols = p.columns();
            assert_eq!(cols.len(), Column::ALL.len());
            assert_eq!(cols[0].1, 77);
            let added: Vec<(Column, i32)> = missing.iter().map(|&c| (c, -c.default_width())).collect();
            assert_eq!(cols[cols.len() - missing.len()..], added[..]);
            assert!(cols[..cols.len() - missing.len()].iter().all(|&(_, w)| w == 77));
            p.set_columns(&cols);
            assert_eq!(p.columns(), cols);
            p.set_sort(Some((Column::SeedingTime, true)));
            assert_eq!(p.sort(), Some((Column::SeedingTime, true)));
        }
    }

    #[test]
    fn clearing_the_sort_is_journaled() {
        let mut p = Prefs::default();
        p.track_changes();
        p.set_sort(Some((Column::Name, false)));
        p.set_sort(None);
        let changes = p.take_changes();
        assert_eq!(changes.last(), Some(&("list.sort".to_owned(), None)));
        let mut mirror = Prefs::default();
        mirror.set_sort(Some((Column::Name, false)));
        mirror.apply_changes(&changes);
        assert_eq!(mirror.sort(), None);
    }

    #[test]
    fn the_journal_records_changes_for_a_mirror() {
        let mut p = Prefs::default();
        p.set("a", "1");
        assert!(p.take_changes().is_empty(), "nothing is recorded until asked");
        p.track_changes();
        p.set("a", "1");
        p.set("a", "2");
        p.set("b", "x");
        p.remove("b");
        p.remove("missing");
        let changes = p.take_changes();
        assert_eq!(
            changes,
            [
                ("a".to_owned(), Some("2".to_owned())),
                ("b".to_owned(), Some("x".to_owned())),
                ("b".to_owned(), None)
            ]
        );
        assert!(p.take_changes().is_empty());

        // the other side takes them without recording them again; a copy starts empty
        let mut mirror = Prefs::default();
        mirror.track_changes();
        mirror.set("c", "3");
        mirror.apply_changes(&changes);
        assert_eq!(mirror.get("a"), Some("2"));
        assert_eq!(mirror.get("b"), None);
        assert_eq!(mirror.take_changes(), [("c".to_owned(), Some("3".to_owned()))]);
        p.set("d", "4");
        let copy = p.clone();
        assert_eq!(copy.get("d"), Some("4"));
        let mut copy = copy;
        assert!(copy.take_changes().is_empty());
        copy.set("e", "5");
        assert_eq!(copy.take_changes().len(), 1);
        assert_eq!(p.take_changes().len(), 1);
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rp-prefs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// D70: a missing file is a first start; a file that is there is never read as empty
    /// without saying so.
    #[test]
    fn a_file_that_cannot_be_read_as_it_is_says_so() {
        let dir = temp("problems");
        let path = dir.join("rookparcel.ini");
        let missing = Prefs::load(&path);
        assert_eq!(missing.problem(), None);
        assert!(missing.may_save() && missing.entries().next().is_none());

        // Notepad's "Unicode": UTF-16 with its byte order mark reads as it is
        let mut utf16 = vec![0xFF, 0xFE];
        utf16.extend(
            "lt.proxy_type=2\r\nlt.proxy_hostname=h\u{e9}t\r\n".encode_utf16().flat_map(u16::to_le_bytes),
        );
        std::fs::write(&path, &utf16).unwrap();
        let p = Prefs::load(&path);
        assert_eq!(p.problem(), None);
        assert_eq!((p.get("lt.proxy_type"), p.get("lt.proxy_hostname")), (Some("2"), Some("h\u{e9}t")));

        // an ANSI byte: read with it replaced, the original kept beside it, saving allowed
        std::fs::write(&path, b"lt.proxy_type=2\ndir.download=C:\\T\xe9l\xe9chargements\n").unwrap();
        let p = Prefs::load(&path);
        let Some(LoadProblem::Damaged { copy: Some(copy) }) = p.problem() else {
            panic!("{:?}", p.problem())
        };
        assert_eq!(std::fs::read(copy).unwrap(), std::fs::read(&path).unwrap());
        assert!(copy.file_name().unwrap().to_string_lossy().starts_with("rookparcel.ini.damaged-"));
        assert_eq!(p.get("lt.proxy_type"), Some("2"));
        assert_eq!(p.get("dir.download"), Some("C:\\T\u{fffd}l\u{fffd}chargements"));
        assert!(p.may_save());

        // a file that cannot be opened (a folder in its place): empty, and never saved over
        let blocked = dir.join("blocked.ini");
        std::fs::create_dir_all(&blocked).unwrap();
        let mut p = Prefs::load(&blocked);
        assert!(matches!(p.problem(), Some(LoadProblem::Unreadable(_))), "{:?}", p.problem());
        assert!(!p.may_save());
        p.set("a", "1");
        assert!(p.save().is_err(), "the caller says the settings are not kept");
        assert!(blocked.is_dir());

        // zeroes after a crash: damaged, not a first start; comments only: a new portable marker
        let zeroes = dir.join("zeroes.ini");
        std::fs::write(&zeroes, [0u8; 64]).unwrap();
        let p = Prefs::load(&zeroes);
        assert!(matches!(p.problem(), Some(LoadProblem::Damaged { copy: Some(_) })), "{:?}", p.problem());
        // read again while it stays damaged: the same copy, not a second one
        let again = Prefs::load(&zeroes);
        assert_eq!(again.problem(), p.problem());
        let comments = dir.join("comments.ini");
        std::fs::write(&comments, "# Rookparcel preferences\n\n").unwrap();
        assert_eq!(Prefs::load(&comments).problem(), None);
        std::fs::write(&comments, "").unwrap();
        assert_eq!(Prefs::load(&comments).problem(), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The copy of a damaged file leaves the secrets' lines out, every other byte as it was (the
    /// damage too), in UTF-8 and UTF-16; the file itself is read with them, and reading it again
    /// finds the same copy.
    #[test]
    fn a_damaged_files_copy_keeps_no_secret() {
        let dir = std::env::temp_dir().join(format!("rp-prefs-damaged-secret-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("rookparcel.ini");
        let bytes =
            b"lt.proxy_type=5\r\nlt.proxy_password=s3cret\r\n ui.lock_pin = h\ndir.download=C:\\T\xe9l\n\
                      # lt.proxy_password=a comment\nsearch.source.2.key=k\nwebui.username=me";
        let kept: &[u8] =
            b"lt.proxy_type=5\r\ndir.download=C:\\T\xe9l\n# lt.proxy_password=a comment\nwebui.username=me";
        assert_eq!(without_secret_lines(bytes), kept);
        std::fs::write(&path, bytes).unwrap();
        let p = Prefs::load(&path);
        let Some(LoadProblem::Damaged { copy: Some(copy) }) = p.problem() else {
            panic!("{:?}", p.problem())
        };
        assert_eq!(std::fs::read(copy).unwrap(), kept);
        assert_eq!(p.get("lt.proxy_password"), Some("s3cret"), "the file is read with it");
        assert_eq!(Prefs::load(&path).problem(), p.problem(), "the same copy again");
        assert_eq!(damaged_copies(&path).len(), 1);

        // UTF-16 with a stray last byte: line by line too, the byte kept
        let text = "a=1\r\nwebui.password=hash\r\nb=2\r\n";
        for big in [false, true] {
            let units = |s: &str| -> Vec<u8> {
                s.encode_utf16().flat_map(|u| if big { u.to_be_bytes() } else { u.to_le_bytes() }).collect()
            };
            let bom: [u8; 2] = if big { [0xFE, 0xFF] } else { [0xFF, 0xFE] };
            let mut damaged = bom.to_vec();
            damaged.extend(units(text));
            damaged.push(0x41);
            let mut clean = bom.to_vec();
            clean.extend(units("a=1\r\nb=2\r\n"));
            clean.push(0x41);
            assert_eq!(without_secret_lines(&damaged), clean, "{big}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The lists' addresses ([`is_address_key`]) stay in the copies without their user name,
    /// password, query and fragment, every other byte of the line kept; a clean one is not
    /// touched, and a copy cleaned again stays as it is. One that does not read as text goes.
    #[test]
    fn list_addresses_keep_no_credentials_in_the_copies() {
        let bytes: &[u8] = b"a=1\r\ntrackers.url = https://u:p%40ss@lists.example/t.txt?pin=9#x \r\n\
                             ipfilter.url=https://user:pa?ss@lists.example/l.gz\n\
                             other.url=https://u:p@x.example/\nipfilter.url=https://lists.example/c.gz\n\
                             trackers.url=https://lists.example/t\xe9.txt?k=1\nb=\xe92";
        let kept: &[u8] = b"a=1\r\ntrackers.url = https://lists.example/t.txt \r\n\
                            ipfilter.url=https://lists.example/l.gz\n\
                            other.url=https://u:p@x.example/\nipfilter.url=https://lists.example/c.gz\n\
                            b=\xe92";
        assert_eq!(without_secret_lines(bytes), kept);
        assert_eq!(without_secret_lines(kept), kept, "cleaned once");
        let clean: &[u8] = b"trackers.url=https://lists.example/t.txt\r\nipfilter.url= \r\n";
        assert_eq!(without_secret_lines(clean), clean, "nothing to take out");
        assert_eq!(address_without_secrets(" https://lists.example/t.txt "), None);
        assert_eq!(
            address_without_secrets("https://a:b@h.example/l?c").as_deref(),
            Some("https://h.example/l")
        );

        // UTF-16, a stray last byte kept
        let text = "a=1\r\nipfilter.url=https://u:p@lists.example/l.gz?k=1\r\nb=2\r\n";
        for big in [false, true] {
            let units = |s: &str| -> Vec<u8> {
                s.encode_utf16().flat_map(|u| if big { u.to_be_bytes() } else { u.to_le_bytes() }).collect()
            };
            let bom: [u8; 2] = if big { [0xFE, 0xFF] } else { [0xFF, 0xFE] };
            let mut copied = bom.to_vec();
            copied.extend(units(text));
            copied.push(0x41);
            let mut clean = bom.to_vec();
            clean.extend(units("a=1\r\nipfilter.url=https://lists.example/l.gz\r\nb=2\r\n"));
            clean.push(0x41);
            assert_eq!(without_secret_lines(&copied), clean, "{big}");
            assert_eq!(without_secret_lines(&clean), clean, "{big}: cleaned once");
        }
    }
}
