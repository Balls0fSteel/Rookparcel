//! Common dialogs and a small text-input dialog built from an in-memory template (no resource
//! compiler).

use std::mem::{size_of, zeroed};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use rookparcel_frontend::tr;
use rookparcel_frontend::ui_lock::Form;
use windows_sys::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows_sys::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows_sys::Win32::System::Ole::CF_UNICODETEXT;
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, GetSaveFileNameW, OFN_ALLOWMULTISELECT, OFN_EXPLORER, OFN_FILEMUSTEXIST,
    OFN_HIDEREADONLY, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows_sys::Win32::UI::HiDpi::SystemParametersInfoForDpi;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BS_DEFPUSHBUTTON, BS_PUSHBUTTON, DLGTEMPLATE, DS_CENTER, DS_MODALFRAME, DestroyIcon,
    DialogBoxIndirectParamW, ES_AUTOHSCROLL, ES_NUMBER, ES_PASSWORD, EndDialog, GetDlgItem,
    GetWindowLongPtrW, HICON, ICON_BIG, ICON_SMALL, IDCANCEL, IDOK, IDYES, MB_DEFBUTTON2, MB_ICONERROR,
    MB_ICONINFORMATION, MB_ICONQUESTION, MB_ICONWARNING, MB_OK, MB_RIGHT, MB_RTLREADING, MB_SETFOREGROUND,
    MB_USERICON, MB_YESNO, MSGBOXPARAMSW, MessageBoxIndirectW, MessageBoxW, NONCLIENTMETRICSW,
    SPI_GETNONCLIENTMETRICS, SendMessageW, SetForegroundWindow, SetWindowLongPtrW, SetWindowTextW,
    WM_COMMAND, WM_INITDIALOG, WM_NEXTDLGCTL, WM_SETICON, WS_BORDER, WS_CAPTION, WS_CHILD, WS_EX_LAYOUTRTL,
    WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU, WS_TABSTOP, WS_THICKFRAME, WS_VISIBLE,
};

use windows_sys::Win32::UI::Controls::{
    EM_LIMITTEXT, EM_SETSEL, TASKDIALOG_BUTTON, TASKDIALOGCONFIG, TD_INFORMATION_ICON, TD_WARNING_ICON,
    TDCBF_CANCEL_BUTTON, TDF_ALLOW_DIALOG_CANCELLATION, TDF_POSITION_RELATIVE_TO_WINDOW, TDF_RTL_LAYOUT,
    TDF_SIZE_TO_CONTENT, TaskDialogIndirect,
};

use crate::util::{from_wide, from_wide_ptr, loword, rtl, wide, window_text};

/// File → Add Torrent: one or more `.torrent` files.
pub fn open_torrents(owner: HWND) -> Vec<String> {
    let filter = wide(&torrent_filter());
    let title = wide(tr!(PickTorrent));
    let mut buf = vec![0u16; 64 * 1024];
    unsafe {
        let mut ofn: OPENFILENAMEW = zeroed();
        ofn.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = owner;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrFile = buf.as_mut_ptr();
        ofn.nMaxFile = buf.len() as u32;
        ofn.lpstrTitle = title.as_ptr();
        ofn.Flags = OFN_EXPLORER | OFN_ALLOWMULTISELECT | OFN_FILEMUSTEXIST | OFN_HIDEREADONLY;
        if GetOpenFileNameW(&mut ofn) == 0 {
            return Vec::new();
        }
    }
    // One file: its full path. Several: the folder, then each name, NUL-separated.
    let parts: Vec<String> =
        buf.split(|&c| c == 0).take_while(|s| !s.is_empty()).map(String::from_utf16_lossy).collect();
    match parts.as_slice() {
        [] => Vec::new(),
        [one] => vec![one.clone()],
        [dir, names @ ..] => names.iter().map(|n| format!("{}\\{n}", dir.trim_end_matches('\\'))).collect(),
    }
}

/// The Files tab's Relocate: where file `current` should be, starting at it (its folder when
/// that exists). Choosing an existing file does not ask to replace it: the torrent is pointed
/// at it, and the engine never overwrites one (see `TorrentHandle::rename_file`).
pub fn relocate_file(owner: HWND, current: &Path) -> Option<PathBuf> {
    let filter = wide(&all_files_filter());
    let title = wide(tr!(PickRelocate));
    let dir = current.parent().filter(|d| d.is_dir()).map(|d| wide(&d.to_string_lossy()));
    let mut buf = vec![0u16; 32 * 1024];
    let name = current.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    for (i, c) in name.encode_utf16().take(buf.len() - 1).enumerate() {
        buf[i] = c;
    }
    unsafe {
        let mut ofn: OPENFILENAMEW = zeroed();
        ofn.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = owner;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrFile = buf.as_mut_ptr();
        ofn.nMaxFile = buf.len() as u32;
        ofn.lpstrTitle = title.as_ptr();
        ofn.lpstrInitialDir = dir.as_ref().map_or(null(), |d| d.as_ptr());
        ofn.Flags = OFN_EXPLORER | OFN_PATHMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR;
        if GetSaveFileNameW(&mut ofn) == 0 {
            return None;
        }
    }
    Some(PathBuf::from(from_wide(&buf)))
}

/// A Save As dialog for a `.torrent` file, offering `name` (Export .torrent); it asks before
/// replacing a file.
pub fn save_torrent(owner: HWND, title: &str, name: &str) -> Option<PathBuf> {
    let filter = wide(&torrent_filter());
    let title = wide(title);
    let ext = wide("torrent");
    let mut buf = vec![0u16; 32 * 1024];
    for (i, c) in name.encode_utf16().take(buf.len() - 1).enumerate() {
        buf[i] = c;
    }
    unsafe {
        let mut ofn: OPENFILENAMEW = zeroed();
        ofn.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = owner;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrFile = buf.as_mut_ptr();
        ofn.nMaxFile = buf.len() as u32;
        ofn.lpstrTitle = title.as_ptr();
        ofn.lpstrDefExt = ext.as_ptr();
        ofn.Flags =
            OFN_EXPLORER | OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR;
        if GetSaveFileNameW(&mut ofn) == 0 {
            return None;
        }
    }
    Some(PathBuf::from(from_wide(&buf)))
}

/// The file dialogs' filter: `.torrent` files, then all files.
pub fn torrent_filter() -> String {
    format!("{}\0*.torrent\0{}\0*.*\0", tr!(FilterTorrents), tr!(FilterAllFiles))
}

/// The file dialogs' filter for any file.
pub fn all_files_filter() -> String {
    format!("{}\0*.*\0", tr!(FilterAllFiles))
}

pub fn error(owner: HWND, text: &str) {
    message(owner, text, MB_OK | MB_ICONERROR);
}

/// Help > About: the text with the application icon.
pub fn about(owner: HWND, text: &str) {
    let (t, c) = (wide(text), wide("Rookparcel"));
    unsafe {
        let mut p: MSGBOXPARAMSW = zeroed();
        p.cbSize = size_of::<MSGBOXPARAMSW>() as u32;
        p.hwndOwner = owner;
        p.hInstance = GetModuleHandleW(null());
        p.lpszText = t.as_ptr();
        p.lpszCaption = c.as_ptr();
        p.dwStyle = MB_OK | MB_USERICON | rtl(MB_RTLREADING | MB_RIGHT);
        p.lpszIcon = crate::icons::app_icon_resource();
        MessageBoxIndirectW(&p);
    }
}

pub fn info(owner: HWND, text: &str) {
    message(owner, text, MB_OK | MB_ICONINFORMATION);
}

pub fn confirm(owner: HWND, text: &str) -> bool {
    message(owner, text, MB_YESNO | MB_ICONWARNING) == IDYES
}

/// A Yes / No question whose Yes takes a risk (Download Anyway, D93): No is the default, so
/// Enter does not say yes.
pub fn confirm_risk(owner: HWND, text: &str) -> bool {
    message(owner, text, MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) == IDYES
}

/// A Yes / No question that risks nothing (Help > Check for Updates).
pub fn ask(owner: HWND, text: &str) -> bool {
    message(owner, text, MB_YESNO | MB_ICONQUESTION) == IDYES
}

/// A question with buttons of its own, the first the default, and Cancel: the index of the
/// button chosen, `None` for Cancel, Escape or the close box (a task dialog, with the
/// application icon; the update's "Download and install" / "Open download page").
pub fn choose(owner: HWND, text: &str, buttons: &[&str]) -> Option<usize> {
    if cfg!(test) {
        told(text);
        return None;
    }
    let (t, c) = (wide(text), wide("Rookparcel"));
    let texts: Vec<Vec<u16>> = buttons.iter().map(|b| wide(b)).collect();
    let buttons: Vec<TASKDIALOG_BUTTON> = texts
        .iter()
        .enumerate()
        .map(|(i, b)| TASKDIALOG_BUTTON { nButtonID: 100 + i as i32, pszButtonText: b.as_ptr() })
        .collect();
    unsafe {
        let mut cfg: TASKDIALOGCONFIG = zeroed();
        cfg.cbSize = size_of::<TASKDIALOGCONFIG>() as u32;
        cfg.hwndParent = owner;
        cfg.hInstance = GetModuleHandleW(null());
        cfg.dwFlags = TDF_ALLOW_DIALOG_CANCELLATION
            | TDF_POSITION_RELATIVE_TO_WINDOW
            | TDF_SIZE_TO_CONTENT
            | rtl(TDF_RTL_LAYOUT as u32) as i32;
        cfg.dwCommonButtons = TDCBF_CANCEL_BUTTON;
        cfg.pszWindowTitle = c.as_ptr();
        cfg.Anonymous1.pszMainIcon = crate::icons::app_icon_resource();
        cfg.pszContent = t.as_ptr();
        cfg.cButtons = buttons.len() as u32;
        cfg.pButtons = buttons.as_ptr();
        cfg.nDefaultButton = 100;
        let mut pressed = 0i32;
        if TaskDialogIndirect(&cfg, &mut pressed, null_mut(), null_mut()) < 0 {
            return None;
        }
        (pressed >= 100).then(|| (pressed - 100) as usize)
    }
}

/// A warning with a heading, buttons of its own and a footnote; the last button is the one that
/// leaves things as they are: it is the default, and Escape and the close box choose it too
/// (the fake download check's review, D93). `more`: a label and the text it shows under the
/// content, closed at first (the review's Show the Files). The index of the button chosen.
pub fn warn_choose(
    owner: HWND,
    title: &str,
    heading: &str,
    text: &str,
    footer: &str,
    buttons: &[&str],
    more: Option<(&str, &str)>,
) -> usize {
    let last = buttons.len().saturating_sub(1);
    if cfg!(test) {
        let shown = more.map(|(l, m)| format!("\n{l}\n{m}")).unwrap_or_default();
        told(&format!("{heading}\n{text}{shown}"));
        return last;
    }
    let (ti, h, t, f) = (wide(title), wide(heading), wide(text), wide(footer));
    let (label, extra) = more.map(|(l, m)| (wide(l), wide(m))).unzip();
    let texts: Vec<Vec<u16>> = buttons.iter().map(|b| wide(b)).collect();
    let buttons: Vec<TASKDIALOG_BUTTON> = texts
        .iter()
        .enumerate()
        .map(|(i, b)| TASKDIALOG_BUTTON { nButtonID: 100 + i as i32, pszButtonText: b.as_ptr() })
        .collect();
    unsafe {
        let mut cfg: TASKDIALOGCONFIG = zeroed();
        cfg.cbSize = size_of::<TASKDIALOGCONFIG>() as u32;
        cfg.hwndParent = owner;
        cfg.hInstance = GetModuleHandleW(null());
        cfg.dwFlags = TDF_ALLOW_DIALOG_CANCELLATION
            | TDF_POSITION_RELATIVE_TO_WINDOW
            | TDF_SIZE_TO_CONTENT
            | rtl(TDF_RTL_LAYOUT as u32) as i32;
        cfg.pszWindowTitle = ti.as_ptr();
        cfg.Anonymous1.pszMainIcon = TD_WARNING_ICON;
        cfg.pszMainInstruction = h.as_ptr();
        cfg.pszContent = t.as_ptr();
        cfg.Anonymous2.pszFooterIcon = TD_INFORMATION_ICON;
        cfg.pszFooter = f.as_ptr();
        cfg.cButtons = buttons.len() as u32;
        cfg.pButtons = buttons.as_ptr();
        cfg.nDefaultButton = 100 + last as i32;
        if let (Some(label), Some(extra)) = (&label, &extra) {
            cfg.pszExpandedInformation = extra.as_ptr();
            cfg.pszCollapsedControlText = label.as_ptr();
            cfg.pszExpandedControlText = label.as_ptr();
        }
        let mut pressed = 0i32;
        if TaskDialogIndirect(&cfg, &mut pressed, null_mut(), null_mut()) < 0 {
            return last;
        }
        if pressed >= 100 { ((pressed - 100) as usize).min(last) } else { last }
    }
}

fn message(owner: HWND, text: &str, flags: u32) -> i32 {
    // a test has nobody to close a modal box: it is recorded and answered OK (never Yes)
    if cfg!(test) {
        told(text);
        return IDOK;
    }
    let (t, c) = (wide(text), wide("Rookparcel"));
    unsafe { MessageBoxW(owner, t.as_ptr(), c.as_ptr(), flags | rtl(MB_RTLREADING | MB_RIGHT)) }
}

#[cfg(test)]
thread_local! {
    static TOLD: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
fn told(text: &str) {
    TOLD.with(|t| t.borrow_mut().push(text.to_owned()));
}

#[cfg(not(test))]
fn told(_: &str) {}

/// What this test thread's message boxes said since the last call.
#[cfg(test)]
pub fn take_told() -> Vec<String> {
    TOLD.with(|t| t.take())
}

/// The clipboard's text, if any.
pub fn clipboard_text(owner: HWND) -> Option<String> {
    unsafe {
        if OpenClipboard(owner) == 0 {
            return None;
        }
        let h = GetClipboardData(CF_UNICODETEXT as u32);
        let text = if h.is_null() {
            None
        } else {
            let p = GlobalLock(h) as *const u16;
            let s = from_wide_ptr(p);
            GlobalUnlock(h);
            Some(s)
        };
        CloseClipboard();
        text
    }
}

/// Puts `text` on the clipboard; false when the clipboard is busy.
pub fn set_clipboard_text(owner: HWND, text: &str) -> bool {
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::System::DataExchange::{EmptyClipboard, SetClipboardData};
    use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc};
    let w = wide(text);
    unsafe {
        if OpenClipboard(owner) == 0 {
            return false;
        }
        EmptyClipboard();
        let h = GlobalAlloc(GMEM_MOVEABLE, w.len() * 2);
        let mut done = false;
        if !h.is_null() {
            let p = GlobalLock(h) as *mut u16;
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(w.as_ptr(), p, w.len());
                GlobalUnlock(h);
                done = !SetClipboardData(CF_UNICODETEXT as u32, h).is_null();
            }
            if !done {
                GlobalFree(h);
            }
        }
        CloseClipboard();
        done
    }
}

/// The template names its font (`message_font`).
const DS_SETFONT: u32 = 0x40;

/// The system's message font as a template names it: face and point size at 96 DPI (Segoe UI
/// 9 pt since Vista; the dialog manager scales it to the window's DPI). The main window and
/// µTorrent 2.2.1's dialogs use the same, where `MS Shell Dlg` would be Tahoma 8 pt.
fn message_font() -> (String, u16) {
    unsafe {
        let mut ncm: NONCLIENTMETRICSW = zeroed();
        ncm.cbSize = size_of::<NONCLIENTMETRICSW>() as u32;
        let ok = SystemParametersInfoForDpi(
            SPI_GETNONCLIENTMETRICS,
            ncm.cbSize,
            &mut ncm as *mut _ as *mut _,
            0,
            96,
        );
        let lf = &ncm.lfMessageFont;
        if ok == 0 || lf.lfFaceName[0] == 0 || lf.lfHeight >= 0 {
            return ("MS Shell Dlg".to_owned(), 8);
        }
        // a negative height is the character height in pixels at 96 DPI
        ((from_wide(&lf.lfFaceName)), ((-lf.lfHeight * 72 + 48) / 96).max(1) as u16)
    }
}
/// `GetWindowLongPtr` index of the dialog's user data (after the message result and the
/// dialog procedure).
pub const DWLP_USER: i32 = (2 * size_of::<usize>()) as i32;

thread_local! {
    /// The windows whose state [`with_state_at`] is lending out on this thread, each with
    /// whether a nested call was turned away meanwhile.
    static LENT: std::cell::RefCell<Vec<(HWND, bool)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// [`with_state_at`] for a dialog's `DWLP_USER`.
pub unsafe fn with_state<S, R>(dlg: HWND, f: impl FnOnce(&mut S) -> R) -> Option<R> {
    unsafe { with_state_at(dlg, DWLP_USER, f) }
}

/// Runs `f` with the state a window keeps at `index` (a `*mut S`, as `GetWindowLongPtrW` gives
/// it), so that one `&mut S` exists at a time. A message box's loop, `SetWindowPos`, `SetFocus`
/// or a control's notification calls the window's procedure again while `f` runs: that call
/// gets `None` and leaves the state alone (the main window's `with_app` does the same). Work a
/// nested message would have done is done by the outer code itself; a paint or a list's text
/// it turned away is redrawn once `f` returns. `None` also for no state (before
/// `WM_INITDIALOG`, after `WM_NCDESTROY`).
pub unsafe fn with_state_at<S, R>(hwnd: HWND, index: i32, f: impl FnOnce(&mut S) -> R) -> Option<R> {
    struct Lent(HWND);
    impl Drop for Lent {
        fn drop(&mut self) {
            let refused = LENT.with(|l| {
                let mut l = l.borrow_mut();
                let at = l.iter().rposition(|&(h, _)| h == self.0);
                at.is_some_and(|i| l.remove(i).1)
            });
            if refused {
                use windows_sys::Win32::Graphics::Gdi::{RDW_ALLCHILDREN, RDW_INVALIDATE, RedrawWindow};
                unsafe { RedrawWindow(self.0, null(), null_mut(), RDW_INVALIDATE | RDW_ALLCHILDREN) };
            }
        }
    }
    let st = unsafe { GetWindowLongPtrW(hwnd, index) } as *mut S;
    if st.is_null() {
        return None;
    }
    let busy = LENT.with(|l| {
        let mut l = l.borrow_mut();
        match l.iter_mut().find(|(h, _)| *h == hwnd) {
            Some(entry) => {
                entry.1 = true;
                true
            }
            None => {
                l.push((hwnd, false));
                false
            }
        }
    });
    if busy {
        return None;
    }
    let _lent = Lent(hwnd);
    Some(f(unsafe { &mut *st }))
}

/// Whether [`with_state_at`] is lending out `hwnd`'s state further up this thread's stack.
#[allow(dead_code)] // for a procedure that must not free its state while it is lent
pub fn state_lent(hwnd: HWND) -> bool {
    LENT.with(|l| l.borrow().iter().any(|&(h, _)| h == hwnd))
}
/// Where a dialog procedure leaves the result of a message such as `WM_NOTIFY` (it returns
/// `TRUE` to say it did).
pub const DWLP_MSGRESULT: i32 = 0;

const ID_EDIT: u16 = 100;
const ID_PROMPT: u16 = 101;

struct InputState {
    title: String,
    prompt: String,
    initial: String,
    result: Option<String>,
}

/// A modal dialog with a prompt, one text field, OK and Cancel. Returns the trimmed text, or
/// `None` on Cancel.
pub fn input(owner: HWND, title: &str, prompt: &str, initial: &str) -> Option<String> {
    let mut state =
        InputState { title: title.into(), prompt: prompt.into(), initial: initial.into(), result: None };
    let template = input_template();
    unsafe {
        DialogBoxIndirectParamW(
            GetModuleHandleW(null()),
            template.as_ptr() as *const DLGTEMPLATE,
            owner,
            Some(input_proc),
            &mut state as *mut InputState as LPARAM,
        );
    }
    state.result.map(|s| s.trim().to_owned())
}

unsafe extern "system" fn input_proc(dlg: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> isize {
    unsafe {
        if let Some(r) = crate::theme::dialog_message(dlg, msg, wp, lp) {
            return r;
        }
        match msg {
            WM_INITDIALOG => {
                SetWindowLongPtrW(dlg, DWLP_USER, lp);
                let st = &*(lp as *const InputState);
                let (t, p, i) = (wide(&st.title), wide(&st.prompt), wide(&st.initial));
                SetWindowTextW(dlg, t.as_ptr());
                SetWindowTextW(GetDlgItem(dlg, ID_PROMPT as i32), p.as_ptr());
                let edit = GetDlgItem(dlg, ID_EDIT as i32);
                SetWindowTextW(edit, i.as_ptr());
                SendMessageW(edit, EM_SETSEL, 0, -1);
                crate::fit::fit_texts(dlg, |_| Some(0));
                // a prompt longer than the dialog is wide (Add Torrent from URL in German)
                // takes a second line, and the dialog grows by it
                use windows_sys::Win32::Foundation::RECT;
                use windows_sys::Win32::UI::WindowsAndMessaging::{
                    GetWindowRect, MapDialogRect, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SetWindowPos,
                };
                let mut line = RECT { left: 0, top: 0, right: 0, bottom: 9 };
                MapDialogRect(dlg, &mut line);
                let grown = crate::fit::fit_note_height(dlg, ID_PROMPT, line.bottom, |_| Some(0));
                if grown > 0 {
                    let mut r: RECT = zeroed();
                    GetWindowRect(dlg, &mut r);
                    let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
                    SetWindowPos(dlg, null_mut(), 0, 0, r.right - r.left, r.bottom - r.top + grown, flags);
                }
                1
            }
            WM_COMMAND => {
                let id = loword(wp) as i32;
                if id == IDOK || id == IDCANCEL {
                    let st = GetWindowLongPtrW(dlg, DWLP_USER) as *mut InputState;
                    if id == IDOK && !st.is_null() {
                        (*st).result = Some(window_text(GetDlgItem(dlg, ID_EDIT as i32)));
                    }
                    EndDialog(dlg, id as isize);
                    return 1;
                }
                0
            }
            _ => 0,
        }
    }
}

fn input_template() -> Vec<u16> {
    let mut t = Template::new(280, 62);
    t.item(STATIC, ID_PROMPT, WS_CHILD | WS_VISIBLE, [7, 7, 266, 9], "");
    t.item(
        EDIT,
        ID_EDIT,
        WS_CHILD | WS_VISIBLE | WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32,
        [7, 19, 266, 13],
        "",
    );
    t.item(
        BUTTON,
        IDOK as u16,
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
        [169, 40, 50, 14],
        tr!(BtnOk),
    );
    t.item(
        BUTTON,
        IDCANCEL as u16,
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON as u32,
        [223, 40, 50, 14],
        tr!(BtnCancel),
    );
    t.finish()
}

// ---- The windows' lock (D69): one dialog for the unlock prompt and Set / Change / Remove PIN

const ID_PIN_CURRENT: u16 = 110;
const ID_PIN_NEW: u16 = 111;
const ID_PIN_REPEAT: u16 = 112;
/// The line under the boxes that says what was wrong ("Wrong PIN.", the wait).
const ID_PIN_MESSAGE: u16 = 113;
/// The boxes' labels, by box index.
const ID_PIN_LABEL: u16 = 120;

/// What the PIN dialog's OK does with what was typed in the current, new and repeated PIN's
/// boxes (empty for a box the form lacks): `None` when there is nothing to act on any more (the
/// program is exiting; the dialog closes as Cancel), else `ui_lock::submit`'s answer, whose
/// `Err` the dialog shows under its boxes, staying open.
pub type PinSubmit<'a> = &'a mut dyn FnMut(&str, &str, &str) -> Option<Result<(), String>>;

struct PinState<'a> {
    form: Form,
    submit: PinSubmit<'a>,
    done: bool,
    /// The application icon for the caption and the taskbar button of the unlock prompt,
    /// which has no owner (destroyed once the dialog has closed).
    icons: [HICON; 2],
}

thread_local! {
    /// The unlock prompt while it is open.
    static PROMPT: std::cell::Cell<HWND> = const { std::cell::Cell::new(null_mut()) };
}

/// The unlock prompt ([`Form::Unlock`]) while it is open, else null.
pub fn pin_prompt() -> HWND {
    PROMPT.with(|p| p.get())
}

/// Closes the open unlock prompt as Cancel (Exit chosen meanwhile, or the PIN reset).
pub fn close_pin_prompt() {
    let dlg = pin_prompt();
    if !dlg.is_null() {
        unsafe { EndDialog(dlg, IDCANCEL as isize) };
        // ended: a request from now on is a new one
        PROMPT.with(|p| p.set(null_mut()));
    }
}

/// The PIN dialog for `form` (`ui_lock::Form`: the boxes it asks), modal on `owner`; the unlock
/// prompt has none, so that it never enables a window a hidden dialog disabled, and comes to
/// the front. True when OK's `submit` succeeded.
pub fn pin(owner: HWND, form: Form, submit: PinSubmit<'_>) -> bool {
    let mut state = PinState { form, submit, done: false, icons: [null_mut(); 2] };
    let template = pin_template(form);
    unsafe {
        DialogBoxIndirectParamW(
            GetModuleHandleW(null()),
            template.as_ptr() as *const DLGTEMPLATE,
            owner,
            Some(pin_proc),
            &mut state as *mut PinState<'_> as LPARAM,
        );
        if form == Form::Unlock {
            PROMPT.with(|p| p.set(null_mut()));
        }
        for icon in state.icons.into_iter().filter(|i| !i.is_null()) {
            DestroyIcon(icon);
        }
    }
    state.done
}

/// The ids of `form`'s boxes, top down.
fn pin_boxes(form: Form) -> Vec<u16> {
    let mut boxes = Vec::new();
    if form.asks_current() {
        boxes.push(ID_PIN_CURRENT);
    }
    if form.asks_new() {
        boxes.extend([ID_PIN_NEW, ID_PIN_REPEAT]);
    }
    boxes
}

fn pin_label(form: Form, id: u16) -> &'static str {
    match id {
        ID_PIN_CURRENT => form.current_label(),
        ID_PIN_NEW => tr!(PinNew),
        _ => tr!(PinRepeat),
    }
}

/// The PIN dialog's width in dialog units: the unlock prompt's label on one line in English, the
/// boxes and OK / Cancel without a blank half beside them.
const PIN_W: i16 = 170;

/// A label above each box (a line of its own, so a long translation wraps and the dialog
/// grows), the message line (one line; it and the dialog grow when a message needs more,
/// [`fit_pin_message`]), OK and Cancel.
fn pin_template(form: Form) -> Vec<u16> {
    const W: i16 = PIN_W;
    let boxes = pin_boxes(form);
    let height = 7 + 28 * boxes.len() as i16 + 12 + 14 + 7;
    let mut t = Template::new(W, height);
    let mut y = 7;
    for (i, &id) in boxes.iter().enumerate() {
        t.item(
            STATIC,
            ID_PIN_LABEL + i as u16,
            WS_CHILD | WS_VISIBLE | SS_NOPREFIX,
            [7, y, W - 14, 9],
            pin_label(form, id),
        );
        let style = WS_CHILD
            | WS_VISIBLE
            | WS_BORDER
            | WS_TABSTOP
            | ES_AUTOHSCROLL as u32
            | ES_PASSWORD as u32
            | ES_NUMBER as u32;
        t.item(EDIT, id, style, [7, y + 11, 70, 13], "");
        y += 28;
    }
    t.item(STATIC, ID_PIN_MESSAGE, WS_CHILD | WS_VISIBLE | SS_NOPREFIX, [7, y, W - 14, 9], "");
    y += 12;
    t.item(
        BUTTON,
        IDOK as u16,
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
        [W - 111, y, 50, 14],
        tr!(BtnOk),
    );
    t.item(
        BUTTON,
        IDCANCEL as u16,
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON as u32,
        [W - 57, y, 50, 14],
        tr!(BtnCancel),
    );
    t.finish()
}

/// `SS_NOPREFIX`: an `&` in a translation shows as itself.
const SS_NOPREFIX: u32 = 0x80;

unsafe extern "system" fn pin_proc(dlg: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> isize {
    unsafe {
        if let Some(r) = crate::theme::dialog_message(dlg, msg, wp, lp) {
            return r;
        }
        match msg {
            WM_INITDIALOG => {
                SetWindowLongPtrW(dlg, DWLP_USER, lp);
                let st = &mut *(lp as *mut PinState<'_>);
                let title = wide(st.form.title());
                SetWindowTextW(dlg, title.as_ptr());
                let boxes = pin_boxes(st.form);
                for &id in &boxes {
                    SendMessageW(
                        GetDlgItem(dlg, id as i32),
                        EM_LIMITTEXT,
                        rookparcel_frontend::ui_lock::MAX_DIGITS,
                        0,
                    );
                }
                crate::fit::fit_texts(dlg, |_| Some(0));
                // a label longer than the dialog is wide takes more lines, and the dialog grows
                let line = pin_line(dlg);
                let mut grown = 0;
                for i in 0..boxes.len() {
                    grown += crate::fit::fit_note_height(dlg, ID_PIN_LABEL + i as u16, line, |_| Some(0));
                }
                grow_pin_dialog(dlg, grown);
                if st.form == Form::Unlock {
                    PROMPT.with(|p| p.set(dlg));
                    let dpi = windows_sys::Win32::UI::HiDpi::GetDpiForWindow(dlg);
                    st.icons = [
                        crate::icons::app_icon(crate::util::scale(32, dpi) as usize),
                        crate::icons::app_icon(crate::util::scale(16, dpi) as usize),
                    ];
                    SendMessageW(dlg, WM_SETICON, ICON_BIG as usize, st.icons[0] as LPARAM);
                    SendMessageW(dlg, WM_SETICON, ICON_SMALL as usize, st.icons[1] as LPARAM);
                    // started from a second start or the tray: in front of the window it came from
                    SetForegroundWindow(dlg);
                }
                1
            }
            WM_COMMAND => {
                let id = loword(wp) as i32;
                if id == IDCANCEL {
                    EndDialog(dlg, IDCANCEL as isize);
                    return 1;
                }
                if id != IDOK {
                    return 0;
                }
                let st = GetWindowLongPtrW(dlg, DWLP_USER) as *mut PinState<'_>;
                if st.is_null() {
                    return 0;
                }
                let text = |id: u16| {
                    let h = GetDlgItem(dlg, id as i32);
                    if h.is_null() { String::new() } else { window_text(h) }
                };
                let (current, new, repeat) = (text(ID_PIN_CURRENT), text(ID_PIN_NEW), text(ID_PIN_REPEAT));
                match ((*st).submit)(&current, &new, &repeat) {
                    None => {
                        EndDialog(dlg, IDCANCEL as isize);
                    }
                    Some(Ok(())) => {
                        (*st).done = true;
                        EndDialog(dlg, IDOK as isize);
                    }
                    Some(Err(message)) => {
                        let m = wide(&message);
                        SetWindowTextW(GetDlgItem(dlg, ID_PIN_MESSAGE as i32), m.as_ptr());
                        fit_pin_message(dlg);
                        // the boxes the message is about are emptied, the first takes the keys
                        let new_pin = message == tr!(PinBadLength) || message == tr!(PinMismatch);
                        let again: &[u16] =
                            if new_pin { &[ID_PIN_NEW, ID_PIN_REPEAT] } else { &[ID_PIN_CURRENT] };
                        for &b in again {
                            SetWindowTextW(GetDlgItem(dlg, b as i32), [0u16].as_ptr());
                        }
                        let first = GetDlgItem(dlg, again[0] as i32);
                        if !first.is_null() {
                            SendMessageW(dlg, WM_NEXTDLGCTL, first as WPARAM, 1);
                        }
                    }
                }
                1
            }
            _ => 0,
        }
    }
}

/// One line of the PIN dialog's text, in pixels.
unsafe fn pin_line(dlg: HWND) -> i32 {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::MapDialogRect;
    let mut line = RECT { left: 0, top: 0, right: 0, bottom: 9 };
    unsafe { MapDialogRect(dlg, &mut line) };
    line.bottom
}

/// The PIN dialog grows (or shrinks) by `delta` pixels, its top left where it is.
unsafe fn grow_pin_dialog(dlg: HWND, delta: i32) {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowRect, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SetWindowPos,
    };
    if delta == 0 {
        return;
    }
    unsafe {
        let mut r: RECT = zeroed();
        GetWindowRect(dlg, &mut r);
        let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
        SetWindowPos(dlg, null_mut(), 0, 0, r.right - r.left, r.bottom - r.top + delta, flags);
    }
}

/// The message line takes the lines its text needs (one at least), and OK / Cancel and the
/// dialog's bottom edge move with it.
unsafe fn fit_pin_message(dlg: HWND) {
    unsafe {
        let delta = crate::fit::fit_note_height(dlg, ID_PIN_MESSAGE, pin_line(dlg), |_| Some(0));
        grow_pin_dialog(dlg, delta);
    }
}

/// A Yes / No question without an owner, in front (asked before the main window exists, or for
/// a forwarded reset while every window is hidden).
pub fn ask_front(text: &str) -> bool {
    message(null_mut(), text, MB_YESNO | MB_ICONQUESTION | MB_SETFOREGROUND) == IDYES
}

/// An information box without an owner, in front.
pub fn info_front(text: &str) {
    message(null_mut(), text, MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND);
}

/// Predefined dialog control classes (atoms) and common-control classes by name.
pub enum Class {
    Atom(u16),
    Name(&'static str),
}
pub const BUTTON: Class = Class::Atom(0x0080);
pub const EDIT: Class = Class::Atom(0x0081);
pub const STATIC: Class = Class::Atom(0x0082);
pub const COMBOBOX: Class = Class::Atom(0x0085);

/// `DLGTEMPLATE` + items, as the dialog manager reads them (UTF-16 words, items DWORD-aligned).
/// Positions are dialog units; the dialog uses the system's message font and is centred on its
/// owner.
pub struct Template {
    t: Vec<u16>,
    count_at: usize,
}

/// A fixed dialog's frame styles (`Template::new`), for [`dialog_size`].
const FRAME: u32 = WS_POPUP | WS_CAPTION | WS_SYSMENU | DS_MODALFRAME as u32;

/// The smallest point size [`fit_points`] shrinks a dialog to. A check box's row is 10 dialog
/// units; at 7 pt Segoe UI that row is still taller than the box (13 px at 100 %) at every
/// scale, at 6 pt it is not at 150 % (18 px for a 20 px box).
const MIN_POINTS: u16 = 7;

/// The window size (pixels) a dialog of `cx` × `cy` dialog units gets with the message font at
/// `points` and `dpi`: the dialog manager's base units are the font's cell height and its
/// average letter width. (Add Torrent's sizing border, added once open, keeps the window's size.)
pub fn dialog_size(cx: i16, cy: i16, points: u16, dpi: u32) -> (i32, i32) {
    use windows_sys::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateFontIndirectW, DeleteDC, DeleteObject, GetTextExtentPoint32W,
        GetTextMetricsW, LOGFONTW, SelectObject, TEXTMETRICW,
    };
    use windows_sys::Win32::UI::HiDpi::AdjustWindowRectExForDpi;
    use windows_sys::Win32::UI::WindowsAndMessaging::WS_EX_DLGMODALFRAME;
    let (face, _) = message_font();
    unsafe {
        let mut lf: LOGFONTW = zeroed();
        lf.lfHeight = -((points as i32 * dpi as i32 + 36) / 72);
        lf.lfWeight = 400;
        lf.lfCharSet = 1; // DEFAULT_CHARSET
        for (d, s) in lf.lfFaceName.iter_mut().zip(face.encode_utf16().take(31)) {
            *d = s;
        }
        let dc = CreateCompatibleDC(null_mut());
        let font = CreateFontIndirectW(&lf);
        let old = SelectObject(dc, font);
        let mut tm: TEXTMETRICW = zeroed();
        GetTextMetricsW(dc, &mut tm);
        let letters: Vec<u16> = ('A'..='Z').chain('a'..='z').map(|c| c as u16).collect();
        let mut size = zeroed();
        GetTextExtentPoint32W(dc, letters.as_ptr(), letters.len() as i32, &mut size);
        SelectObject(dc, old);
        DeleteObject(font);
        DeleteDC(dc);
        let (bx, by) = ((size.cx / 26 + 1) / 2, tm.tmHeight);
        let mut rc = windows_sys::Win32::Foundation::RECT {
            left: 0,
            top: 0,
            right: (cx as i32 * bx + 2) / 4,
            bottom: (cy as i32 * by + 4) / 8,
        };
        AdjustWindowRectExForDpi(&mut rc, FRAME, 0, WS_EX_DLGMODALFRAME, dpi);
        (rc.right - rc.left, rc.bottom - rc.top)
    }
}

/// The work area of the monitor `owner` is on (the primary one without an owner) and its DPI.
pub fn work_area(owner: HWND) -> (windows_sys::Win32::Foundation::RECT, u32) {
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow,
    };
    use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
    unsafe {
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(MonitorFromWindow(owner, MONITOR_DEFAULTTOPRIMARY), &mut mi);
        let dpi = if owner.is_null() { 0 } else { GetDpiForWindow(owner) };
        (mi.rcWork, if dpi == 0 { GetDpiForSystem() } else { dpi })
    }
}

/// The system's message font size (points), as [`Template::new`] names it.
#[cfg(test)]
pub fn message_font_points() -> u16 {
    message_font().1
}

/// Whether a `size` window fits inside `work`.
fn fits((w, h): (i32, i32), work: &windows_sys::Win32::Foundation::RECT) -> bool {
    w <= work.right - work.left && h <= work.bottom - work.top
}

/// The point size a dialog of `cx` × `cy` dialog units opened by `owner` takes so that it fits
/// the screen: `None` (the system's size) where that fits, else the largest smaller size that
/// does, down to [`MIN_POINTS`] (a tall dialog at 150 % on a 1080-line screen).
pub fn fit_points(owner: HWND, cx: i16, cy: i16) -> Option<u16> {
    let (work, dpi) = work_area(owner);
    let (_, system) = message_font();
    if fits(dialog_size(cx, cy, system, dpi), &work) {
        return None;
    }
    Some(
        (MIN_POINTS..system)
            .rev()
            .find(|&p| fits(dialog_size(cx, cy, p, dpi), &work))
            .unwrap_or(MIN_POINTS.min(system)),
    )
}

/// Moves `window` back inside its monitor's work area where it runs past an edge. A window
/// taller than the area keeps its bottom on it, where a dialog's buttons are (the title bar
/// goes above the screen; Alt+Space still moves it).
pub fn keep_in_work_area(window: HWND) {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowRect, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos,
    };
    unsafe {
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        let mut r: RECT = zeroed();
        if GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut mi) == 0
            || GetWindowRect(window, &mut r) == 0
        {
            return;
        }
        let w = mi.rcWork;
        let x = r.left.min(w.right - (r.right - r.left)).max(w.left);
        let height = r.bottom - r.top;
        let y =
            if height > w.bottom - w.top { w.bottom - height } else { r.top.clamp(w.top, w.bottom - height) };
        if (x, y) != (r.left, r.top) {
            SetWindowPos(window, null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }
}

/// A resizable `window` (Add Torrent) larger than its monitor's work area takes the area's size
/// at most; a fixed one is left as it is.
fn shrink_to_work_area(window: HWND) {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_STYLE, GetWindowLongW, GetWindowRect, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SetWindowPos,
        WS_THICKFRAME,
    };
    unsafe {
        if GetWindowLongW(window, GWL_STYLE) as u32 & WS_THICKFRAME == 0 {
            return;
        }
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        let mut r: RECT = zeroed();
        if GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut mi) == 0
            || GetWindowRect(window, &mut r) == 0
        {
            return;
        }
        let w = mi.rcWork;
        let (width, height) = (r.right - r.left, r.bottom - r.top);
        let fitted = (width.min(w.right - w.left), height.min(w.bottom - w.top));
        if fitted != (width, height) {
            SetWindowPos(
                window,
                null_mut(),
                0,
                0,
                fitted.0,
                fitted.1,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
}

/// A rescaled dialog on its screen: a resizable one no larger than the work area, its buttons on
/// it ([`rescale_message`]'s end, for a dialog that handles [`WM_APP_RESCALED`] itself).
pub fn keep_rescaled_on_screen(dlg: HWND) {
    shrink_to_work_area(dlg);
    keep_in_work_area(dlg);
}

/// Posted to a dialog after Windows rescaled it ([`rescale_message`]).
pub const WM_APP_RESCALED: u32 = windows_sys::Win32::UI::WindowsAndMessaging::WM_APP + 30;

/// The result of a modal dialog that closed to open again at another font size.
pub const REOPEN: isize = 0x5245;

/// On [`WM_APP_RESCALED`]: the font size a `cx` × `cy` dialog that opened at `opened` should
/// open again at on the screen it is on now (`fit_points`), where that is another size; `None`
/// keeps it (the same size, or another window of its is in front: a message box).
pub unsafe fn reopen_points(dlg: HWND, cx: i16, cy: i16, opened: Option<u16>) -> Option<Option<u16>> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
    if unsafe { IsWindowEnabled(dlg) } == 0 {
        return None;
    }
    let points = fit_points(dlg, cx, cy);
    (points != opened).then_some(points)
}

/// Where `dlg`'s centre is (screen pixels), for [`centre_at`].
pub fn centre_of(dlg: HWND) -> (i32, i32) {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect;
    unsafe {
        let mut r: windows_sys::Win32::Foundation::RECT = zeroed();
        GetWindowRect(dlg, &mut r);
        ((r.left + r.right) / 2, (r.top + r.bottom) / 2)
    }
}

/// Moves the dialog so its centre is at `centre` (screen pixels).
pub fn centre_at(dlg: HWND, (x, y): (i32, i32)) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowRect, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos,
    };
    unsafe {
        let mut r: windows_sys::Win32::Foundation::RECT = zeroed();
        GetWindowRect(dlg, &mut r);
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        SetWindowPos(dlg, null_mut(), x - w / 2, y - h / 2, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

/// The width of 1000 horizontal dialog units, in pixels, the dialog's list columns are sized for.
const PROP_COLUMNS_UNITS: &str = "RookparcelColumnsUnits";

/// The width of 1000 horizontal dialog units of `dlg`, in pixels (its font's, at its scale).
pub fn dialog_units(dlg: HWND) -> u32 {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::MapDialogRect;
    let mut r = RECT { left: 0, top: 0, right: 1000, bottom: 0 };
    unsafe { MapDialogRect(dlg, &mut r) };
    r.right.max(0) as u32
}

/// Keeps the columns of a dialog's lists at its scale: Windows rescales a per-monitor dialog's
/// controls and fonts when it moves onto a monitor of another scale, but not a list's column
/// widths, so every column was cut off at 150 % (Search Results, seen on the owner's PC). The
/// columns scale as the dialog's units do, which is how Windows scales the controls (by the
/// font, a little less than the DPI: scaled by the DPI, RSS's History columns ran past their
/// list). Takes the units at `WM_INITDIALOG`; at `WM_DPICHANGED` scales every list's columns
/// from them. Every dialog gets it through `theme::dialog_message`.
pub unsafe fn rescale_columns(dlg: HWND, msg: u32) {
    use windows_sys::Win32::UI::Controls::{
        HDM_GETITEMCOUNT, LVM_GETCOLUMNWIDTH, LVM_GETHEADER, LVM_SETCOLUMNWIDTH,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumChildWindows, GetClassNameW, GetPropW, RemovePropW, SendMessageW, SetPropW, WM_DPICHANGED,
        WM_INITDIALOG, WM_NCDESTROY,
    };
    unsafe extern "system" fn scale_list(h: HWND, lp: LPARAM) -> i32 {
        unsafe {
            let mut class = [0u16; 32];
            let n = GetClassNameW(h, class.as_mut_ptr(), class.len() as i32);
            if from_wide(&class[..n.max(0) as usize]) != "SysListView32" {
                return 1;
            }
            let (from, to) = ((lp as u32 >> 16) as i32, (lp as u32 & 0xFFFF) as i32);
            let header = SendMessageW(h, LVM_GETHEADER, 0, 0) as HWND;
            let count = if header.is_null() { 0 } else { SendMessageW(header, HDM_GETITEMCOUNT, 0, 0) };
            for i in 0..count.max(0) as usize {
                let w = SendMessageW(h, LVM_GETCOLUMNWIDTH, i, 0) as i32;
                if w > 0 {
                    SendMessageW(h, LVM_SETCOLUMNWIDTH, i, ((w * to + from / 2) / from) as isize);
                }
            }
            1
        }
    }
    let prop = wide(PROP_COLUMNS_UNITS);
    unsafe {
        match msg {
            WM_INITDIALOG => {
                SetPropW(dlg, prop.as_ptr(), dialog_units(dlg) as usize as _);
            }
            WM_DPICHANGED => {
                let (from, to) = (GetPropW(dlg, prop.as_ptr()) as usize as u32, dialog_units(dlg));
                if (1..=0xFFFF).contains(&from) && (1..=0xFFFF).contains(&to) && from != to {
                    EnumChildWindows(dlg, Some(scale_list), ((from << 16) | to) as LPARAM);
                }
                if to > 0 {
                    SetPropW(dlg, prop.as_ptr(), to as usize as _);
                }
            }
            WM_NCDESTROY => {
                RemovePropW(dlg, prop.as_ptr());
            }
            _ => {}
        }
    }
}

/// The dialog's window properties while the user drags it, and once its scale changed on the way.
const PROP_MOVING: &str = "RookparcelMoving";
const PROP_RESCALED: &str = "RookparcelRescaled";

/// A DPI change of a dialog that opens at a size fitted to its screen (Properties, Add Torrent,
/// Create Torrent; `fit_points`): Windows rescales its controls and fonts, which may run it past
/// a smaller screen of a larger scale (a 1080-line one at 150 %). Its texts are fitted again and
/// its buttons kept on the screen ([`keep_in_work_area`]); while the user drags it, once it is
/// dropped (it is theirs to place until then). Observes `WM_DPICHANGED` and the drag's
/// messages (`None`: the default handling stays); `Some` for its own posted message. Call it
/// from the dialog procedure before anything else that handles these messages.
pub unsafe fn rescale_message(dlg: HWND, msg: u32) -> Option<isize> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetPropW, PostMessageW, RemovePropW, SetPropW, WM_DPICHANGED, WM_ENTERSIZEMOVE, WM_EXITSIZEMOVE,
        WM_NCDESTROY,
    };
    let (moving, rescaled) = (wide(PROP_MOVING), wide(PROP_RESCALED));
    unsafe {
        match msg {
            WM_DPICHANGED if !GetPropW(dlg, moving.as_ptr()).is_null() => {
                SetPropW(dlg, rescaled.as_ptr(), 1 as _);
            }
            WM_DPICHANGED => {
                PostMessageW(dlg, WM_APP_RESCALED, 0, 0);
            }
            WM_ENTERSIZEMOVE => {
                SetPropW(dlg, moving.as_ptr(), 1 as _);
            }
            WM_EXITSIZEMOVE => {
                RemovePropW(dlg, moving.as_ptr());
                if !RemovePropW(dlg, rescaled.as_ptr()).is_null() {
                    PostMessageW(dlg, WM_APP_RESCALED, 0, 0);
                }
            }
            WM_APP_RESCALED => {
                crate::fit::fit_texts(dlg, |_| Some(0));
                keep_rescaled_on_screen(dlg);
                return Some(1);
            }
            WM_NCDESTROY => {
                RemovePropW(dlg, moving.as_ptr());
                RemovePropW(dlg, rescaled.as_ptr());
            }
            _ => {}
        }
    }
    None
}

impl Template {
    pub fn new(cx: i16, cy: i16) -> Template {
        Template::with_points(cx, cy, None)
    }

    /// With the message font at `points` instead of its system size ([`fit_points`]).
    pub fn with_points(cx: i16, cy: i16, points: Option<u16>) -> Template {
        let mut t = Template { t: Vec::new(), count_at: 0 };
        let style = FRAME | DS_CENTER as u32 | DS_SETFONT;
        t.dword(style);
        // a dialog has an owner, so the process's right-to-left default does not reach it
        t.dword(rtl(WS_EX_LAYOUTRTL));
        t.count_at = t.t.len();
        t.t.push(0); // items, set by `item`
        t.t.extend([0, 0, cx, cy].map(|v: i16| v as u16));
        t.t.push(0); // no menu
        t.t.push(0); // default class
        t.text("");
        let (face, system) = message_font();
        t.t.push(points.unwrap_or(system));
        t.text(&face);
        t
    }

    /// One control: class, id, style, [x, y, cx, cy] and its text.
    pub fn item(&mut self, class: Class, id: u16, style: u32, rect: [i16; 4], label: &str) {
        self.t[self.count_at] += 1;
        if self.t.len() % 2 == 1 {
            self.t.push(0);
        }
        self.dword(style);
        self.dword(0);
        self.t.extend(rect.map(|v| v as u16));
        self.t.push(id);
        match class {
            Class::Atom(a) => self.t.extend([0xffff, a]),
            Class::Name(n) => self.text(n),
        }
        self.text(label);
        self.t.push(0); // no creation data
    }

    /// A window the user can resize and maximize (the Search Results window) instead of a
    /// fixed dialog frame; its procedure lays the controls out on `WM_SIZE`.
    pub fn resizable(&mut self) {
        let style = (self.t[0] as u32 | (self.t[1] as u32) << 16) & !(DS_MODALFRAME as u32)
            | WS_THICKFRAME
            | WS_MAXIMIZEBOX
            | WS_MINIMIZEBOX;
        self.t[0] = style as u16;
        self.t[1] = (style >> 16) as u16;
    }

    /// A dialog with a sizing border and a maximize box (Add Torrent, the notices), made so from
    /// the start: its system menu is built from the styles at creation, and Windows starts no
    /// sizing from the border while that menu has no Size item (the resize cursor showed, the
    /// drag did nothing; issue #23). Styles set later do not rebuild the menu.
    /// (Without `DS_MODALFRAME` the caption shows an icon: the dialog's `WM_INITDIALOG` gives
    /// it the program's, [`app_icons`].)
    pub fn sizable(&mut self) {
        let style = (self.t[0] as u32 | (self.t[1] as u32) << 16) & !(DS_MODALFRAME as u32)
            | WS_THICKFRAME
            | WS_MAXIMIZEBOX;
        self.t[0] = style as u16;
        self.t[1] = (style >> 16) as u16;
    }

    pub fn finish(self) -> Vec<u16> {
        self.t
    }

    fn dword(&mut self, v: u32) {
        self.t.push(v as u16);
        self.t.push((v >> 16) as u16);
    }

    fn text(&mut self, s: &str) {
        self.t.extend(s.encode_utf16());
        self.t.push(0);
    }
}

/// Reads a NUL-separated list (WM_COPYDATA payloads) into strings.
pub fn split_nul(buf: &[u16]) -> Vec<String> {
    buf.split(|&c| c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
}

/// The program's icons on a dialog: a sizable one ([`Template::sizable`]) shows its caption icon,
/// which is otherwise Windows' generic one.
pub unsafe fn app_icons(dlg: HWND) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{ICON_BIG, ICON_SMALL};
    unsafe {
        SendMessageW(dlg, WM_SETICON, ICON_BIG as usize, crate::icons::app_icon(32) as LPARAM);
        SendMessageW(dlg, WM_SETICON, ICON_SMALL as usize, crate::icons::app_icon(16) as LPARAM);
    }
}

#[cfg(test)]
mod tests {
    use std::ptr::null_mut;

    use windows_sys::Win32::Graphics::Gdi::{GetObjectW, HFONT, LOGFONTW};
    use windows_sys::Win32::UI::Controls::EM_GETLIMITTEXT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{CreateDialogIndirectParamW, WM_GETFONT};

    use super::*;
    use crate::util::TestWindow;

    unsafe extern "system" fn nop(_: HWND, _: u32, _: WPARAM, _: LPARAM) -> isize {
        0
    }

    /// One `&mut` at a time: a nested call for the same window is turned away, another window's
    /// state is lent out, and the window's state can be borrowed again afterwards.
    #[test]
    fn the_state_is_lent_once_at_a_time() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, GWLP_USERDATA};
        unsafe {
            let class = wide("STATIC");
            let make = || {
                TestWindow(CreateWindowExW(
                    0,
                    class.as_ptr(),
                    null(),
                    0,
                    0,
                    0,
                    10,
                    10,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null(),
                ))
            };
            let (a, b) = (make(), make());
            let (mut x, mut y) = (1u32, 10u32);
            assert!(with_state_at(a.0, GWLP_USERDATA, |_: &mut u32| ()).is_none(), "no state yet");
            SetWindowLongPtrW(a.0, GWLP_USERDATA, &mut x as *mut u32 as isize);
            SetWindowLongPtrW(b.0, GWLP_USERDATA, &mut y as *mut u32 as isize);
            let r = with_state_at(a.0, GWLP_USERDATA, |s: &mut u32| {
                *s += 1;
                assert!(state_lent(a.0) && !state_lent(b.0));
                let nested = with_state_at(a.0, GWLP_USERDATA, |s: &mut u32| *s += 100);
                let other = with_state_at(b.0, GWLP_USERDATA, |s: &mut u32| {
                    *s += 1;
                    *s
                });
                (nested, other, *s)
            });
            assert_eq!(r, Some((None, Some(11), 2)));
            assert!(!state_lent(a.0));
            assert_eq!(with_state_at(a.0, GWLP_USERDATA, |s: &mut u32| *s), Some(2));
            SetWindowLongPtrW(a.0, GWLP_USERDATA, 0);
            SetWindowLongPtrW(b.0, GWLP_USERDATA, 0);
        }
    }

    #[test]
    fn templates_use_the_system_message_font() {
        let (face, points) = message_font();
        assert!(!face.is_empty() && face != "MS Shell Dlg", "{face}");
        assert!((8..=12).contains(&points), "{points} pt");
        let mut t = Template::new(200, 100);
        t.item(BUTTON, IDOK as u16, WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, [7, 7, 50, 14], "OK");
        let template = t.finish();
        unsafe {
            let dlg = CreateDialogIndirectParamW(
                GetModuleHandleW(null()),
                template.as_ptr() as *const DLGTEMPLATE,
                null_mut(),
                Some(nop),
                0,
            );
            assert!(!dlg.is_null());
            let window = TestWindow(dlg);
            let font = SendMessageW(dlg, WM_GETFONT, 0, 0) as HFONT;
            let mut lf: LOGFONTW = zeroed();
            GetObjectW(font, size_of::<LOGFONTW>() as i32, &mut lf as *mut _ as *mut _);
            assert_eq!(from_wide(&lf.lfFaceName), face);
            // the button's font too
            let bf = SendMessageW(GetDlgItem(dlg, IDOK), WM_GETFONT, 0, 0) as HFONT;
            assert_eq!(bf, font);
            drop(window);
        }
    }

    /// [`dialog_size`] predicts the window the dialog manager makes, at the system's point size
    /// and below it ([`fit_points`] picks a size by it before the dialog exists).
    #[test]
    fn a_dialog_s_size_is_known_before_it_opens() {
        let (_, system) = message_font();
        for points in [system, system - 1, MIN_POINTS] {
            let mut t = Template::with_points(431, 351, Some(points));
            t.item(BUTTON, IDOK as u16, WS_CHILD | BS_PUSHBUTTON as u32, [7, 330, 50, 14], "OK");
            let template = t.finish();
            unsafe {
                let dlg = CreateDialogIndirectParamW(
                    GetModuleHandleW(null()),
                    template.as_ptr() as *const DLGTEMPLATE,
                    null_mut(),
                    Some(nop),
                    0,
                );
                assert!(!dlg.is_null());
                let window = TestWindow(dlg);
                let size = || {
                    let mut r: windows_sys::Win32::Foundation::RECT = zeroed();
                    windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(dlg, &mut r);
                    (r.right - r.left, r.bottom - r.top)
                };
                let dpi = windows_sys::Win32::UI::HiDpi::GetDpiForWindow(dlg);
                assert_eq!(dialog_size(431, 351, points, dpi), size(), "{points} pt");
                drop(window);
            }
        }
        // a smaller font gives a smaller dialog; the smallest still has check-box-high rows
        for dpi in [96, 120, 144, 168, 192] {
            let size = |cy, points| dialog_size(431, cy, points, dpi).1;
            assert!(size(351, system - 1) < size(351, system));
            let row = (size(80, MIN_POINTS) - size(0, MIN_POINTS)) / 8;
            assert!(row >= (13 * dpi as i32 + 95) / 96, "{row} px at {dpi}");
        }
    }

    unsafe extern "system" fn rescaling(dlg: HWND, msg: u32, _: WPARAM, _: LPARAM) -> isize {
        unsafe { rescale_message(dlg, msg).unwrap_or(0) }
    }

    /// A dialog Windows rescaled (moved onto a monitor of another scale) and left running past
    /// its screen's bottom is moved back so its buttons show, at once or, while dragged, when it
    /// is dropped (Properties, Add Torrent and Create Torrent: seen on a 1080-line monitor at
    /// 150 %, where Properties' OK went below the screen).
    #[test]
    fn a_rescaled_dialog_is_kept_on_its_screen() {
        use windows_sys::Win32::Foundation::RECT;
        use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            DispatchMessageW, GetWindowRect, MSG, PM_REMOVE, PeekMessageW, SWP_NOSIZE, SWP_NOZORDER,
            SetWindowPos, WM_DPICHANGED, WM_ENTERSIZEMOVE, WM_EXITSIZEMOVE,
        };
        let mut t = Template::new(200, 100);
        t.item(BUTTON, IDOK as u16, WS_CHILD | BS_PUSHBUTTON as u32, [7, 79, 50, 14], "OK");
        let template = t.finish();
        unsafe {
            let dlg = CreateDialogIndirectParamW(
                GetModuleHandleW(null()),
                template.as_ptr() as *const DLGTEMPLATE,
                null_mut(),
                Some(rescaling),
                0,
            );
            assert!(!dlg.is_null());
            let window = TestWindow(dlg);
            let (work, _) = work_area(dlg);
            let rect = || {
                let mut r: RECT = zeroed();
                GetWindowRect(dlg, &mut r);
                r
            };
            let pump = || {
                let mut m: MSG = zeroed();
                while PeekMessageW(&mut m, dlg, 0, 0, PM_REMOVE) != 0 {
                    DispatchMessageW(&m);
                }
            };
            // a rescale (the same DPI and rectangle: Windows' own handling changes nothing)
            let rescale = || {
                let dpi = GetDpiForWindow(dlg) as usize;
                let r = rect();
                SendMessageW(dlg, WM_DPICHANGED, dpi | (dpi << 16), &r as *const RECT as isize);
            };
            let hang = || {
                SetWindowPos(
                    dlg,
                    null_mut(),
                    work.left + 10,
                    work.bottom - 20,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER,
                );
            };
            hang();
            rescale();
            pump();
            assert!(rect().bottom <= work.bottom, "on the screen again");
            // dragged: the user places it; dropped, it is kept on the screen
            SendMessageW(dlg, WM_ENTERSIZEMOVE, 0, 0);
            hang();
            rescale();
            pump();
            assert_eq!(rect().top, work.bottom - 20, "not while dragged");
            SendMessageW(dlg, WM_EXITSIZEMOVE, 0, 0);
            pump();
            assert!(rect().bottom <= work.bottom, "dropped");
            // a drag without a rescale leaves it where it was dropped
            SendMessageW(dlg, WM_ENTERSIZEMOVE, 0, 0);
            hang();
            SendMessageW(dlg, WM_EXITSIZEMOVE, 0, 0);
            pump();
            assert_eq!(rect().top, work.bottom - 20);
            drop(window);
        }
    }

    /// A list's columns follow the dialog's units: Windows rescales the fonts but not the
    /// widths (Search Results at 150 % cut every column off); a hidden column stays hidden.
    #[test]
    fn a_rescale_scales_the_list_columns() {
        use windows_sys::Win32::UI::Controls::{
            ICC_LISTVIEW_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx, LVM_GETCOLUMNWIDTH, LVS_REPORT,
        };
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetPropW, SetPropW, WM_DPICHANGED, WM_INITDIALOG};
        let mut t = Template::new(200, 100);
        t.item(Class::Name("SysListView32"), 10, WS_CHILD | LVS_REPORT, [7, 7, 180, 80], "");
        let template = t.finish();
        unsafe {
            let icc = INITCOMMONCONTROLSEX {
                dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_LISTVIEW_CLASSES,
            };
            InitCommonControlsEx(&icc);
            let dlg = CreateDialogIndirectParamW(
                GetModuleHandleW(null()),
                template.as_ptr() as *const DLGTEMPLATE,
                null_mut(),
                Some(nop),
                0,
            );
            assert!(!dlg.is_null());
            let window = TestWindow(dlg);
            let lv = GetDlgItem(dlg, 10);
            crate::controls::set_columns(lv, &[("A", 100, false), ("B", 0, false), ("C", 31, true)]);
            let widths =
                || (0..3).map(|i| SendMessageW(lv, LVM_GETCOLUMNWIDTH, i, 0) as i32).collect::<Vec<_>>();
            // the units now; the columns as if set where they were 2/3 as wide (100 % to 150 %)
            let units = dialog_units(dlg) as i32;
            assert!(units > 1000, "{units}");
            let prop = wide(PROP_COLUMNS_UNITS);
            rescale_columns(dlg, WM_INITDIALOG);
            assert_eq!(GetPropW(dlg, prop.as_ptr()) as usize, units as usize);
            let from = units * 2 / 3;
            SetPropW(dlg, prop.as_ptr(), from as usize as _);
            rescale_columns(dlg, WM_DPICHANGED);
            let by = |w: i32| (w * units + from / 2) / from;
            assert_eq!(widths(), [by(100), 0, by(31)]);
            assert!((149..=151).contains(&by(100)), "{}", by(100));
            // no change of units changes nothing
            let now = widths();
            rescale_columns(dlg, WM_DPICHANGED);
            assert_eq!(widths(), now);
            drop(window);
        }
    }

    /// The PIN dialog (D69) has the boxes its form asks for, takes 6 digits at most, hands OK
    /// what was typed and shows the answer's message, emptying the box it is about. Made
    /// modeless and never shown (Change PIN: the unlock prompt would come to the front).
    #[test]
    fn the_pin_dialog_asks_its_boxes_and_says_what_was_wrong() {
        assert_eq!(pin_boxes(Form::Unlock), [ID_PIN_CURRENT]);
        assert_eq!(pin_boxes(Form::Set), [ID_PIN_NEW, ID_PIN_REPEAT]);
        assert_eq!(pin_boxes(Form::Change), [ID_PIN_CURRENT, ID_PIN_NEW, ID_PIN_REPEAT]);
        assert_eq!(pin_boxes(Form::Remove), [ID_PIN_CURRENT]);
        assert_eq!(pin_boxes(Form::Off), [ID_PIN_CURRENT]);
        let seen = std::cell::RefCell::new(Vec::new());
        let mut submit = |c: &str, n: &str, r: &str| {
            seen.borrow_mut().push(format!("{c}|{n}|{r}"));
            Some(match (c, n == r) {
                ("1234", true) => Ok(()),
                ("1234", false) => Err(tr!(PinMismatch).to_owned()),
                // longer than a line (a translation's wait message)
                ("0000", _) => Err(format!("{0} {0}", tr!(LockWait, secs = 30))),
                _ => Err(tr!(LockWrong).to_owned()),
            })
        };
        let mut state =
            PinState { form: Form::Change, submit: &mut submit, done: false, icons: [null_mut(); 2] };
        let template = pin_template(Form::Change);
        unsafe {
            let dlg = CreateDialogIndirectParamW(
                GetModuleHandleW(null()),
                template.as_ptr() as *const DLGTEMPLATE,
                null_mut(),
                Some(pin_proc),
                &mut state as *mut PinState<'_> as LPARAM,
            );
            assert!(!dlg.is_null());
            let window = TestWindow(dlg);
            let text = |id: u16| window_text(GetDlgItem(dlg, id as i32));
            let set = |id: u16, s: &str| {
                let w = wide(s);
                SetWindowTextW(GetDlgItem(dlg, id as i32), w.as_ptr());
            };
            assert_eq!(window_text(dlg), tr!(PinChangeTitle));
            assert_eq!(text(ID_PIN_LABEL), tr!(PinCurrent));
            assert_eq!(text(ID_PIN_LABEL + 1), tr!(PinNew));
            assert_eq!(text(ID_PIN_LABEL + 2), tr!(PinRepeat));
            assert_eq!(SendMessageW(GetDlgItem(dlg, ID_PIN_CURRENT as i32), EM_GETLIMITTEXT, 0, 0), 6);
            assert!(text(ID_PIN_MESSAGE).is_empty());
            // the narrow dialog (D71): no blank half beside the boxes; one line for the message
            let rect = |h: HWND| {
                let mut r: windows_sys::Win32::Foundation::RECT = zeroed();
                windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(h, &mut r);
                r
            };
            let mut unit =
                windows_sys::Win32::Foundation::RECT { left: 0, top: 0, right: PIN_W as i32, bottom: 9 };
            windows_sys::Win32::UI::WindowsAndMessaging::MapDialogRect(dlg, &mut unit);
            let mut client: windows_sys::Win32::Foundation::RECT = zeroed();
            windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect(dlg, &mut client);
            assert_eq!(client.right, unit.right);
            let line = unit.bottom;
            let message = GetDlgItem(dlg, ID_PIN_MESSAGE as i32);
            assert_eq!(rect(message).bottom - rect(message).top, line);
            let (ok_top, dlg_height) = (rect(GetDlgItem(dlg, IDOK)).top, rect(dlg).bottom - rect(dlg).top);
            // a message of two lines moves OK down and grows the dialog by a line; one line again
            // shrinks it back
            set(ID_PIN_CURRENT, "0000");
            SendMessageW(dlg, WM_COMMAND, IDOK as usize, 0);
            assert_eq!(text(ID_PIN_MESSAGE), format!("{0} {0}", tr!(LockWait, secs = 30)));
            let grown = rect(message).bottom - rect(message).top - line;
            assert!(grown > line / 2, "two lines at least: {grown}");
            assert_eq!(rect(GetDlgItem(dlg, IDOK)).top, ok_top + grown);
            assert_eq!(rect(dlg).bottom - rect(dlg).top, dlg_height + grown);
            set(ID_PIN_CURRENT, "1111");
            set(ID_PIN_NEW, "5678");
            set(ID_PIN_REPEAT, "5678");
            SendMessageW(dlg, WM_COMMAND, IDOK as usize, 0);
            assert_eq!(text(ID_PIN_MESSAGE), tr!(LockWrong));
            assert_eq!(rect(message).bottom - rect(message).top, line);
            assert_eq!(rect(GetDlgItem(dlg, IDOK)).top, ok_top);
            assert_eq!(rect(dlg).bottom - rect(dlg).top, dlg_height);
            assert!(text(ID_PIN_CURRENT).is_empty(), "the wrong PIN goes");
            assert_eq!(text(ID_PIN_NEW), "5678", "the new one stays");
            set(ID_PIN_CURRENT, "1234");
            set(ID_PIN_REPEAT, "567");
            SendMessageW(dlg, WM_COMMAND, IDOK as usize, 0);
            assert_eq!(text(ID_PIN_MESSAGE), tr!(PinMismatch));
            assert!(text(ID_PIN_NEW).is_empty() && text(ID_PIN_REPEAT).is_empty());
            assert_eq!(text(ID_PIN_CURRENT), "1234");
            assert!(!state_done(dlg));
            set(ID_PIN_NEW, "5678");
            set(ID_PIN_REPEAT, "5678");
            SendMessageW(dlg, WM_COMMAND, IDOK as usize, 0);
            assert!(state_done(dlg));
            drop(window);
        }
        assert_eq!(*seen.borrow(), ["0000||", "1111|5678|5678", "1234|5678|567", "1234|5678|5678"]);
        assert!(pin_prompt().is_null(), "only the unlock prompt is the prompt");
    }

    unsafe fn state_done(dlg: HWND) -> bool {
        unsafe { (*(GetWindowLongPtrW(dlg, DWLP_USER) as *const PinState<'_>)).done }
    }
}
