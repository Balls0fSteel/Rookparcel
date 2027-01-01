//! One draft per file group. The table addresses rows by their original index, even
//! while filtered. A sheet edits a copy of one choice and only Save replaces it.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSBorderType, NSButton, NSComboBox, NSLayoutConstraintOrientation, NSScrollView, NSSegmentSwitchTracking,
    NSSegmentedControl, NSStackView, NSTableColumnResizingOptions, NSTableViewColumnAutoresizingStyle,
    NSTextField, NSWindow,
};
use objc2_foundation::NSSize;
use rookparcel_frontend::add::draft_folder;
use rookparcel_frontend::app::AddRequest;
use rookparcel_frontend::batch::{Batch, Filter};
use rookparcel_frontend::{fmt, tr};

use super::{NOTHING, Observer, add, cmd};
use crate::app::{apply, with_core};
use crate::table::{self, Align, CellKind, CellValue, ColumnSpec, Hooks, Key, RPTableSource, TableKind};
use crate::ui::{self, layout, ns};

const ADD: u8 = 1;
const CANCEL: u8 = 2;
const CLOSED: u8 = 3;
const BROWSE: u8 = 4;
const MORE: u8 = 5;
const FILTER: u8 = 6;
const EDIT: u8 = 7;
const RESET: u8 = 8;
const REVIEW: u8 = 9;
const UPDATE: u8 = 10;
const TOGGLE: u8 = 11;

pub(super) fn open(paths: Vec<PathBuf>) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let Some((batch, review, remote)) =
        with_core(|c| (c.load_batch(paths), c.gui_options().show_batch_dialog, c.is_remote()))
    else {
        return;
    };
    if review {
        show(batch, remote, mtm);
    } else {
        let skipped = batch.skipped_errors();
        submit(batch, skipped, mtm);
    }
}

fn submit(batch: Batch, mut errors: Vec<String>, mtm: MainThreadMarker) {
    if let Some(failed) = with_core(|c| c.submit_batch(batch)) {
        errors.extend(failed);
        if !errors.is_empty() {
            super::tell(None, ui::Style::Warning, tr!(BatchTitle), &errors.join("\n"), mtm);
        }
    }
}

struct Dialog {
    id: u16,
    window: Retained<NSWindow>,
    observer: Observer,
    batch: RefCell<Option<Batch>>,
    visible: RefCell<Vec<usize>>,
    source: Retained<RPTableSource>,
    save: Retained<NSComboBox>,
    label: Retained<NSComboBox>,
    start: Retained<NSButton>,
    more: Retained<NSButton>,
    options: Retained<NSStackView>,
    top: Retained<NSButton>,
    sequential: Retained<NSButton>,
    first_last: Retained<NSButton>,
    skip: Retained<NSButton>,
    warning: Retained<NSTextField>,
    filters: Retained<NSSegmentedControl>,
    edit: Retained<NSButton>,
    reset: Retained<NSButton>,
    review: Retained<NSButton>,
    summary: Retained<NSTextField>,
    add: Retained<NSButton>,
}

fn show(batch: Batch, remote: bool, mtm: MainThreadMarker) {
    let id = super::new_id();
    let defaults = &batch.defaults;
    let save = add::combo(&batch.setup.save_dirs, &defaults.save_path, cmd(id, NOTHING), mtm);
    let label = add::combo(&batch.setup.labels, &defaults.label, cmd(id, NOTHING), mtm);
    layout::stretch(&save);
    layout::stretch(&label);
    ui::accessible_name(&save, tr!(AddSaveIn));
    ui::accessible_name(&label, tr!(AddLabel));
    let browse = ui::button("…", cmd(id, BROWSE), mtm);
    ui::accessible_name(&browse, tr!(AddPickFolder));
    ui::tooltip(&browse, &ui::text(tr!(AddPickFolder)));
    browse.setEnabled(!remote);
    let form = layout::grid(
        &[
            vec![Some(&ui::label_tr(tr!(AddSaveIn), mtm)), Some(&layout::hstack(&[&save, &browse], mtm))],
            vec![Some(&ui::label_tr(tr!(AddLabel), mtm)), Some(&label)],
        ],
        mtm,
    );
    layout::label_column(&form);
    let check = |text: &str, on| ui::check(&ui::text(text), on, cmd(id, NOTHING), mtm);
    let start = check(tr!(BatchStart), defaults.start);
    let more = ui::check(&ui::text(tr!(BatchMore)), false, cmd(id, MORE), mtm);
    let basic = layout::hstack(&[&start, &layout::spacer(mtm), &more], mtm);
    let top = check(tr!(AddTopOfQueue), defaults.top_of_queue);
    let sequential = check(tr!(AddSequential), defaults.sequential);
    let first_last = check(tr!(AddFirstLast), defaults.first_last);
    let skip = ui::check(&ui::text(tr!(AddSkipCheck)), defaults.skip_hash_check, cmd(id, UPDATE), mtm);
    let warning = ui::wrapping_label(&ui::text(tr!(BatchWarning)), mtm);
    warning.setHidden(true);
    warning.setPreferredMaxLayoutWidth(620.0);
    let options = layout::vstack(&[&top, &sequential, &first_last, &skip], mtm);
    // Keep the collapsible view inside a stack without fixed edge constraints.
    let settings = layout::vstack(&[&basic, &options, &warning], mtm);
    layout::activate(&[basic.widthAnchor().constraintEqualToAnchor(&settings.widthAnchor())]);
    options.setHidden(true);

    let filters = NSSegmentedControl::new(mtm);
    filters.setSegmentCount(Filter::ALL.len() as isize);
    filters.setTrackingMode(NSSegmentSwitchTracking::SelectOne);
    filters.setSelectedSegment(0);
    ui::auto(&filters);
    ui::target::wire(&filters, cmd(id, FILTER), mtm);
    let filter_bar = layout::hstack(&[&filters, &layout::spacer(mtm)], mtm);

    let edit = ui::button_tr(tr!(BatchEdit), cmd(id, EDIT), mtm);
    let reset = ui::button_tr(tr!(BatchReset), cmd(id, RESET), mtm);
    let review = ui::button_tr(tr!(BatchReview), cmd(id, REVIEW), mtm);
    let tools = layout::hstack(&[&edit, &reset, &layout::spacer(mtm), &review], mtm);
    let summary = ui::label(&batch.summary(), mtm);
    let add = ui::button(&batch.add_text(), cmd(id, ADD), mtm);
    let cancel = ui::button_tr(tr!(BtnCancel), cmd(id, CANCEL), mtm);
    let footer = super::buttons(&[&summary], &cancel, &add, mtm);

    // Data source and actions only keep weak references. The command handler
    // owns the window until Cancel, close or Add takes the batch.
    let d = Rc::new_cyclic(|weak| {
        let (scroll, source) = list(id, weak, mtm);
        let root = super::column(&[&form, &settings, &filter_bar, &scroll, &tools, &footer], mtm);
        root.setSpacing(12.0);
        let window =
            super::window(&ui::text(tr!(BatchTitle)), &root, Some(NSSize::new(790.0, 560.0)), true, mtm);
        super::focus_first(&window, &filters);
        let observer = super::on_close(&window, id, CLOSED);
        Dialog {
            id,
            window,
            observer,
            batch: RefCell::new(Some(batch)),
            visible: RefCell::new(Vec::new()),
            source,
            save,
            label,
            start,
            more,
            options,
            top,
            sequential,
            first_last,
            skip,
            warning,
            filters,
            edit,
            reset,
            review,
            summary,
            add,
        }
    });
    let handler = d.clone();
    super::set_handler(id, move |act| handler.act(act));
    d.refresh();
    d.window.center();
    d.window.makeKeyAndOrderFront(None);
    super::test_accept(id, ADD);
}

/// Batch::visible returns indices in file order. A filtered-out highlight
/// must disappear instead of silently pointing to the next visible torrent.
fn positions_of(visible: &[usize], ids: &[u64]) -> Vec<usize> {
    ids.iter().filter_map(|&i| visible.binary_search(&(i as usize)).ok()).collect()
}

fn list(
    id: u16,
    weak: &std::rc::Weak<Dialog>,
    mtm: MainThreadMarker,
) -> (Retained<NSScrollView>, Retained<RPTableSource>) {
    let mut check = ColumnSpec::text("check", "", 28.0);
    check.kind = CellKind::Check;
    let mut name = ColumnSpec::text("name", &ui::text(tr!(ColName)), 345.0);
    name.min_width = 140.0;
    let mut size = ColumnSpec::text("size", &ui::text(tr!(ColSize)), 92.0);
    size.align = Align::Right;
    // Measure the translated reasons once per dialog. A fixed width cut off
    // the Macedonian and Bulgarian descriptions of unreadable files.
    let status_width = [
        tr!(BatchExisting),
        tr!(BatchDuplicate),
        tr!(BatchInvalid),
        tr!(BatchUnreadable),
        tr!(BatchUnavailable),
        &format!("{} · {}", tr!(BatchReady), tr!(BatchCustom)),
        &format!("{} · {}", tr!(BatchHeld), tr!(BatchCustom)),
    ]
    .into_iter()
    .map(|s| ui::label(s, mtm).intrinsicContentSize().width + 8.0)
    .fold(220.0, f64::max);
    let status = ColumnSpec::text("status", &ui::text(tr!(BatchStatus)), status_width);
    let mut columns = vec![check, name, size, status];
    for c in &mut columns {
        c.hideable = false;
    }

    let rows = weak.clone();
    let cell = weak.clone();
    let mut hooks = Hooks::flat(
        move || rows.upgrade().map_or(0, |d| d.visible.borrow().len()),
        move |row, col, _| cell.upgrade().map_or(CellValue::Empty, |d| d.cell(row as usize, col)),
    );
    let ids = weak.clone();
    hooks.id = Box::new(move |row| ids.upgrade()?.visible.borrow().get(row).map(|&i| i as u64));
    let positions = weak.clone();
    hooks.rows_of = Box::new(move |ids| {
        let Some(d) = positions.upgrade() else { return vec![] };
        positions_of(&d.visible.borrow(), ids)
    });
    let toggle = weak.clone();
    hooks.check = Some(Box::new(move |(i, checked)| {
        let Some(d) = toggle.upgrade() else { return };
        if let Some(b) = d.batch.borrow_mut().as_mut() {
            b.set_checked(i as usize, checked);
        }
        d.update();
    }));
    hooks.selection = Some(Box::new(move |_| super::act(id, UPDATE)));
    hooks.activate = Some(Box::new(move |_| super::act(id, EDIT)));
    hooks.key = Some(Box::new(move |key, _| {
        match key {
            Key::Space => super::act(id, TOGGLE),
            Key::Return => super::act(id, EDIT),
            Key::Delete => return false,
        }
        true
    }));
    let (scroll, table, source) =
        table::table(TableKind("batch", tr!(BatchTitle)), columns, hooks, None, mtm);
    // Give spare width to filenames. AppKit otherwise shrinks the last column
    // until even the hold status disappears at the minimum window width.
    for (i, column) in table.tableColumns().iter().enumerate() {
        if i != 1 {
            column.setResizingMask(NSTableColumnResizingOptions::UserResizingMask);
        }
    }
    table.setColumnAutoresizingStyle(NSTableViewColumnAutoresizingStyle::UniformColumnAutoresizingStyle);
    table.setAllowsMultipleSelection(false);
    table.setAllowsColumnReordering(false);
    table.setRowHeight(23.0);
    scroll.setBorderType(NSBorderType::BezelBorder);
    scroll.setContentHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Vertical);
    layout::min_width(&scroll, 320.0 + status_width);
    layout::activate(&[scroll.heightAnchor().constraintGreaterThanOrEqualToConstant(120.0)]);
    (scroll, source)
}

impl Dialog {
    fn cell(&self, row: usize, col: usize) -> CellValue {
        let batch = self.batch.borrow();
        let Some(b) = batch.as_ref() else { return CellValue::Empty };
        let Some(&i) = self.visible.borrow().get(row) else { return CellValue::Empty };
        let r = &b.rows[i];
        match col {
            0 => CellValue::RowCheck { on: r.checked, enabled: !r.skipped(), name: r.name.clone() },
            1 => CellValue::Text(r.name.clone()),
            2 if r.key.is_empty() => CellValue::Empty,
            2 => CellValue::Text(fmt::size(r.size)),
            _ if r.custom() => CellValue::Text(format!("{} · {}", r.status.text(), tr!(BatchCustom))),
            _ => CellValue::Text(r.status.text()),
        }
    }

    fn current(&self, b: &Batch) -> Option<usize> {
        let i = *self.source.selected().first()? as usize;
        (!b.rows.get(i)?.skipped()).then_some(i)
    }

    fn update(&self) {
        let batch = self.batch.borrow();
        let Some(b) = batch.as_ref() else { return };
        let current = self.current(b);
        self.edit.setEnabled(current.is_some());
        self.reset.setEnabled(current.is_some_and(|i| b.rows[i].custom()));
        let any = !b.selected().is_empty();
        self.review.setEnabled(any);
        self.add.setEnabled(any);
        self.add.setTitle(&ns(&b.add_text()));
        self.summary.setStringValue(&ns(&b.summary()));
        let warn = b.skips_hash_check(ui::checked(&self.skip));
        if self.warning.isHidden() == warn {
            self.warning.setHidden(!warn);
            self.fit();
        }
    }

    fn fit(&self) {
        if let Some(view) = self.window.contentView() {
            let min = view.fittingSize();
            self.window.setContentMinSize(min);
            let size = self.window.contentLayoutRect().size;
            if size.height < min.height || size.width < min.width {
                self.window
                    .setContentSize(NSSize::new(size.width.max(min.width), size.height.max(min.height)));
            }
        }
    }

    fn refresh(&self) {
        let idx = self.filters.selectedSegment().max(0) as usize;
        if let Some(b) = self.batch.borrow().as_ref() {
            for (i, filter) in Filter::ALL.into_iter().enumerate() {
                self.filters.setLabel_forSegment(&ns(&b.filter_text(filter)), i as isize);
            }
            *self.visible.borrow_mut() = b.visible(Filter::ALL[idx]);
        }
        self.source.reload_keep_selection();
        self.update();
        // The filter labels (including counts) are filled after window creation.
        self.fit();
    }

    fn act(self: &Rc<Self>, action: u8) {
        let Some(mtm) = MainThreadMarker::new() else { return };
        if crate::lock::is_locked() && action != CLOSED {
            return;
        }
        match action {
            CANCEL | CLOSED => self.finish(false, action == CANCEL, mtm),
            BROWSE => self.browse(mtm),
            MORE => {
                self.options.setHidden(!ui::checked(&self.more));
                self.fit();
            }
            FILTER => self.refresh(),
            UPDATE => self.update(),
            TOGGLE | RESET => {
                if let Some(b) = self.batch.borrow_mut().as_mut() {
                    let Some(i) = self.current(b) else { return };
                    if action == RESET {
                        b.reset(i);
                    } else {
                        b.set_checked(i, !b.rows[i].checked);
                    }
                }
                self.refresh();
            }
            ADD | EDIT | REVIEW => {
                if !self.read_defaults(mtm) {
                    return;
                }
                let indices = {
                    let batch = self.batch.borrow();
                    let Some(b) = batch.as_ref() else { return };
                    if action == EDIT { self.current(b).into_iter().collect() } else { b.selected() }
                };
                if indices.is_empty() {
                    return;
                }
                if action == ADD {
                    self.finish(true, true, mtm);
                } else {
                    self.next(indices.into_iter(), mtm);
                }
            }
            _ => {}
        }
    }

    fn read_defaults(&self, mtm: MainThreadMarker) -> bool {
        let folder = match draft_folder(&ui::value(&self.save)) {
            Ok(folder) => folder,
            Err(error) => {
                super::tell(Some(&self.window), ui::Style::Warning, &error, "", mtm);
                self.window.makeFirstResponder(Some(&self.save));
                return false;
            }
        };
        let mut batch = self.batch.borrow_mut();
        let Some(b) = batch.as_mut() else { return false };
        let d = &mut b.defaults;
        d.save_path = folder;
        d.label = ui::value(&self.label).trim().to_owned();
        d.start = ui::checked(&self.start);
        d.top_of_queue = ui::checked(&self.top);
        d.sequential = ui::checked(&self.sequential);
        d.first_last = ui::checked(&self.first_last);
        d.skip_hash_check = ui::checked(&self.skip);
        true
    }

    fn next(self: &Rc<Self>, mut remaining: std::vec::IntoIter<usize>, mtm: MainThreadMarker) {
        let Some(i) = remaining.next() else { return };
        let req = {
            let batch = self.batch.borrow();
            let Some(b) = batch.as_ref() else { return };
            AddRequest::draft(b, i)
        };
        let weak = Rc::downgrade(self);
        let draft = add::Draft {
            parent: self.window.clone(),
            done: Box::new(move |choice| {
                // Cancel stops the sequence, preserving earlier saves.
                let (Some(d), Some(choice)) = (weak.upgrade(), choice) else { return };
                if let Some(b) = d.batch.borrow_mut().as_mut() {
                    b.edit(i, choice);
                }
                d.refresh();
                d.next(remaining, mtm);
            }),
        };
        add::editor(req, Some(draft), mtm);
    }

    fn browse(self: &Rc<Self>, mtm: MainThreadMarker) {
        let pick = ui::Pick {
            folders: true,
            start: Some(PathBuf::from(ui::value(&self.save).trim())).filter(|p| p.is_dir()),
            message: ui::text(tr!(AddPickFolder)),
            ..ui::Pick::default()
        };
        let weak = Rc::downgrade(self);
        super::open_panel(
            Some(&self.window),
            pick,
            move |paths| {
                if let (Some(d), Some(p)) = (weak.upgrade(), paths.first()) {
                    d.save.setStringValue(&ns(&p.to_string_lossy()));
                }
            },
            mtm,
        );
    }

    fn finish(&self, confirm: bool, close: bool, mtm: MainThreadMarker) {
        let Some(batch) = self.batch.take() else { return };
        super::forget(&self.observer);
        super::retire(self.id);
        if close {
            self.window.close();
        }
        if confirm {
            submit(batch, vec![], mtm);
            apply(with_core(|c| c.events()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reloading_a_filter_keeps_the_same_torrent_or_clears_the_highlight() {
        assert_eq!(positions_of(&[2, 5, 6], &[5]), [1]);
        assert!(positions_of(&[2, 6], &[5]).is_empty());
        assert_eq!(positions_of(&[5], &[5]), [0]);
    }
}
