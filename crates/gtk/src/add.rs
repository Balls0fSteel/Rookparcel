//! The Add New Torrent dialog (µTorrent 2.2.1), as the Win32 one: Save In with the recent
//! folders, Name, the options and Label on the left; the torrent's contents with a file tree of
//! check boxes and priorities on the right.
//!
//! The file tree is a `GtkColumnView` over a [`CountModel`] whose rows are the visible rows of
//! the frontend's [`FileTree`], so torrents with tens of thousands of files open at once.
//! Opening or closing a folder splices rows in or out under it; the cells read their row from
//! the list item's position whenever they are drawn. Folders open and close with their arrow,
//! a double click, Enter, Right / Left or + / -; Space toggles the selected rows' check boxes;
//! a right click opens the priorities.
//!
//! The filter box above the list keeps the files whose paths match and their folders (opened);
//! Select All / None, Check / Uncheck and the priorities then act on the shown files only.
//! Escape empties the box, or closes the dialog when it is empty; Enter and Ctrl+F move
//! between the box and the list. Typing letters in the list jumps to the next row starting
//! with them (type-ahead).

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::time::Instant;

use gtk::prelude::*;
use gtk::{gio, glib};
use rookparcel_core::metainfo::TorrentInfo;
use rookparcel_frontend::add::{self, AddChoice, Check, FileTree, Setup};
use rookparcel_frontend::detail::{PRIORITIES, priority_text};
use rookparcel_frontend::lang::{self, gtk_mnemonic};
use rookparcel_frontend::typeahead::TypeAhead;
use rookparcel_frontend::{fake_hold, fmt, tr};

use crate::table::{self, CountModel};

/// Called once with the choice, or `None` for Cancel (and a closed window).
type Done = Box<dyn FnOnce(Option<AddChoice>)>;

/// The name column's parts.
struct NameCell {
    expander: gtk::Button,
    check: gtk::CheckButton,
    icon: gtk::Image,
    label: gtk::Label,
}

enum Widgets {
    Name(NameCell),
    Size(gtk::Label),
    Priority(gtk::Label),
}

/// A cell on screen.
struct Bound {
    item: glib::WeakRef<gtk::ListItem>,
    widgets: Rc<Widgets>,
}

/// What the dialog's handlers share. It holds no window or view, so the widgets' closures can
/// keep it without a cycle; the window's close handler keeps it alive.
struct Dialog {
    tree: RefCell<FileTree>,
    model: CountModel,
    view: glib::WeakRef<gtk::ColumnView>,
    cols: Rc<Vec<gtk::ColumnViewColumn>>,
    selection: gtk::MultiSelection,
    bound: RefCell<Vec<Bound>>,
    /// Set while the cells are drawn, so setting a check box is not taken for a click.
    drawing: Cell<bool>,
    save: gtk::Entry,
    size: gtk::Label,
    /// "12 of 3,400 files" beside the filter box, while it filters.
    count: gtk::Label,
    /// The letters typed into the list.
    typeahead: RefCell<TypeAhead>,
    /// What the fake download check found (D93), shown over the contents; OK says "Download
    /// anyway" while a file it flags is to be downloaded.
    warning: Option<fake_hold::AddWarning>,
    ok: gtk::Button,
    done: RefCell<Option<Done>>,
}

/// Shows the dialog for `ti` over `parent`; `done` gets the choice (`None` on Cancel).
pub fn show(
    parent: &impl IsA<gtk::Window>,
    ti: &TorrentInfo,
    setup: Setup,
    done: impl FnOnce(Option<AddChoice>) + 'static,
) {
    let (window, ok) = build(parent, ti, setup, done);
    window.present();
    ok.grab_focus();
}

fn build(
    parent: &impl IsA<gtk::Window>,
    ti: &TorrentInfo,
    setup: Setup,
    done: impl FnOnce(Option<AddChoice>) + 'static,
) -> (gtk::Window, gtk::Button) {
    let window = gtk::Window::builder()
        .title(tr!(AddTitle))
        .transient_for(parent)
        .modal(true)
        .default_width(780)
        .default_height(500)
        .build();
    crate::app::lock_key(&window);

    // Save In: the folder, the remembered ones and a folder picker
    let draft = setup.draft.as_ref();
    let (save_row, save) = save_entry(&window, &setup.save_dirs);
    let name = gtk::Entry::new();
    name.set_text(ti.name());
    name.set_activates_default(true);
    save.set_activates_default(true);

    let skip = gtk::CheckButton::with_mnemonic(&gtk_mnemonic(tr!(AddSkipCheck)));
    skip.set_sensitive(!setup.in_session);
    let start = gtk::CheckButton::with_mnemonic(&gtk_mnemonic(tr!(AddStart)));
    start.set_active(setup.start);
    let top = gtk::CheckButton::with_mnemonic(&gtk_mnemonic(tr!(AddTopOfQueue)));
    // the download order (D73): off each time, not remembered
    let sequential = gtk::CheckButton::with_mnemonic(&gtk_mnemonic(tr!(AddSequential)));
    let first_last = gtk::CheckButton::with_mnemonic(&gtk_mnemonic(tr!(AddFirstLast)));
    let (label_row, label) = entry_with_choices(&setup.labels, tr!(AddLabel));
    label.set_hexpand(true);
    label.set_activates_default(true);
    if let Some(choice) = draft {
        name.set_text(choice.name.as_deref().unwrap_or(ti.name()));
        save.set_text(&choice.save_path);
        label.set_text(&choice.label);
        start.set_active(choice.start);
        top.set_active(choice.top_of_queue);
        sequential.set_active(choice.sequential);
        first_last.set_active(choice.first_last);
        skip.set_active(choice.skip_hash_check);
    }
    let label_caption = gtk::Label::with_mnemonic(&gtk_mnemonic(tr!(AddLabel)));
    label_caption.set_mnemonic_widget(Some(&label));
    let label_line = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    label_line.append(&label_caption);
    label_line.append(&label_row);
    let options = gtk::Box::new(gtk::Orientation::Vertical, 4);
    for w in [
        skip.upcast_ref::<gtk::Widget>(),
        start.upcast_ref(),
        top.upcast_ref(),
        sequential.upcast_ref(),
        first_last.upcast_ref(),
    ] {
        options.append(w);
    }
    label_line.set_margin_top(8);
    options.append(&label_line);

    let left = gtk::Box::new(gtk::Orientation::Vertical, 12);
    left.set_size_request(280, -1);
    left.append(&framed(tr!(AddSaveIn), &save_row, Some(&save)));
    left.append(&framed(tr!(AddName), &name, Some(&name)));
    left.append(&framed(tr!(AddOptions), &options, None));

    // Torrent Contents
    let info = gtk::Grid::new();
    info.set_column_spacing(12);
    info.set_row_spacing(2);
    let size = value_label("");
    let date = ti.creation_date().map(fmt::date_time).unwrap_or_default();
    for (row, (caption, value)) in [
        (tr!(AddTorrentName), value_label(ti.name())),
        (tr!(AddComment), value_label(ti.comment())),
        (tr!(AddSize), size.clone()),
        (tr!(AddDate), value_label(&date)),
    ]
    .into_iter()
    .enumerate()
    {
        let c = gtk::Label::new(Some(caption));
        c.set_xalign(0.0);
        info.attach(&c, 0, row as i32, 1, 1);
        info.attach(&value, 1, row as i32, 1, 1);
    }

    let model = CountModel::default();
    let selection = gtk::MultiSelection::new(Some(model.clone()));
    let view = gtk::ColumnView::new(Some(selection.clone()));
    view.set_reorderable(false);
    view.set_show_column_separators(true);
    view.add_css_class("data-table");
    // the filter box and its count, between the torrent's details and the list
    let filter = gtk::SearchEntry::new();
    crate::app::fit_cue(&filter, tr!(FilesFilterCue));
    // every keystroke filters, as the Files tab does
    filter.set_search_delay(0);
    let count = gtk::Label::new(None);
    count.add_css_class("dim-label");
    count.set_visible(false);
    let filter_bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    filter_bar.append(&filter);
    filter_bar.append(&count);
    // the files Preferences leave out start unchecked (D74), and those the fake download check
    // flags when the rest is worth having (D93)
    let mut warning = if setup.fake_check { fake_hold::add_warning(ti, &setup.exclude) } else { None };
    // A draft already has its file choices. Don't change them or tell the user we did.
    if let Some(w) = warning.as_mut().filter(|_| draft.is_some()) {
        w.unchecked.clear();
    }
    let mut tree = FileTree::for_add(ti, &setup);
    if let Some(w) = warning.as_ref().filter(|w| !w.unchecked.is_empty()) {
        let mut mask = vec![false; tree.num_files()];
        for &i in &w.unchecked {
            if let Some(m) = mask.get_mut(i) {
                *m = true;
            }
        }
        tree.uncheck(&mask);
    }
    let banner = warning.as_ref().map(warning_banner);
    let ok = gtk::Button::with_label(if draft.is_some() { tr!(BatchSave) } else { tr!(BtnOk) });
    let d = Rc::new(Dialog {
        tree: RefCell::new(tree),
        model,
        view: view.downgrade(),
        cols: file_columns(),
        selection,
        bound: RefCell::default(),
        drawing: Cell::new(false),
        save: save.clone(),
        size,
        count,
        typeahead: RefCell::default(),
        warning: warning.filter(|_| draft.is_none()),
        ok: ok.clone(),
        done: RefCell::new(Some(Box::new(done))),
    });
    d.setup_files(&view);
    let files =
        gtk::ScrolledWindow::builder().child(&view).hexpand(true).vexpand(true).has_frame(true).build();
    let all = gtk::Button::with_mnemonic(&gtk_mnemonic(tr!(MenuSelectAll)));
    let none = gtk::Button::with_mnemonic(&gtk_mnemonic(tr!(MenuSelectNone)));
    let select = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    select.append(&all);
    select.append(&none);
    // Expand All / Collapse All for the folders (issue #22), to the right of the check buttons
    let expand_all = gtk::Button::with_label(tr!(AddExpandAll));
    let collapse_all = gtk::Button::with_label(tr!(AddCollapseAll));
    expand_all.set_margin_start(12);
    select.append(&expand_all);
    select.append(&collapse_all);
    let contents = gtk::Box::new(gtk::Orientation::Vertical, 8);
    if let Some(banner) = &banner {
        contents.append(banner);
    }
    contents.append(&info);
    contents.append(&filter_bar);
    contents.append(&files);
    contents.append(&select);
    let right = framed(tr!(AddContents), &contents, None);
    right.set_hexpand(true);

    let columns = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    columns.set_vexpand(true);
    columns.append(&left);
    columns.append(&right);

    ok.add_css_class("suggested-action");
    let cancel = gtk::Button::with_label(tr!(BtnCancel));
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    buttons.set_halign(gtk::Align::End);
    buttons.append(&ok);
    buttons.append(&cancel);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
    body.set_margin_top(12);
    body.set_margin_bottom(12);
    body.set_margin_start(12);
    body.set_margin_end(12);
    body.append(&columns);
    body.append(&buttons);
    window.set_child(Some(&body));
    window.set_default_widget(Some(&ok));
    let keys = gtk::ShortcutController::new();
    keys.add_shortcut(gtk::Shortcut::new(
        gtk::ShortcutTrigger::parse_string("Escape"),
        Some(gtk::NamedAction::new("window.close")),
    ));
    window.add_controller(keys);

    // the file list's menu: priorities, check and uncheck for the selected rows
    let group = gio::SimpleActionGroup::new();
    for (i, &(_, prio)) in PRIORITIES.iter().enumerate() {
        let a = gio::SimpleAction::new(&format!("prio-{i}"), None);
        let w = Rc::downgrade(&d);
        a.connect_activate(move |_, _| {
            if let Some(d) = w.upgrade() {
                let rows = d.selected();
                d.tree.borrow_mut().set_priority(&rows, prio);
                d.changed();
            }
        });
        group.add_action(&a);
    }
    for (name, open) in [("expand-all", true), ("collapse-all", false)] {
        let a = gio::SimpleAction::new(name, None);
        let w = Rc::downgrade(&d);
        a.connect_activate(move |_, _| {
            if let Some(d) = w.upgrade() {
                d.expand_all(open);
            }
        });
        group.add_action(&a);
    }
    for (name, on) in [("check", true), ("uncheck", false)] {
        let a = gio::SimpleAction::new(name, None);
        let w = Rc::downgrade(&d);
        a.connect_activate(move |_, _| {
            if let Some(d) = w.upgrade() {
                let rows = d.selected();
                d.tree.borrow_mut().set_checks(&rows, on);
                d.changed();
            }
        });
        group.add_action(&a);
    }
    window.insert_action_group("add", Some(&group));

    // folders open and close; Space checks
    view.connect_activate({
        let w = Rc::downgrade(&d);
        move |_, position| {
            if let Some(d) = w.upgrade() {
                d.expand(position as usize, None);
            }
        }
    });
    let key = gtk::EventControllerKey::new();
    key.set_propagation_phase(gtk::PropagationPhase::Capture);
    key.connect_key_pressed({
        let w = Rc::downgrade(&d);
        let (view_ref, filter_ref) = (view.downgrade(), filter.downgrade());
        move |_, key, _, state| {
            use gtk::gdk::{Key, ModifierType};
            let Some(d) = w.upgrade() else { return glib::Propagation::Proceed };
            let rows = d.selected();
            let commands = ModifierType::CONTROL_MASK
                | ModifierType::ALT_MASK
                | ModifierType::SUPER_MASK
                | ModifierType::META_MASK;
            if state.contains(ModifierType::CONTROL_MASK) && matches!(key, Key::f | Key::F) {
                if let Some(f) = filter_ref.upgrade() {
                    f.grab_focus();
                }
                return glib::Propagation::Stop;
            }
            // type-ahead: printable characters jump to the next row starting with the letters
            // typed; not Space (it checks) nor + and - (they open and close folders)
            let typed = key.to_unicode().filter(|&c| !matches!(c, ' ' | '+' | '-') && !c.is_control());
            if let (Some(c), false) = (typed, state.intersects(commands)) {
                let found = {
                    let mut ta = d.typeahead.borrow_mut();
                    let (prefix, from) = ta.push(c, Instant::now(), rows.first().copied());
                    d.tree.borrow().find_row(prefix, from)
                };
                if let (Some(pos), Some(view)) = (found, view_ref.upgrade()) {
                    view.scroll_to(
                        pos as u32,
                        None,
                        gtk::ListScrollFlags::FOCUS | gtk::ListScrollFlags::SELECT,
                        None,
                    );
                }
                return glib::Propagation::Stop;
            }
            let Some(&row) = rows.first() else { return glib::Propagation::Proceed };
            if key == Key::space {
                d.tree.borrow_mut().toggle_checks(&rows);
                d.changed();
            } else if matches!(key, Key::Right | Key::plus | Key::KP_Add) {
                d.expand(row, Some(true));
            } else if matches!(key, Key::Left | Key::minus | Key::KP_Subtract) {
                if !d.expand(row, Some(false)) && key == Key::Left {
                    // a file or a closed folder: to the folder holding it
                    let parent = d.tree.borrow().parent_row(row);
                    if let Some(p) = parent {
                        d.selection.select_item(p as u32, true);
                    }
                }
            } else {
                return glib::Propagation::Proceed;
            }
            glib::Propagation::Stop
        }
    });
    view.add_controller(key);

    // the filter: every keystroke narrows the list
    filter.connect_search_changed({
        let w = Rc::downgrade(&d);
        move |e| {
            if let Some(d) = w.upgrade() {
                d.set_filter(&e.text());
            }
        }
    });
    // Escape (the entry's own key, before the window's): empties the box, or closes the dialog
    // when it is already empty
    filter.connect_stop_search({
        let (w, window) = (Rc::downgrade(&d), window.downgrade());
        move |e| {
            if !e.text().is_empty() {
                e.set_text("");
                if let Some(d) = w.upgrade() {
                    d.set_filter("");
                }
            } else if let Some(window) = window.upgrade() {
                window.close();
            }
        }
    });
    // Enter: to the list, on its selected row (or the first)
    filter.connect_activate({
        let (w, view) = (Rc::downgrade(&d), view.downgrade());
        move |_| {
            let (Some(d), Some(view)) = (w.upgrade(), view.upgrade()) else { return };
            let row = d.selected().first().copied();
            if row.is_none() && d.tree.borrow().is_empty() {
                view.grab_focus();
                return;
            }
            let flags = if row.is_some() {
                gtk::ListScrollFlags::FOCUS
            } else {
                gtk::ListScrollFlags::FOCUS | gtk::ListScrollFlags::SELECT
            };
            view.scroll_to(row.unwrap_or(0) as u32, None, flags, None);
        }
    });

    all.connect_clicked({
        let w = Rc::downgrade(&d);
        move |_| {
            if let Some(d) = w.upgrade() {
                d.tree.borrow_mut().set_all(true);
                d.changed();
            }
        }
    });
    for (button, open) in [(&expand_all, true), (&collapse_all, false)] {
        let w = Rc::downgrade(&d);
        button.connect_clicked(move |_| {
            if let Some(d) = w.upgrade() {
                d.expand_all(open);
            }
        });
    }
    none.connect_clicked({
        let w = Rc::downgrade(&d);
        move |_| {
            if let Some(d) = w.upgrade() {
                d.tree.borrow_mut().set_all(false);
                d.changed();
            }
        }
    });
    save.connect_changed({
        let w = Rc::downgrade(&d);
        move |_| {
            if let Some(d) = w.upgrade() {
                d.update_size();
            }
        }
    });
    cancel.connect_clicked({
        let window = window.downgrade();
        move |_| {
            if let Some(w) = window.upgrade() {
                w.close();
            }
        }
    });
    ok.connect_clicked({
        let w = Rc::downgrade(&d);
        let window = window.downgrade();
        let (name, skip, start, top, label) =
            (name.downgrade(), skip.downgrade(), start.downgrade(), top.downgrade(), label.downgrade());
        let (sequential, first_last) = (sequential.downgrade(), first_last.downgrade());
        let editing = draft.is_some();
        let (torrent_name, in_session) = (ti.name().to_owned(), setup.in_session);
        move |_| {
            let (Some(d), Some(window)) = (w.upgrade(), window.upgrade()) else { return };
            let (Some(name), Some(skip), Some(start), Some(top), Some(label)) =
                (name.upgrade(), skip.upgrade(), start.upgrade(), top.upgrade(), label.upgrade())
            else {
                return;
            };
            let folder =
                if editing { add::draft_folder(&d.save.text()) } else { add::save_folder(&d.save.text()) };
            let save_path = match folder {
                Ok(dir) => dir,
                Err(e) => {
                    gtk::AlertDialog::builder().message(e).modal(true).build().show(Some(&window));
                    d.save.grab_focus();
                    return;
                }
            };
            let new_name = name.text().trim().to_owned();
            let choice = AddChoice {
                save_path,
                name: (!new_name.is_empty() && new_name != torrent_name).then_some(new_name),
                file_priorities: d.tree.borrow().file_priorities(),
                start: start.is_active(),
                skip_hash_check: !in_session && skip.is_active(),
                top_of_queue: top.is_active(),
                label: label.text().trim().to_owned(),
                sequential: sequential.upgrade().is_some_and(|b| b.is_active()),
                first_last: first_last.upgrade().is_some_and(|b| b.is_active()),
            };
            let done = d.done.borrow_mut().take();
            window.close();
            if let Some(done) = done {
                done(Some(choice));
            }
        }
    });
    // Cancel, Escape and the title bar's close all end here; the handler keeps the shared
    // state until the window goes
    window.connect_close_request({
        let d = d.clone();
        move |_| {
            let done = d.done.borrow_mut().take();
            if let Some(done) = done {
                done(None);
            }
            glib::Propagation::Proceed
        }
    });

    d.update_size();
    (window, ok)
}

fn file_columns() -> Rc<Vec<gtk::ColumnViewColumn>> {
    let mut cols = Vec::new();
    for (column, title, width) in [(0, tr!(ColName), 200), (1, tr!(ColSize), 90), (2, tr!(ColPriority), 100)]
    {
        let col = gtk::ColumnViewColumn::new(Some(title), None::<gtk::ListItemFactory>);
        col.set_resizable(true);
        col.set_fixed_width(width);
        col.set_expand(column == 0);
        cols.push(col);
    }
    Rc::new(cols)
}

impl Dialog {
    fn setup_files(self: &Rc<Self>, view: &gtk::ColumnView) {
        let menu = files_menu();
        for (i, col) in self.cols.iter().enumerate() {
            col.set_factory(Some(&factory(self, i, view, &menu)));
            view.append_column(col);
        }
        let w = Rc::downgrade(self);
        table::connect_sort(view, &self.cols, None, move |header| {
            let Some(d) = w.upgrade() else { return };
            let Some(view) = d.view.upgrade() else { return };
            let Some((col, _)) = header else { return };
            // Setting our own arrow also signals. Only a new header is a click.
            if header == d.tree.borrow().add_sort() {
                return;
            }
            d.reorder(|tree| {
                tree.toggle_add_sort(col);
                true
            });
            let sort = d.tree.borrow().add_sort();
            table::show_sort(&view, &d.cols, sort);
            d.redraw();
        });
        self.model.set_len(self.tree.borrow().len());
    }

    /// Keep selected rows and keyboard focus on the same nodes, even after an edit moves
    /// a folder. A sort only changes positions, so no rows need to be spliced in or out.
    fn reorder(&self, sort: impl FnOnce(&mut FileTree) -> bool) {
        let Some(view) = self.view.upgrade() else { return };
        let focused = view.root().and_then(|root| root.focus()).and_then(|focus| {
            self.bound.borrow().iter().find_map(|b| {
                let item = b.item.upgrade()?;
                let child = item.child()?;
                (child == focus || child.is_ancestor(&focus) || focus.is_ancestor(&child))
                    .then_some(item.position() as usize)
            })
        });
        let mut tree = self.tree.borrow_mut();
        let mut nodes: Vec<_> = self.selected().into_iter().filter_map(|row| tree.row_node(row)).collect();
        let focus = focused.and_then(|row| tree.row_node(row));
        nodes.extend(focus);
        if !sort(&mut tree) || nodes.is_empty() {
            return;
        }
        let mut rows = tree.rows_of_nodes(&nodes);
        drop(tree);
        let show = if focus.is_some() { rows.pop() } else { rows.first().copied() };
        table::select_rows(&self.selection, &rows);
        if let Some(row) = show.filter(|_| view.is_mapped()) {
            let flags =
                if focus.is_some() { gtk::ListScrollFlags::FOCUS } else { gtk::ListScrollFlags::NONE };
            view.scroll_to(row as u32, None, flags, None);
        }
    }

    /// The selected rows, ascending.
    fn selected(&self) -> Vec<usize> {
        let set = self.selection.selection();
        (0..set.size() as u32).map(|i| set.nth(i) as usize).collect()
    }

    /// After check or priority changes: the cells and the size.
    fn changed(&self) {
        if matches!(self.tree.borrow().add_sort(), Some((2, _))) {
            self.reorder(FileTree::resort_add_priority);
        }
        self.redraw();
        self.update_size();
    }

    /// The filter box's text changed: the list is rebuilt from the matching rows (with nothing
    /// selected) and the count beside the box follows.
    fn set_filter(&self, text: &str) {
        let (changed, len) = {
            let mut tree = self.tree.borrow_mut();
            (tree.set_filter(text), tree.len())
        };
        if changed {
            self.typeahead.borrow_mut().reset();
            self.selection.unselect_all();
            // every row may be a different one: replace them all
            self.model.splice(0, self.model.n_items() as usize, len);
            self.redraw();
        }
        let tree = self.tree.borrow();
        let on = tree.filter().is_on();
        if on {
            set_text(
                &self.count,
                &tr!(
                    FilesFilterCount,
                    shown = fmt::count(tree.shown_files()),
                    total = fmt::count(tree.num_files())
                ),
            );
        }
        self.count.set_visible(on);
    }

    /// Opens (`Some(true)`), closes (`Some(false)`) or toggles the folder in `row`; the rows
    /// below it come and go and the folder's row stays selected. False for files and folders
    /// already that way.
    fn expand(&self, row: usize, to: Option<bool>) -> bool {
        let (old, changed, new) = {
            let mut tree = self.tree.borrow_mut();
            let old = tree.len();
            let changed = tree.set_expanded(row, to);
            (old, changed, tree.len())
        };
        if !changed {
            return false;
        }
        if new > old {
            self.model.splice(row + 1, 0, new - old);
        } else {
            self.model.splice(row + 1, old - new, 0);
        }
        self.selection.select_item(row as u32, true);
        self.redraw();
        true
    }

    /// Expand All (`true`) or Collapse All: every folder opens or closes, the rows are replaced
    /// and the first one is selected. Nothing changes while the filter is on (its folders stay
    /// open); the state is kept for after it.
    fn expand_all(&self, open: bool) {
        let (changed, new) = {
            let mut tree = self.tree.borrow_mut();
            (tree.set_all_expanded(open), tree.len())
        };
        if !changed {
            return;
        }
        self.typeahead.borrow_mut().reset();
        self.selection.unselect_all();
        self.model.splice(0, self.model.n_items() as usize, new);
        self.redraw();
    }

    /// Draws every cell on screen from the tree.
    fn redraw(&self) {
        let cells: Vec<(u32, Rc<Widgets>)> = self
            .bound
            .borrow()
            .iter()
            .filter_map(|b| b.item.upgrade().map(|i| (i.position(), b.widgets.clone())))
            .collect();
        for (position, widgets) in cells {
            self.draw(position, &widgets);
        }
    }

    fn draw(&self, position: u32, widgets: &Widgets) {
        if position == gtk::INVALID_LIST_POSITION {
            return;
        }
        let tree = self.tree.borrow();
        let Some(row) = tree.row(position as usize) else { return };
        self.drawing.set(true);
        match widgets {
            Widgets::Name(c) => {
                c.expander.set_margin_start(i32::from(row.depth) * 16);
                c.expander.set_opacity(if row.folder.is_some() { 1.0 } else { 0.0 });
                c.expander.set_can_target(row.folder.is_some());
                c.expander.set_focusable(row.folder.is_some());
                c.expander.update_state(&[
                    gtk::accessible::State::Hidden(row.folder.is_none()),
                    gtk::accessible::State::Expanded(row.folder),
                ]);
                c.expander.update_property(&[gtk::accessible::Property::Label(row.name)]);
                c.check.update_property(&[gtk::accessible::Property::Label(row.name)]);
                c.expander.set_icon_name(match row.folder {
                    Some(true) => "pan-down-symbolic",
                    _ if lang::right_to_left() => "pan-start-symbolic",
                    _ => "pan-end-symbolic",
                });
                c.check.set_inconsistent(row.check == Check::Mixed);
                c.check.set_active(row.check == Check::On);
                c.icon.set_from_gicon(&crate::icons::file_icon(row.name, row.folder));
                set_text(&c.label, row.name);
            }
            Widgets::Size(l) => set_text(l, &fmt::size(row.size)),
            Widgets::Priority(l) => set_text(l, row.priority.map_or(tr!(AddMixed), priority_text)),
        }
        self.drawing.set(false);
    }

    /// "Size: 1.20 GB of 3.40 GB selected (disk space: 120 GB free)".
    fn update_size(&self) {
        let (sel, all) = self.tree.borrow().sizes();
        let mut text = add::size_text(sel, all);
        if let Some(free) = free_space(&self.save.text()) {
            text.push(' ');
            text.push_str(&tr!(AddDiskSpace, free = fmt::size(free)));
        }
        set_text(&self.size, &text);
        // OK downloads a file the fake download check flagged: it says so (D93)
        if let Some(w) = &self.warning {
            let anyway = w.downloads_flagged(&self.tree.borrow().file_priorities());
            let text = if anyway { tr!(FcDownloadAnyway) } else { tr!(BtnOk) };
            if self.ok.label().as_deref() != Some(text) {
                self.ok.set_label(text);
            }
        }
    }

    /// A click on a row's check box.
    fn toggle(&self, row: usize) {
        if self.drawing.get() {
            return;
        }
        self.tree.borrow_mut().toggle_checks(&[row]);
        self.changed();
    }
}

/// The cells of one column; `menu` opens on a right click.
fn factory(
    d: &Rc<Dialog>,
    column: usize,
    view: &gtk::ColumnView,
    menu: &gio::Menu,
) -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    let (w, view, menu) = (Rc::downgrade(d), view.downgrade(), menu.clone());
    factory.connect_setup(move |_, obj| {
        let Some(item) = obj.downcast_ref::<gtk::ListItem>() else { return };
        let (root, widgets): (gtk::Widget, Widgets) = match column {
            0 => {
                let expander = gtk::Button::from_icon_name("pan-end-symbolic");
                expander.add_css_class("flat");
                expander.set_focus_on_click(false);
                expander.set_valign(gtk::Align::Center);
                let check = gtk::CheckButton::new();
                check.set_focus_on_click(false);
                let icon = gtk::Image::new();
                let label = gtk::Label::new(None);
                label.set_xalign(0.0);
                label.set_ellipsize(gtk::pango::EllipsizeMode::End);
                label.set_single_line_mode(true);
                label.set_hexpand(true);
                let b = gtk::Box::new(gtk::Orientation::Horizontal, 4);
                for part in [
                    expander.upcast_ref::<gtk::Widget>(),
                    check.upcast_ref(),
                    icon.upcast_ref(),
                    label.upcast_ref(),
                ] {
                    b.append(part);
                }
                let item_ref = item.downgrade();
                expander.connect_clicked({
                    let (w, item_ref) = (w.clone(), item_ref.clone());
                    move |_| {
                        if let (Some(d), Some(item)) = (w.upgrade(), item_ref.upgrade()) {
                            d.expand(item.position() as usize, None);
                        }
                    }
                });
                check.connect_toggled({
                    let w = w.clone();
                    move |_| {
                        if let (Some(d), Some(item)) = (w.upgrade(), item_ref.upgrade()) {
                            d.toggle(item.position() as usize);
                        }
                    }
                });
                (b.upcast(), Widgets::Name(NameCell { expander, check, icon, label }))
            }
            _ => {
                let label = gtk::Label::new(None);
                label.set_xalign(if column == 1 { 1.0 } else { 0.0 });
                label.set_ellipsize(gtk::pango::EllipsizeMode::End);
                label.set_single_line_mode(true);
                (
                    label.clone().upcast(),
                    if column == 1 { Widgets::Size(label) } else { Widgets::Priority(label) },
                )
            }
        };
        // a right click selects the row first (unless it is part of the selection)
        let click = gtk::GestureClick::new();
        click.set_button(3);
        let (dialog, item_ref, view, menu) = (w.clone(), item.downgrade(), view.clone(), menu.clone());
        click.connect_pressed(move |g, _, x, y| {
            let (Some(d), Some(item), Some(view)) = (dialog.upgrade(), item_ref.upgrade(), view.upgrade())
            else {
                return;
            };
            let pos = item.position();
            if pos != gtk::INVALID_LIST_POSITION && !d.selection.is_selected(pos) {
                d.selection.select_item(pos, true);
            }
            if let Some(widget) = g.widget() {
                crate::app::popup_menu(&menu, view.upcast_ref(), &widget, x, y);
            }
        });
        root.add_controller(click);
        item.set_child(Some(&root));
        if let Some(d) = w.upgrade() {
            d.bound.borrow_mut().push(Bound { item: item.downgrade(), widgets: Rc::new(widgets) });
        }
    });
    let w = Rc::downgrade(d);
    factory.connect_bind(move |_, obj| {
        let (Some(d), Some(item)) = (w.upgrade(), obj.downcast_ref::<gtk::ListItem>()) else { return };
        let widgets = d
            .bound
            .borrow()
            .iter()
            .find(|b| b.item.upgrade().as_ref() == Some(item))
            .map(|b| b.widgets.clone());
        if let Some(widgets) = widgets {
            d.draw(item.position(), &widgets);
        }
    });
    let w = Rc::downgrade(d);
    factory.connect_teardown(move |_, obj| {
        let (Some(d), Some(item)) = (w.upgrade(), obj.downcast_ref::<gtk::ListItem>()) else { return };
        d.bound.borrow_mut().retain(|b| b.item.upgrade().is_some_and(|i| &i != item));
    });
    factory
}

/// The file list's right-click menu.
fn files_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    let prios = gio::Menu::new();
    for (i, (text, _)) in PRIORITIES.iter().enumerate() {
        prios.append(Some(&gtk_mnemonic(lang::text(*text))), Some(&format!("add.prio-{i}")));
    }
    menu.append_section(None, &prios);
    let checks = gio::Menu::new();
    checks.append(Some(&gtk_mnemonic(tr!(MenuCheck))), Some("add.check"));
    checks.append(Some(&gtk_mnemonic(tr!(MenuUncheck))), Some("add.uncheck"));
    menu.append_section(None, &checks);
    let folders = gio::Menu::new();
    folders.append(Some(tr!(AddExpandAll)), Some("add.expand-all"));
    folders.append(Some(tr!(AddCollapseAll)), Some("add.collapse-all"));
    menu.append_section(None, &folders);
    menu
}

/// A group box: `title` (its `&` mnemonic focusing `target`) over `child`.
fn framed(title: &str, child: &impl IsA<gtk::Widget>, target: Option<&gtk::Entry>) -> gtk::Frame {
    let caption = gtk::Label::with_mnemonic(&gtk_mnemonic(title));
    if let Some(t) = target {
        caption.set_mnemonic_widget(Some(t));
    }
    let frame = gtk::Frame::new(None);
    frame.set_label_widget(Some(&caption));
    let inner = gtk::Box::new(gtk::Orientation::Vertical, 0);
    inner.set_margin_top(6);
    inner.set_margin_bottom(8);
    inner.set_margin_start(8);
    inner.set_margin_end(8);
    inner.append(child);
    frame.set_child(Some(&inner));
    frame
}

/// Shared by the single-torrent editor and the batch defaults.
pub(crate) fn save_entry(window: &gtk::Window, dirs: &[String]) -> (gtk::Box, gtk::Entry) {
    let (save_row, save) = entry_with_choices(dirs, tr!(AddSaveIn));
    save.set_text(dirs.first().map_or("", String::as_str));
    save.set_hexpand(true);
    let browse = gtk::Button::with_label("...");
    // a folder on this computer means nothing to a remote server: the path is typed
    browse.set_sensitive(!crate::remote::is_remote());
    save_row.append(&browse);
    browse.connect_clicked({
        let (window, save) = (window.downgrade(), save.downgrade());
        move |_| {
            let (Some(window), Some(save)) = (window.upgrade(), save.upgrade()) else { return };
            let picker = gtk::FileDialog::builder().title(tr!(AddPickFolder)).modal(true).build();
            let current = save.text();
            if Path::new(current.trim()).is_dir() {
                picker.set_initial_folder(Some(&gio::File::for_path(current.trim())));
            }
            picker.select_folder(Some(&window), None::<&gio::Cancellable>, move |r| {
                if let Some(path) = r.ok().and_then(|f| f.path()) {
                    save.set_text(&path.to_string_lossy());
                }
            });
        }
    });
    (save_row, save)
}

/// An entry with a drop-down of `choices` beside it (none when there are none).
pub(crate) fn entry_with_choices(choices: &[String], name: &str) -> (gtk::Box, gtk::Entry) {
    let entry = gtk::Entry::new();
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.add_css_class("linked");
    row.append(&entry);
    if choices.is_empty() {
        return (row, entry);
    }
    let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let popover = gtk::Popover::new();
    popover.set_child(Some(&list));
    for c in choices {
        let b = gtk::Button::with_label(c);
        b.add_css_class("flat");
        if let Some(l) = b.child().and_downcast::<gtk::Label>() {
            l.set_xalign(0.0);
        }
        let (entry, popover, c) = (entry.downgrade(), popover.downgrade(), c.clone());
        b.connect_clicked(move |_| {
            if let Some(e) = entry.upgrade() {
                e.set_text(&c);
            }
            if let Some(p) = popover.upgrade() {
                p.popdown();
            }
        });
        list.append(&b);
    }
    let more = gtk::MenuButton::new();
    more.set_tooltip_text(Some(&lang::plain(name)));
    more.set_popover(Some(&popover));
    row.append(&more);
    (row, entry)
}

/// The fake download check's warning over the contents (D93): a warning symbol, the line that
/// says the torrent looks suspicious and the reasons in short.
fn warning_banner(w: &fake_hold::AddWarning) -> gtk::Box {
    let icon = gtk::Image::from_icon_name("dialog-warning-symbolic");
    icon.add_css_class("warning");
    icon.set_valign(gtk::Align::Start);
    let intro = gtk::Label::new(Some(w.intro()));
    intro.add_css_class("heading");
    let reasons = gtk::Label::new(Some(&w.verdict.summary()));
    for l in [&intro, &reasons] {
        l.set_xalign(0.0);
        l.set_wrap(true);
        l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        l.set_selectable(true);
        l.set_can_focus(false);
    }
    let texts = gtk::Box::new(gtk::Orientation::Vertical, 2);
    texts.set_hexpand(true);
    texts.append(&intro);
    texts.append(&reasons);
    let banner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    banner.append(&icon);
    banner.append(&texts);
    banner
}

/// A value of the Torrent Contents box: selectable, ellipsized.
fn value_label(text: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.set_xalign(0.0);
    l.set_hexpand(true);
    l.set_selectable(true);
    l.set_ellipsize(gtk::pango::EllipsizeMode::End);
    l.set_single_line_mode(true);
    l
}

fn set_text(l: &gtk::Label, text: &str) {
    if l.text() != text {
        l.set_text(text);
    }
}

/// Free bytes on the file system of `dir` (or of its nearest existing parent).
fn free_space(dir: &str) -> Option<u64> {
    // The remote path belongs to the server, even when it also exists locally.
    if crate::remote::is_remote() {
        return None;
    }
    let dir = Path::new(dir.trim().trim_matches('"').trim());
    let p = dir.ancestors().find(|p| p.is_dir())?;
    // An ejected drive may leave an empty mount directory, or just its parent.
    // Under the usual mount roots, don't quote space on / or /run in its place.
    // New folders on a mounted drive still use the nearest existing parent.
    if let Some(root) = ["/media", "/run/media", "/mnt"].into_iter().find(|root| dir.starts_with(root)) {
        let mount = gio::UnixMountEntry::for_file_path(p).0?;
        let empty = p.read_dir().map_or(true, |mut d| d.next().is_none());
        if !mount.mount_path().starts_with(root) && missing_drive(root, p, empty) {
            return None;
        }
    }
    let free = gio::FILE_ATTRIBUTE_FILESYSTEM_FREE;
    let info = gio::File::for_path(p).query_filesystem_info(free, None::<&gio::Cancellable>).ok()?;
    info.has_attribute(free).then(|| info.attribute_uint64(free))
}

/// Whether `p`, the nearest existing folder under the mount `root` and not itself on a
/// filesystem mounted there, stands in for a drive that is gone: the folder a drive would be
/// mounted on (`/mnt/<label>`, `/media/<user>/<label>`) or above it, or an empty folder left
/// behind by one. A folder with files in it, such as `/mnt/data` on the root filesystem, is
/// an ordinary folder.
fn missing_drive(root: &str, p: &Path, empty: bool) -> bool {
    let depth = p.strip_prefix(root).map_or(0, |r| r.components().count());
    let mount_depth = if root == "/mnt" { 1 } else { 2 };
    depth < mount_depth || empty
}

#[cfg(test)]
mod tests {
    use super::*;

    // GTK must run on one thread even when cargo test runs the suite in parallel.
    fn on_display(test: fn()) {
        if std::env::var_os("DISPLAY").is_some() || std::env::var_os("WAYLAND_DISPLAY").is_some() {
            gtk::test_synced(test);
        }
    }

    #[test]
    fn draft_save_preserves_the_choice_without_creating_the_folder() {
        on_display(|| {
            use rookparcel_core::DownloadPriority;
            use rookparcel_frontend::{options::GuiOptions, prefs::Prefs};

            let ti = TorrentInfo::from_bytes(
                b"d4:infod6:lengthi5e4:name5:a.iso12:piece lengthi16384e6:pieces20:aaaaaaaaaaaaaaaaaaaaee",
            )
            .unwrap();
            let dir = std::env::temp_dir().join(format!("rookparcel-draft-{}", std::process::id()));
            assert!(!dir.exists());
            let prefs = Prefs::default();
            let mut setup = Setup::new(&GuiOptions::load(&prefs, "/dl"), &prefs, vec![]);
            let draft = AddChoice {
                save_path: dir.to_string_lossy().into_owned(),
                name: Some("new.iso".to_owned()),
                file_priorities: vec![DownloadPriority::TOP],
                start: false,
                skip_hash_check: true,
                top_of_queue: true,
                label: "New label".to_owned(),
                sequential: true,
                first_last: true,
            };
            setup.draft = Some(Box::new(draft.clone()));
            let saved = Rc::new(RefCell::new(None));
            let out = saved.clone();
            let parent = gtk::Window::new();
            let (window, ok) = build(&parent, &ti, setup, move |choice| *out.borrow_mut() = choice);
            assert_eq!(ok.label().as_deref(), Some(tr!(BatchSave)));
            ok.emit_clicked();
            assert_eq!(saved.take(), Some(draft));
            assert!(!dir.exists());
            window.destroy();
            parent.destroy();
        });
    }

    #[test]
    fn headers_reorder_the_add_tree_and_keep_the_selected_file() {
        on_display(check_headers);
    }

    fn check_headers() {
        let tree = FileTree::new([
            (vec!["part10".into()], 10, false),
            (vec!["part1".into()], 30, false),
            (vec!["part2".into()], 20, false),
        ]);
        let model = CountModel::default();
        let selection = gtk::MultiSelection::new(Some(model.clone()));
        let view = gtk::ColumnView::new(Some(selection.clone()));
        let d = Rc::new(Dialog {
            tree: RefCell::new(tree),
            model,
            view: view.downgrade(),
            cols: file_columns(),
            selection,
            bound: RefCell::default(),
            drawing: Cell::new(false),
            save: gtk::Entry::new(),
            size: gtk::Label::new(None),
            count: gtk::Label::new(None),
            typeahead: RefCell::default(),
            warning: None,
            ok: gtk::Button::new(),
            done: RefCell::default(),
        });
        d.setup_files(&view);
        d.selection.select_item(0, true);
        let check = |order: [usize; 3], sort| {
            let tree = d.tree.borrow();
            assert_eq!(order.map(Some), [0, 1, 2].map(|i| tree.row(i).unwrap().file));
            assert_eq!(d.selected(), [order.iter().position(|&i| i == 0).unwrap()]);
            assert_eq!(tree.add_sort(), sort);
            let arrow = view.sorter().and_downcast::<gtk::ColumnViewSorter>().unwrap();
            assert_eq!(arrow.primary_sort_column(), sort.map(|(i, _)| d.cols[i].clone()));
            if let Some((_, desc)) = sort {
                assert_eq!(arrow.primary_sort_order() == gtk::SortType::Descending, desc);
            }
        };
        use gtk::SortType::{Ascending, Descending};
        view.sort_by_column(Some(&d.cols[0]), Ascending);
        check([1, 2, 0], Some((0, false)));
        view.sort_by_column(Some(&d.cols[0]), Descending);
        check([0, 2, 1], Some((0, true)));
        view.sort_by_column(Some(&d.cols[0]), Ascending);
        check([0, 1, 2], None);
        view.sort_by_column(Some(&d.cols[1]), Ascending);
        check([0, 2, 1], Some((1, false)));
        view.sort_by_column(Some(&d.cols[2]), Ascending);
        check([0, 1, 2], Some((2, true)));
        d.toggle(0);
        check([1, 2, 0], Some((2, true)));
        assert_eq!(d.tree.borrow().row(2).unwrap().check, Check::Off);
    }

    #[test]
    fn plain_folders_under_mount_roots_keep_their_free_space() {
        let p = Path::new;
        assert!(missing_drive("/mnt", p("/mnt"), false));
        assert!(missing_drive("/mnt", p("/mnt/usb"), true));
        assert!(!missing_drive("/mnt", p("/mnt/data"), false));
        assert!(!missing_drive("/mnt", p("/mnt/data/Downloads"), false));
        assert!(missing_drive("/media", p("/media/user"), false));
        assert!(missing_drive("/media", p("/media/user/USB"), true));
        assert!(!missing_drive("/run/media", p("/run/media/user/data"), false));
    }

    #[test]
    fn missing_drives_do_not_report_the_parent_disk() {
        for root in ["/media", "/run/media", "/mnt"] {
            // Some installations mount a separate filesystem directly at /mnt.
            if gio::UnixMountEntry::for_mount_path(root).0.is_none() {
                let dir = format!("{root}/rookparcel-missing-test-volume/Downloads");
                assert_eq!(free_space(&dir), None, "{dir}");
            }
        }
        let dir = std::env::temp_dir().join("rookparcel-new-folder/subfolder");
        assert!(free_space(&dir.to_string_lossy()).is_some());
        assert_eq!(free_space(" "), None);
    }
}
