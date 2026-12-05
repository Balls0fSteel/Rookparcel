//! Holding torrents that look fake (D93): where [`crate::fake_check`] runs and what follows.
//!
//! A GUI owns one [`Checks`], calls [`Checks::on_add`] for each torrent added without the Add
//! New Torrent window (after [`crate::exclude::Pending::add`], so the files it leaves out do not
//! count), [`Checks::record`] for one added through the window, and hands it every alert
//! ([`Checks::on_alert`]):
//!
//! - a `.torrent` is checked at once: a [`Level::Hold`] verdict adds it stopped, outside the
//!   queue and in upload mode, so nothing is downloaded or reserved on disk;
//! - a magnet is added in upload mode (its other flags as they were, so the queue still
//!   decides when it runs) and checked when its file list arrives: held (stopped, upload mode
//!   kept) or let go (upload mode off, unless the scheduler's Seeding only hours want it on);
//! - a torrent from the Add New Torrent window is never held: the window showed the reasons and
//!   the user chose. Its findings only mark it.
//!
//! The marks are kept over a restart: `torrent.<info-hash>.fake = hold:1,3`, `warn:4` or `wait`
//! (a magnet whose file list has not come) in the preferences, as the label and pause marks
//! are. Restored torrents are never checked anew: only the marks of torrents added since the
//! check was on come back.
//!
//! The marks show in every interface through [`crate::model::TorrentList::set_fake_mark`]: the
//! Status column ("Held: suspicious", "Downloading · Suspicious"), the Suspicious category and
//! the General tab.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use rookparcel_core::metainfo::{TorrentInfo, parse_magnet_uri};
use rookparcel_core::{
    AddTorrentParams, Alert, DownloadPriority, FileEntry, InfoHashes, SessionHandle, TorrentFlags, TorrentId,
    TorrentSource,
};

use crate::fake_check::{self, Level, Verdict};
use crate::options::GuiOptions;
use crate::prefs::Prefs;
use crate::tr;

const SUFFIX: &str = ".fake";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    /// A magnet in upload mode until its file list comes ([`Checks::on_alert`]).
    Waiting {
        arrived: bool,
    },
    Held,
    Warned,
}

#[derive(Clone, Debug)]
struct Entry {
    key: String,
    state: State,
    /// Empty when read back from the preferences: [`Checks::on_alert`] asks for the file list
    /// and fills it in (the rules found then, for the reasons; the mark stays as it was).
    verdict: Verdict,
    /// The rules as kept: `1,3`.
    codes: String,
    /// The torrent's file priorities when it was checked.
    priorities: Vec<DownloadPriority>,
    /// A held torrent's priorities for Skip Flagged Files, when skipping helps
    /// ([`skip_priorities`]).
    skip: Option<Vec<DownloadPriority>>,
    /// Read back after a restart (or taken over from a hosted Web UI's add): found at its
    /// first status.
    loaded: bool,
    /// Its flags were checked against its state at its first status in `ids` ([`enforce`]).
    seen: bool,
    /// The file list was asked for to fill in `verdict`.
    asked: bool,
    /// A magnet's file list came before its status said whether it is private: the status was
    /// asked for, and the file list is asked for again when it comes.
    retried: bool,
    /// The file list was asked for again once that status came.
    reasked: bool,
    /// The torrent's files as the engine last listed them: Why Suspicious?'s file list
    /// ([`Review::files`]). Asked for once a held or marked torrent is in the session.
    files: Option<Arc<[FileEntry]>>,
    /// The file list was asked for, for `files`.
    listed: bool,
}

impl Entry {
    fn new(key: &str, state: State, verdict: Verdict, priorities: Vec<DownloadPriority>) -> Entry {
        Entry {
            key: key.to_owned(),
            state,
            codes: verdict.codes(),
            verdict,
            priorities,
            skip: None,
            loaded: false,
            seen: false,
            asked: false,
            retried: false,
            reasked: false,
            files: None,
            listed: false,
        }
    }

    /// A mark as the preferences keep it (`hold:1,3`, `warn:4`, `wait`), without its reasons.
    fn parse(key: &str, value: &str) -> Option<Entry> {
        let (state, codes) = match value.split_once(':') {
            Some(("hold", codes)) => (State::Held, codes),
            Some(("warn", codes)) => (State::Warned, codes),
            _ if value == "wait" => (State::Waiting { arrived: false }, ""),
            _ => return None,
        };
        let mut e = Entry::new(key, state, Verdict::default(), Vec::new());
        e.codes = codes.to_owned();
        e.loaded = true;
        Some(e)
    }

    fn stored(&self) -> String {
        match self.state {
            State::Waiting { .. } => "wait".to_owned(),
            State::Held => format!("hold:{}", self.codes),
            State::Warned => format!("warn:{}", self.codes),
        }
    }

    fn level(&self) -> Option<Level> {
        match self.state {
            State::Waiting { .. } => None,
            State::Held => Some(Level::Hold),
            State::Warned => Some(Level::Warn),
        }
    }
}

/// What [`Checks::on_alert`] decided about a torrent, for the owner to show: the marks changed
/// (update the list, write the Logger line).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Held(TorrentId, Verdict),
    Warned(TorrentId, Verdict),
    /// Checked and found clean (the magnet left upload mode).
    Clean(TorrentId),
    /// The reasons of a mark read back after a restart came in.
    Reasons(TorrentId),
}

/// The fake download check's torrents: magnets waiting for their file list, and the held and
/// marked ones. See the module's notes.
#[derive(Debug, Default)]
pub struct Checks {
    /// By info-hash (`InfoHashes::key_hex`), until the engine reports the torrent added (or
    /// shows it, restored).
    keys: HashMap<String, Entry>,
    ids: HashMap<TorrentId, Entry>,
    /// The keys last written to the preferences.
    saved: HashSet<String>,
    dirty: bool,
    /// The private flag of the torrents in `ids`, from their status.
    private: HashMap<TorrentId, bool>,
}

/// The torrents of a `.torrent` add's hashes, or a magnet's.
fn hashes_of(p: &AddTorrentParams) -> Option<InfoHashes> {
    match &p.source {
        TorrentSource::Magnet(uri) => parse_magnet_uri(uri).ok().map(|m| m.info_hashes),
        TorrentSource::InfoHash(h) => Some(*h),
        TorrentSource::TorrentFile(bytes) => TorrentInfo::from_bytes(bytes).ok().map(|ti| ti.info_hashes()),
        _ => None,
    }
}

/// The verdict on a `.torrent` with these priorities.
pub fn verdict_of(ti: &TorrentInfo, priorities: &[DownloadPriority]) -> Verdict {
    let paths = fake_check::paths_of(ti);
    let files = fake_check::files_with_paths(ti, &paths, priorities);
    fake_check::check(ti.name(), &files, ti.is_private(), fake_check::this_year())
}

/// The verdict on a torrent in the session from its file list, with Skip Flagged Files'
/// priorities from `base` ([`skip_priorities`]): `exclude` the files D74's list is about to
/// leave out (they do not count).
fn verdict_of_entries(
    name: &str,
    files: &[FileEntry],
    private: bool,
    exclude: &[bool],
    base: &[DownloadPriority],
) -> (Verdict, Option<Vec<DownloadPriority>>) {
    let mut v = fake_check::files_of_entries(files);
    for (f, out) in v.iter_mut().zip(exclude) {
        f.wanted &= !out;
    }
    let verdict = fake_check::check(name, &v, private, fake_check::this_year());
    let skip = skip_priorities(name, &v, base, &verdict, private);
    (verdict, skip)
}

/// The priorities that leave `files` out of `base` (all Normal when `base` is empty).
pub fn without(base: &[DownloadPriority], num_files: usize, files: &[usize]) -> Vec<DownloadPriority> {
    let mut v: Vec<DownloadPriority> =
        if base.len() == num_files { base.to_vec() } else { vec![DownloadPriority::NORMAL; num_files] };
    for &i in files {
        if let Some(p) = v.get_mut(i) {
            *p = DownloadPriority::DONT_DOWNLOAD;
        }
    }
    v
}

/// The priorities Skip Flagged Files sets (`base` with the files a held verdict names left
/// out), when what is left is most of the torrent (by size) and the check does not hold it: the
/// button is offered then. `None` when it would leave little or nothing, or the rest would be
/// held too.
pub fn skip_priorities(
    name: &str,
    files: &[fake_check::File<'_>],
    base: &[DownloadPriority],
    verdict: &Verdict,
    private: bool,
) -> Option<Vec<DownloadPriority>> {
    let flagged = verdict.files_at(Level::Hold);
    let mut rest = files.to_vec();
    for &i in &flagged {
        if let Some(f) = rest.get_mut(i) {
            f.wanted = false;
        }
    }
    // what is left must be most of the torrent: a readme beside a disguised program is not worth
    // downloading on its own
    let size =
        |fs: &[fake_check::File<'_>]| fs.iter().filter(|f| f.wanted && !f.pad).map(|f| f.size).sum::<u64>();
    let left = size(&rest);
    let left = left > 0 && left > size(files) - left;
    let passes =
        || fake_check::check(name, &rest, private, fake_check::this_year()).level() != Some(Level::Hold);
    (!flagged.is_empty() && left && passes()).then(|| without(base, files.len(), &flagged))
}

/// What the Add New Torrent window shows of the check (D93): it only informs, and its choices
/// only mark the torrent ([`Checks::record`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddWarning {
    pub verdict: Verdict,
    /// The files that start unchecked: those a hold names, when leaving them out leaves files
    /// the check passes ([`skip_priorities`]); none otherwise.
    pub unchecked: Vec<usize>,
    /// The files a hold names.
    pub held: Vec<usize>,
}

impl AddWarning {
    /// The line above the reasons.
    pub fn intro(&self) -> &'static str {
        if self.unchecked.is_empty() { tr!(AddSuspiciousAll) } else { tr!(AddSuspicious) }
    }

    /// Whether OK downloads a file a hold names, with `priorities` (the window's choices): OK
    /// says "Download anyway" then.
    pub fn downloads_flagged(&self, priorities: &[DownloadPriority]) -> bool {
        self.held.iter().any(|&i| priorities.get(i).is_some_and(|p| *p != DownloadPriority::DONT_DOWNLOAD))
    }
}

/// The check on a `.torrent` the Add New Torrent window shows, with the files D74's `exclude`
/// list (as [`crate::add::Setup::exclude`]) leaves out not counted; `None` when it is clean.
pub fn add_warning(ti: &TorrentInfo, exclude: &str) -> Option<AddWarning> {
    let patterns = crate::patterns::SkipPatterns::parse(exclude);
    let out = if patterns.is_empty() { Vec::new() } else { crate::exclude::excluded_by(ti, &patterns) };
    let n = ti.files().num_files();
    let base: Vec<DownloadPriority> = (0..n)
        .map(|i| {
            if out.get(i) == Some(&true) { DownloadPriority::DONT_DOWNLOAD } else { DownloadPriority::NORMAL }
        })
        .collect();
    let paths = fake_check::paths_of(ti);
    let files = fake_check::files_with_paths(ti, &paths, &base);
    let verdict = fake_check::check(ti.name(), &files, ti.is_private(), fake_check::this_year());
    if verdict.is_clean() {
        return None;
    }
    let held = verdict.files_at(Level::Hold);
    let skip = skip_priorities(ti.name(), &files, &base, &verdict, ti.is_private());
    let unchecked = if skip.is_some() { held.clone() } else { Vec::new() };
    Some(AddWarning { verdict, unchecked, held })
}

/// An entry at its torrent's first status in the tracker; false when it is to go.
///
/// - A mark read back after a restart, or a hosted Web UI's: the engine keeps no upload mode
///   over a restart, and the page's add may come with the flags or not, so a held torrent or a
///   magnet still waiting for its check gets upload mode (and a held one is stopped, outside
///   the queue) if it lacks them.
/// - An add of this run whose torrent lacks the flags the add set (or a waiting magnet that has
///   its metadata already, with no `MetadataReceived`): the engine named a torrent in the
///   session instead (an add of a torrent restored but not shown yet), which the add did not
///   change. The entry goes; the torrent is left as it was.
fn enforce(e: &mut Entry, st: &rookparcel_core::TorrentStatus, handle: &SessionHandle) -> bool {
    if e.seen {
        return true;
    }
    e.seen = true;
    let upload_mode = st.flags.contains(TorrentFlags::UPLOAD_MODE);
    if !e.loaded {
        return match e.state {
            State::Held => upload_mode,
            State::Waiting { .. } => upload_mode && (e.asked || !st.has_metadata),
            State::Warned => true,
        };
    }
    if matches!(e.state, State::Held | State::Waiting { .. }) && !upload_mode {
        handle.torrent(st.id).set_flags(TorrentFlags::UPLOAD_MODE);
    }
    if e.state == State::Held
        && (st.flags.contains(TorrentFlags::AUTO_MANAGED) || !st.flags.contains(TorrentFlags::PAUSED))
    {
        let t = handle.torrent(st.id);
        t.unset_flags(TorrentFlags::AUTO_MANAGED);
        t.pause();
    }
    true
}

/// A torrent's name from its file list: the folder every path starts with, or the one file's
/// name.
fn name_of(files: &[FileEntry]) -> &str {
    let seps = ['/', '\\'];
    match files {
        [] => "",
        [only] if !only.path.contains(seps) => &only.path,
        [f, ..] => f.path.split(seps).next().unwrap_or(""),
    }
}

impl Checks {
    pub fn new() -> Checks {
        Checks::default()
    }

    /// The marks kept at the last [`Checks::save`] before a restart.
    pub fn load(prefs: &Prefs) -> Checks {
        let mut c = Checks::new();
        for (k, v) in prefs.entries() {
            let Some(key) = k.strip_prefix("torrent.").and_then(|k| k.strip_suffix(SUFFIX)) else { continue };
            c.saved.insert(key.to_owned());
            match Entry::parse(key, v) {
                Some(e) => {
                    c.keys.insert(key.to_owned(), e);
                }
                None => c.dirty = true,
            }
        }
        c
    }

    /// The mark a torrent added since (by its info-hash, `InfoHashes::key_hex`) is to keep, as
    /// the preferences keep it: what a hosted Web UI writes for its host ([`Checks::adopt`]).
    pub fn stored(&self, key: &str) -> Option<String> {
        self.keys.get(key).map(Entry::stored)
    }

    /// A hosted Web UI's add, checked there ([`Checks::on_add`]: held or waiting in upload mode)
    /// and its mark written into the host's preferences (`value`, as [`Checks::stored`] gives
    /// it): the host follows it from now on as its own. `id`: the torrent, when the host has
    /// seen it already (else it is found by its key, whichever of the add and the mark comes
    /// first). False when the key is known already or `value` is no mark.
    pub fn adopt(&mut self, key: &str, value: &str, id: Option<TorrentId>) -> bool {
        if self.knows(key) {
            return false;
        }
        let Some(e) = Entry::parse(key, value) else { return false };
        self.saved.insert(key.to_owned());
        self.dirty = true;
        match id {
            Some(id) => {
                self.ids.insert(id, e);
            }
            None => {
                self.keys.insert(key.to_owned(), e);
            }
        }
        true
    }

    /// Whether a torrent with this key has a mark already: one read back (its torrent may be
    /// in the session before its first status says so) or one in the session.
    fn knows(&self, key: &str) -> bool {
        self.keys.get(key).is_some_and(|e| e.loaded) || self.ids.values().any(|e| e.key == key)
    }

    /// The next [`Checks::save`] writes every mark again: something else (a hosted Web UI) may
    /// have changed a `torrent.<key>.fake` value in the preferences.
    pub fn rewrite(&mut self) {
        self.dirty = true;
    }

    /// Writes the marks to `prefs` when they changed; true when it did, and the preferences
    /// want saving.
    pub fn save(&mut self, prefs: &mut Prefs) -> bool {
        if !self.dirty {
            return false;
        }
        self.dirty = false;
        let mut now = HashSet::new();
        for e in self.keys.values().chain(self.ids.values()) {
            prefs.set(&format!("torrent.{}{SUFFIX}", e.key), e.stored());
            now.insert(e.key.clone());
        }
        for gone in self.saved.difference(&now) {
            prefs.remove(&format!("torrent.{gone}{SUFFIX}"));
        }
        self.saved = now;
        true
    }

    /// A torrent added without the Add New Torrent window, before it goes to the engine (after
    /// D74's `exclude::Pending::add`): a `.torrent` is checked now and, held, added stopped in
    /// upload mode; a magnet is added in upload mode to be checked when its file list comes.
    /// Nothing while the check is off, or for a torrent already in the session
    /// (`in_session`): the engine leaves that one as it is. Returns the verdict on a `.torrent`.
    pub fn on_add(
        &mut self,
        p: &mut AddTorrentParams,
        o: &GuiOptions,
        in_session: impl FnOnce(&InfoHashes) -> bool,
    ) -> Option<Verdict> {
        if !o.fake_check {
            return None;
        }
        let h = hashes_of(p).filter(|h| !in_session(h))?;
        let key = h.key_hex();
        if self.knows(&key) {
            // in the session already: the engine keeps it as it is, and its mark
            return None;
        }
        match &p.source {
            TorrentSource::TorrentFile(bytes) => {
                let ti = TorrentInfo::from_bytes(bytes).ok()?;
                let paths = fake_check::paths_of(&ti);
                let files = fake_check::files_with_paths(&ti, &paths, &p.file_priorities);
                let v = fake_check::check(ti.name(), &files, ti.is_private(), fake_check::this_year());
                match v.level()? {
                    Level::Hold => {
                        p.flags = (p.flags | TorrentFlags::PAUSED | TorrentFlags::UPLOAD_MODE)
                            & !TorrentFlags::AUTO_MANAGED;
                        let mut e = Entry::new(&key, State::Held, v.clone(), p.file_priorities.clone());
                        e.skip = skip_priorities(ti.name(), &files, &p.file_priorities, &v, ti.is_private());
                        self.keys.insert(key.clone(), e);
                    }
                    Level::Warn => {
                        self.keys.insert(
                            key.clone(),
                            Entry::new(&key, State::Warned, v.clone(), p.file_priorities.clone()),
                        );
                    }
                }
                self.dirty = true;
                Some(v)
            }
            TorrentSource::Magnet(_) | TorrentSource::InfoHash(_) => {
                p.flags |= TorrentFlags::UPLOAD_MODE;
                self.keys.insert(
                    key.clone(),
                    Entry::new(&key, State::Waiting { arrived: false }, Verdict::default(), Vec::new()),
                );
                self.dirty = true;
                None
            }
            _ => None,
        }
    }

    /// A torrent added through the Add New Torrent window, with the files the user chose: its
    /// findings only mark it (the window showed them). `key` is its info-hash
    /// (`InfoHashes::key_hex`); `id` its torrent when the engine has it already (a magnet that
    /// waited for the window).
    pub fn record(
        &mut self,
        key: &str,
        id: Option<TorrentId>,
        verdict: Verdict,
        priorities: Vec<DownloadPriority>,
    ) {
        let e = Entry::new(key, State::Warned, verdict, priorities);
        if e.verdict.is_clean() || (id.is_none() && self.knows(key)) {
            return;
        }
        self.dirty = true;
        match id {
            Some(id) => {
                self.ids.insert(id, e);
            }
            None => {
                self.keys.insert(key.to_owned(), e);
            }
        }
    }

    fn found(&mut self, key: &str, id: TorrentId) -> bool {
        match self.keys.remove(key) {
            Some(e) => {
                self.ids.insert(id, e);
                true
            }
            None => false,
        }
    }

    /// Follows the engine; returns what changed. `options` gives the preferences in force: with
    /// the check turned off since, a magnet's file list lets it go unchecked; D74's patterns
    /// leave files out (they do not count). `keep_upload_mode` is true during the scheduler's
    /// Seeding only hours (a magnet found clean stays in upload mode then, as every torrent does).
    pub fn on_alert(
        &mut self,
        alert: &Alert,
        handle: &SessionHandle,
        options: impl FnOnce() -> GuiOptions,
        keep_upload_mode: bool,
    ) -> Vec<Outcome> {
        let mut out = Vec::new();
        if self.keys.is_empty() && self.ids.is_empty() {
            return out;
        }
        match alert {
            Alert::TorrentAdded { id, info_hashes, .. } => {
                let key = info_hashes.key_hex();
                // a duplicate add names the torrent in the session: its own mark stands
                if self.ids.contains_key(id) {
                    if self.keys.remove(&key).is_some() {
                        self.dirty = true;
                    }
                } else if self.found(&key, *id) {
                    if let Some(e) = self.ids.get(id) {
                        match e.state {
                            State::Held => out.push(Outcome::Held(*id, e.verdict.clone())),
                            State::Warned => out.push(Outcome::Warned(*id, e.verdict.clone())),
                            State::Waiting { .. } => {}
                        }
                    }
                }
            }
            Alert::StateUpdate(v) => {
                // a mark read back not yet found: only then is a status's key worked out (at
                // 100,000 torrents, a string each, every second)
                let unmatched = self.keys.values().any(|e| e.loaded);
                for st in v.iter() {
                    if let Some(e) = self.ids.get_mut(&st.id) {
                        if let Some(p) = st.private {
                            self.private.insert(st.id, p);
                        }
                        if !enforce(e, st, handle) {
                            let level = e.level();
                            self.ids.remove(&st.id);
                            self.private.remove(&st.id);
                            self.dirty = true;
                            if level.is_some() {
                                // the mark shown at its add goes
                                out.push(Outcome::Clean(st.id));
                            }
                            continue;
                        }
                        if !st.has_metadata {
                            continue;
                        }
                        let mut posted = true;
                        if e.loaded && !e.asked {
                            // the metadata came while the program was closed (no `MetadataReceived`)
                            e.asked = true;
                            if let State::Waiting { arrived } = &mut e.state {
                                *arrived = true;
                            }
                            handle.torrent(st.id).post_file_list();
                        } else if e.retried && !e.reasked && e.state == (State::Waiting { arrived: true }) {
                            // the status a magnet's check waited for, to know whether it is private
                            e.reasked = true;
                            handle.torrent(st.id).post_file_list();
                        } else {
                            posted = false;
                        }
                        if e.files.is_none() && !e.listed && e.level().is_some() {
                            // Why Suspicious?'s file list, asked for once
                            e.listed = true;
                            if !posted {
                                handle.torrent(st.id).post_file_list();
                            }
                        }
                        continue;
                    }
                    if !unmatched {
                        continue;
                    }
                    let key = st.info_hashes.key_hex();
                    if !self.keys.get(&key).is_some_and(|e| e.loaded) {
                        // a v2 magnet's mark is kept under its v2 hash, and its metadata may have
                        // brought a v1 hash, which names the torrent now: kept under that from now
                        let Some(v2) = st.info_hashes.v1.and(st.info_hashes.v2).map(|h| h.to_hex()) else {
                            continue;
                        };
                        let Some(mut e) = self.keys.remove(&v2) else { continue };
                        e.key = key.clone();
                        self.keys.insert(key.clone(), e);
                        self.dirty = true;
                    }
                    if let Some(p) = st.private {
                        self.private.insert(st.id, p);
                    }
                    self.found(&key, st.id);
                    let Some(e) = self.ids.get_mut(&st.id) else { continue };
                    enforce(e, st, handle); // a mark read back: never dropped
                    match e.state {
                        State::Held => out.push(Outcome::Held(st.id, e.verdict.clone())),
                        State::Warned => out.push(Outcome::Warned(st.id, e.verdict.clone())),
                        State::Waiting { .. } => {}
                    }
                    if st.has_metadata {
                        e.asked = true;
                        if let State::Waiting { arrived } = &mut e.state {
                            *arrived = true;
                        }
                        handle.torrent(st.id).post_file_list();
                    }
                }
            }
            Alert::AddTorrentFailed { info_hashes: Some(h), .. } => {
                // a duplicate's hashes name a torrent in the session: leave its entry
                let key = h.key_hex();
                if self.keys.get(&key).is_some_and(|e| !e.loaded) {
                    self.keys.remove(&key);
                    self.dirty = true;
                }
            }
            Alert::MetadataReceived { id } => {
                if let Some(e) = self.ids.get_mut(id) {
                    if let State::Waiting { arrived } = &mut e.state {
                        *arrived = true;
                        e.asked = true;
                        handle.torrent(*id).post_file_list();
                    }
                }
            }
            Alert::FileList { id, files } if !files.is_empty() => {
                let Some(e) = self.ids.get_mut(id) else { return out };
                // kept for Why Suspicious? (the engine's list, shared: no copy)
                e.files = Some(files.clone());
                let known = self.private.get(id).copied();
                let (name, private) = (name_of(files), known.unwrap_or(false));
                match e.state {
                    State::Waiting { arrived: true } if known.is_none() && !e.retried => {
                        // a magnet's metadata says whether it is private, but its status has not
                        // said so yet: the check waits for it (a private torrent's rules differ)
                        e.retried = true;
                        handle.post_torrent_updates();
                    }
                    State::Waiting { arrived: true } => {
                        e.retried = true;
                        let o = options();
                        let t = handle.torrent(*id);
                        if !o.fake_check {
                            // the check was turned off while it waited: let go unchecked
                            if !keep_upload_mode {
                                t.unset_flags(TorrentFlags::UPLOAD_MODE);
                            }
                            self.ids.remove(id);
                            self.private.remove(id);
                            self.dirty = true;
                            out.push(Outcome::Clean(*id));
                            return out;
                        }
                        let exclude = crate::exclude::patterns(&o).map_or_else(Vec::new, |p| {
                            crate::exclude::mask(files.iter().map(|f| (f.path.as_str(), f.pad_file)), &p)
                        });
                        e.priorities = files
                            .iter()
                            .zip(exclude.iter().chain(std::iter::repeat(&false)))
                            .map(|(f, out)| if *out { DownloadPriority::DONT_DOWNLOAD } else { f.priority })
                            .collect();
                        let (v, skip) = verdict_of_entries(name, files, private, &exclude, &e.priorities);
                        e.skip = skip;
                        e.codes = v.codes();
                        e.verdict = v.clone();
                        self.dirty = true;
                        match v.level() {
                            Some(Level::Hold) => {
                                e.state = State::Held;
                                t.unset_flags(TorrentFlags::AUTO_MANAGED);
                                t.pause();
                                out.push(Outcome::Held(*id, v));
                            }
                            level => {
                                if !keep_upload_mode {
                                    t.unset_flags(TorrentFlags::UPLOAD_MODE);
                                }
                                if level == Some(Level::Warn) {
                                    e.state = State::Warned;
                                    out.push(Outcome::Warned(*id, v));
                                } else {
                                    self.ids.remove(id);
                                    self.private.remove(id);
                                    out.push(Outcome::Clean(*id));
                                }
                            }
                        }
                    }
                    State::Held | State::Warned if e.verdict.is_clean() && e.asked => {
                        // a mark read back: its reasons, from the files as they are now
                        e.priorities = files.iter().map(|f| f.priority).collect();
                        let (v, skip) = verdict_of_entries(name, files, private, &[], &e.priorities);
                        (e.verdict, e.skip) = (v, skip);
                        out.push(Outcome::Reasons(*id));
                    }
                    _ => {}
                }
            }
            Alert::TorrentRemoved { id, .. } => {
                self.private.remove(id);
                self.dirty |= self.ids.remove(id).is_some();
            }
            // a held torrent started past its owner's review (a Web UI's or the qBittorrent
            // API's Start, a remote window's): stopped again, only the review lets it go
            Alert::TorrentResumed { id } if self.is_held(*id) => {
                let t = handle.torrent(*id);
                t.unset_flags(TorrentFlags::AUTO_MANAGED);
                t.pause();
            }
            _ => {}
        }
        out
    }

    /// A held or marked torrent's mark.
    pub fn level(&self, id: TorrentId) -> Option<Level> {
        self.ids.get(&id).and_then(Entry::level)
    }

    /// Whether `id` is held.
    pub fn is_held(&self, id: TorrentId) -> bool {
        self.level(id) == Some(Level::Hold)
    }

    /// Whether `id` must stay in upload mode (waiting for its file list, or held): the
    /// scheduler leaves its upload mode alone when the Seeding only hours end.
    pub fn keeps_upload_mode(&self, id: TorrentId) -> bool {
        self.ids.get(&id).is_some_and(|e| matches!(e.state, State::Waiting { .. } | State::Held))
    }

    /// The reasons of a held or marked torrent (empty until a restored mark's file list came).
    pub fn verdict(&self, id: TorrentId) -> Option<&Verdict> {
        self.ids.get(&id).filter(|e| e.level().is_some()).map(|e| &e.verdict)
    }

    /// The file priorities `id` had when it was checked.
    pub fn priorities(&self, id: TorrentId) -> Option<&[DownloadPriority]> {
        self.ids.get(&id).map(|e| e.priorities.as_slice())
    }

    /// A held torrent's priorities for Skip Flagged Files, when the button is offered
    /// ([`skip_priorities`]).
    pub fn skip(&self, id: TorrentId) -> Option<&[DownloadPriority]> {
        self.ids.get(&id).filter(|e| e.state == State::Held).and_then(|e| e.skip.as_deref())
    }

    /// Download Anyway: a held torrent leaves upload mode (unless `keep_upload_mode`) and joins
    /// the queue; its mark becomes a warning. Skip Flagged Files is the same after setting
    /// `skip` (the files to leave out) to Don't Download. True when `id` was held.
    pub fn allow(
        &mut self,
        id: TorrentId,
        handle: &SessionHandle,
        keep_upload_mode: bool,
        skip: Option<Vec<DownloadPriority>>,
    ) -> bool {
        let Some(e) = self.ids.get_mut(&id).filter(|e| e.state == State::Held) else { return false };
        let t = handle.torrent(id);
        let skipped = skip.is_some();
        if let Some(p) = skip {
            // only the files it leaves out: a priority changed on the Files tab while the
            // torrent was held stands
            for (i, prio) in p.iter().enumerate() {
                if *prio == DownloadPriority::DONT_DOWNLOAD
                    && e.priorities.get(i).is_none_or(|q| *q != DownloadPriority::DONT_DOWNLOAD)
                {
                    t.set_file_priority(i as u32, DownloadPriority::DONT_DOWNLOAD);
                }
            }
            e.priorities = p;
        }
        if !keep_upload_mode {
            t.unset_flags(TorrentFlags::UPLOAD_MODE);
        }
        t.set_flags(TorrentFlags::AUTO_MANAGED);
        t.resume();
        if skipped {
            // what made it suspicious is not downloaded: no mark left
            self.ids.remove(&id);
            self.private.remove(&id);
        } else {
            e.state = State::Warned;
        }
        self.dirty = true;
        true
    }

    /// Takes the mark off a torrent (a warning the user dismissed).
    pub fn dismiss(&mut self, id: TorrentId) -> bool {
        let gone = self.ids.get(&id).is_some_and(|e| e.state == State::Warned);
        if gone {
            self.ids.remove(&id);
            self.private.remove(&id);
            self.dirty = true;
        }
        gone
    }

    /// Nothing waits or is marked.
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty() && self.ids.is_empty()
    }

    /// The held and marked torrents, with their marks (the Web UI's list).
    pub fn marks(&self) -> impl Iterator<Item = (TorrentId, Level)> + '_ {
        self.ids.iter().filter_map(|(id, e)| e.level().map(|l| (*id, l)))
    }

    /// Why Suspicious? for `id` (`name`: the torrent's name as the list shows it), or `None`
    /// when it is neither held nor marked.
    pub fn review(&self, id: TorrentId, name: &str) -> Option<Review> {
        let level = self.level(id)?;
        let empty = Verdict::default();
        let files = self.ids.get(&id).and_then(|e| e.files.as_deref());
        Some(review_of(level, name, self.verdict(id).unwrap_or(&empty), self.skip(id).is_some(), files))
    }

    /// The Files tab's mark of a held or marked torrent's file ([`file_mark`]).
    pub fn file_mark(&self, id: TorrentId, file: usize) -> Option<(Level, String)> {
        file_mark(self.verdict(id)?, file)
    }

    /// A hosted Web UI's Why Suspicious? answer, which it wrote into the host's preferences
    /// ([`web_choice`]): carried out as [`Checks::choose`] on the held or marked torrent with
    /// this key (`InfoHashes::key_hex`). Returns it, and whether its mark changed. The key is
    /// written back as it should be (or removed) at the next [`Checks::save`], whatever came of it.
    pub fn choose_from_web(
        &mut self,
        key: &str,
        choice: Choice,
        handle: &SessionHandle,
        keep_upload_mode: bool,
    ) -> Option<(TorrentId, bool)> {
        self.dirty = true;
        self.saved.insert(key.to_owned());
        let id = self.ids.iter().find(|(_, e)| e.key == key).map(|(id, _)| *id)?;
        Some((id, self.choose(id, choice, handle, keep_upload_mode)))
    }

    /// Carries out a Why Suspicious? choice on `id`, but Remove (the owner removes the torrent,
    /// keeping its files: nothing of a held one was downloaded) and Close. True when the mark
    /// changed: the owner shows [`Checks::level`] now, saves ([`Checks::save`]) and, for Skip and
    /// Anyway, takes its own pause mark off. `keep_upload_mode`: the scheduler's Seeding only hours.
    pub fn choose(
        &mut self,
        id: TorrentId,
        choice: Choice,
        handle: &SessionHandle,
        keep_upload_mode: bool,
    ) -> bool {
        match choice {
            Choice::Skip => {
                let skip = self.skip(id).map(<[_]>::to_vec);
                skip.is_some() && self.allow(id, handle, keep_upload_mode, skip)
            }
            Choice::Anyway => self.allow(id, handle, keep_upload_mode, None),
            Choice::Clear => self.dismiss(id),
            Choice::Remove | Choice::Close => false,
        }
    }
}

/// The files a verdict's reasons name, by file index: the strongest reason's level.
fn flagged(verdict: &Verdict) -> HashMap<usize, Level> {
    let mut out: HashMap<usize, Level> = HashMap::new();
    for f in &verdict.findings {
        for &i in &f.files {
            let l = out.entry(i).or_insert(f.level());
            *l = (*l).max(f.level());
        }
    }
    out
}

/// The Files tab's mark of file `file` (its index in the torrent) of a torrent with these
/// reasons: the strongest reason naming it, and the reasons naming it, strongest first, one per
/// line (the tooltip). `None` for a file no reason names. The Files tabs show "⚠ " before its
/// name ([`FILE_MARK`]).
pub fn file_mark(verdict: &Verdict, file: usize) -> Option<(Level, String)> {
    let naming: Vec<&fake_check::Finding> =
        verdict.sorted().into_iter().filter(|f| f.files.binary_search(&file).is_ok()).collect();
    let level = naming.first()?.level();
    Some((level, naming.iter().map(|f| f.text()).collect::<Vec<_>>().join("\n")))
}

/// A flagged file's tooltip in the Files tabs: its path as the review shows it (what does not
/// show, or would start a line, written out: [`fake_check::shown_path`]), then the reasons
/// ([`file_mark`]).
pub fn file_tip(path: &str, reasons: &str) -> String {
    format!("{}\n{reasons}", fake_check::shown_path(path))
}

/// What the Files tabs put before a flagged file's name ([`file_mark`]).
pub const FILE_MARK: &str = "⚠ ";

/// Why Suspicious?'s file list ([`Review::files`]) and how many files it leaves out: the files
/// the reasons name (the held ones first), then the rest, in torrent order; no padding files.
pub fn review_files(files: &[FileEntry], verdict: &Verdict) -> (Vec<ReviewFile>, usize) {
    let marks = flagged(verdict);
    let mut order: Vec<usize> = (0..files.len()).filter(|&i| !files[i].pad_file).collect();
    let total = order.len();
    // The torrent's own folder heads every path: the window already names the torrent.
    let root = files
        .get(*order.first().unwrap_or(&0))
        .and_then(|f| f.path.split_once('/'))
        .map(|(r, _)| format!("{r}/"))
        .filter(|r| order.iter().all(|&i| files[i].path.starts_with(r.as_str())));
    // stable: torrent order within each group
    order.sort_by_key(|i| std::cmp::Reverse(marks.get(i).copied()));
    let list = order
        .into_iter()
        .take(REVIEW_FILES)
        .map(|i| ReviewFile {
            path: fake_check::shown_path(
                root.as_deref().and_then(|r| files[i].path.strip_prefix(r)).unwrap_or(&files[i].path),
            ),
            size: files[i].size,
            level: marks.get(&i).copied(),
        })
        .collect::<Vec<_>>();
    let more = total - list.len();
    (list, more)
}

/// Why Suspicious? for a torrent with this mark and these reasons (`skip`: Skip Flagged Files
/// is offered, [`skip_priorities`]; `files`: the engine's file list, when known).
pub fn review_of(
    level: Level,
    name: &str,
    verdict: &Verdict,
    skip: bool,
    files: Option<&[FileEntry]>,
) -> Review {
    let held = level == Level::Hold;
    let name = fake_check::shown_name(name);
    let reasons = verdict.sorted().iter().map(|f| f.text()).collect();
    let mut choices = Vec::new();
    if held {
        if skip {
            choices.push((Choice::Skip, tr!(FcSkipFlagged)));
        }
        choices.push((Choice::Anyway, tr!(FcDownloadAnyway)));
    } else {
        choices.push((Choice::Clear, tr!(FcClearWarning)));
    }
    choices.push((Choice::Remove, tr!(FcRemove)));
    choices.push((Choice::Close, if held { tr!(FcKeepHeld) } else { tr!(BtnClose) }));
    let heading = if held { tr!(FcHeldIntro, name = &name) } else { tr!(FcWarnIntro, name = &name) };
    let (files, more) = files.map(|f| review_files(f, verdict)).unwrap_or_default();
    Review { held, name, heading, reasons, choices, files, more }
}

/// The reasons of a torrent in the session from its file list, and whether Skip Flagged Files
/// would be offered (a hosted Web UI's Why Suspicious?, whose host keeps only the mark's codes).
pub fn verdict_of_files(name: &str, files: &[FileEntry], private: bool) -> (Verdict, bool) {
    let base: Vec<DownloadPriority> = files.iter().map(|f| f.priority).collect();
    let (v, skip) = verdict_of_entries(name, files, private, &[], &base);
    (v, skip.is_some())
}

/// The mark kept in the preferences (`torrent.<key>.fake`), as a hosted Web UI reads the
/// host's: `hold:…`, `warn:…`; `None` for none, a magnet still waiting, or a choice on its way.
pub fn stored_level(value: Option<&str>) -> Option<Level> {
    match value?.split_once(':')?.0 {
        "hold" => Some(Level::Hold),
        "warn" => Some(Level::Warn),
        _ => None,
    }
}

/// The value a hosted Web UI writes into the host's `torrent.<key>.fake` for a Why Suspicious?
/// choice (Skip, Anyway, Clear); the host reads it back with [`web_choice`].
pub fn web_choice_value(choice: Choice) -> Option<&'static str> {
    match choice {
        Choice::Skip => Some("choose:skip"),
        Choice::Anyway => Some("choose:anyway"),
        Choice::Clear => Some("choose:clear"),
        Choice::Remove | Choice::Close => None,
    }
}

/// A preferences change that is a hosted Web UI's Why Suspicious? choice: the torrent's key
/// (`InfoHashes::key_hex`) and the choice. The host carries it out with
/// [`Checks::choose_from_web`].
pub fn web_choice<'a>(key: &'a str, value: Option<&str>) -> Option<(&'a str, Choice)> {
    let hex = key.strip_prefix("torrent.")?.strip_suffix(SUFFIX)?;
    let choice = match value?.strip_prefix("choose:")? {
        "skip" => Choice::Skip,
        "anyway" => Choice::Anyway,
        "clear" => Choice::Clear,
        _ => return None,
    };
    Some((hex, choice))
}

impl Choice {
    /// The choice's name in the Web UI's requests.
    pub fn id(self) -> &'static str {
        match self {
            Choice::Skip => "skip",
            Choice::Anyway => "anyway",
            Choice::Clear => "clear",
            Choice::Remove => "remove",
            Choice::Close => "close",
        }
    }

    pub fn from_id(id: &str) -> Option<Choice> {
        [Choice::Skip, Choice::Anyway, Choice::Clear, Choice::Remove, Choice::Close]
            .into_iter()
            .find(|c| c.id() == id)
    }
}

/// A choice of Why Suspicious? ([`Review`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Choice {
    /// Skip Flagged Files: a held torrent downloads the rest ([`Checks::skip`]).
    Skip,
    /// Download Anyway (asked again first, [`Review::confirm_anyway`]): the hold becomes a mark.
    Anyway,
    /// A marked torrent loses its mark.
    Clear,
    Remove,
    /// Keep on Hold, or Close: nothing changes.
    Close,
}

/// What Why Suspicious? shows (D93), the same in every interface: the title `FcTitle`, the
/// heading, the reasons as a list, the note `FcNote` at the bottom and the choices, the last
/// one the window's cancel answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Review {
    pub held: bool,
    /// The torrent's name as the texts show it ([`fake_check::shown_name`]).
    pub name: String,
    pub heading: String,
    pub reasons: Vec<String>,
    pub choices: Vec<(Choice, &'static str)>,
    /// The torrent's files for the review's Show Files: those the reasons name first, then the
    /// rest in torrent order, at most [`REVIEW_FILES`]; empty until the engine listed them.
    pub files: Vec<ReviewFile>,
    /// The files past [`REVIEW_FILES`] (the Files tab shows them all).
    pub more: usize,
}

/// How many files Why Suspicious? lists ([`Review::files`]): a dialog does not scroll
/// everywhere, and the files the reasons name come first.
pub const REVIEW_FILES: usize = 20;

/// One file of [`Review::files`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewFile {
    /// The path below the save folder, hidden characters made visible
    /// ([`fake_check::shown_path`]).
    pub path: String,
    pub size: u64,
    /// The strongest reason naming it; `None` for a file no reason names.
    pub level: Option<Level>,
}

impl ReviewFile {
    /// The file's line: `⚠ Film/Film.mp4.exe (2.9 MB)`; files no reason names have no sign.
    pub fn line(&self) -> String {
        let sign = if self.level.is_some() { FILE_MARK } else { "" };
        format!("{sign}{} ({})", self.path, crate::fmt::size(self.size))
    }
}

impl Review {
    /// Show Files' label, with the number of files.
    pub fn files_label(&self) -> String {
        tr!(FcShowFiles, count = self.files.len() + self.more)
    }

    /// The file list as lines ([`ReviewFile::line`]), "and N more" last; empty when the files
    /// are not known.
    pub fn files_text(&self) -> String {
        let mut lines: Vec<String> = self.files.iter().map(ReviewFile::line).collect();
        if self.more > 0 {
            lines.push(tr!(FcMoreFiles, count = self.more));
        }
        lines.join("\n")
    }

    /// The question Download Anyway asks first.
    pub fn confirm_anyway(&self) -> String {
        tr!(FcConfirmAnyway, name = &self.name)
    }

    /// The reasons as bullet lines.
    pub fn reasons_text(&self) -> String {
        self.reasons.iter().map(|r| format!("• {r}")).collect::<Vec<_>>().join("\n")
    }
}

/// The Logger's line for a torrent the check held or marked (`name` as the list shows it).
pub fn log_line(level: Level, name: &str, verdict: &Verdict) -> String {
    let name = fake_check::shown_name(name);
    match level {
        Level::Hold => tr!(LogFakeHeld, name, reason = verdict.summary()),
        Level::Warn => tr!(LogFakeWarned, name, reason = verdict.summary()),
    }
}

#[cfg(test)]
mod tests {
    use rookparcel_core::{InfoHashes, Session, Sha1Hash};

    use super::*;

    const N: DownloadPriority = DownloadPriority::NORMAL;
    const X: DownloadPriority = DownloadPriority::DONT_DOWNLOAD;

    fn gui(on: bool) -> GuiOptions {
        let mut o = GuiOptions::load(&Prefs::default(), "/dl");
        o.fake_check = on;
        o
    }

    /// A `.torrent` of these files (path components below its folder, size).
    fn torrent(name: &str, files: &[(&[&str], u64)]) -> Vec<u8> {
        let bstr = |s: &str| format!("{}:{s}", s.len());
        let mut list = String::new();
        for (parts, size) in files {
            let path: String = parts.iter().map(|p| bstr(p)).collect();
            list.push_str(&format!("d6:lengthi{size}e4:pathl{path}ee"));
        }
        let total: u64 = files.iter().map(|f| f.1).sum();
        let pieces = total.div_ceil(16_384).max(1);
        let mut b = format!(
            "d4:infod5:filesl{list}e4:name{}12:piece lengthi16384e6:pieces{}:",
            bstr(name),
            20 * pieces
        )
        .into_bytes();
        b.extend(vec![b'a'; 20 * pieces as usize]);
        b.extend(b"ee");
        b
    }

    /// A status update of one torrent with its metadata, as the engine posts it after the
    /// metadata came (`private` known then).
    fn status(id: TorrentId, h: InfoHashes, private: Option<bool>) -> Alert {
        Alert::StateUpdate(vec![rookparcel_core::TorrentStatus {
            id,
            info_hashes: h,
            has_metadata: true,
            private,
            flags: TorrentFlags::UPLOAD_MODE,
            ..Default::default()
        }])
    }

    fn entry(path: &str, size: u64) -> FileEntry {
        FileEntry {
            path: path.into(),
            size,
            offset: 0,
            first_piece: 0,
            last_piece: 0,
            pad_file: false,
            priority: N,
        }
    }

    #[test]
    fn a_fake_torrent_file_is_added_held_in_upload_mode() {
        let bytes = torrent(
            "Film 2024 1080p WEB-DL",
            &[(&["Film.mp4.exe"], 2_000_000), (&["Film.mkv"], 2_000_000_000)],
        );
        let mut checks = Checks::new();
        let mut p = AddTorrentParams::new(TorrentSource::TorrentFile(bytes.clone()), "/dl");
        p.flags |= TorrentFlags::AUTO_MANAGED;
        let v = checks.on_add(&mut p, &gui(true), |_| false).unwrap();
        assert_eq!(v.level(), Some(Level::Hold));
        assert!(p.flags.contains(TorrentFlags::PAUSED | TorrentFlags::UPLOAD_MODE));
        assert!(!p.flags.contains(TorrentFlags::AUTO_MANAGED));
        // off, or already in the session: left alone
        for (o, dup) in [(gui(false), false), (gui(true), true)] {
            let mut p = AddTorrentParams::new(TorrentSource::TorrentFile(bytes.clone()), "/dl");
            p.flags |= TorrentFlags::AUTO_MANAGED;
            assert_eq!(Checks::new().on_add(&mut p, &o, |_| dup), None);
            assert!(!p.flags.contains(TorrentFlags::UPLOAD_MODE));
        }
        // the file D74 already left out does not count
        let mut p = AddTorrentParams::new(TorrentSource::TorrentFile(bytes), "/dl");
        p.file_priorities = vec![X, N];
        assert!(Checks::new().on_add(&mut p, &gui(true), |_| false).is_none());
        assert!(!p.flags.contains(TorrentFlags::UPLOAD_MODE));
    }

    #[test]
    fn a_clean_or_suspicious_torrent_file_starts_as_usual() {
        let mut checks = Checks::new();
        let clean = torrent("Film 2024 1080p WEB-DL", &[(&["Film.mkv"], 2_000_000_000)]);
        let mut p = AddTorrentParams::new(TorrentSource::TorrentFile(clean), "/dl");
        assert_eq!(checks.on_add(&mut p, &gui(true), |_| false), None);
        assert!(checks.is_empty());
        let small = torrent("Film 2024 1080p WEB-DL", &[(&["Film.mkv"], 20_000_000)]);
        let mut p = AddTorrentParams::new(TorrentSource::TorrentFile(small), "/dl");
        let flags = p.flags;
        let v = checks.on_add(&mut p, &gui(true), |_| false).unwrap();
        assert_eq!(v.level(), Some(Level::Warn));
        assert_eq!(p.flags, flags);
        assert!(!checks.is_empty());
    }

    #[test]
    fn a_magnet_waits_in_upload_mode_and_is_held_or_let_go() {
        let session = Session::start_mock(Default::default(), Default::default());
        let handle = session.handle();
        for (fake, held) in [(true, true), (false, false)] {
            let h = InfoHashes::v1(Sha1Hash([if fake { 1 } else { 2 }; 20]));
            let uri = format!("magnet:?xt=urn:btih:{}", h.key_hex());
            let mut p = AddTorrentParams::new(TorrentSource::Magnet(uri), "/dl");
            p.flags |= TorrentFlags::AUTO_MANAGED | TorrentFlags::PAUSED;
            let mut checks = Checks::new();
            assert_eq!(checks.on_add(&mut p, &gui(true), |_| false), None);
            assert!(p.flags.contains(TorrentFlags::UPLOAD_MODE | TorrentFlags::AUTO_MANAGED));
            let id = TorrentId::from_raw(if fake { 1 } else { 2 });
            let name = "Film 2024 1080p WEB-DL".to_owned();
            let added = Alert::TorrentAdded { id, info_hashes: h, name };
            assert!(checks.on_alert(&added, &handle, || gui(true), false).is_empty());
            assert!(checks.keeps_upload_mode(id) && checks.level(id).is_none());
            // a file list before the metadata (the Files tab) is no verdict
            let files = if fake {
                vec![entry("Film/Film.mkv", 2_000_000_000), entry("Film/Codec.exe", 1_000_000)]
            } else {
                vec![entry("Film/Film.mkv", 2_000_000_000)]
            };
            let list = Alert::FileList { id, files: files.into() };
            assert!(checks.on_alert(&list, &handle, || gui(true), false).is_empty());
            checks.on_alert(&Alert::MetadataReceived { id }, &handle, || gui(true), false);
            checks.on_alert(&status(id, h, Some(false)), &handle, || gui(true), false);
            let out = checks.on_alert(&list, &handle, || gui(true), false);
            assert_eq!(checks.is_held(id), held);
            assert_eq!(checks.keeps_upload_mode(id), held);
            match &out[..] {
                [Outcome::Held(i, v)] if held => assert!(*i == id && v.files_at(Level::Hold) == [1]),
                [Outcome::Clean(i)] if !held => assert_eq!(*i, id),
                other => panic!("{other:?}"),
            }
            if held {
                assert_eq!(checks.priorities(id), Some(&[N, N][..]));
                // Skip Flagged Files: what made it suspicious is left out, and no mark stays
                let skip = checks.skip(id).expect("the film is left").to_vec();
                assert_eq!(skip, [N, X]);
                assert!(checks.allow(id, &handle, false, Some(skip)));
                assert!(checks.level(id).is_none() && !checks.keeps_upload_mode(id));
            }
        }
    }

    /// The Add New Torrent window's warning: the program beside a film starts unticked; a
    /// disguised program with only a readme beside it does not (skipping it leaves nothing worth
    /// having), nor does anything in a clean torrent.
    #[test]
    fn the_add_window_unticks_flagged_files_only_when_most_is_left() {
        let film = torrent(
            "Film 2022 1080p BluRay",
            &[(&["Film.2022.1080p.BluRay.mkv"], 4_000_000_000), (&["Codec Installer.exe"], 3_000_000)],
        );
        let w = add_warning(&TorrentInfo::from_bytes(&film).unwrap(), "").expect("a warning");
        assert_eq!((w.unchecked.as_slice(), w.held.as_slice()), (&[1][..], &[1][..]));
        assert_eq!(w.intro(), tr!(AddSuspicious));
        assert!(w.downloads_flagged(&[DownloadPriority::NORMAL; 2]));
        assert!(!w.downloads_flagged(&[DownloadPriority::NORMAL, DownloadPriority::DONT_DOWNLOAD]));
        let fake = torrent(
            "Film 2024 1080p WEB-DL",
            &[(&["Film.2024.1080p.WEB-DL.mp4.exe"], 2_000_000), (&["Readme.txt"], 1_000)],
        );
        let w = add_warning(&TorrentInfo::from_bytes(&fake).unwrap(), "").expect("a warning");
        assert!(w.unchecked.is_empty() && w.held == [0]);
        assert_eq!(w.intro(), tr!(AddSuspiciousAll));
        let clean = torrent("Film 2020 1080p BluRay", &[(&["Film.2020.1080p.BluRay.mkv"], 8_000_000_000)]);
        assert_eq!(add_warning(&TorrentInfo::from_bytes(&clean).unwrap(), ""), None);
    }

    #[test]
    fn download_anyway_leaves_a_warning_and_dismiss_takes_it_off() {
        let session = Session::start_mock(Default::default(), Default::default());
        let handle = session.handle();
        let bytes = torrent("Film 2024 1080p WEB-DL", &[(&["Film.mp4.exe"], 2_000_000)]);
        let mut checks = Checks::new();
        let mut p = AddTorrentParams::new(TorrentSource::TorrentFile(bytes), "/dl");
        let h = hashes_of(&p).unwrap();
        checks.on_add(&mut p, &gui(true), |_| false);
        let id = TorrentId::from_raw(5);
        let out = checks.on_alert(
            &Alert::TorrentAdded { id, info_hashes: h, name: "Film".into() },
            &handle,
            || gui(true),
            false,
        );
        assert!(matches!(&out[..], [Outcome::Held(i, _)] if *i == id));
        assert!(checks.is_held(id));
        assert!(checks.skip(id).is_none(), "skipping the one file would leave nothing");
        assert!(!checks.dismiss(id), "a hold is not dismissed");
        assert!(checks.allow(id, &handle, false, None));
        assert_eq!(checks.level(id), Some(Level::Warn));
        assert!(!checks.allow(id, &handle, false, None), "only once");
        assert!(checks.dismiss(id));
        assert!(checks.level(id).is_none());
    }

    /// Why Suspicious?'s choices: a held torrent's, then a marked one's; Skip only when it is
    /// offered.
    #[test]
    fn the_review_offers_what_fits_the_mark() {
        let session = Session::start_mock(Default::default(), Default::default());
        let handle = session.handle();
        let mut checks = Checks::new();
        let add = |checks: &mut Checks, bytes: Vec<u8>, raw: u64| {
            let mut p = AddTorrentParams::new(TorrentSource::TorrentFile(bytes), "/dl");
            let h = hashes_of(&p).unwrap();
            checks.on_add(&mut p, &gui(true), |_| false);
            let id = TorrentId::from_raw(raw);
            checks.on_alert(
                &Alert::TorrentAdded { id, info_hashes: h, name: "x".into() },
                &handle,
                || gui(true),
                false,
            );
            id
        };
        let lone = add(&mut checks, torrent("Film 2024 1080p WEB-DL", &[(&["Film.mp4.exe"], 2_000_000)]), 1);
        let film = add(
            &mut checks,
            torrent("Film 2022 1080p BluRay", &[(&["Film.mkv"], 4_000_000_000), (&["Codec.exe"], 3_000_000)]),
            2,
        );
        let kinds = |r: &Review| r.choices.iter().map(|c| c.0).collect::<Vec<_>>();
        let r = checks.review(lone, "Film.2024.1080p.WEB-DL").unwrap();
        assert!(r.held && r.name == "Film.2024.1080p.WEB-DL" && r.reasons.len() == 2, "{r:?}");
        assert_eq!(kinds(&r), [Choice::Anyway, Choice::Remove, Choice::Close]);
        assert!(r.reasons_text().starts_with("• "));
        assert_eq!(
            kinds(&checks.review(film, "f").unwrap()),
            [Choice::Skip, Choice::Anyway, Choice::Remove, Choice::Close]
        );
        assert!(!checks.choose(lone, Choice::Skip, &handle, false), "not offered");
        assert!(checks.choose(lone, Choice::Anyway, &handle, false));
        let r = checks.review(lone, "f").unwrap();
        assert!(!r.held);
        assert_eq!(kinds(&r), [Choice::Clear, Choice::Remove, Choice::Close]);
        assert!(checks.choose(lone, Choice::Clear, &handle, false));
        assert!(checks.review(lone, "f").is_none());
        assert!(checks.choose(film, Choice::Skip, &handle, false));
        assert!(checks.level(film).is_none(), "skipped: nothing suspicious is downloaded");
        assert_eq!(checks.marks().count(), 0);
        assert!(log_line(Level::Hold, "a.b", &Verdict::default()).contains("a.b"));
    }

    /// A held torrent something else started (a Web UI's Start, the qBittorrent API's) is
    /// stopped again; one let go through the review is not.
    #[test]
    fn a_held_torrent_started_elsewhere_is_stopped_again() {
        let session = Session::start_mock(Default::default(), Default::default());
        let handle = session.handle();
        let bytes = torrent("Film 2024 1080p WEB-DL", &[(&["Film.mp4.exe"], 2_000_000)]);
        let mut p = AddTorrentParams::new(TorrentSource::TorrentFile(bytes), "/dl");
        let h = hashes_of(&p).unwrap();
        let mut checks = Checks::new();
        checks.on_add(&mut p, &gui(true), |_| false);
        session.handle().add_torrent(p);
        let alerts = || {
            std::thread::sleep(std::time::Duration::from_millis(20));
            let mut v = Vec::new();
            handle.pop_alerts(&mut v);
            v
        };
        let id = (0..250)
            .flat_map(|_| alerts())
            .find_map(|a| match a {
                Alert::TorrentAdded { id, .. } => Some(id),
                _ => None,
            })
            .expect("added");
        checks.on_alert(
            &Alert::TorrentAdded { id, info_hashes: h, name: "x".into() },
            &handle,
            || gui(true),
            false,
        );
        let paused = |want: bool| {
            (0..250).any(|_| {
                handle.post_torrent_updates();
                alerts().iter().any(|a| match a {
                    Alert::StateUpdate(v) => {
                        v.iter().any(|st| st.id == id && st.flags.contains(TorrentFlags::PAUSED) == want)
                    }
                    _ => false,
                })
            })
        };
        assert!(paused(true));
        handle.torrent(id).resume();
        assert!(paused(false));
        checks.on_alert(&Alert::TorrentResumed { id }, &handle, || gui(true), false);
        assert!(paused(true), "stopped again");
        assert!(checks.choose(id, Choice::Anyway, &handle, false));
        checks.on_alert(&Alert::TorrentResumed { id }, &handle, || gui(true), false);
        assert!(paused(false), "let go");
    }

    /// A hosted Web UI's Why Suspicious? choice comes in the host's preferences: carried out,
    /// and the key written back as the mark stands (or removed) at the next save.
    #[test]
    fn a_hosted_web_uis_choice_is_carried_out_and_the_key_written_back() {
        let session = Session::start_mock(Default::default(), Default::default());
        let handle = session.handle();
        let mut prefs = Prefs::default();
        let bytes = torrent("Film 2024 1080p WEB-DL", &[(&["Film.mp4.exe"], 2_000_000)]);
        let mut checks = Checks::new();
        let mut p = AddTorrentParams::new(TorrentSource::TorrentFile(bytes), "/dl");
        let h = hashes_of(&p).unwrap();
        checks.on_add(&mut p, &gui(true), |_| false);
        let id = TorrentId::from_raw(3);
        checks.on_alert(
            &Alert::TorrentAdded { id, info_hashes: h, name: "Film".into() },
            &handle,
            || gui(true),
            false,
        );
        checks.save(&mut prefs);
        let key = format!("torrent.{}.fake", h.key_hex());
        assert_eq!(stored_level(prefs.get(&key)), Some(Level::Hold));

        // the page's Download Anyway, as the host's preferences get it
        let value = web_choice_value(Choice::Anyway).unwrap();
        prefs.set(&key, value);
        assert_eq!(stored_level(prefs.get(&key)), None, "a choice on its way is no mark");
        let (hex, choice) = web_choice(&key, Some(value)).expect("a choice");
        assert_eq!(checks.choose_from_web(hex, choice, &handle, false), Some((id, true)));
        assert!(checks.save(&mut prefs));
        assert_eq!(stored_level(prefs.get(&key)), Some(Level::Warn));
        // a choice that does not apply: the mark is written back as it stands
        prefs.set(&key, "choose:skip");
        assert_eq!(checks.choose_from_web(hex, Choice::Skip, &handle, false), Some((id, false)));
        assert!(checks.save(&mut prefs));
        assert_eq!(stored_level(prefs.get(&key)), Some(Level::Warn));
        // Clear: the key goes
        prefs.set(&key, "choose:clear");
        assert_eq!(checks.choose_from_web(hex, Choice::Clear, &handle, false), Some((id, true)));
        assert!(checks.save(&mut prefs));
        assert_eq!(prefs.get(&key), None);
        // a torrent with no mark: the key goes too
        prefs.set("torrent.ab.fake", "choose:anyway");
        assert_eq!(checks.choose_from_web("ab", Choice::Anyway, &handle, false), None);
        assert!(checks.save(&mut prefs));
        assert_eq!(prefs.get("torrent.ab.fake"), None);
        // not a choice
        assert_eq!(web_choice(&key, Some("hold:1")), None);
        assert_eq!(web_choice("torrent.ab.label", Some("choose:anyway")), None);
        assert_eq!(Choice::from_id("remove"), Some(Choice::Remove));
    }

    #[test]
    fn marks_are_kept_over_a_restart_but_restored_torrents_are_never_checked() {
        let session = Session::start_mock(Default::default(), Default::default());
        let handle = session.handle();
        let mut prefs = Prefs::default();
        let bytes = torrent("Film 2024 1080p WEB-DL", &[(&["Film.mp4.exe"], 2_000_000)]);
        let mut checks = Checks::new();
        let mut p = AddTorrentParams::new(TorrentSource::TorrentFile(bytes), "/dl");
        let h = hashes_of(&p).unwrap();
        checks.on_add(&mut p, &gui(true), |_| false);
        let id = TorrentId::from_raw(3);
        let added = Alert::TorrentAdded { id, info_hashes: h, name: "Film".into() };
        checks.on_alert(&added, &handle, || gui(true), false);
        assert!(checks.save(&mut prefs));
        assert_eq!(prefs.get(&format!("torrent.{}.fake", h.key_hex())), Some("hold:1,8"));
        assert!(!checks.save(&mut prefs), "unchanged");

        // the restart: the mark comes back at the torrent's first status, with its reasons asked for
        let mut back = Checks::load(&prefs);
        let st = rookparcel_core::TorrentStatus {
            id: TorrentId::from_raw(9),
            info_hashes: h,
            name: "Film 2024 1080p WEB-DL".into(),
            has_metadata: true,
            ..Default::default()
        };
        let out = back.on_alert(&Alert::StateUpdate(vec![st.clone()]), &handle, || gui(true), false);
        assert!(matches!(&out[..], [Outcome::Held(i, v)] if *i == st.id && v.is_clean()));
        assert!(back.is_held(st.id));
        let list = Alert::FileList { id: st.id, files: vec![entry("Film.mp4.exe", 2_000_000)].into() };
        let out = back.on_alert(&list, &handle, || gui(true), false);
        assert_eq!(out, [Outcome::Reasons(st.id)]);
        assert_eq!(back.verdict(st.id).unwrap().level(), Some(Level::Hold));
        assert!(back.is_held(st.id), "still held");

        // another restored torrent is left alone
        let mut other = st.clone();
        other.id = TorrentId::from_raw(10);
        other.info_hashes = InfoHashes::v1(Sha1Hash([9; 20]));
        assert!(
            back.on_alert(&Alert::StateUpdate(vec![other.clone()]), &handle, || gui(true), false).is_empty()
        );
        assert!(back.level(other.id).is_none());

        // removed: the key goes at the next save
        back.on_alert(&Alert::TorrentRemoved { id: st.id, info_hashes: h }, &handle, || gui(true), false);
        assert!(back.save(&mut prefs));
        assert_eq!(prefs.get(&format!("torrent.{}.fake", h.key_hex())), None);
    }

    #[test]
    fn the_add_windows_choices_only_mark() {
        let mut checks = Checks::new();
        checks.record("ab", None, Verdict::default(), Vec::new());
        assert!(checks.is_empty(), "clean: nothing to keep");
        let bytes = torrent("Film 2024 1080p WEB-DL", &[(&["Film.mp4.exe"], 2_000_000)]);
        let ti = TorrentInfo::from_bytes(&bytes).unwrap();
        let v = verdict_of(&ti, &[]);
        assert_eq!(v.level(), Some(Level::Hold));
        let id = TorrentId::from_raw(4);
        checks.record("ab", Some(id), v, Vec::new());
        assert_eq!(checks.level(id), Some(Level::Warn), "the user chose it in the window");
    }

    /// The engine keeps no upload mode over a restart: a held torrent restored running (or
    /// queued) is stopped, taken out of the queue and put back in upload mode at its first
    /// status, and a magnet still waiting for its check gets upload mode back.
    #[test]
    fn a_restart_puts_held_and_waiting_torrents_back_in_upload_mode() {
        let session = Session::start_mock(Default::default(), Default::default());
        let handle = session.handle();
        let alerts = || {
            std::thread::sleep(std::time::Duration::from_millis(20));
            let mut v = Vec::new();
            handle.pop_alerts(&mut v);
            v
        };
        let bytes = torrent("Film 2024 1080p WEB-DL", &[(&["Film.mp4.exe"], 2_000_000)]);
        let mut p = AddTorrentParams::new(TorrentSource::TorrentFile(bytes), "/dl");
        let held = hashes_of(&p).unwrap();
        // as restored: auto-managed and running, not in upload mode
        p.flags = TorrentFlags::AUTO_MANAGED;
        handle.add_torrent(p);
        let waiting = InfoHashes::v1(Sha1Hash([5; 20]));
        let mut m = AddTorrentParams::new(
            TorrentSource::Magnet(format!("magnet:?xt=urn:btih:{}", waiting.key_hex())),
            "/dl",
        );
        m.flags = TorrentFlags::AUTO_MANAGED;
        handle.add_torrent(m);

        let mut prefs = Prefs::default();
        prefs.set(&format!("torrent.{}.fake", held.key_hex()), "hold:1");
        prefs.set(&format!("torrent.{}.fake", waiting.key_hex()), "wait");
        let mut checks = Checks::load(&prefs);
        // the first status of each, as the engine has them
        let mut seen = HashMap::new();
        for _ in 0..250 {
            handle.post_torrent_updates();
            for a in alerts() {
                if let Alert::StateUpdate(v) = &a {
                    for st in v.iter() {
                        seen.entry(st.info_hashes.key_hex()).or_insert(st.id);
                    }
                    checks.on_alert(&a, &handle, || gui(true), false);
                }
            }
            if seen.len() == 2 {
                break;
            }
        }
        let (held_id, waiting_id) = (seen[&held.key_hex()], seen[&waiting.key_hex()]);
        assert!(checks.is_held(held_id) && checks.keeps_upload_mode(waiting_id));
        let flags_of = |id: TorrentId, want: TorrentFlags, not: TorrentFlags| {
            (0..250).any(|_| {
                handle.post_torrent_updates();
                alerts().iter().any(|a| match a {
                    Alert::StateUpdate(v) => {
                        v.iter().any(|st| st.id == id && st.flags.contains(want) && !st.flags.intersects(not))
                    }
                    _ => false,
                })
            })
        };
        assert!(flags_of(
            held_id,
            TorrentFlags::UPLOAD_MODE | TorrentFlags::PAUSED,
            TorrentFlags::AUTO_MANAGED
        ));
        assert!(flags_of(
            waiting_id,
            TorrentFlags::UPLOAD_MODE | TorrentFlags::AUTO_MANAGED,
            TorrentFlags::empty()
        ));
    }

    /// A hosted Web UI's add: checked there ([`Checks::stored`] gives the mark it writes), taken
    /// over by the host whether the mark or the add comes first, and not mistaken for a re-add.
    #[test]
    fn the_host_adopts_a_hosted_web_uis_add() {
        let session = Session::start_mock(Default::default(), Default::default());
        let handle = session.handle();
        let bytes = torrent("Film 2024 1080p WEB-DL", &[(&["Film.mp4.exe"], 2_000_000)]);
        let mut p = AddTorrentParams::new(TorrentSource::TorrentFile(bytes), "/dl");
        let h = hashes_of(&p).unwrap();
        let mut there = Checks::new();
        there.on_add(&mut p, &gui(true), |_| false);
        assert!(p.flags.contains(TorrentFlags::PAUSED | TorrentFlags::UPLOAD_MODE));
        let value = there.stored(&h.key_hex()).expect("a mark");
        assert_eq!(value, "hold:1,8");

        // the mark first, then the add
        let mut host = Checks::new();
        assert!(host.adopt(&h.key_hex(), &value, None));
        assert!(!host.adopt(&h.key_hex(), &value, None), "once");
        let id = TorrentId::from_raw(21);
        let out = host.on_alert(
            &Alert::TorrentAdded { id, info_hashes: h, name: "Film".into() },
            &handle,
            || gui(true),
            false,
        );
        assert!(matches!(&out[..], [Outcome::Held(i, _)] if *i == id));
        assert!(host.is_held(id));
        // its reasons come with the file list
        let st =
            rookparcel_core::TorrentStatus { id, info_hashes: h, has_metadata: true, ..Default::default() };
        host.on_alert(&Alert::StateUpdate(vec![st]), &handle, || gui(true), false);
        let list = Alert::FileList { id, files: vec![entry("Film.mp4.exe", 2_000_000)].into() };
        assert_eq!(host.on_alert(&list, &handle, || gui(true), false), [Outcome::Reasons(id)]);
        assert_eq!(host.verdict(id).unwrap().level(), Some(Level::Hold));

        // the add first: the host knows the torrent by its key
        let mut host = Checks::new();
        assert!(host.adopt(&h.key_hex(), "wait", Some(id)));
        assert!(host.keeps_upload_mode(id) && host.level(id).is_none());
        let mut prefs = Prefs::default();
        assert!(host.save(&mut prefs));
        assert_eq!(prefs.get(&format!("torrent.{}.fake", h.key_hex())), Some("wait"));
        // a choice is no mark
        assert!(!Checks::new().adopt(&h.key_hex(), "choose:anyway", None));
    }

    /// A torrent added again (the Add window's or not), while it is held or before its first
    /// status after a restart, keeps its mark: the engine names the torrent in the session.
    #[test]
    fn a_duplicate_add_keeps_the_hold() {
        let session = Session::start_mock(Default::default(), Default::default());
        let handle = session.handle();
        let bytes = torrent("Film 2024 1080p WEB-DL", &[(&["Film.mp4.exe"], 2_000_000)]);
        let mut p = AddTorrentParams::new(TorrentSource::TorrentFile(bytes.clone()), "/dl");
        let h = hashes_of(&p).unwrap();
        let mut checks = Checks::new();
        checks.on_add(&mut p, &gui(true), |_| false);
        let id = TorrentId::from_raw(7);
        let added = Alert::TorrentAdded { id, info_hashes: h, name: "Film".into() };
        checks.on_alert(&added, &handle, || gui(true), false);
        assert!(checks.is_held(id));
        // the Add window's choice on the same torrent, then the engine's answer: still held
        let v = verdict_of(&TorrentInfo::from_bytes(&bytes).unwrap(), &[]);
        checks.record(&h.key_hex(), None, v, Vec::new());
        checks.on_alert(&added, &handle, || gui(true), false);
        assert!(checks.is_held(id), "the Add window's choice did not replace the hold");
        // added again without the window: left alone, the hold stands
        let mut again = AddTorrentParams::new(TorrentSource::TorrentFile(bytes.clone()), "/dl");
        assert_eq!(checks.on_add(&mut again, &gui(true), |_| false), None);
        checks.on_alert(&added, &handle, || gui(true), false);
        assert!(checks.is_held(id));

        // after a restart, before the first status: the mark read back stands, and the add
        // that turns out to be a duplicate finds it
        let mut prefs = Prefs::default();
        checks.save(&mut prefs);
        for o in [gui(true), gui(false)] {
            let mut back = Checks::load(&prefs);
            let mut again = AddTorrentParams::new(TorrentSource::TorrentFile(bytes.clone()), "/dl");
            let flags = again.flags;
            assert_eq!(back.on_add(&mut again, &o, |_| false), None);
            assert_eq!(again.flags, flags);
            let restored = TorrentId::from_raw(8);
            let dup = Alert::TorrentAdded { id: restored, info_hashes: h, name: "Film".into() };
            let out = back.on_alert(&dup, &handle, || o.clone(), false);
            assert!(matches!(&out[..], [Outcome::Held(i, _)] if *i == restored));
            assert!(back.is_held(restored));
        }
    }

    /// A v2 magnet's mark, kept under its v2 hash, is found after a restart although its
    /// metadata brought a v1 hash that names the torrent now; it is kept under that one.
    #[test]
    fn a_v2_magnets_mark_is_found_under_its_v1_hash_after_a_restart() {
        let session = Session::start_mock(Default::default(), Default::default());
        let handle = session.handle();
        let v2 = rookparcel_core::Sha256Hash([7; 32]);
        let mut prefs = Prefs::default();
        let old = InfoHashes { v1: None, v2: Some(v2) };
        prefs.set(&format!("torrent.{}.fake", old.key_hex()), "hold:2");
        let mut checks = Checks::load(&prefs);
        let now = InfoHashes { v1: Some(Sha1Hash([7; 20])), v2: Some(v2) };
        let st = rookparcel_core::TorrentStatus {
            id: TorrentId::from_raw(16),
            info_hashes: now,
            has_metadata: true,
            ..Default::default()
        };
        let out = checks.on_alert(&Alert::StateUpdate(vec![st.clone()]), &handle, || gui(true), false);
        assert!(matches!(&out[..], [Outcome::Held(i, _)] if *i == st.id));
        assert!(checks.save(&mut prefs));
        assert_eq!(prefs.get(&format!("torrent.{}.fake", now.key_hex())), Some("hold:2"));
        assert_eq!(prefs.get(&format!("torrent.{}.fake", old.key_hex())), None);
    }

    /// An add without the window of a torrent restored but not shown yet: the engine names the
    /// one in the session, whose first status lacks the add's flags. The entry goes, and the
    /// torrent (accepted long ago) is not stopped or put in upload mode.
    #[test]
    fn an_add_that_names_a_restored_torrent_leaves_it_alone() {
        let session = Session::start_mock(Default::default(), Default::default());
        let handle = session.handle();
        // a magnet: the restored torrent has its metadata and no upload mode
        let h = InfoHashes::v1(Sha1Hash([13; 20]));
        let mut p = AddTorrentParams::new(
            TorrentSource::Magnet(format!("magnet:?xt=urn:btih:{}", h.key_hex())),
            "/dl",
        );
        let mut checks = Checks::new();
        checks.on_add(&mut p, &gui(true), |_| false);
        let id = TorrentId::from_raw(13);
        checks.on_alert(
            &Alert::TorrentAdded { id, info_hashes: h, name: "x".into() },
            &handle,
            || gui(true),
            false,
        );
        assert!(checks.keeps_upload_mode(id));
        let st = rookparcel_core::TorrentStatus {
            id,
            info_hashes: h,
            has_metadata: true,
            flags: TorrentFlags::AUTO_MANAGED,
            ..Default::default()
        };
        let out = checks.on_alert(&Alert::StateUpdate(vec![st]), &handle, || gui(true), false);
        assert!(out.is_empty());
        assert!(checks.is_empty() && !checks.keeps_upload_mode(id));
        // a `.torrent` the check holds: the restored one runs, and stays running
        let bytes = torrent("Film 2024 1080p WEB-DL", &[(&["Film.mp4.exe"], 2_000_000)]);
        let mut p = AddTorrentParams::new(TorrentSource::TorrentFile(bytes), "/dl");
        let h = hashes_of(&p).unwrap();
        checks.on_add(&mut p, &gui(true), |_| false);
        let id = TorrentId::from_raw(14);
        let out = checks.on_alert(
            &Alert::TorrentAdded { id, info_hashes: h, name: "x".into() },
            &handle,
            || gui(true),
            false,
        );
        assert!(matches!(&out[..], [Outcome::Held(..)]));
        let st = rookparcel_core::TorrentStatus {
            id,
            info_hashes: h,
            has_metadata: true,
            flags: TorrentFlags::AUTO_MANAGED,
            ..Default::default()
        };
        let out = checks.on_alert(&Alert::StateUpdate(vec![st]), &handle, || gui(true), false);
        assert_eq!(out, [Outcome::Clean(id)]);
        assert!(checks.is_empty());
        // its own add, in upload mode: kept
        let mut q = AddTorrentParams::new(
            TorrentSource::Magnet(format!(
                "magnet:?xt=urn:btih:{}",
                InfoHashes::v1(Sha1Hash([15; 20])).key_hex()
            )),
            "/dl",
        );
        checks.on_add(&mut q, &gui(true), |_| false);
        let own = TorrentId::from_raw(15);
        let h15 = InfoHashes::v1(Sha1Hash([15; 20]));
        checks.on_alert(
            &Alert::TorrentAdded { id: own, info_hashes: h15, name: "x".into() },
            &handle,
            || gui(true),
            false,
        );
        let st = rookparcel_core::TorrentStatus {
            id: own,
            info_hashes: h15,
            flags: TorrentFlags::AUTO_MANAGED | TorrentFlags::UPLOAD_MODE,
            ..Default::default()
        };
        checks.on_alert(&Alert::StateUpdate(vec![st]), &handle, || gui(true), false);
        assert!(checks.keeps_upload_mode(own));
    }

    /// A magnet's file list that comes before its status said whether it is private waits for
    /// that status: a private tracker's scene release in archives is no "no video".
    #[test]
    fn a_magnets_check_waits_to_know_whether_it_is_private() {
        let session = Session::start_mock(Default::default(), Default::default());
        let handle = session.handle();
        for private in [true, false] {
            let h = InfoHashes::v1(Sha1Hash([if private { 11 } else { 12 }; 20]));
            let mut p = AddTorrentParams::new(
                TorrentSource::Magnet(format!("magnet:?xt=urn:btih:{}", h.key_hex())),
                "/dl",
            );
            let mut checks = Checks::new();
            checks.on_add(&mut p, &gui(true), |_| false);
            let id = TorrentId::from_raw(if private { 11 } else { 12 });
            checks.on_alert(
                &Alert::TorrentAdded { id, info_hashes: h, name: "x".into() },
                &handle,
                || gui(true),
                false,
            );
            checks.on_alert(&Alert::MetadataReceived { id }, &handle, || gui(true), false);
            let files = vec![
                entry("Passengers.2016.1080p.BluRay.x264-GRP/p.rar", 1_000_000_000),
                entry("Passengers.2016.1080p.BluRay.x264-GRP/p.nfo", 5_000),
            ];
            let list = Alert::FileList { id, files: files.into() };
            assert!(checks.on_alert(&list, &handle, || gui(true), false).is_empty(), "waits");
            assert!(checks.keeps_upload_mode(id));
            checks.on_alert(&status(id, h, Some(private)), &handle, || gui(true), false);
            let out = checks.on_alert(&list, &handle, || gui(true), false);
            match &out[..] {
                [Outcome::Clean(i)] if private => assert_eq!(*i, id),
                [Outcome::Warned(i, _)] if !private => assert_eq!(*i, id),
                other => panic!("{private}: {other:?}"),
            }
        }
    }

    /// Why Suspicious? lists the files, those the reasons name first, at most `REVIEW_FILES`
    /// and no padding files; the Files tab's mark gives the reasons naming a file.
    #[test]
    fn the_review_lists_the_files_the_reasons_name_first() {
        let session = Session::start_mock(Default::default(), Default::default());
        let handle = session.handle();
        let h = InfoHashes::v1(Sha1Hash([21; 20]));
        let mut p = AddTorrentParams::new(
            TorrentSource::Magnet(format!("magnet:?xt=urn:btih:{}", h.key_hex())),
            "/dl",
        );
        let mut checks = Checks::new();
        checks.on_add(&mut p, &gui(true), |_| false);
        let id = TorrentId::from_raw(21);
        let added = Alert::TorrentAdded { id, info_hashes: h, name: "x".into() };
        checks.on_alert(&added, &handle, || gui(true), false);
        checks.on_alert(&Alert::MetadataReceived { id }, &handle, || gui(true), false);
        checks.on_alert(&status(id, h, Some(false)), &handle, || gui(true), false);
        let dir = "New.Film.2025.1080p.WEB-DL";
        let mut files: Vec<FileEntry> =
            (0..30).map(|i| entry(&format!("{dir}/notes {i:02}.txt"), 1_000)).collect();
        let mut pad = entry(&format!("{dir}/.pad/0"), 100);
        pad.pad_file = true;
        files.insert(0, pad);
        files.push(entry(&format!("{dir}/New.Film.2025.1080p.mp4.exe"), 3_000_000));
        let list = Alert::FileList { id, files: files.into() };
        assert!(matches!(checks.on_alert(&list, &handle, || gui(true), false)[..], [Outcome::Held(..)]));
        let r = checks.review(id, dir).unwrap();
        assert_eq!(r.files.len(), REVIEW_FILES);
        assert_eq!(r.more, 30 + 1 - REVIEW_FILES, "every file but the padding one");
        assert_eq!(r.files[0].path, "New.Film.2025.1080p.mp4.exe", "without the torrent's folder");
        assert_eq!(r.files[0].level, Some(Level::Hold));
        assert_eq!(r.files[1].path, "notes 00.txt", "then the rest in torrent order");
        assert!(r.files[1].level.is_none());
        assert!(r.files_text().starts_with(&format!("{FILE_MARK}New.Film")), "{}", r.files_text());
        assert!(r.files_text().lines().nth(1).is_some_and(|l| !l.starts_with(FILE_MARK)));
        assert_eq!(r.files_text().lines().count(), REVIEW_FILES + 1, "and N more");
        assert!(r.files_label().contains("31"), "{}", r.files_label());
        let (level, why) = checks.file_mark(id, 31).unwrap();
        assert_eq!(level, Level::Hold);
        assert!(why.contains("mp4.exe"), "{why}");
        assert!(checks.file_mark(id, 1).is_none(), "a file no reason names");
        assert!(checks.file_mark(TorrentId::from_raw(99), 31).is_none());
    }

    /// 10,000 files, every one flagged: the review still lists 20, and marking every row of the
    /// Files tab (what a Web UI refresh does) stays quick.
    #[test]
    fn ten_thousand_flagged_files_stay_quick() {
        let dir = "New.Film.2025.1080p.WEB-DL";
        let files: Vec<FileEntry> =
            (0..10_000).map(|i| entry(&format!("{dir}/part {i:05}.exe"), 1_000_000)).collect();
        let (v, _) = verdict_of_entries(dir, &files, false, &[], &[]);
        assert_eq!(v.level(), Some(Level::Hold));
        let t = std::time::Instant::now();
        let (list, more) = review_files(&files, &v);
        let review = t.elapsed();
        assert_eq!((list.len(), more), (REVIEW_FILES, 10_000 - REVIEW_FILES));
        assert_eq!(list[0].path, "part 00000.exe");
        let t = std::time::Instant::now();
        let marked = (0..files.len()).filter(|&i| file_mark(&v, i).is_some()).count();
        let marks = t.elapsed();
        assert_eq!(marked, 10_000);
        eprintln!("review {review:?}, 10,000 marks {marks:?}");
        assert!(review + marks < std::time::Duration::from_secs(5), "{review:?} + {marks:?}");
    }

    /// A held `.torrent` add gets its file list for Why Suspicious? once it is in the session;
    /// before that the review has the reasons but no files.
    #[test]
    fn a_held_torrents_file_list_comes_for_the_review() {
        let session = Session::start_mock(Default::default(), Default::default());
        let handle = session.handle();
        let mut checks = Checks::new();
        let bytes = torrent("Film 2024 1080p WEB-DL", &[(&["Film.mp4.exe"], 2_000_000)]);
        let mut p = AddTorrentParams::new(TorrentSource::TorrentFile(bytes), "/dl");
        let h = hashes_of(&p).unwrap();
        checks.on_add(&mut p, &gui(true), |_| false);
        let id = TorrentId::from_raw(22);
        checks.on_alert(
            &Alert::TorrentAdded { id, info_hashes: h, name: "x".into() },
            &handle,
            || gui(true),
            false,
        );
        let r = checks.review(id, "Film").unwrap();
        assert!(r.files.is_empty() && r.files_text().is_empty() && !r.reasons.is_empty());
        let files = vec![entry("Film 2024 1080p WEB-DL/Film.mp4.exe", 2_000_000)];
        checks.on_alert(&Alert::FileList { id, files: files.into() }, &handle, || gui(true), false);
        let r = checks.review(id, "Film").unwrap();
        assert_eq!(r.files.len(), 1);
        assert_eq!(r.files[0].level, Some(Level::Hold));
        assert_eq!(r.more, 0);
    }

    /// A magnet that waited while the check was turned off is let go unchecked when its file
    /// list comes.
    #[test]
    fn a_magnet_waiting_when_the_check_is_turned_off_is_let_go() {
        let session = Session::start_mock(Default::default(), Default::default());
        let handle = session.handle();
        let h = InfoHashes::v1(Sha1Hash([6; 20]));
        let mut p = AddTorrentParams::new(
            TorrentSource::Magnet(format!("magnet:?xt=urn:btih:{}", h.key_hex())),
            "/dl",
        );
        let mut checks = Checks::new();
        checks.on_add(&mut p, &gui(true), |_| false);
        let id = TorrentId::from_raw(6);
        checks.on_alert(
            &Alert::TorrentAdded { id, info_hashes: h, name: "x".into() },
            &handle,
            || gui(true),
            false,
        );
        checks.on_alert(&Alert::MetadataReceived { id }, &handle, || gui(true), false);
        checks.on_alert(&status(id, h, Some(false)), &handle, || gui(true), false);
        let files = vec![entry("Film/Film.mkv", 2_000_000_000), entry("Film/Codec.exe", 1_000_000)];
        let out =
            checks.on_alert(&Alert::FileList { id, files: files.into() }, &handle, || gui(false), false);
        assert_eq!(out, [Outcome::Clean(id)]);
        assert!(!checks.keeps_upload_mode(id) && checks.level(id).is_none());
        let mut prefs = Prefs::default();
        assert!(checks.save(&mut prefs));
        assert_eq!(prefs.get(&format!("torrent.{}.fake", h.key_hex())), None);
    }
}
