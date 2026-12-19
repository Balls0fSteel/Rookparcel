//! File > Export/Import (D109, `docs/work/backup.md`): the Export Backup dialog, its wait for
//! the engine, and the Import Backup wizard. `rookparcel_frontend::backup::wizard` has the
//! steps, choices and texts; this draws them and hands the outcome to `app`, which adds the
//! torrents, makes the profile or restarts.
//!
//! The wizard is one dialog in the Setup Guide's style: Back, Next (Import on the last page)
//! and Cancel under an etched line, each page's controls made when it shows and destroyed when
//! it goes, as the pages depend on the backup.
//!
//! Also here: the folder the Microsoft Store build really keeps its AppData in
//! ([`real_folder`], `docs/work/msix.md`), for Open Profile Folder and About.

use std::cell::Cell;
use std::collections::HashSet;
use std::mem::zeroed;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::mpsc;

use rookparcel_frontend::backup::paths::Root;
use rookparcel_frontend::backup::wizard::{self, Opened, PathRow, Refusal, Source, Target};
use rookparcel_frontend::backup::{Backup, Layout, guide, sources};
use rookparcel_frontend::prefs::Prefs;
use rookparcel_frontend::{STORE, profile, tr};
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateFontIndirectW, DT_CALCRECT, DT_NOPREFIX, DT_WORDBREAK, DeleteObject, DrawTextW, FW_BOLD, GetDC,
    GetObjectW, HDC, HFONT, LOGFONTW, ReleaseDC, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, GetSaveFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR,
    OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows_sys::Win32::UI::Controls::{BST_CHECKED, SetScrollInfo};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BM_GETCHECK, BM_SETCHECK, BN_CLICKED, BS_AUTOCHECKBOX, BS_AUTORADIOBUTTON, BS_DEFPUSHBUTTON,
    BS_MULTILINE, BS_PUSHBUTTON, CB_ADDSTRING, CB_GETCURSEL, CB_SETCURSEL, CBS_DROPDOWNLIST, DLGTEMPLATE,
    DM_SETDEFID, DestroyWindow, DialogBoxIndirectParamW, ES_AUTOHSCROLL, ES_AUTOVSCROLL, ES_MULTILINE,
    ES_READONLY, EndDialog, GWLP_USERDATA, GetClientRect, GetScrollInfo, GetWindowLongPtrW, GetWindowRect,
    IDC_WAIT, IDCANCEL, IDOK, KillTimer, LoadCursorW, MapDialogRect, MoveWindow, PostMessageW, SB_CTL,
    SB_LINEDOWN, SB_LINEUP, SB_PAGEDOWN, SB_PAGEUP, SB_THUMBPOSITION, SB_THUMBTRACK, SBS_VERT, SCROLLINFO,
    SIF_ALL, SIF_TRACKPOS, SW_HIDE, SW_SHOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetCursor,
    SetTimer, SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow, WM_APP, WM_COMMAND,
    WM_CTLCOLORSTATIC, WM_DESTROY, WM_GETFONT, WM_INITDIALOG, WM_MOUSEWHEEL, WM_SETFONT, WM_TIMER,
    WM_VSCROLL, WS_BORDER, WS_CHILD, WS_GROUP, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};
use windows_sys::core::{PCWSTR, w};

use crate::dialogs::{self, BUTTON, DWLP_USER, STATIC, Template};
use crate::util::{child, hiword, loword, send, wide, window_text};

// ---- Shared pieces

/// A note's `GWLP_USERDATA`: drawn in grey, as the Setup Guide's help texts.
const NOTE: isize = 1;
const C: u32 = WS_CHILD | WS_VISIBLE;
const TAB: u32 = C | WS_TABSTOP;
/// A static's text at its right edge (`SS_RIGHT`).
const SS_RIGHT: u32 = 2;

unsafe fn item(dlg: HWND, id: u16) -> HWND {
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetDlgItem(dlg, id as i32) }
}

unsafe fn set_text(h: HWND, s: &str) {
    let w = wide(s);
    unsafe { SetWindowTextW(h, w.as_ptr()) };
}

unsafe fn checked(h: HWND) -> bool {
    unsafe { send(h, BM_GETCHECK, 0, 0) as u32 == BST_CHECKED }
}

/// Dialog units across to pixels.
unsafe fn dx(dlg: HWND, v: i32) -> i32 {
    let mut r = RECT { left: 0, top: 0, right: v, bottom: 0 };
    unsafe { MapDialogRect(dlg, &mut r) };
    r.right
}

/// Dialog units down to pixels.
unsafe fn dy(dlg: HWND, v: i32) -> i32 {
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: v };
    unsafe { MapDialogRect(dlg, &mut r) };
    r.bottom
}

/// The height `h`'s text takes wrapped at `width` pixels, in its font.
unsafe fn text_height(h: HWND, width: i32) -> i32 {
    unsafe {
        let text = wide(&window_text(h));
        let dc: HDC = GetDC(h);
        let old = SelectObject(dc, send(h, WM_GETFONT, 0, 0) as HFONT);
        let mut r = RECT { left: 0, top: 0, right: width.max(1), bottom: 0 };
        DrawTextW(dc, text.as_ptr(), text.len() as i32 - 1, &mut r, DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX);
        SelectObject(dc, old);
        ReleaseDC(h, dc);
        r.bottom
    }
}

unsafe fn place(h: HWND, x: i32, y: i32, w: i32, height: i32) {
    unsafe { MoveWindow(h, x, y, w, height, 0) };
}

/// The client area made `bottom` pixels tall.
unsafe fn fit_height(dlg: HWND, bottom: i32) {
    unsafe {
        let (mut client, mut win): (RECT, RECT) = (zeroed(), zeroed());
        GetClientRect(dlg, &mut client);
        GetWindowRect(dlg, &mut win);
        let height = win.bottom - win.top + bottom - client.bottom;
        SetWindowPos(dlg, null_mut(), 0, 0, win.right - win.left, height, SWP_NOMOVE | SWP_NOZORDER);
    }
}

/// A menu or button text as a heading: without its access key's `&` (`&&` stays one `&`).
fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '&' {
            if chars.peek() == Some(&'&') {
                out.push('&');
                chars.next();
            }
            continue;
        }
        out.push(c);
    }
    out
}

/// A multi-line edit's text: its line breaks as `\r\n`.
fn edit_text(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\n', "\r\n")
}

/// The notes in grey; everything else as the theme has it.
unsafe fn static_color(wp: WPARAM, lp: LPARAM) -> isize {
    unsafe {
        if GetWindowLongPtrW(lp as HWND, GWLP_USERDATA) != NOTE {
            return crate::theme::ctl_color(WM_CTLCOLORSTATIC, wp, lp).unwrap_or(0);
        }
        let dc = wp as HDC;
        SetTextColor(dc, crate::theme::sys().gray_text);
        SetBkMode(dc, TRANSPARENT as i32);
        crate::theme::brush(crate::theme::Brush::Face) as isize
    }
}

/// The file dialogs' filter for backups: zip files, then all files.
fn zip_filter() -> String {
    format!("*.zip\0*.zip\0{}\0*.*\0", tr!(FilterAllFiles))
}

/// A Save As (`save`) or Open dialog for a backup's zip, offering `name`.
fn pick_zip(owner: HWND, title: &str, save: bool, name: &str) -> Option<PathBuf> {
    let filter = wide(&zip_filter());
    let title = wide(title);
    let ext = wide("zip");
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
        let common = OFN_EXPLORER | OFN_PATHMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR;
        let picked = if save {
            ofn.Flags = common | OFN_OVERWRITEPROMPT;
            GetSaveFileNameW(&mut ofn)
        } else {
            ofn.Flags = common | OFN_FILEMUSTEXIST;
            GetOpenFileNameW(&mut ofn)
        };
        if picked == 0 {
            return None;
        }
    }
    Some(PathBuf::from(crate::util::from_wide(&buf)))
}

// ---- Export Backup

const EX_W: i16 = 260;
const ID_INTRO: u16 = 100;
const ID_SECRETS: u16 = 101;
const ID_SECRETS_NOTE: u16 = 102;

struct ExportState {
    profile: Option<String>,
    now: i64,
    /// Include passwords and keys, and the zip picked.
    result: Option<(bool, PathBuf)>,
}

/// The Export Backup dialog, modal on `owner`: whether to include the passwords and keys, and
/// the zip to write (Save... opens the picker, offering [`wizard::zip_name`] at `now`). `None`
/// for Cancel.
pub fn export_dialog(owner: HWND, now: i64) -> Option<(bool, PathBuf)> {
    let mut st = ExportState { profile: profile::current().name.clone(), now, result: None };
    let mut t = Template::new(EX_W, 120);
    let r = [0, 0, 10, 10];
    t.item(STATIC, ID_INTRO, C, r, tr!(BackupExportIntro));
    t.item(BUTTON, ID_SECRETS, TAB | BS_AUTOCHECKBOX as u32, r, tr!(BackupExportSecrets));
    t.item(STATIC, ID_SECRETS_NOTE, C, r, tr!(BackupExportSecretsNote));
    t.item(BUTTON, IDOK as u16, TAB | BS_DEFPUSHBUTTON as u32, r, tr!(BackupExportSave));
    t.item(BUTTON, IDCANCEL as u16, TAB | BS_PUSHBUTTON as u32, r, tr!(BtnCancel));
    let template = t.finish();
    unsafe {
        DialogBoxIndirectParamW(
            GetModuleHandleW(null()),
            template.as_ptr() as *const DLGTEMPLATE,
            owner,
            Some(export_proc),
            &mut st as *mut ExportState as LPARAM,
        );
    }
    st.result
}

unsafe extern "system" fn export_proc(dlg: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> isize {
    unsafe {
        if msg == WM_CTLCOLORSTATIC {
            return static_color(wp, lp);
        }
        if let Some(r) = crate::theme::dialog_message(dlg, msg, wp, lp) {
            return r;
        }
        match msg {
            WM_INITDIALOG => {
                SetWindowLongPtrW(dlg, DWLP_USER, lp);
                set_text(dlg, tr!(BackupExportTitle));
                SetWindowLongPtrW(item(dlg, ID_SECRETS_NOTE), GWLP_USERDATA, NOTE);
                let (x0, width) = (dx(dlg, 7), dx(dlg, EX_W as i32 - 14));
                let mut y = dy(dlg, 7);
                let h = text_height(item(dlg, ID_INTRO), width);
                place(item(dlg, ID_INTRO), x0, y, width, h);
                y += h + dy(dlg, 8);
                place(item(dlg, ID_SECRETS), x0, y, width, dy(dlg, 10));
                y += dy(dlg, 12);
                let (nx, nw) = (x0 + dx(dlg, 12), width - dx(dlg, 12));
                let h = text_height(item(dlg, ID_SECRETS_NOTE), nw);
                place(item(dlg, ID_SECRETS_NOTE), nx, y, nw, h);
                y += h + dy(dlg, 10);
                let (bw, bh) = (dx(dlg, 54), dy(dlg, 14));
                place(item(dlg, IDCANCEL as u16), x0 + width - bw, y, bw, bh);
                place(item(dlg, IDOK as u16), x0 + width - 2 * bw - dx(dlg, 4), y, bw, bh);
                fit_height(dlg, y + bh + dy(dlg, 7));
                1
            }
            WM_COMMAND => match loword(wp) as i32 {
                IDOK => {
                    let wanted = dialogs::with_state(dlg, |st: &mut ExportState| {
                        (wizard::zip_name(st.profile.as_deref(), st.now), checked(item(dlg, ID_SECRETS)))
                    });
                    let Some((name, secrets)) = wanted else { return 1 };
                    // the picker runs the dialog's messages: opened with the state free
                    if let Some(path) = pick_zip(dlg, tr!(BackupExportSaveTitle), true, &name) {
                        dialogs::with_state(dlg, |st: &mut ExportState| st.result = Some((secrets, path)));
                        EndDialog(dlg, IDOK as isize);
                    }
                    1
                }
                IDCANCEL => {
                    EndDialog(dlg, IDCANCEL as isize);
                    1
                }
                _ => 0,
            },
            _ => 0,
        }
    }
}

/// `wParam` 0: the engine has written the resume data (or the wait is over); the zip is made.
const WM_APP_SAVED: u32 = WM_APP + 90;
/// The zip's thread is done: its result is in [`Work::done`].
const WM_APP_DONE: u32 = WM_APP + 91;
/// How long the export waits for the engine's `ResumeDataSaved`, in milliseconds.
const RESUME_WAIT_MS: u32 = 30_000;
const TIMER_WAIT: usize = 1;

thread_local! {
    /// The export's working window while it waits for the engine.
    static WORKING: Cell<HWND> = const { Cell::new(null_mut()) };
}

/// `Alert::ResumeDataSaved` came: an export waiting for it goes on.
pub fn resume_saved() {
    let h = WORKING.get();
    if !h.is_null() {
        unsafe { PostMessageW(h, WM_APP_SAVED, 0, 0) };
    }
}

type Ready<'a> = Box<dyn FnOnce() -> Option<Prefs> + 'a>;

struct Work<'a> {
    start: Option<Box<dyn FnOnce() + 'a>>,
    ready: Option<Ready<'a>>,
    job: Option<(Layout, bool, PathBuf, i64)>,
    done: Option<mpsc::Receiver<Result<String, String>>>,
    result: Option<Result<String, String>>,
}

/// The export after its dialog: `start` asks the engine for every torrent's resume data, a
/// window saying so waits for [`resume_saved`] (at most [`RESUME_WAIT_MS`]: then the files as
/// they are), `ready` saves the window's settings as at exit and gives them, and the zip is
/// made and written to `path` on a thread of its own. The text to show, or the error.
pub fn export_run(
    owner: HWND,
    layout: Layout,
    secrets: bool,
    path: PathBuf,
    now: i64,
    start: impl FnOnce(),
    ready: impl FnOnce() -> Option<Prefs>,
) -> Result<String, String> {
    let mut st = Work {
        start: Some(Box::new(start)),
        ready: Some(Box::new(ready)),
        job: Some((layout, secrets, path, now)),
        done: None,
        result: None,
    };
    let mut t = Template::new(200, 40);
    t.item(STATIC, ID_INTRO, C, [10, 14, 180, 20], tr!(BackupExportWorking));
    let template = t.finish();
    unsafe {
        DialogBoxIndirectParamW(
            GetModuleHandleW(null()),
            template.as_ptr() as *const DLGTEMPLATE,
            owner,
            Some(work_proc),
            &mut st as *mut Work<'_> as LPARAM,
        );
    }
    st.result.unwrap_or_else(|| Err(tr!(BackupExportFailed, error = "stopped")))
}

unsafe extern "system" fn work_proc(dlg: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> isize {
    unsafe {
        if let Some(r) = crate::theme::dialog_message(dlg, msg, wp, lp) {
            return r;
        }
        match msg {
            WM_INITDIALOG => {
                SetWindowLongPtrW(dlg, DWLP_USER, lp);
                set_text(dlg, tr!(BackupExportTitle));
                WORKING.set(dlg);
                SetTimer(dlg, TIMER_WAIT, RESUME_WAIT_MS, None);
                let start = dialogs::with_state(dlg, |st: &mut Work<'_>| st.start.take()).flatten();
                if let Some(start) = start {
                    start();
                }
                1
            }
            WM_TIMER | WM_APP_SAVED => {
                KillTimer(dlg, TIMER_WAIT);
                WORKING.set(null_mut());
                let taken =
                    dialogs::with_state(dlg, |st: &mut Work<'_>| Some((st.ready.take()?, st.job.take()?)));
                let Some(Some((ready, (layout, secrets, path, now)))) = taken else { return 1 };
                let Some(prefs) = ready() else {
                    dialogs::with_state(dlg, |st: &mut Work<'_>| {
                        st.result = Some(Err(tr!(BackupExportFailed, error = "the window is closing")));
                    });
                    EndDialog(dlg, IDCANCEL as isize);
                    return 1;
                };
                let (tx, rx) = mpsc::channel();
                dialogs::with_state(dlg, |st: &mut Work<'_>| st.done = Some(rx));
                let target = dlg as isize;
                std::thread::spawn(move || {
                    let r = wizard::export_zip(&layout, &prefs, secrets, now)
                        .and_then(|(zip, count)| wizard::save_zip(&path, &zip, count));
                    let _ = tx.send(r);
                    PostMessageW(target as HWND, WM_APP_DONE, 0, 0);
                });
                1
            }
            WM_APP_DONE => {
                let got = dialogs::with_state(dlg, |st: &mut Work<'_>| {
                    let r = st.done.as_ref()?.try_recv().ok()?;
                    st.result = Some(r);
                    Some(())
                });
                if got.flatten().is_some() {
                    EndDialog(dlg, IDOK as isize);
                }
                1
            }
            // no Cancel: the engine's answer or the zip comes within the wait
            WM_COMMAND if loword(wp) as i32 == IDCANCEL => 1,
            WM_DESTROY => {
                KillTimer(dlg, TIMER_WAIT);
                if WORKING.get() == dlg {
                    WORKING.set(null_mut());
                }
                0
            }
            _ => 0,
        }
    }
}

// ---- Import Backup

const IM_W: i16 = 330;
const IM_H: i16 = 236;
const MARGIN: i32 = 10;
const INDENT: i32 = 12;

const ID_LINE: u16 = 101;
const ID_BACK: u16 = 102;
const ID_NEXT: u16 = 103;
/// Import (the last page's) is OK, Cancel is Cancel (Esc and the close box too).
const ID_GO: u16 = IDOK as u16;
const ID_CANCEL: u16 = IDCANCEL as u16;

/// A page's controls: made by [`build_page`], gone with the page.
const ID_HEADING: u16 = 1000;
const ID_TEXT: u16 = 1001;
const ID_REPORT: u16 = 1002;
const ID_COPY: u16 = 1003;
const ID_CHOOSE: u16 = 1004;
const ID_MORE: u16 = 1005;
const ID_COMBO: u16 = 1006;
const ID_COMBO_LABEL: u16 = 1007;
const ID_NAME: u16 = 1008;
const ID_NAME_LABEL: u16 = 1009;
const ID_SCROLL: u16 = 1010;
const ID_COL_FROM: u16 = 1011;
const ID_COL_TO: u16 = 1012;
const ID_COL_USES: u16 = 1013;
/// Option buttons by index, and the note under each.
const ID_RADIO: u16 = 1100;
const ID_RADIO_NOTE: u16 = 1150;
/// The folders page's rows: five ids each ([`ROW_FROM`] ...).
const ID_ROW: u16 = 2000;
const ROW_FROM: u16 = 0;
const ROW_TO: u16 = 1;
const ROW_BROWSE: u16 = 2;
const ROW_USES: u16 = 3;
const ROW_NOTE: u16 = 4;

/// The last page's choices, in order.
const HOW_ADD: usize = 0;
const HOW_NEW: usize = 1;
const HOW_REPLACE: usize = 2;

fn row_id(row: usize, part: u16) -> u16 {
    (ID_ROW as usize + 5 * row) as u16 + part
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Source,
    /// How to export first ([`Source::guide`]), with Choose the Backup.
    Guide,
    /// Which of the Store copy's profiles.
    StoreProfile,
    /// A refused backup's report: no way on from here.
    Refused,
    /// What the backup is, and its warnings.
    Opened,
    /// The folders of another system, or not here.
    Paths,
    /// How to import it.
    How,
}

/// What the wizard gives: the backup, its folders moved to this computer's, and how it goes in.
pub struct Import {
    pub backup: Backup,
    pub target: Target,
}

struct Wizard<'a> {
    /// The torrents in the list, by `InfoHashes::key_hex`.
    known: &'a HashSet<String>,
    sources: Vec<Source>,
    source: usize,
    /// The Store copy's Rookparcel folder (outside the Store build), its profiles and the one
    /// picked.
    store_root: Option<PathBuf>,
    store_profiles: Vec<Option<String>>,
    store_profile: usize,
    /// The text the Copy Report button copies on this page, and the last refusal's report.
    report: String,
    refused: String,
    opened: Option<Opened>,
    roots: Vec<Root>,
    rows: Vec<PathRow>,
    /// The folders page's answers, one per row.
    answers: Vec<String>,
    /// The first row the folders page shows, and how many fit.
    first_row: usize,
    shown_rows: usize,
    /// The backup with its folders moved, for the last page.
    mapped: Option<Backup>,
    how: usize,
    name: String,
    page: Page,
    history: Vec<Page>,
    controls: Vec<HWND>,
    bold: HFONT,
    result: Option<Import>,
}

/// The Import Backup wizard, modal on `owner`; `known` has the keys of the torrents in the list
/// (left out by Add). The backup and the way chosen, after the user said yes to the question;
/// `None` for Cancel.
pub fn import_wizard(owner: HWND, known: &HashSet<String>) -> Option<Import> {
    let store_root = if STORE {
        None
    } else {
        std::env::var_os("LOCALAPPDATA").and_then(|d| sources::store_copy(Path::new(&d)))
    };
    let mut st = Wizard {
        known,
        sources: wizard::sources(STORE, store_root.is_some()),
        source: 0,
        store_profiles: store_root.as_deref().map(sources::store_profiles).unwrap_or_default(),
        store_root,
        store_profile: 0,
        report: String::new(),
        refused: String::new(),
        opened: None,
        roots: Vec::new(),
        rows: Vec::new(),
        answers: Vec::new(),
        first_row: 0,
        shown_rows: 0,
        mapped: None,
        how: HOW_ADD,
        name: String::new(),
        page: Page::Source,
        history: Vec::new(),
        controls: Vec::new(),
        bold: null_mut(),
        result: None,
    };
    let mut t = Template::new(IM_W, IM_H);
    let r = [0, 0, 10, 10];
    let push = TAB | BS_PUSHBUTTON as u32;
    t.item(STATIC, ID_LINE, C | 0x10 /* SS_ETCHEDHORZ */, r, "");
    // a group of its own: the page's last option buttons end before it
    t.item(BUTTON, ID_BACK, push | WS_GROUP, r, tr!(GuideBack));
    t.item(BUTTON, ID_NEXT, TAB | BS_DEFPUSHBUTTON as u32, r, tr!(GuideNext));
    t.item(BUTTON, ID_GO, push, r, tr!(ImportGo));
    t.item(BUTTON, ID_CANCEL, push, r, tr!(BtnCancel));
    let template = t.finish();
    unsafe {
        DialogBoxIndirectParamW(
            GetModuleHandleW(null()),
            template.as_ptr() as *const DLGTEMPLATE,
            owner,
            Some(import_proc),
            &mut st as *mut Wizard<'_> as LPARAM,
        );
    }
    st.result
}

unsafe extern "system" fn import_proc(dlg: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> isize {
    unsafe {
        if msg == WM_CTLCOLORSTATIC {
            return static_color(wp, lp);
        }
        if let Some(r) = crate::theme::dialog_message(dlg, msg, wp, lp) {
            return r;
        }
        match msg {
            WM_INITDIALOG => {
                SetWindowLongPtrW(dlg, DWLP_USER, lp);
                dialogs::with_state(dlg, |st: &mut Wizard<'_>| init(dlg, st));
                0
            }
            WM_COMMAND => {
                let (id, code) = (loword(wp), hiword(wp) as u32);
                if code != BN_CLICKED && id != ID_CANCEL {
                    return 0;
                }
                dialogs::with_state(dlg, |st: &mut Wizard<'_>| command(dlg, st, id)).unwrap_or(false) as isize
            }
            WM_VSCROLL if lp as HWND == item(dlg, ID_SCROLL) => {
                dialogs::with_state(dlg, |st: &mut Wizard<'_>| scrolled(dlg, st, loword(wp) as i32));
                0
            }
            WM_MOUSEWHEEL => {
                let delta = hiword(wp) as i16;
                dialogs::with_state(dlg, |st: &mut Wizard<'_>| {
                    if st.page == Page::Paths {
                        let code = if delta > 0 { SB_LINEUP } else { SB_LINEDOWN };
                        scrolled(dlg, st, code);
                    }
                });
                0
            }
            WM_DESTROY => {
                dialogs::with_state(dlg, |st: &mut Wizard<'_>| {
                    if !st.bold.is_null() {
                        DeleteObject(st.bold);
                        st.bold = null_mut();
                    }
                });
                0
            }
            _ => 0,
        }
    }
}

unsafe fn init(dlg: HWND, st: &mut Wizard<'_>) {
    unsafe {
        set_text(dlg, tr!(ImportBackupTitle));
        let font = send(dlg, WM_GETFONT, 0, 0) as HFONT;
        let mut lf: LOGFONTW = zeroed();
        if !font.is_null()
            && GetObjectW(font, size_of::<LOGFONTW>() as i32, &mut lf as *mut LOGFONTW as *mut _) != 0
        {
            lf.lfWeight = FW_BOLD as i32;
            st.bold = CreateFontIndirectW(&lf);
        }
        let (x0, width) = (dx(dlg, MARGIN), dx(dlg, IM_W as i32 - 2 * MARGIN));
        let line = dy(dlg, IM_H as i32 - 26);
        place(item(dlg, ID_LINE), x0, line, width, 2);
        let (by, bh, bw) = (line + dy(dlg, 7), dy(dlg, 14), dx(dlg, 54));
        let right = x0 + width;
        place(item(dlg, ID_CANCEL), right - bw, by, bw, bh);
        let next_x = right - bw - dx(dlg, 6) - bw;
        place(item(dlg, ID_NEXT), next_x, by, bw, bh);
        place(item(dlg, ID_GO), next_x, by, bw, bh);
        place(item(dlg, ID_BACK), next_x - bw, by, bw, bh);
        fit_height(dlg, by + bh + dy(dlg, 7));
        build_page(dlg, st);
    }
}

/// The bottom of the room a page has, in pixels.
unsafe fn content_bottom(dlg: HWND) -> i32 {
    unsafe { dy(dlg, IM_H as i32 - 30) }
}

/// A control of the page shown, in the dialog's font and the theme.
unsafe fn add(dlg: HWND, st: &mut Wizard<'_>, class: PCWSTR, id: u16, style: u32, text: &str) -> HWND {
    unsafe {
        let h = child(dlg, class, text, style, 0, id as usize);
        // the page's controls come first in the tab order, in the order made; the buttons after
        let after = st.controls.last().copied().unwrap_or(null_mut());
        SetWindowPos(h, after, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        send(h, WM_SETFONT, send(dlg, WM_GETFONT, 0, 0) as usize, 0);
        crate::theme::theme_by_class(h);
        st.controls.push(h);
        h
    }
}

/// A text from (`x`, `y`) wrapped at `width`; a grey one for a `note`. Its bottom.
unsafe fn add_text(
    dlg: HWND,
    st: &mut Wizard<'_>,
    id: u16,
    text: &str,
    (x, y, width): (i32, i32, i32),
    note: bool,
) -> i32 {
    unsafe {
        let h = add(dlg, st, w!("STATIC"), id, C, text);
        if note {
            SetWindowLongPtrW(h, GWLP_USERDATA, NOTE);
        }
        let height = text_height(h, width);
        place(h, x, y, width, height);
        y + height
    }
}

/// The page's bold heading: its bottom.
unsafe fn add_heading(dlg: HWND, st: &mut Wizard<'_>, text: &str, x: i32, y: i32, width: i32) -> i32 {
    unsafe {
        let h = add(dlg, st, w!("STATIC"), ID_HEADING, C, &plain(text));
        if !st.bold.is_null() {
            send(h, WM_SETFONT, st.bold as usize, 0);
        }
        let height = text_height(h, width);
        place(h, x, y, width, height);
        y + height + dy(dlg, 6)
    }
}

/// Option buttons, each with its note under it; `after` adds what goes under choice `i`'s
/// note. The bottom.
unsafe fn add_options(
    dlg: HWND,
    st: &mut Wizard<'_>,
    choices: &[(String, Option<&str>)],
    picked: usize,
    (x, mut y, width): (i32, i32, i32),
    mut after: impl FnMut(HWND, &mut Wizard<'_>, usize, i32) -> i32,
) -> i32 {
    unsafe {
        let box_w = dx(dlg, INDENT);
        for (i, (text, note)) in choices.iter().enumerate() {
            let group = if i == 0 { WS_GROUP } else { 0 };
            let style = TAB | group | (BS_AUTORADIOBUTTON | BS_MULTILINE) as u32;
            let h = add(dlg, st, w!("BUTTON"), ID_RADIO + i as u16, style, text);
            let height = (text_height(h, width - box_w) + dy(dlg, 1)).max(dy(dlg, 10));
            place(h, x, y, width, height);
            send(h, BM_SETCHECK, (i == picked) as usize, 0);
            y += height + dy(dlg, 1);
            if let Some(note) = note {
                y = add_text(dlg, st, ID_RADIO_NOTE + i as u16, note, (x + box_w, y, width - box_w), true);
            }
            y = after(dlg, st, i, y) + dy(dlg, 5);
        }
        y
    }
}

/// The picked option button of the page's `count`.
unsafe fn picked(dlg: HWND, count: usize, default: usize) -> usize {
    unsafe { (0..count).find(|&i| checked(item(dlg, ID_RADIO + i as u16))).unwrap_or(default) }
}

/// A read-only report from `top` with Copy Report under it, down to the page's bottom.
unsafe fn add_report(dlg: HWND, st: &mut Wizard<'_>, text: &str, x: i32, top: i32, width: i32) {
    unsafe {
        let (bh, bw) = (dy(dlg, 14), dx(dlg, 70));
        let bottom = content_bottom(dlg);
        let style = TAB | WS_BORDER | WS_VSCROLL | (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32;
        let edit = add(dlg, st, w!("EDIT"), ID_REPORT, style, &edit_text(text));
        place(edit, x, top, width, (bottom - bh - dy(dlg, 4) - top).max(dy(dlg, 20)));
        let copy = add(dlg, st, w!("BUTTON"), ID_COPY, TAB | BS_PUSHBUTTON as u32, tr!(ImportCopyReport));
        place(copy, x, bottom - bh, bw, bh);
        st.report = text.to_owned();
    }
}

/// Makes the page `st.page`'s controls, in place of the last page's.
unsafe fn build_page(dlg: HWND, st: &mut Wizard<'_>) {
    unsafe {
        for h in st.controls.drain(..) {
            DestroyWindow(h);
        }
        st.report.clear();
        let (x, width) = (dx(dlg, MARGIN), dx(dlg, IM_W as i32 - 2 * MARGIN));
        let mut y = dy(dlg, 8);
        let mut next = true;
        let mut default = ID_NEXT;
        match st.page {
            Page::Source => {
                y = add_heading(dlg, st, tr!(ImportFromWhere), x, y, width);
                let choices: Vec<_> = st.sources.iter().map(|s| (s.text().to_owned(), s.note())).collect();
                add_options(dlg, st, &choices, st.source, (x, y, width), |_, _, _, y| y);
            }
            Page::Guide => {
                let source = st.sources[st.source];
                y = add_heading(dlg, st, source.text(), x, y, width);
                y = add_text(dlg, st, ID_TEXT, source.guide().unwrap_or_default(), (x, y, width), false);
                y += dy(dlg, 8);
                let (bh, bw) = (dy(dlg, 14), dx(dlg, 100));
                let style = TAB | BS_PUSHBUTTON as u32;
                let choose = add(dlg, st, w!("BUTTON"), ID_CHOOSE, style, tr!(ImportChooseZip));
                place(choose, x, y, bw, bh);
                if guide::url().is_some() {
                    let more = add(dlg, st, w!("BUTTON"), ID_MORE, style, tr!(ImportGuideMore));
                    place(more, x + bw + dx(dlg, 6), y, dx(dlg, 70), bh);
                }
                next = false;
                default = ID_CHOOSE;
            }
            Page::StoreProfile => {
                y = add_heading(dlg, st, tr!(ImportSourceStore), x, y, width);
                let label = add(dlg, st, w!("STATIC"), ID_COMBO_LABEL, C, tr!(ImportStoreProfile));
                let lw = dx(dlg, 60);
                place(label, x, y + dy(dlg, 2), lw, dy(dlg, 10));
                let style = TAB | WS_VSCROLL | CBS_DROPDOWNLIST as u32;
                let combo = add(dlg, st, w!("COMBOBOX"), ID_COMBO, style, "");
                place(combo, x + lw, y, dx(dlg, 140), dy(dlg, 100));
                for name in &st.store_profiles {
                    let w = wide(name.as_deref().unwrap_or(tr!(MenuProfileDefault)));
                    send(combo, CB_ADDSTRING, 0, w.as_ptr() as LPARAM);
                }
                send(combo, CB_SETCURSEL, st.store_profile, 0);
            }
            Page::Refused => {
                let text = st.refused.clone();
                add_report(dlg, st, &text, x, y, width);
                next = false;
                default = ID_BACK;
            }
            Page::Opened => {
                let (about, warnings) = match &st.opened {
                    Some(o) => (o.about(), o.warnings()),
                    None => (String::new(), None),
                };
                y = add_text(dlg, st, ID_TEXT, &about, (x, y, width), false) + dy(dlg, 6);
                if let Some(w) = warnings {
                    add_report(dlg, st, &w, x, y, width);
                }
            }
            Page::Paths => build_paths(dlg, st, x, y, width),
            Page::How => {
                y = add_heading(dlg, st, tr!(ImportHow), x, y, width);
                let choices = [
                    (tr!(ImportAddOnly).to_owned(), Some(tr!(ImportAddOnlyNote))),
                    (tr!(ImportNewProfile).to_owned(), Some(tr!(ImportNewProfileNote))),
                    (tr!(ImportReplace).to_owned(), Some(tr!(ImportReplaceNote))),
                ];
                let name = st.name.clone();
                add_options(dlg, st, &choices, st.how, (x, y, width), |dlg, st, i, y| {
                    if i != HOW_NEW {
                        return y;
                    }
                    let indent = dx(dlg, INDENT);
                    let y = add_text(
                        dlg,
                        st,
                        ID_NAME_LABEL,
                        tr!(ProfileNewPrompt),
                        (x + indent, y + dy(dlg, 3), width - indent),
                        false,
                    );
                    let style = TAB | WS_BORDER | ES_AUTOHSCROLL as u32;
                    let edit = add(dlg, st, w!("EDIT"), ID_NAME, style, &name);
                    place(edit, x + indent, y + dy(dlg, 1), dx(dlg, 140), dy(dlg, 12));
                    y + dy(dlg, 14)
                });
                name_enabled(dlg, st.how == HOW_NEW);
                next = false;
                default = ID_GO;
            }
        }
        let last = st.page == Page::How;
        EnableWindow(item(dlg, ID_BACK), !st.history.is_empty() as i32);
        ShowWindow(item(dlg, ID_NEXT), if last { SW_HIDE } else { SW_SHOW });
        ShowWindow(item(dlg, ID_GO), if last { SW_SHOW } else { SW_HIDE });
        EnableWindow(item(dlg, ID_NEXT), next as i32);
        if default == ID_BACK && st.history.is_empty() {
            default = ID_CANCEL;
        }
        send(dlg, DM_SETDEFID, default as usize, 0);
        SetFocus(item(dlg, default));
        windows_sys::Win32::Graphics::Gdi::InvalidateRect(dlg, null(), 1);
    }
}

/// The folders page: its text, the columns' headings and a row per folder, scrolled by rows
/// when they do not all fit.
unsafe fn build_paths(dlg: HWND, st: &mut Wizard<'_>, x: i32, y: i32, width: i32) {
    unsafe {
        let mut y = add_text(dlg, st, ID_TEXT, tr!(ImportPathsIntro), (x, y, width), false) + dy(dlg, 6);
        let cols = columns(dlg, x, width);
        let head = dy(dlg, 10);
        let style = C;
        let h = add(dlg, st, w!("STATIC"), ID_COL_FROM, style, tr!(ImportPathsFrom));
        place(h, cols.from.0, y, cols.from.1, head);
        let h = add(dlg, st, w!("STATIC"), ID_COL_TO, style, tr!(ImportPathsTo));
        place(h, cols.to.0, y, cols.to.1, head);
        let h = add(dlg, st, w!("STATIC"), ID_COL_USES, style | SS_RIGHT, tr!(ImportPathsUses));
        place(h, cols.uses.0 - dx(dlg, 20), y, cols.uses.1 + dx(dlg, 20), head);
        y += head + dy(dlg, 2);
        let rows = st.rows.clone();
        for (r, row) in rows.iter().enumerate() {
            let ro = TAB | WS_BORDER | (ES_AUTOHSCROLL | ES_READONLY) as u32;
            add(dlg, st, w!("EDIT"), row_id(r, ROW_FROM), ro, &row.from);
            let edit = TAB | WS_BORDER | ES_AUTOHSCROLL as u32;
            let answer = st.answers.get(r).cloned().unwrap_or_default();
            add(dlg, st, w!("EDIT"), row_id(r, ROW_TO), edit, &answer);
            add(
                dlg,
                st,
                w!("BUTTON"),
                row_id(r, ROW_BROWSE),
                TAB | BS_PUSHBUTTON as u32,
                tr!(ImportPathsBrowse),
            );
            add(dlg, st, w!("STATIC"), row_id(r, ROW_USES), C | SS_RIGHT, &row.uses.to_string());
            if let Some(note) = row.note {
                let h = add(dlg, st, w!("STATIC"), row_id(r, ROW_NOTE), C, note);
                SetWindowLongPtrW(h, GWLP_USERDATA, NOTE);
            }
        }
        let bar = add(dlg, st, w!("SCROLLBAR"), ID_SCROLL, WS_CHILD | SBS_VERT as u32, "");
        place(bar, x + width - dx(dlg, 9), y, dx(dlg, 9), content_bottom(dlg) - y);
        st.first_row = st.first_row.min(rows.len().saturating_sub(1));
        layout_rows(dlg, st, y);
    }
}

/// The folders page's columns: x and width of each, in pixels.
struct Columns {
    from: (i32, i32),
    to: (i32, i32),
    browse: (i32, i32),
    uses: (i32, i32),
}

unsafe fn columns(dlg: HWND, x: i32, width: i32) -> Columns {
    unsafe {
        let gap = dx(dlg, 4);
        let (bar, browse, uses) = (dx(dlg, 11), dx(dlg, 46), dx(dlg, 22));
        let rest = width - bar - browse - uses - 3 * gap;
        let from_w = rest * 45 / 100;
        let to_w = rest - from_w - gap;
        let to_x = x + from_w + gap;
        let browse_x = to_x + to_w + gap;
        let uses_x = browse_x + browse + gap;
        Columns { from: (x, from_w), to: (to_x, to_w), browse: (browse_x, browse), uses: (uses_x, uses) }
    }
}

/// Shows the rows from `st.first_row` that fit from `top` down, hides the others and sets the
/// scroll bar.
unsafe fn layout_rows(dlg: HWND, st: &mut Wizard<'_>, top: i32) {
    unsafe {
        let (x, width) = (dx(dlg, MARGIN), dx(dlg, IM_W as i32 - 2 * MARGIN));
        let cols = columns(dlg, x, width);
        let bottom = content_bottom(dlg);
        let line = dy(dlg, 12);
        let mut y = top;
        let mut shown = 0;
        let n = st.rows.len();
        let mut full = false;
        for r in 0..n {
            let height = row_height(dlg, r, width - dx(dlg, 11));
            // the first row shown always is, however tall
            let fits = r >= st.first_row && !full && (r == st.first_row || y + height <= bottom);
            if r > st.first_row && !fits {
                full = true;
            }
            let ids = [ROW_FROM, ROW_TO, ROW_BROWSE, ROW_USES, ROW_NOTE].map(|p| item(dlg, row_id(r, p)));
            for h in ids {
                if !h.is_null() {
                    ShowWindow(h, if fits { SW_SHOW } else { SW_HIDE });
                }
            }
            if !fits {
                continue;
            }
            place(ids[0], cols.from.0, y, cols.from.1, line);
            place(ids[1], cols.to.0, y, cols.to.1, line);
            place(ids[2], cols.browse.0, y - dy(dlg, 1), cols.browse.1, line + dy(dlg, 2));
            place(ids[3], cols.uses.0, y + dy(dlg, 2), cols.uses.1, dy(dlg, 9));
            if !ids[4].is_null() {
                let nw = width - dx(dlg, 11);
                place(ids[4], cols.from.0, y + line + dy(dlg, 2), nw, height - line - dy(dlg, 5));
            }
            y += height;
            shown += 1;
        }
        st.shown_rows = shown.max(1);
        let bar = item(dlg, ID_SCROLL);
        let all_fit = st.first_row == 0 && shown == n;
        let mut si: SCROLLINFO = zeroed();
        si.cbSize = size_of::<SCROLLINFO>() as u32;
        si.fMask = SIF_ALL;
        si.nMin = 0;
        si.nMax = n.saturating_sub(1) as i32;
        si.nPage = st.shown_rows as u32;
        si.nPos = st.first_row as i32;
        SetScrollInfo(bar, SB_CTL, &si, 1);
        ShowWindow(bar, if all_fit { SW_HIDE } else { SW_SHOW });
        windows_sys::Win32::Graphics::Gdi::InvalidateRect(dlg, null(), 1);
    }
}

/// A row's height: its line, its note when it has one, and the gap under it.
unsafe fn row_height(dlg: HWND, r: usize, width: i32) -> i32 {
    unsafe {
        let note = item(dlg, row_id(r, ROW_NOTE));
        let note_h = if note.is_null() { 0 } else { text_height(note, width) + dy(dlg, 2) };
        dy(dlg, 12) + note_h + dy(dlg, 5)
    }
}

/// The folders page's scroll bar or wheel moved by `code`.
unsafe fn scrolled(dlg: HWND, st: &mut Wizard<'_>, code: i32) {
    unsafe {
        if st.page != Page::Paths {
            return;
        }
        let bar = item(dlg, ID_SCROLL);
        let n = st.rows.len();
        let page = st.shown_rows.max(1);
        let max_first = n.saturating_sub(page);
        let first = st.first_row;
        let new = match code {
            SB_LINEUP => first.saturating_sub(1),
            SB_LINEDOWN => first + 1,
            SB_PAGEUP => first.saturating_sub(page),
            SB_PAGEDOWN => first + page,
            SB_THUMBTRACK | SB_THUMBPOSITION => {
                let mut si: SCROLLINFO = zeroed();
                si.cbSize = size_of::<SCROLLINFO>() as u32;
                si.fMask = SIF_TRACKPOS;
                GetScrollInfo(bar, SB_CTL, &mut si);
                si.nTrackPos.max(0) as usize
            }
            _ => return,
        }
        .min(max_first);
        if new != first {
            st.first_row = new;
            let mut r: RECT = zeroed();
            GetWindowRect(bar, &mut r);
            let mut top = windows_sys::Win32::Foundation::POINT { x: r.left, y: r.top };
            windows_sys::Win32::Graphics::Gdi::ScreenToClient(dlg, &mut top);
            layout_rows(dlg, st, top.y);
        }
    }
}

unsafe fn name_enabled(dlg: HWND, on: bool) {
    unsafe {
        EnableWindow(item(dlg, ID_NAME), on as i32);
        EnableWindow(item(dlg, ID_NAME_LABEL), on as i32);
    }
}

/// Keeps what the page shown has: the choices and answers come back with Back.
unsafe fn read_page(dlg: HWND, st: &mut Wizard<'_>) {
    unsafe {
        match st.page {
            Page::Source => st.source = picked(dlg, st.sources.len(), st.source),
            Page::StoreProfile => {
                let i = send(item(dlg, ID_COMBO), CB_GETCURSEL, 0, 0);
                if i >= 0 {
                    st.store_profile = i as usize;
                }
            }
            Page::Paths => {
                st.answers = (0..st.rows.len()).map(|r| window_text(item(dlg, row_id(r, ROW_TO)))).collect();
            }
            Page::How => {
                st.how = picked(dlg, 3, st.how);
                st.name = window_text(item(dlg, ID_NAME));
            }
            Page::Guide | Page::Refused | Page::Opened => {}
        }
    }
}

/// Shows `page`, Back returning to this one.
unsafe fn go(dlg: HWND, st: &mut Wizard<'_>, page: Page) {
    unsafe {
        read_page(dlg, st);
        st.history.push(st.page);
        st.page = page;
        build_page(dlg, st);
    }
}

/// The buttons. A box or picker opened here runs the dialog's messages while the state is
/// lent: those are turned away (`dialogs::with_state`), and the page is drawn again after.
unsafe fn command(dlg: HWND, st: &mut Wizard<'_>, id: u16) -> bool {
    unsafe {
        match id {
            ID_CANCEL => {
                EndDialog(dlg, IDCANCEL as isize);
            }
            ID_BACK => {
                if let Some(page) = st.history.pop() {
                    read_page(dlg, st);
                    st.page = page;
                    build_page(dlg, st);
                }
            }
            ID_NEXT => next(dlg, st),
            ID_GO if st.page == Page::How => import(dlg, st),
            ID_CHOOSE => choose_zip(dlg, st),
            ID_MORE => {
                if let Some(url) = guide::url() {
                    crate::app::open_url(dlg, &url);
                }
            }
            ID_COPY => {
                dialogs::set_clipboard_text(dlg, &st.report);
            }
            _ if st.page == Page::How && (ID_RADIO..ID_RADIO + 3).contains(&id) => {
                name_enabled(dlg, id == ID_RADIO + HOW_NEW as u16);
            }
            _ if st.page == Page::Paths && id >= ID_ROW && (id - ID_ROW) % 5 == ROW_BROWSE => {
                let r = ((id - ID_ROW) / 5) as usize;
                let Some(row) = st.rows.get(r) else { return true };
                let edit = item(dlg, row_id(r, ROW_TO));
                let now = window_text(edit);
                let title = tr!(ImportPathsNeeded, folder = row.from);
                if let Some(p) = crate::create::pick_folder_at(dlg, &title, Some(&now)) {
                    set_text(edit, &p);
                }
            }
            _ => return false,
        }
        true
    }
}

unsafe fn next(dlg: HWND, st: &mut Wizard<'_>) {
    unsafe {
        read_page(dlg, st);
        match st.page {
            Page::Source => match st.sources.get(st.source).copied() {
                Some(Source::File) => choose_zip(dlg, st),
                Some(Source::StoreCopy) if st.store_profiles.len() > 1 => go(dlg, st, Page::StoreProfile),
                Some(Source::StoreCopy) => open_store(dlg, st),
                Some(Source::Regular | Source::Elsewhere) => go(dlg, st, Page::Guide),
                None => {}
            },
            Page::StoreProfile => open_store(dlg, st),
            Page::Opened => {
                let Some(opened) = &st.opened else { return };
                let roots = opened.roots(true);
                if wizard::needs_paths(&roots) {
                    let rows = wizard::path_rows(&roots);
                    // answers typed before Back stay while the backup is the same one
                    if st.rows != rows {
                        st.answers = rows.iter().map(|r| r.to.clone()).collect();
                        st.first_row = 0;
                    }
                    st.rows = rows;
                    st.roots = roots;
                    go(dlg, st, Page::Paths);
                } else {
                    st.mapped = Some(opened.backup.clone());
                    go(dlg, st, Page::How);
                }
            }
            Page::Paths => match wizard::check_paths(&st.roots, &st.answers, true) {
                Err(e) => dialogs::error(dlg, &e),
                Ok(mapping) => {
                    let Some(opened) = &st.opened else { return };
                    let mut b = opened.backup.clone();
                    rookparcel_frontend::backup::paths::apply(&mut b, &mapping, true);
                    st.mapped = Some(b);
                    go(dlg, st, Page::How);
                }
            },
            Page::Guide | Page::Refused | Page::How => {}
        }
    }
}

/// Choose the Backup (or Next on "A backup file"): the picker, then the zip read and checked.
unsafe fn choose_zip(dlg: HWND, st: &mut Wizard<'_>) {
    unsafe {
        let Some(path) = pick_zip(dlg, tr!(ImportOpenTitle), false, "") else { return };
        let r = waiting(|| wizard::open_zip(&path));
        opened(dlg, st, r);
    }
}

/// The Store copy's profile picked, read and checked.
unsafe fn open_store(dlg: HWND, st: &mut Wizard<'_>) {
    unsafe {
        let Some(root) = st.store_root.clone() else { return };
        let name = st.store_profiles.get(st.store_profile).cloned().flatten();
        let now = rookparcel_core::util::time::unix_now();
        let r = waiting(|| wizard::open_store(&sources::store_layout(&root, name.as_deref()), now));
        opened(dlg, st, r);
    }
}

/// `f` with the wait cursor.
fn waiting<R>(f: impl FnOnce() -> R) -> R {
    unsafe {
        let old = SetCursor(LoadCursorW(null_mut(), IDC_WAIT));
        let r = f();
        SetCursor(old);
        r
    }
}

/// The next page for a backup read: what it is, or why it is refused.
unsafe fn opened(dlg: HWND, st: &mut Wizard<'_>, r: Result<Opened, Refusal>) {
    unsafe {
        match r {
            Ok(o) => {
                st.opened = Some(o);
                st.mapped = None;
                go(dlg, st, Page::Opened);
            }
            Err(Refusal::Report(text)) => {
                st.refused = text;
                go(dlg, st, Page::Refused);
            }
            Err(Refusal::Message(m)) => dialogs::error(dlg, &m),
        }
    }
}

/// Import: the way chosen, its question, and the wizard's answer.
unsafe fn import(dlg: HWND, st: &mut Wizard<'_>) {
    unsafe {
        read_page(dlg, st);
        let target = match st.how {
            HOW_NEW => {
                let root = crate::app::app_root();
                match wizard::check_profile_name(&st.name, |n| profile::within(&root, Some(n)).exists()) {
                    Ok(name) => Target::NewProfile(name),
                    Err(e) => {
                        dialogs::error(dlg, &e);
                        SetFocus(item(dlg, ID_NAME));
                        return;
                    }
                }
            }
            HOW_REPLACE => Target::Replace,
            _ => Target::Add,
        };
        let Some(backup) = st.mapped.take() else { return };
        let question = wizard::confirm(&backup, &target, |k| st.known.contains(k));
        if dialogs::ask(dlg, &question) {
            st.result = Some(Import { backup, target });
            EndDialog(dlg, IDOK as isize);
        } else {
            st.mapped = Some(backup);
        }
    }
}

// ---- The Store build's AppData

/// Where Windows really keeps `path` (a folder or file under `%APPDATA%`) for the Microsoft
/// Store build: the package's private copy,
/// `%LOCALAPPDATA%\Packages\<package family name>\LocalCache\Roaming\...`, when it is there
/// (an MSIX package writes the AppData folders it makes there, `docs/work/msix.md`); else
/// `path` itself, as in every other build.
pub fn real_folder(path: &Path) -> PathBuf {
    if !STORE {
        return path.to_path_buf();
    }
    let (Some(appdata), Some(local), Some(family)) =
        (std::env::var_os("APPDATA"), std::env::var_os("LOCALAPPDATA"), package_family_name())
    else {
        return path.to_path_buf();
    };
    match packaged(path, Path::new(&appdata), Path::new(&local), &family) {
        Some(p) if p.exists() => p,
        _ => path.to_path_buf(),
    }
}

/// `path` under `appdata` as the package `family` keeps it under `local_app_data`; `None` for
/// a path elsewhere.
fn packaged(path: &Path, appdata: &Path, local_app_data: &Path, family: &str) -> Option<PathBuf> {
    let rest = path.strip_prefix(appdata).ok()?;
    Some(local_app_data.join("Packages").join(family).join("LocalCache").join("Roaming").join(rest))
}

/// This process's package family name; `None` outside a package.
fn package_family_name() -> Option<String> {
    use windows_sys::Win32::Storage::Packaging::Appx::GetCurrentPackageFamilyName;
    let mut len = 0u32;
    unsafe {
        // ERROR_INSUFFICIENT_BUFFER with the length, or APPMODEL_ERROR_NO_PACKAGE
        GetCurrentPackageFamilyName(&mut len, null_mut());
        if len == 0 || len > 1024 {
            return None;
        }
        let mut buf = vec![0u16; len as usize];
        if GetCurrentPackageFamilyName(&mut len, buf.as_mut_ptr()) != 0 {
            return None;
        }
        Some(crate::util::from_wide(&buf)).filter(|s| !s.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_store_folder_from_a_family_name() {
        let p = packaged(
            Path::new(r"C:\Users\u\AppData\Roaming\Rookparcel\profiles\work"),
            Path::new(r"C:\Users\u\AppData\Roaming"),
            Path::new(r"C:\Users\u\AppData\Local"),
            "Rookparcel_8wekyb3d8bbwe",
        );
        assert_eq!(
            p.as_deref(),
            Some(Path::new(
                r"C:\Users\u\AppData\Local\Packages\Rookparcel_8wekyb3d8bbwe\LocalCache\Roaming\Rookparcel\profiles\work"
            ))
        );
        let elsewhere = packaged(
            Path::new(r"D:\Portable\Rookparcel"),
            Path::new(r"C:\Users\u\AppData\Roaming"),
            Path::new(r"C:\Users\u\AppData\Local"),
            "Rookparcel_8wekyb3d8bbwe",
        );
        assert_eq!(elsewhere, None);
        // outside a package (the tests) the path stays
        if !STORE {
            assert_eq!(real_folder(Path::new(r"C:\x")), Path::new(r"C:\x"));
        }
    }

    #[test]
    fn headings_lose_their_access_keys() {
        assert_eq!(plain("A backup &file (.zip)"), "A backup file (.zip)");
        assert_eq!(plain("Tom && Jerry"), "Tom & Jerry");
        assert_eq!(edit_text("a\nb\r\nc"), "a\r\nb\r\nc");
    }

    #[test]
    fn the_zip_filter_has_two_pairs() {
        assert_eq!(zip_filter().matches('\0').count(), 4);
        assert!(zip_filter().starts_with("*.zip\0*.zip\0"));
    }
}
