//! The torrent commands, the selection and Preferences (GTK `torrent_action`, `set_label`,
//! `set_limit`, `toggle_super_seeding`, `set_download_location`, `set_paused`, `remove`,
//! `menu_state`, `super_seed_state`, `selection_changed`, the Files tab's actions,
//! `show_properties`' logic, `apply_options`, `load_ip_filter`), and the download order, Copy
//! Magnet Link and Export .torrent (D72, D73), and the Tags commands (D76, on [`crate::tags`]).

use std::path::{Path, PathBuf};
use std::time::Duration;

use rookparcel_core::{
    DownloadPriority, IpFilter, MoveFlags, QueueMove, RemoveFlags, TorrentFlags, TorrentId, same_dir,
};

use super::{Core, Events};
use crate::actions;
use crate::auto_shutdown::Action;
use crate::detail::Tab;
use crate::export::ExportTarget;
use crate::model::Filter;
use crate::options::{GuiOptions, Options};
use crate::properties::{Changes, Properties, TorrentProps};
use crate::tags::{self, TagError, TagState};
use crate::tr;

/// A torrent command of the toolbar, the Torrent menu and the context menu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TorrentAction {
    Start,
    ForceStart,
    Pause,
    Stop,
    QueueUp,
    QueueDown,
    QueueTop,
    QueueBottom,
    /// Force Re-check.
    Recheck,
    /// Update Tracker.
    Reannounce,
}

/// The torrent menu's state for a selection: its texts, check marks and greying.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuState {
    /// The labels in use (Label ▸'s items).
    pub labels: Vec<String>,
    /// The label every torrent has (`Some("")`: none of them has one), checked in Label ▸;
    /// `None` while they differ.
    pub label: Option<String>,
    /// Remove Label is enabled (some torrent has a label).
    pub can_remove_label: bool,
    /// One finished torrent: "Open Containing Folder" names its own folder
    /// (`MenuOpenFolder`, else `MenuOpenFolderMany`).
    pub single_done: bool,
    /// Open Containing Folder is enabled (not in a remote window: the server's folders are not
    /// on this computer).
    pub can_open_folder: bool,
    /// The first torrent's limits in kB/s, as Bandwidth ▸'s items ([`actions::LIMITS`]) check
    /// them; `u32::MAX` when the limit is not a whole number of kB/s (no item is checked).
    pub download_kib: u32,
    pub upload_kib: u32,
    /// Set Download Location is enabled (no torrent is moving its files).
    pub can_set_location: bool,
    /// Initial Seeding is enabled (every torrent is a seed) and checked (every one has it).
    pub can_super_seed: bool,
    pub super_seeding: bool,
    /// Advanced > Download in Sequential Order and Download First and Last Pieces First are
    /// enabled (some torrent is not finished); each is checked when every torrent has it.
    pub can_sequential: bool,
    pub sequential: bool,
    pub first_last: bool,
    /// Export .torrent is enabled (some torrent has its metadata).
    pub can_export: bool,
    /// Advanced > When This Download Completes is enabled (one torrent, unfinished or chosen
    /// there), and what is chosen for it (`None`: Disabled) (D116).
    pub can_shutdown: bool,
    pub shutdown: Option<Action>,
}

impl Core {
    /// The selection changed: the detail tabs show its first torrent. True when that changed.
    pub fn select(&mut self, ids: &[TorrentId]) -> bool {
        let id = ids.first().copied();
        let changed = self.detail.id != id;
        self.detail.select(id);
        if changed {
            self.files_requested = None;
            self.request_detail();
            self.ev.detail = true;
        }
        changed
    }

    /// The detail tab on screen changed: it is asked for what it shows.
    pub fn show_tab(&mut self, tab: Tab) {
        self.tab = tab;
        self.request_detail();
        self.ev.detail = true;
    }

    /// The sidebar picked a category, label or tag: the list shows those torrents (not feed
    /// items).
    pub fn show_torrents(&mut self, filter: Filter) {
        self.list.set_filter(filter);
        self.show_feed(None);
    }

    /// The search box's name filter.
    pub fn set_search(&mut self, text: &str) {
        self.list.set_search(text);
    }

    /// Whether the torrent has finished (a double click opens its folder then, else
    /// Properties).
    pub fn is_finished(&self, id: TorrentId) -> bool {
        self.list.get(id).is_some_and(|st| st.is_finished)
    }

    /// Runs `a` on the torrents `ids` (Start All / Stop All: on [`Core::ids`]).
    pub fn torrent_action(&mut self, a: TorrentAction, ids: &[TorrentId]) {
        // moving several up or to the top keeps their order: the first one goes last
        let mut ids: Vec<TorrentId> = if matches!(a, TorrentAction::QueueUp | TorrentAction::QueueTop) {
            ids.iter().rev().copied().collect()
        } else {
            ids.to_vec()
        };
        // Start on a torrent the fake download check holds opens its reasons instead (one), or
        // leaves it held (several, D93)
        if matches!(a, TorrentAction::Start | TorrentAction::ForceStart) {
            if let [one] = ids[..] {
                if self.checks.is_held(one) {
                    self.ev.review = Some(one);
                    return;
                }
            }
            ids.retain(|&id| !self.checks.is_held(id));
        }
        for id in ids {
            let t = self.handle.torrent(id);
            match a {
                TorrentAction::Start => {
                    actions::start(&t);
                    self.set_paused(id, false);
                }
                TorrentAction::ForceStart => {
                    actions::force_start(&t);
                    self.set_paused(id, false);
                }
                TorrentAction::Pause => {
                    actions::stop(&t);
                    self.set_paused(id, true);
                }
                TorrentAction::Stop => {
                    actions::stop(&t);
                    self.set_paused(id, false);
                }
                TorrentAction::QueueUp => t.queue_position(QueueMove::Up),
                TorrentAction::QueueDown => t.queue_position(QueueMove::Down),
                TorrentAction::QueueTop => t.queue_position(QueueMove::Top),
                TorrentAction::QueueBottom => t.queue_position(QueueMove::Bottom),
                TorrentAction::Recheck => {
                    // a held torrent is not started (D93): its check runs once the review lets it go
                    let stopped = self.list.get(id).is_some_and(|s| s.flags.contains(TorrentFlags::PAUSED));
                    actions::recheck(&t, stopped && !self.checks.is_held(id));
                    if stopped {
                        self.set_paused(id, false);
                    }
                }
                TorrentAction::Reannounce => t.force_reannounce(),
            }
        }
        self.handle.post_torrent_updates();
    }

    // ---- the fake download check (D93) ----------------------------------------------------

    /// Why Suspicious? for one held or marked torrent (the menu item shows while this is
    /// `Some`; a held torrent's Start asks for it through [`Events::review`]).
    pub fn review(&self, id: TorrentId) -> Option<crate::fake_hold::Review> {
        self.checks.review(id, self.list.get(id).map_or("", |st| st.name.as_str()))
    }

    /// The Files tab's mark of the shown torrent's file `file` (its index in the torrent): the
    /// fake download check's reasons naming it (D93, [`crate::fake_hold::file_mark`]).
    pub fn file_mark(&self, file: usize) -> Option<(crate::fake_check::Level, String)> {
        self.checks.file_mark(self.detail.id?, file)
    }

    /// Why Suspicious?'s answer (Download Anyway after its question,
    /// [`crate::fake_hold::Review::confirm_anyway`]). Remove keeps the files: nothing of a held
    /// torrent was downloaded, and a marked one's are the user's to judge.
    pub fn choose(&mut self, id: TorrentId, choice: crate::fake_hold::Choice) {
        use crate::fake_hold::Choice;
        match choice {
            Choice::Remove => self.remove(&[id], false),
            Choice::Close => return,
            _ => {
                let seed_only = self.scheduler.mode() == crate::scheduler::Mode::SeedOnly;
                if self.checks.choose(id, choice, &self.handle, seed_only) && choice != Choice::Clear {
                    self.set_paused(id, false);
                }
            }
        }
        let level = self.checks.level(id);
        self.list.set_fake_mark(id, level);
        if self.checks.save(&mut self.prefs) {
            self.save_prefs();
        }
        self.ev.rows = true;
        self.ev.sidebar = true;
        self.ev.detail |= self.detail.id == Some(id);
        self.handle.post_torrent_updates();
    }

    /// The General tab's "Suspicious:" line for a held or marked torrent: its reasons, short.
    pub fn suspicious(&self, id: TorrentId) -> Option<String> {
        self.checks.verdict(id).map(|v| v.summary())
    }

    /// µTorrent's Pause mark (a stopped torrent shown as Paused), kept in the preferences.
    fn set_paused(&mut self, id: TorrentId, paused: bool) {
        self.list.set_user_paused(id, paused);
        if let Some(st) = self.list.get(id) {
            let key = format!("torrent.{}.paused", st.info_hashes.key_hex());
            if paused {
                self.prefs.set_bool(&key, true);
            } else {
                self.prefs.remove(&key);
            }
        }
    }

    /// Remove's question for `ids` (message, detail), or `None` when Preferences say not to
    /// ask ("Confirm when deleting torrents" off and the data is kept).
    pub fn remove_question(&self, ids: &[TorrentId], with_data: bool) -> Option<(String, String)> {
        if !(self.gui_options().confirm_delete || with_data) {
            return None;
        }
        let names: Vec<String> =
            ids.iter().filter_map(|id| self.list.get(*id).map(|s| s.name.clone())).collect();
        let message = match (names.as_slice(), with_data) {
            ([name], false) => tr!(AskRemove, name),
            ([name], true) => tr!(AskRemoveData, name),
            (_, false) => tr!(AskRemoveMany, count = names.len()),
            (_, true) => tr!(AskRemoveDataMany, count = names.len()),
        };
        let detail = if with_data { tr!(RemoveDeletesDataTrash) } else { tr!(RemoveKeepsData) };
        Some((message, detail.to_owned()))
    }

    /// Removes `ids` (after [`Core::remove_question`]'s answer), with their data or not; the
    /// part file goes either way.
    pub fn remove(&mut self, ids: &[TorrentId], with_data: bool) {
        let flags = if with_data {
            RemoveFlags::DELETE_FILES | RemoveFlags::DELETE_PARTFILE
        } else {
            RemoveFlags::DELETE_PARTFILE
        };
        for &id in ids {
            self.handle.remove_torrent(id, flags);
        }
    }

    /// Label ▸: gives `ids` the label (empty: Remove Label), kept in the preferences.
    pub fn set_label(&mut self, ids: &[TorrentId], label: &str) {
        for &id in ids {
            self.list.set_label(id, label);
            if let Some(st) = self.list.get(id) {
                let key = format!("torrent.{}.label", st.info_hashes.key_hex());
                if label.is_empty() {
                    self.prefs.remove(&key);
                } else {
                    self.prefs.set(&key, label);
                }
            }
        }
        self.save_prefs();
    }

    // ---- tags (D76) -------------------------------------------------------------------------

    /// Gives `ids` the tag `name` (made known when new), kept in the preferences. `Err` (its
    /// [`TagError::text`] to show) for an invalid name, or a new one with
    /// [`tags::MAX_TAGS`] known.
    pub fn add_tag(&mut self, ids: &[TorrentId], name: &str) -> Result<(), TagError> {
        let r = tags::add(&mut self.list, &mut self.prefs, ids, name);
        self.save_prefs();
        r
    }

    /// Takes the tag `name` off `ids` (it stays known).
    pub fn remove_tag(&mut self, ids: &[TorrentId], name: &str) {
        tags::remove(&mut self.list, &mut self.prefs, ids, name);
        self.save_prefs();
    }

    /// A tag's item in Tags ▸: on for all unless every torrent of `ids` has it, then off.
    pub fn toggle_tag(&mut self, ids: &[TorrentId], name: &str) {
        tags::toggle(&mut self.list, &mut self.prefs, ids, name);
        self.save_prefs();
    }

    /// Tags ▸ > Remove All Tags: `ids` lose every tag (the tags stay known).
    pub fn clear_tags(&mut self, ids: &[TorrentId]) {
        tags::clear(&mut self.list, &mut self.prefs, ids);
        self.save_prefs();
    }

    /// New Tag: makes `name` known; with a selection (Tags ▸ > New Tag...) `ids` get it too,
    /// from the sidebar none do. Its normalized name, or the error to show.
    pub fn create_tag(&mut self, ids: &[TorrentId], name: &str) -> Result<String, TagError> {
        let tag = tags::create(&mut self.list, &mut self.prefs, name)?;
        if !ids.is_empty() {
            tags::add(&mut self.list, &mut self.prefs, ids, &tag)?;
        }
        self.save_prefs();
        Ok(tag)
    }

    /// Delete Tag (the sidebar): `name` is no longer known and every torrent loses it; a list
    /// showing that tag shows all torrents again. False when it was not known.
    pub fn delete_tag(&mut self, name: &str) -> bool {
        let deleted = tags::delete(&mut self.list, &mut self.prefs, name);
        if deleted {
            self.save_prefs();
        }
        deleted
    }

    /// Bandwidth Allocation: the download or upload limit of `ids`, bytes per second (0: none).
    pub fn set_limit(&mut self, ids: &[TorrentId], download: bool, bytes: u32) {
        for &id in ids {
            let t = self.handle.torrent(id);
            if download {
                t.set_download_limit(bytes);
            } else {
                t.set_upload_limit(bytes);
            }
        }
        self.handle.post_torrent_updates();
    }

    /// Advanced > Initial Seeding: on for all unless every torrent has it, as in µTorrent.
    pub fn toggle_super_seeding(&mut self, ids: &[TorrentId]) {
        let (_, on) = self.super_seed_state(ids);
        for &id in ids {
            let t = self.handle.torrent(id);
            if on {
                t.unset_flags(TorrentFlags::SUPER_SEEDING);
            } else {
                t.set_flags(TorrentFlags::SUPER_SEEDING);
            }
        }
        self.handle.post_torrent_updates();
    }

    /// Advanced > Download in Sequential Order: on for all unless every torrent has it.
    pub fn toggle_sequential(&mut self, ids: &[TorrentId]) {
        actions::toggle_flag(&self.handle, &self.list, ids, TorrentFlags::SEQUENTIAL_DOWNLOAD);
    }

    /// Advanced > Download First and Last Pieces First: on for all unless every torrent has it.
    pub fn toggle_first_last(&mut self, ids: &[TorrentId]) {
        actions::toggle_flag(&self.handle, &self.list, ids, TorrentFlags::FIRST_LAST_PIECES);
    }

    /// Copy Magnet Link: the magnet links of `ids`, one per line, in their order (waiting up to
    /// 2 s for their tracker lists). The GUI puts the text on the clipboard.
    pub fn copy_magnets(&mut self, ids: &[TorrentId]) -> String {
        crate::export::magnet_links(&self.handle, &self.list, ids, &mut self.alerts, Duration::from_secs(2))
    }

    /// Export .torrent: asks the engine for the `.torrent` files of `ids`, written to `target`
    /// when they come (the Logger tells; a failed export to a chosen file is also an error to
    /// show). One torrent goes to the file a Save As dialog chose, several into a folder.
    pub fn export_torrents(&mut self, ids: &[TorrentId], target: ExportTarget) {
        let torrents: Vec<(TorrentId, String)> =
            ids.iter().filter_map(|&id| Some((id, self.list.get(id)?.name.clone()))).collect();
        self.exports.request(&self.handle, &torrents, &target);
    }

    /// (every torrent is a seed, every torrent is super seeding).
    fn super_seed_state(&self, ids: &[TorrentId]) -> (bool, bool) {
        let all = |f: &dyn Fn(&rookparcel_core::TorrentStatus) -> bool| {
            ids.iter().all(|&id| self.list.get(id).is_some_and(f))
        };
        (all(&|s| s.is_seeding), all(&|s| s.super_seeding))
    }

    /// Set Download Location's starting folder: the first torrent's save path. (A remote
    /// window asks for a folder on the server by text, `WebSetLocation`.)
    pub fn download_location_start(&self, ids: &[TorrentId]) -> Option<String> {
        self.list.get(*ids.first()?).map(|st| st.save_path.clone())
    }

    /// Advanced > Set Download Location: the files of `ids` move to `dir` (µTorrent 2.2.1
    /// moves them; files already there are replaced, libtorrent's default).
    pub fn set_download_location(&mut self, ids: &[TorrentId], dir: &str) {
        if dir.is_empty() {
            return;
        }
        for &id in ids {
            let Some(st) = self.list.get(id) else { continue };
            if same_dir(&st.save_path, dir) {
                continue;
            }
            let name = st.name.clone();
            self.handle.torrent(id).move_storage(dir.to_owned(), MoveFlags::AlwaysReplaceFiles);
            self.log(tr!(LogMovingTo, name, dir));
        }
        self.handle.post_torrent_updates();
    }

    /// The torrent menu for `ids`: the label in common, the first torrent's limits, Initial
    /// Seeding for seeds only. `None` for an empty selection.
    pub fn menu_state(&self, ids: &[TorrentId]) -> Option<MenuState> {
        let first = *ids.first()?;
        let label = self.list.extra(first).label;
        let label = ids.iter().all(|&id| self.list.extra(id).label == label).then(|| label.to_owned());
        let st = self.list.get(first);
        let kib = |b: u32| if b % 1024 == 0 { b / 1024 } else { u32::MAX };
        let (seeds, super_seeding) = self.super_seed_state(ids);
        let moving = ids.iter().any(|&id| self.list.get(id).is_some_and(|s| s.moving_storage));
        Some(MenuState {
            labels: self.labels(),
            can_remove_label: label.as_deref() != Some(""),
            label,
            single_done: ids.len() == 1 && st.is_some_and(|s| s.is_finished),
            can_open_folder: !self.is_remote(),
            download_kib: st.map_or(0, |s| kib(s.download_limit)),
            upload_kib: st.map_or(0, |s| kib(s.upload_limit)),
            can_set_location: !moving,
            can_super_seed: seeds,
            super_seeding,
            can_sequential: actions::any_unfinished(&self.list, ids),
            sequential: actions::all_flagged(&self.list, ids, TorrentFlags::SEQUENTIAL_DOWNLOAD),
            first_last: actions::all_flagged(&self.list, ids, TorrentFlags::FIRST_LAST_PIECES),
            can_export: actions::any_has_metadata(&self.list, ids),
            can_shutdown: {
                let selected: Vec<_> = ids.iter().filter_map(|&id| self.list.get(id)).collect();
                selected.len() == ids.len() && self.auto_shutdown.offered(&selected)
            },
            shutdown: self.auto_shutdown.action_for(first),
        })
    }

    /// Tags ▸'s item `i` for `ids` (D76): the state of the `i`-th known tag across them
    /// (checked when [`TagState::On`], a mixed mark or none for [`TagState::Mixed`]); `None`
    /// past the known tags. Only that tag is looked at: a menu validated item by item does not
    /// go over every tag for each (the tags are apart from [`Core::menu_state`] for that).
    pub fn tag_state(&self, ids: &[TorrentId], i: usize) -> Option<TagState> {
        let tag = self.list.tags().get(i)?;
        Some(tags::state(&self.list, ids, tag))
    }

    /// Tags ▸ > Remove All Tags is enabled for `ids`: some torrent of them has a tag (D76).
    pub fn can_clear_tags(&self, ids: &[TorrentId]) -> bool {
        tags::any_tagged(&self.list, ids)
    }

    /// What Open Containing Folder shows for the first of `ids`: its file or folder (the GUI
    /// reveals it), a single file under the name it has on disk now (`.!ut` while incomplete,
    /// D77: [`crate::detail::on_disk_path`]). `None` in a remote window.
    pub fn folder_of(&self, ids: &[TorrentId]) -> Option<PathBuf> {
        if self.is_remote() {
            return None;
        }
        let st = self.list.get(*ids.first()?)?;
        Some(crate::detail::on_disk_path(&PathBuf::from(&st.save_path).join(&st.name)))
    }

    /// The torrent the detail tabs show: its status and whether the user paused it (the
    /// General tab's texts, `detail::general`). `None` while nothing is selected.
    pub fn detail_torrent(&self) -> Option<(&rookparcel_core::TorrentStatus, bool)> {
        let id = self.detail.id?;
        Some((self.list.get(id)?, self.list.extra(id).user_paused))
    }

    // ---- the Files tab ----------------------------------------------------------------------

    /// The Files tab's quick filter (D50); true when the rows it lets through changed.
    pub fn set_file_filter(&mut self, text: &str) -> bool {
        let changed = self.detail.set_file_filter(text);
        self.ev.detail |= changed;
        changed
    }

    /// Shows the Files tab as the folder tree or the plain list (D62); true when it changed
    /// (the view reloads). The GUI keeps the choice in [`super::Layout::files_tree`].
    pub fn set_files_tree(&mut self, on: bool) -> bool {
        let changed = self.detail.set_files_tree(on);
        self.ev.detail |= changed;
        changed
    }

    /// The Files tab's Show Piece Bars (D84), kept in [`crate::detail::FILES_PIECE_BARS_KEY`];
    /// true when it changed (the view adds or removes the column). Turned on, the pieces are
    /// asked for at once.
    pub fn set_piece_bars(&mut self, on: bool) -> bool {
        let changed = self.detail.set_piece_bars(on);
        if changed {
            self.prefs.set_bool(crate::detail::FILES_PIECE_BARS_KEY, on);
            self.save_prefs();
            self.ev.detail = true;
            if on {
                self.request_detail();
            }
        }
        changed
    }

    /// The Peers tab's Show Port Column (issue #18), kept in [`crate::detail::PEERS_PORT_KEY`];
    /// true when it changed (the view shows or hides the column, `detail::peer_columns_shown`).
    /// Turned off while the tab was sorted by port, the engine's order comes back and the kept
    /// sort goes too.
    pub fn set_peer_port_column(&mut self, on: bool) -> bool {
        use crate::detail::{PEERS_PORT_KEY, PEERS_SORT_KEY, Tab, file_sort_pref};
        let changed = self.detail.set_peer_port_column(on);
        if changed {
            self.prefs.set_bool(PEERS_PORT_KEY, on);
            match file_sort_pref(self.detail.sort_of(Tab::Peers)) {
                Some(v) => self.prefs.set(PEERS_SORT_KEY, v),
                None => self.prefs.remove(PEERS_SORT_KEY),
            }
            self.save_prefs();
            self.ev.detail = true;
        }
        changed
    }

    /// The Peers tab's Show Peer Download Speed (issue #17, D96), kept in
    /// [`crate::detail::PEERS_DL_KEY`]; true when it changed (the view shows or hides the
    /// column). Turned off while the tab was sorted by it, the engine's order comes back and the
    /// kept sort goes too.
    pub fn set_peer_dl_column(&mut self, on: bool) -> bool {
        use crate::detail::{PEERS_DL_KEY, PEERS_SORT_KEY, Tab, file_sort_pref};
        let changed = self.detail.set_peer_dl_column(on);
        if changed {
            self.prefs.set_bool(PEERS_DL_KEY, on);
            match file_sort_pref(self.detail.sort_of(Tab::Peers)) {
                Some(v) => self.prefs.set(PEERS_SORT_KEY, v),
                None => self.prefs.remove(PEERS_SORT_KEY),
            }
            self.save_prefs();
            self.ev.detail = true;
        }
        changed
    }

    /// Shows or hides a column of a detail tab's table (issue #24; [`Detail::set_column_shown`]),
    /// kept in the tab's [`crate::detail::hidden_key`] list or, for the Peers tab's Port and
    /// Peer dl. columns and the Files tab's piece bars, their own switches. True when it
    /// changed (the view adds or removes the column). A sort by a column that goes is dropped
    /// with its kept key.
    pub fn set_column_shown(&mut self, tab: crate::detail::Tab, col: usize, on: bool) -> bool {
        use crate::detail::{FILE_PIECE_BAR_COLUMN, PEER_DL_COLUMN, PEER_PORT_COLUMN, Tab};
        match (tab, col) {
            (Tab::Peers, PEER_PORT_COLUMN) => return self.set_peer_port_column(on),
            (Tab::Peers, PEER_DL_COLUMN) => return self.set_peer_dl_column(on),
            (Tab::Files, FILE_PIECE_BAR_COLUMN) => return self.set_piece_bars(on),
            _ => {}
        }
        let sort_before = self.detail.sort_of(tab);
        if !self.detail.set_column_shown(tab, col, on) {
            return false;
        }
        if let Some(key) = crate::detail::hidden_key(tab) {
            match self.detail.hidden_pref(tab) {
                Some(v) => self.prefs.set(key, v),
                None => self.prefs.remove(key),
            }
        }
        let sort = self.detail.sort_of(tab);
        if sort != sort_before {
            if let Some(key) = crate::detail::sort_key(tab) {
                match crate::detail::file_sort_pref(sort) {
                    Some(v) => self.prefs.set(key, v),
                    None => self.prefs.remove(key),
                }
            }
        }
        self.save_prefs();
        self.ev.detail = true;
        true
    }

    /// The Files tab's sort (D78; `None`: the torrent's order); true when it changed (the rows
    /// moved). The GUI keeps it as [`crate::detail::FILES_SORT_KEY`].
    pub fn set_file_sort(&mut self, sort: Option<crate::detail::FileSort>) -> bool {
        let changed = self.detail.set_file_sort(sort);
        self.ev.detail |= changed;
        changed
    }

    /// A click on the header of Files tab column `col`: [`crate::detail::Detail::toggle_file_sort`]'s
    /// cycle (the column's natural direction, reversed, then the torrent's order). Returns the
    /// new sort.
    pub fn toggle_file_sort(&mut self, col: usize) -> Option<crate::detail::FileSort> {
        let before = self.detail.file_sort();
        let sort = self.detail.toggle_file_sort(col);
        self.ev.detail |= sort != before;
        sort
    }

    /// The sort of the Files, Trackers or Peers tab ([`crate::detail::Detail::set_sort_of`]);
    /// true when it changed. The GUI keeps it as [`crate::detail::sort_key`] names.
    pub fn set_sort_of(&mut self, tab: crate::detail::Tab, sort: Option<crate::detail::FileSort>) -> bool {
        let changed = self.detail.set_sort_of(tab, sort);
        self.ev.detail |= changed;
        changed
    }

    /// A click on the header of column `col` of the Files, Trackers or Peers tab
    /// ([`crate::detail::Detail::toggle_sort_of`]'s cycle). Returns the new sort.
    pub fn toggle_sort_of(&mut self, tab: crate::detail::Tab, col: usize) -> Option<crate::detail::FileSort> {
        let before = self.detail.sort_of(tab);
        let sort = self.detail.toggle_sort_of(tab, col);
        self.ev.detail |= sort != before;
        sort
    }

    /// The Files tab's row `row`: the torrent's save path and the file's path (Open, Open
    /// Containing Folder, Relocate). `None` in a remote window.
    pub fn file_path(&self, row: usize) -> Option<(PathBuf, PathBuf)> {
        if self.is_remote() {
            return None;
        }
        let st = self.list.get(self.detail.id?)?;
        Some((PathBuf::from(&st.save_path), self.detail.file_path(row, &st.save_path)?))
    }

    /// The Files tab's tree node `node` ([`crate::add::FileTree::children`]; a view that keeps
    /// its own expansion, as macOS's outline): the torrent's save path and the file's or
    /// folder's path (Open, Open Containing Folder, Relocate). `None` in a remote window, in
    /// the plain list and for a node the filter hides.
    pub fn file_node_path(&self, node: usize) -> Option<(PathBuf, PathBuf)> {
        if self.is_remote() {
            return None;
        }
        let st = self.list.get(self.detail.id?)?;
        let tree = self.detail.file_tree()?;
        tree.node(node)?;
        let path = crate::detail::file_path(&st.save_path, &tree.node_path(node))?;
        Some((PathBuf::from(&st.save_path), path))
    }

    /// The Files tab's priorities for `rows` (`None`: Prioritize by File Order, which takes
    /// the whole torrent while the filter hides some).
    pub fn set_file_priority(&mut self, rows: &[usize], prio: Option<DownloadPriority>) {
        let files = self.detail.file_indexes(rows);
        self.set_file_priority_files(&files, prio);
    }

    /// [`Core::set_file_priority`] of torrent files (indices into its file list): what a view
    /// keeping its own rows gives, as the files under its selected tree nodes
    /// ([`crate::add::FileTree::files_under_nodes`]). Prioritize by File Order (`None`) takes
    /// the whole torrent while the filter hides some, whatever `files` holds.
    pub fn set_file_priority_files(&mut self, files: &[u32], prio: Option<DownloadPriority>) {
        let Some(id) = self.detail.id else { return };
        let t = self.handle.torrent(id);
        let files: Vec<u32> = if prio.is_none() && self.detail.file_filter.is_on() {
            self.detail.all_files()
        } else {
            files.to_vec()
        };
        let set = match prio {
            Some(prio) => files.into_iter().map(|f| (f, prio)).collect(),
            None => crate::detail::by_file_order(&files),
        };
        for (f, prio) in set {
            t.set_file_priority(f, prio);
        }
        // read the list back to show the new priorities
        self.files_requested = None;
        self.request_detail();
    }

    /// Relocate for the Files tab's row `row`: the file moves to `to`, or, when it is not on
    /// disk, the torrent looks for it there.
    pub fn relocate_file(&mut self, row: usize, to: &Path) {
        if self.is_remote() {
            return;
        }
        let Some(file) = self.detail.file_index(row) else { return };
        let now = self.file_path(row).map(|(_, p)| p);
        self.relocate(file, now, to);
    }

    /// [`Core::relocate_file`] for tree node `node` ([`Core::file_node_path`]); nothing for a
    /// folder.
    pub fn relocate_file_node(&mut self, node: usize, to: &Path) {
        if self.is_remote() {
            return;
        }
        let Some(file) = self.detail.file_tree().and_then(|t| t.node(node)?.file) else { return };
        let now = self.file_node_path(node).map(|(_, p)| p);
        self.relocate(file as u32, now, to);
    }

    /// Moves torrent file `file` (now at `now`) to `to`, then reads the file list back.
    fn relocate(&mut self, file: u32, now: Option<PathBuf>, to: &Path) {
        let Some(id) = self.detail.id else { return };
        if now.is_some_and(|p| p == to) {
            return;
        }
        self.handle.torrent(id).rename_file(file, to.to_string_lossy().into_owned());
        self.files_requested = None;
        self.request_detail();
    }

    // ---- Properties -------------------------------------------------------------------------

    /// The Torrent Properties dialog's fields for `ids` (waiting up to 2 s for their tracker
    /// lists), and the torrents' names for its title. `None` when none is in the list.
    pub fn properties(&mut self, ids: &[TorrentId]) -> Option<(Vec<String>, Properties)> {
        let ids: Vec<TorrentId> = ids.iter().copied().filter(|&id| self.list.get(id).is_some()).collect();
        if ids.is_empty() {
            return None;
        }
        let trackers =
            crate::properties::fetch_trackers(&self.handle, &ids, &mut self.alerts, Duration::from_secs(2));
        let mut items = Vec::new();
        let mut names = Vec::new();
        for id in &ids {
            let Some(st) = self.list.get(*id) else { continue };
            let mut t = TorrentProps::new(st, trackers.get(id).map(Vec::as_slice), &self.prefs);
            t.private = self.handle.torrent(*id).metadata().is_some_and(|m| m.private);
            items.push(t);
            names.push(st.name.clone());
        }
        let defaults = self.gui_options().property_defaults();
        Some((names, Properties::load(&items, defaults)))
    }

    /// Properties' OK: what changed goes to each of `ids` and to the preferences.
    pub fn apply_properties(&mut self, ids: &[TorrentId], changes: &Changes) {
        if changes.is_empty() {
            return;
        }
        let defaults = self.gui_options().property_defaults();
        for &id in ids {
            let Some(st) = self.list.get(id) else { continue };
            let key = st.info_hashes.key_hex();
            changes.apply(&self.handle.torrent(id));
            changes.store(&mut self.prefs, &key, &defaults);
        }
        self.save_prefs();
        self.handle.post_torrent_updates();
        self.request_detail();
    }

    // ---- Preferences ------------------------------------------------------------------------

    /// Preferences' OK or Apply (D70): the user saw the settings and confirmed them. After
    /// [`Core::apply_options`], so the engine has the new settings and IP filter before a held
    /// start goes on; never the Setup Guide.
    pub fn confirm_settings(&mut self) {
        crate::guard::confirm(&mut self.prefs);
        self.save_prefs();
        self.handle.hold_transfers(false);
    }

    /// Stores `o` and hands it to the engine and the window, as GTK's OK and Apply do: the
    /// settings through the scheduler, the folders, seeding goal, update check and title, PEX
    /// on every torrent when it changed, the IP filter when it changed. (The GUI applies
    /// [`Options::integration`] itself.)
    pub fn apply_options(&mut self, o: &Options) -> Events {
        let old = self.options();
        self.listen.set_configured(crate::settings::listen_port(&o.settings));
        o.store(&mut self.prefs);
        self.save_prefs();
        if self.is_remote() && o.gui.language != old.gui.language {
            // one language for every window: it lives in the local client's settings
            let mut base = crate::prefs::Prefs::load(self.dirs.config.join("rookparcel.ini"));
            match o.gui.language.trim() {
                "" => base.remove("ui.language"),
                code => base.set("ui.language", code),
            }
            if let Err(e) = base.save() {
                self.log(tr!(LogPrefsNotSaved, error = e));
            }
        }
        self.save_path = o.gui.download_dir.clone();
        // the engine settings, as the scheduler's hour changes them
        self.schedule = o.gui.schedule.clone();
        self.run_scheduler(Some(o));
        o.gui.update_move_completed(&mut self.move_completed);
        self.seeding_goal = o.gui.seeding_goal();
        self.torrent_folders = o.gui.torrent_folders.clone();
        // (a remote window has none: its server keeps its own list)
        self.configure_trackers(&o.gui);
        // (nor a Run Program: its server starts its own)
        self.configure_run(&o.gui);
        let automatic = o.gui.check_updates && self.updates_here;
        self.updates.set_automatic(automatic, std::time::Instant::now());
        self.update_beta = o.gui.update_beta;
        // the title gains or loses the speeds now, not at the next second
        self.title_speed = o.gui.title_speed;
        self.ev.status = true;
        if o.gui.alternate_rows != old.gui.alternate_rows {
            self.ev.alternate_rows = Some(o.gui.alternate_rows);
        }
        if o.gui.pex != old.gui.pex {
            for id in self.list.ids() {
                let t = self.handle.torrent(id);
                if o.gui.pex {
                    t.unset_flags(TorrentFlags::DISABLE_PEX);
                } else {
                    t.set_flags(TorrentFlags::DISABLE_PEX);
                }
            }
        }
        // before the filter is loaded (D75; a copy kept of another address stays, unused)
        self.configure_ip_list(&o.gui);
        // issue #42: a new period length ends the one under way
        if let Some(line) =
            self.block_log.set_minutes(o.settings.ip_filter_log_minutes, std::time::Instant::now())
        {
            self.log(line);
        }
        // D82: the Peers tab's flags (also its menu's Resolve Countries)
        self.configure_geoip(o.gui.resolve_country);
        // D111: a downloaded language is fetched now, for the next start
        self.configure_languages(&o.gui.language);
        let dir = self.dirs.settings.clone();
        let source = |g: &GuiOptions| {
            (g.ip_filter, g.ip_filter_file(&dir), g.ip_filter_from_url, g.ip_filter_url.trim().to_owned())
        };
        let changed = source(&o.gui) != source(&old.gui);
        // a server applies its own block list
        if changed && !self.is_remote() {
            if o.gui.ip_filter {
                self.load_ip_filter(&o.gui);
            } else {
                self.handle.set_ip_filter(IpFilter::new());
                self.log(tr!(LogIpFilterOff));
            }
        }
        self.take_events()
    }

    /// Preferences' Reload IP filter: reads `path` into the engine; the rule count or the
    /// error (also in the Logger).
    pub fn reload_ip_filter(&mut self, path: &Path) -> Result<usize, String> {
        let r = self.handle.load_ip_filter(path).map_err(|e| e.to_string());
        self.log_ip_filter(path, &r);
        r.map(|c| c.rules)
    }

    /// Loads the configured block list (`ipfilter.dat` in the settings folder by default), or
    /// the copy kept of the list from the web (D75). With nothing fetched from that address yet
    /// (a copy of another address is not its list) the rules in force stay, none at start: the
    /// fetch brings the new ones, and the Logger says so.
    pub(super) fn load_ip_filter(&mut self, gui: &GuiOptions) {
        let Some(path) = crate::ip_filter_list::list_file(gui, &self.dirs.settings) else {
            if let Some(line) = crate::ip_filter_list::not_loaded_line(gui) {
                self.log(line);
            }
            return;
        };
        let r = self.handle.load_ip_filter(&path).map_err(|e| e.to_string());
        self.log_ip_filter(&path, &r);
    }

    fn log_ip_filter(&mut self, path: &Path, r: &Result<rookparcel_core::IpFilterCounts, String>) {
        for line in crate::ip_filter_log::load_lines(path.display(), r) {
            self.log(line);
        }
    }
}
