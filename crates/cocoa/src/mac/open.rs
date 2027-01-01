//! Torrents handed to Rookparcel from outside (GTK's `open`, `PENDING` and command line):
//!
//! - `application:openURLs:` ([`open`]): `.torrent` files (Finder, `open x.torrent`, the Dock
//!   icon) and `magnet:` and `http(s)` links (a browser, `open "magnet:..."`). Those that come
//!   before `Core` exists wait ([`started`] opens them).
//! - Files and links on the command line (`Rookparcel x.torrent`).
//! - A second start of the same profile finds the library's lock held: it posts
//!   `io.github.balls0fsteel.Rookparcel.open` on the distributed notification center (object:
//!   the profile's name, empty for the default one; user info: its library folder and its files
//!   and links) and ends with status 0 ([`forward_to_running`]); the running copy opens them and
//!   comes to the front ([`started`] listens).
//!
//! File groups go to batch review. A lone file waits briefly for other opens. Links go
//! directly to `Core::add_link` as before. The window comes to
//! the front unless Preferences' "Activate the program window" (`ui.activate_on_add`) is off.
//!
//! D69: while the windows are locked, what comes waits for the PIN, which is asked for
//! (`lock::hold_targets`); a cancelled prompt drops it. A second start with Option held or with
//! `--reset-lock` adds `reset` to the user info, and the running copy asks the lock's reset
//! question (`lock::reset`) before it opens anything (older copies ignore the key).

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::NSApplication;
use objc2_foundation::{
    NSArray, NSDictionary, NSDistributedNotificationCenter, NSNotification, NSRunLoop, NSRunLoopCommonModes,
    NSString, NSTimer,
};
use rookparcel_core::util::lockfile;
use rookparcel_frontend::integration::mac::{Target, target};
use rookparcel_frontend::{batch::COLLECT_MS, profile};

use crate::app::{peek, with_core};
use crate::mainq;

/// The distributed notification a second start posts.
const NOTIFICATION: &str = "io.github.balls0fsteel.Rookparcel.open";
/// Its user info's keys: the library folder, and the files and links.
const KEY_LIBRARY: &str = "library";
const KEY_ARGS: &str = "args";
/// D69: the lock's reset was asked for (`lock::Reset::name`).
const KEY_RESET: &str = "reset";

thread_local! {
    /// What came before `Core` (opened by [`started`]).
    static PENDING: RefCell<Vec<Target>> = const { RefCell::new(Vec::new()) };
    /// Single-file opens received during the same collection interval.
    static COLLECTING: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
    /// This process is a second start handing everything to the running one.
    static FORWARDING: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    static STARTED: Cell<bool> = const { Cell::new(false) };
}

fn cwd() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"))
}

/// The files and links on this process's command line (after `--profile NAME`, without
/// switches and `--demo`'s number).
fn command_line() -> Vec<Target> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args = profile::split_args(&args).map_or(args, |(_, rest)| rest);
    let mut out = Vec::new();
    let mut skip = false;
    for a in &args {
        if std::mem::take(&mut skip) {
            continue;
        }
        if a == "--demo" {
            skip = true;
            continue;
        }
        out.extend(target(a, &cwd()));
    }
    out
}

/// `application:openURLs:` (the URLs' absolute strings).
pub fn open(urls: Vec<String>) {
    let targets: Vec<Target> = urls.iter().filter_map(|u| target(u, &cwd())).collect();
    open_targets(targets);
}

fn open_targets(targets: Vec<Target>) {
    if targets.is_empty() {
        return;
    }
    if let Some(library) = FORWARDING.with(|f| f.borrow().clone()) {
        post(&library, &targets, None);
        return;
    }
    if !STARTED.with(Cell::get) {
        PENDING.with(|p| p.borrow_mut().extend(targets));
        return;
    }
    // D69: they wait for the PIN
    if crate::lock::is_locked() {
        crate::lock::hold_targets(targets);
        return;
    }
    let front = peek(|c| c.gui_options().activate_on_add).unwrap_or(true);
    if front {
        super::lifecycle::show_window();
    }
    dispatch(targets);
}

fn split(targets: Vec<Target>) -> (Vec<PathBuf>, Vec<String>) {
    let mut files = Vec::new();
    let mut links = Vec::new();
    for target in targets {
        match target {
            Target::File(path) => files.push(path),
            Target::Link(link) => links.push(link),
        }
    }
    (files, links)
}

fn dispatch(targets: Vec<Target>) {
    let (mut files, links) = split(targets);
    match files.len() {
        0 => {}
        1 => collect(files.remove(0)),
        _ => crate::dialogs::add::add_paths(files),
    }
    for link in links {
        if let Some(step) = with_core(|c| c.add_link(link)) {
            crate::dialogs::add::handle(step);
        }
        crate::app::apply(with_core(|c| c.events()));
    }
}

/// Finder can deliver one open per file. Start a single timer at the first one.
/// The callback goes through the same PIN check as a drop, even if locked meanwhile.
fn collect(path: PathBuf) {
    let first = COLLECTING.with(|p| {
        let mut pending = p.borrow_mut();
        pending.push(path);
        pending.len() == 1
    });
    if !first {
        return;
    }
    let block = RcBlock::new(|_: NonNull<NSTimer>| {
        crate::dialogs::add::add_paths(COLLECTING.with(RefCell::take));
    });
    // SAFETY: the main run loop retains this one-shot timer and executes the block
    // on the main thread. The block captures no references.
    unsafe {
        let timer =
            NSTimer::timerWithTimeInterval_repeats_block(f64::from(COLLECT_MS) / 1000.0, false, &block);
        NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes);
    }
}

/// What waited for the lock's PIN (`lock`), after the right one: opened as if just handed over.
pub fn open_held(targets: Vec<Target>) {
    open_targets(targets);
}

/// The window and `Core` are there: what came before is opened (the command line's first), and
/// later starts are listened to. A locked start (D69) keeps it for after the PIN.
pub fn started(_mtm: MainThreadMarker) {
    STARTED.with(|s| s.set(true));
    listen();
    let mut first = command_line();
    first.extend(PENDING.with(|p| p.take()));
    if first.is_empty() {
        return;
    }
    if crate::lock::is_locked() {
        crate::lock::hold_targets(first);
        return;
    }
    dispatch(first);
}

/// The library `data` is locked by another process: when a Rookparcel of this profile runs
/// there, everything to open goes to it and this process ends (status 0) half a second later,
/// so files the system opens with it right after the start follow too. False when nobody holds
/// the lock (another error). D69: a `reset` of the lock's PIN is asked there too.
pub fn forward_to_running(data: &Path, reset: Option<crate::lock::Reset>, mtm: MainThreadMarker) -> bool {
    if !lockfile::is_held(&data.join(lockfile::FILE_NAME)) {
        return false;
    }
    FORWARDING.with(|f| *f.borrow_mut() = Some(data.to_path_buf()));
    let mut all = command_line();
    all.extend(PENDING.with(|p| p.take()));
    // even with nothing to open: the running one comes to the front
    post(data, &all, reset);
    let _ = mtm;
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_millis(500));
        mainq::on_main(|| {
            if let Some(mtm) = MainThreadMarker::new() {
                NSApplication::sharedApplication(mtm).terminate(None);
            }
        });
    });
    true
}

fn profile_name() -> String {
    profile::current().name.clone().unwrap_or_default()
}

fn post(library: &Path, targets: &[Target], reset: Option<crate::lock::Reset>) {
    let args: Vec<Retained<NSString>> = targets
        .iter()
        .map(|t| match t {
            Target::File(p) => NSString::from_str(&p.to_string_lossy()),
            Target::Link(l) => NSString::from_str(l),
        })
        .collect();
    let args = NSArray::from_retained_slice(&args);
    let lib = NSString::from_str(&library.to_string_lossy());
    let (key_library, key_args, key_reset) =
        (NSString::from_str(KEY_LIBRARY), NSString::from_str(KEY_ARGS), NSString::from_str(KEY_RESET));
    let mut keys: Vec<&NSString> = vec![&key_library, &key_args];
    let mut values: Vec<&AnyObject> = Vec::new();
    values.push(&lib);
    values.push(&args);
    let reset = reset.map(|r| NSString::from_str(r.name()));
    if let Some(r) = &reset {
        keys.push(&key_reset);
        values.push(r);
    }
    let info = NSDictionary::from_slices(&keys, &values);
    // SAFETY: a dictionary of strings to objects is a dictionary of objects to objects.
    let info: Retained<NSDictionary> = unsafe { Retained::cast_unchecked(info) };
    let name = NSString::from_str(NOTIFICATION);
    let object = NSString::from_str(&profile_name());
    // SAFETY: property-list values; the object is a string, as a distributed notification needs.
    // Delivered at once even to a suspended (inactive) receiver.
    unsafe {
        NSDistributedNotificationCenter::defaultCenter()
            .postNotificationName_object_userInfo_deliverImmediately(&name, Some(&object), Some(&info), true)
    };
    eprintln!("forwarded {} file(s) and link(s) to the running Rookparcel", targets.len());
}

/// Listens for later starts of this profile.
fn listen() {
    let block = RcBlock::new(|n: NonNull<NSNotification>| {
        // SAFETY: the center hands a valid notification for the block's call.
        let n = unsafe { n.as_ref() };
        received(n);
    });
    let name = NSString::from_str(NOTIFICATION);
    let object = NSString::from_str(&profile_name());
    // SAFETY: with no queue the block runs on the thread that registered it, through its run
    // loop (the main one); the observer is kept for the process's life.
    let observer = unsafe {
        NSDistributedNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(&name),
            Some(&object),
            None,
            &block,
        )
    };
    super::lifecycle::keep_observer(observer);
}

/// A second start's files and links (for this library only: two portable copies may share a
/// profile name).
fn received(n: &NSNotification) {
    let Some(info) = n.userInfo() else { return };
    let get = |k: &str| info.objectForKey(&NSString::from_str(k));
    let library = get(KEY_LIBRARY).and_then(|o| o.downcast_ref::<NSString>().map(|s| s.to_string()));
    let mine = crate::paths::dirs().data;
    if library.as_deref().map(Path::new) != Some(mine.as_path()) {
        return;
    }
    let args: Vec<String> = get(KEY_ARGS)
        .and_then(|o| {
            o.downcast_ref::<NSArray>().map(|a| {
                a.iter().filter_map(|s| s.downcast_ref::<NSString>().map(|s| s.to_string())).collect()
            })
        })
        .unwrap_or_default();
    let targets: Vec<Target> = args.iter().filter_map(|a| target(a, Path::new("/"))).collect();
    // D69: Option held or `--reset-lock` at that start: the reset question first, outside the
    // notification's block (it is modal)
    let reset = get(KEY_RESET)
        .and_then(|o| o.downcast_ref::<NSString>().map(|s| s.to_string()))
        .and_then(|s| crate::lock::Reset::from_name(&s));
    match reset {
        Some(how) => mainq::on_main(move || {
            crate::lock::reset(how);
            show_or_open(targets);
        }),
        None => show_or_open(targets),
    }
}

/// A second start's files and links are opened; without any, the window comes to the front (or,
/// while locked, the PIN is asked for).
fn show_or_open(targets: Vec<Target>) {
    if targets.is_empty() {
        super::lifecycle::show_window();
    } else {
        open_targets(targets);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_group_excludes_links_and_keeps_file_order() {
        let (files, links) = split(vec![
            Target::File("b.torrent".into()),
            Target::Link("magnet:?xt=test".into()),
            Target::File("a.torrent".into()),
            Target::Link("https://example.org/c.torrent".into()),
        ]);
        assert_eq!(files, [PathBuf::from("b.torrent"), PathBuf::from("a.torrent")]);
        assert_eq!(links, ["magnet:?xt=test", "https://example.org/c.torrent"]);
    }
}
