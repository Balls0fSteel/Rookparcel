//! The Rookparcel icons in GTK, from the PNGs `rookparcel_frontend::icons` embeds (GDK
//! decodes them):
//!
//! - the application icon is a themed icon named [`APP_ID`], as the desktop entries name it.
//!   [`setup`] writes it as a small icon theme folder under `$XDG_CACHE_HOME/rookparcel/icons`
//!   and adds that folder to the display's icon theme, so the windows, the About box and the
//!   tray (its `IconThemePath`) find it whether or not it is installed; [`install_theme_icons`]
//!   also puts it into `$XDG_DATA_HOME/icons/hicolor` when desktop integration writes the
//!   desktop entries (`integration`). The AppImage and the Flatpak bring their own copy.
//! - the tray's pixmaps ([`app_pixmaps`]), for hosts that draw the item's pixels.
//! - the state icons of the torrent list, the Trackers tab and the status bar
//!   ([`state_texture`]), the toolbar images ([`toolbar_image`]) and the symbols of the category
//!   list, the detail tabs and the Preferences pages ([`ui_image`]): the artwork's light
//!   palette, or its dark one while the desktop or the GTK theme is dark ([`setup`] follows
//!   both; [`dark`] tells the drawn widgets which palette to use). The menus stay text only:
//!   GTK 4's popover menus show an icon only in a row of buttons. The icon pack in use (D91,
//!   `rookparcel_frontend::icon_pack`) replaces any of these, image by image ([`pack_changed`]
//!   redraws them when it changes).
//! - the peers' country flags ([`set_flag`], D82), from the frontend's flag strips at the
//!   size the screen's scale wants.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use rookparcel_frontend::geoip::Country;
use rookparcel_frontend::icon_pack::Image;
use rookparcel_frontend::icons::{self, APP_SIZES, Icon, StateIcon, UiIcon};

use crate::app::APP_ID;

/// The state icons' size in the list and the status bar, in logical pixels.
pub const STATE_PX: i32 = 16;

thread_local! {
    static TEXTURES: RefCell<HashMap<StateIcon, gdk::Texture>> = RefCell::default();
    /// Whether the theme is dark: the icons use the artwork's dark palette, the drawn widgets
    /// the frontend's dark one.
    static DARK: Cell<bool> = const { Cell::new(false) };
    /// The toolbar's and the navigation's images, to repaint when the theme turns dark or light.
    static THEMED: RefCell<Vec<(Art, glib::WeakRef<gtk::Image>)>> = RefCell::default();
    /// The folder [`setup`] wrote the application icon into.
    static THEME_DIR: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    /// The theme's icon per lower-case file extension ([`file_icon`]).
    static FILE_ICONS: RefCell<HashMap<String, gio::Icon>> = RefCell::default();
    /// The flags made so far, by country and width in pixels ([`flag_texture`]).
    static FLAGS: RefCell<HashMap<(Country, u32), gdk::Texture>> = RefCell::default();
}

/// The theme's icon for a folder (`Some(open)`) or a file named `name` (`None`), as the file
/// trees of the Add dialog and the Files tab show them.
pub fn file_icon(name: &str, folder: Option<bool>) -> gio::Icon {
    if let Some(open) = folder {
        return gio::ThemedIcon::new(if open { "folder-open" } else { "folder" }).upcast();
    }
    let ext = name.rsplit_once('.').map_or(String::new(), |(_, e)| e.to_lowercase());
    FILE_ICONS.with(|icons| {
        icons
            .borrow_mut()
            .entry(ext)
            .or_insert_with_key(|ext| {
                let (kind, _) = gio::content_type_guess(Some(format!("file.{ext}")), None);
                gio::content_type_get_icon(&kind)
            })
            .clone()
    })
}

fn texture(png: &'static [u8]) -> Option<gdk::Texture> {
    gdk::Texture::from_bytes(&glib::Bytes::from_static(png)).ok()
}

/// An icon pack's image (D91) as a texture. The frontend decoded it to straight RGBA with its
/// own capped decoder; GDK's loaders, which take other formats, never see a pack's files.
fn pack_texture(img: &Image) -> gdk::Texture {
    gdk::MemoryTexture::new(
        img.width as i32,
        img.height as i32,
        gdk::MemoryFormat::R8g8b8a8,
        &glib::Bytes::from_owned(img.rgba.clone()),
        img.width as usize * 4,
    )
    .upcast()
}

/// A state icon, made once per theme and icon pack. It is 32 px (the pack's image, else the
/// export), which GTK draws at [`STATE_PX`] logical pixels: sharp at a scale of 2.
pub fn state_texture(icon: StateIcon) -> Option<gdk::Texture> {
    TEXTURES.with(|t| {
        if let Some(tex) = t.borrow().get(&icon) {
            return Some(tex.clone());
        }
        let dark = DARK.get();
        let tex = match icon.from_pack(32, dark) {
            Some(img) => pack_texture(&img),
            None => texture(icon.themed_png(32, dark))?,
        };
        t.borrow_mut().insert(icon, tex.clone());
        Some(tex)
    })
}

/// An image for a state icon, at [`STATE_PX`].
pub fn state_image() -> gtk::Image {
    let image = gtk::Image::new();
    image.set_pixel_size(STATE_PX);
    image
}

/// Shows `icon` in `image` (nothing when it already does).
pub fn set_state(image: &gtk::Image, icon: StateIcon) {
    let Some(tex) = state_texture(icon) else { return };
    let shown = image.paintable().and_downcast::<gdk::Texture>();
    if shown.as_ref() != Some(&tex) {
        image.set_paintable(Some(&tex));
    }
}

/// The width of the embedded flags to draw at a screen scale of `scale` (1.0, 1.5, 2.0 ...):
/// [`STATE_PX`] scaled, rounded down to an embedded size ([`icons::flag_size`]).
pub fn flag_width(scale: f64) -> u32 {
    let want = (f64::from(STATE_PX) * scale.max(1.0)).round() as u32;
    icons::flag_size(want).0
}

/// `country`'s flag `width` pixels wide (an embedded size), made once.
pub fn flag_texture(country: Country, width: u32) -> gdk::Texture {
    FLAGS.with(|f| {
        f.borrow_mut()
            .entry((country, width))
            .or_insert_with(|| {
                let (w, h, rgba) = icons::flag_rgba(country, width);
                gdk::MemoryTexture::new(
                    w as i32,
                    h as i32,
                    // straight alpha, as `flag_rgba` gives it
                    gdk::MemoryFormat::R8g8b8a8,
                    &glib::Bytes::from_owned(rgba),
                    w as usize * 4,
                )
                .upcast()
            })
            .clone()
    })
}

/// The scale of the screen `widget` is on: the surface's, which can be fractional (1.5),
/// else the widget's whole-number one.
fn screen_scale(widget: &impl IsA<gtk::Widget>) -> f64 {
    widget.native().and_then(|n| n.surface()).map_or_else(|| f64::from(widget.scale_factor()), |s| s.scale())
}

/// Shows `country`'s flag in a [`state_image`] (nothing when it already does): 16 x 12
/// logical pixels from the embedded flag that fits the screen's scale (32 x 24 at 2x), which
/// the image draws without stretching it.
pub fn set_flag(image: &gtk::Image, country: Country) {
    let tex = flag_texture(country, flag_width(screen_scale(image)));
    let shown = image.paintable().and_downcast::<gdk::Texture>();
    if shown.as_ref() != Some(&tex) {
        image.set_paintable(Some(&tex));
    }
}

/// What a theme-following image shows.
#[derive(Clone, Copy)]
enum Art {
    Toolbar(Icon),
    Ui(UiIcon),
}

impl Art {
    /// The 32 px image, in the dark palette with `dark`: the icon pack's when it has one, else
    /// the export.
    fn texture(self, dark: bool) -> Option<gdk::Texture> {
        let (pack, png) = match self {
            Art::Toolbar(icon) => (icon.from_pack(32, dark), icon.png(32, dark)),
            Art::Ui(icon) => (icon.from_pack(32, dark), icon.themed_png(32, dark)),
        };
        match pack {
            Some(img) => Some(pack_texture(&img)),
            None => texture(png),
        }
    }
}

/// `art` drawn at [`STATE_PX`] logical pixels, as the state icons are, in the theme's palette
/// (kept so when the theme or the icon pack changes).
fn themed_image(art: Art) -> gtk::Image {
    let image = gtk::Image::new();
    image.set_pixel_size(STATE_PX);
    if let Some(tex) = art.texture(DARK.get()) {
        image.set_paintable(Some(&tex));
    }
    THEMED.with(|t| t.borrow_mut().push((art, image.downgrade())));
    image
}

/// Draws every live themed image again in the palette `dark` (forgetting the closed ones).
fn redraw_themed(dark: bool) {
    THEMED.with(|t| {
        t.borrow_mut().retain(|(art, image)| {
            let Some(image) = image.upgrade() else { return false };
            if let Some(tex) = art.texture(dark) {
                image.set_paintable(Some(&tex));
            }
            true
        })
    });
}

/// After `icon_pack::select` changed the pack (D91): the themed images are set again here, and
/// the state icons follow at their next redraw, as on a theme change ([`follow_theme`]).
pub fn pack_changed() {
    TEXTURES.with(|t| t.borrow_mut().clear());
    redraw_themed(DARK.get());
}

/// A toolbar button's image.
pub fn toolbar_image(icon: Icon) -> gtk::Image {
    themed_image(Art::Toolbar(icon))
}

/// A navigation symbol's image: a category list row's, a detail tab's, a Preferences page's.
pub fn ui_image(icon: UiIcon) -> gtk::Image {
    themed_image(Art::Ui(icon))
}

/// `label` after `icon`'s image: a navigation row's or a tab's content.
pub fn with_icon(icon: UiIcon, label: &gtk::Label) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    row.append(&ui_image(icon));
    row.append(label);
    row
}

/// Whether the widgets are dark: a dark theme asked for (`gtk-application-prefer-dark-theme`),
/// named so (`Adwaita-dark`, `Breeze-Dark`, ...) or forced by `GTK_THEME=<name>:dark`, which
/// GTK applies without a word in its settings. The Settings portal's `color-scheme` (the
/// desktop's wish) takes no part: plain GTK 4 widgets do not follow it, so with Xfce's Greybird
/// or GTK's own default theme and `prefer-dark` the widgets stay light (found 2026-11-09 on
/// the Xubuntu VM) and dark icons over them would be wrong.
fn is_dark(settings: &gtk::Settings) -> bool {
    let forced = std::env::var("GTK_THEME").is_ok_and(|t| t.to_lowercase().ends_with(":dark"));
    settings.is_gtk_application_prefer_dark_theme()
        || forced
        || settings.gtk_theme_name().is_some_and(|n| n.to_lowercase().contains("dark"))
}

/// Whether the icons and the drawn widgets are on their dark palette (as of the last theme
/// change [`setup`] saw).
pub fn dark() -> bool {
    DARK.get()
}

/// Switches the icons to the palette for `settings`' theme. State icons follow at their next
/// redraw (the list and the status bar redraw every refresh); the themed images are set here.
/// The drawn widgets ask [`dark`] when they paint, and every one of them repaints at least
/// each refresh or on its next show.
fn follow_theme(settings: &gtk::Settings) {
    let dark = is_dark(settings);
    // the Done bars' colours: on the first call too, where `DARK` may already match
    crate::list::set_bar_colours(dark);
    if DARK.replace(dark) == dark {
        return;
    }
    TEXTURES.with(|t| t.borrow_mut().clear());
    redraw_themed(dark);
}

/// Writes `path` unless it already holds `data`.
fn write_if_changed(path: &Path, data: &[u8]) -> std::io::Result<()> {
    if std::fs::read(path).is_ok_and(|old| old == data) {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, data)
}

/// Writes the application icon under `base` (an icon theme base folder, such as
/// `$XDG_DATA_HOME/icons`) as `hicolor/<n>x<n>/apps/<APP_ID>.png` at every exported size.
/// With `index`, also a `hicolor/index.theme` naming those folders, for a folder that is only
/// ours (never `$XDG_DATA_HOME/icons`, where it would hide the system's hicolor index).
pub fn install_theme_icons(base: &Path, index: bool) -> Result<(), String> {
    let theme = base.join("hicolor");
    let fail = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    let mut dirs = Vec::new();
    for size in APP_SIZES {
        let Some(png) = icons::app_png(size) else { continue };
        let dir = format!("{size}x{size}/apps");
        let path = theme.join(&dir).join(format!("{APP_ID}.png"));
        write_if_changed(&path, png).map_err(|e| fail(&path, e))?;
        dirs.push((dir, size));
    }
    if index {
        let mut text = String::from("[Icon Theme]\nName=Hicolor\nComment=Fallback icon theme\nDirectories=");
        text += &dirs.iter().map(|(d, _)| d.as_str()).collect::<Vec<_>>().join(",");
        text += "\n";
        for (dir, size) in &dirs {
            text += &format!("\n[{dir}]\nSize={size}\nContext=Applications\nType=Threshold\n");
        }
        let path = theme.join("index.theme");
        write_if_changed(&path, text.as_bytes()).map_err(|e| fail(&path, e))?;
    }
    Ok(())
}

/// Makes the application icon findable by name on `display` and the default icon of every
/// window, and makes the other icons follow the display's theme, light or dark. Once, at
/// startup.
pub fn setup(display: &gdk::Display) {
    let settings = gtk::Settings::for_display(display);
    follow_theme(&settings);
    settings.connect_gtk_theme_name_notify(follow_theme);
    settings.connect_gtk_application_prefer_dark_theme_notify(follow_theme);
    let dir = glib::user_cache_dir().join("rookparcel").join("icons");
    if let Err(e) = install_theme_icons(&dir, true) {
        eprintln!("icons: {e}");
    } else {
        gtk::IconTheme::for_display(display).add_search_path(&dir);
        THEME_DIR.with(|d| *d.borrow_mut() = Some(dir));
    }
    gtk::Window::set_default_icon_name(APP_ID);
}

/// The folder holding the application icon as a theme (the tray's `IconThemePath`), when
/// [`setup`] could write it.
pub fn theme_dir() -> Option<PathBuf> {
    THEME_DIR.with(|d| d.borrow().clone())
}

/// The application icon as StatusNotifierItem pixmaps: (width, height, ARGB32 in network byte
/// order, straight alpha), at the exported sizes from 16 to 64 pixels.
pub fn app_pixmaps() -> Vec<(i32, i32, Vec<u8>)> {
    APP_SIZES
        .iter()
        .filter(|&&s| s <= 64)
        .filter_map(|&s| {
            let tex = texture(icons::app_png(s)?)?;
            let mut down = gdk::TextureDownloader::new(&tex);
            // A, R, G, B in memory order: what the protocol asks for
            down.set_format(gdk::MemoryFormat::A8r8g8b8);
            let (bytes, stride) = down.download_bytes();
            let (w, h) = (tex.width() as usize, tex.height() as usize);
            let mut out = Vec::with_capacity(w * h * 4);
            for row in bytes.chunks(stride).take(h) {
                out.extend_from_slice(row.get(..w * 4)?);
            }
            Some((w as i32, h as i32, out))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_follow_the_screen_scale() {
        assert_eq!(flag_width(1.0), 16);
        assert_eq!(flag_width(1.25), 16);
        assert_eq!(flag_width(1.5), 24);
        assert_eq!(flag_width(1.75), 24);
        assert_eq!(flag_width(2.0), 32);
        assert_eq!(flag_width(3.0), 32);
        // a scale GDK has not set yet
        assert_eq!(flag_width(0.0), 16);
    }
}
