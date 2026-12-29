//! The detail tabs' tables (Trackers, Peers, Files, Logger and the Pieces list): a
//! `GtkColumnView` over [`CountModel`], a `GListModel` that is only a row count. Rows are
//! indices into the frontend's [`Detail`](rookparcel_frontend::detail::Detail); the cells
//! on screen are remembered and redrawn from it, as the torrent list does.
//!
//! A count that grows adds rows at the end and one that shrinks drops them there, so the
//! Logger keeps its scroll position while lines arrive.
//!
//! A column can have an image before its text ([`Table::with_icon`], [`CellImage`]): a state
//! icon, drawn as the torrent list's Name column draws its own (the Trackers tab's status
//! icon), or a country's flag (the Peers tab's address, D82).
//!
//! The first column can be a folder tree ([`Table::with_tree`], the Files tab, D62): indents,
//! expander arrows and folder or file icons, as the Add dialog draws its own. A folder that
//! opens or closes splices rows in or out under it ([`Table::spliced`]); the cells read their
//! row from the list item's position, so the rows that move need no new binding.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gio, glib};
use rookparcel_frontend::detail::ColumnDef;
use rookparcel_frontend::geoip::Country;
use rookparcel_frontend::icons::StateIcon;
use rookparcel_frontend::lang;

use crate::canvas::Canvas;

mod imp {
    use std::cell::Cell;

    use gtk::subclass::prelude::*;
    use gtk::{gio, glib, prelude::*};

    #[derive(Default)]
    pub struct CountModel {
        pub len: Cell<u32>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for CountModel {
        const NAME: &'static str = "RookparcelCountModel";
        type Type = super::CountModel;
        type Interfaces = (gio::ListModel,);
    }

    impl ObjectImpl for CountModel {}

    impl ListModelImpl for CountModel {
        fn item_type(&self) -> glib::Type {
            glib::BoxedAnyObject::static_type()
        }

        fn n_items(&self) -> u32 {
            self.len.get()
        }

        fn item(&self, position: u32) -> Option<glib::Object> {
            (position < self.len.get()).then(|| glib::BoxedAnyObject::new(position as usize).upcast())
        }
    }
}

glib::wrapper! {
    /// Rows `0..len`.
    pub struct CountModel(ObjectSubclass<imp::CountModel>) @implements gio::ListModel;
}

impl Default for CountModel {
    fn default() -> CountModel {
        glib::Object::new()
    }
}

impl CountModel {
    /// Returns whether the count changed.
    pub fn set_len(&self, len: usize) -> bool {
        let (old, new) = (self.imp().len.get(), len as u32);
        if old == new {
            return false;
        }
        self.imp().len.set(new);
        if new > old {
            self.items_changed(old, 0, new - old);
        } else {
            self.items_changed(new, old - new, 0);
        }
        true
    }

    /// `removed` rows at `at` replaced by `added` ones (a folder of a tree opened or closed).
    /// Rows after them move, so their cells must read their row from the list item's position.
    pub fn splice(&self, at: usize, removed: usize, added: usize) {
        let len = self.imp().len.get() as usize;
        self.imp().len.set((len - removed + added) as u32);
        self.items_changed(at as u32, removed as u32, added as u32);
    }
}

/// The text of a cell: (row, column).
pub type CellText = Rc<dyn Fn(usize, usize) -> String>;

/// Draws a drawn column's cell: the canvas, the snapshot, its size and the row.
pub type CellPaint = Rc<dyn Fn(&gtk::Widget, &gtk::Snapshot, f32, f32, usize)>;

/// Called for a right click on a row (after it was selected): the widget and where.
pub type ContextMenu = Rc<dyn Fn(&gtk::Widget, f64, f64)>;

/// What the icon column's cell shows before its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellImage {
    /// Nothing, and no room kept for it: the text starts at the cell's edge (the Peers tab
    /// while peer countries are off).
    Hidden,
    /// The room of an image, empty, so the texts line up.
    Blank,
    /// A state icon.
    State(StateIcon),
    /// A country's flag (D82).
    Flag(Country),
}

/// The image before a row's text in the icon column.
pub type CellIcon = Rc<dyn Fn(usize) -> CellImage>;

/// A row of a folder tree in the first column ([`Table::with_tree`]): its depth and
/// `Some(expanded)` for a folder, `None` for a file; `None` for a row of a plain list.
pub type CellTree = Rc<dyn Fn(usize) -> Option<(u16, Option<bool>)>>;

/// A click on the expander of the folder in a row.
pub type Expand = Rc<dyn Fn(usize)>;

/// Pixels a tree row's name moves right per level.
const INDENT: i32 = 16;

struct Bound {
    widget: glib::WeakRef<gtk::Widget>,
    /// The list item, whose position is the cell's row: rows after a folder that opened or
    /// closed move ([`CountModel::splice`]) without being bound again.
    item: glib::WeakRef<gtk::ListItem>,
    column: usize,
}

impl Bound {
    fn row(&self) -> Option<usize> {
        let pos = self.item.upgrade()?.position();
        (pos != gtk::INVALID_LIST_POSITION).then_some(pos as usize)
    }
}

/// What the cells of a table draw beyond their text.
#[derive(Clone, Default)]
struct Extras {
    icon: Option<(usize, CellIcon)>,
    tree: Option<CellTree>,
    mark: Option<CellMark>,
}

/// A row's mark in the first column ([`Table::with_tree`]): the tooltip of a row whose name gets
/// [`rookparcel_frontend::fake_hold::FILE_MARK`] before it (a file the fake download check's
/// reasons name, D93); `None` for the others.
pub type CellMark = Rc<dyn Fn(usize) -> Option<String>>;

pub struct Table {
    pub view: gtk::ColumnView,
    pub model: CountModel,
    pub selection: gtk::MultiSelection,
    bound: Rc<RefCell<Vec<Bound>>>,
    text: CellText,
    extras: Extras,
    /// The drawn column, which has no text to sort by.
    drawn: Option<usize>,
    /// The columns by index (the order of the `columns` given), wherever they are shown: a
    /// reorderable table's ([`Table::set_reorderable`]) can be dragged elsewhere.
    cols: Rc<Vec<gtk::ColumnViewColumn>>,
}

impl Table {
    /// `drawn` is a column drawn by `paint` instead of text.
    pub fn new(
        columns: &[ColumnDef],
        text: CellText,
        drawn: Option<(usize, CellPaint)>,
        menu: Option<ContextMenu>,
    ) -> Table {
        Table::with_icon(columns, text, drawn, menu, None)
    }

    /// As [`new`](Table::new), with column `icon.0` showing `icon.1`'s image before its text.
    pub fn with_icon(
        columns: &[ColumnDef],
        text: CellText,
        drawn: Option<(usize, CellPaint)>,
        menu: Option<ContextMenu>,
        icon: Option<(usize, CellIcon)>,
    ) -> Table {
        Table::build(columns, text, drawn, menu, Extras { icon, tree: None, mark: None }, None)
    }

    /// As [`new`](Table::new), with the first column drawn as a folder tree while `tree` gives
    /// its rows: the name indented by its depth after an expander arrow (folders only, which
    /// `expand` gets the clicks of) and the theme's folder or file icon. The text is the name.
    /// `drawn` is a column drawn by `paint` instead of text (the Files tab's piece bars, D84);
    /// `mark` marks rows in the first column ([`CellMark`]).
    pub fn with_tree(
        columns: &[ColumnDef],
        text: CellText,
        drawn: Option<(usize, CellPaint)>,
        menu: Option<ContextMenu>,
        tree: CellTree,
        expand: Expand,
        mark: CellMark,
    ) -> Table {
        let extras = Extras { icon: None, tree: Some(tree), mark: Some(mark) };
        Table::build(columns, text, drawn, menu, extras, Some(expand))
    }

    fn build(
        columns: &[ColumnDef],
        text: CellText,
        drawn: Option<(usize, CellPaint)>,
        menu: Option<ContextMenu>,
        extras: Extras,
        expand: Option<Expand>,
    ) -> Table {
        let model = CountModel::default();
        let selection = gtk::MultiSelection::new(Some(model.clone()));
        let view = gtk::ColumnView::new(Some(selection.clone()));
        view.set_reorderable(false);
        view.set_show_column_separators(true);
        view.add_css_class("data-table");
        let bound: Rc<RefCell<Vec<Bound>>> = Rc::default();
        let drawn_column = drawn.as_ref().map(|(c, _)| *c);
        let last = columns.len().saturating_sub(1);
        let mut cols = Vec::with_capacity(columns.len());
        for (column, &(title, width, right)) in columns.iter().enumerate() {
            let paint = drawn.as_ref().filter(|(c, _)| *c == column).map(|(_, p)| p.clone());
            let iconed = extras.icon.as_ref().is_some_and(|(c, _)| *c == column);
            let treed = extras.tree.is_some() && column == 0;
            let factory = gtk::SignalListItemFactory::new();
            {
                let (selection, menu, bound) = (selection.downgrade(), menu.clone(), bound.clone());
                let expand = expand.clone();
                factory.connect_setup(move |_, obj| {
                    let Some(item) = obj.downcast_ref::<gtk::ListItem>() else { return };
                    let widget: gtk::Widget = match &paint {
                        Some(paint) => {
                            let (paint, bound) = (paint.clone(), bound.clone());
                            let canvas = Canvas::new(move |w, s, width, height| {
                                let row = bound
                                    .borrow()
                                    .iter()
                                    .find(|b| b.widget.upgrade().as_ref() == Some(w))
                                    .and_then(Bound::row);
                                if let Some(row) = row {
                                    paint(w, s, width, height, row);
                                }
                            });
                            canvas.set_size_request(-1, 14);
                            canvas.upcast()
                        }
                        None => {
                            let label = gtk::Label::new(None);
                            label.set_xalign(if right { 1.0 } else { 0.0 });
                            label.set_ellipsize(gtk::pango::EllipsizeMode::End);
                            label.set_single_line_mode(true);
                            if treed {
                                tree_cell(item, &label, expand.clone()).upcast()
                            } else if iconed {
                                let named = gtk::Box::new(gtk::Orientation::Horizontal, 4);
                                let image = crate::icons::state_image();
                                // an empty image keeps its room ([`CellImage::Blank`])
                                image.set_size_request(crate::icons::STATE_PX, -1);
                                named.append(&image);
                                label.set_hexpand(true);
                                named.append(&label);
                                named.upcast()
                            } else {
                                label.upcast()
                            }
                        }
                    };
                    if let Some(menu) = &menu {
                        // a right click selects the row first (unless it is part of the selection)
                        let click = gtk::GestureClick::new();
                        click.set_button(3);
                        let (item_ref, selection, menu) = (item.downgrade(), selection.clone(), menu.clone());
                        click.connect_pressed(move |g, _, x, y| {
                            let (Some(item), Some(selection)) = (item_ref.upgrade(), selection.upgrade())
                            else {
                                return;
                            };
                            let pos = item.position();
                            if pos != gtk::INVALID_LIST_POSITION && !selection.is_selected(pos) {
                                selection.select_item(pos, true);
                            }
                            if let Some(w) = g.widget() {
                                menu(&w, x, y);
                            }
                        });
                        widget.add_controller(click);
                    }
                    item.set_child(Some(&widget));
                    item.connect_position_notify(stripe);
                });
            }
            {
                let (bound, text, extras) = (bound.clone(), text.clone(), extras.clone());
                factory.connect_bind(move |_, obj| {
                    let Some(item) = obj.downcast_ref::<gtk::ListItem>() else { return };
                    let Some(widget) = item.child() else { return };
                    let b = Bound { widget: widget.downgrade(), item: item.downgrade(), column };
                    let row = b.row();
                    bound.borrow_mut().push(b);
                    if let Some(row) = row {
                        draw(&widget, &text, &extras, row, column);
                    }
                    stripe(item);
                });
            }
            {
                let bound = bound.clone();
                factory.connect_unbind(move |_, obj| {
                    let Some(widget) = obj.downcast_ref::<gtk::ListItem>().and_then(|i| i.child()) else {
                        return;
                    };
                    bound.borrow_mut().retain(|b| b.widget.upgrade().is_some_and(|w| w != widget));
                });
            }
            let col = gtk::ColumnViewColumn::new(Some(lang::text(title)), Some(factory));
            col.set_resizable(true);
            col.set_fixed_width(width);
            // the last column takes the rest of the width
            col.set_expand(column == last);
            view.append_column(&col);
            cols.push(col);
        }
        Table { view, model, selection, bound, text, extras, drawn: drawn_column, cols: Rc::new(cols) }
    }

    /// Lets the headers be dragged into another order, starting from `order` (column indexes,
    /// left to right: [`rookparcel_frontend::detail::column_order`]). `changed` gets the new
    /// order after each drag. The cells, the sort and the shown columns go by index, so they
    /// follow their columns.
    pub fn set_reorderable(&self, order: &[usize], changed: impl Fn(Vec<usize>) + 'static) {
        self.set_column_order(order);
        self.view.set_reorderable(true);
        let (view, cols) = (self.view.downgrade(), self.cols.clone());
        self.view.columns().connect_items_changed(move |columns, _, _, _| {
            // a drag takes the column out and puts it back: report once it is back
            if columns.n_items() as usize != cols.len() {
                return;
            }
            let Some(view) = view.upgrade() else { return };
            fit_last(&view);
            let order = (0..columns.n_items())
                .filter_map(|i| {
                    let item = columns.item(i)?;
                    cols.iter().position(|c| c.upcast_ref::<glib::Object>() == &item)
                })
                .collect();
            changed(order);
        });
    }

    /// Puts the columns in display `order` (column indexes, left to right); the cells, the sort
    /// and the shown columns go by index, so they follow their columns.
    pub fn set_column_order(&self, order: &[usize]) {
        for (pos, col) in order.iter().filter_map(|&c| self.cols.get(c)).enumerate() {
            // an existing column moves
            self.view.insert_column(pos as u32, col);
        }
        fit_last(&self.view);
    }

    /// Shows or hides column `column`; the last column shown takes the rest of the width. A
    /// hidden column's cells are not drawn.
    pub fn set_column_visible(&self, column: usize, visible: bool) {
        if let Some(c) = self.cols.get(column) {
            if c.is_visible() != visible {
                c.set_visible(visible);
            }
        }
        fit_last(&self.view);
    }

    /// The right-click menu of every header (issue #24): `menu`'s check items are the window's
    /// actions, which show and hide the columns.
    pub fn set_header_menu(&self, menu: &gio::MenuModel) {
        for col in self.cols.iter() {
            col.set_header_menu(Some(menu));
        }
    }

    /// Sets the row count and redraws the cells on screen.
    pub fn update(&self, rows: usize) {
        self.model.set_len(rows);
        self.redraw();
    }

    /// Redraws the cells on screen.
    pub fn redraw(&self) {
        let bound: Vec<(gtk::Widget, usize, usize)> = self
            .bound
            .borrow()
            .iter()
            .filter_map(|b| Some((b.widget.upgrade()?, b.row()?, b.column)))
            .collect();
        for (widget, row, column) in bound {
            draw(&widget, &self.text, &self.extras, row, column);
        }
    }

    /// The folder in `row` opened or closed, the rows going from `old` to `new`: the rows
    /// below it come or go, and it is the one selected row.
    pub fn spliced(&self, row: usize, old: usize, new: usize) {
        if new > old {
            self.model.splice(row + 1, 0, new - old);
        } else {
            self.model.splice(row + 1, old - new, 0);
        }
        self.selection.select_item(row as u32, true);
        self.redraw();
    }

    /// Every row may be another one now (the tree turned into the plain list or back): the
    /// list starts over with `rows` rows and nothing selected.
    pub fn replace_all(&self, rows: usize) {
        self.selection.unselect_all();
        self.model.splice(0, self.model.n_items() as usize, rows);
        self.redraw();
    }

    /// The selected rows, ascending.
    pub fn selected(&self) -> Vec<usize> {
        let set = self.selection.selection();
        (0..set.size() as u32).map(|i| set.nth(i) as usize).collect()
    }

    pub fn unselect_all(&self) {
        self.selection.unselect_all();
    }

    /// Selects exactly `rows` (those there are), leaving the selection alone when it is that
    /// already.
    pub fn select_rows(&self, rows: &[usize]) {
        select_rows(&self.selection, rows);
    }

    /// The row holding the keyboard focus, if the focus is in the table.
    pub fn focused_row(&self) -> Option<usize> {
        let focus = self.view.root()?.focus()?;
        if !focus.is_ancestor(&self.view) {
            return None;
        }
        // the focus is on a row (or a cell of it); the cells' widgets are below it
        self.bound
            .borrow()
            .iter()
            .find(|b| b.widget.upgrade().is_some_and(|w| w == focus || w.is_ancestor(&focus)))
            .and_then(Bound::row)
    }

    /// Scrolls `row` into view; with `focus`, it gets the keyboard focus too (only when the
    /// table had it, so a filter box keeps the keyboard).
    pub fn show_row(&self, row: usize, focus: bool) {
        if row < self.model.n_items() as usize {
            let flags = if focus { gtk::ListScrollFlags::FOCUS } else { gtk::ListScrollFlags::NONE };
            self.view.scroll_to(row as u32, None, flags, None);
        }
    }

    /// Lets the headers sort: each column gets a sorter that only shows the arrow (the rows are
    /// the frontend's, which sorts them itself). `changed` gets the headers' sort
    /// (column and descending flag) whenever it changed: a click, or [`Table::show_sort`]. A drawn column
    /// gets no sorter: it has no text to sort by.
    pub fn set_sortable(&self, changed: impl Fn(Option<(usize, bool)>) + 'static) {
        connect_sort(&self.view, &self.cols, self.drawn, changed);
    }

    /// Shows `sort`'s arrow on its column's header, or none (`None`).
    pub fn show_sort(&self, sort: Option<(usize, bool)>) {
        show_sort(&self.view, &self.cols, sort);
    }

    /// Shows the last row.
    pub fn scroll_to_end(&self) {
        let n = self.model.n_items();
        if n > 0 {
            self.view.scroll_to(n - 1, None, gtk::ListScrollFlags::NONE, None);
        }
    }
}

/// The detail tables and Add share a count-only model. GTK holds the selection and shows
/// the arrow, while the frontend puts the rows in order.
pub fn select_rows(selection: &gtk::MultiSelection, rows: &[usize]) {
    let n = selection.n_items();
    let set = gtk::Bitset::new_empty();
    for &r in rows.iter().filter(|&&r| r < n as usize) {
        set.add(r as u32);
    }
    if set.equals(&selection.selection()) {
        return;
    }
    selection.set_selection(&set, &gtk::Bitset::new_range(0, n));
}

pub fn connect_sort(
    view: &gtk::ColumnView,
    cols: &Rc<Vec<gtk::ColumnViewColumn>>,
    drawn: Option<usize>,
    changed: impl Fn(Option<(usize, bool)>) + 'static,
) {
    for (i, col) in cols.iter().enumerate() {
        if drawn != Some(i) {
            col.set_sorter(Some(&gtk::CustomSorter::new(|_, _| gtk::Ordering::Equal)));
        }
    }
    let Some(sorter) = view.sorter() else { return };
    let (view, cols) = (view.downgrade(), Rc::downgrade(cols));
    sorter.connect_changed(move |_, _| {
        if let (Some(view), Some(cols)) = (view.upgrade(), cols.upgrade()) {
            changed(header_sort(&view, &cols));
        }
    });
}

pub fn show_sort(view: &gtk::ColumnView, cols: &[gtk::ColumnViewColumn], sort: Option<(usize, bool)>) {
    if header_sort(view, cols) == sort {
        return;
    }
    let col = sort.and_then(|(c, _)| cols.get(c));
    let order = if sort.is_some_and(|s| s.1) { gtk::SortType::Descending } else { gtk::SortType::Ascending };
    view.sort_by_column(col, order);
}

/// The column (its index in `cols`) whose header shows `view`'s sort, and whether it is
/// descending.
fn header_sort(view: &gtk::ColumnView, cols: &[gtk::ColumnViewColumn]) -> Option<(usize, bool)> {
    let sorter = view.sorter().and_downcast::<gtk::ColumnViewSorter>()?;
    let col = sorter.primary_sort_column()?;
    let index = cols.iter().position(|c| *c == col)?;
    Some((index, sorter.primary_sort_order() == gtk::SortType::Descending))
}

/// The last column shown, left to right, takes the rest of the width; the others keep theirs.
fn fit_last(view: &gtk::ColumnView) {
    let columns = view.columns();
    let col = |i: u32| columns.item(i).and_downcast::<gtk::ColumnViewColumn>();
    let last = (0..columns.n_items()).rev().find(|&i| col(i).is_some_and(|c| c.is_visible()));
    for i in 0..columns.n_items() {
        if let Some(c) = col(i) {
            let expand = Some(i) == last;
            if c.expands() != expand {
                c.set_expand(expand);
            }
        }
    }
}

/// Marks the row holding `item`'s cell `pa-alt` when it is an odd one, for the alternate row
/// shading (`ui.alternate_rows`, the rule in `app::STRIPES`). Called as the cell is bound and
/// whenever rows before it come or go; a CSS `nth-child` would count only the rows on screen.
pub fn stripe(item: &gtk::ListItem) {
    let Some(child) = item.child() else { return };
    // A cell is set up and bound while GTK still constructs it and its row. Their parents are
    // floating references then, and taking one (`parent()`) would sink it and drop it with
    // this function's reference: the cell (or row) is destroyed mid-construction, which
    // aborts in gtklistfactorywidget.c (or leaves the list without rows). The parents are
    // safe to take once the cell is in a window: shade the row in the next idle instead.
    if child.root().is_none() {
        let item = item.downgrade();
        glib::idle_add_local_once(move || {
            let Some(item) = item.upgrade() else { return };
            if item.child().is_some_and(|c| c.root().is_some()) {
                stripe(&item);
            }
        });
        return;
    }
    // the child's parent is its cell, the cell's parent the row
    let Some(row) = child.parent().and_then(|c| c.parent()) else { return };
    if row.css_name() != "row" {
        return;
    }
    let pos = item.position();
    if pos != gtk::INVALID_LIST_POSITION && pos % 2 == 1 {
        row.add_css_class("pa-alt");
    } else {
        row.remove_css_class("pa-alt");
    }
}

fn set_text(label: &gtk::Label, t: &str) {
    if label.text() != t {
        label.set_text(t);
    }
}

/// The first column's cell of a tree: the expander (a flat button whose clicks go to `expand`
/// with the item's row), the icon and `label`.
fn tree_cell(item: &gtk::ListItem, label: &gtk::Label, expand: Option<Expand>) -> gtk::Box {
    let expander = gtk::Button::from_icon_name("pan-end-symbolic");
    expander.add_css_class("flat");
    expander.add_css_class("pa-expander");
    expander.set_focus_on_click(false);
    expander.set_valign(gtk::Align::Center);
    let item_ref = item.downgrade();
    expander.connect_clicked(move |_| {
        let (Some(item), Some(expand)) = (item_ref.upgrade(), &expand) else { return };
        let pos = item.position();
        if pos != gtk::INVALID_LIST_POSITION {
            expand(pos as usize);
        }
    });
    let image = gtk::Image::new();
    label.set_hexpand(true);
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    b.append(&expander);
    b.append(&image);
    b.append(label);
    b
}

/// Draws a [`tree_cell`]: indented by the row's depth, the expander shown for folders (and
/// kept invisible for files, so names line up), the folder or file icon; neither expander nor
/// icon in a plain list.
fn draw_tree(cell: &gtk::Box, tree: &CellTree, name: &str, row: usize) {
    let Some(expander) = cell.first_child().and_downcast::<gtk::Button>() else { return };
    let Some(image) = expander.next_sibling().and_downcast::<gtk::Image>() else { return };
    let Some((depth, folder)) = tree(row) else {
        expander.set_visible(false);
        image.set_visible(false);
        return;
    };
    expander.set_visible(true);
    image.set_visible(true);
    expander.set_margin_start(i32::from(depth) * INDENT);
    expander.set_opacity(if folder.is_some() { 1.0 } else { 0.0 });
    expander.set_can_target(folder.is_some());
    let arrow = match folder {
        Some(true) => "pan-down-symbolic",
        _ if lang::right_to_left() => "pan-start-symbolic",
        _ => "pan-end-symbolic",
    };
    if expander.icon_name().as_deref() != Some(arrow) {
        expander.set_icon_name(arrow);
    }
    image.set_from_gicon(&crate::icons::file_icon(name, folder));
}

fn draw(widget: &gtk::Widget, text: &CellText, extras: &Extras, row: usize, column: usize) {
    if let Some(l) = widget.downcast_ref::<gtk::Label>() {
        set_text(l, &text(row, column));
    } else if let Some(named) = widget.downcast_ref::<gtk::Box>() {
        if let (Some(tree), 0) = (&extras.tree, column) {
            let name = text(row, column);
            draw_tree(named, tree, &name, row);
            if let Some(l) = named.last_child().and_downcast::<gtk::Label>() {
                let tip = extras.mark.as_ref().and_then(|m| m(row));
                match &tip {
                    Some(why) => {
                        set_text(&l, &format!("{}{name}", rookparcel_frontend::fake_hold::FILE_MARK));
                        let tip = rookparcel_frontend::fake_hold::file_tip(&name, why);
                        if l.tooltip_text().as_deref() != Some(tip.as_str()) {
                            l.set_tooltip_text(Some(&tip));
                        }
                    }
                    None => {
                        set_text(&l, &name);
                        if l.tooltip_text().is_some() {
                            l.set_tooltip_text(None);
                        }
                    }
                }
            }
            return;
        }
        if let (Some(image), Some((_, icon))) =
            (named.first_child().and_downcast::<gtk::Image>(), extras.icon.as_ref())
        {
            let shown = icon(row);
            let visible = shown != CellImage::Hidden;
            if image.is_visible() != visible {
                image.set_visible(visible);
            }
            match shown {
                CellImage::Hidden | CellImage::Blank => {
                    if image.storage_type() != gtk::ImageType::Empty {
                        image.clear();
                    }
                }
                CellImage::State(state) => crate::icons::set_state(&image, state),
                CellImage::Flag(country) => crate::icons::set_flag(&image, country),
            }
        }
        if let Some(l) = named.last_child().and_downcast::<gtk::Label>() {
            set_text(&l, &text(row, column));
        }
    } else {
        widget.queue_draw();
    }
}
