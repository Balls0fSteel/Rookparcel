//! `NSImage`s from `frontend::icons`' embedded PNGs (D27) and from SF Symbols.
//!
//! A state or category icon is one 16-point image carrying the 16 and 32 pixel PNGs as two
//! representations, so a Retina screen draws the sharp one. The dark palette is a second image:
//! [`is_dark`] tells which one a view needs (by its effective appearance), and a view that
//! changes appearance asks again (`RPTableView` and `RPCanvas` redraw then). Images are made
//! once and kept for the thread's life, or until another icon pack is chosen.
//!
//! An icon pack (D91, `frontend::icon_pack`) replaces the state and sidebar icons it has, and
//! when it brings toolbar icons, the toolbar's SF Symbols for the icons it has: choosing a pack
//! is asking for its look. Its images come decoded by the frontend, as bitmaps, never through
//! AppKit's loaders. Preferences pages and menus keep their SF Symbols (D61).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::Arc;

use objc2::rc::Retained;
use objc2::{AnyThread, MainThreadMarker};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSBitmapFormat,
    NSBitmapImageRep, NSDeviceRGBColorSpace, NSImage, NSView,
};
use objc2_foundation::{NSArray, NSData, NSSize, NSString};
use rookparcel_frontend::geoip::Country;
use rookparcel_frontend::icon_pack::{self, Image, Kind};
use rookparcel_frontend::icons::{self, Icon, StateIcon, UiIcon};

use crate::commands::Command;

/// The cache's kinds of image.
const STATE: u8 = 0;
const UI: u8 = 1;
const TOOLBAR: u8 = 2;
const FLAG: u8 = 3;
/// A pack's toolbar icon (D91).
const PACK_TOOLBAR: u8 = 4;

thread_local! {
    static CACHE: RefCell<HashMap<(u8, u16, bool), Retained<NSImage>>> = RefCell::new(HashMap::new());
    /// `icon_pack::generation` when the cache was last emptied.
    static GENERATION: Cell<u64> = const { Cell::new(0) };
}

/// An image of `points` points from PNGs of the given pixel sizes (any that do not decode are
/// left out).
pub fn from_pngs(points: f64, pngs: &[&[u8]]) -> Retained<NSImage> {
    let size = NSSize::new(points, points);
    let image = NSImage::initWithSize(NSImage::alloc(), size);
    for png in pngs {
        if let Some(rep) = NSBitmapImageRep::imageRepWithData(&NSData::with_bytes(png)) {
            rep.setSize(size);
            image.addRepresentation(&rep);
        }
    }
    image
}

/// An image of `points` points from an icon pack's images (D91), each of its pixel sizes, or
/// `None` when the pack gave none (the built-in image is drawn).
fn from_pack(points: f64, images: &[Option<Arc<Image>>]) -> Option<Retained<NSImage>> {
    let size = NSSize::new(points, points);
    let mut image: Option<Retained<NSImage>> = None;
    for img in images.iter().flatten() {
        if let Some(rep) = bitmap(img.width, img.height, &img.rgba) {
            rep.setSize(size);
            image
                .get_or_insert_with(|| NSImage::initWithSize(NSImage::alloc(), size))
                .addRepresentation(&rep);
        }
    }
    image
}

/// The cached image `key`, if made since the icon pack last changed.
fn lookup(key: (u8, u16, bool)) -> Option<Retained<NSImage>> {
    let generation = icon_pack::generation();
    if GENERATION.with(|g| g.replace(generation)) != generation {
        // another icon pack (D91): its icons are made again (the flags are not in packs)
        CACHE.with(|c| c.borrow_mut().retain(|k, _| k.0 == FLAG));
    }
    CACHE.with(|c| c.borrow().get(&key).cloned())
}

fn cached(key: (u8, u16, bool), make: impl FnOnce() -> Retained<NSImage>) -> Retained<NSImage> {
    if let Some(i) = lookup(key) {
        return i;
    }
    let i = make();
    CACHE.with(|c| c.borrow_mut().insert(key, i.clone()));
    i
}

/// A torrent state, tracker or network icon at 16 points: the icon pack's, else the built-in.
pub fn state(icon: StateIcon, dark: bool) -> Retained<NSImage> {
    cached((STATE, icon as u16, dark), || {
        from_pack(16.0, &[icon.from_pack(16, dark), icon.from_pack(32, dark)])
            .unwrap_or_else(|| from_pngs(16.0, &[icon.themed_png(16, dark), icon.themed_png(32, dark)]))
    })
}

/// A category, tab, page or menu icon at 16 points: the icon pack's, else the built-in.
pub fn ui(icon: UiIcon, dark: bool) -> Retained<NSImage> {
    cached((UI, icon as u16, dark), || {
        from_pack(16.0, &[icon.from_pack(16, dark), icon.from_pack(32, dark)])
            .unwrap_or_else(|| from_pngs(16.0, &[icon.themed_png(16, dark), icon.themed_png(32, dark)]))
    })
}

/// A toolbar PNG at 24 points (the fallback for a missing SF Symbol).
pub fn toolbar(icon: Icon, dark: bool) -> Retained<NSImage> {
    cached((TOOLBAR, icon as u16, dark), || from_pngs(24.0, &[icon.png(24, dark), icon.png(48, dark)]))
}

/// The icon pack's toolbar icon at 24 points (D91), described for VoiceOver; `None` when the
/// pack in use lacks it.
fn pack_toolbar(icon: Icon, description: &str, dark: bool) -> Option<Retained<NSImage>> {
    let key = (PACK_TOOLBAR, icon as u16, dark);
    if let Some(i) = lookup(key) {
        return Some(i);
    }
    let i = from_pack(24.0, &[icon.from_pack(24, dark), icon.from_pack(48, dark)])?;
    i.setAccessibilityDescription(Some(&NSString::from_str(description)));
    CACHE.with(|c| c.borrow_mut().insert(key, i.clone()));
    Some(i)
}

/// Whether the icon pack in use brings toolbar icons (the toolbar then shows them, D91).
pub fn pack_has_toolbar() -> bool {
    icon_pack::current().is_some_and(|p| p.has_kind(Kind::Toolbar))
}

/// A peer country's flag (D82): 16 × 12 points, with the 16 and the 32 pixel wide flags as
/// its representations (`icons::flag_rgba`), the same in either appearance, described by the
/// country's English name.
pub fn flag(country: Country) -> Retained<NSImage> {
    cached((FLAG, country.index() as u16, false), || {
        let size = NSSize::new(16.0, 12.0);
        let image = NSImage::initWithSize(NSImage::alloc(), size);
        // there is no Country column: VoiceOver reads the flag as the country's name
        image.setAccessibilityDescription(Some(&NSString::from_str(country.name())));
        for width in [16, 32] {
            let (w, h, rgba) = icons::flag_rgba(country, width);
            if let Some(rep) = bitmap(w, h, &rgba) {
                rep.setSize(size);
                image.addRepresentation(&rep);
            }
        }
        image
    })
}

/// A bitmap of `w` × `h` pixels from straight-alpha RGBA rows.
fn bitmap(w: u32, h: u32, rgba: &[u8]) -> Option<Retained<NSBitmapImageRep>> {
    let (w, h) = (w as usize, h as usize);
    let row = w * 4;
    if w == 0 || h == 0 || rgba.len() < row * h {
        return None;
    }
    // SAFETY: no planes: AppKit allocates the pixels itself, 8-bit RGBA meshed (not planar),
    // with straight alpha as the rows are; the colour space name is AppKit's constant.
    let rep = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bitmapFormat_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            std::ptr::null_mut(),
            w as isize,
            h as isize,
            8,
            4,
            true,
            false,
            NSDeviceRGBColorSpace,
            NSBitmapFormat::AlphaNonpremultiplied,
            row as isize,
            32,
        )
    }?;
    let data = rep.bitmapData();
    let stride = usize::try_from(rep.bytesPerRow()).ok()?;
    if data.is_null() || stride < row {
        return None;
    }
    for (y, line) in rgba.chunks_exact(row).take(h).enumerate() {
        // SAFETY: AppKit's buffer holds `h` rows of `stride` bytes; each gets `row <= stride`
        // bytes from a line of that length, and the two do not overlap.
        unsafe { std::ptr::copy_nonoverlapping(line.as_ptr(), data.add(y * stride), row) };
    }
    Some(rep)
}

/// The application icon at `points` points, from every exported size.
pub fn app_icon(points: f64) -> Retained<NSImage> {
    let pngs: Vec<&[u8]> = icons::APP_SIZES.iter().filter_map(|&s| icons::app_png(s)).collect();
    from_pngs(points, &pngs)
}

/// An SF Symbol (a template image, tinted by the control), described for VoiceOver.
pub fn symbol(name: &str, description: &str) -> Option<Retained<NSImage>> {
    NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str(name),
        Some(&NSString::from_str(description)),
    )
}

/// The toolbar PNG standing in for a command's symbol.
fn toolbar_icon(cmd: Command) -> Option<Icon> {
    Some(match cmd {
        Command::AddTorrent => Icon::AddTorrent,
        Command::AddUrl => Icon::AddUrl,
        Command::CreateTorrent => Icon::Create,
        Command::Remove => Icon::Remove,
        Command::Start => Icon::Start,
        Command::Pause => Icon::Pause,
        Command::Stop => Icon::Stop,
        Command::QueueUp => Icon::Up,
        Command::QueueDown => Icon::Down,
        Command::Preferences => Icon::Preferences,
        Command::Rss => Icon::Rss,
        _ => return None,
    })
}

/// A command's toolbar image: the icon pack's (D91), else its SF Symbol, else its D27 PNG. A
/// pack's image is in the application's appearance of now: the toolbar's items get theirs again
/// when that changes (`Ui::refresh_toolbar_images`).
pub fn command(cmd: Command, description: &str, mtm: MainThreadMarker) -> Option<Retained<NSImage>> {
    let pack = toolbar_icon(cmd).filter(|_| pack_has_toolbar());
    if let Some(i) = pack.and_then(|i| pack_toolbar(i, description, app_is_dark(mtm))) {
        return Some(i);
    }
    menu_command(cmd, description, mtm)
}

/// Menus keep their SF Symbols even with a custom toolbar pack (D61).
pub fn menu_command(cmd: Command, description: &str, mtm: MainThreadMarker) -> Option<Retained<NSImage>> {
    crate::symbols::command(cmd)
        .and_then(|n| symbol(n, description))
        .or_else(|| toolbar_icon(cmd).map(|i| toolbar(i, app_is_dark(mtm))))
}

/// Whether `a` is a dark appearance.
pub fn dark_of(a: &NSAppearance) -> bool {
    // SAFETY: the two names are AppKit's constants.
    let names = unsafe { [NSAppearanceNameAqua, NSAppearanceNameDarkAqua] };
    let best = a.bestMatchFromAppearancesWithNames(&NSArray::from_slice(&names));
    // SAFETY: as above.
    best.is_some_and(|b| &*b == unsafe { NSAppearanceNameDarkAqua })
}

/// Whether `view` draws in a dark appearance now.
pub fn is_dark(view: &NSView) -> bool {
    dark_of(&view.effectiveAppearance())
}

/// Whether the application as a whole is dark now.
pub fn app_is_dark(mtm: MainThreadMarker) -> bool {
    dark_of(&objc2_app_kit::NSApplication::sharedApplication(mtm).effectiveAppearance())
}
