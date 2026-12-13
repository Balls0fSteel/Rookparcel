//! Help > Donate: open a provider directly or read the project's donation page.
//! The dialog sizes itself to its text, which differs in length between the languages.

use std::mem::zeroed;
use std::ptr::{null, null_mut};

use rookparcel_frontend::{lang, tr, update};
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    DT_CALCRECT, DT_NOPREFIX, DT_SINGLELINE, DT_WORDBREAK, DrawTextW, GetDC, HFONT, ReleaseDC, SelectObject,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRectEx, BS_DEFPUSHBUTTON, BS_PUSHBUTTON, DLGTEMPLATE, DialogBoxIndirectParamW, EndDialog,
    GWL_EXSTYLE, GWL_STYLE, GetDlgItem, GetWindowLongW, GetWindowRect, IDCANCEL, IDOK, MapDialogRect,
    MoveWindow, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos, SetWindowTextW, WM_COMMAND, WM_GETFONT,
    WM_INITDIALOG, WS_CHILD, WS_TABSTOP, WS_VISIBLE,
};

use crate::dialogs::{BUTTON, STATIC, Template};
use crate::util::{loword, send, wide};

const ID_TEXT: u16 = 100;
const ID_PAYPAL: u16 = 101;
const ID_GITHUB: u16 = 102;
/// Open Donation Page is the dialog's OK (Enter), Close its Cancel (Escape).
const ID_OPEN: u16 = IDOK as u16;
const ID_CLOSE: u16 = IDCANCEL as u16;

/// `SS_NOPREFIX`: the text is shown as it is.
const SS_NOPREFIX: u32 = 0x80;

/// In dialog units: the margins, the text's width, the gap above the buttons and between
/// them, a button's height, its smallest width and the room around its label.
const MARGIN: i32 = 7;
const TEXT_W: i32 = 230;
const GAP_Y: i32 = 10;
const GAP_X: i32 = 4;
const BUTTON_H: i32 = 14;
const BUTTON_MIN_W: i32 = 50;
const BUTTON_PAD: i32 = 12;
/// The template's size; `layout` gives the dialog the one its texts need.
const WIDTH: i16 = (TEXT_W + 2 * MARGIN) as i16;
const HEIGHT: i16 = 110;

/// The window title: the menu item without its mnemonic.
pub fn title() -> String {
    lang::plain(tr!(MenuDonate))
}

/// Shows the dialog, modal to `owner`, then opens the chosen link in the browser.
pub fn show(owner: HWND) {
    let template = template();
    let pressed = unsafe {
        DialogBoxIndirectParamW(
            GetModuleHandleW(null()),
            template.as_ptr() as *const DLGTEMPLATE,
            owner,
            Some(proc_),
            0,
        )
    };
    if let Some(url) = destination(pressed) {
        crate::app::open_url(owner, url);
    }
}

fn destination(pressed: isize) -> Option<&'static str> {
    let [(_, paypal), (_, github)] = update::DONATION_METHODS;
    match u16::try_from(pressed).ok()? {
        ID_OPEN => Some(update::DONATE_URL),
        ID_PAYPAL => Some(paypal),
        ID_GITHUB => Some(github),
        _ => None,
    }
}

fn template() -> Vec<u16> {
    let mut t = Template::new(WIDTH, HEIGHT);
    let button = WS_CHILD | WS_VISIBLE | WS_TABSTOP;
    // layout positions every control. Keep the initial focus on the project's page.
    t.item(STATIC, ID_TEXT, WS_CHILD | WS_VISIBLE | SS_NOPREFIX, [0; 4], tr!(DonateText));
    t.item(BUTTON, ID_OPEN, button | BS_DEFPUSHBUTTON as u32, [0; 4], tr!(DonateOpen));
    let [(paypal, _), (github, _)] = update::DONATION_METHODS;
    for (id, label) in [(ID_CLOSE, tr!(BtnClose)), (ID_PAYPAL, paypal), (ID_GITHUB, github)] {
        t.item(BUTTON, id, button | BS_PUSHBUTTON as u32, [0; 4], label);
    }
    t.finish()
}

/// Dialog units to pixels for this dialog's font.
unsafe fn pixels(dlg: HWND, x: i32, y: i32) -> (i32, i32) {
    let mut r = RECT { left: 0, top: 0, right: x, bottom: y };
    unsafe { MapDialogRect(dlg, &mut r) };
    (r.right, r.bottom)
}

/// The size `text` takes in the dialog's font: on one line (a button's label, its & not
/// counted), or wrapped at `wrap` pixels (the text).
unsafe fn measure(dlg: HWND, text: &str, wrap: Option<i32>) -> (i32, i32) {
    unsafe {
        let dc = GetDC(dlg);
        let old = SelectObject(dc, send(dlg, WM_GETFONT, 0, 0) as HFONT);
        let mut r = RECT { left: 0, top: 0, right: wrap.unwrap_or(0), bottom: 0 };
        let flags = match wrap {
            Some(_) => DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX,
            None => DT_CALCRECT | DT_SINGLELINE,
        };
        let w = wide(text);
        DrawTextW(dc, w.as_ptr(), -1, &mut r, flags);
        SelectObject(dc, old);
        ReleaseDC(dlg, dc);
        (r.right, r.bottom)
    }
}

/// Give the providers equal space above the page and Close buttons. Size the window to
/// the translated text and both rows of buttons, keeping the template's centre.
unsafe fn layout(dlg: HWND) {
    unsafe {
        let (m, my) = pixels(dlg, MARGIN, MARGIN);
        let (gap_x, gap_y) = pixels(dlg, GAP_X, GAP_Y);
        let (min_w, bh) = pixels(dlg, BUTTON_MIN_W, BUTTON_H);
        let (pad, _) = pixels(dlg, BUTTON_PAD, 0);
        let button_w = |text: &str| (measure(dlg, text, None).0 + pad).max(min_w);
        let (open_w, close_w) = (button_w(tr!(DonateOpen)), button_w(tr!(BtnClose)));
        let [a, b] = update::DONATION_METHODS.map(|(name, _)| button_w(name));
        let inner = pixels(dlg, TEXT_W, 0).0.max(open_w + gap_x + close_w).max(2 * a.max(b) + gap_x);
        let (_, text_h) = measure(dlg, tr!(DonateText), Some(inner));
        let methods_y = my + text_h + gap_y;
        let by = methods_y + bh + my;
        let (cw, ch) = (inner + 2 * m, by + bh + my);

        let mut want = RECT { left: 0, top: 0, right: cw, bottom: ch };
        let style = GetWindowLongW(dlg, GWL_STYLE) as u32;
        let ex = GetWindowLongW(dlg, GWL_EXSTYLE) as u32;
        AdjustWindowRectEx(&mut want, style, 0, ex);
        let (w, h) = (want.right - want.left, want.bottom - want.top);
        let mut now: RECT = zeroed();
        GetWindowRect(dlg, &mut now);
        let x = now.left + (now.right - now.left - w) / 2;
        let y = now.top + (now.bottom - now.top - h) / 2;
        SetWindowPos(dlg, null_mut(), x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);

        MoveWindow(GetDlgItem(dlg, ID_TEXT as i32), m, my, inner, text_h, 1);
        let half = (inner - gap_x) / 2;
        MoveWindow(GetDlgItem(dlg, ID_PAYPAL as i32), m, methods_y, half, bh, 1);
        MoveWindow(GetDlgItem(dlg, ID_GITHUB as i32), cw - m - half, methods_y, half, bh, 1);
        MoveWindow(GetDlgItem(dlg, ID_CLOSE as i32), cw - m - close_w, by, close_w, bh, 1);
        MoveWindow(GetDlgItem(dlg, ID_OPEN as i32), cw - m - close_w - gap_x - open_w, by, open_w, bh, 1);
    }
}

unsafe extern "system" fn proc_(dlg: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> isize {
    unsafe {
        if let Some(r) = crate::theme::dialog_message(dlg, msg, wp, lp) {
            return r;
        }
        match msg {
            WM_INITDIALOG => {
                SetWindowTextW(dlg, wide(&title()).as_ptr());
                layout(dlg);
                1
            }
            WM_COMMAND if matches!(loword(wp), ID_OPEN | ID_CLOSE | ID_PAYPAL | ID_GITHUB) => {
                EndDialog(dlg, loword(wp) as isize);
                1
            }
            _ => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    //! The dialog built from its template, hidden and modeless.

    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::MapWindowPoints;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateDialogIndirectParamW, DestroyWindow, GetClientRect,
    };

    use super::*;
    use crate::util::window_text;

    struct Dialog(HWND);

    impl Drop for Dialog {
        fn drop(&mut self) {
            unsafe { DestroyWindow(self.0) };
        }
    }

    fn open() -> Dialog {
        let template = template();
        let dlg = unsafe {
            CreateDialogIndirectParamW(
                GetModuleHandleW(null()),
                template.as_ptr() as *const DLGTEMPLATE,
                null_mut(),
                Some(proc_),
                0,
            )
        };
        assert!(!dlg.is_null(), "the template does not load");
        Dialog(dlg)
    }

    /// A control's rectangle in the dialog's client area.
    unsafe fn rect(dlg: HWND, id: u16) -> RECT {
        unsafe {
            let mut r: RECT = zeroed();
            GetWindowRect(GetDlgItem(dlg, id as i32), &mut r);
            MapWindowPoints(null_mut(), dlg, &mut r as *mut RECT as *mut POINT, 2);
            // a mirrored dialog maps left and right swapped
            if r.left > r.right {
                std::mem::swap(&mut r.left, &mut r.right);
            }
            r
        }
    }

    #[test]
    fn shows_the_text_and_routes_each_button_to_its_own_page() {
        let d = open();
        unsafe {
            assert_eq!(window_text(d.0), title());
            assert_eq!(title(), "Donate");
            assert_eq!(window_text(GetDlgItem(d.0, ID_TEXT as i32)), tr!(DonateText));
            assert_eq!(window_text(GetDlgItem(d.0, ID_OPEN as i32)), tr!(DonateOpen));
            assert_eq!(window_text(GetDlgItem(d.0, ID_CLOSE as i32)), tr!(BtnClose));
            for (id, (name, url)) in [ID_PAYPAL, ID_GITHUB].into_iter().zip(update::DONATION_METHODS) {
                assert_eq!(window_text(GetDlgItem(d.0, id as i32)), name);
                assert_eq!(destination(id as isize), Some(url));
            }
            assert_eq!(destination(ID_OPEN as isize), Some(update::DONATE_URL));
            assert_eq!(destination(ID_CLOSE as isize), None);
            assert_eq!(destination(-1), None);
            assert!(update::DONATE_URL.starts_with(update::WEBSITE_URL));
        }
    }

    #[test]
    fn the_dialog_fits_its_texts() {
        for language in lang::LANGUAGES {
            lang::for_this_thread(language.code);
            check_layout();
        }
        lang::for_this_thread("en");
    }

    fn check_layout() {
        let d = open();
        unsafe {
            let mut c: RECT = zeroed();
            GetClientRect(d.0, &mut c);
            let (text, open, close) = (rect(d.0, ID_TEXT), rect(d.0, ID_OPEN), rect(d.0, ID_CLOSE));
            let (m, my) = pixels(d.0, MARGIN, MARGIN);
            // the text at the size its wrapped lines take
            let (_, need) = measure(d.0, tr!(DonateText), Some(text.right - text.left));
            assert_eq!(text.bottom - text.top, need);
            assert!(need >= 3 * measure(d.0, "X", None).1, "several lines: {need}");
            let (paypal, github) = (rect(d.0, ID_PAYPAL), rect(d.0, ID_GITHUB));
            let [(p, _), (g, _)] = update::DONATION_METHODS;
            for (r, label) in [(paypal, p), (github, g)] {
                assert!(r.right - r.left >= measure(d.0, label, None).0 + 8, "{label}");
                assert!(r.top > text.bottom && r.bottom < open.top, "{label}");
                assert!(r.left >= m && r.right <= c.right - m, "{label} inside the margins");
            }
            assert!(paypal.right < github.left || github.right < paypal.left);
            assert_eq!(paypal.right - paypal.left, github.right - github.left);
            for (r, label) in [(open, tr!(DonateOpen)), (close, tr!(BtnClose))] {
                assert!(r.right - r.left >= measure(d.0, label, None).0 + 8, "{label}");
                assert!(r.top > text.bottom && r.bottom == c.bottom - my, "{label}");
                assert!(r.left >= m && r.right <= c.right - m, "{label} inside the margins");
            }
            assert!(open.right < close.left || close.right < open.left);
            assert_eq!((text.left, text.top, text.right), (m, my, c.right - m));
        }
    }
}
