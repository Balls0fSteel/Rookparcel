//! `rookparcel-backup.ini`: what a backup is and where it came from ([`Manifest`]).

use std::collections::BTreeMap;

use super::report::Report;
use super::{Gui, MANIFEST};

/// The format's name, the manifest's `format`.
pub const FORMAT: &str = "rookparcel-backup";
/// The format version this build writes and reads; a higher one is refused.
pub const VERSION: u32 = 1;

/// The manifest's values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    pub version: u32,
    /// The Rookparcel version that made it.
    pub app: String,
    /// `std::env::consts::OS` of the computer that made it: `windows`, `linux`, `macos`, ...
    pub os: String,
    pub gui: Option<Gui>,
    /// Made by the Microsoft Store copy.
    pub store: bool,
    /// The profile's name, empty for the default one.
    pub profile: String,
    /// The portable folder it was in, when portable: its paths start with it.
    pub portable_root: Option<String>,
    /// Unix time.
    pub created: i64,
    pub secrets: bool,
    pub torrents: usize,
    /// Each file's SHA-256 (hex) at export, by path: a mismatch only says it was edited.
    pub sha256: BTreeMap<String, String>,
}

impl Default for Manifest {
    fn default() -> Manifest {
        Manifest {
            version: VERSION,
            app: rookparcel_core::VERSION.to_owned(),
            os: std::env::consts::OS.to_owned(),
            gui: None,
            store: crate::STORE,
            profile: String::new(),
            portable_root: None,
            created: 0,
            secrets: false,
            torrents: 0,
            sha256: BTreeMap::new(),
        }
    }
}

impl Manifest {
    /// Whether the backup came from Windows (its paths are Windows paths).
    pub fn from_windows(&self) -> bool {
        self.os == "windows"
    }

    pub fn to_text(&self) -> String {
        let mut s =
            String::from("# Rookparcel backup: what this zip is (README.txt says what each file holds)\n");
        let mut line = |k: &str, v: &str| s.push_str(&format!("{k}={v}\n"));
        line("format", FORMAT);
        line("version", &self.version.to_string());
        line("app", &self.app);
        line("os", &self.os);
        line("gui", self.gui.map_or("", Gui::id));
        line("store", if self.store { "1" } else { "0" });
        line("profile", &self.profile);
        if let Some(r) = &self.portable_root {
            line("portable_root", r);
        }
        line("created", &self.created.to_string());
        line("secrets", if self.secrets { "1" } else { "0" });
        line("torrents", &self.torrents.to_string());
        for (path, hash) in &self.sha256 {
            line(&format!("sha256.{path}"), hash);
        }
        s
    }

    /// Reads the manifest's text; problems go to `report` (an error refuses the backup).
    pub fn parse(text: &str, report: &mut Report) -> Manifest {
        let mut m = Manifest { app: String::new(), os: String::new(), store: false, ..Manifest::default() };
        let mut format = None;
        let mut version = None;
        for (n, raw) in text.strip_prefix('\u{feff}').unwrap_or(text).split('\n').enumerate() {
            let line = raw.strip_suffix('\r').unwrap_or(raw);
            if line.trim().is_empty() || line.trim_start().starts_with('#') {
                continue;
            }
            let mut bad = |msg: &str| report.error(MANIFEST, n + 1, line, msg);
            let Some((k, v)) = line.split_once('=') else {
                bad("not a key=value line");
                continue;
            };
            let (k, v) = (k.trim(), v.trim());
            let flag = |v: &str| match v {
                "0" => Some(false),
                "1" => Some(true),
                _ => None,
            };
            match k {
                "format" => format = Some(v.to_owned()),
                "version" => match v.parse() {
                    Ok(x) => version = Some(x),
                    Err(_) => bad("the version is a whole number"),
                },
                "app" => m.app = v.to_owned(),
                "os" => m.os = v.to_owned(),
                "gui" => match Gui::from_id(v) {
                    Some(g) => m.gui = Some(g),
                    None if v.is_empty() => {}
                    None => bad("gui is win32, gtk or mac"),
                },
                "store" => match flag(v) {
                    Some(f) => m.store = f,
                    None => bad("store is 0 or 1"),
                },
                "profile" => m.profile = v.to_owned(),
                "portable_root" => m.portable_root = (!v.is_empty()).then(|| v.to_owned()),
                "created" => match v.parse() {
                    Ok(x) => m.created = x,
                    Err(_) => bad("created is a Unix time"),
                },
                "secrets" => match flag(v) {
                    Some(f) => m.secrets = f,
                    None => bad("secrets is 0 or 1"),
                },
                "torrents" => match v.parse() {
                    Ok(x) => m.torrents = x,
                    Err(_) => bad("torrents is a whole number"),
                },
                _ => match k.strip_prefix("sha256.") {
                    Some(path) if v.len() == 64 && v.bytes().all(|c| c.is_ascii_hexdigit()) => {
                        m.sha256.insert(path.to_owned(), v.to_ascii_lowercase());
                    }
                    Some(_) => bad("a sha256 line holds 64 hexadecimal digits"),
                    // a later version's addition: harmless
                    None => report.warning(MANIFEST, n + 1, line, "unknown key, ignored"),
                },
            }
        }
        match format.as_deref() {
            Some(FORMAT) => {}
            Some(_) => report.error(
                MANIFEST,
                0,
                "",
                "format is not rookparcel-backup: this is not a Rookparcel backup",
            ),
            None => report.error(MANIFEST, 0, "", "there is no format=rookparcel-backup line"),
        }
        match version {
            Some(v) if v > VERSION => report.error(
                MANIFEST,
                0,
                "",
                &format!("the backup is format version {v}, made by a newer Rookparcel ({}): update Rookparcel, then import it", m.app),
            ),
            Some(0) => report.error(MANIFEST, 0, "", "version 0 is not a backup format"),
            Some(v) => m.version = v,
            None => report.error(MANIFEST, 0, "", "there is no version= line"),
        }
        if newer(&m.app, rookparcel_core::VERSION) {
            report.warning(
                MANIFEST,
                0,
                "",
                &format!("made by Rookparcel {}, newer than this one ({}): settings it added are kept but do nothing here", m.app, rookparcel_core::VERSION),
            );
        }
        m
    }
}

/// Whether version `a` (`1.3.52`) is newer than `b`; anything unreadable is not.
pub fn newer(a: &str, b: &str) -> bool {
    let parse = |v: &str| v.split('.').map(|p| p.parse::<u64>().ok()).collect::<Option<Vec<_>>>();
    match (parse(a), parse(b)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}
