//! What this computer lets the daemon do for Auto Shutdown (D117): a daemon has nobody in front
//! of it, so an action is offered only when the system allows it without asking for a password.
//!
//! Linux asks systemd-logind through `busctl` (part of systemd): `CanPowerOff` and the others
//! must answer "yes" ("challenge" means polkit would ask). Windows needs the shutdown privilege
//! in the process's token, which services as LocalService lack. macOS and the BSDs offer Quit
//! alone: loginwindow takes events only from a logged-on user's applications.
//!
//! With `ROOKPARCEL_POWER_DRY_RUN` set nothing is done; [`perform`] says what would have been.

use rookparcel_frontend::auto_shutdown::Action;
use rookparcel_frontend::tr;

const DRY_RUN: &str = "ROOKPARCEL_POWER_DRY_RUN";

/// The actions this process may take now, without anyone's password.
pub fn offered() -> Vec<Action> {
    Action::ALL.into_iter().filter(|&a| a == Action::Quit || os::allowed(a)).collect()
}

/// Does it (Quit: nothing, the caller's own exit). The caller has saved everything first.
pub fn perform(action: Action) -> Result<(), String> {
    if action == Action::Quit {
        return Ok(());
    }
    if std::env::var_os(DRY_RUN).is_some() {
        let what = match action {
            Action::Quit | Action::ShutDown => tr!(PowerShutDown),
            Action::Standby => tr!(PowerStandby),
            Action::Hibernate => tr!(PowerHibernate),
        };
        return Err(tr!(ShutdownDryRun, name = DRY_RUN, what));
    }
    os::perform(action).map_err(|e| failed(action, &e))
}

/// The message for an action that the system refused.
pub fn failed(action: Action, error: &str) -> String {
    match action {
        Action::Quit => error.to_owned(),
        Action::Standby => tr!(ShutdownErrStandby, error),
        Action::Hibernate => tr!(ShutdownErrHibernate, error),
        Action::ShutDown => tr!(ShutdownErrShutDown, error),
    }
}

#[cfg(target_os = "linux")]
mod os {
    use std::process::{Command, Stdio};

    use rookparcel_frontend::auto_shutdown::Action;

    /// logind's method.
    fn method(action: Action) -> &'static str {
        match action {
            Action::Standby => "Suspend",
            Action::Hibernate => "Hibernate",
            Action::Quit | Action::ShutDown => "PowerOff",
        }
    }

    /// `busctl call` on logind's manager. By its full path: never a program of that name in
    /// some folder of `PATH`.
    fn logind(args: &[&str]) -> Result<String, String> {
        let out = Command::new("/usr/bin/busctl")
            .args(["--system", "--no-pager", "--timeout=5", "call", "org.freedesktop.login1"])
            .args(["/org/freedesktop/login1", "org.freedesktop.login1.Manager"])
            .args(args)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| e.to_string())?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_owned())
        }
    }

    pub fn allowed(action: Action) -> bool {
        logind(&[&format!("Can{}", method(action))]).is_ok_and(|a| says_yes(&a))
    }

    /// busctl prints a string answer as `s "yes"`.
    pub(super) fn says_yes(answer: &str) -> bool {
        answer == "s \"yes\""
    }

    pub fn perform(action: Action) -> Result<(), String> {
        // not interactive: nobody is there to answer polkit
        logind(&[method(action), "b", "false"]).map(|_| ())
    }
}

#[cfg(windows)]
mod os {
    use std::ptr::null;

    use rookparcel_frontend::auto_shutdown::Action;
    use windows_sys::Win32::System::Power::{IsPwrHibernateAllowed, IsPwrSuspendAllowed, SetSuspendState};
    use windows_sys::Win32::System::Shutdown::{
        InitiateSystemShutdownExW, SHTDN_REASON_FLAG_PLANNED, SHTDN_REASON_MAJOR_APPLICATION,
        SHTDN_REASON_MINOR_OTHER,
    };

    pub fn allowed(action: Action) -> bool {
        super::shutdown_privilege().is_ok()
            && unsafe {
                match action {
                    Action::Standby => IsPwrSuspendAllowed(),
                    Action::Hibernate => IsPwrHibernateAllowed(),
                    Action::Quit | Action::ShutDown => true,
                }
            }
    }

    pub fn perform(action: Action) -> Result<(), String> {
        super::shutdown_privilege().map_err(|e| e.to_string())?;
        let ok = unsafe {
            match action {
                Action::Standby => SetSuspendState(false, false, false),
                Action::Hibernate => SetSuspendState(true, false, false),
                // works from a service too, unlike ExitWindowsEx; programs are not forced closed
                Action::Quit | Action::ShutDown => {
                    InitiateSystemShutdownExW(
                        null(),
                        null(),
                        0,
                        0,
                        0,
                        SHTDN_REASON_MAJOR_APPLICATION | SHTDN_REASON_MINOR_OTHER | SHTDN_REASON_FLAG_PLANNED,
                    ) != 0
                }
            }
        };
        if ok { Ok(()) } else { Err(std::io::Error::last_os_error().to_string()) }
    }
}

/// Enables the shutdown privilege in this process's token; an error when the account does not
/// hold it. The desktop window asks this too, before it offers Shut Down.
#[cfg(windows)]
pub fn shutdown_privilege() -> std::io::Result<()> {
    use std::mem::zeroed;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_NOT_ALL_ASSIGNED, GetLastError};
    use windows_sys::Win32::Security::{
        AdjustTokenPrivileges, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED, SE_SHUTDOWN_NAME,
        TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    // SAFETY: the token is ours, opened and closed here; the structs outlive the calls.
    unsafe {
        let mut token = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token) == 0 {
            return Err(std::io::Error::last_os_error());
        }
        let mut tp: TOKEN_PRIVILEGES = zeroed();
        tp.PrivilegeCount = 1;
        tp.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
        let ok = LookupPrivilegeValueW(null(), SE_SHUTDOWN_NAME, &mut tp.Privileges[0].Luid) != 0
            && AdjustTokenPrivileges(token, 0, &tp, 0, null_mut(), null_mut()) != 0;
        // it succeeds without enabling anything when the account does not hold the privilege
        let e = GetLastError();
        CloseHandle(token);
        if ok && e != ERROR_NOT_ALL_ASSIGNED {
            Ok(())
        } else {
            Err(std::io::Error::from_raw_os_error(e as i32))
        }
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
mod os {
    use rookparcel_frontend::auto_shutdown::Action;

    pub fn allowed(_: Action) -> bool {
        false
    }

    pub fn perform(_: Action) -> Result<(), String> {
        Err(rookparcel_frontend::tr!(ShutdownNotAllowed).to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quit_is_always_offered() {
        assert_eq!(offered().first(), Some(&Action::Quit));
        assert!(perform(Action::Quit).is_ok());
    }

    /// "challenge" is a password prompt, which nobody would answer.
    #[cfg(target_os = "linux")]
    #[test]
    fn only_a_plain_yes_counts() {
        assert!(os::says_yes("s \"yes\""));
        for a in ["s \"challenge\"", "s \"no\"", "s \"na\"", "", "yes"] {
            assert!(!os::says_yes(a), "{a}");
        }
    }
}
