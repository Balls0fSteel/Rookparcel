//! Options > Auto Shutdown: the countdown dialog and the power actions.
//!
//! The decision lives in `frontend::auto_shutdown`; the main window runs it on its timer and
//! drives the countdown dialog from there ([`tick`], [`close`]), so the dialog only shows the
//! seconds and offers Cancel.
//!
//! The OS calls go through [`perform`]. Test builds record the call instead of making it, and
//! with the environment variable `ROOKPARCEL_POWER_DRY_RUN` set the release build reports what
//! it would have done instead of doing it (for trying the whole path by hand).

use std::cell::{Cell, RefCell};
use std::ptr::{null, null_mut};

use rookparcel_frontend::auto_shutdown::Action;
use rookparcel_frontend::tr;
use windows_sys::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Power::{IsPwrHibernateAllowed, IsPwrSuspendAllowed};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BS_DEFPUSHBUTTON, DLGTEMPLATE, DialogBoxIndirectParamW, EndDialog, GetDlgItem, GetWindowLongPtrW,
    HWND_TOPMOST, IDCANCEL, SWP_NOMOVE, SWP_NOSIZE, SendMessageW, SetForegroundWindow, SetWindowLongPtrW,
    SetWindowPos, SetWindowTextW, WM_APP, WM_COMMAND, WM_DESTROY, WM_INITDIALOG, WS_CHILD, WS_TABSTOP,
    WS_VISIBLE,
};

use crate::dialogs::{BUTTON, DWLP_USER, STATIC, Template};
use crate::util::{loword, wide};

/// The OS action after a countdown (Quit is the app's own exit).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Power {
    Standby,
    Hibernate,
    ShutDown,
}

impl Power {
    pub fn of(action: Action) -> Option<Power> {
        match action {
            Action::Quit => None,
            Action::Standby => Some(Power::Standby),
            Action::Hibernate => Some(Power::Hibernate),
            Action::ShutDown => Some(Power::ShutDown),
        }
    }

    fn what(self) -> &'static str {
        match self {
            Power::Standby => tr!(PowerStandby),
            Power::Hibernate => tr!(PowerHibernate),
            Power::ShutDown => tr!(PowerShutDown),
        }
    }
}

/// Whether the computer can do this (Standby and Hibernate can be switched off or missing) and
/// this Windows account may: all three need the shutdown privilege, which a policy can take
/// away. The menus grey the items it cannot.
pub fn available(action: Action) -> bool {
    let able = match action {
        Action::Quit => return true,
        Action::ShutDown => true,
        Action::Standby => unsafe { IsPwrSuspendAllowed() },
        Action::Hibernate => unsafe { IsPwrHibernateAllowed() },
    };
    able && rookparcel_nox::power::shutdown_privilege().is_ok()
}

const DRY_RUN: &str = "ROOKPARCEL_POWER_DRY_RUN";

/// Puts the computer on standby or into hibernation (returning after it wakes), or starts the
/// shutdown. The caller has saved everything first.
pub fn perform(p: Power) -> Result<(), String> {
    if std::env::var_os(DRY_RUN).is_some() {
        return Err(tr!(ShutdownDryRun, name = DRY_RUN, what = p.what()));
    }
    os::perform(p).map_err(|e| match p {
        Power::Standby => tr!(ShutdownErrStandby, error = e),
        Power::Hibernate => tr!(ShutdownErrHibernate, error = e),
        Power::ShutDown => tr!(ShutdownErrShutDown, error = e),
    })
}

#[cfg(not(test))]
mod os {
    use windows_sys::Win32::System::Power::SetSuspendState;
    use windows_sys::Win32::System::Shutdown::{
        EWX_POWEROFF, EWX_SHUTDOWN, ExitWindowsEx, SHTDN_REASON_FLAG_PLANNED, SHTDN_REASON_MAJOR_APPLICATION,
        SHTDN_REASON_MINOR_OTHER,
    };

    use super::Power;

    pub fn perform(p: Power) -> Result<(), std::io::Error> {
        // both SetSuspendState and ExitWindowsEx need the shutdown privilege enabled
        rookparcel_nox::power::shutdown_privilege()?;
        let ok = unsafe {
            match p {
                Power::Standby => SetSuspendState(false, false, false),
                Power::Hibernate => SetSuspendState(true, false, false),
                // planned, so the event log does not ask why; no EWX_FORCE: programs with
                // unsaved work may still hold the shutdown back
                Power::ShutDown => {
                    ExitWindowsEx(
                        EWX_SHUTDOWN | EWX_POWEROFF,
                        SHTDN_REASON_MAJOR_APPLICATION | SHTDN_REASON_MINOR_OTHER | SHTDN_REASON_FLAG_PLANNED,
                    ) != 0
                }
            }
        };
        if ok { Ok(()) } else { Err(std::io::Error::last_os_error()) }
    }
}

#[cfg(test)]
mod os {
    //! Tests never touch the power state: the calls are recorded.

    use std::cell::RefCell;

    use super::Power;

    thread_local! {
        pub static CALLS: RefCell<Vec<Power>> = const { RefCell::new(Vec::new()) };
    }

    pub fn perform(p: Power) -> Result<(), std::io::Error> {
        CALLS.with(|c| c.borrow_mut().push(p));
        Ok(())
    }
}

thread_local! {
    /// The countdown dialog while it is open.
    static OPEN: Cell<HWND> = const { Cell::new(null_mut()) };
    /// Shut down once the app has exited (its state saved on the way out).
    static AFTER_EXIT: RefCell<Option<Power>> = const { RefCell::new(None) };
}

/// Asks for `p` after the main window is gone and the session has shut down.
pub fn after_exit(p: Power) {
    AFTER_EXIT.with(|a| *a.borrow_mut() = Some(p));
}

pub fn take_after_exit() -> Option<Power> {
    AFTER_EXIT.with(|a| a.borrow_mut().take())
}

/// How a countdown ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    /// The user's Cancel (or Escape, or the close box).
    Cancelled,
    /// Time is up: do it.
    TimeUp,
    /// New work came: the countdown is off, the mode stays.
    Aborted,
}

/// `lParam`: the text with the seconds left now, a `*const Vec<u16>` (sent, never posted).
const WM_COUNTDOWN: u32 = WM_APP + 60;
/// `wParam`: 1 time up, 2 aborted.
const WM_COUNTDOWN_END: u32 = WM_APP + 61;
const ID_TEXT: u16 = 100;
const SS_NOPREFIX: u32 = 0x80;
/// Breaks a word wider than the control too: torrent names often have no spaces.
const SS_EDITCONTROL: u32 = 0x2000;

struct State {
    text: Vec<u16>,
    outcome: Outcome,
}

/// Shows the countdown (modal, on top of every window, the owner possibly hidden in the tray)
/// until Cancel, [`close`] or the window's end.
pub fn countdown(owner: HWND, text: &str) -> Outcome {
    let mut st = State { text: wide(text), outcome: Outcome::Cancelled };
    let t = template();
    unsafe {
        DialogBoxIndirectParamW(
            GetModuleHandleW(null()),
            t.as_ptr() as *const DLGTEMPLATE,
            owner,
            Some(proc_),
            &mut st as *mut State as LPARAM,
        );
    }
    st.outcome
}

pub fn is_open() -> bool {
    !OPEN.with(Cell::get).is_null()
}

/// The countdown dialog while it is open, else null (the lock leaves it shown, D69).
pub fn window() -> HWND {
    OPEN.with(Cell::get)
}

/// The text with the seconds left now, if the countdown is showing.
pub fn tick(text: &str) {
    let dlg = OPEN.with(Cell::get);
    if !dlg.is_null() {
        let text = wide(text);
        unsafe { SendMessageW(dlg, WM_COUNTDOWN, 0, &text as *const Vec<u16> as LPARAM) };
    }
}

/// Ends the countdown from outside (time up, or aborted by new work).
pub fn close(outcome: Outcome) {
    let dlg = OPEN.with(Cell::get);
    let code = match outcome {
        Outcome::Cancelled => IDCANCEL as usize,
        Outcome::TimeUp => 1,
        Outcome::Aborted => 2,
    };
    if !dlg.is_null() {
        unsafe { SendMessageW(dlg, WM_COUNTDOWN_END, code, 0) };
    }
}

fn template() -> Vec<u16> {
    // room for a torrent's name on three lines (50 wide characters, D116) and the action on two;
    // an & in it is shown as it is
    let mut t = Template::new(220, 82);
    let style = WS_CHILD | WS_VISIBLE | SS_NOPREFIX | SS_EDITCONTROL;
    t.item(STATIC, ID_TEXT, style, [10, 8, 200, 44], "");
    t.item(
        BUTTON,
        IDCANCEL as u16,
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
        [85, 60, 50, 14],
        tr!(BtnCancel),
    );
    t.finish()
}

unsafe fn show(dlg: HWND, st: &State) {
    unsafe { SetWindowTextW(GetDlgItem(dlg, ID_TEXT as i32), st.text.as_ptr()) };
}

unsafe extern "system" fn proc_(dlg: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> isize {
    unsafe {
        if let Some(r) = crate::theme::dialog_message(dlg, msg, wp, lp) {
            return r;
        }
        let st = GetWindowLongPtrW(dlg, DWLP_USER) as *mut State;
        match msg {
            WM_INITDIALOG => {
                SetWindowLongPtrW(dlg, DWLP_USER, lp);
                let st = &*(lp as *const State);
                let title = wide(tr!(ShutdownTitle));
                SetWindowTextW(dlg, title.as_ptr());
                show(dlg, st);
                OPEN.with(|o| o.set(dlg));
                SetWindowPos(dlg, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
                SetForegroundWindow(dlg);
                1
            }
            WM_COUNTDOWN if !st.is_null() => {
                (*st).text.clone_from(&*(lp as *const Vec<u16>));
                show(dlg, &*st);
                1
            }
            WM_COUNTDOWN_END if !st.is_null() => {
                (*st).outcome = if wp == 1 { Outcome::TimeUp } else { Outcome::Aborted };
                EndDialog(dlg, wp as isize);
                1
            }
            WM_COMMAND if loword(wp) as i32 == IDCANCEL && !st.is_null() => {
                (*st).outcome = Outcome::Cancelled;
                EndDialog(dlg, IDCANCEL as isize);
                1
            }
            WM_DESTROY => {
                OPEN.with(|o| {
                    if o.get() == dlg {
                        o.set(null_mut());
                    }
                });
                0
            }
            _ => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    //! The dialog built from its template, hidden and modeless, driven through its messages.

    use windows_sys::Win32::UI::WindowsAndMessaging::{CreateDialogIndirectParamW, DestroyWindow};

    use super::*;
    use crate::util::window_text;

    struct Fixture {
        dlg: HWND,
        st: Box<State>,
    }

    impl Fixture {
        fn new(text: &str) -> Fixture {
            let mut st = Box::new(State { text: wide(text), outcome: Outcome::Cancelled });
            let t = template();
            let dlg = unsafe {
                CreateDialogIndirectParamW(
                    GetModuleHandleW(null()),
                    t.as_ptr() as *const DLGTEMPLATE,
                    null_mut(),
                    Some(proc_),
                    &mut *st as *mut State as LPARAM,
                )
            };
            assert!(!dlg.is_null(), "the template does not load");
            Fixture { dlg, st }
        }

        fn text(&self) -> String {
            unsafe { window_text(GetDlgItem(self.dlg, ID_TEXT as i32)) }
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            unsafe { DestroyWindow(self.dlg) };
        }
    }

    #[test]
    fn the_countdown_shows_the_seconds_and_cancel_ends_it() {
        let f = Fixture::new("R&B: finished downloading\nin 0:30.");
        assert!(is_open());
        assert_eq!(unsafe { window_text(f.dlg) }, "Auto Shutdown");
        assert_eq!(f.text(), "R&B: finished downloading\nin 0:30.");
        tick("in 0:01.");
        assert_eq!(f.text(), "in 0:01.");
        unsafe { SendMessageW(f.dlg, WM_COMMAND, IDCANCEL as usize, 0) };
        assert_eq!(f.st.outcome, Outcome::Cancelled);
        drop(f);
        assert!(!is_open(), "closed with its window");
        tick("in 0:05."); // nothing open: no effect
    }

    #[test]
    fn the_timer_ends_the_countdown_when_time_is_up_or_new_work_comes() {
        for outcome in [Outcome::TimeUp, Outcome::Aborted] {
            let f = Fixture::new("in 0:30.");
            close(outcome);
            assert_eq!(f.st.outcome, outcome);
        }
    }

    #[test]
    fn power_actions_are_recorded_not_made_in_tests() {
        assert_eq!(Power::of(Action::Quit), None);
        assert_eq!(Power::of(Action::Standby), Some(Power::Standby));
        for p in [Power::Standby, Power::Hibernate, Power::ShutDown] {
            perform(p).unwrap();
        }
        let calls = os::CALLS.with(|c| c.borrow().clone());
        assert_eq!(calls, [Power::Standby, Power::Hibernate, Power::ShutDown]);
        assert!(available(Action::Quit) && available(Action::ShutDown));

        assert_eq!(take_after_exit(), None);
        after_exit(Power::ShutDown);
        assert_eq!(take_after_exit(), Some(Power::ShutDown));
        assert_eq!(take_after_exit(), None);
    }
}
