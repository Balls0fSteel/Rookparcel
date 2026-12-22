//! The detail tabs under the torrent list: General, Trackers, Peers, Pieces, Files, Speed and
//! Logger. List tabs are owner-data list views; General, Pieces and Speed are painted panels.
//! The Pieces panel paints the piece map and holds a list view of the pieces being downloaded
//! under it (µTorrent 2.2.1's Pieces list), its Blocks column drawn by [`block_bar`].
//! The Speed panel has a drop-down over its graph (D108): the rates, or the transfer cap's
//! daily chart drawn by [`crate::cap_chart::draw_chart`].

use crate::theme::{self, Brush};
use rookparcel_core::{PartialPiece, TorrentStatus};
use rookparcel_frontend::detail::{self, BlockKind, PieceShade, SPEED_SAMPLES};
pub use rookparcel_frontend::detail::{Detail, Tab as Page};
use rookparcel_frontend::transfer_cap::{Chart, SpeedGraph};
use rookparcel_frontend::{columns::RowExtra, fmt, tr};
use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::Foundation::{COLORREF, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    CreatePen, CreateSolidBrush, DT_CALCRECT, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT,
    DT_RTLREADING, DT_SINGLELINE, DT_VCENTER, DeleteObject, DrawTextW, FillRect, FrameRect, HDC, HFONT,
    LineTo, MoveToEx, PS_SOLID, Polyline, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};

use crate::util::{rtl, scale, wide};

/// `0xRRGGBB` (the palette's) as GDI wants it (BGR).
pub(crate) fn rgb(c: u32) -> COLORREF {
    ((c & 0xff) << 16) | (c & 0xff00) | ((c >> 16) & 0xff)
}

unsafe fn fill(hdc: HDC, rc: &RECT, color: u32) {
    unsafe {
        let b = CreateSolidBrush(rgb(color));
        FillRect(hdc, rc, b);
        DeleteObject(b);
    }
}

unsafe fn text(hdc: HDC, s: &str, rc: &RECT, flags: u32) {
    let w = wide(s);
    let mut r = *rc;
    let flags = flags | DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER | rtl(DT_RTLREADING);
    unsafe { DrawTextW(hdc, w.as_ptr(), -1, &mut r, flags) };
}

/// A Files tab row's piece bar (D84) from [`rookparcel_frontend::detail::Detail::file_piece_runs`]:
/// the frame and empty bar of [`piece_bar`], then each run in the Downloaded bar's blue at its
/// strength.
pub unsafe fn file_piece_bar(hdc: HDC, rc: &RECT, runs: &[(usize, usize, f32)]) {
    unsafe {
        FrameRect(hdc, rc, theme::brush(Brush::Border));
        let inner = RECT { left: rc.left + 1, top: rc.top + 1, right: rc.right - 1, bottom: rc.bottom - 1 };
        fill(hdc, &inner, theme::draw().bar_bg);
        for &(col, len, v) in runs {
            let r = RECT {
                left: inner.left + col as i32,
                top: inner.top,
                right: (inner.left + (col + len) as i32).min(inner.right),
                bottom: inner.bottom,
            };
            fill(hdc, &r, theme::draw().blend(theme::draw().bar_blue, v));
        }
    }
}

#[cfg(test)]
mod file_bar_tests {
    use windows_sys::Win32::Graphics::Gdi::{
        CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, GetDC, GetPixel, ReleaseDC, SelectObject,
    };

    use std::ptr::null_mut;

    use super::*;

    /// D84: a file's runs are filled in the Downloaded blue inside the empty bar's frame.
    #[test]
    fn a_files_piece_bar_fills_its_runs() {
        unsafe {
            let screen = GetDC(null_mut());
            let dc = CreateCompatibleDC(screen);
            let bmp = CreateCompatibleBitmap(screen, 40, 10);
            ReleaseDC(null_mut(), screen);
            let old = SelectObject(dc, bmp);
            let rc = RECT { left: 0, top: 0, right: 22, bottom: 10 };
            // inner width 20: columns 0-4 full, 10-14 half
            file_piece_bar(dc, &rc, &[(0, 5, 1.0), (10, 5, 0.5)]);
            let at = |x| GetPixel(dc, x, 5);
            let d = theme::draw();
            assert_eq!(at(1 + 2), rgb(d.blend(d.bar_blue, 1.0)));
            assert_eq!(at(1 + 7), rgb(d.bar_bg));
            assert_eq!(at(1 + 12), rgb(d.blend(d.bar_blue, 0.5)));
            assert_eq!(at(1 + 18), rgb(d.bar_bg));
            SelectObject(dc, old);
            DeleteObject(bmp);
            DeleteDC(dc);
        }
    }
}

/// A horizontal bar with one cell per piece: `value(i)` in 0..=1 is the fill strength.
unsafe fn piece_bar(hdc: HDC, rc: &RECT, pieces: usize, color: u32, value: impl Fn(usize) -> f32) {
    unsafe {
        FrameRect(hdc, rc, theme::brush(Brush::Border));
        let inner = RECT { left: rc.left + 1, top: rc.top + 1, right: rc.right - 1, bottom: rc.bottom - 1 };
        let w = (inner.right - inner.left).max(0) as usize;
        fill(hdc, &inner, theme::draw().bar_bg);
        if pieces == 0 || w == 0 {
            return;
        }
        // One column of pixels per step, averaging the pieces it covers.
        let mut x = 0;
        while x < w {
            let (a, b) = (x * pieces / w, ((x + 1) * pieces / w).max(x * pieces / w + 1).min(pieces));
            let v = (a..b).map(&value).sum::<f32>() / (b - a) as f32;
            // Extend the run while the value stays the same, to draw fewer rectangles.
            let mut end = x + 1;
            while end < w {
                let (c, d) =
                    (end * pieces / w, ((end + 1) * pieces / w).max(end * pieces / w + 1).min(pieces));
                let u = (c..d).map(&value).sum::<f32>() / (d - c) as f32;
                if (u - v).abs() > 0.02 {
                    break;
                }
                end += 1;
            }
            if v > 0.0 {
                let c = theme::draw().blend(color, v);
                let r = RECT {
                    left: inner.left + x as i32,
                    top: inner.top,
                    right: inner.left + end as i32,
                    bottom: inner.bottom,
                };
                fill(hdc, &r, c);
            }
            x = end;
        }
    }
}

pub struct PaintCtx<'a> {
    pub hdc: HDC,
    pub rc: RECT,
    pub dpi: u32,
    pub font: HFONT,
    pub bold: HFONT,
    pub status: Option<(&'a TorrentStatus, RowExtra<'a>)>,
    pub detail: &'a Detail,
    /// The fake download check's reasons for the torrent shown, when it held or marked it
    /// (D93): a line under Status.
    pub suspicious: Option<String>,
    /// The General tab's Comment line (issue #21), for a torrent whose `.torrent` has one.
    pub comment: Option<(&'static str, String)>,
    /// How far the General tab is scrolled down, in pixels ([`general_height`]).
    pub scroll: i32,
    /// Set by [`general`] to the Comment value's rectangle (panel coordinates) when the line
    /// shows "..." for part of it: the panel puts a tooltip with the whole comment there.
    pub comment_cut: std::cell::Cell<Option<RECT>>,
    /// Filled by [`general`] with each field it paints, for the tab's right-click menu's Copy
    /// and Copy All (issue #34).
    pub fields: std::cell::RefCell<Vec<Field>>,
    /// The Speed tab's graph (D108).
    pub speed: SpeedView,
}

/// What the Speed tab's drop-down shows (D108).
#[derive(Default)]
pub struct SpeedView {
    pub graph: SpeedGraph,
    /// The daily chart for Transfer Cap and Transfer History; `None` for the rates, and for
    /// Transfer Cap while the cap is off (CapOff in the graph's place then).
    pub chart: Option<Chart>,
    /// The drop-down's rectangle in the panel: the rates' legend beside it, the graph under it.
    pub combo: Option<RECT>,
    /// The chart's day under the pointer.
    pub hover: Option<usize>,
}

/// Keep the graph's accessible value in step with the sample being painted.
pub fn describe(hwnd: windows_sys::Win32::Foundation::HWND, page: Page, c: &PaintCtx<'_>) {
    let name = rookparcel_frontend::lang::plain(if page == Page::Speed {
        c.speed.graph.label()
    } else {
        rookparcel_frontend::lang::text(page.title())
    });
    let value = match page {
        Page::Pieces if c.detail.have.is_some() => c.detail.pieces_summary(),
        Page::Pieces if c.status.is_some() => tr!(PiecesWaiting).to_owned(),
        Page::Pieces => tr!(PiecesSelectTorrent).to_owned(),
        Page::Speed if c.speed.graph == SpeedGraph::Rates => {
            let (down, up) = c.detail.speed.back().copied().unwrap_or_default();
            format!(
                "{}, {}",
                tr!(SpeedDownload, rate = fmt::speed_always(down)),
                tr!(SpeedUpload, rate = fmt::speed_always(up))
            )
        }
        Page::Speed => c.speed.chart.as_ref().map(Chart::summary).unwrap_or_else(|| tr!(CapOff).to_owned()),
        _ => return,
    };
    crate::uia::update(hwnd, windows_sys::Win32::UI::Accessibility::UIA_ImageControlTypeId, &name, &value);
}

/// Where the Speed tab's drop-down goes in a panel at `dpi`: left, top and width (its height
/// is the combo box's own).
pub fn speed_combo_place(dpi: u32) -> (i32, i32, i32) {
    (scale(8, dpi), scale(8, dpi), scale(170, dpi))
}

/// The Speed tab's parts in the panel `rc` at `dpi`, with the drop-down at `combo` (none in
/// the tests of old): where the rates' legend row starts (18 px high, beside the drop-down)
/// and the graph's area under it, the scale's labels included.
pub fn speed_rows(rc: &RECT, combo: Option<RECT>, dpi: u32) -> (POINT, RECT) {
    let s = |v| scale(v, dpi);
    let pad = s(8);
    let plot_left = rc.left + pad + s(70);
    let (legend, top) = match combo {
        None => (POINT { x: plot_left, y: rc.top + pad }, rc.top + pad + s(20)),
        Some(c) => (
            POINT { x: plot_left.max(c.right + s(16)), y: c.top + (c.bottom - c.top - s(18)) / 2 },
            c.bottom.max(rc.top + pad + s(18)) + s(6),
        ),
    };
    (legend, RECT { left: rc.left + pad, top, right: rc.right - pad, bottom: rc.bottom - pad })
}

/// A field [`general`] painted: its label and value, and the rectangle both take (panel
/// coordinates, after the scroll).
#[derive(Clone)]
pub struct Field {
    pub rect: RECT,
    pub label: String,
    pub value: String,
}

/// The field under `p` (panel coordinates).
pub fn field_at(fields: &[Field], p: POINT) -> Option<&Field> {
    fields
        .iter()
        .find(|f| p.x >= f.rect.left && p.x < f.rect.right && p.y >= f.rect.top && p.y < f.rect.bottom)
}

/// Every field as Copy All puts it on the clipboard: a `Label: value` line each, with Windows
/// line breaks.
pub fn copy_all(fields: &[Field]) -> String {
    detail::general_copy_all(fields.iter().map(|f| (f.label.as_str(), f.value.as_str())))
        .replace('\n', "\r\n")
}

impl PaintCtx<'_> {
    fn s(&self, v: i32) -> i32 {
        scale(v, self.dpi)
    }
}

pub unsafe fn paint(page: Page, c: &PaintCtx<'_>) {
    unsafe {
        let face = if page == Page::Speed { Brush::Window } else { Brush::Face };
        FillRect(c.hdc, &c.rc, theme::brush(face));
        SetBkMode(c.hdc, TRANSPARENT as i32);
        SetTextColor(c.hdc, theme::sys().window_text);
        let old = SelectObject(c.hdc, c.font);
        match page {
            Page::General => {
                general(c);
            }
            Page::Pieces => pieces(c),
            Page::Speed => speed(c),
            _ => {}
        }
        SelectObject(c.hdc, old);
    }
}

/// The height of the General tab's content at `dpi`, with the fake download check's line
/// (`suspicious`) and the Comment line (`comment`) or without: where it does not fit, the page
/// scrolls. [`general`] paints exactly this much (a test checks).
pub fn general_height(dpi: u32, suspicious: bool, comment: bool) -> i32 {
    let s = |v| scale(v, dpi);
    let (pad, line) = (s(8), s(18));
    // the two bars, the Transfer section (heading, four rows, Status, maybe Suspicious), the
    // General section (heading, three rows, Hash, maybe Comment, the address)
    let bars = 2 * (line + s(2)) + s(6);
    let transfer = line + 5 * line + if suspicious { line } else { 0 } + s(6);
    let general = line + 4 * line + if comment { line } else { 0 } + line;
    pad + bars + transfer + general + pad
}

/// Paints the General tab, scrolled up by `c.scroll`; the height painted (0 for the hint).
unsafe fn general(c: &PaintCtx<'_>) -> i32 {
    let Some((st, x)) = c.status else {
        unsafe { hint(c, tr!(GenSelectTorrent)) };
        return 0;
    };
    let g = detail::general(st, x.user_paused);
    let pad = c.s(8);
    let line = c.s(18);
    // each label column is as wide as its widest label plus a gap, so a long translation
    // ("Downloadsnelheid:") never touches its value (issue #25)
    let label_w = unsafe { labels_w(c, c.s(110), g.bars.iter().map(|b| b.0)) };
    let left = c.rc.left + pad;
    let right = c.rc.right - pad;
    let top = c.rc.top - c.scroll;
    let mut y = top + pad;
    unsafe {
        // Downloaded and availability bars.
        let pieces = c.detail.have.as_ref().map_or(st.pieces_total as usize, |h| h.len());
        for (i, (label, value)) in g.bars.iter().enumerate() {
            let row = RECT { left, top: y, right, bottom: y + line };
            text(c.hdc, label, &row, DT_LEFT);
            let value_w = c.s(60);
            let bar = RECT {
                left: left + label_w,
                top: y + c.s(3),
                right: (right - value_w - pad).max(left + label_w),
                bottom: y + line - c.s(3),
            };
            let detail = c.detail;
            if i == 0 {
                match &detail.have {
                    Some(h) => piece_bar(c.hdc, &bar, pieces, theme::draw().bar_blue, |p| {
                        if h.get(p) { 1.0 } else { 0.0 }
                    }),
                    None => {
                        let done = st.progress_ppm as usize;
                        piece_bar(c.hdc, &bar, 1000, theme::draw().bar_blue, |p| {
                            if p * 1000 < done { 1.0 } else { 0.0 }
                        })
                    }
                }
            } else {
                let av = &detail.availability;
                let have = detail.have.as_ref();
                piece_bar(c.hdc, &bar, av.len(), theme::draw().bar_green, |p| {
                    if have.is_some_and(|h| h.get(p)) { 1.0 } else { (av[p] as f32 / 3.0).min(1.0) }
                });
            }
            let vr = RECT { left: right - value_w, top: y, right, bottom: y + line };
            text(c.hdc, value, &vr, DT_RIGHT);
            let rect = RECT { left, top: y, right, bottom: y + line };
            c.fields.borrow_mut().push(Field { rect, label: (*label).into(), value: value.clone() });
            y += line + c.s(2);
        }

        y += c.s(6);
        y = section(c, tr!(GenTransfer), y);
        let col_w = (right - left) / 3;
        let cols: [i32; 3] = std::array::from_fn(|i| {
            let status = (i == 0).then_some(g.status.0);
            labels_w(c, c.s(105), g.transfer.iter().map(|row| row[i].0).chain(status))
        });
        for row in &g.transfer {
            for (i, (label, value)) in row.iter().enumerate() {
                let x0 = left + col_w * i as i32;
                pair_at(c, x0, y, col_w, cols[i], label, value);
            }
            y += line;
        }
        // held or marked by the fake download check: the Status column's text, and why (D93)
        if x.fake.is_some() {
            let status = rookparcel_frontend::status::row_status_text(st, x);
            wide_pair(c, left, y, right - left, cols[0], g.status.0, &status);
        } else {
            wide_pair(c, left, y, right - left, cols[0], g.status.0, &g.status.1);
        }
        if let Some(why) = c.suspicious.as_deref().filter(|w| !w.is_empty()) {
            y += line;
            wide_pair(c, left, y, right - left, cols[0], tr!(GenSuspicious), why);
        }
        y += line + c.s(6);

        y = section(c, tr!(GenGeneral), y);
        let half = (right - left) * 2 / 3;
        let first = labels_w(c, c.s(105), g.general.iter().map(|r| r[0].0).chain([g.hash.0]));
        let second = labels_w(c, c.s(105), g.general.iter().map(|r| r[1].0));
        for [(l1, v1), (l2, v2)] in &g.general {
            pair_at(c, left, y, half, first, l1, v1);
            pair_at(c, left + half, y, right - left - half, second, l2, v2);
            y += line;
        }
        wide_pair(c, left, y, right - left, first, g.hash.0, &g.hash.1);
        y += line;
        if let Some((label, comment)) = &c.comment {
            let r = wide_pair(c, left, y, right - left, first, label, comment);
            c.comment_cut.set(value_cut(c, comment, &r).then_some(r));
            y += line;
        }
        // the session's address as trackers see it (D54)
        let (label, value) = rookparcel_frontend::network::general_row();
        wide_pair(c, left, y, right - left, first, label, &value);
        y + line + pad - top
    }
}

unsafe fn section(c: &PaintCtx<'_>, title: &str, y: i32) -> i32 {
    let line = c.s(18);
    let left = c.rc.left + c.s(8);
    let right = c.rc.right - c.s(8);
    unsafe {
        let old = SelectObject(c.hdc, c.bold);
        text(c.hdc, title, &RECT { left, top: y, right, bottom: y + line }, DT_LEFT | DT_END_ELLIPSIS);
        SelectObject(c.hdc, old);
        // Keep the original rule for short titles. A long translation can use the whole row.
        let start = left + c.s(70).max(bold_w(c, title) + c.s(8));
        if start >= right {
            return y + line;
        }
        let pen = CreatePen(PS_SOLID, 1, theme::sys().shadow);
        let old = SelectObject(c.hdc, pen);
        let mid = y + line / 2;
        MoveToEx(c.hdc, start, mid, std::ptr::null_mut());
        LineTo(c.hdc, right, mid);
        SelectObject(c.hdc, old);
        DeleteObject(pen);
    }
    y + line
}

/// Width of the bold label `s`.
unsafe fn bold_w(c: &PaintCtx<'_>, s: &str) -> i32 {
    unsafe {
        let old = SelectObject(c.hdc, c.bold);
        let s = wide(s);
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        DrawTextW(c.hdc, s.as_ptr(), -1, &mut r, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
        SelectObject(c.hdc, old);
        r.right - r.left
    }
}

/// A label column's width: the widest of `labels` plus a gap before the values, at least `min`.
unsafe fn labels_w<'s>(c: &PaintCtx<'_>, min: i32, labels: impl Iterator<Item = &'s str>) -> i32 {
    labels.map(|l| unsafe { bold_w(c, l) } + c.s(8)).fold(min, i32::max)
}

/// A label and value on a row of their own, the value lined up with the column above
/// (`label_w`) unless the label is longer ("Your address as trackers see it:", a long
/// translation): then it gets the room it needs, subject to the same limit as the other rows.
unsafe fn wide_pair(
    c: &PaintCtx<'_>,
    x: i32,
    y: i32,
    w: i32,
    label_w: i32,
    label: &str,
    value: &str,
) -> RECT {
    unsafe { pair_at(c, x, y, w, labels_w(c, label_w, [label].into_iter()), label, value) }
}

/// Returns the rectangle the value is painted in.
unsafe fn pair_at(c: &PaintCtx<'_>, x: i32, y: i32, w: i32, label_w: i32, label: &str, value: &str) -> RECT {
    let line = c.s(18);
    // Let long labels use more than half a column while keeping room for a rate and
    // its units. On narrow panels split the space evenly. The gap belongs outside
    // the text rectangle so even a truncated label stays apart from its value.
    let label_w = label_w.min((w - c.s(105)).max(w / 2));
    let label_end = x + (label_w - c.s(6)).max(0);
    unsafe {
        let old = SelectObject(c.hdc, c.bold);
        let caption = RECT { left: x, top: y, right: label_end, bottom: y + line };
        text(c.hdc, label, &caption, DT_LEFT | DT_END_ELLIPSIS);
        SelectObject(c.hdc, old);
        let r = RECT { left: x + label_w, top: y, right: x + w - c.s(6), bottom: y + line };
        text(c.hdc, value, &r, DT_LEFT | DT_END_ELLIPSIS);
        let rect = RECT { left: x, top: y, right: x + w, bottom: y + line };
        c.fields.borrow_mut().push(Field { rect, label: label.into(), value: value.into() });
        r
    }
}

/// Whether `value` needs more than the width of `r` on one line (it is painted with "...").
unsafe fn value_cut(c: &PaintCtx<'_>, value: &str, r: &RECT) -> bool {
    let w = wide(value);
    let mut m = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    unsafe {
        let old = SelectObject(c.hdc, c.font);
        DrawTextW(c.hdc, w.as_ptr(), -1, &mut m, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
        SelectObject(c.hdc, old);
    }
    m.right - m.left > r.right - r.left
}

unsafe fn hint(c: &PaintCtx<'_>, s: &str) {
    unsafe {
        SetTextColor(c.hdc, theme::sys().gray_text);
        let r = RECT {
            left: c.rc.left + c.s(8),
            top: c.rc.top + c.s(8),
            right: c.rc.right,
            bottom: c.rc.top + c.s(26),
        };
        text(c.hdc, s, &r, DT_LEFT);
    }
}

/// Metrics of the piece map: (padding, square, gap, header line).
fn map_metrics(dpi: u32) -> (i32, i32, i32, i32) {
    (scale(8, dpi), scale(9, dpi), scale(1, dpi).max(1), scale(22, dpi))
}

/// Height of the piece map at the top of the Pieces page `w` by `h` pixels: the header line
/// plus the rows of squares the pieces need, at most two fifths of the page (the pieces list
/// takes the rest).
pub fn piece_map_height(d: &Detail, w: i32, h: i32, dpi: u32) -> i32 {
    let (pad, cell, gap, header) = map_metrics(dpi);
    let n = d.have.as_ref().map_or(0, |b| b.len());
    if n == 0 {
        return scale(26, dpi).min(h.max(0));
    }
    let cols = ((w - 2 * pad) / (cell + gap)).max(1) as usize;
    let rows = n.div_ceil(cols) as i32;
    let need = header + rows * (cell + gap) + pad;
    let cap = (h * 2 / 5).max(header + cell + gap + pad);
    need.min(cap).min(h.max(0))
}

/// The Blocks cell of a Pieces list row: the blocks left to right, blue on disk, green being
/// written, orange requested, white free, in a grey frame.
pub unsafe fn block_bar(hdc: HDC, rc: &RECT, p: &PartialPiece) {
    let n = p.blocks.len() as i64;
    let w = (rc.right - rc.left - 2) as i64;
    if n == 0 || w <= 0 {
        return;
    }
    unsafe {
        fill(hdc, rc, theme::draw().bar_bg);
        for (kind, start, len) in detail::block_runs(p) {
            let color = match kind {
                BlockKind::Free => continue,
                BlockKind::Requested => theme::draw().block_requested,
                BlockKind::Writing => theme::draw().bar_green,
                BlockKind::Finished => theme::draw().bar_blue,
            };
            let x0 = rc.left + 1 + (start as i64 * w / n) as i32;
            // at least a pixel, so one requested block among a thousand still shows
            let x1 = (rc.left + 1 + ((start + len) as i64 * w / n) as i32).max(x0 + 1);
            fill(hdc, &RECT { left: x0, top: rc.top + 1, right: x1, bottom: rc.bottom - 1 }, color);
        }
        FrameRect(hdc, rc, theme::brush(Brush::Border));
    }
}

unsafe fn pieces(c: &PaintCtx<'_>) {
    let d = c.detail;
    let Some(have) = &d.have else {
        let msg = if c.status.is_some() { tr!(PiecesWaiting) } else { tr!(PiecesSelectTorrent) };
        unsafe { hint(c, msg) };
        return;
    };
    let n = have.len();
    if n == 0 {
        return;
    }
    let (pad, cell, gap, header) = map_metrics(c.dpi);
    let cols = ((c.rc.right - c.rc.left - 2 * pad) / (cell + gap)).max(1) as usize;
    // the pieces list covers the rest of the page
    let bottom = c.rc.top + piece_map_height(d, c.rc.right - c.rc.left, c.rc.bottom - c.rc.top, c.dpi);
    unsafe {
        let r = RECT {
            left: c.rc.left + pad,
            top: c.rc.top + c.s(4),
            right: c.rc.right - pad,
            bottom: c.rc.top + header,
        };
        text(c.hdc, &d.pieces_summary(), &r, DT_LEFT | DT_END_ELLIPSIS);
        let rows_in = |h: i32| (h / (cell + gap)).max(0) as usize;
        let mut max_rows = rows_in(bottom - c.rc.top - header - pad);
        if n > cols * max_rows {
            // leave a line for "... more"
            max_rows = rows_in(bottom - c.rc.top - header - pad - c.s(18));
        }
        let shown = n.min(cols * max_rows);
        for i in 0..shown {
            let x = c.rc.left + pad + ((i % cols) as i32) * (cell + gap);
            let y = c.rc.top + header + ((i / cols) as i32) * (cell + gap);
            let rc = RECT { left: x, top: y, right: x + cell, bottom: y + cell };
            let color = match d.piece_shade(i) {
                PieceShade::Have => theme::draw().bar_blue,
                PieceShade::Downloading => theme::draw().block_requested,
                PieceShade::Available(0) => theme::draw().availability[0],
                PieceShade::Available(1) => theme::draw().availability[1],
                PieceShade::Available(2 | 3) => theme::draw().availability[2],
                PieceShade::Available(_) => theme::draw().availability[3],
            };
            fill(c.hdc, &rc, color);
            FrameRect(c.hdc, &rc, theme::brush(Brush::Border));
        }
        if shown < n {
            let y = bottom - c.s(18);
            let r = RECT { left: c.rc.left + pad, top: y, right: c.rc.right - pad, bottom };
            text(c.hdc, &tr!(PiecesMore, count = n - shown), &r, DT_RIGHT);
        }
    }
}

unsafe fn speed(c: &PaintCtx<'_>) {
    let d = c.detail;
    let pad = c.s(8);
    let (legend, area) = speed_rows(&c.rc, c.speed.combo, c.dpi);
    if c.speed.graph != SpeedGraph::Rates {
        unsafe {
            match &c.speed.chart {
                Some(chart) => crate::cap_chart::draw_chart(
                    c.hdc,
                    &area,
                    Some(chart),
                    c.speed.hover,
                    theme::sys().window_text,
                    c.dpi,
                ),
                // Transfer Cap with the cap off
                None => text(c.hdc, tr!(CapOff), &area, DT_CENTER),
            }
        }
        return;
    }
    let plot = RECT { left: area.left + c.s(70), ..area };
    if plot.right - plot.left < 20 || plot.bottom - plot.top < 20 {
        return;
    }
    let top = detail::speed_scale(&d.speed);
    unsafe {
        FrameRect(c.hdc, &plot, theme::brush(Brush::Border));
        let grid = CreatePen(PS_SOLID, 1, rgb(theme::draw().grid_line));
        let old = SelectObject(c.hdc, grid);
        for i in 1..4 {
            let y = plot.top + (plot.bottom - plot.top) * i / 4;
            MoveToEx(c.hdc, plot.left + 1, y, std::ptr::null_mut());
            LineTo(c.hdc, plot.right - 1, y);
            let v = top * (4 - i) as u64 / 4;
            let r = RECT {
                left: c.rc.left + pad,
                top: y - c.s(8),
                right: plot.left - c.s(4),
                bottom: y + c.s(8),
            };
            text(c.hdc, &fmt::speed_always(v as u32), &r, DT_RIGHT);
        }
        let r = RECT {
            left: c.rc.left + pad,
            top: plot.top - c.s(8),
            right: plot.left - c.s(4),
            bottom: plot.top + c.s(8),
        };
        text(c.hdc, &fmt::speed_always(top as u32), &r, DT_RIGHT);
        SelectObject(c.hdc, old);
        DeleteObject(grid);

        let (down, up) = d.speed.back().copied().unwrap_or((0, 0));
        let mut x = legend.x;
        for (label, color) in [
            (tr!(SpeedDownload, rate = fmt::speed_always(down)), theme::draw().graph_down),
            (tr!(SpeedUpload, rate = fmt::speed_always(up)), theme::draw().graph_up),
        ] {
            let swatch =
                RECT { left: x, top: legend.y + c.s(4), right: x + c.s(10), bottom: legend.y + c.s(14) };
            fill(c.hdc, &swatch, color);
            let r =
                RECT { left: x + c.s(14), top: legend.y, right: x + c.s(200), bottom: legend.y + c.s(18) };
            text(c.hdc, &label, &r, DT_LEFT);
            x += c.s(200);
        }

        let w = (plot.right - plot.left - 2) as usize;
        let h = (plot.bottom - plot.top - 2) as f64;
        for (series, color) in [(0usize, theme::draw().graph_down), (1, theme::draw().graph_up)] {
            let n = d.speed.len();
            if n < 2 {
                continue;
            }
            let pts: Vec<POINT> = d
                .speed
                .iter()
                .enumerate()
                .map(|(i, &(a, b))| {
                    let v = if series == 0 { a } else { b } as f64;
                    // Newest sample at the right edge; one sample per pixel column at most.
                    let step = (w as f64 / (SPEED_SAMPLES - 1) as f64).max(1.0);
                    let x = plot.right - 1 - ((n - 1 - i) as f64 * step) as i32;
                    let y = plot.bottom - 1 - (v / top as f64 * h) as i32;
                    POINT { x: x.max(plot.left + 1), y }
                })
                .collect();
            let pen = CreatePen(PS_SOLID, scale(2, c.dpi).max(1), rgb(color));
            let old = SelectObject(c.hdc, pen);
            Polyline(c.hdc, pts.as_ptr(), pts.len() as i32);
            SelectObject(c.hdc, old);
            DeleteObject(pen);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rookparcel_core::Bitfield;

    /// D108: the drop-down sits over the Speed tab's graph, the rates' legend beside it on
    /// its row; without one the rates are where they always were.
    #[test]
    fn the_speed_graph_goes_under_its_drop_down() {
        let rc = RECT { left: 0, top: 0, right: 600, bottom: 300 };
        let (legend, area) = speed_rows(&rc, None, 96);
        assert_eq!((legend.x, legend.y), (8 + 70, 8));
        assert_eq!((area.left, area.top, area.right, area.bottom), (8, 28, 592, 292));
        for dpi in [96, 144, 192] {
            let (x, y, w) = speed_combo_place(dpi);
            let combo = RECT { left: x, top: y, right: x + w, bottom: y + scale(23, dpi) };
            let (legend, area) = speed_rows(&rc, Some(combo), dpi);
            assert!(legend.x >= combo.right, "the legend beside the drop-down at {dpi} DPI");
            assert!(legend.y >= combo.top && legend.y + scale(18, dpi) <= combo.bottom + 1);
            assert!(area.top > combo.bottom, "the graph under it at {dpi} DPI");
            assert_eq!((area.left, area.right, area.bottom), (x, 600 - x, 300 - x));
        }
        // a drop-down shorter than the legend still leaves the legend's row whole
        let low = RECT { left: 8, top: 8, right: 178, bottom: 16 };
        assert_eq!(speed_rows(&rc, Some(low), 96).1.top, 8 + 18 + 6);
    }

    #[test]
    fn the_piece_map_leaves_the_rest_of_the_page_to_the_list() {
        let mut d = Detail::default();
        // before the first reply: one hint line
        assert_eq!(piece_map_height(&d, 500, 300, 96), 26);
        // 10 pieces fit on one row of 49 squares: header, a row, padding
        d.have = Some(Bitfield::new(10, false));
        assert_eq!(piece_map_height(&d, 500, 300, 96), 22 + 10 + 8);
        // 5,000 pieces would need 103 rows: two fifths of the page
        d.have = Some(Bitfield::new(5000, false));
        assert_eq!(piece_map_height(&d, 500, 300, 96), 120);
        // a very short page still shows the header and a row, never more than the page
        assert_eq!(piece_map_height(&d, 500, 50, 96), 40);
        assert_eq!(piece_map_height(&d, 500, 30, 96), 30);
        // twice the size at 192 DPI
        d.have = Some(Bitfield::new(10, false));
        assert_eq!(piece_map_height(&d, 1000, 600, 192), 80);
    }

    /// Long headings used to be struck through by the rule, and a label wider than
    /// half a column ran into its value. Check the actual pixels on a memory DC.
    #[test]
    fn general_keeps_a_gap_after_long_headings_and_labels() {
        use windows_sys::Win32::Graphics::Gdi::{
            CreateCompatibleBitmap, CreateCompatibleDC, DEFAULT_GUI_FONT, DeleteDC, GetDC, GetPixel,
            GetStockObject, PatBlt, ReleaseDC, WHITENESS,
        };
        unsafe {
            let screen = GetDC(std::ptr::null_mut());
            let dc = CreateCompatibleDC(screen);
            let bmp = CreateCompatibleBitmap(screen, 800, 200);
            ReleaseDC(std::ptr::null_mut(), screen);
            let old = SelectObject(dc, bmp);
            let font = GetStockObject(DEFAULT_GUI_FONT);
            let detail = Detail::default();
            for dpi in [96, 120, 144, 192] {
                let c = PaintCtx {
                    hdc: dc,
                    rc: RECT { left: 0, top: 0, right: 800, bottom: 200 },
                    dpi,
                    font,
                    bold: font,
                    status: None,
                    detail: &detail,
                    suspicious: None,
                    comment: None,
                    scroll: 0,
                    comment_cut: Default::default(),
                    fields: Default::default(),
                    speed: Default::default(),
                };
                PatBlt(dc, 0, 0, 800, 200, WHITENESS);
                let title = "A general heading long enough to cross the old rule";
                let y = section(&c, title, 0);
                let end = c.s(8) + bold_w(&c, title);
                assert!(end > c.s(78));
                assert_eq!(GetPixel(dc, end + c.s(4), y / 2), 0xffffff);
                assert_eq!(GetPixel(dc, end + c.s(10), y / 2), theme::sys().shadow);

                let long = "W".repeat(100);
                let want = bold_w(&c, &long) + c.s(8);
                for (i, width) in [160, 280].into_iter().enumerate() {
                    let r = pair_at(&c, 0, y * (i as i32 + 1), c.s(width), want, &long, "10.0 kB/s");
                    assert_eq!(r.left, if width == 160 { c.s(160) / 2 } else { c.s(280) - c.s(105) });
                    for x in r.left - c.s(6)..r.left {
                        assert!((r.top..r.bottom).all(|row| GetPixel(dc, x, row) == 0xffffff));
                    }
                    // Copy and UI Automation get the original label even when GDI adds "...".
                    assert_eq!(c.fields.borrow()[i].label, long);
                }
                let short = pair_at(&c, 0, 3 * y, c.s(280), c.s(105), "Time:", "0s");
                assert_eq!(short.left, c.s(105));
            }
            SelectObject(dc, old);
            DeleteObject(bmp);
            DeleteDC(dc);
        }
    }

    /// The General tab scrolls by [`general_height`]: it is what [`general`] paints, with and
    /// without the optional lines, at 100 % and 200 %, scrolled or not.
    #[test]
    fn the_general_tab_paints_its_computed_height() {
        use windows_sys::Win32::Graphics::Gdi::{
            CreateCompatibleBitmap, CreateCompatibleDC, DEFAULT_GUI_FONT, DeleteDC, DeleteObject, GetDC,
            GetStockObject, ReleaseDC,
        };
        let st = rookparcel_core::TorrentStatus::default();
        let extra = RowExtra { user_paused: false, label: "", tags: &[], fake: None, shutdown: None };
        let detail = Detail::default();
        unsafe {
            let screen = GetDC(std::ptr::null_mut());
            let dc = CreateCompatibleDC(screen);
            let bmp = CreateCompatibleBitmap(screen, 900, 900);
            ReleaseDC(std::ptr::null_mut(), screen);
            let old = SelectObject(dc, bmp);
            let font = GetStockObject(DEFAULT_GUI_FONT) as HFONT;
            for dpi in [96, 192] {
                for (suspicious, comment) in [(false, false), (true, false), (false, true), (true, true)] {
                    for scroll in [0, 40] {
                        let c = PaintCtx {
                            hdc: dc,
                            rc: RECT { left: 0, top: 0, right: 900, bottom: 200 },
                            dpi,
                            font,
                            bold: font,
                            status: Some((&st, extra)),
                            detail: &detail,
                            suspicious: suspicious.then(|| "why".to_owned()),
                            comment: comment.then(|| ("Comment:", "a comment".to_owned())),
                            scroll,
                            comment_cut: Default::default(),
                            fields: Default::default(),
                            speed: Default::default(),
                        };
                        assert_eq!(
                            general(&c),
                            general_height(dpi, suspicious, comment),
                            "dpi {dpi}, suspicious {suspicious}, comment {comment}, scroll {scroll}"
                        );
                        // issue #34: every field painted is there for the menu, apart from
                        // the others, where it shows (after the scroll)
                        let fields = c.fields.borrow();
                        let want = 2 + 12 + 1 + suspicious as usize + 6 + 1 + comment as usize + 1;
                        assert_eq!(fields.len(), want);
                        for (i, a) in fields.iter().enumerate() {
                            for b in &fields[i + 1..] {
                                let apart = a.rect.right <= b.rect.left
                                    || b.rect.right <= a.rect.left
                                    || a.rect.bottom <= b.rect.top
                                    || b.rect.bottom <= a.rect.top;
                                assert!(apart, "{} and {} overlap", a.label, b.label);
                            }
                        }
                        let hash = fields.iter().find(|f| f.label == tr!(GenHash)).unwrap();
                        let on = POINT { x: hash.rect.right - 1, y: hash.rect.top + 1 };
                        assert_eq!(field_at(&fields, on).map(|f| f.label.as_str()), Some(tr!(GenHash)));
                        let end = c.rc.top - scroll + general_height(dpi, suspicious, comment);
                        assert!(field_at(&fields, POINT { x: on.x, y: end + 5 }).is_none());
                        let all = copy_all(&fields);
                        // a line each for the fields with a value, in order, Windows line breaks
                        let lines: Vec<String> = fields
                            .iter()
                            .filter(|f| !f.value.trim().is_empty())
                            .map(|f| format!("{} {}", f.label.trim(), f.value.trim()))
                            .collect();
                        assert!(!lines.is_empty());
                        assert_eq!(all, lines.join("\r\n"));
                        assert_eq!(all.contains("a comment"), comment);
                    }
                }
            }
            SelectObject(dc, old);
            DeleteObject(bmp);
            DeleteDC(dc);
        }
        // a comment too long for its line is reported for the tooltip, a short one is not
        unsafe {
            let screen = GetDC(std::ptr::null_mut());
            let dc = CreateCompatibleDC(screen);
            let bmp = CreateCompatibleBitmap(screen, 300, 300);
            ReleaseDC(std::ptr::null_mut(), screen);
            let old = SelectObject(dc, bmp);
            let font = GetStockObject(DEFAULT_GUI_FONT) as HFONT;
            for (text, cut) in [("short", false), (&"long comment ".repeat(40)[..], true)] {
                let c = PaintCtx {
                    hdc: dc,
                    rc: RECT { left: 0, top: 0, right: 300, bottom: 300 },
                    dpi: 96,
                    font,
                    bold: font,
                    status: Some((&st, extra)),
                    detail: &detail,
                    suspicious: None,
                    comment: Some(("Comment:", text.to_owned())),
                    scroll: 0,
                    comment_cut: Default::default(),
                    fields: Default::default(),
                    speed: Default::default(),
                };
                general(&c);
                assert_eq!(c.comment_cut.get().is_some(), cut, "{text}");
            }
            SelectObject(dc, old);
            DeleteObject(bmp);
            DeleteDC(dc);
        }
        // the optional lines add a line each
        assert_eq!(general_height(96, true, true), general_height(96, false, false) + 2 * 18);
    }
}
