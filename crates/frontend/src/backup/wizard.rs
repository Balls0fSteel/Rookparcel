//! The Export Backup dialog and the Import Backup wizard, the same in every GUI (D109): their
//! choices, texts and steps. Each GUI draws the pages and calls these in order:
//!
//! * Export: the engine writes every torrent's state (`SessionHandle::save_resume_data`,
//!   then `Alert::ResumeDataSaved`), the GUI saves its settings, then [`export_zip`] and
//!   [`save_zip`] with the file the user picked ([`zip_name`] proposes one).
//! * Import: [`sources`] for the first page (a [`Source::guide`] page for the two that
//!   explain how to export first); [`open_zip`] or [`open_store`]; a refusal shows its
//!   report with Copy Report and stops; [`Opened::warnings`] and [`Opened::about`] on the next
//!   page; [`path_rows`] and [`check_paths`] when [`needs_paths`]; then the [`Target`], its
//!   [`confirm`] question, and [`add`], [`new_profile`] or [`replace`] (then the GUI quits and
//!   starts again with [`super::restore::AFTER_RESTORE`]; the next start calls [`after_start`]).

use std::path::Path;

use rookparcel_core::AddTorrentParams;
use rookparcel_core::library;

use super::paths::{self, Root};
use super::report::Report;
use super::restore::{self, Added};
use super::{Backup, Layout, export, read, sources};
use crate::prefs::Prefs;
use crate::tr;

/// The largest zip Import Backup opens, as the zip reader's own total.
const MAX_ZIP: u64 = 4 << 30;

/// The folders shown under the confirm question, at most.
const MAX_FOLDERS_SHOWN: usize = 12;

/// The export's zip: this profile's files and `prefs` (as the GUI holds them) at `now` (Unix
/// time), and how many torrents are in it.
pub fn export_zip(
    layout: &Layout,
    prefs: &Prefs,
    secrets: bool,
    now: i64,
) -> Result<(Vec<u8>, usize), String> {
    let lib = library::read(&layout.library, layout.portable.as_deref())
        .map_err(|e| tr!(BackupExportFailed, error = format!("{}: {e}", layout.library.display())))?;
    let b = export::collect(layout, prefs, lib, export::Options { secrets }, now);
    let zip = export::to_zip(&b).map_err(|e| tr!(BackupExportFailed, error = e))?;
    Ok((zip, b.torrents.len()))
}

/// Writes the zip where the user chose (readable by its owner only on Unix: it may hold
/// passwords), and the text that says so.
pub fn save_zip(path: &Path, zip: &[u8], count: usize) -> Result<String, String> {
    rookparcel_core::util::private_file::write(path, zip)
        .map_err(|e| tr!(BackupExportFailed, error = format!("{}: {e}", path.display())))?;
    Ok(tr!(BackupExportDone, count = count, path = path.display()))
}

/// The zip's proposed name at `now` (local date).
pub fn zip_name(profile: Option<&str>, now: i64) -> String {
    let day = crate::fmt::date_time(now);
    let ymd = |r: std::ops::Range<usize>| day.get(r).and_then(|s| s.parse().ok()).unwrap_or(1);
    export::file_name(profile, (ymd(0..4) as i32, ymd(5..7), ymd(8..10)))
}

/// Where a backup comes from: the first page's choices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    File,
    /// The Store version's files on this computer (outside the Store version).
    StoreCopy,
    /// The regular version, from the Store version: a guide page, then a file.
    Regular,
    /// Another computer or system: a guide page, then a file.
    Elsewhere,
}

impl Source {
    pub fn text(self) -> &'static str {
        match self {
            Source::File => tr!(ImportSourceFile),
            Source::StoreCopy => tr!(ImportSourceStore),
            Source::Regular => tr!(ImportSourceRegular),
            Source::Elsewhere => tr!(ImportSourceElsewhere),
        }
    }

    /// The smaller text under the choice.
    pub fn note(self) -> Option<&'static str> {
        match self {
            Source::File => Some(tr!(ImportSourceFileNote)),
            Source::StoreCopy => Some(tr!(ImportSourceStoreNote)),
            Source::Regular | Source::Elsewhere => None,
        }
    }

    /// The page explaining how to export first, for the choices that have one; it has
    /// Choose the Backup and, while [`super::guide::url`] is known, More Help.
    pub fn guide(self) -> Option<&'static str> {
        match self {
            Source::Regular => Some(tr!(ImportGuideRegular)),
            Source::Elsewhere => Some(tr!(ImportGuideElsewhere)),
            Source::File | Source::StoreCopy => None,
        }
    }
}

/// The first page's choices: in the Store version (`store_build`), the regular version's way;
/// elsewhere the Store copy's folders when they are there.
pub fn sources(store_build: bool, store_copy: bool) -> Vec<Source> {
    let mut out = vec![Source::File];
    if store_build {
        out.push(Source::Regular);
    } else if store_copy {
        out.push(Source::StoreCopy);
    }
    out.push(Source::Elsewhere);
    out
}

/// A backup read and checked, ready for the next pages.
#[derive(Debug)]
pub struct Opened {
    pub backup: Backup,
    pub report: Report,
}

/// Why a backup is not imported.
#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The report, with `ImportRefused` above it: shown with Copy Report.
    Report(String),
    /// A message to show (the Store version runs, the file cannot be opened).
    Message(String),
}

/// Reads the zip at `path`.
pub fn open_zip(path: &Path) -> Result<Opened, Refusal> {
    let failed = |e: &dyn std::fmt::Display| {
        Refusal::Message(tr!(ImportBackupFailed, error = format!("{}: {e}", path.display())))
    };
    match std::fs::metadata(path) {
        Ok(m) if m.len() > MAX_ZIP => return Err(failed(&"larger than 4 GiB")),
        Ok(_) => {}
        Err(e) => return Err(failed(&e)),
    }
    let bytes = std::fs::read(path).map_err(|e| failed(&e))?;
    match read::from_zip(&bytes) {
        Ok((backup, report)) => Ok(Opened { backup, report }),
        Err(report) => Err(Refusal::Report(report.text(tr!(ImportRefused)))),
    }
}

/// Reads the Store version's profile in `layout` at `now`.
pub fn open_store(layout: &Layout, now: i64) -> Result<Opened, Refusal> {
    match sources::read_folder(layout, true, now) {
        Ok((backup, report)) => Ok(Opened { backup, report }),
        Err(sources::FolderError::InUse) => Err(Refusal::Message(tr!(ImportStoreRunning).to_owned())),
        Err(sources::FolderError::Refused(report)) => Err(Refusal::Report(report.text(tr!(ImportRefused)))),
    }
}

impl Opened {
    /// The warnings to accept, with `ImportWarnings` above them; `None` without any.
    pub fn warnings(&self) -> Option<String> {
        (!self.report.warnings.is_empty()).then(|| self.report.text(tr!(ImportWarnings)))
    }

    /// What the backup is: its version, system, date, torrents and profile.
    pub fn about(&self) -> String {
        let m = &self.backup.manifest;
        let os = match m.os.as_str() {
            "windows" => "Windows",
            "linux" => "Linux",
            "macos" => "macOS",
            "freebsd" => "FreeBSD",
            other => other,
        };
        let mut s = tr!(
            ImportAbout,
            version = m.app,
            os = os,
            date = crate::fmt::date_time(m.created),
            count = self.backup.torrents.len()
        );
        if m.store {
            s.push(' ');
            s.push_str(tr!(ImportAboutStore));
        }
        if !m.profile.is_empty() {
            s.push(' ');
            s.push_str(&tr!(ImportAboutProfile, name = m.profile));
        }
        s
    }

    /// The backup's folders, for a computer running Windows when `windows`.
    pub fn roots(&self, windows: bool) -> Vec<Root> {
        paths::roots(&self.backup, windows)
    }
}

/// Whether the folders page is needed: a folder of the other system, or one not here.
pub fn needs_paths(roots: &[Root]) -> bool {
    roots.iter().any(|r| r.foreign || r.missing)
}

/// One row of the folders page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathRow {
    pub from: String,
    pub uses: usize,
    /// The folder to start with: the same one when it may be kept, else empty.
    pub to: String,
    /// `ImportPathsAbsent` for a folder of this system that is not there now.
    pub note: Option<&'static str>,
}

pub fn path_rows(roots: &[Root]) -> Vec<PathRow> {
    roots
        .iter()
        .map(|r| PathRow {
            from: r.from.clone(),
            uses: r.uses,
            to: r.proposed.clone().unwrap_or_default(),
            note: (r.missing && !r.foreign).then(|| tr!(ImportPathsAbsent)),
        })
        .collect()
}

/// The folders page's answers (`to`, one per root, as typed) as the mapping for
/// [`paths::apply`]: a folder of the other system needs one, every answer is a full path of
/// this one (`windows`). `Err` is the message for the first row to fix.
pub fn check_paths(roots: &[Root], to: &[String], windows: bool) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    for (r, t) in roots.iter().zip(to.iter().map(|t| t.trim())) {
        if t.is_empty() {
            if r.foreign {
                return Err(tr!(ImportPathsNeeded, folder = r.from));
            }
            continue;
        }
        let full = if windows { paths::is_windows_path(t) } else { t.starts_with('/') };
        if !full {
            return Err(tr!(ImportPathsNotFull, folder = t));
        }
        out.push((r.from.clone(), t.to_owned()));
    }
    Ok(out)
}

/// How the backup goes in (the last page).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// Its torrents into this list.
    Add,
    /// A new profile of this name (as [`check_profile_name`] gave it).
    NewProfile(String),
    /// This profile replaced.
    Replace,
}

/// A new profile's name as typed: valid, and not one that is there already (`exists`, by
/// name; the default one's name is taken).
pub fn check_profile_name(typed: &str, exists: impl Fn(&str) -> bool) -> Result<String, String> {
    let name = crate::profile::validate(typed.trim()).map_err(|e| tr!(ProfileBadName, name = e.given()))?;
    if name == crate::profile::DEFAULT_NAME || exists(&name) {
        return Err(tr!(ImportProfileExists, name = name));
    }
    Ok(name)
}

/// The question before the import, with the save folders the torrents expect their files in;
/// `known` tells the torrents in the list (left out by [`Target::Add`]).
pub fn confirm(b: &Backup, target: &Target, known: impl Fn(&str) -> bool) -> String {
    let torrents: Vec<_> = b.torrents.iter().filter(|t| *target != Target::Add || !known(&t.key())).collect();
    let mut text = match target {
        Target::Add => tr!(ImportConfirmAdd, count = torrents.len()),
        Target::NewProfile(name) => tr!(ImportConfirmNew, name = name),
        Target::Replace => tr!(ImportConfirmReplace).to_owned(),
    };
    let folders: std::collections::BTreeSet<&str> = torrents.iter().map(|t| t.record.save_path()).collect();
    if !folders.is_empty() {
        text.push_str("\n\n");
        text.push_str(tr!(ImportChecked));
        for f in folders.iter().take(MAX_FOLDERS_SHOWN) {
            text.push('\n');
            text.push_str(f);
        }
        if folders.len() > MAX_FOLDERS_SHOWN {
            text.push_str(&format!("\n… (+{})", folders.len() - MAX_FOLDERS_SHOWN));
        }
    }
    text
}

/// What [`add`] gives the GUI: save `prefs`, add `add`, write `log` to the Logger, show
/// `summary`.
#[derive(Debug)]
pub struct AddDone {
    pub add: Vec<AddTorrentParams>,
    pub log: Vec<String>,
    pub summary: String,
}

/// [`Target::Add`]: the torrents not in the list, their values written to `prefs`.
pub fn add(b: &Backup, prefs: &mut Prefs, known: impl Fn(&str) -> bool) -> AddDone {
    let Added { add, skipped, names } = restore::add_torrents(b, prefs, known);
    let mut log: Vec<String> = names.iter().map(|n| tr!(LogImportedBackup, name = n)).collect();
    log.extend(skipped.iter().map(|n| tr!(LogImportSkippedBackup, name = n)));
    let mut summary = tr!(ImportBackupDone, added = add.len());
    if !skipped.is_empty() {
        summary = format!("{summary} {}", tr!(ImportLeftOut, skipped = skipped.len()));
    }
    AddDone { add, log, summary }
}

/// [`Target::NewProfile`]: the profile made in `layout` (the GUI's folders for that name);
/// the GUI starts it next. The text to show.
pub fn new_profile(b: &Backup, layout: &Layout) -> Result<String, String> {
    restore::into_new_profile(b, layout).map_err(|e| tr!(ImportBackupFailed, error = e))?;
    Ok(tr!(ImportNewDone, name = layout.profile.as_deref().unwrap_or(crate::profile::DEFAULT_NAME)))
}

/// [`Target::Replace`] for this profile (`layout`) at `now`: staged; the GUI quits and starts
/// again with [`restore::AFTER_RESTORE`].
pub fn replace(b: &Backup, layout: &Layout, now: i64) -> Result<(), String> {
    restore::stage(b, layout, &stamp(now)).map_err(|e| tr!(ImportBackupFailed, error = e))
}

/// `2026-12-19_101500` (local time): the replaced files' folder's name.
pub fn stamp(now: i64) -> String {
    crate::fmt::date_time(now).replace(' ', "_").replace(':', "")
}

/// At start, with the profile's lock held and before anything reads its files: applies a
/// staged Replace. `Some(Ok(text))` for the Logger, `Some(Err(text))` to show before quitting
/// (the next start tries again), `None` when there was none.
pub fn after_start(layout: &Layout) -> Option<Result<String, String>> {
    match restore::apply_pending(layout) {
        Ok(None) => None,
        Ok(Some(folder)) => {
            // GTK keeps its settings and library apart: the library's old files have a folder of
            // their own (Windows' is in the settings folder's `state`, already inside it)
            let mut folders = vec![folder.display().to_string()];
            let twin = folder.file_name().map(|n| layout.library.join(n));
            if let Some(t) = twin.filter(|t| !t.starts_with(&layout.settings) && t.is_dir()) {
                folders.push(t.display().to_string());
            }
            Some(Ok(tr!(RestoreDone, folder = folders.join(", "))))
        }
        Err(e) => Some(Err(tr!(RestoreFailed, error = e))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_per_build() {
        assert_eq!(sources(false, false), [Source::File, Source::Elsewhere]);
        assert_eq!(sources(false, true), [Source::File, Source::StoreCopy, Source::Elsewhere]);
        assert_eq!(sources(true, true), [Source::File, Source::Regular, Source::Elsewhere]);
        assert!(Source::Regular.guide().is_some() && Source::File.guide().is_none());
    }

    #[test]
    fn folders_page_answers() {
        let roots = vec![
            Root { from: r"C:\Users\u".into(), uses: 3, foreign: true, missing: true, proposed: None },
            Root {
                from: "/Volumes/Big".into(),
                uses: 1,
                foreign: false,
                missing: true,
                proposed: Some("/Volumes/Big".into()),
            },
        ];
        assert!(needs_paths(&roots));
        let rows = path_rows(&roots);
        assert_eq!(rows[0].to, "");
        assert_eq!(rows[1].to, "/Volumes/Big");
        assert!(rows[1].note.is_some() && rows[0].note.is_none());
        assert!(check_paths(&roots, &["".into(), "".into()], false).unwrap_err().contains(r"C:\Users\u"));
        assert!(check_paths(&roots, &["home/u".into(), "".into()], false).is_err());
        assert_eq!(
            check_paths(&roots, &[" /home/u ".into(), "".into()], false).unwrap(),
            [(r"C:\Users\u".to_owned(), "/home/u".to_owned())]
        );
    }

    #[test]
    fn profile_names() {
        assert_eq!(check_profile_name(" Work ", |_| false).unwrap(), "work");
        assert!(check_profile_name("work", |n| n == "work").is_err());
        assert!(check_profile_name("default", |_| false).is_err());
        assert!(check_profile_name("no spaces", |_| false).is_err());
    }

    #[test]
    fn stamps_and_names() {
        crate::fmt::with_utc_offset(Some(0), || {
            assert_eq!(stamp(1_797_000_000), "2026-12-11_144000");
            assert_eq!(zip_name(Some("work"), 1_797_000_000), "Rookparcel-backup-work-2026-12-11.zip");
            assert_eq!(zip_name(None, 1_797_000_000), "Rookparcel-backup-2026-12-11.zip");
        });
    }
}
