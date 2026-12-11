//! The global speed limits from the status bar and the tray: a click on the status bar's
//! download or upload part (or the tray's Set Download/Upload Limit) offers Unlimited and the
//! presets of [`crate::actions::LIMITS`], the limit in Preferences > Bandwidth checked, and
//! Custom..., which opens that page. Every GUI builds its menu from [`menu`] and stores the
//! choice through its own Preferences path ([`set`], then its `apply_options`), so the
//! scheduler and a remote server see it as they see a change made in Preferences.

use crate::actions::{LIMITS, limit_text};
use crate::options::Options;
use crate::prefs::Prefs;
use crate::scheduler::{Mode, Schedule};
use crate::settings::pref_key;
use crate::{fmt, tr};

/// One entry of the menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    /// "Unlimited", "50 kB/s".
    pub text: String,
    /// Bytes per second; 0 for none.
    pub bytes: u32,
    /// The configured limit.
    pub checked: bool,
}

/// The status bar's (and tray's) download or upload limit menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Menu {
    pub download: bool,
    /// Unlimited and the presets; a configured limit that is no preset comes first, checked.
    pub choices: Vec<Choice>,
    /// The scheduler limits the speed this hour: the choices are greyed ([`Menu::note`] says
    /// why at the top), Custom... still opens Preferences.
    pub enabled: bool,
    /// "Scheduler: limited", shown greyed above the choices while it holds the speed down.
    pub note: Option<&'static str>,
    /// "Custom...": opens Preferences > Bandwidth.
    pub custom: &'static str,
}

fn key(download: bool) -> String {
    pref_key(if download { "download_rate_limit" } else { "upload_rate_limit" })
}

/// The configured global limit in Preferences > Bandwidth, bytes per second (0: none).
pub fn configured(prefs: &Prefs, download: bool) -> u32 {
    // read as the engine's settings row reads it (a value past `i32::MAX` is a limit there too)
    let name = if download { "download_rate_limit" } else { "upload_rate_limit" };
    let row = crate::settings::TABLE.iter().find(|e| e.name == name);
    match (row, prefs.get(&key(download))) {
        (Some(e), Some(v)) => match e.parse(v) {
            Ok(crate::settings::Value::Int(n)) => u32::try_from(n).unwrap_or(0),
            _ => 0,
        },
        _ => 0,
    }
}

/// The global limit in force now: the scheduler's during its Limited hours, else the
/// configured one. Bytes per second, 0 for none.
pub fn in_force(prefs: &Prefs, schedule: &Schedule, mode: Mode, download: bool) -> u32 {
    if mode == Mode::Limited {
        let kib = if download { schedule.limited_down_kib } else { schedule.limited_up_kib };
        return kib.saturating_mul(1024);
    }
    configured(prefs, download)
}

/// The menu for the configured limit in `prefs`, greyed while the scheduler (`mode`) limits.
pub fn menu(prefs: &Prefs, mode: Mode, download: bool) -> Menu {
    let now = configured(prefs, download);
    let mut choices: Vec<Choice> = Vec::with_capacity(LIMITS.len() + 1);
    if !LIMITS.iter().any(|&kib| kib * 1024 == now) {
        choices.push(Choice { text: fmt::limit(now), bytes: now, checked: true });
    }
    choices.extend(LIMITS.iter().map(|&kib| Choice {
        text: limit_text(kib),
        bytes: kib * 1024,
        checked: kib * 1024 == now,
    }));
    let limited = mode == Mode::Limited;
    Menu {
        download,
        choices,
        enabled: !limited,
        note: limited.then(|| tr!(SchedStatusLimited)),
        custom: tr!(MenuLimitCustom),
    }
}

/// `o` with the global download or upload limit set to `bytes` (0: none); the caller applies
/// it as Preferences' OK does.
pub fn set(o: &mut Options, download: bool, bytes: u32) {
    if download {
        o.settings.download_rate_limit = bytes;
    } else {
        o.settings.upload_rate_limit = bytes;
    }
}

/// The tooltip of the status bar's download or upload part.
pub fn tooltip(download: bool) -> &'static str {
    if download { tr!(BarDownTip) } else { tr!(BarUpTip) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prefs(down: Option<&str>) -> Prefs {
        let mut p = Prefs::default();
        if let Some(v) = down {
            p.set("lt.download_rate_limit", v);
        }
        p
    }

    #[test]
    fn the_configured_preset_is_checked() {
        let m = menu(&prefs(Some("51200")), Mode::Full, true);
        assert!(m.enabled && m.note.is_none());
        assert_eq!(m.choices.len(), LIMITS.len());
        let checked: Vec<_> = m.choices.iter().filter(|c| c.checked).collect();
        assert_eq!(checked.len(), 1);
        assert_eq!((checked[0].bytes, checked[0].text.as_str()), (50 * 1024, "50 kB/s"));
        assert_eq!(m.choices[0].text, tr!(MenuUnlimited));
    }

    #[test]
    fn no_limit_checks_unlimited() {
        let m = menu(&prefs(None), Mode::Full, true);
        assert!(m.choices[0].checked && m.choices[0].bytes == 0);
        assert_eq!(m.choices.iter().filter(|c| c.checked).count(), 1);
        // the upload side reads its own key
        let m = menu(&prefs(Some("51200")), Mode::Full, false);
        assert!(m.choices[0].checked);
    }

    #[test]
    fn a_limit_that_is_no_preset_comes_first() {
        let m = menu(&prefs(Some(&(730 * 1024).to_string())), Mode::Full, true);
        assert_eq!(m.choices.len(), LIMITS.len() + 1);
        assert_eq!((m.choices[0].text.as_str(), m.choices[0].checked), ("730 kB/s", true));
        assert_eq!(m.choices.iter().filter(|c| c.checked).count(), 1);
        // a value Preferences cannot type (bytes, from a hand edit or another client)
        let m = menu(&prefs(Some("1536")), Mode::Full, true);
        assert_eq!(m.choices[0].text, fmt::speed_always(1536));
    }

    #[test]
    fn the_scheduler_greys_the_menu_and_its_limit_is_in_force() {
        let p = prefs(Some("51200"));
        let m = menu(&p, Mode::Limited, true);
        assert!(!m.enabled);
        assert_eq!(m.note, Some(tr!(SchedStatusLimited)));
        let s = Schedule { limited_down_kib: 300, limited_up_kib: 20, ..Default::default() };
        assert_eq!(in_force(&p, &s, Mode::Limited, true), 300 * 1024);
        assert_eq!(in_force(&p, &s, Mode::Limited, false), 20 * 1024);
        assert_eq!(in_force(&p, &s, Mode::Full, true), 50 * 1024);
        assert_eq!(in_force(&p, &s, Mode::Off, false), 0);
        assert!(menu(&p, Mode::SeedOnly, true).enabled);
    }

    #[test]
    fn set_changes_one_direction() {
        let mut o = Options::load(&Prefs::default(), "/dl");
        set(&mut o, true, 100 * 1024);
        assert_eq!((o.settings.download_rate_limit, o.settings.upload_rate_limit), (100 * 1024, 0));
        set(&mut o, false, 10 * 1024);
        set(&mut o, true, 0);
        assert_eq!((o.settings.download_rate_limit, o.settings.upload_rate_limit), (0, 10 * 1024));
        // and it reads back from the preferences as stored
        let mut p = Prefs::default();
        o.store(&mut p);
        assert_eq!((configured(&p, true), configured(&p, false)), (0, 10 * 1024));
    }
}
