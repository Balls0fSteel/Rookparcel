//! A test aid (as GTK's): with `ROOKPARCEL_SNAPSHOTS` naming a folder, every two seconds each
//! visible window of this process is drawn into `window-<n>.png` there (its frame view, through
//! `cacheDisplayInRect:toBitmapImageRep:`, so the toolbar and title bar are in it), and
//! `windows.txt` lists each window's title and size and the text of every visible label, text
//! field, button and table cell in it (`snapshot_text` walks the views). Pictures of windows
//! gone since are removed. For checks over SSH without the screen (docs/MACOS_GUI.md "Test and
//! VM workflow").
//!
//! **Cut-off texts** (`tools/gui-audit/README.md`): when the folder also holds a file `audit`,
//! every snapshot measures the texts too and `cut.txt` collects, over the whole run, every
//! visible text that needs more room than it has, one line each:
//! `window [> tab or page] | class | need, has (pt) | key | text`. `key` is the string table's
//! key when the text is a translation (`-`: data or a text put together, such as a number);
//! texts inside table rows (names, values) are listed only when they are translations. What is
//! measured: labels and other read-only text fields (one line: the cell's natural width against
//! the bounds; wrapping: the height the text needs at that width), buttons, check boxes and
//! radio buttons (the cell's natural width), pop-up buttons (the selected title against the
//! cell's title rectangle), segmented controls, table column headers (the header cell against
//! the column's width), tab views (an estimate: the labels' widths plus 24 pt a tab against the
//! view's width), and any of those reaching past the window's edge or past a scroll view that
//! cannot scroll sideways; a window larger than its screen's visible part is listed too (its
//! title as the text). Texts drawn by the app itself (the General tab's bars, the
//! Scheduler's grid) and menus are not measured.
//!
//! The audit file also starts a tour once the main window is up (best with `--demo`): the first
//! torrent selected and every detail tab shown, then Preferences (every page of its sidebar),
//! Add URL, Create Torrent, the Setup Guide, the RSS Downloader and its Add RSS Feed, Statistics,
//! Donate, the notices, Search Sources, Properties, New Label, New Tag, New Profile, About, the
//! Add New Torrent dialog for `audit-sample.torrent` in the folder (when there is one) and Lock
//! (with no PIN yet: the Set PIN form), each through `app::run` as its menu item would; every
//! tab view of each window is cycled through. After each step the other windows are closed; a
//! modal alert (Donate, About, the PIN form) is measured by the next snapshot and ended with
//! `abortModal`, as Escape would. At the end it writes `audit-done`. The file panels, Connect to
//! Remote (a second process) and the Auto Shutdown countdown are left out.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Duration;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, Message};
use objc2_app_kit::{
    NSApplication, NSBitmapImageFileType, NSButton, NSClipView, NSFont, NSFontAttributeName, NSOutlineView,
    NSPopUpButton, NSScrollView, NSSecureTextField, NSSegmentedControl, NSStringDrawing, NSTabView,
    NSTableRowView, NSTableView, NSTextField, NSView, NSWindow,
};
use objc2_foundation::{
    NSDictionary, NSIndexSet, NSPoint, NSRect, NSRunLoop, NSRunLoopCommonModes, NSSize, NSString, NSTimer,
};

use crate::commands::Command;

const VARIABLE: &str = "ROOKPARCEL_SNAPSHOTS";

thread_local! {
    static DIR: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    /// The cut-off texts found so far, when the folder holds `audit`.
    static AUDIT: RefCell<Option<Audit>> = const { RefCell::new(None) };
    /// How many texts the audit measured (the log's sanity check).
    static MEASURED: Cell<usize> = const { Cell::new(0) };
}

/// Starts the snapshots when the variable is set (and not empty).
pub fn start(mtm: MainThreadMarker) {
    let Some(dir) = std::env::var_os(VARIABLE).filter(|d| !d.is_empty()).map(PathBuf::from) else { return };
    if let Err(e) = std::fs::create_dir_all(&dir) {
        eprintln!("{VARIABLE}: {}: {e}", dir.display());
        return;
    }
    eprintln!("{VARIABLE}: the windows go to {} every 2 s", dir.display());
    if dir.join("addscript").exists() {
        eprintln!("{VARIABLE}: addscript: running the lines of addscript");
        script_later(0);
    }
    if dir.join("audit").exists() {
        eprintln!("{VARIABLE}: audit: cut-off texts go to cut.txt");
        AUDIT.with(|a| *a.borrow_mut() = Some(Audit::new()));
        tour_later(0, 4.0);
    }
    DIR.with(|d| *d.borrow_mut() = Some(dir));
    let target = crate::ui::target(mtm);
    // SAFETY: `snapshot:` is RPTarget's timer action; the run loop keeps the timer, the timer
    // keeps its target.
    let timer = unsafe {
        NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(
            2.0,
            &target,
            objc2::sel!(snapshot:),
            None,
            true,
        )
    };
    // SAFETY: the common modes constant; the main run loop.
    unsafe { NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes) };
}

/// With the snapshots on, each command run goes to stderr too, so a test script's log shows
/// what its clicks reached.
pub fn log_command(cmd: crate::commands::Command) {
    if DIR.with(|d| d.borrow().is_some()) {
        eprintln!("{VARIABLE}: command {cmd:?}");
    }
}

fn visible_windows(mtm: MainThreadMarker) -> Vec<Retained<NSWindow>> {
    NSApplication::sharedApplication(mtm).windows().iter().filter(|w| w.isVisible()).collect()
}

/// Draws and lists the windows now (the list first: it is there even where drawing fails).
pub fn take() {
    let Some(dir) = DIR.with(|d| d.borrow().clone()) else { return };
    let Some(mtm) = MainThreadMarker::new() else { return };
    let windows = visible_windows(mtm);
    let mut list = String::new();
    for (i, w) in windows.iter().enumerate() {
        let f = w.frame();
        let _ = writeln!(
            list,
            "== window-{}: \"{}\" {}x{}{}",
            i + 1,
            w.title(),
            f.size.width,
            f.size.height,
            if w.styleMask().contains(objc2_app_kit::NSWindowStyleMask::Resizable) {
                ""
            } else {
                " fixed-size"
            }
        );
        let mut texts = Vec::new();
        if let Some(frame_view) = frame_view(w) {
            texts_of(&frame_view, &mut texts);
        }
        for t in texts {
            let _ = writeln!(list, "  {}", t.replace('\n', "\n  "));
        }
    }
    let _ = std::fs::write(dir.join("windows.txt"), list);
    audit_now("");
    // a modal alert (Donate, About, the PIN form) holds the tour up: measured above, then ended
    // as Escape would (the timer fires in the modal loop too)
    let app = NSApplication::sharedApplication(mtm);
    if AUDIT.with(|a| a.borrow().is_some()) && app.modalWindow().is_some() {
        eprintln!("{VARIABLE}: audit: a modal window measured and ended");
        app.abortModal();
    }
    for (i, w) in windows.iter().enumerate() {
        let path = dir.join(format!("window-{}.png", i + 1));
        if let Err(e) = save_png(w, &path) {
            eprintln!("{VARIABLE}: window {}: {e}", i + 1);
        }
    }
    for stale in windows.len() + 1.. {
        if std::fs::remove_file(dir.join(format!("window-{stale}.png"))).is_err() {
            break;
        }
    }
}

/// The window's frame view (the title bar and toolbar with the content).
fn frame_view(w: &NSWindow) -> Option<Retained<NSView>> {
    let content = w.contentView()?;
    // SAFETY: the window keeps its frame view while it lives; we hold the window.
    unsafe { content.superview() }.or(Some(content))
}

fn save_png(w: &NSWindow, path: &std::path::Path) -> Result<(), String> {
    let view = frame_view(w).ok_or("no content view")?;
    let bounds = view.bounds();
    if bounds.size.width <= 0.0 || bounds.size.height <= 0.0 {
        return Err("not laid out yet".into());
    }
    let rep = view.bitmapImageRepForCachingDisplayInRect(bounds).ok_or("no bitmap")?;
    view.cacheDisplayInRect_toBitmapImageRep(bounds, &rep);
    let props: Retained<NSDictionary<NSString, AnyObject>> = NSDictionary::new();
    // SAFETY: PNG with no properties.
    let data = unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &props) }
        .ok_or("no PNG")?;
    if data.writeToFile_atomically(&NSString::from_str(&path.to_string_lossy()), true) {
        Ok(())
    } else {
        Err(format!("cannot write {}", path.display()))
    }
}

/// The texts of the visible views under `view`, in view order.
fn texts_of(view: &NSView, out: &mut Vec<String>) {
    if view.isHidden() {
        return;
    }
    let any: &AnyObject = view.as_ref();
    if let Some(t) = any.downcast_ref::<NSSecureTextField>() {
        // a password stays out of the list: only whether one is there
        if !t.stringValue().is_empty() {
            out.push("••••••".to_owned());
        }
    } else if let Some(t) = any.downcast_ref::<NSTextField>() {
        let s = t.stringValue().to_string();
        if !s.is_empty() {
            out.push(s);
        }
    } else if let Some(p) = any.downcast_ref::<NSPopUpButton>() {
        out.push(format!("[{}]", p.titleOfSelectedItem().map(|s| s.to_string()).unwrap_or_default()));
    } else if let Some(b) = any.downcast_ref::<NSButton>() {
        let s = b.title().to_string();
        if !s.is_empty() {
            out.push(format!("[{s}]"));
        }
    } else if let Some(tabs) = any.downcast_ref::<NSTabView>() {
        let labels: Vec<String> = tabs.tabViewItems().iter().map(|i| i.label().to_string()).collect();
        out.push(format!("tabs: {}", labels.join(" | ")));
    }
    for v in view.subviews().iter() {
        texts_of(&v, out);
    }
}

// ---- the cut-off text audit

/// One cut-off text at its worst.
struct Cut {
    place: String,
    text: String,
    need: f64,
    has: f64,
    key: String,
}

struct Audit {
    /// (window, class, text) to its worst sighting.
    found: BTreeMap<(String, String, String), Cut>,
    keys: Keys,
}

impl Audit {
    fn new() -> Self {
        Audit { found: BTreeMap::new(), keys: Keys::new() }
    }

    fn note(&mut self, window: &str, f: Found) {
        let key = self.keys.find(&f.text);
        if f.in_list && key.is_none() {
            return;
        }
        let key = key.unwrap_or_else(|| "-".to_owned());
        // a text with changing numbers (DHT: 105 nodes) once
        let id = (window.to_owned(), f.class, digits_as_hash(&f.text));
        let worse = self.found.get(&id).is_none_or(|c| f.need - f.has > c.need - c.has);
        if worse {
            self.found.insert(id, Cut { place: f.place, text: f.text, need: f.need, has: f.has, key });
        }
    }

    fn text(&self) -> String {
        let mut out = String::new();
        for ((_, class, _), c) in &self.found {
            let _ = writeln!(
                out,
                "{} | {class} | {:.0}, {:.0} | {} | {}",
                c.place,
                c.need,
                c.has,
                c.key,
                c.text.replace('\n', "\\n")
            );
        }
        out
    }
}

/// `s` with each run of digits as one `#`.
fn digits_as_hash(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_ascii_digit() {
            if !out.ends_with('#') {
                out.push('#');
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// The string table's texts, to tell a translation from data.
struct Keys {
    exact: BTreeMap<String, &'static str>,
    /// Texts with `{placeholders}`: their fixed start and end.
    patterns: Vec<(String, String, &'static str)>,
}

/// A text as compared: without mnemonics, a trailing ellipsis or colon, and outer spaces.
fn normal(s: &str) -> String {
    let p = rookparcel_frontend::lang::plain(s);
    let mut t = p.trim();
    loop {
        let before = t.len();
        for tail in ["...", "\u{2026}", ":", "\u{ff1a}"] {
            t = t.strip_suffix(tail).unwrap_or(t).trim_end();
        }
        if t.len() == before {
            break;
        }
    }
    t.to_owned()
}

impl Keys {
    fn new() -> Self {
        let mut exact = BTreeMap::new();
        let mut patterns = Vec::new();
        for (key, text) in rookparcel_frontend::lang::entries() {
            let n = normal(text);
            if n.is_empty() {
                continue;
            }
            if let (Some(a), Some(b)) = (n.find('{'), n.rfind('}')) {
                let (head, tail) = (n[..a].to_owned(), n[b + 1..].to_owned());
                if head.chars().count() + tail.chars().count() >= 4 {
                    patterns.push((head, tail, key));
                }
            } else {
                exact.entry(n).or_insert(key);
            }
        }
        Keys { exact, patterns }
    }

    /// The key whose text `text` is (`Key*`: one with placeholders filled in).
    fn find(&self, text: &str) -> Option<String> {
        let n = normal(text);
        if let Some(k) = self.exact.get(&n) {
            return Some((*k).to_owned());
        }
        self.patterns
            .iter()
            .find(|(h, t, _)| {
                n.len() > h.len() + t.len() && n.starts_with(h.as_str()) && n.ends_with(t.as_str())
            })
            .map(|(_, _, k)| format!("{k}*"))
    }
}

/// Measures every visible window now (`place` names the tour's step, `""` none) and rewrites
/// `cut.txt`; nothing without the audit.
fn audit_now(place: &str) {
    if AUDIT.with(|a| a.borrow().is_none()) {
        return;
    }
    let Some(mtm) = MainThreadMarker::new() else { return };
    for w in visible_windows(mtm) {
        audit_window(&w, place);
    }
    write_cut();
}

fn write_cut() {
    let Some(dir) = DIR.with(|d| d.borrow().clone()) else { return };
    let text = AUDIT.with(|a| a.borrow().as_ref().map(Audit::text)).unwrap_or_default();
    let _ = std::fs::write(dir.join("cut.txt"), text);
}

fn window_name(w: &NSWindow) -> String {
    let t = w.title().to_string();
    if !t.is_empty() {
        return t;
    }
    match w.sheetParent() {
        Some(p) => format!("{} (sheet)", window_name(&p)),
        None => "(untitled)".to_owned(),
    }
}

fn audit_window(w: &NSWindow, place: &str) {
    let Some(content) = w.contentView() else { return };
    content.layoutSubtreeIfNeeded();
    let Some(frame) = frame_view(w) else { return };
    let name = window_name(w);
    let width = frame.bounds().size.width;
    let place = if place.is_empty() { name.clone() } else { format!("{name} > {place}") };
    let mut found = Vec::new();
    walk(&frame, &Walk { place: place.clone(), in_list: false, width }, &mut found);
    // a window taller or wider than the screen's visible part is cut too
    if let Some(screen) = w.screen() {
        let (f, v) = (w.frame().size, screen.visibleFrame().size);
        for (size, room, what) in
            [(f.width, v.width, "(wider than the screen)"), (f.height, v.height, "(taller than the screen)")]
        {
            if size > room + 1.0 {
                found.push(Found {
                    place: place.clone(),
                    class: format!("{} {what}", class_name(w.as_ref())),
                    text: name.clone(),
                    need: size,
                    has: room,
                    in_list: false,
                });
            }
        }
    }
    AUDIT.with(|a| {
        if let Some(a) = a.borrow_mut().as_mut() {
            for f in found {
                a.note(&name, f);
            }
        }
    });
}

struct Walk {
    place: String,
    in_list: bool,
    /// The window's width (the frame view's).
    width: f64,
}

struct Found {
    place: String,
    class: String,
    text: String,
    need: f64,
    has: f64,
    in_list: bool,
}

fn class_name(any: &AnyObject) -> String {
    let name = any.class().name().to_string_lossy().into_owned();
    // a key-value observed object's class is a subclass made at run time
    name.strip_prefix("NSKVONotifying_").map(str::to_owned).unwrap_or(name)
}

fn text_width(s: &str, font: Option<Retained<NSFont>>) -> f64 {
    let font = font.unwrap_or_else(|| NSFont::systemFontOfSize(NSFont::systemFontSize()));
    // SAFETY: AppKit's font attribute name.
    let keys = unsafe { [NSFontAttributeName] };
    let values: [&AnyObject; 1] = [font.as_ref()];
    let attrs = NSDictionary::from_slices(&keys, &values);
    // SAFETY: the dictionary holds a font under its key.
    unsafe { NSString::from_str(s).sizeWithAttributes(Some(&attrs)) }.width
}

fn walk(view: &NSView, at: &Walk, out: &mut Vec<Found>) {
    if view.isHidden() {
        return;
    }
    let any: &AnyObject = view.as_ref();
    let b = view.bounds();
    let mut push = |text: String, need: f64, has: f64, what: &str| {
        let class = if what.is_empty() { class_name(any) } else { format!("{} {what}", class_name(any)) };
        out.push(Found { place: at.place.clone(), class, text, need, has, in_list: at.in_list });
    };
    let mut text = None;
    if any.downcast_ref::<NSSecureTextField>().is_some() {
    } else if let Some(t) = any.downcast_ref::<NSTextField>() {
        let s = t.stringValue().to_string();
        if !t.isEditable() && !s.is_empty() && b.size.width > 1.0 {
            if let Some(cell) = t.cell() {
                let wraps = cell.wraps() || t.maximumNumberOfLines() != 1;
                if wraps {
                    let need = cell.cellSizeForBounds(NSRect::new(
                        NSPoint::new(0.0, 0.0),
                        NSSize::new(b.size.width, 1e5),
                    ));
                    if need.height > b.size.height + 1.0 {
                        push(s.clone(), need.height, b.size.height, "(height)");
                    }
                } else {
                    let need = cell.cellSize().width;
                    if need > b.size.width + 1.0 {
                        push(s.clone(), need, b.size.width, "");
                    }
                }
            }
            text = Some(s);
        }
    } else if let Some(p) = any.downcast_ref::<NSPopUpButton>() {
        let s = p.titleOfSelectedItem().map(|s| s.to_string()).unwrap_or_default();
        if !s.is_empty() && b.size.width > 1.0 {
            if let Some(cell) = p.cell() {
                let has = cell.titleRectForBounds(b).size.width;
                let need = text_width(&s, p.font());
                if need > has + 1.0 {
                    push(s.clone(), need, has, "");
                }
            }
            text = Some(s);
        }
    } else if let Some(btn) = any.downcast_ref::<NSButton>() {
        let s = btn.title().to_string();
        if !s.is_empty() && b.size.width > 1.0 {
            if let Some(cell) = btn.cell() {
                let need = cell.cellSize().width;
                if need > b.size.width + 1.0 {
                    push(s.clone(), need, b.size.width, "");
                }
            }
            text = Some(s);
        }
    } else if let Some(seg) = any.downcast_ref::<NSSegmentedControl>() {
        let labels: Vec<String> =
            (0..seg.segmentCount()).filter_map(|i| seg.labelForSegment(i)).map(|l| l.to_string()).collect();
        let s = labels.join(" | ");
        if !s.trim_matches([' ', '|']).is_empty() {
            let need = seg.intrinsicContentSize().width;
            if need > b.size.width + 1.0 {
                push(s.clone(), need, b.size.width, "");
            }
        }
    } else if let Some(tabs) = any.downcast_ref::<NSTabView>() {
        let items = tabs.tabViewItems();
        let labels: Vec<String> = items.iter().map(|i| i.label().to_string()).collect();
        if labels.iter().any(|l| !l.is_empty()) && b.size.width > 1.0 {
            let need: f64 = items.iter().map(|i| i.sizeOfLabel(false).width + 24.0).sum();
            if need > b.size.width + 1.0 {
                push(labels.join(" | "), need, b.size.width, "(estimate)");
            }
        }
    }
    if let Some(table) = any.downcast_ref::<NSTableView>() {
        if table.headerView().is_some() {
            for col in table.tableColumns().iter() {
                if col.isHidden() {
                    continue;
                }
                let cell = col.headerCell();
                let s = cell.stringValue().to_string();
                let need = cell.cellSize().width;
                if !s.is_empty() && need > col.width() + 1.0 {
                    out.push(Found {
                        place: at.place.clone(),
                        class: format!("{} column header", class_name(any)),
                        text: s,
                        need,
                        has: col.width(),
                        in_list: false,
                    });
                }
            }
        }
    }
    // past the window's edge, or past a scroll view that does not scroll sideways
    if let Some(s) = text {
        MEASURED.with(|m| m.set(m.get() + 1));
        if b.size.width > 1.0 {
            if let Some((need, has, what)) = beyond(view, at.width) {
                out.push(Found {
                    place: at.place.clone(),
                    class: format!("{} {what}", class_name(any)),
                    text: s,
                    need,
                    has,
                    in_list: at.in_list,
                });
            }
        }
    }
    // the children: a tab view's shown page names the place
    let mut next = Walk { place: at.place.clone(), in_list: at.in_list, width: at.width };
    if let Some(tabs) = any.downcast_ref::<NSTabView>() {
        if let Some(item) = tabs.selectedTabViewItem() {
            next.place = format!("{} > {}", at.place, item.label());
        }
    }
    if any.downcast_ref::<NSTableRowView>().is_some() {
        next.in_list = true;
    }
    for v in view.subviews().iter() {
        walk(&v, &next, out);
    }
}

/// How far `view` reaches past what shows it: (its right edge, the visible edge, what).
fn beyond(view: &NSView, window_width: f64) -> Option<(f64, f64, &'static str)> {
    let b = view.bounds();
    // the nearest clip view of a scroll view
    // SAFETY: superviews live while their subviews are shown; we hold the window.
    let mut up = unsafe { view.superview() };
    while let Some(v) = up {
        let any: &AnyObject = v.as_ref();
        if let Some(clip) = any.downcast_ref::<NSClipView>() {
            // SAFETY: as above.
            let scroll = unsafe { clip.superview() };
            let sideways = scroll
                .as_deref()
                .and_then(|s| {
                    (s.as_ref() as &AnyObject)
                        .downcast_ref::<NSScrollView>()
                        .map(|s| s.hasHorizontalScroller())
                })
                .unwrap_or(false);
            if sideways {
                return None;
            }
            let r = view.convertRect_toView(b, Some(clip));
            let c = clip.bounds();
            let (right, left) = (r.origin.x + r.size.width, r.origin.x);
            let (c_right, c_left) = (c.origin.x + c.size.width, c.origin.x);
            if right > c_right + 1.0 {
                return Some((right - left, c_right - left, "(past the scroll view)"));
            }
            if left < c_left - 1.0 {
                return Some((right - left, right - c_left, "(past the scroll view)"));
            }
            return None;
        }
        // SAFETY: as above.
        up = unsafe { v.superview() };
    }
    let r = view.convertRect_toView(b, None);
    let (right, left) = (r.origin.x + r.size.width, r.origin.x);
    if right > window_width + 1.0 {
        return Some((right - left, window_width - left, "(past the window)"));
    }
    if left < -1.0 {
        return Some((right - left, right, "(past the window)"));
    }
    None
}

// ---- the Add dialog script

/// `addscript` in the snapshot folder, one step a line, each run 3 s after the one before:
/// `add FILE` (the Add New Torrent dialog for FILE in the folder), `shot NAME` (the windows as
/// `NAME-<n>.png`), `op OP` (`dialogs::add::script`; its answer goes to `NAME.txt` when
/// `op OP > NAME`), `quit` (writes `script-done`).
fn script_later(line: usize) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs_f64(if line == 0 { 6.0 } else { 3.0 }));
        crate::mainq::on_main(move || {
            if script_line(line) {
                script_later(line + 1);
            }
        });
    });
}

fn script_line(line: usize) -> bool {
    let Some(dir) = DIR.with(|d| d.borrow().clone()) else { return false };
    let Ok(text) = std::fs::read_to_string(dir.join("addscript")) else { return false };
    let Some(step) = text.lines().filter(|l| !l.trim().is_empty()).nth(line) else {
        let _ = std::fs::write(dir.join("script-done"), "");
        return false;
    };
    eprintln!("{VARIABLE}: addscript: {step}");
    let (verb, rest) = step.split_once(' ').unwrap_or((step, ""));
    match verb {
        "add" => crate::dialogs::add::add_path(&dir.join(rest)),
        "op" => {
            let (op, out) = rest.split_once(" > ").unwrap_or((rest, ""));
            let answer = crate::dialogs::add::script(op);
            if !out.is_empty() {
                let _ = std::fs::write(dir.join(format!("{out}.txt")), answer);
            }
        }
        "shot" => {
            take();
            for n in 1.. {
                let from = dir.join(format!("window-{n}.png"));
                if std::fs::copy(&from, dir.join(format!("{rest}-{n}.png"))).is_err() {
                    break;
                }
            }
        }
        "quit" => {
            let _ = std::fs::write(dir.join("script-done"), "");
            return false;
        }
        _ => {}
    }
    true
}

// ---- the audit's tour

/// A tour step: its name, whether the other windows close first, and what it does.
type Step = (&'static str, bool, Box<dyn Fn()>);

/// What the tour opens, in order: the step's name, whether the other windows close first, and
/// what it does.
fn tour_steps() -> Vec<Step> {
    let cmd = |c: Command| -> Box<dyn Fn()> { Box::new(move || crate::app::run(c)) };
    vec![
        ("preferences", true, cmd(Command::Preferences)),
        ("add-url", true, cmd(Command::AddUrl)),
        ("create", true, cmd(Command::CreateTorrent)),
        ("setup-guide", true, cmd(Command::SetupGuide)),
        ("rss", true, cmd(Command::Rss)),
        ("rss-add-feed", false, cmd(Command::FeedAdd)),
        ("statistics", true, cmd(Command::Statistics)),
        ("donate", true, cmd(Command::Donate)),
        ("notices", true, cmd(Command::Notices)),
        ("search-sources", true, cmd(Command::ManageSources)),
        ("properties", true, cmd(Command::Properties)),
        ("new-label", true, cmd(Command::NewLabel)),
        ("new-tag", true, cmd(Command::NewTag)),
        ("new-profile", true, cmd(Command::NewProfile)),
        // D109: File > Export/Import's two windows
        ("export-backup", true, cmd(Command::ExportBackup)),
        ("import-backup", true, cmd(Command::ImportBackup)),
        ("about", true, cmd(Command::About)),
        (
            "add-torrent",
            true,
            Box::new(|| {
                if let Some(f) = DIR.with(|d| d.borrow().clone()).map(|d| d.join("audit-sample.torrent")) {
                    if f.exists() {
                        crate::dialogs::add::add_path(&f);
                    }
                }
            }),
        ),
        // last: with no PIN yet it asks for one (modal, ended as above), so nothing locks
        ("lock", true, cmd(Command::Lock)),
    ]
}

/// Runs the tour's step `step` `secs` seconds from now (a thread waits: App Nap holds a
/// background app's timers back on the VM).
fn tour_later(step: usize, secs: f64) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs_f64(secs));
        crate::mainq::on_main(move || {
            if let Some(wait) = tour_step(step) {
                tour_later(step + 1, wait);
            }
        });
    });
}

/// One step: `Some(seconds)` until the next, `None` at the end.
fn tour_step(step: usize) -> Option<f64> {
    let mtm = MainThreadMarker::new()?;
    if step == 0 {
        // the main window: the first torrent, then every detail tab
        let Some(u) = crate::app::ui() else { return Some(2.0) };
        if u.list_view.numberOfRows() > 0 {
            u.list_view.selectRowIndexes_byExtendingSelection(&NSIndexSet::indexSetWithIndex(0), false);
        }
        eprintln!("{VARIABLE}: audit: main window");
        return Some(1.0);
    }
    let steps = tour_steps();
    // step n > 0 measures what step n - 1 opened, then opens step n's
    let done = step - 1;
    if done == 0 {
        cycle_all(mtm, "main");
    } else if let Some((name, _, _)) = steps.get(done - 1) {
        cycle_all(mtm, name);
    }
    write_cut();
    eprintln!("{VARIABLE}: audit: {} texts measured so far", MEASURED.with(Cell::get));
    let Some((name, close, run)) = steps.get(done) else {
        close_others(mtm);
        if let Some(dir) = DIR.with(|d| d.borrow().clone()) {
            let _ = std::fs::write(dir.join("audit-done"), "");
        }
        eprintln!("{VARIABLE}: audit: done");
        return None;
    };
    if *close {
        close_others(mtm);
    }
    eprintln!("{VARIABLE}: audit: {name}");
    run();
    Some(2.0)
}

/// Measures each window as it is, then with each page of its tab views and (outside the main
/// window) of its source list shown, putting each back.
fn cycle_all(mtm: MainThreadMarker, step: &str) {
    let main = crate::app::ui().map(|u| u.window.clone());
    for w in visible_windows(mtm) {
        audit_window(&w, step);
        let Some(frame) = frame_view(&w) else { continue };
        let mut tabs = Vec::new();
        let mut lists = Vec::new();
        collect(&frame, &mut tabs, &mut lists);
        for t in tabs {
            let was = t.selectedTabViewItem().map(|i| t.indexOfTabViewItem(&i));
            for i in 0..t.numberOfTabViewItems() {
                t.selectTabViewItemAtIndex(i);
                audit_window(&w, step);
            }
            if let Some(i) = was {
                t.selectTabViewItemAtIndex(i);
            }
        }
        if main.as_deref().is_some_and(|m| std::ptr::eq(m, &*w)) {
            continue;
        }
        for list in lists {
            let was = list.selectedRow();
            for r in 0..list.numberOfRows() {
                list.selectRowIndexes_byExtendingSelection(&NSIndexSet::indexSetWithIndex(r as usize), false);
                let page = row_text(&list, r).unwrap_or_else(|| format!("row {r}"));
                audit_window(&w, &format!("{step} > {page}"));
            }
            if was >= 0 {
                list.selectRowIndexes_byExtendingSelection(
                    &NSIndexSet::indexSetWithIndex(was as usize),
                    false,
                );
            }
        }
    }
}

/// The tab views and source lists (outline views) under `view`.
fn collect(view: &NSView, tabs: &mut Vec<Retained<NSTabView>>, lists: &mut Vec<Retained<NSOutlineView>>) {
    let any: &AnyObject = view.as_ref();
    if let Some(t) = any.downcast_ref::<NSTabView>() {
        tabs.push(t.retain());
    }
    if let Some(o) = any.downcast_ref::<NSOutlineView>() {
        lists.push(o.retain());
    }
    for v in view.subviews().iter() {
        collect(&v, tabs, lists);
    }
}

/// The first text of a row of `list`.
fn row_text(list: &NSOutlineView, row: isize) -> Option<String> {
    let v = list.viewAtColumn_row_makeIfNecessary(0, row, true)?;
    let mut texts = Vec::new();
    texts_of(&v, &mut texts);
    texts.into_iter().next()
}

/// Closes every window but the main one (a sheet ends on its window).
fn close_others(mtm: MainThreadMarker) {
    let main = crate::app::ui().map(|u| u.window.clone());
    for w in visible_windows(mtm) {
        if main.as_deref().is_some_and(|m| std::ptr::eq(m, &*w)) {
            continue;
        }
        if let Some(parent) = w.sheetParent() {
            parent.endSheet(&w);
        } else {
            w.close();
        }
    }
}
