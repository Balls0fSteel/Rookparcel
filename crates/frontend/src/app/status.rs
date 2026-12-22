//! The status bar, the window title and the tray tip (GTK `update_status`, `sync_title`,
//! `show_update_notice`, `ask_open_release`; texts only).

use super::{Core, Events};
use crate::icons::{StateIcon, network_icon};
use crate::update::Version;
use crate::{fmt, lang, profile, tr};

/// The status bar's parts, as GTK's: the network part (with the scheduler's note), DHT, down,
/// up.
#[derive(Clone, Debug, PartialEq)]
pub struct StatusBar {
    /// "Network OK", "No incoming connections", "Port N in use"; the scheduler's note after a
    /// `|` while it holds the session back, and Auto Shutdown's choice after another (D116).
    pub net: String,
    /// The network part's tooltip (the external address, D54; Auto Shutdown's choice).
    pub net_tip: String,
    /// The network indicator before it.
    pub net_icon: StateIcon,
    /// Another program holds the listen port: a click on the network part opens Preferences >
    /// Connection.
    pub port_taken: bool,
    pub dht: String,
    /// "D: 1.2 MB/s (limit 500 kB/s) T: 3.4 GB"; a click opens [`Core::limit_menu`].
    pub down: String,
    pub up: String,
    /// The download and upload parts' tooltips ("Click to set the download limit").
    pub down_tip: &'static str,
    pub up_tip: &'static str,
    /// The update notice at the start (its text and the release page), until clicked
    /// ([`Core::dismiss_update_notice`]).
    pub update: Option<(String, String)>,
}

/// A newer version to offer in a dialog: OK opens [`UpdateOffer::url`].
#[derive(Clone, Debug)]
pub struct UpdateOffer {
    pub version: Version,
    /// The running one.
    pub current: Version,
}

impl UpdateOffer {
    /// The dialog's heading (Check for Updates, without its access key).
    pub fn message(&self) -> String {
        lang::plain(tr!(MenuCheckUpdates))
    }

    /// "Rookparcel {v} is available. Open its download page?"
    pub fn detail(&self) -> String {
        tr!(UpdateNewer, version = self.version, current = self.current)
    }

    /// The release's page.
    pub fn url(&self) -> String {
        self.version.release_url()
    }
}

impl Core {
    /// The status bar's texts now.
    pub fn status_bar(&self) -> StatusBar {
        let s = &self.stats;
        let net = match self.listen.text() {
            Some(t) => t,
            None if s.has_incoming_connections => tr!(NetOk).to_owned(),
            None => tr!(NetNoIncoming).to_owned(),
        };
        let net = crate::network::with_status(s, net);
        let [down, up] = crate::status::bar_rates(s, [self.limit_in_force(true), self.limit_in_force(false)]);
        let shutdown = self.auto_shutdown.text();
        StatusBar {
            net: crate::status::net_part(net, [self.scheduler.status_text(), shutdown.as_deref()]),
            net_tip: crate::status::net_tip(crate::network::tooltip(s), shutdown.as_deref()),
            net_icon: network_icon(s.has_incoming_connections),
            port_taken: self.listen.port().is_some(),
            dht: tr!(BarDht, count = s.dht_nodes),
            down,
            up,
            down_tip: crate::limits::tooltip(true),
            up_tip: crate::limits::tooltip(false),
            update: self.updates.notice().map(|v| (tr!(UpdateNotice, version = v), v.release_url())),
        }
    }

    /// The global download or upload limit in force (the scheduler's during its Limited hours),
    /// bytes per second, 0 for none.
    pub fn limit_in_force(&self, download: bool) -> u32 {
        crate::limits::in_force(&self.prefs, &self.schedule, self.scheduler.mode(), download)
    }

    /// The menu a click on the status bar's download or upload part opens (also the tray's
    /// Set Download/Upload Limit).
    pub fn limit_menu(&self, download: bool) -> crate::limits::Menu {
        crate::limits::menu(&self.prefs, self.scheduler.mode(), download)
    }

    /// A choice of [`Core::limit_menu`]: the global limit, stored and applied as Preferences'
    /// OK does (through the scheduler; a remote window's server gets it with its settings).
    pub fn set_global_limit(&mut self, download: bool, bytes: u32) -> Events {
        let mut o = self.options();
        crate::limits::set(&mut o, download, bytes);
        self.apply_options(&o)
    }

    /// The main window's title: with "Show current speed in the title bar" µTorrent's
    /// `D:… U:… - Rookparcel …`, else the name; a remote window's names its server, or says
    /// it is disconnected.
    pub fn title(&self) -> String {
        if let Some(r) = &self.remote {
            return match self.remote_lost {
                false => tr!(TitleRemote, version = profile::version(), label = r.label),
                true => tr!(TitleDisconnected, version = profile::version(), label = r.label),
            };
        }
        if self.title_speed {
            fmt::title_speed(self.stats.download_rate, self.stats.upload_rate, &profile::name_build())
        } else {
            profile::name_build()
        }
    }

    /// The tray (status item) icon's tooltip.
    pub fn tray_tip(&self) -> String {
        let s = &self.stats;
        tr!(
            TrayTip,
            version = profile::version(),
            down = fmt::speed_always(s.download_rate),
            up = fmt::speed_always(s.upload_rate)
        )
    }
}
