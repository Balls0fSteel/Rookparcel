//! The Windows icons, at the window's DPI: the toolbar images from the artwork PNGs
//! `rookparcel_frontend::icons` embeds (decoded there, for the disabled copies), the application icon from the executable's icon resource
//! (`build.rs` embeds the Rookparcel `.ico`), and the Rookparcel state icons from the
//! PNGs the frontend embeds (Windows decodes PNG icon images itself), as are the navigation
//! symbols of the category list, the detail tabs and the Preferences pages. An icon pack's
//! images (D91) are built into bitmaps and icons here from their decoded pixels: Windows' own
//! loader only ever sees the embedded PNGs.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS, DeleteObject,
    HBITMAP,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{
    HIMAGELIST, ILC_COLOR32, ILC_MIRROR, ImageList_Add, ImageList_Create, ImageList_ReplaceIcon,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateIconFromResourceEx, CreateIconIndirect, DestroyIcon, GetMenuItemCount, GetMenuItemInfoW, HICON,
    HMENU, ICONINFO, IDI_APPLICATION, IMAGE_ICON, LR_DEFAULTCOLOR, LoadIconW, LoadImageW, MENUITEMINFOW,
    MFS_DISABLED, MFT_SEPARATOR, MIIM_BITMAP, MIIM_DATA, MIIM_FTYPE, MIIM_ID, MIIM_STATE, MIIM_SUBMENU,
    SetMenuItemInfoW,
};

use rookparcel_frontend::icon_pack::Image;
pub use rookparcel_frontend::icons::Icon;
use rookparcel_frontend::icons::{self, StateIcon, UiIcon};

/// The application icon's resource ID (`build.rs`).
const APP_ICON_ID: u16 = 1;

unsafe fn dib(size: usize, bgra: &[u8]) -> HBITMAP {
    unsafe { dib_wh(size, size, bgra) }
}

/// A top-down 32-bit DIB section of `w` x `h` pixels holding `bgra`.
unsafe fn dib_wh(w: usize, h: usize, bgra: &[u8]) -> HBITMAP {
    unsafe {
        let mut bmi: BITMAPINFO = zeroed();
        bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = w as i32;
        bmi.bmiHeader.biHeight = -(h as i32);
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;
        let mut bits: *mut c_void = null_mut();
        let bmp = CreateDIBSection(null_mut(), &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if !bmp.is_null() && !bits.is_null() {
            std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits as *mut u8, bgra.len().min(w * h * 4));
        }
        bmp
    }
}

/// Normal and disabled toolbar image lists, `size` pixels square. In a mirrored (right to
/// left) window they mirror their images back, so Start still points right and the RSS mark
/// keeps its shape.
pub fn toolbar_images(size: usize) -> (HIMAGELIST, HIMAGELIST) {
    let flags = ILC_COLOR32 | crate::util::rtl(ILC_MIRROR);
    unsafe {
        let normal = ImageList_Create(size as i32, size as i32, flags, Icon::ALL.len() as i32, 0);
        let disabled = ImageList_Create(size as i32, size as i32, flags, Icon::ALL.len() as i32, 0);
        for icon in Icon::ALL {
            for (list, gray) in [(normal, false), (disabled, true)] {
                let bmp = dib(size, &icons::toolbar_bgra(icon, size, gray, crate::theme::is_dark()));
                ImageList_Add(list, bmp, null_mut());
                DeleteObject(bmp);
            }
        }
        (normal, disabled)
    }
}

/// The application icon at `size` pixels (window, taskbar, tray, About box): the frame of the
/// embedded icon that fits best. Windows' generic icon when the executable has none (a
/// non-MSVC build, where `build.rs` embeds nothing). Free with `DestroyIcon`.
pub fn app_icon(size: usize) -> HICON {
    unsafe {
        let module = GetModuleHandleW(null());
        let s = size as i32;
        let icon = LoadImageW(module, APP_ICON_ID as usize as *const u16, IMAGE_ICON, s, s, LR_DEFAULTCOLOR);
        if icon.is_null() { LoadIconW(null_mut(), IDI_APPLICATION) } else { icon as HICON }
    }
}

/// The resource ID of the application icon, for `MessageBoxIndirectW`'s `MB_USERICON`.
pub fn app_icon_resource() -> *const u16 {
    APP_ICON_ID as usize as *const u16
}

/// A state icon at [`icons::state_size`]`(size)` pixels: the icon pack's (D91) when it has
/// one, else from its PNG. Free with `DestroyIcon`.
pub fn state_icon(icon: StateIcon, size: usize) -> HICON {
    let size = icons::state_size(size as u32);
    let dark = crate::theme::is_dark();
    match icon.from_pack(size, dark).and_then(|img| image_icon(&img, size)) {
        Some(h) => h,
        None => png_icon(icon.themed_png(size, dark), size),
    }
}

/// A navigation symbol at `px` pixels (a [`icons::state_size`]): the icon pack's (D91) when it
/// has one, else from its PNG. Free with `DestroyIcon`.
fn ui_icon(icon: UiIcon, px: u32, dark: bool) -> HICON {
    match icon.from_pack(px, dark).and_then(|img| image_icon(&img, px)) {
        Some(h) => h,
        None => png_icon(icon.themed_png(px, dark), px),
    }
}

/// An icon pack's image (D91) as an icon of `px` pixels, built from its pixels as Windows
/// builds one from an embedded PNG: 32-bit colour with straight alpha, and a mask that is set
/// where a pixel is fully transparent. `None` when the image is not `px` square or Windows
/// refuses. Free with `DestroyIcon`.
fn image_icon(img: &Image, px: u32) -> Option<HICON> {
    let n = px as usize;
    if img.width != px || img.height != px || img.rgba.len() != n * n * 4 {
        return None;
    }
    let bgra: Vec<u8> = img.rgba.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], p[3]]).collect();
    // one bit a pixel, rows padded to whole 16-bit words, top-down as CreateBitmap reads them
    let stride = n.div_ceil(16) * 2;
    let mut mask = vec![0u8; stride * n];
    for (i, p) in img.rgba.chunks_exact(4).enumerate() {
        if p[3] == 0 {
            let (y, x) = (i / n, i % n);
            mask[y * stride + x / 8] |= 0x80 >> (x % 8);
        }
    }
    unsafe {
        let color = dib(n, &bgra);
        let mask = CreateBitmap(px as i32, px as i32, 1, 1, mask.as_ptr() as *const c_void);
        let icon = if color.is_null() || mask.is_null() {
            null_mut()
        } else {
            let info = ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
            CreateIconIndirect(&info)
        };
        // the icon holds copies of both
        for b in [color, mask].into_iter().filter(|b| !b.is_null()) {
            DeleteObject(b);
        }
        (!icon.is_null()).then_some(icon)
    }
}

/// An icon from a PNG of `size` pixels. Free with `DestroyIcon`.
fn png_icon(png: &[u8], size: u32) -> HICON {
    // 0x00030000: the icon format version every image since Windows 3 uses, PNG included
    unsafe {
        CreateIconFromResourceEx(
            png.as_ptr(),
            png.len() as u32,
            1,
            0x0003_0000,
            size as i32,
            size as i32,
            LR_DEFAULTCOLOR,
        )
    }
}

/// Every state icon in [`StateIcon::ALL`] order (`icon as i32` is its index), at the size for
/// `size` pixels; returns the list and its image size. Shared by the torrent list and the
/// Trackers tab (both `LVS_SHAREIMAGELISTS`): the caller destroys it.
pub fn state_images(size: usize) -> (HIMAGELIST, usize) {
    let px = icons::state_size(size as u32) as i32;
    unsafe {
        // mirrored back in a right-to-left window, as the toolbar's are
        let flags = ILC_COLOR32 | crate::util::rtl(ILC_MIRROR);
        let list = ImageList_Create(px, px, flags, StateIcon::ALL.len() as i32, 0);
        for icon in StateIcon::ALL {
            let h = state_icon(icon, px as usize);
            ImageList_ReplaceIcon(list, -1, h);
            DestroyIcon(h);
        }
        (list, px as usize)
    }
}

/// Straight-alpha RGBA as premultiplied BGRA, the form a 32-bit image list blends.
pub fn premultiplied_bgra(rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rgba.len());
    for p in rgba.chunks_exact(4) {
        let a = p[3] as u32;
        let pre = |c: u8| ((c as u32 * a + 127) / 255) as u8;
        out.extend_from_slice(&[pre(p[2]), pre(p[1]), pre(p[0]), p[3]]);
    }
    out
}

/// Every country's flag (D82) at [`icons::flag_size`]`(size)` (`size`: 16 scaled to the
/// screen), in `geoip::COUNTRIES` order (`Country::index()` is a flag's index): the Peers tab's
/// (`LVS_SHAREIMAGELISTS`), so the caller destroys it.
pub fn flag_images(size: usize) -> HIMAGELIST {
    let (w, h) = icons::flag_size(size as u32);
    let (fw, fh, strip) = icons::flag_strip(w);
    let (fw, fh) = (*fw as usize, *fh as usize);
    let n = rookparcel_frontend::geoip::COUNTRIES.len();
    let row = fw * n * 4;
    unsafe {
        // mirrored back in a right-to-left window, as the other lists' are; added one flag at a
        // time, so a mirrored list keeps the countries' order
        let flags = ILC_COLOR32 | crate::util::rtl(ILC_MIRROR);
        let list = ImageList_Create(w as i32, h as i32, flags, n as i32, 0);
        let mut rgba = Vec::with_capacity(fw * fh * 4);
        for i in 0..n {
            rgba.clear();
            for y in 0..fh {
                let at = y * row + i * fw * 4;
                rgba.extend_from_slice(&strip[at..at + fw * 4]);
            }
            let bmp = dib_wh(fw, fh, &premultiplied_bgra(&rgba));
            ImageList_Add(list, bmp, null_mut());
            DeleteObject(bmp);
        }
        list
    }
}

thread_local! {
    /// Menu bitmaps by symbol, pixel size, disabled look and palette (D64). A menu only borrows
    /// its items' bitmaps, so these stay for the life of the GUI thread: a few dozen per DPI in
    /// use. An icon pack switch (D91) empties it ([`take_menu_bitmaps`]).
    static MENU_BITMAPS: RefCell<HashMap<(UiIcon, u32, bool, bool), HBITMAP>> = RefCell::default();
}

fn menu_bitmap(icon: UiIcon, px: u32, gray: bool, dark: bool) -> HBITMAP {
    MENU_BITMAPS.with(|m| {
        *m.borrow_mut().entry((icon, px, gray, dark)).or_insert_with(|| unsafe {
            let bgra = match icon.from_pack(px, dark) {
                Some(img) => icons::bgra_of(img.width, img.height, &img.rgba, px as usize, gray),
                None => icons::bgra(icon.themed_png(px, dark), px as usize, gray),
            };
            dib(px as usize, &bgra)
        })
    })
}

/// Empties the menu bitmaps' cache for an icon pack switch (D91) and hands back the bitmaps it
/// held: the caller deletes them once the menus that show them have new ones.
pub fn take_menu_bitmaps() -> Vec<HBITMAP> {
    MENU_BITMAPS.with(|m| m.borrow_mut().drain().map(|(_, b)| b).collect())
}

/// Gives the last item of `menu` `icon`, which [`menu_icons`] then draws: a submenu's, or a
/// command's whose icon depends on more than its ID (Disable / Enable Feed).
pub unsafe fn tag_item(menu: HMENU, icon: UiIcon) {
    unsafe {
        let mut mii: MENUITEMINFOW = zeroed();
        mii.cbSize = size_of::<MENUITEMINFOW>() as u32;
        mii.fMask = MIIM_DATA;
        mii.dwItemData = icon as usize + 1;
        SetMenuItemInfoW(menu, (GetMenuItemCount(menu) - 1) as u32, 1, &mii);
    }
}

/// Puts icons on `menu`'s items and its submenus', 16 px scaled to `dpi`: a command's from
/// `icon_of` or else [`tag_item`], a submenu's from [`tag_item`]. A greyed item gets the grey copy, as the
/// themed menu draws the bitmap as it is. Check-marked items are left to `icon_of` to skip:
/// the mark and the icon share a place.
pub unsafe fn menu_icons(menu: HMENU, dpi: u32, icon_of: &dyn Fn(u16) -> Option<UiIcon>) {
    unsafe {
        menu_icons_for_theme(menu, dpi, icon_of, crate::theme::is_dark());
    }
}

pub(crate) unsafe fn menu_icons_for_theme(
    menu: HMENU,
    dpi: u32,
    icon_of: &dyn Fn(u16) -> Option<UiIcon>,
    dark: bool,
) {
    let px = icons::state_size(crate::util::scale(16, dpi) as u32);
    unsafe {
        for i in 0..GetMenuItemCount(menu).max(0) as u32 {
            let mut mii: MENUITEMINFOW = zeroed();
            mii.cbSize = size_of::<MENUITEMINFOW>() as u32;
            mii.fMask = MIIM_FTYPE | MIIM_ID | MIIM_SUBMENU | MIIM_DATA | MIIM_STATE;
            if GetMenuItemInfoW(menu, i, 1, &mut mii) == 0 || mii.fType & MFT_SEPARATOR != 0 {
                continue;
            }
            let tagged = mii.dwItemData.checked_sub(1).and_then(|i| UiIcon::ALL.get(i).copied());
            let icon = if mii.hSubMenu.is_null() {
                icon_of(mii.wID as u16).or(tagged)
            } else {
                menu_icons_for_theme(mii.hSubMenu, dpi, icon_of, dark);
                tagged
            };
            if let Some(icon) = icon {
                let mut set: MENUITEMINFOW = zeroed();
                set.cbSize = size_of::<MENUITEMINFOW>() as u32;
                set.fMask = MIIM_BITMAP;
                set.hbmpItem = menu_bitmap(icon, px, mii.fState & MFS_DISABLED != 0, dark);
                SetMenuItemInfoW(menu, i, 1, &set);
            }
        }
    }
}

/// Every navigation symbol in [`UiIcon::ALL`] order (`icon as i32` is its index), at the size
/// for `size` pixels: the category list's and the detail tabs' (one list, shared), and the
/// Preferences tree's. The caller destroys it.
pub fn ui_images(size: usize) -> HIMAGELIST {
    let px = icons::state_size(size as u32);
    unsafe {
        let flags = ILC_COLOR32 | crate::util::rtl(ILC_MIRROR);
        let list = ImageList_Create(px as i32, px as i32, flags, UiIcon::ALL.len() as i32, 0);
        let dark = crate::theme::is_dark();
        for icon in UiIcon::ALL {
            let h = ui_icon(icon, px, dark);
            ImageList_ReplaceIcon(list, -1, h);
            DestroyIcon(h);
        }
        list
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::UI::Controls::{
        ImageList_Destroy, ImageList_GetIconSize, ImageList_GetImageCount,
    };

    #[test]
    fn premultiplies_and_swaps_to_bgra() {
        let rgba = [255, 0, 0, 128, 10, 20, 30, 255, 200, 100, 50, 0];
        assert_eq!(premultiplied_bgra(&rgba), vec![0, 0, 128, 128, 30, 20, 10, 255, 0, 0, 0, 0]);
    }

    /// One flag per country (`Country::index()` is its index) at the strip size for each scale.
    #[test]
    fn the_flag_list_holds_every_country_at_the_scaled_size() {
        for (size, want) in [(16, (16, 12)), (20, (16, 12)), (24, (24, 18)), (32, (32, 24))] {
            let list = flag_images(size);
            assert_ne!(list, 0);
            let (mut w, mut h) = (0, 0);
            unsafe {
                ImageList_GetIconSize(list, &mut w, &mut h);
                assert_eq!((w as u32, h as u32), want, "at {size} px");
                let n = ImageList_GetImageCount(list) as usize;
                assert_eq!(n, rookparcel_frontend::geoip::COUNTRIES.len());
                ImageList_Destroy(list);
            }
        }
    }

    /// An icon's size, colour pixels (BGRA, top-down) and mask (black: shown, white: clear).
    fn icon_bits(icon: HICON) -> (i32, i32, Vec<u8>, Vec<u8>) {
        use windows_sys::Win32::Graphics::Gdi::{BITMAP, GetDC, GetDIBits, GetObjectW, ReleaseDC};
        use windows_sys::Win32::UI::WindowsAndMessaging::GetIconInfo;
        unsafe {
            let mut info: ICONINFO = zeroed();
            assert_ne!(GetIconInfo(icon, &mut info), 0);
            let mut bm: BITMAP = zeroed();
            GetObjectW(info.hbmColor, size_of::<BITMAP>() as i32, &mut bm as *mut BITMAP as *mut c_void);
            let (w, h) = (bm.bmWidth, bm.bmHeight);
            let mut bmi: BITMAPINFO = zeroed();
            bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = w;
            bmi.bmiHeader.biHeight = -h;
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = BI_RGB;
            let mut color = vec![0u8; (w * h * 4) as usize];
            let dc = GetDC(null_mut());
            GetDIBits(
                dc,
                info.hbmColor,
                0,
                h as u32,
                color.as_mut_ptr() as *mut c_void,
                &mut bmi,
                DIB_RGB_COLORS,
            );
            // the mask read as 32-bit pixels
            let mut mask = vec![0u8; (w * h * 4) as usize];
            GetDIBits(
                dc,
                info.hbmMask,
                0,
                h as u32,
                mask.as_mut_ptr() as *mut c_void,
                &mut bmi,
                DIB_RGB_COLORS,
            );
            ReleaseDC(null_mut(), dc);
            DeleteObject(info.hbmColor);
            DeleteObject(info.hbmMask);
            (w, h, color, mask)
        }
    }

    /// A pack image (D91) becomes an icon of its size whose colour bits are its pixels with
    /// straight alpha, and whose mask clears the fully transparent pixels.
    #[test]
    fn a_pack_image_becomes_an_icon_of_its_pixels() {
        let px = 20u32;
        let mut rgba = vec![0u8; (px * px * 4) as usize];
        rgba[..4].copy_from_slice(&[255, 0, 0, 128]); // half-opaque red
        rgba[4..8].copy_from_slice(&[10, 20, 30, 255]); // opaque
        let img = Image { width: px, height: px, rgba };
        let icon = image_icon(&img, px).expect("an icon");
        let (w, h, color, mask) = icon_bits(icon);
        unsafe { DestroyIcon(icon) };
        assert_eq!((w, h), (px as i32, px as i32));
        assert_eq!(&color[..12], &[0, 0, 255, 128, 30, 20, 10, 255, 0, 0, 0, 0]);
        let clear: Vec<bool> = mask.chunks_exact(4).take(3).map(|p| p[0] != 0).collect();
        assert_eq!(clear, [false, false, true]);
        // a pack image of another size is not stretched into the list's cells
        assert!(image_icon(&img, 16).is_none());
    }

    /// An icon built from a PNG's decoded pixels has the same colour bits as the one Windows'
    /// loader makes of that PNG, so a pack icon blends in an image list as the embedded one does.
    #[test]
    fn a_pack_icon_matches_the_embedded_one_of_the_same_pixels() {
        for (icon, px) in [(UiIcon::ALL[0], 16), (UiIcon::ALL[3], 24)] {
            let png = icon.themed_png(px, false);
            let (w, h, rgba) = icons::decode_png(png).expect("embedded PNG");
            assert_eq!((w, h), (px, px));
            let ours = image_icon(&Image { width: w, height: h, rgba }, px).expect("an icon");
            let windows = png_icon(png, px);
            assert!(!windows.is_null());
            let (a, b) = (icon_bits(ours), icon_bits(windows));
            unsafe {
                DestroyIcon(ours);
                DestroyIcon(windows);
            }
            assert_eq!((a.0, a.1), (b.0, b.1));
            assert!(a.2 == b.2, "{icon:?} at {px} px: the colour bits differ");
            assert!(a.3 == b.3, "{icon:?} at {px} px: the masks differ");
        }
    }
}
