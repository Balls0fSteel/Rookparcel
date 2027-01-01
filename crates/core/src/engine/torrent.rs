// Ported from libtorrent-rasterbar 2.0.11: src/torrent.cpp (state, file priorities, progress,
// status, resume data, is_inactive), src/torrent_status.cpp, src/file_progress.cpp; fixes from
// 2.0.13 (aa59c7c583, 8b8242fe9b) and 2.0.14 (51e2d70dcd)
// Copyright (c) 2003-2020, Arvid Norberg and contributors. BSD-3-Clause, see THIRD-PARTY-NOTICES.md.
// Changes: plain data plus helpers; the engine drives transitions. Metadata, the piece picker
// and storage exist only while the torrent runs (PLAN.md D5); a stopped torrent keeps its piece
// bitfield and the summary fields needed for listing.

//! One torrent's state.

use std::collections::{BTreeMap, HashSet};
use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::Instant;

use super::peer_list::PeerList;
use super::picker::PiecePicker;
use super::smart_ban::SmartBan;
use super::tracker::TrackerEntry;
use super::web_seed::WebSeeds;
use crate::disk::{BLOCK_SIZE, Checkpoint, FileHistory, Storage};
use crate::metainfo::file_storage::FileFlags;
use crate::metainfo::merkle_tree::MerkleTree;
use crate::metainfo::{TorrentInfo, WebSeedKind, is_valid_tracker_url};
use crate::net::Bucket;
use crate::params::{DownloadPriority, TorrentFlags};
use crate::proto::ut_metadata::MetadataFetch;
use crate::proto::ut_pex::TorrentPex;
use crate::resume::ResumeData;
use crate::settings::Settings;
use crate::status::{FileEntry, FileSizes, TorrentState, TorrentStatus};
use crate::types::{InfoHashes, TorrentId};
use crate::util::bitfield::Bitfield;
use crate::util::stat::Stat;

/// Where a running torrent announces (libtorrent `m_announce_to_dht`, `m_announce_to_trackers`,
/// `m_announce_to_lsd`): everywhere, unless the auto-manager's `active_dht_limit`,
/// `active_tracker_limit` or `active_lsd_limit` left an auto-managed torrent out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct AnnounceTo {
    pub dht: bool,
    pub trackers: bool,
    pub lsd: bool,
}

impl AnnounceTo {
    pub const ALL: AnnounceTo = AnnounceTo { dht: true, trackers: true, lsd: true };
}

/// Strings many torrents hold the same of (save paths, tracker URLs), shared as `Arc<str>`s: a
/// library of 100,000 torrents has a handful of download folders and trackers, not 100,000
/// copies of them. Strings no torrent holds any more are dropped when the pool has doubled
/// since the last sweep.
#[derive(Default)]
pub(crate) struct StrPool {
    set: HashSet<Arc<str>>,
    sweep_at: usize,
}

impl StrPool {
    pub fn intern(&mut self, s: &str) -> Arc<str> {
        if let Some(p) = self.set.get(s) {
            return p.clone();
        }
        if self.set.len() >= self.sweep_at.max(64) {
            self.set.retain(|p| Arc::strong_count(p) > 1);
            self.sweep_at = self.set.len() * 2;
        }
        let p: Arc<str> = s.into();
        self.set.insert(p.clone());
        p
    }
}

/// A `.torrent` file's text outside the info dictionary (`Torrent::created`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Created {
    pub comment: String,
    pub created_by: String,
    pub creation_date: Option<i64>,
}

impl Created {
    /// `None` when there is nothing to keep.
    pub fn new(comment: &str, created_by: &str, creation_date: Option<i64>) -> Option<Box<Created>> {
        if comment.is_empty() && created_by.is_empty() && creation_date.is_none() {
            return None;
        }
        Some(Box::new(Created {
            comment: comment.to_owned(),
            created_by: created_by.to_owned(),
            creation_date,
        }))
    }

    pub fn of(ti: &TorrentInfo) -> Option<Box<Created>> {
        Created::new(ti.comment(), ti.creator(), ti.creation_date())
    }
}

/// Every torrent of the session has one of these, stopped or not, so it is kept compact (PLAN.md
/// D21: 100,000 stopped torrents): the parts only a running torrent uses (the piece picker, the
/// metadata and piece-layer fetches, the PEX and smart-ban state) are boxed and absent until
/// needed, as libtorrent holds `m_picker` and `m_peer_list` behind pointers made on demand.
/// The engine keeps each `Torrent` in a box of its own, so its slot table stays small too.
/// What seed mode has checked so far ([`Torrent::seed_mode`]).
pub(crate) struct SeedMode {
    /// Pieces hashed and found good.
    pub verified: Bitfield,
    /// Pieces being hashed now; their uploads wait.
    pub hashing: HashSet<u32>,
}

impl SeedMode {
    pub fn new(num_pieces: u32) -> SeedMode {
        SeedMode { verified: Bitfield::new(num_pieces as usize, false), hashing: HashSet::new() }
    }
}

/// Only needed for partial downloads, padded torrents or records pending upgrade.
/// The common case (every byte selected) keeps no allocation per torrent.
struct Selection {
    sizes: Option<FileSizes>,
    /// Wanted pieces while the metadata is unloaded. None if all pieces are wanted.
    pieces: Option<Bitfield>,
}

/// Shared with disk jobs while running. Keep the older allocation list for
/// compatibility with readers of rp-allocated.
#[derive(Default)]
struct DataFiles {
    history: Arc<FileHistory>,
    allocated: Vec<u32>,
}

pub(crate) struct Torrent {
    pub id: TorrentId,
    pub info_hashes: InfoHashes,
    pub name: String,
    /// Shared with the other torrents saved in the same place (`Engine::intern_save_path`).
    pub save_path: Arc<str>,
    /// Loaded while running (or when requested); `None` for stopped torrents.
    pub ti: Option<Arc<TorrentInfo>>,
    /// The `.torrent` file's comment, creator and creation date, which the info dictionary in
    /// the session store does not hold: taken from the first metadata that has them or from
    /// resume data, kept while `ti` comes and goes, and saved in resume data. `None` when there
    /// are none.
    pub created: Option<Box<Created>>,
    /// BEP 27's private flag, from the metadata and kept in resume data while `ti` comes and
    /// goes (`TorrentStatus::private`). `None` before the metadata, and for a record from
    /// before 1.2.30 until its metadata is next read.
    pub private: Option<bool>,
    /// v2: one merkle tree per file with the root and piece layer, built from `ti` when a peer
    /// first asks for hashes; dropped with `ti`.
    pub merkle_trees: Option<Vec<MerkleTree>>,
    /// v2: the piece layers being fetched from peers, for a v2 torrent whose metadata came
    /// without them (a magnet); the torrent starts once they are complete.
    pub layer_fetch: Option<Box<super::v2::LayerFetch>>,
    pub total_size: u64,
    pub num_pieces: u32,
    pub piece_length: u32,
    pub flags: TorrentFlags,
    pub state: TorrentState,
    pub error: Option<String>,

    pub storage: Option<Arc<Storage>>,
    /// The storage `move_storage` runs on while moves are pending (libtorrent
    /// `m_moving_storage`), and whether it was made for the move because the torrent had none
    /// (it is released when the last move is done).
    pub moving: Option<(Arc<Storage>, bool)>,
    pub moves_pending: u32,
    /// `rename_file` calls on the disk thread; a stopped torrent's renames use `moving` too.
    pub renames_pending: u32,
    /// Files stored under another name (libtorrent `renamed_files` / `mapped_files`), applied to
    /// `ti` whenever it is loaded.
    pub renamed_files: BTreeMap<u32, String>,
    /// Running without metadata (a magnet): the info dictionary being fetched from peers.
    pub fetch: Option<Box<MetadataFetch>>,
    /// BEP 11: the peer diff sent to every peer once a minute; made at the first tick with
    /// peers.
    pub pex: Option<Box<TorrentPex>>,
    /// Block hashes of failed pieces per peer, for banning the senders of bad blocks; made at
    /// the first failed piece.
    pub smart_ban: Option<Box<SmartBan>>,
    /// The name came from the user; metadata does not replace it.
    pub user_named: bool,
    /// [`TorrentFlags::SEED_MODE`]: every piece was taken as had without a check, so each is
    /// hashed before its first upload (SEC-20). `None` once all passed or the torrent was
    /// checked normally.
    pub seed_mode: Option<Box<SeedMode>>,
    pub picker: Option<Box<PiecePicker>>,
    /// Pieces we have while there is no picker (stopped, or before the check finished). Set it
    /// through `set_have`, which keeps a complete set as `have_all` instead.
    pub have: Option<Bitfield>,
    /// Every piece, held without a bitfield (libtorrent `m_have_all`): a stopped seed, the
    /// usual torrent of a large library, needs no bit per piece. `have` is `None` then.
    pub have_all: bool,
    /// Partial pieces while there is no picker: (piece, finished blocks), from resume data or
    /// saved when the torrent stopped. Restored into the picker once resume data is verified.
    pub unfinished: Vec<(u32, Bitfield)>,
    /// Absent until the torrent uses storage or loads saved file records.
    data_files: Option<Box<DataFiles>>,
    /// True once `have` was verified this session (by a check or by resume verification).
    pub checked: bool,
    pub checking: bool,
    /// Pieces checked so far; [`CHECK_QUEUED`] while the check waits for its drive (D48).
    /// (One field for both: a stopped torrent's size counts, D21.)
    pub checked_pieces: u32,
    /// D83: how far an unfinished check that hashed the files got, so the next one continues
    /// it: kept when the torrent stops, saved with the resume data (taken from the storage once
    /// a minute while it runs), dropped by a finished check and by the user's Recheck.
    pub check_point: Option<Box<Checkpoint>>,
    pub file_priority: Vec<u8>,
    selection: Option<Box<Selection>>,

    pub peers: Vec<usize>,
    pub peer_list: PeerList,
    pub trackers: Vec<TrackerEntry>,
    /// A hybrid's trackers once more, for announcing under its truncated v2 hash with their own
    /// state (libtorrent's second `announce_infohash` per endpoint); kept in step with
    /// `trackers` by `sync_v2_trackers`, not shown to frontends.
    pub trackers_v2: Vec<TrackerEntry>,
    /// BEP 19 / BEP 17 web seeds.
    pub web_seeds: WebSeeds,

    /// Traffic this session; made at the first tick or transfer, so a torrent that never ran
    /// holds none (`stat()` reads zeros then).
    pub stat: Option<Box<Stat>>,
    /// All-time totals from earlier sessions.
    pub prev_uploaded: u64,
    pub prev_downloaded: u64,
    pub failed_bytes: u64,
    pub redundant_bytes: u64,
    pub added_time: i64,
    pub completed_time: i64,
    pub active_secs: f64,
    pub finished_secs: f64,
    pub seeding_secs: f64,
    pub queue_position: Option<u32>,
    pub download_limit: Bucket,
    pub upload_limit: Bucket,
    pub max_connections: Option<u32>,
    pub max_uploads: Option<u32>,
    pub num_complete: Option<u32>,
    pub num_incomplete: Option<u32>,

    /// What the auto-manager last allowed (`announces`).
    pub announce: AnnounceTo,

    pub status_dirty: bool,
    pub resume_dirty: bool,
    /// Our piece set changed: recheck interest in every peer on the next tick.
    pub interest_dirty: bool,
    /// Downloaded payload in this session (decides the tracker `completed` event).
    pub downloaded_in_session: bool,
    pub started_at: Option<Instant>,
    /// Slow enough not to count against the auto-manager's type limits (libtorrent
    /// `m_inactive`); false while stopped.
    pub inactive: bool,
    /// When a pending change of `inactive` is applied, on the `run_clock` (libtorrent
    /// `m_inactivity_timer`).
    pub inactive_change_at: Option<NonZeroU32>,
}

/// [`Torrent::checked_pieces`] of a check the disk has not taken up yet.
pub const CHECK_QUEUED: u32 = u32::MAX;

/// libtorrent's seed limits (`share_ratio_limit`, `seed_time_ratio_limit`, `seed_time_limit`) at
/// their defaults: they only rank seeds in the queue ([`Torrent::seed_rank`]) and stop nothing, so
/// they are constants here, not settings (a setting would change the remote protocol; the
/// seeding goals that stop or limit a torrent are the frontend's, D68).
pub const SEED_RATIO_LIMIT_PERCENT: u64 = 200;
pub const SEED_TIME_RATIO_LIMIT_PERCENT: u64 = 700;
pub const SEED_TIME_LIMIT_SECS: u64 = 24 * 60 * 60;

impl Torrent {
    /// Pieces checked so far; while the check waits for its drive, those of the check it
    /// continues (D83), else none.
    pub fn checked_pieces_done(&self) -> u32 {
        if self.checked_pieces == CHECK_QUEUED { self.check_point_done() } else { self.checked_pieces }
    }

    /// D83: the pieces an unfinished check of this torrent hashed (0 without one, or with one of
    /// another shape).
    pub fn check_point_done(&self) -> u32 {
        self.shown_check_point().map_or(0, |cp| cp.num_done())
    }

    fn shown_check_point(&self) -> Option<&Checkpoint> {
        self.check_point.as_deref().filter(|cp| cp.done.len() == self.num_pieces as usize && !self.checked)
    }

    pub fn new(
        id: TorrentId,
        info_hashes: InfoHashes,
        name: String,
        save_path: Arc<str>,
        flags: TorrentFlags,
    ) -> Torrent {
        Torrent {
            id,
            info_hashes,
            name,
            save_path,
            ti: None,
            created: None,
            private: None,
            merkle_trees: None,
            layer_fetch: None,
            total_size: 0,
            num_pieces: 0,
            piece_length: 0,
            flags,
            state: TorrentState::CheckingResumeData,
            error: None,
            storage: None,
            moving: None,
            moves_pending: 0,
            renames_pending: 0,
            renamed_files: BTreeMap::new(),
            fetch: None,
            pex: None,
            smart_ban: None,
            user_named: false,
            seed_mode: None,
            picker: None,
            have: None,
            have_all: false,
            unfinished: Vec::new(),
            data_files: None,
            checked: false,
            checking: false,
            checked_pieces: 0,
            check_point: None,
            file_priority: Vec::new(),
            selection: None,
            peers: Vec::new(),
            peer_list: PeerList::default(),
            trackers: Vec::new(),
            trackers_v2: Vec::new(),
            web_seeds: WebSeeds::default(),
            stat: None,
            prev_uploaded: 0,
            prev_downloaded: 0,
            failed_bytes: 0,
            redundant_bytes: 0,
            added_time: crate::util::stat::now_unix(),
            completed_time: 0,
            active_secs: 0.0,
            finished_secs: 0.0,
            seeding_secs: 0.0,
            queue_position: None,
            download_limit: Bucket::new(0),
            upload_limit: Bucket::new(0),
            max_connections: None,
            max_uploads: None,
            num_complete: None,
            num_incomplete: None,
            announce: AnnounceTo::ALL,
            status_dirty: true,
            resume_dirty: true,
            interest_dirty: false,
            downloaded_in_session: false,
            started_at: None,
            inactive: false,
            inactive_change_at: None,
        }
    }

    /// Store key: the info-hash in hex. Made when the store is used rather than kept, since
    /// every torrent would hold its 40 or 64 bytes for the few calls that need it.
    pub fn key(&self) -> String {
        self.info_hashes.key_hex()
    }

    /// This session's traffic (zeros for a torrent that has not run).
    pub fn stat(&self) -> Stat {
        self.stat.as_deref().copied().unwrap_or_default()
    }

    pub fn set_metadata(&mut self, ti: Arc<TorrentInfo>) {
        self.total_size = ti.total_size();
        self.num_pieces = ti.num_pieces();
        self.piece_length = ti.piece_length();
        if self.name.is_empty() {
            self.name = ti.name().to_owned();
        }
        let n = ti.num_files();
        if self.file_priority.len() != n {
            self.file_priority.resize(n, DownloadPriority::NORMAL.0);
        }
        if self.created.is_none() {
            self.created = Created::of(&ti);
        }
        self.private = Some(ti.is_private());
        self.ti = Some(ti);
        self.merkle_trees = None;
        self.refresh_selection();
        self.apply_renames();
    }

    /// Cache file lengths when metadata or priorities change, never on a status tick.
    pub fn refresh_selection(&mut self) {
        if let Some(ti) = &self.ti {
            self.set_selection(Some(FileSizes::from_metadata(ti, &self.file_priority)), None);
        }
    }

    fn set_selection(&mut self, sizes: Option<FileSizes>, pieces: Option<Bitfield>) {
        self.selection = if pieces.is_none() && sizes.is_some_and(|s| s.selected == self.total_size) {
            None
        } else {
            Some(Box::new(Selection { sizes, pieces }))
        };
    }

    pub fn restore_selection(&mut self, r: &ResumeData) {
        if self.ti.is_some() {
            // Imported resume data can override priorities. Trust the file list for sizes.
            self.refresh_selection();
        } else if self.has_metadata() {
            let pieces = r.wanted_pieces.as_ref().filter(|w| w.len() == self.num_pieces as usize).cloned();
            // Old single-file records need no metadata read.
            let sizes = r.file_sizes.or_else(|| {
                (self.file_priority.len() == 1).then(|| FileSizes {
                    total: self.total_size,
                    selected: if self.file_priority[0] == 0 { 0 } else { self.total_size },
                })
            });
            self.set_selection(sizes, pieces);
        }
    }

    pub fn upgrade_file_sizes(&mut self, ti: &TorrentInfo) {
        let sizes = FileSizes::from_metadata(ti, &self.file_priority);
        let pieces = self.selection.take().and_then(|s| s.pieces);
        self.set_selection(Some(sizes), pieces);
        self.status_dirty = true;
        self.resume_dirty = true;
    }

    pub fn file_sizes(&self) -> Option<FileSizes> {
        match &self.selection {
            Some(s) => s.sizes,
            None if self.has_metadata() => {
                Some(FileSizes { total: self.total_size, selected: self.total_size })
            }
            None => None,
        }
    }

    pub fn wanted_pieces(&self) -> Option<&Bitfield> {
        self.selection.as_ref()?.pieces.as_ref()
    }

    /// Drops the metadata of a torrent that is not running (it stays in the session store),
    /// keeping which pieces are wanted.
    pub fn drop_metadata(&mut self) {
        if let Some(ti) = self.ti.take() {
            self.set_selection(self.file_sizes(), wanted_mask(&ti, &self.file_priority));
        }
        self.merkle_trees = None;
    }

    /// Gives `ti` the names in `renamed_files` (libtorrent `torrent::init`, "MAPPED FILES").
    /// Indices past the last file are ignored.
    pub fn apply_renames(&mut self) {
        let Some(ti) = &mut self.ti else { return };
        let n = ti.num_files();
        let fs = ti.files();
        let todo: Vec<_> = self
            .renamed_files
            .iter()
            .filter(|&(&i, name)| (i as usize) < n && fs.file_path(i as usize, "") != *name)
            .collect();
        if todo.is_empty() {
            return;
        }
        let ti = Arc::make_mut(ti);
        for (&i, name) in todo {
            ti.rename_file(i as usize, name);
        }
    }

    /// File `file` is now stored as `name`: records it (dropping the entry when it is the
    /// metadata's own name again) and renames it in `ti`. A file that duplicate resolution
    /// renamed keeps its entry under the metadata's own name, which it would not get back at the
    /// next load (libtorrent 2.0.16 ff5b619ee, "fix renaming sanitized files back to their
    /// original name").
    pub fn file_renamed(&mut self, file: u32, name: &str) {
        let Some(ti) = &mut self.ti else { return };
        if ti.orig_files().file_path(file as usize, "") == name && !ti.renamed_on_load(file as usize) {
            self.renamed_files.remove(&file);
        } else {
            self.renamed_files.insert(file, name.to_owned());
        }
        Arc::make_mut(ti).rename_file(file as usize, name);
    }

    /// Makes `trackers_v2` list the same trackers as `trackers` (a hybrid) or none, keeping the
    /// announce state of the ones it had.
    pub fn sync_v2_trackers(&mut self) {
        let hybrid = self.info_hashes.has_v1() && self.info_hashes.has_v2();
        if !hybrid {
            self.trackers_v2.clear();
            return;
        }
        let same = self.trackers_v2.len() == self.trackers.len()
            && self.trackers_v2.iter().zip(&self.trackers).all(|(a, b)| a.url == b.url && a.tier == b.tier);
        if same {
            return;
        }
        let mut old = std::mem::take(&mut self.trackers_v2);
        self.trackers_v2 = self
            .trackers
            .iter()
            .map(|t| match old.iter().position(|o| o.url == t.url) {
                Some(i) => {
                    let mut e = old.swap_remove(i);
                    e.tier = t.tier;
                    e
                }
                None => TrackerEntry::new(t.url.clone(), t.tier),
            })
            .collect();
    }

    /// Adds a tracker, keeping the list sorted by tier and free of duplicates; the URL comes
    /// from `urls`, shared with the other torrents. The list grows one entry at a time: a
    /// doubling `Vec` would hold four entries for the usual two trackers, in every stopped
    /// torrent. Invalid tracker URLs are dropped (libtorrent 2.0.13 `is_valid_tracker_url`).
    pub fn add_tracker(&mut self, url: &str, tier: u32, urls: &mut StrPool) {
        let url = url.trim();
        if self.trackers.iter().any(|t| &*t.url == url) || !is_valid_tracker_url(url) {
            return;
        }
        let pos = self.trackers.iter().position(|t| t.tier > tier).unwrap_or(self.trackers.len());
        self.trackers.reserve_exact(1);
        self.trackers.insert(pos, TrackerEntry::new(urls.intern(url), tier));
    }

    /// Appends the session's extra trackers (D66): each of `tiers` becomes one tier after the
    /// torrent's last, so the torrent's own trackers are asked first. Repeats of a tracker the
    /// torrent has and invalid URLs are dropped ([`Torrent::add_tracker`]), and a tier they
    /// empty takes no number. Never call it for a private torrent.
    pub fn append_trackers(&mut self, tiers: &[Vec<String>], urls: &mut StrPool) {
        let mut tier = self.trackers.iter().map(|t| t.tier).max().map_or(0, |last| last.saturating_add(1));
        for group in tiers {
            let before = self.trackers.len();
            for url in group {
                self.add_tracker(url, tier, urls);
            }
            if self.trackers.len() != before {
                tier = tier.saturating_add(1);
            }
        }
    }

    /// After the announce to tracker `index` failed: whether that left a private torrent with
    /// no tracker that answers, which is when the Logger gets a line. A private torrent has no
    /// other source of peers; a public one finds them through the DHT, PEX and local
    /// discovery, and public trackers that do not answer are common, so those failures show
    /// only on the Trackers tab. True for the first failure of the last tracker that had not
    /// failed, not for the retries after it: one line each time the torrent loses them all.
    /// Private (BEP 27) as far as known: from the metadata while it is loaded, else from the
    /// flag kept with a stopped torrent (`private`).
    pub fn known_private(&self) -> bool {
        self.private == Some(true) || self.ti.as_ref().is_some_and(|ti| ti.is_private())
    }

    pub fn trackers_went_silent(&self, index: usize) -> bool {
        self.private == Some(true)
            && self.trackers.get(index).is_some_and(|tr| tr.fails() == 1)
            && self.trackers.iter().all(|tr| tr.fails() > 0)
    }

    /// libtorrent `replace_trackers`: the new list, ordered by tier (stably), without empty
    /// URLs and repeats. A URL that was in the list keeps its entry's state (next announce,
    /// `started` sent, scrape), as libtorrent keeps what a client passes back from `trackers()`;
    /// new ones are announced to on the next tick.
    pub fn replace_trackers(&mut self, list: &[(String, u32)], urls: &mut StrPool) {
        let mut old = std::mem::take(&mut self.trackers);
        let mut sorted: Vec<&(String, u32)> = list.iter().collect();
        sorted.sort_by_key(|(_, tier)| *tier);
        for (url, tier) in sorted {
            let url = url.trim();
            if url.is_empty() || self.trackers.iter().any(|t| &*t.url == url) {
                continue;
            }
            let entry = match old.iter().position(|t| &*t.url == url) {
                Some(i) => {
                    let mut e = old.swap_remove(i);
                    e.tier = *tier;
                    e
                }
                None => TrackerEntry::new(urls.intern(url), *tier),
            };
            self.trackers.push(entry);
        }
        self.trackers.shrink_to_fit();
    }

    /// The info dictionary is known (it may still be in the store rather than loaded).
    pub fn has_metadata(&self) -> bool {
        self.num_pieces > 0
    }

    /// Started: checking or transferring, or fetching metadata.
    pub fn is_active(&self) -> bool {
        self.storage.is_some() || self.fetch.is_some() || self.layer_fetch.is_some()
    }

    pub fn is_paused(&self) -> bool {
        self.flags.contains(TorrentFlags::PAUSED)
    }

    /// The pieces we have: the picker's while there is one, else the stored set; `None` when
    /// unknown (the files must be checked).
    pub fn have_bits(&self) -> Option<HaveRef<'_>> {
        match (&self.picker, &self.have) {
            (Some(p), _) => Some(HaveRef::Bits(p.have())),
            (None, Some(h)) => Some(HaveRef::Bits(h)),
            (None, None) if self.have_all => Some(HaveRef::All(self.num_pieces as usize)),
            (None, None) => None,
        }
    }

    /// The stored piece set, whatever the picker says: the resume data's set while the check
    /// that confirms it is queued or running (`Engine::start_torrent` keeps it until
    /// `on_checked`), so a torrent stopped or saved meanwhile does not forget its pieces.
    pub fn stored_have(&self) -> Option<HaveRef<'_>> {
        match &self.have {
            Some(h) => Some(HaveRef::Bits(h)),
            None if self.have_all => Some(HaveRef::All(self.num_pieces as usize)),
            None => None,
        }
    }

    /// Stores the pieces we have while there is no picker; a complete set is kept as
    /// `have_all` (libtorrent drops a seed's bitfield the same way).
    pub fn set_have(&mut self, have: Option<Bitfield>) {
        let n = self.num_pieces as usize;
        self.have_all = have.as_ref().is_some_and(|h| n > 0 && h.len() == n && h.all_set());
        self.have = have.filter(|_| !self.have_all);
    }

    pub fn num_have(&self) -> u32 {
        self.have_bits().map_or(0, |b| b.count() as u32)
    }

    pub fn is_seed(&self) -> bool {
        self.num_pieces > 0 && self.num_have() == self.num_pieces
    }

    /// Finished as far as its peers go: seeds are redundant and not connected to. Not while a
    /// v2-only torrent fetches its piece layers, whose hashes it can only get from peers, the
    /// seeds above all: its stored pieces may say it is complete (a restored seed whose stored
    /// layers failed their check), but it cannot verify a piece until the layers are in.
    pub fn done_with_seeds(&self) -> bool {
        self.layer_fetch.is_none() && self.is_finished()
    }

    /// Adds `dt` seconds of running time to the active, finished and seeding times. Returns
    /// whether the active or seeding time completed a whole minute.
    ///
    /// Our addition: libtorrent posts no status update for time passing, so an idle seed's
    /// seeding time would stay as it was at its last transfer, and a frontend's time-based
    /// seeding goal (Rookparcel's, or Sonarr's seed time through the Web API) would never be
    /// reached. A status update a minute keeps them current at that granularity, staggered
    /// across torrents by when each started.
    pub fn add_running_time(&mut self, dt: f64) -> bool {
        let minutes = |t: &Torrent| (t.active_secs as u64 / 60, t.seeding_secs as u64 / 60);
        let before = minutes(self);
        self.active_secs += dt;
        if self.is_finished() {
            self.finished_secs += dt;
        }
        if self.is_seed() {
            self.seeding_secs += dt;
        }
        minutes(self) != before
    }

    /// Runs without counting against `active_downloads` / `active_seeds` (libtorrent
    /// `is_inactive`).
    pub fn is_inactive(&self, s: &Settings) -> bool {
        s.dont_count_slow_torrents && self.inactive
    }

    /// How much a finished torrent wants to seed, for the auto-manager's order of seeds (libtorrent
    /// `torrent::seed_rank`): first those below the seed limits, then those just started (no
    /// oscillation), then those whose swarm has no other seed, then the most downloaders per seed
    /// (scrape counts, else the peer list). The limits are libtorrent's defaults, not settings:
    /// [`SEED_RATIO_LIMIT_PERCENT`], [`SEED_TIME_RATIO_LIMIT_PERCENT`], [`SEED_TIME_LIMIT_SECS`].
    pub fn seed_rank(&self) -> u32 {
        const SEED_RATIO_NOT_MET: u32 = 0x4000_0000;
        const NO_SEEDS: u32 = 0x2000_0000;
        const RECENTLY_STARTED: u32 = 0x1000_0000;
        const PRIO_MASK: u32 = 0x0fff_ffff;
        // A seed being checked has a fresh picker that knows no piece until the check ends: it
        // ranks as the seed it is listed as, or the auto-manager would pause it for a queued
        // seed, whose check would then rank it 0 in turn. libtorrent keeps checking torrents
        // out of its seed list altogether.
        if !self.is_finished() && !self.checking {
            return 0;
        }
        let seed = self.is_seed() || self.checking;
        let scale: u64 = if seed { 1000 } else { 500 };
        let mut ret = 0;
        let (act, fin) = (self.active_secs as u64, self.finished_secs as u64);
        let download_time = act.saturating_sub(fin);
        // downloaded may be 0 for a torrent added as a seed: its size stands in
        let downloaded = (self.prev_downloaded + self.stat().download_payload.total).max(self.total_size);
        let uploaded = self.prev_uploaded + self.stat().upload_payload.total;
        if fin < SEED_TIME_LIMIT_SECS
            && download_time > 1
            && fin * 100 / download_time < SEED_TIME_RATIO_LIMIT_PERCENT
            && downloaded > 0
            && uploaded.saturating_mul(100) / downloaded < SEED_RATIO_LIMIT_PERCENT
        {
            ret |= SEED_RATIO_NOT_MET;
        }
        if !self.is_paused() && act < 30 * 60 {
            ret |= RECENTLY_STARTED;
        }
        // a running seed counts itself in the tracker's figure
        let self_seed = u32::from(seed && !self.is_paused());
        let seeds = match self.num_complete {
            Some(c) => c.saturating_sub(self_seed),
            None => self.peer_list.num_seeds() as u32,
        };
        let downloaders = match self.num_incomplete {
            Some(i) => i,
            None => self.peer_list.len().saturating_sub(self.peer_list.num_seeds()) as u32,
        };
        if seeds == 0 {
            ret |= NO_SEEDS | (downloaders & PRIO_MASK);
        } else {
            ret |= ((1 + u64::from(downloaders)) * scale / u64::from(seeds)).min(u64::from(PRIO_MASK)) as u32;
        }
        ret
    }

    /// The payload rate is below the inactivity threshold of its direction (libtorrent
    /// `is_inactive_internal`).
    fn below_inactive_rate(&self, s: &Settings) -> bool {
        let stat = self.stat();
        if self.is_finished() {
            (stat.upload_payload.rate() as i64) < s.inactive_up_rate as i64
        } else {
            (stat.download_payload.rate() as i64) < s.inactive_down_rate as i64
        }
    }

    /// The inactivity part of libtorrent `second_tick` and `on_inactivity_tick`, called each
    /// tick while running. Becoming inactive waits `auto_manage_startup` seconds of slowness;
    /// becoming active again applies at once (2.0.14 51e2d70dcd). Returns whether the
    /// auto-manager should reconsider (a change while `dont_count_slow_torrents` is on).
    pub fn update_inactive(&mut self, now: Instant, s: &Settings) -> bool {
        let inactive = self.below_inactive_rate(s);
        let clock = self.run_clock(now);
        if s.dont_count_slow_torrents {
            if inactive == self.inactive {
                self.inactive_change_at = None;
            } else if self.inactive_change_at.is_none() {
                let delay = if inactive { s.auto_manage_startup } else { 0 };
                let at = clock.get().saturating_add(delay.saturating_mul(10));
                self.inactive_change_at = NonZeroU32::new(at);
            }
        }
        match self.inactive_change_at {
            Some(at) if clock >= at => {
                self.inactive_change_at = None;
                if inactive == self.inactive {
                    return false;
                }
                self.inactive = inactive;
                s.dont_count_slow_torrents
            }
            _ => false,
        }
    }

    /// `inactive_change_at`'s clock: tenths of a second since the torrent started, plus one
    /// (a `u32` rather than an `Instant` keeps a stopped torrent compact).
    fn run_clock(&self, now: Instant) -> NonZeroU32 {
        let tenths = self.started_at.map_or(0, |at| now.saturating_duration_since(at).as_millis() / 100);
        NonZeroU32::new((tenths.min(u32::MAX as u128 - 1) + 1) as u32).expect("plus one")
    }

    /// Takes the inactivity state as it is now, dropping a pending change (libtorrent
    /// `on_inactivity_tick` as `update_count_slow` calls it when the setting changes).
    pub fn settle_inactive(&mut self, s: &Settings) {
        self.inactive_change_at = None;
        self.inactive = self.below_inactive_rate(s);
    }

    /// BEP 16 super seeding is in effect: the flag is set and we are a checked seed
    /// (libtorrent keeps `m_super_seeding` only for seeds, see `files_checked`).
    pub fn super_seeding(&self) -> bool {
        self.flags.contains(TorrentFlags::SUPER_SEEDING) && !self.checking && self.is_seed()
    }

    /// Gives the picker the piece priorities the file priorities and `FIRST_LAST_PIECES` make.
    pub fn push_piece_priorities(&mut self) {
        let first_last = self.flags.contains(TorrentFlags::FIRST_LAST_PIECES);
        if let (Some(ti), Some(p)) = (&self.ti, self.picker.as_mut()) {
            for (i, &pr) in piece_priorities(ti, &self.file_priority, first_last).iter().enumerate() {
                p.set_piece_priority(i as u32, pr);
            }
        }
    }

    /// Every wanted piece is done (libtorrent `is_finished`).
    pub fn is_finished(&self) -> bool {
        match (&self.picker, self.have_bits(), &self.ti) {
            (Some(p), _, _) => p.is_finished(),
            (None, Some(have), Some(ti)) => {
                let prio = piece_priorities(ti, &self.file_priority, false);
                (0..have.len()).all(|i| prio[i] == 0 || have.get(i))
            }
            (None, Some(have), None) if self.wanted_pieces().is_some() => {
                let w = self.wanted_pieces().expect("checked");
                (0..have.len()).all(|i| !w.get(i) || have.get(i))
            }
            (None, Some(have), None) => {
                // Without metadata we can only tell for "download everything".
                have.all_set()
                    || (self.file_priority.iter().all(|&p| p == 0) && !self.file_priority.is_empty())
            }
            (None, None, _) => false,
        }
    }

    pub fn piece_size(&self, piece: u32) -> u64 {
        if piece + 1 == self.num_pieces {
            self.total_size - self.piece_length as u64 * (self.num_pieces as u64 - 1)
        } else {
            self.piece_length as u64
        }
    }

    /// The piece size block requests are sized by: shorter at file ends in v2-only torrents
    /// ([`TorrentInfo::piece_size_for_req`]).
    pub fn piece_size_for_req(&self, piece: u32) -> u64 {
        match &self.ti {
            Some(ti) => ti.piece_size_for_req(piece) as u64,
            None => self.piece_size(piece),
        }
    }

    /// D83: the pieces the status counts: those we have, or while a stopped torrent knows only
    /// an unfinished check, the pieces it found good. Only shown: a
    /// piece is had once the check that confirms it is done.
    pub(crate) fn shown_have(&self) -> Option<HaveRef<'_>> {
        match self.have_bits() {
            Some(h) => Some(h),
            None if self.picker.is_none() => self.shown_check_point().map(|cp| HaveRef::Bits(&cp.have)),
            None => None,
        }
    }

    /// Bytes on disk and verified, plus finished blocks of partial pieces.
    pub fn total_done(&self) -> u64 {
        self.done_of(self.have_bits())
    }

    fn done_of(&self, have: Option<HaveRef<'_>>) -> u64 {
        let Some(have) = have else { return 0 };
        let mut done = have.count() as u64 * self.piece_length as u64;
        if self.num_pieces > 0 && have.get(self.num_pieces as usize - 1) {
            done = done - self.piece_length as u64 + self.piece_size(self.num_pieces - 1);
        }
        match &self.picker {
            Some(p) => done += p.partial_finished_blocks() as u64 * BLOCK_SIZE as u64,
            None => {
                let blocks: usize = self.unfinished.iter().map(|(_, b)| b.count()).sum();
                done += blocks as u64 * BLOCK_SIZE as u64;
            }
        }
        done.min(self.total_size)
    }

    /// (wanted bytes, wanted bytes done), at piece granularity.
    #[cfg(test)]
    pub fn wanted(&self) -> (u64, u64) {
        self.wanted_of(self.have_bits())
    }

    /// (wanted bytes, wanted bytes done) with `have`, at piece granularity.
    fn wanted_of(&self, have: Option<HaveRef<'_>>) -> (u64, u64) {
        let prio: Vec<bool> = match (&self.picker, &self.ti, self.wanted_pieces()) {
            (Some(p), _, _) => (0..self.num_pieces).map(|i| p.piece_priority(i) > 0).collect(),
            (None, Some(ti), _) => {
                piece_priorities(ti, &self.file_priority, false).iter().map(|&p| p > 0).collect()
            }
            (None, None, Some(w)) => (0..w.len()).map(|i| w.get(i)).collect(),
            (None, None, None) => return (self.total_size, self.done_of(have)),
        };
        let mut wanted = 0;
        let mut done = 0;
        for i in 0..self.num_pieces {
            if prio[i as usize] {
                let size = self.piece_size(i);
                wanted += size;
                if have.is_some_and(|h| h.get(i as usize)) {
                    done += size;
                }
            }
        }
        (wanted, done)
    }

    /// The bytes we still need, for tracker `left`. Without metadata the size is unknown;
    /// libtorrent then reports 16 KiB, so trackers don't take us for a seed. So do we while
    /// the piece layers are fetched ([`done_with_seeds`](Self::done_with_seeds)): a tracker
    /// leaves seeds out of a seed's peer list, and they have the hashes.
    pub fn bytes_left(&self) -> u64 {
        if !self.has_metadata() {
            return 16 * 1024;
        }
        let left = self.total_size.saturating_sub(self.total_done());
        if self.layer_fetch.is_some() { left.max(16 * 1024) } else { left }
    }

    pub fn settled_state(&self) -> TorrentState {
        if !self.has_metadata() {
            TorrentState::DownloadingMetadata
        } else if self.is_seed() {
            TorrentState::Seeding
        } else if self.is_finished() {
            TorrentState::Finished
        } else {
            TorrentState::Downloading
        }
    }

    /// Where it announces while running: everywhere when not auto-managed (forced), else what
    /// the auto-manager allowed.
    pub fn announces(&self) -> AnnounceTo {
        if self.flags.contains(TorrentFlags::AUTO_MANAGED) { self.announce } else { AnnounceTo::ALL }
    }

    pub fn status(
        &self,
        num_peers: u32,
        num_seeds: u32,
        rates: (u32, u32, u32, u32),
        now: Instant,
    ) -> TorrentStatus {
        // D83: a stopped check's good pieces count in what is shown
        let shown = self.shown_have();
        let (wanted, wanted_done) = self.wanted_of(shown);
        let total_done = self.done_of(shown);
        let finished = self.is_finished();
        let progress_ppm = if let Some(f) = &self.fetch {
            // libtorrent reports the metadata download as progress in this state.
            let (have, total) = f.progress();
            ppm(have as u64, total as u64)
        } else if self.checking || self.state == TorrentState::CheckingFiles {
            ppm(self.checked_pieces_done() as u64, self.num_pieces as u64)
        } else if finished {
            1_000_000
        } else {
            ppm(wanted_done, wanted)
        };
        let next_announce = self
            .trackers
            .iter()
            .filter_map(TrackerEntry::next_announce)
            .min()
            .map(|t| t.saturating_duration_since(now).as_secs() as u32);
        TorrentStatus {
            id: self.id,
            info_hashes: self.info_hashes,
            name: self.name.clone(),
            save_path: self.save_path.to_string(),
            state: self.state,
            flags: self.flags,
            error: self.error.clone().unwrap_or_default(),
            has_metadata: self.has_metadata(),
            private: self.private,
            is_finished: finished,
            is_seeding: self.is_seed(),
            super_seeding: self.super_seeding(),
            moving_storage: self.moves_pending > 0,
            waiting_for_network: false,
            check_queued: self.checking && self.checked_pieces == CHECK_QUEUED,
            progress_ppm,
            queue_position: self.queue_position,
            download_rate: rates.0,
            upload_rate: rates.1,
            download_payload_rate: rates.2,
            upload_payload_rate: rates.3,
            num_seeds,
            num_peers,
            list_seeds: self.peer_list.num_seeds() as u32,
            list_peers: self.peer_list.len() as u32,
            num_complete: self.num_complete,
            num_incomplete: self.num_incomplete,
            num_connections: num_peers,
            distributed_copies: self.picker.as_ref().map(|p| p.distributed_copies()),
            total_download: self.stat().total_download(),
            total_upload: self.stat().total_upload(),
            total_payload_download: self.stat().download_payload.total,
            total_payload_upload: self.stat().upload_payload.total,
            total_failed_bytes: self.failed_bytes,
            total_redundant_bytes: self.redundant_bytes,
            all_time_download: self.prev_downloaded + self.stat().download_payload.total,
            all_time_upload: self.prev_uploaded + self.stat().upload_payload.total,
            total: self.total_size,
            total_done,
            total_wanted: wanted,
            total_wanted_done: wanted_done,
            file_sizes: self.file_sizes(),
            num_pieces: shown.map_or(0, |h| h.count() as u32),
            pieces_total: self.num_pieces,
            piece_length: self.piece_length,
            added_time: self.added_time,
            completed_time: self.completed_time,
            last_seen_complete: 0,
            active_duration: self.active_secs as u64,
            finished_duration: self.finished_secs as u64,
            seeding_duration: self.seeding_secs as u64,
            current_tracker: self
                .trackers
                .iter()
                .find(|t| t.working())
                .map(|t| t.url.to_string())
                .unwrap_or_default(),
            next_announce,
            num_trackers: self.trackers.len() as u32,
            announce_interval: self.trackers.iter().filter_map(TrackerEntry::interval).max(),
            announcing_to_trackers: !self.is_paused() && self.announces().trackers,
            announcing_to_lsd: !self.is_paused() && self.announces().lsd,
            announcing_to_dht: !self.is_paused() && self.announces().dht,
            download_limit: self.download_limit.limit,
            upload_limit: self.upload_limit.limit,
            connections_limit: self.max_connections,
            uploads_limit: self.max_uploads,
            remote_held: false,
        }
    }

    pub fn file_history(&mut self) -> Arc<FileHistory> {
        self.data_files.get_or_insert_with(Box::default).history.clone()
    }

    pub fn restore_files(&mut self, r: &ResumeData) {
        let count = self.ti.as_ref().map(|ti| ti.num_files());
        let allocated: Vec<u32> =
            r.allocated.iter().copied().filter(|&f| count.is_none_or(|n| (f as usize) < n)).collect();
        let marks = &r.file_marks;
        self.data_files = (!allocated.is_empty() || !marks.is_empty() || r.folders_checked).then(|| {
            Box::new(DataFiles {
                history: Arc::new(FileHistory::from_marks(marks.clone(), &r.folder_marks)),
                allocated,
            })
        });
    }

    /// D92: files the disk made at full length.
    pub fn note_allocated(&mut self, files: &[u32]) {
        for &f in files {
            let list = &mut self.data_files.get_or_insert_with(Box::default).allocated;
            if let Err(i) = list.binary_search(&f) {
                list.insert(i, f);
                self.resume_dirty = true;
            }
        }
    }

    pub fn forget_allocated(&mut self, files: &[u32]) {
        if let Some(data) = self.data_files.as_mut() {
            data.allocated.retain(|f| files.binary_search(f).is_err());
        }
    }

    pub fn allocated(&self) -> &[u32] {
        self.data_files.as_deref().map_or(&[], |data| data.allocated.as_slice())
    }

    pub fn resume_data(&self) -> ResumeData {
        let mut trackers: Vec<Vec<String>> = Vec::new();
        for t in &self.trackers {
            match trackers.last_mut() {
                Some(tier)
                    if self
                        .trackers
                        .iter()
                        .find(|x| *x.url == *tier[0])
                        .is_some_and(|x| x.tier == t.tier) =>
                {
                    tier.push(t.url.to_string())
                }
                _ => trackers.push(vec![t.url.to_string()]),
            }
        }
        ResumeData {
            info_hashes: self.info_hashes,
            name: self.name.clone(),
            save_path: self.save_path.to_string(),
            // Only verified pieces are written, so a crash never makes us trust unchecked data.
            // In seed mode none are verified as a whole: the next start checks the files.
            pieces: if self.seed_mode.is_some() {
                None
            } else if self.checked || self.picker.is_none() {
                self.have_bits().map(HaveRef::to_bitfield)
            } else {
                // Being checked: the resume data's set while that is what is checked (it is
                // what the record said already), nothing during a full check.
                self.stored_have().map(HaveRef::to_bitfield)
            },
            unfinished: match &self.picker {
                Some(p) if self.checked => p.unfinished_pieces(),
                // the resume data's, until the check is done; empty during a full check
                Some(_) => self.unfinished.clone(),
                None if self.have.is_some() || self.have_all => self.unfinished.clone(),
                None => Vec::new(),
            },
            total_uploaded: self.prev_uploaded + self.stat().upload_payload.total,
            total_downloaded: self.prev_downloaded + self.stat().download_payload.total,
            active_time: self.active_secs as u64,
            finished_time: self.finished_secs as u64,
            seeding_time: self.seeding_secs as u64,
            added_time: self.added_time,
            completed_time: self.completed_time,
            paused: self.is_paused(),
            auto_managed: self.flags.contains(TorrentFlags::AUTO_MANAGED),
            stop_when_ready: self.flags.contains(TorrentFlags::STOP_WHEN_READY),
            sequential_download: self.flags.contains(TorrentFlags::SEQUENTIAL_DOWNLOAD),
            first_last_pieces: self.flags.contains(TorrentFlags::FIRST_LAST_PIECES),
            allocated: self.allocated().to_vec(),
            file_marks: self.data_files.as_ref().map(|d| d.history.snapshot()).unwrap_or_default(),
            folder_marks: self.data_files.as_ref().map(|d| d.history.folder_marks()).unwrap_or_default(),
            folders_checked: self.data_files.as_ref().is_some_and(|d| d.history.checked()),
            super_seeding: self.flags.contains(TorrentFlags::SUPER_SEEDING),
            disable_dht: self.flags.contains(TorrentFlags::DISABLE_DHT),
            disable_lsd: self.flags.contains(TorrentFlags::DISABLE_LSD),
            disable_pex: self.flags.contains(TorrentFlags::DISABLE_PEX),
            extra_trackers_pending: self.flags.contains(TorrentFlags::EXTRA_TRACKERS_PENDING),
            file_priority: self.file_priority.clone(),
            wanted_pieces: match &self.ti {
                Some(ti) => wanted_mask(ti, &self.file_priority),
                None => self.wanted_pieces().cloned(),
            },
            mapped_files: self.renamed_files.clone(),
            trackers,
            peers: self.peer_list.resume_peers(100),
            url_seeds: self.web_seeds.resume_urls(WebSeedKind::UrlSeed),
            http_seeds: self.web_seeds.resume_urls(WebSeedKind::HttpSeed),
            upload_rate_limit: self.upload_limit.limit,
            download_rate_limit: self.download_limit.limit,
            max_connections: self.max_connections,
            max_uploads: self.max_uploads,
            queue_position: self.queue_position,
            total_size: self.total_size,
            file_sizes: self.file_sizes(),
            num_pieces: self.num_pieces,
            piece_length: self.piece_length,
            comment: self.created.as_ref().map(|c| c.comment.clone()).unwrap_or_default(),
            created_by: self.created.as_ref().map(|c| c.created_by.clone()).unwrap_or_default(),
            creation_date: self.created.as_ref().and_then(|c| c.creation_date),
            private: self.private,
            info: None,
            // D83: only while the files are not known to be checked
            check_point: self.check_point.as_deref().filter(|_| !self.checked).cloned(),
        }
    }

    /// The metadata summary for frontends (`TorrentHandle::metadata`) from `ti` (the torrent's
    /// own or one loaded for the call), with the text kept in `created`.
    pub fn metadata_summary(&self, ti: &TorrentInfo) -> crate::status::TorrentMetadata {
        let mut m = crate::status::TorrentMetadata::of(ti);
        if let Some(c) = &self.created {
            m.comment.clone_from(&c.comment);
            m.created_by.clone_from(&c.created_by);
            m.creation_date = c.creation_date;
        }
        m
    }

    pub fn file_entries(&self) -> Vec<FileEntry> {
        let Some(ti) = &self.ti else { return Vec::new() };
        let fs = ti.files();
        (0..fs.num_files())
            .map(|f| {
                let (first, end) = crate::metainfo::file_storage::file_piece_range_inclusive(fs, f);
                let last = end.saturating_sub(1).max(first);
                FileEntry {
                    path: fs.file_path(f, ""),
                    size: fs.file_size(f),
                    offset: fs.file_offset(f),
                    first_piece: first,
                    last_piece: last,
                    pad_file: fs.pad_file_at(f),
                    priority: DownloadPriority(self.file_priority.get(f).copied().unwrap_or(4)),
                }
            })
            .collect()
    }

    /// Completed bytes per file, at piece granularity (libtorrent `file_progress` with
    /// `piece_granularity`), for the Files tab: a stopped check's good pieces count (D83).
    pub fn file_progress(&self) -> Vec<u64> {
        let (Some(ti), Some(have)) = (&self.ti, self.shown_have()) else { return Vec::new() };
        let fs = ti.files();
        let mut out = vec![0u64; fs.num_files()];
        for p in (0..have.len()).filter(|&p| have.get(p)) {
            for s in fs.map_block(p as u32, 0, ti.piece_size(p as u32) as u64) {
                out[s.file_index] += s.size;
            }
        }
        out
    }
}

/// A torrent's piece set as `Torrent::have_bits` finds it: a bitfield, or every one of `len`
/// pieces (`Torrent::have_all`).
#[derive(Clone, Copy)]
pub(crate) enum HaveRef<'a> {
    Bits(&'a Bitfield),
    All(usize),
}

impl HaveRef<'_> {
    pub fn len(self) -> usize {
        match self {
            HaveRef::Bits(b) => b.len(),
            HaveRef::All(n) => n,
        }
    }

    pub fn get(self, i: usize) -> bool {
        match self {
            HaveRef::Bits(b) => b.get(i),
            HaveRef::All(n) => i < n,
        }
    }

    pub fn count(self) -> usize {
        match self {
            HaveRef::Bits(b) => b.count(),
            HaveRef::All(n) => n,
        }
    }

    pub fn all_set(self) -> bool {
        match self {
            HaveRef::Bits(b) => b.all_set(),
            HaveRef::All(_) => true,
        }
    }

    pub fn to_bitfield(self) -> Bitfield {
        match self {
            HaveRef::Bits(b) => b.clone(),
            HaveRef::All(n) => Bitfield::new(n, true),
        }
    }
}

/// D77: the files of `ti` that are not complete in `have` (`None`: nothing is known, every file
/// is incomplete). A file is complete when every piece it overlaps passed its hash check; pad
/// files and empty files are always complete. Which files carry `.!ut` is derived from this,
/// never stored.
pub(crate) fn incomplete_files(ti: &TorrentInfo, have: Option<HaveRef<'_>>) -> Vec<bool> {
    let fs = ti.files();
    (0..fs.num_files())
        .map(|f| {
            if fs.pad_file_at(f) || fs.file_size(f) == 0 {
                return false;
            }
            let (first, end) = crate::metainfo::file_storage::file_piece_range_inclusive(fs, f);
            match have {
                None => true,
                Some(HaveRef::All(n)) => (end as usize) > n,
                Some(HaveRef::Bits(b)) => {
                    end as usize > b.len() || !b.all_set_in(first as usize, end as usize, first as usize)
                }
            }
        })
        .collect()
}

/// D77: the files `piece` completed, now that it is in `have`: those it overlaps (not pad
/// files, not empty ones) whose every piece is in `have` (libtorrent's `file_completed_alert`
/// in `torrent::we_have`). Each file's pieces are looked at from `piece` outwards, so a
/// sequential download's next missing piece answers at once. (`map_block` gives each file once.)
pub(crate) fn files_completed_by(ti: &TorrentInfo, have: &Bitfield, piece: u32) -> Vec<u32> {
    let fs = ti.files();
    let mut out = Vec::new();
    for s in fs.map_block(piece, 0, ti.piece_size(piece) as u64) {
        let f = s.file_index;
        if fs.pad_file_at(f) || fs.file_size(f) == 0 {
            continue;
        }
        let (first, end) = crate::metainfo::file_storage::file_piece_range_inclusive(fs, f);
        if end as usize <= have.len() && have.all_set_in(first as usize, end as usize, piece as usize) {
            out.push(f as u32);
        }
    }
    out
}

/// libtorrent `torrent::update_piece_priorities`: a piece gets the highest priority of the
/// files it overlaps (pad files don't count). With `first_last` (`TorrentFlags::
/// FIRST_LAST_PIECES`) the first and last pieces of each wanted file get the top priority:
/// as many as hold 1 % of the file, at least one (qBittorrent's
/// `applyFirstLastPiecePriority`). Which pieces are wanted is the same either way.
pub(crate) fn piece_priorities(ti: &TorrentInfo, file_priority: &[u8], first_last: bool) -> Vec<u8> {
    let fs = ti.files();
    let n = ti.num_pieces();
    let mut prio = vec![0u8; n as usize];
    for f in 0..fs.num_files() {
        if fs.file_size(f) == 0 || fs.file_flags(f).contains(FileFlags::PAD_FILE) {
            continue;
        }
        let p = file_priority.get(f).copied().unwrap_or(4);
        if p == 0 {
            continue;
        }
        // libtorrent's "inclusive" range includes partially covered pieces; `end` is exclusive.
        let (first, end) = crate::metainfo::file_storage::file_piece_range_inclusive(fs, f);
        let end = end.min(n);
        for piece in first..end {
            prio[piece as usize] = prio[piece as usize].max(p);
        }
        if first_last && first < end {
            let len = ti.piece_length().max(1) as u64;
            let k = fs.file_size(f).div_ceil(100).div_ceil(len).clamp(1, (end - first) as u64) as u32;
            for piece in (first..first + k).chain(end - k..end) {
                prio[piece as usize] = DownloadPriority::TOP.0;
            }
        }
    }
    prio
}

/// The pieces some downloaded file touches, as [`piece_priorities`] gives them; `None` when
/// every piece is wanted.
pub(crate) fn wanted_mask(ti: &TorrentInfo, file_priority: &[u8]) -> Option<Bitfield> {
    let prio = piece_priorities(ti, file_priority, false);
    if prio.iter().all(|&p| p > 0) {
        return None;
    }
    let mut mask = Bitfield::new(prio.len(), false);
    for (i, &p) in prio.iter().enumerate() {
        mask.set(i, p > 0);
    }
    Some(mask)
}

fn ppm(done: u64, total: u64) -> u32 {
    if total == 0 { 0 } else { (done as u128 * 1_000_000 / total as u128).min(1_000_000) as u32 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disk::tests::make_torrent;

    /// Time passing marks a whole minute, so an idle seed's status (and a time-based seeding
    /// goal) does not stand still between transfers.
    #[test]
    fn running_time_reports_each_whole_minute() {
        let (bytes, _) = make_torrent(&[("a", 20_000)], 16 * 1024);
        let ti = Arc::new(TorrentInfo::from_bytes(&bytes).unwrap());
        let mut t = Torrent::new(
            TorrentId::default(),
            ti.info_hashes(),
            String::new(),
            "/x".into(),
            TorrentFlags::DEFAULT,
        );
        t.set_metadata(ti);
        t.have = Some(Bitfield::new(2, true));
        assert!(t.is_seed());
        let ticks: Vec<bool> = (0..130).map(|_| t.add_running_time(1.0)).collect();
        let minutes: Vec<usize> = ticks.iter().enumerate().filter(|(_, m)| **m).map(|(i, _)| i + 1).collect();
        assert_eq!(minutes, [60, 120], "one update a minute, not every second");
        assert_eq!((t.active_secs, t.finished_secs, t.seeding_secs), (130.0, 130.0, 130.0));

        // a download in progress counts active time only
        t.have = Some(Bitfield::new(2, false));
        t.active_secs = 59.5;
        assert!(t.add_running_time(1.0));
        assert_eq!(t.seeding_secs, 130.0);
    }

    /// libtorrent `torrent::seed_rank`: a download ranks 0; then the seed limits, a recent
    /// start and an empty swarm of seeds come first, in that order, and else the downloaders
    /// per seed decide.
    #[test]
    fn seed_rank_orders_as_libtorrents() {
        let (bytes, _) = make_torrent(&[("a", 20_000)], 16 * 1024);
        let ti = Arc::new(TorrentInfo::from_bytes(&bytes).unwrap());
        let mut t = Torrent::new(
            TorrentId::default(),
            ti.info_hashes(),
            String::new(),
            "/x".into(),
            TorrentFlags::DEFAULT,
        );
        t.set_metadata(ti);
        t.have = Some(Bitfield::new(2, false));
        assert_eq!(t.seed_rank(), 0, "a download");
        t.have = Some(Bitfield::new(2, true));
        assert!(t.is_paused());
        // queued, no scrape, empty peer list: no other seed, no downloaders
        assert_eq!(t.seed_rank(), 0x2000_0000);
        // the tracker's counts: 4 seeds, 7 downloading
        (t.num_complete, t.num_incomplete) = (Some(4), Some(7));
        assert_eq!(t.seed_rank(), 8 * 1000 / 4);
        (t.num_complete, t.num_incomplete) = (Some(0), Some(7));
        assert_eq!(t.seed_rank(), 0x2000_0000 | 7);
        // downloaded for an hour, seeding for one: below the 7x seed-time ratio and 2x share
        (t.active_secs, t.finished_secs) = (7200.0, 3600.0);
        assert_eq!(t.seed_rank(), 0x4000_0000 | 0x2000_0000 | 7);
        // uploaded twice its size: the share ratio is met
        t.prev_uploaded = 2 * t.total_size;
        assert_eq!(t.seed_rank(), 0x2000_0000 | 7);
        // running and started less than 30 minutes ago; the tracker counts this seed itself
        t.flags.remove(TorrentFlags::PAUSED);
        (t.active_secs, t.finished_secs) = (600.0, 600.0);
        (t.num_complete, t.num_incomplete) = (Some(1), Some(7));
        assert_eq!(t.seed_rank(), 0x1000_0000 | 0x2000_0000 | 7);
        // its check under way: the new picker knows no piece yet, but it still ranks as a seed
        t.have = Some(Bitfield::new(2, false));
        assert_eq!(t.seed_rank(), 0, "a download");
        t.checking = true;
        assert_eq!(t.seed_rank(), 0x1000_0000 | 0x2000_0000 | 7);
    }

    /// libtorrent `second_tick` / `on_inactivity_tick` with 2.0.14's 51e2d70dcd: a torrent
    /// counts as inactive after `auto_manage_startup` seconds below the rate threshold, a
    /// short slow spell does not count, and a recovery applies at once.
    #[test]
    fn inactivity_is_debounced_one_way() {
        let (bytes, _) = make_torrent(&[("a", 20_000)], 16 * 1024);
        let ti = Arc::new(TorrentInfo::from_bytes(&bytes).unwrap());
        let mut t = Torrent::new(
            TorrentId::default(),
            ti.info_hashes(),
            String::new(),
            "/x".into(),
            TorrentFlags::DEFAULT,
        );
        t.set_metadata(ti);
        t.have = Some(Bitfield::new(2, false));
        let s = Settings { auto_manage_startup: 10, ..Settings::default() };
        let t0 = Instant::now();
        t.started_at = Some(t0);
        let at = |secs: u64| t0 + std::time::Duration::from_secs(secs);
        let fast = |t: &mut Torrent| {
            let stat = t.stat.get_or_insert_with(Box::default);
            stat.received(100_000, 0);
            stat.tick(1.0);
        };
        let slow = |t: &mut Torrent| t.stat.get_or_insert_with(Box::default).reset_rates();

        // slow from the start: inactive once auto_manage_startup has passed
        assert!(!t.update_inactive(at(0), &s));
        assert!(!t.update_inactive(at(9), &s));
        assert!(!t.is_inactive(&s));
        assert!(t.update_inactive(at(10), &s), "the auto-manager reconsiders");
        assert!(t.is_inactive(&s));
        assert!(!t.update_inactive(at(11), &s));

        // back above inactive_down_rate: active again in the same tick
        fast(&mut t);
        assert!(t.update_inactive(at(12), &s));
        assert!(!t.is_inactive(&s));

        // a slow spell shorter than auto_manage_startup changes nothing, and restarts the wait
        slow(&mut t);
        assert!(!t.update_inactive(at(13), &s));
        fast(&mut t);
        assert!(!t.update_inactive(at(18), &s));
        slow(&mut t);
        assert!(!t.update_inactive(at(19), &s));
        assert!(!t.update_inactive(at(23), &s), "the first spell's deadline is gone");
        assert!(!t.is_inactive(&s));
        assert!(t.update_inactive(at(29), &s));
        assert!(t.is_inactive(&s));

        // a finished torrent is judged by its upload rate
        t.have = Some(Bitfield::new(2, true));
        fast(&mut t);
        t.settle_inactive(&s);
        assert!(t.is_inactive(&s), "downloading fast says nothing about a seed");
        t.stat.get_or_insert_with(Box::default).sent(100_000, 0);
        t.stat.get_or_insert_with(Box::default).tick(1.0);
        assert!(t.update_inactive(at(30), &s));
        assert!(!t.is_inactive(&s));

        // with dont_count_slow_torrents off nothing is pending and nothing counts as inactive
        let off = Settings { dont_count_slow_torrents: false, ..s };
        slow(&mut t);
        for secs in 31..100 {
            assert!(!t.update_inactive(at(secs), &off));
        }
        assert!(!t.is_inactive(&off));
        assert_eq!(t.inactive_change_at, None);
    }

    /// Legacy stopped records have the piece mask but no file sizes. The first
    /// status update after the upgrade and the next saved record both need the exact sum.
    #[test]
    fn old_selection_is_upgraded_from_the_store() {
        use crate::{Alert, Session, SessionParams, store::Store};
        let dir = crate::disk::tests::temp_dir("upgrade-selection");
        let (bytes, _) = make_torrent(&[("a", 20_000), ("b", 30_000)], 16 * 1024);
        let ti = TorrentInfo::from_bytes(&bytes).unwrap();
        let rec = ResumeData {
            info_hashes: ti.info_hashes(),
            total_size: ti.total_size(),
            num_pieces: ti.num_pieces(),
            piece_length: ti.piece_length(),
            paused: true,
            file_priority: vec![4, 0],
            wanted_pieces: wanted_mask(&ti, &[4, 0]),
            ..Default::default()
        };
        let (mut store, _, _) = Store::open(&dir).unwrap();
        store.put(&rec.info_hashes.key_hex(), &rec, Some(ti.info_section())).unwrap();
        store.flush().unwrap();
        drop(store);
        let session = Session::start(SessionParams {
            state_dir: Some(dir.clone()),
            hold_transfers: true,
            ..Default::default()
        })
        .unwrap();
        let h = session.handle();
        let sizes = Some(FileSizes { total: 50_000, selected: 20_000 });
        let mut alerts = Vec::new();
        let deadline = Instant::now() + std::time::Duration::from_secs(10);
        loop {
            h.post_torrent_updates();
            std::thread::sleep(std::time::Duration::from_millis(10));
            h.pop_alerts(&mut alerts);
            if alerts.drain(..).any(|a| match a {
                Alert::StateUpdate(rows) => {
                    rows.iter().any(|st| st.file_sizes == sizes && st.total_wanted == 32_768)
                }
                _ => false,
            }) {
                break;
            }
            assert!(Instant::now() < deadline, "file sizes not upgraded");
        }
        session.shutdown();
        let (_, saved, _) = Store::open(&dir).unwrap();
        assert_eq!(saved[0].file_sizes, sizes);
        assert_eq!(saved[0].wanted_pieces, rec.wanted_pieces);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A torrent without its metadata (stopped, or restored from the store) still counts only
    /// the pieces its downloaded files touch, from `wanted_pieces`, which resume data carries.
    #[test]
    fn wanted_pieces_outlive_the_metadata() {
        let (bytes, _) = make_torrent(&[("a", 20_000), ("b", 30_000), ("c", 10_000)], 16 * 1024);
        let ti = Arc::new(TorrentInfo::from_bytes(&bytes).unwrap());
        let new = || {
            Torrent::new(
                TorrentId::default(),
                ti.info_hashes(),
                String::new(),
                "/x".into(),
                TorrentFlags::DEFAULT,
            )
        };
        let mut t = new();
        t.set_metadata(ti.clone());
        // only c, which is piece 3 (49152..60000)
        t.file_priority = vec![0, 0, 4];
        t.refresh_selection();
        let mut have = Bitfield::new(4, false);
        have.set(3, true);
        t.have = Some(have);
        let loaded = (t.wanted(), t.is_finished());
        assert_eq!(loaded, ((10_848, 10_848), true));
        let c_only = Some(FileSizes { total: 60_000, selected: 10_000 });
        assert_eq!(t.file_sizes(), c_only);
        t.drop_metadata();
        assert!(t.ti.is_none());
        assert_eq!((t.wanted(), t.is_finished()), loaded);

        let r = ResumeData::decode(&t.resume_data().encode()).unwrap();
        let mut restored = new();
        (restored.total_size, restored.num_pieces, restored.piece_length) =
            (r.total_size, r.num_pieces, r.piece_length);
        super::super::apply_resume(&mut restored, &r);
        assert_eq!((restored.wanted(), restored.is_finished()), loaded, "restored without metadata");
        assert_eq!(restored.file_sizes(), c_only);

        // b wanted too: piece 1 is missing, so not finished
        t.set_metadata(ti.clone());
        assert!(t.wanted_pieces().is_none(), "the metadata says it while loaded");
        t.file_priority = vec![0, 4, 4];
        t.refresh_selection();
        t.drop_metadata();
        assert_eq!((t.wanted(), t.is_finished()), ((60_000 - 16_384, 10_848), false));
        // every piece wanted: nothing kept or saved
        t.set_metadata(ti.clone());
        t.file_priority = vec![4, 1, 7];
        t.refresh_selection();
        t.drop_metadata();
        assert!(t.wanted_pieces().is_none());
        assert_eq!(t.resume_data().wanted_pieces, None);
        assert!(t.selection.is_none());
        assert_eq!(t.file_sizes(), Some(FileSizes { total: 60_000, selected: 60_000 }));
    }

    /// Whether a torrent is private is known from its metadata on, stays known without it, and
    /// travels in resume data; a record from before 1.2.30 leaves it unknown.
    #[test]
    fn the_private_flag_outlives_the_metadata() {
        let (bytes, _) = make_torrent(&[("a", 20_000)], 16 * 1024);
        let ti = Arc::new(TorrentInfo::from_bytes(&bytes).unwrap());
        let new = || {
            Torrent::new(
                TorrentId::default(),
                ti.info_hashes(),
                String::new(),
                "/x".into(),
                TorrentFlags::DEFAULT,
            )
        };
        let mut t = new();
        assert_eq!(t.private, None, "no metadata yet");
        t.set_metadata(ti.clone());
        t.drop_metadata();
        assert_eq!(t.private, Some(ti.is_private()));

        let mut r = ResumeData::decode(&t.resume_data().encode()).unwrap();
        assert_eq!(r.private, Some(false));
        let mut restored = new();
        super::super::apply_resume(&mut restored, &r);
        assert_eq!(restored.private, Some(false));
        r.private = Some(true);
        let r = ResumeData::decode(&r.encode()).unwrap();
        let mut restored = new();
        super::super::apply_resume(&mut restored, &r);
        assert_eq!(restored.private, Some(true));
        let mut old = r;
        old.private = None;
        let mut restored = new();
        super::super::apply_resume(&mut restored, &ResumeData::decode(&old.encode()).unwrap());
        assert_eq!(restored.private, None, "an older record does not say");
    }

    /// `FIRST_LAST_PIECES`: each wanted file's first and last pieces (1 % of the file, at least
    /// one piece) get priority 7; skipped files and the wanted set are left alone.
    #[test]
    fn first_and_last_pieces_of_wanted_files() {
        // Pieces of 16 KiB: a is pieces 0-7 exactly, b is 8-9, c starts in piece 9 (shared
        // with b) and ends in piece 210; 1 % of c is 33,000 bytes, three pieces.
        let (bytes, _) = make_torrent(&[("a", 8 * 16384), ("b", 20_000), ("c", 3_300_000)], 16 * 1024);
        let ti = TorrentInfo::from_bytes(&bytes).unwrap();
        assert_eq!(ti.num_pieces(), 211);
        let top = |prio: &[u8]| -> Vec<usize> { (0..prio.len()).filter(|&i| prio[i] == 7).collect() };

        let prio = piece_priorities(&ti, &[4, 4, 4], true);
        assert_eq!(top(&prio), [0, 7, 8, 9, 10, 11, 208, 209, 210]);
        assert!(prio.iter().all(|&p| p == 4 || p == 7));
        // a skipped file's edges are not raised; a piece it shares with a wanted file is
        let prio = piece_priorities(&ti, &[4, 0, 4], true);
        assert_eq!(prio[8], 0);
        assert_eq!(top(&prio), [0, 7, 9, 10, 11, 208, 209, 210]);
        let prio = piece_priorities(&ti, &[0, 4, 0], true);
        assert_eq!(top(&prio), [8, 9]);
        assert!(prio[..8].iter().chain(&prio[10..]).all(|&p| p == 0));
        // a low priority file keeps its middle low
        let prio = piece_priorities(&ti, &[1, 0, 0], true);
        assert_eq!((prio[0], prio[1], prio[6], prio[7], prio[8]), (7, 1, 1, 7, 0));
        // the wanted pieces are the same as without the flag
        for fp in [[4, 4, 4], [4, 0, 4], [0, 4, 0], [1, 0, 7], [0, 0, 0]] {
            let on: Vec<bool> = piece_priorities(&ti, &fp, true).iter().map(|&p| p > 0).collect();
            let off: Vec<bool> = piece_priorities(&ti, &fp, false).iter().map(|&p| p > 0).collect();
            assert_eq!(on, off, "{fp:?}");
        }
        // with sequential download the picker takes the edges first, then the rest in order
        let n = ti.num_pieces();
        let mut picker = crate::engine::picker::PiecePicker::new(n, 16384, ti.piece_size(n - 1), 16384);
        for (i, &p) in piece_priorities(&ti, &[4, 4, 4], true).iter().enumerate() {
            picker.set_piece_priority(i as u32, p);
        }
        picker.set_sequential(true);
        let seed = std::net::SocketAddr::from(([10, 0, 0, 1], 6881));
        let picked = picker.pick(&Bitfield::new(n as usize, false), true, n as usize, seed, false, 0);
        let order: Vec<u32> = picked.iter().map(|&(piece, _)| piece).collect();
        let mut want = vec![0, 7, 8, 9, 10, 11, 208, 209, 210];
        want.extend((1..7).chain(12..208));
        assert_eq!(order, want);
        // a one-piece torrent: the piece is both edges
        let (bytes, _) = make_torrent(&[("x", 1000)], 16 * 1024);
        let ti = TorrentInfo::from_bytes(&bytes).unwrap();
        assert_eq!(piece_priorities(&ti, &[4], true), [7]);
        assert_eq!(piece_priorities(&ti, &[0], true), [0]);
    }

    #[test]
    fn priorities_progress_and_resume() {
        // Pieces of 16 KiB: file a covers pieces 0-1, b covers 1-3, c covers 3.
        let (bytes, _) = make_torrent(&[("a", 20_000), ("b", 30_000), ("c", 10_000)], 16 * 1024);
        let ti = Arc::new(TorrentInfo::from_bytes(&bytes).unwrap());
        assert_eq!(ti.num_pieces(), 4);
        assert_eq!(piece_priorities(&ti, &[4, 0, 0], false), [4, 4, 0, 0]);
        assert_eq!(piece_priorities(&ti, &[0, 0, 7], false), [0, 0, 0, 7]);
        assert_eq!(piece_priorities(&ti, &[1, 7, 0], false), [1, 7, 7, 7]);

        let mut t = Torrent::new(
            TorrentId::default(),
            ti.info_hashes(),
            String::new(),
            "/x".into(),
            TorrentFlags::DEFAULT,
        );
        t.set_metadata(ti.clone());
        assert_eq!(t.name, "test");
        assert_eq!(t.file_priority, [4, 4, 4]);
        let mut have = Bitfield::new(4, false);
        have.set(0, true);
        have.set(3, true);
        t.have = Some(have);
        assert_eq!(t.total_done(), 16384 + (60_000 - 3 * 16384));
        assert!(!t.is_finished());
        t.file_priority = vec![4, 0, 0];
        t.refresh_selection();
        assert!(!t.is_finished(), "piece 1 is still wanted");
        t.file_priority = vec![0, 0, 4];
        t.refresh_selection();
        assert!(t.is_finished());
        assert_eq!(t.settled_state(), TorrentState::Finished);
        // Piece 3 (49152..60000) holds the last 848 bytes of b and all of c.
        assert_eq!(t.file_progress(), [16384, 848, 10_000]);

        let urls = &mut StrPool::default();
        t.add_tracker("udp://b", 1, urls);
        t.add_tracker("udp://a", 0, urls);
        t.add_tracker("udp://c", 1, urls);
        t.add_tracker("udp://a", 5, urls);
        let r = t.resume_data();
        assert_eq!(
            r.trackers,
            [vec!["udp://a".to_owned()], vec!["udp://b".to_owned(), "udp://c".to_owned()]]
        );
        assert_eq!(r.pieces.unwrap().count(), 2);

        // replace_trackers: sorted by tier, repeats and blanks dropped, kept entries keep state
        t.trackers[1].run_mut().start_sent = true;
        t.trackers[1].run_mut().message = "kept".into();
        t.replace_trackers(
            &[
                ("udp://new".into(), 2),
                (" udp://b ".into(), 0),
                ("".into(), 0),
                ("udp://d".into(), 1),
                ("udp://new".into(), 0),
            ],
            urls,
        );
        let list: Vec<(&str, u32)> = t.trackers.iter().map(|e| (&*e.url, e.tier)).collect();
        // (a repeated URL keeps its lowest tier)
        assert_eq!(list, [("udp://b", 0), ("udp://new", 0), ("udp://d", 1)]);
        assert!(t.trackers[0].start_sent() && t.trackers[0].message() == "kept");
        assert!(!t.trackers[1].start_sent());
        // the URLs are shared through the pool
        assert!(Arc::ptr_eq(&t.trackers[1].url, &urls.intern("udp://new")));
        assert_eq!(
            t.resume_data().trackers,
            [vec!["udp://b".to_owned(), "udp://new".to_owned()], vec!["udp://d".to_owned()]]
        );
        // the status counts the trackers and carries the longest announce interval known
        let st = t.status(0, 0, (0, 0, 0, 0), Instant::now());
        assert_eq!((st.num_trackers, st.announce_interval), (3, None));
        let now = Instant::now();
        t.trackers[0].announced(None, None, 1800, None, 0, now);
        t.trackers[2].announced(None, None, 2700, None, 0, now);
        let st = t.status(0, 0, (0, 0, 0, 0), Instant::now());
        assert_eq!((st.num_trackers, st.announce_interval), (3, Some(2700)));
        t.replace_trackers(&[], urls);
        assert!(t.trackers.is_empty());
        let st = t.status(0, 0, (0, 0, 0, 0), Instant::now());
        assert_eq!((st.num_trackers, st.announce_interval), (0, None));

        // the per-torrent switches and limits are saved
        t.flags |= TorrentFlags::DISABLE_DHT | TorrentFlags::DISABLE_LSD;
        t.max_uploads = Some(3);
        let r = t.resume_data();
        assert!(r.disable_dht && r.disable_lsd && !r.disable_pex);
        assert_eq!(r.max_uploads, Some(3));
        let st = t.status(0, 0, (0, 0, 0, 0), Instant::now());
        assert_eq!((st.uploads_limit, st.connections_limit), (Some(3), None));
    }

    /// D83: a stopped torrent whose check did not finish shows the good pieces it found
    /// (progress, bytes and pieces done), and takes none as had; a checkpoint of another
    /// shape shows nothing.
    #[test]
    fn a_stopped_check_shows_its_good_pieces() {
        // a: bytes 0-39,999 (pieces 0-2), b: 40,000-99,999 (pieces 2-6)
        let (bytes, _) = make_torrent(&[("a", 40_000), ("b", 60_000)], 16 * 1024);
        let ti = Arc::new(TorrentInfo::from_bytes(&bytes).unwrap());
        let mut t = Torrent::new(
            TorrentId::default(),
            ti.info_hashes(),
            String::new(),
            "/x".into(),
            TorrentFlags::DEFAULT,
        );
        t.set_metadata(ti);
        assert_eq!(t.num_pieces, 7);
        let mut cp = Checkpoint::new(7, 2);
        for p in 0..5 {
            cp.done.set(p, true);
        }
        for p in [0, 1, 3] {
            cp.have.set(p, true);
        }
        t.check_point = Some(Box::new(cp.clone()));
        let st = t.status(0, 0, (0, 0, 0, 0), Instant::now());
        assert_eq!((st.num_pieces, st.total_done, st.total_wanted_done), (3, 49_152, 49_152));
        assert_eq!(st.progress_ppm, ppm(49_152, 100_000));
        // the Files tab: a's pieces 0 and 1, b's piece 3 (piece 2, which failed, is shared)
        assert_eq!(t.file_progress(), [32_768, 16_384]);
        assert!(t.shown_have().is_some_and(|h| (0..7).all(|p| h.get(p) == cp.have.get(p))), "the piece map");
        assert!(!st.is_finished);
        assert_eq!((t.num_have(), t.total_done(), t.bytes_left()), (0, 0, 100_000), "nothing is had");
        assert_eq!(t.resume_data().pieces, None);
        // the next check, queued, starts at the pieces hashed
        t.checking = true;
        t.checked_pieces = CHECK_QUEUED;
        assert_eq!(t.checked_pieces_done(), 5);
        t.checking = false;

        t.check_point = Some(Box::new(Checkpoint::new(6, 2)));
        let st = t.status(0, 0, (0, 0, 0, 0), Instant::now());
        assert_eq!((st.num_pieces, st.total_done, st.progress_ppm), (0, 0, 0));
        assert!(t.file_progress().is_empty() && t.shown_have().is_none());
    }

    /// A stopped torrent keeps none of the running parts (PLAN.md D21: 100,000 of them): no
    /// picker, fetches, PEX or smart-ban state, traffic counters or peer list until it runs.
    #[test]
    fn a_stopped_torrent_stays_compact() {
        let size = std::mem::size_of::<Torrent>();
        // 704: 664 plus the boxed `.torrent` text (`created`), which a stopped torrent keeps, the
        // boxed seed-mode state (SEC-20), the boxed file selection and wanted pieces,
        // the boxed progress of an unfinished check (D83), which a stopped one keeps, and
        // the boxed allocation list (D92) and file history for Delete Data
        assert!(size <= 704, "Torrent grew to {size} bytes: box what a stopped torrent does not use");
        let mut t = Torrent::new(
            TorrentId::default(),
            InfoHashes::v1(crate::types::Sha1Hash([1; 20])),
            "a".into(),
            "/x".into(),
            TorrentFlags::DEFAULT,
        );
        assert_eq!(t.key(), "01".repeat(20));
        assert!(t.picker.is_none() && t.fetch.is_none() && t.layer_fetch.is_none());
        assert!(t.pex.is_none() && t.smart_ban.is_none() && t.stat.is_none());
        assert_eq!(t.peer_list.len(), 0);
        let st = t.status(0, 0, (0, 0, 0, 0), Instant::now());
        assert_eq!((st.total_download, st.all_time_upload, st.download_rate), (0, 0, 0));
        // trackers take exactly the room they need
        let urls = &mut StrPool::default();
        t.add_tracker("udp://a", 0, urls);
        t.add_tracker("udp://b", 1, urls);
        assert_eq!(t.trackers.capacity(), 2);
        t.replace_trackers(&[("udp://c".into(), 0)], urls);
        assert_eq!(t.trackers.capacity(), 1);
    }

    /// The Logger hears of failed announces once, when the last tracker of a private torrent
    /// has failed, and again only after one of them had answered (or was added or reset).
    #[test]
    fn only_a_private_torrent_without_any_tracker_reports_it() {
        let mut t = Torrent::new(
            TorrentId::default(),
            InfoHashes::v1(crate::types::Sha1Hash([1; 20])),
            "a".into(),
            "/x".into(),
            TorrentFlags::DEFAULT,
        );
        let urls = &mut StrPool::default();
        let now = Instant::now();
        let fail = |t: &mut Torrent, i: usize| {
            t.trackers[i].failed("timed out".into(), now);
            t.trackers_went_silent(i)
        };
        t.add_tracker("udp://a", 0, urls);
        t.add_tracker("udp://b", 1, urls);
        // public, or not known to be private: never
        for private in [None, Some(false)] {
            t.private = private;
            assert!(!fail(&mut t, 0) && !fail(&mut t, 1), "{private:?}");
            t.trackers[0].reset();
            t.trackers[1].reset();
        }
        t.private = Some(true);
        // the other tracker has not failed
        assert!(!fail(&mut t, 1));
        // the last one failed: one line, not one per retry
        assert!(fail(&mut t, 0));
        assert!(!fail(&mut t, 1) && !fail(&mut t, 0));
        // an answer, then silence again: the next line
        t.trackers[0].announced(None, None, 1800, None, 0, now);
        assert!(!fail(&mut t, 1));
        assert!(fail(&mut t, 0));
        // a new tracker is tried first
        t.add_tracker("udp://c", 2, urls);
        assert!(!fail(&mut t, 0));
        assert!(fail(&mut t, 2));
        // a stop forgets the failures: the next start reports again
        t.trackers.iter_mut().for_each(TrackerEntry::reset);
        assert!(!fail(&mut t, 0) && !fail(&mut t, 1) && fail(&mut t, 2));
    }

    /// A complete piece set without a picker is kept as `have_all` (libtorrent `m_have_all`),
    /// and reads, saves and starts like the bitfield it stands for.
    #[test]
    fn a_stopped_seed_keeps_no_bitfield() {
        let (bytes, _) = make_torrent(&[("a", 20_000), ("b", 30_000), ("c", 10_000)], 16 * 1024);
        let ti = Arc::new(TorrentInfo::from_bytes(&bytes).unwrap());
        let mut t = Torrent::new(
            TorrentId::default(),
            ti.info_hashes(),
            String::new(),
            "/x".into(),
            TorrentFlags::DEFAULT,
        );
        t.set_metadata(ti);
        t.set_have(Some(Bitfield::new(4, true)));
        assert!(t.have_all && t.have.is_none());
        assert!(t.is_seed() && t.is_finished());
        assert_eq!((t.num_have(), t.total_done(), t.wanted()), (4, 60_000, (60_000, 60_000)));
        assert_eq!(t.file_progress(), [20_000, 30_000, 10_000]);
        assert_eq!(t.settled_state(), TorrentState::Seeding);
        assert_eq!(t.resume_data().pieces, Some(Bitfield::new(4, true)));
        // the check gets the full set, as a bitfield
        assert_eq!(t.stored_have().map(HaveRef::to_bitfield), Some(Bitfield::new(4, true)));
        t.set_have(None);
        assert!(!t.have_all && t.have_bits().is_none() && t.stored_have().is_none());
        // a partial set stays a bitfield; a set of the wrong length is not taken for all
        let mut some = Bitfield::new(4, true);
        some.set(2, false);
        t.set_have(Some(some.clone()));
        assert!(!t.have_all && t.have == Some(some));
        t.set_have(Some(Bitfield::new(3, true)));
        assert!(!t.have_all && t.have.is_some());
        t.set_have(Some(Bitfield::new(4, true)));
        t.set_have(None);
        assert!(!t.have_all && t.have_bits().is_none());
    }

    /// While the check of a start is queued or running the picker is empty, and the record
    /// saved meanwhile (the program closing, the periodic save) still says what the resume data
    /// said; during a full check it says nothing, so the next start checks again.
    #[test]
    fn resume_data_keeps_the_piece_set_while_it_is_checked() {
        let (bytes, _) = make_torrent(&[("a", 20_000), ("b", 30_000), ("c", 10_000)], 16 * 1024);
        let ti = Arc::new(TorrentInfo::from_bytes(&bytes).unwrap());
        let mut t = Torrent::new(
            TorrentId::default(),
            ti.info_hashes(),
            String::new(),
            "/x".into(),
            TorrentFlags::DEFAULT,
        );
        t.set_metadata(ti);
        let picker = || Some(Box::new(PiecePicker::new(4, 16 * 1024, 10_848, BLOCK_SIZE)));
        let mut some = Bitfield::new(4, true);
        some.set(2, false);
        let unfinished = vec![(2u32, Bitfield::new(1, true))];
        for have in [Bitfield::new(4, true), some] {
            // as `Engine::start_torrent` leaves it for a resume check
            t.set_have(Some(have.clone()));
            t.unfinished = unfinished.clone();
            t.picker = picker();
            t.checking = true;
            t.checked = false;
            assert_eq!(t.num_have(), 0, "the picker's set is what shows");
            let r = t.resume_data();
            assert_eq!(r.pieces, Some(have));
            assert_eq!(r.unfinished, unfinished);
        }
        // a full check: nothing is stored
        t.set_have(None);
        t.unfinished.clear();
        let r = t.resume_data();
        assert_eq!((r.pieces, r.unfinished), (None, Vec::new()));
        // checked: the picker's set
        t.checking = false;
        t.checked = true;
        assert_eq!(t.resume_data().pieces, Some(Bitfield::new(4, false)));
    }

    /// libtorrent 2.0.16 (ff5b619ee) test_torrent resume_keeps_user_rename_to_original_duplicate_name:
    /// a file that duplicate resolution renamed, renamed by the user back to its original
    /// (colliding) name, keeps that name across a resume data round trip; a file renamed away
    /// and back to a name the load leaves alone drops its entry.
    #[test]
    fn a_rename_back_to_a_resolved_duplicate_name_is_kept() {
        let (bytes, _) = make_torrent(&[("foo.txt", 1024), ("Foo.txt", 1024), ("bar.txt", 1024)], 16 * 1024);
        let ti = Arc::new(TorrentInfo::from_bytes(&bytes).unwrap());
        assert_eq!(ti.files().file_path(1, ""), "test/Foo.1.txt");
        let new = || {
            let mut t = Torrent::new(
                TorrentId::default(),
                ti.info_hashes(),
                String::new(),
                "/x".into(),
                TorrentFlags::DEFAULT,
            );
            t.set_metadata(ti.clone());
            t
        };
        let mut t = new();
        t.file_renamed(1, "test/Foo.txt");
        t.file_renamed(2, "test/baz.txt");
        t.file_renamed(2, "test/bar.txt");
        assert_eq!(t.ti.as_ref().unwrap().files().file_path(1, ""), "test/Foo.txt");
        assert_eq!(t.renamed_files, BTreeMap::from([(1, "test/Foo.txt".to_owned())]));

        // loaded again from the resume data
        let mut again = new();
        again.renamed_files = t.resume_data().mapped_files;
        again.apply_renames();
        let fs = again.ti.as_ref().unwrap().files();
        assert_eq!(fs.file_path(0, ""), "test/foo.txt");
        assert_eq!(fs.file_path(1, ""), "test/Foo.txt");
        assert_eq!(fs.file_path(2, ""), "test/bar.txt");
    }
}
