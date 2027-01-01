//! `RPTableSource`: the one data source and delegate of every list (convention 1), over a
//! view-based `NSTableView` (a list of rows) or `NSOutlineView` (a tree of ids). It is virtual:
//! AppKit asks for the rows on screen only, and cell views are reused
//! (`makeViewWithIdentifier:owner:`), so 100,000 torrents cost nothing until they scroll by.
//!
//! A table is made of column specs ([`ColumnSpec`]: title, width, alignment, cell kind,
//! visibility, sortable) and [`Hooks`], closures that read the application's state (a shared
//! borrow only: AppKit calls the data source synchronously, also from inside `reloadData`) and
//! act on clicks. What the table gives:
//!
//! - sort descriptors: a click on a header calls `hooks.sort(column, ascending)`, then reloads
//!   keeping the selection (or only `hooks.sort_click(column)`, which shows the sort it
//!   chose with [`RPTableSource::set_sort`] and reloads itself);
//! - the header's menu shows and hides the columns that may hide; moving, resizing, showing or
//!   hiding one calls `hooks.layout` (to keep it in prefs);
//! - selection: `hooks.selection(ids)` with the selected rows' ids; double-click
//!   (`hooks.activate`), Return and ⌫ (`hooks.key`, through `RPTableView`'s and
//!   `RPOutlineView`'s `keyDown:`), the context menu (`hooks.menu`, through `RPTableView`'s
//!   `menuForEvent:`);
//! - a small button at the end of a row's first cell (`hooks.button`, `hooks.button_click`);
//! - [`RPTableSource::reload_visible`] redraws the rows on screen (the 1 s refresh) and
//!   [`RPTableSource::reload_keep_selection`] reloads everything and selects the same ids again
//!   (after the rows moved).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSButton, NSCellImagePosition, NSControl, NSControlStateValueOff, NSControlStateValueOn,
    NSControlTextEditingDelegate, NSEvent, NSImage, NSImageScaling, NSImageView, NSLayoutPriority,
    NSLineBreakMode, NSMenu, NSMenuItem, NSMenuItemValidation, NSOutlineView, NSOutlineViewDataSource,
    NSOutlineViewDelegate, NSResponder, NSTableCellView, NSTableColumn, NSTableView, NSTableViewDataSource,
    NSTableViewDelegate, NSTableViewStyle, NSTextAlignment, NSTextField, NSUserInterfaceItemIdentification,
    NSView,
};
use objc2_foundation::{
    NSArray, NSIndexSet, NSMutableIndexSet, NSNotFound, NSNotification, NSNumber, NSPoint, NSRange, NSRect,
    NSSize, NSSortDescriptor, NSString,
};

use crate::canvas::{self, RPCanvas};
use crate::ui::controls::auto;

/// A stable identifier for logs and snapshots, and the localized name for VoiceOver.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TableKind(pub &'static str, pub &'static str);

/// How a column's cells look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellKind {
    Text,
    /// An image before the text (the Name column's state icon).
    IconText,
    /// [`CellKind::IconText`] whose image takes no room while the value is a
    /// [`CellValue::Text`] (the Peers tab's flags while peer countries are off, D82, the
    /// default); `CellValue::IconText(None, _)` keeps the room, so the texts line up.
    OptionalIcon,
    /// A drawn bar (`canvas::Bar`).
    Bar,
    /// A canvas of this kind (`CellValue::Drawn`), as the Pieces list's Blocks cells.
    Drawn(canvas::Kind),
    /// A check box with the text as its title (`CellValue::Check`); a click calls `hooks.check`
    /// (the RSS Downloader's filter list).
    Check,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Right,
    Center,
}

/// One column.
#[derive(Clone, Debug)]
pub struct ColumnSpec {
    /// The column's identifier, unique in its table (also the sort descriptor's key).
    pub id: String,
    pub title: String,
    pub width: f64,
    pub min_width: f64,
    pub align: Align,
    pub kind: CellKind,
    pub visible: bool,
    /// Whether the header's menu may hide it (the Name column stays).
    pub hideable: bool,
    /// Listed in the header's menu, checked and disabled: a column that always stays (a
    /// detail table's first column), which the menu still names.
    pub pinned: bool,
    pub sortable: bool,
    /// The first click on its header sorts descending ("more is interesting" columns).
    pub descending_first: bool,
}

impl ColumnSpec {
    pub fn text(id: &str, title: &str, width: f64) -> ColumnSpec {
        ColumnSpec {
            id: id.to_owned(),
            title: title.to_owned(),
            width,
            min_width: 24.0,
            align: Align::Left,
            kind: CellKind::Text,
            visible: true,
            hideable: true,
            pinned: false,
            sortable: false,
            descending_first: false,
        }
    }
}

/// A cell's content.
pub enum CellValue {
    Text(String),
    IconText(Option<Retained<NSImage>>, String),
    Bar(canvas::Bar),
    /// A `CellKind::Drawn` cell's value and the text VoiceOver reads for it.
    Drawn(Box<dyn std::any::Any>, String),
    /// A `CellKind::Check` cell: on or off, and its title.
    Check(bool, String),
    /// A check box in its own column. VoiceOver announces the row name.
    RowCheck {
        on: bool,
        enabled: bool,
        name: String,
    },
    Empty,
}

/// Keys the list handles itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// Return or Enter.
    Return,
    /// Toggle checked files in Add New Torrent.
    Space,
    /// ⌫ or ⌦.
    Delete,
}

/// A column as shown: (spec index, width, visible).
pub type ColumnState = (usize, f64, bool);

/// The small borderless button at the trailing end of a row's first cell (`hooks.button`): an
/// SF Symbol and its tooltip (the sidebar's New Tag and Delete Tag).
pub struct RowButton {
    pub symbol: &'static str,
    pub tip: String,
}

/// A hook taking one value.
pub type Hook<A, R> = Box<dyn Fn(A) -> R>;
/// A hook taking ids (read during the call only).
pub type IdsHook<R> = Box<dyn Fn(&[u64]) -> R>;
/// The Return / ⌫ hook: the key and the selected ids; true when handled.
pub type KeyHook = Box<dyn Fn(Key, &[u64]) -> bool>;
/// The context menu hook: the selected ids.
pub type MenuHook = IdsHook<Option<Retained<NSMenu>>>;

/// What the table asks the application. Rows are indices into the shown order; ids are the
/// application's stable keys (a torrent id), used to keep the selection over reloads.
pub struct Hooks {
    /// The number of rows (a flat table).
    pub rows: Box<dyn Fn() -> usize>,
    /// A cell: (row, column spec index, dark appearance). For a tree, row is the item's id.
    pub cell: Box<dyn Fn(u64, usize, bool) -> CellValue>,
    /// A row's id (a flat table).
    pub id: Box<dyn Fn(usize) -> Option<u64>>,
    /// The rows of these ids, in any order (one pass over the rows: a ⌘A of 100,000 rows comes
    /// back here).
    pub rows_of: IdsHook<Vec<usize>>,
    /// A tree's children of an item (`None`: the top); `None` for a flat table.
    pub children: Option<Hook<Option<u64>, Vec<u64>>>,
    /// A tree's group rows (source-list headings).
    pub is_group: Option<Box<dyn Fn(u64) -> bool>>,
    pub sort: Option<Hook<(usize, bool), ()>>,
    /// A click on the header of column (spec index) `i`, in place of `sort`: the hook decides
    /// the sort, shows it ([`RPTableSource::set_sort`]) and reloads the rows itself (the Files
    /// tab, whose third click goes back to the torrent's order).
    pub sort_click: Option<Hook<usize, ()>>,
    pub selection: Option<IdsHook<()>>,
    pub activate: Option<Hook<u64, ()>>,
    /// Return or ⌫ with the selection's ids; true when handled.
    pub key: Option<KeyHook>,
    pub menu: Option<MenuHook>,
    /// The columns in display order: (spec index, width, visible).
    pub layout: Option<Hook<Vec<ColumnState>, ()>>,
    /// A `CellKind::Check` cell was clicked: (row's id, its new state).
    pub check: Option<Hook<(u64, bool), ()>>,
    /// The text type-select matches (typing a name's first letters selects the next row
    /// starting with them): a row's name, by row as `cell` takes it (an item's id in a tree).
    /// None: the list has no type-select.
    pub type_select: Option<Hook<u64, Option<String>>>,
    /// The button a row shows at its end, by row as `cell` takes it and whether the row is
    /// selected; `None`: no button. Set, every cell of the column has room for one.
    pub button: Option<Hook<(u64, bool), Option<RowButton>>>,
    /// A row's button was clicked: the row, as `cell` takes it.
    pub button_click: Option<Hook<u64, ()>>,
}

impl Hooks {
    /// Hooks of a flat table with `rows` rows whose ids are their indices.
    pub fn flat(
        rows: impl Fn() -> usize + 'static,
        cell: impl Fn(u64, usize, bool) -> CellValue + 'static,
    ) -> Hooks {
        Hooks {
            rows: Box::new(rows),
            cell: Box::new(cell),
            id: Box::new(|r| Some(r as u64)),
            rows_of: Box::new(|ids| ids.iter().map(|&i| i as usize).collect()),
            children: None,
            is_group: None,
            sort: None,
            sort_click: None,
            selection: None,
            activate: None,
            key: None,
            menu: None,
            layout: None,
            check: None,
            type_select: None,
            button: None,
            button_click: None,
        }
    }
}

pub struct Ivars {
    kind: TableKind,
    specs: Vec<ColumnSpec>,
    hooks: Hooks,
    /// The columns in spec order.
    columns: RefCell<Vec<Retained<NSTableColumn>>>,
    view: RefCell<Weak<NSTableView>>,
    /// The selected ids, as of the last selection change (a reload maps them back to rows).
    selected: RefCell<Vec<u64>>,
    /// Set while a reload puts the selection back: its selection changes are not the user's.
    restoring: Cell<bool>,
    /// Set while [`RPTableSource::set_sort`] sets the sort descriptors: not a header click.
    sorting: Cell<bool>,
    /// Set while [`RPTableSource::set_column_order`] moves the columns: not the user's drag.
    ordering: Cell<bool>,
    /// A tree's items: one `NSNumber` per id, so AppKit sees the same object each time.
    items: RefCell<HashMap<u64, Retained<NSNumber>>>,
    /// A tree's children as last counted, by parent (`None`: the top). `numberOfChildrenOfItem:`
    /// refreshes an entry, and AppKit then asks for the children one index at a time
    /// (`child:ofItem:`), which would otherwise build the whole list again for each child: a
    /// folder of 50,000 files in the Add dialog took 50,000 lists of 50,000.
    counted: RefCell<HashMap<Option<u64>, Vec<u64>>>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and RPTableSource does not implement Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "RPTableSource"]
    #[ivars = Ivars]
    pub struct RPTableSource;

    impl RPTableSource {
        /// The header menu's items.
        #[unsafe(method(toggleColumn:))]
        fn toggle_column(&self, sender: &NSMenuItem) {
            let i = sender.tag() as usize;
            if let Some(c) = self.ivars().columns.borrow().get(i) {
                c.setHidden(!c.isHidden());
            }
            self.layout_changed();
        }

        #[unsafe(method(doubleClick:))]
        fn double_click(&self, _sender: Option<&AnyObject>) {
            let Some(tv) = self.table() else { return };
            let row = tv.clickedRow();
            if row < 0 {
                return;
            }
            let Some(id) = self.id_of_row(&tv, row as usize) else { return };
            if let Some(f) = &self.ivars().hooks.activate {
                f(id);
            }
        }

        /// A `CellKind::Check` cell's check box was clicked.
        #[unsafe(method(checkClicked:))]
        fn check_clicked(&self, sender: &NSButton) {
            let Some(tv) = self.table() else { return };
            let row = tv.rowForView(sender);
            if row < 0 {
                return;
            }
            let Some(id) = self.id_of_row(&tv, row as usize) else { return };
            if let Some(f) = &self.ivars().hooks.check {
                f((id, sender.state() == NSControlStateValueOn));
            }
        }

        /// A row's button (`hooks.button`) was clicked.
        #[unsafe(method(rowButtonClicked:))]
        fn row_button_clicked(&self, sender: &NSButton) {
            let Some(tv) = self.table() else { return };
            let row = tv.rowForView(sender);
            if row < 0 {
                return;
            }
            let Some(key) = self.cell_key(&tv, row as usize) else { return };
            if let Some(f) = &self.ivars().hooks.button_click {
                f(key);
            }
        }
    }

    unsafe impl NSObjectProtocol for RPTableSource {}

    unsafe impl NSMenuItemValidation for RPTableSource {
        #[unsafe(method(validateMenuItem:))]
        fn validate_menu_item(&self, item: &NSMenuItem) -> bool {
            if item.action() == Some(sel!(toggleColumn:)) {
                let i = item.tag() as usize;
                let shown = self.ivars().columns.borrow().get(i).is_some_and(|c| !c.isHidden());
                item.setState(if shown { NSControlStateValueOn } else { NSControlStateValueOff });
                // a column that always stays is listed, checked, and cannot be switched
                !self.ivars().specs.get(i).is_some_and(|s| s.pinned)
            } else {
                true
            }
        }
    }

    unsafe impl NSTableViewDataSource for RPTableSource {
        #[unsafe(method(numberOfRowsInTableView:))]
        fn number_of_rows(&self, _tv: &NSTableView) -> isize {
            (self.ivars().hooks.rows)() as isize
        }

        #[unsafe(method(tableView:sortDescriptorsDidChange:))]
        fn sort_changed(&self, tv: &NSTableView, _old: &NSArray<NSSortDescriptor>) {
            self.sort_did_change(tv);
        }
    }

    unsafe impl NSControlTextEditingDelegate for RPTableSource {}

    unsafe impl NSTableViewDelegate for RPTableSource {
        #[unsafe(method_id(tableView:viewForTableColumn:row:))]
        fn view_for(&self, tv: &NSTableView, column: Option<&NSTableColumn>, row: isize) -> Option<Retained<NSView>> {
            self.row_view(tv, column, row)
        }

        #[unsafe(method(tableViewSelectionDidChange:))]
        fn selection_changed(&self, _n: &NSNotification) {
            self.selection_did_change();
        }

        #[unsafe(method(tableViewColumnDidMove:))]
        fn column_moved(&self, _n: &NSNotification) {
            self.layout_changed();
        }

        #[unsafe(method(tableViewColumnDidResize:))]
        fn column_resized(&self, _n: &NSNotification) {
            self.layout_changed();
        }

        /// Type-select in a view-based table: AppKit cannot read the cells' text itself.
        #[unsafe(method_id(tableView:typeSelectStringForTableColumn:row:))]
        fn type_select_row(
            &self,
            _tv: &NSTableView,
            _column: Option<&NSTableColumn>,
            row: isize,
        ) -> Option<Retained<NSString>> {
            self.type_select(u64::try_from(row).ok())
        }
    }

    unsafe impl NSOutlineViewDataSource for RPTableSource {
        #[unsafe(method(outlineView:numberOfChildrenOfItem:))]
        fn children_count(&self, _ov: &NSOutlineView, item: Option<&AnyObject>) -> isize {
            let children = self.children(item);
            let n = children.len();
            if let Some(key) = parent_key(item) {
                self.ivars().counted.borrow_mut().insert(key, children);
            }
            n as isize
        }

        #[unsafe(method_id(outlineView:child:ofItem:))]
        fn child(&self, _ov: &NSOutlineView, index: isize, item: Option<&AnyObject>) -> Retained<AnyObject> {
            let index = index as usize;
            let counted = parent_key(item)
                .and_then(|key| self.ivars().counted.borrow().get(&key).map(|c| c.get(index).copied()));
            let id = match counted {
                Some(id) => id,
                None => self.children(item).get(index).copied(),
            };
            self.item(id.unwrap_or(0))
        }

        /// A header click in a tree that looks like a table (the Files tab's folder tree).
        #[unsafe(method(outlineView:sortDescriptorsDidChange:))]
        fn outline_sort_changed(&self, ov: &NSOutlineView, _old: &NSArray<NSSortDescriptor>) {
            self.sort_did_change(ov);
        }

        #[unsafe(method(outlineView:isItemExpandable:))]
        fn expandable(&self, _ov: &NSOutlineView, item: &AnyObject) -> bool {
            !self.children(Some(item)).is_empty()
        }
    }

    unsafe impl NSOutlineViewDelegate for RPTableSource {
        #[unsafe(method_id(outlineView:viewForTableColumn:item:))]
        fn outline_view_for(
            &self,
            ov: &NSOutlineView,
            column: Option<&NSTableColumn>,
            item: &AnyObject,
        ) -> Option<Retained<NSView>> {
            self.item_view(ov, column, item)
        }

        #[unsafe(method(outlineView:isGroupItem:))]
        fn is_group_item(&self, _ov: &NSOutlineView, item: &AnyObject) -> bool {
            self.group(item)
        }

        /// A row whose button shows unselected (the sidebar's Tags heading) has no show/hide:
        /// a source list's heading shows it at its end on hover, taking the button's place, so
        /// a click aimed at the button would hide the group.
        #[unsafe(method(outlineView:shouldShowOutlineCellForItem:))]
        fn should_show_outline_cell(&self, _ov: &NSOutlineView, item: &AnyObject) -> bool {
            match (&self.ivars().hooks.button, item_id(item)) {
                (Some(f), Some(id)) => f((id, false)).is_none(),
                _ => true,
            }
        }

        #[unsafe(method(outlineView:shouldSelectItem:))]
        fn should_select(&self, _ov: &NSOutlineView, item: &AnyObject) -> bool {
            !self.group(item)
        }

        #[unsafe(method(outlineViewSelectionDidChange:))]
        fn outline_selection_changed(&self, _n: &NSNotification) {
            self.selection_did_change();
        }

        /// An outline tells its delegate of a dragged or resized column under these names,
        /// not the table view's.
        #[unsafe(method(outlineViewColumnDidMove:))]
        fn outline_column_moved(&self, _n: &NSNotification) {
            self.layout_changed();
        }

        #[unsafe(method(outlineViewColumnDidResize:))]
        fn outline_column_resized(&self, _n: &NSNotification) {
            self.layout_changed();
        }

        /// Type-select in the outline, by item.
        #[unsafe(method_id(outlineView:typeSelectStringForTableColumn:item:))]
        fn type_select_item(
            &self,
            _ov: &NSOutlineView,
            _column: Option<&NSTableColumn>,
            item: &AnyObject,
        ) -> Option<Retained<NSString>> {
            self.type_select(item_id(item))
        }
    }
);

/// A tree item's id.
fn item_id(item: &AnyObject) -> Option<u64> {
    item.downcast_ref::<NSNumber>().map(|n| n.as_u64())
}

/// The key of `counted` for a parent item (`Some(None)`: the top; `None`: not one of ours).
fn parent_key(item: Option<&AnyObject>) -> Option<Option<u64>> {
    match item {
        None => Some(None),
        Some(i) => item_id(i).map(Some),
    }
}

/// Identifiers of reused cell views: the column's id plus the cell kind.
fn reuse_id(spec: &ColumnSpec) -> Retained<NSString> {
    NSString::from_str(&format!("{}:{:?}", spec.id, spec.kind))
}

impl RPTableSource {
    fn new(
        kind: TableKind,
        specs: Vec<ColumnSpec>,
        hooks: Hooks,
        mtm: MainThreadMarker,
    ) -> Retained<RPTableSource> {
        let this = RPTableSource::alloc(mtm).set_ivars(Ivars {
            kind,
            specs,
            hooks,
            columns: RefCell::new(Vec::new()),
            view: RefCell::new(Weak::default()),
            selected: RefCell::new(Vec::new()),
            restoring: Cell::new(false),
            sorting: Cell::new(false),
            ordering: Cell::new(false),
            items: RefCell::new(HashMap::new()),
            counted: RefCell::new(HashMap::new()),
        });
        // SAFETY: NSObject's `init` on a fresh object with its ivars set.
        unsafe { msg_send![super(this), init] }
    }

    pub fn kind(&self) -> TableKind {
        self.ivars().kind
    }

    /// The table or outline view this source serves.
    pub fn table(&self) -> Option<Retained<NSTableView>> {
        self.ivars().view.borrow().load()
    }

    fn row_view(
        &self,
        tv: &NSTableView,
        column: Option<&NSTableColumn>,
        row: isize,
    ) -> Option<Retained<NSView>> {
        // a flat table's cell hook takes the row, a tree's the item's id
        self.cell_view(tv, column?, u64::try_from(row).ok()?)
    }

    fn item_view(
        &self,
        ov: &NSOutlineView,
        column: Option<&NSTableColumn>,
        item: &AnyObject,
    ) -> Option<Retained<NSView>> {
        let id = item_id(item)?;
        let column = match column {
            Some(c) => c.retain(),
            None => ov.tableColumns().firstObject()?,
        };
        self.cell_view(ov, &column, id)
    }

    /// The text type-select matches for a row (a flat table) or an item's id (a tree), whatever
    /// column AppKit asks about: the hook's, as the list's names.
    fn type_select(&self, id: Option<u64>) -> Option<Retained<NSString>> {
        let f = self.ivars().hooks.type_select.as_ref()?;
        f(id?).map(|s| NSString::from_str(&s))
    }

    fn group(&self, item: &AnyObject) -> bool {
        match (&self.ivars().hooks.is_group, item_id(item)) {
            (Some(f), Some(id)) => f(id),
            _ => false,
        }
    }

    fn children(&self, item: Option<&AnyObject>) -> Vec<u64> {
        let Some(f) = &self.ivars().hooks.children else { return Vec::new() };
        match item {
            None => f(None),
            Some(i) => item_id(i).map_or_else(Vec::new, |id| f(Some(id))),
        }
    }

    fn item(&self, id: u64) -> Retained<AnyObject> {
        let n = self.ivars().items.borrow_mut().entry(id).or_insert_with(|| NSNumber::new_u64(id)).clone();
        Retained::into_super(Retained::into_super(Retained::into_super(n)))
    }

    /// The id of a row: the hook's for a flat table, the item's for a tree.
    fn id_of_row(&self, tv: &NSTableView, row: usize) -> Option<u64> {
        if self.ivars().hooks.children.is_some() {
            let ov = tv.downcast_ref::<NSOutlineView>()?;
            return ov.itemAtRow(row as isize).as_deref().and_then(item_id);
        }
        (self.ivars().hooks.id)(row)
    }

    /// A row as the `cell` hook takes it: the row of a flat table, the item's id in a tree.
    fn cell_key(&self, tv: &NSTableView, row: usize) -> Option<u64> {
        if self.ivars().hooks.children.is_some() {
            return self.id_of_row(tv, row);
        }
        Some(row as u64)
    }

    /// Whether the row the `cell` hook knows as `key` is selected, as of the last selection
    /// change.
    fn key_selected(&self, key: u64) -> bool {
        let id = if self.ivars().hooks.children.is_some() {
            Some(key)
        } else {
            usize::try_from(key).ok().and_then(|r| (self.ivars().hooks.id)(r))
        };
        id.is_some_and(|id| self.ivars().selected.borrow().contains(&id))
    }

    fn spec_of(&self, column: &NSTableColumn) -> Option<usize> {
        self.ivars().columns.borrow().iter().position(|c| std::ptr::eq(&**c, column))
    }

    fn cell_view(&self, tv: &NSTableView, column: &NSTableColumn, id: u64) -> Option<Retained<NSView>> {
        let i = self.spec_of(column)?;
        let spec = &self.ivars().specs[i];
        let mtm = MainThreadMarker::from(self);
        let reuse = reuse_id(spec);
        // SAFETY: the identifier is an NSString; no owner (no NIB).
        let old = unsafe { tv.makeViewWithIdentifier_owner(&reuse, None) };
        let view = match old {
            Some(v) => v,
            None => {
                // the row's button sits in the first column's cells
                let button = self.ivars().hooks.button.is_some() && i == 0;
                let v = make_cell(spec, button, mtm);
                v.setIdentifier(Some(&reuse));
                if let Some(b) = check_box(&v) {
                    // SAFETY: `checkClicked:` is this source's action; the button keeps its target
                    // weakly, and the source outlives its table's cells.
                    unsafe {
                        b.setTarget(Some(self));
                        b.setAction(Some(sel!(checkClicked:)));
                    }
                }
                if let Some(b) = row_button(&v) {
                    // SAFETY: as above, with `rowButtonClicked:`.
                    unsafe {
                        b.setTarget(Some(self));
                        b.setAction(Some(sel!(rowButtonClicked:)));
                    }
                }
                v
            }
        };
        let value = (self.ivars().hooks.cell)(id, i, crate::images::is_dark(tv));
        if spec.kind == CellKind::OptionalIcon {
            icon_room(&view, matches!(value, CellValue::IconText(..)));
        }
        fill_cell(&view, value);
        if let (Some(f), 0) = (&self.ivars().hooks.button, i) {
            show_button(&view, f((id, self.key_selected(id))));
        }
        Some(view)
    }

    fn selection_did_change(&self) {
        if self.ivars().restoring.get() {
            return;
        }
        let Some(tv) = self.table() else { return };
        let rows = rows_of_set(&tv.selectedRowIndexes());
        let ids: Vec<u64> = rows.into_iter().filter_map(|r| self.id_of_row(&tv, r)).collect();
        *self.ivars().selected.borrow_mut() = ids.clone();
        if let Some(f) = &self.ivars().hooks.selection {
            f(&ids);
        }
        // a row's button may follow the selection (the sidebar's Delete Tag)
        if self.ivars().hooks.button.is_some() {
            self.reload_visible();
        }
    }

    /// The selected ids.
    pub fn selected(&self) -> Vec<u64> {
        self.ivars().selected.borrow().clone()
    }

    /// The sort descriptors changed: a header click (the first descriptor is the clicked
    /// column's), unless [`RPTableSource::set_sort`] set them.
    fn sort_did_change(&self, tv: &NSTableView) {
        if self.ivars().sorting.get() {
            return;
        }
        let Some(d) = tv.sortDescriptors().firstObject() else { return };
        let Some(key) = d.key() else { return };
        let key = key.to_string();
        let Some(i) = self.ivars().specs.iter().position(|s| s.id == key) else { return };
        let hooks = &self.ivars().hooks;
        if let Some(f) = &hooks.sort_click {
            return f(i);
        }
        if let Some(f) = &hooks.sort {
            f((i, d.ascending()));
        }
        self.reload_keep_selection();
    }

    /// Shows a sort in the header: column (spec index) `i`'s indicator, ascending or not, or
    /// none (`None`: the rows' own order). Not a header click: no hook is called.
    pub fn set_sort(&self, sort: Option<(usize, bool)>) {
        let Some(tv) = self.table() else { return };
        let d = sort.and_then(|(i, ascending)| {
            let s = self.ivars().specs.get(i)?;
            Some(NSSortDescriptor::sortDescriptorWithKey_ascending(
                Some(&NSString::from_str(&s.id)),
                ascending,
            ))
        });
        self.ivars().sorting.set(true);
        tv.setSortDescriptors(&NSArray::from_retained_slice(d.as_slice()));
        self.ivars().sorting.set(false);
    }

    /// Puts the columns in display `order` (spec indexes, left to right), without telling the
    /// layout hook: the order comes from the preferences.
    pub fn set_column_order(&self, order: &[usize]) {
        let Some(tv) = self.table() else { return };
        let columns = self.ivars().columns.borrow().clone();
        self.ivars().ordering.set(true);
        for (pos, c) in order.iter().filter_map(|&i| columns.get(i)).enumerate() {
            let now = tv.tableColumns().iter().position(|t| std::ptr::eq(&*t, &**c));
            if let Some(now) = now.filter(|&now| now != pos) {
                tv.moveColumn_toColumn(now as isize, pos as isize);
            }
        }
        self.ivars().ordering.set(false);
    }

    fn layout_changed(&self) {
        if self.ivars().ordering.get() {
            return;
        }
        let Some(f) = &self.ivars().hooks.layout else { return };
        let Some(tv) = self.table() else { return };
        let columns = tv.tableColumns();
        let order: Vec<(usize, f64, bool)> =
            columns.iter().filter_map(|c| self.spec_of(&c).map(|i| (i, c.width(), !c.isHidden()))).collect();
        f(order);
    }

    /// Redraws the rows on screen (their values changed, not their order).
    pub fn reload_visible(&self) {
        let Some(tv) = self.table() else { return };
        let range = tv.rowsInRect(tv.visibleRect());
        if range.length == 0 {
            return;
        }
        let rows = NSIndexSet::indexSetWithIndexesInRange(range);
        let cols = NSIndexSet::indexSetWithIndexesInRange(NSRange::new(0, tv.numberOfColumns() as usize));
        tv.reloadDataForRowIndexes_columnIndexes(&rows, &cols);
    }

    /// Reloads every row (rows came, went or moved) and selects the same ids again.
    pub fn reload_keep_selection(&self) {
        let Some(tv) = self.table() else { return };
        let ids = self.selected();
        self.ivars().restoring.set(true);
        tv.reloadData();
        let rows = if ids.is_empty() {
            Vec::new()
        } else if let Some(ov) =
            tv.downcast_ref::<NSOutlineView>().filter(|_| self.ivars().hooks.children.is_some())
        {
            // SAFETY: the items are the NSNumbers this source hands the outline.
            ids.iter()
                .filter_map(|&id| usize::try_from(unsafe { ov.rowForItem(Some(&self.item(id))) }).ok())
                .collect()
        } else {
            (self.ivars().hooks.rows_of)(&ids)
        };
        // a flat table's ids may name rows that are gone (the last row removed)
        let rows = rows_below(rows, tv.numberOfRows());
        tv.selectRowIndexes_byExtendingSelection(&index_set(rows), false);
        self.ivars().restoring.set(false);
        // ids gone from the list leave the selection
        let now = rows_of_set(&tv.selectedRowIndexes());
        if now.len() != ids.len() {
            self.selection_did_change();
        }
    }

    /// Reloads every row (they moved) and selects these ids instead of the rows selected before,
    /// as the user would (the selection hook hears of a change); nothing scrolls.
    pub fn reload_select(&self, ids: &[u64]) {
        let Some(tv) = self.table() else { return };
        self.ivars().restoring.set(true);
        tv.reloadData();
        self.ivars().restoring.set(false);
        self.select(ids);
    }

    /// Selects these ids (none: clears the selection), as the user would.
    pub fn select(&self, ids: &[u64]) {
        let Some(tv) = self.table() else { return };
        let rows = rows_below((self.ivars().hooks.rows_of)(ids), tv.numberOfRows());
        tv.selectRowIndexes_byExtendingSelection(&index_set(rows), false);
        // no notification when AppKit's selection stayed as it was, though the ids it was kept
        // as may not be (a reload that dropped rows while restoring)
        let now: Vec<u64> = rows_of_set(&tv.selectedRowIndexes())
            .into_iter()
            .filter_map(|r| self.id_of_row(&tv, r))
            .collect();
        if now != *self.ivars().selected.borrow() {
            self.selection_did_change();
        }
    }

    /// Shows or hides the column with spec index `i`.
    pub fn set_column_visible(&self, i: usize, visible: bool) {
        if let Some(c) = self.ivars().columns.borrow().get(i) {
            c.setHidden(!visible);
        }
    }

    /// Fills `menu` with the header menu's items: a new item per column that may hide, in spec
    /// order, running `toggleColumn:` on this source, whose `validateMenuItem:` checks it while
    /// the column shows. The header's own menu and View > Columns ▸ in the menu bar (filled as
    /// it opens) are both made here, so they offer the same choice.
    pub fn fill_column_menu(&self, menu: &NSMenu) {
        let mtm = MainThreadMarker::from(self);
        menu.removeAllItems();
        for (i, s) in self.ivars().specs.iter().enumerate().filter(|(_, s)| s.hideable || s.pinned) {
            // SAFETY: `toggleColumn:` is RPTableSource's action; the source is the target and
            // outlives the menu (both live as long as the table's owner keeps them).
            let item = unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &NSString::from_str(&s.title),
                    Some(sel!(toggleColumn:)),
                    &NSString::from_str(""),
                )
            };
            item.setTag(i as isize);
            // SAFETY: as above.
            unsafe { item.setTarget(Some(self)) };
            menu.addItem(&item);
        }
    }
}

/// The rows of `rows` that a table of `count` rows has: `rows_of` may map ids to rows that are
/// gone (a flat table's ids are its rows), and AppKit must not be asked to select those.
fn rows_below(mut rows: Vec<usize>, count: isize) -> Vec<usize> {
    let count = usize::try_from(count).unwrap_or(0);
    rows.retain(|&r| r < count);
    rows
}

/// The indices in an index set.
pub fn rows_of_set(set: &NSIndexSet) -> Vec<usize> {
    let mut out = Vec::with_capacity(set.count());
    let mut i = set.firstIndex();
    while i != NSNotFound as usize {
        out.push(i);
        i = set.indexGreaterThanIndex(i);
    }
    out
}

/// An index set of `rows`, in ranges (a ⌘A of 100,000 rows is one range).
pub fn index_set(mut rows: Vec<usize>) -> Retained<NSIndexSet> {
    rows.sort_unstable();
    rows.dedup();
    let set = NSMutableIndexSet::new();
    let mut i = 0;
    while i < rows.len() {
        let start = rows[i];
        let mut end = start;
        while i + 1 < rows.len() && rows[i + 1] == end + 1 {
            i += 1;
            end += 1;
        }
        set.addIndexesInRange(NSRange::new(start, end - start + 1));
        i += 1;
    }
    Retained::into_super(set)
}

fn text_cell(spec: &ColumnSpec, mtm: MainThreadMarker) -> Retained<NSTextField> {
    let t = NSTextField::labelWithString(&NSString::from_str(""), mtm);
    t.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    t.setAlignment(match spec.align {
        Align::Left => NSTextAlignment::Natural,
        Align::Right => NSTextAlignment::Right,
        Align::Center => NSTextAlignment::Center,
    });
    auto(&t);
    t
}

/// The priority of a cell's trailing edge: just below required. The table sizes a cell by its
/// frame (a required width), and a cell can be narrower than its margins and icon (a column at
/// its minimum, less an outline's indentation); then the text gives way instead of Auto Layout
/// breaking a constraint of its own choice and logging "Unable to simultaneously satisfy
/// constraints".
const GIVE_WAY: NSLayoutPriority = 999.0;

/// A new cell view for `spec`'s column; `button`: with room for a row's button at its end.
fn make_cell(spec: &ColumnSpec, button: bool, mtm: MainThreadMarker) -> Retained<NSView> {
    use crate::ui::layout::activate;
    if spec.kind == CellKind::Bar {
        return Retained::into_super(RPCanvas::new(
            canvas::Kind::DoneBar,
            Box::new(canvas::Bar::default()),
            mtm,
        ));
    }
    if let CellKind::Drawn(kind) = spec.kind {
        return Retained::into_super(RPCanvas::new(kind, Box::new(()), mtm));
    }
    let cell = NSTableCellView::new(mtm);
    if spec.kind == CellKind::Check {
        // SAFETY: the target and action are set by the caller (`cell_view`); nil for now.
        let b =
            unsafe { NSButton::checkboxWithTitle_target_action(&NSString::from_str(""), None, None, mtm) };
        b.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        auto(&b);
        cell.addSubview(&b);
        let trailing =
            b.trailingAnchor().constraintLessThanOrEqualToAnchor_constant(&cell.trailingAnchor(), -2.0);
        trailing.setPriority(GIVE_WAY);
        crate::ui::layout::activate(&[
            b.leadingAnchor().constraintEqualToAnchor_constant(&cell.leadingAnchor(), 2.0),
            trailing,
            b.centerYAnchor().constraintEqualToAnchor(&cell.centerYAnchor()),
        ]);
        return Retained::into_super(cell);
    }
    let text = text_cell(spec, mtm);
    cell.addSubview(&text);
    let leading = if matches!(spec.kind, CellKind::IconText | CellKind::OptionalIcon) {
        let image = NSImageView::new(mtm);
        auto(&image);
        cell.addSubview(&image);
        let width = image.widthAnchor().constraintEqualToConstant(ICON_WIDTH);
        width.setIdentifier(Some(&NSString::from_str(ICON_WIDTH_ID)));
        activate(&[
            image.leadingAnchor().constraintEqualToAnchor_constant(&cell.leadingAnchor(), 2.0),
            image.centerYAnchor().constraintEqualToAnchor(&cell.centerYAnchor()),
            width,
            image.heightAnchor().constraintEqualToConstant(16.0),
        ]);
        // SAFETY: the image view is the cell's subview and lives with it.
        unsafe { cell.setImageView(Some(&image)) };
        let gap = image.trailingAnchor().constraintEqualToAnchor_constant(&text.leadingAnchor(), -ICON_GAP);
        gap.setIdentifier(Some(&NSString::from_str(ICON_GAP_ID)));
        gap
    } else {
        cell.leadingAnchor().constraintEqualToAnchor_constant(&text.leadingAnchor(), -2.0)
    };
    let trailing = if button {
        // the button after the text, at the cell's trailing end; without one, it takes no room
        // (`show_button`)
        let b = NSButton::new(mtm);
        b.setBordered(false);
        b.setImagePosition(NSCellImagePosition::ImageOnly);
        b.setImageScaling(NSImageScaling::ScaleProportionallyDown);
        b.setTitle(&NSString::from_str(""));
        // a click acts, the focus stays in the list
        b.setRefusesFirstResponder(true);
        b.setIdentifier(Some(&NSString::from_str(BUTTON_ID)));
        b.setHidden(true);
        auto(&b);
        cell.addSubview(&b);
        let width = b.widthAnchor().constraintEqualToConstant(0.0);
        width.setIdentifier(Some(&NSString::from_str(BUTTON_WIDTH_ID)));
        activate(&[
            b.trailingAnchor().constraintEqualToAnchor_constant(&cell.trailingAnchor(), -2.0),
            b.centerYAnchor().constraintEqualToAnchor(&cell.centerYAnchor()),
            width,
            b.heightAnchor().constraintEqualToConstant(BUTTON_WIDTH),
        ]);
        let gap = text.trailingAnchor().constraintEqualToAnchor_constant(&b.leadingAnchor(), 0.0);
        gap.setIdentifier(Some(&NSString::from_str(BUTTON_GAP_ID)));
        gap
    } else {
        text.trailingAnchor().constraintEqualToAnchor_constant(&cell.trailingAnchor(), -2.0)
    };
    trailing.setPriority(GIVE_WAY);
    activate(&[leading, trailing, text.centerYAnchor().constraintEqualToAnchor(&cell.centerYAnchor())]);
    // SAFETY: the text field is the cell's subview and lives with it.
    unsafe { cell.setTextField(Some(&text)) };
    Retained::into_super(cell)
}

/// An icon cell's image width and the space after it, in points.
const ICON_WIDTH: f64 = 16.0;
const ICON_GAP: f64 = 4.0;
/// The identifiers of those two constraints, found again by [`icon_room`].
const ICON_WIDTH_ID: &str = "rp.icon.width";
const ICON_GAP_ID: &str = "rp.icon.gap";
/// A row's button's width (and height) and the space before it, in points.
const BUTTON_WIDTH: f64 = 16.0;
const BUTTON_GAP: f64 = 4.0;
/// The identifiers of the row's button and of its two constraints ([`show_button`]).
const BUTTON_ID: &str = "rp.row.button";
const BUTTON_WIDTH_ID: &str = "rp.button.width";
const BUTTON_GAP_ID: &str = "rp.button.gap";

/// The row's button of a cell made with room for one.
fn row_button(view: &NSView) -> Option<Retained<NSButton>> {
    view.subviews().iter().find_map(|v| {
        let id = v.identifier()?;
        if id.to_string() != BUTTON_ID {
            return None;
        }
        v.downcast::<NSButton>().ok()
    })
}

/// Shows `button` at the end of a cell made with room for one (its symbol and tooltip), or
/// hides it: its width and the gap before it go to 0, and the text reaches the cell's end.
fn show_button(view: &NSView, button: Option<RowButton>) {
    let Some(b) = row_button(view) else { return };
    let shown = button.is_some();
    for c in b.constraints().iter().chain(view.constraints().iter()) {
        let Some(id) = c.identifier() else { continue };
        let constant = match id.to_string().as_str() {
            BUTTON_WIDTH_ID => BUTTON_WIDTH,
            BUTTON_GAP_ID => -BUTTON_GAP,
            _ => continue,
        };
        c.setConstant(if shown { constant } else { 0.0 });
    }
    match button {
        Some(RowButton { symbol, tip }) => {
            b.setImage(crate::images::symbol(symbol, &tip).as_deref());
            crate::ui::tooltip(&b, &tip);
            b.setHidden(false);
        }
        None => {
            b.setImage(None);
            crate::ui::tooltip(&b, "");
            b.setHidden(true);
        }
    }
}

/// Gives a [`CellKind::OptionalIcon`] cell's image its room (`room`), or none: its width and the
/// gap after it go to 0, and the text starts where a plain text cell's does.
fn icon_room(view: &NSView, room: bool) {
    let Some(cell) = view.downcast_ref::<NSTableCellView>() else { return };
    // SAFETY: the cell's own subview, set in `make_cell`.
    let Some(image) = (unsafe { cell.imageView() }) else { return };
    // the width sits on the image view, the gap on the cell (their common superview)
    for c in image.constraints().iter().chain(cell.constraints().iter()) {
        let Some(id) = c.identifier() else { continue };
        let id = id.to_string();
        let constant = match id.as_str() {
            ICON_WIDTH_ID => ICON_WIDTH,
            ICON_GAP_ID => -ICON_GAP,
            _ => continue,
        };
        c.setConstant(if room { constant } else { 0.0 });
    }
    image.setHidden(!room);
}

fn fill_cell(view: &NSView, value: CellValue) {
    if let Some(c) = view.downcast_ref::<RPCanvas>() {
        match value {
            CellValue::Bar(bar) => {
                c.set_accessibility("", &bar.text);
                c.set_value(Box::new(bar));
            }
            CellValue::Drawn(v, text) => {
                c.set_accessibility("", &text);
                c.set_value(v);
            }
            _ => {}
        }
        return;
    }
    if let Some(b) = check_box(view) {
        let on = match value {
            CellValue::Check(on, title) => {
                b.setTitle(&NSString::from_str(&title));
                on
            }
            CellValue::RowCheck { on, enabled, name } => {
                crate::ui::accessible_name(&b, &name);
                b.setEnabled(enabled);
                on
            }
            _ => return,
        };
        b.setState(if on { NSControlStateValueOn } else { NSControlStateValueOff });
        return;
    }
    let Some(cell) = view.downcast_ref::<NSTableCellView>() else { return };
    let (image, text) = match value {
        CellValue::Text(t) => (None, t),
        CellValue::IconText(i, t) => (i, t),
        CellValue::Bar(b) => (None, b.text),
        CellValue::Drawn(_, t) => (None, t),
        CellValue::Check(_, t) | CellValue::RowCheck { name: t, .. } => (None, t),
        CellValue::Empty => (None, String::new()),
    };
    // SAFETY: the cell's own subviews, set in `make_cell`.
    if let Some(t) = unsafe { cell.textField() } {
        t.setStringValue(&NSString::from_str(&text));
    }
    // SAFETY: as above.
    if let Some(iv) = unsafe { cell.imageView() } {
        iv.setImage(image.as_deref());
    }
}

/// The check box of a `CellKind::Check` cell view.
fn check_box(view: &NSView) -> Option<Retained<NSButton>> {
    view.downcast_ref::<NSTableCellView>()?.subviews().firstObject()?.downcast::<NSButton>().ok()
}

/// A table of `specs` with `hooks`, in a scroll view; the source must be kept (tables hold
/// their data source and delegate weakly).
pub fn table(
    kind: TableKind,
    specs: Vec<ColumnSpec>,
    hooks: Hooks,
    sort: Option<(usize, bool)>,
    mtm: MainThreadMarker,
) -> (Retained<objc2_app_kit::NSScrollView>, Retained<RPTableView>, Retained<RPTableSource>) {
    let tv = RPTableView::make(mtm);
    let source = build(&tv, kind, specs, hooks, mtm);
    if let Some((i, ascending)) = sort {
        if let Some(s) = source.ivars().specs.get(i).filter(|s| s.sortable) {
            let d = NSSortDescriptor::sortDescriptorWithKey_ascending(
                Some(&NSString::from_str(&s.id)),
                ascending,
            );
            tv.setSortDescriptors(&NSArray::from_retained_slice(&[d]));
        }
    }
    let scroll = scroll(&tv, mtm);
    (scroll, tv, source)
}

/// An outline of `specs` with tree `hooks` (`hooks.children` set). Source lists start
/// expanded. The Add dialog chooses its own initial expansion from Preferences.
pub fn outline(
    kind: TableKind,
    specs: Vec<ColumnSpec>,
    hooks: Hooks,
    source_list: bool,
    mtm: MainThreadMarker,
) -> (Retained<objc2_app_kit::NSScrollView>, Retained<NSOutlineView>, Retained<RPTableSource>) {
    // its keys go to `hooks.key` (the sidebar's Delete Tag)
    let ov: Retained<NSOutlineView> = Retained::into_super(RPOutlineView::make(mtm));
    let source = build(&ov, kind, specs, hooks, mtm);
    if let Some(c) = source.ivars().columns.borrow().first() {
        // SAFETY: the column is the outline's own, kept by the source.
        unsafe { ov.setOutlineTableColumn(Some(c)) };
    }
    ov.setHeaderView(None);
    if source_list {
        ov.setStyle(NSTableViewStyle::SourceList);
        ov.setFloatsGroupRows(false);
        // the system's sidebar row height (it follows System Settings' sidebar icon size and
        // is taller on macOS 26), not the lists' 18 points (D95)
        ov.setRowSizeStyle(objc2_app_kit::NSTableViewRowSizeStyle::Default);
    }
    let scroll = load_outline(&ov, &source, source_list, mtm);
    scroll.setHasHorizontalScroller(false);
    ov.setColumnAutoresizingStyle(
        objc2_app_kit::NSTableViewColumnAutoresizingStyle::FirstColumnOnlyAutoresizingStyle,
    );
    // the outline is still 0 points wide: the column drops to its minimum and then grows with
    // the outline's width (the cells give way meanwhile, `GIVE_WAY`); started at its full
    // width, it would never shrink to a narrower sidebar
    ov.sizeLastColumnToFit();
    (scroll, ov, source)
}

/// A tree that looks like a table (the Files tab's folder tree): tree `hooks` under the
/// columns' header, whose menu shows and hides the columns that may hide, several rows
/// selectable, alternating rows, every folder open. Items keep their identity over reloads
/// (one `NSNumber` per id), so `reloadData` keeps the folders the user closed closed.
pub fn tree_table(
    kind: TableKind,
    specs: Vec<ColumnSpec>,
    hooks: Hooks,
    mtm: MainThreadMarker,
) -> (Retained<objc2_app_kit::NSScrollView>, Retained<NSOutlineView>, Retained<RPTableSource>) {
    let ov = NSOutlineView::new(mtm);
    let source = build(&ov, kind, specs, hooks, mtm);
    if let Some(c) = source.ivars().columns.borrow().first() {
        // SAFETY: the column is the outline's own, kept by the source.
        unsafe { ov.setOutlineTableColumn(Some(c)) };
    }
    // the columns can be dragged into another order; the triangles stay with the first column
    ov.setAllowsColumnReordering(true);
    ov.setStyle(NSTableViewStyle::FullWidth);
    ov.setAllowsMultipleSelection(true);
    ov.setUsesAlternatingRowBackgroundColors(true);
    let scroll = load_outline(&ov, &source, true, mtm);
    (scroll, ov, source)
}

/// Attach the clip view before AppKit can ask for rows. A standalone outline can treat
/// its entire document as visible on expansion, building every cell and then spending
/// minutes tearing down the offscreen rows' constraints when it finally gets a scroller.
fn load_outline(
    ov: &NSOutlineView,
    source: &RPTableSource,
    expand: bool,
    mtm: MainThreadMarker,
) -> Retained<objc2_app_kit::NSScrollView> {
    let scroll = scroll(ov, mtm);
    // SAFETY: the source is the outline's data source and delegate; the caller keeps it.
    unsafe {
        ov.setDataSource(Some(ProtocolObject::from_ref(source)));
        ov.setDelegate(Some(ProtocolObject::from_ref(source)));
    }
    ov.reloadData();
    if expand {
        // SAFETY: nil expands every top-level item and, with true, everything below.
        unsafe { ov.expandItem_expandChildren(None, true) };
    }
    scroll
}

/// Lets go of a table or outline that is being thrown away: its data source, delegate and
/// target (AppKit may keep the view a little longer than the source that served it).
pub fn detach(tv: &NSTableView) {
    // SAFETY: nil data source, delegate and target are allowed; the view asks nothing more.
    unsafe {
        tv.setDataSource(None);
        tv.setDelegate(None);
        tv.setTarget(None);
    }
}

fn scroll(tv: &NSTableView, mtm: MainThreadMarker) -> Retained<objc2_app_kit::NSScrollView> {
    let s = objc2_app_kit::NSScrollView::new(mtm);
    s.setDocumentView(Some(tv));
    s.setHasVerticalScroller(true);
    s.setHasHorizontalScroller(true);
    s.setAutohidesScrollers(true);
    auto(&s);
    s
}

/// Columns, header menu, data source and delegate of `tv`.
fn build(
    tv: &NSTableView,
    kind: TableKind,
    specs: Vec<ColumnSpec>,
    hooks: Hooks,
    mtm: MainThreadMarker,
) -> Retained<RPTableSource> {
    crate::ui::accessible_name(tv, kind.1);
    let is_tree = hooks.children.is_some();
    let source = RPTableSource::new(kind, specs, hooks, mtm);
    *source.ivars().view.borrow_mut() = Weak::from(tv);
    let mut columns = Vec::new();
    for s in &source.ivars().specs {
        let c = NSTableColumn::initWithIdentifier(NSTableColumn::alloc(mtm), &NSString::from_str(&s.id));
        c.setTitle(&NSString::from_str(&s.title));
        // never narrower than its title: a translated header ("Vorhandene Teile") is often
        // longer than the English the default width was made for; room for the sort arrow too
        let title_w = c.headerCell().cellSize().width.ceil() + if s.sortable { 16.0 } else { 6.0 };
        c.setWidth(s.width.max(title_w));
        c.setMinWidth(s.min_width);
        c.setHidden(!s.visible);
        if s.align == Align::Right {
            c.headerCell().setAlignment(NSTextAlignment::Right);
        }
        if s.sortable {
            let d = NSSortDescriptor::sortDescriptorWithKey_ascending(
                Some(&NSString::from_str(&s.id)),
                !s.descending_first,
            );
            c.setSortDescriptorPrototype(Some(&d));
        }
        tv.addTableColumn(&c);
        columns.push(c);
    }
    *source.ivars().columns.borrow_mut() = columns;
    if let Some(h) = tv.headerView() {
        let header_menu = NSMenu::new(mtm);
        source.fill_column_menu(&header_menu);
        // SAFETY: the header keeps its menu.
        unsafe { h.setMenu(Some(&header_menu)) };
    }
    tv.setAllowsMultipleSelection(!is_tree);
    tv.setAllowsColumnReordering(!is_tree);
    tv.setRowHeight(18.0);
    if !is_tree {
        tv.setStyle(NSTableViewStyle::FullWidth);
        tv.setUsesAlternatingRowBackgroundColors(true);
        // SAFETY: the source is the table's data source and delegate; the caller keeps it.
        unsafe {
            tv.setDataSource(Some(ProtocolObject::from_ref(&*source)));
            tv.setDelegate(Some(ProtocolObject::from_ref(&*source)));
        }
    }
    // SAFETY: `doubleClick:` is the source's action; the table keeps its target weakly.
    unsafe {
        tv.setTarget(Some(&source));
        tv.setDoubleAction(Some(sel!(doubleClick:)));
    }
    source
}

define_class!(
    // SAFETY: NSTableView may be subclassed; RPTableView adds no ivars and does not implement Drop.
    #[unsafe(super(NSTableView, NSControl, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "RPTableView"]
    pub struct RPTableView;

    impl RPTableView {
        /// Return opens, ⌫ removes (through the source's `key` hook); other keys as usual.
        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            if !send_key(self, key_of(event)) {
                // SAFETY: NSTableView's own keyDown:, with the same event.
                unsafe { msg_send![super(self), keyDown: event] }
            }
        }

        /// The context menu of the row under the mouse: it joins the selection first.
        #[unsafe(method_id(menuForEvent:))]
        fn menu_for_event(&self, event: &NSEvent) -> Option<Retained<NSMenu>> {
            self.context_menu(event)
        }

        #[unsafe(method(viewDidChangeEffectiveAppearance))]
        fn appearance_changed(&self) {
            // SAFETY: NSView's own method.
            let _: () = unsafe { msg_send![super(self), viewDidChangeEffectiveAppearance] };
            // the state icons have a dark palette
            if let Some(s) = self.source() {
                s.reload_visible();
            }
            // and an icon pack's toolbar icons (D91)
            crate::app::appearance_changed();
        }
    }
);

impl RPTableView {
    fn context_menu(&self, event: &NSEvent) -> Option<Retained<NSMenu>> {
        let source = self.source()?;
        let f = source.ivars().hooks.menu.as_ref()?;
        let p = self.convertPoint_fromView(event.locationInWindow(), None);
        let row = self.rowAtPoint(p);
        if row >= 0 && !self.selectedRowIndexes().containsIndex(row as usize) {
            self.selectRowIndexes_byExtendingSelection(&NSIndexSet::indexSetWithIndex(row as usize), false);
        }
        f(&source.selected())
    }

    fn make(mtm: MainThreadMarker) -> Retained<RPTableView> {
        let this = RPTableView::alloc(mtm).set_ivars(());
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(400.0, 200.0));
        // SAFETY: NSTableView's designated initializer.
        unsafe { msg_send![super(this), initWithFrame: frame] }
    }

    fn source(&self) -> Option<Retained<RPTableSource>> {
        source_of(self)
    }
}

/// A table's or outline's `RPTableSource` (its delegate).
fn source_of(tv: &NSTableView) -> Option<Retained<RPTableSource>> {
    // SAFETY: `delegate` is NSTableView's property; ours is always an RPTableSource.
    let d: Option<Retained<AnyObject>> = unsafe { msg_send![tv, delegate] };
    d.and_then(|d| d.downcast::<RPTableSource>().ok())
}

/// The list's key of a key event: Return or Enter, ⌫ or ⌦.
fn key_of(event: &NSEvent) -> Option<Key> {
    match event.keyCode() {
        36 | 76 => Some(Key::Return),
        49 => Some(Key::Space),
        51 | 117 => Some(Key::Delete),
        _ => None,
    }
}

/// Gives `key` to `tv`'s `key` hook with the selected ids; true when handled.
fn send_key(tv: &NSTableView, key: Option<Key>) -> bool {
    match (key, source_of(tv)) {
        (Some(k), Some(s)) => match &s.ivars().hooks.key {
            Some(f) => f(k, &s.selected()),
            None => false,
        },
        _ => false,
    }
}

define_class!(
    // SAFETY: NSOutlineView may be subclassed; RPOutlineView adds no ivars and does not implement
    // Drop.
    #[unsafe(super(NSOutlineView, NSTableView, NSControl, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "RPOutlineView"]
    pub struct RPOutlineView;

    impl RPOutlineView {
        /// Return and ⌫ through the source's `key` hook (the sidebar's Delete Tag); other keys
        /// as usual.
        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            if !send_key(self, key_of(event)) {
                // SAFETY: NSOutlineView's own keyDown:, with the same event.
                unsafe { msg_send![super(self), keyDown: event] }
            }
        }

        /// ⌘⌫ while the outline has the focus goes to its `key` hook as ⌫ first: the menu bar
        /// would take it as Torrent > Remove, for the list's selection. Not handled (no hook, or
        /// the hook passes), the menu bar gets it as before.
        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, event: &NSEvent) -> bool {
            let ours = is_command_delete(event) && self.has_focus() && send_key(self, Some(Key::Delete));
            // SAFETY: NSOutlineView's own performKeyEquivalent:, with the same event.
            ours || unsafe { msg_send![super(self), performKeyEquivalent: event] }
        }
    }
);

impl RPOutlineView {
    fn make(mtm: MainThreadMarker) -> Retained<RPOutlineView> {
        let this = RPOutlineView::alloc(mtm).set_ivars(());
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(200.0, 200.0));
        // SAFETY: NSOutlineView's designated initializer.
        unsafe { msg_send![super(this), initWithFrame: frame] }
    }

    /// Whether the outline is its window's first responder.
    fn has_focus(&self) -> bool {
        let Some(r) = self.window().and_then(|w| w.firstResponder()) else { return false };
        std::ptr::eq(Retained::as_ptr(&r).cast::<AnyObject>(), (self as *const Self).cast::<AnyObject>())
    }
}

/// ⌘⌫ or ⌘⌦, with no other modifier.
fn is_command_delete(event: &NSEvent) -> bool {
    use objc2_app_kit::NSEventModifierFlags as M;
    let mods = event.modifierFlags() & (M::Command | M::Shift | M::Option | M::Control);
    mods == M::Command && key_of(event) == Some(Key::Delete)
}

#[cfg(test)]
mod tests {
    use super::rows_below;

    #[test]
    fn rows_past_the_end_are_dropped() {
        // the last of three rows was selected and removed
        assert_eq!(rows_below(vec![2], 2), Vec::<usize>::new());
        assert_eq!(rows_below(vec![0, 3, 1, 2], 2), vec![0, 1]);
        assert_eq!(rows_below(vec![0, 1], 0), Vec::<usize>::new());
        // AppKit's count is never negative; if it were, nothing is selected
        assert_eq!(rows_below(vec![0], -1), Vec::<usize>::new());
    }
}
