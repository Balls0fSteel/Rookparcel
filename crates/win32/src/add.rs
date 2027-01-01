//! The Add New Torrent dialog, laid out as µTorrent 2.2.1's: one column, with Save In (the
//! recent folders), Name and the options in a box at the top and the torrent's contents under
//! it, a file tree of check boxes and priorities that takes the whole width, OK and Cancel at
//! the bottom. The dialog resizes (the list grows) and keeps its size; "Don't show this again"
//! turns it off in the preferences.
//!
//! The file tree is an owner-data list view over [`FileTree`]: only visible rows are asked for,
//! so torrents with tens of thousands of files open at once. Folders are indented rows with the
//! shell's folder icon; double-click, Enter, Left / Right or a click on the arrow or icon toggles
//! them. The check boxes are state images drawn with the theme at the list's DPI (on, off and
//! mixed for folders whose files differ); a click on one, or Space, toggles the rows.

pub mod batch;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};

use rookparcel_core::metainfo::TorrentInfo;
use rookparcel_frontend::add::{self, AddChoice, Check, FileTree, Setup};
use rookparcel_frontend::detail::{PRIORITIES, priority_text};
use rookparcel_frontend::icons::{PRIORITY_ICONS, UiIcon};
use rookparcel_frontend::prefs::Prefs;
use rookparcel_frontend::{fake_hold, fmt, lang, tr};
use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleBitmap, CreateCompatibleDC, DFC_BUTTON, DFCS_BUTTON3STATE, DFCS_BUTTONCHECK,
    DFCS_CHECKED, DT_CALCRECT, DT_NOPREFIX, DT_SINGLELINE, DeleteDC, DeleteObject, DrawFrameControl,
    DrawTextW, FillRect, GetDC, GetMonitorInfoW, HFONT, InvalidateRect, MONITOR_DEFAULTTONEAREST,
    MONITORINFO, MapWindowPoints, MonitorFromWindow, ReleaseDC, SelectObject,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL, GetDiskFreeSpaceExW,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{
    BP_CHECKBOX, BST_CHECKED, BST_UNCHECKED, CBS_CHECKEDNORMAL, CBS_MIXEDNORMAL, CBS_UNCHECKEDNORMAL,
    CloseThemeData, DrawThemeBackground, EM_SETCUEBANNER, EM_SETSEL, HIMAGELIST, ILC_COLOR24, ILC_MASK,
    ImageList_AddMasked, ImageList_Create, ImageList_Destroy, LVCF_FMT, LVCF_TEXT, LVCF_WIDTH, LVCFMT_LEFT,
    LVCFMT_RIGHT, LVCOLUMNW, LVHITTESTINFO, LVHT_ONITEMICON, LVHT_ONITEMSTATEICON, LVIF_IMAGE, LVIF_INDENT,
    LVIF_STATE, LVIF_TEXT, LVIS_STATEIMAGEMASK, LVM_ENSUREVISIBLE, LVM_GETCOLUMNWIDTH, LVM_GETSELECTIONMARK,
    LVM_INSERTCOLUMNW, LVM_SETCALLBACKMASK, LVM_SETCOLUMNWIDTH, LVM_SETEXTENDEDLISTVIEWSTYLE,
    LVM_SETIMAGELIST, LVM_SETSELECTIONMARK, LVM_SUBITEMHITTEST, LVN_COLUMNCLICK, LVN_GETDISPINFOW,
    LVN_KEYDOWN, LVN_ODFINDITEMW, LVS_EX_DOUBLEBUFFER, LVS_EX_FULLROWSELECT, LVS_EX_LABELTIP, LVS_OWNERDATA,
    LVS_REPORT, LVS_SHAREIMAGELISTS, LVS_SHOWSELALWAYS, LVSIL_STATE, NM_CLICK, NM_CUSTOMDRAW, NM_DBLCLK,
    NM_RETURN, NMHDR, NMITEMACTIVATE, NMLISTVIEW, NMLVCUSTOMDRAW, NMLVDISPINFOW, NMLVKEYDOWN,
    TOOLTIPS_CLASSW, TTF_IDISHWND, TTF_SUBCLASS, TTM_ADDTOOLW, TTM_SETMAXTIPWIDTH, TTS_ALWAYSTIP,
    TTS_NOPREFIX, TTTOOLINFOW,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, OpenThemeDataForDpi};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetFocus, GetKeyState, SetFocus, VK_ADD, VK_CONTROL, VK_LEFT, VK_RIGHT, VK_SPACE,
    VK_SUBTRACT,
};
use windows_sys::Win32::UI::Shell::{
    SHFILEINFOW, SHGFI_OPENICON, SHGFI_SMALLICON, SHGFI_SYSICONINDEX, SHGFI_USEFILEATTRIBUTES, SHGetFileInfoW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, BM_GETCHECK, BM_SETCHECK, BS_AUTOCHECKBOX, BS_DEFPUSHBUTTON, BS_GROUPBOX, BS_PUSHBUTTON,
    BeginDeferWindowPos, CB_ADDSTRING, CB_GETCURSEL, CB_GETDROPPEDCONTROLRECT, CB_GETLBTEXT, CB_GETLBTEXTLEN,
    CBN_EDITCHANGE, CBN_SELCHANGE, CBS_AUTOHSCROLL, CBS_DROPDOWN, CBS_SORT, CreatePopupMenu, CreateWindowExW,
    DLGTEMPLATE, DeferWindowPos, DestroyMenu, DialogBoxIndirectParamW, EN_CHANGE, ES_AUTOHSCROLL,
    EndDeferWindowPos, EndDialog, GetClientRect, GetCursorPos, GetDlgItem, GetWindowPlacement, GetWindowRect,
    IDCANCEL, IDOK, MF_SEPARATOR, MF_STRING, MINMAXINFO, MapDialogRect, SIZE_MINIMIZED, SW_HIDE, SW_SHOWNA,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos,
    SetWindowTextW, ShowWindow, TPM_LAYOUTRTL, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu,
    WINDOWPLACEMENT, WM_COMMAND, WM_CONTEXTMENU, WM_DESTROY, WM_GETFONT, WM_GETMINMAXINFO, WM_INITDIALOG,
    WM_NOTIFY, WM_SIZE, WS_BORDER, WS_CHILD, WS_POPUP, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};
use windows_sys::core::w;

use crate::controls;
use crate::dialogs::{self, BUTTON, COMBOBOX, Class, DWLP_MSGRESULT, DWLP_USER, EDIT, STATIC, Template};
use crate::util::{
    copy_to, from_wide, hiword, loword, point_from_lparam, rtl, scale, send, unscale, wide, window_text,
};

/// Static control styles (in `System::SystemServices`, a feature we do not otherwise need).
const SS_RIGHT: u32 = 0x2;
const SS_CENTERIMAGE: u32 = 0x200;
const SS_NOPREFIX: u32 = 0x80;
/// The static takes the mouse (so a tooltip over it sees it) instead of passing it to the dialog.
const SS_NOTIFY: u32 = 0x100;
const SS_ENDELLIPSIS: u32 = 0x4000;

const ID_SAVE: u16 = 100;
const ID_BROWSE: u16 = 101;
const ID_NAME: u16 = 102;
const ID_SKIP: u16 = 103;
const ID_START: u16 = 104;
const ID_TOP: u16 = 105;
const ID_LABEL: u16 = 106;
const ID_T_NAME: u16 = 107;
const ID_T_COMMENT: u16 = 108;
const ID_T_SIZE: u16 = 109;
const ID_T_DATE: u16 = 110;
const ID_FILES: u16 = 111;
const ID_ALL: u16 = 112;
const ID_NONE: u16 = 113;
const ID_AGAIN: u16 = 114;
const ID_BOX_SAVE: u16 = 115;
const ID_BOX_CONTENTS: u16 = 116;
/// The file filter over the list (D50's rule), its × and its "Files: 12 of 3,400".
const ID_FILTER: u16 = 117;
const ID_FILTER_CLEAR: u16 = 118;
const ID_FILTER_COUNT: u16 = 119;
/// "Download in sequential order", "Download first and last pieces first" (D73).
const ID_SEQUENTIAL: u16 = 120;
const ID_FIRST_LAST: u16 = 121;
/// The fake download check's warning over the contents (D93), and its reasons.
const ID_WARN: u16 = 122;
const ID_WARN_REASONS: u16 = 123;
/// Expand All / Collapse All under the Select buttons (issue #22), over the filter.
const ID_EXPAND: u16 = 124;
const ID_COLLAPSE: u16 = 125;

/// How a control follows the window's size: moved or grown with the width or the height.
const MOVE_X: u8 = 1;
const GROW_X: u8 = 2;
const MOVE_Y: u8 = 4;
const GROW_Y: u8 = 8;
/// A drop-down: its height is the open one (`GetWindowRect` gives the closed one).
const DROP: u8 = 16;
const ANCHORS: [(u16, u8); 21] = [
    (ID_BOX_SAVE, GROW_X),
    (ID_WARN, GROW_X),
    (ID_WARN_REASONS, GROW_X),
    (ID_SAVE, GROW_X | DROP),
    (ID_BROWSE, MOVE_X),
    (ID_NAME, GROW_X),
    (ID_LABEL, GROW_X | DROP),
    (ID_BOX_CONTENTS, GROW_X | GROW_Y),
    (ID_T_NAME, GROW_X),
    (ID_T_COMMENT, GROW_X),
    (ID_T_SIZE, GROW_X),
    (ID_T_DATE, GROW_X),
    (ID_ALL, MOVE_X),
    (ID_NONE, MOVE_X),
    (ID_FILTER, GROW_X),
    (ID_FILTER_CLEAR, MOVE_X),
    (ID_FILTER_COUNT, MOVE_X),
    (ID_FILES, GROW_X | GROW_Y),
    (ID_AGAIN, MOVE_Y),
    (IDOK as u16, MOVE_X | MOVE_Y),
    (IDCANCEL as u16, MOVE_X | MOVE_Y),
];

/// Context menu commands: the priorities, then check and uncheck.
const MENU_PRIO: usize = 1;
const MENU_CHECK: usize = 10;
const MENU_UNCHECK: usize = 11;
const MENU_EXPAND: usize = 12;
const MENU_COLLAPSE: usize = 13;

struct State {
    name: String,
    comment: String,
    date: Option<i64>,
    tree: FileTree,
    setup: Setup,
    choice: Option<AddChoice>,
    /// The rows' folder and file icons.
    icons: ShellIcons,
    checks: HIMAGELIST,
    /// The tooltip with the whole name and comment, when one of them shows "...".
    tip: HWND,
    // The sizing fields are cells, so the resize code (`resizable`, `rescaled`, `layout`) needs
    // only a shared reference.
    /// The client size the template gave (the rects in `rects` belong to it).
    base: Cell<(i32, i32)>,
    /// The anchored controls with their rects at the template's size.
    rects: RefCell<Vec<(HWND, RECT, u8)>>,
    /// The window's smallest size: the template's.
    min: Cell<(i32, i32)>,
    /// The smallest size at open and its DPI: `min` at another DPI is scaled from it (not from the
    /// last one, which would drift a pixel a change).
    min_at_open: Cell<((i32, i32), u32)>,
    /// Windows rescales the dialog (a monitor of another scale): `layout` waits, and the rects
    /// are taken again once it is done (`rescaled`).
    rescaling: Cell<bool>,
    /// The window's size when it closed (96-DPI pixels).
    window: (i32, i32),
    /// The size it opened with (pixels) where the remembered size was cut to the screen: closed
    /// at that size, the remembered one is kept for a larger screen.
    cut: Cell<Option<(i32, i32)>>,
    /// "Don't show this again" was checked when OK was pressed.
    again: bool,
    /// What the fake download check found (D93), shown over the contents.
    warning: Option<fake_hold::AddWarning>,
}

impl State {
    fn new(ti: &TorrentInfo, setup: Setup) -> State {
        // Only the single-file dialog automatically unchecks flagged files (D93).
        let mut warning = if setup.fake_check { fake_hold::add_warning(ti, &setup.exclude) } else { None };
        if let Some(w) = warning.as_mut().filter(|_| setup.draft.is_some()) {
            w.unchecked.clear();
        }
        let mut tree = FileTree::for_add(ti, &setup);
        if let Some(w) = warning.as_ref().filter(|w| !w.unchecked.is_empty()) {
            let mut mask = vec![false; tree.num_files()];
            for &i in &w.unchecked {
                if let Some(m) = mask.get_mut(i) {
                    *m = true;
                }
            }
            tree.uncheck(&mask);
        }
        State {
            name: ti.name().to_owned(),
            comment: ti.comment().to_owned(),
            date: ti.creation_date(),
            // the files Preferences leave out start unchecked (D74)
            tree,
            setup,
            choice: None,
            icons: ShellIcons::default(),
            checks: 0,
            tip: null_mut(),
            base: Cell::new((0, 0)),
            rects: RefCell::new(Vec::new()),
            min: Cell::new((0, 0)),
            min_at_open: Cell::new(((0, 0), 96)),
            rescaling: Cell::new(false),
            window: (0, 0),
            cut: Cell::new(None),
            again: false,
            warning,
        }
    }
}

/// What came of the dialog.
pub struct Shown {
    /// The choices on OK; `None` on Cancel.
    pub choice: Option<AddChoice>,
    /// The size the dialog closed with (96-DPI pixels), for [`remember`].
    pub window: (i32, i32),
    /// "Don't show this again" was checked when OK was pressed.
    pub dont_show_again: bool,
}

/// Keeps the dialog's size for next time and, after "Don't show this again", turns the dialog
/// off in the preferences (`ui.show_add_dialog`; the caller saves them).
pub fn remember(prefs: &mut Prefs, shown: &Shown) {
    add::remember_window(prefs, shown.window);
    if shown.dont_show_again {
        rookparcel_frontend::batch::preserve_preference(prefs);
        prefs.set_bool("ui.show_add_dialog", false);
    }
}

/// Shows the dialog for `ti`.
pub fn show(owner: HWND, ti: &TorrentInfo, setup: Setup) -> Shown {
    let mut st = State::new(ti, setup);
    // a smaller font where the dialog would run past the screen (150 % on a 1080-line one)
    let warn = st.warning.is_some();
    let template = template(crate::dialogs::fit_points(owner, W, H + if warn { WARN_H } else { 0 }), &st);
    unsafe {
        DialogBoxIndirectParamW(
            GetModuleHandleW(null()),
            template.as_ptr() as *const DLGTEMPLATE,
            owner,
            Some(proc_),
            &mut st as *mut State as LPARAM,
        );
    }
    Shown { choice: st.choice, window: st.window, dont_show_again: st.again }
}

/// The dialog's smallest size (dialog units).
const W: i16 = 420;
const H: i16 = 347;

/// The rows the fake download check's warning takes over the contents (D93).
const WARN_H: i16 = 22;

/// The template, its font at `points` instead of the system's size (`dialogs::fit_points`);
/// with the fake download check's `warning` over the contents (D93).
fn template(points: Option<u16>, st: &State) -> Vec<u16> {
    let warning = st.warning.is_some();
    let draft = st.setup.draft.is_some();
    const C: u32 = WS_CHILD | WS_VISIBLE;
    const TAB: u32 = C | WS_TABSTOP;
    const LINE: u32 = TAB | WS_BORDER | ES_AUTOHSCROLL as u32;
    const PUSH: u32 = TAB | BS_PUSHBUTTON as u32;
    const CHECK: u32 = TAB | BS_AUTOCHECKBOX as u32;
    const GROUP: u32 = C | BS_GROUPBOX as u32;
    const COMBO: u32 = TAB | WS_VSCROLL | (CBS_DROPDOWN | CBS_AUTOHSCROLL) as u32;
    // a value shows "..." for what does not fit; the whole text is in its tooltip (`tips`)
    const VALUE: u32 = C | SS_NOPREFIX | SS_NOTIFY | SS_ENDELLIPSIS;
    let list = TAB | WS_BORDER | LVS_REPORT | LVS_OWNERDATA | LVS_SHOWSELALWAYS | LVS_SHAREIMAGELISTS;
    // 2.2.1's layout: one column, the contents' list the whole width. Everything is 7 units
    // in from the box around it; the two boxes and OK / Cancel keep 7 to the dialog's edge.
    let dy = if warning { WARN_H } else { 0 };
    let mut t = Template::with_points(W, H + dy, points);
    t.item(BUTTON, ID_BOX_SAVE, GROUP, [7, 4, 406, 92], tr!(AddSaveIn));
    t.item(COMBOBOX, ID_SAVE, COMBO, [14, 16, 370, 150], "");
    t.item(BUTTON, ID_BROWSE, PUSH, [388, 15, 18, 14], "...");
    t.item(STATIC, 0xffff, C, [14, 36, 40, 9], tr!(AddNameLine));
    t.item(EDIT, ID_NAME, LINE, [58, 34, 348, 13], "");
    // the options in two columns, as 2.2.1 had them
    t.item(BUTTON, ID_SKIP, CHECK, [14, 53, 100, 10], tr!(AddSkipCheck));
    t.item(STATIC, 0xffff, C, [122, 54, 40, 9], tr!(AddLabel));
    t.item(COMBOBOX, ID_LABEL, COMBO | CBS_SORT as u32, [165, 52, 241, 120], "");
    t.item(BUTTON, ID_START, CHECK, [14, 67, 100, 10], tr!(AddStart));
    t.item(BUTTON, ID_TOP, CHECK, [122, 67, 160, 10], tr!(AddTopOfQueue));
    // the download order (D73), off on every add
    t.item(BUTTON, ID_SEQUENTIAL, CHECK, [14, 81, 100, 10], tr!(AddSequential));
    t.item(BUTTON, ID_FIRST_LAST, CHECK, [122, 81, 200, 10], tr!(AddFirstLast));
    if warning {
        // the texts are set by `init`
        t.item(STATIC, ID_WARN, C | SS_NOPREFIX, [7, 102, 406, 9], "");
        t.item(STATIC, ID_WARN_REASONS, C | SS_NOPREFIX | SS_ENDELLIPSIS, [7, 112, 406, 9], "");
    }
    t.item(BUTTON, ID_BOX_CONTENTS, GROUP, [7, 102 + dy, 406, 220], tr!(AddContents));
    t.item(STATIC, 0xffff, C, [14, 114 + dy, 36, 9], tr!(AddTorrentName));
    t.item(STATIC, ID_T_NAME, VALUE, [54, 114 + dy, 352, 9], "");
    t.item(STATIC, 0xffff, C, [14, 125 + dy, 36, 9], tr!(AddComment));
    t.item(STATIC, ID_T_COMMENT, VALUE, [54, 125 + dy, 352, 9], "");
    t.item(STATIC, 0xffff, C, [14, 136 + dy, 36, 9], tr!(AddSize));
    // Select All / None beside the size and the date, as in 2.2.1: both lines stop before
    // them (the buttons reach a unit into the size's row)
    t.item(STATIC, ID_T_SIZE, VALUE, [54, 136 + dy, 244, 9], "");
    t.item(STATIC, 0xffff, C, [14, 147 + dy, 36, 9], tr!(AddDate));
    t.item(STATIC, ID_T_DATE, VALUE, [54, 147 + dy, 244, 9], "");
    t.item(BUTTON, ID_ALL, PUSH, [302, 144 + dy, 50, 14], tr!(MenuSelectAll));
    t.item(BUTTON, ID_NONE, PUSH, [356, 144 + dy, 50, 14], tr!(MenuSelectNone));
    // Expand All / Collapse All (issue #22), a row of their own over the filter
    t.item(BUTTON, ID_EXPAND, PUSH, [14, 162 + dy, 64, 14], tr!(AddExpandAll));
    t.item(BUTTON, ID_COLLAPSE, PUSH, [82, 162 + dy, 64, 14], tr!(AddCollapseAll));
    // the file filter over the list (its hint set by `init`); the × and the count show while
    // it filters (`filter_changed`)
    // Reserve room for the translated count with six-digit totals (D112).
    t.item(EDIT, ID_FILTER, LINE, [14, 179 + dy, 244, 13], "");
    t.item(BUTTON, ID_FILTER_CLEAR, WS_CHILD | BS_PUSHBUTTON as u32, [260, 179 + dy, 14, 13], "\u{00d7}");
    t.item(
        STATIC,
        ID_FILTER_COUNT,
        WS_CHILD | SS_RIGHT | SS_CENTERIMAGE | SS_NOPREFIX,
        [278, 179 + dy, 128, 13],
        "",
    );
    t.item(Class::Name("SysListView32"), ID_FILES, list, [14, 196 + dy, 392, 119], "");
    if !draft {
        t.item(BUTTON, ID_AGAIN, CHECK, [7, 329 + dy, 220, 10], tr!(AddDontShowAgain));
    }
    // Leave room for "Save changes" and "Download anyway" (`update_size`).
    let ok_x = if draft {
        235
    } else if warning {
        279
    } else {
        309
    };
    let ok = if draft { tr!(BatchSave) } else { tr!(BtnOk) };
    t.item(BUTTON, IDOK as u16, TAB | BS_DEFPUSHBUTTON as u32, [ok_x, 327 + dy, 359 - ok_x, 14], ok);
    t.item(BUTTON, IDCANCEL as u16, PUSH, [363, 327 + dy, 50, 14], tr!(BtnCancel));
    t.sizable();
    t.finish()
}

unsafe fn item(dlg: HWND, id: u16) -> HWND {
    unsafe { GetDlgItem(dlg, id as i32) }
}

unsafe fn set_text(hwnd: HWND, s: &str) {
    let w = wide(s);
    unsafe { SetWindowTextW(hwnd, w.as_ptr()) };
}

unsafe fn checked(dlg: HWND, id: u16) -> bool {
    unsafe { send(item(dlg, id), BM_GETCHECK, 0, 0) == BST_CHECKED as isize }
}

unsafe fn set_check(dlg: HWND, id: u16, on: bool) {
    unsafe { send(item(dlg, id), BM_SETCHECK, if on { BST_CHECKED } else { BST_UNCHECKED } as usize, 0) };
}

unsafe extern "system" fn proc_(dlg: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> isize {
    unsafe {
        if let Some(r) = crate::theme::dialog_message(dlg, msg, wp, lp) {
            return r;
        }
        // moved onto a monitor of another scale: Windows sizes the window and moves and sizes the
        // controls from where `layout` put them, before `WM_DPICHANGED` (which comes after its
        // `WM_SIZE`); the smallest size scales with them, before that `WM_SIZE` asks for it
        if msg == windows_sys::Win32::UI::WindowsAndMessaging::WM_GETDPISCALEDSIZE {
            dialogs::with_state(dlg, |st: &mut State| rescaling(st, loword(wp) as u32));
        }
        if msg == crate::dialogs::WM_APP_RESCALED
            && dialogs::with_state(dlg, |st: &mut State| rescaled(dlg, st)).is_some()
        {
            return 1;
        }
        // kept on its screen
        if let Some(r) = crate::dialogs::rescale_message(dlg, msg) {
            return r;
        }
        if msg == WM_INITDIALOG {
            SetWindowLongPtrW(dlg, DWLP_USER, lp);
            dialogs::app_icons(dlg);
            dialogs::with_state(dlg, |st: &mut State| {
                init(dlg, st);
                crate::fit::fit_texts(dlg, |_| Some(0));
                tips(dlg, st);
                resizable(dlg, st);
                layout(dlg, st);
            });
            // over other programs when a torrent came from one, also with the main window
            // left hidden ("Activate the program window" off)
            SetForegroundWindow(dlg);
            // focus is on OK (set by `init`)
            return 0;
        }
        if msg == WM_NOTIFY && (*(lp as *const NMHDR)).idFrom == ID_FILES as usize {
            let code = (*(lp as *const NMHDR)).code;
            if matches!(code, NM_CLICK | NM_DBLCLK) {
                // Hit testing asks this owner-data list for LVIF_INDENT. Do it before
                // borrowing State so the nested LVN_GETDISPINFOW can answer (#28).
                if let Some((row, part)) = tree_hit(&*(lp as *const NMITEMACTIVATE)) {
                    dialogs::with_state(dlg, |st: &mut State| {
                        if part == TreePart::Check {
                            st.tree.toggle_checks(&[row]);
                            changed(dlg, st);
                        } else if (code == NM_DBLCLK || part == TreePart::Expander)
                            && !st.tree.filter().is_on()
                            && st.tree.toggle_expanded(row)
                        {
                            reshaped(dlg, st, row);
                        }
                    });
                }
                return 0;
            }
            if code == NM_CUSTOMDRAW {
                let cd = &mut *(lp as *mut NMLVCUSTOMDRAW);
                let r = controls::selection_custom_draw(cd)
                    | controls::tree_arrow(cd, |row| {
                        dialogs::with_state(dlg, |st: &mut State| folder_arrow(&st.tree, row)).flatten()
                    });
                SetWindowLongPtrW(dlg, DWLP_MSGRESULT, r);
                return 1;
            }
        }
        // one `&mut State` at a time: a message sent back while it is in use (by `SetWindowPos`,
        // a message box, a control's notification) is turned away (`dialogs::with_state`)
        dialogs::with_state(dlg, |st: &mut State| message(dlg, st, msg, wp, lp)).unwrap_or(0)
    }
}

/// [`proc_`]'s messages that use the state.
unsafe fn message(dlg: HWND, st: &mut State, msg: u32, wp: WPARAM, lp: LPARAM) -> isize {
    unsafe {
        match msg {
            WM_SIZE => {
                if wp as u32 != SIZE_MINIMIZED {
                    layout(dlg, st);
                }
                0
            }
            WM_GETMINMAXINFO => {
                let min = st.min.get();
                // not while Windows rescales: its size is the one it lays the controls out for
                if min != (0, 0) && !st.rescaling.get() {
                    (*(lp as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: min.0, y: min.1 };
                }
                1
            }
            WM_COMMAND => command(dlg, st, loword(wp), hiword(wp) as u32) as isize,
            WM_NOTIFY => {
                let nm = lp as *mut NMHDR;
                if (*nm).idFrom != ID_FILES as usize {
                    return 0;
                }
                if (*nm).code == LVN_ODFINDITEMW {
                    // type-ahead: the list gathers the typed letters and asks for the row
                    let tree = &st.tree;
                    let r =
                        controls::answer_find_item(lp, tree.len(), |i| tree.row(i).map_or("", |r| r.name));
                    SetWindowLongPtrW(dlg, DWLP_MSGRESULT, r);
                    return 1;
                }
                notify(dlg, st, nm);
                0
            }
            WM_CONTEXTMENU if wp as HWND == item(dlg, ID_FILES) => {
                context_menu(dlg, st, lp);
                1
            }
            WM_DESTROY => {
                // the size the dialog closed with (its normal one when maximized)
                let mut wp: WINDOWPLACEMENT = zeroed();
                wp.length = size_of::<WINDOWPLACEMENT>() as u32;
                if GetWindowPlacement(dlg, &mut wp) != 0 {
                    let (r, dpi) = (wp.rcNormalPosition, GetDpiForWindow(dlg).max(96));
                    let size = (r.right - r.left, r.bottom - r.top);
                    st.window = match (st.cut.get(), st.setup.window) {
                        (Some(cut), Some(remembered)) if cut == size => remembered,
                        _ => (unscale(size.0, dpi), unscale(size.1, dpi)),
                    };
                }
                remove_checks(item(dlg, ID_FILES), &mut st.checks);
                0
            }
            _ => 0,
        }
    }
}

/// Dialog units to pixels, horizontally.
unsafe fn dlu(dlg: HWND, x: i32) -> i32 {
    let mut rc = RECT { left: 0, top: 0, right: x, bottom: 0 };
    unsafe { MapDialogRect(dlg, &mut rc) };
    rc.right
}

unsafe fn init_options(dlg: HWND, setup: &Setup) {
    unsafe {
        let save = item(dlg, ID_SAVE);
        for d in &setup.save_dirs {
            let w = wide(d);
            send(save, CB_ADDSTRING, 0, w.as_ptr() as LPARAM);
        }
        set_text(save, setup.save_dirs.first().map_or("", String::as_str));
        set_check(dlg, ID_START, setup.start);
        if setup.in_session {
            EnableWindow(item(dlg, ID_SKIP), 0);
        }
        // a folder on this computer means nothing to a remote server: the path is typed
        if crate::remote_ui::is_remote() {
            EnableWindow(item(dlg, ID_BROWSE), 0);
        }
        let label = item(dlg, ID_LABEL);
        for l in &setup.labels {
            let w = wide(l);
            send(label, CB_ADDSTRING, 0, w.as_ptr() as LPARAM);
        }
    }
}

unsafe fn set_options(dlg: HWND, c: &AddChoice) {
    unsafe {
        set_text(item(dlg, ID_SAVE), &c.save_path);
        set_text(item(dlg, ID_LABEL), &c.label);
        set_check(dlg, ID_START, c.start);
        set_check(dlg, ID_SKIP, c.skip_hash_check);
        set_check(dlg, ID_TOP, c.top_of_queue);
        set_check(dlg, ID_SEQUENTIAL, c.sequential);
        set_check(dlg, ID_FIRST_LAST, c.first_last);
    }
}

unsafe fn init(dlg: HWND, st: &mut State) {
    unsafe {
        set_text(dlg, tr!(AddTitle));
        crate::uia::label(item(dlg, ID_FILES), tr!(TabFiles));
        crate::uia::label(item(dlg, ID_FILTER), tr!(FilesFilterCue));
        init_options(dlg, &st.setup);
        let draft = st.setup.draft.as_ref();
        set_text(item(dlg, ID_NAME), draft.and_then(|c| c.name.as_deref()).unwrap_or(&st.name));
        if let Some(c) = draft {
            set_options(dlg, c);
        }

        set_text(item(dlg, ID_T_NAME), &st.name);
        if let Some(w) = &st.warning {
            set_text(item(dlg, ID_WARN), w.intro());
            set_text(item(dlg, ID_WARN_REASONS), &w.verdict.summary());
        }
        // on one line (a comment of several lines shows whole in its tooltip)
        set_text(item(dlg, ID_T_COMMENT), &st.comment.split_whitespace().collect::<Vec<_>>().join(" "));
        set_text(item(dlg, ID_T_DATE), &st.date.map(fmt::date_time).unwrap_or_default());

        let cue = wide(tr!(FilesFilterCue));
        send(item(dlg, ID_FILTER), EM_SETCUEBANNER, 0, cue.as_ptr() as LPARAM);
        crate::help::control_tip(dlg, item(dlg, ID_FILTER_CLEAR), tr!(FilesFilterClear));

        let lv = item(dlg, ID_FILES);
        let ex = LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER | LVS_EX_LABELTIP;
        send(lv, LVM_SETEXTENDEDLISTVIEWSTYLE, ex as usize, ex as isize);
        // Size and Priority in dialog units; Name takes the rest (`fit_columns`)
        let cols = [(tr!(ColName), 0, false), (tr!(ColSize), 50, true), (tr!(ColPriority), 48, false)];
        for (i, (title, width, right)) in cols.into_iter().enumerate() {
            let mut text = wide(title);
            let mut c: LVCOLUMNW = zeroed();
            c.mask = LVCF_TEXT | LVCF_WIDTH | LVCF_FMT;
            c.fmt = if right { LVCFMT_RIGHT } else { LVCFMT_LEFT };
            c.cx = dlu(dlg, width);
            c.pszText = text.as_mut_ptr();
            send(lv, LVM_INSERTCOLUMNW, i, &c as *const _ as LPARAM);
        }
        send(lv, LVM_SETCALLBACKMASK, LVIS_STATEIMAGEMASK as usize, 0);
        update_checks(lv, &mut st.checks, GetDpiForWindow(lv));
        st.icons = ShellIcons::load();
        st.icons.set_on(lv, true);
        controls::set_count(lv, st.tree.len());
        fit_columns(lv);
        update_size(dlg, st);
        SetFocus(item(dlg, IDOK as u16));
    }
}

/// A control's rect in the dialog's client coordinates (mirrored with the dialog).
unsafe fn rect_in(dlg: HWND, h: HWND) -> RECT {
    unsafe {
        let mut r: RECT = zeroed();
        GetWindowRect(h, &mut r);
        MapWindowPoints(null_mut(), dlg, &mut r as *mut RECT as *mut POINT, 2);
        r
    }
}

/// A sizing border, the template's size as the smallest, the controls' rects noted for
/// `layout`, and the remembered size (if any) around the same centre, kept on the screen.
unsafe fn resizable(dlg: HWND, st: &State) {
    unsafe {
        take_rects(dlg, st);
        let mut w: RECT = zeroed();
        GetWindowRect(dlg, &mut w);
        let min = (w.right - w.left, w.bottom - w.top);
        st.min.set(min);
        let dpi = GetDpiForWindow(dlg).max(96);
        st.min_at_open.set((min, dpi));
        let Some((rw, rh)) = st.setup.window else { return };
        let (mut cx, mut cy) = (scale(rw, dpi).max(min.0), scale(rh, dpi).max(min.1));
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        let on_screen = GetMonitorInfoW(MonitorFromWindow(dlg, MONITOR_DEFAULTTONEAREST), &mut mi) != 0;
        if on_screen {
            // a size remembered on a larger screen (or scale) is cut to this one's
            let work = mi.rcWork;
            let want = (cx, cy);
            cx = cx.min(work.right - work.left).max(min.0);
            cy = cy.min(work.bottom - work.top).max(min.1);
            st.cut.set(Some((cx, cy)).filter(|&now| now != want));
        }
        let (mut x, mut y) = (w.left - (cx - min.0) / 2, w.top - (cy - min.1) / 2);
        if on_screen {
            let work = mi.rcWork;
            x = x.min(work.right - cx).max(work.left);
            y = y.min(work.bottom - cy).max(work.top);
        }
        SetWindowPos(dlg, null_mut(), x, y, cx, cy, SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

/// The anchored controls' rects (`ANCHORS`) where they are now, at the client size they belong
/// to.
unsafe fn take_rects(dlg: HWND, st: &State) {
    unsafe {
        let mut c: RECT = zeroed();
        GetClientRect(dlg, &mut c);
        st.base.set((c.right, c.bottom));
        // the fake download check's warning (D93) is there only when it found something
        let rects = ANCHORS
            .iter()
            .map(|&(id, a)| (item(dlg, id), a))
            .filter(|(h, _)| !h.is_null())
            .map(|(h, a)| (h, rect_in(dlg, h), a))
            .collect();
        *st.rects.borrow_mut() = rects;
    }
}

/// Windows is about to rescale the dialog to `dpi` (`WM_GETDPISCALEDSIZE`): the smallest size
/// follows, and `layout` waits until it is done.
fn rescaling(st: &State, dpi: u32) {
    let ((w, h), at) = st.min_at_open.get();
    let by = |n: i32| (n as i64 * dpi.max(96) as i64 / at.max(1) as i64) as i32;
    if (w, h) != (0, 0) {
        st.min.set((by(w), by(h)));
    }
    st.rescaling.set(!st.rects.borrow().is_empty());
}

/// After Windows rescaled the dialog: the texts fitted again, the controls' rects taken where
/// it put them (the old ones belong to the old scale), the dialog grown to its smallest size
/// and kept on its screen.
unsafe fn rescaled(dlg: HWND, st: &mut State) {
    unsafe {
        crate::fit::fit_texts(dlg, |_| Some(0));
        let lv = item(dlg, ID_FILES);
        update_checks(lv, &mut st.checks, GetDpiForWindow(lv));
        if st.rescaling.replace(false) {
            take_rects(dlg, st);
            // Windows scales a dialog by its font, a little less than the DPI the smallest
            // size scales by: grown to it now (`layout` follows at its `WM_SIZE`)
            let mut w: RECT = zeroed();
            GetWindowRect(dlg, &mut w);
            let (cx, cy) = (w.right - w.left, w.bottom - w.top);
            let min = st.min.get();
            if cx < min.0 || cy < min.1 {
                let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
                SetWindowPos(dlg, null_mut(), 0, 0, cx.max(min.0), cy.max(min.1), flags);
            }
        }
        crate::dialogs::keep_rescaled_on_screen(dlg);
        layout(dlg, st);
    }
}

/// Moves and grows the anchored controls with the window (`ANCHORS`), from their rects at the
/// template's size.
unsafe fn layout(dlg: HWND, st: &State) {
    unsafe {
        // a copy: moving the controls may send messages back here
        let rects = st.rects.borrow().clone();
        if rects.is_empty() || st.rescaling.get() {
            return;
        }
        let mut c: RECT = zeroed();
        GetClientRect(dlg, &mut c);
        let base = st.base.get();
        let (dx, dy) = (c.right - base.0, c.bottom - base.1);
        let mut dwp = BeginDeferWindowPos(rects.len() as i32);
        for &(h, r, a) in &rects {
            let x = r.left + if a & MOVE_X != 0 { dx } else { 0 };
            let right = r.right + if a & (MOVE_X | GROW_X) != 0 { dx } else { 0 };
            let y = r.top + if a & MOVE_Y != 0 { dy } else { 0 };
            let bottom = r.bottom + if a & (MOVE_Y | GROW_Y) != 0 { dy } else { 0 };
            let mut cy = bottom - y;
            if a & DROP != 0 {
                let mut d: RECT = zeroed();
                send(h, CB_GETDROPPEDCONTROLRECT, 0, &mut d as *mut _ as LPARAM);
                cy = d.bottom - d.top;
            }
            let flags = SWP_NOZORDER | SWP_NOACTIVATE;
            dwp = DeferWindowPos(dwp, h, null_mut(), x, y, (right - x).max(0), cy.max(0), flags);
        }
        EndDeferWindowPos(dwp);
        fit_columns(item(dlg, ID_FILES));
    }
}

/// The Name column takes what Size and Priority leave of the list's width (a scroll bar, when
/// there is one, is outside the client area).
unsafe fn fit_columns(lv: HWND) {
    unsafe {
        let mut c: RECT = zeroed();
        GetClientRect(lv, &mut c);
        let rest: i32 = (1..3).map(|i| send(lv, LVM_GETCOLUMNWIDTH, i, 0) as i32).sum();
        let least = scale(90, GetDpiForWindow(lv).max(96));
        send(lv, LVM_SETCOLUMNWIDTH, 0, (c.right - rest).max(least) as isize);
    }
}

/// A tooltip with the whole name and comment over the values that show "..." for part of
/// theirs (a torrent's comment is often a paragraph). Run once the texts are fitted.
unsafe fn tips(dlg: HWND, st: &mut State) {
    unsafe {
        let mut tip: HWND = null_mut();
        for (id, full) in [(ID_T_NAME, &st.name), (ID_T_COMMENT, &st.comment)] {
            let h = item(dlg, id);
            let shown = wide(&window_text(h));
            if shown.len() <= 1 {
                continue;
            }
            // the width the shown text needs on one line, against the control's
            let dc = GetDC(h);
            let old = SelectObject(dc, send(h, WM_GETFONT, 0, 0) as HFONT);
            let mut r: RECT = zeroed();
            let flags = DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX;
            DrawTextW(dc, shown.as_ptr(), shown.len() as i32 - 1, &mut r, flags);
            SelectObject(dc, old);
            ReleaseDC(h, dc);
            let mut own: RECT = zeroed();
            GetClientRect(h, &mut own);
            if r.right <= own.right {
                continue;
            }
            if tip.is_null() {
                tip = CreateWindowExW(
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
                if tip.is_null() {
                    return;
                }
                crate::theme::theme_control(tip, crate::theme::Kind::Explorer);
                // a long comment wraps rather than running off the screen
                send(tip, TTM_SETMAXTIPWIDTH, 0, dlu(dlg, 240) as LPARAM);
            }
            // the tooltip copies the text, with its line breaks
            let mut w = wide(full);
            let mut ti: TTTOOLINFOW = zeroed();
            ti.cbSize = size_of::<TTTOOLINFOW>() as u32;
            ti.uFlags = TTF_IDISHWND | TTF_SUBCLASS;
            ti.hwnd = dlg;
            ti.uId = h as usize;
            ti.lpszText = w.as_mut_ptr();
            send(tip, TTM_ADDTOOLW, 0, &ti as *const _ as LPARAM);
        }
        st.tip = tip;
    }
}

/// A filter pins matching folders open, so there is no expander to show.
pub fn folder_arrow(tree: &FileTree, row: usize) -> Option<bool> {
    if tree.filter().is_on() { None } else { tree.row(row)?.folder }
}

#[derive(PartialEq)]
pub enum TreePart {
    Check,
    Expander,
    Row,
}

/// Shared by Add and Files. Keep the list's own hit test for its state and shell
/// images and include the arrow immediately before them in the folder target.
pub unsafe fn tree_hit(ia: &NMITEMACTIVATE) -> Option<(usize, TreePart)> {
    unsafe {
        let lv = ia.hdr.hwndFrom;
        let mut hit: LVHITTESTINFO = zeroed();
        hit.pt = ia.ptAction;
        if send(lv, LVM_SUBITEMHITTEST, 0, &mut hit as *mut _ as LPARAM) < 0 {
            return None;
        }
        let row = usize::try_from(hit.iItem).ok()?;
        let part = if hit.iSubItem != 0 {
            TreePart::Row
        } else if hit.flags & LVHT_ONITEMSTATEICON != 0 {
            TreePart::Check
        } else if hit.flags & LVHT_ONITEMICON != 0
            || controls::tree_arrow_rect(lv, row).is_some_and(|r| (r.left..r.right).contains(&hit.pt.x))
        {
            TreePart::Expander
        } else {
            TreePart::Row
        };
        Some((row, part))
    }
}

/// The shell's small icons for a folder tree's rows (this dialog's list and the main window's
/// Files tab): closed and open folders, and one icon per file extension, looked up as rows are
/// drawn. They index the shell's system image list, shared by every list that shows them
/// (`LVS_SHAREIMAGELISTS`), so it is never destroyed.
pub(crate) struct ShellIcons {
    /// The system image list; 0 when the shell gave none.
    list: usize,
    /// Closed and open folder.
    folders: (i32, i32),
    /// The icon index per lower-case extension.
    by_ext: HashMap<String, i32>,
}

impl Default for ShellIcons {
    fn default() -> Self {
        ShellIcons { list: 0, folders: (-1, -1), by_ext: HashMap::new() }
    }
}

impl ShellIcons {
    pub(crate) unsafe fn load() -> ShellIcons {
        // Production loads the system image list on one UI thread. In parallel
        // window tests simultaneous first SHGetFileInfoW calls can return a null list.
        #[cfg(test)]
        let _guard = {
            static LOAD: std::sync::Mutex<()> = std::sync::Mutex::new(());
            LOAD.lock().unwrap()
        };
        unsafe {
            let (list, closed) = shell_icon("folder", FILE_ATTRIBUTE_DIRECTORY, 0);
            let (_, open) = shell_icon("folder", FILE_ATTRIBUTE_DIRECTORY, SHGFI_OPENICON);
            ShellIcons { list, folders: (closed, open), by_ext: HashMap::new() }
        }
    }

    /// Gives report list view `lv` the icons (`on`) or takes them away (its rows then have no
    /// room for one). The list must have `LVS_SHAREIMAGELISTS`.
    pub(crate) unsafe fn set_on(&self, lv: HWND, on: bool) {
        if self.list == 0 {
            return;
        }
        unsafe { crate::controls::set_small_images(lv, if on { self.list as LPARAM } else { 0 }) }
    }

    /// A tree row's icon: a folder open or closed (`folder` as a tree row's), or the
    /// file's by the extension of `name`.
    pub(crate) fn row(&mut self, folder: Option<bool>, name: &str) -> i32 {
        match folder {
            Some(true) => self.folders.1,
            Some(false) => self.folders.0,
            None => {
                let ext = name.rsplit_once('.').map_or(String::new(), |(_, e)| e.to_lowercase());
                *self.by_ext.entry(ext).or_insert_with_key(|ext| unsafe {
                    shell_icon(&format!("file.{ext}"), FILE_ATTRIBUTE_NORMAL, 0).1
                })
            }
        }
    }
}

/// The shell's small icon for a file name with `attrs`: (system image list, index).
unsafe fn shell_icon(name: &str, attrs: u32, extra: u32) -> (usize, i32) {
    let w = wide(name);
    unsafe {
        let mut sfi: SHFILEINFOW = zeroed();
        let list = SHGetFileInfoW(
            w.as_ptr(),
            attrs,
            &mut sfi,
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_SYSICONINDEX | SHGFI_SMALLICON | SHGFI_USEFILEATTRIBUTES | extra,
        );
        (list, if list == 0 { -1 } else { sfi.iIcon })
    }
}

unsafe fn remove_checks(lv: HWND, checks: &mut HIMAGELIST) {
    unsafe {
        if *checks != 0 {
            send(lv, LVM_SETIMAGELIST, LVSIL_STATE as usize, 0);
            ImageList_Destroy(std::mem::take(checks));
        }
    }
}

/// Both Add dialogs use LVS_SHAREIMAGELISTS. Replace the old images only
/// after the new list is ready, and keep ownership of the installed list.
unsafe fn update_checks(lv: HWND, checks: &mut HIMAGELIST, dpi: u32) {
    unsafe {
        let next = check_images_for_dpi(lv, dpi.max(96));
        if next != 0 {
            send(lv, LVM_SETIMAGELIST, LVSIL_STATE as usize, next);
            if *checks != 0 {
                ImageList_Destroy(*checks);
            }
            *checks = next;
        }
    }
}

/// State images 1..=3: unchecked, checked and mixed check boxes, themed, at the list's DPI.
unsafe fn check_images_for_dpi(lv: HWND, dpi: u32) -> HIMAGELIST {
    unsafe {
        let (cx, cy) = (scale(16, dpi), scale(16, dpi));
        let box_ = scale(13, dpi);
        let list = ImageList_Create(cx, cy, ILC_COLOR24 | ILC_MASK, 3, 0);
        let screen = GetDC(null_mut());
        let dc = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, cx * 3, cy);
        ReleaseDC(null_mut(), screen);
        let old = SelectObject(dc, bmp);
        let all = RECT { left: 0, top: 0, right: cx * 3, bottom: cy };
        FillRect(dc, &all, crate::theme::brush(crate::theme::Brush::Window));
        let theme = OpenThemeDataForDpi(lv, w!("BUTTON"), dpi);
        let states = [CBS_UNCHECKEDNORMAL, CBS_CHECKEDNORMAL, CBS_MIXEDNORMAL];
        let classic = [DFCS_BUTTONCHECK, DFCS_BUTTONCHECK | DFCS_CHECKED, DFCS_BUTTON3STATE | DFCS_CHECKED];
        for i in 0..3 {
            let (x, y) = (i as i32 * cx + (cx - box_) / 2, (cy - box_) / 2);
            let mut rc = RECT { left: x, top: y, right: x + box_, bottom: y + box_ };
            if theme == 0 {
                DrawFrameControl(dc, &mut rc, DFC_BUTTON, classic[i]);
            } else {
                DrawThemeBackground(theme, dc, BP_CHECKBOX, states[i], &rc, null());
            }
        }
        if theme != 0 {
            CloseThemeData(theme);
        }
        SelectObject(dc, old);
        ImageList_AddMasked(list, bmp, crate::theme::sys().window);
        DeleteObject(bmp);
        DeleteDC(dc);
        list
    }
}

unsafe fn command(dlg: HWND, st: &mut State, id: u16, code: u32) -> bool {
    unsafe {
        match id {
            ID_BROWSE => {
                if let Some(p) = crate::create::pick_folder(dlg, tr!(AddPickFolder)) {
                    set_text(item(dlg, ID_SAVE), &p);
                    update_size(dlg, st);
                }
            }
            ID_SAVE if code == CBN_SELCHANGE => {
                // the edit still shows the old text while this is sent
                let combo = item(dlg, ID_SAVE);
                let i = send(combo, CB_GETCURSEL, 0, 0);
                if i >= 0 {
                    let len = send(combo, CB_GETLBTEXTLEN, i as usize, 0).max(0) as usize;
                    let mut buf = vec![0u16; len + 1];
                    send(combo, CB_GETLBTEXT, i as usize, buf.as_mut_ptr() as LPARAM);
                    set_text(combo, &from_wide(&buf));
                }
                update_size(dlg, st);
            }
            ID_SAVE if code == CBN_EDITCHANGE => update_size(dlg, st),
            ID_EXPAND | ID_COLLAPSE => {
                if st.tree.set_all_expanded(id == ID_EXPAND) {
                    reshaped(dlg, st, 0);
                }
            }
            ID_ALL | ID_NONE => {
                // the shown files only while the filter is on
                st.tree.set_all(id == ID_ALL);
                changed(dlg, st);
            }
            ID_FILTER if code == EN_CHANGE => filter_changed(dlg, st),
            ID_FILTER_CLEAR => {
                // the focus leaves the × before it hides
                SetFocus(item(dlg, ID_FILES));
                set_text(item(dlg, ID_FILTER), "");
                // (its `EN_CHANGE` comes while the state is in use)
                filter_changed(dlg, st);
            }
            // Enter in the filter goes to the list it narrowed
            _ if id == IDOK as u16 && GetFocus() == item(dlg, ID_FILTER) => {
                SetFocus(item(dlg, ID_FILES));
            }
            // Escape in the filter empties it; once empty, it closes the dialog
            _ if id == IDCANCEL as u16
                && GetFocus() == item(dlg, ID_FILTER)
                && !window_text(item(dlg, ID_FILTER)).is_empty() =>
            {
                set_text(item(dlg, ID_FILTER), "");
                filter_changed(dlg, st);
            }
            _ if id == IDOK as u16 => {
                if let Some(c) = collect(dlg, st) {
                    st.choice = Some(c);
                    st.again = st.setup.draft.is_none() && checked(dlg, ID_AGAIN);
                    EndDialog(dlg, IDOK as isize);
                }
            }
            _ if id == IDCANCEL as u16 => {
                EndDialog(dlg, IDCANCEL as isize);
            }
            _ => return false,
        }
        true
    }
}

/// Reads the fields; `None` after telling the user what is wrong.
unsafe fn collect(dlg: HWND, st: &State) -> Option<AddChoice> {
    unsafe {
        let folder = if st.setup.draft.is_some() || crate::remote_ui::is_remote() {
            add::draft_folder
        } else {
            add::save_folder
        };
        let save_path = match folder(&window_text(item(dlg, ID_SAVE))) {
            Ok(dir) => dir,
            Err(e) => {
                dialogs::error(dlg, &e);
                SetFocus(item(dlg, ID_SAVE));
                return None;
            }
        };
        let name = window_text(item(dlg, ID_NAME)).trim().to_owned();
        Some(AddChoice {
            save_path,
            name: (!name.is_empty() && name != st.name).then_some(name),
            file_priorities: st.tree.file_priorities(),
            start: checked(dlg, ID_START),
            skip_hash_check: !st.setup.in_session && checked(dlg, ID_SKIP),
            top_of_queue: checked(dlg, ID_TOP),
            label: window_text(item(dlg, ID_LABEL)).trim().to_owned(),
            sequential: checked(dlg, ID_SEQUENTIAL),
            first_last: checked(dlg, ID_FIRST_LAST),
        })
    }
}

/// "Size: 1.20 GB of 3.40 GB selected (disk space: 120 GB free)".
unsafe fn update_size(dlg: HWND, st: &State) {
    unsafe {
        let (sel, all) = st.tree.sizes();
        let mut text = add::size_text(sel, all);
        if let Some(free) = free_space(&window_text(item(dlg, ID_SAVE))) {
            text.push(' ');
            text.push_str(&tr!(AddDiskSpace, free = fmt::size(free)));
        }
        set_text(item(dlg, ID_T_SIZE), &text);
        // OK downloads a file the fake download check flagged: it says so (D93)
        if let Some(w) = st.warning.as_ref().filter(|_| st.setup.draft.is_none()) {
            let anyway = w.downloads_flagged(&st.tree.file_priorities());
            set_text(item(dlg, IDOK as u16), if anyway { tr!(FcDownloadAnyway) } else { tr!(BtnOk) });
        }
    }
}

/// Free bytes on the volume of `dir` (or of its nearest existing parent).
fn free_space(dir: &str) -> Option<u64> {
    // A server path can name a different local volume or a network share.
    if crate::remote_ui::is_remote() {
        return None;
    }
    let mut p = std::path::Path::new(dir.trim());
    loop {
        if p.as_os_str().is_empty() {
            return None;
        }
        if p.is_dir() {
            let w = wide(&p.to_string_lossy());
            let mut free = 0u64;
            let ok = unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut free, null_mut(), null_mut()) } != 0;
            return ok.then_some(free);
        }
        p = p.parent()?;
    }
}

/// A header click, or a priority edit while sorting by Priority. The virtual list
/// remembers row numbers, so follow the selected nodes, focus and Shift anchor.
unsafe fn reorder(lv: HWND, tree: &mut FileTree, column: Option<usize>) {
    unsafe {
        let selected = controls::selected(lv);
        let mut nodes: Vec<_> = selected.iter().filter_map(|&r| tree.row_node(r)).collect();
        let focus = controls::focused(lv).and_then(|r| tree.row_node(r));
        let mark = tree.row_node(send(lv, LVM_GETSELECTIONMARK, 0, 0) as usize);
        nodes.extend(focus);
        nodes.extend(mark);
        if let Some(col) = column {
            let sort = tree.toggle_add_sort(col);
            controls::set_sort_arrow(lv, 3, sort.map(|s| s.0), sort.is_some_and(|s| s.1));
        } else if !tree.resort_add_priority() {
            return;
        }
        // Sorting never hides a node. Map all three sets of IDs in one pass.
        if !nodes.is_empty() {
            let mut rows = tree.rows_of_nodes(&nodes);
            let anchor = mark.and_then(|_| rows.pop());
            let focused = focus.and_then(|_| rows.pop());
            rows.sort_unstable();
            if rows != selected {
                controls::set_state(lv, None, false, false);
                for &row in &rows {
                    controls::set_state(lv, Some(row), true, false);
                }
            }
            if let Some(row) = focused {
                controls::set_state(lv, Some(row), rows.binary_search(&row).is_ok(), true);
                send(lv, LVM_ENSUREVISIBLE, row, 0);
            }
            if let Some(row) = anchor {
                send(lv, LVM_SETSELECTIONMARK, 0, row as LPARAM);
            }
        }
    }
}

/// After check or priority changes: repaint the rows and the size.
unsafe fn changed(dlg: HWND, st: &mut State) {
    unsafe {
        let lv = item(dlg, ID_FILES);
        if matches!(st.tree.add_sort(), Some((2, _))) {
            reorder(lv, &mut st.tree, None);
        }
        InvalidateRect(lv, null(), 0);
        update_size(dlg, st);
    }
}

/// After a folder opened or closed: new row count, the folder's row selected and focused.
unsafe fn reshaped(dlg: HWND, st: &State, row: usize) {
    unsafe {
        let lv = item(dlg, ID_FILES);
        controls::set_count(lv, st.tree.len());
        controls::set_state(lv, None, false, false);
        controls::set_state(lv, Some(row), true, true);
        send(lv, LVM_ENSUREVISIBLE, row, 0);
        // a scroll bar may have come or gone
        fit_columns(lv);
        InvalidateRect(lv, null(), 0);
    }
}

/// The filter's text changed: the list shows the matching files and their folders, the count
/// and the × show while it filters. The selection is by row, so it starts again at the top.
unsafe fn filter_changed(dlg: HWND, st: &mut State) {
    unsafe {
        let text = window_text(item(dlg, ID_FILTER));
        if st.tree.set_filter(&text) {
            let lv = item(dlg, ID_FILES);
            controls::set_count(lv, st.tree.len());
            controls::set_state(lv, None, false, false);
            if !st.tree.is_empty() {
                controls::set_state(lv, Some(0), false, true);
                send(lv, LVM_ENSUREVISIBLE, 0, 0);
            }
            fit_columns(lv);
            InvalidateRect(lv, null(), 0);
        }
        let on = st.tree.filter().is_on();
        let count = if on {
            tr!(
                FilesFilterCount,
                shown = fmt::count(st.tree.shown_files()),
                total = fmt::count(st.tree.num_files())
            )
        } else {
            String::new()
        };
        set_text(item(dlg, ID_FILTER_COUNT), &count);
        let show = if on { SW_SHOWNA } else { SW_HIDE };
        ShowWindow(item(dlg, ID_FILTER_CLEAR), show);
        ShowWindow(item(dlg, ID_FILTER_COUNT), show);
    }
}

unsafe fn notify(dlg: HWND, st: &mut State, nm: *mut NMHDR) {
    unsafe {
        let lv = item(dlg, ID_FILES);
        let code = (*nm).code;
        match code {
            LVN_COLUMNCLICK => {
                let col = (*(nm as *const NMLISTVIEW)).iSubItem;
                reorder(lv, &mut st.tree, Some(col as usize));
                InvalidateRect(lv, null(), 0);
            }
            LVN_GETDISPINFOW => {
                let di = &mut *(nm as *mut NMLVDISPINFOW);
                display(st, &mut di.item);
            }
            NM_RETURN => {
                if let Some(row) = controls::focused(lv) {
                    if st.tree.toggle_expanded(row) {
                        reshaped(dlg, st, row);
                    }
                }
            }
            LVN_KEYDOWN => {
                let kd = &*(nm as *const NMLVKEYDOWN);
                if kd.wVKey == b'F' as u16 && GetKeyState(VK_CONTROL as i32) < 0 {
                    // Ctrl+F: to the filter, its text selected to type over
                    let filter = item(dlg, ID_FILTER);
                    SetFocus(filter);
                    send(filter, EM_SETSEL, 0, -1);
                    return;
                }
                let Some(row) = controls::focused(lv) else { return };
                match kd.wVKey {
                    VK_SPACE => {
                        let mut rows = controls::selected(lv);
                        if rows.is_empty() {
                            rows.push(row);
                        }
                        st.tree.toggle_checks(&rows);
                        changed(dlg, st);
                    }
                    VK_RIGHT | VK_ADD => {
                        if st.tree.set_expanded(row, Some(true)) {
                            reshaped(dlg, st, row);
                        }
                    }
                    VK_LEFT | VK_SUBTRACT => {
                        if st.tree.set_expanded(row, Some(false)) {
                            reshaped(dlg, st, row);
                        } else if let Some(parent) = st.tree.parent_row(row).filter(|_| kd.wVKey == VK_LEFT) {
                            controls::set_state(lv, None, false, false);
                            controls::set_state(lv, Some(parent), true, true);
                            send(lv, LVM_ENSUREVISIBLE, parent, 0);
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

/// One cell for the list view.
unsafe fn display(st: &mut State, it: &mut windows_sys::Win32::UI::Controls::LVITEMW) {
    let Some(row) = st.tree.row(it.iItem.max(0) as usize) else { return };
    let (depth, folder, check, file_name) = (row.depth, row.folder, row.check, row.name.to_owned());
    if it.mask & LVIF_TEXT != 0 {
        let text = match it.iSubItem {
            0 => row.name.to_owned(),
            1 => fmt::size(row.size),
            _ => row.priority.map_or(tr!(AddMixed), priority_text).to_owned(),
        };
        unsafe { copy_to(it.pszText, it.cchTextMax, &text) };
    }
    if it.iSubItem == 0 {
        if it.mask & LVIF_INDENT != 0 {
            it.iIndent = depth as i32 + 1; // leave a slot for the arrow
        }
        if it.mask & LVIF_IMAGE != 0 {
            it.iImage = st.icons.row(folder, &file_name);
        }
        if it.mask & LVIF_STATE != 0 {
            let image = match check {
                Check::Off => 1,
                Check::On => 2,
                Check::Mixed => 3,
            };
            it.state = (it.state & !LVIS_STATEIMAGEMASK) | (image << 12);
            it.stateMask |= LVIS_STATEIMAGEMASK;
        }
    }
}

/// Right-click on the files: priorities and check / uncheck for the selected rows.
unsafe fn context_menu(dlg: HWND, st: &mut State, lp: LPARAM) {
    unsafe {
        let lv = item(dlg, ID_FILES);
        let rows = controls::selected(lv);
        if rows.is_empty() {
            return;
        }
        let mut p = POINT { x: 0, y: 0 };
        if lp == -1 {
            // the menu key: under the focused row
            let mut rc: RECT = zeroed();
            GetWindowRect(lv, &mut rc);
            let cell = controls::cell_rect(lv, controls::focused(lv).unwrap_or(rows[0]), 0);
            p = POINT { x: rc.left + cell.left, y: rc.top + cell.bottom };
        } else if lp != 0 {
            (p.x, p.y) = point_from_lparam(lp);
        } else {
            GetCursorPos(&mut p);
        }
        let menu = CreatePopupMenu();
        for (i, (text, _)) in PRIORITIES.iter().enumerate() {
            let w = wide(lang::text(*text));
            AppendMenuW(menu, MF_STRING, MENU_PRIO + i, w.as_ptr());
        }
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, MENU_CHECK, wide(tr!(MenuCheck)).as_ptr());
        AppendMenuW(menu, MF_STRING, MENU_UNCHECK, wide(tr!(MenuUncheck)).as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, MENU_EXPAND, wide(tr!(AddExpandAll)).as_ptr());
        AppendMenuW(menu, MF_STRING, MENU_COLLAPSE, wide(tr!(AddCollapseAll)).as_ptr());
        let item_icon = |id: u16| match id as usize {
            MENU_CHECK => Some(UiIcon::SelectAll),
            MENU_UNCHECK => Some(UiIcon::ClearSelection),
            MENU_EXPAND => Some(UiIcon::QueueDown),
            MENU_COLLAPSE => Some(UiIcon::QueueUp),
            id => id.checked_sub(MENU_PRIO).and_then(|i| PRIORITY_ICONS.get(i).copied()),
        };
        crate::icons::menu_icons(menu, GetDpiForWindow(dlg), &item_icon);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | rtl(TPM_LAYOUTRTL),
            p.x,
            p.y,
            0,
            dlg,
            null(),
        ) as usize;
        DestroyMenu(menu);
        match cmd {
            MENU_EXPAND | MENU_COLLAPSE => {
                if st.tree.set_all_expanded(cmd == MENU_EXPAND) {
                    reshaped(dlg, st, 0);
                }
                return;
            }
            MENU_CHECK | MENU_UNCHECK => st.tree.set_checks(&rows, cmd == MENU_CHECK),
            c if (MENU_PRIO..MENU_PRIO + PRIORITIES.len()).contains(&c) => {
                st.tree.set_priority(&rows, PRIORITIES[c - MENU_PRIO].1);
            }
            _ => return,
        }
        changed(dlg, st);
    }
}

#[cfg(test)]
mod tests {
    //! The dialog built from its template, hidden and modeless, driven through its messages
    //! and the list view's own keyboard handling.

    use rookparcel_frontend::options::{GuiOptions, Options};
    use windows_sys::Win32::UI::Controls::{
        EM_GETCUEBANNER, ICC_LISTVIEW_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx, LVITEMW,
        LVM_GETITEMCOUNT, LVM_GETITEMTEXTW, TTM_GETTOOLCOUNT,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardState, SetKeyboardState};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CB_GETCOUNT, CreateDialogIndirectParamW, DestroyWindow, GWL_STYLE, GetWindowLongPtrW, IsWindow,
        SWP_NOSIZE, SendMessageW, WM_CHAR, WM_KEYDOWN, WS_THICKFRAME,
    };

    use super::*;

    /// A multi-file torrent: `name/` with the given (path, size) files and a comment.
    pub(super) fn torrent(name: &str, files: &[(&str, u64)], comment: &str) -> Vec<u8> {
        let total: u64 = files.iter().map(|f| f.1).sum();
        let pieces = total.div_ceil(16384).max(1);
        let mut b =
            format!("d7:comment{}:{comment}13:creation datei1700000000e4:infod5:filesl", comment.len())
                .into_bytes();
        for (path, size) in files {
            b.extend(format!("d6:lengthi{size}e4:pathl").as_bytes());
            for part in path.split('/') {
                b.extend(format!("{}:{part}", part.len()).as_bytes());
            }
            b.extend(b"ee");
        }
        b.extend(
            format!("e4:name{}:{name}12:piece lengthi16384e6:pieces{}:", name.len(), pieces * 20).as_bytes(),
        );
        b.extend(std::iter::repeat_n(b'a', pieces as usize * 20));
        b.extend(b"ee");
        b
    }

    struct Fixture {
        dlg: HWND,
        st: Box<State>,
    }

    impl Fixture {
        fn new(files: &[(&str, u64)], setup: Setup) -> Fixture {
            Fixture::with_comment(files, setup, "a comment")
        }

        fn with_comment(files: &[(&str, u64)], setup: Setup, comment: &str) -> Fixture {
            unsafe {
                let icc = INITCOMMONCONTROLSEX {
                    dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
                    dwICC: ICC_LISTVIEW_CLASSES,
                };
                InitCommonControlsEx(&icc);
            }
            let ti = TorrentInfo::from_bytes(&torrent("Pack", files, comment)).expect("test torrent");
            let mut st = Box::new(State::new(&ti, setup));
            let template = template(None, &st);
            let dlg = unsafe {
                CreateDialogIndirectParamW(
                    GetModuleHandleW(null()),
                    template.as_ptr() as *const DLGTEMPLATE,
                    null_mut(),
                    Some(proc_),
                    &mut *st as *mut State as LPARAM,
                )
            };
            assert!(!dlg.is_null(), "the template does not load");
            Fixture { dlg, st }
        }

        fn lv(&self) -> HWND {
            unsafe { item(self.dlg, ID_FILES) }
        }

        fn header(&self, col: i32) {
            unsafe {
                let mut nm: NMLISTVIEW = zeroed();
                nm.hdr = NMHDR { hwndFrom: self.lv(), idFrom: ID_FILES as usize, code: LVN_COLUMNCLICK };
                nm.iSubItem = col;
                send(self.dlg, WM_NOTIFY, ID_FILES as usize, &nm as *const _ as LPARAM);
            }
        }

        fn click(&self, id: u16) {
            unsafe { SendMessageW(self.dlg, WM_COMMAND, id as usize, 0) };
        }

        fn text(&self, id: u16) -> String {
            unsafe { window_text(item(self.dlg, id)) }
        }

        fn rows(&self) -> usize {
            unsafe { send(self.lv(), LVM_GETITEMCOUNT, 0, 0) as usize }
        }

        fn cell(&self, row: usize, sub: i32) -> String {
            let mut buf = [0u16; 260];
            unsafe {
                let mut it: LVITEMW = zeroed();
                it.iSubItem = sub;
                it.pszText = buf.as_mut_ptr();
                it.cchTextMax = buf.len() as i32;
                send(self.lv(), LVM_GETITEMTEXTW, row, &mut it as *mut _ as LPARAM);
            }
            from_wide(&buf)
        }

        /// Selects and focuses `rows` (the first focused), as the user would.
        fn select(&self, rows: &[usize]) {
            unsafe {
                controls::set_state(self.lv(), None, false, false);
                for (i, &r) in rows.iter().enumerate() {
                    controls::set_state(self.lv(), Some(r), true, i == 0);
                }
            }
        }

        /// A key pressed in the list view (it notifies the dialog with `LVN_KEYDOWN`).
        fn key(&self, vk: u16) {
            unsafe { SendMessageW(self.lv(), WM_KEYDOWN, vk as usize, 0) };
        }

        /// A letter typed in the list view (its type-ahead asks the dialog for the row).
        fn char(&self, c: char) {
            unsafe { SendMessageW(self.lv(), WM_CHAR, c as usize, 0) };
        }

        fn focus(&self) -> Option<usize> {
            unsafe { controls::focused(self.lv()) }
        }

        /// Text typed in the filter box (it notifies the dialog with `EN_CHANGE`).
        fn filter(&self, text: &str) {
            unsafe { set_text(item(self.dlg, ID_FILTER), text) };
        }

        fn prios(&self) -> Vec<u8> {
            self.st.tree.file_priorities().iter().map(|p| p.0).collect()
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            unsafe { DestroyWindow(self.dlg) };
        }
    }

    const FILES: [(&str, u64); 4] =
        [("readme.txt", 100), ("cd1/a.bin", 20_000), ("cd1/b.bin", 30_000), ("cd2/c.bin", 40_000)];

    pub(super) fn setup() -> Setup {
        Setup {
            save_dirs: vec![r"C:\Downloads".into(), r"D:\Recent".into()],
            labels: vec!["Linux".into(), "Music".into()],
            start: true,
            in_session: false,
            window: None,
            // Preferences' "Do not download files named" off (D74)
            exclude: String::new(),
            fake_check: false,
            add_collapsed: false,
            draft: None,
        }
    }

    /// No two shown controls overlap (the size line ran a unit into Select All / None), group
    /// boxes aside.
    #[test]
    fn no_controls_overlap() {
        use windows_sys::Win32::Graphics::Gdi::IntersectRect;
        use windows_sys::Win32::UI::WindowsAndMessaging::{GW_CHILD, GW_HWNDNEXT, GetDlgCtrlID, GetWindow};
        let f = Fixture::new(&FILES, setup());
        unsafe {
            let mut shown = Vec::new();
            let mut h = GetWindow(f.dlg, GW_CHILD);
            while !h.is_null() {
                let style = GetWindowLongPtrW(h, GWL_STYLE) as u32;
                let group = style & 0xf == BS_GROUPBOX as u32
                    && crate::util::class_name(h).eq_ignore_ascii_case("button");
                // its own visible style: the test's dialog itself is never shown
                if style & WS_VISIBLE != 0 && !group {
                    shown.push((GetDlgCtrlID(h), rect_in(f.dlg, h)));
                }
                h = GetWindow(h, GW_HWNDNEXT);
            }
            assert!(shown.len() > 20, "{} controls", shown.len());
            for (i, (a, ra)) in shown.iter().enumerate() {
                for (b, rb) in &shown[i + 1..] {
                    let mut x: RECT = zeroed();
                    assert!(IntersectRect(&mut x, ra, rb) == 0, "{a} and {b} overlap");
                }
            }
        }
    }

    /// A remembered size larger than the screen opens cut to the screen; closed at that size it
    /// stays remembered (for a larger screen), resized it is the new size.
    #[test]
    fn a_remembered_size_larger_than_the_screen_is_kept() {
        let big = Some((20_000, 20_000));
        let mut f = Fixture::new(&FILES, Setup { window: big, ..setup() });
        let (cut, dpi) = unsafe {
            let mut r: RECT = zeroed();
            GetWindowRect(f.dlg, &mut r);
            ((r.right - r.left, r.bottom - r.top), GetDpiForWindow(f.dlg).max(96))
        };
        assert!(cut.0 < 20_000 && cut.1 < 20_000, "{cut:?}");
        let dlg = f.dlg;
        unsafe { DestroyWindow(dlg) };
        assert_eq!(f.st.window, (20_000, 20_000));
        let mut g = Fixture::new(&FILES, Setup { window: big, ..setup() });
        unsafe {
            let keep = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
            SetWindowPos(g.dlg, null_mut(), 0, 0, cut.0 - 10, cut.1 - 10, keep);
            DestroyWindow(g.dlg);
        }
        assert_eq!(g.st.window, (unscale(cut.0 - 10, dpi), unscale(cut.1 - 10, dpi)));
        // the fixtures' own drop destroys no other window
        f.dlg = null_mut();
        g.dlg = null_mut();
    }

    #[test]
    fn shows_the_torrent_and_its_files() {
        let f = Fixture::new(&FILES, setup());
        let dlg = f.dlg;
        unsafe {
            let ids = [
                ID_SAVE,
                ID_BROWSE,
                ID_NAME,
                ID_SKIP,
                ID_START,
                ID_TOP,
                ID_LABEL,
                ID_ALL,
                ID_NONE,
                ID_AGAIN,
                ID_EXPAND,
                ID_COLLAPSE,
            ];
            for id in ids {
                assert!(!item(dlg, id).is_null(), "control {id}");
            }
            assert_eq!(send(item(dlg, ID_SAVE), CB_GETCOUNT, 0, 0), 2);
            assert_eq!(send(item(dlg, ID_LABEL), CB_GETCOUNT, 0, 0), 2);
            assert!(checked(dlg, ID_START) && !checked(dlg, ID_SKIP) && !checked(dlg, ID_TOP));
            // the download order is off on every add
            assert!(!checked(dlg, ID_SEQUENTIAL) && !checked(dlg, ID_FIRST_LAST));
            // the options inside the Save In box, above the contents
            let at = |id: u16| rect_in(dlg, item(dlg, id));
            let (save_box, contents) = (at(ID_BOX_SAVE), at(ID_BOX_CONTENTS));
            for id in [ID_SKIP, ID_START, ID_TOP, ID_SEQUENTIAL, ID_FIRST_LAST] {
                let r = at(id);
                assert!(r.top > at(ID_NAME).bottom && r.bottom < save_box.bottom, "{id}");
                assert!(r.left > save_box.left && r.right < save_box.right, "{id}");
            }
            assert!(save_box.bottom < contents.top);
            let (seq, fl) = (at(ID_SEQUENTIAL), at(ID_FIRST_LAST));
            assert!(seq.top > at(ID_START).bottom && seq.right <= fl.left && seq.top == fl.top);
        }
        assert_eq!(f.text(ID_SAVE), r"C:\Downloads");
        assert_eq!(f.text(ID_NAME), "Pack");
        assert_eq!(f.text(ID_T_NAME), "Pack");
        assert_eq!(f.text(ID_T_COMMENT), "a comment");
        assert!(f.text(ID_T_DATE).starts_with("2023-11-1"), "{}", f.text(ID_T_DATE));
        assert!(f.text(ID_T_SIZE).starts_with("88.0 kB (disk space: "), "{}", f.text(ID_T_SIZE));
        // readme.txt, cd1, a.bin, b.bin, cd2, c.bin
        assert_eq!(f.rows(), 6);
        assert_eq!(f.cell(1, 0), "cd1");
        assert_eq!(f.cell(1, 1), "48.8 kB");
        assert_eq!(f.cell(2, 0), "a.bin");
        assert_eq!(f.cell(2, 2), "Normal");
    }

    #[test]
    fn a_long_comment_stays_in_its_box_with_a_tooltip() {
        let short = Fixture::new(&FILES, setup());
        assert!(short.st.tip.is_null(), "a comment that fits needs no tooltip");
        let comment = "Comment: CachyOS ISO - Edition: Desktop, Version: 260809, Note: Torrent Created on a \
                       build box with a long comment\nand a second line";
        let f = Fixture::with_comment(&FILES, setup(), comment);
        unsafe {
            // never widened past the contents box: it ends where the list does
            let (mut value, mut list) = (zeroed::<RECT>(), zeroed::<RECT>());
            GetWindowRect(item(f.dlg, ID_T_COMMENT), &mut value);
            GetWindowRect(item(f.dlg, ID_FILES), &mut list);
            assert!(
                value.right <= list.right,
                "the value ends at {}, the list at {}",
                value.right,
                list.right
            );
            assert!(!f.st.tip.is_null(), "the whole comment is in a tooltip");
            assert_eq!(send(f.st.tip, TTM_GETTOOLCOUNT, 0, 0), 1);
        }
        assert_eq!(f.text(ID_T_COMMENT), comment.replace('\n', " "));
    }

    #[test]
    fn the_list_and_the_buttons_follow_the_window_size() {
        let f = Fixture::new(&FILES, setup());
        let dlg = f.dlg;
        unsafe {
            assert_ne!(GetWindowLongPtrW(dlg, GWL_STYLE) as u32 & WS_THICKFRAME, 0, "a sizing border");
            let mut w: RECT = zeroed();
            GetWindowRect(dlg, &mut w);
            let (cx, cy) = (w.right - w.left, w.bottom - w.top);
            let mut mmi: MINMAXINFO = zeroed();
            SendMessageW(dlg, WM_GETMINMAXINFO, 0, &mut mmi as *mut _ as LPARAM);
            let min = (mmi.ptMinTrackSize.x, mmi.ptMinTrackSize.y);
            assert_eq!(min, (cx, cy), "the template's size is the smallest");
            let at = |id: u16| rect_in(dlg, item(dlg, id));
            let (list, ok, none, save) = (at(ID_FILES), at(IDOK as u16), at(ID_NONE), at(ID_SAVE));
            let (again, box_, drop) = (at(ID_AGAIN), at(ID_BOX_CONTENTS), at(ID_LABEL));
            let (filter, clear, count) = (at(ID_FILTER), at(ID_FILTER_CLEAR), at(ID_FILTER_COUNT));
            // the filter row over the list, inside the contents box
            assert!(filter.bottom < list.top && none.bottom < filter.top);
            assert!(filter.right < clear.left && clear.right < count.left && count.right <= list.right);
            assert!(box_.bottom > list.bottom && again.top > box_.bottom);
            let mut dropped: RECT = zeroed();
            send(item(dlg, ID_LABEL), CB_GETDROPPEDCONTROLRECT, 0, &mut dropped as *mut _ as LPARAM);
            let open_height = dropped.bottom - dropped.top;

            SetWindowPos(
                dlg,
                null_mut(),
                0,
                0,
                cx + 100,
                cy + 80,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
            let l = at(ID_FILES);
            assert_eq!(
                (l.left, l.top, l.right, l.bottom),
                (list.left, list.top, list.right + 100, list.bottom + 80)
            );
            let b = at(ID_BOX_CONTENTS);
            assert_eq!((b.right, b.bottom), (box_.right + 100, box_.bottom + 80));
            let o = at(IDOK as u16);
            assert_eq!((o.left, o.top, o.right - o.left), (ok.left + 100, ok.top + 80, ok.right - ok.left));
            let n = at(ID_NONE);
            assert_eq!((n.left, n.top), (none.left + 100, none.top));
            let s = at(ID_SAVE);
            assert_eq!((s.left, s.right), (save.left, save.right + 100));
            let e = at(ID_FILTER);
            assert_eq!((e.left, e.top, e.right), (filter.left, filter.top, filter.right + 100));
            let x = at(ID_FILTER_CLEAR);
            assert_eq!((x.left, x.top, x.right), (clear.left + 100, clear.top, clear.right + 100));
            let c = at(ID_FILTER_COUNT);
            assert_eq!((c.left, c.right), (count.left + 100, count.right + 100));
            let a = at(ID_AGAIN);
            assert_eq!((a.left, a.top), (again.left, again.top + 80));
            // a grown drop-down still opens as far
            let d = at(ID_LABEL);
            assert_eq!(
                (d.left, d.right, d.bottom - d.top),
                (drop.left, drop.right + 100, drop.bottom - drop.top)
            );
            send(item(dlg, ID_LABEL), CB_GETDROPPEDCONTROLRECT, 0, &mut dropped as *mut _ as LPARAM);
            assert_eq!(dropped.bottom - dropped.top, open_height);
            // the Name column fills what Size and Priority leave
            let lv = item(dlg, ID_FILES);
            let mut c: RECT = zeroed();
            GetClientRect(lv, &mut c);
            let widths: Vec<i32> = (0..3).map(|i| send(lv, LVM_GETCOLUMNWIDTH, i, 0) as i32).collect();
            assert_eq!(widths.iter().sum::<i32>(), c.right, "{widths:?}");
        }
    }

    /// A monitor of another scale: Windows sizes the window and moves the controls between
    /// `WM_GETDPISCALEDSIZE` and `WM_DPICHANGED`; the layout keeps out of it, then takes the
    /// controls from where they were put (laying them out from the old scale's rects jumbled the
    /// dialog's top on the owner's PC). The smallest size scales from the one at open, both ways.
    #[test]
    fn a_rescale_leaves_the_controls_where_windows_puts_them() {
        let f = Fixture::new(&FILES, setup());
        let dlg = f.dlg;
        unsafe {
            let st = &*f.st as *const State;
            let min = (*st).min.get();
            // (the default handling may write the size it suggests)
            let mut suggested = windows_sys::Win32::Foundation::SIZE { cx: 0, cy: 0 };
            let dpi_scaled = |dpi: usize, s: &mut windows_sys::Win32::Foundation::SIZE| {
                SendMessageW(
                    dlg,
                    windows_sys::Win32::UI::WindowsAndMessaging::WM_GETDPISCALEDSIZE,
                    dpi,
                    s as *mut _ as LPARAM,
                )
            };
            dpi_scaled(144, &mut suggested);
            assert_eq!((*st).min.get(), (min.0 * 3 / 2, min.1 * 3 / 2), "the smallest size at 150 %");
            assert!((*st).rescaling.get());
            // Windows' part: the window larger, a control moved (as it scales them)
            let lv = item(dlg, ID_FILES);
            let list = rect_in(dlg, lv);
            let moved =
                (list.left + 7, list.top + 11, list.right - list.left + 13, list.bottom - list.top + 5);
            SetWindowPos(lv, null_mut(), moved.0, moved.1, moved.2, moved.3, SWP_NOZORDER | SWP_NOACTIVATE);
            let mut w: RECT = zeroed();
            GetWindowRect(dlg, &mut w);
            let size = (w.right - w.left + 60, w.bottom - w.top + 40);
            SetWindowPos(dlg, null_mut(), 0, 0, size.0, size.1, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
            let r = rect_in(dlg, lv);
            assert_eq!(
                (r.left, r.top, r.right - r.left),
                (moved.0, moved.1, moved.2),
                "left alone while rescaling"
            );
            GetWindowRect(dlg, &mut w);
            assert_eq!((w.right - w.left, w.bottom - w.top), size, "the smallest size waits too");
            SendMessageW(dlg, crate::dialogs::WM_APP_RESCALED, 0, 0);
            assert!(!(*st).rescaling.get());
            // grown to the smallest size at 150 % (Windows scales by the font, a little less:
            // the controls stopped short of the right edge on the owner's PC), as far as the
            // screen allows, and laid out from where Windows put them
            let (work, _) = crate::dialogs::work_area(dlg);
            let fits = |n: i32, room: i32| n <= room;
            GetWindowRect(dlg, &mut w);
            let now = (w.right - w.left, w.bottom - w.top);
            let min150 = (*st).min.get();
            if fits(min150.0, work.right - work.left) && fits(min150.1, work.bottom - work.top) {
                assert_eq!(now, (size.0.max(min150.0), size.1.max(min150.1)));
            }
            let (dx, dy) = (now.0 - size.0, now.1 - size.1);
            let r = rect_in(dlg, lv);
            assert_eq!(
                (r.left, r.top, r.right - r.left, r.bottom - r.top),
                (moved.0, moved.1, moved.2 + dx, moved.3 + dy)
            );
            let grown = (now.0 + 50, now.1 + 30);
            SetWindowPos(dlg, null_mut(), 0, 0, grown.0, grown.1, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
            // (on a small screen, as CI's, Windows may keep it from growing past the screen)
            GetWindowRect(dlg, &mut w);
            let (gx, gy) = (w.right - w.left - now.0, w.bottom - w.top - now.1);
            let r = rect_in(dlg, lv);
            assert_eq!(
                (r.left, r.top, r.right - r.left, r.bottom - r.top),
                (moved.0, moved.1, moved.2 + dx + gx, moved.3 + dy + gy)
            );
            // back at 100 %: the smallest size is the one at open again, to the pixel
            dpi_scaled(96, &mut suggested);
            assert_eq!((*st).min.get(), min);
        }
    }

    #[test]
    fn the_size_is_remembered() {
        let f = Fixture::new(&FILES, Setup { window: Some((900, 700)), ..setup() });
        let (mut w, mut c) = unsafe { (zeroed::<RECT>(), zeroed::<RECT>()) };
        unsafe {
            GetWindowRect(f.dlg, &mut w);
            let dpi = GetDpiForWindow(f.dlg).max(96);
            assert_eq!((w.right - w.left, w.bottom - w.top), (scale(900, dpi), scale(700, dpi)));
            // the list grew with it
            GetClientRect(item(f.dlg, ID_FILES), &mut c);
            assert!(c.right > scale(600, dpi), "list {} wide", c.right);
        }
        // a size below the template's is lifted to it
        let small = Fixture::new(&FILES, Setup { window: Some((100, 100)), ..setup() });
        unsafe { GetWindowRect(small.dlg, &mut w) };
        assert_eq!((w.right - w.left, w.bottom - w.top), small.st.min.get());

        // what the caller keeps: the size, and the preference after "Don't show this again"
        let mut prefs = Prefs::default();
        remember(&mut prefs, &Shown { choice: None, window: (700, 500), dont_show_again: false });
        assert!(GuiOptions::load(&prefs, "x").show_add_dialog);
        assert_eq!(Setup::new(&GuiOptions::load(&prefs, "x"), &prefs, vec![]).window, Some((700, 500)));
        remember(&mut prefs, &Shown { choice: None, window: (0, 0), dont_show_again: true });
        assert!(!GuiOptions::load(&prefs, "x").show_add_dialog);
        assert_eq!(add::window_size(&prefs), Some((700, 500)), "a zero size is not kept");
    }

    #[test]
    fn ok_notes_dont_show_again() {
        let mut f = Fixture::new(&FILES, setup());
        unsafe { set_check(f.dlg, ID_AGAIN, true) };
        f.click(IDOK as u16);
        assert!(f.st.choice.take().is_some() && f.st.again);
    }

    #[test]
    fn add_headers_sort_without_retargeting_the_selection() {
        use windows_sys::Win32::UI::Controls::{HDF_SORTDOWN, HDF_SORTUP, HDI_FORMAT, HDITEMW, HDM_GETITEMW};
        let files = [("part10", 30), ("part2", 10), ("part3", 40), ("part1", 20)];
        let f = Fixture::new(&files, setup());
        let names = || (0..f.rows()).map(|r| f.cell(r, 0)).collect::<Vec<_>>();
        let arrows = || unsafe {
            let header = controls::header(f.lv());
            [0, 1, 2].map(|i| {
                let mut it: HDITEMW = zeroed();
                it.mask = HDI_FORMAT;
                send(header, HDM_GETITEMW, i, &mut it as *mut _ as LPARAM);
                it.fmt & (HDF_SORTUP | HDF_SORTDOWN)
            })
        };
        f.select(&[0, 3]);
        unsafe { send(f.lv(), LVM_SETSELECTIONMARK, 0, 3) };
        f.header(0);
        assert_eq!(names(), ["part1", "part2", "part3", "part10"]);
        assert_eq!(arrows(), [HDF_SORTUP, 0, 0]);
        assert_eq!(f.focus(), Some(3));
        assert_eq!(unsafe { send(f.lv(), LVM_GETSELECTIONMARK, 0, 0) }, 0);
        f.header(0);
        assert_eq!(names(), ["part10", "part3", "part2", "part1"]);
        assert_eq!(arrows(), [HDF_SORTDOWN, 0, 0]);
        f.header(0);
        assert_eq!(names(), files.map(|(name, _)| name));
        assert_eq!(arrows(), [0; 3]);
        f.header(1);
        assert_eq!(names(), ["part2", "part1", "part10", "part3"]);
        assert_eq!(arrows(), [0, HDF_SORTUP, 0]);
        assert_eq!(f.focus(), Some(2));
        assert_eq!(unsafe { send(f.lv(), LVM_GETSELECTIONMARK, 0, 0) }, 1);
        assert_eq!(unsafe { controls::selected(f.lv()) }, [1, 2]);
        f.key(VK_SPACE);
        assert_eq!(f.prios(), [0, 4, 4, 0]);
        f.header(2);
        assert_eq!(arrows(), [0, 0, HDF_SORTDOWN]);
        assert_eq!(names(), ["part2", "part3", "part10", "part1"]);
        f.key(VK_SPACE);
        assert_eq!(f.prios(), [4; 4]);
        assert_eq!(names(), files.map(|(name, _)| name));
        assert_eq!(f.focus(), Some(0));
        assert_eq!(unsafe { controls::selected(f.lv()) }, [0, 3]);
        f.header(2);
        f.select(&[2]);
        f.key(VK_SPACE);
        assert_eq!(f.cell(0, 0), "part3");
        f.click(IDOK as u16);
        let choice = f.st.choice.as_ref().unwrap();
        assert_eq!(choice.file_priorities.iter().map(|p| p.0).collect::<Vec<_>>(), [4, 4, 0, 4]);
    }

    #[test]
    fn checkboxes_set_the_file_priorities() {
        let f = Fixture::new(&FILES, setup());
        // Space on a file unchecks it
        f.select(&[0]);
        f.key(VK_SPACE);
        assert_eq!(f.prios(), [0, 4, 4, 4]);
        assert_eq!(f.cell(0, 2), "Don't Download");
        assert!(f.text(ID_T_SIZE).starts_with("87.9 kB of 88.0 kB selected"), "{}", f.text(ID_T_SIZE));
        // and on again
        f.key(VK_SPACE);
        assert_eq!(f.prios(), [4, 4, 4, 4]);

        // the context menu's priority for several rows
        let mut f = f;
        f.st.tree.set_priority(&[2, 4], PRIORITIES[0].1);
        assert_eq!(f.prios(), [4, 7, 4, 7]);
        assert_eq!(f.cell(1, 2), "Mixed");

        f.click(ID_NONE);
        assert_eq!(f.prios(), [0, 0, 0, 0]);
        f.click(ID_ALL);
        assert_eq!(f.prios(), [4, 7, 4, 7], "priorities come back with the check marks");
    }

    /// Hit the check box immediately before each shell icon, at the list's actual
    /// indentation and DPI. The list asks for the indent again during hit testing.
    #[test]
    fn clicks_on_nested_checkboxes_change_priorities_without_folding() {
        use windows_sys::Win32::UI::Controls::{ImageList_GetIconSize, LVIR_ICON, LVM_GETITEMRECT};
        let f = Fixture::new(&[("albums/live/a.bin", 1), ("albums/live/b", 2), ("other", 3)], setup());
        enum Target {
            Arrow,
            Check,
            Icon,
        }
        let click = |row: usize, target: Target| unsafe {
            let mut icon: RECT = zeroed();
            icon.left = LVIR_ICON as i32;
            assert_ne!(send(f.lv(), LVM_GETITEMRECT, row, &mut icon as *mut _ as LPARAM), 0);
            let (mut width, mut height) = (0, 0);
            assert_ne!(ImageList_GetIconSize(f.st.checks, &mut width, &mut height), 0);
            let mut ia: NMITEMACTIVATE = zeroed();
            ia.hdr = NMHDR { hwndFrom: f.lv(), idFrom: ID_FILES as usize, code: NM_CLICK };
            ia.iItem = row as i32;
            ia.ptAction = POINT {
                x: match target {
                    Target::Check => icon.left - width / 2,
                    Target::Icon => (icon.left + icon.right) / 2,
                    Target::Arrow => {
                        let r = controls::tree_arrow_rect(f.lv(), row).unwrap();
                        (r.left + r.right) / 2
                    }
                },
                y: (icon.top + icon.bottom) / 2,
            };
            SendMessageW(f.dlg, WM_NOTIFY, ia.hdr.idFrom, &ia as *const _ as LPARAM);
        };
        click(1, Target::Check);
        assert_eq!(f.rows(), 5);
        assert_eq!(f.prios(), [0, 0, 4]);
        click(2, Target::Check);
        assert_eq!(f.prios(), [4, 0, 4]);
        assert_eq!(f.st.tree.row(0).unwrap().check, Check::Mixed);
        click(1, Target::Icon);
        assert_eq!(f.rows(), 3);
        click(1, Target::Check);
        assert_eq!(f.rows(), 3);
        assert_eq!(f.prios(), [4, 4, 4]);
        click(0, Target::Check);
        assert_eq!(f.prios(), [0, 0, 4]);
        click(1, Target::Arrow);
        assert_eq!(f.rows(), 5);
        assert_eq!(f.prios(), [0, 0, 4]);
        f.filter("a.bin");
        assert_eq!(folder_arrow(&f.st.tree, 1), None);
        click(1, Target::Check);
        assert_eq!(f.prios(), [4, 0, 4]);
        f.filter("");
        assert_eq!(f.rows(), 5);
    }

    #[test]
    fn a_folder_toggles_its_files() {
        let f = Fixture::new(&FILES, setup());
        f.select(&[1]);
        f.key(VK_SPACE);
        assert_eq!(f.prios(), [4, 0, 0, 4]);
        assert_eq!(f.st.tree.row(1).unwrap().check, Check::Off);
        // one file back: the folder is mixed, Space turns all of it on
        f.select(&[3]);
        f.key(VK_SPACE);
        assert_eq!(f.st.tree.row(1).unwrap().check, Check::Mixed);
        f.select(&[1]);
        f.key(VK_SPACE);
        assert_eq!(f.prios(), [4, 4, 4, 4]);

        // Left closes the folder, Right opens it
        f.key(VK_LEFT);
        assert_eq!(f.rows(), 4);
        assert_eq!(f.cell(2, 0), "cd2");
        f.key(VK_SPACE);
        assert_eq!(f.prios(), [4, 0, 0, 4], "a closed folder still toggles its files");
        f.key(VK_RIGHT);
        assert_eq!(f.rows(), 6);
        // Left on a file goes to its folder
        f.select(&[3]);
        f.key(VK_LEFT);
        unsafe { assert_eq!(controls::focused(f.lv()), Some(1)) };
    }

    /// Issue #22: Expand All and Collapse All under the Select buttons, and the setting that starts
    /// the window with its folders closed.
    #[test]
    fn expand_all_and_collapse_all() {
        let f = Fixture::new(&FILES, setup());
        let open = f.rows();
        assert_eq!(open, f.st.tree.len());
        f.click(ID_COLLAPSE);
        let closed = f.rows();
        assert!(closed < open, "{closed} of {open}");
        assert_eq!(closed, f.st.tree.len());
        f.click(ID_EXPAND);
        assert_eq!(f.rows(), open);
        let g = Fixture::new(&FILES, Setup { add_collapsed: true, ..setup() });
        assert_eq!(g.rows(), closed, "starts closed");
        g.click(ID_EXPAND);
        assert_eq!(g.rows(), open);
    }

    #[test]
    fn filter_count_fits_in_every_language() {
        let mut clipped = Vec::new();
        for l in rookparcel_frontend::lang::LANGUAGES {
            rookparcel_frontend::lang::for_this_thread(l.code);
            let f = Fixture::new(&FILES, setup());
            unsafe {
                let h = item(f.dlg, ID_FILTER_COUNT);
                let r = rect_in(f.dlg, h);
                let sample = tr!(FilesFilterCount, shown = "100,000", total = "100,000");
                let need = crate::app::text_width(h, &sample);
                if need > r.right - r.left {
                    clipped.push((l.code, need, r.right - r.left));
                }
            }
        }
        rookparcel_frontend::lang::for_this_thread("en");
        assert!(clipped.is_empty(), "FilesFilterCount (needed, available): {clipped:?}");
    }

    /// Issue #22: in every language Expand All and Collapse All keep to the contents box, side by
    /// side without touching, and each is as wide as its text needs (`fit_texts` widens them).
    #[test]
    fn expand_and_collapse_buttons_fit_in_every_language() {
        // (this thread's language only: the other tests run beside it)
        for l in rookparcel_frontend::lang::LANGUAGES {
            rookparcel_frontend::lang::for_this_thread(l.code);
            let f = Fixture::new(&FILES, setup());
            unsafe {
                let at = |id: u16| rect_in(f.dlg, item(f.dlg, id));
                let (e, c, b) = (at(ID_EXPAND), at(ID_COLLAPSE), at(ID_BOX_CONTENTS));
                assert!(
                    e.right <= c.left || c.right <= e.left,
                    "{}: the buttons touch: {}-{} {}-{}",
                    l.code,
                    e.left,
                    e.right,
                    c.left,
                    c.right
                );
                for (id, r) in [(ID_EXPAND, e), (ID_COLLAPSE, c)] {
                    assert!(r.left > b.left && r.right < b.right, "{}: {id} leaves the box", l.code);
                    let need = crate::fit::need_of(item(f.dlg, id), true).unwrap();
                    assert!(
                        need <= r.right - r.left,
                        "{}: {id} cut off: {need} > {}",
                        l.code,
                        r.right - r.left
                    );
                }
                // clear of Select All / None above and the filter below
                assert!(e.top > at(ID_NONE).bottom && e.bottom < at(ID_FILTER).top, "{}", l.code);
            }
        }
        rookparcel_frontend::lang::for_this_thread("en");
    }

    #[test]
    fn a_torrent_in_the_session_cannot_skip_the_check() {
        let dir = std::env::temp_dir().join(format!("rookparcel-win32-add-session-{}", std::process::id()));
        let save = dir.to_string_lossy().into_owned();
        let mut f =
            Fixture::new(&FILES, Setup { in_session: true, save_dirs: vec![save.clone()], ..setup() });
        unsafe {
            assert_eq!(
                windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(item(f.dlg, ID_SKIP)),
                0
            );
            set_check(f.dlg, ID_SKIP, true);
        }
        f.click(IDOK as u16);
        let c = f.st.choice.take().expect("OK gives a choice");
        assert!(!c.skip_hash_check);
        assert_eq!(c.save_path, save);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// D93: a film with a program beside it: the warning over the contents, the program
    /// unticked, OK saying "Download anyway" once it is ticked again; without the check, none.
    #[test]
    fn the_fake_download_check_warns_and_unticks() {
        let files = [("Film.2022.1080p.BluRay.mkv", 4_000_000_000), ("Codec Installer.exe", 3_000_000)];
        let f = Fixture::new(&files, Setup { fake_check: true, ..setup() });
        unsafe {
            assert!(!item(f.dlg, ID_WARN).is_null() && !item(f.dlg, ID_WARN_REASONS).is_null());
        }
        assert_eq!(f.text(ID_WARN), tr!(AddSuspicious));
        assert!(f.text(ID_WARN_REASONS).contains("Codec Installer.exe"), "{}", f.text(ID_WARN_REASONS));
        let prios = |f: &Fixture| f.st.tree.file_priorities().iter().map(|p| p.0).collect::<Vec<_>>();
        assert_eq!(prios(&f), [4, 0], "the program starts unticked");
        assert_eq!(f.text(IDOK as u16), tr!(BtnOk));
        f.click(ID_ALL);
        assert_eq!(f.text(IDOK as u16), tr!(FcDownloadAnyway));
        f.click(ID_NONE);
        assert_eq!(f.text(IDOK as u16), tr!(BtnOk));
        // the check off: no warning, every file ticked
        let g = Fixture::new(&files, setup());
        unsafe { assert!(item(g.dlg, ID_WARN).is_null()) };
        assert_eq!(prios(&g), [4, 4]);
    }

    /// D74: the files Preferences leave out start unchecked (their folder half), the size counts
    /// only the rest, and OK hands them over as Don't Download unless ticked back.
    #[test]
    fn excluded_files_start_unchecked() {
        let mut f = Fixture::new(&FILES, Setup { exclude: "README.TXT; c.*".into(), ..setup() });
        // readme.txt, cd1, a.bin, b.bin, cd2, c.bin
        let check = |f: &Fixture, row| f.st.tree.row(row).unwrap().check;
        assert_eq!(check(&f, 0), Check::Off);
        assert_eq!((check(&f, 1), check(&f, 2), check(&f, 3)), (Check::On, Check::On, Check::On));
        assert_eq!((check(&f, 4), check(&f, 5)), (Check::Off, Check::Off));
        assert_eq!(f.st.tree.sizes(), (50_000, 90_100));
        f.click(IDOK as u16);
        let c = f.st.choice.take().expect("OK gives a choice");
        assert_eq!(c.file_priorities.iter().map(|p| p.0).collect::<Vec<_>>(), [0, 4, 4, 0]);
        // ticked back
        let mut g = Fixture::new(&FILES, Setup { exclude: "readme.txt".into(), ..setup() });
        g.select(&[0]);
        g.key(VK_SPACE);
        assert_eq!(check(&g, 0), Check::On);
        g.click(IDOK as u16);
        let c = g.st.choice.take().expect("OK gives a choice");
        assert_eq!(c.file_priorities.iter().map(|p| p.0).collect::<Vec<_>>(), [4, 4, 4, 4]);
    }

    #[test]
    fn batch_draft_preserves_priorities_and_never_creates_a_folder() {
        use rookparcel_core::DownloadPriority;
        let dir = std::env::temp_dir().join(format!("rookparcel-draft-{}", std::process::id()));
        let files = [("Film.2022.1080p.BluRay.mkv", 4_000_000_000), ("Codec Installer.exe", 3_000_000)];
        let choice = AddChoice {
            save_path: dir.to_string_lossy().into_owned(),
            name: Some("Other".into()),
            file_priorities: vec![DownloadPriority::DONT_DOWNLOAD, DownloadPriority::TOP],
            start: false,
            skip_hash_check: true,
            top_of_queue: true,
            label: "Draft".into(),
            sequential: true,
            first_last: true,
        };
        let mut f = Fixture::new(
            &files,
            Setup { draft: Some(Box::new(choice.clone())), fake_check: true, ..setup() },
        );
        assert_eq!(f.text(IDOK as u16), tr!(BatchSave));
        assert!(unsafe { item(f.dlg, ID_AGAIN) }.is_null());
        f.click(IDOK as u16);
        assert_eq!(f.st.choice.take(), Some(choice));
        assert!(!f.st.again && !dir.exists());
    }

    #[test]
    fn ok_hands_over_the_choice() {
        let dir = std::env::temp_dir().join(format!("rookparcel-win32-add-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut f = Fixture::new(&FILES, setup());
        let save = dir.join("new folder");
        unsafe {
            set_text(item(f.dlg, ID_SAVE), &save.to_string_lossy());
            set_text(item(f.dlg, ID_NAME), "Renamed");
            set_text(item(f.dlg, ID_LABEL), " Linux ");
            set_check(f.dlg, ID_START, false);
            set_check(f.dlg, ID_SKIP, true);
            set_check(f.dlg, ID_TOP, true);
        }
        f.select(&[4]);
        f.key(VK_SPACE);
        f.click(IDOK as u16);
        let c = f.st.choice.take().expect("OK gives a choice");
        assert_eq!(c.save_path, save.to_string_lossy());
        assert!(save.is_dir(), "the save folder is created");
        assert_eq!(c.name.as_deref(), Some("Renamed"));
        assert_eq!(c.label, "Linux");
        assert!(!c.start && c.skip_hash_check && c.top_of_queue);
        assert!(!c.sequential && !c.first_last, "off unless ticked");
        assert_eq!(c.file_priorities.iter().map(|p| p.0).collect::<Vec<_>>(), [4, 4, 4, 0]);
        // the free space of the new folder's volume is shown
        assert!(f.text(ID_T_SIZE).contains("free"), "{}", f.text(ID_T_SIZE));

        // the unchanged name is not a rename; an empty save folder is refused
        unsafe { set_text(item(f.dlg, ID_NAME), "Pack") };
        let c = unsafe { collect(f.dlg, &f.st) }.unwrap();
        assert_eq!(c.name, None);

        // the download order boxes, each on its own
        unsafe { set_check(f.dlg, ID_SEQUENTIAL, true) };
        let c = unsafe { collect(f.dlg, &f.st) }.unwrap();
        assert!(c.sequential && !c.first_last);
        unsafe {
            set_check(f.dlg, ID_SEQUENTIAL, false);
            set_check(f.dlg, ID_FIRST_LAST, true);
        }
        f.click(IDOK as u16);
        let c = f.st.choice.take().expect("OK gives a choice");
        assert!(!c.sequential && c.first_last);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn letters_typed_in_the_list_go_to_the_row_starting_with_them() {
        // readme.txt, cd1, a.bin, b.bin, cd2, c.bin
        let f = Fixture::new(&FILES, setup());
        // one letter over and over goes on to the next row starting with it, wrapping around
        let mut seen = Vec::new();
        for _ in 0..4 {
            f.char('c');
            seen.push(f.focus());
        }
        assert_eq!(seen, [Some(1), Some(4), Some(5), Some(1)]);
        assert_eq!(unsafe { controls::selected(f.lv()) }, [1], "the row is selected too");
        // letters typed together make a prefix, any case
        let f = Fixture::new(&FILES, setup());
        for c in ['C', 'D', '2'] {
            f.char(c);
        }
        assert_eq!(f.focus(), Some(4));
        let f = Fixture::new(&FILES, setup());
        f.char('R');
        assert_eq!(f.focus(), Some(0));
        f.char('x');
        assert_eq!(f.focus(), Some(0), "no row starts with \"rx\": the focus stays");
    }

    #[test]
    fn the_filter_narrows_the_files_to_check() {
        let f = Fixture::new(&FILES, setup());
        let shown =
            |id: u16| unsafe { GetWindowLongPtrW(item(f.dlg, id), GWL_STYLE) as u32 & WS_VISIBLE != 0 };
        assert_eq!(f.text(ID_FILTER_COUNT), "");
        assert!(!shown(ID_FILTER_CLEAR) && !shown(ID_FILTER_COUNT), "nothing to clear or count yet");
        let mut cue = [0u16; 64];
        unsafe {
            send(item(f.dlg, ID_FILTER), EM_GETCUEBANNER, cue.as_mut_ptr() as usize, cue.len() as isize)
        };
        assert_eq!(from_wide(&cue), "Filter files");

        // the matching files and their folders, open
        f.filter("BIN");
        assert_eq!(
            (0..f.rows()).map(|r| f.cell(r, 0)).collect::<Vec<_>>(),
            ["cd1", "a.bin", "b.bin", "cd2", "c.bin"]
        );
        assert_eq!(f.text(ID_FILTER_COUNT), "Files: 3 of 4");
        assert!(shown(ID_FILTER_CLEAR) && shown(ID_FILTER_COUNT));
        assert_eq!(f.focus(), Some(0), "the focus starts again at the top");
        // type-ahead over the rows shown
        f.char('c');
        assert_eq!(f.focus(), Some(3));

        // Select None and a folder's check box act on the shown files only
        f.filter("cd1 a");
        assert_eq!(f.rows(), 2);
        assert_eq!(f.text(ID_FILTER_COUNT), "Files: 1 of 4");
        f.click(ID_NONE);
        assert_eq!(f.prios(), [4, 0, 4, 4]);
        assert!(f.text(ID_T_SIZE).starts_with("68.5 kB of 88.0 kB selected"), "{}", f.text(ID_T_SIZE));
        f.click(ID_ALL);
        f.select(&[0]);
        f.key(VK_SPACE);
        assert_eq!(f.prios(), [4, 0, 4, 4], "the folder unchecks a.bin, not b.bin");
        assert_eq!(f.cell(0, 2), "Mixed", "the folder still sums up all its files");

        // the × empties the box: every row back, the choices kept
        f.click(ID_FILTER_CLEAR);
        assert_eq!(f.text(ID_FILTER), "");
        assert_eq!(f.rows(), 6);
        assert_eq!(f.prios(), [4, 0, 4, 4]);
        assert!(!shown(ID_FILTER_CLEAR) && !shown(ID_FILTER_COUNT));
        assert_eq!(f.text(ID_FILTER_COUNT), "");
        // nothing matches: no rows, "Files: 0 of 4"
        f.filter("zzz");
        assert_eq!(f.rows(), 0);
        assert_eq!(f.text(ID_FILTER_COUNT), "Files: 0 of 4");
    }

    #[test]
    fn keys_go_between_the_filter_and_the_list() {
        let f = Fixture::new(&FILES, setup());
        let (filter, lv) = unsafe { (item(f.dlg, ID_FILTER), f.lv()) };
        unsafe {
            // Ctrl+F in the list goes to the box (the key state is this thread's)
            let mut keys = [0u8; 256];
            GetKeyboardState(keys.as_mut_ptr());
            let saved = keys;
            keys[VK_CONTROL as usize] = 0x80;
            SetKeyboardState(keys.as_ptr());
            SetFocus(lv);
            f.key(b'F' as u16);
            SetKeyboardState(saved.as_ptr());
            if GetFocus() != filter {
                // a hidden dialog may not take the focus here; the rest needs it
                eprintln!("the dialog did not take the focus: Escape and Enter are not tried");
                return;
            }
            f.filter("cd1");
            // Escape (IDCANCEL from the dialog manager) empties the box and keeps the dialog
            f.click(IDCANCEL as u16);
            assert_eq!(f.text(ID_FILTER), "");
            assert_eq!(f.rows(), 6);
            assert!(IsWindow(f.dlg) != 0 && GetFocus() == filter);
            // Enter (IDOK) goes to the list instead of adding the torrent
            f.filter("cd1");
            f.click(IDOK as u16);
            assert_eq!(GetFocus(), lv);
            assert!(f.st.choice.is_none());
        }
    }

    #[test]
    fn thousands_of_files_fill_lazily() {
        let names: Vec<String> = (0..5000).map(|i| format!("d{}/f{i}.bin", i % 50)).collect();
        let files: Vec<(&str, u64)> = names.iter().map(|n| (n.as_str(), 1000)).collect();
        let start = std::time::Instant::now();
        let f = Fixture::new(&files, setup());
        assert_eq!(f.rows(), 5050);
        assert_eq!(f.cell(5049, 0), "f4999.bin");
        f.select(&[0]);
        f.key(VK_SPACE);
        assert_eq!(f.prios().iter().filter(|&&p| p == 0).count(), 100);
        assert!(start.elapsed().as_secs() < 10);
    }

    /// A real mouse drag of the sizing border, through the system's sizing loop (not
    /// `SetWindowPos`). Takes the mouse: run by hand on a desktop that is not in use
    /// (`cargo test -- --ignored a_dragged_border`).
    #[test]
    #[ignore = "moves the real mouse"]
    fn a_dragged_border_resizes_the_window() {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
            MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, mouse_event,
        };
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, SW_SHOW, SetCursorPos, ShowWindow,
            TranslateMessage,
        };
        unsafe fn pump(ms: u64) {
            let end = std::time::Instant::now() + std::time::Duration::from_millis(ms);
            while std::time::Instant::now() < end {
                let mut m: MSG = unsafe { zeroed() };
                while unsafe { PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) } != 0 {
                    unsafe {
                        TranslateMessage(&m);
                        DispatchMessageW(&m);
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
        let f = Fixture::new(&FILES, setup());
        unsafe {
            SetWindowPos(f.dlg, null_mut(), 10, 10, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
            ShowWindow(f.dlg, SW_SHOW);
            pump(300);
            let mut w: RECT = zeroed();
            GetWindowRect(f.dlg, &mut w);
            let (x, y) = (w.right - 2, w.bottom - 2);
            // the mouse from another thread: the sizing loop holds this one until the button is up
            let mouse = std::thread::spawn(move || {
                let nap = |ms| std::thread::sleep(std::time::Duration::from_millis(ms));
                SetCursorPos(x, y);
                nap(200);
                mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
                nap(200);
                for i in 1..=10 {
                    SetCursorPos(x + i * 8, y + i * 6);
                    nap(40);
                }
                mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
            });
            pump(2000);
            mouse.join().unwrap();
            let mut n: RECT = zeroed();
            GetWindowRect(f.dlg, &mut n);
            let grown = (n.right - n.left - (w.right - w.left), n.bottom - n.top - (w.bottom - w.top));
            assert!(grown.0 > 40 && grown.1 > 30, "grew by {grown:?}");
        }
    }

    #[test]
    fn the_preference_decides_whether_it_is_shown() {
        // the switch lives in rookparcel.ini as ui.show_add_dialog, on by default
        let mut prefs = Prefs::default();
        assert!(GuiOptions::load(&prefs, "x").show_add_dialog);
        let mut o = Options::load(&prefs, "x");
        o.gui.show_add_dialog = false;
        o.store(&mut prefs);
        assert!(prefs.to_text().contains("ui.show_add_dialog=0"));
        assert!(!GuiOptions::load(&prefs, "x").show_add_dialog);
    }
}
