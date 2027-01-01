//! Help > What's New (D105): after an update, the features the versions since the last one
//! brought, shown once in the Setup Guide's window ([`crate::setup_guide::Guide::whats_new`]),
//! a page each, with the Preferences fields that go with them, so a new setting is not left to
//! be found in Preferences. Like the guide, only Finish writes, and only the answers changed.
//!
//! * [`ENTRIES`] lists the features, newest first; a page shows only when its version is newer
//!   than the one the user has seen ([`seen`]) and its [`Entry::offer`] says it is worth asking
//!   (a box already ticked is not).
//! * The version seen is [`SEEN_KEY`] in the preferences: the GUIs' `rookparcel.ini`, nox's
//!   `webui.json`; a hosted Web UI (D40) shares the window's, and a remote window (D61) uses the
//!   server's ([`rookparcel_core::remote::Hello::whats_new_seen`]). So it is answered wherever
//!   it shows first and never asked twice. Without the key, the version that last wrote the file
//!   (`check.version`, D70) stands for it: what came since then is new.
//! * A profile's first start has the Setup Guide instead, which marks everything as seen
//!   ([`crate::setup_guide::mark_seen`]); so does a file that could not be read (D70): nothing
//!   is asked over settings that are not known.

use crate::guard;
use crate::lang::S;
use crate::options::Options;
use crate::pref_pages::{Field, Item, Page};
use crate::prefs::Prefs;
use crate::update::Version;

/// The preferences key of the newest version whose features the user has seen.
pub const SEEN_KEY: &str = "ui.whats_new_seen";

/// One new feature: a page of the What's New window.
pub struct Entry {
    /// The version that brought it.
    pub since: &'static str,
    /// The page's title and its text.
    pub title: S,
    pub text: S,
    /// The Preferences fields shown under the text (their keys, [`crate::pref_pages`]'s, which
    /// are the Web UI's ids too); none for a feature without a setting.
    pub fields: &'static [&'static str],
    /// Whether the page is worth showing after an update for these options; Help > What's New
    /// shows every page.
    pub offer: fn(&Options) -> bool,
    /// Whether the Web UI shows it too: not for what only the windows have (File >
    /// Export/Import, D109).
    pub web: bool,
}

fn always(_: &Options) -> bool {
    true
}

/// The new downloadable languages since the last stable release (D110).
const NEW_LANGUAGES: &[&str] = &[
    "af", "am", "as", "az", "be", "bn", "bs", "ckb", "cy", "eo", "es-419", "et", "eu", "fil", "ga", "gl",
    "gu", "ha", "hi", "hy", "ig", "is", "ka", "kk", "km", "kn", "ky", "lb", "lo", "lt", "lv", "mk", "ml",
    "mn", "mr", "ms", "mt", "ne", "nn", "or", "pa", "qu", "si", "sl", "sq", "sr-Latn", "sw", "ta", "te",
    "tg", "tk", "tt", "ug", "ur", "uz", "xh", "yo", "zu",
];

/// Whether the system's language (`system`, best first) is one of the new ones and not the one
/// chosen already: the page shows where to choose it (System default downloads it, D111) or
/// another.
fn new_language_for(o: &Options, system: &[String]) -> bool {
    let best = crate::lang::best_match_any(system);
    NEW_LANGUAGES.contains(&best) && o.gui.language != best
}

/// The features, newest first. A new one goes on top, with its strings in every language.
pub const ENTRIES: &[Entry] = &[
    Entry {
        since: "1.3.74",
        title: S::BatchTitle,
        text: S::BatchNew,
        fields: &["ui.show_batch_dialog"],
        offer: always,
        web: true,
    },
    Entry {
        since: "1.3.62",
        title: S::ShutdownTitle,
        text: S::NewWhenDoneText,
        fields: &[],
        offer: always,
        web: true,
    },
    Entry {
        since: "1.3.60",
        title: S::PageScheduler,
        text: S::NewSchedulerKeys,
        fields: &[],
        offer: always,
        web: true,
    },
    Entry {
        since: "1.3.56",
        title: S::NewLanguagesTitle,
        text: S::NewLanguagesText,
        fields: &["ui.language"],
        offer: |o| new_language_for(o, &crate::lang::system_languages()),
        // the windows' language: the Web UI is asked from another computer
        web: false,
    },
    Entry {
        since: "1.3.54",
        title: S::NewBackupTitle,
        text: S::NewBackupText,
        fields: &[],
        offer: always,
        web: false,
    },
    Entry {
        since: "1.3.47",
        title: S::PageTransferCap,
        text: S::NewTransferCapText,
        fields: &["transfer_cap_enabled"],
        // only while the cap is off
        offer: |o| !o.settings.transfer_cap_enabled,
        web: true,
    },
    Entry {
        since: "1.3.28",
        title: S::ColSelectedSize,
        text: S::NewSelectedSizeText,
        fields: &[],
        offer: always,
        web: true,
    },
    Entry {
        since: "1.3.16",
        title: S::NewDiskOrderTitle,
        text: S::NewDiskOrderText,
        fields: &["disk_in_order"],
        // only while downloads follow the disk, and not when it is on already
        offer: |o| o.settings.disk_slow_downloads && !o.settings.disk_in_order,
        web: true,
    },
    Entry {
        since: "1.3.15",
        title: S::NewDiskPaceTitle,
        text: S::NewDiskPaceText,
        fields: &["disk_slow_downloads"],
        offer: always,
        web: true,
    },
    Entry {
        since: "1.3.11",
        title: S::NewAddCollapsedTitle,
        text: S::NewAddCollapsedText,
        fields: &[crate::pref_pages::ADD_COLLAPSED],
        offer: |o| !o.gui.add_collapsed,
        web: true,
    },
    Entry {
        since: "1.3.7",
        title: S::NewDetailColumnsTitle,
        text: S::NewDetailColumnsText,
        fields: &[],
        offer: always,
        web: true,
    },
    Entry {
        since: "1.3.4",
        title: S::NewSpeedLimitsTitle,
        text: S::NewSpeedLimitsText,
        fields: &[],
        offer: always,
        web: true,
    },
];

/// This build's version.
pub fn current() -> &'static str {
    rookparcel_core::VERSION
}

/// The version the user has seen the features of, as `prefs` say: [`SEEN_KEY`], or the version
/// that last wrote the file; empty when neither is there (a file older than both).
pub fn seen(prefs: &Prefs) -> String {
    prefs.get(SEEN_KEY).or_else(|| prefs.get(guard::VERSION_KEY)).unwrap_or_default().to_owned()
}

/// Keeps the version seen in `prefs` as it is at load, before anything saves them: without
/// [`SEEN_KEY`], the version that last wrote the file ([`seen`]) is stored as it, since every
/// save stamps `check.version` anew (D70) and a save before the window shows (a start in the
/// tray, nox before a browser comes, quitting with the window open) would make this version's
/// features look seen. Nothing for an empty file (a first start) or one that could not be read.
/// [`crate::guard::on_start_for`] calls it.
pub fn pin(prefs: &mut Prefs) {
    if prefs.problem().is_none() && prefs.entries().next().is_some() && prefs.get(SEEN_KEY).is_none() {
        let seen = seen(prefs);
        prefs.set(SEEN_KEY, seen);
    }
}

/// The entries newer than `seen` (as [`seen`] gives it) that are worth showing for `opts`,
/// newest first. A version that does not parse counts as none: everything is new.
pub fn pending(seen: &str, opts: &Options) -> Vec<&'static Entry> {
    let seen = Version::parse(seen.trim());
    ENTRIES
        .iter()
        .filter(|e| match (&seen, Version::parse(e.since)) {
            (Some(s), Some(v)) => v > *s,
            _ => true,
        })
        .filter(|e| (e.offer)(opts))
        .collect()
}

/// The version seen as a local window's start reads it ([`seen`]); `None` asks nothing at this
/// start: a file that could not be read (D70), or a first start (the Setup Guide comes then).
/// Ask before anything writes to the file.
pub fn seen_at_start(prefs: &Prefs) -> Option<String> {
    (prefs.problem().is_none() && prefs.entries().next().is_some()).then(|| seen(prefs))
}

/// What to show at this start of a local window: [`pending`] after [`seen_at_start`].
pub fn at_start(prefs: &Prefs, opts: &Options) -> Vec<&'static Entry> {
    seen_at_start(prefs).map(|s| pending(&s, opts)).unwrap_or_default()
}

/// Every entry, for Help > What's New.
pub fn all() -> Vec<&'static Entry> {
    ENTRIES.iter().collect()
}

/// The version to store as seen once the window closes (or when nothing was new): this
/// build's, or the one stored when it is newer (a downgrade asks nothing again later).
pub fn seen_now(stored: &str) -> String {
    match (Version::parse(stored.trim()), Version::parse(current())) {
        (Some(s), Some(c)) if s > c => stored.trim().to_owned(),
        _ => current().to_owned(),
    }
}

/// Marks this build's features as seen in `prefs` (the caller saves); `false` when that was
/// stored already, so nothing needs saving.
pub fn mark_seen(prefs: &mut Prefs) -> bool {
    let now = seen_now(prefs.get(SEEN_KEY).unwrap_or_default());
    if prefs.get(SEEN_KEY) == Some(now.as_str()) {
        return false;
    }
    prefs.set(SEEN_KEY, now);
    true
}

/// An entry's page: its title, and its fields as Preferences has them, on their own (not
/// indented under, nor greyed by, a box the page does not show).
pub fn page(entry: &Entry) -> Page {
    let items = entry
        .fields
        .iter()
        .map(|key| {
            let f = crate::setup_guide::pref_field(key);
            Item::Field(Field { indent: false, beside: false, needs: &[], unless: &[], ..f })
        })
        .collect();
    Page { key: entry.since, title: entry.title, parent: None, items }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pref_pages;

    fn opts() -> Options {
        Options::load(&Prefs::default(), "/dl")
    }

    /// The pages these options are offered (the new languages' only on a computer in one of
    /// them).
    fn offered(o: &Options) -> usize {
        ENTRIES.iter().filter(|e| (e.offer)(o)).count()
    }

    fn versions(entries: &[&Entry]) -> Vec<&'static str> {
        entries.iter().map(|e| e.since).collect()
    }

    #[test]
    fn the_entries_are_newest_first_and_whole() {
        let mut last: Option<Version> = None;
        let mut titles = std::collections::HashSet::new();
        for e in ENTRIES {
            let v = Version::parse(e.since).unwrap_or_else(|| panic!("{}", e.since));
            assert!(v <= Version::parse(current()).unwrap(), "{} is newer than this build", e.since);
            if let Some(l) = &last {
                assert!(v < *l, "{} is not older than the entry before it", e.since);
            }
            last = Some(v);
            assert!(titles.insert(e.title), "{:?} twice", e.title);
            assert!(ENTRIES.iter().filter(|x| x.since == e.since).count() == 1, "{} twice", e.since);
            assert!(!e.title.english().is_empty() && !e.text.english().is_empty());
            // every field is a Preferences field with a help text
            let page = page(e);
            assert_eq!(pref_pages::fields(std::slice::from_ref(&page)).count(), e.fields.len());
            for f in pref_pages::fields(std::slice::from_ref(&page)) {
                assert!(f.help_key().is_some_and(|h| !h.english().is_empty()), "{} has no help", f.key);
                assert!(f.needs.is_empty() && !f.indent);
            }
        }
    }

    #[test]
    fn only_what_came_after_the_version_seen() {
        let o = opts();
        assert_eq!(versions(&pending("1.3.28", &o)), ["1.3.74", "1.3.62", "1.3.60", "1.3.54", "1.3.47"]);
        assert_eq!(versions(&pending("1.3.47", &o)), ["1.3.74", "1.3.62", "1.3.60", "1.3.54"]);
        assert_eq!(versions(&pending("1.3.54", &o)), ["1.3.74", "1.3.62", "1.3.60"]);
        assert_eq!(versions(&pending("1.3.60", &o)), ["1.3.74", "1.3.62"]);
        assert_eq!(versions(&pending("1.3.62", &o)), ["1.3.74"]);
        assert!(pending("1.3.74", &o).is_empty());
        assert_eq!(
            versions(&pending("1.3.27", &o)),
            ["1.3.74", "1.3.62", "1.3.60", "1.3.54", "1.3.47", "1.3.28"]
        );
        assert_eq!(
            versions(&pending("1.3.15", &o)),
            ["1.3.74", "1.3.62", "1.3.60", "1.3.54", "1.3.47", "1.3.28", "1.3.16"]
        );
        assert_eq!(
            versions(&pending("1.3.14", &o)),
            ["1.3.74", "1.3.62", "1.3.60", "1.3.54", "1.3.47", "1.3.28", "1.3.16", "1.3.15"]
        );
        assert_eq!(
            versions(&pending("1.3.3", &o)),
            [
                "1.3.74", "1.3.62", "1.3.60", "1.3.54", "1.3.47", "1.3.28", "1.3.16", "1.3.15", "1.3.11",
                "1.3.7", "1.3.4"
            ]
        );
        // a pre-release of a version has not seen that version's features
        assert_eq!(
            versions(&pending("1.3.16-rc.1", &o)),
            ["1.3.74", "1.3.62", "1.3.60", "1.3.54", "1.3.47", "1.3.28", "1.3.16"]
        );
        // nothing known, or nothing readable: everything
        assert_eq!(pending("", &o).len(), offered(&o));
        assert_eq!(pending("x", &o).len(), offered(&o));
        // a newer version seen (a downgrade): nothing
        assert!(pending("9.0.0", &o).is_empty());
    }

    #[test]
    fn a_setting_already_on_is_not_offered() {
        let mut o = opts();
        assert!(o.settings.disk_slow_downloads && !o.settings.disk_in_order, "the defaults");
        o.settings.disk_in_order = true;
        o.gui.add_collapsed = true;
        o.settings.transfer_cap_enabled = true;
        assert_eq!(
            versions(&pending("1.3.3", &o)),
            ["1.3.74", "1.3.62", "1.3.60", "1.3.54", "1.3.28", "1.3.15", "1.3.7", "1.3.4"]
        );
        // in order does nothing while downloads do not follow the disk
        let mut o = opts();
        o.settings.disk_slow_downloads = false;
        assert_eq!(
            versions(&pending("1.3.14", &o)),
            ["1.3.74", "1.3.62", "1.3.60", "1.3.54", "1.3.47", "1.3.28", "1.3.15"]
        );
    }

    #[test]
    fn the_new_languages_are_offered_to_their_speakers() {
        let sys = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let mut o = opts();
        assert!(new_language_for(&o, &sys(&["hi-IN", "en-US"])), "the system's language");
        assert!(new_language_for(&o, &sys(&["es-MX"])));
        assert!(!new_language_for(&o, &sys(&["en-US"])) && !new_language_for(&o, &sys(&["es-ES"])));
        assert!(!new_language_for(&o, &sys(&["de-DE", "hi"])), "an older table first");
        o.gui.language = "hi".into();
        assert!(!new_language_for(&o, &sys(&["hi-IN"])), "chosen already");
        o.gui.language = "en".into();
        assert!(new_language_for(&o, &sys(&["hi-IN"])), "English chosen before Hindi existed");
        let downloads: Vec<_> =
            crate::lang::LANGUAGES.iter().filter(|l| l.is_download()).map(|l| l.code).collect();
        assert_eq!(NEW_LANGUAGES, downloads);
        // The translated announcement gives both the total and the number added.
        // Some languages put the new count first.
        let mut expected = [crate::lang::LANGUAGES.len(), NEW_LANGUAGES.len()];
        expected.sort_unstable();
        for language in crate::lang::LANGUAGES {
            let table = language.table().unwrap().map(|(table, _)| table);
            let key = S::NewLanguagesText;
            let text = table.as_ref().map_or_else(|| key.english(), |t| t.get(key));
            let mut numbers: Vec<usize> =
                text.split(|c: char| !c.is_ascii_digit()).filter_map(|s| s.parse().ok()).collect();
            numbers.sort_unstable();
            assert_eq!(numbers, expected, "{}: {text}", language.code);
        }
    }

    #[test]
    fn the_version_seen_and_marking_it() {
        let mut prefs = Prefs::default();
        assert_eq!(seen(&prefs), "");
        prefs.set(guard::VERSION_KEY, "1.3.10");
        assert_eq!(seen(&prefs), "1.3.10", "the version that last wrote the file");
        assert!(mark_seen(&mut prefs));
        assert_eq!(seen(&prefs), current());
        assert!(!mark_seen(&mut prefs), "nothing more to save");
        // a newer version's mark stays
        prefs.set(SEEN_KEY, "99.0.0");
        assert!(!mark_seen(&mut prefs));
        assert_eq!(prefs.get(SEEN_KEY), Some("99.0.0"));
        assert_eq!(seen_now("garbage"), current());
    }

    /// A save before the window shows (it stamps this build's version) loses nothing: the
    /// version seen is pinned at load.
    #[test]
    fn a_save_before_the_window_keeps_whats_new() {
        let o = opts();
        let dir = std::env::temp_dir().join(format!("rp-whats-new-pin-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("rookparcel.ini");
        std::fs::write(&path, "check.version=1.3.14\nnet.port=6881\n").unwrap();
        let mut prefs = Prefs::load(&path);
        guard::on_start_for(&mut prefs, None);
        prefs.save().unwrap();
        let mut again = Prefs::load(&path);
        guard::on_start_for(&mut again, None);
        assert_eq!(again.get(guard::VERSION_KEY), Some(current()), "stamped by the save");
        assert_eq!(
            versions(&at_start(&again, &o)),
            ["1.3.74", "1.3.62", "1.3.60", "1.3.54", "1.3.47", "1.3.28", "1.3.16", "1.3.15"]
        );
        // a file older than the stamp: everything, and still after a save
        std::fs::write(&path, "net.port=6881\n").unwrap();
        let mut prefs = Prefs::load(&path);
        guard::on_start_for(&mut prefs, None);
        prefs.save().unwrap();
        let mut again = Prefs::load(&path);
        guard::on_start_for(&mut again, None);
        assert_eq!(at_start(&again, &o).len(), offered(&o));
        // a first start pins nothing
        let mut empty = Prefs::default();
        pin(&mut empty);
        assert!(empty.get(SEEN_KEY).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn at_start_asks_nothing_on_a_first_start_or_an_unreadable_file() {
        let o = opts();
        assert!(at_start(&Prefs::default(), &o).is_empty(), "the Setup Guide's turn");
        let mut prefs = Prefs::default();
        prefs.set("net.port", 6881);
        assert_eq!(at_start(&prefs, &o).len(), offered(&o), "a file older than the stamp");
        prefs.set(guard::VERSION_KEY, "1.3.15");
        assert_eq!(
            versions(&at_start(&prefs, &o)),
            ["1.3.74", "1.3.62", "1.3.60", "1.3.54", "1.3.47", "1.3.28", "1.3.16"]
        );
        mark_seen(&mut prefs);
        assert!(at_start(&prefs, &o).is_empty());
        let dir = std::env::temp_dir().join(format!("rp-whats-new-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("rookparcel.ini")).unwrap();
        assert!(at_start(&Prefs::load(dir.join("rookparcel.ini")), &o).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn finish_applies_only_the_answers_changed() {
        use crate::setup_guide::{Answers, Guide};
        let o = opts();
        let mut g = Guide::whats_new(&all());
        let mut answers: Answers = g.write(&o).into_iter().collect();
        let mut same = o.clone();
        g.apply(&answers, &mut same).unwrap();
        assert_eq!(same, o);
        answers.insert("disk_in_order", "true".into());
        answers.insert("disk_slow_downloads", "false".into());
        let mut new = o.clone();
        g.apply(&answers, &mut new).unwrap();
        assert!(new.settings.disk_in_order && !new.settings.disk_slow_downloads);
        assert_eq!(new.gui, o.gui);
    }
}
