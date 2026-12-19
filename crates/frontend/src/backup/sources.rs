//! Import Backup's sources besides a zip: a profile folder on this computer, read while
//! nothing runs there, above all the Microsoft Store copy's (D109). An MSIX package keeps the
//! folders it makes in AppData in a store of its own (`docs/work/msix.md`), which a copy
//! outside the Store cannot see at `%APPDATA%\Rookparcel`; it reads it where Windows keeps it.
//!
//! The folder becomes a [`Backup`] as an export would make it (passwords and keys included,
//! as nothing leaves the computer), then goes through the same checks as a zip
//! ([`read::from_files`]).

use std::path::{Path, PathBuf};

use rookparcel_core::library;

use super::export::{self, Options};
use super::report::Report;
use super::{Backup, Layout, read};
use crate::prefs::Prefs;

/// The Store package's Rookparcel folder under `local_app_data` (`%LOCALAPPDATA%`):
/// `Packages\<package family>\LocalCache\Roaming\Rookparcel`, holding a profile. The package
/// family name is the Store's, not in the source, so every package is looked at.
pub fn store_copy(local_app_data: &Path) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(local_app_data.join("Packages"))
        .ok()?
        .flatten()
        .map(|e| e.path().join("LocalCache").join("Roaming").join("Rookparcel"))
        .filter(|d| !store_profiles(d).is_empty())
        .collect();
    found.sort();
    found.into_iter().next()
}

/// The profiles in a Rookparcel folder of the Windows layout: the default one (`None`) when it
/// has settings, then the named ones.
pub fn store_profiles(root: &Path) -> Vec<Option<String>> {
    let mut out = Vec::new();
    if root.join("rookparcel.ini").is_file() {
        out.push(None);
    }
    out.extend(
        crate::profile::list(root)
            .into_iter()
            .filter(|n| crate::profile::within(root, Some(n)).join("rookparcel.ini").is_file())
            .map(Some),
    );
    out
}

/// Why a folder cannot be read.
#[derive(Debug)]
pub enum FolderError {
    /// A Rookparcel runs on it: close it first (it rewrites its files when it exits).
    InUse,
    /// The folder's files did not pass the checks, or could not be read.
    Refused(Report),
}

/// The profile in `layout` (not portable) as a backup made at `now` (Unix time), checked
/// as a zip is.
pub fn read_folder(layout: &Layout, store: bool, now: i64) -> Result<(Backup, Report), FolderError> {
    if layout.in_use() {
        return Err(FolderError::InUse);
    }
    let mut report = Report::default();
    // read here rather than by Prefs::load, which keeps a copy beside a damaged file: the
    // folder is only read
    let ini = layout.settings.join("rookparcel.ini");
    let text = std::fs::read(&ini).map_err(|e| e.to_string()).and_then(|bytes| {
        crate::prefs::decode_text(&bytes).ok_or_else(|| "not UTF-8 or UTF-16 text".to_owned())
    });
    let prefs = match text {
        Ok(t) => Prefs::from_text(&t),
        Err(e) => {
            report.error(super::SETTINGS, 0, "", &format!("{}: {e}", ini.display()));
            return Err(FolderError::Refused(report));
        }
    };
    let lib = match library::read(&layout.library, None) {
        Ok(l) => l,
        Err(e) => {
            report.error("library", 0, "", &format!("{}: {e}", layout.library.display()));
            return Err(FolderError::Refused(report));
        }
    };
    for p in &lib.problems {
        report.warning("library", 0, "", &format!("{p}: the latest changes of that torrent are not in it"));
    }
    let mut b = export::collect(layout, &prefs, lib, Options { secrets: true }, now);
    b.manifest.store = store;
    let files = export::zip_files(&b).into_iter().collect();
    let checked = read::from_files(files, &mut report);
    if report.is_ok() { Ok((checked, report)) } else { Err(FolderError::Refused(report)) }
}

/// The Store copy's profile `name` as a [`Layout`].
pub fn store_layout(root: &Path, name: Option<&str>) -> Layout {
    Layout::win32(crate::profile::within(root, name), None, name.map(str::to_owned))
}

