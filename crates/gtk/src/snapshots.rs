//! A test aid: with the environment variable `ROOKPARCEL_SNAPSHOTS` naming a folder, every two
//! seconds each window of this process is drawn into `window-<n>.png` there, and `windows.txt`
//! lists each window's title and the text of every label in it, dialogs included. For checks
//! on machines whose screen cannot be captured or read through accessibility. GTK draws the windows itself, so nothing is needed from the desktop.
//!
//! **Cut-off texts** (`tools/gui-audit/README.md`): when the folder also holds a file `audit`,
//! every snapshot measures the labels too (those in buttons, check boxes, notebook tabs, column
//! headers and drop-downs are labels as well) and `cut.txt` collects, over the whole run, every
//! visible text that needs more room than it has, one line each:
//! `window [> tab or page] | class | need, has (px) | key | text`. `key` is the string table's
//! key when the text is a translation (`-`: data or a text put together); texts in list rows
//! are listed only when they are translations. A label counts as cut when Pango ellipsized it
//! (need: its text's width on one line), when it got less width than its minimum, when its
//! wrapped text is taller than its height, or when it reaches past the window's edge or past a
//! scrolled window that does not scroll sideways; a window larger than its monitor is listed
//! too (its title as the text). Texts drawn by the app itself (the General
//! tab's bars, the Scheduler's grid), entries and menus are not measured.
//!
//! The audit file also starts a tour once the main window is up: the windows open at the start
//! measured (the Add New Torrent dialog of a `.torrent` given on the command line, which is then
//! accepted with its default button), the first torrent selected and every detail tab shown,
//! then Preferences (every page), Add URL, Create Torrent, the Setup Guide, the RSS Downloader
//! and its Add Feed, Statistics, Donate, About, the notices, Search Sources, Properties, New
//! Label, New Tag, New Profile and the lock's Set PIN form, each through its window or
//! application action as the menu item would; every page of each window's notebooks and
//! stacks is shown in turn. After each step the other windows are closed. At the end it
//! writes `audit-done`.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;

const VARIABLE: &str = "ROOKPARCEL_SNAPSHOTS";

thread_local! {
    /// The cut-off texts found so far, when the folder holds `audit`.
    static AUDIT: RefCell<Option<Audit>> = const { RefCell::new(None) };
}

/// Starts the snapshots when the variable is set (and not empty).
pub fn start() {
    let Some(dir) = std::env::var_os(VARIABLE).filter(|d| !d.is_empty()).map(PathBuf::from) else {
        return;
    };
    if let Err(e) = std::fs::create_dir_all(&dir) {
        eprintln!("{VARIABLE}: {}: {e}", dir.display());
        return;
    }
    eprintln!("{VARIABLE}: the windows go to {} every 2 s", dir.display());
    if dir.join("addscript").exists() {
        eprintln!("{VARIABLE}: addscript: running the lines of addscript");
        glib::MainContext::default().spawn_local(script(dir.clone()));
    }
    if dir.join("audit").exists() {
        eprintln!("{VARIABLE}: audit: cut-off texts go to cut.txt");
        AUDIT.with(|a| *a.borrow_mut() = Some(Audit::new()));
        glib::MainContext::default().spawn_local(tour(dir.clone()));
    }
    // one soon after the start too
    let first = dir.clone();
    glib::timeout_add_local_once(Duration::from_millis(500), move || take(&first));
    glib::timeout_add_seconds_local(2, move || {
        take(&dir);
        glib::ControlFlow::Continue
    });
}

fn visible_windows() -> Vec<gtk::Window> {
    gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Window>().ok())
        .filter(|w| w.is_visible())
        .collect()
}

/// Lists the windows shown now, then draws them (the list first: it is there even where
/// drawing fails); the pictures of windows gone since are removed.
fn take(dir: &Path) {
    let windows = visible_windows();
    let mut list = String::new();
    for (i, window) in windows.iter().enumerate() {
        let title = window.title().map(|t| t.to_string()).unwrap_or_default();
        let _ = writeln!(
            list,
            "== window-{}: \"{title}\" {}x{}{}",
            i + 1,
            window.width(),
            window.height(),
            if window.is_resizable() { "" } else { " fixed-size" }
        );
        let mut texts = Vec::new();
        label_texts(window.upcast_ref(), &mut texts);
        for t in texts {
            let _ = writeln!(list, "  {}", t.replace('\n', "\n  "));
        }
    }
    let _ = std::fs::write(dir.join("windows.txt"), list);
    if AUDIT.with(|a| a.borrow().is_some()) {
        for w in &windows {
            audit_window(w);
        }
        write_cut(dir);
    }
    for (i, window) in windows.iter().enumerate() {
        if let Err(e) = save_png(window, &dir.join(format!("window-{}.png", i + 1))) {
            eprintln!("{VARIABLE}: window {}: {e}", i + 1);
        }
    }
    // windows that closed since the last round
    for stale in windows.len() + 1.. {
        if std::fs::remove_file(dir.join(format!("window-{stale}.png"))).is_err() {
            break;
        }
    }
}

/// `window` as GTK draws it, without the desktop's decorations.
fn save_png(window: &gtk::Window, path: &Path) -> Result<(), String> {
    let (width, height) = (window.width(), window.height());
    if width <= 0 || height <= 0 {
        return Err("not laid out yet".into());
    }
    let renderer = window.native().and_then(|n| n.renderer()).ok_or("no renderer")?;
    let paintable = gtk::WidgetPaintable::new(Some(window));
    let snapshot = gtk::Snapshot::new();
    paintable.snapshot(&snapshot, f64::from(width), f64::from(height));
    let node = snapshot.to_node().ok_or("nothing drawn")?;
    let texture = renderer.render_texture(&node, None);
    texture.save_to_png(path).map_err(|e| e.to_string())
}

/// The text of every visible label under `widget`, in the order they are laid out.
fn label_texts(widget: &gtk::Widget, out: &mut Vec<String>) {
    if !widget.is_visible() {
        return;
    }
    if let Some(label) = widget.downcast_ref::<gtk::Label>() {
        let text = label.text();
        if !text.is_empty() {
            out.push(text.to_string());
        }
    }
    let mut child = widget.first_child();
    while let Some(c) = child {
        label_texts(&c, out);
        child = c.next_sibling();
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
            self.found.insert(id, Cut { place: f.place, need: f.need, has: f.has, key, text: f.text });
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
        // GTK shows the texts without their `&`; a literal `&` must stay one
        let n = normal(&text.replace('&', "&&"));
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

fn write_cut(dir: &Path) {
    let text = AUDIT.with(|a| a.borrow().as_ref().map(Audit::text)).unwrap_or_default();
    let _ = std::fs::write(dir.join("cut.txt"), text);
}

/// What one label lacks.
struct Found {
    place: String,
    class: String,
    text: String,
    need: f64,
    has: f64,
    in_list: bool,
}

fn window_name(w: &gtk::Window) -> String {
    let t = w.title().map(|t| t.to_string()).unwrap_or_default();
    if !t.is_empty() {
        return t;
    }
    match w.transient_for() {
        Some(p) => format!("{} (dialog)", window_name(&p)),
        None => "(untitled)".to_owned(),
    }
}

/// Measures the labels of `window` as it is shown now.
fn audit_window(window: &gtk::Window) {
    let name = window_name(window);
    let mut found = Vec::new();
    walk(window.upcast_ref(), window, &name, &mut found);
    // a window taller or wider than the screen (Xvfb's 1280 x 800 in the VM) is cut too
    let monitor = window
        .surface()
        .and_then(|s| gtk::gdk::Display::default().and_then(|d| d.monitor_at_surface(&s)))
        .map(|m| m.geometry());
    if let Some(g) = monitor {
        let mut pages = Vec::new();
        shown_pages(window.upcast_ref(), &mut pages);
        let place = std::iter::once(name.clone()).chain(pages).collect::<Vec<_>>().join(" > ");
        for (size, screen, what) in [
            (window.width(), g.width(), "(wider than the screen)"),
            (window.height(), g.height(), "(taller than the screen)"),
        ] {
            if size > screen {
                found.push(Found {
                    place: place.clone(),
                    class: format!("{} {what}", window.type_().name()),
                    text: name.clone(),
                    need: f64::from(size),
                    has: f64::from(screen),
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

/// The titles of the notebook tabs and stack pages shown under `widget`.
fn shown_pages(widget: &gtk::Widget, out: &mut Vec<String>) {
    if !widget.is_mapped() {
        return;
    }
    if let Some(nb) = widget.downcast_ref::<gtk::Notebook>() {
        if let Some(page) = nb.current_page().and_then(|i| nb.nth_page(Some(i))) {
            out.extend(nb.tab_label_text(&page).map(|t| t.to_string()));
        }
    } else if let Some(st) = widget.downcast_ref::<gtk::Stack>() {
        if let Some(c) = st.visible_child() {
            let page = st.page(&c);
            let in_notebook = st.parent().is_some_and(|p| p.is::<gtk::Notebook>());
            if !in_notebook {
                out.extend(page.title().or_else(|| page.name()).map(|t| t.to_string()));
            }
        }
    }
    let mut child = widget.first_child();
    while let Some(c) = child {
        shown_pages(&c, out);
        child = c.next_sibling();
    }
}

fn walk(widget: &gtk::Widget, window: &gtk::Window, name: &str, out: &mut Vec<Found>) {
    if !widget.is_mapped() {
        return;
    }
    if let Some(label) = widget.downcast_ref::<gtk::Label>() {
        check_label(label, window, name, out);
    }
    let mut child = widget.first_child();
    while let Some(c) = child {
        walk(&c, window, name, out);
        child = c.next_sibling();
    }
}

fn check_label(label: &gtk::Label, window: &gtk::Window, name: &str, out: &mut Vec<Found>) {
    let text = label.text().to_string();
    let (w, h) = (label.width(), label.height());
    if text.trim().is_empty() || w <= 0 {
        return;
    }
    let (place, class, in_list) = context(label, name);
    let mut push = |need: i32, has: i32, what: &str| {
        let class = if what.is_empty() { class.clone() } else { format!("{class} {what}") };
        out.push(Found {
            place: place.clone(),
            class,
            text: text.clone(),
            need: f64::from(need),
            has: f64::from(has),
            in_list,
        });
    };
    let layout = label.layout();
    if layout.is_ellipsized() {
        // the same text, font and attributes on one line, not ellipsized
        let whole = layout.copy();
        whole.set_ellipsize(gtk::pango::EllipsizeMode::None);
        whole.set_width(-1);
        push(whole.pixel_size().0, w, "(ellipsized)");
        return;
    }
    // the text against the content box (`measure` would count the margins and padding too)
    let (lw, lh) = layout.pixel_size();
    if label.wraps() {
        if lh > h + 1 {
            push(lh, h, "(height)");
            return;
        }
    } else if lw > w + 1 {
        push(lw, w, "");
        return;
    }
    // past the window's edge, or past a scrolled window that does not scroll sideways
    let mut up = label.parent();
    while let Some(p) = up {
        if let Some(s) = p.downcast_ref::<gtk::ScrolledWindow>() {
            if matches!(s.hscrollbar_policy(), gtk::PolicyType::Never | gtk::PolicyType::External) {
                if let Some(r) = label.compute_bounds(s) {
                    let (left, right, edge) = (r.x(), r.x() + r.width(), s.width() as f32);
                    if right > edge + 1.0 || left < -1.0 {
                        push(
                            r.width() as i32,
                            (edge.min(right) - left.max(0.0)) as i32,
                            "(past the scrolled window)",
                        );
                    }
                }
            }
            return;
        }
        up = p.parent();
    }
    if let Some(r) = label.compute_bounds(window) {
        let (left, right, edge) = (r.x(), r.x() + r.width(), window.width() as f32);
        if right > edge + 1.0 || left < -1.0 {
            push(r.width() as i32, (edge.min(right) - left.max(0.0)) as i32, "(past the window)");
        }
    }
}

/// The label's place (the window, the shown notebook tab and stack page it is on), its class
/// (`GtkLabel`, or `GtkLabel in GtkButton` and the like) and whether it is in a list's row.
fn context(label: &gtk::Label, name: &str) -> (String, String, bool) {
    let mut pages = Vec::new();
    let mut class = String::from("GtkLabel");
    let mut in_list = false;
    let mut depth = 0;
    let mut child: gtk::Widget = label.clone().upcast();
    let mut up = label.parent();
    while let Some(p) = up {
        depth += 1;
        let type_name = p.type_().name();
        if depth <= 4 && class == "GtkLabel" {
            if p.css_name() == "tab" {
                class = "GtkLabel in a GtkNotebook tab".into();
            } else if matches!(
                type_name,
                "GtkButton"
                    | "GtkCheckButton"
                    | "GtkToggleButton"
                    | "GtkMenuButton"
                    | "GtkLinkButton"
                    | "GtkDropDown"
                    | "GtkColumnViewTitle"
                    | "GtkExpander"
                    | "GtkFrame"
                    | "GtkSwitch"
                    | "GtkListBoxRow"
                    | "GtkText"
            ) {
                class = format!("GtkLabel in {type_name}");
            }
        }
        if type_name.contains("RowWidget")
            || type_name.contains("ListItemWidget")
            || type_name.contains("CellWidget")
        {
            in_list = true;
        }
        if let Some(nb) = p.downcast_ref::<gtk::Notebook>() {
            if let Some(page) = nb.current_page().and_then(|i| nb.nth_page(Some(i))) {
                if child.is_ancestor(&page) || child == page {
                    pages.push(nb.tab_label_text(&page).map(|t| t.to_string()).unwrap_or_default());
                }
            }
        }
        if let Some(st) = p.downcast_ref::<gtk::Stack>() {
            if let Some(c) = st.visible_child() {
                let page = st.page(&c);
                let t = page.title().or_else(|| page.name()).map(|t| t.to_string()).unwrap_or_default();
                if !t.is_empty() && p.parent().and_then(|n| n.downcast::<gtk::Notebook>().ok()).is_none() {
                    pages.push(t);
                }
            }
        }
        child = p.clone();
        up = p.parent();
    }
    let mut place = name.to_owned();
    for p in pages.iter().rev().filter(|p| !p.is_empty()) {
        place.push_str(" > ");
        place.push_str(p);
    }
    (place, class, in_list)
}

// ---- the audit's tour

async fn wait(ms: u64) {
    glib::timeout_future(Duration::from_millis(ms)).await;
}

fn main_window() -> Option<gtk::ApplicationWindow> {
    visible_windows().into_iter().find_map(|w| w.downcast::<gtk::ApplicationWindow>().ok())
}

fn others(main: &gtk::ApplicationWindow) -> Vec<gtk::Window> {
    visible_windows().into_iter().filter(|w| w != main.upcast_ref::<gtk::Window>()).collect()
}

/// Closes every window but the main one (dialogs: as their window's close button would).
async fn close_others(main: &gtk::ApplicationWindow) {
    for w in others(main) {
        w.close();
    }
    wait(300).await;
    // a dialog that asks before closing, or one that only hides on close: destroyed
    for w in others(main) {
        w.destroy();
    }
    wait(200).await;
}

/// Measures each window as it is, then with each page of its notebooks and stacks shown in
/// turn, each put back afterwards.
async fn cycle_all() {
    for w in visible_windows() {
        audit_window(&w);
        let mut books = Vec::new();
        let mut stacks = Vec::new();
        collect(w.upcast_ref(), &mut books, &mut stacks);
        for nb in books {
            let was = nb.current_page();
            for i in 0..nb.n_pages() {
                nb.set_current_page(Some(i));
                wait(250).await;
                audit_window(&w);
            }
            nb.set_current_page(was);
        }
        for st in stacks {
            let was = st.visible_child();
            let mut child = st.first_child();
            while let Some(c) = child {
                st.set_visible_child(&c);
                wait(250).await;
                audit_window(&w);
                child = c.next_sibling();
            }
            if let Some(c) = was {
                st.set_visible_child(&c);
            }
        }
    }
}

/// The notebooks and the stacks (other than a notebook's own) under `widget`.
fn collect(widget: &gtk::Widget, books: &mut Vec<gtk::Notebook>, stacks: &mut Vec<gtk::Stack>) {
    if let Some(nb) = widget.downcast_ref::<gtk::Notebook>() {
        books.push(nb.clone());
    }
    if let Some(st) = widget.downcast_ref::<gtk::Stack>() {
        let in_notebook = st.parent().is_some_and(|p| p.is::<gtk::Notebook>());
        if !in_notebook {
            stacks.push(st.clone());
        }
    }
    let mut child = widget.first_child();
    while let Some(c) = child {
        collect(&c, books, stacks);
        child = c.next_sibling();
    }
}

/// The first column view's (the torrent list's) first row, selected.
fn select_first(widget: &gtk::Widget) -> bool {
    if let Some(cv) = widget.downcast_ref::<gtk::ColumnView>() {
        if let Some(m) = cv.model() {
            if m.n_items() > 0 {
                m.select_item(0, true);
                return true;
            }
        }
        return false;
    }
    let mut child = widget.first_child();
    while let Some(c) = child {
        if select_first(&c) {
            return true;
        }
        child = c.next_sibling();
    }
    false
}

/// What the tour opens after the main window: each a window or application action, and whether
/// the other windows close first.
const STEPS: &[(&str, bool)] = &[
    ("win.preferences", true),
    ("win.add-url", true),
    ("win.create", true),
    ("win.setup-guide", true),
    ("win.rss", true),
    ("win.feed-add", false),
    ("win.statistics", true),
    ("win.donate", true),
    ("win.about", true),
    ("win.notices", true),
    ("win.search-sources", true),
    ("win.properties", true),
    ("win.label-new", true),
    ("win.tag-new", true),
    ("app.profile-new", true),
    ("win.lock", true),
];

/// `addscript` in the snapshot folder, one step a line, 3 s apart, the first after 6 s (for the
/// Add New Torrent dialog of a `.torrent` on the command line): `shot NAME` (the windows as
/// `NAME-<n>.png`), `click TEXT` (presses the button with that label), `quit` (writes
/// `script-done`).
async fn script(dir: PathBuf) {
    wait(6000).await;
    let text = std::fs::read_to_string(dir.join("addscript")).unwrap_or_default();
    for step in text.lines().filter(|l| !l.trim().is_empty()) {
        eprintln!("{VARIABLE}: addscript: {step}");
        let (verb, rest) = step.split_once(' ').unwrap_or((step, ""));
        match verb {
            "shot" => {
                take(&dir);
                for n in 1.. {
                    let from = dir.join(format!("window-{n}.png"));
                    if std::fs::copy(&from, dir.join(format!("{rest}-{n}.png"))).is_err() {
                        break;
                    }
                }
            }
            "click" => {
                let found = visible_windows().iter().find_map(|w| button_labelled(w.upcast_ref(), rest));
                match found {
                    Some(b) => b.emit_clicked(),
                    None => eprintln!("{VARIABLE}: addscript: no button {rest:?}"),
                }
            }
            _ => {}
        }
        wait(3000).await;
    }
    let _ = std::fs::write(dir.join("script-done"), "");
}

/// The visible button under `widget` with this label.
fn button_labelled(widget: &gtk::Widget, text: &str) -> Option<gtk::Button> {
    if !widget.is_visible() {
        return None;
    }
    if let Some(b) = widget.downcast_ref::<gtk::Button>() {
        if b.label().is_some_and(|l| l == text) {
            return Some(b.clone());
        }
    }
    let mut child = widget.first_child();
    while let Some(c) = child {
        if let Some(b) = button_labelled(&c, text) {
            return Some(b);
        }
        child = c.next_sibling();
    }
    None
}

async fn tour(dir: PathBuf) {
    let mut main = None;
    for _ in 0..120 {
        wait(500).await;
        main = main_window();
        if main.is_some() {
            break;
        }
    }
    let Some(main) = main else {
        eprintln!("{VARIABLE}: audit: no main window");
        return;
    };
    wait(2500).await;
    eprintln!("{VARIABLE}: audit: the windows at the start");
    cycle_all().await;
    // the Add New Torrent dialog of the command line's torrent: accepted, so the list has one
    for w in others(&main) {
        if let Some(d) = w.default_widget() {
            d.activate();
        }
    }
    wait(2500).await;
    close_others(&main).await;
    eprintln!("{VARIABLE}: audit: main window");
    if !select_first(main.upcast_ref()) {
        eprintln!("{VARIABLE}: audit: no torrent in the list");
    }
    wait(1000).await;
    cycle_all().await;
    write_cut(&dir);
    for (action, close) in STEPS {
        if *close {
            close_others(&main).await;
        }
        eprintln!("{VARIABLE}: audit: {action}");
        if let Err(e) = WidgetExt::activate_action(&main, action, None) {
            eprintln!("{VARIABLE}: audit: {action}: {e}");
            continue;
        }
        wait(1500).await;
        cycle_all().await;
        write_cut(&dir);
    }
    close_others(&main).await;
    write_cut(&dir);
    let _ = std::fs::write(dir.join("audit-done"), "");
    eprintln!("{VARIABLE}: audit: done");
}
