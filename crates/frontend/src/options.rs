//! What the Preferences dialog edits: the engine's [`Settings`] plus the frontend's own options
//! (folders, tray behaviour, per-torrent defaults, the IP filter file), loaded from and stored
//! to the preferences file. Toolkit-independent, so the GTK dialog can share it.

use std::path::{Path, PathBuf};

use rookparcel_core::{AddTorrentParams, MoveCompleted, Settings, TorrentFlags};

use crate::integration::Integration;
use crate::prefs::Prefs;
use crate::properties::Defaults;
use crate::scheduler::Schedule;
use crate::seeding::{SeedGoal, SeedingGoal};
use crate::settings;
use crate::torrent_folders::TorrentFolders;

/// The frontend's options (preferences file keys in brackets).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuiOptions {
    /// Where new downloads go (`dir.download`).
    pub download_dir: String,
    /// Move finished downloads to `completed_dir` (`dir.move_completed`; µTorrent's "Move
    /// completed downloads to").
    pub move_completed: bool,
    /// Where finished downloads go (`dir.completed`).
    pub completed_dir: String,
    /// Move only torrents saved in `download_dir` (`dir.move_only_default`; µTorrent's "Only
    /// move from the default download directory", on by default as there).
    pub move_only_default: bool,
    /// Move a labelled torrent into its label's folder under `completed_dir`
    /// (`dir.move_add_label`; µTorrent's "Append the torrent's label", off by default as
    /// there; [`rookparcel_core::label_dir`]).
    pub move_add_label: bool,
    /// "Location of .torrents": stored copies, finished jobs, auto-load (`dir.store_torrents`,
    /// `dir.torrents`, `dir.move_torrents`, `dir.finished_torrents`, `dir.autoload`,
    /// `dir.autoload_dir`, `dir.autoload_delete`).
    pub torrent_folders: TorrentFolders,
    /// Ask before removing torrents (`ui.confirm_delete`).
    pub confirm_delete: bool,
    /// Shade every other row of the lists (`ui.alternate_rows`; µTorrent's "Alternate list
    /// background color", on by default as there).
    pub alternate_rows: bool,
    /// The main window's title starts with the transfer speeds (`ui.title_speed`; µTorrent's
    /// "Show current speed in the title bar", off by default as there).
    pub title_speed: bool,
    /// Ask at start when Rookparcel does not open `.torrent` files and `magnet:` links
    /// (`ui.check_assoc`; µTorrent's "Check association on startup"). Off by default here.
    pub check_association: bool,
    /// Close / minimize to the tray (`ui.close_to_tray`, `ui.minimize_to_tray`).
    pub close_to_tray: bool,
    pub minimize_to_tray: bool,
    /// Tray balloon when a download completes (`ui.balloons`).
    pub balloons: bool,
    /// Bring the main window up when another program hands this one a torrent
    /// (`ui.activate_on_add`; µTorrent's "Activate the program window", on by default as there).
    pub activate_on_add: bool,
    /// Add torrents stopped instead of queued (`ui.add_stopped`).
    pub add_stopped: bool,
    /// Show the Add New Torrent dialog for `.torrent` files (`ui.show_add_dialog`; µTorrent's
    /// "Show a window that displays the files inside the torrent").
    pub show_add_dialog: bool,
    /// Show one review for explicitly grouped torrent files.
    pub show_batch_dialog: bool,
    /// Pick a new listen port at every start (`net.random_port`).
    pub random_port: bool,
    /// Peer exchange for every torrent (`bt.pex`); off sets `DISABLE_PEX` on each one.
    pub pex: bool,
    /// Connected peers per new torrent, 0 = no limit (`bt.max_peers`).
    pub max_peers_per_torrent: u32,
    /// Upload slots per new torrent, 0 = no limit (`bt.upload_slots`).
    pub upload_slots_per_torrent: u32,
    /// Queueing > Seeding Goal: "Minimum ratio (%)" (`queue.seed_ratio`, 150) and "Minimum
    /// seeding time (minutes)" (`queue.seed_time`, 0); 0 switches a target off.
    pub seed_ratio: u32,
    pub seed_minutes: u32,
    /// "Limit the upload rate to X kB/s [0: stop]" when the goal is reached
    /// (`queue.seed_limit`, `queue.seed_limit_kib`); off, the default goal does nothing.
    pub seed_limit_upload: bool,
    pub seed_limit_kib: u32,
    /// Load the IP filter at start and on Apply (`ipfilter.enable`).
    pub ip_filter: bool,
    /// The block list; empty = `ipfilter.dat` in the settings folder, like µTorrent
    /// (`ipfilter.path`).
    pub ip_filter_path: String,
    /// Take the block list from `ip_filter_url` instead of the file (`ipfilter.from_url`,
    /// `ipfilter.url`; D75, [`crate::ip_filter_list`]). Off by default; `ip_filter` stays the
    /// switch for both.
    pub ip_filter_from_url: bool,
    pub ip_filter_url: String,
    /// Show the country of each peer, from DB-IP's free database downloaded while this is on
    /// (`peers.resolve_country`, off by default; D82, [`crate::geoip`]).
    pub resolve_country: bool,
    /// Preferences > Scheduler (`sched.*`).
    pub schedule: Schedule,
    /// Preferences > General "User interface" language (`ui.language`): a code of
    /// [`crate::lang::LANGUAGES`], or empty for the system's. Used from the next start
    /// (`lang::init`).
    pub language: String,
    /// Preferences > UI Settings "Theme" (`ui.theme`, the Win32 client, D64): `system` (follow
    /// Windows, the default, stored as nothing), `light` or `dark`; the Web UI's theme ids.
    pub theme: String,
    /// Preferences > UI Settings "Icons" (`ui.icon_pack`, D91): the ID of the icon pack in
    /// use, empty for the built-in icons ([`crate::icon_pack`]).
    pub icon_pack: String,
    /// Preferences > General > Privacy: "Check for updates automatically" (`update.check`, on
    /// by default as in µTorrent) and "Update to beta versions" (`update.beta`), see
    /// [`crate::update`].
    pub check_updates: bool,
    pub update_beta: bool,
    /// Preferences > Advanced > Trackers (D66, [`crate::tracker_list`]): add the typed list
    /// to new downloads (`trackers.append`, `trackers.list`; the list as the page shows it, a
    /// tracker per line and a blank line between tiers) and the list at an `https://` address
    /// (`trackers.from_url`, `trackers.url`). Both off by default.
    pub trackers_append: bool,
    pub trackers_list: String,
    pub trackers_from_url: bool,
    pub trackers_url: String,
    /// Preferences > Advanced > Run Program (D67, `rookparcel_core::run_program`): the
    /// command lines started when a torrent is added and when one finishes downloading
    /// (`run.added_enabled`, `run.added`, `run.finished_enabled`, `run.finished`). Both off
    /// by default. They run in the program that owns the engine, never in a remote window.
    pub run_added_on: bool,
    pub run_added: String,
    pub run_finished_on: bool,
    pub run_finished: String,
    /// Preferences > UI Settings > When Adding Torrents: files whose names match the list start
    /// unchecked (`files.exclude`, `files.exclude_names`; D74, [`crate::exclude`]). Off and
    /// empty by default.
    pub exclude_names: bool,
    pub exclude_list: String,
    /// Preferences > UI Settings > When Adding Torrents: the fake download check
    /// (`files.fake_check`; D93, [`crate::fake_check`]). On by default.
    pub fake_check: bool,
    /// Preferences > UI Settings > When Adding Torrents: the Add New Torrent window starts with
    /// its folders collapsed (`files.add_collapsed`; issue #22). Off by default.
    pub add_collapsed: bool,
}

impl GuiOptions {
    pub fn load(prefs: &Prefs, default_download_dir: &str) -> GuiOptions {
        let u32_of = |k: &str| prefs.get_i32(k).unwrap_or(0).max(0) as u32;
        GuiOptions {
            download_dir: prefs
                .get("dir.download")
                .filter(|d| !d.trim().is_empty())
                .unwrap_or(default_download_dir)
                .to_owned(),
            move_completed: prefs.get_bool("dir.move_completed", false),
            completed_dir: prefs.get("dir.completed").unwrap_or_default().to_owned(),
            move_only_default: prefs.get_bool("dir.move_only_default", true),
            move_add_label: prefs.get_bool("dir.move_add_label", false),
            torrent_folders: TorrentFolders::load(prefs),
            confirm_delete: prefs.get_bool("ui.confirm_delete", true),
            alternate_rows: prefs.get_bool("ui.alternate_rows", true),
            title_speed: prefs.get_bool("ui.title_speed", false),
            check_association: prefs.get_bool("ui.check_assoc", false),
            close_to_tray: prefs.get_bool("ui.close_to_tray", true),
            minimize_to_tray: prefs.get_bool("ui.minimize_to_tray", false),
            balloons: prefs.get_bool("ui.balloons", true),
            activate_on_add: prefs.get_bool("ui.activate_on_add", true),
            add_stopped: prefs.get_bool("ui.add_stopped", false),
            show_batch_dialog: prefs
                .get_bool("ui.show_batch_dialog", prefs.get_bool("ui.show_add_dialog", true)),
            show_add_dialog: prefs.get_bool("ui.show_add_dialog", true),
            random_port: prefs.get_bool("net.random_port", false),
            pex: prefs.get_bool("bt.pex", true),
            max_peers_per_torrent: u32_of("bt.max_peers"),
            upload_slots_per_torrent: u32_of("bt.upload_slots"),
            seed_ratio: prefs
                .get_i32("queue.seed_ratio")
                .map_or(SeedGoal::default().ratio_pct, |v| v.max(0) as u32),
            seed_minutes: u32_of("queue.seed_time"),
            seed_limit_upload: prefs.get_bool("queue.seed_limit", false),
            seed_limit_kib: u32_of("queue.seed_limit_kib"),
            ip_filter: prefs.get_bool("ipfilter.enable", false),
            ip_filter_path: prefs.get("ipfilter.path").unwrap_or_default().to_owned(),
            ip_filter_from_url: prefs.get_bool("ipfilter.from_url", false),
            ip_filter_url: prefs.get("ipfilter.url").unwrap_or_default().trim().to_owned(),
            resolve_country: prefs.get_bool("peers.resolve_country", false),
            schedule: Schedule::load(prefs),
            language: prefs.get("ui.language").unwrap_or_default().trim().to_owned(),
            theme: prefs.get("ui.theme").unwrap_or_default().trim().to_owned(),
            icon_pack: prefs.get("ui.icon_pack").unwrap_or_default().trim().to_owned(),
            check_updates: prefs.get_bool("update.check", true),
            update_beta: prefs.get_bool("update.beta", false),
            trackers_append: prefs.get_bool("trackers.append", false),
            trackers_list: crate::tracker_list::from_stored(prefs.get("trackers.list").unwrap_or_default()),
            trackers_from_url: prefs.get_bool("trackers.from_url", false),
            trackers_url: prefs.get("trackers.url").unwrap_or_default().trim().to_owned(),
            run_added_on: prefs.get_bool("run.added_enabled", false),
            run_added: prefs.get("run.added").unwrap_or_default().trim().to_owned(),
            run_finished_on: prefs.get_bool("run.finished_enabled", false),
            run_finished: prefs.get("run.finished").unwrap_or_default().trim().to_owned(),
            exclude_names: prefs.get_bool("files.exclude", false),
            exclude_list: crate::exclude::to_stored(prefs.get("files.exclude_names").unwrap_or_default()),
            fake_check: prefs.get_bool("files.fake_check", true),
            add_collapsed: prefs.get_bool("files.add_collapsed", false),
        }
    }

    pub fn store(&self, prefs: &mut Prefs) {
        prefs.set("dir.download", &self.download_dir);
        prefs.set_bool("dir.move_completed", self.move_completed);
        if self.completed_dir.trim().is_empty() {
            prefs.remove("dir.completed");
        } else {
            prefs.set("dir.completed", self.completed_dir.trim());
        }
        prefs.set_bool("dir.move_only_default", self.move_only_default);
        prefs.set_bool("dir.move_add_label", self.move_add_label);
        self.torrent_folders.store(prefs);
        prefs.set_bool("ui.confirm_delete", self.confirm_delete);
        prefs.set_bool("ui.alternate_rows", self.alternate_rows);
        prefs.set_bool("ui.title_speed", self.title_speed);
        prefs.set_bool("ui.check_assoc", self.check_association);
        prefs.set_bool("ui.close_to_tray", self.close_to_tray);
        prefs.set_bool("ui.minimize_to_tray", self.minimize_to_tray);
        prefs.set_bool("ui.balloons", self.balloons);
        prefs.set_bool("ui.activate_on_add", self.activate_on_add);
        prefs.set_bool("ui.add_stopped", self.add_stopped);
        prefs.set_bool("ui.show_batch_dialog", self.show_batch_dialog);
        prefs.set_bool("ui.show_add_dialog", self.show_add_dialog);
        prefs.set_bool("net.random_port", self.random_port);
        prefs.set_bool("bt.pex", self.pex);
        prefs.set("bt.max_peers", self.max_peers_per_torrent);
        prefs.set("bt.upload_slots", self.upload_slots_per_torrent);
        prefs.set("queue.seed_ratio", self.seed_ratio);
        prefs.set("queue.seed_time", self.seed_minutes);
        prefs.set_bool("queue.seed_limit", self.seed_limit_upload);
        prefs.set("queue.seed_limit_kib", self.seed_limit_kib);
        prefs.set(crate::seeding::RULE_KEY, crate::seeding::RULE);
        prefs.set_bool("ipfilter.enable", self.ip_filter);
        if self.ip_filter_path.trim().is_empty() {
            prefs.remove("ipfilter.path");
        } else {
            prefs.set("ipfilter.path", self.ip_filter_path.trim());
        }
        self.schedule.store(prefs);
        if self.language.trim().is_empty() {
            prefs.remove("ui.language");
        } else {
            prefs.set("ui.language", self.language.trim());
        }
        match self.theme.trim() {
            "" | "system" => prefs.remove("ui.theme"),
            theme => prefs.set("ui.theme", theme),
        }
        match self.icon_pack.trim() {
            "" => prefs.remove("ui.icon_pack"),
            pack => prefs.set("ui.icon_pack", pack),
        }
        prefs.set_bool("update.check", self.check_updates);
        prefs.set_bool("update.beta", self.update_beta);
        prefs.set_bool("trackers.append", self.trackers_append);
        prefs.set_bool("trackers.from_url", self.trackers_from_url);
        prefs.set_bool("run.added_enabled", self.run_added_on);
        prefs.set_bool("run.finished_enabled", self.run_finished_on);
        prefs.set_bool("ipfilter.from_url", self.ip_filter_from_url);
        prefs.set_bool("peers.resolve_country", self.resolve_country);
        prefs.set_bool("files.exclude", self.exclude_names);
        prefs.set_bool("files.fake_check", self.fake_check);
        prefs.set_bool("files.add_collapsed", self.add_collapsed);
        for (key, value) in [
            ("trackers.list", crate::tracker_list::to_stored(&self.trackers_list)),
            ("trackers.url", self.trackers_url.trim().to_owned()),
            ("run.added", self.run_added.trim().to_owned()),
            ("run.finished", self.run_finished.trim().to_owned()),
            ("ipfilter.url", self.ip_filter_url.trim().to_owned()),
            ("files.exclude_names", crate::exclude::to_stored(&self.exclude_list)),
        ] {
            if value.is_empty() {
                prefs.remove(key);
            } else {
                prefs.set(key, value);
            }
        }
    }

    /// The Run Program command lines in force, (added, finished): empty for one that is
    /// switched off. For `rookparcel_core::run_program::RunProgram::new` / `set`.
    pub fn run_commands(&self) -> (&str, &str) {
        (
            if self.run_added_on { self.run_added.trim() } else { "" },
            if self.run_finished_on { self.run_finished.trim() } else { "" },
        )
    }

    /// The block list to load: the configured path, or `ipfilter.dat` in `settings_dir`.
    pub fn ip_filter_file(&self, settings_dir: &Path) -> PathBuf {
        match self.ip_filter_path.trim() {
            "" => settings_dir.join("ipfilter.dat"),
            p => PathBuf::from(p),
        }
    }

    /// "Move completed downloads" as the alert-loop helper, or `None` when it is off (or has no
    /// folder).
    pub fn move_completed(&self) -> Option<MoveCompleted> {
        let dir = self.completed_dir.trim();
        if !self.move_completed || dir.is_empty() {
            return None;
        }
        let mut m = MoveCompleted::new(dir);
        m.only_from = self.move_only_default.then(|| self.download_dir.clone());
        m.append_label = self.move_add_label;
        Some(m)
    }

    /// Points a running [`MoveCompleted`] at these options, keeping the save paths it has
    /// learned (a new one would move the next finished torrent before knowing where it is).
    pub fn update_move_completed(&self, current: &mut Option<MoveCompleted>) {
        match (current.as_mut(), self.move_completed()) {
            (Some(m), Some(new)) => {
                m.dir = new.dir;
                m.only_from = new.only_from;
                m.append_label = new.append_label;
            }
            (_, new) => *current = new,
        }
    }

    /// Preferences > Queueing's seeding goal, for [`SeedingGoal::check`].
    pub fn seeding_goal(&self) -> SeedingGoal {
        SeedingGoal {
            goal: SeedGoal { ratio_pct: self.seed_ratio, minutes: self.seed_minutes },
            limit_upload: self.seed_limit_upload,
            limit_kib: self.seed_limit_kib,
        }
    }

    /// What the Properties dialog falls back to when a torrent has no setting of its own.
    pub fn property_defaults(&self) -> Defaults {
        Defaults { upload_slots: self.upload_slots_per_torrent, seed_goal: self.seeding_goal().goal }
    }

    /// Applies the per-torrent defaults to a torrent being added.
    pub fn apply_to_new(&self, p: &mut AddTorrentParams) {
        if self.add_stopped {
            // µTorrent's Stop: paused and outside the queue
            p.flags = p.flags & !TorrentFlags::AUTO_MANAGED | TorrentFlags::PAUSED;
        }
        if !self.pex {
            p.flags |= TorrentFlags::DISABLE_PEX;
        }
        p.max_connections = (self.max_peers_per_torrent > 0).then_some(self.max_peers_per_torrent);
        p.max_uploads = (self.upload_slots_per_torrent > 0).then_some(self.upload_slots_per_torrent);
    }
}

/// Everything the dialog edits.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub settings: Settings,
    pub gui: GuiOptions,
    /// Preferences > General's desktop integration as the system has it: read and written by
    /// the GUI in the system's own places, never stored in the preferences ([`Options::load`]
    /// leaves it off).
    pub integration: Integration,
}

impl Options {
    pub fn load(prefs: &Prefs, default_download_dir: &str) -> Options {
        Options {
            settings: settings::load(prefs),
            gui: GuiOptions::load(prefs, default_download_dir),
            integration: Integration::default(),
        }
    }

    pub fn store(&self, prefs: &mut Prefs) {
        settings::store(prefs, &self.settings);
        self.gui.store(prefs);
    }
}

/// A listen port for "Random port", "Randomize port each start" and a new profile (D42):
/// 10000..=60000, below the systems' ephemeral range (49152 up on Windows and macOS, 32768 up on
/// Linux reaches lower, a known overlap), from the OS-seeded hasher (no RNG dependency).
pub fn random_port() -> u16 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos(),
    );
    10_000 + (h.finish() % 50_001) as u16
}

#[cfg(test)]
mod tests {
    use rookparcel_core::TorrentSource;

    use super::*;

    #[test]
    fn defaults_and_round_trip() {
        let mut prefs = Prefs::default();
        let o = Options::load(&prefs, r"C:\Downloads");
        assert_eq!(o.settings, Settings::default());
        assert_eq!(o.gui.download_dir, r"C:\Downloads");
        assert!(o.gui.confirm_delete && o.gui.close_to_tray && !o.gui.minimize_to_tray && o.gui.pex);
        assert!(!o.gui.ip_filter && o.gui.show_add_dialog && o.gui.activate_on_add);
        assert!(o.gui.check_updates && !o.gui.update_beta);
        assert_eq!(o.gui.seeding_goal(), SeedingGoal::default(), "150 %, no time, not in force");
        assert_eq!(o.gui.property_defaults(), Defaults { upload_slots: 0, seed_goal: SeedGoal::default() });
        assert!(!o.gui.move_completed && o.gui.move_only_default && o.gui.completed_dir.is_empty());
        assert!(!o.gui.move_add_label, "off by default, as in µTorrent");
        assert!(o.gui.move_completed().is_none());
        assert_eq!(o.gui.ip_filter_file(Path::new("S")), Path::new("S").join("ipfilter.dat"));

        let mut changed = o.clone();
        changed.settings.connections_limit = 77;
        changed.settings.enable_lsd = false;
        changed.gui = GuiOptions {
            download_dir: r"D:\in".into(),
            move_completed: true,
            completed_dir: r"D:\done".into(),
            move_only_default: false,
            move_add_label: true,
            torrent_folders: TorrentFolders {
                store: true,
                store_dir: r"D:\torrents".into(),
                autoload: true,
                autoload_dir: r"D:\watch".into(),
                ..Default::default()
            },
            confirm_delete: false,
            alternate_rows: false,
            title_speed: true,
            check_association: true,
            close_to_tray: false,
            minimize_to_tray: true,
            balloons: false,
            activate_on_add: false,
            add_stopped: true,
            show_add_dialog: false,
            show_batch_dialog: true,
            random_port: true,
            pex: false,
            max_peers_per_torrent: 50,
            upload_slots_per_torrent: 4,
            seed_ratio: 0,
            seed_minutes: 90,
            seed_limit_upload: true,
            seed_limit_kib: 20,
            ip_filter: true,
            ip_filter_path: r"E:\lists\level1.p2p".into(),
            schedule: crate::scheduler::Schedule { enabled: true, limited_up_kib: 25, ..Default::default() },
            language: "en".into(),
            theme: "dark".into(),
            icon_pack: "bold-1-2".into(),
            check_updates: false,
            update_beta: true,
            trackers_append: true,
            trackers_list:
                "udp://a.example:6969/announce\nhttp://b.example/announce\n\nhttps://c.example/announce"
                    .into(),
            trackers_from_url: true,
            trackers_url: "https://lists.example/trackers.txt".into(),
            run_added_on: true,
            run_added: r#""C:\Program Files\Tools\added.exe" "%N" %I"#.into(),
            run_finished_on: false,
            run_finished: "/usr/local/bin/done.sh --path=%F".into(),
            ip_filter_from_url: true,
            ip_filter_url: "https://lists.example/level1.gz".into(),
            resolve_country: true,
            exclude_names: true,
            exclude_list: "*.lnk; Thumbs.db; *sample*".into(),
            fake_check: false,
            add_collapsed: true,
        };
        assert_eq!(changed.gui.run_commands(), (r#""C:\Program Files\Tools\added.exe" "%N" %I"#, ""));
        changed.store(&mut prefs);
        let text = prefs.to_text();
        let mut reread = Prefs::default();
        for line in text.lines().filter(|l| !l.starts_with('#')) {
            let (k, v) = line.split_once('=').unwrap();
            reread.set(k, v);
        }
        assert_eq!(Options::load(&reread, "unused"), changed);
        let goal = changed.gui.seeding_goal();
        assert_eq!(goal.goal, SeedGoal { ratio_pct: 0, minutes: 90 });
        assert_eq!(goal.action(), crate::seeding::GoalAction::LimitUpload(20 * 1024));
        assert_eq!(changed.gui.ip_filter_file(Path::new("S")), Path::new(r"E:\lists\level1.p2p"));

        changed.gui.ip_filter_path = "  ".into();
        changed.store(&mut prefs);
        assert_eq!(prefs.get("ipfilter.path"), None);
        assert_eq!(prefs.get("files.exclude_names"), Some("*.lnk; Thumbs.db; *sample*"));

        // the two texts are absent while empty; the list is stored tidy
        changed.gui.ip_filter_url = " ".into();
        changed.gui.exclude_list = "a.txt|b.txt\n".into();
        changed.store(&mut prefs);
        assert_eq!(
            (prefs.get("ipfilter.url"), prefs.get("files.exclude_names")),
            (None, Some("a.txt; b.txt"))
        );
        changed.gui.exclude_list = " ;\n".into();
        changed.store(&mut prefs);
        assert_eq!(prefs.get("files.exclude_names"), None);
        assert!(!o.gui.exclude_names && !o.gui.ip_filter_from_url, "off by default");
    }

    #[test]
    fn move_completed_follows_the_options() {
        let mut g = GuiOptions::load(&Prefs::default(), r"C:\in");
        g.move_completed = true;
        assert!(g.move_completed().is_none(), "no folder, nothing to move to");
        g.completed_dir = r" D:\done ".into();
        let m = g.move_completed().unwrap();
        assert_eq!(m.dir, r"D:\done");
        assert_eq!(m.only_from.as_deref(), Some(r"C:\in"));
        assert!(!m.append_label);
        g.move_only_default = false;
        assert_eq!(g.move_completed().unwrap().only_from, None);
        g.move_add_label = true;
        assert!(g.move_completed().unwrap().append_label);

        let mut current = Some(m);
        g.completed_dir = r"E:\finished".into();
        g.update_move_completed(&mut current);
        let m = current.as_ref().unwrap();
        assert_eq!((m.dir.as_str(), m.only_from.as_deref()), (r"E:\finished", None));
        assert!(m.append_label, "carried to the running mover");
        g.move_add_label = false;
        g.update_move_completed(&mut current);
        assert!(!current.as_ref().unwrap().append_label);
        g.move_add_label = true;
        g.move_completed = false;
        g.update_move_completed(&mut current);
        assert!(current.is_none());
        g.move_completed = true;
        g.update_move_completed(&mut current);
        assert!(current.is_some());

        let mut prefs = Prefs::default();
        g.store(&mut prefs);
        assert!(prefs.to_text().contains("dir.completed=E:\\finished\n"));
        assert!(prefs.to_text().contains("dir.move_only_default=0\n"));
        assert!(prefs.to_text().contains("dir.move_add_label=1\n"));
        assert!(GuiOptions::load(&prefs, "x").move_add_label);
        g.completed_dir = String::new();
        g.store(&mut prefs);
        assert_eq!(prefs.get("dir.completed"), None);
    }

    #[test]
    fn new_torrent_defaults() {
        let mut g = GuiOptions::load(&Prefs::default(), "x");
        let mut p = AddTorrentParams::new(TorrentSource::Magnet(String::new()), "x");
        p.flags = TorrentFlags::DEFAULT;
        g.apply_to_new(&mut p);
        assert_eq!(p.flags, TorrentFlags::DEFAULT);
        assert_eq!((p.max_connections, p.max_uploads), (None, None));

        g.add_stopped = true;
        g.pex = false;
        g.max_peers_per_torrent = 50;
        g.upload_slots_per_torrent = 4;
        g.apply_to_new(&mut p);
        assert!(p.flags.contains(TorrentFlags::PAUSED | TorrentFlags::DISABLE_PEX));
        assert!(!p.flags.contains(TorrentFlags::AUTO_MANAGED));
        assert!(p.flags.contains(TorrentFlags::APPLY_IP_FILTER));
        assert_eq!((p.max_connections, p.max_uploads), (Some(50), Some(4)));
    }

    #[test]
    fn random_ports_are_in_range() {
        for _ in 0..100 {
            assert!((10_000..=60_000).contains(&random_port()));
        }
    }
}
