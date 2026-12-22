//! The GUIs' icons, shared by the Win32 and GTK clients.
//!
//! - The state icons ([`StateIcon`]): the bold UI artwork's PNG exports
//!   (`assets/ui-icon-explorations/png{,-dark}/bold/<size>/<id>.png`, decisions D27-D30),
//!   embedded. The toolbar images ([`Icon`]): the toolbar set's exports
//!   (`assets/toolbar-icons/png{,-dark}/<size>/<id>.png`, candidate C of 2026-12-02). Which state icon a torrent, tracker or the network indicator shows is
//!   [`crate::status::status_icon`], [`tracker_icon`] and [`network_icon`]; this table (state
//!   to asset name) is the same for both GUIs. Each comes in the light palette and the dark one
//!   (for a dark GTK theme). The Win32 toolbar wants pixels, so [`toolbar_bgra`] decodes its
//!   PNG ([`decode_png`]).
//! - The navigation symbols ([`UiIcon`]): the category list's, the detail tabs' and the
//!   Preferences pages', from the same exports.
//! - The Rookparcel application icon's PNG exports ([`app_png`], for the GTK client's window,
//!   tray and desktop entries). The Win32 client embeds the same family's `.ico` as the
//!   executable's icon resource (`crates/win32/build.rs`). The family in use is named once, in
//!   `assets/patina-icons/app-icon.txt` (see `assets/patina-icons/INTEGRATION.md`).
//!
//! Otherwise the PNGs are decoded by the toolkits (Windows' icon loader, GDK's texture loader).
//!
//! An icon pack (D91, [`crate::icon_pack`]) replaces any of the toolbar, state and navigation
//! icons: each GUI asks `from_pack` first and draws the embedded image when it gets `None`.
//! Pack files are decoded here only ([`decode_png_limited`]), never by the toolkits' loaders.

use std::sync::Arc;

use rookparcel_core::{PeerSourceState, TrackerStatus};

use crate::icon_pack::{self, Image, Kind};

use crate::detail::Tab;
use crate::lang::S;
use crate::status::Category;

/// The pixel sizes the state icons are embedded at.
pub const STATE_SIZES: [u32; 4] = [16, 20, 24, 32];

/// The state icon size to use for `want` pixels (16 scaled to the screen): the largest
/// embedded size that fits, 16 at least. 100 %, 125 %, 150 % and 200 % get theirs exactly.
pub fn state_size(want: u32) -> u32 {
    STATE_SIZES.iter().rev().copied().find(|&s| s <= want).unwrap_or(STATE_SIZES[0])
}

/// One export of the bold UI artwork: `$dir` is `png` (light palette) or `png-dark`.
macro_rules! bold_png {
    ($dir:literal, $size:literal, $file:literal) => {
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/ui-icon-explorations/",
            $dir,
            "/bold/",
            $size,
            "/",
            $file,
            ".png"
        ))
    };
}

/// An enum of small icons embedded at [`STATE_SIZES`], each named after its artwork ID.
macro_rules! small_icons {
    ($(#[$enum_doc:meta])* $name:ident { $($(#[$doc:meta])* $variant:ident => $file:literal,)* }) => {
        $(#[$enum_doc])*
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
        pub enum $name {
            $($(#[$doc])* $variant,)*
        }

        impl $name {
            pub const ALL: [$name; [$($file),*].len()] = [$($name::$variant,)*];

            /// The artwork ID.
            pub fn name(self) -> &'static str {
                match self {
                    $($name::$variant => $file,)*
                }
            }

            /// The light-palette PNG at [`state_size`]`(size)` pixels: 8-bit RGBA, straight alpha.
            pub fn png(self, size: u32) -> &'static [u8] {
                self.themed_png(size, false)
            }

            /// The PNG at [`state_size`]`(size)` pixels, in the dark palette with `dark`.
            pub fn themed_png(self, size: u32, dark: bool) -> &'static [u8] {
                let i = STATE_SIZES.iter().position(|&s| s == state_size(size)).unwrap_or(0);
                let all: [[&'static [u8]; 4]; 2] = match self {
                    $($name::$variant => [
                        [
                            bold_png!("png", 16, $file),
                            bold_png!("png", 20, $file),
                            bold_png!("png", 24, $file),
                            bold_png!("png", 32, $file),
                        ],
                        [
                            bold_png!("png-dark", 16, $file),
                            bold_png!("png-dark", 20, $file),
                            bold_png!("png-dark", 24, $file),
                            bold_png!("png-dark", 32, $file),
                        ],
                    ],)*
                };
                all[dark as usize][i]
            }
        }
    };
}

small_icons! {
    /// A state icon (`manifest.json`'s `runtime` list in `assets/ui-icon-explorations`).
    /// [`StateIcon::ALL`] is in declaration order, so `icon as usize` is an index into it (the
    /// Win32 image list's order).
    StateIcon {
    // torrents: the branches of `status::status_text`
    Downloading => "downloading",
    ForceDownloading => "force-downloading",
    Seeding => "seeding",
    ForceSeeding => "force-seeding",
    DownloadingMetadata => "downloading-metadata",
    ForceDownloadingMetadata => "force-downloading-metadata",
    CheckingFiles => "checking-files",
    CheckingResumeData => "checking-resume-data",
    QueuedChecking => "queued-checking",
    QueuedResumeChecking => "queued-resume-checking",
    QueuedDownload => "queued-download",
    QueuedSeed => "queued-seed",
    PausedIncomplete => "paused-incomplete",
    PausedComplete => "paused-complete",
    StoppedIncomplete => "stopped-incomplete",
    /// "Finished": stopped and complete.
    StoppedComplete => "stopped-complete",
    Moving => "moving",
    Error => "error",
    // trackers (the Trackers tab)
    TrackerNotContacted => "tracker-not-contacted",
    TrackerWorking => "tracker-working",
    TrackerUpdating => "tracker-updating",
    TrackerError => "tracker-error",
    // the status bar's network indicator
    /// An incoming connection has been seen.
    NetworkOk => "network-ok",
    /// None seen yet (not proof that the port is closed).
    NetworkNoIncoming => "network-no-incoming",
    /// The torrent Auto Shutdown waits for (D118), taking turns with its state's icon.
    AutoShutdown => "power",
    }
}

small_icons! {
    /// A symbol beside a text: the category list, the detail tabs and the Preferences pages
    /// ([`category_icon`], [`tab_icon`], [`page_icon`]), and menu items. [`UiIcon::ALL`] is in
    /// declaration order, so `icon as usize` is an index into it (the Win32 image lists').
    UiIcon {
    // the category list
    AllTorrents => "all-torrents",
    Downloading => "downloading",
    Completed => "completed",
    Active => "active",
    Inactive => "inactive",
    /// The Suspicious entry (D93, the fake download check): the bold set's warning sign.
    Suspicious => "suspicious",
    Labels => "labels",
    Feeds => "rss",
    // the detail tabs (General is also the Preferences page)
    General => "general",
    Trackers => "trackers",
    Peers => "peers",
    Pieces => "pieces",
    Files => "files",
    Speed => "speed",
    Logger => "logger",
    // the Preferences pages
    Appearance => "appearance",
    Directories => "directories",
    Connection => "connection",
    Bandwidth => "bandwidth",
    BitTorrent => "bittorrent",
    Queueing => "queueing",
    Scheduler => "scheduler",
    WebUi => "web-ui",
    Advanced => "advanced",
    DiskCache => "disk",
    /// Preferences > Gaming (D80).
    Gaming => "gaming",
    // menu items (with Labels, Feeds, Bandwidth and Advanced above)
    AddTorrent => "add-torrent",
    AddUrl => "add-url",
    CreateTorrent => "create-torrent",
    Remote => "remote",
    Preferences => "preferences",
    About => "about",
    Power => "power",
    OpenFolder => "open-folder",
    ForceStart => "force-start",
    Start => "start",
    Pause => "pause",
    Stop => "stop",
    QueueUp => "queue-up",
    QueueDown => "queue-down",
    QueueTop => "queue-top",
    QueueBottom => "queue-bottom",
    Remove => "remove",
    DeleteData => "delete-data",
    Recheck => "recheck",
    Reannounce => "reannounce",
    SetLocation => "set-location",
    DownloadLimit => "download-limit",
    UploadLimit => "upload-limit",
    NewLabel => "new-label",
    RemoveLabel => "remove-label",
    Properties => "properties",
    AddFeed => "add-feed",
    Refresh => "refresh",
    Download => "download",
    PriorityHigh => "priority-high",
    PriorityNormal => "priority-normal",
    PriorityLow => "priority-low",
    Skip => "skip",
    SelectAll => "select-all",
    ClearSelection => "clear-selection",
    // revision 8: drawn for the menus and No Label
    Website => "website",
    CheckUpdates => "check-updates",
    Notices => "notices",
    Import => "import",
    Window => "window",
    Edit => "edit",
    FeedDisabled => "feed-disabled",
    NoLabel => "no-label",
    // the UI Lock page (D71), from the bold set's lock
    Lock => "lock",
    }
}

/// The file priority menu items' icons, in [`crate::detail::PRIORITIES`] order.
pub const PRIORITY_ICONS: [UiIcon; 4] =
    [UiIcon::PriorityHigh, UiIcon::PriorityNormal, UiIcon::PriorityLow, UiIcon::Skip];

/// A category list entry's icon ([`Category::All`] is the Torrents entry).
pub fn category_icon(category: Category) -> UiIcon {
    match category {
        Category::All => UiIcon::AllTorrents,
        Category::Downloading => UiIcon::Downloading,
        Category::Completed => UiIcon::Completed,
        Category::Active => UiIcon::Active,
        Category::Inactive => UiIcon::Inactive,
    }
}

/// A detail tab's icon.
pub fn tab_icon(tab: Tab) -> UiIcon {
    match tab {
        Tab::General => UiIcon::General,
        Tab::Trackers => UiIcon::Trackers,
        Tab::Peers => UiIcon::Peers,
        Tab::Pieces => UiIcon::Pieces,
        Tab::Files => UiIcon::Files,
        Tab::Speed => UiIcon::Speed,
        Tab::Logger => UiIcon::Logger,
    }
}

/// A Preferences page's icon, by its title; `None` for a page without one.
pub fn page_icon(title: S) -> Option<UiIcon> {
    Some(match title {
        S::PageGeneral => UiIcon::General,
        S::PageUi => UiIcon::Appearance,
        S::PageDirectories => UiIcon::Directories,
        S::PageConnection => UiIcon::Connection,
        S::PageBandwidth => UiIcon::Bandwidth,
        S::PageBitTorrent => UiIcon::BitTorrent,
        // a cap on the line's traffic: Bandwidth's icon (D108)
        S::PageTransferCap => UiIcon::Bandwidth,
        S::PageQueueing => UiIcon::Queueing,
        S::PageScheduler => UiIcon::Scheduler,
        S::PageWebUi => UiIcon::WebUi,
        S::PageGaming => UiIcon::Gaming,
        S::PageAdvanced => UiIcon::Advanced,
        S::PageDiskCache => UiIcon::DiskCache,
        S::PageTrackers => UiIcon::Trackers,
        S::PageRunProgram => UiIcon::Advanced,
        S::PageUiLock => UiIcon::Lock,
        _ => return None,
    })
}

/// A tracker row's icon.
pub fn tracker_icon(status: TrackerStatus) -> StateIcon {
    match status {
        TrackerStatus::NotContacted => StateIcon::TrackerNotContacted,
        TrackerStatus::Working => StateIcon::TrackerWorking,
        TrackerStatus::Updating => StateIcon::TrackerUpdating,
        TrackerStatus::Error => StateIcon::TrackerError,
    }
}

/// A peer source's row in the Trackers tab (issue #16), in the trackers' icons: grey while it
/// does nothing.
pub fn source_icon(state: PeerSourceState) -> StateIcon {
    match state {
        PeerSourceState::Working => StateIcon::TrackerWorking,
        PeerSourceState::Waiting => StateIcon::TrackerUpdating,
        PeerSourceState::NotWorking => StateIcon::TrackerError,
        PeerSourceState::Idle | PeerSourceState::Disabled | PeerSourceState::Private => {
            StateIcon::TrackerNotContacted
        }
    }
}

/// The status bar's network indicator (`SessionStats::has_incoming_connections`).
pub fn network_icon(has_incoming_connections: bool) -> StateIcon {
    if has_incoming_connections { StateIcon::NetworkOk } else { StateIcon::NetworkNoIncoming }
}

/// The pixel sizes the application icon is exported at (`exports/app/<family>/<size>.png`; the
/// 512 px master is left out).
pub const APP_SIZES: [u32; 8] = [16, 20, 24, 32, 48, 64, 128, 256];

macro_rules! app_png {
    ($size:literal) => {
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/patina-icons/exports/app/",
            env!("PATINA_APP_ICON"),
            "/",
            $size,
            ".png"
        ))
    };
}

/// The application icon (the family named in `assets/patina-icons/app-icon.txt`) as a PNG of
/// `size` pixels, one of [`APP_SIZES`]: 8-bit RGBA, straight alpha.
pub fn app_png(size: u32) -> Option<&'static [u8]> {
    Some(match size {
        16 => app_png!(16),
        20 => app_png!(20),
        24 => app_png!(24),
        32 => app_png!(32),
        48 => app_png!(48),
        64 => app_png!(64),
        128 => app_png!(128),
        256 => app_png!(256),
        _ => return None,
    })
}

/// The application icon's family, such as `01-verdigris` (`assets/patina-icons/app-icon.txt`).
pub const APP_ICON_FAMILY: &str = env!("PATINA_APP_ICON");

/// The pixel sizes the toolbar images are embedded at.
pub const TOOLBAR_SIZES: [u32; 5] = [16, 20, 24, 32, 48];

/// The toolbar image size to use for `want` pixels: the largest embedded size that fits, 16 at
/// least. The Win32 toolbar asks for 24 scaled to the screen: 24, 24, 32 and 48 px at 100 %,
/// 125 %, 150 % and 200 %.
pub fn toolbar_size(want: u32) -> u32 {
    TOOLBAR_SIZES.iter().rev().copied().find(|&s| s <= want).unwrap_or(TOOLBAR_SIZES[0])
}

/// One export of the toolbar set: `$dir` is `png` (light palette) or `png-dark`.
macro_rules! toolbar_png {
    ($dir:literal, $size:literal, $file:literal) => {
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/toolbar-icons/",
            $dir,
            "/",
            $size,
            "/",
            $file,
            ".png"
        ))
    };
}

macro_rules! toolbar_icons {
    ($($variant:ident => $file:literal,)*) => {
        /// Toolbar images, in image-list order, named after their artwork IDs (`manifest.json`'s
        /// `toolbar` list in `assets/toolbar-icons`).
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
        pub enum Icon {
            $($variant,)*
        }

        impl Icon {
            pub const ALL: [Icon; 11] = [$(Icon::$variant,)*];

            /// The artwork ID.
            pub fn name(self) -> &'static str {
                match self {
                    $(Icon::$variant => $file,)*
                }
            }

            /// The PNG at [`toolbar_size`]`(size)` pixels, in the dark palette with `dark`: 8-bit
            /// RGBA, straight alpha.
            pub fn png(self, size: u32, dark: bool) -> &'static [u8] {
                let i = TOOLBAR_SIZES.iter().position(|&s| s == toolbar_size(size)).unwrap_or(0);
                let all: [[&'static [u8]; 5]; 2] = match self {
                    $(Icon::$variant => [
                        [
                            toolbar_png!("png", 16, $file),
                            toolbar_png!("png", 20, $file),
                            toolbar_png!("png", 24, $file),
                            toolbar_png!("png", 32, $file),
                            toolbar_png!("png", 48, $file),
                        ],
                        [
                            toolbar_png!("png-dark", 16, $file),
                            toolbar_png!("png-dark", 20, $file),
                            toolbar_png!("png-dark", 24, $file),
                            toolbar_png!("png-dark", 32, $file),
                            toolbar_png!("png-dark", 48, $file),
                        ],
                    ],)*
                };
                all[dark as usize][i]
            }
        }
    };
}

toolbar_icons! {
    AddTorrent => "add-torrent",
    AddUrl => "add-url",
    Create => "create-torrent",
    Remove => "remove",
    Start => "start",
    Pause => "pause",
    Stop => "stop",
    Up => "queue-up",
    Down => "queue-down",
    Preferences => "preferences",
    Rss => "rss",
}

/// A toolbar image, `size` pixels square: BGRA bytes, premultiplied, top-down; `gray` for the
/// disabled look, `dark` for the dark palette. The icon pack's image when the pack in use has
/// one (D91), else the embedded image at [`toolbar_size`]`(size)`, centred when that is
/// smaller than `size`.
pub fn toolbar_bgra(icon: Icon, size: usize, gray: bool, dark: bool) -> Vec<u8> {
    if let Some(img) = icon.from_pack(size as u32, dark) {
        return bgra_of(img.width, img.height, &img.rgba, size, gray);
    }
    bgra(icon.png(size as u32, dark), size, gray)
}

/// `png` as a `size` pixels square image: BGRA bytes, premultiplied, top-down, centred when
/// smaller; `gray` for the disabled look (grey at half opacity).
pub fn bgra(png: &[u8], size: usize, gray: bool) -> Vec<u8> {
    match decode_png(png) {
        Some((w, h, rgba)) => bgra_of(w, h, &rgba, size, gray),
        None => vec![0u8; size * size * 4],
    }
}

/// Straight-alpha RGBA rows of `w` x `h` as a `size` pixels square image: BGRA bytes,
/// premultiplied, top-down, centred when smaller; `gray` for the disabled look.
pub fn bgra_of(w: u32, h: u32, rgba: &[u8], size: usize, gray: bool) -> Vec<u8> {
    let mut out = vec![0u8; size * size * 4];
    let (w, h) = (w as usize, h as usize);
    if rgba.len() < w * h * 4 {
        return out;
    }
    let (x0, y0) = (size.saturating_sub(w) / 2, size.saturating_sub(h) / 2);
    for y in 0..h.min(size) {
        for x in 0..w.min(size) {
            let p = &rgba[(y * w + x) * 4..][..4];
            let a = p[3] as f32 / 255.0;
            let (mut r, mut g, mut b) =
                (p[0] as f32 / 255.0 * a, p[1] as f32 / 255.0 * a, p[2] as f32 / 255.0 * a);
            let mut alpha = a;
            if gray {
                // Disabled look: grey at half opacity, premultiplied.
                let l = (0.3 * r + 0.59 * g + 0.11 * b) * 0.6 + 0.35 * a;
                (r, g, b) = (l * 0.5, l * 0.5, l * 0.5);
                alpha = a * 0.5;
            }
            let o = ((y0 + y) * size + x0 + x) * 4;
            out[o..o + 4].copy_from_slice(&[to8(b), to8(g), to8(r), to8(alpha)]);
        }
    }
    out
}

// ---- icon packs (D91) -------------------------------------------------------------------------

impl Icon {
    /// This toolbar icon from the icon pack in use, `px` pixels square, if the pack has it.
    pub fn from_pack(self, px: u32, dark: bool) -> Option<Arc<Image>> {
        icon_pack::image(Kind::Toolbar, self.name(), px, dark)
    }
}

impl StateIcon {
    /// This state icon from the icon pack in use, `px` pixels square, if the pack has it.
    pub fn from_pack(self, px: u32, dark: bool) -> Option<Arc<Image>> {
        icon_pack::image(Kind::State, self.name(), px, dark)
    }
}

impl UiIcon {
    /// This navigation icon from the icon pack in use, `px` pixels square, if the pack has it.
    pub fn from_pack(self, px: u32, dark: bool) -> Option<Arc<Image>> {
        icon_pack::image(Kind::Ui, self.name(), px, dark)
    }
}

fn to8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// Why [`decode_png_limited`] refused a PNG.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PngError {
    /// No PNG signature.
    NotPng,
    /// A chunk or the image data ends early, or there is no header.
    Truncated,
    /// A header, palette, filter or data stream that breaks the format.
    Corrupt,
    /// Wider or taller than the limit asked for.
    TooLarge,
    /// 16 bits per channel (not read: icons do not need them).
    SixteenBit,
    /// Adam7 interlacing (not read).
    Interlaced,
}

/// The widest or tallest embedded image ([`decode_png`]): the flag strips are 250 flags wide.
const MAX_EMBEDDED_SIDE: u32 = 16384;

/// Decodes the PNGs embedded here: [`decode_png_limited`] without its reasons. `None` for
/// anything it refuses.
pub fn decode_png(png: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    decode_png_limited(png, MAX_EMBEDDED_SIDE).ok()
}

/// Decodes a PNG of at most `max_side` pixels each way: width, height and straight-alpha RGBA
/// rows. Reads 8-bit RGBA, RGB, grey and grey with alpha, and palette and grey images of 1, 2,
/// 4 or 8 bits, with `tRNS` transparency; refuses 16-bit and interlaced images. Every size is
/// checked before memory is taken, and the inflated data is capped at the size the header
/// declares, so a hostile file (an icon pack's, D91) costs no more than its declared image.
pub fn decode_png_limited(png: &[u8], max_side: u32) -> Result<(u32, u32, Vec<u8>), PngError> {
    let be = |b: &[u8]| u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
    if png.get(..8) != Some(b"\x89PNG\r\n\x1a\n".as_slice()) {
        return Err(PngError::NotPng);
    }
    // (width, height, bit depth, colour type)
    let mut header: Option<(u32, u32, u8, u8)> = None;
    let (mut palette, mut trns): (Option<&[u8]>, &[u8]) = (None, &[]);
    let mut idat = Vec::new();
    let mut at = 8usize;
    while png.len() - at >= 12 {
        let len = be(&png[at..]) as usize;
        let kind = &png[at + 4..at + 8];
        let end = at.checked_add(12).and_then(|e| e.checked_add(len)).ok_or(PngError::Truncated)?;
        if end > png.len() {
            return Err(PngError::Truncated);
        }
        let data = &png[at + 8..end - 4];
        match kind {
            b"IHDR" => {
                if header.is_some() || data.len() != 13 {
                    return Err(PngError::Corrupt);
                }
                let (w, h, depth, colour) = (be(data), be(&data[4..]), data[8], data[9]);
                if data[10] != 0 || data[11] != 0 || data[12] > 1 {
                    return Err(PngError::Corrupt);
                }
                if depth == 16 {
                    return Err(PngError::SixteenBit);
                }
                let depth_ok = match colour {
                    0 | 3 => matches!(depth, 1 | 2 | 4 | 8),
                    2 | 4 | 6 => depth == 8,
                    _ => false,
                };
                if !depth_ok {
                    return Err(PngError::Corrupt);
                }
                if data[12] == 1 {
                    return Err(PngError::Interlaced);
                }
                if w == 0 || h == 0 {
                    return Err(PngError::Corrupt);
                }
                if w > max_side || h > max_side {
                    return Err(PngError::TooLarge);
                }
                header = Some((w, h, depth, colour));
            }
            _ if header.is_none() => return Err(PngError::Corrupt),
            b"PLTE" if palette.is_none() && !data.is_empty() && data.len() % 3 == 0 && data.len() <= 768 => {
                palette = Some(data)
            }
            b"PLTE" => return Err(PngError::Corrupt),
            b"tRNS" => trns = data,
            b"IDAT" => {
                // never more compressed data than the file holds
                idat.extend_from_slice(data)
            }
            b"IEND" => break,
            _ => {}
        }
        at = end;
    }
    let (w, h, depth, colour) = header.ok_or(PngError::Truncated)?;
    let channels: usize = match colour {
        0 | 3 => 1,
        2 => 3,
        4 => 2,
        _ => 4,
    };
    let bits = usize::from(depth) * channels;
    // bytes per row and the distance a filter looks back (a byte at least)
    let stride = (w as usize).checked_mul(bits).ok_or(PngError::TooLarge)?.div_ceil(8);
    let back = (bits / 8).max(1);
    let rows = stride.checked_add(1).and_then(|s| s.checked_mul(h as usize)).ok_or(PngError::TooLarge)?;
    let pixels =
        (w as usize).checked_mul(h as usize).and_then(|p| p.checked_mul(4)).ok_or(PngError::TooLarge)?;
    // a zlib stream: deflate, no preset dictionary, a valid check value; then raw deflate
    if idat.len() < 2
        || idat[0] & 0x0f != 8
        || idat[1] & 0x20 != 0
        || (u16::from(idat[0]) << 8 | u16::from(idat[1])) % 31 != 0
    {
        return Err(if idat.is_empty() { PngError::Truncated } else { PngError::Corrupt });
    }
    let (raw, _) = rookparcel_core::util::puff::inflate(&idat[2..], rows).map_err(|_| PngError::Corrupt)?;
    if raw.len() != rows {
        return Err(PngError::Truncated);
    }
    // undo the row filters
    let mut out = vec![0u8; h as usize * stride];
    for y in 0..h as usize {
        let filter = raw[y * (stride + 1)];
        let line = &raw[y * (stride + 1) + 1..][..stride];
        for x in 0..stride {
            let a = if x >= back { out[y * stride + x - back] } else { 0 };
            let b = if y > 0 { out[(y - 1) * stride + x] } else { 0 };
            let c = if x >= back && y > 0 { out[(y - 1) * stride + x - back] } else { 0 };
            let predict = match filter {
                0 => 0,
                1 => a,
                2 => b,
                3 => ((a as u16 + b as u16) / 2) as u8,
                4 => {
                    // Paeth
                    let p = a as i16 + b as i16 - c as i16;
                    let (pa, pb, pc) = ((p - a as i16).abs(), (p - b as i16).abs(), (p - c as i16).abs());
                    if pa <= pb && pa <= pc {
                        a
                    } else if pb <= pc {
                        b
                    } else {
                        c
                    }
                }
                _ => return Err(PngError::Corrupt),
            };
            out[y * stride + x] = line[x].wrapping_add(predict);
        }
    }
    if colour == 6 {
        return Ok((w, h, out));
    }
    // to RGBA
    let palette = match colour {
        3 => Some(palette.ok_or(PngError::Corrupt)?),
        _ => None,
    };
    // a colour key: one grey level or one RGB colour (16-bit samples; ours are 8-bit)
    let key16 = |i: usize| trns.get(i * 2..i * 2 + 2).map(|b| u16::from_be_bytes([b[0], b[1]]));
    let (grey_key, rgb_key) = match colour {
        0 => (key16(0), None),
        2 => (None, key16(0).zip(key16(1)).zip(key16(2)).map(|((r, g), b)| [r, g, b])),
        _ => (None, None),
    };
    let max = (1u16 << depth) - 1;
    let mut rgba = Vec::with_capacity(pixels);
    for y in 0..h as usize {
        let line = &out[y * stride..][..stride];
        for x in 0..w as usize {
            match colour {
                0 | 3 => {
                    // a sample of `depth` bits, the leftmost pixel in the high bits
                    let bit = x * usize::from(depth);
                    let v = u16::from(line[bit / 8] >> (8 - usize::from(depth) - bit % 8)) & max;
                    if let Some(pal) = palette {
                        let i = usize::from(v);
                        rgba.extend_from_slice(pal.get(i * 3..i * 3 + 3).ok_or(PngError::Corrupt)?);
                        rgba.push(trns.get(i).copied().unwrap_or(255));
                    } else {
                        let g = (u32::from(v) * 255 / u32::from(max)) as u8;
                        let a = if grey_key == Some(v) { 0 } else { 255 };
                        rgba.extend_from_slice(&[g, g, g, a]);
                    }
                }
                2 => {
                    let p = &line[x * 3..x * 3 + 3];
                    let a = if rgb_key == Some([p[0], p[1], p[2]].map(u16::from)) { 0 } else { 255 };
                    rgba.extend_from_slice(&[p[0], p[1], p[2], a]);
                }
                _ => {
                    // grey with alpha
                    let (g, a) = (line[x * 2], line[x * 2 + 1]);
                    rgba.extend_from_slice(&[g, g, g, a]);
                }
            }
        }
    }
    Ok((w, h, rgba))
}

// ---- the peer-country flags (D82) -----------------------------------------------------------

/// The flag sizes embedded, (width, height): 4:3, for 100 %, 150 % and 200 %.
pub const FLAG_SIZES: [(u32, u32); 3] = [(16, 12), (24, 18), (32, 24)];

/// The flag size to use for flags `want` pixels wide (16 scaled to the screen): the largest
/// embedded size that fits, 16 at least.
pub fn flag_size(want: u32) -> (u32, u32) {
    FLAG_SIZES.iter().rev().copied().find(|&(w, _)| w <= want).unwrap_or(FLAG_SIZES[0])
}

/// One strip of every flag at `width` (a [`FLAG_SIZES`] width, else the smallest), the flags
/// side by side in [`crate::geoip::COUNTRIES`]' order: a country's flag starts at
/// `Country::index() * width` (`assets/flags`, built from lipis/flag-icons, MIT).
pub fn flag_strip_png(width: u32) -> &'static [u8] {
    match width {
        24 => include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/flags/flags-24x18.png")),
        32 => include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/flags/flags-32x24.png")),
        _ => include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/flags/flags-16x12.png")),
    }
}

/// The strip of [`flag_strip_png`] decoded once: (width of one flag, height, RGBA rows of the
/// whole strip).
pub fn flag_strip(width: u32) -> &'static (u32, u32, Vec<u8>) {
    use std::sync::OnceLock;
    static STRIPS: [OnceLock<(u32, u32, Vec<u8>)>; 3] = [OnceLock::new(), OnceLock::new(), OnceLock::new()];
    let i = FLAG_SIZES.iter().position(|&(w, _)| w == width).unwrap_or(0);
    STRIPS[i].get_or_init(|| {
        let (w, h) = FLAG_SIZES[i];
        let (_, sh, rgba) = decode_png(flag_strip_png(w)).expect("the embedded flag strip decodes");
        debug_assert_eq!(sh, h);
        (w, h, rgba)
    })
}

/// `country`'s flag at `width` (a [`FLAG_SIZES`] width): (width, height, straight-alpha RGBA).
pub fn flag_rgba(country: crate::geoip::Country, width: u32) -> (u32, u32, Vec<u8>) {
    let (w, h, strip) = flag_strip(width);
    let (w, h) = (*w as usize, *h as usize);
    let row = w * crate::geoip::COUNTRIES.len() * 4;
    let mut out = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        let at = y * row + country.index() * w * 4;
        out.extend_from_slice(&strip[at..at + w * 4]);
    }
    (w as u32, h as u32, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toolbar_images_decode_at_every_size() {
        for icon in Icon::ALL {
            for size in TOOLBAR_SIZES {
                for dark in [false, true] {
                    let (w, h, rgba) = decode_png(icon.png(size, dark)).expect("a decodable PNG");
                    assert_eq!((w, h), (size, size), "{icon:?} at {size}");
                    let ink = rgba.chunks(4).filter(|p| p[3] > 128).count();
                    assert!(ink > 10, "{icon:?} at {size} is nearly empty");
                    assert_eq!(rgba[3], 0, "{icon:?} at {size}: corner not transparent");
                }
            }
            // a slot bigger than the export: the image centred, premultiplied
            let bgra = toolbar_bgra(icon, 22, false, false);
            assert_eq!(bgra.len(), 22 * 22 * 4);
            assert!(bgra.chunks(4).all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]), "{icon:?}");
            assert!(bgra.chunks(4).any(|p| p[3] > 0), "{icon:?} drew nothing");
            let gray = toolbar_bgra(icon, 24, true, false);
            assert!(gray.chunks(4).all(|p| p[3] <= 128 && p[0] == p[1] && p[1] == p[2]), "{icon:?}");
        }
    }

    #[test]
    fn toolbar_sizes_follow_the_scale() {
        let got: Vec<u32> = [8, 16, 24, 30, 36, 42, 48, 60].into_iter().map(toolbar_size).collect();
        assert_eq!(got, [16, 16, 24, 24, 32, 32, 48, 48]);
    }

    #[test]
    fn the_flag_strips_hold_every_country() {
        use crate::geoip::{COUNTRIES, Country};
        for (w, h) in FLAG_SIZES {
            let (fw, fh, strip) = flag_strip(w);
            assert_eq!((*fw, *fh), (w, h));
            assert_eq!(strip.len(), (w * h) as usize * COUNTRIES.len() * 4, "{w}x{h}");
            let de = flag_rgba(Country::from_code("DE").unwrap(), w);
            assert_eq!((de.0, de.1, de.2.len()), (w, h, (w * h * 4) as usize));
            // Germany: black, red, gold bands; every pixel opaque
            assert!(de.2.chunks(4).all(|p| p[3] == 255));
            let mid = |y: u32| de.2[((y * w + w / 2) * 4) as usize..][..3].to_vec();
            assert!(mid(h / 6).iter().all(|&c| c < 60), "{w}: top band black {:?}", mid(h / 6));
            let red = mid(h / 2);
            assert!(red[0] > 150 && red[1] < 60, "{w}: middle band red {red:?}");
            let gold = mid(h - 2);
            assert!(gold[0] > 180 && gold[1] > 140 && gold[2] < 60, "{w}: bottom band gold {gold:?}");
        }
        assert_eq!(flag_size(16), (16, 12));
        assert_eq!(flag_size(20), (16, 12));
        assert_eq!(flag_size(24), (24, 18));
        assert_eq!(flag_size(40), (32, 24));
    }

    #[test]
    fn decode_png_rejects_other_kinds() {
        assert!(decode_png(b"not a png").is_none());
        let mut png = StateIcon::Error.png(16).to_vec();
        png[25] = 2; // colour type RGB: the data no longer fits the header
        assert!(decode_png(&png).is_none());
    }

    /// A PNG of `w` x `h` with the given depth, colour type, interlace, raw (filtered) rows and
    /// extra chunks before IDAT, in one stored deflate block (the decoder skips the CRCs and
    /// the Adler sum).
    fn png_of(
        w: u32,
        h: u32,
        depth: u8,
        colour: u8,
        interlace: u8,
        raw: &[u8],
        extra: &[(&[u8; 4], &[u8])],
    ) -> Vec<u8> {
        fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            out.extend_from_slice(kind);
            out.extend_from_slice(data);
            out.extend_from_slice(&[0; 4]);
        }
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&w.to_be_bytes());
        ihdr.extend_from_slice(&h.to_be_bytes());
        ihdr.extend_from_slice(&[depth, colour, 0, 0, interlace]);
        chunk(&mut out, b"IHDR", &ihdr);
        for (k, d) in extra {
            chunk(&mut out, k, d);
        }
        // zlib header, one final stored block
        let mut z = vec![0x78, 0x01, 1];
        z.extend_from_slice(&(raw.len() as u16).to_le_bytes());
        z.extend_from_slice(&(!(raw.len() as u16)).to_le_bytes());
        z.extend_from_slice(raw);
        z.extend_from_slice(&[0; 4]);
        chunk(&mut out, b"IDAT", &z);
        chunk(&mut out, b"IEND", &[]);
        out
    }

    #[test]
    fn decode_png_reads_the_common_kinds() {
        // RGB with a colour key: the second pixel transparent
        let rgb = png_of(2, 1, 8, 2, 0, &[0, 10, 20, 30, 1, 2, 3], &[(b"tRNS", &[0, 1, 0, 2, 0, 3])]);
        assert_eq!(decode_png_limited(&rgb, 16), Ok((2, 1, vec![10, 20, 30, 255, 1, 2, 3, 0])));
        // grey with alpha
        let ga = png_of(1, 1, 8, 4, 0, &[0, 77, 128], &[]);
        assert_eq!(decode_png_limited(&ga, 16), Ok((1, 1, vec![77, 77, 77, 128])));
        // 1-bit grey: black, white, white, black; scaled to 0 and 255
        let g1 = png_of(4, 1, 1, 0, 0, &[0, 0b0110_0000], &[]);
        let white = [255u8, 255, 255, 255];
        let black = [0u8, 0, 0, 255];
        assert_eq!(decode_png_limited(&g1, 16).unwrap().2, [black, white, white, black].concat());
        // 4-bit palette with tRNS, the Sub filter on the second row (a byte holds both pixels)
        let pal: &[u8] = &[255, 0, 0, 0, 255, 0];
        let p4 = png_of(2, 2, 4, 3, 0, &[0, 0x01, 1, 0x10], &[(b"PLTE", pal), (b"tRNS", &[128])]);
        let (_, _, px) = decode_png_limited(&p4, 16).unwrap();
        assert_eq!(px[..8], [255, 0, 0, 128, 0, 255, 0, 255]);
        assert_eq!(px[8..], [0, 255, 0, 255, 255, 0, 0, 128]);
        // RGBA, as our exports
        let rgba = png_of(1, 1, 8, 6, 0, &[0, 1, 2, 3, 4], &[]);
        assert_eq!(decode_png_limited(&rgba, 16), Ok((1, 1, vec![1, 2, 3, 4])));
    }

    #[test]
    fn decode_png_limited_refuses_hostile_files() {
        let ok = png_of(2, 2, 8, 6, 0, &[0; 18], &[]);
        assert!(decode_png_limited(&ok, 2).is_ok());
        assert_eq!(decode_png_limited(&ok, 1), Err(PngError::TooLarge));
        // a huge header and a little data: refused before any memory is taken
        let huge = png_of(u32::MAX, u32::MAX, 8, 6, 0, &[0; 18], &[]);
        assert_eq!(decode_png_limited(&huge, 256), Err(PngError::TooLarge));
        assert!(decode_png_limited(&huge, u32::MAX).is_err());
        assert_eq!(
            decode_png_limited(&png_of(2, 2, 16, 6, 0, &[0; 34], &[]), 256),
            Err(PngError::SixteenBit)
        );
        assert_eq!(decode_png_limited(&png_of(2, 2, 8, 6, 1, &[0; 18], &[]), 256), Err(PngError::Interlaced));
        assert_eq!(decode_png_limited(&png_of(0, 2, 8, 6, 0, &[], &[]), 256), Err(PngError::Corrupt));
        assert_eq!(decode_png_limited(&png_of(2, 2, 8, 5, 0, &[0; 18], &[]), 256), Err(PngError::Corrupt));
        // too little data, too much, a bad filter
        assert_eq!(decode_png_limited(&png_of(2, 2, 8, 6, 0, &[0; 17], &[]), 256), Err(PngError::Truncated));
        assert_eq!(decode_png_limited(&png_of(2, 2, 8, 6, 0, &[0; 19], &[]), 256), Err(PngError::Corrupt));
        assert_eq!(
            decode_png_limited(&png_of(1, 1, 8, 6, 0, &[9, 0, 0, 0, 0], &[]), 256),
            Err(PngError::Corrupt)
        );
        // a palette index past the palette; no palette at all
        let p = png_of(1, 1, 8, 3, 0, &[0, 2], &[(b"PLTE", &[1, 2, 3])]);
        assert_eq!(decode_png_limited(&p, 256), Err(PngError::Corrupt));
        assert_eq!(decode_png_limited(&png_of(1, 1, 8, 3, 0, &[0, 0], &[]), 256), Err(PngError::Corrupt));
        // every cut of a valid file is refused, never a panic
        for n in 0..ok.len() - 12 {
            assert!(decode_png_limited(&ok[..n], 256).is_err(), "cut at {n}");
        }
        // a chunk length past the end
        let mut long = ok.clone();
        long[8..12].copy_from_slice(&u32::MAX.to_be_bytes());
        assert_eq!(decode_png_limited(&long, 256), Err(PngError::Truncated));
    }

    /// The fuzz target's checks (`fuzz/fuzz_targets/png.rs`) on mutated copies of our own
    /// PNGs, so every test run tries a few thousand broken files: never a panic, the cap kept,
    /// the pixels as many as the header says.
    #[test]
    fn mutated_pngs_never_panic() {
        let seeds: [&[u8]; 3] = [Icon::Start.png(16, false), StateIcon::Seeding.png(20), flag_strip_png(16)];
        // xorshift: the same files on every run
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = move || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        for round in 0..6000 {
            let mut png = seeds[round % seeds.len()].to_vec();
            for _ in 0..1 + next() % 4 {
                let at = (next() % png.len() as u64) as usize;
                match next() % 4 {
                    0 => png[at] ^= 1 << (next() % 8),
                    1 => png[at] = next() as u8,
                    2 => png.truncate(at),
                    _ => png.insert(at, next() as u8),
                }
                if png.is_empty() {
                    break;
                }
            }
            if let Ok((w, h, rgba)) = decode_png_limited(&png, 256) {
                assert!(w <= 256 && h <= 256);
                assert_eq!(rgba.len(), (w * h * 4) as usize);
                let f = icon_pack::fit(&Image { width: w, height: h, rgba }, 24);
                assert_eq!(f.rgba.len(), 24 * 24 * 4);
            }
        }
    }

    #[test]
    fn ui_icons_are_embedded_and_mapped() {
        for icon in UiIcon::ALL {
            assert_eq!(UiIcon::ALL[icon as usize], icon);
            for size in STATE_SIZES {
                for dark in [false, true] {
                    assert_eq!(
                        ihdr(icon.themed_png(size, dark)),
                        (size, size, 8, 6, 0),
                        "{icon:?} at {size}"
                    );
                }
            }
        }
        for c in Category::ALL {
            category_icon(c);
        }
        assert_eq!(tab_icon(Tab::Logger), UiIcon::Logger);
        for page in crate::pref_pages::pages(crate::pref_pages::Features::default()) {
            assert!(page_icon(page.title).is_some(), "{:?}", page.key);
        }
        assert_eq!(page_icon(S::TabGeneral), None);
        // the priority icons follow the menu's order: high first, Don't Download last
        let prios = crate::detail::PRIORITIES.map(|(text, _)| text);
        assert_eq!(prios, [S::PrioHighItem, S::PrioNormalItem, S::PrioLowItem, S::PrioDontDownload]);
        assert_eq!(PRIORITY_ICONS[3], UiIcon::Skip);
    }

    /// Width, height, bit depth, colour type and interlace method from a PNG's IHDR.
    fn ihdr(png: &[u8]) -> (u32, u32, u8, u8, u8) {
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n", "not a PNG");
        assert_eq!(&png[12..16], b"IHDR");
        let be = |i: usize| u32::from_be_bytes([png[i], png[i + 1], png[i + 2], png[i + 3]]);
        (be(16), be(20), png[24], png[25], png[28])
    }

    #[test]
    fn state_icons_are_embedded_at_every_size() {
        for icon in StateIcon::ALL {
            assert_eq!(StateIcon::ALL[icon as usize], icon);
            for size in STATE_SIZES {
                for dark in [false, true] {
                    // 8-bit RGBA, not interlaced, at the size asked for
                    let png = icon.themed_png(size, dark);
                    assert_eq!(ihdr(png), (size, size, 8, 6, 0), "{icon:?} at {size}");
                }
                assert_ne!(icon.png(size), icon.themed_png(size, true), "{icon:?}: one palette");
            }
        }
    }

    /// The names in an artwork manifest's `key` list (`"key": [ "a", "b", ... ]`).
    fn manifest_list(manifest: &str, key: &str) -> Vec<String> {
        let start = manifest.find(&format!("\"{key}\": [")).expect(key);
        let list = &manifest[start..];
        let list = &list[list.find('[').unwrap() + 1..list.find(']').unwrap()];
        list.split(',').map(|s| s.trim().trim_matches('"').to_owned()).filter(|s| !s.is_empty()).collect()
    }

    #[test]
    fn icons_are_the_manifests() {
        let state: Vec<&str> = StateIcon::ALL.iter().map(|i| i.name()).collect();
        let bold = include_str!("../../../assets/ui-icon-explorations/manifest.json");
        assert_eq!(state, manifest_list(bold, "runtime"));
        let mut toolbar: Vec<&str> = Icon::ALL.iter().map(|i| i.name()).collect();
        let toolbar_set = include_str!("../../../assets/toolbar-icons/manifest.json");
        let mut listed = manifest_list(toolbar_set, "toolbar");
        toolbar.sort_unstable();
        listed.sort_unstable();
        assert_eq!(toolbar, listed);
    }

    #[test]
    fn state_sizes_follow_the_scale() {
        let got: Vec<u32> = [8, 16, 18, 20, 22, 24, 28, 32, 48].into_iter().map(state_size).collect();
        assert_eq!(got, [16, 16, 16, 20, 20, 24, 24, 32, 32]);
        assert_eq!(ihdr(StateIcon::Error.png(28)).0, 24);
    }

    #[test]
    fn trackers_and_network() {
        assert_eq!(tracker_icon(TrackerStatus::NotContacted), StateIcon::TrackerNotContacted);
        assert_eq!(tracker_icon(TrackerStatus::Working), StateIcon::TrackerWorking);
        assert_eq!(tracker_icon(TrackerStatus::Updating), StateIcon::TrackerUpdating);
        assert_eq!(tracker_icon(TrackerStatus::Error), StateIcon::TrackerError);
        assert_eq!(network_icon(true), StateIcon::NetworkOk);
        assert_eq!(network_icon(false), StateIcon::NetworkNoIncoming);
    }

    #[test]
    fn the_app_icon_at_every_size() {
        let chosen = include_str!("../../../assets/patina-icons/app-icon.txt").trim();
        assert_eq!(APP_ICON_FAMILY, chosen);
        for size in APP_SIZES {
            let png = app_png(size).expect("an exported size");
            assert_eq!(ihdr(png), (size, size, 8, 6, 0), "app icon at {size}");
        }
        assert!(app_png(22).is_none() && app_png(512).is_none());
    }
}
