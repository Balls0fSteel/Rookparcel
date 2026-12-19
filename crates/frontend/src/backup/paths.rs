//! The folders a backup's paths are in ([`roots`]) and moving them to this computer's
//! ([`apply`]): the Preferences folders, the IP filter file, the Add dialog's recent folders,
//! each torrent's save folder (and a magnet's waiting one), and the RSS filters' folders.
//!
//! A root is the deepest folder every path of one drive (or volume, or share) is in:
//! `C:\Users\u` for `C:\Users\u\Downloads` and `C:\Users\u\Videos`. A root from another
//! system (a Windows path on Linux, a Unix one on Windows) must get a folder here; one that
//! is only missing here may keep its path. The portable folder a backup came from is a root of
//! its own.

use std::path::Path;

use super::Backup;
use crate::rss::RssDownloader;

/// The zip path of the RSS file.
const RSS: &str = "settings/rss.dat";

/// A folder the backup's paths are in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Root {
    /// The folder as the backup writes it.
    pub from: String,
    /// How many paths are in it.
    pub uses: usize,
    /// A path of the other system: it cannot be kept.
    pub foreign: bool,
    /// It is not there on this computer.
    pub missing: bool,
    /// The folder to propose: the same one when it is on this system, else nothing (the user
    /// picks).
    pub proposed: Option<String>,
}

/// Whether `p` is a Windows path (`C:\x`, `C:/x`, `\\server\share`).
pub fn is_windows_path(p: &str) -> bool {
    let b = p.as_bytes();
    (b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':') || p.starts_with("\\\\")
}

/// Whether `p` is relative to a portable folder (`./x`, `.\x`).
fn is_relative(p: &str) -> bool {
    p == "." || p.starts_with("./") || p.starts_with(".\\")
}

/// The path's parts: a Windows path splits at both separators and keeps its drive (lower
/// case compares), a Unix one at `/`.
fn parts(p: &str) -> Vec<&str> {
    let windows = is_windows_path(p);
    p.split(|c| c == '/' || (windows && c == '\\')).filter(|s| !s.is_empty()).collect()
}

fn same_part(a: &str, b: &str, windows: bool) -> bool {
    if windows { a.eq_ignore_ascii_case(b) } else { a == b }
}

/// How many leading parts identify a path's volume: a drive, a share, `/Volumes/X`,
/// `/media/<user>/X`, `/run/media/<user>/X`, `/mnt/X`, else the first folder.
fn volume_len(p: &str, parts: &[&str]) -> usize {
    if p.starts_with("\\\\") {
        return 2.min(parts.len());
    }
    if is_windows_path(p) {
        return 1;
    }
    match parts {
        ["Volumes" | "mnt", ..] => 2,
        ["media", ..] => 3,
        ["run", "media", ..] => 4,
        _ => 1,
    }
    .min(parts.len())
}

/// Joins `parts` as a path: below `base` (in the `windows` style) when given, else as a whole
/// path of its own style (a drive's, a share's (`unc`) or a Unix one).
fn join(base: Option<&str>, parts: &[&str], windows: bool, unc: bool) -> String {
    let sep = if windows { "\\" } else { "/" };
    match base {
        Some(b) => {
            let b = b.trim_end_matches(['/', '\\']);
            match (parts.is_empty(), b.is_empty()) {
                (true, true) => sep.to_owned(),
                (true, false) if windows && b.ends_with(':') => format!("{b}\\"),
                (true, false) => b.to_owned(),
                (false, _) => format!("{b}{sep}{}", parts.join(sep)),
            }
        }
        None if unc => format!("\\\\{}", parts.join("\\")),
        None if windows && parts.len() == 1 => format!("{}\\", parts[0]),
        None if windows => parts.join("\\"),
        None => format!("/{}", parts.join("/")),
    }
}

/// Every path of the backup, as written.
pub fn all_paths(b: &Backup) -> Vec<String> {
    let mut b = b.clone();
    let mut out = Vec::new();
    visit(&mut b, |p| {
        out.push(p.to_owned());
        None
    });
    out
}

/// Calls `f` with each path of the backup; a `Some` answer replaces it.
fn visit(b: &mut Backup, mut f: impl FnMut(&str) -> Option<String>) {
    let mut one = |v: &mut String| {
        if !v.trim().is_empty() {
            if let Some(n) = f(v) {
                *v = n;
            }
        }
    };
    for (k, v) in &mut b.settings {
        if crate::profile::is_path_key(k) {
            if k == "add.recent_dirs" {
                let mut list: Vec<String> = v.split('|').map(str::to_owned).collect();
                list.iter_mut().for_each(&mut one);
                *v = list.join("|");
            } else {
                one(v);
            }
        }
    }
    for t in &mut b.torrents {
        let mut save = t.record.save_path().to_owned();
        one(&mut save);
        t.record.set_save_path(save);
        // renamed files are inside the save folder: a restore puts any that is not there (D36)
        for (suffix, v) in &mut t.prefs {
            if suffix == "awaiting" {
                one(v);
            }
        }
    }
    if let Some(data) = b.files.get_mut(RSS) {
        if let Some(mut rss) = RssDownloader::from_bencode(data) {
            let before: Vec<String> = rss.filters.iter().map(|x| x.save_in.clone()).collect();
            rss.filters.iter_mut().for_each(|x| one(&mut x.save_in));
            if rss.filters.iter().map(|x| &x.save_in).ne(before.iter()) {
                *data = rss.to_bencode();
            }
        }
    }
}

/// The backup's roots, for a computer running Windows when `windows`.
pub fn roots(b: &Backup, windows: bool) -> Vec<Root> {
    let portable = b.manifest.portable_root.clone();
    // the paths by volume, each volume's common parts so far
    let mut groups: Vec<(String, Vec<String>, usize, bool)> = Vec::new();
    let mut relative = 0usize;
    for p in all_paths(b) {
        if is_relative(&p) {
            relative += 1;
            continue;
        }
        if let Some(root) = portable.as_deref().filter(|r| inside(&p, r)) {
            match groups.iter_mut().find(|(k, _, _, portable)| *portable && k == root) {
                Some(g) => g.2 += 1,
                None => groups.push((root.to_owned(), Vec::new(), 1, true)),
            }
            continue;
        }
        let ps = parts(&p);
        let win = is_windows_path(&p);
        let vol = volume_len(&p, &ps);
        let unc = p.starts_with("\\\\");
        let key = join(None, &ps[..vol], win, unc);
        match groups.iter_mut().find(|(k, ..)| same_part(k, &key, win)) {
            Some((_, common, uses, _)) => {
                let n = common.iter().zip(&ps).take_while(|(a, b)| same_part(a, b, win)).count().max(vol);
                common.truncate(n);
                *uses += 1;
            }
            None => groups.push((key, ps.iter().map(|s| s.to_string()).collect(), 1, false)),
        }
    }
    let mut out: Vec<Root> = groups
        .into_iter()
        .map(|(key, common, uses, is_portable)| {
            let from = if is_portable {
                key
            } else {
                let win = is_windows_path(&key);
                let refs: Vec<&str> = common.iter().map(String::as_str).collect();
                join(None, &refs, win, key.starts_with("\\\\"))
            };
            root(from, uses, windows)
        })
        .collect();
    if relative > 0 {
        out.push(Root { from: ".".to_owned(), uses: relative, foreign: true, missing: true, proposed: None });
    }
    out
}

fn root(from: String, uses: usize, windows: bool) -> Root {
    let foreign = is_windows_path(&from) != windows;
    let missing = foreign || !Path::new(&from).is_dir();
    let proposed = (!foreign).then(|| from.clone());
    Root { from, uses, foreign, missing, proposed }
}

/// Whether `p` is `root` or inside it.
pub fn inside(p: &str, root: &str) -> bool {
    let win = is_windows_path(root);
    let (pp, rp) = (parts(p), parts(root));
    is_windows_path(p) == win && pp.len() >= rp.len() && pp.iter().zip(&rp).all(|(a, b)| same_part(a, b, win))
}

/// `p` moved from `from` to `to` (a folder of this computer, `windows` style), or `None`
/// when it is not inside `from`. A `.` root takes the relative paths.
pub fn moved(p: &str, from: &str, to: &str, windows: bool) -> Option<String> {
    if from == "." {
        let rest = p.strip_prefix('.')?.trim_start_matches(['/', '\\']);
        let rest: Vec<&str> = rest.split(['/', '\\']).filter(|s| !s.is_empty()).collect();
        return is_relative(p).then(|| join(Some(to), &rest, windows, false));
    }
    if !inside(p, from) {
        return None;
    }
    let skip = parts(from).len();
    let ps = parts(p);
    Some(join(Some(to), &ps[skip..], windows, false))
}

/// Moves every path of the backup from each `(from, to)` root to its new folder, deepest root
/// first; paths in no root stay as they are.
pub fn apply(b: &mut Backup, mapping: &[(String, String)], windows: bool) {
    let mut mapping: Vec<&(String, String)> = mapping.iter().filter(|(f, t)| f != t).collect();
    mapping.sort_by_key(|(f, _)| std::cmp::Reverse(parts(f).len()));
    if mapping.is_empty() {
        return;
    }
    visit(b, |p| mapping.iter().find_map(|(f, t)| moved(p, f, t, windows)));
    if let Some((_, to)) = mapping.iter().find(|(f, _)| Some(f) == b.manifest.portable_root.as_ref()) {
        b.manifest.portable_root = Some(to.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_and_unix_paths_move() {
        assert_eq!(
            moved(r"C:\Users\u\Downloads\TV", r"C:\Users\u", "/home/u", false).as_deref(),
            Some("/home/u/Downloads/TV")
        );
        assert_eq!(moved(r"c:\users\U\x", r"C:\Users\u", "/home/u", false).as_deref(), Some("/home/u/x"));
        assert_eq!(
            moved("/home/u/Downloads", "/home/u", r"D:\Data", true).as_deref(),
            Some(r"D:\Data\Downloads")
        );
        assert_eq!(moved("/home/u", "/home/u", r"D:\Data", true).as_deref(), Some(r"D:\Data"));
        assert_eq!(moved("/home/other", "/home/u", "/x", false), None);
        // case matters on Unix
        assert_eq!(moved("/home/U/a", "/home/u", "/x", false), None);
        assert_eq!(
            moved("./Downloads/a", ".", "/mnt/stick", false).as_deref(),
            Some("/mnt/stick/Downloads/a")
        );
        assert_eq!(moved(r".\Downloads", ".", r"E:\R", true).as_deref(), Some(r"E:\R\Downloads"));
        assert_eq!(
            moved(r"\\nas\share\tv", r"\\nas\share", "/mnt/nas", false).as_deref(),
            Some("/mnt/nas/tv")
        );
    }

    #[test]
    fn roots_group_by_volume() {
        let mut b = Backup {
            settings: vec![
                ("dir.download".into(), r"C:\Users\u\Downloads".into()),
                ("add.recent_dirs".into(), r"C:\Users\u\Videos|D:\Media\TV".into()),
                ("ui.theme".into(), "dark".into()),
            ],
            ..Backup::default()
        };
        let r = roots(&b, false);
        let froms: Vec<&str> = r.iter().map(|r| r.from.as_str()).collect();
        assert_eq!(froms, [r"C:\Users\u", r"D:\Media\TV"]);
        assert!(r.iter().all(|r| r.foreign && r.proposed.is_none()));
        assert_eq!(r[0].uses, 2);
        apply(
            &mut b,
            &[(r"C:\Users\u".into(), "/home/u".into()), (r"D:\Media\TV".into(), "/srv/tv".into())],
            false,
        );
        assert_eq!(b.setting("dir.download"), Some("/home/u/Downloads"));
        assert_eq!(b.setting("add.recent_dirs"), Some("/home/u/Videos|/srv/tv"));
        assert_eq!(b.setting("ui.theme"), Some("dark"));
        let r = roots(&b, false);
        assert!(r.iter().all(|r| !r.foreign), "{r:?}");
    }

    #[test]
    fn volumes() {
        let b = Backup {
            settings: vec![
                ("dir.download".into(), "/Volumes/Big/Downloads".into()),
                ("dir.completed".into(), "/Volumes/Small/Done".into()),
                ("dir.torrents".into(), "/Users/u/Torrents".into()),
            ],
            ..Backup::default()
        };
        let froms: Vec<String> = roots(&b, false).into_iter().map(|r| r.from).collect();
        assert_eq!(froms, ["/Volumes/Big/Downloads", "/Volumes/Small/Done", "/Users/u/Torrents"]);
    }
}
