//! Help for settings and controls (D55) in the Win32 GUI: the help tooltips of a dialog (one
//! tooltip control per dialog, `TTF_SUBCLASS` tools, several lines, 0.7 s before and 20 s
//! shown), the tracking tip F1 shows beside the focused control, and the main window's menu
//! items and toolbar buttons described in the status bar while highlighted (`WM_MENUSELECT`,
//! the convention of the era). The texts are `frontend::lang`'s help table.

use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};

use rookparcel_frontend::lang::{self, H, S};
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{
    SB_SETTEXTW, SB_SIMPLE, SB_SIMPLEID, TOOLTIPS_CLASSW, TTDT_AUTOPOP, TTDT_INITIAL, TTF_ABSOLUTE,
    TTF_IDISHWND, TTF_SUBCLASS, TTF_TRACK, TTM_ADDTOOLW, TTM_NEWTOOLRECTW, TTM_POP, TTM_SETDELAYTIME,
    TTM_SETMAXTIPWIDTH, TTM_TRACKACTIVATE, TTM_TRACKPOSITION, TTM_UPDATETIPTEXTW, TTS_ALWAYSTIP,
    TTS_NOPREFIX, TTTOOLINFOW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, GetMenuStringW, GetWindowRect, MF_BYCOMMAND, MF_BYPOSITION, MF_POPUP, MF_SEPARATOR,
    MapDialogRect, WS_POPUP,
};

use crate::util::{send, wide};

/// The delay before a help tooltip shows, and how long it stays (D55).
const TIP_DELAY_MS: isize = 700;
const TIP_SHOW_MS: isize = 20_000;
/// How long the F1 tip stays, as the hover tips do.
pub const TIP_SHOW: std::time::Duration = std::time::Duration::from_millis(TIP_SHOW_MS as u64);
/// The widest a help tooltip gets before it wraps, in dialog units.
const TIP_WIDTH_DLU: i32 = 220;

/// The tracking tool's id in a dialog's F1 tip (no control has it).
const F1_TOOL: usize = 1;
/// Rectangle tools on the dialog itself, for greyed controls (which get no mouse messages, so
/// their own tool never fires): `RECT_TOOL + control id`.
const RECT_TOOL: usize = 0x1_0000;

/// A dialog's help tooltips and its F1 tip.
pub struct Tips {
    pub hover: HWND,
    pub f1: HWND,
}

impl Tips {
    /// Creates both for `dlg` (null handles if the tooltip class failed, which every call
    /// below then ignores).
    pub unsafe fn new(dlg: HWND) -> Tips {
        unsafe {
            let width = dlu(dlg, TIP_WIDTH_DLU) as LPARAM;
            let hover = tooltip(dlg);
            if !hover.is_null() {
                send(hover, TTM_SETMAXTIPWIDTH, 0, width);
                send(hover, TTM_SETDELAYTIME, TTDT_INITIAL as usize, TIP_DELAY_MS);
                send(hover, TTM_SETDELAYTIME, TTDT_AUTOPOP as usize, TIP_SHOW_MS);
            }
            let f1 = tooltip(dlg);
            if !f1.is_null() {
                send(f1, TTM_SETMAXTIPWIDTH, 0, width);
                // a tool added without a text is refused; F1 sets the real one
                let mut text = wide(" ");
                let mut ti = info(dlg, F1_TOOL, TTF_TRACK | TTF_ABSOLUTE, &mut text);
                send(f1, TTM_ADDTOOLW, 0, &mut ti as *mut _ as LPARAM);
            }
            Tips { hover, f1 }
        }
    }

    /// A help tooltip on `ctl`, child of `dlg`: on the control while it is enabled, and on its
    /// rectangle of the dialog while it is greyed (place it with [`Tips::place`]).
    pub unsafe fn add(&self, dlg: HWND, ctl: HWND, id: u16, text: &str) {
        if self.hover.is_null() || ctl.is_null() {
            return;
        }
        unsafe {
            // the tooltip copies the text
            let mut w = wide(text);
            let mut ti = info(dlg, ctl as usize, TTF_IDISHWND | TTF_SUBCLASS, &mut w);
            send(self.hover, TTM_ADDTOOLW, 0, &mut ti as *mut _ as LPARAM);
            let mut ti = info(dlg, RECT_TOOL + id as usize, TTF_SUBCLASS, &mut w);
            send(self.hover, TTM_ADDTOOLW, 0, &mut ti as *mut _ as LPARAM);
        }
    }

    /// Moves the rectangle tool of control `id` over `ctl` as it lies now, or to nothing when it
    /// is hidden (another Preferences page).
    pub unsafe fn place(&self, dlg: HWND, ctl: HWND, id: u16, shown: bool) {
        if self.hover.is_null() {
            return;
        }
        unsafe {
            let mut ti = info(dlg, RECT_TOOL + id as usize, 0, &mut []);
            if shown {
                let mut r: RECT = zeroed();
                GetWindowRect(ctl, &mut r);
                windows_sys::Win32::Graphics::Gdi::MapWindowPoints(
                    null_mut(),
                    dlg,
                    &mut r as *mut RECT as _,
                    2,
                );
                ti.rect = r;
            }
            send(self.hover, TTM_NEWTOOLRECTW, 0, &mut ti as *mut _ as LPARAM);
        }
    }

    /// F1: shows `text` under `ctl` until [`Tips::hide_f1`].
    pub unsafe fn show_f1(&self, dlg: HWND, ctl: HWND, text: &str) {
        if self.f1.is_null() {
            return;
        }
        unsafe {
            let mut w = wide(text);
            let mut ti = info(dlg, F1_TOOL, 0, &mut w);
            send(self.f1, TTM_UPDATETIPTEXTW, 0, &mut ti as *mut _ as LPARAM);
            let mut r: RECT = zeroed();
            GetWindowRect(ctl, &mut r);
            let (x, y) = (r.left as u16 as u32, (r.bottom + 2) as u16 as u32);
            send(self.f1, TTM_TRACKPOSITION, 0, (x | (y << 16)) as LPARAM);
            send(self.f1, TTM_TRACKACTIVATE, 1, &mut ti as *mut _ as LPARAM);
        }
    }

    pub unsafe fn hide_f1(&self, dlg: HWND) {
        if self.f1.is_null() {
            return;
        }
        unsafe {
            let mut ti = info(dlg, F1_TOOL, 0, &mut []);
            send(self.f1, TTM_TRACKACTIVATE, 0, &mut ti as *mut _ as LPARAM);
        }
    }
}

thread_local! {
    /// The tooltips [`control_tip`] and [`part_tip`] made, for [`theme_control_tips`].
    static CONTROL_TIPS: std::cell::RefCell<Vec<HWND>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// [`control_tip`]'s and [`part_tip`]'s tooltips follow the mode after a live switch (D64);
/// made with the mode of their time, they kept it (light over a dark window).
pub unsafe fn theme_control_tips() {
    CONTROL_TIPS.with(|t| {
        let mut tips = t.borrow_mut();
        // SAFETY: a handle is used only while it is a window still
        tips.retain(|&tip| unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(tip) } != 0);
        for &tip in tips.iter() {
            unsafe { crate::theme::theme_control(tip, crate::theme::Kind::Explorer) };
        }
    });
}

/// A plain tooltip on `ctl`, a child of `owner`, for one of the main window's small controls
/// (the Files filter's ×). The tooltip goes with `owner`.
pub unsafe fn control_tip(owner: HWND, ctl: HWND, text: &str) {
    unsafe {
        let tip = tooltip(owner);
        if tip.is_null() || ctl.is_null() {
            return;
        }
        CONTROL_TIPS.with(|t| t.borrow_mut().push(tip));
        // the tooltip copies the text
        let mut w = wide(text);
        let mut ti = info(owner, ctl as usize, TTF_IDISHWND | TTF_SUBCLASS, &mut w);
        send(tip, TTM_ADDTOOLW, 0, &mut ti as *mut _ as LPARAM);
    }
}

/// [`part_tip`]'s one tool.
const PART_TOOL: usize = 1;

/// A tooltip on a part of `ctl` that moves (the category list's row buttons): one rectangle
/// tool, on nothing until [`place_part_tip`] puts it somewhere. It subclasses `ctl` to see the
/// pointer, so a subclass of `ctl`'s own installed after it runs first. The tooltip goes with
/// `owner`.
pub unsafe fn part_tip(owner: HWND, ctl: HWND) -> HWND {
    unsafe {
        let tip = tooltip(owner);
        if tip.is_null() || ctl.is_null() {
            return tip;
        }
        CONTROL_TIPS.with(|t| t.borrow_mut().push(tip));
        // a tool added without a text is refused; `place_part_tip` sets the real one
        let mut text = wide(" ");
        let mut ti = info(ctl, PART_TOOL, TTF_SUBCLASS, &mut text);
        send(tip, TTM_ADDTOOLW, 0, &mut ti as *mut _ as LPARAM);
        tip
    }
}

/// Moves [`part_tip`]'s tool to `rect` of `ctl`, saying `text`, or to nothing (`None`); a tip
/// showing goes.
pub unsafe fn place_part_tip(tip: HWND, ctl: HWND, part: Option<(RECT, &str)>) {
    if tip.is_null() {
        return;
    }
    unsafe {
        send(tip, TTM_POP, 0, 0);
        let mut w = wide(part.map_or(" ", |(_, text)| text));
        let mut ti = info(ctl, PART_TOOL, 0, &mut w);
        if let Some((r, _)) = part {
            ti.rect = r;
        }
        send(tip, TTM_NEWTOOLRECTW, 0, &mut ti as *mut _ as LPARAM);
        // the tooltip copies the text
        send(tip, TTM_UPDATETIPTEXTW, 0, &mut ti as *mut _ as LPARAM);
    }
}

/// Puts a tooltip about to show (`TTN_SHOW`) under the pointer's drawn shape at `dpi`, the
/// DPI of the window under the pointer. comctl32 places it by the cursor's size at the
/// process's start, so after a live change to 150 % it opened 18 px below the pointer where
/// the arrow reaches 26, and a pointer on the bottom of a small button ran onto the tip.
pub unsafe fn place_below_pointer(tip: HWND, dpi: u32) {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetCursorPos, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos,
    };
    unsafe {
        let mut pt = POINT { x: 0, y: 0 };
        let mut r: RECT = zeroed();
        if GetCursorPos(&mut pt) == 0 || GetWindowRect(tip, &mut r) == 0 {
            return;
        }
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let (mut x, mut y) = (pt.x, pt.y + pointer_depth(dpi));
        // on the screen: above the pointer at the bottom edge, in from the right one
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST), &mut mi) != 0 {
            let work = mi.rcWork;
            if y + h > work.bottom {
                y = pt.y - h;
            }
            x = x.min(work.right - w).max(work.left);
            y = y.max(work.top);
        }
        SetWindowPos(tip, null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

/// How far below its hot spot the pointer's drawn shape reaches at `dpi` (pixels): the lowest
/// opaque row of the cursor's image, scaled to the cursor size at `dpi` (Windows draws a
/// cursor at the monitor's scale from an image of another size).
unsafe fn pointer_depth(dpi: u32) -> i32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::{CURSORINFO, GetCursorInfo};
    unsafe {
        let mut ci: CURSORINFO = zeroed();
        ci.cbSize = size_of::<CURSORINFO>() as u32;
        let cursor = if GetCursorInfo(&mut ci) == 0 { null_mut() } else { ci.hCursor };
        cursor_depth(cursor, dpi)
    }
}

/// [`pointer_depth`] of `cursor` (the arrow's shape where there is none).
unsafe fn cursor_depth(cursor: windows_sys::Win32::UI::WindowsAndMessaging::HCURSOR, dpi: u32) -> i32 {
    use windows_sys::Win32::Graphics::Gdi::{
        BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits,
        GetObjectW, HBITMAP, ReleaseDC,
    };
    use windows_sys::Win32::UI::HiDpi::GetSystemMetricsForDpi;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetIconInfo, ICONINFO, SM_CYCURSOR};
    let size = unsafe { GetSystemMetricsForDpi(SM_CYCURSOR, dpi) };
    // the arrow's own shape: 19 of its 32 rows
    let fallback = (size * 19 + 16) / 32;
    unsafe {
        let mut ii: ICONINFO = zeroed();
        if cursor.is_null() || GetIconInfo(cursor, &mut ii) == 0 {
            return fallback;
        }
        // 32-bit rows, top down
        let pixels = |bmp: HBITMAP| -> Option<(i32, i32, Vec<u32>)> {
            let mut bm: BITMAP = zeroed();
            if bmp.is_null() || GetObjectW(bmp, size_of::<BITMAP>() as i32, &mut bm as *mut _ as *mut _) == 0
            {
                return None;
            }
            let (w, h) = (bm.bmWidth, bm.bmHeight);
            let mut bi: BITMAPINFO = zeroed();
            bi.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..zeroed()
            };
            let mut buf = vec![0u32; (w * h).max(0) as usize];
            let dc = GetDC(null_mut());
            let rows = GetDIBits(dc, bmp, 0, h as u32, buf.as_mut_ptr() as *mut _, &mut bi, DIB_RGB_COLORS);
            ReleaseDC(null_mut(), dc);
            (rows == h).then_some((w, h, buf))
        };
        let mask = pixels(ii.hbmMask);
        let color = pixels(ii.hbmColor);
        DeleteObject(ii.hbmMask);
        if !ii.hbmColor.is_null() {
            DeleteObject(ii.hbmColor);
        }
        // the lowest row with a pixel drawn: by alpha in a colour image that has it, else where
        // the AND mask keeps nothing of the screen (or, for a monochrome one, the XOR half
        // inverts it)
        // row `y` of a `w` wide image; empty past its end (a mask need not match its colour
        // image's size, and a panic here would abort the program)
        let row = |px: &[u32], w: i32, y: i32| -> Vec<u32> {
            px.get((y * w) as usize..((y + 1) * w) as usize).map(<[u32]>::to_vec).unwrap_or_default()
        };
        let lowest = match (&color, &mask) {
            (Some((w, h, c)), _) if c.iter().any(|p| p >> 24 != 0) => {
                (0..*h).rev().find(|&y| row(c, *w, y).iter().any(|p| p >> 24 != 0)).map(|y| (y, *h))
            }
            (Some(_), Some((w, h, m))) => {
                (0..*h).rev().find(|&y| row(m, *w, y).iter().any(|p| p & 0xff_ffff == 0)).map(|y| (y, *h))
            }
            (None, Some((w, h2, m))) => {
                let h = h2 / 2;
                (0..h)
                    .rev()
                    .find(|&y| {
                        let (and, xor) = (row(m, *w, y), row(m, *w, y + h));
                        and.iter().zip(&xor).any(|(a, x)| a & 0xff_ffff == 0 || x & 0xff_ffff != 0)
                    })
                    .map(|y| (y, h))
            }
            _ => None,
        };
        match lowest {
            Some((row, h)) if h > 0 => ((row + 1 - ii.yHotspot as i32).max(1) * size + h / 2) / h,
            _ => fallback,
        }
    }
}

unsafe fn tooltip(dlg: HWND) -> HWND {
    unsafe {
        let tip = CreateWindowExW(
            0,
            TOOLTIPS_CLASSW,
            null(),
            WS_POPUP | TTS_ALWAYSTIP | TTS_NOPREFIX,
            0,
            0,
            0,
            0,
            dlg,
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        crate::theme::theme_control(tip, crate::theme::Kind::Explorer);
        tip
    }
}

fn info(dlg: HWND, id: usize, flags: u32, text: &mut [u16]) -> TTTOOLINFOW {
    let mut ti: TTTOOLINFOW = unsafe { zeroed() };
    ti.cbSize = size_of::<TTTOOLINFOW>() as u32;
    ti.uFlags = flags;
    ti.hwnd = dlg;
    ti.uId = id;
    ti.lpszText = if text.is_empty() { null_mut() } else { text.as_mut_ptr() };
    ti
}

unsafe fn dlu(dlg: HWND, x: i32) -> i32 {
    let mut rc = RECT { left: 0, top: 0, right: x, bottom: 0 };
    unsafe { MapDialogRect(dlg, &mut rc) };
    rc.right
}

/// The help for a menu item or toolbar button by the text it shows (`&Add Torrent...\tCtrl+O`):
/// the help key named like the string key whose current text it is, among the menus', the
/// toolbar's and Auto Shutdown's. This also covers Hide / Show and submenus without commands.
pub fn for_menu_text(text: &str) -> Option<H> {
    let text = text.split('\t').next().unwrap_or(text);
    if text.is_empty() {
        return None;
    }
    H::ALL.iter().copied().find(|h| {
        let k = h.key();
        (k.starts_with("Menu")
            || k.starts_with("Tool")
            || k.starts_with("Shutdown")
            || k.starts_with("Peers"))
            && S::from_key(k).is_some_and(|s| lang::text(s) == text)
    })
}

/// When the captions (including access keys) are the same in a language,
/// distinguish the two folder commands by the item tag. The icon mapper uses
/// small positive indices and ignores this sentinel.
const MANY_FOLDERS: usize = usize::MAX;
pub unsafe fn mark_many_folders(menu: windows_sys::Win32::UI::WindowsAndMessaging::HMENU, id: u16) {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        let mut info: MENUITEMINFOW = zeroed();
        info.cbSize = size_of::<MENUITEMINFOW>() as u32;
        info.fMask = MIIM_DATA;
        info.dwItemData = MANY_FOLDERS;
        SetMenuItemInfoW(menu, id as u32, 0, &info);
    }
}

fn item_help(shown: &str, tag: usize) -> Option<H> {
    if tag == MANY_FOLDERS { Some(H::MenuOpenFolderMany) } else { for_menu_text(shown) }
}

/// `WM_MENUSELECT` on the main window: the highlighted item's help in the status bar (in its
/// simple mode, so the parts keep their texts), back to the parts when the menu closes.
pub unsafe fn menu_select(status: HWND, wparam: usize, lparam: LPARAM) {
    if status.is_null() {
        return;
    }
    let (item, flags) = (crate::util::loword(wparam) as u32, crate::util::hiword(wparam) as u32);
    let menu = lparam as windows_sys::Win32::UI::WindowsAndMessaging::HMENU;
    unsafe {
        if flags == 0xffff && menu.is_null() {
            send(status, SB_SIMPLE, 0, 0);
            return;
        }
        let mut text = String::new();
        if flags & MF_SEPARATOR == 0 && !menu.is_null() {
            let by = if flags & MF_POPUP != 0 { MF_BYPOSITION } else { MF_BYCOMMAND };
            let mut buf = [0u16; 260];
            let n = GetMenuStringW(menu, item, buf.as_mut_ptr(), buf.len() as i32, by);
            let shown = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
            use windows_sys::Win32::UI::WindowsAndMessaging::{GetMenuItemInfoW, MENUITEMINFOW, MIIM_DATA};
            let mut info: MENUITEMINFOW = zeroed();
            info.cbSize = size_of::<MENUITEMINFOW>() as u32;
            info.fMask = MIIM_DATA;
            GetMenuItemInfoW(menu, item, (by == MF_BYPOSITION) as i32, &mut info);
            if let Some(h) = item_help(&shown, info.dwItemData) {
                text = lang::help(h).to_owned();
            }
        }
        show_simple(status, &text);
    }
}

/// [`menu_select`] for an item that has no help of its own: the status bar's simple mode, empty.
pub unsafe fn menu_select_none(status: HWND) {
    if !status.is_null() {
        unsafe { show_simple(status, "") }
    }
}

/// The toolbar's hot button changed (`TBN_HOTITEMCHANGE`): its help in the status bar, or the
/// parts back when the pointer leaves the toolbar (`button` `None`).
pub unsafe fn toolbar_hot(status: HWND, button: Option<S>) {
    if status.is_null() {
        return;
    }
    unsafe {
        match button.and_then(H::for_label) {
            Some(h) => show_simple(status, lang::help(h)),
            None => {
                send(status, SB_SIMPLE, 0, 0);
            }
        }
    }
}

unsafe fn show_simple(status: HWND, text: &str) {
    unsafe {
        send(status, SB_SIMPLE, 1, 0);
        let w = wide(text);
        send(status, SB_SETTEXTW, SB_SIMPLEID as usize, w.as_ptr() as LPARAM);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tip under the pointer clears its drawn shape at the scale it is drawn at now: deeper at
    /// 150 % than at 100 % (comctl32 kept the start's depth after a live change). Measured on the
    /// arrow, not the live pointer (a text cursor under the user's mouse is shallower).
    #[test]
    fn the_pointer_s_depth_follows_the_scale() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{IDC_ARROW, LoadCursorW};
        let arrow = unsafe { LoadCursorW(null_mut(), IDC_ARROW) };
        assert!(!arrow.is_null());
        let (at100, at150) = unsafe { (cursor_depth(arrow, 96), cursor_depth(arrow, 144)) };
        assert!((8..=32).contains(&at100), "{at100} px at 100 %");
        assert!(at150 > at100 && at150 <= 48, "{at150} px at 150 %, {at100} at 100 %");
    }

    #[test]
    fn menu_texts_find_their_help() {
        let add = format!("{}\tCtrl+O", lang::text(S::MenuAddTorrent));
        assert_eq!(for_menu_text(&add), Some(H::MenuAddTorrent));
        assert_eq!(item_help(lang::text(S::MenuOpenFolder), 0), Some(H::MenuOpenFolder));
        assert_eq!(item_help(lang::text(S::MenuOpenFolderMany), MANY_FOLDERS), Some(H::MenuOpenFolderMany));
        assert_eq!(for_menu_text(lang::text(S::ShutdownQuitDownloads)), Some(H::ShutdownQuitDownloads));
        assert_eq!(for_menu_text(lang::text(S::MenuProfiles)), Some(H::MenuProfiles));
        // a label or profile name is not a menu text
        assert_eq!(for_menu_text("Linux ISOs"), None);
        assert_eq!(for_menu_text(""), None);
    }
}
