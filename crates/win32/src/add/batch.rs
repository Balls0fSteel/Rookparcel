//! Review a group of .torrent files. Row indices in the list are positions in
//! `visible`; the batch's original indices keep checks and edits across filters.

use super::*;
use rookparcel_frontend::batch::{Batch, Filter};
use windows_sys::Win32::UI::Controls::{
    CDDS_ITEMPREPAINT, CDDS_SUBITEM, LVN_ITEMCHANGED, LVS_NOSORTHEADER, LVS_SINGLESEL,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BS_AUTORADIOBUTTON, BS_PUSHLIKE, WM_DPICHANGED, WM_GETDPISCALEDSIZE, WS_GROUP,
};

const MORE: u16 = 200;
const FIRST_FILTER: u16 = 201;
const EDIT_ROW: u16 = 205;
const RESET: u16 = 206;
const REVIEW: u16 = 207;
const SUMMARY: u16 = 208;
const WIDTH: i16 = 446;
const HEIGHT: i16 = 310;

struct Review<'a> {
    batch: &'a mut Batch,
    filter: Filter,
    visible: Vec<usize>,
    checks: HIMAGELIST,
    pending_dpi: Option<u32>,
}

pub fn show(owner: HWND, batch: &mut Batch) -> bool {
    let mut review = Review { batch, filter: Filter::All, visible: Vec::new(), checks: 0, pending_dpi: None };
    let template = template(dialogs::fit_points(owner, WIDTH, HEIGHT));
    unsafe {
        DialogBoxIndirectParamW(
            GetModuleHandleW(null()),
            template.as_ptr().cast(),
            owner,
            Some(proc_),
            &mut review as *mut _ as LPARAM,
        ) == IDOK as isize
    }
}

fn template(points: Option<u16>) -> Vec<u16> {
    const C: u32 = WS_CHILD | WS_VISIBLE;
    const TAB: u32 = C | WS_TABSTOP;
    const PUSH: u32 = TAB | BS_PUSHBUTTON as u32;
    const COMBO: u32 = TAB | WS_VSCROLL | (CBS_DROPDOWN | CBS_AUTOHSCROLL) as u32;
    const OPTION: u32 = WS_CHILD | WS_TABSTOP | BS_AUTOCHECKBOX as u32;
    let mut t = Template::with_points(WIDTH, HEIGHT, points);
    t.sizable();
    t.item(STATIC, 0xffff, C, [7, 9, 56, 10], tr!(AddSaveIn));
    t.item(COMBOBOX, ID_SAVE, COMBO, [65, 7, 351, 150], "");
    t.item(BUTTON, ID_BROWSE, PUSH, [420, 6, 19, 15], "...");
    t.item(STATIC, 0xffff, C, [7, 29, 56, 10], tr!(AddLabel));
    t.item(COMBOBOX, ID_LABEL, COMBO | CBS_SORT as u32, [65, 27, 204, 120], "");
    t.item(BUTTON, ID_START, OPTION | WS_VISIBLE, [277, 28, 162, 11], tr!(BatchStart));
    t.item(BUTTON, MORE, OPTION | WS_VISIBLE | BS_PUSHLIKE as u32, [7, 46, 135, 15], tr!(BatchMore));
    t.item(BUTTON, ID_TOP, OPTION, [7, 66, 210, 11], tr!(AddTopOfQueue));
    t.item(BUTTON, ID_SEQUENTIAL, OPTION, [223, 66, 216, 11], tr!(AddSequential));
    t.item(BUTTON, ID_SKIP, OPTION, [7, 80, 210, 11], tr!(AddSkipCheck));
    t.item(BUTTON, ID_FIRST_LAST, OPTION, [223, 80, 216, 11], tr!(AddFirstLast));
    t.item(STATIC, ID_WARN, WS_CHILD | SS_NOPREFIX, [7, 94, 432, 20], tr!(BatchWarning));
    for i in 0..4 {
        let style =
            C | (BS_AUTORADIOBUTTON | BS_PUSHLIKE) as u32 | if i == 0 { WS_GROUP | WS_TABSTOP } else { 0 };
        t.item(BUTTON, FIRST_FILTER + i, style, [7 + 109 * i as i16, 67, 105, 16], "");
    }
    let list = TAB
        | WS_GROUP
        | WS_BORDER
        | LVS_REPORT
        | LVS_SHAREIMAGELISTS
        | LVS_SINGLESEL
        | LVS_OWNERDATA
        | LVS_SHOWSELALWAYS
        | LVS_NOSORTHEADER;
    t.item(Class::Name("SysListView32"), ID_FILES, list, [7, 87, 432, 168], "");
    t.item(BUTTON, EDIT_ROW, PUSH, [7, 260, 74, 15], tr!(BatchEdit));
    t.item(BUTTON, RESET, PUSH, [85, 260, 137, 15], tr!(BatchReset));
    t.item(BUTTON, REVIEW, PUSH, [273, 260, 166, 15], tr!(BatchReview));
    t.item(STATIC, SUMMARY, C | SS_NOPREFIX | SS_CENTERIMAGE, [7, 287, 274, 16], "");
    t.item(BUTTON, IDCANCEL as u16, PUSH, [285, 287, 68, 16], tr!(BtnCancel));
    t.item(BUTTON, IDOK as u16, TAB | BS_DEFPUSHBUTTON as u32, [357, 287, 82, 16], "");
    t.finish()
}

/// Keep the action rows at the bottom. The options and warning independently
/// borrow space from the top of the list, even for an individual draft.
unsafe fn layout(dlg: HWND, st: &Review<'_>) {
    unsafe {
        let expanded = checked(dlg, MORE);
        let warn = st.batch.skips_hash_check(checked(dlg, ID_SKIP));
        for id in [ID_TOP, ID_SEQUENTIAL, ID_SKIP, ID_FIRST_LAST] {
            ShowWindow(item(dlg, id), if expanded { SW_SHOWNA } else { SW_HIDE });
        }
        let mut c: RECT = zeroed();
        GetClientRect(dlg, &mut c);
        let base = base_size(dlg);
        let (dx, dy) = (c.right - base.right, c.bottom - base.bottom);
        let options = if expanded { 28 } else { 0 };
        let offset = options + if warn { 22 } else { 0 };
        let mut dwp = BeginDeferWindowPos(16);
        let mut place = |id, [left, top, right, bottom]: [i32; 4], x, y, w, h| {
            let mut r = RECT { left, top, right, bottom };
            MapDialogRect(dlg, &mut r);
            dwp = DeferWindowPos(
                dwp,
                item(dlg, id),
                null_mut(),
                r.left + x,
                r.top + y,
                r.right + w,
                r.bottom + h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        };
        place(ID_SAVE, [65, 7, 351, 150], 0, 0, dx, 0);
        place(ID_BROWSE, [420, 6, 19, 15], dx, 0, 0, 0);
        place(ID_LABEL, [65, 27, 204, 120], 0, 0, dx, 0);
        place(ID_START, [277, 28, 162, 11], dx, 0, 0, 0);
        place(ID_WARN, [7, 66 + options, 432, 20], 0, 0, dx, 0);
        for i in 0..4 {
            let x = dx * i / 4;
            place(
                FIRST_FILTER + i as u16,
                [7 + 109 * i, 67 + offset, 105, 16],
                x,
                0,
                dx * (i + 1) / 4 - x,
                0,
            );
        }
        place(ID_FILES, [7, 87 + offset, 432, 168 - offset], 0, 0, dx, dy);
        place(EDIT_ROW, [7, 260, 74, 15], 0, dy, 0, 0);
        place(RESET, [85, 260, 137, 15], 0, dy, 0, 0);
        place(REVIEW, [273, 260, 166, 15], dx, dy, 0, 0);
        place(SUMMARY, [7, 287, 274, 16], 0, dy, dx, 0);
        place(IDCANCEL as u16, [285, 287, 68, 16], dx, dy, 0, 0);
        place(IDOK as u16, [357, 287, 82, 16], dx, dy, 0, 0);
        EndDeferWindowPos(dwp);
        ShowWindow(item(dlg, ID_WARN), if warn { SW_SHOWNA } else { SW_HIDE });
        fit_columns(item(dlg, ID_FILES));
    }
}

unsafe fn ensure_minimum(dlg: HWND) {
    unsafe {
        let mut c: RECT = zeroed();
        GetClientRect(dlg, &mut c);
        let base = base_size(dlg);
        // A programmatic resize (including the dialog manager's DPI change)
        // can bypass the tracking minimum. Negative deltas would put Review
        // over Reset and can shrink the expanded list to nothing.
        if c.right < base.right || c.bottom < base.bottom {
            let mut w: RECT = zeroed();
            GetWindowRect(dlg, &mut w);
            SetWindowPos(
                dlg,
                null_mut(),
                0,
                0,
                w.right - w.left + (base.right - c.right).max(0),
                w.bottom - w.top + (base.bottom - c.bottom).max(0),
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
            dialogs::keep_in_work_area(dlg);
        }
    }
}

unsafe fn base_size(dlg: HWND) -> RECT {
    let mut r = RECT { left: 0, top: 0, right: WIDTH.into(), bottom: HEIGHT.into() };
    unsafe { MapDialogRect(dlg, &mut r) };
    r
}

unsafe fn init(dlg: HWND, st: &mut Review<'_>) {
    unsafe {
        dialogs::app_icons(dlg);
        set_text(dlg, tr!(BatchTitle));
        init_options(dlg, &st.batch.setup);
        set_options(dlg, &st.batch.defaults);
        let lv = item(dlg, ID_FILES);
        crate::uia::label(lv, tr!(BatchTitle));
        crate::uia::label(item(dlg, ID_SAVE), tr!(AddSaveIn));
        crate::uia::label(item(dlg, ID_BROWSE), tr!(AddPickFolder));
        crate::uia::label(item(dlg, ID_LABEL), tr!(AddLabel));
        let ex = LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER | LVS_EX_LABELTIP;
        send(lv, LVM_SETEXTENDEDLISTVIEWSTYLE, ex as usize, ex as isize);
        controls::set_columns(
            lv,
            &[
                (tr!(ColName), 0, false),
                (tr!(ColSize), dlu(dlg, 58), true),
                (tr!(BatchStatus), dlu(dlg, 168), false),
            ],
        );
        send(lv, LVM_SETCALLBACKMASK, LVIS_STATEIMAGEMASK as usize, 0);
        update_checks(lv, &mut st.checks, GetDpiForWindow(lv));
        refresh(dlg, st);
        crate::fit::fit_texts(dlg, |_| Some(0));
        SetFocus(lv);
    }
}

unsafe fn selected(dlg: HWND, st: &Review<'_>) -> Option<usize> {
    let pos = unsafe { controls::first_selected(item(dlg, ID_FILES)) }?;
    st.visible.get(pos).copied().filter(|&i| !st.batch.rows[i].skipped())
}

unsafe fn actions(dlg: HWND, st: &Review<'_>) {
    unsafe {
        let row = selected(dlg, st);
        EnableWindow(item(dlg, EDIT_ROW), row.is_some() as i32);
        EnableWindow(item(dlg, RESET), row.is_some_and(|i| st.batch.rows[i].custom()) as i32);
    }
}

unsafe fn summary(dlg: HWND, st: &Review<'_>) {
    unsafe {
        let any = st.batch.rows.iter().any(|r| r.checked);
        set_text(item(dlg, SUMMARY), &st.batch.summary());
        set_text(item(dlg, IDOK as u16), &st.batch.add_text());
        EnableWindow(item(dlg, IDOK as u16), any as i32);
        EnableWindow(item(dlg, REVIEW), any as i32);
        layout(dlg, st);
        InvalidateRect(item(dlg, ID_FILES), null(), 0);
    }
}

unsafe fn refresh(dlg: HWND, st: &mut Review<'_>) {
    unsafe {
        let lv = item(dlg, ID_FILES);
        let old = selected(dlg, st);
        st.visible = st.batch.visible(st.filter);
        for (i, filter) in Filter::ALL.into_iter().enumerate() {
            let id = FIRST_FILTER + i as u16;
            set_text(item(dlg, id), &st.batch.filter_text(filter));
            set_check(dlg, id, filter == st.filter);
        }
        controls::set_count(lv, st.visible.len());
        if !st.visible.is_empty() {
            let pos = st
                .visible
                .iter()
                .position(|&i| Some(i) == old)
                .or_else(|| st.visible.iter().position(|&i| !st.batch.rows[i].skipped()))
                .unwrap_or(0);
            controls::set_state(lv, Some(pos), true, true);
            send(lv, LVM_ENSUREVISIBLE, pos, 0);
        }
        actions(dlg, st);
        summary(dlg, st);
    }
}

unsafe fn read_defaults(dlg: HWND, st: &mut Review<'_>) -> bool {
    unsafe {
        let c = &mut st.batch.defaults;
        c.save_path = match add::draft_folder(&window_text(item(dlg, ID_SAVE))) {
            Ok(path) => path,
            Err(e) => {
                dialogs::error(dlg, &e);
                SetFocus(item(dlg, ID_SAVE));
                return false;
            }
        };
        c.label = window_text(item(dlg, ID_LABEL)).trim().to_owned();
        c.start = checked(dlg, ID_START);
        c.skip_hash_check = checked(dlg, ID_SKIP);
        c.top_of_queue = checked(dlg, ID_TOP);
        c.sequential = checked(dlg, ID_SEQUENTIAL);
        c.first_last = checked(dlg, ID_FIRST_LAST);
        true
    }
}

/// Release the parent's state while the editor pumps messages, including
/// requests for the still-visible list's text.
unsafe fn edit(dlg: HWND, indices: Vec<usize>) {
    unsafe {
        for i in indices {
            let Some(Some((ti, setup))) = dialogs::with_state(dlg, |st: &mut Review<'_>| {
                let row = &st.batch.rows[i];
                if row.skipped() {
                    return None;
                }
                let mut setup = st.batch.setup.clone();
                setup.draft = Some(Box::new(st.batch.choice(i)));
                Some((row.ti.clone()?, setup))
            }) else {
                break;
            };
            let Some(c) = super::show(dlg, &ti, setup).choice else { break };
            dialogs::with_state(dlg, |st: &mut Review<'_>| st.batch.edit(i, c));
        }
        dialogs::with_state(dlg, |st: &mut Review<'_>| refresh(dlg, st));
    }
}

unsafe fn command(dlg: HWND, st: &mut Review<'_>, id: u16) -> Vec<usize> {
    unsafe {
        match id {
            ID_BROWSE => {
                if let Some(p) = crate::create::pick_folder(dlg, tr!(AddPickFolder)) {
                    set_text(item(dlg, ID_SAVE), &p);
                }
            }
            MORE | ID_SKIP => layout(dlg, st),
            id if (FIRST_FILTER..FIRST_FILTER + 4).contains(&id) => {
                st.filter = Filter::ALL[(id - FIRST_FILTER) as usize];
                refresh(dlg, st);
            }
            RESET => {
                if let Some(i) = selected(dlg, st) {
                    st.batch.reset(i);
                    refresh(dlg, st);
                }
            }
            EDIT_ROW | REVIEW if read_defaults(dlg, st) => {
                if id == REVIEW {
                    return st.batch.selected();
                }
                return selected(dlg, st).into_iter().collect();
            }
            id if id == IDOK as u16 => {
                if st.batch.rows.iter().any(|r| r.checked) && read_defaults(dlg, st) {
                    EndDialog(dlg, IDOK as isize);
                }
            }
            id if id == IDCANCEL as u16 => {
                EndDialog(dlg, IDCANCEL as isize);
            }
            _ => {}
        }
        Vec::new()
    }
}

unsafe fn display(st: &Review<'_>, info: &mut NMLVDISPINFOW) {
    let it = &mut info.item;
    let Some(&i) = st.visible.get(it.iItem as usize) else { return };
    let row = &st.batch.rows[i];
    if it.mask & LVIF_TEXT != 0 {
        let text = match it.iSubItem {
            0 => row.name.clone(),
            1 if !row.key.is_empty() => fmt::size(row.size),
            1 => String::new(),
            _ if row.custom() => format!("{} · {}", row.status.text(), tr!(BatchCustom)),
            _ => row.status.text(),
        };
        unsafe { copy_to(it.pszText, it.cchTextMax, &text) };
    }
    if it.mask & LVIF_STATE != 0 && it.iSubItem == 0 {
        let image = if row.skipped() {
            0
        } else if row.checked {
            2
        } else {
            1
        };
        it.state = (it.state & !LVIS_STATEIMAGEMASK) | (image << 12);
        it.stateMask |= LVIS_STATEIMAGEMASK;
    }
}

unsafe fn toggle(dlg: HWND, pos: usize) {
    unsafe {
        dialogs::with_state(dlg, |st: &mut Review<'_>| {
            if let Some(&i) = st.visible.get(pos) {
                st.batch.set_checked(i, !st.batch.rows[i].checked);
                summary(dlg, st);
            }
        });
    }
}

unsafe extern "system" fn proc_(dlg: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> isize {
    unsafe {
        // Windows sends WM_SIZE before finishing the font and control changes.
        // Wait for the new dialog units before fitting the list and its buttons.
        if matches!(msg, WM_GETDPISCALEDSIZE | WM_DPICHANGED) {
            dialogs::with_state(dlg, |st: &mut Review<'_>| st.pending_dpi = Some(loword(wp).into()));
        }
        if msg == dialogs::WM_APP_RESCALED {
            dialogs::keep_rescaled_on_screen(dlg);
            ensure_minimum(dlg);
            dialogs::with_state(dlg, |st: &mut Review<'_>| {
                if let Some(dpi) = st.pending_dpi.take() {
                    update_checks(item(dlg, ID_FILES), &mut st.checks, dpi);
                }
                layout(dlg, st);
                crate::fit::fit_texts(dlg, |_| Some(0));
            });
            return 1;
        }
        if let Some(r) =
            crate::theme::dialog_message(dlg, msg, wp, lp).or_else(|| dialogs::rescale_message(dlg, msg))
        {
            return r;
        }
        match msg {
            WM_INITDIALOG => {
                ensure_minimum(dlg);
                SetWindowLongPtrW(dlg, DWLP_USER, lp);
                dialogs::with_state(dlg, |st: &mut Review<'_>| init(dlg, st));
                SetForegroundWindow(dlg);
            }
            WM_SIZE if wp as u32 != SIZE_MINIMIZED => {
                dialogs::with_state(dlg, |st: &mut Review<'_>| {
                    if st.pending_dpi.is_none() {
                        layout(dlg, st);
                    }
                });
            }
            WM_DESTROY => {
                dialogs::with_state(dlg, |st: &mut Review<'_>| {
                    remove_checks(item(dlg, ID_FILES), &mut st.checks);
                });
            }
            WM_GETMINMAXINFO => {
                let mut w: RECT = zeroed();
                let mut c: RECT = zeroed();
                GetWindowRect(dlg, &mut w);
                GetClientRect(dlg, &mut c);
                let base = base_size(dlg);
                let info = &mut *(lp as *mut MINMAXINFO);
                info.ptMinTrackSize = POINT {
                    x: base.right + w.right - w.left - c.right,
                    y: base.bottom + w.bottom - w.top - c.bottom,
                };
                info.ptMaxTrackSize.x = info.ptMaxTrackSize.x.max(info.ptMinTrackSize.x);
                info.ptMaxTrackSize.y = info.ptMaxTrackSize.y.max(info.ptMinTrackSize.y);
                return 1;
            }
            WM_COMMAND => {
                let rows = dialogs::with_state(dlg, |st: &mut Review<'_>| command(dlg, st, loword(wp)));
                if let Some(rows) = rows.filter(|v| !v.is_empty()) {
                    edit(dlg, rows);
                }
            }
            WM_NOTIFY if (*(lp as *const NMHDR)).idFrom == ID_FILES as usize => {
                let nm = *(lp as *const NMHDR);
                match nm.code {
                    LVN_GETDISPINFOW => {
                        dialogs::with_state(dlg, |st: &mut Review<'_>| {
                            display(st, &mut *(lp as *mut NMLVDISPINFOW))
                        });
                    }
                    LVN_ODFINDITEMW => {
                        let found = dialogs::with_state(dlg, |st: &mut Review<'_>| {
                            controls::answer_find_item(lp, st.visible.len(), |pos| {
                                st.batch.rows[st.visible[pos]].name.as_str()
                            })
                        })
                        .unwrap_or(-1);
                        SetWindowLongPtrW(dlg, DWLP_MSGRESULT, found);
                        return 1;
                    }
                    LVN_ITEMCHANGED => {
                        dialogs::with_state(dlg, |st: &mut Review<'_>| actions(dlg, st));
                    }
                    NM_CLICK | NM_DBLCLK => {
                        if let Some((pos, part)) = tree_hit(&*(lp as *const NMITEMACTIVATE)) {
                            if part == TreePart::Check {
                                if nm.code == NM_CLICK {
                                    toggle(dlg, pos);
                                }
                            } else if nm.code == NM_DBLCLK {
                                send(dlg, WM_COMMAND, EDIT_ROW as usize, 0);
                            }
                        }
                    }
                    LVN_KEYDOWN if (*(lp as *const NMLVKEYDOWN)).wVKey == VK_SPACE => {
                        if let Some(pos) = controls::focused(nm.hwndFrom) {
                            toggle(dlg, pos);
                        }
                    }
                    NM_RETURN => {
                        send(dlg, WM_COMMAND, EDIT_ROW as usize, 0);
                    }
                    NM_CUSTOMDRAW => {
                        let cd = &mut *(lp as *mut NMLVCUSTOMDRAW);
                        let pos = cd.nmcd.dwItemSpec;
                        if cd.nmcd.dwDrawStage == CDDS_ITEMPREPAINT | CDDS_SUBITEM
                            && !controls::is_selected(nm.hwndFrom, pos)
                        {
                            dialogs::with_state(dlg, |st: &mut Review<'_>| {
                                if st.visible.get(pos).is_some_and(|&i| st.batch.rows[i].skipped()) {
                                    cd.clrText = crate::theme::sys().gray_text;
                                }
                            });
                        }
                        let r = controls::selection_custom_draw(cd);
                        SetWindowLongPtrW(dlg, DWLP_MSGRESULT, r);
                        return 1;
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        0
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{setup, torrent};
    use super::*;
    use rookparcel_core::{MockConfig, Session, Settings};
    use windows_sys::Win32::UI::Controls::{
        ICC_LISTVIEW_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateDialogIndirectParamW, GWL_STYLE, GetWindowLongW, WM_KEYDOWN,
    };

    #[test]
    fn batch_review_keeps_checks_and_edits_across_filters() {
        let path = std::env::temp_dir().join(format!("rookparcel-review-{}.torrent", std::process::id()));
        std::fs::write(&path, torrent("Test", &[("item", 150)], "")).unwrap();
        let session = Session::start_mock(
            Settings::default(),
            MockConfig { initial_torrents: 0, ..Default::default() },
        );
        let mut batch =
            Batch::load(vec![path.clone(), path.clone()], setup(), |_| false, &session.handle(), false);
        std::fs::remove_file(path).unwrap();
        let mut choice = batch.choice(0);
        choice.label = "Custom".into();
        choice.skip_hash_check = true;
        batch.edit(0, choice);
        let mut review = Review {
            batch: &mut batch,
            filter: Filter::All,
            visible: Vec::new(),
            checks: 0,
            pending_dpi: None,
        };
        let template = template(None);
        unsafe {
            InitCommonControlsEx(&INITCOMMONCONTROLSEX {
                dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_LISTVIEW_CLASSES,
            });
            let dlg = CreateDialogIndirectParamW(
                GetModuleHandleW(null()),
                template.as_ptr().cast(),
                null_mut(),
                Some(proc_),
                &mut review as *mut _ as LPARAM,
            );
            assert!(!dlg.is_null());
            let _window = crate::util::TestWindow(dlg);
            let lv = item(dlg, ID_FILES);
            let click = |id: u16| {
                send(dlg, WM_COMMAND, id as usize, 0);
            };
            let space = || {
                send(lv, WM_KEYDOWN, VK_SPACE as usize, 0);
            };
            let enabled = |id| IsWindowEnabled(item(dlg, id)) != 0;
            let warning = || GetWindowLongW(item(dlg, ID_WARN), GWL_STYLE) as u32 & WS_VISIBLE != 0;
            assert!(warning());
            assert_eq!(review.visible, [0, 1]);
            assert!(enabled(RESET));
            space();
            assert!(!warning());
            assert!(review.batch.selected().is_empty());
            assert!(!enabled(REVIEW) && !enabled(IDOK as u16));
            click(FIRST_FILTER + 3);
            assert_eq!(review.visible, [1]);
            assert!(!enabled(EDIT_ROW) && !enabled(RESET));
            space();
            assert!(review.batch.selected().is_empty());
            click(FIRST_FILTER + 1);
            assert_eq!(review.visible, [0]);
            assert!(enabled(RESET));
            click(RESET);
            assert!(!review.batch.rows[0].custom());
            space();
            assert_eq!(review.batch.selected(), [0]);
            assert!(enabled(REVIEW) && enabled(IDOK as u16));
            let closed = rect_in(dlg, lv);
            set_check(dlg, MORE, true);
            click(MORE);
            let open = rect_in(dlg, lv);
            assert!(open.top > closed.top && open.bottom.abs_diff(closed.bottom) <= 1);
            set_check(dlg, ID_SKIP, true);
            click(ID_SKIP);
            set_check(dlg, MORE, false);
            click(MORE);
            assert!(warning());
            let mut r: RECT = zeroed();
            GetWindowRect(dlg, &mut r);
            SetWindowPos(
                dlg,
                null_mut(),
                0,
                0,
                r.right - r.left + 210,
                r.bottom - r.top + 100,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOMOVE,
            );
            let wide = rect_in(dlg, lv);
            assert_eq!(wide.right - closed.right, 210);
            assert!((wide.bottom - closed.bottom).abs_diff(100) <= 1);
            assert!(rect_in(dlg, item(dlg, ID_WARN)).bottom <= rect_in(dlg, item(dlg, FIRST_FILTER)).top);
            set_check(dlg, ID_TOP, true);
            set_text(item(dlg, ID_LABEL), " A label ");
            assert!(read_defaults(dlg, &mut review));
            assert_eq!(review.batch.choice(0).label, "A label");
            assert!(review.batch.choice(0).top_of_queue);
            set_check(dlg, MORE, true);
            click(MORE);
            SetWindowPos(dlg, null_mut(), 0, 0, 320, 220, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
            assert!(rect_in(dlg, item(dlg, RESET)).right <= rect_in(dlg, item(dlg, REVIEW)).left);
            assert!(rect_in(dlg, lv).bottom > rect_in(dlg, lv).top);
            check_rescale(dlg);
        }
    }

    /// Simulate the message sequence on a single-monitor test desktop. A WM_SIZE
    /// while Windows is positioning controls must not apply the old dialog units.
    unsafe fn check_rescale(dlg: HWND) {
        use windows_sys::Win32::Foundation::SIZE;
        use windows_sys::Win32::UI::Controls::{ImageList_GetIconSize, LVM_GETIMAGELIST};
        unsafe {
            let lv = item(dlg, ID_FILES);
            for dpi in [192, 96] {
                let mut size: SIZE = zeroed();
                send(dlg, WM_GETDPISCALEDSIZE, dpi as usize, &mut size as *mut _ as LPARAM);
                let flags = SWP_NOZORDER | SWP_NOACTIVATE;
                SetWindowPos(lv, null_mut(), 3, 5, 400, 180, flags);
                send(dlg, WM_SIZE, 0, 0);
                assert_eq!(rect_in(dlg, lv).top, 5);
                let mut r: RECT = zeroed();
                GetWindowRect(dlg, &mut r);
                send(dlg, WM_DPICHANGED, dpi as usize * 0x10001, &mut r as *mut _ as LPARAM);
                send(dlg, dialogs::WM_APP_RESCALED, 0, 0);
                let checks = send(lv, LVM_GETIMAGELIST, LVSIL_STATE as usize, 0);
                let (mut w, mut h) = (0, 0);
                assert_ne!(ImageList_GetIconSize(checks, &mut w, &mut h), 0);
                assert_eq!((w, h), (scale(16, dpi), scale(16, dpi)));
                assert!(rect_in(dlg, lv).top >= rect_in(dlg, item(dlg, FIRST_FILTER)).bottom);
                GetClientRect(lv, &mut r);
                let widths: i32 = (0..3).map(|i| send(lv, LVM_GETCOLUMNWIDTH, i, 0) as i32).sum();
                assert_eq!(widths, r.right);
            }
        }
    }
}
