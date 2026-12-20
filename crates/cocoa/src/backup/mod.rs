//! File > Export/Import (D109, `docs/work/backup.md`): Export Backup ([`export`]) and the
//! Import Backup wizard ([`import`]) on `frontend::backup::wizard`, which has the texts, the
//! checks and the steps; and the start after Replace this profile:
//!
//! - `main` takes `--after-restore` out of the arguments first; `app::open` then waits (up to a
//!   minute) for the old process to let go of the library's lock instead of handing the start
//!   to it, and right after the lock is taken calls [`after_lock`] (every start), which puts a
//!   staged restore into place before anything reads the profile's files.
//! - Replace this profile asks for that restart ([`restart_after_quit`]): the application quits
//!   as usual (settings saved, the engine stopped), and `applicationWillTerminate:` lets go of
//!   the lock and starts this executable again ([`restart`]), as File > Profiles starts another
//!   profile (a process of its own, not through LaunchServices, which would hand it to the copy
//!   that is ending).
//!
//! Both windows are greyed in remote windows: a backup is of this Mac's profile.

pub mod export;
pub mod import;

use std::cell::{Cell, RefCell};

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{NSFont, NSPasteboard, NSPasteboardTypeString, NSScrollView, NSTextView};
use objc2_foundation::{NSSize, NSString};
use rookparcel_frontend::app::Dirs;
use rookparcel_frontend::backup::restore::AFTER_RESTORE;
use rookparcel_frontend::backup::{Gui, Layout, wizard};
use rookparcel_frontend::profile;

use crate::paths;
use crate::ui::{self, layout};

thread_local! {
    /// What the start's restore did, for the Logger once there is one.
    static RESTORED: RefCell<Option<String>> = const { RefCell::new(None) };
    /// Replace this profile: start again once quit.
    static RESTART: Cell<bool> = const { Cell::new(false) };
}

/// Whether File > Export/Import's backup items are enabled: a local window's (not before the
/// start), as the client imports.
pub fn enabled() -> bool {
    crate::import::enabled()
}

/// The profile's files as the backup code sees them, for `dirs`.
pub fn layout_of(dirs: &Dirs) -> Layout {
    let p = profile::current();
    Layout::from_dirs(Gui::Mac, dirs, p.portable_root.clone(), p.name.clone())
}

/// This process's profile's [`layout_of`].
pub fn this_layout() -> Layout {
    layout_of(&paths::dirs())
}

/// Unix time now.
pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Right after the library's lock is taken, before the settings or the library are read: a
/// staged Replace this profile goes into place (`wizard::after_start`). `Err` is the message to
/// show before ending (the next start tries again); what was done goes to the Logger later
/// ([`log_restored`]).
pub fn after_lock(dirs: &Dirs) -> Result<(), String> {
    match wizard::after_start(&layout_of(dirs)) {
        None => Ok(()),
        Some(Ok(text)) => {
            // (printed once, by `log_line`, when it reaches the Logger)
            RESTORED.with(|r| *r.borrow_mut() = Some(text));
            Ok(())
        }
        Some(Err(text)) => Err(text),
    }
}

/// The restore's line in the Logger, once (the window and `Core` are there).
pub fn log_restored() {
    if let Some(text) = RESTORED.with(|r| r.borrow_mut().take()) {
        crate::app::log_line(&text);
    }
}

/// Replace this profile was staged: quit now, and start again with `--after-restore` once the
/// engine has stopped.
pub fn restart_after_quit() {
    RESTART.with(|r| r.set(true));
    crate::mac::lifecycle::quit();
}

/// Whether the application starts again as it ends ([`restart_after_quit`]).
pub fn restart_asked() -> bool {
    RESTART.with(Cell::get)
}

/// Starts this profile again with `--after-restore` (from `applicationWillTerminate:`, the
/// engine stopped and the lock let go).
pub fn restart() {
    let mut args = profile::args_for(profile::current().name.as_deref());
    args.push(AFTER_RESTORE.to_owned());
    if let Err(e) = crate::profiles::launch(&args, "after-restore") {
        eprintln!("cannot start Rookparcel again after the restore: {e}");
    }
}

/// `text` on the general pasteboard (Copy Report).
pub fn copy(text: &str) {
    let board = NSPasteboard::generalPasteboard();
    board.clearContents();
    // SAFETY: AppKit's pasteboard type constant.
    board.setString_forType(&NSString::from_str(text), unsafe { NSPasteboardTypeString });
}

/// A read-only, selectable text view of `text` in a scroll view at least `height` points high
/// (a report: fixed pitch, so its quoted lines stay as they are in the file).
pub fn report_view(text: &str, height: f64, mtm: MainThreadMarker) -> Retained<NSScrollView> {
    let scroll = NSTextView::scrollableTextView(mtm);
    ui::auto(&scroll);
    if let Some(view) = scroll.documentView().and_then(|v| v.downcast::<NSTextView>().ok()) {
        ui::accessible_name(&view, rookparcel_frontend::tr!(ImportBackupTitle));
        view.setEditable(false);
        view.setSelectable(true);
        view.setString(&NSString::from_str(text));
        let size = NSFont::smallSystemFontSize();
        view.setFont(Some(
            &NSFont::userFixedPitchFontOfSize(size).unwrap_or_else(|| NSFont::systemFontOfSize(size)),
        ));
        view.setTextContainerInset(NSSize::new(4.0, 4.0));
    }
    layout::activate(&[scroll.heightAnchor().constraintGreaterThanOrEqualToConstant(height)]);
    scroll
}
