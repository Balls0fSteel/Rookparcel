//! The fake download check (D93): before a newly added torrent downloads anything, its file
//! names and sizes are looked at for the usual signs of a fake. Nothing is sent anywhere and no
//! file is read; real malware scanning is left to the user's own antivirus.
//!
//! Thanks to Sanjevi Rau (<https://github.com/sanjevirau>), whose "Fake Download Check"
//! extension for OrbTorrent gave us the idea; its README describes what it looks for. This is
//! our own implementation of that idea, written from the description, not a port of its code.
//!
//! A finding is one of two strengths:
//! - [`Level::Hold`]: a program posing as another kind of file, a program inside a film, album
//!   or book, or a film locked in an archive with a password file. A torrent added without the
//!   Add New Torrent window is held (stopped, in upload mode) until the user decides.
//! - [`Level::Warn`]: weaker clues (too small for the quality its name claims, a year still to
//!   come, only `.wmv` video, a "watch it elsewhere" link, a film with no video). The torrent
//!   downloads as usual and is marked.
//!
//! [`check`] is a pure function of the name, the wanted files, the private flag and the year.

use std::collections::BTreeSet;

use rookparcel_core::metainfo::TorrentInfo;
use rookparcel_core::{DownloadPriority, FileEntry};

use crate::{fmt, tr};

/// How strong a finding is.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Level {
    /// Only marked: the download goes ahead.
    Warn,
    /// Held before any data is downloaded, until the user decides.
    Hold,
}

/// What a torrent mostly is, from its files and its name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// A film or a TV episode (or season).
    Video,
    Music,
    Book,
    Pictures,
    /// Software or a game: programs are expected.
    Software,
    /// A course: programs are common (the software it teaches), so they only warn.
    Course,
    Other,
}

/// Why a torrent looks fake. The `u8` codes are what the preferences keep
/// ([`Verdict::codes`]); never renumber them.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Rule {
    /// A program or shortcut whose name ends like another kind of file (`Film.mp4.exe`), or
    /// whose name hides its end with direction characters.
    DisguisedProgram = 1,
    /// A program, script or shortcut in a film, an album or a book.
    ProgramInMedia = 2,
    /// A film that is an archive plus a file about a password.
    LockedArchive = 3,
    /// A film far smaller than the quality its name claims.
    TooSmall = 4,
    /// A film from a year still to come.
    FutureYear = 5,
    /// The only video is `.wmv` or `.asf`.
    OnlyWmv = 6,
    /// A link file whose name says to download or watch elsewhere.
    LinkElsewhere = 7,
    /// A film-like name with no video, or with its video in an archive.
    NoVideo = 8,
    /// A course with a program in it.
    ProgramInCourse = 9,
}

impl Rule {
    pub const ALL: [Rule; 9] = [
        Rule::DisguisedProgram,
        Rule::ProgramInMedia,
        Rule::LockedArchive,
        Rule::TooSmall,
        Rule::FutureYear,
        Rule::OnlyWmv,
        Rule::LinkElsewhere,
        Rule::NoVideo,
        Rule::ProgramInCourse,
    ];

    pub fn level(self) -> Level {
        match self {
            Rule::DisguisedProgram | Rule::ProgramInMedia | Rule::LockedArchive => Level::Hold,
            _ => Level::Warn,
        }
    }

    pub fn code(self) -> u8 {
        self as u8
    }

    pub fn from_code(c: u8) -> Option<Rule> {
        Rule::ALL.into_iter().find(|r| r.code() == c)
    }
}

/// One finding: the rule, the files it is about (indices into the torrent's files) and what
/// its text names.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Finding {
    pub rule: Rule,
    /// The files that set it off, in torrent order; empty for a finding about the whole torrent.
    pub files: Vec<usize>,
    /// The first file's name as shown ([`shown_name`]), when there is one.
    pub file_name: String,
    /// The torrent's kind when the rule found it.
    pub kind: Kind,
    /// [`Rule::TooSmall`]: the claimed quality (720, 1080, 2160; 0 for none) and the video's
    /// size; [`Rule::FutureYear`]: the year.
    pub number: u64,
    pub size: u64,
}

impl Finding {
    pub fn level(&self) -> Level {
        self.rule.level()
    }

    /// One line saying what was found, in the current language.
    pub fn text(&self) -> String {
        let file = match self.files.len() {
            0 | 1 => self.file_name.clone(),
            n => tr!(FcFileAndMore, file = self.file_name, count = n - 1),
        };
        match self.rule {
            Rule::DisguisedProgram => tr!(FcDisguisedProgram, file),
            Rule::ProgramInMedia => match self.kind {
                Kind::Music => tr!(FcProgramInMusic, file),
                Kind::Book => tr!(FcProgramInBook, file),
                _ => tr!(FcProgramInVideo, file),
            },
            Rule::LockedArchive => tr!(FcLockedArchive).to_owned(),
            Rule::TooSmall => match self.number {
                0 => tr!(FcTooSmallFilm, size = fmt::size(self.size)),
                q => tr!(FcTooSmall, quality = quality_name(q), size = fmt::size(self.size)),
            },
            Rule::FutureYear => tr!(FcFutureYear, year = self.number),
            Rule::OnlyWmv => tr!(FcOnlyWmv).to_owned(),
            Rule::LinkElsewhere => tr!(FcLinkElsewhere, file),
            Rule::NoVideo if self.files.is_empty() => tr!(FcNoVideo).to_owned(),
            Rule::NoVideo => tr!(FcVideoInArchive).to_owned(),
            Rule::ProgramInCourse => tr!(FcProgramInCourse, file),
        }
    }
}

fn quality_name(q: u64) -> String {
    match q {
        2160 => "4K".to_owned(),
        q => format!("{q}p"),
    }
}

/// What [`check`] found: nothing for a torrent that looks fine.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Verdict {
    pub findings: Vec<Finding>,
}

impl Verdict {
    pub fn is_clean(&self) -> bool {
        self.findings.is_empty()
    }

    /// The strongest finding's level; `None` when clean.
    pub fn level(&self) -> Option<Level> {
        self.findings.iter().map(Finding::level).max()
    }

    /// The findings, strongest first (in rule order within a level).
    pub fn sorted(&self) -> Vec<&Finding> {
        let mut v: Vec<&Finding> = self.findings.iter().collect();
        v.sort_by_key(|f| (std::cmp::Reverse(f.level()), f.rule));
        v
    }

    /// The strongest finding's line: the reason given in the list's tooltip and the log.
    pub fn summary(&self) -> String {
        self.sorted().first().map(|f| f.text()).unwrap_or_default()
    }

    /// The files the findings of `level` name, in torrent order.
    pub fn files_at(&self, level: Level) -> Vec<usize> {
        let set: BTreeSet<usize> = self
            .findings
            .iter()
            .filter(|f| f.level() == level)
            .flat_map(|f| f.files.iter().copied())
            .collect();
        set.into_iter().collect()
    }

    /// The rules found, as the preferences keep them: `1,3`.
    pub fn codes(&self) -> String {
        let set: BTreeSet<u8> = self.findings.iter().map(|f| f.rule.code()).collect();
        set.iter().map(u8::to_string).collect::<Vec<_>>().join(",")
    }
}

/// One file as [`check`] sees it.
#[derive(Clone, Copy, Debug)]
pub struct File<'a> {
    /// The path below the torrent's folder (or with it), `/` or `\` separated.
    pub path: &'a str,
    pub size: u64,
    pub pad: bool,
    /// Not set to Don't Download.
    pub wanted: bool,
}

/// A `.torrent`'s file paths, for [`files_with_paths`].
pub fn paths_of(ti: &TorrentInfo) -> Vec<String> {
    let fs = ti.files();
    (0..fs.num_files()).map(|i| fs.file_path(i, "")).collect()
}

/// A `.torrent`'s files with these priorities (an empty list: all wanted), for [`check`]; the
/// paths live in `paths` ([`paths_of`]).
pub fn files_with_paths<'a>(
    ti: &TorrentInfo,
    paths: &'a [String],
    priorities: &[DownloadPriority],
) -> Vec<File<'a>> {
    let fs = ti.files();
    paths
        .iter()
        .enumerate()
        .map(|(i, path)| File {
            path,
            size: fs.file_size(i),
            pad: fs.pad_file_at(i),
            wanted: priorities.get(i).is_none_or(|p| *p != DownloadPriority::DONT_DOWNLOAD),
        })
        .collect()
}

/// The engine's file list of a torrent in the session.
pub fn files_of_entries(files: &[FileEntry]) -> Vec<File<'_>> {
    files
        .iter()
        .map(|f| File {
            path: &f.path,
            size: f.size,
            pad: f.pad_file,
            wanted: f.priority != DownloadPriority::DONT_DOWNLOAD,
        })
        .collect()
}

/// This year, in UTC (a day early or late at New Year does not matter here).
pub fn this_year() -> i32 {
    let days = rookparcel_core::util::time::unix_now().div_euclid(86_400);
    fmt::civil_from_days(days).0 as i32
}

// ---- Names

/// Characters that change how a name reads without showing: direction marks and overrides,
/// zero-width characters, the word joiner and friends, the byte order mark, the soft hyphen.
fn is_hidden(c: char) -> bool {
    matches!(c,
        '\u{00AD}' | '\u{034F}' | '\u{061C}' | '\u{115F}' | '\u{1160}' | '\u{17B4}' | '\u{17B5}'
        | '\u{180E}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2064}'
        | '\u{2066}'..='\u{2069}' | '\u{3164}' | '\u{FEFF}' | '\u{FFA0}')
}

/// Direction controls: an override or isolate makes `exe.mp4` out of `4pm.exe`.
fn is_direction(c: char) -> bool {
    matches!(c, '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// A file's name as shown in a warning: its hidden characters made visible (`[U+202E]`), and
/// at most 80 characters.
pub fn shown_name(name: &str) -> String {
    shown(name, 80)
}

/// A file's path as Why Suspicious?'s file list shows it: as [`shown_name`], at most 72
/// characters, so that a line of the list stays one line (the Windows review cannot scroll: 20
/// wrapped lines put its buttons under a laptop screen's edge).
pub fn shown_path(path: &str) -> String {
    shown(path, 72)
}

/// `name` made safe to show: what does not show, or would start a line, is written out
/// (`[U+2028]`), as is the Files tabs' own mark (a name may not fake it, [`crate::fake_hold::FILE_MARK`]);
/// runs of spaces are one (they can push the type out of sight); and a name longer than `max`
/// characters loses its middle, never its end, where its type is.
fn shown(name: &str, max: usize) -> String {
    let mut chars: Vec<char> = Vec::new();
    for c in name.chars() {
        if is_hidden(c) || c.is_control() || rookparcel_core::util::string::is_format(c) || c == '\u{26A0}' {
            chars.extend(format!("[U+{:04X}]", c as u32).chars());
        } else if c.is_whitespace() {
            if chars.last() != Some(&' ') {
                chars.push(' ');
            }
        } else {
            chars.push(c);
        }
    }
    if chars.len() <= max {
        return chars.into_iter().collect();
    }
    let tail = max / 2;
    let head = max - tail;
    chars[..head].iter().chain(['…'].iter()).chain(chars[chars.len() - tail..].iter()).collect()
}

/// The last part of a path.
fn last_part(path: &str) -> &str {
    path.rsplit(['/', '\\']).find(|s| !s.is_empty()).unwrap_or(path)
}

/// A name without its hidden characters, lowercased.
fn clean(name: &str) -> String {
    name.chars().filter(|c| !is_hidden(*c)).flat_map(char::to_lowercase).collect()
}

/// The last extension and the one before it, of a cleaned name: spaces around the dots do not
/// hide them (`film.mp4  .exe`).
fn extensions(name: &str) -> (&str, Option<&str>) {
    let Some((stem, last)) = name.rsplit_once('.') else { return ("", None) };
    // spaces, dots and underscores between the two do not hide them either (`film.mp4...exe`)
    let stem = stem.trim_end_matches([' ', '.', '_']);
    let inner = stem.rsplit_once('.').map(|(_, e)| e.trim()).filter(|e| !e.is_empty() && !e.contains(' '));
    (last.trim(), inner)
}

fn ext_of(name: &str) -> &str {
    extensions(name).0
}

const VIDEO: &[&str] = &[
    "mkv", "mp4", "m4v", "avi", "mov", "wmv", "asf", "mpg", "mpeg", "m2ts", "mts", "ts", "webm", "flv",
    "vob", "ogv", "rmvb", "rm", "divx", "3gp",
];
const MUSIC: &[&str] = &[
    "mp3", "flac", "m4a", "m4b", "aac", "ogg", "oga", "opus", "wav", "ape", "wv", "alac", "aiff", "aif",
    "wma", "dsf", "dff", "mka",
];
const BOOK: &[&str] =
    &["epub", "mobi", "azw", "azw3", "kfx", "pdf", "djvu", "fb2", "cbz", "cbr", "cb7", "lit"];
const PICTURE: &[&str] = &["jpg", "jpeg", "png", "gif", "bmp", "webp", "heic", "tif", "tiff"];
const DOCUMENT: &[&str] =
    &["txt", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "rtf", "odt", "srt", "sub", "ass", "nfo"];
const ARCHIVE: &[&str] = &["rar", "zip", "7z", "tar", "gz", "bz2", "xz", "zst", "cab", "arj", "lzh"];
/// Windows programs, scripts and shortcuts, Mac installers, AppleScript and screen savers,
/// Linux scripts and AppImages. (A Mac app is a folder: [`app_bundle`].)
const PROGRAM: &[&str] = &[
    "exe",
    "com",
    "scr",
    "pif",
    "bat",
    "cmd",
    "vbs",
    "vbe",
    "js",
    "jse",
    "wsf",
    "wsh",
    "ps1",
    "psm1",
    "msi",
    "msix",
    "msp",
    "appx",
    "appxbundle",
    "lnk",
    "hta",
    "cpl",
    "jar",
    "reg",
    "pkg",
    "mpkg",
    "dmg",
    "command",
    "tool",
    "scpt",
    "scptd",
    "applescript",
    "saver",
    "workflow",
    "terminal",
    "sh",
    "run",
    "appimage",
    // Windows: management consoles, Explorer commands, Excel add-ins, script components,
    // gadgets, ClickOnce, settings shortcuts, and disk images Windows opens with a double click
    "msc",
    "scf",
    "xll",
    "wsc",
    "sct",
    "gadget",
    "application",
    "appref-ms",
    "settingcontent-ms",
    "msu",
    "vhd",
    "vhdx",
    // Android, Linux packages and launchers
    "apk",
    "xapk",
    "deb",
    "rpm",
    "desktop",
];
/// Programs that are scripts: a programming book's code folder has them (`code/`, `examples/`).
const SCRIPT: &[&str] = &["js", "sh", "ps1", "psm1", "bat", "cmd", "command", "applescript", "scpt", "jar"];
/// Folders that hold a book's or a course's code.
const CODE_FOLDERS: &[&str] = &[
    "code",
    "src",
    "source",
    "sources",
    "examples",
    "example",
    "exercises",
    "listings",
    "samples",
    "scripts",
    "solutions",
    "projects",
    "chapters",
];
/// Disc images: a film's when its name says it is a disc (`Blu-ray`, `DVD9`, `ISO`).
const DISC_IMAGE: &[&str] = &["iso", "img", "mdf", "nrg"];
/// Files that only point somewhere else.
const LINK: &[&str] = &["url", "webloc", "html", "htm", "website"];

fn is_in(set: &[&str], ext: &str) -> bool {
    set.contains(&ext)
}

/// `.r00`-`.r99` and `.001`-`.999`: parts of a split archive.
fn is_archive_part(ext: &str) -> bool {
    let b = ext.as_bytes();
    (b.len() == 3 && b[0] == b'r' && b[1].is_ascii_digit() && b[2].is_ascii_digit())
        || (b.len() == 3 && b.iter().all(u8::is_ascii_digit))
}

fn is_archive(ext: &str) -> bool {
    is_in(ARCHIVE, ext) || is_archive_part(ext)
}

/// The Mac app a path is inside (its `Name.app` folder, cleaned), if any.
fn app_bundle(clean_path: &str) -> Option<&str> {
    let mut parts = clean_path.split(['/', '\\']).filter(|s| !s.is_empty()).peekable();
    while let Some(p) = parts.next() {
        if parts.peek().is_some() && ext_of(p) == "app" {
            return Some(p);
        }
    }
    None
}

// ---- What the name claims

#[derive(Debug, Default)]
struct NameClues {
    /// 720, 1080, 2160, or 0.
    quality: u64,
    episode: bool,
    /// Source or codec words: BluRay, WEB-DL, x264...
    film_words: bool,
    /// Words only a film or an episode release uses (BluRay, WEB-DL, x264, not DVD or WEB):
    /// they beat a software or course word in the name (`The.Setup.2018.BRRip.x264`).
    strong_film: bool,
    /// The name says it is a disc (Blu-ray, DVD9, ISO): a disc image is its video.
    disc: bool,
    /// The last year-like number (1900-2099).
    year: Option<u64>,
    full_movie: bool,
    software: bool,
    course: bool,
    sample: bool,
}

impl NameClues {
    fn video_like(&self) -> bool {
        self.quality > 0 || self.episode || (self.year.is_some() && self.film_words) || self.full_movie
    }

    /// A film, not an episode or a season.
    fn film_like(&self) -> bool {
        self.video_like() && !self.episode
    }

    /// A claim of a film or an episode that software does not make: an episode, 720p or 1080p,
    /// or a release word such as BluRay or x264 (4K and DVD alone are not: "4K Video Downloader").
    fn claims_video(&self) -> bool {
        self.episode || matches!(self.quality, 720 | 1080) || self.strong_film || self.full_movie
    }
}

fn tokens(name: &str) -> Vec<&str> {
    name.split(|c: char| !c.is_alphanumeric()).filter(|t| !t.is_empty()).collect()
}

/// `s01e02`, `s01`, `1x02`.
fn is_episode_token(t: &str) -> bool {
    let b = t.as_bytes();
    let digits = |s: &[u8]| !s.is_empty() && s.len() <= 3 && s.iter().all(u8::is_ascii_digit);
    if b.first() == Some(&b's') {
        let rest = &b[1..];
        return match rest.iter().position(|&c| c == b'e') {
            Some(i) => digits(&rest[..i]) && digits(&rest[i + 1..]),
            None => rest.len() == 2 && digits(rest),
        };
    }
    match b.iter().position(|&c| c == b'x') {
        Some(i) => i > 0 && i <= 2 && digits(&b[..i]) && b.len() - i - 1 == 2 && digits(&b[i + 1..]),
        None => false,
    }
}

/// A version number: `v2`, `v1.4` (a `v` before a digit, not inside a word), or three
/// dot-separated numbers (`2.4.1`).
fn has_version(name: &str) -> bool {
    let b = name.as_bytes();
    for i in 0..b.len() {
        let starts = i == 0 || !b[i - 1].is_ascii_alphanumeric();
        if starts && b[i] == b'v' && b.get(i + 1).is_some_and(u8::is_ascii_digit) {
            // `v2` but not `v2a`... a following letter makes it a word (`v8engine`)
            let end = b[i + 1..]
                .iter()
                .position(|c| !(c.is_ascii_digit() || *c == b'.'))
                .map_or(b.len(), |p| i + 1 + p);
            if end == b.len() || !b[end].is_ascii_alphabetic() {
                return true;
            }
        }
        if starts && b[i].is_ascii_digit() {
            let run: &[u8] = {
                let end = b[i..]
                    .iter()
                    .position(|c| !(c.is_ascii_digit() || *c == b'.'))
                    .map_or(b.len(), |p| i + p);
                &b[i..end]
            };
            let parts: Vec<&[u8]> = run.split(|c| *c == b'.').collect();
            if parts.len() >= 3 && parts.iter().take(3).all(|p| !p.is_empty() && p.len() <= 4) {
                return true;
            }
        }
    }
    false
}

const FILM_WORDS: &[&str] = &[
    "bluray", "bdrip", "brrip", "webrip", "webdl", "web", "dl", "hdtv", "dvdrip", "dvdscr", "hdcam", "cam",
    "telesync", "hdts", "x264", "x265", "h264", "h265", "hevc", "avc", "xvid", "divx", "remux", "hdr",
    "hdr10", "10bit", "hdrip", "dvd", "uhd", "imax",
];
/// The film words software never uses (WEB-DL and WEBRip are matched as pairs too).
const STRONG_FILM_WORDS: &[&str] = &[
    "bluray", "bdrip", "brrip", "webrip", "webdl", "hdtv", "dvdrip", "dvdscr", "hdcam", "telesync", "hdts",
    "x264", "x265", "h264", "h265", "hevc", "xvid", "divx", "remux", "hdrip",
];
/// Words that say a release is a disc.
const DISC_WORDS: &[&str] =
    &["bluray", "bd25", "bd50", "bd66", "bd100", "dvd", "dvd5", "dvd9", "dvdr", "iso", "untouched"];
const SOFTWARE_WORDS: &[&str] = &[
    "x64",
    "x86",
    "win64",
    "win32",
    "macos",
    "osx",
    "portable",
    "setup",
    "installer",
    "multilingual",
    "keygen",
    "64bit",
    "32bit",
    "fitgirl",
    "dodi",
    "elamigos",
    "gog",
    "linux",
    "windows",
    "android",
    "apk",
    "plugin",
    "plugins",
    "vst",
    "vst3",
    "vsti",
    "aax",
    "rtas",
    "kontakt",
    "daw",
];
const COURSE_WORDS: &[&str] = &[
    "course",
    "courses",
    "tutorial",
    "tutorials",
    "masterclass",
    "udemy",
    "coursera",
    "skillshare",
    "lynda",
    "pluralsight",
    "bootcamp",
    "lessons",
    "training",
    "linkedin",
];

fn name_clues(name: &str) -> NameClues {
    let lower = clean(name);
    let toks = tokens(&lower);
    let mut c = NameClues::default();
    for (i, t) in toks.iter().enumerate() {
        match *t {
            "2160p" | "4k" | "uhd" => c.quality = c.quality.max(2160),
            "1080p" | "1080i" => c.quality = c.quality.max(1080),
            "720p" => c.quality = c.quality.max(720),
            "episode" | "season" => c.episode = true,
            "sample" | "trailer" | "teaser" | "featurette" | "extras" => c.sample = true,
            _ => {}
        }
        if is_episode_token(t) {
            c.episode = true;
        }
        if FILM_WORDS.contains(t) {
            c.film_words = true;
        }
        let next = toks.get(i + 1).copied();
        if STRONG_FILM_WORDS.contains(t) || (*t == "web" && matches!(next, Some("dl" | "rip"))) {
            c.strong_film = true;
        }
        if DISC_WORDS.contains(t) || (*t == "blu" && next == Some("ray")) {
            c.disc = true;
        }
        if *t == "blu" && next == Some("ray") {
            c.film_words = true;
        }
        if SOFTWARE_WORDS.contains(t) {
            c.software = true;
        }
        if COURSE_WORDS.contains(t) {
            c.course = true;
        }
        if t.len() == 4
            && t.bytes().all(|b| b.is_ascii_digit())
            && (t.starts_with("19") || t.starts_with("20"))
        {
            c.year = t.parse().ok();
        }
        if *t == "full" && toks.get(i + 1) == Some(&"movie") {
            c.full_movie = true;
        }
        if (*t == "for" && matches!(toks.get(i + 1), Some(&"mac") | Some(&"windows") | Some(&"pc")))
            || (*t == "mac" && toks.get(i + 1) == Some(&"os"))
        {
            c.software = true;
        }
    }
    // a version number makes software of a name that claims no video quality or episode
    if c.quality == 0 && !c.episode && has_version(&lower) {
        c.software = true;
    }
    // software and course words lose to a claim of a film or an episode (`4K` aside, which games
    // and video tools use too): the uploader picks the name, `The.Setup.2018.BRRip.x264` is a film
    if c.claims_video() {
        c.software = false;
        // a course names no release source ("Training Day 2001 1080p BluRay" is a film)
        c.course &= !c.strong_film;
    }
    c
}

// ---- The check

struct Seen {
    index: usize,
    clean_path: String,
    clean_name: String,
    shown: String,
    ext: String,
    size: u64,
}

impl Seen {
    fn is_program(&self) -> bool {
        is_in(PROGRAM, &self.ext) || app_bundle(&self.clean_path).is_some()
    }

    /// A video, or a disc image when the name says the release is a disc.
    fn is_video(&self, clues: &NameClues) -> bool {
        is_in(VIDEO, &self.ext) || (clues.disc && is_in(DISC_IMAGE, &self.ext))
    }

    /// A sample, trailer or other extra (by its path), not the film itself.
    fn is_extra(&self) -> bool {
        tokens(&self.clean_path).iter().any(|t| {
            matches!(*t, "sample" | "samples" | "trailer" | "trailers" | "teaser" | "preview" | "featurette")
        })
    }

    /// A script in a folder of code (`code/`, `examples/`), as a programming book has.
    fn in_code_folder(&self) -> bool {
        let mut parts: Vec<&str> = self.clean_path.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
        parts.pop();
        is_in(SCRIPT, &self.ext)
            && parts
                .iter()
                .any(|p| tokens(p).iter().any(|t| CODE_FOLDERS.contains(t) || t.starts_with("chapter")))
    }
}

/// What a torrent looks like: `name` is its name, `files` all its files (pad files and the
/// unwanted ones included: only wanted files count, and finding indices are into `files`),
/// `private` its private flag, `year` this year ([`this_year`]).
pub fn check(name: &str, files: &[File<'_>], private: bool, year: i32) -> Verdict {
    let clues = name_clues(name);
    let seen: Vec<Seen> = files
        .iter()
        .enumerate()
        .filter(|(_, f)| f.wanted && !f.pad)
        .map(|(index, f)| {
            let clean_path = clean(f.path);
            let clean_name = last_part(&clean_path).to_owned();
            let ext = ext_of(&clean_name).to_owned();
            Seen { index, shown: shown_name(last_part(f.path)), clean_path, clean_name, ext, size: f.size }
        })
        .collect();
    let mut v = Verdict::default();
    if seen.is_empty() {
        return v;
    }
    let kind = kind_of(&clues, &seen);
    let mut add = |rule: Rule, which: &[&Seen], number: u64, size: u64| {
        v.findings.push(Finding {
            rule,
            files: which.iter().map(|s| s.index).collect(),
            file_name: which.first().map(|s| s.shown.clone()).unwrap_or_default(),
            kind,
            number,
            size,
        });
    };

    // 1. a program posing as another kind of file, in any torrent
    let disguised: Vec<&Seen> = seen.iter().filter(|s| disguised(s, files[s.index].path)).collect();
    if !disguised.is_empty() {
        add(Rule::DisguisedProgram, &disguised, 0, 0);
    }
    // by index: a torrent may have 100,000 files, every one of them disguised
    let mut is_disguised = vec![false; files.len()];
    for d in &disguised {
        is_disguised[d.index] = true;
    }

    let videos: Vec<&Seen> = seen.iter().filter(|s| s.is_video(&clues)).collect();
    // the film itself, not its sample or trailer
    let main_videos: Vec<&Seen> = videos.iter().copied().filter(|s| !s.is_extra()).collect();

    let programs: Vec<&Seen> = seen
        .iter()
        .filter(|s| {
            s.is_program()
                && !is_disguised[s.index]
                && !excused(s)
                // a programming book's code (not in a torrent named as a film)
                && (kind != Kind::Book || clues.claims_video() || !s.in_code_folder())
        })
        .collect();
    // 2. programs in a film, an album or a book, or in a torrent named as a film or an episode
    // with no video in it (course words beside the claim do not excuse that); 9. in a course
    // with its videos they only warn
    match kind {
        _ if programs.is_empty() => {}
        Kind::Video | Kind::Music | Kind::Book => add(Rule::ProgramInMedia, &programs, 0, 0),
        Kind::Course if clues.claims_video() && main_videos.is_empty() => {
            add(Rule::ProgramInMedia, &programs, 0, 0)
        }
        Kind::Other if clues.claims_video() => add(Rule::ProgramInMedia, &programs, 0, 0),
        Kind::Course => add(Rule::ProgramInCourse, &programs, 0, 0),
        _ => {}
    }
    let archives: Vec<&Seen> = seen.iter().filter(|s| is_archive(&s.ext)).collect();
    let total: u64 = seen.iter().map(|s| s.size).sum();
    let archive_size: u64 = archives.iter().map(|s| s.size).sum();
    let mostly_archives = !archives.is_empty() && archive_size * 2 > total;
    // a scene release: a split archive with its checksum file
    let scene = archives.len() >= 2 && seen.iter().any(|s| s.ext == "sfv");
    let mut locked = false;

    if kind == Kind::Video || (clues.video_like() && kind == Kind::Other) {
        // 3. a film locked in an archive, its password "available" elsewhere (a sample beside
        // it does not make it a film)
        let password: Vec<&Seen> = seen.iter().filter(|s| about_password(s)).collect();
        if mostly_archives && main_videos.is_empty() && !password.is_empty() {
            let mut which = password.clone();
            which.extend(archives.iter().copied());
            which.sort_by_key(|s| s.index);
            add(Rule::LockedArchive, &which, 0, 0);
            locked = true;
        }
    }

    if clues.film_like() && !clues.sample && matches!(kind, Kind::Video | Kind::Other) {
        let video_size: u64 = main_videos.iter().map(|s| s.size).sum();
        // 4. too small for the quality claimed (or for a film at all; its sample does not count)
        if !main_videos.is_empty() {
            const MB: u64 = 1_000_000;
            let floor = match clues.quality {
                2160 => 1_000 * MB,
                1080 => 300 * MB,
                720 => 150 * MB,
                _ if clues.year.is_some() => 100 * MB,
                _ => 0,
            };
            if video_size < floor {
                add(Rule::TooSmall, &[], clues.quality, video_size);
            }
        }
        // 5. a year still to come (a number far ahead is a title: "2049")
        if let Some(y) =
            clues.year.filter(|&y| (y as i64) > i64::from(year) && (y as i64) <= i64::from(year) + 5)
        {
            add(Rule::FutureYear, &[], y, 0);
        }
    }

    if kind == Kind::Video
        && !main_videos.is_empty()
        && main_videos.iter().all(|s| matches!(s.ext.as_str(), "wmv" | "asf"))
    {
        // 6. the "codec required" classic
        add(Rule::OnlyWmv, &[], 0, 0);
    }

    // 7. links that send you elsewhere
    let links: Vec<&Seen> =
        seen.iter().filter(|s| is_in(LINK, &s.ext) && says_elsewhere(&s.clean_name)).collect();
    if !links.is_empty() {
        add(Rule::LinkElsewhere, &links, 0, 0);
    }

    // 8. a film-like name with no video, or its video in an archive
    // (4K or a year beside DVD alone is no such claim: video tools and disc burners say so)
    if clues.claims_video() && kind == Kind::Other && main_videos.is_empty() && !locked {
        if archives.is_empty() {
            add(Rule::NoVideo, &[], 0, 0);
        } else if mostly_archives && !private && !scene {
            // a private tracker's scene release comes as an archive, and so does a public one
            // with its checksum file
            add(Rule::NoVideo, &archives, 0, 0);
        }
    }
    v
}

/// What a torrent is: a course or software by its name; otherwise what most of its size is;
/// otherwise a video when its name claims one.
fn kind_of(clues: &NameClues, seen: &[Seen]) -> Kind {
    let video = |s: &Seen| s.is_video(clues);
    if clues.course {
        return Kind::Course;
    }
    if clues.software {
        return Kind::Software;
    }
    let total: u64 = seen.iter().map(|s| s.size).sum();
    let size_of = |set: &[&str]| seen.iter().filter(|s| is_in(set, &s.ext)).map(|s| s.size).sum::<u64>();
    let video_size: u64 = seen.iter().filter(|s| video(s)).map(|s| s.size).sum();
    if total > 0 && video_size * 2 > total {
        return Kind::Video;
    }
    for (set, kind) in [(MUSIC, Kind::Music), (BOOK, Kind::Book), (PICTURE, Kind::Pictures)] {
        if total > 0 && size_of(set) * 2 > total {
            return kind;
        }
    }
    if clues.video_like() {
        // a name that claims a video while most of the size is something else: a picture pack
        // ("4K wallpapers") is not one
        if total > 0 && size_of(PICTURE) * 2 > total {
            return Kind::Pictures;
        }
        // (a sample beside an archive does not make it a video)
        return if seen.iter().any(|s| video(s) && !s.is_extra()) { Kind::Video } else { Kind::Other };
    }
    Kind::Other
}

/// A program or shortcut that poses as another kind of file: a double extension
/// (`Film.mp4.exe`, `Sunset.jpg.app`), or direction characters in its name.
fn disguised(s: &Seen, raw_path: &str) -> bool {
    let (name, raw) = match app_bundle(&s.clean_path) {
        Some(app) => {
            let raw_app = raw_path.split(['/', '\\']).find(|p| clean(p) == app).unwrap_or(app);
            (app.to_owned(), raw_app.to_owned())
        }
        None => (s.clean_name.clone(), last_part(raw_path).to_owned()),
    };
    let (last, inner) = extensions(&name);
    if !(is_in(PROGRAM, last) || last == "app") {
        return false;
    }
    if raw.chars().any(is_direction) {
        return true;
    }
    inner.is_some_and(|e| {
        is_in(VIDEO, e)
            || is_in(MUSIC, e)
            || is_in(BOOK, e)
            || is_in(PICTURE, e)
            || is_in(DOCUMENT, e)
            || is_archive(e)
            || is_in(DISC_IMAGE, e)
    })
}

/// Programs that belong in a film: RARBG's 99-byte text file named like a program, and a
/// Blu-ray disc's Java menus.
fn excused(s: &Seen) -> bool {
    (s.clean_name == "rarbg_do_not_mirror.exe" && s.size < 1024)
        || (s.ext == "jar" && {
            // where a Blu-ray keeps them: `BDMV/JAR/...`
            let parts: Vec<&str> = s.clean_path.split(['/', '\\']).collect();
            parts.windows(2).any(|w| w[0] == "bdmv" && w[1] == "jar")
        })
}

/// A file about a password (not a scene release's `.nfo`, whatever the film is called).
fn about_password(s: &Seen) -> bool {
    if matches!(s.ext.as_str(), "nfo" | "sfv" | "md5" | "sha1") || is_archive(&s.ext) || is_in(VIDEO, &s.ext)
    {
        return false;
    }
    tokens(&s.clean_name).iter().any(|t| is_password_word(t))
}

/// "Password" in the languages fakes are written in (`mot de passe` gives `passe`).
fn is_password_word(t: &str) -> bool {
    matches!(
        t,
        "password"
            | "passwords"
            | "passwd"
            | "passwort"
            | "kennwort"
            | "pwd"
            | "pass"
            | "passe"
            | "unlock"
            | "unlocker"
            | "contraseña"
            | "contrasena"
            | "senha"
            | "parola"
            | "parolă"
            | "hasło"
            | "haslo"
            | "heslo"
            | "jelszó"
            | "jelszo"
            | "şifre"
            | "sifre"
            | "wachtwoord"
            | "lösenord"
            | "losenord"
            | "passord"
            | "adgangskode"
            | "salasana"
            | "пароль"
            | "密码"
            | "密碼"
            | "パスワード"
            | "비밀번호"
    )
}

/// A link file whose name says to download, watch or stream elsewhere.
fn says_elsewhere(clean_name: &str) -> bool {
    let toks = tokens(clean_name);
    toks.iter().enumerate().any(|(i, t)| {
        matches!(
            *t,
            "download"
                | "watch"
                | "stream"
                | "streaming"
                | "play"
                // a codec or a player to fetch, the classic way to get a program run
                | "codec"
                | "codecs"
                | "player"
                // the same in other languages
                | "descargar"
                | "descarga"
                | "télécharger"
                | "telecharger"
                | "regarder"
                | "herunterladen"
                | "ansehen"
                | "baixar"
                | "assistir"
                | "scarica"
                | "scaricare"
                | "guarda"
                | "pobierz"
                | "letöltés"
                | "скачать"
                | "смотреть"
        ) || is_password_word(t)
            || (*t == "click" && toks.get(i + 1) == Some(&"here"))
            || (*t == "full" && toks.get(i + 1) == Some(&"movie"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1_000_000;
    const YEAR: i32 = 2026;

    fn f(path: &str, size: u64) -> File<'_> {
        File { path, size, pad: false, wanted: true }
    }

    fn run(name: &str, files: &[File<'_>]) -> Verdict {
        check(name, files, false, YEAR)
    }

    fn rules(v: &Verdict) -> Vec<Rule> {
        v.sorted().iter().map(|f| f.rule).collect()
    }

    #[test]
    fn a_double_extension_ending_in_a_program_is_held_in_any_torrent() {
        for name in [
            "Film.mp4.exe",
            "Atomic Habits.epub.exe",
            "Film.mkv   .scr",
            "Film.mkv\u{200B}.exe",
            "Holiday.jpg.lnk",
            "Report.pdf.js",
        ] {
            let v = run("Some Thing", &[f(name, 2 * MB)]);
            assert_eq!(rules(&v), [Rule::DisguisedProgram], "{name}");
            assert_eq!(v.level(), Some(Level::Hold));
            assert_eq!(v.files_at(Level::Hold), [0]);
        }
        // a Mac app posing as a picture
        let v = run(
            "Sunset",
            &[f("Sunset.jpg.app/Contents/MacOS/Sunset", MB), f("Sunset.jpg.app/Contents/Info.plist", 1)],
        );
        assert_eq!(rules(&v), [Rule::DisguisedProgram]);
        // even in software, where programs are expected
        let v = run("Tool v2.1 x64", &[f("tool.exe", MB), f("readme.txt.exe", MB)]);
        assert_eq!(rules(&v), [Rule::DisguisedProgram]);
        assert_eq!(v.files_at(Level::Hold), [1]);
    }

    #[test]
    fn a_name_that_reads_backwards_is_held() {
        // shows as "Filmexe.mp4"
        let v = run("Film", &[f("Film\u{202E}4pm.exe", MB)]);
        assert_eq!(rules(&v), [Rule::DisguisedProgram]);
        assert_eq!(v.findings[0].file_name, "Film[U+202E]4pm.exe");
        // direction characters in a name that is not a program are left alone
        assert!(run("Film", &[f("Film\u{202E}4pm.mkv", 800 * MB)]).is_clean());
    }

    #[test]
    fn programs_in_films_music_and_books_are_held() {
        let film = [
            f("Movie.2020.1080p.BluRay.x264/Movie.mkv", 2_000 * MB),
            f("Movie.2020.1080p.BluRay.x264/Codec.exe", MB),
        ];
        let v = run("Movie.2020.1080p.BluRay.x264", &film);
        assert_eq!(rules(&v), [Rule::ProgramInMedia]);
        assert_eq!(v.files_at(Level::Hold), [1]);
        assert_eq!(v.findings[0].kind, Kind::Video);

        let album = [f("01 - Song.flac", 30 * MB), f("02 - Song.flac", 30 * MB), f("Player.exe", 2 * MB)];
        let v = run("Artist - Album (2019) [FLAC]", &album);
        assert_eq!((rules(&v), v.findings[0].kind), (vec![Rule::ProgramInMedia], Kind::Music));

        let book = [f("Book.epub", 3 * MB), f("Read me first.vbs", 1)];
        let v = run("Some Author - Book", &book);
        assert_eq!((rules(&v), v.findings[0].kind), (vec![Rule::ProgramInMedia], Kind::Book));

        // a Mac installer in a film
        let v = run("Movie 2021 720p WEB-DL", &[f("Movie.mkv", 900 * MB), f("Install Codec.pkg", MB)]);
        assert_eq!(rules(&v), [Rule::ProgramInMedia]);
    }

    #[test]
    fn rarbgs_text_file_and_blu_ray_menus_are_fine() {
        let v = run(
            "Movie.2018.1080p.BluRay.x264-RARBG",
            &[f("Movie.mp4", 2_000 * MB), f("RARBG_DO_NOT_MIRROR.exe", 99), f("RARBG.txt", 30)],
        );
        assert!(v.is_clean(), "{v:?}");
        // a big file of that name is a program
        let v = run(
            "Movie.2018.1080p.BluRay.x264",
            &[f("Movie.mp4", 2_000 * MB), f("RARBG_DO_NOT_MIRROR.exe", 2 * MB)],
        );
        assert_eq!(rules(&v), [Rule::ProgramInMedia]);
        // a whole Blu-ray disc
        let v = run(
            "Movie 2015 1080p Blu-ray AVC",
            &[f("Movie/BDMV/STREAM/00000.m2ts", 30_000 * MB), f("Movie/BDMV/JAR/00000/menu.jar", MB)],
        );
        assert!(v.is_clean(), "{v:?}");
    }

    #[test]
    fn software_games_and_courses_may_carry_programs() {
        for name in [
            "Editor 4.2.1 x64",
            "Paint Tool v12 for Mac",
            "Some Game-FitGirl",
            "Utility Portable",
            "App (macOS)",
        ] {
            let v = run(name, &[f("setup.exe", 50 * MB), f("app.dmg", 50 * MB), f("readme.txt", 1)]);
            assert!(v.is_clean(), "{name}: {v:?}");
        }
        // a course warns
        let v = run(
            "Udemy - Python Bootcamp",
            &[f("01 Intro.mp4", 200 * MB), f("02 Setup.mp4", 300 * MB), f("python-installer.exe", 25 * MB)],
        );
        assert_eq!(rules(&v), [Rule::ProgramInCourse]);
        assert_eq!(v.level(), Some(Level::Warn));
    }

    #[test]
    fn a_locked_archive_is_held() {
        let v = run(
            "New Movie 2026 1080p WEB-DL x264",
            &[f("New.Movie.rar", 1_200 * MB), f("Password.txt", 100), f("readme.url", 50)],
        );
        assert_eq!(rules(&v), [Rule::LockedArchive]);
        assert_eq!(v.files_at(Level::Hold), [0, 1]);
        // a scene release's .nfo is no password file, even for a film named Passengers
        let v = run(
            "Passengers.2016.1080p.BluRay.x264-GRP",
            &[f("passengers.rar", 1_000 * MB), f("passengers.r00", 1_000 * MB), f("passengers.nfo", 5_000)],
        );
        assert_eq!(rules(&v), [Rule::NoVideo], "video in an archive only warns");
        assert!(
            check(
                "Passengers.2016.1080p.BluRay.x264-GRP",
                &[f("p.rar", 1_000 * MB), f("p.nfo", 5)],
                true,
                YEAR
            )
            .is_clean()
        );
    }

    #[test]
    fn too_small_for_the_quality_claimed() {
        let cases = [
            ("Film 2019 2160p WEB-DL", 900 * MB, true),
            ("Film 2019 2160p WEB-DL", 4_000 * MB, false),
            ("Film.2019.1080p.BluRay", 250 * MB, true),
            ("Film.2019.1080p.BluRay", 1_500 * MB, false),
            ("Film.2019.720p.HDTV", 120 * MB, true),
            ("Film.2019.720p.HDTV", 700 * MB, false),
            ("Film (2019) DVDRip XviD", 60 * MB, true),
            ("Film (2019) DVDRip XviD", 700 * MB, false),
            // episodes, samples and trailers are small
            ("Show.S01E02.1080p.WEB", 250 * MB, false),
            ("Film.2019.1080p.Trailer", 40 * MB, false),
        ];
        for (name, size, small) in cases {
            let v = run(name, &[f("video.mkv", size)]);
            assert_eq!(rules(&v).contains(&Rule::TooSmall), small, "{name} {size}");
        }
        let v = run("Film.2019.1080p.BluRay", &[f("video.mkv", 250 * MB)]);
        assert_eq!(v.findings[0].number, 1080);
        assert_eq!(v.level(), Some(Level::Warn));
    }

    #[test]
    fn a_year_still_to_come() {
        let v = run("Sequel 2028 1080p WEB-DL", &[f("Sequel.mkv", 2_000 * MB)]);
        assert_eq!(rules(&v), [Rule::FutureYear]);
        assert_eq!(v.findings[0].number, 2028);
        // this year, a past one, and a title number far ahead
        assert!(run("Film 2026 1080p WEB-DL", &[f("a.mkv", 2_000 * MB)]).is_clean());
        assert!(run("Blade Runner 2049 (2017) 1080p BluRay", &[f("a.mkv", 9_000 * MB)]).is_clean());
        assert!(run("Space Odyssey 2099 1080p", &[f("a.mkv", 9_000 * MB)]).is_clean());
    }

    #[test]
    fn only_wmv_video() {
        let v = run("Film 2024 1080p WEB-DL", &[f("Film.wmv", 1_500 * MB)]);
        assert_eq!(rules(&v), [Rule::OnlyWmv]);
        assert!(
            run("Film 2024 1080p WEB-DL", &[f("Film.wmv", 1_500 * MB), f("Film.mkv", 1_500 * MB)]).is_clean()
        );
    }

    #[test]
    fn links_that_send_you_elsewhere() {
        let v =
            run("Film 2024 1080p WEB-DL", &[f("Film.mkv", 1_500 * MB), f("Watch Full Movie HD.url", 100)]);
        assert_eq!(rules(&v), [Rule::LinkElsewhere]);
        assert_eq!(v.files_at(Level::Warn), [1]);
        // a group's own link is fine
        assert!(
            run("Film 2024 1080p WEB-DL", &[f("Film.mkv", 1_500 * MB), f("Downloaded from Site.url", 100)])
                .is_clean()
        );
    }

    #[test]
    fn a_film_without_video() {
        let v = run("Film 2024 1080p WEB-DL", &[f("Film.iso", 1_500 * MB), f("cover.jpg", 50_000)]);
        assert_eq!(rules(&v), [Rule::NoVideo]);
        // picture packs claim 4K
        assert!(run("Nature Wallpapers 4K", &[f("a.jpg", 9 * MB), f("b.jpg", 9 * MB)]).is_clean());
        // music videos are video; an album is not a film
        assert!(run("Artist - Album (2020) [FLAC]", &[f("a.flac", 30 * MB)]).is_clean());
    }

    #[test]
    fn only_wanted_files_count() {
        let mut files = vec![f("Movie.mkv", 2_000 * MB), f("Codec.exe", MB)];
        files[1].wanted = false;
        assert!(run("Movie 2020 1080p BluRay", &files).is_clean());
        files[1].wanted = true;
        files[1].pad = true;
        assert!(run("Movie 2020 1080p BluRay", &files).is_clean());
        assert!(run("Anything", &[]).is_clean());
    }

    #[test]
    fn ordinary_torrents_are_clean() {
        let cases: &[(&str, &[(&str, u64)])] = &[
            (
                "Movie.2020.1080p.BluRay.x264-GRP",
                &[("Movie.mkv", 8_000 * MB), ("Movie.nfo", 3_000), ("Sample/sample.mkv", 50 * MB)],
            ),
            ("Show.S02.1080p.WEB-DL", &[("Show.S02E01.mkv", 1_200 * MB), ("Show.S02E02.mkv", 1_100 * MB)]),
            ("ubuntu-24.04.1-desktop-amd64.iso", &[("ubuntu-24.04.1-desktop-amd64.iso", 6_000 * MB)]),
            ("Artist - Album (2020) [MP3 320]", &[("01.mp3", 9 * MB), ("cover.jpg", MB), ("Album.m3u", 1)]),
            ("Linux Distro", &[("install.sh", 4_000), ("distro.tar.gz", 900 * MB)]),
            ("Author - Book [EPUB]", &[("Book.epub", 2 * MB), ("Book.pdf", 9 * MB)]),
            (
                "Film DVD 2004 PAL",
                &[("VIDEO_TS/VTS_01_1.VOB", 1_000 * MB), ("VIDEO_TS/VIDEO_TS.IFO", 10_000)],
            ),
            ("Documents", &[("report.pdf", MB), ("notes.txt", 10)]),
        ];
        for (name, files) in cases {
            let files: Vec<File<'_>> = files.iter().map(|(p, s)| f(p, *s)).collect();
            let v = run(name, &files);
            assert!(v.is_clean(), "{name}: {v:?}");
        }
    }

    #[test]
    fn hold_beats_warn_and_the_codes_round_trip() {
        let v = run(
            "Sequel 2028 1080p WEB-DL",
            &[f("Sequel.wmv", 100 * MB), f("Sequel.mp4.exe", MB), f("Watch here.url", 1)],
        );
        assert_eq!(v.level(), Some(Level::Hold));
        assert_eq!(v.sorted()[0].rule, Rule::DisguisedProgram);
        assert_eq!(v.codes(), "1,4,5,6,7");
        for r in Rule::ALL {
            assert_eq!(Rule::from_code(r.code()), Some(r));
        }
        assert_eq!(Rule::from_code(0), None);
    }

    #[test]
    fn names_are_shown_with_their_hidden_characters() {
        assert_eq!(shown_name("a\u{200B}b"), "a[U+200B]b");
        assert_eq!(shown_name("a\nb"), "a[U+000A]b");
        let long = "x".repeat(100);
        assert_eq!(shown_name(&long).chars().count(), 81);
        // a line or paragraph separator would start a line of its own, unmarked
        assert_eq!(shown_path("notes.txt\u{2028}Film.mp4.exe"), "notes.txt[U+2028]Film.mp4.exe");
        assert_eq!(shown_path("a\u{2029}b\u{85}c\u{E0041}d"), "a[U+2029]b[U+0085]c[U+E0041]d");
        // a name may not fake the Files tabs' mark
        assert_eq!(shown_path("\u{26A0} cover.jpg"), "[U+26A0] cover.jpg");
        // spaces may not push the type out of sight, and a long name keeps its end
        let padded = format!("Film.2025.1080p.mp4{}.exe", " ".repeat(200));
        assert_eq!(shown_name(&padded), "Film.2025.1080p.mp4 .exe");
        let deep = format!("{}/x.exe", "folder/".repeat(40));
        let s = shown_path(&deep);
        assert!(s.ends_with("/x.exe") && s.contains('…') && s.chars().count() == 73, "{s}");
        let long_name = format!("Film {}.mp4.exe", "x".repeat(200));
        assert!(shown_name(&long_name).ends_with("xx.mp4.exe"), "{}", shown_name(&long_name));
    }

    #[test]
    fn name_clues_read_the_usual_release_names() {
        assert!(is_episode_token("s01e02") && is_episode_token("s1e2") && is_episode_token("1x02"));
        assert!(!is_episode_token("x264") && !is_episode_token("s1") && !is_episode_token("sex"));
        assert!(has_version("tool v2") && has_version("tool 2.4.1") && has_version("v1.4"));
        assert!(!has_version("dd5.1 film") && !has_version("v8engine") && !has_version("h.264"));
        let c = name_clues("Movie.2019.1080p.BluRay.x264");
        assert!(c.film_like() && c.quality == 1080 && c.year == Some(2019) && !c.software);
        let c = name_clues("Show.S01E02.720p.HDTV");
        assert!(c.video_like() && !c.film_like());
        assert!(name_clues("Program 3.2.1 x64").software);
        assert!(!name_clues("Movie 2019 1080p x64").software, "a claimed quality wins");
    }

    /// Course words beside a claim of a film do not excuse a torrent of programs; a Blu-ray's
    /// Java menus are excused only where a disc keeps them.
    #[test]
    fn course_words_and_disc_folders_do_not_excuse_a_film_name() {
        let v = run("New Film 2025 1080p Lessons", &[f("New Film 2025 1080p.exe", 3 * MB)]);
        assert_eq!(v.level(), Some(Level::Hold), "{v:?}");
        let v = run("Udemy - Python Bootcamp 1080p", &[f("01 Intro.mp4", 500 * MB), f("setup.exe", 50 * MB)]);
        assert_eq!(rules(&v), [Rule::ProgramInCourse]);
        let film =
            |jar: &'static str| run("Film 2020 1080p BluRay", &[f("Film.m2ts", 8_000 * MB), f(jar, MB)]);
        assert!(film("BDMV/JAR/00000/menu.jar").is_clean());
        assert_eq!(film("Extras/bdmv/menu.jar").level(), Some(Level::Hold));
    }

    #[test]
    fn a_huge_file_list_is_quick() {
        let names: Vec<String> = (0..100_000).map(|i| format!("Folder/file {i}.mkv")).collect();
        let files: Vec<File<'_>> = names.iter().map(|n| f(n, MB)).collect();
        let t = std::time::Instant::now();
        let v = run("Pack 2020 1080p", &files);
        assert!(v.is_clean());
        // every one a program, half of them disguised (6 s in a release build when each was
        // looked for among the disguised ones)
        let names: Vec<String> = (0..100_000)
            .map(|i| if i % 2 == 0 { format!("Film/a{i}.mp4.exe") } else { format!("Film/a{i}.exe") })
            .collect();
        let files: Vec<File<'_>> = names.iter().map(|n| f(n, MB)).collect();
        let v = run("Film 2020 1080p", &files);
        assert_eq!(v.level(), Some(Level::Hold));
        // both lists take a few seconds in a debug build (over 5 s on a busy Mac's efficiency
        // cores); work that grows with the square of the files would take minutes here
        assert!(t.elapsed() < std::time::Duration::from_secs(20), "{:?}", t.elapsed());
    }

    #[test]
    fn a_film_named_torrent_with_only_a_program_is_held() {
        let v = run("New.Movie.2025.1080p.WEB-DL.x264", &[f("New.Movie.2025.1080p.WEB-DL.x264.exe", 3 * MB)]);
        assert_eq!(rules(&v), [Rule::ProgramInMedia, Rule::NoVideo]);
        assert_eq!(v.level(), Some(Level::Hold));
        let v = run("Show.S03E04.720p.HDTV", &[f("Show.S03E04.720p.HDTV.scr", 2 * MB), f("info.txt", 100)]);
        assert_eq!(v.level(), Some(Level::Hold));
        // video tools, software that claims 4K, and a DVD burner are left alone
        for name in ["4K Video Downloader+ 1.5", "Nero Burning ROM 2024 DVD", "Video Converter 2024 4K"] {
            assert!(run(name, &[f("setup.exe", 90 * MB), f("readme.txt", 1)]).is_clean(), "{name}");
        }
    }

    #[test]
    fn film_words_beat_software_and_course_words_in_the_name() {
        let codec = |name| run(name, &[f("Film.mkv", 1_400 * MB), f("Codec.exe", MB)]);
        for name in [
            "The.Setup.2018.BRRip.x264",
            "Training Day 2001 1080p BluRay",
            "Training Day 2001 1080p WEB-DL",
            "Portable 2020 720p WEBRip",
        ] {
            assert_eq!(rules(&codec(name)), [Rule::ProgramInMedia], "{name}");
        }
        // software and courses keep their programs
        assert!(run("Some Tool v2.1 x64", &[f("tool.exe", MB)]).is_clean());
        let v = run(
            "Udemy - Video Editing Masterclass 2024",
            &[f("01 Intro.mp4", 400 * MB), f("Editor Setup.exe", 80 * MB)],
        );
        assert_eq!(rules(&v), [Rule::ProgramInCourse]);
        // a plug-in with its sample library is software
        let v = run("Strings Library KONTAKT", &[f("Strings.wav", 900 * MB), f("Installer.exe", 9 * MB)]);
        assert!(v.is_clean(), "{v:?}");
    }

    #[test]
    fn a_sample_beside_a_locked_archive_does_not_make_a_film() {
        let v = run(
            "Big Film 2026 1080p WEB-DL",
            &[f("Sample/sample.mkv", 5 * MB), f("Big.Film.rar", 1_400 * MB), f("password.txt", 200)],
        );
        assert_eq!(rules(&v), [Rule::LockedArchive]);
        // nor is a film too small because of its sample
        let v = run(
            "Fine.Movie.2020.1080p.BluRay.x264",
            &[f("Fine.Movie.mkv", 8_000 * MB), f("Sample/fine.movie.sample.mkv", 40 * MB)],
        );
        assert!(v.is_clean(), "{v:?}");
    }

    #[test]
    fn disc_images_are_a_discs_video() {
        for name in ["Film 2015 1080p Blu-ray AVC ISO", "Film (2004) DVD9 PAL", "Film 2010 BD50 Untouched"] {
            assert!(run(name, &[f("Film.iso", 30_000 * MB)]).is_clean(), "{name}");
        }
        // a web release has no disc
        assert_eq!(rules(&run("Film 2024 1080p WEB-DL", &[f("Film.iso", 1_500 * MB)])), [Rule::NoVideo]);
        // a small one is too small
        assert_eq!(rules(&run("Film 2015 1080p Blu-ray ISO", &[f("Film.iso", 200 * MB)])), [Rule::TooSmall]);
    }

    #[test]
    fn a_scene_release_with_its_checksums_is_fine() {
        let mut files = vec![f("film.rar", 500 * MB), f("film.r00", 500 * MB), f("film.r01", 500 * MB)];
        let v = run("Film.2016.1080p.BluRay.x264-GRP", &files);
        assert_eq!(rules(&v), [Rule::NoVideo]);
        files.push(f("film.sfv", 300));
        assert!(run("Film.2016.1080p.BluRay.x264-GRP", &files).is_clean());
        // a password file still locks it
        files.push(f("Password.txt", 50));
        assert_eq!(rules(&run("Film.2016.1080p.BluRay.x264-GRP", &files)), [Rule::LockedArchive]);
    }

    #[test]
    fn a_programming_books_code_is_fine_but_not_a_program_beside_it() {
        let book = [
            f("Eloquent JavaScript.epub", 3 * MB),
            f("code/chapter_01/hello.js", 1_000),
            f("code/chapter_02/build.sh", 1_000),
            f("examples/run.bat", 1_000),
        ];
        assert!(run("Eloquent JavaScript [EPUB]", &book).is_clean());
        let mut fake = book.to_vec();
        fake.push(f("Read me first.vbs", 1_000));
        fake.push(f("Reader.exe", 2 * MB));
        let v = run("Eloquent JavaScript [EPUB]", &fake);
        assert_eq!(rules(&v), [Rule::ProgramInMedia]);
        assert_eq!(v.files_at(Level::Hold), [4, 5]);
        // a script outside a code folder is still a program in a book
        assert_eq!(
            rules(&run("Some Author - Book", &[f("Book.epub", 3 * MB), f("open.js", 100)])),
            [Rule::ProgramInMedia]
        );
    }

    #[test]
    fn more_disguises_and_programs() {
        for name in ["Film.mp4...exe", "Film.mp4__.scr", "Film.mkv.apk", "Album.flac.desktop", "Film.iso.exe"]
        {
            assert_eq!(rules(&run("Thing", &[f(name, MB)])), [Rule::DisguisedProgram], "{name}");
        }
        for name in
            ["Player.msc", "Watch.scf", "Codec.vhd", "Viewer.application", "Settings.settingcontent-ms"]
        {
            let v = run("Film 2020 1080p BluRay", &[f("Film.mkv", 2_000 * MB), f(name, MB)]);
            assert_eq!(rules(&v), [Rule::ProgramInMedia], "{name}");
        }
        // a CHM help file is an e-book format, not a program
        assert!(run("Author - Book", &[f("Book.chm", 3 * MB)]).is_clean());
    }

    #[test]
    fn passwords_and_links_in_other_languages() {
        for pw in ["contraseña.txt", "Mot de passe.txt", "jelszó.txt", "Пароль.txt", "密码.txt", "senha.txt"]
        {
            let v = run("Film 2026 1080p WEB-DL", &[f("Film.rar", 1_400 * MB), f(pw, 100)]);
            assert_eq!(rules(&v), [Rule::LockedArchive], "{pw}");
        }
        for link in ["Descargar aquí.url", "Codec.url", "Get the password here.url", "Скачать фильм.url"]
        {
            let v = run("Film 2024 1080p WEB-DL", &[f("Film.mkv", 1_500 * MB), f(link, 100)]);
            assert_eq!(rules(&v), [Rule::LinkElsewhere], "{link}");
        }
    }

    /// The sample pack (`tools/fake-check-samples/make_samples.py`): each sample as the trial's
    /// README says. Keep the two in step.
    #[test]
    fn the_sample_pack() {
        const KB: u64 = 1_000;
        let hold = Some(Level::Hold);
        let warn = Some(Level::Warn);
        type Case<'a> = (&'a str, &'a [(&'a str, u64)], Option<Level>, &'a [Rule]);
        let cases: &[Case<'_>] = &[
            (
                "New.Movie.2025.1080p.WEB-DL.x264",
                &[("New.Movie.2025.1080p.WEB-DL.x264.mp4.exe", 3 * MB), ("readme.txt", 2 * KB)],
                hold,
                &[Rule::DisguisedProgram, Rule::NoVideo],
            ),
            (
                "Holiday Video 2024",
                &[("Holiday Video 2024.mkv\u{200B}.exe", 2 * MB), ("cover.jpg", 80 * KB)],
                hold,
                &[Rule::DisguisedProgram],
            ),
            (
                "Big New Film 2026 1080p WEB-DL x264",
                &[("Big.New.Film.rar", 1_200 * MB), ("Password.txt", 100), ("Get the password here.url", 50)],
                hold,
                &[Rule::LockedArchive, Rule::LinkElsewhere],
            ),
            (
                "Old.Movie.2020.1080p.BluRay.x264",
                &[
                    ("Old.Movie.2020.1080p.BluRay.x264.mkv", 2_000 * MB),
                    ("Codec Installer.exe", MB),
                    ("Old.Movie.nfo", 3 * KB),
                ],
                hold,
                &[Rule::ProgramInMedia],
            ),
            (
                "Some Artist - Some Album (2019) [FLAC]",
                &[
                    ("01 - First Song.flac", 30 * MB),
                    ("02 - Second Song.flac", 32 * MB),
                    ("03 - Third Song.flac", 28 * MB),
                    ("Player.exe", 2 * MB),
                ],
                hold,
                &[Rule::ProgramInMedia],
            ),
            (
                "Some Author - Some Book [EPUB]",
                &[("Some Book.epub", 3 * MB), ("Read me first.vbs", KB)],
                hold,
                &[Rule::ProgramInMedia],
            ),
            (
                "Blockbuster 2029 1080p WEB-DL",
                &[("Blockbuster.2029.mkv", 200 * MB), ("Codec.exe", MB), ("Watch Full Movie HD.url", 100)],
                hold,
                &[Rule::ProgramInMedia, Rule::TooSmall, Rule::FutureYear, Rule::LinkElsewhere],
            ),
            (
                "Small.Film.2019.1080p.BluRay.x264",
                &[("Small.Film.2019.1080p.BluRay.x264.mkv", 250 * MB)],
                warn,
                &[Rule::TooSmall],
            ),
            (
                "Sequel 2028 1080p WEB-DL",
                &[("Sequel.2028.1080p.WEB-DL.mkv", 2_000 * MB)],
                warn,
                &[Rule::FutureYear],
            ),
            (
                "Some Film 2024 1080p WEB-DL",
                &[("Some.Film.2024.1080p.wmv", 1_500 * MB)],
                warn,
                &[Rule::OnlyWmv],
            ),
            (
                "Other Film 2024 1080p WEB-DL",
                &[("Other.Film.2024.1080p.mkv", 1_500 * MB), ("Watch Full Movie HD.url", 100)],
                warn,
                &[Rule::LinkElsewhere],
            ),
            (
                "Third Film 2024 1080p WEB-DL",
                &[("Third.Film.2024.iso", 1_500 * MB), ("cover.jpg", 50 * KB)],
                warn,
                &[Rule::NoVideo],
            ),
            (
                "Fourth.Film.2016.1080p.BluRay.x264-GRP",
                &[
                    ("fourth.film.rar", 1_000 * MB),
                    ("fourth.film.r00", 1_000 * MB),
                    ("fourth.film.nfo", 5 * KB),
                ],
                warn,
                &[Rule::NoVideo],
            ),
            (
                "Udemy - Python Bootcamp",
                &[("01 Intro.mp4", 200 * MB), ("02 Setup.mp4", 300 * MB), ("python-installer.exe", 25 * MB)],
                warn,
                &[Rule::ProgramInCourse],
            ),
            (
                "Fine.Movie.2020.1080p.BluRay.x264-GRP",
                &[
                    ("Fine.Movie.2020.1080p.BluRay.x264-GRP.mkv", 8_000 * MB),
                    ("Fine.Movie.nfo", 3 * KB),
                    ("Sample/sample.mkv", 50 * MB),
                ],
                None,
                &[],
            ),
            ("Editor 4.2.1 x64", &[("setup.exe", 50 * MB), ("readme.txt", KB)], None, &[]),
            (
                "Movie.2018.1080p.BluRay.x264-RARBG",
                &[
                    ("Movie.2018.1080p.BluRay.x264-RARBG.mp4", 2_000 * MB),
                    ("RARBG_DO_NOT_MIRROR.exe", 99),
                    ("RARBG.txt", 30),
                ],
                None,
                &[],
            ),
            (
                "Some Artist - Other Album (2020) [MP3 320]",
                &[("01 - Song.mp3", 9 * MB), ("02 - Song.mp3", 8 * MB), ("cover.jpg", MB)],
                None,
                &[],
            ),
        ];
        for (name, files, level, want) in cases {
            let files: Vec<File<'_>> = files.iter().map(|(p, s)| f(p, *s)).collect();
            let v = run(name, &files);
            assert_eq!((v.level(), rules(&v)), (*level, want.to_vec()), "{name}");
        }
    }
}
