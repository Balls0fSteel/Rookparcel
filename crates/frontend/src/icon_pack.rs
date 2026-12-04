//! Icon packs (D91, `docs/ICON-PACKS.md`): folders of PNG files that replace built-in icons,
//! one by one, in every GUI.
//!
//! A pack is `icons/<id>/` in the application root ([`set_root`]): `pack.ini` (`name=`,
//! `author=`, `version=`, `license=`, `url=`) and the subfolders `toolbar`, `states` and `ui`,
//! each with an optional `-dark` twin, holding `<size>/<artwork id>.png`, the layout of our own
//! exports. Any subset is a pack: what it lacks stays built in.
//!
//! The files are someone else's, so they are read carefully: an ID of `[a-z0-9-]`, only the
//! listed folders and the artwork IDs the programs know, no links followed, at most
//! [`MAX_FILES`] files of [`MAX_FILE`] bytes and [`MAX_PACK`] bytes in all, and every image
//! through [`crate::icons::decode_png_limited`] at [`MAX_SIDE`] pixels at most. Nothing is
//! read while Built-in is chosen; a chosen pack's images are decoded when first asked for and
//! kept ([`Pack::image`]).
//!
//! The pack in use is process-wide ([`select`], [`current`]); every GUI asks
//! [`crate::icons`]' helpers, which try it before the embedded image. What went wrong (a
//! missing pack, a refused file) waits in [`take_notices`] for the GUI's log.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use crate::icons::{Icon, PngError, StateIcon, UiIcon, decode_png_limited};

/// The folder of packs in the application root.
pub const PACKS_DIR: &str = "icons";
/// The longest pack ID (the Web UI themes' rule).
pub const MAX_ID: usize = 40;
/// The widest or tallest image read from a pack, in pixels.
pub const MAX_SIDE: u32 = 256;
/// The largest file read from a pack, in bytes.
pub const MAX_FILE: u64 = 1 << 20;
/// The most images one pack may hold (every icon at five sizes, light and dark, fits).
pub const MAX_FILES: usize = 600;
/// The most bytes one pack's images may take together.
pub const MAX_PACK: u64 = 16 << 20;
/// The largest `pack.ini` read.
const MAX_INI: u64 = 4096;
/// The longest `pack.ini` value kept, in characters.
const MAX_VALUE: usize = 200;
/// The most entries looked at in one folder of a pack, so a huge folder costs little.
const MAX_ENTRIES: usize = 2000;
/// The most packs listed.
const MAX_PACKS: usize = 100;
/// The largest size folder a pack may have.
const MAX_SIZE_DIR: u32 = 256;

/// The icons a pack can replace.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    /// The toolbar ([`Icon`]): the folder `toolbar`.
    Toolbar,
    /// The torrent, tracker and network states ([`StateIcon`]): `states`.
    State,
    /// The navigation symbols and menu icons ([`UiIcon`]): `ui`.
    Ui,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Toolbar, Kind::State, Kind::Ui];

    /// The pack's folder for this kind, light or dark.
    pub fn folder(self, dark: bool) -> &'static str {
        match (self, dark) {
            (Kind::Toolbar, false) => "toolbar",
            (Kind::Toolbar, true) => "toolbar-dark",
            (Kind::State, false) => "states",
            (Kind::State, true) => "states-dark",
            (Kind::Ui, false) => "ui",
            (Kind::Ui, true) => "ui-dark",
        }
    }

    /// Whether `name` is an artwork ID of this kind.
    pub fn knows(self, name: &str) -> bool {
        match self {
            Kind::Toolbar => Icon::ALL.iter().any(|i| i.name() == name),
            Kind::State => StateIcon::ALL.iter().any(|i| i.name() == name),
            Kind::Ui => UiIcon::ALL.iter().any(|i| i.name() == name),
        }
    }
}

/// An image of a pack: straight-alpha RGBA rows.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// What `pack.ini` says about a pack; `name` is the ID when it names none.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct PackInfo {
    pub id: String,
    pub name: String,
    pub author: String,
    pub version: String,
    pub license: String,
    pub url: String,
}

/// Why a pack could not be opened.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum PackError {
    /// The ID breaks the rules ([`valid_id`]).
    BadId,
    /// No folder of packs is known ([`set_root`] was not called).
    NoRoot,
    /// There is no such folder (or it is a link).
    Missing,
    /// The folder holds no image the programs know.
    Empty,
}

impl std::fmt::Display for PackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            PackError::BadId => "not a valid pack name (a-z, 0-9 and -, at most 40)",
            PackError::NoRoot => "no folder of icon packs",
            PackError::Missing => "the folder is missing",
            PackError::Empty => "the folder holds no icon Rookparcel knows",
        })
    }
}

/// Whether `id` may name a pack: 1 to [`MAX_ID`] characters of `a-z`, `0-9` and `-`.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID
        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// A directory that is not a link (Windows' junctions count as links).
fn real_dir(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink())
}

/// A file's length, when it is a regular file and not a link.
fn real_file_len(p: &Path) -> Option<u64> {
    let m = std::fs::symlink_metadata(p).ok()?;
    (m.is_file() && !m.file_type().is_symlink()).then_some(m.len())
}

/// Reads at most `max` bytes of a regular file; `None` for a link, a bigger file or an error.
fn read_capped(p: &Path, max: u64) -> Option<Vec<u8>> {
    if real_file_len(p)? > max {
        return None;
    }
    let mut out = Vec::new();
    std::fs::File::open(p).ok()?.take(max + 1).read_to_end(&mut out).ok()?;
    (out.len() as u64 <= max).then_some(out)
}

/// `pack.ini`'s fields; unknown keys, comments and section lines are skipped, control
/// characters dropped and values cut at 200 characters.
pub fn parse_ini(id: &str, text: &str) -> PackInfo {
    let mut info = PackInfo { id: id.to_owned(), ..PackInfo::default() };
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else { continue };
        let value: String = value.trim().chars().filter(|c| !c.is_control()).take(MAX_VALUE).collect();
        let field = match key.trim().to_ascii_lowercase().as_str() {
            "name" => &mut info.name,
            "author" => &mut info.author,
            "version" => &mut info.version,
            "license" => &mut info.license,
            "url" => &mut info.url,
            _ => continue,
        };
        *field = value.trim().to_owned();
    }
    if info.name.is_empty() {
        info.name = id.to_owned();
    }
    info
}

fn read_info(dir: &Path, id: &str) -> PackInfo {
    let text = read_capped(&dir.join("pack.ini"), MAX_INI).unwrap_or_default();
    // a BOM some editors write
    let text = String::from_utf8_lossy(&text);
    parse_ini(id, text.trim_start_matches('\u{feff}'))
}

/// The packs in `packs_dir` (the `icons` folder), sorted by name: every folder with a valid ID
/// that is not a link. Only `pack.ini` is read.
pub fn list(packs_dir: &Path) -> Vec<PackInfo> {
    let Ok(entries) = std::fs::read_dir(packs_dir) else { return Vec::new() };
    let mut out: Vec<PackInfo> = entries
        .take(MAX_ENTRIES)
        .flatten()
        .filter_map(|e| {
            let id = e.file_name().into_string().ok()?;
            let dir = e.path();
            (valid_id(&id) && real_dir(&dir)).then(|| read_info(&dir, &id))
        })
        .take(MAX_PACKS)
        .collect();
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.id.cmp(&b.id)));
    out
}

type Key = (Kind, bool, String);
type Cache = HashMap<(Kind, String, u32, bool), Option<Arc<Image>>>;

/// An opened pack: which images it has (its files are read when first asked for).
pub struct Pack {
    pub info: PackInfo,
    dir: PathBuf,
    /// The sizes each icon has, ascending.
    sizes: HashMap<Key, Vec<u32>>,
    /// The images handed out, by kind, ID, pixel size and palette (`None`: none usable).
    cache: Mutex<Cache>,
    /// The files that did not decode: not read again for another size or palette, and named in
    /// the log once.
    refused: Mutex<HashSet<PathBuf>>,
}

impl std::fmt::Debug for Pack {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pack").field("info", &self.info).field("images", &self.files()).finish()
    }
}

impl Pack {
    /// Opens `packs_dir/id`, listing the images it has. Files over [`MAX_FILE`], other names,
    /// and anything past [`MAX_FILES`] or [`MAX_PACK`] are left out (with a notice).
    pub fn open(packs_dir: &Path, id: &str) -> Result<Pack, PackError> {
        if !valid_id(id) {
            return Err(PackError::BadId);
        }
        let dir = packs_dir.join(id);
        if !real_dir(packs_dir) || !real_dir(&dir) {
            return Err(PackError::Missing);
        }
        let info = read_info(&dir, id);
        let mut sizes: HashMap<Key, Vec<u32>> = HashMap::new();
        let (mut files, mut bytes, mut full) = (0usize, 0u64, false);
        'kinds: for kind in Kind::ALL {
            for dark in [false, true] {
                let sub = dir.join(kind.folder(dark));
                if !real_dir(&sub) {
                    continue;
                }
                let Ok(size_dirs) = std::fs::read_dir(&sub) else { continue };
                for size_dir in size_dirs.take(MAX_ENTRIES).flatten() {
                    // only a folder named as the size is read later (`16`, not `016` or `+16`): any
                    // other name is not this folder, whose checks would not cover what is read
                    let Some(px) = size_dir
                        .file_name()
                        .to_str()
                        .and_then(|s| s.parse::<u32>().ok().filter(|px| px.to_string() == s))
                    else {
                        continue;
                    };
                    let path = size_dir.path();
                    if !(1..=MAX_SIZE_DIR).contains(&px) || !real_dir(&path) {
                        continue;
                    }
                    let Ok(pngs) = std::fs::read_dir(&path) else { continue };
                    for png in pngs.take(MAX_ENTRIES).flatten() {
                        let file = png.file_name();
                        let Some(name) = file.to_str().and_then(|f| f.strip_suffix(".png")) else {
                            continue;
                        };
                        if !kind.knows(name) {
                            continue;
                        }
                        let Some(len) = real_file_len(&png.path()) else { continue };
                        if len > MAX_FILE {
                            notice(format!(
                                "{id}: {} is over 1 MiB and is not read",
                                rel(kind, dark, px, name)
                            ));
                            continue;
                        }
                        if files == MAX_FILES || bytes + len > MAX_PACK {
                            full = true;
                            break 'kinds;
                        }
                        files += 1;
                        bytes += len;
                        sizes.entry((kind, dark, name.to_owned())).or_default().push(px);
                    }
                }
            }
        }
        if full {
            notice(format!("{id}: more than {MAX_FILES} images or 16 MiB; the rest is not read"));
        }
        if sizes.is_empty() {
            return Err(PackError::Empty);
        }
        for v in sizes.values_mut() {
            v.sort_unstable();
            v.dedup();
        }
        Ok(Pack { info, dir, sizes, cache: Mutex::new(HashMap::new()), refused: Mutex::new(HashSet::new()) })
    }

    /// The number of image files indexed.
    pub fn files(&self) -> usize {
        self.sizes.values().map(Vec::len).sum()
    }

    /// Whether the pack has any image of `kind` (the Mac shows a pack's toolbar instead of its
    /// symbols only when it has one).
    pub fn has_kind(&self, kind: Kind) -> bool {
        self.sizes.keys().any(|(k, _, _)| *k == kind)
    }

    /// Whether the pack has `name` of `kind` at any size, in either palette.
    pub fn has(&self, kind: Kind, name: &str) -> bool {
        [false, true].iter().any(|&d| self.sizes.contains_key(&(kind, d, name.to_owned())))
    }

    /// `name` of `kind` as a `px` pixels square, from the dark files with `dark` when the icon
    /// has any (else the light ones): the image at that size; else the nearest larger one,
    /// shrunk; else the largest smaller one, enlarged (a pack of 16 px images still fills a
    /// Retina or 200 % slot, if softly). `None` when the pack lacks the icon or
    /// its file does not decode (the caller draws the built-in one).
    pub fn image(&self, kind: Kind, name: &str, px: u32, dark: bool) -> Option<Arc<Image>> {
        let px = px.clamp(1, MAX_SIDE);
        let key = (kind, name.to_owned(), px, dark);
        if let Some(hit) = self.cache.lock().ok()?.get(&key) {
            return hit.clone();
        }
        let made = self.make(kind, name, px, dark).map(Arc::new);
        self.cache.lock().ok()?.insert(key, made.clone());
        made
    }

    fn make(&self, kind: Kind, name: &str, px: u32, dark: bool) -> Option<Image> {
        let palettes: &[bool] = if dark { &[true, false] } else { &[false] };
        let (palette, sizes) =
            palettes.iter().find_map(|&d| self.sizes.get(&(kind, d, name.to_owned())).map(|s| (d, s)))?;
        let pick = if sizes.contains(&px) {
            px
        } else {
            sizes.iter().copied().find(|&s| s > px).or_else(|| sizes.last().copied())?
        };
        let path = self.dir.join(kind.folder(palette)).join(pick.to_string()).join(format!("{name}.png"));
        if self.refused.lock().ok()?.contains(&path) {
            return None;
        }
        let where_ = || format!("{}: {}", self.info.id, rel(kind, palette, pick, name));
        let problem = match read_capped(&path, MAX_FILE) {
            None => format!("{} could not be read", where_()),
            Some(bytes) => match decode_png_limited(&bytes, MAX_SIDE) {
                Ok((w, h, rgba)) => return Some(fit(&Image { width: w, height: h, rgba }, px)),
                Err(e) => format!("{} is not used: {}", where_(), png_reason(e)),
            },
        };
        notice(problem);
        self.refused.lock().ok()?.insert(path);
        None
    }
}

fn rel(kind: Kind, dark: bool, px: u32, name: &str) -> String {
    format!("{}/{px}/{name}.png", kind.folder(dark))
}

fn png_reason(e: PngError) -> &'static str {
    match e {
        PngError::NotPng => "not a PNG file",
        PngError::Truncated => "the file is cut short",
        PngError::Corrupt => "the file is damaged",
        PngError::TooLarge => "larger than 256 × 256 pixels",
        PngError::SixteenBit => "16-bit PNGs are not read; save it with 8 bits per channel",
        PngError::Interlaced => "interlaced PNGs are not read; save it without interlacing",
    }
}

// ---- the pack in use ---------------------------------------------------------------------------

static ROOT: RwLock<Option<PathBuf>> = RwLock::new(None);
static CURRENT: RwLock<Option<Arc<Pack>>> = RwLock::new(None);
static GENERATION: AtomicU64 = AtomicU64::new(0);
static NOTICES: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn notice(text: String) {
    if let Ok(mut n) = NOTICES.lock() {
        if n.len() < 100 {
            n.push(text);
        }
    }
}

/// What went wrong with packs since the last call, for the GUI's log.
pub fn take_notices() -> Vec<String> {
    NOTICES.lock().map(|mut n| std::mem::take(&mut *n)).unwrap_or_default()
}

/// Sets the application root whose `icons` folder holds the packs (Win32's `app_root`, the
/// default profile's folder in GTK and on the Mac). Called once at start, before [`select`].
pub fn set_root(root: &Path) {
    if let Ok(mut r) = ROOT.write() {
        *r = Some(root.join(PACKS_DIR));
    }
}

/// The folder of packs, once [`set_root`] has been called.
pub fn packs_dir() -> Option<PathBuf> {
    ROOT.read().ok()?.clone()
}

/// The packs installed, sorted by name (read when Preferences opens; empty without a root).
pub fn installed() -> Vec<PackInfo> {
    packs_dir().map(|d| list(&d)).unwrap_or_default()
}

/// The pack in use, if any.
pub fn current() -> Option<Arc<Pack>> {
    CURRENT.read().ok()?.clone()
}

/// The ID of the pack in use, empty for Built-in.
pub fn current_id() -> String {
    current().map(|p| p.info.id.clone()).unwrap_or_default()
}

/// A counter that changes whenever [`select`] changes the pack, for caches of drawn images.
pub fn generation() -> u64 {
    GENERATION.load(Ordering::Relaxed)
}

/// Uses the pack `id` (`ui.icon_pack`; empty for Built-in) from now on, reading its folder
/// again even when it is the one in use. Returns whether the GUI must redraw its icons:
/// `false` only when Built-in stays Built-in. A pack that cannot be opened leaves Built-in in
/// use, with a notice.
pub fn select(id: &str) -> bool {
    let id = id.trim();
    let next = if id.is_empty() {
        None
    } else {
        match packs_dir().ok_or(PackError::NoRoot).and_then(|d| Pack::open(&d, id)) {
            Ok(p) => Some(Arc::new(p)),
            Err(e) => {
                notice(format!("Icon pack {id}: {e}; the built-in icons are used"));
                None
            }
        }
    };
    let Ok(mut cur) = CURRENT.write() else { return false };
    if cur.is_none() && next.is_none() {
        return false;
    }
    *cur = next;
    GENERATION.fetch_add(1, Ordering::Relaxed);
    true
}

/// The image `name` of `kind` from the pack in use (see [`Pack::image`]).
pub fn image(kind: Kind, name: &str, px: u32, dark: bool) -> Option<Arc<Image>> {
    current()?.image(kind, name, px, dark)
}

/// The Icons drop-down's entries: Built-in (an empty key) and each installed pack by name;
/// `chosen` too when it is set but no longer installed, so the choice is not lost unseen.
pub fn choices(chosen: &str, built_in: &str) -> Vec<(String, String)> {
    let mut out = vec![(String::new(), built_in.to_owned())];
    out.extend(installed().into_iter().map(|p| (p.id, p.name)));
    let chosen = chosen.trim();
    if !chosen.is_empty() && !out.iter().any(|(k, _)| k == chosen) {
        out.push((chosen.to_owned(), chosen.to_owned()));
    }
    out
}

// ---- scaling -----------------------------------------------------------------------------------

/// `img` as a `px` pixels square: scaled so its longer side is `px` (area averaging, in
/// premultiplied alpha so edges keep their colour), the shorter one centred.
pub fn fit(img: &Image, px: u32) -> Image {
    let (w, h) = (img.width.max(1), img.height.max(1));
    let side = w.max(h);
    let (nw, nh) = if side != px {
        let s = px as f64 / side as f64;
        (((w as f64 * s).round() as u32).clamp(1, px), ((h as f64 * s).round() as u32).clamp(1, px))
    } else {
        (w, h)
    };
    let scaled = if (nw, nh) == (w, h) { img.rgba.clone() } else { resample(img, nw, nh) };
    if (nw, nh) == (px, px) {
        return Image { width: px, height: px, rgba: scaled };
    }
    let mut out = vec![0u8; (px * px * 4) as usize];
    let (x0, y0) = ((px - nw) / 2, (px - nh) / 2);
    for y in 0..nh {
        let from = (y * nw * 4) as usize;
        let to = (((y0 + y) * px + x0) * 4) as usize;
        out[to..to + (nw * 4) as usize].copy_from_slice(&scaled[from..from + (nw * 4) as usize]);
    }
    Image { width: px, height: px, rgba: out }
}

/// For each of `n_out` cells, the source pixels it covers out of `n_in` and how much of each.
fn spans(n_in: u32, n_out: u32) -> Vec<Vec<(usize, f32)>> {
    let scale = n_in as f64 / n_out as f64;
    (0..n_out)
        .map(|i| {
            let (a, b) = (i as f64 * scale, (i + 1) as f64 * scale);
            let mut v = Vec::new();
            let mut x = a.floor() as u32;
            while (x as f64) < b && x < n_in {
                let cover = (b.min(x as f64 + 1.0) - a.max(x as f64)) / scale;
                if cover > 0.0 {
                    v.push((x as usize, cover as f32));
                }
                x += 1;
            }
            v
        })
        .collect()
}

/// `img` resampled to `nw` × `nh` by area averaging in premultiplied alpha (enlarging, each
/// cell takes the source pixel it lies in, blended where it straddles two).
fn resample(img: &Image, nw: u32, nh: u32) -> Vec<u8> {
    let (w, h) = (img.width as usize, img.height as usize);
    // premultiplied, as floats
    let pre: Vec<[f32; 4]> = img
        .rgba
        .chunks_exact(4)
        .map(|p| {
            let a = p[3] as f32 / 255.0;
            [p[0] as f32 * a, p[1] as f32 * a, p[2] as f32 * a, p[3] as f32]
        })
        .collect();
    let (xs, ys) = (spans(w as u32, nw), spans(h as u32, nh));
    // across, then down
    let mut across = vec![[0f32; 4]; nw as usize * h];
    for y in 0..h {
        for (ox, span) in xs.iter().enumerate() {
            let mut acc = [0f32; 4];
            for &(x, k) in span {
                let p = pre[y * w + x];
                for c in 0..4 {
                    acc[c] += p[c] * k;
                }
            }
            across[y * nw as usize + ox] = acc;
        }
    }
    let mut out = Vec::with_capacity((nw * nh * 4) as usize);
    for span in &ys {
        for ox in 0..nw as usize {
            let mut acc = [0f32; 4];
            for &(y, k) in span {
                let p = across[y * nw as usize + ox];
                for c in 0..4 {
                    acc[c] += p[c] * k;
                }
            }
            let a = acc[3];
            let un = |v: f32| if a > 0.0 { (v * 255.0 / a).round().clamp(0.0, 255.0) as u8 } else { 0 };
            out.extend_from_slice(&[un(acc[0]), un(acc[1]), un(acc[2]), a.round().clamp(0.0, 255.0) as u8]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scratch folder removed when dropped.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Scratch {
            let p = std::env::temp_dir().join(format!(
                "rp-icon-pack-{tag}-{}-{:?}",
                std::process::id(),
                std::thread::current().id()
            ));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            Scratch(p)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn put(root: &Path, rel: &str, bytes: &[u8]) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, bytes).unwrap();
    }

    #[test]
    fn ids_follow_the_rule() {
        for ok in ["bold-1-2", "a", "x9", &"a".repeat(40)] {
            assert!(valid_id(ok), "{ok}");
        }
        for bad in ["", "Bold", "a b", "../x", "a.b", "a_b", &"a".repeat(41), "é"] {
            assert!(!valid_id(bad), "{bad}");
        }
    }

    #[test]
    fn the_ini_is_read_leniently() {
        let i = parse_ini("p", "; comment\n[pack]\nName = Bold 1.2 \nauthor=Me\r\nurl=x\u{7}y\nnonsense\n");
        assert_eq!((i.name.as_str(), i.author.as_str(), i.url.as_str()), ("Bold 1.2", "Me", "xy"));
        assert_eq!(parse_ini("p", "").name, "p");
        assert_eq!(parse_ini("p", &format!("name={}", "n".repeat(500))).name.len(), MAX_VALUE);
    }

    #[test]
    fn a_pack_is_indexed_and_its_images_fall_back() {
        let s = Scratch::new("index");
        let start = Icon::Start.png(32, false);
        let start_dark = Icon::Start.png(16, true);
        put(&s.0, "p/pack.ini", b"name=Test\n");
        put(&s.0, "p/toolbar/32/start.png", start);
        put(&s.0, "p/toolbar-dark/16/start.png", start_dark);
        put(&s.0, "p/states/16/seeding.png", StateIcon::Seeding.png(16));
        // left out: an unknown ID, a wrong folder, a size that is not a number or not written
        // as one (the folder read later would be `24/`, not this one), not a .png
        put(&s.0, "p/toolbar/32/nonsense.png", start);
        put(&s.0, "p/other/32/start.png", start);
        put(&s.0, "p/toolbar/big/start.png", start);
        put(&s.0, "p/toolbar/024/start.png", start);
        put(&s.0, "p/toolbar/+24/start.png", start);
        put(&s.0, "p/toolbar/24/start.bmp", start);
        let pack = Pack::open(&s.0, "p").unwrap();
        assert_eq!(pack.info.name, "Test");
        assert_eq!(pack.files(), 3, "{pack:?}");
        assert!(pack.has_kind(Kind::Toolbar) && pack.has_kind(Kind::State) && !pack.has_kind(Kind::Ui));
        // the exact size
        let exact = pack.image(Kind::Toolbar, "start", 32, false).unwrap();
        assert_eq!((exact.width, exact.height), (32, 32));
        assert_eq!(exact.rgba, crate::icons::decode_png(start).unwrap().2);
        // a smaller size: the 32 px shrunk
        let small = pack.image(Kind::Toolbar, "start", 24, false).unwrap();
        assert_eq!((small.width, small.height, small.rgba.len()), (24, 24, 24 * 24 * 4));
        assert!(small.rgba.chunks(4).any(|p| p[3] > 200));
        // a larger one: the 32 px enlarged to fill it
        let big = pack.image(Kind::Toolbar, "start", 64, false).unwrap();
        assert_eq!((big.width, big.height), (64, 64));
        let opaque = |i: &Image| i.rgba.chunks(4).filter(|p| p[3] > 128).count();
        let (o32, o64) = (opaque(&exact), opaque(&big));
        assert!(o64 > o32 * 3 && o64 < o32 * 5, "{o32} {o64}");
        // dark: its own file; a state without dark files takes the light one
        let dark = pack.image(Kind::Toolbar, "start", 16, true).unwrap();
        assert_eq!(dark.rgba, crate::icons::decode_png(start_dark).unwrap().2);
        assert!(pack.image(Kind::State, "seeding", 16, true).is_some());
        // what the pack lacks
        assert!(pack.image(Kind::Toolbar, "pause", 24, false).is_none());
        assert!(pack.image(Kind::Ui, "general", 16, false).is_none());
        // cached: the file may go
        std::fs::remove_file(s.0.join("p/toolbar/32/start.png")).unwrap();
        assert!(pack.image(Kind::Toolbar, "start", 32, false).is_some());
    }

    #[test]
    fn bad_files_are_refused_and_said() {
        let s = Scratch::new("bad");
        put(&s.0, "q/states/16/seeding.png", b"\x89PNG\r\n\x1a\nnot really");
        put(&s.0, "q/states/16/error.png", &vec![0u8; (MAX_FILE + 1) as usize]);
        let pack = Pack::open(&s.0, "q").unwrap();
        assert_eq!(pack.files(), 1);
        assert!(pack.image(Kind::State, "seeding", 16, false).is_none());
        // the same file asked for at another size and in the dark palette: not said again
        assert!(pack.image(Kind::State, "seeding", 32, false).is_none());
        assert!(pack.image(Kind::State, "seeding", 16, true).is_none());
        let n = take_notices();
        assert_eq!(n.iter().filter(|t| t.starts_with("q: states/16/seeding.png")).count(), 1, "{n:?}");
        assert!(n.iter().any(|t| t.contains("error.png") && t.contains("1 MiB")), "{n:?}");
        assert!(n.iter().any(|t| t.contains("seeding.png")), "{n:?}");
        assert_eq!(Pack::open(&s.0, "nope").unwrap_err(), PackError::Missing);
        assert_eq!(Pack::open(&s.0, "../q").unwrap_err(), PackError::BadId);
        put(&s.0, "empty/pack.ini", b"name=Empty");
        assert_eq!(Pack::open(&s.0, "empty").unwrap_err(), PackError::Empty);
    }

    #[test]
    fn packs_are_listed_by_name() {
        let s = Scratch::new("list");
        put(&s.0, "zeta/pack.ini", b"name=Alpha\n");
        put(&s.0, "beta/toolbar/16/start.png", Icon::Start.png(16, false));
        put(&s.0, "Bad Name/pack.ini", b"name=No\n");
        put(&s.0, "file.txt", b"");
        let got: Vec<(String, String)> = list(&s.0).into_iter().map(|p| (p.id, p.name)).collect();
        assert_eq!(got, [("zeta".to_owned(), "Alpha".to_owned()), ("beta".to_owned(), "beta".to_owned())]);
        assert!(list(&s.0.join("missing")).is_empty());
    }

    #[test]
    fn fit_shrinks_in_premultiplied_alpha() {
        // red opaque beside transparent black: the shrunk pixel is half-opaque pure red, not
        // a dark fringe
        let img = Image { width: 2, height: 2, rgba: [[255, 0, 0, 255], [0, 0, 0, 0]].repeat(2).concat() };
        let one = fit(&img, 1);
        assert_eq!(one.rgba, [255, 0, 0, 128]);
        // a non-square image keeps its shape, centred
        let wide = Image { width: 4, height: 2, rgba: vec![255; 32] };
        let f = fit(&wide, 2);
        assert_eq!((f.width, f.height), (2, 2));
        assert_eq!(f.rgba[..8], [255; 8]);
        assert_eq!(f.rgba[8..], [0; 8]);
        // 3 to 2: every source pixel counted once in all
        let grey = Image { width: 3, height: 3, rgba: vec![200; 36] };
        assert!(fit(&grey, 2).rgba.iter().all(|&v| v == 200));
        // enlarged: one pixel fills the square, two become halves
        assert_eq!(
            fit(&Image { width: 1, height: 1, rgba: vec![9, 8, 7, 255] }, 3).rgba,
            [9, 8, 7, 255].repeat(9)
        );
        let pair = Image { width: 2, height: 1, rgba: vec![255, 0, 0, 255, 0, 0, 255, 255] };
        let f = fit(&pair, 4);
        assert_eq!(f.rgba[..8], [0; 8], "the top row is empty: the image is 4 x 2, centred");
        assert_eq!(
            f.rgba[16..32],
            [[255, 0, 0, 255], [255, 0, 0, 255], [0, 0, 255, 255], [0, 0, 255, 255]].concat()
        );
    }
}
