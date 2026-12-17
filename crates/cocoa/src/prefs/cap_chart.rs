//! Preferences > Transfer Cap's chart on `RPCanvas` (`Kind::CapChart`, D108): a bar for each of
//! the last days' traffic counted toward the cap (download under upload, the speed graph's
//! colours), the cap's current period shaded, its running total as an accent-coloured line and
//! the cap as a line across in the text colour. The model is the shared one (`transfer_cap::chart`); this only draws it.

use std::any::Any;

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{NSBezierPath, NSColor, NSLineJoinStyle, NSTextAlignment};
use objc2_foundation::NSPoint;
use rookparcel_frontend::fmt;
use rookparcel_frontend::lang::{self, S};
use rookparcel_frontend::palette::DrawPalette;
use rookparcel_frontend::transfer_cap::Chart;

use crate::canvas::{self, Kind, Painter, RPCanvas, rect, srgb};
use crate::ui::layout;

/// Days of bars.
pub(crate) const DAYS: usize = 31;

/// A new chart canvas (its painter registered).
pub(crate) fn build(mtm: MainThreadMarker) -> Retained<RPCanvas> {
    canvas::register(Kind::CapChart, draw, None);
    let empty = Chart { days: Vec::new(), limit: 0, top: 1 };
    let c = RPCanvas::new(Kind::CapChart, Box::new(empty), mtm);
    layout::height(&c, 150.0);
    layout::min_width(&c, 500.0);
    layout::stretch(&c);
    c.set_accessibility(&crate::ui::text(lang::text(S::PrefCapHistory)), "");
    c
}

/// A chart canvas that takes the room its place gives it (the Speed tab's).
pub(crate) fn build_flexible(mtm: MainThreadMarker) -> Retained<RPCanvas> {
    canvas::register(Kind::CapChart, draw, None);
    let empty = Chart { days: Vec::new(), limit: 0, top: 1 };
    RPCanvas::new(Kind::CapChart, Box::new(empty), mtm)
}

/// Shows `chart`, with `lines` (the usage text) for VoiceOver.
pub(crate) fn set(c: &RPCanvas, chart: Chart, lines: &str) {
    if c.with_value::<Chart, _>(|old| *old == chart) != Some(true) {
        c.set_value(Box::new(chart));
    }
    c.set_accessibility(&crate::ui::text(lang::text(S::PrefCapHistory)), lines);
}

fn draw(p: &Painter, value: &dyn Any) {
    let Some(chart) = value.downcast_ref::<Chart>() else { return };
    let (pad, axis, line) = (6.0, 64.0, 15.0);
    let (left, top) = (pad + axis, pad);
    let (pw, ph) = (p.width() - left - pad, p.height() - top - pad - line);
    if pw < 20.0 || ph < 20.0 || chart.days.is_empty() {
        return;
    }
    let pal = DrawPalette::for_dark(p.dark);
    let (down, up) = (srgb(pal.graph_down), srgb(pal.graph_up));
    let text = NSColor::secondaryLabelColor();
    let top_value = chart.top.max(1) as f64;
    let y_of = |v: u64| top + ph - ph * (v as f64 / top_value).min(1.0);
    let n = chart.days.len() as f64;
    let slot = pw / n;
    let bar_w = (slot * 0.7).max(1.0);
    // the period: a light band behind its days
    if let Some(first) = chart.days.iter().position(|d| d.in_period) {
        let x = left + slot * first as f64;
        p.fill(rect(x, top, left + pw - x, ph), &NSColor::quaternaryLabelColor());
    }
    // the scale: the top value, and the frame
    p.text(&fmt::size(chart.top), rect(pad, top - 2.0, axis - 4.0, line), NSTextAlignment::Right, 0.0, &text);
    p.text("0", rect(pad, top + ph - line + 2.0, axis - 4.0, line), NSTextAlignment::Right, 0.0, &text);
    p.frame(rect(left, top, pw, ph), &NSColor::tertiaryLabelColor());
    // the bars: download at the bottom, upload over it
    for (i, d) in chart.days.iter().enumerate() {
        let x = left + slot * i as f64 + (slot - bar_w) / 2.0;
        let y_down = y_of(d.down);
        p.fill(rect(x, y_down, bar_w, top + ph - y_down), &down);
        let y_up = y_of(d.down.saturating_add(d.up));
        p.fill(rect(x, y_up, bar_w, y_down - y_up), &up);
    }
    // the cap across, and the period's running total up to it
    if chart.limit > 0 {
        let y = y_of(chart.limit);
        // (not red: the uploads are)
        p.line((left, y), (left + pw, y), 1.5, &NSColor::labelColor());
        let points: Vec<(f64, f64)> = chart
            .days
            .iter()
            .enumerate()
            .filter(|(_, d)| d.in_period)
            .map(|(i, d)| (left + slot * (i as f64 + 0.5), y_of(d.running)))
            .collect();
        if let Some(&(x0, y0)) = points.first() {
            let path = NSBezierPath::bezierPath();
            path.moveToPoint(NSPoint::new(x0, y0));
            for &(x, y) in &points[1..] {
                path.lineToPoint(NSPoint::new(x, y));
            }
            path.setLineWidth(2.0);
            path.setLineJoinStyle(NSLineJoinStyle::Round);
            NSColor::controlAccentColor().setStroke();
            path.stroke();
        }
    }
    // the first and last days under the bars
    let (first, last) = (chart.days[0].day, chart.days[chart.days.len() - 1].day);
    let y = top + ph + 1.0;
    p.text(&fmt::date(first), rect(left, y, 120.0, line), NSTextAlignment::Left, 0.0, &text);
    p.text(&fmt::date(last), rect(left + pw - 120.0, y, 120.0, line), NSTextAlignment::Right, 0.0, &text);
}
