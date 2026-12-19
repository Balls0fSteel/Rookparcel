//! Import Backup's last step, the three ways in (D109):
//!
//! * [`add_torrents`]: the backup's torrents join this list, as File > Import's do; nothing
//!   else changes.
//! * [`into_new_profile`]: a new profile made from the backup, started next.
//! * [`stage`] then [`apply_pending`]: this profile replaced. The new files are written beside
//!   the live ones (`.restore-pending`, with a journal), the program restarts with
//!   [`AFTER_RESTORE`], and the next start moves the live files to `before-restore-<time>` and
//!   the new ones into place before it reads anything. The journal says how far that got, so a
//!   crash or power loss halfway resumes at the next start instead of leaving a mix.
//!
//! Each torrent is distrusted as File > Import's are (D36): its pieces are dropped, so the
//! engine checks the files, and renamed files stay inside the save folder. Paths are moved to
//! this computer's first ([`super::paths::apply`]).

use std::path::{Path, PathBuf};

use rookparcel_core::library::{self, LibraryTorrent};
use rookparcel_core::util::private_file;
use rookparcel_core::{AddTorrentParams, TorrentFlags, TorrentSource};

use super::{Backup, BackupTorrent, Layout};
use crate::prefs::Prefs;

/// The switch the program restarts with after [`stage`]: wait for the old process to let go
/// of the profile (rather than hand the start to it), then [`apply_pending`].
pub const AFTER_RESTORE: &str = "--after-restore";
/// The staging folder, in each of the profile's folders.
pub const PENDING: &str = ".restore-pending";
/// The journal, in the settings folder's [`PENDING`].
pub const JOURNAL: &str = "journal.ini";
/// The folder the replaced files go to: `before-restore-<YYYY-MM-DD_HHMMSS>`.
pub const BEFORE_PREFIX: &str = "before-restore-";

/// What a restore replaces in the settings folder (`webui/themes` is a folder inside one).
const SETTINGS_NAMES: &[&str] =
    &["rookparcel.ini", "rss.dat", "remote.ini", "ipfilter.dat", "remote", "webui/themes"];
/// ... and in the library folder.
const LIBRARY_NAMES: &[&str] = &[
    "resume.db",
    "resume.log",
    "metadata.pack",
    "resume.db.tmp",
    "metadata.pack.tmp",
    "stats.dat",
    "usage.dat",
];

/// The torrent as it may be restored ([`rookparcel_core::library::TorrentRecord::distrust`]).
fn distrusted(t: &BackupTorrent) -> BackupTorrent {
    let mut t = t.clone();
    t.record.distrust();
    t
}

/// What [`add_torrents`] gives: add `add` (after saving the preferences), log `log`.
#[derive(Debug, Default)]
pub struct Added {
    pub add: Vec<AddTorrentParams>,
    /// The torrents left out (already in the list), by name.
    pub skipped: Vec<String>,
    /// The torrents added, by name, in order.
    pub names: Vec<String>,
}

/// The backup's torrents not yet in the list (`known` tells by key), with their own values
/// (label, tags, seeding goal, ...) written to `prefs`; the caller saves `prefs` and adds
/// [`Added::add`]. A magnet still waiting for its metadata is added by its info-hash.
pub fn add_torrents(b: &Backup, prefs: &mut Prefs, known: impl Fn(&str) -> bool) -> Added {
    let mut out = Added::default();
    let mut seen = std::collections::HashSet::new();
    for t in &b.torrents {
        let key = t.key();
        if known(&key) || !seen.insert(key.clone()) {
            out.skipped.push(t.name());
            continue;
        }
        let t = distrusted(t);
        let mut params = match &t.info {
            Some(info) => {
                AddTorrentParams::new(TorrentSource::Resume(t.record.to_resume(info)), t.record.save_path())
            }
            None => t.record.magnet_params(),
        };
        params.flags.insert(TorrentFlags::DUPLICATE_IS_ERROR);
        write_prefs(prefs, &key, &t.prefs);
        out.names.push(t.name());
        out.add.push(params);
    }
    out
}

/// A torrent's own values into `prefs` (`torrent.<key>.<suffix>`); its tags made known.
fn write_prefs(prefs: &mut Prefs, key: &str, values: &[(String, String)]) {
    for (suffix, value) in values {
        if suffix == "tags" {
            crate::tags::learn(prefs, &crate::tags::parse_list(value));
        }
        prefs.set(&format!("torrent.{key}.{suffix}"), value);
    }
}

/// Whether `layout` already holds a profile (its settings or its library: the store writes
/// `resume.db` only when it compacts its journal).
pub fn exists(layout: &Layout) -> bool {
    layout.settings.join("rookparcel.ini").exists()
        || ["resume.db", "resume.log", "metadata.pack"].iter().any(|f| layout.library.join(f).exists())
}

/// Writes the backup as a new profile in `layout`'s folders, which must not hold one.
pub fn into_new_profile(b: &Backup, layout: &Layout) -> Result<(), String> {
    if exists(layout) {
        return Err(format!("{} already holds a profile", layout.settings.display()));
    }
    write_profile(b, &layout.settings, &layout.library, layout.portable.as_deref())
}

/// The backup's files in `settings` and `library` (created; `library` may be `settings`),
/// paths below `portable` written relative to it as a portable profile's are.
pub fn write_profile(
    b: &Backup,
    settings: &Path,
    library: &Path,
    portable: Option<&Path>,
) -> Result<(), String> {
    let err = |what: &Path, e: &dyn std::fmt::Display| format!("{}: {e}", what.display());
    private_file::create_dir_all(settings).map_err(|e| err(settings, &e))?;
    private_file::create_dir_all(library).map_err(|e| err(library, &e))?;
    // the settings through Prefs, which seals the secrets on Windows
    let ini = settings.join("rookparcel.ini");
    let mut prefs = Prefs::load_in(&ini, portable);
    for (k, v) in &b.settings {
        prefs.set(k, v);
    }
    for t in &b.torrents {
        for (suffix, value) in &t.prefs {
            prefs.set(&format!("torrent.{}.{suffix}", t.key()), value);
        }
    }
    prefs.save().map_err(|e| err(&ini, &e))?;
    for (path, data) in &b.files {
        let (dir, rest) = match path.split_once('/') {
            Some(("settings", rest)) => (settings, rest),
            Some(("library", rest)) => (library, rest),
            _ => continue,
        };
        let target = rest.split('/').fold(dir.to_path_buf(), |p, c| p.join(c));
        if let Some(parent) = target.parent() {
            private_file::create_dir_all(parent).map_err(|e| err(parent, &e))?;
        }
        if rest.ends_with("rookparcel.ini") {
            // a remote window's settings: sealed as this window's are
            let mut p = Prefs::load_in(&target, None);
            for (k, v) in Prefs::from_text(&String::from_utf8_lossy(data)).entries() {
                p.set(k, v);
            }
            p.save().map_err(|e| err(&target, &e))?;
        } else {
            private_file::write(&target, data).map_err(|e| err(&target, &e))?;
        }
    }
    let torrents: Vec<LibraryTorrent> = b
        .torrents
        .iter()
        .map(|t| {
            let t = distrusted(t);
            LibraryTorrent { key: t.key(), record: t.record, info: t.info, layers: t.layers }
        })
        .collect();
    library::write(library, portable, &torrents).map_err(|e| err(library, &e))
}

/// The staging folders of `layout`: the settings folder's and the library folder's (one when
/// they are the same folder).
fn pending_dirs(layout: &Layout) -> (PathBuf, PathBuf) {
    (layout.settings.join(PENDING), layout.library.join(PENDING))
}

/// The journal's values.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Journal {
    /// `staged`, `old` (moving the live files away), `new` (moving the staged ones in).
    phase: String,
    /// The [`BEFORE_PREFIX`] folder's name.
    before: String,
}

fn read_journal(path: &Path) -> Option<Journal> {
    let text = std::fs::read_to_string(path).ok()?;
    let get = |k: &str| text.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix('=').map(str::trim));
    let phase = get("phase")?.to_owned();
    let before = get("before")?.to_owned();
    let valid = before.starts_with(BEFORE_PREFIX) && !before.contains(['/', '\\']) && !before.contains("..");
    (valid && ["staged", "old", "new"].contains(&phase.as_str())).then_some(Journal { phase, before })
}

fn write_journal(path: &Path, j: &Journal) -> std::io::Result<()> {
    let text = format!(
        "# Rookparcel: a restore in progress (File > Export/Import). Leave this folder alone.\nphase={}\nbefore={}\n",
        j.phase, j.before
    );
    private_file::write(path, text.as_bytes())
}

/// Stages the backup to replace the profile in `layout` at the next start; `stamp` names the
/// folder the replaced files go to (`2026-12-19_101500`). The caller then quits and starts the
/// program again with [`AFTER_RESTORE`]. A staging left from before is replaced; one already
/// being applied is refused.
pub fn stage(b: &Backup, layout: &Layout, stamp: &str) -> Result<(), String> {
    let (settings, library) = pending_dirs(layout);
    let journal = settings.join(JOURNAL);
    if read_journal(&journal).is_some_and(|j| j.phase != "staged") {
        return Err("a restore is halfway done: start Rookparcel again to finish it".to_owned());
    }
    for d in [&settings, &library] {
        if d.exists() {
            std::fs::remove_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
    }
    let staged = write_profile(b, &settings, &library, layout.portable.as_deref()).and_then(|()| {
        let j = Journal { phase: "staged".to_owned(), before: format!("{BEFORE_PREFIX}{stamp}") };
        write_journal(&journal, &j).map_err(|e| format!("{}: {e}", journal.display()))
    });
    if staged.is_err() {
        // a full disk: nothing of the profile was touched
        let _ = std::fs::remove_dir_all(&settings);
        let _ = std::fs::remove_dir_all(&library);
    }
    staged
}

/// Whether a staged restore waits for the next start.
pub fn is_pending(layout: &Layout) -> bool {
    read_journal(&pending_dirs(layout).0.join(JOURNAL)).is_some()
}

/// Drops a staged restore that was not applied yet (the user changed their mind before the
/// restart, or the restart failed).
pub fn cancel(layout: &Layout) -> Result<(), String> {
    let (settings, library) = pending_dirs(layout);
    if read_journal(&settings.join(JOURNAL)).is_some_and(|j| j.phase != "staged") {
        return Err("a restore is halfway done: start Rookparcel again to finish it".to_owned());
    }
    for d in [&settings, &library] {
        if d.exists() {
            std::fs::remove_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
    }
    Ok(())
}

/// At start, with the profile's lock held and before its files are read: applies a staged
/// restore. `Ok(Some(folder))` names where the replaced files went (in the settings folder);
/// `Ok(None)` when there was none. A staging folder without a journal (a staging that did not
/// finish) is removed.
pub fn apply_pending(layout: &Layout) -> Result<Option<PathBuf>, String> {
    let (settings_p, library_p) = pending_dirs(layout);
    let journal_path = settings_p.join(JOURNAL);
    let Some(mut j) = read_journal(&journal_path) else {
        for d in [&settings_p, &library_p] {
            if d.is_dir() {
                let _ = std::fs::remove_dir_all(d);
            }
        }
        return Ok(None);
    };
    let same = layout.settings == layout.library;
    let mut parts: Vec<(&Path, &Path, Vec<&str>)> =
        vec![(&layout.settings, &settings_p, SETTINGS_NAMES.to_vec())];
    if same {
        parts[0].2.extend_from_slice(LIBRARY_NAMES);
    } else {
        parts.push((&layout.library, &library_p, LIBRARY_NAMES.to_vec()));
    }
    let io = |what: &Path, e: std::io::Error| format!("{}: {e}", what.display());
    let set_phase = |j: &mut Journal, phase: &str| {
        j.phase = phase.to_owned();
        write_journal(&journal_path, j).map_err(|e| io(&journal_path, e))
    };
    if j.phase == "staged" {
        set_phase(&mut j, "old")?;
    }
    if j.phase == "old" {
        for (live, _, names) in &parts {
            let before = live.join(&j.before);
            for name in names {
                move_one(&live.join(name), &before.join(name)).map_err(|e| io(&live.join(name), e))?;
            }
        }
        set_phase(&mut j, "new")?;
    }
    for (live, pending, names) in &parts {
        let before = live.join(&j.before);
        for name in names {
            let (from, to) = (pending.join(name), live.join(name));
            if !from.exists() {
                continue;
            }
            // something made in between: it goes with the replaced files
            move_one(&to, &before.join(name)).map_err(|e| io(&to, e))?;
            move_one(&from, &to).map_err(|e| io(&from, e))?;
        }
    }
    for d in [&library_p, &settings_p] {
        if d.is_dir() {
            std::fs::remove_dir_all(d).map_err(|e| io(d, e))?;
        }
    }
    Ok(Some(layout.settings.join(&j.before)))
}

/// Moves `from` to `to` (making `to`'s folder) when `from` is there and `to` is not.
fn move_one(from: &Path, to: &Path) -> std::io::Result<()> {
    if std::fs::symlink_metadata(from).is_err() || std::fs::symlink_metadata(to).is_ok() {
        return Ok(());
    }
    if let Some(parent) = to.parent() {
        private_file::create_dir_all(parent)?;
    }
    std::fs::rename(from, to)
}
