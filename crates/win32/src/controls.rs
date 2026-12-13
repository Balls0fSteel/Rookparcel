//! Report-style list views (the torrent list and the detail tabs) and their columns.

use std::mem::zeroed;
use std::sync::atomic::{AtomicBool, Ordering};

use rookparcel_frontend::typeahead;
use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    CreateSolidBrush, DT_END_ELLIPSIS, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, DeleteObject,
    DrawFocusRect, DrawTextW, FillRect, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows_sys::Win32::UI::Controls::{
    CDDS_ITEMPOSTPAINT, CDDS_ITEMPREPAINT, CDDS_PREPAINT, CDDS_SUBITEM, CDIS_FOCUS, CDIS_SELECTED,
    CDRF_DODEFAULT, CDRF_NOTIFYITEMDRAW, CDRF_NOTIFYPOSTPAINT, CDRF_NOTIFYSUBITEMDRAW, CDRF_SKIPDEFAULT,
    HDF_SORTDOWN, HDF_SORTUP, HDI_FORMAT, HDITEMW, HDM_GETITEMW, HDM_SETITEMW, LVCF_FMT, LVCF_SUBITEM,
    LVCF_TEXT, LVCF_WIDTH, LVCFMT_JUSTIFYMASK, LVCFMT_LEFT, LVCFMT_RIGHT, LVCOLUMNW, LVFI_PARTIAL,
    LVFI_STRING, LVFI_SUBSTRING, LVFI_WRAP, LVIR_BOUNDS, LVIR_LABEL, LVIS_FOCUSED, LVIS_SELECTED, LVITEMW,
    LVM_DELETECOLUMN, LVM_GETCOLUMNORDERARRAY, LVM_GETCOLUMNW, LVM_GETCOLUMNWIDTH, LVM_GETHEADER,
    LVM_GETITEMRECT, LVM_GETITEMSTATE, LVM_GETITEMTEXTW, LVM_GETNEXTITEM, LVM_GETSELECTEDCOUNT,
    LVM_GETSUBITEMRECT, LVM_INSERTCOLUMNW, LVM_SETCOLUMNORDERARRAY, LVM_SETEXTENDEDLISTVIEWSTYLE,
    LVM_SETITEMCOUNT, LVM_SETITEMSTATE, LVNI_FOCUSED, LVNI_SELECTED, LVS_EX_DOUBLEBUFFER,
    LVS_EX_FULLROWSELECT, LVS_EX_HEADERDRAGDROP, LVS_EX_INFOTIP, LVS_EX_LABELTIP, LVS_OWNERDATA, LVS_REPORT,
    LVS_SHAREIMAGELISTS, LVS_SHOWSELALWAYS, LVSICF_NOINVALIDATEALL, LVSICF_NOSCROLL, NMLVCUSTOMDRAW,
    NMLVFINDITEMW, WC_LISTVIEWW,
};
use windows_sys::Win32::UI::Controls::{
    HIMAGELIST, ImageList_GetIconSize, TVM_GETIMAGELIST, TVM_GETINDENT, TVM_SETIMAGELIST, TVM_SETINDENT,
    TVSIL_NORMAL,
};
#[cfg(test)]
use windows_sys::Win32::UI::Controls::{ImageList_Destroy, TVS_HASBUTTONS, TVS_LINESATROOT, WC_TREEVIEWW};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging::{WS_CHILD, WS_CLIPSIBLINGS, WS_EX_CLIENTEDGE, WS_TABSTOP};

use crate::util::{child, from_wide_ptr, scale, send, wide};

/// Creates an owner-data report list view (the frontend keeps the rows).
pub unsafe fn create_report(parent: HWND, id: usize, header_drag: bool) -> HWND {
    unsafe {
        let lv = child(
            parent,
            WC_LISTVIEWW,
            "",
            // shared image lists: the state icons are the window's (see `app::apply_dpi`)
            WS_CHILD
                | WS_CLIPSIBLINGS
                | WS_TABSTOP
                | LVS_REPORT
                | LVS_OWNERDATA
                | LVS_SHOWSELALWAYS
                | LVS_SHAREIMAGELISTS,
            WS_EX_CLIENTEDGE,
            id,
        );
        let mut ex = LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER | LVS_EX_LABELTIP;
        if header_drag {
            // (the Files tab: also a flagged file's reasons as its tip, D93)
            ex |= LVS_EX_HEADERDRAGDROP | LVS_EX_INFOTIP;
        }
        send(lv, LVM_SETEXTENDEDLISTVIEWSTYLE, ex as usize, ex as isize);
        lv
    }
}

/// Replaces all columns. `cols` are (title, width in pixels, right-aligned).
pub unsafe fn set_columns(lv: HWND, cols: &[(&str, i32, bool)]) {
    unsafe {
        while send(lv, LVM_DELETECOLUMN, 0, 0) != 0 {}
        for (i, &(title, width, right)) in cols.iter().enumerate() {
            let mut text = wide(title);
            let mut c: LVCOLUMNW = zeroed();
            c.mask = LVCF_TEXT | LVCF_WIDTH | LVCF_FMT | LVCF_SUBITEM;
            c.fmt = if right { LVCFMT_RIGHT } else { LVCFMT_LEFT };
            c.cx = width;
            c.pszText = text.as_mut_ptr();
            c.iSubItem = i as i32;
            send(lv, LVM_INSERTCOLUMNW, i, &c as *const _ as LPARAM);
        }
    }
}

/// Column indices in display order (after header drag-and-drop) and their widths in pixels.
pub unsafe fn column_layout(lv: HWND, count: usize) -> Vec<(usize, i32)> {
    unsafe {
        let mut order = vec![0i32; count];
        if count == 0 || send(lv, LVM_GETCOLUMNORDERARRAY, count, order.as_mut_ptr() as LPARAM) == 0 {
            order = (0..count as i32).collect();
        }
        order.into_iter().map(|i| (i as usize, send(lv, LVM_GETCOLUMNWIDTH, i as usize, 0) as i32)).collect()
    }
}

/// Puts the columns in display `order` (column indexes, left to right; one per column).
pub unsafe fn set_column_order(lv: HWND, order: &[usize]) {
    let order: Vec<i32> = order.iter().map(|&c| c as i32).collect();
    unsafe { send(lv, LVM_SETCOLUMNORDERARRAY, order.len(), order.as_ptr() as LPARAM) };
}

/// Shows the sort arrow on column `col` (and clears the others).
pub unsafe fn set_sort_arrow(lv: HWND, count: usize, col: Option<usize>, descending: bool) {
    unsafe {
        let header = send(lv, LVM_GETHEADER, 0, 0) as HWND;
        for i in 0..count {
            let mut item: HDITEMW = zeroed();
            item.mask = HDI_FORMAT;
            send(header, HDM_GETITEMW, i, &mut item as *mut _ as LPARAM);
            item.fmt &= !(HDF_SORTUP | HDF_SORTDOWN);
            if col == Some(i) {
                item.fmt |= if descending { HDF_SORTDOWN } else { HDF_SORTUP };
            }
            send(header, HDM_SETITEMW, i, &item as *const _ as LPARAM);
        }
    }
}

/// In dark the list view's `DarkMode_Explorer` class pads its cells more than the plain list
/// does, so a right-aligned number that fits in light ("7.71 GB" in a 70 px Size column) comes
/// out as "7.71 ..."; the cell's text is drawn here instead, with the plain list's padding, and
/// the default drawing skipped. Left-aligned cells keep their position under the class, so they
/// are left to the control. `None` while light, for left-aligned cells and outside a paint.
pub unsafe fn dark_cell_text(cd: &mut NMLVCUSTOMDRAW) -> Option<LRESULT> {
    if !crate::theme::is_dark() || !is_paint(cd) {
        return None;
    }
    unsafe {
        let lv = cd.nmcd.hdr.hwndFrom;
        let row = cd.nmcd.dwItemSpec;
        let sub = cd.iSubItem as usize;
        let mut col: LVCOLUMNW = zeroed();
        col.mask = LVCF_FMT;
        if send(lv, LVM_GETCOLUMNW, sub, &mut col as *mut _ as LPARAM) == 0
            || col.fmt & LVCFMT_JUSTIFYMASK != LVCFMT_RIGHT
        {
            return None;
        }
        let mut text = [0u16; 256];
        let mut item: LVITEMW = zeroed();
        item.iSubItem = sub as i32;
        item.pszText = text.as_mut_ptr();
        item.cchTextMax = text.len() as i32;
        let n = send(lv, LVM_GETITEMTEXTW, row, &mut item as *mut _ as LPARAM).max(0) as i32;
        let cell = cell_rect(lv, row, sub);
        let pad = scale(6, GetDpiForWindow(lv));
        let mut rc =
            RECT { left: cell.left + pad, top: cell.top, right: cell.right - pad, bottom: cell.bottom };
        let hdc = cd.nmcd.hdc;
        SetBkMode(hdc, TRANSPARENT as i32);
        SetTextColor(hdc, cd.clrText);
        DrawTextW(
            hdc,
            text.as_ptr(),
            n,
            &mut rc,
            DT_RIGHT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
        Some(CDRF_SKIPDEFAULT as LRESULT)
    }
}

pub unsafe fn header(lv: HWND) -> HWND {
    unsafe { send(lv, LVM_GETHEADER, 0, 0) as HWND }
}

/// Gives report list view `lv` the small images `list`, or takes them away (`0`): its rows
/// then have no room for one. The list must have `LVS_SHAREIMAGELISTS`.
pub unsafe fn set_small_images(lv: HWND, list: isize) {
    use windows_sys::Win32::UI::Controls::{
        LV_VIEW_DETAILS, LV_VIEW_LIST, LVM_SETIMAGELIST, LVM_SETVIEW, LVSIL_SMALL,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::WM_SETREDRAW;
    unsafe {
        send(lv, LVM_SETIMAGELIST, LVSIL_SMALL as usize, list);
        if list != 0 {
            return;
        }
        // the list keeps the room the icons had until it lays its items out again, which a
        // change of view makes it do
        send(lv, WM_SETREDRAW, 0, 0);
        send(lv, LVM_SETVIEW, LV_VIEW_LIST as usize, 0);
        send(lv, LVM_SETVIEW, LV_VIEW_DETAILS as usize, 0);
        send(lv, WM_SETREDRAW, 1, 0);
    }
}

/// Sets the row count without scrolling or repainting everything.
pub unsafe fn set_count(lv: HWND, n: usize) {
    unsafe {
        send(lv, LVM_SETITEMCOUNT, n, (LVSICF_NOINVALIDATEALL | LVSICF_NOSCROLL) as isize);
    }
}

/// The answer to an owner-data list's `LVN_ODFINDITEMW` (`lparam` is its `NMLVFINDITEMW`) over
/// `count` rows named `name(row)`: the row's index, or -1. The list sends it for its type-ahead
/// and for `LVM_FINDITEMW`. For type-ahead the list gathers the letters typed within a moment
/// itself and asks for a prefix (`LVFI_SUBSTRING | LVFI_WRAP`) from the row after the focused
/// one, or from the focused one once it holds several letters; one letter typed over and over
/// comes as that letter alone, so it cycles through the rows starting with it, as in Explorer.
/// Searches by item data or position find nothing: the rows have neither.
pub unsafe fn answer_find_item<S: AsRef<str>>(
    lparam: LPARAM,
    count: usize,
    mut name: impl FnMut(usize) -> S,
) -> LRESULT {
    unsafe {
        answer_find_item_by(lparam, count, |i, text, whole| name_matches(name(i).as_ref(), text, whole))
    }
}

/// [`answer_find_item`] for rows with more than one name to be found by: `matches(row, text,
/// whole)` says whether the row has a name that starts with `text` (or, with `whole`, is
/// `text`), ignoring case ([`name_matches`]).
pub unsafe fn answer_find_item_by(
    lparam: LPARAM,
    count: usize,
    mut matches: impl FnMut(usize, &str, bool) -> bool,
) -> LRESULT {
    let fi = unsafe { &*(lparam as *const NMLVFINDITEMW) };
    let flags = fi.lvfi.flags;
    let partial = flags & (LVFI_PARTIAL | LVFI_SUBSTRING) != 0;
    if flags & LVFI_STRING == 0 && !partial || fi.lvfi.psz.is_null() {
        return -1;
    }
    let text = unsafe { from_wide_ptr(fi.lvfi.psz) };
    if text.is_empty() || count == 0 {
        return -1;
    }
    let start = usize::try_from(fi.iStart).ok().filter(|&s| s < count).unwrap_or(0);
    let found = (start..count).chain(0..start).find(|&i| matches(i, &text, !partial));
    let wrap = flags & LVFI_WRAP != 0;
    found.filter(|&i| wrap || i >= start).map_or(-1, |i| i as LRESULT)
}

/// Whether `name` starts with `text` (or, with `whole`, is `text`), ignoring case.
pub fn name_matches(name: &str, text: &str, whole: bool) -> bool {
    typeahead::starts_with(name, text) && (!whole || name.chars().count() == text.chars().count())
}

/// How many rows are selected (without walking them).
pub unsafe fn selected_count(lv: HWND) -> usize {
    unsafe { send(lv, LVM_GETSELECTEDCOUNT, 0, 0).max(0) as usize }
}

/// Selected row indices. Stops at the last selected row: asking past it makes an owner-data
/// list scan every remaining row (a millisecond at 100,000 rows).
pub unsafe fn selected(lv: HWND) -> Vec<usize> {
    let n = unsafe { selected_count(lv) };
    let mut out = Vec::with_capacity(n);
    let mut i = -1isize;
    while out.len() < n {
        i = unsafe { send(lv, LVM_GETNEXTITEM, i as usize, LVNI_SELECTED as isize) };
        if i < 0 {
            break;
        }
        out.push(i as usize);
    }
    out
}

/// The first selected row.
pub unsafe fn first_selected(lv: HWND) -> Option<usize> {
    if unsafe { selected_count(lv) } == 0 {
        return None;
    }
    let i = unsafe { send(lv, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize) };
    (i >= 0).then_some(i as usize)
}

pub unsafe fn is_selected(lv: HWND, row: usize) -> bool {
    unsafe { send(lv, LVM_GETITEMSTATE, row, LVIS_SELECTED as isize) as u32 & LVIS_SELECTED != 0 }
}

pub unsafe fn focused(lv: HWND) -> Option<usize> {
    let i = unsafe { send(lv, LVM_GETNEXTITEM, usize::MAX, LVNI_FOCUSED as isize) };
    (i >= 0).then_some(i as usize)
}

/// Sets or clears the selected and focused state of row `i` (`None` = every row).
pub unsafe fn set_state(lv: HWND, i: Option<usize>, selected: bool, focused: bool) {
    unsafe {
        let mut item: LVITEMW = zeroed();
        item.stateMask = LVIS_SELECTED | if focused { LVIS_FOCUSED } else { 0 };
        item.state = if selected { LVIS_SELECTED } else { 0 } | if focused { LVIS_FOCUSED } else { 0 };
        send(lv, LVM_SETITEMSTATE, i.unwrap_or(usize::MAX), &item as *const _ as LPARAM);
    }
}

/// The rectangle of one cell, in list coordinates.
pub unsafe fn cell_rect(lv: HWND, row: usize, sub: usize) -> RECT {
    unsafe {
        let mut rc: RECT = zeroed();
        rc.top = sub as i32;
        rc.left = if sub == 0 { LVIR_LABEL } else { LVIR_BOUNDS } as i32;
        send(lv, LVM_GETSUBITEMRECT, row, &mut rc as *mut _ as LPARAM);
        rc
    }
}

/// Whether every other row is shaded (Preferences > UI Settings "Alternate list background
/// color", `ui.alternate_rows`), for every list view painted through this module.
static ALTERNATE_ROWS: AtomicBool = AtomicBool::new(true);

pub fn set_alternate_rows(on: bool) {
    ALTERNATE_ROWS.store(on, Ordering::Relaxed);
}

/// The background of an unselected row: the window colour, or for every other row (when
/// shading is on) the window colour darkened a little, so it follows the system's colours; on
/// a dark window (D64) lightened a little instead.
fn row_background(row: usize) -> COLORREF {
    let window = crate::theme::sys().window;
    if row % 2 == 0 || !ALTERNATE_ROWS.load(Ordering::Relaxed) {
        return window;
    }
    let channel = |c: u32| {
        if crate::theme::is_dark() { (c + (0xff - c) / 16) & 0xff } else { (c * 15 / 16) & 0xff }
    };
    channel(window & 0xff) | (channel((window >> 8) & 0xff) << 8) | (channel((window >> 16) & 0xff) << 16)
}

/// Whether a custom-draw notification is a paint of the item. The list view also sends the
/// item stages with an empty `rc` and another device context while it measures a label for
/// its in-place tooltip (`LVS_EX_LABELTIP`, the mouse over a truncated name); that context can
/// be the window's own, outside any paint cycle, so a bar drawn there lands on the screen bare:
/// a row with no text until something repaints it. Nothing is painted for those.
pub fn is_paint(cd: &NMLVCUSTOMDRAW) -> bool {
    let rc = cd.nmcd.rc;
    rc.right > rc.left && rc.bottom > rc.top
}

/// Paints µTorrent's selection at `CDDS_ITEMPREPAINT`: one solid bar across the row
/// (`COLOR_HIGHLIGHT` while the list has the focus, `COLOR_BTNFACE` otherwise), not the theme's
/// per-cell highlights with the column padding left white between them. The item loses its
/// selected and focused states so the list view paints the cells' text over the bar with the
/// colours set here; the focus rectangle spans the row ([`selection_post_paint`]). An unselected
/// row gets its [`row_background`] the same way (the shaded bar spans the column padding too).
/// Returns the stage's result: the caller adds `CDRF_NOTIFYSUBITEMDRAW` when it draws cells of
/// its own.
pub unsafe fn selection_pre_paint(cd: &mut NMLVCUSTOMDRAW) -> LRESULT {
    unsafe {
        if !is_paint(cd) {
            return CDRF_DODEFAULT as LRESULT;
        }
        let lv = cd.nmcd.hdr.hwndFrom;
        let row = cd.nmcd.dwItemSpec;
        let selected = is_selected(lv, row);
        let bk = if selected { selection_colours(lv).0 } else { row_background(row) };
        let mut rc: RECT = zeroed();
        rc.left = LVIR_BOUNDS as i32;
        send(lv, LVM_GETITEMRECT, row, &mut rc as *mut _ as LPARAM);
        let brush = CreateSolidBrush(bk);
        FillRect(cd.nmcd.hdc, &rc, brush);
        DeleteObject(brush);
        selection_cell_colours(cd);
        if selected { CDRF_NOTIFYPOSTPAINT as LRESULT } else { CDRF_DODEFAULT as LRESULT }
    }
}

/// At `CDDS_ITEMPREPAINT | CDDS_SUBITEM`: the row's colours again (the list view restores the
/// item's state and colours for each cell): the selection's, or the unselected row's
/// background behind its text.
pub unsafe fn selection_cell_colours(cd: &mut NMLVCUSTOMDRAW) {
    unsafe {
        let lv = cd.nmcd.hdr.hwndFrom;
        let row = cd.nmcd.dwItemSpec;
        if !is_selected(lv, row) {
            cd.clrTextBk = row_background(row);
            return;
        }
        let (bk, text) = selection_colours(lv);
        cd.clrTextBk = bk;
        cd.clrText = text;
        cd.nmcd.uItemState &= !(CDIS_SELECTED | CDIS_FOCUS);
    }
}

/// At `CDDS_ITEMPOSTPAINT`: the focus rectangle around the whole row of the focused item while
/// the list has the focus.
pub unsafe fn selection_post_paint(cd: &NMLVCUSTOMDRAW) {
    unsafe {
        let lv = cd.nmcd.hdr.hwndFrom;
        let row = cd.nmcd.dwItemSpec;
        if !is_paint(cd) || GetFocus() != lv || focused(lv) != Some(row) {
            return;
        }
        let mut rc: RECT = zeroed();
        rc.left = LVIR_BOUNDS as i32;
        send(lv, LVM_GETITEMRECT, row, &mut rc as *mut _ as LPARAM);
        DrawFocusRect(cd.nmcd.hdc, &rc);
    }
}

/// (background, text) of a selected row: the highlight while the list has the focus, else
/// [`unfocused_selection`].
unsafe fn selection_colours(lv: HWND) -> (COLORREF, COLORREF) {
    let s = crate::theme::sys();
    if unsafe { GetFocus() } == lv {
        (s.highlight, s.highlight_text)
    } else {
        unfocused_selection(&s, crate::theme::is_dark(), crate::theme::high_contrast_on())
    }
}

/// (background, text) of a selected row while its list does not have the focus (another
/// control has it, or the window is in the background after Alt+Tab): the highlight mixed into
/// the window colour (30 % when light, 70 % of the darker highlight of D64) under the window's
/// text. µTorrent's button face is almost the shade of every other row (`COLOR_BTNFACE`
/// 0xF0F0F0 against [`row_background`]'s 0xEFEFEF), so a selection on a shaded row vanished.
/// Under High Contrast the highlight itself, whose colours the user chose.
fn unfocused_selection(
    s: &crate::theme::SysPalette,
    dark: bool,
    high_contrast: bool,
) -> (COLORREF, COLORREF) {
    if high_contrast {
        return (s.highlight, s.highlight_text);
    }
    let share = if dark { 70 } else { 30 };
    let mix = |shift: u32| {
        let (h, w) = ((s.highlight >> shift) & 0xff, (s.window >> shift) & 0xff);
        ((h * share + w * (100 - share) + 50) / 100) << shift
    };
    (mix(0) | mix(8) | mix(16), s.window_text)
}

/// The whole custom-draw handler of a list with no cells of its own: the selection bar and
/// the focus rectangle.
pub unsafe fn selection_custom_draw(cd: &mut NMLVCUSTOMDRAW) -> LRESULT {
    unsafe {
        match cd.nmcd.dwDrawStage {
            CDDS_PREPAINT => CDRF_NOTIFYITEMDRAW as LRESULT,
            CDDS_ITEMPREPAINT => selection_pre_paint(cd) | CDRF_NOTIFYSUBITEMDRAW as LRESULT,
            s if s == CDDS_ITEMPREPAINT | CDDS_SUBITEM => {
                selection_cell_colours(cd);
                dark_cell_text(cd).unwrap_or(CDRF_DODEFAULT as LRESULT)
            }
            CDDS_ITEMPOSTPAINT => {
                selection_post_paint(cd);
                CDRF_DODEFAULT as LRESULT
            }
            _ => CDRF_DODEFAULT as LRESULT,
        }
    }
}

/// The extra indent before the shell icon (and, in Add, the check box).
/// Ask the list for the icon position so scrolling, column order and DPI carry
/// through to both drawing and hit testing.
pub unsafe fn tree_arrow_rect(lv: HWND, row: usize) -> Option<RECT> {
    use windows_sys::Win32::UI::Controls::{LVIR_ICON, LVM_GETIMAGELIST, LVSIL_STATE};
    unsafe {
        let mut r: RECT = zeroed();
        r.left = LVIR_ICON as i32;
        if send(lv, LVM_GETITEMRECT, row, &mut r as *mut _ as LPARAM) == 0 {
            return None;
        }
        let width = r.right - r.left;
        let state = send(lv, LVM_GETIMAGELIST, LVSIL_STATE as usize, 0);
        let (mut check, mut height) = (0, 0);
        if state != 0 {
            ImageList_GetIconSize(state, &mut check, &mut height);
            // Leave a gap between the arrow and the check box.
            check += width / 4;
        }
        r.right = r.left - check;
        r.left = r.right - width;
        (width > 0 && r.right <= cell_rect(lv, row, 0).right).then_some(r)
    }
}

/// A disclosure triangle in the row's text colour, including on selected rows.
/// Add this result to the list's usual custom drawing flags.
pub unsafe fn tree_arrow(cd: &NMLVCUSTOMDRAW, folder: impl FnOnce(usize) -> Option<bool>) -> LRESULT {
    let stage = cd.nmcd.dwDrawStage;
    if !matches!(stage, CDDS_ITEMPREPAINT | CDDS_ITEMPOSTPAINT) || !is_paint(cd) {
        return 0;
    }
    let row = cd.nmcd.dwItemSpec;
    let Some(open) = folder(row) else { return 0 };
    if stage == CDDS_ITEMPREPAINT {
        return CDRF_NOTIFYPOSTPAINT as LRESULT;
    }
    unsafe {
        let lv = cd.nmcd.hdr.hwndFrom;
        let Some(r) = tree_arrow_rect(lv, row) else { return 0 };
        let (x, y) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
        let size = ((r.right - r.left) * 5 / 16).max(2);
        let colour =
            if is_selected(lv, row) { selection_colours(lv).1 } else { crate::theme::sys().window_text };
        let brush = CreateSolidBrush(colour);
        for i in 0..size {
            let d = i - size / 2;
            let half = size - i - 1;
            let line = if open {
                RECT { left: x - half, top: y + d, right: x + half + 1, bottom: y + d + 1 }
            } else {
                RECT { left: x + d, top: y - half, right: x + d + 1, bottom: y + half + 1 }
            };
            FillRect(cd.nmcd.hdc, &line, brush);
        }
        DeleteObject(brush);
    }
    0
}

/// Gives the tree view `tree` the image list `images` (its symbols at a new DPI), the indent
/// following the images' width: a tree widens its indent for bigger images by itself but never
/// narrows it for smaller ones, so a live change from 150 % back to 100 % kept the 150 % indent
/// and clipped the labels.
pub unsafe fn set_tree_images(tree: HWND, images: HIMAGELIST) {
    unsafe {
        let width = |list: HIMAGELIST| {
            let (mut w, mut h) = (0, 0);
            if list != 0 && ImageList_GetIconSize(list, &mut w, &mut h) != 0 { w } else { 0 }
        };
        let old = send(tree, TVM_GETIMAGELIST, TVSIL_NORMAL as usize, 0) as HIMAGELIST;
        let (from, to) = (width(old), width(images));
        let indent = send(tree, TVM_GETINDENT, 0, 0) as i32;
        send(tree, TVM_SETIMAGELIST, TVSIL_NORMAL as usize, images);
        if from != 0 && to != 0 && from != to {
            send(tree, TVM_SETINDENT, (indent - from + to).max(0) as usize, 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{DARK_SYS_RGB, SysPalette, bgr};

    /// A tree's indent after 16 px, then 24 px, then 16 px symbols again (a live DPI change up
    /// and back) is the indent of a tree that only ever had the 16 px ones.
    #[test]
    fn a_tree_s_indent_follows_its_symbols_both_ways() {
        unsafe {
            use windows_sys::Win32::UI::Controls::{
                ICC_TREEVIEW_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx,
            };
            use windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow;
            let icc = INITCOMMONCONTROLSEX {
                dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_TREEVIEW_CLASSES,
            };
            InitCommonControlsEx(&icc);
            let make = || {
                windows_sys::Win32::UI::WindowsAndMessaging::CreateWindowExW(
                    0,
                    WC_TREEVIEWW,
                    std::ptr::null(),
                    TVS_HASBUTTONS | TVS_LINESATROOT,
                    0,
                    0,
                    200,
                    200,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                )
            };
            let (small, big, small_again) =
                (crate::icons::ui_images(16), crate::icons::ui_images(24), crate::icons::ui_images(16));
            let fresh = make();
            set_tree_images(fresh, small);
            let fresh_indent = send(fresh, TVM_GETINDENT, 0, 0);
            let tree = make();
            set_tree_images(tree, small_again);
            set_tree_images(tree, big);
            let big_indent = send(tree, TVM_GETINDENT, 0, 0);
            set_tree_images(tree, small_again);
            let back = send(tree, TVM_GETINDENT, 0, 0);
            DestroyWindow(fresh);
            DestroyWindow(tree);
            for l in [small, big, small_again] {
                ImageList_Destroy(l);
            }
            assert!(big_indent > fresh_indent, "wider for 24 px: {big_indent} vs {fresh_indent}");
            assert_eq!(back, fresh_indent, "narrow again at 16 px");
        }
    }

    /// Windows 10/11's light system colours, as `GetSysColor` gives them (`COLORREF`s).
    fn light() -> SysPalette {
        SysPalette {
            window: 0xffffff,
            window_text: 0,
            gray_text: bgr(0x6d6d6d),
            highlight: bgr(0x0078d7),
            highlight_text: 0xffffff,
            button_face: 0xf0f0f0,
            button_text: 0,
            shadow: 0xa0a0a0,
            border: 0xa0a0a0,
            header: 0xffffff,
            hot: bgr(0x0078d7),
            pressed: 0xf0f0f0,
        }
    }

    /// The largest difference of one colour channel.
    fn distance(a: COLORREF, b: COLORREF) -> u32 {
        (0..3).map(|i| ((a >> (i * 8)) & 0xff).abs_diff((b >> (i * 8)) & 0xff)).max().unwrap()
    }

    #[test]
    fn an_unfocused_selection_stands_out_from_shaded_rows() {
        let s = light();
        let (bk, text) = unfocused_selection(&s, false, false);
        assert_eq!((bk, text), (bgr(0xb3d7f3), 0), "30 % of the highlight under the window's text");
        // the old button face was one step from the shaded rows (0xEFEFEF)
        assert!(distance(s.pressed, 0xefefef) <= 1);
        for row in [0xffffff, 0xefefef] {
            assert!(distance(bk, row) >= 40, "{bk:06x} against {row:06x}");
        }
        let dark = SysPalette {
            window: bgr(DARK_SYS_RGB.window),
            highlight: bgr(DARK_SYS_RGB.highlight),
            window_text: bgr(DARK_SYS_RGB.window_text),
            ..s
        };
        let (bk, text) = unfocused_selection(&dark, true, false);
        assert_eq!(text, bgr(DARK_SYS_RGB.window_text));
        for row in [bgr(DARK_SYS_RGB.window), bgr(0x2c2d30)] {
            assert!(distance(bk, row) >= 40, "{bk:06x} against {row:06x}");
        }
        // High Contrast keeps the user's highlight
        assert_eq!(unfocused_selection(&s, false, true), (s.highlight, s.highlight_text));
    }
}
