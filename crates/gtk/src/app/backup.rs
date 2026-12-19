//! File > Export/Import's Export Backup and Import Backup (D109, `docs/work/backup.md`): the
//! dialog and the wizard's pages. What they offer, check and do is
//! [`rookparcel_frontend::backup::wizard`]'s, called in its order; the slow steps (reading and
//! writing the zip, a new profile's files) run on a worker thread, so the window stays live.
//!
//! The wizard's pages, as the Setup Guide's are drawn (`crate::setup_guide`): where the backup
//! is; the guide for exporting first (a backup from elsewhere); a refused backup's report; what
//! the backup is, with its warnings; its folders on this computer, when they need choosing; how
//! to import it. Back goes to the page before, as it was left.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};
use rookparcel_frontend::app::{Dirs, Os, dirs_for};
use rookparcel_frontend::backup::paths::Root;
use rookparcel_frontend::backup::wizard::{self, Opened, Refusal, Source, Target};
use rookparcel_frontend::backup::{self, Backup, Gui, Layout};
use rookparcel_frontend::lang::{self, gtk_mnemonic};
use rookparcel_frontend::prefs::Prefs;
use rookparcel_frontend::{profile, tr};

use super::{
    PROFILES_MENU, add_to_session, fill_profiles, info, lock_key, now_hms, open_uri, quit_app,
    refresh_details, save_prefs, start_profile, store_window, ui, unix_now, with_app,
};
use crate::paths;

/// How long Export waits for the engine to write the torrents' state before it reads what is on
/// disk anyway.
const RESUME_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// What waits for the engine's `ResumeDataSaved`: an export, by its number (so an older export's
/// timeout leaves a newer one waiting).
type Waiting = Option<(u64, Box<dyn FnOnce()>)>;

thread_local! {
    static RESUME_WAIT: RefCell<Waiting> = const { RefCell::new(None) };
    static RESUME_NEXT: Cell<u64> = const { Cell::new(0) };
}

/// This profile's folders, as `crate::paths` has them.
fn this_dirs() -> Dirs {
    Dirs {
        config: paths::config_dir(),
        settings: paths::config_dir(),
        data: paths::data_dir(),
        root: paths::config_root(),
    }
}

/// This profile's files, for the export, Replace and the start's [`wizard::after_start`].
pub(super) fn this_layout() -> Layout {
    let p = profile::current();
    Layout::from_dirs(Gui::Gtk, &this_dirs(), p.portable_root.clone(), p.name.clone())
}

/// The new profile `name`'s files (Import Backup's "Make a new profile from it").
fn new_layout(name: &str) -> Layout {
    let p = profile::current();
    let portable = p.portable_root.clone();
    let dirs = dirs_for("gtk", Os::current(), Some(name), portable.as_deref(), |k| std::env::var_os(k));
    Layout::from_dirs(Gui::Gtk, &dirs, portable, Some(name.to_owned()))
}

/// The engine has written every torrent's resume data (`Alert::ResumeDataSaved`).
pub(super) fn resume_data_saved() {
    if let Some((_, then)) = RESUME_WAIT.with(RefCell::take) {
        then();
    }
}

/// Runs `then` once the engine has written every torrent's resume data, or after
/// [`RESUME_TIMEOUT`].
fn after_resume_data(then: impl FnOnce() + 'static) {
    let n = RESUME_NEXT.with(|c| {
        c.set(c.get() + 1);
        c.get()
    });
    RESUME_WAIT.with(|w| *w.borrow_mut() = Some((n, Box::new(then))));
    glib::timeout_add_local_once(RESUME_TIMEOUT, move || {
        let waiting = RESUME_WAIT.with(|w| w.borrow().as_ref().is_some_and(|(m, _)| *m == n));
        if waiting {
            resume_data_saved();
        }
    });
}

// ---- widgets ------------------------------------------------------------------------------

fn text(s: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(s));
    l.set_xalign(0.0);
    l.set_wrap(true);
    l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    l
}

/// A page's title, bold.
fn heading(s: &str) -> gtk::Label {
    let l = text(&lang::plain(s));
    let attrs = gtk::pango::AttrList::new();
    attrs.insert(gtk::pango::AttrInt::new_weight(gtk::pango::Weight::Bold));
    l.set_attributes(Some(&attrs));
    l
}

/// The smaller text under a choice.
fn note(s: &str) -> gtk::Label {
    let l = text(s);
    l.add_css_class("dim-label");
    l.set_margin_start(28);
    l
}

fn button(s: &str) -> gtk::Button {
    gtk::Button::with_mnemonic(&gtk_mnemonic(s))
}

fn vbox(spacing: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Vertical, spacing)
}

/// The zip files, for the file pickers.
fn zip_filters() -> gio::ListStore {
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("*.zip"));
    filter.add_suffix("zip");
    filter.add_mime_type("application/zip");
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    filters
}

/// A read-only, selectable, scrolling text (a report) with Copy Report under it.
fn report_view() -> (gtk::Box, gtk::TextBuffer) {
    let view = gtk::TextView::new();
    view.set_editable(false);
    view.set_cursor_visible(false);
    view.set_monospace(true);
    view.set_wrap_mode(gtk::WrapMode::WordChar);
    view.set_left_margin(6);
    view.set_right_margin(6);
    let scroll = gtk::ScrolledWindow::builder()
        .child(&view)
        .has_frame(true)
        .vexpand(true)
        .min_content_height(160)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build();
    let copy = button(tr!(ImportCopyReport));
    copy.set_halign(gtk::Align::Start);
    let buffer = view.buffer();
    let b = buffer.downgrade();
    copy.connect_clicked(move |c| {
        if let Some(b) = b.upgrade() {
            let (start, end) = b.bounds();
            c.clipboard().set_text(&b.text(&start, &end, false));
        }
    });
    let out = vbox(6);
    out.append(&scroll);
    out.append(&copy);
    (out, buffer)
}

/// A window of the backup's over the main one, with Escape closing it.
fn dialog_window(parent: &gtk::ApplicationWindow, title: &str, width: i32, height: i32) -> gtk::Window {
    let w = gtk::Window::builder()
        .title(lang::plain(title))
        .transient_for(parent)
        .modal(true)
        .default_width(width)
        .default_height(height)
        .build();
    lock_key(&w);
    let keys = gtk::ShortcutController::new();
    keys.add_shortcut(gtk::Shortcut::new(
        gtk::ShortcutTrigger::parse_string("Escape"),
        Some(gtk::NamedAction::new("window.close")),
    ));
    w.add_controller(keys);
    w
}

fn alert(parent: &impl IsA<gtk::Window>, message: &str) {
    let (message, detail) = message.split_once("\n\n").unwrap_or((message, ""));
    gtk::AlertDialog::builder().message(message).detail(detail).modal(true).build().show(Some(parent));
}

// ---- Export Backup ------------------------------------------------------------------------

/// File > Export/Import > Export Backup: the text, "Include passwords and keys", then Save
/// picks the zip; the engine writes the torrents' state, the window its settings, and the zip
/// is written.
pub(super) fn export_backup() {
    if crate::remote::is_remote() {
        return;
    }
    let Some(main) = with_app(|a| a.window.clone()) else { return };
    let dialog = dialog_window(&main, tr!(BackupExportTitle), 480, -1);
    dialog.set_resizable(false);
    let secrets = gtk::CheckButton::with_mnemonic(&gtk_mnemonic(tr!(BackupExportSecrets)));
    let save = button(tr!(BackupExportSave));
    save.add_css_class("suggested-action");
    let cancel = button(tr!(BtnCancel));
    let working = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let spinner = gtk::Spinner::new();
    working.append(&spinner);
    working.append(&text(tr!(BackupExportWorking)));
    working.set_visible(false);
    working.set_hexpand(true);
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    buttons.append(&working);
    let end = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    end.set_halign(gtk::Align::End);
    end.set_hexpand(true);
    end.append(&cancel);
    end.append(&save);
    buttons.append(&end);
    let body = vbox(8);
    body.set_margin_top(12);
    body.set_margin_bottom(12);
    body.set_margin_start(12);
    body.set_margin_end(12);
    body.append(&text(tr!(BackupExportIntro)));
    secrets.set_margin_top(4);
    body.append(&secrets);
    body.append(&note(tr!(BackupExportSecretsNote)));
    buttons.set_margin_top(8);
    body.append(&buttons);
    dialog.set_child(Some(&body));
    dialog.set_default_widget(Some(&save));
    let d = dialog.downgrade();
    cancel.connect_clicked(move |_| {
        if let Some(d) = d.upgrade() {
            d.close();
        }
    });
    let d = dialog.downgrade();
    save.connect_clicked(move |save| {
        let Some(d) = d.upgrade() else { return };
        let profile_name = profile::current().name.clone();
        let picker = gtk::FileDialog::builder()
            .title(lang::plain(tr!(BackupExportSaveTitle)))
            .modal(true)
            .filters(&zip_filters())
            .initial_name(wizard::zip_name(profile_name.as_deref(), unix_now()))
            .build();
        let (d2, secrets, spinner, working) =
            (d.downgrade(), secrets.clone(), spinner.clone(), working.clone());
        let (cancel, save) = (cancel.clone(), save.clone());
        // the file chooser asks before replacing a file
        picker.save(Some(&d), None::<&gio::Cancellable>, move |r| {
            let Some(path) = r.ok().and_then(|f| f.path()) else { return };
            for w in [secrets.upcast_ref::<gtk::Widget>(), cancel.upcast_ref(), save.upcast_ref()] {
                w.set_sensitive(false);
            }
            working.set_visible(true);
            spinner.start();
            run_export(path, secrets.is_active(), move |result| {
                if let Some(d) = d2.upgrade() {
                    d.close();
                }
                match result {
                    Ok(done) => info(&done),
                    Err(e) => super::error(&e, ""),
                }
            });
        });
    });
    dialog.present();
}

/// The export to `path`: the engine's resume data and the window's settings written first (as
/// at exit), then the zip, on a worker thread; `done` gets the text to show.
fn run_export(path: PathBuf, secrets: bool, done: impl FnOnce(Result<String, String>) + 'static) {
    let asked = with_app(|a| {
        if let Some(ui) = ui() {
            store_window(&mut a.prefs, &ui, &a.window);
        }
        save_prefs(a);
        a.handle.save_resume_data();
    });
    if asked.is_none() {
        return;
    }
    after_resume_data(move || {
        let layout = this_layout();
        let ini = paths::config_dir().join("rookparcel.ini");
        let now = unix_now();
        glib::MainContext::default().spawn_local(async move {
            let result = gio::spawn_blocking(move || {
                // the settings as just saved: the window's own, read back
                let prefs = Prefs::load(ini);
                let (zip, count) = wizard::export_zip(&layout, &prefs, secrets, now)?;
                wizard::save_zip(&path, &zip, count)
            })
            .await
            .unwrap_or_else(|_| Err(tr!(BackupExportFailed, error = "the worker thread failed")));
            done(result);
        });
    });
}

// ---- Import Backup ------------------------------------------------------------------------

/// The wizard's pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Source,
    Guide,
    Refused,
    About,
    Folders,
    How,
}

impl Page {
    const ALL: [Page; 6] = [Page::Source, Page::Guide, Page::Refused, Page::About, Page::Folders, Page::How];

    fn name(self) -> &'static str {
        match self {
            Page::Source => "source",
            Page::Guide => "guide",
            Page::Refused => "refused",
            Page::About => "about",
            Page::Folders => "folders",
            Page::How => "how",
        }
    }

    /// Whether Next goes on from it: the guide's own button opens the zip, and a refused backup
    /// goes no further. The last page has Import instead.
    fn has_next(self) -> bool {
        matches!(self, Page::Source | Page::About | Page::Folders)
    }
}

/// The How page's choices, in order.
const HOW: [Target; 3] = [Target::Add, Target::NewProfile(String::new()), Target::Replace];

struct Wizard {
    window: gtk::Window,
    /// Everything but the window's frame: insensitive while a step works.
    body: gtk::Box,
    stack: gtk::Stack,
    back: gtk::Button,
    next: gtk::Button,
    go: gtk::Button,
    /// The pages shown, the current one last.
    history: RefCell<Vec<Page>>,
    sources: Vec<(Source, gtk::CheckButton)>,
    guide: gtk::Label,
    refused: gtk::TextBuffer,
    about: gtk::Label,
    warnings: gtk::Box,
    warnings_text: gtk::TextBuffer,
    folders: gtk::Grid,
    entries: RefCell<Vec<gtk::Entry>>,
    opened: RefCell<Option<Opened>>,
    roots: RefCell<Vec<Root>>,
    /// The backup with its folders moved to this computer's (the folders page's Next).
    mapped: RefCell<Option<Backup>>,
    how: Vec<gtk::CheckButton>,
    name: gtk::Entry,
}

impl Wizard {
    fn page(&self) -> Page {
        self.history.borrow().last().copied().unwrap_or(Page::Source)
    }

    fn show(&self, page: Page) {
        self.history.borrow_mut().push(page);
        self.update();
    }

    fn update(&self) {
        let page = self.page();
        self.stack.set_visible_child_name(page.name());
        self.back.set_sensitive(self.history.borrow().len() > 1);
        self.next.set_visible(page != Page::How);
        self.next.set_sensitive(page.has_next());
        self.go.set_visible(page == Page::How);
        let default = if page == Page::How { &self.go } else { &self.next };
        self.window.set_default_widget(Some(default));
    }

    fn back(&self) {
        let mut h = self.history.borrow_mut();
        if h.len() > 1 {
            h.pop();
        }
        drop(h);
        self.update();
    }

    fn busy(&self, on: bool) {
        self.body.set_sensitive(!on);
    }

    fn source(&self) -> Source {
        self.sources.iter().find(|(_, b)| b.is_active()).map_or(Source::File, |(s, _)| *s)
    }

    fn next(self: &Rc<Self>) {
        match self.page() {
            Page::Source => match self.source().guide() {
                Some(guide) => {
                    self.guide.set_text(guide);
                    self.show(Page::Guide);
                }
                None => self.choose_zip(),
            },
            Page::About => {
                if wizard::needs_paths(&self.roots.borrow()) {
                    self.show(Page::Folders);
                } else {
                    let b = self.opened.borrow().as_ref().map(|o| o.backup.clone());
                    *self.mapped.borrow_mut() = b;
                    self.show(Page::How);
                }
            }
            Page::Folders => {
                let answers: Vec<String> =
                    self.entries.borrow().iter().map(|e| e.text().to_string()).collect();
                let checked = wizard::check_paths(&self.roots.borrow(), &answers, false);
                match checked {
                    Err(message) => alert(&self.window, &message),
                    Ok(mapping) => {
                        let mut b = self.opened.borrow().as_ref().map(|o| o.backup.clone());
                        if let Some(b) = &mut b {
                            backup::paths::apply(b, &mapping, false);
                        }
                        *self.mapped.borrow_mut() = b;
                        self.show(Page::How);
                    }
                }
            }
            Page::Guide | Page::Refused | Page::How => {}
        }
    }

    /// Choose the Backup: the zip picked, then read on a worker thread.
    fn choose_zip(self: &Rc<Self>) {
        let picker = gtk::FileDialog::builder()
            .title(lang::plain(tr!(ImportOpenTitle)))
            .modal(true)
            .filters(&zip_filters())
            .build();
        let w = Rc::downgrade(self);
        picker.open(Some(&self.window), None::<&gio::Cancellable>, move |r| {
            let (Some(path), Some(w)) = (r.ok().and_then(|f| f.path()), w.upgrade()) else { return };
            w.busy(true);
            glib::MainContext::default().spawn_local(async move {
                let read = gio::spawn_blocking(move || wizard::open_zip(&path)).await;
                w.busy(false);
                match read {
                    Ok(Ok(opened)) => w.opened_zip(opened),
                    Ok(Err(Refusal::Report(report))) => {
                        w.refused.set_text(&report);
                        w.show(Page::Refused);
                    }
                    Ok(Err(Refusal::Message(m))) => alert(&w.window, &m),
                    Err(_) => alert(&w.window, &tr!(ImportBackupFailed, error = "the worker thread failed")),
                }
            });
        });
    }

    /// A backup read and checked: what it is, its warnings, its folders.
    fn opened_zip(self: &Rc<Self>, opened: Opened) {
        self.about.set_text(&opened.about());
        match opened.warnings() {
            Some(w) => {
                self.warnings_text.set_text(&w);
                self.warnings.set_visible(true);
            }
            None => self.warnings.set_visible(false),
        }
        let roots = opened.roots(false);
        self.fill_folders(&roots);
        *self.roots.borrow_mut() = roots;
        *self.opened.borrow_mut() = Some(opened);
        *self.mapped.borrow_mut() = None;
        self.show(Page::About);
    }

    /// The folders page's rows: the backup's folder, this computer's (Browse), how many use it.
    fn fill_folders(&self, roots: &[Root]) {
        while let Some(child) = self.folders.first_child() {
            self.folders.remove(&child);
        }
        let mut entries = Vec::new();
        let mut to_heading = None;
        for (col, h) in [(0, tr!(ImportPathsFrom)), (1, tr!(ImportPathsTo)), (3, tr!(ImportPathsUses))] {
            let h = heading(h);
            self.folders.attach(&h, col, 0, if col == 1 { 2 } else { 1 }, 1);
            if col == 1 {
                to_heading = Some(h);
            }
        }
        let mut row = 1;
        for r in wizard::path_rows(roots) {
            let from = text(&r.from);
            from.set_selectable(true);
            from.set_max_width_chars(30);
            self.folders.attach(&from, 0, row, 1, 1);
            let entry = gtk::Entry::new();
            entry.set_text(&r.to);
            entry.set_hexpand(true);
            // a screen reader says "On this computer" and the backup's folder it stands for
            if let Some(h) = &to_heading {
                entry.update_relation(&[gtk::accessible::Relation::LabelledBy(&[
                    h.upcast_ref(),
                    from.upcast_ref(),
                ])]);
            }
            self.folders.attach(&entry, 1, row, 1, 1);
            let browse = button(tr!(ImportPathsBrowse));
            let (win, e) = (self.window.downgrade(), entry.downgrade());
            browse.connect_clicked(move |_| {
                if let (Some(win), Some(e)) = (win.upgrade(), e.upgrade()) {
                    pick_folder(&win, &e);
                }
            });
            self.folders.attach(&browse, 2, row, 1, 1);
            let uses = gtk::Label::new(Some(&r.uses.to_string()));
            uses.set_xalign(1.0);
            self.folders.attach(&uses, 3, row, 1, 1);
            row += 1;
            if let Some(n) = r.note {
                let n = text(n);
                n.add_css_class("dim-label");
                self.folders.attach(&n, 0, row, 4, 1);
                row += 1;
            }
            entries.push(entry);
        }
        *self.entries.borrow_mut() = entries;
    }

    /// Import: the target, its question, then the import.
    fn go(self: &Rc<Self>) {
        let chosen = self.how.iter().position(|b| b.is_active()).unwrap_or(0);
        let target = match &HOW[chosen] {
            Target::NewProfile(_) => {
                let names = profile::list(&paths::config_root());
                match wizard::check_profile_name(&self.name.text(), |n| names.iter().any(|m| m == n)) {
                    Ok(name) => Target::NewProfile(name),
                    Err(message) => {
                        alert(&self.window, &message);
                        self.name.grab_focus();
                        return;
                    }
                }
            }
            t => t.clone(),
        };
        let Some(backup) = self.mapped.borrow().clone() else { return };
        let known = known_keys();
        let question = wizard::confirm(&backup, &target, |k| known.contains(k));
        let (message, detail) = question.split_once("\n\n").unwrap_or((&question, ""));
        let d = gtk::AlertDialog::builder()
            .message(message)
            .detail(detail)
            .buttons([tr!(BtnCancel), tr!(BtnOk)])
            .cancel_button(0)
            .default_button(1)
            .modal(true)
            .build();
        let w = Rc::downgrade(self);
        d.choose(Some(&self.window), None::<&gio::Cancellable>, move |r| {
            if let (Ok(1), Some(w)) = (r, w.upgrade()) {
                w.import(target, backup);
            }
        });
    }

    fn import(self: &Rc<Self>, target: Target, backup: Backup) {
        match target {
            Target::Add => {
                let summary = with_app(|a| {
                    let known = keys_in(a);
                    let done = wizard::add(&backup, &mut a.prefs, |k| known.contains(k));
                    // the labels and pause marks are read when the torrents first show up
                    save_prefs(a);
                    for line in &done.log {
                        a.detail.push_log(format!("{} {line}", now_hms()));
                    }
                    for p in done.add {
                        add_to_session(a, p);
                    }
                    done.summary
                });
                refresh_details();
                self.window.close();
                if let Some(summary) = summary {
                    info(&summary);
                }
            }
            Target::NewProfile(name) => {
                let layout = new_layout(&name);
                self.work(
                    move || wizard::new_profile(&backup, &layout),
                    move |w, text| {
                        w.window.close();
                        PROFILES_MENU.with(|m| m.borrow().as_ref().map(fill_profiles));
                        info(&text);
                        start_profile(Some(&name));
                    },
                );
            }
            Target::Replace => {
                let (layout, now) = (this_layout(), unix_now());
                self.work(
                    move || wizard::replace(&backup, &layout, now),
                    |w, ()| {
                        w.window.close();
                        // saved as at exit; `run` starts this profile again once it ends
                        super::RESTART.with(|r| r.set(true));
                        quit_app();
                    },
                );
            }
        }
    }

    /// `step` on a worker thread, the window insensitive meanwhile; then `then`, or its error.
    fn work<T: Send + 'static>(
        self: &Rc<Self>,
        step: impl FnOnce() -> Result<T, String> + Send + 'static,
        then: impl FnOnce(&Wizard, T) + 'static,
    ) {
        self.busy(true);
        let w = self.clone();
        glib::MainContext::default().spawn_local(async move {
            let done = gio::spawn_blocking(step)
                .await
                .unwrap_or_else(|_| Err(tr!(ImportBackupFailed, error = "the worker thread failed")));
            w.busy(false);
            match done {
                Ok(v) => then(&w, v),
                Err(e) => alert(&w.window, &e),
            }
        });
    }
}

/// The torrents in the list, by `InfoHashes::key_hex`.
fn keys_in(a: &super::App) -> HashSet<String> {
    a.list.ids().filter_map(|id| a.list.get(id)).map(|s| s.info_hashes.key_hex()).collect()
}

fn known_keys() -> HashSet<String> {
    with_app(|a| keys_in(a)).unwrap_or_default()
}

/// Browse: a folder for `entry`, from the one it names.
fn pick_folder(window: &gtk::Window, entry: &gtk::Entry) {
    let dialog = gtk::FileDialog::builder().title(lang::plain(tr!(ImportPathsTo))).modal(true).build();
    let now = entry.text();
    let now = std::path::Path::new(now.trim());
    if now.is_dir() {
        dialog.set_initial_folder(Some(&gio::File::for_path(now)));
    }
    let entry = entry.downgrade();
    dialog.select_folder(Some(window), None::<&gio::Cancellable>, move |r| {
        if let (Some(path), Some(entry)) = (r.ok().and_then(|f| f.path()), entry.upgrade()) {
            entry.set_text(&path.to_string_lossy());
        }
    });
}

/// A page's box, scrolling when it is taller than the window.
fn page_box(stack: &gtk::Stack, page: Page, content: &gtk::Box) {
    let scroll = gtk::ScrolledWindow::builder()
        .child(content)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .build();
    stack.add_named(&scroll, Some(page.name()));
}

/// File > Export/Import > Import Backup: the wizard.
pub(super) fn import_backup() {
    if crate::remote::is_remote() {
        return;
    }
    let Some(main) = with_app(|a| a.window.clone()) else { return };
    let window = dialog_window(&main, tr!(ImportBackupTitle), 640, 520);
    let stack = gtk::Stack::new();
    stack.set_vexpand(true);
    stack.set_hexpand(true);

    // where the backup is
    let source_page = vbox(8);
    source_page.append(&heading(tr!(ImportFromWhere)));
    let mut sources: Vec<(Source, gtk::CheckButton)> = Vec::new();
    for s in wizard::sources(rookparcel_frontend::STORE, false) {
        let b = gtk::CheckButton::with_mnemonic(&gtk_mnemonic(s.text()));
        b.set_margin_top(4);
        if let Some((_, first)) = sources.first() {
            b.set_group(Some(first));
        } else {
            b.set_active(true);
        }
        source_page.append(&b);
        if let Some(n) = s.note() {
            source_page.append(&note(n));
        }
        sources.push((s, b));
    }
    page_box(&stack, Page::Source, &source_page);

    // the guide for exporting first
    let guide_page = vbox(12);
    let guide = text("");
    guide.set_selectable(true);
    guide_page.append(&guide);
    let guide_buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let choose = button(tr!(ImportChooseZip));
    choose.add_css_class("suggested-action");
    guide_buttons.append(&choose);
    let more = button(tr!(ImportGuideMore));
    let help = backup::guide::url();
    more.set_visible(help.is_some());
    guide_buttons.append(&more);
    guide_page.append(&guide_buttons);
    page_box(&stack, Page::Guide, &guide_page);

    // a refused backup's report
    let refused_page = vbox(8);
    let (report, refused) = report_view();
    refused_page.append(&report);
    page_box(&stack, Page::Refused, &refused_page);

    // what the backup is
    let about_page = vbox(12);
    let about = text("");
    about.set_selectable(true);
    about_page.append(&about);
    let (warnings, warnings_text) = report_view();
    about_page.append(&warnings);
    page_box(&stack, Page::About, &about_page);

    // its folders
    let folders_page = vbox(12);
    folders_page.append(&text(tr!(ImportPathsIntro)));
    let folders = gtk::Grid::builder().row_spacing(6).column_spacing(8).build();
    folders_page.append(&folders);
    page_box(&stack, Page::Folders, &folders_page);

    // how
    let how_page = vbox(8);
    how_page.append(&heading(tr!(ImportHow)));
    let name = gtk::Entry::new();
    let mut how: Vec<gtk::CheckButton> = Vec::new();
    for (i, (t, n)) in [
        (tr!(ImportAddOnly), tr!(ImportAddOnlyNote)),
        (tr!(ImportNewProfile), tr!(ImportNewProfileNote)),
        (tr!(ImportReplace), tr!(ImportReplaceNote)),
    ]
    .into_iter()
    .enumerate()
    {
        let b = gtk::CheckButton::with_mnemonic(&gtk_mnemonic(t));
        b.set_margin_top(4);
        match how.first() {
            Some(first) => b.set_group(Some(first)),
            None => b.set_active(true),
        }
        how_page.append(&b);
        how_page.append(&note(n));
        if matches!(HOW[i], Target::NewProfile(_)) {
            let prompt = note(tr!(ProfileNewPrompt));
            let row = vbox(4);
            row.set_margin_start(28);
            prompt.set_margin_start(0);
            row.append(&prompt);
            row.append(&name);
            name.update_relation(&[gtk::accessible::Relation::LabelledBy(&[prompt.upcast_ref()])]);
            row.set_sensitive(false);
            let r = row.downgrade();
            b.connect_toggled(move |b| {
                if let Some(r) = r.upgrade() {
                    r.set_sensitive(b.is_active());
                }
            });
            how_page.append(&row);
        }
        how.push(b);
    }
    page_box(&stack, Page::How, &how_page);
    for p in Page::ALL {
        debug_assert!(stack.child_by_name(p.name()).is_some());
    }

    let cancel = button(tr!(BtnCancel));
    let back = button(tr!(GuideBack));
    let next = button(tr!(GuideNext));
    let go = button(tr!(ImportGo));
    go.add_css_class("suggested-action");
    cancel.set_hexpand(true);
    cancel.set_halign(gtk::Align::Start);
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    for b in [&cancel, &back, &next, &go] {
        buttons.append(b);
    }
    let body = vbox(12);
    body.set_margin_top(12);
    body.set_margin_bottom(12);
    body.set_margin_start(12);
    body.set_margin_end(12);
    body.append(&stack);
    body.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    body.append(&buttons);
    window.set_child(Some(&body));

    let w = Rc::new(Wizard {
        window: window.clone(),
        body,
        stack,
        back: back.clone(),
        next: next.clone(),
        go: go.clone(),
        history: RefCell::new(vec![Page::Source]),
        sources,
        guide,
        refused,
        about,
        warnings,
        warnings_text,
        folders,
        entries: RefCell::new(Vec::new()),
        opened: RefCell::new(None),
        roots: RefCell::new(Vec::new()),
        mapped: RefCell::new(None),
        how,
        name,
    });
    let weak = || Rc::downgrade(&w);
    cancel.connect_clicked({
        let win = window.downgrade();
        move |_| {
            if let Some(win) = win.upgrade() {
                win.close();
            }
        }
    });
    back.connect_clicked({
        let w = weak();
        move |_| {
            if let Some(w) = w.upgrade() {
                w.back();
            }
        }
    });
    next.connect_clicked({
        let w = weak();
        move |_| {
            if let Some(w) = w.upgrade() {
                w.next();
            }
        }
    });
    go.connect_clicked({
        let w = weak();
        move |_| {
            if let Some(w) = w.upgrade() {
                w.go();
            }
        }
    });
    choose.connect_clicked({
        let w = weak();
        move |_| {
            if let Some(w) = w.upgrade() {
                w.choose_zip();
            }
        }
    });
    if let Some(url) = help {
        more.connect_clicked(move |_| open_uri(&url));
    }
    // the window keeps the wizard while it is open
    window.connect_close_request({
        let w = w.clone();
        move |_| {
            let _kept = &w;
            glib::Propagation::Proceed
        }
    });
    w.update();
    window.present();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_goes_on_only_where_the_wizard_can() {
        assert!(Page::Source.has_next() && Page::About.has_next() && Page::Folders.has_next());
        assert!(!Page::Guide.has_next() && !Page::Refused.has_next() && !Page::How.has_next());
        let mut names: Vec<_> = Page::ALL.iter().map(|p| p.name()).collect();
        names.dedup();
        assert_eq!(names.len(), Page::ALL.len());
    }

    /// A new profile's folders are where File > Profiles and `--profile` look for it.
    #[test]
    fn a_new_profile_lands_where_this_crate_looks() {
        let l = new_layout("work");
        assert_eq!(l.settings, paths::config_dir_of(Some("work")));
        assert_eq!(l.library, paths::data_dir_of(Some("work")));
        assert_eq!(l.profile.as_deref(), Some("work"));
        assert_eq!(this_layout().library, paths::data_dir());
    }
}
