//! Whether the network costs by the byte, for Preferences > Transfer Cap's "On metered
//! connections" (D108): the Network List Manager's `INetworkCostManager::GetCost`, the cost
//! Windows gives the machine's connections (Settings > Network > "Metered connection", or a
//! cellular link). The main window's timer asks once a minute and hands a changed answer to the
//! engine (`SessionHandle::set_metered`); a remote window's server decides for itself, so none
//! is asked there. windows-sys does not describe the interface: its methods are declared here
//! in the order `netlistmgr.h` gives them.

use std::cell::Cell;
use std::ffi::c_void;
use std::ptr::null_mut;
use std::time::{Duration, Instant};

use windows_sys::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows_sys::core::{GUID, HRESULT};

/// `CLSID_NetworkListManager`.
const CLSID_NETWORK_LIST_MANAGER: GUID = GUID::from_u128(0xdcb00c01_570f_4a9b_8d69_199fdba5723b);
const IID_INETWORK_COST_MANAGER: GUID = GUID::from_u128(0xdcb00008_570f_4a9b_8d69_199fdba5723b);

/// `NLM_CONNECTION_COST` flags.
const COST_UNRESTRICTED: u32 = 0x1;
const COST_FIXED: u32 = 0x2;
const COST_VARIABLE: u32 = 0x4;
const COST_OVERDATALIMIT: u32 = 0x1_0000;
const COST_ROAMING: u32 = 0x4_0000;

/// How often the timer asks.
const EVERY: Duration = Duration::from_secs(60);

type Method = unsafe extern "system" fn();

/// `INetworkCostManager`'s table: `IUnknown`'s three, then its own three.
#[repr(C)]
struct CostManagerVtbl {
    query_interface: Method,
    add_ref: Method,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    /// `GetCost(DWORD *pCost, NLM_SOCKADDR *pDestIPAddr)`; no address asks for the machine.
    get_cost: unsafe extern "system" fn(*mut c_void, *mut u32, *const c_void) -> HRESULT,
    get_data_plan_status: Method,
    set_destination_addresses: Method,
}

/// What a cost says: a fixed or variable plan, one over its limit or roaming is metered; an
/// unrestricted one is not; anything else (unknown, no connection) can't be told.
fn from_cost(cost: u32) -> Option<bool> {
    if cost & (COST_FIXED | COST_VARIABLE | COST_OVERDATALIMIT | COST_ROAMING) != 0 {
        Some(true)
    } else if cost & COST_UNRESTRICTED != 0 {
        Some(false)
    } else {
        None
    }
}

/// Windows' answer now; `None` when it can't tell or the call fails.
fn ask() -> Option<bool> {
    // SAFETY: COM on this thread for the call's length; the object is released before it ends
    unsafe {
        let init = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
        let mut obj: *mut c_void = null_mut();
        let mut answer = None;
        if CoCreateInstance(
            &CLSID_NETWORK_LIST_MANAGER,
            null_mut(),
            CLSCTX_INPROC_SERVER,
            &IID_INETWORK_COST_MANAGER,
            &mut obj,
        ) >= 0
            && !obj.is_null()
        {
            // a COM object starts with its table's pointer
            let vt = &**(obj as *const *const CostManagerVtbl);
            let mut cost = 0u32;
            if (vt.get_cost)(obj, &mut cost, std::ptr::null()) >= 0 {
                answer = from_cost(cost);
            }
            (vt.release)(obj);
        }
        // S_OK and S_FALSE both count; RPC_E_CHANGED_MODE (another model) does not
        if init >= 0 {
            CoUninitialize();
        }
        answer
    }
}

thread_local! {
    /// When the timer last asked, and the answer the engine was given.
    static LAST: Cell<Option<(Instant, Option<bool>)>> = const { Cell::new(None) };
}

/// The timer's step: asks at once the first time and then once a minute, and gives the answer
/// only when it differs from the last one given (so the engine logs each change once).
pub fn poll() -> Option<Option<bool>> {
    let now = Instant::now();
    let last = LAST.get();
    if last.is_some_and(|(at, _)| now.duration_since(at) < EVERY) {
        return None;
    }
    // stamped before asking: COM's wait can run the timer again, which then waits its minute
    LAST.set(Some((now, last.and_then(|(_, a)| a))));
    let answer = ask();
    LAST.set(Some((now, answer)));
    (last.map(|(_, a)| a) != Some(answer)).then_some(answer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cost_says_whether_the_network_is_metered() {
        assert_eq!(from_cost(0), None);
        assert_eq!(from_cost(COST_UNRESTRICTED), Some(false));
        assert_eq!(from_cost(COST_FIXED), Some(true));
        assert_eq!(from_cost(COST_VARIABLE), Some(true));
        // a plan near its limit or congested is still unrestricted
        assert_eq!(from_cost(COST_UNRESTRICTED | 0x2_0000 | 0x8_0000), Some(false));
        assert_eq!(from_cost(COST_FIXED | COST_OVERDATALIMIT), Some(true));
        assert_eq!(from_cost(COST_UNRESTRICTED | COST_ROAMING), Some(true));
    }
}
