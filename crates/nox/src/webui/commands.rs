//! The commands (docs/WEBUI.md "Commands"): one implementation behind the native `POST
//! /pa/...` endpoints and the compat shim's `torrents/*` handlers. Everything here takes the
//! [`Shared`] cache and the session handle; the two front doors (`native` in this file and
//! `api.rs` for the shim) only parse their own request shapes and map the results to their own
//! status codes.
//!
//! Start / Force Start / Pause / Stop are `frontend::actions` over libtorrent's flags; the
//! user's Pause (as opposed to Stop) is remembered per torrent in [`State::user_paused`], so
//! the cells and the status class show "Paused" as the Win32 list does. Adding goes through
//! `frontend::add::AddChoice`, the Add New Torrent dialog's model, so the Web UI and the Win32
//! dialog add the same way.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use rookparcel_core::fetch::FetchProxy;
use rookparcel_core::metainfo::{TorrentInfo, parse_magnet_uri};
use rookparcel_core::{
    AddTorrentParams, AnnounceEntry, DownloadPriority, MoveFlags, QueueMove, RemoveFlags, TorrentFlags,
    TorrentId, TorrentSource,
};
use rookparcel_frontend::add::{self, AddChoice, AwaitingMetadata};
use rookparcel_frontend::auto_shutdown::Action;
use rookparcel_frontend::exclude;
use rookparcel_frontend::fake_hold;
use rookparcel_frontend::options::GuiOptions;
use rookparcel_frontend::properties::{self, Changes, Field, Fields, Properties, TorrentProps, Tri};
use rookparcel_frontend::scheduler::Mode;
use rookparcel_frontend::seeding::SeedGoal;
use rookparcel_frontend::status::Category;
use rookparcel_frontend::tags::{self, TagError};
use rookparcel_frontend::{actions, export, fmt, tr};

use super::api::Request;
use super::http::{
    Head, Part, Response, attachment, multipart_boundary, parse_header_params, parse_multipart,
    parse_urlencoded,
};
use super::json::{self, Json};
use super::native::category_from_id;
use super::torrent::hash_of;
use super::{AutoShutdownRequest, Entry, Meta, Reply, ReplyKind, Shared, State, fetch, prefs};

/// The header every native command must carry (a browser cannot send a custom header
/// cross-site without a CORS preflight, which the server never grants): `X-Requested-With:
/// Rookparcel`. The `Origin` rule of the shim applies too.
pub const CSRF_HEADER: &str = "x-requested-with";
pub const CSRF_VALUE: &str = "Rookparcel";
/// PaTorrent's value (D59), still accepted: scripts written for PaTorrent keep working.
pub const OLD_CSRF_VALUE: &str = "PaTorrent";

/// A refused command: the HTTP status and the message for `{"error":"..."}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CmdError {
    pub status: u16,
    pub msg: String,
}

fn err(status: u16, msg: impl Into<String>) -> CmdError {
    CmdError { status, msg: msg.into() }
}

fn not_found() -> CmdError {
    err(404, "no such torrent")
}

/// The view filter of a client, for `"all": true`: the same rules as the `view` subscription
/// (`native.rs`): a category, a label or a tag, and a case-insensitive name search.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ViewFilter {
    pub category: Option<Category>,
    /// `Some("")` means "no label".
    pub label: Option<String>,
    /// A tag (D76); `Some("")` means "no tag" (torrents without any).
    pub tag: Option<String>,
    /// Lower-case; empty for none.
    pub search: String,
}

impl ViewFilter {
    pub fn matches(&self, st: &State, id: TorrentId) -> bool {
        let Some(e) = st.torrents.get(&id) else { return false };
        if let Some(c) = self.category {
            if !c.contains(&e.status) {
                return false;
            }
        }
        if let Some(l) = &self.label {
            if st.torrent_categories.get(&e.hash).map_or("", String::as_str) != l {
                return false;
            }
        }
        if let Some(t) = &self.tag {
            let have = st.tags_of(&e.hash);
            if if t.is_empty() { !have.is_empty() } else { !have.contains(t) } {
                return false;
            }
        }
        self.search.is_empty() || e.status.name.to_lowercase().contains(&self.search)
    }
}

/// Which torrents a command acts on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selection {
    /// Info-hashes in hex; unknown ones are skipped.
    Ids(Vec<String>),
    /// Every torrent the filter matches (every torrent, without one).
    All(ViewFilter),
}

impl Selection {
    /// `{"ids":[...]}` or `{"all":true,"filter":{"category":...,"label":...,"tag":...,
    /// "search":...}}` (a tag before a label before a category, as the view's filter).
    pub fn parse(body: &Json) -> Result<Selection, &'static str> {
        if body.get("all").and_then(Json::as_bool) == Some(true) {
            let f = body.get("filter");
            // a tag (D76) names the view alone, its name as the tags read it ("" for none; a
            // name they refuse as ",", which no tag is, so it matches nothing)
            let tag = f.and_then(|f| f.get("tag")).and_then(Json::as_str).map(|t| match t.trim() {
                "" => String::new(),
                t => tags::normalize(t).unwrap_or_else(|_| ",".to_owned()),
            });
            let label = match tag {
                Some(_) => None,
                None => f.and_then(|f| f.get("label")).and_then(Json::as_str).map(str::to_owned),
            };
            let category = match f.and_then(|f| f.get("category")).and_then(Json::as_str) {
                Some(id) if label.is_none() && tag.is_none() => {
                    Some(category_from_id(id).ok_or("unknown category")?)
                }
                _ => None,
            };
            let search =
                f.and_then(|f| f.get("search")).and_then(Json::as_str).unwrap_or("").trim().to_lowercase();
            return Ok(Selection::All(ViewFilter { category, label, tag, search }));
        }
        match body.get("ids") {
            Some(Json::Arr(v)) => {
                let ids = v
                    .iter()
                    .map(|x| x.as_str().map(|s| s.trim().to_ascii_lowercase()).ok_or("ids must be strings"))
                    .collect::<Result<Vec<String>, _>>()?;
                if ids.is_empty() {
                    return Err("ids is empty");
                }
                Ok(Selection::Ids(ids))
            }
            _ => Err("missing ids"),
        }
    }

    /// The torrent ids the selection names right now, in no particular order.
    pub fn resolve(&self, st: &State) -> Vec<TorrentId> {
        match self {
            Selection::Ids(ids) => ids.iter().filter_map(|h| st.by_hash.get(h).copied()).collect(),
            Selection::All(f) => st.torrents.keys().copied().filter(|&id| f.matches(st, id)).collect(),
        }
    }
}

/// The one torrent an `{"id":"..."}` body names.
pub fn one(st: &State, body: &Json) -> Result<TorrentId, CmdError> {
    let hash = body.get("id").and_then(Json::as_str).ok_or_else(|| err(400, "missing id"))?;
    st.by_hash.get(&hash.trim().to_ascii_lowercase()).copied().ok_or_else(not_found)
}

// ---- the torrent commands ----------------------------------------------------------------

/// Start: back into the queue (auto-managed) and resumed.
pub fn start(shared: &Shared, ids: &[TorrentId]) {
    set_paused_mark(shared, ids, false);
    for &id in ids {
        actions::start(&shared.handle.torrent(id));
    }
}

/// Force Start: out of the queue and running.
pub fn force_start(shared: &Shared, ids: &[TorrentId]) {
    set_paused_mark(shared, ids, false);
    for &id in ids {
        actions::force_start(&shared.handle.torrent(id));
    }
}

/// The shim's `setForceStart` with `value=false`: back under the queue's control, without a
/// resume (qBittorrent's semantics).
pub fn unforce(shared: &Shared, ids: &[TorrentId]) {
    for &id in ids {
        shared.handle.torrent(id).set_flags(TorrentFlags::AUTO_MANAGED);
    }
}

/// Pause: stopped in the engine, remembered as paused.
pub fn pause(shared: &Shared, ids: &[TorrentId]) {
    set_paused_mark(shared, ids, true);
    for &id in ids {
        actions::stop(&shared.handle.torrent(id));
    }
}

/// Stop.
pub fn stop(shared: &Shared, ids: &[TorrentId]) {
    set_paused_mark(shared, ids, false);
    for &id in ids {
        actions::stop(&shared.handle.torrent(id));
    }
}

/// Records (or clears) the user's Pause for the torrents and bumps their versions, so the
/// next tick carries the new status cell.
fn set_paused_mark(shared: &Shared, ids: &[TorrentId], paused: bool) {
    let mut st = shared.lock();
    let mut changed = false;
    for id in ids {
        let Some(hash) = st.torrents.get(id).map(|e| e.hash.clone()) else { continue };
        changed |= st.set_user_paused(&hash, paused);
    }
    if changed {
        shared.save(&mut st);
    }
}

/// The shim's recheck: qBittorrent's, a stopped torrent stays stopped (checked at its start).
pub fn recheck(shared: &Shared, ids: &[TorrentId]) {
    for &id in ids {
        shared.handle.torrent(id).force_recheck();
    }
}

/// The Web UI's Recheck, as the GUIs' ([`actions::recheck`]): a stopped torrent is started, so
/// the check runs now.
pub fn recheck_now(shared: &Shared, ids: &[TorrentId]) {
    let stopped: Vec<TorrentId> = {
        let st = shared.lock();
        ids.iter()
            .copied()
            // a held torrent is not started (D93): its check runs once the review lets it go
            .filter(|id| {
                st.torrents.get(id).is_some_and(|e| {
                    e.status.flags.contains(TorrentFlags::PAUSED)
                        && st.fake_mark(e) != Some(rookparcel_frontend::fake_check::Level::Hold)
                })
            })
            .collect()
    };
    set_paused_mark(shared, &stopped, false);
    for &id in ids {
        actions::recheck(&shared.handle.torrent(id), stopped.contains(&id));
    }
}

pub fn reannounce(shared: &Shared, ids: &[TorrentId]) {
    for &id in ids {
        shared.handle.torrent(id).force_reannounce();
    }
}

/// Remove, or Remove And > Delete Data.
pub fn remove(shared: &Shared, ids: &[TorrentId], data: bool) {
    let mut flags = RemoveFlags::DELETE_PARTFILE;
    if data {
        flags |= RemoveFlags::DELETE_FILES;
    }
    for &id in ids {
        shared.handle.remove_torrent(id, flags);
    }
}

pub fn queue_move_from(s: &str) -> Option<QueueMove> {
    match s {
        "up" => Some(QueueMove::Up),
        "down" => Some(QueueMove::Down),
        "top" => Some(QueueMove::Top),
        "bottom" => Some(QueueMove::Bottom),
        _ => None,
    }
}

/// The order a queue move must be applied to several torrents so they keep their relative
/// order: Up and Bottom from the lowest queue position, Down and Top from the highest (each
/// move is one engine call, and the last one moved to the top ends up first). Torrents
/// outside the queue (stopped, seeding without a position) are left out.
pub fn queue_order(st: &State, ids: &[TorrentId], m: QueueMove) -> Vec<TorrentId> {
    let mut v: Vec<(u32, TorrentId)> = ids
        .iter()
        .filter_map(|&id| st.torrents.get(&id).and_then(|e| e.status.queue_position).map(|p| (p, id)))
        .collect();
    v.sort_unstable();
    if matches!(m, QueueMove::Down | QueueMove::Top) {
        v.reverse();
    }
    v.into_iter().map(|(_, id)| id).collect()
}

pub fn queue(shared: &Shared, ids: &[TorrentId], m: QueueMove) {
    let ordered = queue_order(&shared.lock(), ids, m);
    for id in ordered {
        shared.handle.torrent(id).queue_position(m);
    }
    shared.handle.post_torrent_updates();
}

/// Per-torrent limits in bytes per second, 0 for unlimited; `None` leaves one alone.
pub fn limits(shared: &Shared, ids: &[TorrentId], down: Option<u32>, up: Option<u32>) {
    for &id in ids {
        let t = shared.handle.torrent(id);
        if let Some(d) = down {
            t.set_download_limit(d);
        }
        if let Some(u) = up {
            t.set_upload_limit(u);
        }
    }
}

/// A label a torrent can carry: no leading, trailing or doubled `/`, no `\`, no control
/// characters (the shim's category rule).
pub fn valid_label(name: &str) -> bool {
    !name.starts_with('/')
        && !name.ends_with('/')
        && !name.contains("//")
        && !name.contains('\\')
        && name.chars().all(|c| !c.is_control())
}

/// Sets the torrents' label (empty removes it), creating the label when it is new (the Win32
/// "New Label..."); the shim's `setCategory` checks for an unknown one before calling.
pub fn label(shared: &Shared, ids: &[TorrentId], label: &str) -> Result<(), CmdError> {
    let label = label.trim();
    if !valid_label(label) {
        return Err(err(400, "invalid label"));
    }
    let mut st = shared.lock();
    if !label.is_empty() && !st.categories.contains_key(label) {
        st.categories.insert(label.to_owned(), String::new());
        st.categories_version += 1;
    }
    for id in ids {
        let Some(hash) = st.torrents.get(id).map(|e| e.hash.clone()) else { continue };
        st.set_label(&hash, label);
    }
    shared.save(&mut st);
    Ok(())
}

// ---- tags (D76) ----------------------------------------------------------------------------

/// The tag names of one request, as the tags keep them, worked out before the State lock is
/// taken (N1: a request's names are not normalized or sorted again for each torrent): each
/// normalized (`tags::normalize`), in `tags::sort` order, once, and at most `tags::MAX_TAGS`
/// (no more can ever be known); with the first refusal among them in the request's order (an
/// invalid name, or a distinct one past that bound: `TooMany`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TagNames {
    pub names: Vec<String>,
    pub refused: Option<TagError>,
    /// Whether any name was invalid.
    pub invalid: bool,
}

impl TagNames {
    pub fn of<'a>(names: impl IntoIterator<Item = &'a str>) -> TagNames {
        let mut seen: HashSet<String> = HashSet::new();
        let mut refused = None;
        let mut invalid = false;
        for n in names {
            match tags::normalize(n) {
                Ok(t) if seen.contains(&t) => {}
                Ok(t) if seen.len() < tags::MAX_TAGS => {
                    seen.insert(t);
                }
                Ok(_) => {
                    refused.get_or_insert(TagError::TooMany);
                }
                Err(e) => {
                    invalid = true;
                    refused.get_or_insert(e);
                }
            }
        }
        let mut names: Vec<String> = seen.into_iter().collect();
        tags::sort(&mut names);
        TagNames { names, refused, invalid }
    }

    /// One name (the page's Tags ▸ and Tags group).
    pub fn one(name: &str) -> TagNames {
        TagNames::of([name])
    }
}

/// The names of a comma-separated list (the shim's `tags`), the empty ones skipped
/// ([`TagNames`]).
pub fn tag_names(list: &str) -> TagNames {
    TagNames::of(list.split(',').filter(|n| !n.trim().is_empty()))
}

/// A refused tag name as a command's error: 400 for an invalid one, 409 for one more than
/// `tags::MAX_TAGS`, with the GUIs' message.
pub fn tag_error(e: TagError) -> CmdError {
    err(if e == TagError::TooMany { 409 } else { 400 }, e.text())
}

/// Makes each of `names` known (an existing one is fine); the names made (as the tags keep
/// them, sorted, known) and the first refusal, the request's own first. The State lock is held.
fn create_all(st: &mut State, names: &TagNames) -> (Vec<String>, Option<TagError>) {
    let mut made = Vec::with_capacity(names.names.len());
    let mut first = names.refused;
    for n in &names.names {
        match st.create_tag(n) {
            Ok(t) => made.push(t),
            Err(e) => {
                first.get_or_insert(e);
            }
        }
    }
    (made, first)
}

/// The cached hashes of `ids`.
fn hashes_of(st: &State, ids: &[TorrentId]) -> Vec<String> {
    ids.iter().filter_map(|id| st.torrents.get(id).map(|e| e.hash.clone())).collect()
}

/// Whether sorted `list` holds `tag` (`tags::cmp` order).
fn has_tag(list: &[String], tag: &str) -> bool {
    list.binary_search_by(|t| tags::cmp(t, tag)).is_ok()
}

/// Two sorted lists of tags as one, each name once.
fn merged(a: &[String], b: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(a.len() + b.len());
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        match tags::cmp(&a[i], &b[j]) {
            std::cmp::Ordering::Less => {
                out.push(a[i].clone());
                i += 1;
            }
            std::cmp::Ordering::Greater => {
                out.push(b[j].clone());
                j += 1;
            }
            std::cmp::Ordering::Equal => {
                out.push(a[i].clone());
                i += 1;
                j += 1;
            }
        }
    }
    out.extend_from_slice(&a[i..]);
    out.extend_from_slice(&b[j..]);
    out
}

/// New Tag (`createTags`): makes `names` known, with no torrent. The names made; `Err` with
/// the first refusal (the others are made all the same).
pub fn create_tags(shared: &Shared, names: &TagNames) -> Result<Vec<String>, TagError> {
    let mut st = shared.lock();
    let (made, first) = create_all(&mut st, names);
    shared.save(&mut st);
    first.map_or(Ok(made), Err)
}

/// Delete Tag (`deleteTags`): each of `names` is no longer known and every torrent loses it.
/// How many were known.
pub fn delete_tags(shared: &Shared, names: &TagNames) -> usize {
    let mut st = shared.lock();
    let n = st.delete_tags(&names.names);
    if n > 0 {
        shared.save(&mut st);
    }
    n
}

/// Gives the torrents each of `names` (made known when new); a name refused is skipped, and
/// the first refusal is the answer once the rest are on.
pub fn add_tags(shared: &Shared, ids: &[TorrentId], names: &TagNames) -> Result<(), TagError> {
    let mut st = shared.lock();
    let (made, first) = create_all(&mut st, names);
    for hash in hashes_of(&st, ids) {
        let have = st.tags_of(&hash);
        if made.iter().all(|t| has_tag(have, t)) {
            continue;
        }
        let v = merged(have, &made);
        st.put_tags(&hash, &v);
    }
    shared.save(&mut st);
    first.map_or(Ok(()), Err)
}

/// Takes `names` off the torrents (`None`: every tag, Remove All Tags); the tags stay known.
pub fn remove_tags(shared: &Shared, ids: &[TorrentId], names: Option<&TagNames>) {
    let mut st = shared.lock();
    for hash in hashes_of(&st, ids) {
        let have = st.tags_of(&hash);
        let v: Vec<String> = match names {
            None => Vec::new(),
            Some(_) if have.is_empty() => continue,
            Some(off) => have.iter().filter(|t| !has_tag(&off.names, t)).cloned().collect(),
        };
        st.put_tags(&hash, &v);
    }
    shared.save(&mut st);
}

/// The shim's `setTags` (qBittorrent 5.1): the torrents get exactly `names` (each made known
/// when new; a refused one is left out).
pub fn set_tags(shared: &Shared, ids: &[TorrentId], names: &TagNames) -> Result<(), TagError> {
    let mut st = shared.lock();
    let (made, first) = create_all(&mut st, names);
    for hash in hashes_of(&st, ids) {
        st.put_tags(&hash, &made);
    }
    shared.save(&mut st);
    first.map_or(Ok(()), Err)
}

/// Set Download Location: moves the torrents' files (`move_storage`), skipping those already
/// there, as the Win32 command does.
pub fn location(shared: &Shared, ids: &[TorrentId], dir: &str) -> Result<(), CmdError> {
    let dir = dir.trim();
    if dir.is_empty() {
        return Err(err(400, "missing path"));
    }
    shared.path_policy.check(dir).map_err(|why| err(400, why))?;
    let moving: Vec<TorrentId> = {
        let st = shared.lock();
        ids.iter()
            .copied()
            .filter(|id| st.torrents.get(id).is_some_and(|e| !same_dir(&e.status.save_path, dir)))
            .collect()
    };
    for id in moving {
        shared.handle.torrent(id).move_storage(dir, MoveFlags::AlwaysReplaceFiles);
    }
    shared.handle.post_torrent_updates();
    Ok(())
}

/// Folder names compare without trailing separators, and without case only where the file
/// system usually ignores it (Windows, macOS).
fn same_dir(a: &str, b: &str) -> bool {
    let t = |s: &str| {
        let s = s.trim().trim_end_matches(['\\', '/']);
        if cfg!(any(windows, target_os = "macos")) { s.to_lowercase() } else { s.to_owned() }
    };
    t(a) == t(b)
}

/// Initial Seeding on or off.
pub fn super_seed(shared: &Shared, ids: &[TorrentId], on: bool) {
    for &id in ids {
        let t = shared.handle.torrent(id);
        if on {
            t.set_flags(TorrentFlags::SUPER_SEEDING);
        } else {
            t.unset_flags(TorrentFlags::SUPER_SEEDING);
        }
    }
}

/// Download in Sequential Order (`SEQUENTIAL_DOWNLOAD`) or Download First and Last Pieces
/// First (`FIRST_LAST_PIECES`) on or off for every torrent (D72); the page decides which, as
/// the GUIs' check items do (`frontend::actions::toggle_flag`).
pub fn set_flag(shared: &Shared, ids: &[TorrentId], flag: TorrentFlags, on: bool) {
    for &id in ids {
        let t = shared.handle.torrent(id);
        if on {
            t.set_flags(flag);
        } else {
            t.unset_flags(flag);
        }
    }
    shared.handle.post_torrent_updates();
}

/// The shim's `toggleSequentialDownload` / `toggleFirstLastPiecePrio`: each torrent's flag
/// flips on its own, as qBittorrent's do (not all one way, as the menu items).
pub fn toggle_each(shared: &Shared, ids: &[TorrentId], flag: TorrentFlags) {
    let had: Vec<(TorrentId, bool)> = {
        let st = shared.lock();
        ids.iter().filter_map(|&id| Some((id, st.torrents.get(&id)?.status.flags.contains(flag)))).collect()
    };
    for (id, on) in had {
        let t = shared.handle.torrent(id);
        if on {
            t.unset_flags(flag);
        } else {
            t.set_flags(flag);
        }
    }
    shared.handle.post_torrent_updates();
}

// --- Copy Magnet Link and Export .torrent (D73) -------------------------------------------------

/// Each torrent's magnet link (`frontend::export::magnet_for`), as `(hash, name, link)` in the
/// order of `ids`; with `trackers` its tracker list is asked of the engine (32 at a time within
/// one deadline, as Torrent Properties does) and a torrent whose list is late goes out without.
pub fn magnet_links(shared: &Shared, ids: &[TorrentId], trackers: bool) -> Vec<(String, String, String)> {
    let lists = if trackers { tracker_lists(shared, ids) } else { HashMap::new() };
    let st = shared.lock();
    ids.iter()
        .filter_map(|id| {
            let e = st.torrents.get(id)?;
            let list = lists.get(id).map_or(&[][..], Vec::as_slice);
            Some((e.hash.clone(), e.status.name.clone(), export::magnet_for(&e.status, list)))
        })
        .collect()
}

/// The `.torrent` file of torrent `id` and its name, asked of the engine
/// (`post_torrent_file`). 409 for a magnet whose metadata is not in yet, 404 for a torrent
/// that went away, 503 when the engine does not answer in time.
pub fn torrent_file(shared: &Shared, id: TorrentId) -> Result<(String, Arc<[u8]>), CmdError> {
    let no_metadata = || err(409, tr!(ExportNoMetadata).to_owned());
    let name = {
        let mut st = shared.lock();
        let e = st.torrents.get(&id).ok_or_else(not_found)?;
        if !e.status.has_metadata {
            return Err(no_metadata());
        }
        let name = e.status.name.clone();
        // the answer is cached for this export only (N4)
        st.want_torrent_file(id);
        name
    };
    let reply = shared.query(id, ReplyKind::TorrentFile, |h| h.torrent(id).post_torrent_file());
    let mut st = shared.lock();
    // read once: the bytes leave the cache once no other export waits, whatever the outcome
    st.torrent_file_done(id);
    match reply {
        Some(Reply::TorrentFile(Some(data))) => Ok((name, data)),
        Some(_) => Err(no_metadata()),
        None if st.torrents.contains_key(&id) => Err(err(503, "the engine did not answer in time")),
        None => Err(not_found()),
    }
}

/// The answer to an export: the `.torrent` bytes as a download named after the torrent
/// (`frontend::export::export_file_name`).
pub fn torrent_download(name: &str, data: &[u8]) -> Response {
    Response::new(200, "application/x-bittorrent", data.to_vec())
        .with_header("Content-Disposition", attachment(&export::export_file_name(name)))
}

// --- Torrent Properties (`frontend::properties`) ----------------------------------------------

/// Each torrent's tracker list, asked of the engine (outside the lock); a torrent that does not
/// answer in time is left out.
fn tracker_lists(shared: &Shared, ids: &[TorrentId]) -> HashMap<TorrentId, Vec<AnnounceEntry>> {
    shared
        .query_many(ids, ReplyKind::Trackers, |h, id| h.torrent(id).post_trackers())
        .into_iter()
        .filter_map(|(id, r)| match r {
            Reply::Trackers(list, _) => Some((id, list)),
            _ => None,
        })
        .collect()
}

/// The Properties dialog's model for `ids`, as the Win32 dialog loads it.
pub fn properties(shared: &Shared, ids: &[TorrentId]) -> Result<Properties, CmdError> {
    let trackers = tracker_lists(shared, ids);
    let st = shared.lock();
    let items: Vec<TorrentProps> = ids
        .iter()
        .filter_map(|id| {
            let e = st.torrents.get(id)?;
            Some(TorrentProps::new(&e.status, trackers.get(id).map(Vec::as_slice), &st.options))
        })
        .collect();
    if items.is_empty() {
        return Err(not_found());
    }
    Ok(Properties::load(&items, st.prefs.gui().property_defaults()))
}

fn tri_name(t: Tri) -> &'static str {
    match t {
        Tri::Off => "off",
        Tri::On => "on",
        Tri::Mixed => "mixed",
    }
}

/// `GET /pa/torrents/properties?ids=<hash>,<hash>`: the fields (text as the dialog shows it,
/// check boxes as `"on"`, `"off"` or `"mixed"`), how many torrents, and whether Initial
/// Seeding and the download order boxes can be set.
pub fn properties_json(p: &Properties) -> Json {
    let f = &p.fields;
    let fields = Json::obj()
        .with("trackers", f.trackers.as_str())
        .with("upload_kib", f.upload_kib.as_str())
        .with("download_kib", f.download_kib.as_str())
        .with("override_slots", tri_name(f.override_slots))
        .with("upload_slots", f.upload_slots.as_str())
        .with("override_goal", tri_name(f.override_goal))
        .with("goal_ratio", f.goal_ratio.as_str())
        .with("goal_minutes", f.goal_minutes.as_str())
        .with("initial_seeding", tri_name(f.initial_seeding))
        .with("dht", tri_name(f.dht))
        .with("pex", tri_name(f.pex))
        .with("sequential", tri_name(f.sequential))
        .with("first_last", tri_name(f.first_last));
    Json::obj()
        .with("count", p.count)
        .with("can_initial_seed", p.can_initial_seed)
        .with("can_sequential", p.can_sequential)
        .with("fields", fields)
}

/// The `GET`'s selection: `ids=<hash>,<hash>`, or `all=1` with the view's `category`, `label`,
/// `tag` and `search`, as a command's `{"all":true,"filter":{...}}` (the page's Ctrl+A).
fn query_selection(q: &[(String, String)]) -> Result<Selection, CmdError> {
    let get = |k: &str| q.iter().rev().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    if matches!(get("all"), Some("1" | "true")) {
        let mut f = Json::obj();
        for k in ["category", "label", "tag", "search"] {
            if let Some(v) = get(k) {
                f.set(k, v);
            }
        }
        return Selection::parse(&Json::obj().with("all", true).with("filter", f)).map_err(|e| err(400, e));
    }
    let hashes = get("ids").unwrap_or("").split(',');
    Ok(Selection::Ids(hashes.map(|h| h.trim().to_ascii_lowercase()).filter(|h| !h.is_empty()).collect()))
}

/// The `GET`'s answer: [`properties_json`], plus the torrent's `name` when there is one (the
/// page's dialog title) and whether every torrent is `finished` (a double-click opens the
/// dialog only on a torrent that is not, as in the Win32 window).
fn properties_reply(shared: &Shared, sel: &Selection) -> Result<Json, CmdError> {
    let ids = sel.resolve(&shared.lock());
    let mut out = properties_json(&properties(shared, &ids)?);
    let st = shared.lock();
    let entries: Vec<&Entry> = ids.iter().filter_map(|id| st.torrents.get(id)).collect();
    if let [one] = entries[..] {
        out.set("name", one.status.name.as_str());
    }
    out.set("finished", !entries.is_empty() && entries.iter().all(|e| e.status.is_finished));
    Ok(out)
}

/// `GET /pa/torrents/magnet`: `[{"hash", "name", "magnet"}]`, one per torrent, in the order the
/// ids were given (by name for `all=1`); 404 when the selection names none.
fn magnet_reply(shared: &Shared, sel: &Selection, trackers: bool) -> Result<Json, CmdError> {
    let mut ids = sel.resolve(&shared.lock());
    if let Selection::All(_) = sel {
        let st = shared.lock();
        let name = |id: &TorrentId| st.torrents.get(id).map(|e| e.status.name.to_lowercase());
        ids.sort_by_cached_key(name);
    }
    if ids.is_empty() {
        return Err(not_found());
    }
    let links = magnet_links(shared, &ids, trackers)
        .into_iter()
        .map(|(hash, name, magnet)| Json::obj().with("hash", hash).with("name", name).with("magnet", magnet))
        .collect();
    Ok(Json::Arr(links))
}

/// Sets the fields a partial `fields` object names (same names and values as the `GET`).
fn overlay(f: &mut Fields, body: &Json) -> Result<(), CmdError> {
    for (k, v) in body.entries() {
        let text = || v.as_str().map(str::to_owned).ok_or_else(|| err(400, format!("{k} must be a string")));
        let tri = || match v.as_str() {
            Some("on") => Ok(Tri::On),
            Some("off") => Ok(Tri::Off),
            Some("mixed") => Ok(Tri::Mixed),
            _ => match v.as_bool() {
                Some(b) => Ok(if b { Tri::On } else { Tri::Off }),
                None => Err(err(400, format!("{k} must be on, off or mixed"))),
            },
        };
        match k.as_str() {
            "trackers" => f.trackers = text()?,
            "upload_kib" => f.upload_kib = text()?,
            "download_kib" => f.download_kib = text()?,
            "upload_slots" => f.upload_slots = text()?,
            "goal_ratio" => f.goal_ratio = text()?,
            "goal_minutes" => f.goal_minutes = text()?,
            "override_slots" => f.override_slots = tri()?,
            "override_goal" => f.override_goal = tri()?,
            "initial_seeding" => f.initial_seeding = tri()?,
            "dht" => f.dht = tri()?,
            "pex" => f.pex = tri()?,
            "sequential" => f.sequential = tri()?,
            "first_last" => f.first_last = tri()?,
            _ => return Err(err(400, format!("unknown field {k}"))),
        }
    }
    Ok(())
}

fn field_name(f: Field) -> &'static str {
    match f {
        Field::Trackers => "trackers",
        Field::UploadRate => "upload_kib",
        Field::DownloadRate => "download_kib",
        Field::UploadSlots => "upload_slots",
        Field::GoalRatio => "goal_ratio",
        Field::GoalMinutes => "goal_minutes",
    }
}

/// `POST /pa/torrents/properties`: the selection plus `fields`; the fields left out stay as
/// loaded, and so what they hold stays on every torrent. 400 names the first bad field.
pub fn set_properties(shared: &Shared, ids: &[TorrentId], fields: &Json) -> Result<(), CmdError> {
    let mut p = properties(shared, ids)?;
    overlay(&mut p.fields, fields)?;
    let changes = p.changes().map_err(|e| err(400, format!("{}: {}", field_name(e.field), e.message)))?;
    apply_properties(shared, ids, &changes);
    Ok(())
}

/// The engine calls, and the seeding goal override in the stored preferences.
pub fn apply_properties(shared: &Shared, ids: &[TorrentId], changes: &Changes) {
    if changes.is_empty() {
        return;
    }
    let mut st = shared.lock();
    let defaults = st.prefs.gui().property_defaults();
    for id in ids {
        let Some(key) = st.torrents.get(id).map(|e| e.status.info_hashes.key_hex()) else { continue };
        changes.apply(&shared.handle.torrent(*id));
        changes.store(&mut st.options, &key, &defaults);
    }
    if changes.seed_goal.is_some() {
        shared.save(&mut st);
    }
}

/// The shim's `editTracker`: one URL replaced in place. 400 for a URL that is not a tracker,
/// 409 when the old one is not in the list or the new one already is.
pub fn edit_tracker(shared: &Shared, id: TorrentId, orig: &str, new: &str) -> Result<(), CmdError> {
    let new = new.trim();
    properties::parse_trackers(new)
        .ok()
        .filter(|t| t.len() == 1)
        .ok_or_else(|| err(400, "newUrl is not a valid URL"))?;
    let list = tracker_lists(shared, &[id]).remove(&id).ok_or_else(not_found)?;
    if list.iter().any(|t| t.url == new) {
        return Err(err(409, "newUrl already exists for the torrent"));
    }
    let Some(i) = list.iter().position(|t| t.url == orig.trim()) else {
        return Err(err(409, "origUrl was not found"));
    };
    let mut entries: Vec<AnnounceEntry> =
        list.iter().map(|t| AnnounceEntry::new(t.url.clone(), t.tier)).collect();
    entries[i].url = new.to_owned();
    shared.handle.torrent(id).replace_trackers(entries);
    Ok(())
}

/// The shim's `addTrackers`: each new URL in a tier of its own after the existing ones (lines
/// that are not tracker URLs are skipped, as the shim reports nothing per URL).
pub fn add_trackers(shared: &Shared, ids: &[TorrentId], urls: &str) {
    let lists = tracker_lists(shared, ids);
    let valid = |u: &&str| properties::parse_trackers(u).is_ok_and(|v| !v.is_empty());
    for &id in ids {
        let first = lists.get(&id).and_then(|l| l.iter().map(|t| t.tier).max()).map_or(0, |t| t + 1);
        let t = shared.handle.torrent(id);
        for (tier, url) in (first..).zip(urls.lines().map(str::trim).filter(valid)) {
            t.add_tracker(AnnounceEntry::new(url, tier));
        }
    }
}

/// The shim's `removeTrackers`: `urls` `|`-separated. 409 when none of them was there.
pub fn remove_trackers(shared: &Shared, ids: &[TorrentId], urls: &str) -> Result<(), CmdError> {
    let gone: HashSet<&str> = urls.split('|').map(str::trim).filter(|u| !u.is_empty()).collect();
    let mut removed = false;
    for (id, list) in tracker_lists(shared, ids) {
        if !list.iter().any(|t| gone.contains(t.url.as_str())) {
            continue;
        }
        removed = true;
        let keep = list
            .iter()
            .filter(|t| !gone.contains(t.url.as_str()))
            .map(|t| AnnounceEntry::new(t.url.clone(), t.tier))
            .collect();
        shared.handle.torrent(id).replace_trackers(keep);
    }
    if removed { Ok(()) } else { Err(err(409, "All urls were not found")) }
}

/// The shim's share limits as a torrent's own seeding goal: `ratio` (-2 the default, -1 none)
/// and `minutes` (the same); both -2 is no goal of its own.
pub fn share_goal(default: SeedGoal, ratio: f64, minutes: i64) -> Option<SeedGoal> {
    (ratio != -2.0 || minutes != -2).then(|| SeedGoal {
        ratio_pct: if ratio == -2.0 {
            default.ratio_pct
        } else {
            (ratio.max(0.0) * 100.0).round().min(1e6) as u32
        },
        minutes: if minutes == -2 { default.minutes } else { minutes.clamp(0, 1_000_000) as u32 },
    })
}

/// The shim's `setShareLimits` on the seeding goal ([`share_goal`]).
pub fn share_limits(shared: &Shared, ids: &[TorrentId], ratio: f64, minutes: i64) {
    let mut st = shared.lock();
    let goal = share_goal(st.prefs.seeding_goal.goal, ratio, minutes);
    for id in ids {
        let Some((key, hash)) = st.torrents.get(id).map(|e| (e.status.info_hashes.key_hex(), e.hash.clone()))
        else {
            continue;
        };
        SeedGoal::store_override(&mut st.options, &key, goal);
        // `ratio_limit` and `seeding_time_limit` changed: `sync/maindata` sends them again
        st.touch(&hash);
    }
    shared.save(&mut st);
}

/// The engine's file list, or the shim's 409 when the metadata is not there yet.
fn file_list(
    shared: &Shared,
    id: TorrentId,
) -> Result<std::sync::Arc<[rookparcel_core::FileEntry]>, CmdError> {
    match shared.query(id, ReplyKind::Files, |h| h.torrent(id).post_file_list()) {
        Some(Reply::Files(f)) if !f.is_empty() => Ok(f),
        _ => Err(err(409, "torrent metadata hasn't downloaded yet")),
    }
}

/// File priorities 0..7 per file index (`frontend::detail::PRIORITIES`: 7 high, 4 normal, 1
/// low, 0 don't download).
pub fn files(shared: &Shared, id: TorrentId, priorities: &[(u32, DownloadPriority)]) -> Result<(), CmdError> {
    if priorities.iter().any(|(_, p)| p.0 > 7) {
        return Err(err(400, "priority must be 0..7"));
    }
    let list = file_list(shared, id)?;
    if priorities.iter().any(|&(i, _)| i as usize >= list.len()) {
        return Err(err(409, "file id not found"));
    }
    let t = shared.handle.torrent(id);
    for &(i, p) in priorities {
        t.set_file_priority(i, p);
    }
    t.post_file_list();
    Ok(())
}

/// A file path in the API's form: `/` separators, no leading or trailing ones.
pub fn api_path(p: &str) -> String {
    p.replace('\\', "/").trim_matches('/').to_owned()
}

/// A new name: inside the save folder as a remote session's must be
/// (`util::path::is_relative_name`: relative, no empty, `.` or `..` parts), and on every
/// platform without the characters Windows forbids.
pub fn valid_new_path(p: &str) -> bool {
    rookparcel_core::util::path::is_relative_name(p)
        && !p.chars().any(|c| matches!(c, ':' | '<' | '>' | '"' | '|' | '?' | '*'))
}

/// Renames one file (`folder` false), every file under a folder (true), or whichever `old`
/// names (`None`: a file first, else a folder). Paths as the Files tab shows them, torrent
/// folder included. The rename runs in the background.
pub fn rename(
    shared: &Shared,
    id: TorrentId,
    old: &str,
    new: &str,
    folder: Option<bool>,
) -> Result<(), CmdError> {
    let absolute = new.starts_with(['/', '\\']);
    let (old, new) = (api_path(old), api_path(new));
    if absolute || !valid_new_path(&new) {
        return Err(err(409, "invalid new path"));
    }
    let files = file_list(shared, id)?;
    let paths: Vec<String> = files.iter().map(|f| api_path(&f.path)).collect();
    let folder = folder.unwrap_or_else(|| !paths.contains(&old));
    let mut todo = Vec::new();
    for (i, path) in paths.iter().enumerate() {
        let renamed = if !folder {
            (*path == old).then(|| new.clone())
        } else {
            path.strip_prefix(&old)
                .and_then(|rest| rest.strip_prefix('/'))
                .map(|rest| format!("{new}/{rest}"))
        };
        if let Some(name) = renamed {
            todo.push((i as u32, name));
        }
    }
    if todo.is_empty() {
        return Err(err(409, if folder { "no such folder" } else { "no such file" }));
    }
    // The new names must not collide with files that keep theirs.
    let moving: Vec<usize> = todo.iter().map(|&(i, _)| i as usize).collect();
    let taken = |n: &str| {
        paths.iter().enumerate().any(|(i, p)| {
            !moving.contains(&i)
                && (p == n || p.starts_with(&format!("{n}/")) || n.starts_with(&format!("{p}/")))
        })
    };
    if todo.iter().any(|(_, n)| taken(n)) {
        return Err(err(409, "new path already in use"));
    }
    let h = shared.handle.torrent(id);
    for (i, name) in todo {
        h.rename_file(i, name);
    }
    Ok(())
}

// ---- adding ------------------------------------------------------------------------------

/// What to add.
pub enum Source {
    /// A `.torrent` file's bytes and what they parsed to.
    Torrent(Vec<u8>, Box<TorrentInfo>),
    Magnet(String),
}

impl Source {
    pub fn hash(&self) -> String {
        match self {
            Source::Torrent(_, ti) => hash_of(&ti.info_hashes()),
            Source::Magnet(m) => parse_magnet_uri(m).map(|p| hash_of(&p.info_hashes)).unwrap_or_default(),
        }
    }

    /// The host's key (`InfoHashes::key_hex`, the preferences' `torrent.<key>.*`).
    pub fn key(&self) -> Option<String> {
        match self {
            Source::Torrent(_, ti) => Some(ti.info_hashes().key_hex()),
            Source::Magnet(m) => parse_magnet_uri(m).ok().map(|p| p.info_hashes.key_hex()),
        }
    }

    pub fn from_torrent_bytes(bytes: Vec<u8>) -> Result<Source, CmdError> {
        match TorrentInfo::from_bytes(&bytes) {
            Ok(ti) => Ok(Source::Torrent(bytes, Box::new(ti))),
            Err(_) => Err(err(415, "not a valid torrent file")),
        }
    }

    /// A magnet link, a bare info-hash, or an `http://` / `https://` URL to fetch a torrent
    /// from (which may redirect to a magnet, as indexers do), through the session's proxy when
    /// one is set (`FetchProxy::from_settings`, as RSS feeds).
    pub fn from_url(shared: &Shared, url: &str) -> Result<Source, CmdError> {
        let url = url.trim();
        let magnet = if url.starts_with("magnet:") { Some(url.to_owned()) } else { bare_hash_magnet(url) };
        if let Some(m) = magnet {
            return match parse_magnet_uri(&m) {
                Ok(_) => Ok(Source::Magnet(m)),
                Err(_) => Err(err(400, "invalid magnet link")),
            };
        }
        let proxy = FetchProxy::from_settings(&shared.lock().settings);
        match fetch::fetch(url, proxy) {
            Ok(fetch::Fetched::Torrent(bytes)) => {
                Source::from_torrent_bytes(bytes).map_err(|e| not_fetched(url, &e.msg))
            }
            Ok(fetch::Fetched::Magnet(m)) => match parse_magnet_uri(&m) {
                Ok(_) => Ok(Source::Magnet(m)),
                Err(_) => Err(not_fetched(url, "the URL redirected to an invalid magnet link")),
            },
            Err(fetch::Failed::Url(e)) => Err(err(400, e)),
            Err(fetch::Failed::Net(e)) => Err(not_fetched(url, &e)),
        }
    }
}

/// A URL that gave no torrent: one answer whatever happened (refused, timed out, an HTTP error,
/// not a torrent, a redirect), so the Web UI does not tell which addresses and ports answer
/// (SEC-05, SEC-26). The reason goes to the daemon's own output.
fn not_fetched(url: &str, why: &str) -> CmdError {
    eprintln!("! could not fetch {url}: {why}");
    err(400, format!("could not fetch {url}"))
}

/// A bare info-hash (40 hex or 32 base32 characters) as a magnet link.
pub fn bare_hash_magnet(s: &str) -> Option<String> {
    let hex = s.len() == 40 && s.bytes().all(|c| c.is_ascii_hexdigit());
    let b32 = s.len() == 32 && s.bytes().all(|c| c.is_ascii_alphabetic() || (b'2'..=b'7').contains(&c));
    (hex || b32).then(|| format!("magnet:?xt=urn:btih:{s}"))
}

/// The Add New Torrent dialog's choices for one add, as the JSON body (or the `options` part
/// of the multipart upload) gives them; everything optional.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AddOptions {
    /// Save In; the default download folder when empty.
    pub save: Option<String>,
    /// A new name for the torrent (renames its folder or only file on disk).
    pub name: Option<String>,
    pub label: String,
    /// "Start torrent"; the server's "start paused" preference decides when absent.
    pub start: Option<bool>,
    pub skip_check: bool,
    pub top: bool,
    /// File index to priority 0..7; files not named keep Normal.
    pub priorities: BTreeMap<u32, DownloadPriority>,
    /// "Download in sequential order" and "Download first and last pieces first" (D72).
    pub sequential: bool,
    pub first_last: bool,
    pub download_limit: u32,
    pub upload_limit: u32,
    /// The torrent's own seeding goal (the shim's `ratioLimit` / `seedingTimeLimit`).
    pub seed_goal: Option<SeedGoal>,
    /// Tags to give it (D76), made known when new; a name `tags::normalize` refuses (or a new
    /// one past `tags::MAX_TAGS`) is skipped.
    pub tags: Vec<String>,
    /// A magnet: wait for its metadata in the session, then show the dialog
    /// ([`add_awaiting`]); the other choices come with [`finish_awaiting`].
    pub dialog: bool,
}

impl AddOptions {
    pub fn parse(body: &Json) -> Result<AddOptions, &'static str> {
        let text = |k: &str| {
            body.get(k).and_then(Json::as_str).map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
        };
        let flag = |k: &str| match body.get(k) {
            None | Some(Json::Null) => Ok(None),
            Some(v) => v.as_bool().map(Some).ok_or("expected a boolean"),
        };
        let mut priorities = BTreeMap::new();
        if let Some(p) = body.get("priorities") {
            for (k, v) in p.entries() {
                let i: u32 = k.parse().map_err(|_| "priorities keys are file indices")?;
                let p = v.as_i64().filter(|p| (0..=7).contains(p)).ok_or("priority must be 0..7")?;
                priorities.insert(i, DownloadPriority(p as u8));
            }
        }
        let limit =
            |k: &str| body.get(k).and_then(Json::as_i64).map_or(0, |v| v.clamp(0, u32::MAX as i64) as u32);
        // `tags`: a list of names, or one comma-separated string; each must be a valid tag
        let tags = match body.get("tags") {
            None | Some(Json::Null) => TagNames::default(),
            Some(Json::Str(s)) => tag_names(s),
            Some(Json::Arr(v)) => {
                let names = v
                    .iter()
                    .map(|t| t.as_str().ok_or("tags must be strings"))
                    .collect::<Result<Vec<_>, _>>()?;
                TagNames::of(names)
            }
            Some(_) => return Err("tags must be a list"),
        };
        if tags.invalid {
            return Err("invalid tag");
        }
        // (each once; names past `tags::MAX_TAGS` could never be known)
        let tags = tags.names;
        Ok(AddOptions {
            save: text("save"),
            name: text("name"),
            label: text("label").unwrap_or_default(),
            start: flag("start")?,
            skip_check: flag("skip_check")?.unwrap_or(false),
            top: flag("top")?.unwrap_or(false),
            priorities,
            sequential: flag("sequential")?.unwrap_or(false),
            first_last: flag("first_last")?.unwrap_or(false),
            download_limit: limit("download_limit"),
            upload_limit: limit("upload_limit"),
            seed_goal: None,
            tags,
            dialog: flag("dialog")?.unwrap_or(false),
        })
    }
}

/// [`add`] for a torrent that must not be in the list yet (a search result, an RSS download):
/// 409 when it is listed or an add of it is still on its way to the engine, which learns of it
/// at its `TorrentAdded` (`State::reserve_add`; two such adds at once: one is refused).
pub fn add_new(shared: &Shared, source: Source, o: &AddOptions) -> Result<String, CmdError> {
    let hash = source.hash();
    if !shared.lock().reserve_add(&hash) {
        return Err(err(409, "the torrent is already in the list"));
    }
    let res = add(shared, source, o);
    if res.is_err() {
        shared.lock().adding.remove(&hash);
    }
    res
}

/// Adds one torrent through the dialog's model: the save folder remembered, the label set,
/// "Add to top of queue" applied when the engine reports it added. Returns the info-hash.
pub fn add(shared: &Shared, source: Source, o: &AddOptions) -> Result<String, CmdError> {
    let label = o.label.trim();
    if !valid_label(label) {
        return Err(err(400, "invalid label"));
    }
    if let Some(save) = &o.save {
        shared.path_policy.check(save).map_err(|why| err(400, why))?;
    }
    if let (Source::Magnet(m), true) = (&source, o.dialog) {
        return add_awaiting(shared, m.clone());
    }
    let (hash, key) = (source.hash(), source.key());
    // D74 for a `.torrent` added without priorities: the files "Do not download files named"
    // leaves out, matched on the info already parsed and outside the State lock (N3: a list of
    // patterns against a torrent of many files)
    let excluded = match &source {
        Source::Torrent(_, ti) if o.priorities.is_empty() => {
            let gui = shared.lock().prefs.gui();
            exclude::priorities(ti, &gui)
        }
        _ => None,
    };
    let mut st = shared.lock();
    let save_path = o.save.clone().unwrap_or_else(|| st.prefs.save_path.clone());
    // the fake download check (D93) on a `.torrent` from the page's Add dialog: the dialog
    // showed its findings, which only mark the torrent (with the files the user kept); not
    // hosted, whose host keeps the marks
    let fake_dialog = o.dialog && !st.hosted && st.prefs.fake_check;
    let file_priorities = match &source {
        Source::Torrent(_, ti) => file_priorities(ti, o)?,
        Source::Magnet(_) if o.priorities.is_empty() => Vec::new(),
        Source::Magnet(_) => return Err(err(400, "priorities name a file the torrent does not have")),
    };
    let choice = AddChoice {
        save_path: save_path.clone(),
        name: o.name.clone(),
        file_priorities,
        start: o.start.unwrap_or(!st.prefs.start_paused),
        skip_hash_check: o.skip_check,
        top_of_queue: o.top,
        label: label.to_owned(),
        sequential: o.sequential,
        first_last: o.first_last,
    };
    // the Preferences' per-torrent defaults first, then the dialog's choices, as the Win32 add does
    let defaults = st.prefs.gui();
    let mut fake_verdict = None;
    let (params, meta) = match source {
        Source::Torrent(bytes, ti) => {
            let mut p = AddTorrentParams::new(TorrentSource::TorrentFile(bytes), save_path.as_str());
            defaults.apply_to_new(&mut p);
            st.scheduler.apply_to_new(&mut p);
            choice.apply_to(&ti, &mut p);
            if fake_dialog {
                fake_verdict = Some(fake_hold::verdict_of(&ti, &p.file_priorities));
            }
            (p, Some(meta_of(&ti)))
        }
        Source::Magnet(m) => {
            let mut p = AddTorrentParams::new(TorrentSource::Magnet(m), save_path.as_str());
            defaults.apply_to_new(&mut p);
            st.scheduler.apply_to_new(&mut p);
            // no metadata yet: the choice's flags and name, and no renames
            choice.apply_to(&TorrentInfo::default(), &mut p);
            p.renamed_files.clear();
            (p, None)
        }
    };
    let mut params = params;
    params.download_limit = o.download_limit;
    params.upload_limit = o.upload_limit;
    // D74: an add that names no priorities (the shim, the page with its dialog off, a URL, RSS,
    // the auto-load folder, a search result) leaves out the files "Do not download files named"
    // matches: a `.torrent`'s now, a magnet's once its metadata has arrived (`State::excluded`).
    // The page's Add dialog sends the priorities its user chose, which stand.
    if let (Some(v), true) = (excluded, params.file_priorities.is_empty()) {
        // a `.torrent`'s, found above without the lock (as `exclude::apply_to_new` would)
        params.file_priorities = v;
    } else if o.priorities.is_empty() && matches!(params.source, TorrentSource::Magnet(_)) {
        // a magnet of a torrent the session has already (restored, or waiting for the page's
        // dialog) leaves that torrent's files alone
        let st = &mut *st;
        let torrents = &st.torrents;
        st.excluded.add(&mut params, &defaults, |h| {
            torrents.values().any(|e| exclude::same_torrent(&e.status.info_hashes, h))
        });
        // kept over a restart, but not by a hosted Web UI (saved below)
        if !st.hosted {
            st.excluded.save(&mut st.options);
        }
    }
    // the fake download check (D93), after D74 (whose files do not count): an add without the
    // dialog (the shim, the page with its dialog off, a URL, RSS, the auto-load folder, a search
    // result) is checked now, a magnet once its files are known; a held `.torrent` is added
    // stopped in upload mode. Hosted, the check runs here the same way and its mark goes into
    // the host's preferences (`torrent.<key>.fake`), where the host takes it over
    // (`Checks::adopt`): the torrent waits or is held in upload mode whichever comes first.
    if let (Some(v), Some(key)) = (fake_verdict, &key) {
        st.checks.record(key, None, v, params.file_priorities.clone());
    } else if !o.dialog && !st.hosted {
        let st = &mut *st;
        let torrents = &st.torrents;
        st.checks.on_add(&mut params, &defaults, |h| {
            torrents.values().any(|e| exclude::same_torrent(&e.status.info_hashes, h))
        });
    } else if !o.dialog && st.hosted {
        let st = &mut *st;
        let torrents = &st.torrents;
        let mut here = fake_hold::Checks::new();
        here.on_add(&mut params, &defaults, |h| {
            torrents.values().any(|e| exclude::same_torrent(&e.status.info_hashes, h))
        });
        if let Some((key, value)) = key.as_ref().and_then(|k| here.stored(k).map(|v| (k, v))) {
            st.options.set(&format!("torrent.{key}.fake"), value);
        }
    }
    if !st.hosted {
        let st = &mut *st;
        st.checks.save(&mut st.options);
    }
    if !label.is_empty() {
        st.set_label_keyed(&hash, key.as_deref(), label);
    }
    if !o.tags.is_empty() {
        // `torrent.<key>.tags`, taken at its first sight (a refused name is skipped)
        let _ = st.add_tags_keyed(&hash, key.as_deref(), &o.tags);
    }
    if let (Some(goal), Some(key)) = (o.seed_goal, &key) {
        SeedGoal::store_override(&mut st.options, key, Some(goal));
    }
    if let Some(m) = meta {
        st.meta.insert(hash.clone(), m);
    }
    if choice.top_of_queue {
        st.pending_top.insert(hash.clone());
    }
    add::remember_dir(&mut st.options, &save_path);
    shared.save(&mut st);
    // a `.torrent`'s copy is stored once the engine has it (Directories > Store .torrents in)
    let folders = st.prefs.torrent_folders.clone();
    st.torrent_files.adding(&folders, &params);
    // on its way: an add that must be new ([`add_new`]) refuses it until it is listed
    if !hash.is_empty() && !st.by_hash.contains_key(&hash) {
        st.adding.insert(hash.clone(), std::time::Instant::now());
    }
    drop(st);
    shared.handle.add_torrent(params);
    // Ask for the new torrent's status now rather than at the next refresh.
    shared.handle.post_torrent_updates();
    Ok(hash)
}

/// The dialog's priorities for every file of `ti` (Normal where not named, pad files never);
/// empty when none were given ([`add`] then applies "Do not download files named", D74).
fn file_priorities(ti: &TorrentInfo, o: &AddOptions) -> Result<Vec<DownloadPriority>, CmdError> {
    if o.priorities.is_empty() {
        return Ok(Vec::new());
    }
    let fs = ti.files();
    if o.priorities.keys().any(|&i| i as usize >= fs.num_files()) {
        return Err(err(400, "priorities name a file the torrent does not have"));
    }
    Ok((0..fs.num_files())
        .map(|i| match fs.pad_file_at(i) {
            true => DownloadPriority::DONT_DOWNLOAD,
            false => o.priorities.get(&(i as u32)).copied().unwrap_or(DownloadPriority::NORMAL),
        })
        .collect())
}

/// A magnet for the Add dialog: it joins the session in upload mode (fetching its metadata,
/// writing nothing) and outside the queue; once the engine hands out its file list the tick's
/// `adds` changes and `GET /pa/add` lists it as `ready`. Returns the info-hash.
pub fn add_awaiting(shared: &Shared, uri: String) -> Result<String, CmdError> {
    let m = parse_magnet_uri(&uri).map_err(|_| err(400, "invalid magnet link"))?;
    let (hash, key) = (hash_of(&m.info_hashes), m.info_hashes.key_hex());
    let mut st = shared.lock();
    // (listed, or a repeated add before the engine reported the first)
    if !st.reserve_add(&hash) {
        return Err(err(409, "the torrent is already in the list"));
    }
    let save_path = st.prefs.save_path.clone();
    let mut p = AddTorrentParams::new(TorrentSource::Magnet(uri), save_path.as_str());
    st.prefs.gui().apply_to_new(&mut p);
    st.scheduler.apply_to_new(&mut p);
    AwaitingMetadata::prepare(&mut p);
    let s = &mut *st;
    s.torrent_files.adding(&s.prefs.torrent_folders, &p);
    s.awaiting.insert(&mut s.options, &key, &save_path);
    s.adds_version += 1;
    shared.save(&mut st);
    drop(st);
    shared.handle.add_torrent(p);
    shared.handle.post_torrent_updates();
    Ok(hash)
}

/// The waiting magnet whose torrent has `hash`, once its metadata is known: its key.
fn ready_key(st: &State, hash: &str) -> Option<String> {
    st.awaiting.ready().into_iter().find(|k| {
        let id = st.awaiting.get(k).and_then(|w| w.id);
        id.and_then(|id| st.torrents.get(&id)).is_some_and(|e| e.hash == hash)
    })
}

/// `GET /pa/add`'s `ready`: the magnets whose dialog can open, as `{"hash", "name"}`.
pub fn ready_adds(st: &State) -> Json {
    let mut out = Vec::new();
    for k in st.awaiting.ready() {
        let Some(w) = st.awaiting.get(&k) else { continue };
        let (Some(id), Some(ti)) = (w.id, &w.ti) else { continue };
        let Some(e) = st.torrents.get(&id) else { continue };
        out.push(Json::obj().with("hash", e.hash.as_str()).with("name", ti.name()));
    }
    Json::Arr(out)
}

/// `GET /pa/torrent-info?hash=`: the dialog's Torrent Contents for a waiting magnet.
pub fn awaiting_info(st: &State, hash: &str) -> Result<Json, CmdError> {
    let key = ready_key(st, hash).ok_or_else(|| err(404, "no magnet waiting for the Add dialog"))?;
    let ti = st.awaiting.get(&key).and_then(|w| w.ti.clone()).expect("ready");
    Ok(torrent_info(&ti, &st.prefs.gui()))
}

/// `POST /pa/add` with a waiting magnet's `hash`: OK gives the torrent the dialog's choices
/// (`frontend::add::AddChoice::apply_to_torrent`); `cancel` removes it with its part file.
pub fn finish_awaiting(shared: &Shared, hash: &str, o: &AddOptions, cancel: bool) -> Result<(), CmdError> {
    let label = o.label.trim();
    if !valid_label(label) {
        return Err(err(400, "invalid label"));
    }
    if let Some(save) = &o.save {
        shared.path_policy.check(save).map_err(|why| err(400, why))?;
    }
    let mut st = shared.lock();
    let key = ready_key(&st, hash).ok_or_else(|| err(404, "no magnet waiting for the Add dialog"))?;
    let w = st.awaiting.get(&key).cloned().expect("ready");
    let (id, ti) = (w.id.expect("ready"), w.ti.expect("ready"));
    let h = shared.handle.torrent(id);
    if cancel {
        let s = &mut *st;
        s.awaiting.cancel(id);
        s.awaiting.finish(&mut s.options, &key);
        s.adds_version += 1;
        shared.save(&mut st);
        drop(st);
        shared.handle.remove_torrent(id, RemoveFlags::DELETE_PARTFILE);
        return Ok(());
    }
    let save_path = o.save.clone().unwrap_or_else(|| w.save_path.clone());
    let choice = AddChoice {
        save_path: save_path.clone(),
        name: o.name.clone(),
        file_priorities: file_priorities(&ti, o)?,
        start: o.start.unwrap_or(!st.prefs.start_paused),
        skip_hash_check: false,
        top_of_queue: o.top,
        label: label.to_owned(),
        sequential: o.sequential,
        first_last: o.first_last,
    };
    if !label.is_empty() {
        st.set_label(hash, label);
    }
    if !o.tags.is_empty() {
        let key = st.key_of(hash);
        let _ = st.add_tags_keyed(hash, key.as_deref(), &o.tags);
    }
    st.meta.insert(hash.to_owned(), meta_of(&ti));
    // the fake download check (D93): the dialog showed its findings, which only mark the
    // torrent, with the files the user kept
    if !st.hosted && st.prefs.fake_check {
        let v = fake_hold::verdict_of(&ti, &choice.file_priorities);
        let s = &mut *st;
        s.checks.record(&key, Some(id), v, choice.file_priorities.clone());
        s.checks.save(&mut s.options);
        st.touch(hash);
    }
    let seed_only = st.scheduler.mode() == Mode::SeedOnly;
    let s = &mut *st;
    s.awaiting.finish(&mut s.options, &key);
    s.adds_version += 1;
    add::remember_dir(&mut s.options, &save_path);
    shared.save(&mut st);
    drop(st);
    if o.download_limit > 0 {
        h.set_download_limit(o.download_limit);
    }
    if o.upload_limit > 0 {
        h.set_upload_limit(o.upload_limit);
    }
    choice.apply_to_torrent(&h, &ti, &w.save_path, seed_only);
    shared.handle.post_torrent_updates();
    Ok(())
}

/// `GET /pa/suspicious?hash=`: Why Suspicious? (D93) as every interface shows it: `title`,
/// `heading`, `reasons`, `note`, `choices` as `[id, label]` (the last one the window's cancel
/// answer), `confirm` (Download Anyway's question). Hosted, the reasons come from the file list:
/// 503 until the engine sent it (asked for now), the page asks again.
pub fn suspicious(shared: &Shared, hash: &str) -> Result<Json, CmdError> {
    let st = shared.lock();
    let id = st.by_hash.get(hash).copied().ok_or_else(not_found)?;
    let e = &st.torrents[&id];
    if st.fake_mark(e).is_none() {
        return Err(err(404, "the torrent is not suspicious"));
    }
    let Some(r) = st.fake_review(e) else {
        drop(st);
        shared.handle.torrent(id).post_file_list();
        return Err(err(503, "the file list is on its way"));
    };
    let choices =
        r.choices.iter().map(|(c, label)| Json::Arr(vec![c.id().into(), (*label).into()])).collect();
    Ok(Json::obj()
        .with("title", tr!(FcTitle))
        .with("heading", r.heading.as_str())
        .with("reasons", Json::Arr(r.reasons.iter().map(|s| Json::Str(s.clone())).collect()))
        .with("note", tr!(FcNote))
        .with("choices", Json::Arr(choices))
        .with("confirm", r.confirm_anyway())
        .with("held", r.held)
        .with("files_label", r.files_label())
        .with("files", Json::Arr(r.files.iter().map(|f| Json::Str(f.line())).collect()))
        .with(
            "files_more",
            if r.more > 0 { Json::Str(tr!(FcMoreFiles, count = r.more)) } else { Json::Null },
        ))
}

/// `POST /pa/suspicious`: Why Suspicious?'s answer (D93). Skip Flagged Files and Download Anyway
/// let a held torrent go (it starts, its pause mark gone), Clear takes a mark off, Remove
/// removes the torrent and keeps its files (nothing of a held one was downloaded). Hosted, the
/// choice goes to the host in its preferences (`fake_hold::web_choice_value`), which carries it
/// out and writes the mark back.
pub fn choose_suspicious(shared: &Shared, hash: &str, choice: fake_hold::Choice) -> Result<(), CmdError> {
    use fake_hold::Choice;
    let mut st = shared.lock();
    let id = st.by_hash.get(hash).copied().ok_or_else(not_found)?;
    if st.fake_mark(&st.torrents[&id]).is_none() {
        return Err(err(404, "the torrent is not suspicious"));
    }
    match choice {
        Choice::Close => return Ok(()),
        Choice::Remove => {
            drop(st);
            shared.handle.remove_torrent(id, RemoveFlags::DELETE_PARTFILE);
            return Ok(());
        }
        _ => {}
    }
    if st.hosted {
        let key = format!("torrent.{}.fake", st.torrents[&id].status.info_hashes.key_hex());
        let value = fake_hold::web_choice_value(choice).expect("Skip, Anyway or Clear");
        st.options.set(&key, value);
        shared.save(&mut st);
        return Ok(());
    }
    let seed_only = st.scheduler.mode() == Mode::SeedOnly;
    if !st.checks.choose(id, choice, &shared.handle, seed_only) {
        return Err(err(409, "the choice does not apply to this torrent"));
    }
    if choice != Choice::Clear {
        // let go: the user's Pause mark goes with the hold, as Start would take it off
        st.set_user_paused(hash, false);
    }
    let s = &mut *st;
    s.checks.save(&mut s.options);
    st.touch(hash);
    shared.save(&mut st);
    drop(st);
    shared.handle.post_torrent_updates();
    Ok(())
}

/// The private flag, comment, creator and creation date of torrent `id` for the Properties
/// pages (`torrents/properties`, the General tab): from [`State::meta`], else asked of the
/// engine (`TorrentHandle::metadata`, which also knows torrents restored from the state
/// directory) and kept there, so each torrent is asked once. The default (not private, no
/// text) while the torrent has no metadata, or when the engine cannot say.
pub fn meta(shared: &Shared, id: TorrentId) -> Meta {
    let hash = {
        let st = shared.lock();
        let Some(e) = st.torrents.get(&id) else { return Meta::default() };
        if let Some(m) = st.meta.get(&e.hash) {
            return m.clone();
        }
        if !e.status.has_metadata {
            return Meta::default();
        }
        e.hash.clone()
    };
    let Some(m) = shared.handle.torrent(id).metadata() else { return Meta::default() };
    let m = Meta {
        comment: m.comment,
        created_by: m.created_by,
        creation_date: m.creation_date,
        private: m.private,
    };
    let mut st = shared.lock();
    if st.by_hash.get(&hash) == Some(&id) {
        // the list's `private` field changes with it
        if m.private {
            st.touch(&hash);
        }
        st.meta.insert(hash, m.clone());
    }
    m
}

pub fn meta_of(ti: &TorrentInfo) -> Meta {
    Meta {
        comment: ti.comment().to_owned(),
        created_by: ti.creator().to_owned(),
        creation_date: ti.creation_date(),
        private: ti.is_private(),
    }
}

/// The Save In list: the default download folder, then the recent ones.
pub fn save_in(st: &State) -> Vec<String> {
    add::save_in_choices(&st.prefs.save_path, &add::recent_dirs(&st.options))
}

/// A preview never reserves the hash, changes labels or creates directories. Recheck
/// the actual wanted files, including edits made after the initial preview.
fn batch_preview(
    shared: &Shared,
    ti: &TorrentInfo,
    o: &AddOptions,
) -> Result<(GuiOptions, rookparcel_core::remote::BatchReply), CmdError> {
    let (gui, duplicate) = {
        let st = shared.lock();
        (st.prefs.gui(), st.listed_or_adding(&hash_of(&ti.info_hashes())))
    };
    let priorities = if o.priorities.is_empty() {
        let fs = ti.files();
        let excluded = exclude::excluded(ti, &gui);
        (0..fs.num_files())
            .map(|i| {
                if excluded[i] || fs.pad_file_at(i) {
                    DownloadPriority::DONT_DOWNLOAD
                } else {
                    DownloadPriority::NORMAL
                }
            })
            .collect()
    } else {
        file_priorities(ti, o)?
    };
    let held = gui.fake_check
        && fake_hold::verdict_of(ti, &priorities).level()
            == Some(rookparcel_frontend::fake_check::Level::Hold);
    Ok((gui, rookparcel_core::remote::BatchReply { duplicate, held, priorities, error: String::new() }))
}

/// Desktop batch requests use the same path policy, hash reservation, scheduler,
/// label persistence and fake-download checks as Web UI batches.
pub(super) fn remote_batch(
    shared: &Shared,
    r: rookparcel_core::remote::BatchRequest,
) -> Result<rookparcel_core::remote::BatchReply, CmdError> {
    if r.bytes.len() > shared.limits.max_body {
        return Err(err(413, "torrent file too large"));
    }
    if r.name.as_deref().is_some_and(|s| !rookparcel_core::util::path::is_relative_name(s)) {
        return Err(err(400, rookparcel_core::remote::NAME_REFUSED));
    }
    let source = Source::from_torrent_bytes(r.bytes)?;
    let Source::Torrent(_, ti) = &source else { unreachable!() };
    if (!r.priorities.is_empty() && r.priorities.len() != ti.files().num_files())
        || r.priorities.iter().any(|p| p.0 > 7)
    {
        return Err(err(400, "invalid file priorities"));
    }
    let o = AddOptions {
        save: (!r.save.trim().is_empty()).then_some(r.save),
        label: r.label,
        name: r.name,
        start: Some(r.start),
        top: r.top,
        skip_check: r.skip,
        sequential: r.sequential,
        first_last: r.first_last,
        priorities: r.priorities.into_iter().enumerate().map(|(i, p)| (i as u32, p)).collect(),
        ..Default::default()
    };
    let (_, mut reply) = batch_preview(shared, ti, &o)?;
    if r.commit && !reply.duplicate {
        reply.priorities.clear();
        add_new(shared, source, &o)?;
    }
    Ok(reply)
}

/// `/pa/torrent-info`: the Add dialog's Torrent Contents for a `.torrent` without adding it:
/// name, comment, created_by, size (bytes and text), date (Unix and text), private, hash, and
/// the files as `{"i": engine index, "path": below the torrent's folder, "size", "text"}`, pad
/// files left out, so the page builds the same tree `frontend::add::FileTree` would; a file
/// "Do not download files named" leaves out (D74, `gui`) has `"excluded": true` and starts
/// unchecked. `collapsed` is Preferences' "Show the folders collapsed" (issue #22).
pub fn torrent_info(ti: &TorrentInfo, gui: &GuiOptions) -> Json {
    torrent_details(ti, gui, false)
}

fn torrent_details(ti: &TorrentInfo, gui: &GuiOptions, batch: bool) -> Json {
    let fs = ti.files();
    let excluded = exclude::excluded(ti, gui);
    // the fake download check's warning (D93): it only informs; the files a hold names start
    // unchecked when the rest passes, and OK says Download Anyway while one of them is ticked
    let exclude_list = if gui.exclude_names { gui.exclude_list.as_str() } else { "" };
    let warning = if gui.fake_check { fake_hold::add_warning(ti, exclude_list) } else { None };
    // by index: a torrent may have 100,000 files, every one of them flagged
    let mask = |list: &[usize]| {
        let mut m = vec![false; fs.num_files()];
        for &i in list {
            if let Some(b) = m.get_mut(i) {
                *b = true;
            }
        }
        m
    };
    let (unchecked, flagged) = match &warning {
        Some(w) => (mask(&w.unchecked), mask(&w.held)),
        None => (Vec::new(), Vec::new()),
    };
    let mut files = Vec::new();
    for i in 0..fs.num_files() {
        if fs.pad_file_at(i) {
            continue;
        }
        let path = fs.file_path(i, "");
        let mut parts: Vec<&str> = path.split(['/', '\\']).filter(|s| !s.is_empty()).collect();
        if parts.len() > 1 {
            parts.remove(0);
        }
        let mut file = Json::obj()
            .with("i", i)
            .with("path", parts.join("/"))
            .with("size", fs.file_size(i))
            .with("text", fmt::size(fs.file_size(i)));
        if excluded.get(i).copied().unwrap_or(false) {
            file.set("excluded", true);
        }
        if !batch && unchecked.get(i).copied().unwrap_or(false) {
            file.set("excluded", true);
        }
        if flagged.get(i).copied().unwrap_or(false) {
            file.set("flagged", true);
        }
        files.push(file);
    }
    let total: u64 = (0..fs.num_files()).filter(|&i| !fs.pad_file_at(i)).map(|i| fs.file_size(i)).sum();
    let fake = match &warning {
        Some(w) => Json::obj()
            .with("intro", w.intro())
            .with("reasons", Json::Arr(w.verdict.sorted().iter().map(|f| Json::Str(f.text())).collect())),
        None => Json::Null,
    };
    Json::obj()
        .with("fake", fake)
        .with("collapsed", gui.add_collapsed)
        .with("name", ti.name())
        .with("comment", ti.comment())
        .with("created_by", ti.creator())
        .with("size", total)
        .with("size_text", fmt::size(total))
        .with("date", ti.creation_date().map_or(Json::Null, Json::from))
        .with("date_text", ti.creation_date().map(fmt::date_time).unwrap_or_default())
        .with("private", ti.is_private())
        .with("hash", hash_of(&ti.info_hashes()))
        .with("files", Json::Arr(files))
}

// ---- the session ---------------------------------------------------------------------------

/// `GET /pa/session/limits`: the global limits in bytes per second (0 unlimited) and whether
/// the alternative ones are in force.
pub fn session_limits(st: &State) -> Json {
    Json::obj()
        .with("down", st.prefs.dl_limit)
        .with("up", st.prefs.up_limit)
        .with("alt", st.prefs.alt_enabled)
        .with("alt_down", st.prefs.alt_dl_limit)
        .with("alt_up", st.prefs.alt_up_limit)
}

/// `GET /pa/session/stats`: the Statistics window's lines (D65) as the desktop clients show
/// them, translated and formatted here: `{"rows": [{"h": heading} | {"l": label, "v": value}]}`.
/// The number and order of the rows never change, so the page fills its list once and only
/// changes the values after that.
pub fn session_stats(st: &State) -> Json {
    use rookparcel_frontend::statistics::{Row, rows};
    let rows = rows(&st.stats)
        .into_iter()
        .map(|row| match row {
            Row::Heading(text) => Json::obj().with("h", text),
            Row::Value { label, value } => Json::obj().with("l", label).with("v", value),
        })
        .collect();
    Json::obj().with("rows", Json::Arr(rows))
}

/// The bars the Transfer Cap page's chart shows: the last month.
const USAGE_CHART_DAYS: usize = 31;

/// `GET /pa/session/usage` (D108; with `?graph=`, see [`session_usage_graph`]): the cap as last reported (`enabled`, `stopped`,
/// `overridden`), the page's `lines` (`transfer_cap::usage_lines`) and `chart`
/// (`transfer_cap::chart` over the last [`USAGE_CHART_DAYS`] days: `days` of `date`, `up`,
/// `down`, `in` (in the cap's period), `run` (the period's running total) and `tip`; `limit`
/// (0 when off), `limit_text` and `top`, the bytes the chart's height stands for).
pub fn session_usage(st: &State) -> Json {
    use rookparcel_frontend::transfer_cap as cap;
    // this server's own (a process may hold several in tests; the frontend's copy is one)
    let c = st.stats.transfer_cap;
    let history = &st.usage_history;
    let lines = cap::usage_lines(&c, history, &st.settings).into_iter().map(Json::from).collect();
    let chart = cap::chart(history, &c, st.settings.transfer_cap_type, cap::today(), USAGE_CHART_DAYS);
    Json::obj()
        .with("enabled", c.enabled)
        .with("stopped", c.stopped)
        .with("overridden", c.overridden)
        .with("lines", Json::Arr(lines))
        .with("chart", chart_json(&chart))
}

/// A [`rookparcel_frontend::transfer_cap::Chart`] as the page draws it (see [`session_usage`]).
fn chart_json(chart: &rookparcel_frontend::transfer_cap::Chart) -> Json {
    use rookparcel_frontend::transfer_cap as cap;
    let days = chart
        .days
        .iter()
        .map(|d| {
            let mut tip = format!(
                "{}\n{}\n{}",
                fmt::date(d.day),
                tr!(CapUploaded, size = fmt::size(d.up)),
                tr!(CapDownloaded, size = fmt::size(d.down))
            );
            if d.in_period && chart.limit > 0 {
                let used = rookparcel_core::CapStatus {
                    enabled: true,
                    used: d.running,
                    limit: chart.limit,
                    ..Default::default()
                };
                tip = format!("{tip}\n{}", cap::used_text(&used));
            }
            Json::obj()
                .with("date", fmt::date(d.day))
                .with("up", d.up)
                .with("down", d.down)
                .with("in", d.in_period)
                .with("run", d.running)
                .with("tip", tip)
        })
        .collect();
    Json::obj()
        .with("days", Json::Arr(days))
        .with("limit", chart.limit)
        .with("limit_text", if chart.limit > 0 { fmt::size(chart.limit) } else { String::new() })
        .with("top", chart.top)
}

/// `GET /pa/session/usage?graph=cap|history`: the Speed tab's graph (`transfer_cap::speed_chart`):
/// `chart` as in [`session_usage`] (`null` for Transfer Cap while the cap is off) and `text`,
/// what the tab shows then (the cap is off).
pub fn session_usage_graph(st: &State, graph: rookparcel_frontend::transfer_cap::SpeedGraph) -> Json {
    use rookparcel_frontend::transfer_cap as cap;
    let chart = cap::speed_chart(
        graph,
        &st.usage_history,
        &st.stats.transfer_cap,
        st.settings.transfer_cap_type,
        cap::today(),
    );
    Json::obj().with("chart", chart.as_ref().map_or(Json::Null, chart_json)).with("text", tr!(CapOff))
}

/// `POST /pa/session/limits`: `alt` switches the alternative limits on or off, `down` / `up`
/// set the limits of the mode in force after that, `alt_down` / `alt_up` the alternative ones
/// explicitly; each optional.
pub fn set_session_limits(shared: &Shared, body: &Json) -> Result<(), CmdError> {
    let rate = |k: &str| match body.get(k) {
        None | Some(Json::Null) => Ok(None),
        Some(v) => v
            .as_i64()
            .filter(|&n| n >= 0)
            .map(|n| Some(n.min(u32::MAX as i64) as u32))
            .ok_or(err(400, format!("{k} must be a non-negative number"))),
    };
    let (down, up, alt_down, alt_up) = (rate("down")?, rate("up")?, rate("alt_down")?, rate("alt_up")?);
    let alt = match body.get("alt") {
        None | Some(Json::Null) => None,
        Some(v) => Some(v.as_bool().ok_or(err(400, "alt must be a boolean"))?),
    };
    let mut st = shared.lock();
    if st.hosted {
        // no alternative limits; the normal ones take the Preferences' path, so the host gets
        // them as `lt.download_rate_limit` / `lt.upload_rate_limit`
        if alt == Some(true) || alt_down.is_some() || alt_up.is_some() {
            return Err(err(409, prefs::HOSTED_NO_ALT));
        }
        return set_normal_limits(shared, &mut st, down, up);
    }
    if let Some(a) = alt {
        st.prefs.alt_enabled = a;
    }
    let in_alt = st.prefs.alt_enabled;
    if let Some(d) = down {
        if in_alt { st.prefs.alt_dl_limit = d } else { st.prefs.dl_limit = d }
    }
    if let Some(u) = up {
        if in_alt { st.prefs.alt_up_limit = u } else { st.prefs.up_limit = u }
    }
    if let Some(d) = alt_down {
        st.prefs.alt_dl_limit = d;
    }
    if let Some(u) = alt_up {
        st.prefs.alt_up_limit = u;
    }
    shared.apply_limits(&mut st);
    Ok(())
}

/// Hosted: the normal global limits set through the Preferences' commit (stored in the mirror
/// and journaled to the host, nothing sent to the engine).
pub fn set_normal_limits(
    shared: &Shared,
    st: &mut State,
    down: Option<u32>,
    up: Option<u32>,
) -> Result<(), CmdError> {
    let changes: Vec<prefs::Change> = [("download_rate_limit", down), ("upload_rate_limit", up)]
        .into_iter()
        .filter_map(|(id, v)| {
            Some((prefs::find(id)?, rookparcel_frontend::settings::Value::Int(i64::from(v?))))
        })
        .collect();
    if changes.is_empty() {
        return Ok(());
    }
    prefs::commit(shared, st, &changes).map_err(|(field, why)| err(400, format!("{field}: {why}")))
}

// ---- the native endpoints -------------------------------------------------------------------

fn json_error(e: CmdError) -> Response {
    Response::new(e.status, "application/json", Json::obj().with("error", e.msg.as_str()).to_json())
}

fn no_content() -> Response {
    Response::new(204, "", "")
}

/// The CSRF rule of the native commands: the custom header, besides the shim's `Origin` check
/// (which `api.rs` applies to every `/pa/` request).
pub fn csrf_header_ok(head: &Head) -> bool {
    head.header(CSRF_HEADER).is_some_and(|v| {
        v.trim().eq_ignore_ascii_case(CSRF_VALUE) || v.trim().eq_ignore_ascii_case(OLD_CSRF_VALUE)
    })
}

/// The JSON body of a native command (an object), or the error response.
fn json_body(req: &Request) -> Result<Json, CmdError> {
    let (kind, _) = parse_header_params(req.head.header("content-type").unwrap_or(""));
    if !req.body.is_empty() && kind != "application/json" {
        return Err(err(415, "expected application/json"));
    }
    if req.body.is_empty() {
        return Ok(Json::obj());
    }
    let text = std::str::from_utf8(&req.body).map_err(|_| err(400, "body is not UTF-8"))?;
    match json::parse(text) {
        Ok(v @ Json::Obj(_)) => Ok(v),
        Ok(_) => Err(err(400, "expected a JSON object")),
        Err(e) => Err(err(400, format!("bad json: {e}"))),
    }
}

/// A multipart upload: the `.torrent` parts (any part with a file name) and the JSON
/// `options` part, if one.
fn multipart_body(req: &Request) -> Result<(Vec<Part>, Json), CmdError> {
    let ct = req.head.header("content-type").unwrap_or("");
    let boundary = multipart_boundary(ct).ok_or_else(|| err(415, "expected multipart/form-data"))?;
    let parts = parse_multipart(&req.body, &boundary).map_err(|e| err(400, e))?;
    let mut files = Vec::new();
    let mut options = Json::obj();
    for part in parts {
        if part.filename.is_some() {
            files.push(part);
        } else if part.name == "options" {
            let text = String::from_utf8_lossy(&part.data);
            options = match json::parse(&text) {
                Ok(v @ Json::Obj(_)) => v,
                _ => return Err(err(400, "options must be a JSON object")),
            };
        }
    }
    Ok((files, options))
}

/// Answers a `/pa/...` request (`endpoint` is the path after `/pa/`), authenticated already.
/// `key` is the requester's session.
pub fn serve(shared: &Shared, endpoint: &str, req: &Request, key: &str) -> Response {
    match serve_inner(shared, endpoint, req, key) {
        Ok(r) => r,
        Err(e) => json_error(e),
    }
}

fn serve_inner(shared: &Shared, endpoint: &str, req: &Request, key: &str) -> Result<Response, CmdError> {
    let read = matches!(req.head.method.as_str(), "GET" | "HEAD");
    // the RSS Downloader's own (`rss.rs`)
    if let Some(rest) = endpoint.strip_prefix("rss").filter(|r| r.is_empty() || r.starts_with('/')) {
        if read {
            return super::rss::serve(shared, rest, req, None);
        }
        if !csrf_header_ok(&req.head) {
            return Err(err(403, format!("missing X-Requested-With: {CSRF_VALUE} header")));
        }
        return super::rss::serve(shared, rest, req, Some(json_body(req)?));
    }
    // the torrent search's (`search.rs`)
    if let Some(rest) = endpoint.strip_prefix("search").filter(|r| r.is_empty() || r.starts_with('/')) {
        let local = super::api::is_local(&req.head, req.peer);
        let ip = super::api::client_ip(&req.head, req.peer);
        if read {
            return super::search::serve(shared, rest, None, key, ip, local);
        }
        if !csrf_header_ok(&req.head) {
            return Err(err(403, format!("missing X-Requested-With: {CSRF_VALUE} header")));
        }
        return super::search::serve(shared, rest, Some(json_body(req)?), key, ip, local);
    }
    if read {
        return match endpoint {
            "session/limits" => Ok(Response::json(&session_limits(&shared.lock()))),
            "session/stats" => Ok(Response::json(&session_stats(&shared.lock()))),
            // the transfer cap's usage lines and chart (D108): asks the engine for the history
            // again and answers with what it last sent, so a page that polls stays current
            "session/usage" => {
                use rookparcel_frontend::transfer_cap::SpeedGraph;
                let q = parse_urlencoded(req.head.query.as_bytes());
                let graph = match q.iter().find(|(k, _)| k == "graph").map(|(_, v)| v.as_str()) {
                    None => None,
                    Some("cap") => Some(SpeedGraph::Cap),
                    Some("history") => Some(SpeedGraph::History),
                    Some(_) => return Err(err(400, "graph must be cap or history")),
                };
                shared.handle.post_usage_history();
                Ok(Response::json(&match graph {
                    None => session_usage(&shared.lock()),
                    Some(g) => session_usage_graph(&shared.lock(), g),
                }))
            }
            // the known tags (D76), in order
            "tags" => {
                let st = shared.lock();
                let names: Vec<Json> = st.tags.iter().map(|t| Json::Str(t.clone())).collect();
                Ok(Response::json(&Json::obj().with("tags", Json::Arr(names)).with("max", tags::MAX_TAGS)))
            }
            "add" => {
                let st = shared.lock();
                let labels: Vec<Json> = st.categories.keys().map(|l| Json::Str(l.clone())).collect();
                let dirs: Vec<Json> = save_in(&st).into_iter().map(Json::Str).collect();
                Ok(Response::json(
                    &Json::obj()
                        .with("save_in", Json::Arr(dirs))
                        .with("labels", Json::Arr(labels))
                        .with("start", !st.prefs.start_paused)
                        .with("show_dialog", st.prefs.show_add_dialog)
                        .with("show_batch", st.prefs.show_batch_dialog)
                        .with("ready", ready_adds(&st)),
                ))
            }
            "torrent-info" => {
                let q = parse_urlencoded(req.head.query.as_bytes());
                let hash = q.iter().find(|(k, _)| k == "hash").map(|(_, v)| v.as_str()).unwrap_or_default();
                Ok(Response::json(&awaiting_info(&shared.lock(), hash)?))
            }
            // Why Suspicious? (D93) for a held or marked torrent
            "suspicious" => {
                let q = parse_urlencoded(req.head.query.as_bytes());
                let hash = q.iter().find(|(k, _)| k == "hash").map(|(_, v)| v.trim().to_ascii_lowercase());
                Ok(Response::json(&suspicious(shared, &hash.unwrap_or_default())?))
            }
            "prefs" => {
                // the adapter list refreshes for the next time the page asks (D54)
                shared.handle.post_network_adapters();
                let st = shared.lock();
                // whether this session may change Run Program (D67) decides how its page shows
                let run = prefs::RunGate::of(shared, &req.head, req.peer);
                Ok(Response::json(&prefs::model(shared, &st, run)))
            }
            // What's New (D105): `?all=1` for Help > What's New, else what is new since the
            // version seen
            "whats-new" => {
                let q = parse_urlencoded(req.head.query.as_bytes());
                let all = q.iter().any(|(k, v)| k == "all" && !matches!(v.as_str(), "" | "0" | "false"));
                Ok(Response::json(&super::whats_new_model(&shared.lock(), all)))
            }
            // the fetched tracker list's status line (D66), for the page after Update Now
            "prefs/trackers" => {
                Ok(Response::json(&Json::obj().with("status", prefs::trackers_status(shared))))
            }
            // the IP filter's list from an address (D75), the same way
            "prefs/ipfilter" => {
                Ok(Response::json(&Json::obj().with("status", prefs::ipfilter_status(shared))))
            }
            "torrents/properties" => {
                let sel = query_selection(&parse_urlencoded(req.head.query.as_bytes()))?;
                Ok(Response::json(&properties_reply(shared, &sel)?))
            }
            "torrents/magnet" => {
                let q = parse_urlencoded(req.head.query.as_bytes());
                let sel = query_selection(&q)?;
                let trackers = !q.iter().any(|(k, v)| k == "trackers" && matches!(v.as_str(), "0" | "false"));
                Ok(Response::json(&magnet_reply(shared, &sel, trackers)?))
            }
            "torrents/export" => {
                let q = parse_urlencoded(req.head.query.as_bytes());
                let hash =
                    q.iter().rev().find(|(k, _)| k == "id").map(|(_, v)| v.trim().to_ascii_lowercase());
                let hash = hash.filter(|h| !h.is_empty()).ok_or_else(|| err(400, "missing id"))?;
                let id = shared.lock().by_hash.get(&hash).copied().ok_or_else(not_found)?;
                let (name, data) = torrent_file(shared, id)?;
                Ok(torrent_download(&name, &data))
            }
            _ => Err(err(405, "POST only")),
        };
    }
    if !csrf_header_ok(&req.head) {
        return Err(err(403, format!("missing X-Requested-With: {CSRF_VALUE} header")));
    }
    match endpoint {
        "add" => {
            let (kind, _) = parse_header_params(req.head.header("content-type").unwrap_or(""));
            if kind == "multipart/form-data" {
                let (files, options) = multipart_body(req)?;
                let o = AddOptions::parse(&options).map_err(|e| err(400, e))?;
                if files.is_empty() {
                    return Err(err(400, "no torrent file in the upload"));
                }
                for f in files {
                    add(shared, Source::from_torrent_bytes(f.data)?, &o)?;
                }
                return Ok(no_content());
            }
            let body = json_body(req)?;
            let o = AddOptions::parse(&body).map_err(|e| err(400, e))?;
            if let Some(hash) = body.get("hash").and_then(Json::as_str) {
                let cancel = body.get("cancel").and_then(Json::as_bool).unwrap_or(false);
                finish_awaiting(shared, hash, &o, cancel)?;
                return Ok(no_content());
            }
            let url = body
                .get("url")
                .and_then(Json::as_str)
                .map(str::trim)
                .filter(|u| !u.is_empty())
                .ok_or_else(|| err(400, "missing url"))?;
            let hash = add(shared, Source::from_url(shared, url)?, &o)?;
            if o.dialog {
                return Ok(Response::json(&Json::obj().with("hash", hash)));
            }
            Ok(no_content())
        }
        "batch-preview" | "batch-add" => {
            let (mut files, options) = multipart_body(req)?;
            if files.len() != 1 {
                return Err(err(400, "expected one torrent file"));
            }
            let source = Source::from_torrent_bytes(files.pop().unwrap().data)?;
            let mut o = AddOptions::parse(&options).map_err(|e| err(400, e))?;
            // A batch confirmation never constitutes an individual warning override.
            o.dialog = false;
            if o.name.as_deref().is_some_and(|s| !rookparcel_core::util::path::is_relative_name(s)) {
                return Err(err(400, rookparcel_core::remote::NAME_REFUSED));
            }
            if options.get("hash").and_then(Json::as_str).is_some_and(|hash| hash != source.hash()) {
                return Err(err(400, "torrent changed since preview"));
            }
            if endpoint == "batch-add" {
                add_new(shared, source, &o)?;
                return Ok(no_content());
            }
            let Source::Torrent(_, ti) = source else { unreachable!() };
            let (gui, preview) = batch_preview(shared, &ti, &o)?;
            Ok(Response::json(
                &torrent_details(&ti, &gui, true)
                    .with("duplicate", preview.duplicate)
                    .with("held", preview.held),
            ))
        }
        "torrent-info" => {
            let (files, _) = multipart_body(req)?;
            let f = files.into_iter().next().ok_or_else(|| err(400, "no torrent file in the upload"))?;
            let Source::Torrent(_, ti) = Source::from_torrent_bytes(f.data)? else { unreachable!() };
            let gui = shared.lock().prefs.gui();
            Ok(Response::json(&torrent_info(&ti, &gui)))
        }
        "session/limits" => {
            set_session_limits(shared, &json_body(req)?)?;
            Ok(no_content())
        }
        // Why Suspicious?'s answer (D93): `{"hash", "choice"}`, a choice it offered
        "suspicious" => {
            let body = json_body(req)?;
            let hash = body.get("hash").and_then(Json::as_str).map(|h| h.trim().to_ascii_lowercase());
            let choice = body.get("choice").and_then(Json::as_str).and_then(fake_hold::Choice::from_id);
            let (Some(hash), Some(choice)) = (hash, choice) else {
                return Err(err(400, "missing hash or choice"));
            };
            choose_suspicious(shared, &hash, choice)?;
            Ok(no_content())
        }
        // New Tag on the Tags group (D76): the name as kept, 400 / 409 with the GUIs' message
        "tags/create" => {
            let body = json_body(req)?;
            let name = body.get("name").and_then(Json::as_str).ok_or_else(|| err(400, "missing name"))?;
            let made = create_tags(shared, &TagNames::one(name)).map_err(tag_error)?;
            Ok(Response::json(&Json::obj().with("name", made.into_iter().next().unwrap_or_default())))
        }
        // Delete Tag: every torrent loses it; 404 for a tag that is not known
        "tags/delete" => {
            let body = json_body(req)?;
            let name = body.get("name").and_then(Json::as_str).ok_or_else(|| err(400, "missing name"))?;
            if delete_tags(shared, &TagNames::one(name)) == 0 {
                return Err(err(404, "no such tag"));
            }
            Ok(no_content())
        }
        // Reset History (D108): at once, not on the Preferences' save; the page asked first
        "session/usage/reset" => {
            shared.handle.reset_usage();
            shared.handle.post_usage_history();
            Ok(no_content())
        }
        // Resume Anyway (D108): only while the cap holds, as the GUIs grey it otherwise; an
        // override set early would let the next stop pass
        "session/cap/resume" => {
            if !shared.lock().stats.transfer_cap.stopped {
                return Err(err(409, "the transfer cap has not stopped the transfers"));
            }
            shared.handle.ignore_transfer_cap();
            Ok(no_content())
        }
        // the Auto Shutdown countdown's Cancel (D117)
        "session/auto-shutdown/cancel" => {
            shared.lock().auto_shutdown_asked.push(AutoShutdownRequest::Cancel);
            Ok(no_content())
        }
        "session/shutdown" => {
            shared.lock().shutdown = true;
            // hosted: the host exits (told without the lock)
            if let Some(host) = shared.hosted() {
                host.shutdown();
            }
            Ok(no_content())
        }
        "prefs" => {
            // a partial object of ids to values; 400 names the first bad field
            let body = json_body(req)?;
            let changes = prefs::parse(&body).map_err(|(field, why)| err(400, format!("{field}: {why}")))?;
            // Run Program (D67) changes only here, and only for a browser on this computer (or
            // with --webui-remote-run-program): the gate is this request's own
            let run = prefs::RunGate::of(shared, &req.head, req.peer);
            let ip = super::api::client_ip(&req.head, req.peer);
            // `?confirm=0`: What's New (D105), which confirms no held start (D70)
            let q = parse_urlencoded(req.head.query.as_bytes());
            let confirms = !q.iter().any(|(k, v)| k == "confirm" && matches!(v.as_str(), "0" | "false"));
            prefs::commit_request_as(
                shared,
                &changes,
                key,
                ip,
                run,
                |f| rookparcel_core::IpFilter::load(f),
                confirms,
            )
            .map_err(|(field, why)| err(400, format!("{field}: {why}")))?;
            Ok(no_content())
        }
        // What's New (D105) answered: this version's features are seen, here and in the
        // windows that use this server's (or, hosted, the window's) settings
        "whats-new" => {
            super::whats_new_seen(shared, rookparcel_frontend::whats_new::current());
            Ok(no_content())
        }
        // Update Now (D66): the stored address, fetched again; the body is not read, so
        // nothing in the request can name another address
        "prefs/trackers/update" => {
            let status = prefs::update_trackers(shared).map_err(|why| err(409, why))?;
            Ok(Response::json(&Json::obj().with("status", status)))
        }
        // Update Now (D75): the stored block list address, fetched again; nothing is read from
        // the request either
        "prefs/ipfilter/update" => {
            let status = prefs::update_ip_filter(shared).map_err(|why| err(409, why))?;
            Ok(Response::json(&Json::obj().with("status", status)))
        }
        _ => {
            let Some(cmd) = endpoint.strip_prefix("torrents/") else {
                return Err(err(404, "no such endpoint"));
            };
            let body = json_body(req)?;
            torrent_command(shared, cmd, &body)?;
            Ok(no_content())
        }
    }
}

/// One `/pa/torrents/<cmd>`.
fn torrent_command(shared: &Shared, cmd: &str, body: &Json) -> Result<(), CmdError> {
    // the per-torrent ones
    match cmd {
        "files" => {
            let id = one(&shared.lock(), body)?;
            let mut prios = Vec::new();
            for (k, v) in body.get("priorities").map(Json::entries).unwrap_or_default() {
                let i: u32 = k.parse().map_err(|_| err(400, "priorities keys are file indices"))?;
                let p = v
                    .as_i64()
                    .filter(|p| (0..=7).contains(p))
                    .ok_or_else(|| err(400, "priority must be 0..7"))?;
                prios.push((i, DownloadPriority(p as u8)));
            }
            if prios.is_empty() {
                return Err(err(400, "missing priorities"));
            }
            return files(shared, id, &prios);
        }
        "rename" => {
            let id = one(&shared.lock(), body)?;
            let (Some(old), Some(new)) =
                (body.get("old").and_then(Json::as_str), body.get("new").and_then(Json::as_str))
            else {
                return Err(err(400, "missing old or new"));
            };
            let folder = body.get("folder").and_then(Json::as_bool);
            return rename(shared, id, old, new, folder);
        }
        _ => {}
    }
    let sel = Selection::parse(body).map_err(|e| err(400, e))?;
    let ids = sel.resolve(&shared.lock());
    if ids.is_empty() {
        return match sel {
            Selection::Ids(_) => Err(not_found()),
            Selection::All(_) => Ok(()),
        };
    }
    let flag = |k: &str| body.get(k).and_then(Json::as_bool).unwrap_or(false);
    let rate = |k: &str| -> Result<Option<u32>, CmdError> {
        match body.get(k) {
            None | Some(Json::Null) => Ok(None),
            Some(v) => v
                .as_i64()
                .filter(|&n| n >= 0)
                .map(|n| Some(n.min(u32::MAX as i64) as u32))
                .ok_or_else(|| err(400, format!("{k} must be a non-negative number"))),
        }
    };
    match cmd {
        "start" => start(shared, &ids),
        "force-start" => force_start(shared, &ids),
        "pause" => pause(shared, &ids),
        "stop" => stop(shared, &ids),
        "recheck" => recheck_now(shared, &ids),
        "reannounce" => reannounce(shared, &ids),
        "remove" => remove(shared, &ids, flag("data")),
        "queue" => {
            let m = body
                .get("move")
                .and_then(Json::as_str)
                .and_then(queue_move_from)
                .ok_or_else(|| err(400, "move must be up, down, top or bottom"))?;
            queue(shared, &ids, m);
        }
        "limits" => {
            let (down, up) = (rate("down")?, rate("up")?);
            if down.is_none() && up.is_none() {
                return Err(err(400, "missing down or up"));
            }
            limits(shared, &ids, down, up);
        }
        "label" => label(shared, &ids, body.get("label").and_then(Json::as_str).unwrap_or(""))?,
        // Tags ▸ (D76): a tag on (made known when new), off, or every tag off
        "add-tag" | "remove-tag" => {
            let name = body.get("tag").and_then(Json::as_str).ok_or_else(|| err(400, "missing tag"))?;
            let tag = TagNames::one(name);
            if let Some(e) = tag.refused {
                return Err(tag_error(e));
            }
            if cmd == "add-tag" {
                add_tags(shared, &ids, &tag).map_err(tag_error)?;
            } else {
                remove_tags(shared, &ids, Some(&tag));
            }
        }
        "clear-tags" => remove_tags(shared, &ids, None),
        "location" => location(shared, &ids, body.get("path").and_then(Json::as_str).unwrap_or(""))?,
        "super-seed" => super_seed(shared, &ids, body.get("on").and_then(Json::as_bool).unwrap_or(true)),
        "sequential" | "first-last" => {
            let flag = if cmd == "sequential" {
                TorrentFlags::SEQUENTIAL_DOWNLOAD
            } else {
                TorrentFlags::FIRST_LAST_PIECES
            };
            set_flag(shared, &ids, flag, body.get("on").and_then(Json::as_bool).unwrap_or(true));
        }
        "when-done" => when_done(shared, &ids, body.get("action").and_then(Json::as_str).unwrap_or(""))?,
        "properties" => set_properties(shared, &ids, body.get("fields").unwrap_or(&Json::obj()))?,
        _ => return Err(err(404, "no such command")),
    }
    Ok(())
}

/// When This Download Completes (D117) for one torrent: `action` an [`Action::id`] that this
/// computer allows, empty for Disabled. Whoever runs Auto Shutdown takes it at its next look.
fn when_done(shared: &Shared, ids: &[TorrentId], action: &str) -> Result<(), CmdError> {
    let &[id] = ids else { return Err(err(400, "one torrent only")) };
    let mut st = shared.lock();
    let action = match action {
        "" => None,
        a => Some(Action::from_id(a).ok_or_else(|| err(400, "no such action"))?),
    };
    if let Some(a) = action {
        if !st.auto_shutdown.can.contains(&a) {
            return Err(err(409, "not available: this computer or this account does not allow it"));
        }
        if st.torrents.get(&id).is_none_or(|e| e.status.is_finished) {
            return Err(err(409, "this download has completed"));
        }
    }
    st.auto_shutdown_asked.push(AutoShutdownRequest::Choose(id, action));
    Ok(())
}

/// Hashes the alert loop applies "Add to top of queue" to when their torrent shows up.
pub(crate) type PendingTop = HashSet<String>;

#[cfg(test)]
mod tests {
    use super::*;
    use rookparcel_core::{InfoHashes, Sha1Hash, TorrentStatus};

    fn state_with(names: &[(&str, &str, Option<u32>, bool)]) -> (State, Vec<String>) {
        let mut st = State::for_tests();
        let mut hashes = Vec::new();
        for (i, (name, label, pos, finished)) in names.iter().enumerate() {
            let hash = Sha1Hash([i as u8 + 1; 20]);
            let s = TorrentStatus {
                id: TorrentId::from_raw(i as u64 + 1),
                info_hashes: InfoHashes::v1(hash),
                name: (*name).to_owned(),
                queue_position: *pos,
                is_finished: *finished,
                ..TorrentStatus::default()
            };
            st.update(s, 1);
            if !label.is_empty() {
                st.torrent_categories.insert(hash.to_hex(), (*label).to_owned());
            }
            hashes.push(hash.to_hex());
        }
        (st, hashes)
    }

    /// N1: a request's tag names are worked out once, before the lock: 40,000 copies of a name
    /// (an 80 KB `tags=a,a,...`, which held the lock for 11.7 s against 2,000 torrents) come to
    /// the one name, a list past `tags::MAX_TAGS` distinct names is cut there, and adding,
    /// setting and removing them for 2,000 torrents takes about what one name does.
    #[test]
    fn many_tag_names_cost_what_their_distinct_names_do() {
        let one = tag_names("a");
        assert_eq!((one.names.clone(), one.refused), (vec!["a".to_owned()], None));
        let body = vec!["a"; 40_000].join(",");
        assert_eq!(tag_names(&body), one);
        let mixed: Vec<String> = (0..10_000).map(|i| format!(" t{} ", i % 7)).collect();
        let mixed = tag_names(&format!("{},x\u{1},,", mixed.join(",")));
        assert_eq!(mixed.names, ["t0", "t1", "t2", "t3", "t4", "t5", "t6"]);
        assert_eq!((mixed.refused, mixed.invalid), (Some(TagError::Invalid), true));
        let past: Vec<String> = (0..5_000).map(|i| format!("n{i}")).collect();
        let past = tag_names(&past.join(","));
        assert_eq!((past.names.len(), past.refused), (tags::MAX_TAGS, Some(TagError::TooMany)));

        let session = rookparcel_core::Session::start_mock(Default::default(), Default::default());
        let shared = State::shared_for_tests(session.handle(), std::env::temp_dir());
        let ids: Vec<TorrentId> = {
            let mut st = shared.lock();
            (0..2_000u32)
                .map(|i| {
                    let mut h = [9u8; 20];
                    h[..4].copy_from_slice(&i.to_le_bytes());
                    let id = TorrentId::from_raw(u64::from(i) + 1);
                    st.update(
                        TorrentStatus { id, info_hashes: InfoHashes::v1(Sha1Hash(h)), ..Default::default() },
                        1,
                    );
                    id
                })
                .collect()
        };
        let start = std::time::Instant::now();
        add_tags(&shared, &ids, &tag_names(&body)).unwrap();
        add_tags(&shared, &ids, &tag_names(&body)).unwrap();
        set_tags(&shared, &ids, &tag_names(&format!("{body},b"))).unwrap();
        remove_tags(&shared, &ids, Some(&tag_names(&body)));
        assert!(start.elapsed() < std::time::Duration::from_secs(10), "{:?}", start.elapsed());
        {
            let st = shared.lock();
            assert_eq!(st.tags, ["a", "b"]);
            let hash = st.torrents[&ids[1999]].hash.clone();
            assert_eq!(st.tags_of(&hash), ["b"]);
        }
        // Delete Tag of many names at once
        assert_eq!(delete_tags(&shared, &tag_names("b,a,a,zz")), 2);
        let st = shared.lock();
        assert!(st.tags.is_empty() && st.torrent_tags.is_empty());
    }

    /// The list learns of a new torrent at its `TorrentAdded`: a repeated add in that gap (a
    /// second click on a search result, an RSS item seen twice, the Add dialog's magnet) is
    /// refused as one of a listed torrent, while the shim's plain add still takes it.
    #[test]
    fn a_repeated_add_before_the_torrent_is_listed_is_refused() {
        let session = rookparcel_core::Session::start_mock(Default::default(), Default::default());
        let shared = State::shared_for_tests(session.handle(), std::env::temp_dir());
        let uri = |b: u8| format!("magnet:?xt=urn:btih:{}", Sha1Hash([b; 20]).to_hex());
        let o = AddOptions::default();
        let hash = add_new(&shared, Source::Magnet(uri(1)), &o).unwrap();
        assert!(shared.lock().by_hash.is_empty(), "no alert handled: not listed yet");
        assert_eq!(add_new(&shared, Source::Magnet(uri(1)), &o).unwrap_err().status, 409);
        assert_eq!(add_awaiting(&shared, uri(1)).unwrap_err().status, 409);
        // qBittorrent's `torrents/add` answers a duplicate as any add
        assert!(add(&shared, Source::Magnet(uri(1)), &o).is_ok());
        // the Add dialog's magnet takes its add the same way
        add_awaiting(&shared, uri(2)).unwrap();
        assert_eq!(add_new(&shared, Source::Magnet(uri(2)), &o).unwrap_err().status, 409);
        // listed: still refused, and no longer on its way
        {
            let mut st = shared.lock();
            let info_hashes = InfoHashes::v1(Sha1Hash([1; 20]));
            st.update(TorrentStatus { id: TorrentId::from_raw(1), info_hashes, ..Default::default() }, 1);
            assert_eq!(st.by_hash.get(&hash), Some(&TorrentId::from_raw(1)));
            assert!(!st.adding.contains_key(&hash));
        }
        assert_eq!(add_new(&shared, Source::Magnet(uri(1)), &o).unwrap_err().status, 409);
        // an add that failed leaves nothing behind
        let bad = AddOptions { label: "/x".into(), ..AddOptions::default() };
        assert_eq!(add_new(&shared, Source::Magnet(uri(3)), &bad).unwrap_err().status, 400);
        add_new(&shared, Source::Magnet(uri(3)), &o).unwrap();
        // one never reported (lost) stops counting after a while
        let old = std::time::Instant::now().checked_sub(std::time::Duration::from_secs(120));
        if let Some(old) = old {
            let mut st = shared.lock();
            st.adding.insert(Sha1Hash([3; 20]).to_hex(), old);
            assert!(st.reserve_add(&Sha1Hash([3; 20]).to_hex()));
        }
    }

    #[test]
    fn parses_selections() {
        let (st, h) = state_with(&[
            ("Alpha", "tv", Some(0), false),
            ("beta", "", Some(1), true),
            ("Gamma", "tv", None, true),
        ]);
        let ids = |v: Vec<TorrentId>| {
            let mut v: Vec<u64> = v.iter().map(|id| id.to_raw()).collect();
            v.sort_unstable();
            v
        };
        let sel = Selection::parse(
            &json::parse(&format!(r#"{{"ids":["{}","{}","nope"]}}"#, h[0].to_uppercase(), h[2])).unwrap(),
        )
        .unwrap();
        assert_eq!(sel, Selection::Ids(vec![h[0].clone(), h[2].clone(), "nope".into()]));
        assert_eq!(ids(sel.resolve(&st)), [1, 3], "unknown ids are skipped, hex is case-insensitive");
        for bad in [
            r#"{}"#,
            r#"{"ids":[]}"#,
            r#"{"ids":"x"}"#,
            r#"{"ids":[1]}"#,
            r#"{"all":true,"filter":{"category":"zzz"}}"#,
        ] {
            assert!(Selection::parse(&json::parse(bad).unwrap()).is_err(), "{bad}");
        }
        // "all" with the view's filter: category, label, search, and nothing at all
        let all = |f: &str| {
            Selection::parse(&json::parse(&format!(r#"{{"all":true,"filter":{f}}}"#)).unwrap())
                .unwrap()
                .resolve(&st)
        };
        assert_eq!(ids(all(r#"{"category":"all","label":null,"search":""}"#)), [1, 2, 3]);
        assert_eq!(ids(all(r#"{"category":"completed"}"#)), [2, 3]);
        assert_eq!(ids(all(r#"{"category":"downloading"}"#)), [1]);
        assert_eq!(ids(all(r#"{"label":"tv"}"#)), [1, 3]);
        assert_eq!(ids(all(r#"{"label":""}"#)), [2], "the empty label is \"no label\"");
        assert_eq!(ids(all(r#"{"label":"tv","search":" GAM "}"#)), [3]);
        assert_eq!(ids(all(r#"{"category":"completed","search":"a"}"#)), [2, 3]);
        assert_eq!(
            ids(Selection::parse(&json::parse(r#"{"all":true}"#).unwrap()).unwrap().resolve(&st)),
            [1, 2, 3]
        );
        // "all" wins over ids
        assert!(matches!(
            Selection::parse(&json::parse(r#"{"all":true,"ids":["x"]}"#).unwrap()).unwrap(),
            Selection::All(_)
        ));
        assert_eq!(
            one(&st, &json::parse(&format!(r#"{{"id":"{}"}}"#, h[1])).unwrap()),
            Ok(TorrentId::from_raw(2))
        );
        assert_eq!(one(&st, &json::parse(r#"{"id":"00"}"#).unwrap()).unwrap_err().status, 404);
        assert_eq!(one(&st, &json::parse(r#"{}"#).unwrap()).unwrap_err().status, 400);
    }

    #[test]
    fn queue_moves_keep_the_relative_order() {
        let (st, _) = state_with(&[
            ("a", "", Some(2), false),
            ("b", "", Some(0), false),
            ("c", "", None, true),
            ("d", "", Some(1), false),
        ]);
        let all: Vec<TorrentId> = (1..=4).map(TorrentId::from_raw).collect();
        let raw = |v: Vec<TorrentId>| v.iter().map(|id| id.to_raw()).collect::<Vec<_>>();
        assert_eq!(
            raw(queue_order(&st, &all, QueueMove::Up)),
            [2, 4, 1],
            "lowest position first; c is outside the queue"
        );
        assert_eq!(raw(queue_order(&st, &all, QueueMove::Bottom)), [2, 4, 1]);
        assert_eq!(raw(queue_order(&st, &all, QueueMove::Down)), [1, 4, 2]);
        assert_eq!(raw(queue_order(&st, &all, QueueMove::Top)), [1, 4, 2]);
        assert_eq!(queue_move_from("top"), Some(QueueMove::Top));
        assert_eq!(queue_move_from("sideways"), None);
    }

    #[test]
    fn parses_add_options() {
        let o = AddOptions::parse(&json::parse(r#"{"save":" D:\\in ","name":"New","label":"tv","start":false,"skip_check":true,"top":true,"priorities":{"0":7,"2":0},"download_limit":1024}"#).unwrap()).unwrap();
        assert_eq!(o.save.as_deref(), Some("D:\\in"));
        assert_eq!(o.name.as_deref(), Some("New"));
        assert_eq!((o.label.as_str(), o.start, o.skip_check, o.top), ("tv", Some(false), true, true));
        assert_eq!(
            o.priorities,
            BTreeMap::from([(0, DownloadPriority::TOP), (2, DownloadPriority::DONT_DOWNLOAD)])
        );
        assert_eq!((o.download_limit, o.upload_limit, o.sequential), (1024, 0, false));
        let o = AddOptions::parse(&json::parse(r#"{"save":"","start":null}"#).unwrap()).unwrap();
        assert_eq!(o, AddOptions::default());
        for bad in [r#"{"start":"maybe"}"#, r#"{"priorities":{"x":1}}"#, r#"{"priorities":{"1":9}}"#] {
            assert!(AddOptions::parse(&json::parse(bad).unwrap()).is_err(), "{bad}");
        }
        assert_eq!(
            bare_hash_magnet(&"a".repeat(40)),
            Some(format!("magnet:?xt=urn:btih:{}", "a".repeat(40)))
        );
        assert_eq!(bare_hash_magnet("xyz"), None);
        assert!(valid_label("tv/hd") && !valid_label("/tv") && !valid_label("a//b") && valid_label(""));
        assert!(
            valid_new_path("a/b.txt")
                && !valid_new_path("a/../b")
                && !valid_new_path("c:x")
                && !valid_new_path("")
        );
        assert_eq!(api_path("\\x\\y\\"), "x/y");
    }

    #[test]
    fn torrent_info_lists_the_files_below_the_root() {
        let multi = b"d4:infod5:filesld6:lengthi3e4:pathl1:x5:y.txteed6:lengthi4e4:pathl5:z.txteee4:name4:root12:piece lengthi16384e6:pieces20:aaaaaaaaaaaaaaaaaaaaee";
        let ti = TorrentInfo::from_bytes(multi).unwrap();
        let mut gui = State::for_tests().prefs.gui();
        let v = torrent_info(&ti, &gui);
        assert_eq!(v.get("name"), Some(&Json::from("root")));
        assert_eq!(v.get("size"), Some(&Json::from(7u64)));
        assert_eq!(v.get("size_text"), Some(&Json::from("7 B")));
        assert_eq!(v.get("date"), Some(&Json::Null));
        let Some(Json::Arr(files)) = v.get("files") else { panic!() };
        assert_eq!(files[0].get("path"), Some(&Json::from("x/y.txt")));
        assert_eq!(files[0].get("i"), Some(&Json::from(0usize)));
        assert_eq!(files[1].get("path"), Some(&Json::from("z.txt")));
        assert_eq!(files[1].get("size"), Some(&Json::from(4u64)));
        assert!(files.iter().all(|f| f.get("excluded").is_none()), "the option is off");
        // issue #22: the page collapses the folders when Preferences say so
        assert_eq!(v.get("collapsed"), Some(&Json::Bool(false)));
        gui.add_collapsed = true;
        assert_eq!(torrent_info(&ti, &gui).get("collapsed"), Some(&Json::Bool(true)));
        gui.add_collapsed = false;
        // D74: a file the list names is marked, by its own name, not its folder's
        (gui.exclude_names, gui.exclude_list) = (true, "Y.TXT; root".into());
        let v = torrent_info(&ti, &gui);
        let Some(Json::Arr(files)) = v.get("files") else { panic!() };
        assert_eq!((files[0].get("excluded"), files[1].get("excluded")), (Some(&Json::Bool(true)), None));
        // every file matches: none is
        gui.exclude_list = "*.txt".into();
        let v = torrent_info(&ti, &gui);
        assert!(!v.to_json().contains("excluded"), "{}", v.to_json());
        let single =
            b"d4:infod6:lengthi5e4:name5:a.iso12:piece lengthi16384e6:pieces20:aaaaaaaaaaaaaaaaaaaaee";
        let v = torrent_info(&TorrentInfo::from_bytes(single).unwrap(), &gui);
        let Some(Json::Arr(files)) = v.get("files") else { panic!() };
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].get("path"), Some(&Json::from("a.iso")));
    }

    #[test]
    fn session_stats_are_the_statistics_rows() {
        use rookparcel_frontend::statistics::{Row, rows};
        let mut st = State::for_tests();
        st.stats.alltime_upload = 3 << 30;
        st.stats.alltime_download = 1 << 30;
        st.stats.num_peers_connected = 1234;
        let v = session_stats(&st);
        let Some(Json::Arr(got)) = v.get("rows") else { panic!("{v:?}") };
        let want = rows(&st.stats);
        assert_eq!(got.len(), want.len());
        for (g, w) in got.iter().zip(&want) {
            match w {
                Row::Heading(text) => {
                    assert_eq!(g.get("h"), Some(&Json::from(text.as_str())));
                    assert!(g.get("l").is_none() && g.get("v").is_none());
                }
                Row::Value { label, value } => {
                    assert_eq!(g.get("l"), Some(&Json::from(label.as_str())));
                    assert_eq!(g.get("v"), Some(&Json::from(value.as_str())));
                    assert!(g.get("h").is_none());
                }
            }
        }
        assert_eq!(got[0].get("h"), Some(&Json::from("All Time")));
        assert_eq!(got[3].get("v"), Some(&Json::from("3.000")));
        assert_eq!(got[9].get("v"), Some(&Json::from("1,234")));
        // the shape is the same before anything is counted
        let Some(Json::Arr(empty)) = session_stats(&State::for_tests()).get("rows").cloned() else {
            panic!()
        };
        assert_eq!(empty.len(), got.len());
    }

    #[test]
    fn the_csrf_header() {
        let head = |v: Option<&str>| Head {
            method: "POST".into(),
            headers: v.map(|v| (CSRF_HEADER.to_owned(), v.to_owned())).into_iter().collect(),
            ..Head::default()
        };
        assert!(csrf_header_ok(&head(Some("Rookparcel"))));
        assert!(csrf_header_ok(&head(Some(" rookparcel "))));
        assert!(!csrf_header_ok(&head(Some("XMLHttpRequest"))));
        assert!(!csrf_header_ok(&head(None)));
    }
}
