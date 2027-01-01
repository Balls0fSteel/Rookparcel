//! Review a group of torrent files. Only submission may create folders, update preferences
//! or enqueue transfers. Each editor changes just the fields it owns in the draft.
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rookparcel_core::metainfo::TorrentInfo;
use rookparcel_core::remote::{BatchReply, BatchRequest};
use rookparcel_core::{AddTorrentParams, DownloadPriority, SessionHandle, TorrentSource};

use crate::add::{self, AddChoice, Setup};
use crate::fake_check::Level;
use crate::fake_hold;
use crate::options::GuiOptions;
use crate::prefs::Prefs;
use crate::{fmt, tr};

/// Separate shell invocations only. Drops and picker results already form a group.
pub const COLLECT_MS: u32 = 500;

/// Freeze an older profile's inherited choice before changing the single-file switch.
pub fn preserve_preference(prefs: &mut Prefs) {
    if prefs.get("ui.show_batch_dialog").is_none() {
        prefs.set_bool("ui.show_batch_dialog", prefs.get_bool("ui.show_add_dialog", true));
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Filter {
    All,
    Ready,
    Held,
    Skipped,
}
impl Filter {
    pub const ALL: [Self; 4] = [Self::All, Self::Ready, Self::Held, Self::Skipped];
    fn matches(self, status: Status) -> bool {
        match self {
            Self::All => true,
            Self::Ready => status == Status::Ready,
            Self::Held => status == Status::Held,
            Self::Skipped => !matches!(status, Status::Ready | Status::Held),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Status {
    Ready,
    Held,
    Existing,
    Duplicate,
    Invalid,
    Unreadable,
    Unavailable,
}
impl Status {
    pub fn text(self) -> String {
        match self {
            Self::Ready => tr!(BatchReady),
            Self::Held => tr!(BatchHeld),
            Self::Existing => tr!(BatchExisting),
            Self::Duplicate => tr!(BatchDuplicate),
            Self::Invalid => tr!(BatchInvalid),
            Self::Unreadable => tr!(BatchUnreadable),
            Self::Unavailable => tr!(BatchUnavailable),
        }
        .to_owned()
    }
}

#[derive(Default, Debug)]
struct Overrides {
    save_path: Option<String>,
    label: Option<String>,
    start: Option<bool>,
    skip_hash_check: Option<bool>,
    top_of_queue: Option<bool>,
    sequential: Option<bool>,
    first_last: Option<bool>,
    name: Option<String>,
    priorities: Option<Vec<DownloadPriority>>,
}

pub struct Row {
    pub name: String,
    pub size: u64,
    pub status: Status,
    pub checked: bool,
    pub key: String,
    pub ti: Option<Arc<TorrentInfo>>,
    path: PathBuf,
    initial: Vec<DownloadPriority>,
    overrides: Overrides,
}

impl Row {
    pub fn skipped(&self) -> bool {
        Filter::Skipped.matches(self.status)
    }
    pub fn custom(&self) -> bool {
        let o = &self.overrides;
        o.name.is_some()
            || o.priorities.is_some()
            || o.save_path.is_some()
            || o.label.is_some()
            || o.start.is_some()
            || o.skip_hash_check.is_some()
            || o.top_of_queue.is_some()
            || o.sequential.is_some()
            || o.first_last.is_some()
    }

    fn load(path: PathBuf, setup: &Setup, seen: &mut HashSet<String>, known: &impl Fn(&str) -> bool) -> Self {
        let mut row = Row {
            name: path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
            path,
            size: 0,
            status: Status::Unreadable,
            checked: false,
            key: String::new(),
            ti: None,
            initial: Vec::new(),
            overrides: Overrides::default(),
        };
        let Ok(bytes) = std::fs::read(&row.path) else { return row };
        let Ok(ti) = TorrentInfo::from_bytes(&bytes) else {
            row.status = Status::Invalid;
            return row;
        };
        row.key = ti.info_hashes().key_hex();
        let fs = ti.files();
        row.size = (0..fs.num_files()).filter(|&i| !fs.pad_file_at(i)).map(|i| fs.file_size(i)).sum();
        if known(&row.key) {
            row.status = Status::Existing;
            return row;
        }
        if !seen.insert(row.key.clone()) {
            row.status = Status::Duplicate;
            return row;
        }
        let patterns = crate::patterns::SkipPatterns::parse(&setup.exclude);
        let excluded = crate::exclude::excluded_by(&ti, &patterns);
        row.initial = (0..fs.num_files())
            .map(|i| {
                if excluded[i] || fs.pad_file_at(i) {
                    DownloadPriority::DONT_DOWNLOAD
                } else {
                    DownloadPriority::NORMAL
                }
            })
            .collect();
        row.ti = Some(Arc::new(ti));
        row.checked = true;
        row.refresh(setup.fake_check);
        row
    }

    fn priorities(&self) -> &[DownloadPriority] {
        self.overrides.priorities.as_deref().unwrap_or(&self.initial)
    }

    fn refresh(&mut self, check: bool) {
        let Some(ti) = &self.ti else { return };
        self.name = self.overrides.name.clone().unwrap_or_else(|| ti.name().to_owned());
        self.size = self
            .priorities()
            .iter()
            .enumerate()
            .filter(|(_, p)| **p != DownloadPriority::DONT_DOWNLOAD)
            .map(|(i, _)| ti.files().file_size(i))
            .sum();
        self.status = if check && fake_hold::verdict_of(ti, self.priorities()).level() == Some(Level::Hold) {
            Status::Held
        } else {
            Status::Ready
        };
    }

    /// Never apply a draft to a different file that took the same path during review.
    fn read(&self) -> Result<Vec<u8>, Status> {
        let bytes = std::fs::read(&self.path).map_err(|_| Status::Unreadable)?;
        if !TorrentInfo::from_bytes(&bytes).is_ok_and(|ti| ti.info_hashes().key_hex() == self.key) {
            return Err(Status::Invalid);
        }
        Ok(bytes)
    }
}

pub struct Batch {
    pub rows: Vec<Row>,
    pub defaults: AddChoice,
    pub setup: Setup,
    server: Option<SessionHandle>,
}

pub struct Pending {
    pub key: String,
    pub params: AddTorrentParams,
    pub top: bool,
}

/// Native alert boxes cannot scroll through hundreds of identical failures.
/// Keep short lists verbatim. For a large group show one example and the
/// number of affected rows per reason, in order of first occurrence.
fn issue_lines(issues: Vec<(&str, String)>) -> Vec<String> {
    if issues.len() <= 8 {
        return issues.into_iter().map(|(name, reason)| format!("{name}: {reason}")).collect();
    }
    let mut groups = Vec::new();
    let mut counts = std::collections::HashMap::new();
    for (name, reason) in &issues {
        let count = counts.entry(reason).or_insert(0);
        if *count == 0 {
            groups.push((name, reason));
        }
        *count += 1;
    }
    groups
        .into_iter()
        .map(|(name, reason)| {
            let count = counts[reason];
            if count == 1 {
                format!("{name}: {reason}")
            } else {
                format!("{reason} ({count}) — {name} …")
            }
        })
        .collect()
}

impl Batch {
    pub fn load(
        paths: Vec<PathBuf>,
        setup: Setup,
        known: impl Fn(&str) -> bool,
        handle: &SessionHandle,
        remote: bool,
    ) -> Self {
        let defaults = AddChoice {
            save_path: setup.save_dirs.first().cloned().unwrap_or_default(),
            start: setup.start,
            name: None,
            label: String::new(),
            file_priorities: Vec::new(),
            skip_hash_check: false,
            top_of_queue: false,
            sequential: false,
            first_last: false,
        };
        let mut seen = HashSet::new();
        let rows = paths
            .into_iter()
            .map(|p| Row::load(p, &setup, &mut seen, &|key| !remote && known(key)))
            .collect();
        let mut b = Batch { rows, defaults, setup, server: remote.then(|| handle.clone()) };
        if remote {
            b.preview(&b.selected(), true);
        }
        b
    }

    pub fn visible(&self, filter: Filter) -> Vec<usize> {
        self.rows.iter().enumerate().filter_map(|(i, r)| filter.matches(r.status).then_some(i)).collect()
    }
    pub fn selected(&self) -> Vec<usize> {
        self.rows.iter().enumerate().filter_map(|(i, r)| (r.checked && !r.skipped()).then_some(i)).collect()
    }
    pub fn set_checked(&mut self, i: usize, on: bool) {
        let r = &mut self.rows[i];
        r.checked = on && !r.skipped();
    }
    /// Show the warning even when only an individual draft enables Skip hash check.
    pub fn skips_hash_check(&self, shared: bool) -> bool {
        self.rows.iter().any(|r| r.checked && !r.skipped() && r.overrides.skip_hash_check.unwrap_or(shared))
    }

    pub fn choice(&self, i: usize) -> AddChoice {
        let r = &self.rows[i];
        let d = &self.defaults;
        let o = &r.overrides;
        AddChoice {
            save_path: o.save_path.as_ref().unwrap_or(&d.save_path).clone(),
            label: o.label.as_ref().unwrap_or(&d.label).clone(),
            start: o.start.unwrap_or(d.start),
            top_of_queue: o.top_of_queue.unwrap_or(d.top_of_queue),
            sequential: o.sequential.unwrap_or(d.sequential),
            first_last: o.first_last.unwrap_or(d.first_last),
            skip_hash_check: o.skip_hash_check.unwrap_or(d.skip_hash_check),
            name: o.name.clone(),
            file_priorities: r.priorities().to_vec(),
        }
    }
    pub fn edit(&mut self, i: usize, choice: AddChoice) {
        if self.rows[i].skipped() {
            return;
        }
        let old = self.choice(i);
        let row = &mut self.rows[i];
        let o = &mut row.overrides;
        // An existing override may now equal the shared value. Merely reopening the
        // editor must not remove it. Only an edit or explicit reset changes inheritance.
        macro_rules! field {
            ($k:ident) => {
                if old.$k != choice.$k {
                    o.$k = (choice.$k != self.defaults.$k).then_some(choice.$k);
                }
            };
        }
        field!(save_path);
        field!(label);
        field!(start);
        field!(skip_hash_check);
        field!(top_of_queue);
        field!(sequential);
        field!(first_last);
        o.name = choice.name;
        if choice.file_priorities.len() == row.initial.len() {
            o.priorities = (choice.file_priorities != row.initial).then_some(choice.file_priorities);
        }
        row.refresh(self.setup.fake_check);
        self.preview(&[i], false);
    }
    pub fn reset(&mut self, i: usize) {
        if self.rows[i].skipped() {
            return;
        }
        self.rows[i].overrides = Overrides::default();
        self.rows[i].refresh(self.setup.fake_check);
        self.preview(&[i], false);
    }

    /// Silent adds still report rejected files together.
    pub fn skipped_errors(&self) -> Vec<String> {
        issue_lines(
            self.rows.iter().filter(|r| r.skipped()).map(|r| (r.name.as_str(), r.status.text())).collect(),
        )
    }
    pub fn filter_text(&self, f: Filter) -> String {
        let label = match f {
            Filter::All => tr!(RssQualityAll),
            Filter::Ready => tr!(BatchReady),
            Filter::Held => tr!(BatchHeld),
            Filter::Skipped => tr!(BatchSkipped),
        };
        format!("{label} ({})", self.rows.iter().filter(|r| f.matches(r.status)).count())
    }
    pub fn summary(&self) -> String {
        let (mut count, mut held, mut size) = (0, 0, 0u64);
        for r in self.rows.iter().filter(|r| r.checked && !r.skipped()) {
            count += 1;
            size = size.saturating_add(r.size);
            if r.status == Status::Held {
                held += 1
            }
        }
        let mut text = format!("{} · {}", tr!(WebSelected, count), fmt::size(size));
        if held != 0 {
            text.push_str(&format!(" · {}: {held}", tr!(BatchHeld)))
        }
        text
    }
    pub fn add_text(&self) -> String {
        tr!(BatchAdd, count = self.selected().len())
    }

    /// Pipeline a bounded group at a time. When the connection stalls, use a single
    /// timeout for all outstanding requests and do not enqueue any more commits.
    fn exchange(
        &self,
        server: &SessionHandle,
        indices: &[usize],
        request: impl Fn(usize) -> Result<BatchRequest, String>,
    ) -> Vec<(usize, Result<BatchReply, Status>)> {
        let mut results = Vec::with_capacity(indices.len());
        let mut unavailable = false;
        for chunk in indices.chunks(16) {
            let mut replies = Vec::new();
            for &i in chunk {
                if unavailable {
                    results.push((i, Err(Status::Unavailable)));
                    continue;
                }
                // Local validation errors and server rejections both carry a
                // message. Keep file read errors distinct from transport failures.
                let mut req = match request(i) {
                    Ok(request) => request,
                    Err(error) => {
                        results.push((i, Ok(BatchReply { error, ..Default::default() })));
                        continue;
                    }
                };
                let call = self.rows[i].read().map(|bytes| {
                    req.bytes = bytes;
                    server.batch_request(req)
                });
                replies.push((i, call));
            }
            let deadline = Instant::now() + Duration::from_secs(10);
            for (i, call) in replies {
                let result = call.and_then(|rx| {
                    let timeout = deadline.saturating_duration_since(Instant::now());
                    rx.recv_timeout(timeout).map_err(|_| {
                        unavailable = true;
                        Status::Unavailable
                    })
                });
                results.push((i, result));
            }
        }
        results
    }

    fn preview(&mut self, indices: &[usize], initial: bool) {
        let Some(server) = &self.server else { return };
        let replies = self.exchange(server, indices, |i| {
            Ok(BatchRequest {
                priorities: if initial { Vec::new() } else { self.rows[i].priorities().to_vec() },
                ..Default::default()
            })
        });
        for (i, reply) in replies {
            let r = &mut self.rows[i];
            match reply {
                Ok(v) if v.duplicate => r.status = Status::Existing,
                Ok(v) if v.error.is_empty() && (!initial || v.priorities.len() == r.initial.len()) => {
                    if initial {
                        r.initial = v.priorities;
                        r.refresh(false);
                    }
                    r.status = if v.held { Status::Held } else { Status::Ready };
                }
                Err(status) => r.status = status,
                Ok(_) => r.status = Status::Unavailable,
            }
            r.checked &= !r.skipped();
        }
    }

    /// Hand local rows back to the app for scheduling and .torrent storage. A remote
    /// session instead lets the server validate and reserve each hash before adding it.
    pub fn submit(
        &self,
        gui: &GuiOptions,
        prefs: &mut Prefs,
        checks: &mut fake_hold::Checks,
        known: impl Fn(&str) -> bool,
    ) -> (Vec<Pending>, Vec<String>) {
        let mut pending = Vec::new();
        let mut errors = Vec::new();
        let indices = self.selected();
        let record = |prefs: &mut Prefs, i: usize, choice: &AddChoice| {
            add::remember_dir(prefs, &choice.save_path);
            if !choice.label.is_empty() {
                prefs.set(&format!("torrent.{}.label", self.rows[i].key), &choice.label)
            }
        };
        if let Some(server) = &self.server {
            // The server owns the list. A desktop snapshot can lag a removal or an add.
            let replies = self.exchange(server, &indices, |i| {
                let c = self.choice(i);
                Ok(BatchRequest {
                    commit: true,
                    save: add::draft_folder(&c.save_path)?,
                    label: c.label,
                    name: c.name,
                    priorities: c.file_priorities,
                    start: c.start,
                    top: c.top_of_queue,
                    sequential: c.sequential,
                    first_last: c.first_last,
                    skip: c.skip_hash_check,
                    ..Default::default()
                })
            });
            for (i, reply) in replies {
                let message = match reply {
                    Ok(v) if v.duplicate => tr!(BatchExisting).into(),
                    Ok(v) if v.error.is_empty() => {
                        record(prefs, i, &self.choice(i));
                        continue;
                    }
                    Ok(v) => v.error,
                    Err(status) => status.text(),
                };
                errors.push((self.rows[i].name.as_str(), message));
            }
            return (pending, issue_lines(errors));
        }
        for i in indices {
            let r = &self.rows[i];
            let mut choice = self.choice(i);
            let result = (|| -> Result<(), String> {
                if known(&r.key) {
                    return Err(tr!(BatchExisting).into());
                }
                let bytes = r.read().map_err(Status::text)?;
                choice.save_path = add::save_folder(&choice.save_path)?;
                let mut params =
                    AddTorrentParams::new(TorrentSource::TorrentFile(bytes), choice.save_path.clone());
                gui.apply_to_new(&mut params);
                choice.apply_to(r.ti.as_ref().unwrap(), &mut params);
                checks.on_add(&mut params, gui, |_| false);
                pending.push(Pending { key: r.key.clone(), params, top: choice.top_of_queue });
                record(prefs, i, &choice);
                Ok(())
            })();
            if let Err(message) = result {
                errors.push((r.name.as_str(), message))
            }
        }
        checks.save(prefs);
        (pending, issue_lines(errors))
    }
}
