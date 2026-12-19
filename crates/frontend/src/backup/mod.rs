//! File > Export/Import (D109, `docs/work/backup.md`): a profile as an editable zip, and back.
//!
//! * [`export`]: a profile's settings, torrents and the few other files that are its own, as
//!   a [`Backup`], then as the zip.
//! * [`read`]: a zip as a [`Backup`], checked through and through first: any error refuses
//!   it with a [`Report`] naming the file and line, so the user (or an AI they paste it to)
//!   fixes the file rather than Rookparcel guessing.
//! * [`paths`]: the folders a backup's paths are in, and moving them to this computer's.
//! * [`restore`]: the three ways in: add the torrents, a new profile, or replace this
//!   profile (staged, then applied by [`restore::apply_pending`] at the next start).
//! * [`sources`]: the Microsoft Store copy's folder, for a copy outside the Store.
//! * [`guide`]: the wiki page that explains it all, in the user's language.
//! * [`wizard`]: the export dialog and the import wizard's pages and steps.
//!
//! Toolkit-free: each GUI draws the dialogs and calls [`wizard`].

pub mod export;
pub mod guide;
pub mod manifest;
pub mod paths;
pub mod read;
pub mod report;
pub mod restore;
pub mod sources;
pub mod wizard;

use std::collections::BTreeMap;
use std::path::PathBuf;

use rookparcel_core::library::{PrefLines, TorrentRecord};

pub use manifest::Manifest;
pub use report::Report;

/// The settings file's path in the zip.
pub const SETTINGS: &str = "settings/rookparcel.ini";
/// The manifest's path in the zip.
pub const MANIFEST: &str = "rookparcel-backup.ini";
/// The note on what is what.
pub const README: &str = "README.txt";
/// The folder of the torrents' records and `.torrent` files.
pub const TORRENTS: &str = "torrents/";

/// Which GUI a profile belongs to: each lays its folders out its own way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gui {
    /// One folder, the library in its `state` folder.
    Win32,
    /// The settings in the XDG config folder, the library in the XDG data folder.
    Gtk,
    /// One folder for both.
    Mac,
}

impl Gui {
    /// Its name in the manifest.
    pub fn id(self) -> &'static str {
        match self {
            Gui::Win32 => "win32",
            Gui::Gtk => "gtk",
            Gui::Mac => "mac",
        }
    }

    pub fn from_id(id: &str) -> Option<Gui> {
        [Gui::Win32, Gui::Gtk, Gui::Mac].into_iter().find(|g| g.id() == id)
    }
}

/// Where a profile's files are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub gui: Gui,
    /// The settings folder: `rookparcel.ini`, `rss.dat`, `remote.ini`, ...
    pub settings: PathBuf,
    /// The library folder: `resume.db`, `metadata.pack`, `stats.dat`, `usage.dat`, ...
    pub library: PathBuf,
    /// The portable folder, when the profile is portable.
    pub portable: Option<PathBuf>,
    /// The profile's name, `None` for the default one.
    pub profile: Option<String>,
}

impl Layout {
    /// The Windows GUI's layout for the settings folder `dir`: the library in `dir\state`.
    pub fn win32(dir: PathBuf, portable: Option<PathBuf>, profile: Option<String>) -> Layout {
        Layout { gui: Gui::Win32, library: dir.join("state"), settings: dir, portable, profile }
    }

    /// The folder of the profile's `rookparcel.lock` (one process per profile, D42): the
    /// Windows GUI's settings folder, the others' library folder.
    pub fn lock_dir(&self) -> &std::path::Path {
        match self.gui {
            Gui::Win32 => &self.settings,
            Gui::Gtk | Gui::Mac => &self.library,
        }
    }

    /// Whether a running Rookparcel holds the profile.
    pub fn in_use(&self) -> bool {
        use rookparcel_core::util::lockfile;
        lockfile::is_held(&self.lock_dir().join(lockfile::FILE_NAME))
    }

    /// The GTK or Mac GUI's layout from its [`crate::app::Dirs`].
    pub fn from_dirs(
        gui: Gui,
        dirs: &crate::app::Dirs,
        portable: Option<PathBuf>,
        profile: Option<String>,
    ) -> Layout {
        Layout { gui, settings: dirs.config.clone(), library: dirs.data.clone(), portable, profile }
    }
}

/// One torrent of a backup.
#[derive(Clone, Debug)]
pub struct BackupTorrent {
    pub record: TorrentRecord,
    /// The frontend's `torrent.<key>.<suffix>` values, by suffix.
    pub prefs: PrefLines,
    /// The info dictionary; `None` for a magnet still waiting for it.
    pub info: Option<Vec<u8>>,
    /// v2 piece layers.
    pub layers: Option<Vec<u8>>,
}

impl BackupTorrent {
    pub fn key(&self) -> String {
        self.record.key()
    }

    /// The name to show: the record's, else the key.
    pub fn name(&self) -> String {
        match self.record.name() {
            "" => self.key(),
            n => n.to_owned(),
        }
    }
}

/// A profile as a backup holds it, in memory.
#[derive(Clone, Debug, Default)]
pub struct Backup {
    pub manifest: Manifest,
    /// `rookparcel.ini`'s values without the `torrent.<key>.*` ones (they are in
    /// [`BackupTorrent::prefs`]), secrets plain.
    pub settings: Vec<(String, String)>,
    /// The other files by their path in the zip (`settings/rss.dat`, `library/stats.dat`).
    pub files: BTreeMap<String, Vec<u8>>,
    pub torrents: Vec<BackupTorrent>,
}

impl Backup {
    /// A setting's value.
    pub fn setting(&self, key: &str) -> Option<&str> {
        self.settings.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }
}

/// `torrent.<key>.<suffix>`: the key and the suffix of a per-torrent setting.
pub fn torrent_pref(key: &str) -> Option<(&str, &str)> {
    let rest = key.strip_prefix("torrent.")?;
    let (hash, suffix) = rest.split_once('.')?;
    let hex = hash.len() == 40 || hash.len() == 64;
    (hex && hash.bytes().all(|c| c.is_ascii_hexdigit()) && !suffix.is_empty()).then_some((hash, suffix))
}

#[cfg(test)]
pub(crate) mod tests;
