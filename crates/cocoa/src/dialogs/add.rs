//! Add New Torrent (µTorrent 2.2.1, as the GTK and Win32 dialogs): Save In with the recent
//! folders and a folder panel, Name, the options and Label on the left; the torrent's contents
//! with a file tree of check boxes and priorities on the right; "Don't show this again" under
//! them. One window per torrent, not modal: several can be open, each answering its own
//! [`AddRequest`] through `Core::finish_add` (a magnet's next dialog follows, one at a time).
//!
//! The file tree is an `NSOutlineView` (`table::outline`) over the frontend's [`FileTree`] by
//! node. A click on a row's check box (the image before its name) checks or unchecks it; a double
//! click opens or closes a folder and checks or unchecks a file; the context menu sets the
//! priority, checks or unchecks the selected rows (or the clicked one) or opens or closes every
//! folder (Expand All / Collapse All, also buttons under the tree; Preferences can start the
//! window with the folders closed, issue #22). The headers sort within each folder. A second
//! click reverses the order and a third restores the torrent's order.
//!
//! The filter field above the tree keeps the files whose paths match and their folders
//! (expanded), with "12 of 3,400 files" beside it; Select All / None and the menu then act on
//! the shown files only. Escape in a field holding text empties it rather than cancelling;
//! Return in it moves to the tree (rather than OK), and Edit > Find (⌘F) back to the field.
//! Typing a name's first letters in the tree selects the next row starting with them
//! (AppKit's type-select, through `Hooks::type_select`).
//!
//! When the fake download check (D93) finds the torrent suspicious, a warning over the contents
//! says why; the files a hold names start unchecked when the rest is worth having, and OK reads
//! "Download anyway" while one of them is to be downloaded.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{
    NSApplication, NSBorderType, NSButton, NSColor, NSComboBox, NSEvent, NSEventType, NSFont, NSImage,
    NSLayoutAttribute, NSLayoutConstraintOrientation, NSOutlineView, NSSearchField, NSStackViewDistribution,
    NSTableCellView, NSTableHeaderView, NSTextField, NSView, NSWindow,
};
use objc2_foundation::{NSArray, NSFileManager, NSFileSystemFreeSize, NSNumber, NSSize, NSSortDescriptor};
use rookparcel_frontend::add::{self as fadd, AddChoice, Check, FileTree};
use rookparcel_frontend::app::{AddRequest, AddStep};
use rookparcel_frontend::detail::{PRIORITIES, priority_text};
use rookparcel_frontend::{fake_hold, fmt, lang, tr};

use super::{NOTHING, Observer, cmd};
use crate::app::{apply, peek, with_core};
use crate::menu;
use crate::table::{self, Align, CellKind, CellValue, ColumnSpec, Hooks, RPTableSource, TableKind};
use crate::ui::{self, layout, ns};

// the dialog's actions
const OK: u8 = 1;
const CANCEL: u8 = 2;
const CLOSED: u8 = 3;
const BROWSE: u8 = 4;
const SAVE_IN: u8 = 5;
const ALL: u8 = 6;
const NONE: u8 = 7;
const CLICK: u8 = 8;
const CHECK: u8 = 9;
const UNCHECK: u8 = 10;
const FILTER: u8 = 11;
const EXPAND_ALL: u8 = 12;
const COLLAPSE_ALL: u8 = 13;
const TOGGLE: u8 = 14;
/// `SORT + column`: Name, Size, Priority.
const SORT: u8 = 15;
/// `PRIORITY + i`: `PRIORITIES[i]`.
const PRIORITY: u8 = SORT + 3;

/// The dialog's size when none is remembered.
const SIZE: (f64, f64) = (840.0, 520.0);

/// File > Add Torrent: a single selection can include several files.
pub fn open_files() {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let pick = ui::Pick {
        files: true,
        multiple: true,
        extensions: vec!["torrent"],
        message: ui::text(tr!(PickTorrent)),
        ..ui::Pick::default()
    };
    let main = super::main_window();
    super::open_panel(main.as_deref(), pick, add_paths, mtm);
}

/// File picker, drag and drop, Finder and command line converge here.
pub fn add_paths(paths: Vec<PathBuf>) {
    if paths.is_empty() {
        return;
    }
    if crate::lock::is_locked() {
        use rookparcel_frontend::integration::mac::Target;
        crate::lock::hold_targets(paths.into_iter().map(Target::File).collect());
        return;
    }
    if paths.len() == 1 {
        add_path(&paths[0]);
    } else {
        super::batch::open(paths);
    }
    apply(with_core(|c| c.events()));
}

/// A `.torrent` file on disk, through `Core::add_file` (the dialog, a message, or added).
pub fn add_path(path: &Path) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    match std::fs::read(path) {
        Ok(bytes) => {
            if let Some(step) = with_core(|c| c.add_file(bytes)) {
                handle(step);
            }
        }
        Err(e) => {
            super::tell(None, ui::Style::Error, &tr!(CannotOpen, path = path.display()), &e.to_string(), mtm)
        }
    }
}

/// What an add (`Core::add_file`, `add_magnet`, `add_url`, `add_link`) asks of the GUI: the Add
/// New Torrent dialog for `AddStep::Dialog`, a message for `AlreadyInList` and `Error`, nothing
/// for the others. Slice C calls it for dropped files, slice G for opened files and links.
pub fn handle(step: AddStep) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    match step {
        AddStep::Dialog(r) => show(r, mtm),
        AddStep::AlreadyInList(name) => {
            super::tell(None, ui::Style::Info, &tr!(InfoAlreadyInList, name), "", mtm)
        }
        AddStep::Error(message, detail) => super::tell(None, ui::Style::Error, &message, &detail, mtm),
        AddStep::Added | AddStep::Awaiting | AddStep::Fetching | AddStep::Nothing => {}
    }
}

/// `Events::magnet_ready` (open `Core::next_magnet_dialog`, one at a time) and `Events::adds`
/// (dialogs for downloaded `.torrent` files), from `app::apply`.
pub fn from_events(magnet_ready: bool, adds: Vec<AddRequest>) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    for r in adds {
        show(r, mtm);
    }
    if magnet_ready {
        if let Some(Some(r)) = with_core(|c| c.next_magnet_dialog()) {
            show(r, mtm);
        }
    }
}

thread_local! {
    /// The open dialogs, for Edit > Find.
    static OPEN: RefCell<Vec<Weak<Dialog>>> = const { RefCell::new(Vec::new()) };
}

/// Edit > Find while an Add New Torrent dialog is the key window: its filter field takes the
/// keyboard (`true`).
pub fn find() -> bool {
    let Some(mtm) = MainThreadMarker::new() else { return false };
    let Some(key) = NSApplication::sharedApplication(mtm).keyWindow() else { return false };
    let open: Vec<Rc<Dialog>> = OPEN.with(|o| {
        let mut o = o.borrow_mut();
        o.retain(|d| d.strong_count() > 0);
        o.iter().filter_map(Weak::upgrade).collect()
    });
    match open.iter().find(|d| std::ptr::eq(&*d.window, &*key)) {
        Some(d) => {
            d.window.makeFirstResponder(Some(&d.filter));
            true
        }
        None => false,
    }
}

/// A test aid for `snapshots.rs`'s script (`addscript` in the snapshot folder): does `op` in the
/// first open Add New Torrent dialog and returns what it saw. `collapse` / `expand` press Collapse
/// All / Expand All, `filter:TEXT` types into the filter field, `open:NAME` and `close:NAME` open
/// or close the folder of that name as a click on its triangle would, `sort:name` (or `size`,
/// `priority`) changes the header sort, `toggle` presses Space on the selection (`toggle:ROW`
/// selects a zero-based row first). `rows` lists the outline's rows (two spaces a level, `+` an
/// open folder, `-` a closed one).
pub fn script(op: &str) -> String {
    let open: Vec<Rc<Dialog>> = OPEN.with(|o| o.borrow().iter().filter_map(Weak::upgrade).collect());
    let Some(d) = open.first() else { return "no Add dialog".into() };
    match op.split_once(':').unwrap_or((op, "")) {
        ("collapse", _) => d.act(COLLAPSE_ALL),
        ("expand", _) => d.act(EXPAND_ALL),
        ("sort", key) => {
            // Use the header's prototype and AppKit's data source callback, as a click does.
            let Some(mut descriptor) = d
                .outline
                .tableColumns()
                .iter()
                .filter_map(|c| c.sortDescriptorPrototype())
                .find(|s| s.key().is_some_and(|k| k.to_string() == key))
            else {
                return "no sortable column".into();
            };
            if let Some(old) =
                d.outline.sortDescriptors().firstObject().filter(|s| s.key() == descriptor.key())
            {
                descriptor =
                    NSSortDescriptor::sortDescriptorWithKey_ascending(old.key().as_deref(), !old.ascending());
            }
            d.outline.setSortDescriptors(&NSArray::from_retained_slice(&[descriptor]));
        }
        ("toggle", "") => d.act(TOGGLE),
        ("toggle", row) => {
            let Ok(row) = row.parse::<usize>() else { return "invalid row".into() };
            if row >= d.outline.numberOfRows() as usize {
                return "missing row".into();
            }
            d.outline.selectRowIndexes_byExtendingSelection(&table::index_set(vec![row]), false);
            d.act(TOGGLE);
        }
        ("filter", text) => {
            d.filter.setStringValue(&ns(text));
            d.filter_changed();
        }
        (which @ ("open" | "close"), name) => {
            for row in 0..d.outline.numberOfRows() {
                let named = d.node_at(row).and_then(|n| d.tree.borrow().node(n).map(|r| r.name == name));
                if named != Some(true) {
                    continue;
                }
                if let Some(item) = d.outline.itemAtRow(row) {
                    let item: &AnyObject = &item;
                    // SAFETY: the item is one of the outline's own (from `itemAtRow:`).
                    unsafe {
                        if which == "open" {
                            d.outline.expandItem(Some(item));
                        } else {
                            d.outline.collapseItem(Some(item));
                        }
                    }
                }
                break;
            }
        }
        _ => {}
    }
    // Take one snapshot. Walking the entire outline for every row makes the script
    // itself stall on the large trees it is meant to check.
    let folders: std::collections::HashMap<_, _> = d.outline_folders().into_iter().collect();
    let mut out = String::new();
    for row in 0..d.outline.numberOfRows() {
        let Some(node) = d.node_at(row) else { continue };
        let tree = d.tree.borrow();
        let Some(r) = tree.node(node) else { continue };
        let mark = match folders.get(&node) {
            Some(true) => "+",
            Some(false) => "-",
            None => " ",
        };
        out.push_str(&format!("{}{mark} {}\n", "  ".repeat(usize::from(r.depth)), r.name));
    }
    out
}

/// A sheet edits a batch row without adding it to the session.
pub(super) struct Draft {
    pub parent: Retained<NSWindow>,
    pub done: Box<dyn FnOnce(Option<AddChoice>)>,
}

/// One open dialog; its handler owns it.
struct Dialog {
    id: u16,
    /// The request, until OK or Cancel answers it.
    req: RefCell<Option<AddRequest>>,
    draft: RefCell<Option<Draft>>,
    tree: Rc<RefCell<FileTree>>,
    window: Retained<NSWindow>,
    outline: Retained<NSOutlineView>,
    /// The outline's data source (outlines keep theirs weakly).
    files: Retained<RPTableSource>,
    filter: Retained<NSSearchField>,
    /// "12 of 3,400 files" beside the filter, while it filters.
    count: Retained<NSTextField>,
    remote: bool,
    save: Retained<NSComboBox>,
    name: Retained<NSTextField>,
    skip: Retained<NSButton>,
    start: Retained<NSButton>,
    top: Retained<NSButton>,
    sequential: Retained<NSButton>,
    first_last: Retained<NSButton>,
    label: Retained<NSComboBox>,
    again: Retained<NSButton>,
    size: Retained<NSTextField>,
    /// What the fake download check found (D93); OK says "Download anyway" while a file it
    /// flags is to be downloaded.
    warning: Option<fake_hold::AddWarning>,
    ok: Retained<NSButton>,
    in_session: bool,
    observer: RefCell<Option<Observer>>,
    /// A click's check box toggle, so the double click that follows does not undo it.
    toggled_by_click: Cell<bool>,
}

/// An editable combo box of `items` (the Save In folders, the labels).
pub(super) fn combo(
    items: &[String],
    value: &str,
    action: crate::commands::Command,
    mtm: MainThreadMarker,
) -> Retained<NSComboBox> {
    let c = NSComboBox::new(mtm);
    for i in items {
        // SAFETY: a combo box's items are strings here (no data source).
        unsafe { c.addItemWithObjectValue(&ns(i)) };
    }
    c.setNumberOfVisibleItems(10);
    c.setCompletes(true);
    c.setStringValue(&ns(value));
    ui::target::wire(&c, action, mtm);
    ui::auto(&c);
    c
}

/// A value of the Torrent Contents part: one line, selectable, cut with "…", whole in its tooltip.
fn value_label(s: &str, mtm: MainThreadMarker) -> Retained<NSTextField> {
    let l = ui::truncating_label(s, mtm);
    l.setSelectable(true);
    ui::tooltip(&l, s);
    layout::stretch(&l);
    l
}

/// The check box images: SF Symbols (macOS 11).
fn check_image(c: Check) -> Option<Retained<NSImage>> {
    let (name, description) = match c {
        Check::On => ("checkmark.square.fill", tr!(MenuCheck)),
        Check::Off => ("square", tr!(MenuUncheck)),
        Check::Mixed => ("minus.square.fill", tr!(AddMixed)),
    };
    NSImage::imageWithSystemSymbolName_accessibilityDescription(&ns(name), Some(&ui::nstext(description)))
}

/// A draft already has the exact priorities to show. The single-file dialog
/// alone may deselect a suspicious file and announce that in its warning.
fn initial_files(
    ti: &rookparcel_core::metainfo::TorrentInfo,
    setup: &fadd::Setup,
) -> (FileTree, Option<fake_hold::AddWarning>) {
    let mut files = FileTree::for_add(ti, setup);
    let mut warning = if setup.fake_check { fake_hold::add_warning(ti, &setup.exclude) } else { None };
    if let Some(w) = warning.as_mut().filter(|w| !w.unchecked.is_empty()) {
        if setup.draft.is_some() {
            w.unchecked.clear();
        } else {
            let mut mask = vec![false; files.num_files()];
            for &i in &w.unchecked {
                if let Some(m) = mask.get_mut(i) {
                    *m = true;
                }
            }
            files.uncheck(&mask);
        }
    }
    (files, warning)
}

fn show(req: AddRequest, mtm: MainThreadMarker) {
    editor(req, None, mtm);
}

pub(super) fn editor(req: AddRequest, draft: Option<Draft>, mtm: MainThreadMarker) {
    let id = super::new_id();
    let remote = peek(|c| c.is_remote()).unwrap_or(false);
    let ti = req.ti.clone();
    let setup = req.setup.clone();

    // Save In, Name, the options and Label
    let choice = setup.draft.as_ref();
    let folder =
        choice.map_or_else(|| setup.save_dirs.first().map_or("", String::as_str), |c| c.save_path.as_str());
    let save = combo(&setup.save_dirs, folder, cmd(id, SAVE_IN), mtm);
    layout::stretch(&save);
    layout::min_width(&save, 200.0);
    let browse = ui::button("\u{2026}", cmd(id, BROWSE), mtm);
    ui::tooltip(&browse, &ui::text(tr!(AddPickFolder)));
    // a folder on this computer means nothing to a remote server: the path is typed
    browse.setEnabled(!remote);
    let save_row = layout::hstack(&[&save, &browse], mtm);
    let name = ui::field(choice.and_then(|c| c.name.as_deref()).unwrap_or(ti.name()), "", mtm);
    let check = |s: &str, on: bool| ui::check(&ui::text(s), on, cmd(id, NOTHING), mtm);
    let skip = check(tr!(AddSkipCheck), choice.is_some_and(|c| c.skip_hash_check));
    skip.setEnabled(!setup.in_session);
    let start = check(tr!(AddStart), choice.map_or(setup.start, |c| c.start));
    let top = check(tr!(AddTopOfQueue), choice.is_some_and(|c| c.top_of_queue));
    let sequential = check(tr!(AddSequential), choice.is_some_and(|c| c.sequential));
    let first_last = check(tr!(AddFirstLast), choice.is_some_and(|c| c.first_last));
    let label = combo(&setup.labels, choice.map_or("", |c| c.label.as_str()), cmd(id, NOTHING), mtm);
    ui::accessible_name(&save, tr!(AddSaveIn));
    ui::accessible_name(&browse, tr!(AddPickFolder));
    ui::accessible_name(&name, tr!(AddName));
    ui::accessible_name(&label, tr!(AddLabel));
    layout::stretch(&label);
    let label_row = layout::hstack(&[&ui::label_tr(tr!(AddLabel), mtm), &label], mtm);
    let options = super::column(&[&skip, &start, &top, &sequential, &first_last, &label_row], mtm);
    // the column is as tall as the contents beside it: the room left goes under its controls
    let rest = NSView::new(mtm);
    ui::auto(&rest);
    rest.setContentHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Vertical);
    let left = super::column(
        &[
            &super::section(tr!(AddSaveIn), &save_row, mtm),
            &super::section(tr!(AddName), &name, mtm),
            &super::section(tr!(AddOptions), &options, mtm),
            &rest,
        ],
        mtm,
    );
    left.setSpacing(16.0);
    left.setDistribution(NSStackViewDistribution::Fill);
    // 260 pt, but wider when an option's text needs it (German's first-and-last box): the
    // width gives way to the check boxes' compression resistance (750), not to the contents'
    // stretching
    layout::min_width(&left, 260.0);
    let preferred = left.widthAnchor().constraintEqualToConstant(260.0);
    preferred.setPriority(740.0);
    layout::activate(&[preferred]);

    // Torrent Contents: the torrent's facts, the files, Select All / None
    let size = value_label("", mtm);
    let date = ti.creation_date().map(fmt::date_time).unwrap_or_default();
    let caption = |s: &str| ui::label_tr(s, mtm);
    let (n1, n2, n3, n4) = (
        caption(tr!(AddTorrentName)),
        caption(tr!(AddComment)),
        caption(tr!(AddSize)),
        caption(tr!(AddDate)),
    );
    let (v1, v2, v4) = (value_label(ti.name(), mtm), value_label(ti.comment(), mtm), value_label(&date, mtm));
    let info = layout::grid(
        &[
            vec![Some(&*n1), Some(&*v1)],
            vec![Some(&*n2), Some(&*v2)],
            vec![Some(&*n3), Some(&*size)],
            vec![Some(&*n4), Some(&*v4)],
        ],
        mtm,
    );
    let (files, warning) = initial_files(&ti, &setup);
    let tree = Rc::new(RefCell::new(files));
    let (scroll, outline, source) = files_outline(&tree, id, mtm);
    // Match FileTree::for_add without expanding a collapsed tree just to close it again.
    if !setup.add_collapsed {
        set_folders_open(&outline, true);
    }
    layout::activate(&[scroll.heightAnchor().constraintGreaterThanOrEqualToConstant(160.0)]);
    // the filter field and its count, between the torrent's facts and the tree
    let filter = ui::search_field(&ui::text(tr!(FilesFilterCue)), cmd(id, FILTER), mtm);
    // every keystroke filters, as the Files tab does
    filter.setSendsSearchStringImmediately(true);
    layout::width(&filter, 200.0);
    let count = ui::label("", mtm);
    count.setTextColor(Some(&NSColor::secondaryLabelColor()));
    count.setFont(Some(&NSFont::systemFontOfSize(NSFont::smallSystemFontSize())));
    count.setHidden(true);
    let filter_bar = layout::hstack(&[&filter, &count, &layout::spacer(mtm)], mtm);
    let select = layout::hstack(
        &[
            &ui::button_tr(tr!(MenuSelectAll), cmd(id, ALL), mtm),
            &ui::button_tr(tr!(MenuSelectNone), cmd(id, NONE), mtm),
            &ui::button_tr(tr!(AddExpandAll), cmd(id, EXPAND_ALL), mtm),
            &ui::button_tr(tr!(AddCollapseAll), cmd(id, COLLAPSE_ALL), mtm),
        ],
        mtm,
    );
    let (w, h) = setup.window.map_or(SIZE, |(w, h)| (f64::from(w), f64::from(h)));
    // the warning wraps within the contents' width the window opens with (the left column, a
    // wider one's room, the gaps and the symbol taken off: too narrow only leaves room at the end)
    let banner = warning.as_ref().map(|found| warning_banner(found, (w - 420.0).max(240.0), mtm));
    let mut parts: Vec<&NSView> = Vec::new();
    if let Some(b) = &banner {
        parts.push(b);
    }
    let rest: [&NSView; 4] = [&info, &filter_bar, &scroll, &select];
    parts.extend(rest);
    let contents = super::column(&parts, mtm);
    // the buttons keep their size at the leading edge
    select.setAlignment(NSLayoutAttribute::CenterY);
    let right = super::section(tr!(AddContents), &contents, mtm);
    layout::stretch(&right);

    let body = layout::hstack(&[&left, &right], mtm);
    body.setAlignment(NSLayoutAttribute::Top);
    // the contents take the width the left column leaves
    body.setDistribution(NSStackViewDistribution::Fill);
    body.setSpacing(20.0);
    layout::activate(&[right.bottomAnchor().constraintEqualToAnchor(&body.bottomAnchor())]);
    let again = check(tr!(AddDontShowAgain), false);
    let ok = ui::button_tr(if draft.is_some() { tr!(BatchSave) } else { tr!(BtnOk) }, cmd(id, OK), mtm);
    let cancel = ui::button_tr(tr!(BtnCancel), cmd(id, CANCEL), mtm);
    let leading: &[&NSView] = if draft.is_some() { &[] } else { &[&again] };
    let buttons = super::buttons(leading, &cancel, &ok, mtm);
    let root = super::column(&[&body, &buttons], mtm);
    root.setSpacing(16.0);
    body.setContentHuggingPriority_forOrientation(
        1.0,
        objc2_app_kit::NSLayoutConstraintOrientation::Vertical,
    );

    let window = super::window(&ui::text(tr!(AddTitle)), &root, Some(NSSize::new(w, h)), true, mtm);
    window.setInitialFirstResponder(Some(&ok));

    let parent = draft.as_ref().map(|d| d.parent.clone());
    let d = Rc::new(Dialog {
        draft: RefCell::new(draft),
        id,
        req: RefCell::new(Some(req)),
        tree,
        window: window.clone(),
        outline,
        files: source,
        filter,
        count,
        remote,
        save,
        name,
        skip,
        start,
        top,
        sequential,
        first_last,
        label,
        again,
        size,
        warning,
        ok: ok.clone(),
        in_session: setup.in_session,
        observer: RefCell::new(None),
        toggled_by_click: Cell::new(false),
    });
    *d.observer.borrow_mut() = Some(super::on_close(&window, id, CLOSED));
    OPEN.with(|o| o.borrow_mut().push(Rc::downgrade(&d)));
    let handler = d.clone();
    super::set_handler(id, move |act| handler.act(act));
    super::test_accept(id, OK);
    d.update_size();
    if let Some(parent) = parent {
        parent.beginSheet_completionHandler(&window, None);
    } else {
        window.center();
        window.makeKeyAndOrderFront(None);
    }
}

/// The file tree: Name (check box and name), Size, Priority, over the tree's nodes (an item's id
/// is its node + 1).
fn files_outline(
    tree: &Rc<RefCell<FileTree>>,
    id: u16,
    mtm: MainThreadMarker,
) -> (Retained<objc2_app_kit::NSScrollView>, Retained<NSOutlineView>, Retained<RPTableSource>) {
    // the Name column takes the width the others leave (the outline's first-column autoresizing)
    let mut name = ColumnSpec::text("name", &ui::text(tr!(ColName)), 120.0);
    name.kind = CellKind::IconText;
    name.hideable = false;
    let mut size = ColumnSpec::text("size", &ui::text(tr!(ColSize)), 72.0);
    size.align = Align::Right;
    let mut priority = ColumnSpec::text("priority", &ui::text(tr!(ColPriority)), 96.0);
    priority.descending_first = true;
    for column in [&mut name, &mut size, &mut priority] {
        column.sortable = true;
    }

    let t = tree.clone();
    let mut hooks = Hooks::flat(
        || 0,
        move |item, col, _dark| {
            let Ok(tree) = t.try_borrow() else { return CellValue::Empty };
            let Some(row) = item.checked_sub(1).and_then(|n| tree.node(n as usize)) else {
                return CellValue::Empty;
            };
            match col {
                0 => CellValue::IconText(check_image(row.check), row.name.to_owned()),
                1 => CellValue::Text(fmt::size(row.size)),
                _ => CellValue::Text(row.priority.map_or(tr!(AddMixed), priority_text).to_owned()),
            }
        },
    );
    hooks.sort_click = Some(Box::new(move |col| super::act(id, SORT + col as u8)));
    let t = tree.clone();
    hooks.children = Some(Box::new(move |parent| {
        let Ok(tree) = t.try_borrow() else { return Vec::new() };
        let parent = match parent {
            None => None,
            Some(p) => match p.checked_sub(1) {
                Some(n) => Some(n as usize),
                None => return Vec::new(),
            },
        };
        tree.children(parent).into_iter().map(|n| n as u64 + 1).collect()
    }));
    let t = tree.clone();
    hooks.key = Some(Box::new(move |key, _| {
        if key != table::Key::Space {
            return false;
        }
        super::act(id, TOGGLE);
        true
    }));
    hooks.type_select = Some(Box::new(move |item| {
        let tree = t.try_borrow().ok()?;
        let n = item.checked_sub(1)?;
        tree.node(n as usize).map(|row| row.name.to_owned())
    }));
    let widths: Vec<f64> = [&name, &size, &priority].iter().map(|c| c.width).collect();
    let (scroll, outline, source) =
        table::outline(TableKind("add-files", tr!(TabFiles)), vec![name, size, priority], hooks, false, mtm);
    // the outline sized its last column to its first (empty) frame: the widths again, and
    // from now on only Name follows the outline's width
    for (c, w) in outline.tableColumns().iter().zip(widths) {
        c.setWidth(w);
    }
    outline.setHeaderView(Some(&NSTableHeaderView::new(mtm)));
    outline.setAllowsMultipleSelection(true);
    outline.setUsesAlternatingRowBackgroundColors(true);
    scroll.setBorderType(NSBorderType::BezelBorder);
    // clicks come to the dialog: its check boxes, folders opening on a double click
    ui::target::wire(&outline, cmd(id, CLICK), mtm);
    // SAFETY: `perform:` is RPTarget's action, the target `wire` set.
    unsafe { outline.setDoubleAction(Some(ui::target::perform())) };
    let menu = objc2_app_kit::NSMenu::new(mtm);
    let add =
        |act, title: &str, symbol: &str| menu.addItem(&menu::dialog_item(cmd(id, act), title, symbol, mtm));
    for (i, (s, _)) in PRIORITIES.iter().enumerate() {
        add(PRIORITY + i as u8, lang::text(*s), crate::symbols::priority(i));
    }
    menu.addItem(&objc2_app_kit::NSMenuItem::separatorItem(mtm));
    add(CHECK, tr!(MenuCheck), "checkmark.square");
    add(UNCHECK, tr!(MenuUncheck), "square");
    menu.addItem(&objc2_app_kit::NSMenuItem::separatorItem(mtm));
    add(EXPAND_ALL, tr!(AddExpandAll), "chevron.down");
    add(COLLAPSE_ALL, tr!(AddCollapseAll), "chevron.up");
    // SAFETY: the outline keeps its menu; the items' target is the shared RPTarget.
    unsafe { outline.setMenu(Some(&menu)) };
    (scroll, outline, source)
}

/// Expand All (`open`) or Collapse All: every folder of the outline opens or closes. A closed
/// folder's rows leave the selection, as AppKit has it.
fn set_folders_open(outline: &NSOutlineView, open: bool) {
    if open {
        // SAFETY: nil expands every top-level item and, with true, everything below.
        unsafe { outline.expandItem_expandChildren(None, true) };
        return;
    }
    // from the last row up, so the rows still to visit keep their places
    for row in (0..outline.numberOfRows()).rev() {
        let Some(item) = outline.itemAtRow(row) else { continue };
        let item: &AnyObject = &item;
        // SAFETY: the item is one of the outline's own (from `itemAtRow:`).
        unsafe {
            if outline.isExpandable(Some(item)) && outline.isItemExpanded(Some(item)) {
                outline.collapseItem(Some(item));
            }
        }
    }
}

impl Dialog {
    fn act(self: &Rc<Self>, act: u8) {
        let Some(mtm) = MainThreadMarker::new() else { return };
        match act {
            // Return in the filter field goes to the tree, not to OK
            OK if self.key_in_filter(mtm, &["\r", "\u{3}"]) => self.focus_tree(),
            OK => self.ok(mtm),
            // Escape in a filter field holding text empties it
            CANCEL if self.key_in_filter(mtm, &["\u{1b}"]) && !ui::value(&self.filter).is_empty() => {
                self.filter.setStringValue(&ns(""));
                self.filter_changed();
            }
            CANCEL => self.answer(None, false, true),
            FILTER => {
                self.filter_changed();
                if self.key_in_filter(mtm, &["\r", "\u{3}"]) {
                    self.focus_tree();
                }
            }
            CLOSED => self.answer(None, false, false),
            BROWSE => self.browse(mtm),
            SAVE_IN => self.update_size(),
            ALL | NONE => {
                self.tree.borrow_mut().set_all(act == ALL);
                self.changed();
            }
            EXPAND_ALL | COLLAPSE_ALL => {
                self.expand_all(act == EXPAND_ALL);
            }
            CLICK => self.click(mtm),
            TOGGLE => {
                let nodes: Vec<_> = table::rows_of_set(&self.outline.selectedRowIndexes())
                    .into_iter()
                    .filter_map(|row| self.node_at(row as isize))
                    .collect();
                self.tree.borrow_mut().toggle_node_checks(&nodes);
                self.changed();
            }
            CHECK | UNCHECK => {
                let nodes = self.targets();
                self.tree.borrow_mut().set_node_checks(&nodes, act == CHECK);
                self.changed();
            }
            SORT..PRIORITY => {
                let sort = self.tree.borrow_mut().toggle_add_sort(usize::from(act - SORT));
                self.files.set_sort(sort.map(|(col, desc)| (col, !desc)));
                self.files.reload_keep_selection();
            }
            a if a >= PRIORITY => {
                let Some(&(_, p)) = PRIORITIES.get(usize::from(a - PRIORITY)) else { return };
                let nodes = self.targets();
                self.tree.borrow_mut().set_node_priority(&nodes, p);
                self.changed();
            }
            _ => {}
        }
    }

    /// OK: the choices, or a word about the Save In folder.
    fn ok(&self, mtm: MainThreadMarker) {
        let folder = if self.draft.borrow().is_some() { fadd::draft_folder } else { fadd::save_folder };
        let save_path = match folder(&ui::value(&self.save)) {
            Ok(dir) => dir,
            Err(e) => {
                super::tell(Some(&self.window), ui::Style::Warning, &e, "", mtm);
                self.window.makeFirstResponder(Some(&self.save));
                return;
            }
        };
        let torrent_name = match self.req.borrow().as_ref() {
            Some(r) => r.name().to_owned(),
            None => return,
        };
        let new_name = ui::value(&self.name).trim().to_owned();
        let choice = AddChoice {
            save_path,
            name: (!new_name.is_empty() && new_name != torrent_name).then_some(new_name),
            file_priorities: self.tree.borrow().file_priorities(),
            start: ui::checked(&self.start),
            skip_hash_check: !self.in_session && ui::checked(&self.skip),
            top_of_queue: ui::checked(&self.top),
            label: ui::value(&self.label).trim().to_owned(),
            sequential: ui::checked(&self.sequential),
            first_last: ui::checked(&self.first_last),
        };
        self.answer(Some(choice), ui::checked(&self.again), true);
    }

    /// Return a sheet's choices to its batch. Standalone dialogs answer
    /// `Core::finish_add` once and open the next magnet dialog if needed.
    fn answer(&self, choice: Option<AddChoice>, dont_show_again: bool, close: bool) {
        let Some(req) = self.req.borrow_mut().take() else { return };
        let content = self.window.contentLayoutRect().size;
        let size = (content.width.round() as i32, content.height.round() as i32);
        if let Some(o) = self.observer.borrow_mut().take() {
            super::forget(&o);
        }
        super::retire(self.id);
        if let Some(draft) = self.draft.take() {
            draft.parent.endSheet(&self.window);
            (draft.done)(choice);
            return;
        }
        if close {
            self.window.close();
        }
        let done = with_core(|c| {
            fadd::remember_dialog(c.prefs_mut(), size, dont_show_again);
            let next = c.finish_add(req, choice);
            c.save_prefs();
            (next, c.events())
        });
        let Some((next, events)) = done else { return };
        apply(Some(events));
        if let (Some(r), Some(mtm)) = (next, MainThreadMarker::new()) {
            show(r, mtm);
        }
    }

    /// Save In's "…": the folder panel.
    fn browse(self: &Rc<Self>, mtm: MainThreadMarker) {
        let now = ui::value(&self.save);
        let pick = ui::Pick {
            folders: true,
            start: Some(Path::new(now.trim()).to_path_buf()).filter(|p| p.is_dir()),
            message: ui::text(tr!(AddPickFolder)),
            ..ui::Pick::default()
        };
        let me: Weak<Dialog> = Rc::downgrade(self);
        super::open_panel(
            Some(&self.window),
            pick,
            move |paths| {
                let (Some(d), Some(p)) = (me.upgrade(), paths.first()) else { return };
                d.save.setStringValue(&ns(&p.to_string_lossy()));
                d.update_size();
            },
            mtm,
        );
    }

    /// Whether the event being handled is a key press of one of `keys` while the filter field
    /// is being edited (a button's key equivalent can come before the field sees the key).
    fn key_in_filter(&self, mtm: MainThreadMarker, keys: &[&str]) -> bool {
        if self.filter.currentEditor().is_none() {
            return false;
        }
        let Some(e) = NSApplication::sharedApplication(mtm).currentEvent() else { return false };
        if e.r#type() != NSEventType::KeyDown {
            return false;
        }
        e.charactersIgnoringModifiers().is_some_and(|c| keys.contains(&c.to_string().as_str()))
    }

    /// The filter field's text changed: the tree shows the matching files and their folders,
    /// all expanded, with nothing selected; the count beside the field follows.
    fn filter_changed(&self) {
        let text = ui::value(&self.filter);
        // the outline opens and closes folders by itself: the tree learns their state before a
        // filter starts, so `restore_folders` gives it back afterwards
        if !self.tree.borrow().filter().is_on() {
            let states = self.outline_folders();
            self.tree.borrow_mut().remember_expanded(states);
        }
        let changed = self.tree.borrow_mut().set_filter(&text);
        if changed {
            self.outline.selectRowIndexes_byExtendingSelection(&table::index_set(Vec::new()), false);
            self.outline.reloadData();
            // every folder open while filtering; after it, as the tree remembers them
            set_folders_open(&self.outline, true);
            if !self.tree.borrow().filter().is_on() {
                self.restore_folders();
            }
        }
        let tree = self.tree.borrow();
        let on = tree.filter().is_on();
        if on {
            let text = tr!(
                FilesFilterCount,
                shown = fmt::count(tree.shown_files()),
                total = fmt::count(tree.num_files())
            );
            self.count.setStringValue(&ns(&text));
        }
        self.count.setHidden(!on);
    }

    /// Expand All / Collapse All: the tree remembers it; the outline follows unless the filter is
    /// on (its folders stay open, as in the other windows), and then once it is cleared.
    fn expand_all(&self, open: bool) {
        let filtering = {
            let mut tree = self.tree.borrow_mut();
            tree.set_all_expanded(open);
            tree.filter().is_on()
        };
        if !filtering {
            set_folders_open(&self.outline, open);
        }
    }

    /// The shown folders as (node, open) in the outline.
    fn outline_folders(&self) -> Vec<(usize, bool)> {
        (0..self.outline.numberOfRows())
            .filter_map(|row| {
                let node = self.node_at(row)?;
                let item = self.outline.itemAtRow(row)?;
                let item: &AnyObject = &item;
                // SAFETY: the item is one of the outline's own (from `itemAtRow:`).
                let open = unsafe {
                    self.outline.isExpandable(Some(item)).then(|| self.outline.isItemExpanded(Some(item)))
                }?;
                Some((node, open))
            })
            .collect()
    }

    /// Closes the outline's folders the tree has closed (the filter is off).
    fn restore_folders(&self) {
        for row in (0..self.outline.numberOfRows()).rev() {
            let Some(node) = self.node_at(row) else { continue };
            if self.tree.borrow().node(node).is_some_and(|r| r.folder == Some(false)) {
                if let Some(item) = self.outline.itemAtRow(row) {
                    let item: &AnyObject = &item;
                    // SAFETY: the item is one of the outline's own (from `itemAtRow:`).
                    unsafe { self.outline.collapseItem(Some(item)) };
                }
            }
        }
    }

    /// The keyboard to the tree, on its first row when none is selected.
    fn focus_tree(&self) {
        self.window.makeFirstResponder(Some(&self.outline));
        if self.outline.selectedRow() < 0 && self.outline.numberOfRows() > 0 {
            self.outline.selectRowIndexes_byExtendingSelection(&table::index_set(vec![0]), false);
        }
    }

    /// The node in outline row `row`.
    fn node_at(&self, row: isize) -> Option<usize> {
        let item = self.outline.itemAtRow(row)?;
        let id = item.downcast_ref::<NSNumber>()?.as_u64();
        id.checked_sub(1).map(|n| n as usize)
    }

    /// What the context menu acts on: the selected rows, or the clicked row when it is not one of
    /// them.
    fn targets(&self) -> Vec<usize> {
        let clicked = self.outline.clickedRow();
        let selected = table::rows_of_set(&self.outline.selectedRowIndexes());
        let rows = match usize::try_from(clicked) {
            Ok(c) if !selected.contains(&c) => vec![c],
            _ => selected,
        };
        rows.into_iter().filter_map(|r| self.node_at(r as isize)).collect()
    }

    /// A click in the tree: on a check box it toggles the row; a double click opens or closes a
    /// folder, and toggles a file (unless its first click did).
    fn click(&self, mtm: MainThreadMarker) {
        let row = self.outline.clickedRow();
        let Some(node) = self.node_at(row) else { return };
        let event = NSApplication::sharedApplication(mtm).currentEvent();
        let double = event.as_ref().is_some_and(|e| e.clickCount() >= 2);
        let on_box =
            self.outline.clickedColumn() == 0 && event.as_ref().is_some_and(|e| self.on_check_box(row, e));
        if !double {
            self.toggled_by_click.set(on_box);
            if on_box {
                self.toggle(node);
            }
            return;
        }
        let folder = self.tree.borrow().node(node).is_some_and(|r| r.folder.is_some());
        if folder {
            let Some(item) = self.outline.itemAtRow(row) else { return };
            let item: &AnyObject = &item;
            // SAFETY: the item is one of the outline's own (from `itemAtRow:`).
            unsafe {
                if self.outline.isItemExpanded(Some(item)) {
                    self.outline.collapseItem(Some(item));
                } else {
                    self.outline.expandItem(Some(item));
                }
            }
        } else if !self.toggled_by_click.get() {
            self.toggle(node);
        }
        self.toggled_by_click.set(false);
    }

    /// The event's point is on the check box image of row `row` (a few points around it count).
    fn on_check_box(&self, row: isize, event: &NSEvent) -> bool {
        let Some(view) = self.outline.viewAtColumn_row_makeIfNecessary(0, row, false) else { return false };
        let Some(cell) = view.downcast_ref::<NSTableCellView>() else { return false };
        // SAFETY: the cell's own image view, set when the cell was made.
        let Some(image) = (unsafe { cell.imageView() }) else { return false };
        let f = image.frame();
        let p = cell.convertPoint_fromView(event.locationInWindow(), None);
        p.x >= f.origin.x - 4.0 && p.x <= f.origin.x + f.size.width + 4.0
    }

    fn toggle(&self, node: usize) {
        self.tree.borrow_mut().toggle_node_checks(&[node]);
        self.changed();
    }

    /// After check or priority changes: the rows on screen and the size.
    fn changed(&self) {
        if self.tree.borrow_mut().resort_add_priority() {
            self.files.reload_keep_selection();
        } else {
            self.files.reload_visible();
        }
        self.update_size();
    }

    /// "1.20 GB of 3.40 GB selected (disk space: 120 GB free)".
    fn update_size(&self) {
        let (selected, all) = self.tree.borrow().sizes();
        let mut text = fadd::size_text(selected, all);
        if !self.remote {
            if let Some(free) = free_space(&ui::value(&self.save)) {
                text.push(' ');
                text.push_str(&tr!(AddDiskSpace, free = fmt::size(free)));
            }
        }
        self.size.setStringValue(&ns(&text));
        // OK downloads a file the fake download check flagged: it says so (D93)
        if let Some(w) = self.warning.as_ref().filter(|_| self.draft.borrow().is_none()) {
            let anyway = w.downloads_flagged(&self.tree.borrow().file_priorities());
            let title = ui::text(if anyway { tr!(FcDownloadAnyway) } else { tr!(BtnOk) });
            if self.ok.title().to_string() != title {
                self.ok.setTitle(&ns(&title));
            }
        }
    }
}

/// The fake download check's warning over the contents (D93, GTK `warning_banner`): a warning
/// symbol, the line that says the torrent looks suspicious (bold) and the reasons in short, both
/// wrapping at `width`.
fn warning_banner(w: &fake_hold::AddWarning, width: f64, mtm: MainThreadMarker) -> Retained<NSView> {
    let intro = ui::wrapping_label(&ui::text(w.intro()), mtm);
    intro.setFont(Some(&NSFont::boldSystemFontOfSize(NSFont::systemFontSize())));
    let reasons = ui::wrapping_label(&w.verdict.summary(), mtm);
    reasons.setSelectable(true);
    for l in [&intro, &reasons] {
        l.setPreferredMaxLayoutWidth(width);
        // a long line wraps rather than widening the window
        l.setContentCompressionResistancePriority_forOrientation(
            250.0,
            NSLayoutConstraintOrientation::Horizontal,
        );
    }
    let texts = super::column(&[&intro, &reasons], mtm);
    texts.setSpacing(2.0);
    layout::stretch(&texts);
    let mut views: Vec<&NSView> = Vec::new();
    let symbol = NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &ns("exclamationmark.triangle.fill"),
        Some(&ns(&ui::text(tr!(FcTitle)))),
    );
    let icon = symbol.map(|i| {
        let v = ui::image_view(&i, mtm);
        v.setContentTintColor(Some(&NSColor::systemYellowColor()));
        v
    });
    if let Some(v) = &icon {
        views.push(v);
    }
    views.push(&texts);
    let row = layout::hstack(&views, mtm);
    row.setAlignment(NSLayoutAttribute::Top);
    row.setSpacing(8.0);
    Retained::into_super(row)
}

/// Free bytes on the volume of `dir` (or of its nearest existing parent).
fn free_space(dir: &str) -> Option<u64> {
    // If a volume has been ejected, walking up to /Volumes would report the system
    // disk's free space instead. Still allow new subfolders on a connected volume.
    let p = Path::new(dir.trim().trim_matches('"').trim())
        .ancestors()
        .take_while(|p| !p.as_os_str().eq_ignore_ascii_case("/Volumes"))
        .find(|p| p.is_dir())?;
    let attrs = NSFileManager::defaultManager()
        .attributesOfFileSystemForPath_error(&ns(&p.to_string_lossy()))
        .ok()?;
    // SAFETY: the attribute key constant.
    let free = attrs.objectForKey(unsafe { NSFileSystemFreeSize })?;
    free.downcast_ref::<NSNumber>().map(|n| n.as_u64())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rookparcel_core::{DownloadPriority as P, metainfo::TorrentInfo};
    use rookparcel_frontend::{options::GuiOptions, prefs::Prefs};

    #[test]
    fn free_space_stays_on_the_destination_volume() {
        assert_eq!(free_space(" "), None);
        assert_eq!(free_space("/Volumes/rookparcel-missing-test-volume/Downloads"), None);
        assert_eq!(free_space("\"/volumes/rookparcel-missing-test-volume\""), None);
        let new_folder = std::env::temp_dir().join("rookparcel-new-folder/subfolder");
        assert!(free_space(&new_folder.to_string_lossy()).is_some());
    }

    #[test]
    fn draft_keeps_priorities_and_does_not_claim_to_have_unchecked_files() {
        let film = "Film.2022.1080p.BluRay.mkv";
        let name = "Film 2022 1080p BluRay";
        let pieces = "a".repeat(20 * 4_003_000_000_usize.div_ceil(16_777_216));
        let bytes = format!(
            "d4:infod5:filesld6:lengthi4000000000e4:pathl{}:{film}ee\
             d6:lengthi3000000e4:pathl19:Codec Installer.exeeee4:name{}:{name}\
             12:piece lengthi16777216e6:pieces{}:{pieces}ee",
            film.len(),
            name.len(),
            pieces.len()
        );
        let ti = TorrentInfo::from_bytes(bytes.as_bytes()).unwrap();
        let prefs = Prefs::default();
        let mut setup = fadd::Setup::new(&GuiOptions::load(&prefs, "Downloads"), &prefs, vec![]);
        setup.fake_check = true;
        let (single, warning) = initial_files(&ti, &setup);
        assert_eq!(single.file_priorities(), [P::NORMAL, P::DONT_DOWNLOAD]);
        assert_eq!(warning.unwrap().intro(), tr!(AddSuspicious));

        setup.draft = Some(Box::new(AddChoice {
            save_path: "Downloads".into(),
            name: None,
            file_priorities: vec![P::TOP, P::NORMAL],
            start: true,
            skip_hash_check: false,
            top_of_queue: false,
            label: String::new(),
            sequential: false,
            first_last: false,
        }));
        let (draft, warning) = initial_files(&ti, &setup);
        assert_eq!(draft.file_priorities(), [P::TOP, P::NORMAL]);
        assert_eq!(warning.unwrap().intro(), tr!(AddSuspiciousAll));
    }
}
