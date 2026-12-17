//! The Speed tab: the session's download and upload rates over the last ten minutes (600
//! samples, newest at the right), under a legend with the current rates, on a scale of 1, 2 or
//! 5 × 10ⁿ kB/s (`detail::speed_scale`) with four grid lines. Redrawn each second.
//!
//! A pop-up over it chooses the graph, as µTorrent 2.2.1's did (D108): the rates, the transfer
//! cap's period against the cap, or the transfer history of the last 60 days, both drawn by
//! Preferences' cap chart (`prefs::cap_chart`) from `transfer_cap::speed_chart`.

use std::any::Any;
use std::cell::Cell;
use std::collections::VecDeque;

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSBezierPath, NSColor, NSLineJoinStyle, NSPopUpButton, NSTextAlignment, NSTextField, NSView,
};
use objc2_foundation::NSPoint;
use rookparcel_frontend::app::drawn;
use rookparcel_frontend::detail::{Tab, speed_scale};
use rookparcel_frontend::transfer_cap::{self as cap, SpeedGraph};
use rookparcel_frontend::{fmt, lang, tr};

use crate::app::{peek, with_core};
use crate::canvas::{self, Kind, Painter, RPCanvas, rect, srgb};
use crate::commands::Command;
use crate::prefs::cap_chart;
use crate::ui::{self, layout};
use rookparcel_frontend::palette::DrawPalette;

/// The graph's value: the samples, oldest first.
#[derive(Default)]
pub struct Speed {
    pub samples: VecDeque<(u32, u32)>,
}

/// The legend's texts (also what VoiceOver reads).
fn legend(s: &VecDeque<(u32, u32)>) -> [String; 2] {
    let (down, up) = s.back().copied().unwrap_or((0, 0));
    [tr!(SpeedDownload, rate = fmt::speed_always(down)), tr!(SpeedUpload, rate = fmt::speed_always(up))]
}

/// The download and upload lines: the shared palette's, as the other GUIs draw them.
fn colors(dark: bool) -> [Retained<NSColor>; 2] {
    let pal = DrawPalette::for_dark(dark);
    [srgb(pal.graph_down), srgb(pal.graph_up)]
}

fn draw(p: &Painter, value: &dyn Any) {
    let Some(speed) = value.downcast_ref::<Speed>() else { return };
    let (pad, legend_h, axis, line) = (8.0, 22.0, 76.0, 16.0);
    let (left, top) = (pad + axis, pad + legend_h);
    let (pw, ph) = (p.width() - left - pad, p.height() - top - pad);
    if pw < 20.0 || ph < 20.0 {
        return;
    }
    let text = NSColor::labelColor();
    let scale = speed_scale(&speed.samples);

    // the legend
    let mut x = left;
    for (t, color) in legend(&speed.samples).iter().zip(colors(p.dark)) {
        p.fill(rect(x, pad + 3.0, 10.0, 10.0), &color);
        p.text(t, rect(x + 14.0, pad, 220.0, line), NSTextAlignment::Left, 0.0, &text);
        x += 240.0;
    }

    // the grid and the scale
    for i in 0..=4 {
        let y = top + ph * f64::from(i) / 4.0;
        if i > 0 && i < 4 {
            p.fill(rect(left + 1.0, y.floor(), pw - 2.0, 1.0), &NSColor::separatorColor());
        }
        if i < 4 {
            let v = scale * (4 - i) as u64 / 4;
            let label = fmt::speed_always(v as u32);
            p.text(&label, rect(pad, y - line / 2.0, axis - 4.0, line), NSTextAlignment::Right, 0.0, &text);
        }
    }
    p.frame(rect(left, top, pw, ph), &NSColor::tertiaryLabelColor());

    // the two rates
    for (points, color) in drawn::speed_lines(&speed.samples, scale, pw, ph).iter().zip(colors(p.dark)) {
        let Some(&(x0, y0)) = points.first() else { continue };
        let path = NSBezierPath::bezierPath();
        path.moveToPoint(NSPoint::new(left + x0, top + y0));
        for &(x, y) in &points[1..] {
            path.lineToPoint(NSPoint::new(left + x, top + y));
        }
        path.setLineWidth(2.0);
        path.setLineJoinStyle(NSLineJoinStyle::Round);
        color.setStroke();
        path.stroke();
    }
}

/// The tab: the pop-up in a strip at the top, under it the rates' graph or the daily chart
/// (with a line in its place while the cap is off).
pub struct SpeedTab {
    pub view: Retained<NSView>,
    popup: Retained<NSPopUpButton>,
    rates: Retained<RPCanvas>,
    chart: Retained<RPCanvas>,
    off: Retained<NSTextField>,
    graph: Cell<SpeedGraph>,
    /// Refreshes since the history was last asked for.
    since_asked: Cell<u32>,
}

/// How often (in refreshes, one a second) the daily graphs ask for the history again.
const ASK_EVERY: u32 = 30;

/// The tab.
pub fn new(mtm: MainThreadMarker) -> SpeedTab {
    let view = NSView::new(mtm);
    let items: Vec<String> = SpeedGraph::ALL.iter().map(|g| ui::text(g.label())).collect();
    let popup = ui::popup(&items, 0, Command::SpeedGraph, mtm);
    let spacer = layout::spacer(mtm);
    let strip = layout::hstack(&[&popup, &spacer], mtm);
    layout::insets(&strip, 4.0, 8.0, 4.0, 6.0);
    view.addSubview(&strip);
    let rates = RPCanvas::new(Kind::SpeedGraph, Box::new(Speed::default()), mtm);
    let chart = cap_chart::build_flexible(mtm);
    let off = ui::label(&ui::text(tr!(CapOff)), mtm);
    off.setAlignment(NSTextAlignment::Center);
    off.setTextColor(Some(&NSColor::secondaryLabelColor()));
    for v in [&*rates as &NSView, &chart, &off] {
        v.setTranslatesAutoresizingMaskIntoConstraints(false);
        view.addSubview(v);
    }
    let mut constraints = vec![
        strip.topAnchor().constraintEqualToAnchor(&view.topAnchor()),
        strip.leadingAnchor().constraintEqualToAnchor(&view.leadingAnchor()),
        strip.trailingAnchor().constraintEqualToAnchor(&view.trailingAnchor()),
        off.centerXAnchor().constraintEqualToAnchor(&view.centerXAnchor()),
        off.centerYAnchor().constraintEqualToAnchor(&view.centerYAnchor()),
    ];
    for v in [&*rates as &NSView, &chart] {
        constraints.extend([
            v.topAnchor().constraintEqualToAnchor(&strip.bottomAnchor()),
            v.leadingAnchor().constraintEqualToAnchor(&view.leadingAnchor()),
            v.trailingAnchor().constraintEqualToAnchor(&view.trailingAnchor()),
            v.bottomAnchor().constraintEqualToAnchor(&view.bottomAnchor()),
        ]);
    }
    layout::activate(&constraints);
    chart.setHidden(true);
    off.setHidden(true);
    SpeedTab {
        view,
        popup,
        rates,
        chart,
        off,
        graph: Cell::new(SpeedGraph::Rates),
        // the first daily graph shown asks at once
        since_asked: Cell::new(ASK_EVERY - 1),
    }
}

/// The pop-up's choice (`Command::SpeedGraph`): the daily graphs ask for the history at once.
pub fn graph_chosen() {
    let Some(t) = super::tabs() else { return };
    let g = ui::chosen(&t.speed.popup).and_then(|i| SpeedGraph::ALL.get(i).copied()).unwrap_or_default();
    t.speed.graph.set(g);
    if g != SpeedGraph::Rates {
        with_core(|c| c.handle().post_usage_history());
        t.speed.since_asked.set(0);
    }
    refresh(&t.speed);
}

/// Shows what the chosen graph shows now.
pub fn refresh(t: &SpeedTab) {
    let g = t.graph.get();
    if g == SpeedGraph::Rates {
        t.rates.setHidden(false);
        t.chart.setHidden(true);
        t.off.setHidden(true);
        return refresh_rates(&t.rates);
    }
    let n = t.since_asked.get() + 1;
    if n >= ASK_EVERY {
        with_core(|c| c.handle().post_usage_history());
    }
    t.since_asked.set(n % ASK_EVERY);
    // which bytes the cap counts (`transfer_cap_type`): read from the stored options
    let kind =
        peek(|c| c.prefs().get("lt.transfer_cap_type").and_then(|v| v.parse().ok())).flatten().unwrap_or(2);
    let status = cap::status();
    let chart = cap::speed_chart(g, &cap::history(), &status, kind, cap::today());
    t.rates.setHidden(true);
    t.off.setHidden(chart.is_some());
    t.chart.setHidden(chart.is_none());
    if let Some(chart) = chart {
        let lines = if g == SpeedGraph::Cap { cap::used_text(&status) } else { ui::text(g.label()) };
        cap_chart::set(&t.chart, chart, &lines);
    }
}

/// Shows the samples `Detail` has now.
fn refresh_rates(graph: &RPCanvas) {
    let Some(samples) = peek(|c| c.detail().speed.clone()) else { return };
    let [down, up] = legend(&samples);
    graph.set_accessibility(&ui::text(lang::text(Tab::Speed.title())), &format!("{down}, {up}"));
    graph.set_value(Box::new(Speed { samples }));
}

/// Registers the tab's painter.
pub fn register() {
    canvas::register(Kind::SpeedGraph, draw, None);
}
