//! Preferences > Transfer Cap's daily bar chart (D108): one bar a day (downloads under uploads),
//! the cap's period shaded, a line of the period's running total against a dashed line at the
//! cap. The model is the frontend's ([`transfer_cap::chart`]); this only draws it.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use rookparcel_frontend::fmt;
use rookparcel_frontend::palette::DrawPalette;
use rookparcel_frontend::transfer_cap::Chart;

use crate::canvas::{self, Canvas, faded, fill, frame, rgb};
use crate::icons;

/// The days the chart spans.
pub const DAYS: usize = 31;

pub struct CapChart {
    pub widget: Canvas,
    chart: Rc<RefCell<Option<Chart>>>,
}

impl CapChart {
    pub fn new() -> CapChart {
        let chart = Rc::new(RefCell::new(None));
        let c = chart.clone();
        let widget = Canvas::new(move |w, s, width, height| {
            if let Some(chart) = &*c.borrow() {
                paint(w, s, width, height, chart);
            }
        });
        widget.set_size_request(420, 170);
        widget.set_hexpand(true);
        CapChart { widget, chart }
    }

    /// Shows `chart`, when it differs from what is shown.
    pub fn set(&self, chart: Chart) {
        if self.chart.borrow().as_ref() != Some(&chart) {
            *self.chart.borrow_mut() = Some(chart);
            self.widget.queue_draw();
        }
    }
}

/// Draws `chart` over the whole canvas; the page and the Speed tab share it.
pub fn paint(w: &gtk::Widget, s: &gtk::Snapshot, width: f32, height: f32, chart: &Chart) {
    let fg = w.color();
    let line_h = (w.create_pango_layout(Some("Mg")).pixel_size().1 as f32 + 2.0).max(12.0);
    let rtl = w.direction() == gtk::TextDirection::Rtl;
    let pal = DrawPalette::for_dark(icons::dark());
    // the scale's labels sit at the leading edge, the bars take the rest
    let label_w = w.create_pango_layout(Some(&fmt::size(chart.top))).pixel_size().0 as f32 + 8.0;
    let (left, top) = (if rtl { 0.0 } else { label_w }, 4.0);
    let (pw, ph) = (width - label_w - 4.0, height - top - line_h - 4.0);
    if pw < 20.0 || ph < 20.0 || chart.days.is_empty() {
        return;
    }
    let n = chart.days.len();
    let slot = pw / n as f32;
    let top_v = chart.top as f64;
    // a value's height above the baseline
    let h_of = |v: u64| (v as f64 / top_v * f64::from(ph - 2.0)) as f32;
    let base = top + ph - 1.0;
    let col = |i: usize| left + if rtl { (n - 1 - i) as f32 } else { i as f32 } * slot;

    // the period's days, shaded
    let shade = faded(w, 0.08);
    for (i, d) in chart.days.iter().enumerate() {
        if d.in_period {
            fill(s, col(i), top, slot, ph, &shade);
        }
    }
    // grid and scale
    let grid = faded(w, 0.15);
    for k in 0..=2u64 {
        let y = top + (ph - 1.0) * (2 - k) as f32 / 2.0;
        if k > 0 && k < 2 {
            fill(s, left + 1.0, y.floor(), pw - 2.0, 1.0, &grid);
        }
        let text = fmt::size(chart.top * k / 2);
        // right-aligned before the plot, or from the strip's start after it in a right-to-left UI
        let x = if rtl { left + pw + 4.0 } else { left - 4.0 };
        // level with its line; the top one is kept inside the widget
        let ty = (y - line_h / 2.0).max(top - 2.0);
        canvas::text(w, s, &text, (x, ty, line_h), !rtl, &fg);
    }
    // the bars: downloads at the bottom, uploads on them
    let (down, up) = (rgb(pal.graph_down), rgb(pal.graph_up));
    let bar = (slot - 2.0).max(1.0);
    for (i, d) in chart.days.iter().enumerate() {
        let x = col(i) + (slot - bar) / 2.0;
        let hd = h_of(d.down);
        let hu = h_of(d.up);
        fill(s, x, base - hd, bar, hd, &down);
        fill(s, x, base - hd - hu, bar, hu, &up);
    }
    frame(s, left, top, pw, ph, &faded(w, 0.45));
    // the first day at the plot's left edge and the last at its right edge (swapped in a
    // right-to-left language); the last is left out when the two would touch
    let label = |i: usize| {
        let text = fmt::date(chart.days[i].day);
        let tw = w.create_pango_layout(Some(&text)).pixel_size().0 as f32;
        (text, tw)
    };
    let (first, fw) = label(0);
    let (last, lw) = label(n - 1);
    let (lead, lead_w, trail, trail_w) = if rtl { (last, lw, first, fw) } else { (first, fw, last, lw) };
    let y = top + ph + 2.0;
    canvas::text(w, s, &lead, (left, y, line_h), false, &fg);
    if lead_w + trail_w + 8.0 <= pw {
        canvas::text(w, s, &trail, (left + pw - trail_w, y, line_h), false, &fg);
    }
    // the cap's line and the running total in it
    let cr = s.append_cairo(&gtk::graphene::Rect::new(left, top, pw, ph));
    // nothing is drawn outside the plot
    cr.rectangle(f64::from(left), f64::from(top), f64::from(pw), f64::from(ph));
    cr.clip();
    if chart.limit > 0 {
        let y = f64::from(base) - f64::from(h_of(chart.limit)) + 0.5;
        // the uploads' bars are red: the cap is the text colour
        cr.set_source_rgba(fg.red().into(), fg.green().into(), fg.blue().into(), 0.9);
        cr.set_line_width(1.5);
        cr.set_dash(&[5.0, 3.0], 0.0);
        cr.move_to(f64::from(left), y);
        cr.line_to(f64::from(left + pw), y);
        let _ = cr.stroke();
        cr.set_dash(&[], 0.0);
    }
    // the running total in the accent blue
    let c = rgb(pal.bar_blue);
    cr.set_source_rgb(c.red().into(), c.green().into(), c.blue().into());
    cr.set_line_width(2.0);
    let mut started = false;
    for (i, d) in chart.days.iter().enumerate().filter(|(_, d)| d.in_period) {
        let x = f64::from(col(i) + slot / 2.0);
        let y = f64::from(base) - f64::from(h_of(d.running));
        if !started {
            // from the zero line at the period's first bar
            cr.move_to(x, f64::from(base));
            started = true;
        }
        cr.line_to(x, y);
    }
    let _ = cr.stroke();
}
