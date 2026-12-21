//! The alert loop (GTK `on_alerts` and `refresh`'s model part).

use rookparcel_core::{Alert, QueueMove, TorrentFlags};

use super::{Core, Events};
use crate::fake_check::Level;
use crate::fake_hold::Outcome;
use crate::options::GuiOptions;
use crate::scheduler::Mode;
use crate::tr;

impl Core {
    /// Drains the engine's alerts (after [`super::Wakeup::Alerts`]) into the list, the detail
    /// tabs and the Logger.
    pub fn on_alerts(&mut self) -> Events {
        self.drain();
        self.take_events()
    }

    /// Pops and handles what the engine queued (and what a dialog's wait saved).
    pub(super) fn drain(&mut self) {
        let alerts = crate::properties::take_alerts(&self.handle, &mut self.alerts);
        self.handle_alerts(alerts);
    }

    pub(super) fn handle_alerts(&mut self, mut alerts: Vec<Alert>) {
        for alert in alerts.drain(..) {
            self.handle_alert(alert);
        }
        // the buffer back, for the next drain (unless a wait saved alerts meanwhile)
        if self.alerts.is_empty() {
            self.alerts = alerts;
        }
    }

    fn handle_alert(&mut self, alert: Alert) {
        // the adapters and the network status (D54)
        crate::network::on_alert(&alert);
        let list = &self.list;
        let label_of = |id| Some(list.extra(id).label.to_owned());
        if let Some((id, dir)) =
            self.move_completed.as_mut().and_then(|m| m.on_alert(&alert, &self.handle, label_of))
        {
            let name = self.list.get(id).map(|st| st.name.clone()).unwrap_or_default();
            self.log(tr!(LogMovingCompleted, name, dir));
            self.handle.post_torrent_updates();
        }
        // A torrent's first status: the label the Add dialog or an import stored for it, before
        // Run Program reads it for %L (the same update starts the "added" program).
        if let Alert::StateUpdate(v) = &alert {
            for st in v.iter().filter(|st| !self.known.contains(&st.id)) {
                if let Some(l) = self.prefs.get(&format!("torrent.{}.label", st.info_hashes.key_hex())) {
                    let l = l.to_owned();
                    self.list.set_label(st.id, &l);
                }
            }
        }
        // the fake download check (D93), which counts only the files D74 leaves in; before Run
        // Program, which waits for it to let a torrent go
        let seed_only = self.scheduler.mode() == Mode::SeedOnly;
        let (prefs, save_path) = (&self.prefs, &self.save_path);
        let outcomes =
            self.checks.on_alert(&alert, &self.handle, || GuiOptions::load(prefs, save_path), seed_only);
        if !outcomes.is_empty() {
            let added = match &alert {
                Alert::TorrentAdded { name, .. } => Some(name.as_str()),
                _ => None,
            };
            self.fake_outcomes(outcomes, added);
        }
        if self.checks.save(&mut self.prefs) {
            self.save_prefs();
        }
        // Run Program (D67): every alert, it starts the programs itself; a magnet's "added"
        // program waits for its Add dialog's OK, a torrent's for the fake download check to let
        // it go (never, while it is held)
        let (list, awaiting, checks) = (&self.list, &self.awaiting, &self.checks);
        let run_lines = match &mut self.run {
            Some(r) => r.on_alert_held(
                &alert,
                |id| Some(list.extra(id).label.to_owned()),
                |id| awaiting.holds(id) || checks.keeps_upload_mode(id),
            ),
            None => Vec::new(),
        };
        for line in run_lines {
            self.log(line);
        }
        for line in self.torrent_files.on_alert(&alert, &self.torrent_folders, &self.handle) {
            self.log(line);
        }
        if let Some(done) = self.exports.on_alert(&alert) {
            self.log(done.log_line());
            if let (Err(error), true) = (&done.result, done.to_file) {
                self.ev.errors.push((tr!(CannotExport, name = done.name), error.clone()));
            }
        }
        // magnets added without the dialog: their files once known (D74)
        self.excluded.on_alert(&alert, &self.handle);
        if self.excluded.save(&mut self.prefs) {
            self.save_prefs();
        }
        if self.awaiting.on_alert(&alert, &self.handle, &mut self.prefs) {
            self.ev.magnet_ready = true;
        }
        self.ev.status |= self.listen.on_alert(&alert);
        // issue #42: the IP filter's blocks, once per address per period
        if let Some(ip) = crate::ip_filter_log::blocked_ip(&alert) {
            for line in self.block_log.on_blocked(ip, std::time::Instant::now()) {
                self.log(line);
            }
            return;
        }
        let shown_id = self.detail.id;
        let shown = |id| shown_id == Some(id);
        match alert {
            Alert::StateUpdate(v) => {
                for st in &v {
                    if self.known.insert(st.id) {
                        // restored or added during Seeding only hours
                        if self.scheduler.mode() == Mode::SeedOnly
                            && !st.flags.contains(TorrentFlags::UPLOAD_MODE)
                        {
                            self.handle.torrent(st.id).set_flags(TorrentFlags::UPLOAD_MODE);
                        }
                        // first sight: what only the frontend knows
                        let key = st.info_hashes.key_hex();
                        if let Some(l) = self.prefs.get(&format!("torrent.{key}.label")) {
                            let l = l.to_owned();
                            self.list.set_label(st.id, &l);
                        }
                        if self.prefs.get_bool(&format!("torrent.{key}.paused"), false) {
                            self.list.set_user_paused(st.id, true);
                        }
                        if crate::tags::on_first_sight(&mut self.list, &mut self.prefs, st.id, &key) {
                            self.save_prefs();
                        }
                    }
                    if !st.is_finished {
                        self.downloading.insert(st.id);
                    }
                    self.seeding_goal(st);
                }
                self.list.update(v);
                self.ev.rows = true;
                self.ev.detail |= self.detail.id.is_some();
            }
            Alert::SessionStats(s) => {
                self.stats = s;
                self.detail.push_speed(s.download_rate, s.upload_rate);
                self.ev.status = true;
                self.ev.detail = true;
            }
            Alert::TorrentAdded { id, info_hashes, ref name } => {
                self.log(tr!(LogAdded, name));
                if self.queue_top.remove(&info_hashes.key_hex()) {
                    self.handle.torrent(id).queue_position(QueueMove::Top);
                }
                self.handle.post_torrent_updates();
            }
            Alert::AddTorrentFailed { ref name, ref error, .. } => {
                self.log(alert.message());
                self.ev.errors.push((tr!(CannotAdd, name), error.to_string()));
            }
            Alert::TorrentRemoved { id, info_hashes } => {
                self.list.remove(id);
                self.known.remove(&id);
                self.downloading.remove(&id);
                let key = info_hashes.key_hex();
                self.prefs.remove(&format!("torrent.{key}.label"));
                self.prefs.remove(&format!("torrent.{key}.paused"));
                crate::tags::forget_torrent(&mut self.prefs, &key);
                crate::seeding::SeedGoal::forget(&mut self.prefs, &key);
                // the torrent shown went away
                if shown(id) {
                    self.detail.select(None);
                    self.files_requested = None;
                    self.ev.detail = true;
                }
            }
            Alert::RemoteDisconnected { ref message } => {
                self.log(alert.message());
                self.remote_lost = true;
                self.ev.remote_lost = true;
                self.ev.title = true;
                let label = self.remote.as_ref().map_or("", |r| r.label.as_str());
                self.ev.errors.push((tr!(ErrRemoteLost, label, message), String::new()));
            }
            Alert::TorrentFinished { id } => {
                let name = self.list.get(id).map(|st| st.name.clone()).unwrap_or_default();
                self.log(tr!(LogFinished, name));
                // a download that completed, not a restored or checked seed
                if self.downloading.remove(&id) && self.prefs.get_bool("ui.balloons", true) {
                    self.ev.completed.push(name);
                }
            }
            Alert::FileRenamed { id, .. } | Alert::FileRenameFailed { id, .. } => {
                let name = self.list.get(id).map(|st| st.name.clone()).unwrap_or_default();
                self.log(format!("{name}: {}", alert.message()));
                // a refused Relocate (the target exists: the engine never overwrites a file)
                if let Alert::FileRenameFailed { ref error, .. } = alert {
                    self.ev.errors.push((tr!(CannotRelocate, name), error.to_string()));
                }
                if shown(id) {
                    self.handle.torrent(id).post_file_list();
                }
            }
            Alert::PeerInfo { id, peers } if shown(id) => {
                self.detail.set_peers(peers);
                self.ev.detail = true;
            }
            Alert::TrackerList { id, trackers, sources } if shown(id) => {
                self.detail.set_trackers(trackers, sources);
                self.ev.detail = true;
            }
            Alert::FileList { id, files } if shown(id) => {
                self.detail.set_files(files);
                self.ev.detail = true;
            }
            Alert::FileProgress { id, done } if shown(id) => {
                self.detail.set_file_done(done);
                self.ev.detail = true;
            }
            Alert::PieceHave { id, have } if shown(id) => {
                // a torrent whose pieces stand still is not redrawn for them
                self.ev.detail |= self.detail.set_have(have);
            }
            Alert::PieceInfo { id, have, availability, downloading } if shown(id) => {
                self.detail.have = Some(have);
                self.detail.availability = availability;
                self.detail.partial = downloading;
                self.ev.detail = true;
            }
            // standby and hibernation wait for the state on disk
            Alert::ResumeDataSaved => {
                if let Some(p) = self.suspend_pending.take() {
                    self.ev.power = Some(p);
                }
            }
            Alert::PeerInfo { .. }
            | Alert::TrackerList { .. }
            | Alert::FileList { .. }
            | Alert::FileProgress { .. }
            | Alert::PieceInfo { .. }
            | Alert::PieceHave { .. }
            | Alert::TorrentFile { .. } => {}
            // the mappers' step-by-step chatter stays out of the Logger, as in the Win32 one
            Alert::PortmapLog { .. } => {}
            // kept by `network::on_alert` for Preferences > Connection
            Alert::NetworkAdapters(_) => {}
            // the transfer cap's history (D108), for Preferences and the Speed tab
            Alert::UsageHistory(_) => {}
            // on the Trackers tab; the engine logs a private torrent left without a tracker
            Alert::TrackerError { .. } | Alert::ScrapeFailed { .. } => {}
            // "received N peers" after every announce: the Trackers tab has the numbers
            Alert::TrackerReply { .. } | Alert::DhtReply { .. } => {}
            // in the user's language (D108)
            Alert::TransferCap { event, used, limit } => {
                let text = crate::transfer_cap::alert_text(event, used, limit);
                if event != rookparcel_core::CapEvent::Cleared {
                    self.ev.cap_notices.push(text.clone());
                }
                self.ev.status = true;
                self.log(text);
            }
            other => {
                let name = other.torrent().and_then(|id| self.list.get(id)).map(|st| st.name.clone());
                match name {
                    Some(n) => self.log(format!("{n}: {}", other.message())),
                    None => self.log(other.message()),
                }
            }
        }
    }

    /// The fake download check's decisions (D93): the list's marks and the Logger's lines
    /// (`added`: the name a torrent-added alert gave).
    fn fake_outcomes(&mut self, outcomes: Vec<Outcome>, added: Option<&str>) {
        for o in outcomes {
            let (id, mark, verdict) = match o {
                Outcome::Held(id, v) => (id, Some(Level::Hold), Some(v)),
                Outcome::Warned(id, v) => (id, Some(Level::Warn), Some(v)),
                Outcome::Clean(id) => (id, None, None),
                Outcome::Reasons(id) => (id, self.checks.level(id), None),
            };
            self.list.set_fake_mark(id, mark);
            // a mark read back after a restart has no reasons yet, and says nothing
            if let (Some(level), Some(v)) = (mark, verdict.filter(|v| !v.is_clean())) {
                let name = self.list.get(id).map_or(added.unwrap_or_default(), |st| st.name.as_str());
                let line = crate::fake_hold::log_line(level, name, &v);
                self.log(line);
            }
            self.ev.rows = true;
            self.ev.sidebar = true;
            self.ev.detail |= self.detail.id == Some(id);
        }
    }
}
