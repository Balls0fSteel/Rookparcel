//! The status bar's texts, icon and tooltips from `Core::status_bar` (GTK `update_status`,
//! `show_update_notice`): the update notice (a link: the release page opens and the notice goes
//! away), the network part (icon and text; while another program holds the port, a click opens
//! Preferences > Connection), DHT, down and up. A click on down or up opens its global limit
//! menu (`menu::global_limits`, also the Dock's and status item's submenus), whose items this
//! module checks, greys, hides and runs from `Core::limit_menu`.

use objc2_app_kit::{NSButton, NSTextField, NSWorkspace};
use objc2_foundation::{NSPoint, NSString, NSURL};
use rookparcel_frontend::actions::LIMITS;
use rookparcel_frontend::limits::Menu;

use crate::app::{apply, peek, ui, with_core};
use crate::commands::{CURRENT_LIMIT, Command};
use crate::images;
use crate::window::Ui;

fn set_label(l: &NSTextField, text: &str) {
    if l.stringValue().to_string() != text {
        l.setStringValue(&NSString::from_str(text));
    }
}

fn set_title(b: &NSButton, text: &str) {
    if b.title().to_string() != text {
        b.setTitle(&NSString::from_str(text));
    }
}

fn set_tip(b: &NSButton, tip: &str) {
    if b.toolTip().map(|t| t.to_string()).unwrap_or_default() != tip {
        crate::ui::tooltip(b, tip);
    }
}

/// Shows `Core::status_bar` now (each second, and when the update notice comes or goes).
pub fn update(ui: &Ui) {
    let Some(s) = peek(|c| c.status_bar()) else { return };
    let st = &ui.status;
    set_title(&st.network, &s.net);
    set_tip(&st.network, &s.net_tip);
    st.network.setImage(Some(&images::state(s.net_icon, images::is_dark(&st.network))));
    set_label(&st.dht, &s.dht);
    set_title(&st.down, &s.down);
    set_tip(&st.down, s.down_tip);
    set_title(&st.up, &s.up);
    set_tip(&st.up, s.up_tip);
    match &s.update {
        Some((text, url)) => {
            set_title(&st.update, text);
            set_tip(&st.update, url);
            st.update.setHidden(false);
        }
        None => st.update.setHidden(true),
    }
}

/// The direction and value of a global limit item.
fn limit_item(cmd: Command) -> Option<(bool, u16)> {
    match cmd {
        Command::GlobalDownLimit(i) => Some((true, i)),
        Command::GlobalUpLimit(i) => Some((false, i)),
        _ => None,
    }
}

/// The global limit menu of a direction as it is now.
fn limit_menu(download: bool) -> Option<Menu> {
    peek(|c| c.limit_menu(download))
}

/// The configured limit when it is none of the presets (the menu's first choice then).
fn extra(m: &Menu) -> Option<&rookparcel_frontend::limits::Choice> {
    (m.choices.len() > LIMITS.len()).then(|| &m.choices[0])
}

/// The bytes per second an item sets.
fn bytes(m: &Menu, i: u16) -> Option<u32> {
    match i {
        CURRENT_LIMIT => extra(m).map(|c| c.bytes),
        i => LIMITS.get(usize::from(i)).map(|kib| kib * 1024),
    }
}

/// A global limit item's state: the configured limit checked, every choice greyed while the
/// scheduler limits (`None` for other commands).
pub fn state(cmd: Command) -> Option<(bool, Option<bool>)> {
    if cmd == Command::LimitNote {
        return Some((false, None));
    }
    let (download, i) = limit_item(cmd)?;
    let Some(m) = limit_menu(download) else { return Some((false, Some(false))) };
    let b = bytes(&m, i);
    Some((m.enabled, Some(m.choices.iter().any(|c| c.checked && Some(c.bytes) == b))))
}

/// The scheduler's note shows only while it limits, the configured limit's own item only when
/// it is no preset (`None` for other commands).
pub fn hidden(cmd: Command) -> Option<bool> {
    match (cmd, limit_item(cmd)) {
        (Command::LimitNote, _) => Some(limit_menu(true).is_none_or(|m| m.note.is_none())),
        (_, Some((download, CURRENT_LIMIT))) => {
            Some(limit_menu(download).is_none_or(|m| extra(&m).is_none()))
        }
        _ => None,
    }
}

/// The configured limit's own item: its speed.
pub fn title(cmd: Command) -> Option<String> {
    match limit_item(cmd)? {
        (download, CURRENT_LIMIT) => limit_menu(download).and_then(|m| extra(&m).map(|c| c.text.clone())),
        _ => None,
    }
}

/// Opens a speed part's menu above it.
fn pop_up(b: &NSButton) {
    let Some(menu) = b.menu() else { return };
    // its items checked (and the note and current limit hidden or shown) before it is measured
    menu.update();
    // above the part (the point is the menu's top left corner): the bar is at the bottom
    let up = menu.size().height;
    let at = NSPoint::new(0.0, if b.isFlipped() { -up } else { b.bounds().size.height + up });
    menu.popUpMenuPositioningItem_atLocation_inView(None, at, Some(b));
}

/// The status bar's clicks ([`Command::UpdateNotice`], [`Command::NetworkStatus`], the speed
/// parts) and the global limit menus' items.
pub fn run(cmd: Command) {
    match cmd {
        Command::UpdateNotice => {
            let url = peek(|c| c.status_bar().update.map(|(_, url)| url)).flatten();
            if let Some(url) = url.and_then(|u| NSURL::URLWithString(&NSString::from_str(&u))) {
                NSWorkspace::sharedWorkspace().openURL(&url);
            }
            apply(with_core(|c| {
                c.dismiss_update_notice();
                c.events()
            }));
        }
        // µTorrent opened the Transfer Cap page from "Stopped by transfer cap" (D108)
        Command::NetworkStatus if rookparcel_frontend::transfer_cap::status().stopped => {
            crate::prefs::open_at("transfer_cap");
        }
        Command::NetworkStatus if peek(|c| c.status_bar().port_taken) == Some(true) => {
            crate::prefs::open_at("connection");
        }
        Command::BarDownLimit | Command::BarUpLimit => {
            let Some(u) = ui() else { return };
            pop_up(if cmd == Command::BarDownLimit { &u.status.down } else { &u.status.up });
        }
        Command::LimitCustom => crate::prefs::open_at("bandwidth"),
        _ => {
            let Some((download, i)) = limit_item(cmd) else { return };
            // the configured limit's own item changes nothing
            let Some(b) = LIMITS.get(usize::from(i)).map(|kib| kib * 1024) else { return };
            apply(with_core(|c| c.set_global_limit(download, b)));
        }
    }
}
