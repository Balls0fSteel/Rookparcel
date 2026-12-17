//! Whether the network is metered, for Transfer Cap's "On metered connections" (D108): on Linux,
//! NetworkManager's `Metered` property, read with `busctl` every minute on a thread of its own
//! (a D-Bus call through a tool every system with NetworkManager has, rather than a D-Bus crate).
//! Elsewhere, or without NetworkManager, nothing is sent and the engine treats the answer as
//! unknown, which applies the cap.

use rookparcel_core::SessionHandle;

/// NetworkManager's `NMMetered` value (`u <n>` from `busctl get-property`) as metered or not;
/// `None` for unknown or anything unexpected.
pub fn parse(out: &str) -> Option<bool> {
    let n: u32 = out.trim().strip_prefix("u ")?.trim().parse().ok()?;
    match n {
        // yes, guess-yes
        1 | 3 => Some(true),
        // no, guess-no
        2 | 4 => Some(false),
        _ => None,
    }
}

/// Starts asking, for the life of the process; the engine hears only changes.
pub fn watch(h: SessionHandle) {
    if !cfg!(target_os = "linux") {
        return;
    }
    let spawned = std::thread::Builder::new().name("metered".into()).spawn(move || {
        let mut last: Option<Option<bool>> = None;
        loop {
            let Some(now) = ask() else {
                // no busctl or no NetworkManager: asking again would not change that
                return;
            };
            if last != Some(now) {
                h.set_metered(now);
                last = Some(now);
            }
            std::thread::sleep(std::time::Duration::from_secs(60));
        }
    });
    if let Err(e) = spawned {
        eprintln!("! metered network check: {e}");
    }
}

/// `Some(answer)` from NetworkManager, `None` when it cannot be asked.
fn ask() -> Option<Option<bool>> {
    let out = std::process::Command::new("busctl")
        .args([
            "--system",
            "--timeout=5",
            "get-property",
            "org.freedesktop.NetworkManager",
            "/org/freedesktop/NetworkManager",
            "org.freedesktop.NetworkManager",
            "Metered",
        ])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(parse(&String::from_utf8_lossy(&out.stdout)))
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn network_managers_answers() {
        assert_eq!(parse("u 1\n"), Some(true));
        assert_eq!(parse("u 3"), Some(true));
        assert_eq!(parse("u 2\n"), Some(false));
        assert_eq!(parse("u 4"), Some(false));
        assert_eq!(parse("u 0"), None);
        assert_eq!(parse("s \"yes\""), None);
        assert_eq!(parse(""), None);
    }
}
