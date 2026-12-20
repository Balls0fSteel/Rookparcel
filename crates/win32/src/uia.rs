//! UI Automation for the drawn controls. Each has a real HWND, so Windows supplies
//! tree navigation, bounds, focus and hit testing. We provide the label, read-only
//! value and tab-stop status. COM can retain a provider across updates, even after its window is gone.
//! Only the UI thread touches WINDOWS. Clients read a synchronized snapshot, never App.

use crate::util::wide;
use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::c_void,
    ptr::null_mut,
    sync::{Arc, RwLock},
};
use windows_sys::Win32::{Foundation::*, System::Variant::*, UI::Accessibility::*};
use windows_sys::core::{BSTR, GUID, HRESULT, PCWSTR};

thread_local! {
    static WINDOWS: RefCell<HashMap<HWND, Arc<Provider>>> = RefCell::default();
}

#[repr(C)]
struct Provider {
    simple: &'static Simple,
    value: &'static Value,
    hwnd: usize,
    kind: i32,
    text: RwLock<Option<(String, String)>>,
}

pub fn update(hwnd: HWND, kind: i32, name: &str, value: &str) {
    WINDOWS.with_borrow_mut(|windows| {
        let provider = windows.entry(hwnd).or_insert_with(|| {
            Arc::new(Provider {
                simple: &SIMPLE,
                value: &VALUE,
                hwnd: hwnd as usize,
                kind,
                text: RwLock::default(),
            })
        });
        let mut text = provider.text.write().unwrap();
        if !text.as_ref().is_some_and(|(n, v)| n == name && v == value) {
            *text = Some((name.to_owned(), value.to_owned()));
        }
    });
}

/// A keyboard edit changes the scheduler cell without moving HWND focus.
/// Announce just those changes, outside the grid's state borrow.
pub unsafe fn announce(hwnd: HWND, before: &str, after: &str) {
    unsafe {
        if before == after || UiaClientsAreListening() == 0 {
            return;
        }
        let Some(p) = WINDOWS.with_borrow(|w| w.get(&hwnd).cloned()) else {
            return;
        };
        let variant = |text: &str| {
            let mut v = VARIANT::default();
            v.Anonymous.Anonymous.vt = VT_BSTR;
            v.Anonymous.Anonymous.Anonymous.bstrVal = SysAllocString(wide(text).as_ptr());
            v
        };
        let mut old = variant(before);
        let mut new = variant(after);
        UiaRaiseAutomationPropertyChangedEvent(
            Arc::as_ptr(&p).cast_mut().cast(),
            UIA_ValueValuePropertyId,
            old,
            new,
        );
        VariantClear(&mut old);
        VariantClear(&mut new);
    }
}

pub fn remove(hwnd: HWND) {
    if let Some(provider) = WINDOWS.with_borrow_mut(|w| w.remove(&hwnd)) {
        *provider.text.write().unwrap() = None;
    }
}

pub unsafe fn object(hwnd: HWND, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    if lp as i32 != UiaRootObjectId {
        return None;
    }
    let p = WINDOWS.with_borrow(|w| w.get(&hwnd).cloned())?;
    Some(unsafe { UiaReturnRawElementProvider(hwnd, wp, lp, Arc::as_ptr(&p).cast_mut().cast()) })
}

// windows-sys only includes the C entry points. These are the ABI layouts from
// UIAutomationCore.h, both beginning with IUnknown. Each COM reference holds one Arc.
type This = *const Provider;
type Second = *const &'static Value;
type Out = *mut *mut c_void;
#[repr(C)]
struct Unknown<T> {
    query: unsafe extern "system" fn(T, *const GUID, Out) -> HRESULT,
    add: unsafe extern "system" fn(T) -> u32,
    release: unsafe extern "system" fn(T) -> u32,
}
#[repr(C)]
struct Simple {
    base: Unknown<This>,
    options: unsafe extern "system" fn(This, *mut i32) -> HRESULT,
    pattern: unsafe extern "system" fn(This, i32, Out) -> HRESULT,
    property: unsafe extern "system" fn(This, i32, *mut VARIANT) -> HRESULT,
    host: unsafe extern "system" fn(This, Out) -> HRESULT,
}
#[repr(C)]
struct Value {
    base: Unknown<Second>,
    set: unsafe extern "system" fn(Second, PCWSTR) -> HRESULT,
    get: unsafe extern "system" fn(Second, *mut BSTR) -> HRESULT,
    readonly: unsafe extern "system" fn(Second, *mut i32) -> HRESULT,
}

static SIMPLE: Simple = Simple { base: Unknown { query, add, release }, options, pattern, property, host };
static VALUE: Value = Value {
    base: Unknown { query: value_query, add: value_add, release: value_release },
    set,
    get,
    readonly,
};

const UNKNOWN_ID: GUID = GUID::from_u128(0x00000000_0000_0000_c000_000000000046);
const SIMPLE_ID: GUID = GUID::from_u128(0xd6dd68d1_86fd_4332_8666_9abedea2d24c);
const VALUE_ID: GUID = GUID::from_u128(0xc7935180_6fb3_4201_b174_7df73adbf64a);

unsafe extern "system" fn query(p: This, iid: *const GUID, out: Out) -> HRESULT {
    if out.is_null() || iid.is_null() {
        return E_POINTER;
    }
    unsafe {
        let same = |id: GUID| {
            (*iid).data1 == id.data1
                && (*iid).data2 == id.data2
                && (*iid).data3 == id.data3
                && (*iid).data4 == id.data4
        };
        *out = if same(UNKNOWN_ID) || same(SIMPLE_ID) {
            p.cast_mut().cast()
        } else if same(VALUE_ID) {
            (&raw const (*p).value).cast_mut().cast()
        } else {
            null_mut()
        };
        if (*out).is_null() {
            return E_NOINTERFACE;
        }
        add(p);
        S_OK
    }
}
unsafe extern "system" fn add(p: This) -> u32 {
    unsafe {
        Arc::increment_strong_count(p);
        let a = std::mem::ManuallyDrop::new(Arc::from_raw(p));
        Arc::strong_count(&a) as u32
    }
}
unsafe extern "system" fn release(p: This) -> u32 {
    let a = unsafe { Arc::from_raw(p) };
    (Arc::strong_count(&a) - 1) as u32
}
unsafe fn owner(p: Second) -> This {
    unsafe { p.byte_sub(std::mem::offset_of!(Provider, value)).cast() }
}
unsafe extern "system" fn value_query(p: Second, i: *const GUID, out: Out) -> HRESULT {
    unsafe { query(owner(p), i, out) }
}
unsafe extern "system" fn value_add(p: Second) -> u32 {
    unsafe { add(owner(p)) }
}
unsafe extern "system" fn value_release(p: Second) -> u32 {
    unsafe { release(owner(p)) }
}

unsafe extern "system" fn options(_: This, out: *mut i32) -> HRESULT {
    unsafe {
        *out = ProviderOptions_ServerSideProvider;
    }
    S_OK
}
unsafe extern "system" fn pattern(p: This, id: i32, out: Out) -> HRESULT {
    unsafe {
        if id == UIA_ValuePatternId {
            return query(p, &VALUE_ID, out);
        }
        *out = null_mut();
        S_OK
    }
}
unsafe extern "system" fn host(p: This, out: Out) -> HRESULT {
    unsafe {
        if (*p).text.read().unwrap().is_none() {
            return UIA_E_ELEMENTNOTAVAILABLE as HRESULT;
        }
        UiaHostProviderFromHwnd((*p).hwnd as HWND, out)
    }
}
unsafe extern "system" fn property(p: This, id: i32, out: *mut VARIANT) -> HRESULT {
    unsafe {
        *out = VARIANT::default();
        let data = (*p).text.read().unwrap();
        let Some((name, value)) = data.as_ref() else {
            return UIA_E_ELEMENTNOTAVAILABLE as HRESULT;
        };
        let v = &mut (*out).Anonymous.Anonymous;
        if id == UIA_ControlTypePropertyId {
            v.vt = VT_I4;
            v.Anonymous.lVal = (*p).kind;
        } else if id == UIA_NamePropertyId || id == UIA_ValueValuePropertyId {
            v.vt = VT_BSTR;
            v.Anonymous.bstrVal =
                SysAllocString(wide(if id == UIA_NamePropertyId { name } else { value }).as_ptr());
        } else if [
            UIA_IsControlElementPropertyId,
            UIA_IsContentElementPropertyId,
            // All the drawn controls using this provider have WS_TABSTOP. The
            // HWND host alone reports a custom Text element as non-focusable.
            UIA_IsKeyboardFocusablePropertyId,
            UIA_ValueIsReadOnlyPropertyId,
        ]
        .contains(&id)
        {
            v.vt = VT_BOOL;
            v.Anonymous.boolVal = -1;
        }
        S_OK
    }
}
unsafe extern "system" fn set(_: Second, _: PCWSTR) -> HRESULT {
    UIA_E_INVALIDOPERATION as HRESULT
}
unsafe extern "system" fn get(p: Second, out: *mut BSTR) -> HRESULT {
    unsafe {
        let data = (*owner(p)).text.read().unwrap();
        let Some((_, value)) = data.as_ref() else {
            return UIA_E_ELEMENTNOTAVAILABLE as HRESULT;
        };
        *out = SysAllocString(wide(value).as_ptr());
        S_OK
    }
}
unsafe extern "system" fn readonly(_: Second, out: *mut i32) -> HRESULT {
    unsafe {
        *out = 1;
    }
    S_OK
}

/// The native UIA proxies find a control's label in the preceding static.
/// Keep it zero-sized and out of the tab order where the visible caption
/// belongs to another control (e.g. a checkbox that enables a path edit).
pub unsafe fn label(control: HWND, name: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        if control.is_null() || name.is_empty() {
            return;
        }
        let text = rookparcel_frontend::lang::plain(name);
        crate::util::child(
            GetParent(control),
            windows_sys::core::w!("STATIC"),
            &text,
            WS_CHILD | WS_VISIBLE,
            0,
            (0x4000 + GetDlgCtrlID(control)) as usize,
        );
        position_label(control);
    }
}

/// Controls placed at HWND_TOP during layout need their label moved with them.
pub unsafe fn position_label(control: HWND) {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        let label = GetDlgItem(GetParent(control), 0x4000 + GetDlgCtrlID(control));
        let prev = GetWindow(control, GW_HWNDPREV);
        if !label.is_null() && label != prev {
            SetWindowPos(label, prev, 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retained_value_provider_tracks_updates_and_window_destruction() {
        let hwnd = null_mut();
        update(hwnd, UIA_TextControlTypeId, "Hash", "before");
        let p = WINDOWS.with_borrow(|w| w[&hwnd].clone());
        let this = Arc::as_ptr(&p);
        unsafe {
            let mut focusable = VARIANT::default();
            assert_eq!(property(this, UIA_IsKeyboardFocusablePropertyId, &mut focusable), S_OK);
            assert_eq!(focusable.Anonymous.Anonymous.vt, VT_BOOL);
            assert_eq!(focusable.Anonymous.Anonymous.Anonymous.boolVal, -1);
            let mut raw = null_mut();
            assert_eq!(pattern(this, UIA_ValuePatternId, &mut raw), S_OK);
            let second: Second = raw.cast();
            let mut identity = null_mut();
            assert_eq!(value_query(second, &UNKNOWN_ID, &mut identity), S_OK);
            assert_eq!(identity, this.cast_mut().cast());
            release(this);
            update(hwnd, UIA_TextControlTypeId, "Hash", "after");
            let mut value = std::ptr::null();
            assert_eq!(get(second, &mut value), S_OK);
            assert_eq!(std::slice::from_raw_parts(value, SysStringLen(value) as usize), &wide("after")[..5]);
            SysFreeString(value);
            remove(hwnd);
            drop(p);
            assert_eq!(get(second, &mut value), UIA_E_ELEMENTNOTAVAILABLE as HRESULT);
            assert_eq!(value_release(second), 0);
        }
    }
}
