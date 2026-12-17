//! Whether the network costs by the byte, for Preferences > Transfer Cap's "On metered
//! connections" (D108): Network.framework's path monitor, which reports a path as *expensive*
//! (a cellular link or an iPhone's hotspot) or *constrained* (Low Data Mode on the interface).
//! Either counts as metered. Updates come on the main queue whenever the path changes, and are
//! handed to the engine (`SessionHandle::set_metered`; a remote window's server decides for
//! itself, so its handle ignores them). A plain C API: a few lines of FFI, no crate.

use std::ffi::c_void;

use block2::RcBlock;

#[link(name = "Network", kind = "framework")]
unsafe extern "C" {
    fn nw_path_monitor_create() -> *mut c_void;
    fn nw_path_monitor_set_queue(monitor: *mut c_void, queue: *const c_void);
    fn nw_path_monitor_set_update_handler(monitor: *mut c_void, handler: &block2::Block<dyn Fn(*mut c_void)>);
    fn nw_path_monitor_start(monitor: *mut c_void);
    fn nw_path_get_status(path: *mut c_void) -> i32;
    fn nw_path_is_expensive(path: *mut c_void) -> bool;
    fn nw_path_is_constrained(path: *mut c_void) -> bool;
}

unsafe extern "C" {
    /// The main queue's object (`dispatch_get_main_queue()` is a macro returning its address).
    static _dispatch_main_q: c_void;
}

/// `nw_path_status_satisfied`: a usable path.
const SATISFIED: i32 = 1;

/// Starts watching, for the life of the process (the monitor is never cancelled, so it is
/// never released either).
pub fn watch(h: rookparcel_core::SessionHandle) {
    let handler = RcBlock::new(move |path: *mut c_void| {
        // SAFETY: the path is valid for this call (Network.framework's handler contract).
        let (status, metered) =
            unsafe { (nw_path_get_status(path), nw_path_is_expensive(path) || nw_path_is_constrained(path)) };
        // without a usable path nothing flows; the last answer stands
        if status == SATISFIED {
            // its own handle: a callback that comes while the app is borrowed is not lost
            h.set_metered(Some(metered));
        }
    });
    // SAFETY: the monitor is created, given the main queue (which lives as long as the process)
    // and a handler it copies, and started, in the order the API asks; it is kept for good.
    unsafe {
        let monitor = nw_path_monitor_create();
        if monitor.is_null() {
            return;
        }
        nw_path_monitor_set_queue(monitor, std::ptr::addr_of!(_dispatch_main_q));
        nw_path_monitor_set_update_handler(monitor, &handler);
        nw_path_monitor_start(monitor);
    }
}
