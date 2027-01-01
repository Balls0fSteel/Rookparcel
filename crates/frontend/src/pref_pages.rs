//! The Preferences dialog's pages as data: µTorrent 2.2.1's pages, their groups and the fields
//! on them, each bound to one value of [`Options`], laid out as the Win32 dialog lays them out.
//! A toolkit builds its controls from [`pages`] and moves values through their text form
//! ([`Field::shown`], [`Field::apply`]); [`Form`] applies only the fields the user changed (so a
//! value set on the Advanced page that a page shows rounded, such as a rate that is not a whole
//! kB/s, survives) and [`check`] finds what cannot be stored.
//!
//! The GTK dialog is built from it. The Win32 dialog keeps its own template (with the Windows
//! integration on General, which has no counterpart here) and the same rules.

use std::collections::HashMap;

use rookparcel_core::{EncPolicy, ProxyType, Settings};

use crate::lang::{self, H, S};
use crate::network;
use crate::options::Options;
use crate::settings::{self, Entry};

pub mod live;

/// How a text field is edited.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextKind {
    Plain,
    /// Several lines (the value holds line feeds): a box a list can be pasted into.
    Lines,
    Password,
    /// A folder, with a picker titled by the text.
    Folder(S),
    /// A file, with a picker titled by the text.
    File(S),
}

/// A control bound to one value of the options.
#[derive(Clone, Copy)]
pub enum Control {
    Check {
        get: fn(&Options) -> bool,
        set: fn(&mut Options, bool),
    },
    /// A whole number from `min` to `max`; `get` gives `None` for an empty field.
    Number {
        min: i64,
        max: i64,
        get: fn(&Options) -> Option<i64>,
        set: fn(&mut Options, i64),
    },
    Text {
        kind: TextKind,
        get: fn(&Options) -> String,
        set: fn(&mut Options, String),
    },
    /// A drop-down of `(value, text)` choices.
    Choice {
        choices: fn(&Options) -> Vec<(String, String)>,
        get: fn(&Options) -> String,
        set: fn(&mut Options, String),
    },
}

/// One field of a page.
#[derive(Clone, Copy)]
pub struct Field {
    /// Unique among all pages.
    pub key: &'static str,
    /// The check box's text, or the caption before the control; `None` for a control that
    /// belongs to the field before it (a folder under its check box).
    pub label: Option<S>,
    pub control: Control,
    /// Indented under the field before it.
    pub indent: bool,
    /// On the same row as the field before it (a number after its check box).
    pub beside: bool,
    /// Greyed unless these fields (keys) are all on ([`is_on`]): check boxes, or the proxy
    /// type, which is off at "(none)".
    pub needs: &'static [&'static str],
    /// Greyed while any of these check boxes is on (the IP filter's path while the list comes
    /// from an address). [`Field::enabled`] asks both.
    pub unless: &'static [&'static str],
    /// Always greyed: shown, never edited (what a package manages, [`Features::packaged`]).
    pub fixed: bool,
    /// Its help text (D55) when not the one named like its label ([`Field::help`]): a field
    /// without a label shares its check box's, a label two fields share gets one each.
    pub help: Option<H>,
}

/// A button a toolkit acts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Puts a random port into the `port` field.
    RandomPort,
    /// Loads the block list in the `ipfilter.path` field now.
    ReloadIpFilter,
    /// Fetches the tracker list at the `trackers.url` address now
    /// ([`crate::tracker_list::TrackerList::refresh_now`], after applying the page).
    UpdateTrackerList,
    /// Advanced > UI Lock (D71): the PIN dialog for Set, Change or Remove PIN ([`Action::pin_form`]),
    /// saved at once, never on OK. Greyed unless [`crate::ui_lock::State::allows`] its form.
    SetPin,
    ChangePin,
    RemovePin,
    /// Transfer Cap > Reset History (D108): after the user confirms (`S::CapResetConfirm`), the
    /// engine forgets every day's traffic at once (`reset_usage`), not on OK.
    ResetUsage,
    /// Transfer Cap > Resume Anyway (D108): at once (`ignore_transfer_cap`). Greyed unless the
    /// cap holds the transfers ([`crate::transfer_cap::status`]).
    ResumeAnyway,
    /// Fetches the IP filter's list at the `ipfilter.url` address now (D75,
    /// [`crate::ip_filter_list::IpFilterList::refresh_now`], after applying the page). Its label
    /// is Update Now as the trackers' button; its help text is its own ([`item_help`]).
    UpdateIpFilter,
}

impl Action {
    /// The PIN dialog a UI Lock button opens.
    pub fn pin_form(self) -> Option<crate::ui_lock::Form> {
        use crate::ui_lock::Form;
        match self {
            Action::SetPin => Some(Form::Set),
            Action::ChangePin => Some(Form::Change),
            Action::RemovePin => Some(Form::Remove),
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
pub enum Item {
    /// Starts a group box; the fields after it are in it until the next group.
    Group(S),
    Field(Field),
    /// A line or two of explanation.
    Note(fn() -> String),
    /// A button beside the field before it.
    Button {
        action: Action,
        label: S,
    },
    /// The IP filter's status line, filled by the toolkit with
    /// [`crate::ip_filter_list::page_status`] (Reload's result, the list from the web's
    /// [`crate::ip_filter_list::IpFilterList::status_for`], the default file).
    IpFilterStatus,
    /// The fetched tracker list's status line, filled by the toolkit with
    /// [`crate::tracker_list::TrackerList::status`].
    TrackerListStatus,
    /// Advanced > UI Lock's check box (D71, label `PrefLockEnable`): ticked while
    /// [`crate::ui_lock::enabled`]. Not an [`Options`] value: it acts at once. Unticked with a
    /// PIN, it asks for it ([`crate::ui_lock::Form::Off`]) and is ticked again on Cancel.
    LockSwitch,
    /// Advanced > UI Lock's status line, [`crate::ui_lock::State::text`], filled by the toolkit.
    LockStatus,
    /// The Advanced page's table of every engine setting ([`advanced_rows`]).
    AdvancedTable,
    /// The Scheduler page's 7 × 24 table (`Options::gui.schedule.table`), which the toolkit
    /// draws and edits itself; greyed unless [`SCHED_ENABLE`] is on.
    SchedTable,
    /// Transfer Cap's usage (D108): the lines of [`crate::transfer_cap::usage_lines`] and the
    /// chart of [`crate::transfer_cap::chart`], filled by the toolkit from what the engine last
    /// reported (it asks with `post_usage_history` when the page opens).
    CapUsage,
}

/// Advanced > Trackers (D66): the two check boxes, the typed list and the list's address.
pub const TRACKERS_APPEND: &str = "trackers.append";
pub const TRACKERS_LIST: &str = "trackers.list";
pub const TRACKERS_FROM_URL: &str = "trackers.from_url";
pub const TRACKERS_URL: &str = "trackers.url";

/// UI Settings > When Adding Torrents (D74): "Do not download files named" and its list.
pub const EXCLUDE_NAMES: &str = "files.exclude";
pub const EXCLUDE_LIST: &str = "files.exclude_names";
/// D93's check box.
pub const FAKE_CHECK: &str = "files.fake_check";
pub const ADD_COLLAPSED: &str = "files.add_collapsed";

/// BitTorrent > IP Filter: the switch, the file, and the list from an address instead (D75).
pub const IPFILTER_ENABLE: &str = "ipfilter.enable";
pub const IPFILTER_PATH: &str = "ipfilter.path";
pub const IPFILTER_FROM_URL: &str = "ipfilter.from_url";
pub const IPFILTER_URL: &str = "ipfilter.url";

/// Advanced > Run Program (D67): the two check boxes and their command lines.
pub const RUN_ADDED_ON: &str = "run.added_enabled";
pub const RUN_ADDED: &str = "run.added";
pub const RUN_FINISHED_ON: &str = "run.finished_enabled";
pub const RUN_FINISHED: &str = "run.finished";

/// Why a Run Program command line cannot be stored, if it cannot (D67): the same rule for
/// every client and the Web UI.
pub fn run_command_error(line: &str) -> Option<String> {
    match rookparcel_core::run_program::split_command(line.trim()) {
        Ok(args) if args.is_empty() => Some(tr_owned(S::RunErrEmpty)),
        Ok(_) => None,
        Err(e) => Some(run_error_text(e)),
    }
}

/// The text of a Run Program refusal, in the current language: the Preferences' error, and
/// the Logger's line for a stored line that cannot run
/// (`rookparcel_core::run_program::set_error_text`, set by [`crate::lang::init`]).
pub fn run_error_text(e: rookparcel_core::run_program::CommandError) -> String {
    use rookparcel_core::run_program::CommandError;
    tr_owned(match e {
        CommandError::OpenQuote => S::RunErrQuote,
        CommandError::ProgramPlaceholder => S::RunErrProgram,
        CommandError::ShellPlaceholder => S::RunErrShell,
        CommandError::Malformed => S::RunErrLong,
    })
}

/// Why the typed tracker list (D66) cannot be stored: a line that is no tracker address, or
/// more trackers than [`crate::tracker_list::MAX_TRACKERS`]. Tidying it for the file would drop
/// those without a word.
pub fn typed_trackers_error(text: &str) -> Option<String> {
    let p = crate::tracker_list::parse(text);
    if p.invalid > 0 {
        Some(tr_owned(S::TrackersErrLine))
    } else if p.dropped > 0 {
        Some(crate::tr!(TrackersErrTooMany, max = crate::tracker_list::MAX_TRACKERS))
    } else {
        None
    }
}

/// Why the text of a Trackers or Run Program field cannot be stored whatever its check box
/// says: a typed tracker list [`typed_trackers_error`] refuses, a list address that is not
/// `https://`, a command line [`run_command_error`] refuses. An empty field is fine here
/// ([`check`] wants it filled only while its box is on). Asked for the text the user changed:
/// by instant apply (`live`), so a refused text is not stored the moment its box is switched
/// off, and by OK and Apply ([`Form::read`], Win32's own reading), so it is not stored with its
/// box off either. A text stored before (an older version's file) does not block other changes.
pub fn text_error(key: &str, text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    match key {
        TRACKERS_LIST => typed_trackers_error(text),
        TRACKERS_URL | IPFILTER_URL => {
            (!crate::tracker_list::is_list_url(text)).then(|| tr_owned(S::TrackersErrHttps))
        }
        RUN_ADDED | RUN_FINISHED => run_command_error(text),
        _ => None,
    }
}

/// The Scheduler page's "Enable Scheduler" box, which greys the table and the rates.
pub const SCHED_ENABLE: &str = "sched.enable";

pub struct Page {
    pub key: &'static str,
    pub title: S,
    /// Shown under another page in the page tree (Disk Cache under Advanced).
    pub parent: Option<&'static str>,
    pub items: Vec<Item>,
}

/// What a toolkit offers beyond the shared fields.
#[derive(Clone, Copy, Debug, Default)]
pub struct Features {
    /// A tray icon: UI Settings shows the tray and balloon boxes.
    pub tray: bool,
    /// Desktop integration (associations, autostart): General shows its group, bound to
    /// `Options::integration`, which the toolkit reads from the system and writes back.
    pub desktop: bool,
    /// With `desktop`: the associations are the package's (a Flatpak, whose exported desktop
    /// entry declares the types): their boxes are greyed under a note saying so. Autostart
    /// stays editable: the toolkit asks the package's own means (the Background portal).
    pub packaged: bool,
    /// The update check ([`crate::update`]): General shows its Privacy group.
    pub updates: bool,
    /// The lists shade every other row (`ui.alternate_rows`): UI Settings shows its box.
    pub alternate_rows: bool,
    /// A light or dark window (`ui.theme`, D64): UI Settings shows the Theme drop-down (the
    /// Win32 client; GTK and macOS follow the desktop).
    pub theme: bool,
    /// Icon packs (`ui.icon_pack`, D91): UI Settings shows the Icons drop-down (the three
    /// GUIs; not the Web UI, which has no icons to replace).
    pub icon_packs: bool,
}

const KB: i64 = 1024;
const MAX_KB: i64 = u32::MAX as i64 / KB;

/// The proxy "Type" choices, in µTorrent 2.2.1's order (None / SOCKS4 / SOCKS5 / HTTPS / HTTP;
/// its "HTTPS" entry, CONNECT for everything, is our HTTP type, which sends plain `http://`
/// requests as proxy requests and tunnels the rest). Index 0, "(none)", is no proxy and greys
/// the rest of the group. "Authentication" picks the `_pw` variant; SOCKS4 sends the user name
/// as its user id. Every toolkit's combo is this list, read and written by [`proxy_to_ui`] /
/// [`proxy_from_ui`].
pub const PROXY_TYPES: [S; 4] = [S::PrefProxyNone, S::ProxySocks4, S::ProxySocks5, S::ProxyHttp];

/// "Use only this network"'s drop-down (D54): off at "Any network (off)".
pub const NETWORK_RULE: &str = "net.network_rule";
/// Its address range box.
pub const NETWORK_RANGE: &str = "net.network_range";
/// "Pause torrents while this network is missing".
pub const NETWORK_PAUSE: &str = "net.pause_when_missing";

/// The proxy type field: off at "(none)", so it can be in [`Field::needs`].
pub const PROXY_TYPE: &str = "proxy.type";
/// "Authentication", which the user name and password need.
pub const PROXY_AUTH: &str = "proxy.auth";

fn proxy_choices(_: &Options) -> Vec<(String, String)> {
    PROXY_TYPES.iter().enumerate().map(|(i, &s)| (i.to_string(), tr_owned(s))).collect()
}

/// The combo's index and the "Authentication" box for the settings' proxy type.
pub fn proxy_to_ui(s: &Settings) -> (usize, bool) {
    match s.proxy_type {
        ProxyType::None => (0, false),
        ProxyType::Socks4 => (1, !s.proxy_username.is_empty()),
        ProxyType::Socks5 => (2, false),
        ProxyType::Socks5Pw => (2, true),
        ProxyType::Http => (3, false),
        ProxyType::HttpPw => (3, true),
    }
}

/// The proxy type for the combo's index and the "Authentication" box.
pub fn proxy_from_ui(kind: usize, auth: bool) -> ProxyType {
    match (kind, auth) {
        (1, _) => ProxyType::Socks4,
        (2, false) => ProxyType::Socks5,
        (2, true) => ProxyType::Socks5Pw,
        (3, false) => ProxyType::Http,
        (3, true) => ProxyType::HttpPw,
        _ => ProxyType::None,
    }
}

/// "Outgoing" encryption, in the drop-down's order.
pub const ENC_OUT: [(S, EncPolicy); 3] = [
    (S::EncDisabled, EncPolicy::Disabled),
    (S::EncEnabled, EncPolicy::Enabled),
    (S::EncForced, EncPolicy::Forced),
];

fn enc_choices(_: &Options) -> Vec<(String, String)> {
    ENC_OUT.iter().enumerate().map(|(i, (t, _))| (i.to_string(), tr_owned(*t))).collect()
}

fn tr_owned(s: S) -> String {
    lang::text(s).to_owned()
}

fn language_choices(o: &Options) -> Vec<(String, String)> {
    lang::choices(&o.gui.language, &lang::system_languages())
}

/// The Theme drop-down (`ui.theme`): System, Light, Dark, as the Web UI's theme ids.
pub const THEME_CHOICES: [(&str, S); 3] =
    [("system", S::ThemeSystem), ("light", S::ThemeLight), ("dark", S::ThemeDark)];

fn theme_choices(_: &Options) -> Vec<(String, String)> {
    THEME_CHOICES.iter().map(|(k, s)| ((*k).to_owned(), tr_owned(*s))).collect()
}

/// The Icons drop-down (`ui.icon_pack`, D91): Built-in, then the installed packs by name.
fn icon_pack_choices(o: &Options) -> Vec<(String, String)> {
    crate::icon_pack::choices(&o.gui.icon_pack, lang::text(S::IconPackBuiltIn))
}

const fn field(key: &'static str, label: Option<S>, control: Control) -> Field {
    Field {
        key,
        label,
        control,
        indent: false,
        beside: false,
        needs: &[],
        unless: &[],
        fixed: false,
        help: None,
    }
}

const fn checkbox(
    key: &'static str,
    label: S,
    get: fn(&Options) -> bool,
    set: fn(&mut Options, bool),
) -> Field {
    field(key, Some(label), Control::Check { get, set })
}

const fn number(
    key: &'static str,
    label: Option<S>,
    min: i64,
    max: i64,
    get: fn(&Options) -> Option<i64>,
    set: fn(&mut Options, i64),
) -> Field {
    field(key, label, Control::Number { min, max, get, set })
}

const fn text(
    key: &'static str,
    label: Option<S>,
    kind: TextKind,
    get: fn(&Options) -> String,
    set: fn(&mut Options, String),
) -> Field {
    field(key, label, Control::Text { kind, get, set })
}

impl Field {
    const fn indent(mut self) -> Field {
        self.indent = true;
        self
    }

    const fn beside(mut self) -> Field {
        self.beside = true;
        self
    }

    const fn needs(mut self, keys: &'static [&'static str]) -> Field {
        self.needs = keys;
        self
    }

    const fn unless(mut self, keys: &'static [&'static str]) -> Field {
        self.unless = keys;
        self
    }

    const fn fixed(mut self, on: bool) -> Field {
        self.fixed = on;
        self
    }

    const fn help(mut self, h: H) -> Field {
        self.help = Some(h);
        self
    }

    /// Its help text's key (D55): the one set with the field, else the one named like its
    /// label (`S::PrefDht` has `H::PrefDht`). Every field has one (a test).
    pub fn help_key(&self) -> Option<H> {
        self.help.or_else(|| self.label.and_then(H::for_label))
    }

    /// The value as its control shows it: `true` / `false`, the number (empty for none), the
    /// text, the choice's value.
    pub fn shown(&self, o: &Options) -> String {
        match self.control {
            Control::Check { get, .. } => get(o).to_string(),
            Control::Number { get, .. } => get(o).map(|v| v.to_string()).unwrap_or_default(),
            Control::Text { get, .. } | Control::Choice { get, .. } => get(o),
        }
    }

    /// Sets the value from its control's text; the message for the user when it is not one.
    pub fn apply(&self, o: &mut Options, value: &str) -> Result<(), String> {
        match self.control {
            Control::Check { set, .. } => set(o, value == "true"),
            Control::Number { min, max, set, .. } => match value.trim().parse::<i64>() {
                Ok(v) if (min..=max).contains(&v) => set(o, v),
                _ => return Err(crate::tr!(PrefBadNumber, min, max)),
            },
            Control::Text { set, .. } | Control::Choice { set, .. } => set(o, value.to_owned()),
        }
        Ok(())
    }

    /// Whether the control is enabled, with `on` telling whether a field it needs (or one that
    /// greys it, [`Field::unless`]) is on now ([`is_on`] of its control's value).
    pub fn enabled(&self, on: impl Fn(&str) -> bool) -> bool {
        self.needs.iter().all(|k| on(k)) && !self.unless.iter().any(|k| on(k))
    }
}

/// Whether a field another one [`Field::needs`] is on, from its control's value as
/// [`Field::shown`] gives it: a ticked check box, a drop-down past its first choice (the proxy
/// type past "(none)").
pub fn is_on(control: &Control, value: &str) -> bool {
    match control {
        Control::Check { .. } => value == "true",
        Control::Choice { .. } => !value.is_empty() && value != "0",
        Control::Number { .. } | Control::Text { .. } => false,
    }
}

/// Transfer Cap (D108), µTorrent 2.2.1's page with a monthly period and a scope of its own:
/// every field is an engine setting, so the cap is the engine's wherever it runs.
fn transfer_cap_page() -> Page {
    use crate::transfer_cap::{self as cap, CAP_ENABLE, CAP_PERIOD, CAP_SCOPE, CAP_UNIT};
    use Item::{Field as F, Group, Note};
    const ON: &[&str] = &[CAP_ENABLE];
    Page {
        key: "transfer_cap",
        title: S::PageTransferCap,
        parent: None,
        items: vec![
            F(checkbox(
                CAP_ENABLE,
                S::PrefCapEnable,
                |o| o.settings.transfer_cap_enabled,
                |o, v| o.settings.transfer_cap_enabled = v,
            )),
            Group(S::PrefCapSettings),
            F(field(
                "transfer_cap_type",
                Some(S::PrefCapType),
                Control::Choice {
                    choices: |_| cap::type_choices(),
                    get: |o| o.settings.transfer_cap_type.clamp(0, 2).to_string(),
                    set: |o, v| o.settings.transfer_cap_type = v.parse::<i32>().unwrap_or(2).clamp(0, 2),
                },
            )
            .needs(ON)),
            // the amount, then its unit: applied in this order, either reads as shown
            F(number(
                "transfer_cap_mib",
                Some(S::PrefCapAmount),
                1,
                i32::MAX as i64,
                |o| Some(cap::amount_of(o.settings.transfer_cap_mib).0),
                |o, v| o.settings.transfer_cap_mib = cap::mib_for_typed(o.settings.transfer_cap_mib, v),
            )
            .needs(ON)),
            F(field(
                CAP_UNIT,
                None,
                Control::Choice {
                    choices: |_| cap::unit_choices(),
                    get: |o| {
                        if cap::amount_of(o.settings.transfer_cap_mib).1 { "1".into() } else { "0".into() }
                    },
                    set: |o, v| {
                        o.settings.transfer_cap_mib = cap::mib_for_unit(o.settings.transfer_cap_mib, v == "1")
                    },
                },
            )
            .help(H::PrefCapAmount)
            .beside()
            .needs(ON)),
            F(field(
                CAP_PERIOD,
                Some(S::PrefCapPeriod),
                Control::Choice {
                    choices: |_| cap::period_choices(),
                    get: |o| if o.settings.transfer_cap_period == 1 { "1".into() } else { "0".into() },
                    set: |o, v| o.settings.transfer_cap_period = i32::from(v == "1"),
                },
            )
            .needs(ON)),
            F(number(
                "transfer_cap_days",
                Some(S::PrefCapDays),
                1,
                31,
                |o| Some(o.settings.transfer_cap_days.into()),
                |o, v| o.settings.transfer_cap_days = v as i32,
            )
            .indent()
            .needs(ON)
            .unless(&[CAP_PERIOD])),
            F(number(
                "transfer_cap_reset_day",
                Some(S::PrefCapResetDay),
                1,
                31,
                |o| Some(o.settings.transfer_cap_reset_day.into()),
                |o, v| o.settings.transfer_cap_reset_day = v as i32,
            )
            .indent()
            .needs(&[CAP_ENABLE, CAP_PERIOD])),
            F(field(
                CAP_SCOPE,
                Some(S::PrefCapScope),
                Control::Choice {
                    choices: |o| cap::scope_choices(&o.settings),
                    get: |o| cap::scope_of(&o.settings),
                    set: |o, v| cap::set_scope(&mut o.settings, &v),
                },
            )
            .needs(ON)),
            F(checkbox(
                "transfer_cap_warn",
                S::PrefCapWarn,
                |o| o.settings.transfer_cap_warn,
                |o, v| o.settings.transfer_cap_warn = v,
            )
            .needs(ON)),
            Note(|| tr_owned(S::PrefCapNote)),
            Group(S::PrefCapHistory),
            Item::CapUsage,
            Item::Button { action: Action::ResetUsage, label: S::CapReset },
            Item::Button { action: Action::ResumeAnyway, label: S::CapResume },
        ],
    }
}

/// Every page, in µTorrent 2.2.1's order, with what `features` allows.
pub fn pages(features: Features) -> Vec<Page> {
    use Item::{Field as F, Group, Note};
    let mut ui = vec![
        Group(S::PrefDisplay),
        F(checkbox(
            "ui.confirm_delete",
            S::PrefConfirmDelete,
            |o| o.gui.confirm_delete,
            |o, v| o.gui.confirm_delete = v,
        )),
    ];
    if features.theme {
        ui.push(F(field(
            "ui.theme",
            Some(S::PrefTheme),
            Control::Choice {
                choices: theme_choices,
                get: |o| o.gui.theme.clone(),
                set: |o, v| o.gui.theme = v.trim().to_owned(),
            },
        )
        .help(H::PrefThemeDesktop)));
    }
    if features.icon_packs {
        ui.push(F(field(
            "ui.icon_pack",
            Some(S::PrefIconPack),
            Control::Choice {
                choices: icon_pack_choices,
                get: |o| o.gui.icon_pack.clone(),
                set: |o, v| o.gui.icon_pack = v.trim().to_owned(),
            },
        )
        .help(H::PrefIconPack)));
    }
    if features.alternate_rows {
        ui.push(F(checkbox(
            "ui.alternate_rows",
            S::PrefAlternateRows,
            |o| o.gui.alternate_rows,
            |o, v| o.gui.alternate_rows = v,
        )));
    }
    ui.push(F(checkbox(
        "ui.title_speed",
        S::PrefTitleSpeed,
        |o| o.gui.title_speed,
        |o, v| o.gui.title_speed = v,
    )));
    // D82: the Peers tab's flags (its menu's Resolve Countries is the same setting)
    ui.push(F(checkbox(
        "peers.resolve_country",
        S::PrefPeerCountries,
        |o| o.gui.resolve_country,
        |o, v| o.gui.resolve_country = v,
    )
    .help(H::PrefPeerCountries)));
    if features.tray {
        ui.extend([
            F(checkbox("ui.balloons", S::PrefBalloons, |o| o.gui.balloons, |o, v| o.gui.balloons = v)),
            Group(S::PrefTray),
            F(checkbox(
                "ui.close_to_tray",
                S::PrefCloseToTray,
                |o| o.gui.close_to_tray,
                |o, v| o.gui.close_to_tray = v,
            )),
            F(checkbox(
                "ui.minimize_to_tray",
                S::PrefMinimizeToTray,
                |o| o.gui.minimize_to_tray,
                |o, v| o.gui.minimize_to_tray = v,
            )),
        ]);
    }
    ui.extend([
        Group(S::PrefWhenAdding),
        F(checkbox("ui.add_stopped", S::PrefDontStart, |o| o.gui.add_stopped, |o, v| o.gui.add_stopped = v)),
        F(checkbox(
            "ui.activate_on_add",
            S::PrefActivateWindow,
            |o| o.gui.activate_on_add,
            |o, v| o.gui.activate_on_add = v,
        )),
        F(checkbox(
            "ui.show_add_dialog",
            S::PrefShowAddDialog,
            |o| o.gui.show_add_dialog,
            |o, v| o.gui.show_add_dialog = v,
        )),
        F(checkbox(
            "ui.show_batch_dialog",
            S::PrefShowBatchDialog,
            |o| o.gui.show_batch_dialog,
            |o, v| o.gui.show_batch_dialog = v,
        )),
        // D74, `exclude`: the patterns under their box
        F(checkbox(
            EXCLUDE_NAMES,
            S::PrefExcludeNames,
            |o| o.gui.exclude_names,
            |o, v| o.gui.exclude_names = v,
        )),
        F(text(
            EXCLUDE_LIST,
            None,
            TextKind::Plain,
            |o| o.gui.exclude_list.clone(),
            |o, v| o.gui.exclude_list = crate::exclude::to_stored(&v),
        )
        .help(H::PrefExcludeNames)
        .needs(&[EXCLUDE_NAMES])),
        // D93, `fake_check`
        F(checkbox(FAKE_CHECK, S::PrefFakeCheck, |o| o.gui.fake_check, |o, v| o.gui.fake_check = v)),
        // issue #22, `add_collapsed`
        F(checkbox(
            ADD_COLLAPSED,
            S::PrefAddCollapsed,
            |o| o.gui.add_collapsed,
            |o, v| o.gui.add_collapsed = v,
        )),
    ]);
    let mut general = vec![
        Group(S::PrefLanguage),
        F(field(
            "ui.language",
            Some(S::PrefUiLanguage),
            Control::Choice {
                choices: language_choices,
                get: |o| o.gui.language.clone(),
                set: |o, v| o.gui.language = v.trim().to_owned(),
            },
        )),
    ];
    if features.desktop {
        general.push(Group(S::PrefDesktopIntegration));
        if features.packaged {
            general.push(Note(|| tr_owned(S::PrefDesktopPackaged)));
        }
        // the associations only: autostart goes through the package (see `Features::packaged`)
        let fixed = features.packaged;
        general.extend([
            F(checkbox(
                "assoc.torrent",
                S::PrefAssocTorrent,
                |o| o.integration.torrent,
                |o, v| o.integration.torrent = v,
            )
            .fixed(fixed)),
            F(checkbox(
                "assoc.magnet",
                S::PrefAssocMagnet,
                |o| o.integration.magnet,
                |o, v| o.integration.magnet = v,
            )
            .fixed(fixed)),
            F(checkbox(
                "ui.check_assoc",
                S::PrefCheckAssoc,
                |o| o.gui.check_association,
                |o, v| o.gui.check_association = v,
            )
            .fixed(fixed)),
            F(checkbox(
                "assoc.autostart",
                S::PrefAutostart,
                |o| o.integration.autostart,
                |o, v| o.integration.autostart = v,
            )),
            F(checkbox(
                "assoc.minimized",
                S::PrefStartMinimized,
                |o| o.integration.minimized,
                |o, v| o.integration.minimized = v,
            )
            .indent()
            .needs(&["assoc.autostart"])),
        ]);
    }
    if features.updates {
        general.extend([
            Group(S::PrefPrivacy),
            F(checkbox(
                "update.check",
                S::PrefCheckUpdates,
                |o| o.gui.check_updates,
                |o, v| o.gui.check_updates = v,
            )),
            F(checkbox(
                "update.beta",
                S::PrefUpdateBeta,
                |o| o.gui.update_beta,
                |o, v| o.gui.update_beta = v,
            )),
        ]);
    }
    // D77: µTorrent 2.2.1's group, last on the page
    general.extend([
        Group(S::PrefWhenDownloading),
        F(checkbox(
            "append_incomplete_ext",
            S::PrefAppendIncomplete,
            |o| o.settings.append_incomplete_ext,
            |o, v| o.settings.append_incomplete_ext = v,
        )),
        // D92: µTorrent 2.2.1's box beside it, greyed where this system cannot pre-allocate
        // (GTK on FreeBSD; the Windows program and the Web UI decide for their engine themselves)
        F(checkbox(
            "preallocate_files",
            S::PrefPreallocate,
            |o| o.settings.preallocate_files,
            |o, v| o.settings.preallocate_files = v,
        )
        .fixed(!rookparcel_core::PREALLOCATE_SUPPORTED)),
    ]);
    vec![
        Page { key: "general", title: S::PageGeneral, parent: None, items: general },
        Page { key: "ui", title: S::PageUi, parent: None, items: ui },
        Page {
            key: "directories",
            title: S::PageDirectories,
            parent: None,
            items: vec![
                Group(S::PrefDownloadLocation),
                F(text(
                    "dir.download",
                    Some(S::PrefNewDownloadsIn),
                    TextKind::Folder(S::PickDownloadDir),
                    |o| o.gui.download_dir.clone(),
                    |o, v| o.gui.download_dir = v,
                )),
                F(checkbox(
                    "dir.move_completed",
                    S::PrefMoveCompleted,
                    |o| o.gui.move_completed,
                    |o, v| o.gui.move_completed = v,
                )),
                // to its right, as in µTorrent
                F(checkbox(
                    "dir.move_add_label",
                    S::PrefMoveAddLabel,
                    |o| o.gui.move_add_label,
                    |o, v| o.gui.move_add_label = v,
                )
                .needs(&["dir.move_completed"])
                .beside()),
                F(text(
                    "dir.completed",
                    None,
                    TextKind::Folder(S::PickCompletedDir),
                    |o| o.gui.completed_dir.clone(),
                    |o, v| o.gui.completed_dir = v.trim().to_owned(),
                )
                .help(H::PrefMoveCompleted)
                .needs(&["dir.move_completed"])),
                F(checkbox(
                    "dir.move_only_default",
                    S::PrefMoveOnlyDefault,
                    |o| o.gui.move_only_default,
                    |o, v| o.gui.move_only_default = v,
                )
                .needs(&["dir.move_completed"])),
                Group(S::PrefTorrentLocation),
                F(checkbox(
                    "dir.store_torrents",
                    S::PrefStoreTorrents,
                    |o| o.gui.torrent_folders.store,
                    |o, v| o.gui.torrent_folders.store = v,
                )),
                F(text(
                    "dir.torrents",
                    None,
                    TextKind::Folder(S::PickStoreDir),
                    |o| o.gui.torrent_folders.store_dir.clone(),
                    |o, v| o.gui.torrent_folders.store_dir = v.trim().to_owned(),
                )
                .help(H::PrefStoreTorrents)
                .needs(&["dir.store_torrents"])),
                F(checkbox(
                    "dir.move_torrents",
                    S::PrefMoveTorrents,
                    |o| o.gui.torrent_folders.move_finished,
                    |o, v| o.gui.torrent_folders.move_finished = v,
                )
                .indent()
                .needs(&["dir.store_torrents"])),
                F(text(
                    "dir.finished_torrents",
                    None,
                    TextKind::Folder(S::PickFinishedDir),
                    |o| o.gui.torrent_folders.finished_dir.clone(),
                    |o, v| o.gui.torrent_folders.finished_dir = v.trim().to_owned(),
                )
                .help(H::PrefMoveTorrents)
                .indent()
                .needs(&["dir.store_torrents", "dir.move_torrents"])),
                F(checkbox(
                    "dir.autoload",
                    S::PrefAutoload,
                    |o| o.gui.torrent_folders.autoload,
                    |o, v| o.gui.torrent_folders.autoload = v,
                )),
                F(text(
                    "dir.autoload_dir",
                    None,
                    TextKind::Folder(S::PickAutoloadDir),
                    |o| o.gui.torrent_folders.autoload_dir.clone(),
                    |o, v| o.gui.torrent_folders.autoload_dir = v.trim().to_owned(),
                )
                .help(H::PrefAutoload)
                .needs(&["dir.autoload"])),
                F(checkbox(
                    "dir.autoload_delete",
                    S::PrefAutoloadDelete,
                    |o| o.gui.torrent_folders.autoload_delete,
                    |o, v| o.gui.torrent_folders.autoload_delete = v,
                )
                .indent()
                .needs(&["dir.autoload"])),
            ],
        },
        Page {
            key: "connection",
            title: S::PageConnection,
            parent: None,
            items: vec![
                Group(S::PrefListeningPort),
                F(number(
                    "port",
                    Some(S::PrefPort),
                    1,
                    65535,
                    |o| settings::listen_port(&o.settings).map(i64::from),
                    |o, v| settings::set_listen_port(&mut o.settings, v as u16),
                )),
                Item::Button { action: Action::RandomPort, label: S::PrefRandomPort },
                F(checkbox(
                    "net.random_port",
                    S::PrefRandomize,
                    |o| o.gui.random_port,
                    |o, v| o.gui.random_port = v,
                )),
                F(checkbox(
                    "enable_upnp",
                    S::PrefUpnp,
                    |o| o.settings.enable_upnp,
                    |o, v| o.settings.enable_upnp = v,
                )),
                F(checkbox(
                    "enable_natpmp",
                    S::PrefNatPmp,
                    |o| o.settings.enable_natpmp,
                    |o, v| o.settings.enable_natpmp = v,
                )),
                Group(S::PrefProxyServer),
                // each part of the type sets the type with the other part as it stands, so
                // both changed together count
                F(field(
                    PROXY_TYPE,
                    Some(S::PrefProxyType),
                    Control::Choice {
                        choices: proxy_choices,
                        get: |o| proxy_to_ui(&o.settings).0.to_string(),
                        set: |o, v| {
                            let auth = proxy_to_ui(&o.settings).1;
                            o.settings.proxy_type = proxy_from_ui(v.parse().unwrap_or(0), auth);
                        },
                    },
                )),
                F(text(
                    "proxy_hostname",
                    Some(S::PrefProxy),
                    TextKind::Plain,
                    |o| o.settings.proxy_hostname.clone(),
                    |o, v| o.settings.proxy_hostname = v.trim().to_owned(),
                )
                .needs(&[PROXY_TYPE])),
                F(number(
                    "proxy_port",
                    Some(S::PrefProxyPort),
                    0,
                    65535,
                    |o| Some(o.settings.proxy_port.into()),
                    |o, v| o.settings.proxy_port = v as u16,
                )
                .needs(&[PROXY_TYPE])),
                F(checkbox(
                    PROXY_AUTH,
                    S::PrefAuthentication,
                    |o| proxy_to_ui(&o.settings).1,
                    |o, v| {
                        let kind = proxy_to_ui(&o.settings).0;
                        o.settings.proxy_type = proxy_from_ui(kind, v);
                    },
                )
                .needs(&[PROXY_TYPE])),
                F(text(
                    "proxy_username",
                    Some(S::PrefUsername),
                    TextKind::Plain,
                    |o| o.settings.proxy_username.clone(),
                    |o, v| o.settings.proxy_username = v,
                )
                .help(H::PrefProxyUsername)
                .indent()
                .needs(&[PROXY_TYPE, PROXY_AUTH])),
                F(text(
                    "proxy_password",
                    Some(S::PrefPassword),
                    TextKind::Password,
                    |o| o.settings.proxy_password.clone(),
                    |o, v| o.settings.proxy_password = v,
                )
                .help(H::PrefProxyPassword)
                .indent()
                .needs(&[PROXY_TYPE, PROXY_AUTH])),
                F(checkbox(
                    "proxy_hostnames",
                    S::PrefProxyNames,
                    |o| o.settings.proxy_hostnames,
                    |o, v| o.settings.proxy_hostnames = v,
                )
                .needs(&[PROXY_TYPE])),
                F(checkbox(
                    "proxy_peer_connections",
                    S::PrefProxyPeers,
                    |o| o.settings.proxy_peer_connections,
                    |o, v| o.settings.proxy_peer_connections = v,
                )
                .needs(&[PROXY_TYPE])),
                F(checkbox(
                    "proxy_tracker_connections",
                    S::PrefProxyTrackers,
                    |o| o.settings.proxy_tracker_connections,
                    |o, v| o.settings.proxy_tracker_connections = v,
                )
                .needs(&[PROXY_TYPE])),
                // D54: the drop-down, then the range box (a dialog applies them in this order)
                Group(S::PrefUseNetwork),
                F(field(
                    NETWORK_RULE,
                    Some(S::PrefNetworkRule),
                    Control::Choice {
                        choices: |o| network::rule_choices(&o.settings.network_rule),
                        get: |o| network::choice_of(&o.settings.network_rule),
                        set: |o, v| {
                            o.settings.network_rule = network::rule_for_choice(&o.settings.network_rule, &v)
                        },
                    },
                )),
                F(text(
                    NETWORK_RANGE,
                    Some(S::PrefNetworkRange),
                    TextKind::Plain,
                    |o| network::range_of(&o.settings.network_rule),
                    |o, v| o.settings.network_rule = network::rule_for_range(&o.settings.network_rule, &v),
                )
                .indent()
                .needs(&[NETWORK_RULE])),
                F(checkbox(
                    NETWORK_PAUSE,
                    S::PrefNetworkPause,
                    |o| o.settings.network_pause_when_missing,
                    |o, v| o.settings.network_pause_when_missing = v,
                )
                .needs(&[NETWORK_RULE])),
            ],
        },
        Page {
            key: "bandwidth",
            title: S::PageBandwidth,
            parent: None,
            items: vec![
                Group(S::PrefUpLimiting),
                F(number(
                    "upload_rate_limit",
                    Some(S::PrefUpRate),
                    0,
                    MAX_KB,
                    |o| Some(o.settings.upload_rate_limit as i64 / KB),
                    |o, v| o.settings.upload_rate_limit = (v * KB) as u32,
                )),
                Group(S::PrefDownLimiting),
                F(number(
                    "download_rate_limit",
                    Some(S::PrefDownRate),
                    0,
                    MAX_KB,
                    |o| Some(o.settings.download_rate_limit as i64 / KB),
                    |o, v| o.settings.download_rate_limit = (v * KB) as u32,
                )),
                Group(S::PrefRateOptions),
                F(checkbox(
                    "rate_limit_ip_overhead",
                    S::PrefRateOverhead,
                    |o| o.settings.rate_limit_ip_overhead,
                    |o, v| o.settings.rate_limit_ip_overhead = v,
                )),
                F(checkbox(
                    "rate_limit_utp",
                    S::PrefRateUtp,
                    |o| o.settings.rate_limit_utp,
                    |o, v| o.settings.rate_limit_utp = v,
                )),
                Group(S::PrefConnections),
                F(number(
                    "connections_limit",
                    Some(S::PrefMaxConnections),
                    2,
                    65535,
                    |o| Some(o.settings.connections_limit.into()),
                    |o, v| o.settings.connections_limit = v as i32,
                )),
                F(number(
                    "bt.max_peers",
                    Some(S::PrefPeersPerTorrent),
                    0,
                    65535,
                    |o| Some(o.gui.max_peers_per_torrent.into()),
                    |o, v| o.gui.max_peers_per_torrent = v as u32,
                )),
                F(number(
                    "bt.upload_slots",
                    Some(S::PrefSlotsPerTorrent),
                    0,
                    65535,
                    |o| Some(o.gui.upload_slots_per_torrent.into()),
                    |o, v| o.gui.upload_slots_per_torrent = v as u32,
                )),
                F(number(
                    "unchoke_slots_limit",
                    Some(S::PrefGlobalSlots),
                    -1,
                    65535,
                    |o| Some(o.settings.unchoke_slots_limit.into()),
                    |o, v| o.settings.unchoke_slots_limit = v as i32,
                )),
                Note(|| tr_owned(S::PrefPerTorrentNote)),
            ],
        },
        Page {
            key: "bittorrent",
            title: S::PageBitTorrent,
            parent: None,
            items: vec![
                Group(S::PrefBasicFeatures),
                F(checkbox(
                    "enable_dht",
                    S::PrefDht,
                    |o| o.settings.enable_dht,
                    |o, v| o.settings.enable_dht = v,
                )),
                F(checkbox(
                    "enable_lsd",
                    S::PrefLsd,
                    |o| o.settings.enable_lsd,
                    |o, v| o.settings.enable_lsd = v,
                )),
                F(checkbox("bt.pex", S::PrefPex, |o| o.gui.pex, |o, v| o.gui.pex = v)),
                // uTP both ways; the four transports one by one are bt.transp_disposition on
                // Advanced
                F(checkbox(
                    "utp",
                    S::PrefUtp,
                    |o| o.settings.enable_outgoing_utp || o.settings.enable_incoming_utp,
                    |o, v| (o.settings.enable_outgoing_utp, o.settings.enable_incoming_utp) = (v, v),
                )),
                Note(|| tr_owned(S::PrefUtpNote)),
                Group(S::PrefEncryption),
                F(field(
                    "enc.out",
                    Some(S::PrefOutgoing),
                    Control::Choice {
                        choices: enc_choices,
                        get: |o| {
                            ENC_OUT
                                .iter()
                                .position(|(_, p)| *p == o.settings.out_enc_policy)
                                .unwrap_or(1)
                                .to_string()
                        },
                        set: |o, v| {
                            let policy = ENC_OUT
                                .get(v.parse::<usize>().unwrap_or(1))
                                .map_or(EncPolicy::Enabled, |e| e.1);
                            let legacy = settings::allow_legacy_incoming(&o.settings);
                            settings::set_encryption(&mut o.settings, policy, legacy);
                        },
                    },
                )),
                F(checkbox(
                    "enc.legacy",
                    S::PrefLegacy,
                    |o| settings::allow_legacy_incoming(&o.settings),
                    |o, v| {
                        let policy = o.settings.out_enc_policy;
                        settings::set_encryption(&mut o.settings, policy, v);
                    },
                )),
                Group(S::PrefIpFilter),
                F(checkbox(
                    IPFILTER_ENABLE,
                    S::PrefIpFilterEnable,
                    |o| o.gui.ip_filter,
                    |o, v| o.gui.ip_filter = v,
                )),
                // greyed while the list comes from an address (D75)
                F(text(
                    IPFILTER_PATH,
                    None,
                    TextKind::File(S::PrefIpFilter),
                    |o| o.gui.ip_filter_path.clone(),
                    |o, v| o.gui.ip_filter_path = v.trim().to_owned(),
                )
                .help(H::PrefIpFilterEnable)
                .unless(&[IPFILTER_FROM_URL])),
                Item::Button { action: Action::ReloadIpFilter, label: S::PrefReload },
                // D75, `ip_filter_list`: the list from an address instead of the file
                F(checkbox(
                    IPFILTER_FROM_URL,
                    S::PrefIpFilterFromUrl,
                    |o| o.gui.ip_filter_from_url,
                    |o, v| o.gui.ip_filter_from_url = v,
                )
                .needs(&[IPFILTER_ENABLE])),
                F(text(
                    IPFILTER_URL,
                    None,
                    TextKind::Plain,
                    |o| o.gui.ip_filter_url.clone(),
                    |o, v| o.gui.ip_filter_url = v.trim().to_owned(),
                )
                .help(H::PrefIpFilterFromUrl)
                .needs(&[IPFILTER_ENABLE, IPFILTER_FROM_URL])),
                Item::Button { action: Action::UpdateIpFilter, label: S::PrefTrackersUpdate },
                Item::IpFilterStatus,
            ],
        },
        transfer_cap_page(),
        Page {
            key: "queueing",
            title: S::PageQueueing,
            parent: None,
            items: vec![
                Group(S::PrefQueue),
                F(number(
                    "active_limit",
                    Some(S::PrefActive),
                    -1,
                    65535,
                    |o| Some(o.settings.active_limit.into()),
                    |o, v| o.settings.active_limit = v as i32,
                )),
                F(number(
                    "active_downloads",
                    Some(S::PrefActiveDownloads),
                    -1,
                    65535,
                    |o| Some(o.settings.active_downloads.into()),
                    |o, v| o.settings.active_downloads = v as i32,
                )),
                F(number(
                    "active_seeds",
                    Some(S::PrefActiveSeeds),
                    -1,
                    65535,
                    |o| Some(o.settings.active_seeds.into()),
                    |o, v| o.settings.active_seeds = v as i32,
                )),
                F(checkbox(
                    "dont_count_slow_torrents",
                    S::PrefSlow,
                    |o| o.settings.dont_count_slow_torrents,
                    |o, v| o.settings.dont_count_slow_torrents = v,
                )),
                Group(S::PrefSeedingGoal),
                F(number(
                    "queue.seed_ratio",
                    Some(S::PrefRatio),
                    0,
                    1_000_000,
                    |o| Some(o.gui.seed_ratio.into()),
                    |o, v| o.gui.seed_ratio = v as u32,
                )),
                F(number(
                    "queue.seed_time",
                    Some(S::PrefSeedTime),
                    0,
                    1_000_000,
                    |o| Some(o.gui.seed_minutes.into()),
                    |o, v| o.gui.seed_minutes = v as u32,
                )),
                Note(|| tr_owned(S::PrefGoalReached)),
                F(checkbox(
                    "queue.seed_limit",
                    S::PrefGoalLimit,
                    |o| o.gui.seed_limit_upload,
                    |o, v| o.gui.seed_limit_upload = v,
                )),
                F(number(
                    "queue.seed_limit_kib",
                    None,
                    0,
                    MAX_KB,
                    |o| Some(o.gui.seed_limit_kib.into()),
                    |o, v| o.gui.seed_limit_kib = v as u32,
                )
                .help(H::PrefGoalLimit)
                .beside()),
            ],
        },
        Page {
            key: "scheduler",
            title: S::PageScheduler,
            parent: None,
            items: vec![
                F(checkbox(
                    SCHED_ENABLE,
                    S::PrefScheduler,
                    |o| o.gui.schedule.enabled,
                    |o, v| o.gui.schedule.enabled = v,
                )),
                Group(S::PrefSchedTable),
                Item::SchedTable,
                Group(S::PrefSchedSettings),
                F(number(
                    "sched.ul_rate",
                    Some(S::PrefSchedUp),
                    0,
                    MAX_KB,
                    |o| Some(o.gui.schedule.limited_up_kib.into()),
                    |o, v| o.gui.schedule.limited_up_kib = v as u32,
                )
                .needs(&[SCHED_ENABLE])),
                F(number(
                    "sched.dl_rate",
                    Some(S::PrefSchedDown),
                    0,
                    MAX_KB,
                    |o| Some(o.gui.schedule.limited_down_kib.into()),
                    |o, v| o.gui.schedule.limited_down_kib = v as u32,
                )
                .needs(&[SCHED_ENABLE])),
                F(checkbox(
                    "sched.dis_dht",
                    S::PrefSchedDht,
                    |o| o.gui.schedule.disable_dht,
                    |o, v| o.gui.schedule.disable_dht = v,
                )
                .needs(&[SCHED_ENABLE])),
            ],
        },
        // what keeps games, calls and the computer responsive while torrents run (D80): keep
        // ping low (D49) and smart disk I/O (D48, docs/DISKIO.md); per-drive types
        // (drive_overrides) are on Advanced only
        Page {
            key: "gaming",
            title: S::PageGaming,
            parent: None,
            items: vec![
                Group(S::PrefPingGroup),
                F(checkbox(
                    "auto_rate_limit",
                    S::PrefKeepPingLow,
                    |o| o.settings.auto_rate_limit,
                    |o, v| o.settings.auto_rate_limit = v,
                )),
                Note(|| tr_owned(S::PrefKeepPingLowNote)),
                Group(S::PrefChecking),
                F(checkbox(
                    "check_gently",
                    S::PrefCheckGently,
                    |o| o.settings.check_gently,
                    |o, v| o.settings.check_gently = v,
                )),
                F(checkbox(
                    "check_rate_limit",
                    S::PrefCheckRateLimit,
                    |o| o.settings.check_rate_limit,
                    |o, v| o.settings.check_rate_limit = v,
                )),
                F(number(
                    "check_rate_mb",
                    None,
                    1,
                    100_000,
                    |o| Some(o.settings.check_rate_mb.into()),
                    |o, v| o.settings.check_rate_mb = v as i32,
                )
                .help(H::PrefCheckRateLimit)
                .beside()
                .needs(&["check_rate_limit"])),
                // the engine checks with at most 8 threads; -1 (no limit) stays on Advanced
                F(number(
                    "active_checking",
                    Some(S::PrefActiveChecking),
                    1,
                    8,
                    |o| Some(o.settings.active_checking.into()),
                    |o, v| o.settings.active_checking = v as i32,
                )),
                Group(S::PrefDrives),
                F(checkbox(
                    "tune_for_drive",
                    S::PrefTuneForDrive,
                    |o| o.settings.tune_for_drive,
                    |o, v| o.settings.tune_for_drive = v,
                )),
                Group(S::PrefDiskBusy),
                F(checkbox(
                    "disk_slow_downloads",
                    S::PrefDiskSlowDownloads,
                    |o| o.settings.disk_slow_downloads,
                    |o, v| o.settings.disk_slow_downloads = v,
                )),
                // D103 part B: only while the download is slowed for the disk
                F(checkbox(
                    "disk_in_order",
                    S::PrefDiskInOrder,
                    |o| o.settings.disk_in_order,
                    |o, v| o.settings.disk_in_order = v,
                )
                .indent()
                .needs(&["disk_slow_downloads"])),
                F(checkbox(
                    "disk_slow_uploads",
                    S::PrefDiskSlowUploads,
                    |o| o.settings.disk_slow_uploads,
                    |o, v| o.settings.disk_slow_uploads = v,
                )),
                Note(|| tr_owned(S::PrefDiskIoNote)),
            ],
        },
        Page {
            key: "advanced",
            title: S::PageAdvanced,
            parent: None,
            items: vec![Item::AdvancedTable, Note(|| tr_owned(S::PrefAdvancedNote))],
        },
        Page {
            key: "disk_cache",
            title: S::PageDiskCache,
            parent: Some("advanced"),
            items: vec![
                Group(S::PrefReadCache),
                F(checkbox(
                    "use_read_cache",
                    S::PrefReadCacheEnable,
                    |o| o.settings.use_read_cache,
                    |o, v| o.settings.use_read_cache = v,
                )),
                // each box before its number, so a box and a number changed together both count
                F(checkbox(
                    "cache.override",
                    S::PrefCacheOverride,
                    |o| settings::cache_size_overridden(&o.settings),
                    |o, v| {
                        let mb = settings::cache_size_mb(&o.settings);
                        settings::set_cache_size(&mut o.settings, v, mb)
                    },
                )
                .needs(&["use_read_cache"])),
                F(number(
                    "cache.mb",
                    None,
                    1,
                    65535,
                    |o| Some(settings::cache_size_mb(&o.settings).into()),
                    |o, v| {
                        let on = settings::cache_size_overridden(&o.settings);
                        settings::set_cache_size(&mut o.settings, on, v as u32)
                    },
                )
                .help(H::PrefCacheOverride)
                .beside()
                .needs(&["use_read_cache", "cache.override"])),
                F(checkbox(
                    "cache.expire",
                    S::PrefCacheExpire,
                    |o| settings::cache_expiry_on(&o.settings),
                    |o, v| {
                        let secs = settings::cache_expiry_secs(&o.settings);
                        settings::set_cache_expiry(&mut o.settings, v, secs)
                    },
                )
                .needs(&["use_read_cache"])),
                F(number(
                    "cache.expiry",
                    None,
                    1,
                    86400,
                    |o| Some(settings::cache_expiry_secs(&o.settings).into()),
                    |o, v| {
                        let on = settings::cache_expiry_on(&o.settings);
                        settings::set_cache_expiry(&mut o.settings, on, v as u32)
                    },
                )
                .help(H::PrefCacheExpire)
                .beside()
                .needs(&["use_read_cache", "cache.expire"])),
                // the write hold (D3); its size stays in the Advanced table (write_cache_size)
                Group(S::PrefWriteCache),
                F(checkbox(
                    "use_write_cache",
                    S::PrefWriteCacheEnable,
                    |o| o.settings.use_write_cache,
                    |o, v| o.settings.use_write_cache = v,
                )),
                Group(S::PrefDiskQueue),
                F(number(
                    "max_queued_disk_bytes",
                    Some(S::PrefDiskWriteQueue),
                    1,
                    MAX_KB,
                    |o| Some(o.settings.max_queued_disk_bytes as i64 / KB),
                    |o, v| o.settings.max_queued_disk_bytes = (v * KB) as u32,
                )),
                F(number(
                    "file_pool_size",
                    Some(S::PrefOpenFiles),
                    1,
                    65535,
                    |o| Some(o.settings.file_pool_size.into()),
                    |o, v| o.settings.file_pool_size = v as u32,
                )),
                F(number(
                    "aio_threads",
                    Some(S::PrefAioThreads),
                    1,
                    64,
                    |o| Some(o.settings.aio_threads.into()),
                    |o, v| o.settings.aio_threads = v as u32,
                )),
                F(number(
                    "hashing_threads",
                    Some(S::PrefHashThreads),
                    1,
                    64,
                    |o| Some(o.settings.hashing_threads.into()),
                    |o, v| o.settings.hashing_threads = v as u32,
                )),
                Note(|| crate::tr!(PrefReadCacheNote, mb = settings::AUTO_CACHE_MB)),
            ],
        },
        // trackers added to new downloads (D66, `tracker_list`)
        Page {
            key: "trackers",
            title: S::PageTrackers,
            parent: Some("advanced"),
            items: vec![
                Group(S::PrefTrackersGroup),
                F(checkbox(
                    TRACKERS_APPEND,
                    S::PrefTrackersAppend,
                    |o| o.gui.trackers_append,
                    |o, v| o.gui.trackers_append = v,
                )),
                F(text(
                    TRACKERS_LIST,
                    None,
                    TextKind::Lines,
                    |o| o.gui.trackers_list.clone(),
                    // tidied (repeats and spare blank lines go) unless a line is no tracker
                    // address or there are too many: then it is kept as typed, for
                    // `text_error` and `check` to refuse, where tidying would drop lines
                    // without a word
                    |o, v| {
                        let p = crate::tracker_list::parse(&v);
                        o.gui.trackers_list = if p.invalid == 0 && p.dropped == 0 {
                            crate::tracker_list::to_text(&p.tiers)
                        } else {
                            v.replace('\r', "").trim().to_owned()
                        };
                    },
                )
                .help(H::PrefTrackersAppend)
                .needs(&[TRACKERS_APPEND])),
                F(checkbox(
                    TRACKERS_FROM_URL,
                    S::PrefTrackersFromUrl,
                    |o| o.gui.trackers_from_url,
                    |o, v| o.gui.trackers_from_url = v,
                )),
                F(text(
                    TRACKERS_URL,
                    None,
                    TextKind::Plain,
                    |o| o.gui.trackers_url.clone(),
                    |o, v| o.gui.trackers_url = v.trim().to_owned(),
                )
                .help(H::PrefTrackersFromUrl)
                .needs(&[TRACKERS_FROM_URL])),
                Item::Button { action: Action::UpdateTrackerList, label: S::PrefTrackersUpdate },
                Item::TrackerListStatus,
                Note(|| crate::tr!(PrefTrackersNote).to_owned()),
            ],
        },
        // programs started when a torrent is added or finishes (D67, core `run_program`)
        Page {
            key: "run_program",
            title: S::PageRunProgram,
            parent: Some("advanced"),
            items: vec![
                Group(S::PageRunProgram),
                F(checkbox(
                    RUN_ADDED_ON,
                    S::PrefRunAdded,
                    |o| o.gui.run_added_on,
                    |o, v| o.gui.run_added_on = v,
                )),
                F(text(
                    RUN_ADDED,
                    None,
                    TextKind::Plain,
                    |o| o.gui.run_added.clone(),
                    |o, v| o.gui.run_added = v.trim().to_owned(),
                )
                .help(H::PrefRunAdded)
                .needs(&[RUN_ADDED_ON])),
                F(checkbox(
                    RUN_FINISHED_ON,
                    S::PrefRunFinished,
                    |o| o.gui.run_finished_on,
                    |o, v| o.gui.run_finished_on = v,
                )),
                F(text(
                    RUN_FINISHED,
                    None,
                    TextKind::Plain,
                    |o| o.gui.run_finished.clone(),
                    |o, v| o.gui.run_finished = v.trim().to_owned(),
                )
                .help(H::PrefRunFinished)
                .needs(&[RUN_FINISHED_ON])),
                Note(|| crate::tr!(PrefRunNote).to_owned()),
                Note(|| crate::tr!(PrefRunSafetyNote).to_owned()),
            ],
        },
        // the windows' lock (D69) managed here (D71): nothing on this page waits for OK
        Page {
            key: "ui_lock",
            title: S::PageUiLock,
            parent: Some("advanced"),
            items: vec![
                Group(S::PrefLockGroup),
                Item::LockSwitch,
                Item::Button { action: Action::SetPin, label: S::PrefLockSetPin },
                Item::Button { action: Action::ChangePin, label: S::PrefLockChangePin },
                Item::Button { action: Action::RemovePin, label: S::PrefLockRemovePin },
                Item::LockStatus,
                Note(|| crate::tr!(PrefLockNote).to_owned()),
            ],
        },
    ]
}

/// The fields of `pages`, in page order.
pub fn fields(pages: &[Page]) -> impl Iterator<Item = &Field> {
    pages.iter().flat_map(|p| &p.items).filter_map(|i| match i {
        Item::Field(f) => Some(f),
        _ => None,
    })
}

/// The help text's key of a page item a toolkit gives a tooltip (D55): a field's
/// ([`Field::help_key`]), a button's (named like its label, but the IP filter's Update Now has
/// its own) and the Scheduler's table.
pub fn item_help(item: &Item) -> Option<H> {
    match item {
        Item::Field(f) => f.help_key(),
        Item::Button { action: Action::UpdateIpFilter, .. } => Some(H::PrefIpFilterUpdate),
        Item::Button { label, .. } => H::for_label(*label),
        Item::SchedTable => Some(H::PrefSchedTable),
        Item::CapUsage => Some(H::PrefCapHistory),
        Item::LockSwitch => Some(H::PrefLockEnable),
        _ => None,
    }
}

/// The page holding the field `key`.
pub fn page_of<'a>(pages: &'a [Page], key: &str) -> Option<&'a Page> {
    pages.iter().find(|p| p.items.iter().any(|i| matches!(i, Item::Field(f) if f.key == key)))
}

/// What cannot be stored: the field to fix and why.
pub fn check(o: &Options) -> Result<(), (&'static str, String)> {
    let s = &o.settings;
    if s.proxy_type != ProxyType::None {
        if s.proxy_hostname.is_empty() {
            return Err(("proxy_hostname", tr_owned(S::PrefNoProxyHost)));
        }
        if s.proxy_port == 0 {
            return Err(("proxy_port", tr_owned(S::PrefNoProxyPort)));
        }
    }
    if let Err(e) = network::check_rule(&s.network_rule) {
        return Err((NETWORK_RANGE, e));
    }
    crate::transfer_cap::check(s)?;
    let g = &o.gui;
    if g.download_dir.trim().is_empty() {
        return Err(("dir.download", tr_owned(S::PrefNoDownloadDir)));
    }
    if g.move_completed && g.completed_dir.is_empty() {
        return Err(("dir.completed", tr_owned(S::PrefNoCompletedDir)));
    }
    let tf = &g.torrent_folders;
    if tf.store && tf.store_dir.is_empty() {
        return Err(("dir.torrents", tr_owned(S::PrefNoStoreDir)));
    }
    if tf.store && tf.move_finished && tf.finished_dir.is_empty() {
        return Err(("dir.finished_torrents", tr_owned(S::PrefNoFinishedDir)));
    }
    if tf.autoload && tf.autoload_dir.is_empty() {
        return Err(("dir.autoload_dir", tr_owned(S::PrefNoAutoloadDir)));
    }
    // a typed line that is no tracker address, or one past the limit, would be dropped silently
    // otherwise (whatever the box says for a text the user changed: `text_error`)
    if let Some(e) = typed_trackers_error(&g.trackers_list).filter(|_| g.trackers_append) {
        return Err((TRACKERS_LIST, e));
    }
    if g.trackers_from_url && !crate::tracker_list::is_list_url(&g.trackers_url) {
        return Err((TRACKERS_URL, tr_owned(S::TrackersErrHttps)));
    }
    // (the address is greyed while the filter is off: it is not asked for then)
    if g.ip_filter && g.ip_filter_from_url && !crate::tracker_list::is_list_url(&g.ip_filter_url) {
        return Err((IPFILTER_URL, tr_owned(S::TrackersErrHttps)));
    }
    for (on, line, key) in
        [(g.run_added_on, &g.run_added, RUN_ADDED), (g.run_finished_on, &g.run_finished, RUN_FINISHED)]
    {
        if let Some(e) = run_command_error(line).filter(|_| on) {
            return Err((key, e));
        }
    }
    Ok(())
}

/// The fields' values as last written to the controls, so only what the user changed is
/// applied.
#[derive(Clone, Debug, Default)]
pub struct Form {
    shown: HashMap<&'static str, String>,
}

impl Form {
    /// The values to write into the controls, remembered.
    pub fn write(&mut self, pages: &[Page], o: &Options) -> Vec<(&'static str, String)> {
        let values: Vec<(&'static str, String)> = fields(pages).map(|f| (f.key, f.shown(o))).collect();
        self.shown = values.iter().cloned().collect();
        values
    }

    /// `o` with the fields whose control (`now`) differs from what was written, applied in
    /// page order, then [`check`]ed. On a bad value nothing is changed and the field's key and
    /// a message come back; a changed Trackers or Run Program text [`text_error`] refuses is
    /// one whatever its box says, as in instant apply.
    pub fn read(
        &self,
        pages: &[Page],
        o: &Options,
        now: impl Fn(&'static str) -> String,
    ) -> Result<Options, (&'static str, String)> {
        let mut new = o.clone();
        for f in fields(pages) {
            let value = now(f.key);
            if self.shown.get(f.key) == Some(&value) {
                continue;
            }
            if let Some(e) = text_error(f.key, &value) {
                return Err((f.key, e));
            }
            f.apply(&mut new, &value).map_err(|e| (f.key, e))?;
        }
        check(&new)?;
        Ok(new)
    }
}

/// The Advanced table's rows: every engine setting whose name contains `filter` (any case),
/// by name.
pub fn advanced_rows(filter: &str) -> Vec<&'static Entry> {
    let filter = filter.trim().to_lowercase();
    let mut rows: Vec<&'static Entry> =
        settings::TABLE.iter().filter(|e| filter.is_empty() || e.name.contains(&filter)).collect();
    rows.sort_by_key(|e| e.name);
    rows
}

/// A row's name, with `*` when it differs from the default.
pub fn advanced_name(e: &Entry, s: &Settings) -> String {
    if e.is_default(s) { e.name.to_owned() } else { format!("{}*", e.name) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prefs::Prefs;

    fn opts() -> Options {
        Options::load(&Prefs::default(), "/dl")
    }

    /// A stored Run Program line that cannot run is logged with the Preferences' own error
    /// text once the language is set up (`lang::init` hands it to the core).
    #[test]
    fn a_refused_stored_run_line_is_logged_with_the_preferences_text() {
        use rookparcel_core::Alert;
        use rookparcel_core::run_program::{CommandError, RunProgram, set_error_text};
        set_error_text(run_error_text);
        let mut r = RunProgram::new(r#"ssh host "notify %N""#, "");
        let log = r.on_alert(&Alert::StateUpdate(Vec::new()), |_| None);
        assert_eq!(log.len(), 1, "{log:?}");
        assert!(log[0].starts_with(r#"Run Program: ssh host "notify %N": "#), "{log:?}");
        // the translated text, not the error's name (other tests may switch the language)
        assert!(!log[0].ends_with("ShellPlaceholder"), "{log:?}");
        assert!(!run_error_text(CommandError::ShellPlaceholder).is_empty());
    }

    #[test]
    fn keys_are_unique_and_every_value_round_trips() {
        let pages = pages(Features {
            tray: true,
            desktop: true,
            packaged: false,
            updates: true,
            alternate_rows: true,
            theme: true,
            icon_packs: true,
        });
        let mut seen = std::collections::HashSet::new();
        for f in fields(&pages) {
            assert!(seen.insert(f.key), "{} twice", f.key);
            for k in f.needs.iter().chain(f.unless) {
                let needed = fields(&pages).find(|g| g.key == *k).unwrap_or_else(|| panic!("{k}"));
                // drop-downs off at their first choice: the proxy type, the network rule, the
                // transfer cap's period (the last days, D108)
                let switch = matches!(needed.control, Control::Check { .. })
                    || *k == PROXY_TYPE
                    || *k == NETWORK_RULE
                    || *k == crate::transfer_cap::CAP_PERIOD;
                assert!(switch, "{k} is not a check box");
            }
            // what a control shows, applied back, changes nothing
            let o = opts();
            let mut again = o.clone();
            let shown = f.shown(&o);
            if !shown.is_empty() {
                f.apply(&mut again, &shown).unwrap_or_else(|e| panic!("{}: {e}", f.key));
            }
            assert!(again == o, "{} does not round-trip", f.key);
        }
        assert!(seen.contains("ui.close_to_tray"));
        let without = super::pages(Features::default());
        assert!(fields(&without).all(|f| !f.key.contains("tray") && f.key != "ui.balloons"));
        assert!(fields(&without).all(|f| !f.key.starts_with("assoc.") && f.key != "ui.check_assoc"));
        assert!(fields(&without).all(|f| !f.key.starts_with("update.")));
        assert_eq!(page_of(&pages, "update.beta").map(|p| p.key), Some("general"));
        assert_eq!(page_of(&pages, "assoc.minimized").map(|p| p.key), Some("general"));
        // D92: pre-allocation is greyed only where this system cannot (Windows, FreeBSD)
        let cannot = |f: &Field| f.key == "preallocate_files" && !rookparcel_core::PREALLOCATE_SUPPORTED;
        assert!(fields(&pages).all(|f| f.fixed == cannot(f)));
        // in a Flatpak the same boxes under the note, the associations greyed, autostart live
        let packaged = super::pages(Features {
            tray: true,
            desktop: true,
            packaged: true,
            updates: false,
            alternate_rows: false,
            theme: false,
            icon_packs: false,
        });
        let desktop = |f: &&Field| f.key.starts_with("assoc.") || f.key == "ui.check_assoc";
        assert_eq!(fields(&packaged).filter(desktop).count(), 5);
        let associations = ["assoc.torrent", "assoc.magnet", "ui.check_assoc"];
        assert!(fields(&packaged).all(|f| f.fixed == (associations.contains(&f.key) || cannot(f))));
        let general = &packaged.iter().find(|p| p.key == "general").unwrap().items;
        assert!(
            general.iter().any(|i| matches!(i, Item::Note(t) if t() == lang::text(S::PrefDesktopPackaged)))
        );
        assert_eq!(page_of(&without, "cache.mb").map(|p| p.key), Some("disk_cache"));
        assert_eq!(page_of(&without, "use_write_cache").map(|p| p.key), Some("disk_cache"));
        assert_eq!(without.iter().find(|p| p.key == "disk_cache").unwrap().parent, Some("advanced"));
        let order: Vec<&str> = without.iter().map(|p| p.key).collect();
        assert_eq!(
            order[5..],
            [
                "bittorrent",
                "transfer_cap",
                "queueing",
                "scheduler",
                "gaming",
                "advanced",
                "disk_cache",
                "trackers",
                "run_program",
                "ui_lock"
            ]
        );
        assert_eq!(without.iter().find(|p| p.key == "ui_lock").unwrap().parent, Some("advanced"));
        assert_eq!(without.iter().find(|p| p.key == "trackers").unwrap().parent, Some("advanced"));
        // D80: keep ping low and smart disk I/O on their own page above Advanced
        assert_eq!(page_of(&without, "check_gently").map(|p| p.key), Some("gaming"));
        assert_eq!(page_of(&without, "auto_rate_limit").map(|p| p.key), Some("gaming"));
        assert_eq!(without.iter().find(|p| p.key == "gaming").unwrap().parent, None);
        assert!(without.iter().all(|p| p.key != "disk_io"));
    }

    #[test]
    fn the_gaming_page_edits_the_disk_settings() {
        let pages = pages(Features::default());
        let o = opts();
        let mut form = Form::default();
        let shown: HashMap<_, _> = form.write(&pages, &o).into_iter().collect();
        // the defaults: drive tuning and downloads at the disk's pace (D103) on; gentle checks
        // (D80), the cap, the busy-disk throttle for uploads and keep ping low off
        assert_eq!((shown["check_gently"].as_str(), shown["tune_for_drive"].as_str()), ("false", "true"));
        assert_eq!(shown["auto_rate_limit"], "false");
        assert_eq!((shown["check_rate_limit"].as_str(), shown["check_rate_mb"].as_str()), ("false", "100"));
        assert_eq!(shown["active_checking"], "4");
        assert_eq!(
            (shown["disk_slow_downloads"].as_str(), shown["disk_slow_uploads"].as_str()),
            ("true", "false")
        );
        // the MB/s number follows its box
        let mb = fields(&pages).find(|f| f.key == "check_rate_mb").unwrap();
        assert!(mb.beside && !mb.enabled(|_| false) && mb.enabled(|k| k == "check_rate_limit"));
        // a box and its number changed together both count
        let edited = |k: &str| match k {
            "check_gently" => "true".to_owned(),
            "check_rate_limit" => "true".to_owned(),
            "check_rate_mb" => "250".to_owned(),
            "active_checking" => "2".to_owned(),
            "tune_for_drive" => "false".to_owned(),
            "disk_slow_downloads" => "false".to_owned(),
            "disk_slow_uploads" => "true".to_owned(),
            _ => shown[k].clone(),
        };
        let s = form.read(&pages, &o, edited).unwrap().settings;
        assert!(s.check_gently && s.check_rate_limit && !s.tune_for_drive);
        assert_eq!((s.check_rate_mb, s.active_checking), (250, 2));
        assert!(!s.disk_slow_downloads && s.disk_slow_uploads);
        // up to 8 drives on the page; a value set on Advanced (-1: no limit) survives untouched
        let too_many = |k: &str| if k == "active_checking" { "9".to_owned() } else { shown[k].clone() };
        assert_eq!(form.read(&pages, &o, too_many).unwrap_err().0, "active_checking");
        let mut o = opts();
        o.settings.active_checking = -1;
        let shown: HashMap<_, _> = form.write(&pages, &o).into_iter().collect();
        assert_eq!(form.read(&pages, &o, |k| shown[k].clone()).unwrap().settings.active_checking, -1);
        // the per-drive types are on Advanced only
        assert!(fields(&pages).all(|f| f.key != "drive_overrides"));
        assert!(advanced_rows("drive_overrides").len() == 1);
    }

    #[test]
    fn the_scheduler_page_edits_the_schedule() {
        let pages = pages(Features::default());
        let sched = pages.iter().find(|p| p.key == "scheduler").unwrap();
        assert!(sched.items.iter().any(|i| matches!(i, Item::SchedTable)));
        let o = opts();
        let mut form = Form::default();
        let shown: HashMap<_, _> = form.write(&pages, &o).into_iter().collect();
        assert_eq!(shown[SCHED_ENABLE], "false");
        let edited = |k: &str| match k {
            SCHED_ENABLE => "true".to_owned(),
            "sched.ul_rate" => "20".to_owned(),
            "sched.dl_rate" => "300".to_owned(),
            "sched.dis_dht" => "false".to_owned(),
            _ => shown[k].clone(),
        };
        let s = form.read(&pages, &o, edited).unwrap().gui.schedule;
        assert!(s.enabled && !s.disable_dht);
        assert_eq!((s.limited_up_kib, s.limited_down_kib), (20, 300));
        let rate = fields(&pages).find(|f| f.key == "sched.ul_rate").unwrap();
        assert!(!rate.enabled(|_| false) && rate.enabled(|k| k == SCHED_ENABLE));
    }

    #[test]
    fn only_changed_fields_are_applied() {
        let pages = pages(Features::default());
        let mut o = opts();
        // 1.5 kB/s, which the Bandwidth page shows as 1
        o.settings.upload_rate_limit = 1536;
        let mut form = Form::default();
        let shown: HashMap<_, _> = form.write(&pages, &o).into_iter().collect();
        assert_eq!(shown["upload_rate_limit"], "1");
        let unchanged = form.read(&pages, &o, |k| shown[k].clone()).unwrap();
        assert_eq!(unchanged.settings.upload_rate_limit, 1536, "untouched, not rounded");

        let edited = |k: &str| match k {
            "download_rate_limit" => "20".to_owned(),
            "enable_dht" => "false".to_owned(),
            "ui.show_add_dialog" => "false".to_owned(),
            _ => shown[k].clone(),
        };
        let new = form.read(&pages, &o, edited).unwrap();
        assert_eq!(new.settings.download_rate_limit, 20 * 1024);
        assert!(!new.settings.enable_dht && !new.gui.show_add_dialog);
        assert_eq!(new.settings.upload_rate_limit, 1536);
    }

    /// OK and Apply (GTK's `Form::read`) refuse a changed Trackers or Run Program text that
    /// cannot be stored whatever its box says, as instant apply does: a line that is no
    /// tracker, more trackers than the list holds, an address that is not https, a line that
    /// cannot run. A text stored before does not block other changes.
    #[test]
    fn a_changed_text_that_cannot_be_stored_is_refused_with_its_box_off() {
        use crate::tracker_list::MAX_TRACKERS;
        let pages = pages(Features::default());
        let mut o = opts();
        assert!(!o.gui.trackers_append && !o.gui.trackers_from_url && !o.gui.run_added_on);
        let mut form = Form::default();
        let shown: HashMap<_, _> = form.write(&pages, &o).into_iter().collect();
        let many: String = (0..=MAX_TRACKERS).map(|i| format!("udp://t{i}.example:1/a\n")).collect();
        for (key, text, message) in [
            (TRACKERS_LIST, "udp://a.example:1/a\nnot a tracker".to_owned(), tr_owned(S::TrackersErrLine)),
            (TRACKERS_LIST, many.clone(), crate::tr!(TrackersErrTooMany, max = MAX_TRACKERS)),
            (TRACKERS_URL, "http://lists.example/t.txt".to_owned(), tr_owned(S::TrackersErrHttps)),
            (RUN_ADDED, r#"/bin/echo "%N"#.to_owned(), tr_owned(S::RunErrQuote)),
        ] {
            let edited = |k: &str| if k == key { text.clone() } else { shown[k].clone() };
            assert_eq!(form.read(&pages, &o, edited), Err((key, message)), "{key}");
            assert!(text_error(key, &text).is_some(), "{key}");
        }
        // the box on, a too long list is refused by `check` too (kept as typed, not cut)
        o.gui.trackers_append = true;
        let f = fields(&pages).find(|f| f.key == TRACKERS_LIST).unwrap();
        f.apply(&mut o, &many).unwrap();
        assert_eq!(crate::tracker_list::parse(&o.gui.trackers_list).dropped, 1, "kept as typed");
        assert_eq!(check(&o).unwrap_err().0, TRACKERS_LIST);
        // a text stored with its box off (an older version's file) blocks no other change
        let mut o = opts();
        o.gui.run_added = r#"/bin/echo "%N"#.to_owned();
        let shown: HashMap<_, _> = form.write(&pages, &o).into_iter().collect();
        let edited = |k: &str| if k == "enable_dht" { "false".to_owned() } else { shown[k].clone() };
        assert!(!form.read(&pages, &o, edited).unwrap().settings.enable_dht);
    }

    #[test]
    fn composite_fields_changed_together_both_count() {
        let pages = pages(Features::default());
        let o = opts();
        let mut form = Form::default();
        let shown: HashMap<_, _> = form.write(&pages, &o).into_iter().collect();
        assert_eq!((shown["proxy.type"].as_str(), shown["proxy.auth"].as_str()), ("0", "false"));
        let edited = |k: &str| match k {
            "proxy.type" => "2".to_owned(),
            "proxy.auth" => "true".to_owned(),
            "proxy_hostname" => " proxy.lan ".to_owned(),
            "proxy_port" => "1080".to_owned(),
            "cache.override" => "true".to_owned(),
            "cache.mb" => "100".to_owned(),
            "enc.out" => "2".to_owned(),
            "enc.legacy" => "false".to_owned(),
            _ => shown[k].clone(),
        };
        let new = form.read(&pages, &o, edited).unwrap();
        assert_eq!(new.settings.proxy_type, ProxyType::Socks5Pw);
        assert_eq!((new.settings.proxy_hostname.as_str(), new.settings.proxy_port), ("proxy.lan", 1080));
        assert!(settings::cache_size_overridden(&new.settings));
        assert_eq!(settings::cache_size_mb(&new.settings), 100);
        assert_eq!(new.settings.out_enc_policy, EncPolicy::Forced);
        assert!(!settings::allow_legacy_incoming(&new.settings));
    }

    #[test]
    fn bad_values_name_their_field() {
        let pages = pages(Features::default());
        let o = opts();
        let mut form = Form::default();
        let shown: HashMap<_, _> = form.write(&pages, &o).into_iter().collect();
        let bad_port = |k: &str| if k == "port" { "70000".to_owned() } else { shown[k].clone() };
        let (key, message) = form.read(&pages, &o, bad_port).unwrap_err();
        assert_eq!(key, "port");
        assert_eq!(message, crate::tr!(PrefBadNumber, min = 1, max = 65535));
        let no_host = |k: &str| if k == "proxy.type" { "1".to_owned() } else { shown[k].clone() };
        assert_eq!(form.read(&pages, &o, no_host).unwrap_err().0, "proxy_hostname");
        let no_folder = |k: &str| if k == "dir.autoload" { "true".to_owned() } else { shown[k].clone() };
        assert_eq!(form.read(&pages, &o, no_folder).unwrap_err().0, "dir.autoload_dir");
        assert_eq!(form.read(&pages, &o, |k| shown[k].clone()).map(|n| n == o), Ok(true));
    }

    #[test]
    fn greying_follows_the_boxes() {
        let pages = pages(Features::default());
        let f = fields(&pages).find(|f| f.key == "cache.mb").unwrap();
        assert!(f.enabled(|k| k == "use_read_cache" || k == "cache.override"));
        assert!(!f.enabled(|k| k == "use_read_cache"));
        assert!(fields(&pages).find(|f| f.key == "port").unwrap().enabled(|_| false));
        // D75: the path greys while the list comes from an address, which needs both boxes
        let path = fields_by(&pages, IPFILTER_PATH);
        assert!(path.enabled(|_| false) && path.enabled(|k| k == IPFILTER_ENABLE));
        assert!(!path.enabled(|k| k == IPFILTER_ENABLE || k == IPFILTER_FROM_URL));
        let url = fields_by(&pages, IPFILTER_URL);
        assert!(url.enabled(|k| k == IPFILTER_ENABLE || k == IPFILTER_FROM_URL));
        assert!(!url.enabled(|k| k == IPFILTER_FROM_URL) && !url.enabled(|k| k == IPFILTER_ENABLE));
        assert!(!fields_by(&pages, IPFILTER_FROM_URL).enabled(|_| false));
        // D74: the list follows its box
        let list = fields_by(&pages, EXCLUDE_LIST);
        assert!(!list.enabled(|_| false) && list.enabled(|k| k == EXCLUDE_NAMES));
    }

    /// D74 on UI Settings after "Show a window that displays the files", D75 on BitTorrent in
    /// the IP Filter group: in that order, with their help texts.
    #[test]
    fn the_exclusion_list_and_the_ip_filter_address() {
        let pages = pages(Features::default());
        assert_eq!(page_of(&pages, EXCLUDE_NAMES).map(|p| p.key), Some("ui"));
        let ui: Vec<&str> = fields(&pages[1..2]).map(|f| f.key).collect();
        let at = ui.iter().position(|k| *k == "ui.show_add_dialog").unwrap();
        assert_eq!(ui[at + 1..at + 4], ["ui.show_batch_dialog", EXCLUDE_NAMES, EXCLUDE_LIST]);
        assert_eq!(fields_by(&pages, EXCLUDE_LIST).help_key(), Some(H::PrefExcludeNames));
        assert_eq!(fields_by(&pages, EXCLUDE_NAMES).label, Some(S::PrefExcludeNames));

        let bt = &pages.iter().find(|p| p.key == "bittorrent").unwrap().items;
        let at = bt.iter().position(|i| matches!(i, Item::Group(S::PrefIpFilter))).unwrap();
        let order: Vec<String> = bt[at + 1..]
            .iter()
            .map(|i| match i {
                Item::Field(f) => f.key.to_owned(),
                Item::Button { action, .. } => format!("{action:?}"),
                Item::IpFilterStatus => "status".to_owned(),
                _ => "other".to_owned(),
            })
            .collect();
        assert_eq!(
            order,
            [
                IPFILTER_ENABLE,
                IPFILTER_PATH,
                "ReloadIpFilter",
                IPFILTER_FROM_URL,
                IPFILTER_URL,
                "UpdateIpFilter",
                "status"
            ]
        );
        let update =
            bt.iter().find(|i| matches!(i, Item::Button { action: Action::UpdateIpFilter, .. })).unwrap();
        assert_eq!(item_help(update), Some(H::PrefIpFilterUpdate));
        assert_eq!(fields_by(&pages, IPFILTER_URL).help_key(), Some(H::PrefIpFilterFromUrl));

        // the list is kept tidy; the address must be https while the filter takes it
        let o = opts();
        let mut form = Form::default();
        let shown: HashMap<_, _> = form.write(&pages, &o).into_iter().collect();
        assert_eq!((shown[EXCLUDE_NAMES].as_str(), shown[EXCLUDE_LIST].as_str()), ("false", ""));
        let edited = |k: &str| match k {
            EXCLUDE_NAMES => "true".to_owned(),
            EXCLUDE_LIST => " *.lnk |Thumbs.db\n".to_owned(),
            _ => shown[k].clone(),
        };
        let new = form.read(&pages, &o, edited).unwrap();
        assert!(new.gui.exclude_names);
        assert_eq!(new.gui.exclude_list, "*.lnk; Thumbs.db");
        let shown = &shown;
        let url = |value: &'static str, enable: &'static str| {
            move |k: &str| match k {
                IPFILTER_ENABLE => enable.to_owned(),
                IPFILTER_FROM_URL => "true".to_owned(),
                IPFILTER_URL => value.to_owned(),
                _ => shown[k].clone(),
            }
        };
        let (key, message) = form.read(&pages, &o, url("http://x.example/l.gz", "true")).unwrap_err();
        assert_eq!((key, message), (IPFILTER_URL, tr_owned(S::TrackersErrHttps)));
        assert_eq!(form.read(&pages, &o, url("", "true")).unwrap_err().0, IPFILTER_URL);
        let new = form.read(&pages, &o, url(" https://x.example/l.gz ", "true")).unwrap();
        assert!(new.gui.ip_filter && new.gui.ip_filter_from_url);
        assert_eq!(new.gui.ip_filter_url, "https://x.example/l.gz");
        // the filter off: the greyed address is not asked for
        assert!(form.read(&pages, &o, url("", "false")).is_ok());
        assert_eq!(text_error(IPFILTER_URL, "ftp://x"), Some(tr_owned(S::TrackersErrHttps)));
        assert_eq!(text_error(IPFILTER_URL, " "), None);
    }

    /// Every control of every page has a help text (D55), so a setting added without one fails
    /// here; and every row of the Advanced table has one too.
    #[test]
    fn every_control_has_a_help_text() {
        let all = Features {
            tray: true,
            desktop: true,
            packaged: false,
            updates: true,
            alternate_rows: true,
            theme: true,
            icon_packs: true,
        };
        for page in pages(all).iter().chain(&pages(Features { packaged: true, ..all })) {
            for item in &page.items {
                let needs = matches!(item, Item::Field(_) | Item::Button { .. } | Item::SchedTable);
                if needs {
                    let h = item_help(item);
                    let name = match item {
                        Item::Field(f) => f.key,
                        _ => page.key,
                    };
                    assert!(h.is_some_and(|h| !h.english().is_empty()), "{name} has no help text");
                }
            }
        }
        // the proxy's and the Web UI's user names share a label, not a text
        let fields = pages(all);
        let user = fields_by(&fields, "proxy_username").help_key();
        assert_eq!(user, Some(H::PrefProxyUsername));
        assert_eq!(fields_by(&fields, "dir.completed").help_key(), Some(H::PrefMoveCompleted));
        assert_eq!(fields_by(&fields, "enable_dht").help_key(), Some(H::PrefDht));
        for e in settings::TABLE {
            assert!(crate::help::for_setting(e.name).is_some(), "Advanced row {} has no help text", e.name);
        }
    }

    fn fields_by<'a>(pages: &'a [Page], key: &str) -> &'a Field {
        fields(pages).find(|f| f.key == key).unwrap()
    }

    #[test]
    fn the_advanced_table() {
        let all = advanced_rows("");
        assert_eq!(all.len(), settings::TABLE.len());
        assert!(all.windows(2).all(|w| w[0].name <= w[1].name));
        let dht = advanced_rows(" DHT ");
        assert!(!dht.is_empty() && dht.iter().all(|e| e.name.contains("dht")));
        let mut s = Settings::default();
        let e = settings::TABLE.iter().find(|e| e.name == "enable_dht").unwrap();
        assert_eq!(advanced_name(e, &s), "enable_dht");
        e.set(&mut s, "false").unwrap();
        assert_eq!(advanced_name(e, &s), "enable_dht*");
    }
}
