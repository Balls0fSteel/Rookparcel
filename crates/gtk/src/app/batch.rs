//! Group explicit file selections and short bursts of desktop opens. Only the final
//! Add button (or the preference to skip review) hands anything to the session.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use rookparcel_frontend::add;
use rookparcel_frontend::batch::{Batch, COLLECT_MS, Filter};
use rookparcel_frontend::lang::gtk_mnemonic;
use rookparcel_frontend::options::GuiOptions;
use rookparcel_frontend::{fmt, tr};

use super::{App, add_to_session, error, labels, locked, save_prefs, when_unlocked, with_app};
use crate::table::CountModel;

pub(super) fn install_drop(window: &gtk::ApplicationWindow) {
    let target = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
    target.connect_drop(|_, value, _, _| {
        if locked() {
            return false;
        }
        let Ok(files) = value.get::<gdk::FileList>() else { return false };
        let paths = dropped_files(files.files());
        if paths.is_empty() {
            return false;
        }
        open_files(paths);
        true
    });
    window.add_controller(target);
}

fn torrent_path(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("torrent"))
}

fn dropped_files(files: Vec<gio::File>) -> Vec<PathBuf> {
    files.into_iter().filter_map(|f| f.path()).filter(|p| torrent_path(p)).collect()
}

thread_local! {
    static COLLECTING: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
    static TIMER: RefCell<Option<glib::SourceId>> = const { RefCell::new(None) };
}

/// A desktop may launch once per file. A multi-file command is already a group.
pub(super) fn external(paths: Vec<PathBuf>) {
    if paths.len() != 1 || !torrent_path(&paths[0]) {
        let (torrents, others): (Vec<_>, Vec<_>) = paths.into_iter().partition(|p| torrent_path(p));
        open_files(torrents);
        for path in others {
            open_files(vec![path]);
        }
        return;
    }
    COLLECTING.with(|p| p.borrow_mut().extend(paths));
    let timer = glib::timeout_add_local_once(Duration::from_millis(COLLECT_MS.into()), || {
        TIMER.with(RefCell::take);
        let paths = COLLECTING.with(RefCell::take);
        when_unlocked(move || open_files(paths));
    });
    if let Some(previous) = TIMER.with(|t| t.replace(Some(timer))) {
        previous.remove();
    }
}

fn known(a: &App) -> HashSet<String> {
    a.list.ids().filter_map(|id| a.list.get(id)).map(|st| st.info_hashes.key_hex()).collect()
}

pub(super) fn open_files(paths: Vec<PathBuf>) {
    match paths.as_slice() {
        [] => return,
        [path] => {
            return match std::fs::read(path) {
                Ok(bytes) => super::add_torrent_file(bytes),
                Err(e) => error(&tr!(CannotOpen, path = path.display()), &e.to_string()),
            };
        }
        _ => {}
    }
    let Some((show, setup, keys, handle)) = with_app(|a| {
        let gui = GuiOptions::load(&a.prefs, &a.save_path);
        let setup = add::Setup::new(&gui, &a.prefs, labels(a));
        (gui.show_batch_dialog, setup, known(a), a.handle.clone())
    }) else {
        return;
    };
    // Reading the files and asking a remote server to preview them can take time.
    glib::spawn_future_local(async move {
        let loaded = gio::spawn_blocking(move || {
            Batch::load(paths, setup, |key| keys.contains(key), &handle, crate::remote::is_remote())
        })
        .await;
        super::until_unlocked().await;
        if super::QUITTING.with(Cell::get) || super::CLOSING.with(Cell::get) {
            return;
        }
        let Some(parent) = with_app(|a| a.window.clone()) else { return };
        match loaded {
            Ok(batch) if show => review(&parent, batch),
            Ok(batch) => submit(&batch, batch.skipped_errors()),
            Err(_) => error(tr!(BatchTitle), tr!(BatchUnreadable)),
        }
    });
}

fn submit(batch: &Batch, mut issues: Vec<String>) {
    let Some(errors) = with_app(|a| {
        let gui = GuiOptions::load(&a.prefs, &a.save_path);
        let keys = known(a);
        let (pending, errors) = batch.submit(&gui, &mut a.prefs, &mut a.checks, |key| keys.contains(key));
        for p in pending {
            if p.top {
                a.queue_top.insert(p.key);
            }
            add_to_session(a, p.params);
        }
        save_prefs(a);
        errors
    }) else {
        return;
    };
    issues.extend(errors);
    if !issues.is_empty() {
        error(tr!(BatchTitle), &issues.join("\n"));
    }
}

struct Defaults {
    folder: gtk::Entry,
    label: gtk::Entry,
    start: gtk::CheckButton,
    top: gtk::CheckButton,
    sequential: gtk::CheckButton,
    first_last: gtk::CheckButton,
    skip: gtk::CheckButton,
}

impl Defaults {
    fn new(window: &gtk::Window, batch: &Batch, body: &gtk::Box) -> Self {
        let defaults = &batch.defaults;
        let (save_row, folder) = crate::add::save_entry(window, &batch.setup.save_dirs);
        folder.set_text(&defaults.save_path);
        let (label_row, label) = crate::add::entry_with_choices(&batch.setup.labels, tr!(AddLabel));
        label.set_hexpand(true);
        label.set_text(&defaults.label);
        let grid = gtk::Grid::builder().row_spacing(6).column_spacing(12).build();
        for (i, title, entry, row) in
            [(0, tr!(AddSaveIn), &folder, save_row), (1, tr!(AddLabel), &label, label_row)]
        {
            let caption = gtk::Label::with_mnemonic(&gtk_mnemonic(title));
            caption.set_mnemonic_widget(Some(entry));
            caption.set_xalign(0.);
            grid.attach(&caption, 0, i, 1, 1);
            grid.attach(&row, 1, i, 1, 1);
        }
        body.append(&grid);
        let check = |title: &str, active| {
            let b = gtk::CheckButton::with_mnemonic(&gtk_mnemonic(title));
            b.set_active(active);
            b
        };
        let start = check(tr!(BatchStart), defaults.start);
        body.append(&start);
        let top = check(tr!(AddTopOfQueue), defaults.top_of_queue);
        let sequential = check(tr!(AddSequential), defaults.sequential);
        let first_last = check(tr!(AddFirstLast), defaults.first_last);
        let skip = check(tr!(AddSkipCheck), defaults.skip_hash_check);
        let extra = gtk::Box::new(gtk::Orientation::Vertical, 4);
        for button in [&top, &sequential, &first_last, &skip] {
            extra.append(button);
        }
        let more = gtk::Expander::new(Some(tr!(BatchMore)));
        more.set_child(Some(&extra));
        body.append(&more);
        Self { folder, label, start, top, sequential, first_last, skip }
    }

    fn apply(&self, batch: &mut Batch, window: &gtk::Window) -> bool {
        let d = &mut batch.defaults;
        d.save_path = match add::draft_folder(&self.folder.text()) {
            Ok(path) => path,
            Err(e) => {
                gtk::AlertDialog::builder().message(e).modal(true).build().show(Some(window));
                self.folder.grab_focus();
                return false;
            }
        };
        d.label = self.label.text().trim().to_owned();
        d.start = self.start.is_active();
        d.top_of_queue = self.top.is_active();
        d.sequential = self.sequential.is_active();
        d.first_last = self.first_last.is_active();
        d.skip_hash_check = self.skip.is_active();
        true
    }
}

struct Review {
    window: glib::WeakRef<gtk::Window>,
    batch: RefCell<Batch>,
    defaults: Defaults,
    filters: [gtk::ToggleButton; 4],
    filter: Cell<Filter>,
    visible: RefCell<Vec<usize>>,
    model: CountModel,
    warning: gtk::Label,
    summary: gtk::Label,
    add: gtk::Button,
    review: gtk::Button,
}

fn review(parent: &gtk::ApplicationWindow, batch: Batch) {
    let window = gtk::Window::builder()
        .title(tr!(BatchTitle))
        .transient_for(parent)
        .modal(true)
        .default_width(760)
        .default_height(540)
        .build();
    super::lock_key(&window);
    let body = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(10)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(12)
        .margin_end(12)
        .build();
    window.set_child(Some(&body));
    let defaults = Defaults::new(&window, &batch, &body);
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    bar.add_css_class("linked");
    let filters = Filter::ALL.map(|_| gtk::ToggleButton::new());
    for (i, b) in filters.iter().enumerate() {
        if i != 0 {
            b.set_group(Some(&filters[0]));
        }
        bar.append(b);
    }
    filters[0].set_active(true);
    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    actions.append(&bar);
    let review = gtk::Button::with_label(tr!(BatchReview));
    review.set_hexpand(true);
    review.set_halign(gtk::Align::End);
    actions.append(&review);
    body.append(&actions);
    let d = Rc::new(Review {
        window: window.downgrade(),
        batch: RefCell::new(batch),
        defaults,
        filters,
        filter: Cell::new(Filter::All),
        visible: RefCell::default(),
        model: CountModel::default(),
        warning: gtk::Label::new(Some(tr!(BatchWarning))),
        summary: gtk::Label::new(None),
        add: gtk::Button::new(),
        review,
    });
    for (filter, button) in Filter::ALL.into_iter().zip(&d.filters) {
        let weak = Rc::downgrade(&d);
        button.connect_toggled(move |b| {
            if let Some(d) = weak.upgrade().filter(|_| b.is_active()) {
                d.filter.set(filter);
                d.refresh();
            }
        });
    }
    let list = d.list();
    body.append(
        &gtk::ScrolledWindow::builder()
            .child(&list)
            .has_frame(true)
            .min_content_height(120)
            .vexpand(true)
            .build(),
    );
    d.warning.set_xalign(0.);
    d.warning.set_wrap(true);
    d.warning.add_css_class("warning");
    body.append(&d.warning);
    let weak = Rc::downgrade(&d);
    d.defaults.skip.connect_toggled(move |_| {
        if let Some(d) = weak.upgrade() {
            d.update_summary();
        }
    });
    let footer = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    d.summary.set_hexpand(true);
    d.summary.set_xalign(0.);
    d.summary.set_wrap(true);
    footer.append(&d.summary);
    let cancel = gtk::Button::with_label(tr!(BtnCancel));
    footer.append(&cancel);
    d.add.add_css_class("suggested-action");
    footer.append(&d.add);
    body.append(&footer);
    window.set_default_widget(Some(&d.add));
    let keys = gtk::ShortcutController::new();
    keys.add_shortcut(gtk::Shortcut::new(
        gtk::ShortcutTrigger::parse_string("Escape"),
        Some(gtk::NamedAction::new("window.close")),
    ));
    window.add_controller(keys);
    let w = window.downgrade();
    cancel.connect_clicked(move |_| {
        if let Some(w) = w.upgrade() {
            w.close();
        }
    });
    let weak = Rc::downgrade(&d);
    d.review.connect_clicked(move |_| {
        let Some(d) = weak.upgrade() else { return };
        let selected = d.batch.borrow().selected();
        d.edit(selected.into_iter());
    });
    let weak = Rc::downgrade(&d);
    d.add.connect_clicked(move |_| {
        let Some(d) = weak.upgrade() else { return };
        let Some(w) = d.window.upgrade() else { return };
        if !locked() && d.defaults.apply(&mut d.batch.borrow_mut(), &w) {
            w.close();
            submit(&d.batch.borrow(), Vec::new());
        }
    });
    d.refresh();
    window.present();
}

impl Review {
    fn refresh(&self) {
        let batch = self.batch.borrow();
        for (f, button) in Filter::ALL.into_iter().zip(&self.filters) {
            button.set_label(&batch.filter_text(f));
        }
        let visible = batch.visible(self.filter.get());
        let count = visible.len();
        self.visible.replace(visible);
        self.model.splice(0, self.model.n_items() as usize, count);
        self.update_summary();
    }

    fn update_summary(&self) {
        let batch = self.batch.borrow();
        self.warning.set_visible(batch.skips_hash_check(self.defaults.skip.is_active()));
        self.summary.set_text(&batch.summary());
        self.add.set_label(&batch.add_text());
        let any = batch.rows.iter().any(|r| r.checked);
        self.add.set_sensitive(any);
        self.review.set_sensitive(any);
    }

    /// The list owns the draft. Rebinding after a filter change always looks up
    /// the original row index, including when a hidden torrent remains checked.
    fn list(self: &Rc<Self>) -> gtk::ListView {
        let factory = gtk::SignalListItemFactory::new();
        let d = self.clone();
        factory.connect_bind(move |_, obj| {
            let item = obj.downcast_ref::<gtk::ListItem>().unwrap();
            let index = d.visible.borrow()[item.position() as usize];
            item.set_child(Some(&d.row(index)));
        });
        let model = gtk::NoSelection::new(Some(self.model.clone()));
        let list = gtk::ListView::new(Some(model), Some(factory));
        list.set_show_separators(true);
        let d = self.clone();
        list.connect_activate(move |_, pos| {
            let index = d.visible.borrow()[pos as usize];
            d.edit(vec![index].into_iter());
        });
        list
    }

    fn row(self: &Rc<Self>, index: usize) -> gtk::Box {
        let batch = self.batch.borrow();
        let row = &batch.rows[index];
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        line.set_sensitive(!row.skipped());
        let check = gtk::CheckButton::new();
        check.set_active(row.checked);
        check.update_property(&[gtk::accessible::Property::Label(&row.name)]);
        let weak = Rc::downgrade(self);
        check.connect_toggled(move |b| {
            if let Some(d) = weak.upgrade() {
                d.batch.borrow_mut().set_checked(index, b.is_active());
                d.update_summary();
            }
        });
        line.append(&check);
        let name = gtk::Label::new(Some(&row.name));
        name.set_xalign(0.);
        name.set_ellipsize(gtk::pango::EllipsizeMode::End);
        name.set_single_line_mode(true);
        name.set_hexpand(true);
        name.set_tooltip_text(Some(&row.name));
        line.append(&name);
        let size = gtk::Label::new(Some(&fmt::size(row.size)));
        size.set_width_chars(10);
        size.set_xalign(1.);
        line.append(&size);
        let text = row.status.text();
        let status = gtk::Label::new(Some(&text));
        status.set_ellipsize(gtk::pango::EllipsizeMode::End);
        status.set_single_line_mode(true);
        status.set_width_chars(18);
        status.set_max_width_chars(18);
        status.set_xalign(0.);
        status.set_tooltip_text(Some(&text));
        line.append(&status);
        let edit = gtk::Button::with_label(tr!(BatchEdit));
        let weak = Rc::downgrade(self);
        edit.connect_clicked(move |_| {
            if let Some(d) = weak.upgrade() {
                d.edit(vec![index].into_iter());
            }
        });
        line.append(&edit);
        if !row.custom() {
            return line;
        }
        // Keep the name and Edit button in view even in a narrow window.
        let group = gtk::Box::new(gtk::Orientation::Vertical, 2);
        group.append(&line);
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        actions.set_margin_start(26);
        let custom = gtk::Label::new(Some(tr!(BatchCustom)));
        custom.add_css_class("accent");
        actions.append(&custom);
        let reset = gtk::Button::with_label(tr!(BatchReset));
        let weak = Rc::downgrade(self);
        reset.connect_clicked(move |_| {
            if let Some(d) = weak.upgrade() {
                d.batch.borrow_mut().reset(index);
                d.refresh();
            }
        });
        actions.append(&reset);
        group.append(&actions);
        group
    }

    fn edit(self: &Rc<Self>, mut selected: std::vec::IntoIter<usize>) {
        let Some(index) = selected.next() else { return };
        let Some(window) = self.window.upgrade() else { return };
        let mut batch = self.batch.borrow_mut();
        if locked() || batch.rows[index].skipped() || !self.defaults.apply(&mut batch, &window) {
            return;
        }
        let Some(ti) = batch.rows[index].ti.clone() else { return };
        let mut setup = batch.setup.clone();
        setup.draft = Some(Box::new(batch.choice(index)));
        drop(batch);
        let weak = Rc::downgrade(self);
        crate::add::show(&window, &ti, setup, move |choice| {
            // Cancel stops the walk and keeps the drafts saved so far.
            if let (Some(d), Some(choice)) = (weak.upgrade(), choice) {
                d.batch.borrow_mut().edit(index, choice);
                d.refresh();
                d.edit(selected);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drop_preserves_torrent_order_and_ignores_unrelated_files() {
        let files = ["a.TORRENT", "notes", "b.torrent.bak", "c.torrent"].map(gio::File::for_path);
        let paths = dropped_files(files.to_vec());
        assert_eq!(paths.len(), 2);
        assert!(paths[0].ends_with("a.TORRENT"));
        assert!(paths[1].ends_with("c.torrent"));
    }
}
