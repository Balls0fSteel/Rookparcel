//! File > Export/Import > Export Backup (D109): a window with the export's text, "Include
//! passwords and keys" (off) and its note, Save and Cancel. Save asks where (a save panel for a
//! `.zip`, named by `wizard::zip_name`), then, with "Saving the torrents' state" shown:
//!
//! 1. the engine writes every torrent's state (`SessionHandle::save_resume_data`). The engine
//!    runs its commands in order, so a call it answers sent right after (`get_peer_class`)
//!    comes back once the state is on disk, the moment `Alert::ResumeDataSaved` is queued; a
//!    worker thread waits for it, at most [`ENGINE_WAIT`], so the main thread never blocks;
//! 2. this window's settings are saved as at the exit (the Preferences field being typed in,
//!    the window's layout);
//! 3. a worker reads them back with the library and writes the zip (`wizard::export_zip`,
//!    `wizard::save_zip`); its text (or the error) is shown on the main window.
//!
//! Test aids as the torrent dialogs': `ROOKPARCEL_TEST_SAVE` answers the save panel,
//! `ROOKPARCEL_TEST_ACCEPT=N` presses Save after N seconds (`dialogs`).

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{NSButton, NSProgressIndicator, NSProgressIndicatorStyle, NSTextField, NSView, NSWindow};
use rookparcel_core::PeerClassId;
use rookparcel_frontend::backup::{Layout, wizard};
use rookparcel_frontend::prefs::Prefs;
use rookparcel_frontend::{profile, tr};

use crate::app::{ui, with_core};
use crate::dialogs::{self, Observer, cmd};
use crate::ui::{self as cui, layout};

const SAVE: u8 = 1;
const CANCEL: u8 = 2;
const CLOSED: u8 = 3;

/// How long the engine may take to write the torrents' state.
const ENGINE_WAIT: Duration = Duration::from_secs(30);
/// The widest the texts wrap at.
const TEXT_WIDTH: f64 = 460.0;

struct Export {
    id: u16,
    window: Retained<NSWindow>,
    secrets: Retained<NSButton>,
    save: Retained<NSButton>,
    cancel: Retained<NSButton>,
    spinner: Retained<NSProgressIndicator>,
    working: Retained<NSTextField>,
    observer: RefCell<Option<Observer>>,
}

thread_local! {
    static OPEN: RefCell<Option<Rc<Export>>> = const { RefCell::new(None) };
}

/// File > Export/Import > Export Backup.
pub fn open() {
    let Some(mtm) = MainThreadMarker::new() else { return };
    if !super::enabled() {
        return;
    }
    if let Some(e) = OPEN.with(|o| o.borrow().clone()) {
        e.window.makeKeyAndOrderFront(None);
        return;
    }
    let id = dialogs::new_id();
    let intro = cui::wrapping_label(tr!(BackupExportIntro), mtm);
    intro.setPreferredMaxLayoutWidth(TEXT_WIDTH);
    let secrets = cui::check(&cui::text(tr!(BackupExportSecrets)), false, cmd(id, dialogs::NOTHING), mtm);
    let note = cui::note(tr!(BackupExportSecretsNote), mtm);
    note.setPreferredMaxLayoutWidth(TEXT_WIDTH - 20.0);
    let note_row = layout::hstack(&[&note], mtm);
    layout::insets(&note_row, 0.0, 20.0, 0.0, 0.0);
    let spinner = NSProgressIndicator::new(mtm);
    spinner.setStyle(NSProgressIndicatorStyle::Spinning);
    spinner.setControlSize(objc2_app_kit::NSControlSize::Small);
    spinner.setIndeterminate(true);
    spinner.setDisplayedWhenStopped(false);
    cui::auto(&spinner);
    let working = cui::label(&cui::text(tr!(BackupExportWorking)), mtm);
    working.setHidden(true);
    let cancel = cui::button_tr(tr!(BtnCancel), cmd(id, CANCEL), mtm);
    let save = cui::button_tr(tr!(BackupExportSave), cmd(id, SAVE), mtm);
    let buttons = dialogs::buttons(&[&spinner, &working], &cancel, &save, mtm);
    let views: [&NSView; 4] = [&intro, &secrets, &note_row, &buttons];
    let root = dialogs::column(&views, mtm);
    root.setSpacing(12.0);
    let window = dialogs::window(&cui::text(tr!(BackupExportTitle)), &root, None, false, mtm);
    let e = Rc::new(Export {
        id,
        window: window.clone(),
        secrets,
        save,
        cancel,
        spinner,
        working,
        observer: RefCell::new(None),
    });
    *e.observer.borrow_mut() = Some(dialogs::on_close(&window, id, CLOSED));
    let handler = e.clone();
    dialogs::set_handler(id, move |act| handler.act(act));
    OPEN.with(|o| *o.borrow_mut() = Some(e));
    dialogs::test_accept(id, SAVE);
    window.center();
    window.makeKeyAndOrderFront(None);
    crate::mac::lifecycle::activate(mtm);
}

impl Export {
    fn act(&self, act: u8) {
        match act {
            SAVE => self.choose(),
            CANCEL => self.window.close(),
            CLOSED => self.closed(),
            _ => {}
        }
    }

    /// Save: where to, then the export.
    fn choose(&self) {
        let Some(mtm) = MainThreadMarker::new() else { return };
        let name = wizard::zip_name(profile::current().name.as_deref(), super::now());
        let secrets = cui::checked(&self.secrets);
        let message = cui::text(tr!(BackupExportSaveTitle));
        dialogs::save_panel_for(
            Some(&self.window),
            &name,
            None,
            &message,
            &["zip"],
            move |path| {
                if let Some(path) = path {
                    start(path, secrets);
                }
            },
            mtm,
        );
    }

    /// The export runs: its buttons greyed, its note shown.
    fn set_working(&self, on: bool) {
        self.save.setEnabled(!on);
        self.cancel.setEnabled(!on);
        self.secrets.setEnabled(!on);
        self.working.setHidden(!on);
        // SAFETY: a nil sender, as AppKit's own callers pass.
        unsafe {
            if on {
                self.spinner.startAnimation(None);
            } else {
                self.spinner.stopAnimation(None);
            }
        }
    }

    fn closed(&self) {
        if let Some(o) = self.observer.borrow_mut().take() {
            dialogs::forget(&o);
        }
        dialogs::retire(self.id);
        OPEN.with(|o| o.borrow_mut().take());
    }
}

/// Step 1: the engine writes the torrents' state; a worker waits for it.
fn start(path: PathBuf, secrets: bool) {
    let Some(handle) = with_core(|c| c.handle().clone()) else { return };
    if let Some(e) = OPEN.with(|o| o.borrow().clone()) {
        e.set_working(true);
    }
    handle.save_resume_data();
    std::thread::spawn(move || {
        let (tx, rx) = mpsc::channel();
        // answered after the state is written (or at once by an engine that cannot answer)
        std::thread::spawn(move || {
            let _ = handle.get_peer_class(PeerClassId::GLOBAL);
            let _ = tx.send(());
        });
        if rx.recv_timeout(ENGINE_WAIT).is_err() {
            eprintln!("export: the engine did not write the torrents' state within {ENGINE_WAIT:?}");
        }
        crate::mainq::on_main(move || saved(path, secrets));
    });
}

/// Step 2: the settings saved as at the exit; step 3 on a worker.
fn saved(path: PathBuf, secrets: bool) {
    crate::prefs::before_quit();
    if let Some(l) = ui().map(|u| u.layout()) {
        with_core(|c| l.store(c.prefs_mut()));
    }
    let saved = with_core(|c| {
        c.save_prefs();
        c.prefs().path().map(|p| p.to_path_buf())
    });
    let Some(file) = saved.flatten() else {
        // (no session any more: the application is ending)
        return OPEN.with(|o| o.borrow().clone()).into_iter().for_each(|e| e.set_working(false));
    };
    let layout: Layout = super::this_layout();
    let now = super::now();
    std::thread::spawn(move || {
        let prefs = Prefs::load(file);
        let result = wizard::export_zip(&layout, &prefs, secrets, now)
            .and_then(|(zip, count)| wizard::save_zip(&path, &zip, count));
        crate::mainq::on_main(move || finish(result));
    });
}

/// The answer on the main window, the export window gone.
fn finish(result: Result<String, String>) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    if let Some(e) = OPEN.with(|o| o.borrow().clone()) {
        e.set_working(false);
        e.window.close();
    }
    match result {
        Ok(text) => dialogs::tell(None, cui::Style::Info, &text, "", mtm),
        Err(text) => dialogs::tell(None, cui::Style::Error, &text, "", mtm),
    }
}
