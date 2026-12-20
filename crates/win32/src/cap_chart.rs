//! Preferences > Transfer Cap's chart (D108): a bar for each day's traffic counted toward the
//! cap (downloads at the bottom, uploads on top, in the Speed tab's colours), the cap's period
//! shaded, the period's running total as a line and the cap as a red line across. The model
//! is the shared [`rookparcel_frontend::transfer_cap::chart`]; this only draws it, as
//! `sched_grid` draws the scheduler's table. The day under the pointer is named in the corner.
//!
//! A window class of its own (`RookparcelCapChart`) for the dialog template; the dialog hands
//! it the chart with [`set`]. The Speed tab's Transfer Cap and Transfer History graphs (D108)
//! are painted by the same [`draw_chart`], in a part of the tab's panel.

use std::mem::zeroed;
use std::ptr::null;

use rookparcel_frontend::transfer_cap::Chart;
use rookparcel_frontend::{fmt, tr};
use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreatePen, CreateSolidBrush, DT_CALCRECT,
    DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_RTLREADING, DT_SINGLELINE, DT_VCENTER, DeleteDC,
    DeleteObject, DrawTextW, EndPaint, FillRect, FrameRect, GetTextMetricsW, HDC, HFONT, HGDIOBJ,
    InvalidateRect, LineTo, MoveToEx, PAINTSTRUCT, PS_DASH, PS_SOLID, Polyline, SRCCOPY, SelectObject,
    SetBkMode, SetTextColor, TEXTMETRICW, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    IsWindowEnabled, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, GWLP_USERDATA, GetClassNameW, GetClientRect, GetParent, GetWindowLongPtrW, IDC_ARROW,
    LoadCursorW, RegisterClassExW, SetWindowLongPtrW, WM_ENABLE, WM_ERASEBKGND, WM_GETFONT, WM_MOUSEMOVE,
    WM_NCCREATE, WM_NCDESTROY, WM_PAINT, WNDCLASSEXW,
};

use crate::details::rgb;
use crate::theme::{self, Brush};
use crate::util::{point_from_lparam, rtl, scale, send, wide};
use windows_sys::Win32::Graphics::Gdi::DrawFocusRect;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging::{WM_GETOBJECT, WM_KILLFOCUS, WM_SETFOCUS};

pub const CLASS: &str = "RookparcelCapChart";

/// The days the page shows: a month and a day, so a monthly period is seen whole.
pub const DAYS: usize = 31;

struct State {
    chart: Option<Chart>,
    /// The day (index into the chart's days) under the pointer.
    hover: Option<usize>,
}

/// `f` with the chart `hwnd`'s state, lent one `&mut` at a time; `None` for a window that is
/// not one.
unsafe fn with_chart<R>(hwnd: HWND, f: impl FnOnce(&mut State) -> R) -> Option<R> {
    unsafe {
        let mut class = [0u16; 64];
        let n = GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32);
        if n <= 0 || String::from_utf16_lossy(&class[..n as usize]) != CLASS {
            return None;
        }
        crate::dialogs::with_state_at(hwnd, GWLP_USERDATA, f)
    }
}

/// Shows `chart` in the chart `hwnd`; repainted only when it changed (the page hands it the
/// chart every second).
pub unsafe fn set(hwnd: HWND, chart: Chart) {
    unsafe {
        let changed = with_chart(hwnd, |s| {
            if s.chart.as_ref() == Some(&chart) {
                return false;
            }
            if s.hover.is_some_and(|i| i >= chart.days.len()) {
                s.hover = None;
            }
            crate::uia::update(
                hwnd,
                windows_sys::Win32::UI::Accessibility::UIA_ImageControlTypeId,
                tr!(PageTransferCap),
                &chart.summary(),
            );
            s.chart = Some(chart);
            true
        });
        if changed == Some(true) {
            InvalidateRect(hwnd, null(), 0);
        }
    }
}

/// The chart the window `hwnd` shows.
#[cfg(test)]
pub unsafe fn get(hwnd: HWND) -> Option<Chart> {
    unsafe { with_chart(hwnd, |s| s.chart.clone()).flatten() }
}

pub fn register() {
    let name = wide(CLASS);
    unsafe {
        let mut wc: WNDCLASSEXW = zeroed();
        wc.cbSize = size_of::<WNDCLASSEXW>() as u32;
        wc.lpfnWndProc = Some(proc_);
        wc.hInstance = GetModuleHandleW(null());
        wc.hCursor = LoadCursorW(std::ptr::null_mut(), IDC_ARROW);
        wc.lpszClassName = name.as_ptr();
        // registering twice (a second Preferences) fails harmlessly
        RegisterClassExW(&wc);
    }
}

/// Where things go in a client area `w` × `h` pixels, with text lines `line_h` high and the
/// scale's label `label_w` wide: the scale on the left, the first and last dates under the
/// plot.
pub(crate) struct Layout {
    pub plot: RECT,
    line_h: i32,
}

impl Layout {
    #[cfg(test)]
    pub(crate) fn new(w: i32, h: i32, label_w: i32, line_h: i32) -> Layout {
        Layout::in_rect(&RECT { left: 0, top: 0, right: w, bottom: h }, label_w, line_h)
    }

    /// The layout in `rc` (a part of a window: the Speed tab's area under its drop-down).
    pub(crate) fn in_rect(rc: &RECT, label_w: i32, line_h: i32) -> Layout {
        let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);
        let left = rc.left + (label_w + 4).min(w / 3);
        let plot = RECT {
            left,
            top: rc.top + line_h / 2,
            right: (rc.left + w - 1).max(left + 1),
            bottom: (rc.top + h - line_h - 2).max(rc.top + line_h),
        };
        Layout { plot, line_h }
    }

    /// Day `i` of `n`'s column, between the plot's frame lines.
    pub(crate) fn slot(&self, i: usize, n: usize) -> (i32, i32) {
        let (l, w) = (self.plot.left + 1, (self.plot.right - self.plot.left - 2).max(0));
        let n = n.max(1) as i64;
        let x = |k: i64| l + (i64::from(w) * k / n) as i32;
        (x(i as i64), x(i as i64 + 1))
    }

    /// The height `v` of `top` reaches from the plot's floor.
    pub(crate) fn y_of(&self, v: u64, top: u64) -> i32 {
        let h = i64::from((self.plot.bottom - self.plot.top - 2).max(0));
        let up = (u128::from(v.min(top)) * h as u128 / u128::from(top.max(1))) as i32;
        self.plot.bottom - 1 - up
    }

    /// The day of `n` at `x`, `y`; `None` off the plot.
    pub(crate) fn hit(&self, x: i32, y: i32, n: usize) -> Option<usize> {
        if n == 0 || y < self.plot.top || y >= self.plot.bottom {
            return None;
        }
        (0..n).find(|&i| {
            let (a, b) = self.slot(i, n);
            x >= a && x < b
        })
    }
}

unsafe fn text_width(dc: HDC, s: &str) -> i32 {
    let w: Vec<u16> = s.encode_utf16().chain(Some(0)).collect();
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    unsafe {
        DrawTextW(dc, w.as_ptr(), w.len() as i32 - 1, &mut r, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX)
    };
    r.right - r.left
}

unsafe fn text(dc: HDC, s: &str, rc: &RECT, flags: u32) {
    let w: Vec<u16> = s.encode_utf16().chain(Some(0)).collect();
    let mut r = *rc;
    let flags = flags | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | rtl(DT_RTLREADING);
    unsafe { DrawTextW(dc, w.as_ptr(), w.len() as i32 - 1, &mut r, flags) };
}

unsafe fn fill(dc: HDC, rc: &RECT, color: u32) {
    unsafe {
        let b = CreateSolidBrush(rgb(color));
        FillRect(dc, rc, b);
        DeleteObject(b as HGDIOBJ);
    }
}

/// The font's line height in `dc`.
unsafe fn line_height(dc: HDC) -> i32 {
    unsafe {
        let mut tm: TEXTMETRICW = zeroed();
        GetTextMetricsW(dc, &mut tm);
        tm.tmHeight.max(8)
    }
}

/// Paints into a memory bitmap, then copies it to the window in one go (as `sched_grid`), so
/// the hover and the page's refresh do not flicker.
unsafe fn paint(hwnd: HWND, s: &State) {
    unsafe {
        let mut ps: PAINTSTRUCT = zeroed();
        let window = BeginPaint(hwnd, &mut ps);
        let mut rc: RECT = zeroed();
        GetClientRect(hwnd, &mut rc);
        let (w, h) = (rc.right.max(1), rc.bottom.max(1));
        let dc = CreateCompatibleDC(window);
        let bmp = CreateCompatibleBitmap(window, w, h);
        let old_bmp = SelectObject(dc, bmp as HGDIOBJ);
        draw(hwnd, dc, &rc, s);
        if GetFocus() == hwnd {
            DrawFocusRect(dc, &rc);
        }
        BitBlt(window, 0, 0, w, h, dc, 0, 0, SRCCOPY);
        SelectObject(dc, old_bmp);
        DeleteObject(bmp as HGDIOBJ);
        DeleteDC(dc);
        EndPaint(hwnd, &ps);
    }
}

/// The layout in `rc` for its chart's scale label, in `dc`'s font.
unsafe fn layout_in(dc: HDC, rc: &RECT, chart: Option<&Chart>) -> Layout {
    unsafe {
        let label = chart.map(|c| fmt::size(c.top)).unwrap_or_default();
        Layout::in_rect(rc, text_width(dc, &label), line_height(dc))
    }
}

/// The day of `chart` at `x`, `y` when it is drawn in `rc` with `dc`'s font.
pub(crate) unsafe fn hit_in(dc: HDC, rc: &RECT, chart: &Chart, x: i32, y: i32) -> Option<usize> {
    unsafe { layout_in(dc, rc, Some(chart)).hit(x, y, chart.days.len()) }
}

/// The chart in `dc`, `rc` being the client area. Disabled (never, today), the text is grey.
unsafe fn draw(hwnd: HWND, dc: HDC, rc: &RECT, s: &State) {
    unsafe {
        let enabled = IsWindowEnabled(hwnd) != 0;
        FillRect(dc, rc, theme::brush(Brush::Face));
        let font = send(GetParent(hwnd), WM_GETFONT, 0, 0) as HFONT;
        let old_font = SelectObject(dc, font as HGDIOBJ);
        SetBkMode(dc, TRANSPARENT as i32);
        let sys = theme::sys();
        SetTextColor(dc, if enabled { sys.button_text } else { sys.gray_text });
        let dpi = GetDpiForWindow(hwnd).max(96);
        draw_chart(dc, rc, s.chart.as_ref(), s.hover, sys.button_text, dpi);
        SelectObject(dc, old_font);
    }
}

/// Paints `chart` (an empty plot for none) in `rc` of `dc`, whose font, text colour and
/// transparent background the caller set: the bars, the period shaded with its running total,
/// the cap's dashed line in `cap_line` (the text's colour: the uploads are red), the scale and the
/// first and last days, and the day `hover`'s figures. Preferences' chart and the Speed tab's
/// Transfer Cap and Transfer History (D108).
pub(crate) unsafe fn draw_chart(
    dc: HDC,
    rc: &RECT,
    chart: Option<&Chart>,
    hover: Option<usize>,
    cap_line: COLORREF,
    dpi: u32,
) {
    unsafe {
        let p = theme::draw();
        let l = layout_in(dc, rc, chart);
        fill(dc, &l.plot, p.bar_bg);
        if let Some(c) = chart {
            let n = c.days.len();
            // the period's days shaded, then each day's bar: downloads below, uploads on them
            let shade = p.blend(p.bar_blue, 0.15);
            let gap = |a: i32, b: i32| if b - a >= 4 { 1 } else { 0 };
            for (i, d) in c.days.iter().enumerate() {
                let (a, b) = l.slot(i, n);
                if d.in_period {
                    fill(
                        dc,
                        &RECT { left: a, top: l.plot.top + 1, right: b, bottom: l.plot.bottom - 1 },
                        shade,
                    );
                }
                let g = gap(a, b);
                let down_top = l.y_of(d.down, c.top);
                let up_top = l.y_of(d.down.saturating_add(d.up), c.top);
                let floor = l.plot.bottom - 1;
                if down_top < floor {
                    fill(dc, &RECT { left: a + g, top: down_top, right: b - g, bottom: floor }, p.graph_down);
                }
                if up_top < down_top {
                    fill(dc, &RECT { left: a + g, top: up_top, right: b - g, bottom: down_top }, p.graph_up);
                }
            }
            // the period's running total: up to the end of each day, from nothing at its start
            let mut pts: Vec<POINT> = Vec::new();
            for (i, d) in c.days.iter().enumerate().filter(|(_, d)| d.in_period) {
                let (a, b) = l.slot(i, n);
                if pts.is_empty() {
                    pts.push(POINT { x: a, y: l.y_of(0, c.top) });
                }
                pts.push(POINT { x: b, y: l.y_of(d.running, c.top) });
            }
            if pts.len() >= 2 {
                let pen = CreatePen(PS_SOLID, scale(2, dpi).max(1), rgb(p.bar_blue));
                let old = SelectObject(dc, pen as HGDIOBJ);
                Polyline(dc, pts.as_ptr(), pts.len() as i32);
                SelectObject(dc, old);
                DeleteObject(pen as HGDIOBJ);
            }
            // the cap across the plot: dashed, in the text's colour (the uploads are red)
            if c.limit > 0 {
                let y = l.y_of(c.limit, c.top);
                let pen = CreatePen(PS_DASH, 1, cap_line);
                let old = SelectObject(dc, pen as HGDIOBJ);
                MoveToEx(dc, l.plot.left + 1, y, std::ptr::null_mut());
                LineTo(dc, l.plot.right - 1, y);
                SelectObject(dc, old);
                DeleteObject(pen as HGDIOBJ);
            }
            // the scale's top, the first and last days, and the hovered day
            let r = RECT {
                left: rc.left,
                top: l.plot.top - l.line_h / 2,
                right: l.plot.left - 3,
                bottom: l.plot.top + l.line_h / 2,
            };
            text(dc, &fmt::size(c.top), &r, DT_RIGHT);
            let r = RECT {
                left: rc.left,
                top: l.plot.bottom - l.line_h / 2,
                right: l.plot.left - 3,
                bottom: l.plot.bottom + l.line_h / 2,
            };
            text(dc, "0", &r, DT_RIGHT);
            let under =
                RECT { left: l.plot.left, top: l.plot.bottom + 1, right: l.plot.right, bottom: rc.bottom };
            if let (Some(first), Some(last)) = (c.days.first(), c.days.last()) {
                text(dc, &fmt::date(first.day), &under, DT_LEFT);
                text(dc, &fmt::date(last.day), &under, DT_RIGHT);
            }
            if let Some(d) = hover.and_then(|i| c.days.get(i)) {
                let line = format!(
                    "{}: {}  {}",
                    fmt::date(d.day),
                    tr!(CapUploaded, size = fmt::size(d.up)),
                    tr!(CapDownloaded, size = fmt::size(d.down))
                );
                let r = RECT {
                    left: l.plot.left + 4,
                    top: l.plot.top + 1,
                    right: l.plot.right - 4,
                    bottom: l.plot.top + 1 + l.line_h,
                };
                fill(
                    dc,
                    &RECT { left: r.left - 2, right: (r.left + text_width(dc, &line) + 2).min(r.right), ..r },
                    p.bar_bg,
                );
                text(dc, &line, &r, DT_LEFT | DT_END_ELLIPSIS);
            }
        }
        FrameRect(dc, &l.plot, theme::brush(Brush::Border));
    }
}

/// The day under the pointer at `lp` (a mouse message's), in the chart's layout.
unsafe fn hit(hwnd: HWND, lp: LPARAM, chart: Option<&Chart>) -> Option<usize> {
    use windows_sys::Win32::Graphics::Gdi::{GetDC, ReleaseDC};
    unsafe {
        let chart = chart?;
        let (x, y) = point_from_lparam(lp);
        let mut rc: RECT = zeroed();
        GetClientRect(hwnd, &mut rc);
        let dc = GetDC(hwnd);
        let font = send(GetParent(hwnd), WM_GETFONT, 0, 0) as HFONT;
        let old = SelectObject(dc, font as HGDIOBJ);
        let day = hit_in(dc, &rc, chart, x, y);
        SelectObject(dc, old);
        ReleaseDC(hwnd, dc);
        day
    }
}

unsafe extern "system" fn proc_(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_NCCREATE {
            let s = Box::new(State { chart: None, hover: None });
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(s) as isize);
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        let p = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State;
        if p.is_null() {
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        if msg == WM_NCDESTROY {
            crate::uia::remove(hwnd);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(p));
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        let with = |f: &mut dyn FnMut(&mut State)| crate::dialogs::with_state_at(hwnd, GWLP_USERDATA, f);
        match msg {
            WM_GETOBJECT => {
                crate::uia::object(hwnd, wp, lp).unwrap_or_else(|| DefWindowProcW(hwnd, msg, wp, lp))
            }
            WM_SETFOCUS | WM_KILLFOCUS => {
                InvalidateRect(hwnd, null(), 0);
                0
            }
            WM_PAINT => {
                if with(&mut |s| paint(hwnd, s)).is_none() {
                    return DefWindowProcW(hwnd, msg, wp, lp);
                }
                0
            }
            WM_ERASEBKGND => 1,
            WM_ENABLE => {
                InvalidateRect(hwnd, null(), 0);
                0
            }
            WM_MOUSEMOVE => {
                let mut dirty = false;
                with(&mut |s| {
                    let day = hit(hwnd, lp, s.chart.as_ref());
                    dirty = day != s.hover;
                    s.hover = day;
                });
                // told when the pointer leaves, so the day's line goes with it
                let mut t = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut t);
                if dirty {
                    InvalidateRect(hwnd, null(), 0);
                }
                0
            }
            WM_MOUSELEAVE => {
                let mut dirty = false;
                with(&mut |s| dirty = s.hover.take().is_some());
                if dirty {
                    InvalidateRect(hwnd, null(), 0);
                }
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_are_hit_where_they_are_drawn() {
        let l = Layout::new(500, 100, 40, 13);
        assert_eq!(l.plot.left, 44);
        assert!(l.plot.bottom + 13 <= 100, "the dates fit under the plot");
        for i in [0, 15, 30] {
            let (a, b) = l.slot(i, DAYS);
            assert!(b > a, "day {i} has a column");
            assert_eq!(l.hit(a, l.plot.top + 5, DAYS), Some(i));
            assert_eq!(l.hit(b - 1, l.plot.bottom - 1, DAYS), Some(i));
        }
        // the columns cover the plot between its frame lines, edge to edge
        assert_eq!(l.slot(0, DAYS).0, l.plot.left + 1);
        assert_eq!(l.slot(DAYS - 1, DAYS).1, l.plot.right - 1);
        assert_eq!(l.hit(l.plot.left - 2, 50, DAYS), None);
        assert_eq!(l.hit(100, l.plot.bottom + 2, DAYS), None);
        assert_eq!(l.hit(100, 50, 0), None);
    }

    /// The Speed tab draws the chart in a part of its panel (D108): the same layout, moved.
    #[test]
    fn a_chart_in_part_of_a_window_is_moved_whole() {
        let at0 = Layout::new(500, 100, 40, 13);
        let rc = RECT { left: 8, top: 40, right: 508, bottom: 140 };
        let l = Layout::in_rect(&rc, 40, 13);
        assert_eq!(
            (l.plot.left, l.plot.top, l.plot.right, l.plot.bottom),
            (at0.plot.left + 8, at0.plot.top + 40, at0.plot.right + 8, at0.plot.bottom + 40)
        );
        let (a, b) = l.slot(3, 60);
        assert_eq!(l.hit(a, l.plot.top + 2, 60), Some(3));
        assert_eq!(l.hit(b - 1, l.plot.top + 2, 60), Some(3));
        assert_eq!(l.hit(a, at0.plot.top, 60), None, "above the moved plot");
    }

    #[test]
    fn values_scale_to_the_top() {
        let l = Layout::new(500, 100, 40, 13);
        let floor = l.plot.bottom - 1;
        assert_eq!(l.y_of(0, 1000), floor);
        assert_eq!(l.y_of(1000, 1000), l.plot.top + 1);
        assert_eq!(l.y_of(5000, 1000), l.plot.top + 1, "held to the top");
        let half = l.y_of(500, 1000);
        assert!(half < floor && half > l.plot.top + 1);
        // terabytes do not overflow
        assert_eq!(l.y_of(u64::MAX, u64::MAX), l.plot.top + 1);
        // a tiny control still has a plot
        let tiny = Layout::new(10, 5, 40, 13);
        assert!(tiny.plot.right > tiny.plot.left && tiny.plot.bottom > tiny.plot.top);
    }
}
