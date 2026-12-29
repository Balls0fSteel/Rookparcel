//! The detail tabs under the torrent list (General, Trackers, Peers, Pieces, Files, Speed,
//! Logger) in µTorrent 2.2.1's layout: what each GUI keeps for the selected torrent
//! ([`Detail`]), the General tab's fields, and the tables' column titles, default widths and
//! cell text. The drawing is the toolkit's.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;

use rookparcel_core::{
    AnnounceEntry, Bitfield, BlockState, DownloadPriority, FileEntry, PartialPiece, PeerFlags, PeerInfo,
    PeerSource, PeerSourceEntry, PeerSourceKind, PeerSourceState, SessionHandle, TorrentId, TorrentStatus,
    TrackerStatus,
};

use crate::add::{FileTree, Row};
use crate::lang::S;
use crate::status::status_text;
use crate::{fmt, tr};

mod columns;
pub use columns::*;

/// Title, width at 96 DPI, right-aligned.
pub type ColumnDef = (S, i32, bool);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    General,
    Trackers,
    Peers,
    Pieces,
    Files,
    Speed,
    Logger,
}

impl Tab {
    pub const ALL: [Tab; 7] =
        [Tab::General, Tab::Trackers, Tab::Peers, Tab::Pieces, Tab::Files, Tab::Speed, Tab::Logger];

    pub fn title(self) -> S {
        match self {
            Tab::General => S::TabGeneral,
            Tab::Trackers => S::TabTrackers,
            Tab::Peers => S::TabPeers,
            Tab::Pieces => S::TabPieces,
            Tab::Files => S::TabFiles,
            Tab::Speed => S::TabSpeed,
            Tab::Logger => S::TabLogger,
        }
    }

    /// The name kept in the preferences (`ui.tab`), whatever the language.
    pub fn key(self) -> &'static str {
        match self {
            Tab::General => "General",
            Tab::Trackers => "Trackers",
            Tab::Peers => "Peers",
            Tab::Pieces => "Pieces",
            Tab::Files => "Files",
            Tab::Speed => "Speed",
            Tab::Logger => "Logger",
        }
    }

    pub fn from_key(key: &str) -> Option<Tab> {
        Tab::ALL.into_iter().find(|t| t.key() == key)
    }

    pub fn index(self) -> usize {
        Tab::ALL.iter().position(|&t| t == self).unwrap_or(0)
    }

    /// Tabs that are one plain table; General, Pieces and Speed are drawn (Pieces with a table
    /// of its own under the map).
    pub fn is_list(self) -> bool {
        matches!(self, Tab::Trackers | Tab::Peers | Tab::Files | Tab::Logger)
    }

    /// The table's columns ([`PIECE_COLUMNS`] for Pieces).
    pub fn columns(self) -> &'static [ColumnDef] {
        const LOG: [ColumnDef; 1] = [(S::ColMessage, 900, false)];
        match self {
            Tab::Trackers => &TRACKER_COLUMNS,
            Tab::Peers => &PEER_COLUMNS,
            Tab::Pieces => &PIECE_COLUMNS,
            Tab::Files => &FILE_COLUMNS,
            Tab::Logger => &LOG,
            _ => &[],
        }
    }
}

/// The preference that keeps the Files tab's view (`1`: the folder tree, the default; `0`:
/// 2.2.1's plain list), read with `Prefs::get_bool(FILES_TREE_KEY, true)` (D62).
pub const FILES_TREE_KEY: &str = "ui.files_tree";

/// The preference that keeps the Files tab's piece bars on (D84: `1`; off, the default, the
/// column is not there and nothing is asked of the engine for it).
pub const FILES_PIECE_BARS_KEY: &str = "ui.files_piece_bars";

/// The preference that keeps the Peers tab's Port column on (issue #18; `1`, the default: each
/// peer's port in a column of its own after the IP column; `0`: the port after the address in
/// the IP column, as before). Read with `Prefs::get_bool(PEERS_PORT_KEY, true)`.
pub const PEERS_PORT_KEY: &str = "ui.peers_port";

/// The preference that keeps the Peers tab's Peer dl. column on (issue #17, D96; `1`, the
/// default; `0`: not there). Read with `Prefs::get_bool(PEERS_DL_KEY, true)`.
pub const PEERS_DL_KEY: &str = "ui.peers_dl";

/// The preference that keeps the order the Files tab's columns were dragged into: their indexes
/// in [`FILE_COLUMNS_WITH_BARS`], left to right ("0,6,1,2"; [`column_order_pref`]). None is
/// that table's order. The sort and the piece bars name columns by index, not by place.
pub const FILES_ORDER_KEY: &str = "ui.files_order";

/// The display order of a table's `n` columns from a saved order (`FILES_ORDER_KEY`'s value):
/// the saved indexes below `n`, each once, then any column it does not name in index order.
/// So a column added since (the piece bars' column turned on) comes last, and a column not
/// shown now (the bars turned off) is skipped.
pub fn column_order(saved: Option<&str>, n: usize) -> Vec<usize> {
    let mut out: Vec<usize> = saved_order(saved).into_iter().filter(|&c| c < n).collect();
    let rest: Vec<usize> = (0..n).filter(|c| !out.contains(c)).collect();
    out.extend(rest);
    out
}

/// The column indexes a saved order names, each once, in its order (at most 64, below 64).
fn saved_order(saved: Option<&str>) -> Vec<usize> {
    let mut out = Vec::new();
    for c in saved.unwrap_or("").split(',').filter_map(|s| s.trim().parse::<usize>().ok()) {
        if c < 64 && !out.contains(&c) {
            out.push(c);
        }
    }
    out
}

/// The value to keep for the columns `shown` in this display order: a column of the `saved`
/// order that is not shown now (the piece bars' column while they are off) keeps its place,
/// after the column it followed. `None` (remove the key) for the tables' own order.
pub fn column_order_pref(shown: &[usize], saved: Option<&str>) -> Option<String> {
    let mut out = shown.to_vec();
    let old = saved_order(saved);
    for (pos, &c) in old.iter().enumerate() {
        if out.contains(&c) {
            continue;
        }
        let at = old[..pos].iter().rev().find_map(|p| out.iter().position(|x| x == p)).map_or(0, |i| i + 1);
        out.insert(at, c);
    }
    if out.iter().enumerate().all(|(i, &c)| i == c) {
        return None;
    }
    Some(out.iter().map(usize::to_string).collect::<Vec<_>>().join(","))
}

/// The preference that keeps the Files tab's sort ([`file_sort_pref`]); none is the torrent's
/// order.
pub const FILES_SORT_KEY: &str = "ui.files_sort";

/// The Files tab's sort: a column of [`FILE_COLUMNS`] and whether it is descending.
pub type FileSort = (usize, bool);

/// The Files tab's sort as [`FILES_SORT_KEY`] keeps it ("1:desc"), `None` to remove the key.
pub fn file_sort_pref(sort: Option<FileSort>) -> Option<String> {
    sort.map(|(col, desc)| format!("{col}:{}", if desc { "desc" } else { "asc" }))
}

/// [`FILES_SORT_KEY`]'s value as a sort; `None` for the torrent's order or a value it does not
/// know.
pub fn file_sort_from_pref(value: &str) -> Option<FileSort> {
    sort_from_pref(value, FILE_COLUMNS.len())
}

/// The preferences that keep the Trackers and the Peers tab's sort ([`file_sort_pref`]'s
/// format); none is the engine's order.
pub const TRACKERS_SORT_KEY: &str = "ui.trackers_sort";
pub const PEERS_SORT_KEY: &str = "ui.peers_sort";

/// The preference that keeps a tab's sort: Files, Trackers and Peers sort; the others do not.
pub fn sort_key(tab: Tab) -> Option<&'static str> {
    match tab {
        Tab::Files => Some(FILES_SORT_KEY),
        Tab::Trackers => Some(TRACKERS_SORT_KEY),
        Tab::Peers => Some(PEERS_SORT_KEY),
        _ => None,
    }
}

/// A tab's sort as [`sort_key`] keeps it; `None` for the tab's own order or a value it does not
/// know (a column the tab does not have).
pub fn sort_from_pref_of(tab: Tab, value: &str) -> Option<FileSort> {
    sort_key(tab)?;
    sort_from_pref(value, tab.columns().len())
}

fn sort_from_pref(value: &str, columns: usize) -> Option<FileSort> {
    let (col, dir) = value.split_once(':').unwrap_or((value, "asc"));
    let col: usize = col.trim().parse().ok().filter(|&c| c < columns)?;
    Some((col, dir.trim() == "desc"))
}

/// Whether a click on column `col` of the Trackers or the Peers tab sorts it descending first:
/// the counts, progress, speeds and totals, whose interesting end is the top one; names,
/// addresses, clients, flags, statuses and the time to the next announce start ascending.
fn list_sort_starts_descending(tab: Tab, col: usize) -> bool {
    match tab {
        Tab::Trackers => matches!(col, 3..=5),
        Tab::Peers => matches!(col, 3..=8 | PEER_DL_COLUMN),
        _ => false,
    }
}

/// The next sort of a header's three-click cycle: the column in its first direction, then
/// reversed, then none (the rows' own order).
pub(crate) fn next_sort(now: Option<FileSort>, col: usize, first_descending: bool) -> Option<FileSort> {
    match now {
        Some((c, desc)) if c == col && desc == first_descending => Some((col, !first_descending)),
        Some((c, _)) if c == col => None,
        _ => Some((col, first_descending)),
    }
}

/// Whether a click on Files tab column `col` sorts it descending first: the progress and
/// priority columns, whose interesting end is the top one; names, sizes and pieces start
/// ascending.
fn file_sort_starts_descending(col: usize) -> bool {
    matches!(col, 2 | 3 | 6)
}

/// What the Files tab's rows showed (files in the plain list, tree nodes in the tree), to find
/// the same rows again after a sort moved them: [`Detail::file_marks`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileMarks {
    /// The tree's generation for node ids, `None` for file indices of the plain list.
    tree: Option<u64>,
    ids: Vec<usize>,
}

impl FileMarks {
    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }
}

/// Lines the Logger keeps.
pub const LOG_LINES: usize = 1000;
/// Seconds of speed history.
pub const SPEED_SAMPLES: usize = 600;

/// What the detail tabs show for the selected torrent, plus the session-wide log and speeds.
#[derive(Default)]
pub struct Detail {
    pub id: Option<TorrentId>,
    /// The Peers tab's rows, in [`Detail::sort_of`]'s order; set with [`Detail::set_peers`].
    pub peers: Vec<PeerInfo>,
    /// The Trackers tab's tracker rows, in [`Detail::sort_of`]'s order, below `sources`; set
    /// with [`Detail::set_trackers`].
    pub trackers: Vec<AnnounceEntry>,
    /// The Trackers tab's first rows, whatever the sort: the DHT, Local Peer Discovery and Peer
    /// Exchange, as µTorrent showed them (issue #16, D97).
    pub sources: Vec<PeerSourceEntry>,
    /// Each of `peers` / `trackers`' place in the engine's list, to go back to it.
    peer_pos: Vec<u32>,
    tracker_pos: Vec<u32>,
    /// The Peers and the Trackers tab's sorts; `None` is the engine's order.
    peer_sort: Option<FileSort>,
    tracker_sort: Option<FileSort>,
    pub files: Option<Arc<[FileEntry]>>,
    /// The Files tab's rows: indices into `files` without pad files, only those
    /// [`Detail::file_filter`] lets through.
    pub file_rows: Vec<u32>,
    /// The Files tab's quick filter (D50). Kept while the selection moves to another torrent.
    pub file_filter: FileFilter,
    /// Completed bytes per file; set with [`Detail::set_file_done`].
    file_done: Vec<u64>,
    /// The Files tab shows the plain list of 2.2.1 instead of the folder tree (D62).
    flat_files: bool,
    /// The Files tab's folder tree, while it shows one and the file list is known.
    tree: Option<FileTree>,
    /// The Files tab draws each file's pieces in [`FILE_PIECE_BAR_COLUMN`] (D84).
    piece_bars: bool,
    /// The Peers tab's Port column is off: each peer's port follows its address in the IP
    /// column instead ([`PEERS_PORT_KEY`]; issue #18).
    port_joined: bool,
    /// The Peers tab's Peer dl. column is off ([`PEERS_DL_KEY`]; issue #17).
    dl_hidden: bool,
    /// The columns each tab hides, by [`Tab::index`], as bit masks of model column indexes
    /// ([`columns::hidden_key`]; issue #24).
    hidden: [u64; 7],
    /// Ticks since the piece bars last asked for the pieces ([`Detail::piece_have_due`]).
    have_ticks: u64,
    /// The Files tab's sort; `None` is the torrent's order.
    file_sort: Option<FileSort>,
    /// Counts the times the Files tab's rows were put in a new order, so a view can tell when
    /// to put its selection back on the rows it was on ([`Detail::file_order`]).
    file_order: u64,
    /// Counts the folder trees built, so node ids of an earlier tree are not taken for this
    /// one's (a rename can number the nodes anew).
    tree_gen: u64,
    pub have: Option<Bitfield>,
    pub availability: Vec<u32>,
    /// The pieces being downloaded, ascending (the Pieces list).
    pub partial: Vec<PartialPiece>,
    pub log: VecDeque<String>,
    /// (download, upload) payload bytes per second, oldest first.
    pub speed: VecDeque<(u32, u32)>,
    /// The selected torrent's comment from its `.torrent`, once read ([`Detail::comment`]),
    /// and when the engine was last asked while it was not there.
    comment: Option<String>,
    comment_asked: Option<std::time::Instant>,
}

impl Detail {
    /// Switches to another torrent, dropping the previous one's data.
    pub fn select(&mut self, id: Option<TorrentId>) {
        if self.id != id {
            self.id = id;
            self.comment = None;
            self.comment_asked = None;
            self.peers.clear();
            self.trackers.clear();
            self.sources.clear();
            self.peer_pos.clear();
            self.tracker_pos.clear();
            self.files = None;
            self.file_rows.clear();
            self.file_done.clear();
            self.tree = None;
            self.have = None;
            self.availability.clear();
            self.partial.clear();
        }
    }

    /// The General tab's Comment line for the selected torrent (issue #21): its `.torrent`'s
    /// comment, read from the engine once per selection. A magnet still fetching its metadata
    /// (and a remote session, where the call does not cross the network) has none yet, and is
    /// asked again every few seconds, not at every paint: the call waits for the engine thread.
    pub fn comment(&mut self, session: &SessionHandle) -> Option<(&'static str, String)> {
        const AGAIN: std::time::Duration = std::time::Duration::from_secs(5);
        let id = self.id?;
        if self.comment.is_none() && self.comment_asked.is_none_or(|t| t.elapsed() >= AGAIN) {
            self.comment_asked = Some(std::time::Instant::now());
            self.comment = session.torrent(id).metadata().map(|m| m.comment);
        }
        comment_row(self.comment.as_deref()?)
    }

    /// The engine's file list of the selected torrent. A list of the same files again (after a
    /// priority change) refreshes the tree in place, so collapsed folders stay collapsed.
    pub fn set_files(&mut self, files: Arc<[FileEntry]>) {
        self.file_rows = self.file_filter.rows(&files);
        let mut new_tree = false;
        if let Some(t) = self.tree.as_mut().filter(|t| t.has_files(&files)) {
            t.set_file_states(&files);
        } else {
            self.tree = (!self.flat_files).then(|| self.build_tree(&files));
            self.tree_gen += 1;
            new_tree = true;
        }
        self.files = Some(files);
        // the plain list's rows come back in the torrent's order; the tree keeps its order
        // unless the priorities it is sorted by changed
        if self.file_sort.is_some_and(|(col, _)| self.flat_files || new_tree || col == 6) {
            self.sort_files();
        }
    }

    fn build_tree(&self, files: &[FileEntry]) -> FileTree {
        let mut t = FileTree::from_entries(files);
        t.set_done(&self.file_done);
        t.set_filter(self.file_filter.text());
        t
    }

    /// The engine's file progress: completed bytes per file.
    pub fn set_file_done(&mut self, done: Vec<u64>) {
        if let Some(t) = &mut self.tree {
            t.set_done(&done);
        }
        let moved = done != self.file_done;
        self.file_done = done;
        if moved && self.file_sort.is_some_and(|(col, _)| col == 2 || col == 3) {
            // progress comes every second: only rows that really moved count as a new order,
            // so the views do not reload and reselect every row for nothing
            let before = self.file_order_now();
            self.put_files_in_order();
            if self.file_order_now() != before {
                self.file_order += 1;
            }
        }
    }

    /// The Files tab's order as [`Detail::put_files_in_order`] left it.
    fn file_order_now(&self) -> Vec<u32> {
        match &self.tree {
            Some(t) => t.node_order(),
            None => self.file_rows.clone(),
        }
    }

    /// The Files tab's sort ([`FileSort`]); `None` is the torrent's order.
    pub fn file_sort(&self) -> Option<FileSort> {
        self.file_sort
    }

    /// Sorts the Files tab (`None`: the torrent's order); true when the sort changed, so the
    /// rows moved. In the tree each folder's entries are sorted, folders first; ties keep the
    /// torrent's order.
    pub fn set_file_sort(&mut self, sort: Option<FileSort>) -> bool {
        let sort = sort.filter(|&(col, _)| col < FILE_COLUMNS.len());
        // a column sorts only while it is shown (a sort kept from before it was hidden)
        let sort = sort.filter(|&(col, _)| self.column_shown(Tab::Files, col));
        if sort == self.file_sort {
            return false;
        }
        self.file_sort = sort;
        self.sort_files();
        true
    }

    /// A click on the header of Files tab column `col`: a new column starts in its natural
    /// direction (ascending, descending for Done, % and Priority), a second click reverses it
    /// and a third goes back to the torrent's order, which "Prioritize by File Order" follows.
    /// Returns the new sort.
    pub fn toggle_file_sort(&mut self, col: usize) -> Option<FileSort> {
        // the piece bars' column (D84) and anything past the text columns do not sort
        if col >= FILE_COLUMNS.len() {
            return self.file_sort;
        }
        let next = next_sort(self.file_sort, col, file_sort_starts_descending(col));
        self.set_file_sort(next);
        self.file_sort
    }

    /// The sort of the Files, Trackers or Peers tab; `None` for the rows' own order (the
    /// torrent's, or the engine's) and for the tabs that do not sort.
    pub fn sort_of(&self, tab: Tab) -> Option<FileSort> {
        match tab {
            Tab::Files => self.file_sort,
            Tab::Trackers => self.tracker_sort,
            Tab::Peers => self.peer_sort,
            _ => None,
        }
    }

    /// Sorts the Files, Trackers or Peers tab (`None`: the rows' own order); true when the sort
    /// changed, so the rows moved. A column the tab does not have is no sort.
    pub fn set_sort_of(&mut self, tab: Tab, sort: Option<FileSort>) -> bool {
        let sort = sort.filter(|&(col, _)| col < tab.columns().len());
        // a column sorts only while it is shown
        let sort = sort.filter(|&(col, _)| !columns::configurable(tab) || self.column_shown(tab, col));
        match tab {
            Tab::Files => self.set_file_sort(sort),
            Tab::Trackers if self.tracker_sort != sort => {
                self.tracker_sort = sort;
                self.sort_trackers();
                true
            }
            Tab::Peers if self.peer_sort != sort => {
                self.peer_sort = sort;
                self.sort_peers();
                true
            }
            _ => false,
        }
    }

    /// A click on the header of column `col` of the Files, Trackers or Peers tab: the column in
    /// its natural direction, reversed by a second click, back to the rows' own order by a third
    /// ([`Detail::toggle_file_sort`] for Files). Returns the new sort.
    pub fn toggle_sort_of(&mut self, tab: Tab, col: usize) -> Option<FileSort> {
        if tab == Tab::Files {
            return self.toggle_file_sort(col);
        }
        let next = next_sort(self.sort_of(tab), col, list_sort_starts_descending(tab, col));
        self.set_sort_of(tab, next);
        self.sort_of(tab)
    }

    /// The engine's trackers for the Trackers tab, in [`Detail::sort_of`]'s order, under its
    /// other peer sources (issue #16).
    pub fn set_trackers(&mut self, trackers: Vec<AnnounceEntry>, sources: Vec<PeerSourceEntry>) {
        self.tracker_pos = (0..trackers.len() as u32).collect();
        self.trackers = trackers;
        self.sources = sources;
        self.sort_trackers();
    }

    /// A Trackers tab row: a peer source's (the first rows) or a tracker's.
    pub fn tracker_row(&self, row: usize) -> Option<TrackerRow<'_>> {
        match row.checked_sub(self.sources.len()) {
            None => self.sources.get(row).map(TrackerRow::Source),
            Some(i) => self.trackers.get(i).map(TrackerRow::Tracker),
        }
    }

    /// A Trackers tab row's icon.
    pub fn tracker_row_icon(&self, row: usize) -> Option<crate::icons::StateIcon> {
        Some(match self.tracker_row(row)? {
            TrackerRow::Source(s) => crate::icons::source_icon(s.state),
            TrackerRow::Tracker(t) => crate::icons::tracker_icon(t.status),
        })
    }

    /// What Trackers or Peers tab rows show (a tracker's URL; a peer's address and port, or a
    /// web seed's URL), to find the same rows with [`Detail::rows_of_keys`] after an update
    /// moved them. Empty for other tabs.
    pub fn row_keys(&self, tab: Tab, rows: &[usize]) -> Vec<String> {
        match tab {
            Tab::Trackers => rows.iter().filter_map(|&r| self.tracker_row(r)).map(TrackerRow::key).collect(),
            Tab::Peers => rows.iter().filter_map(|&r| self.peers.get(r)).map(peer_key).collect(),
            _ => Vec::new(),
        }
    }

    /// The rows that show `keys` now ([`Detail::row_keys`]), in the keys' order; a key no row
    /// shows any more (a peer gone) is left out.
    pub fn rows_of_keys(&self, tab: Tab, keys: &[String]) -> Vec<usize> {
        let shown: Vec<String> = match tab {
            Tab::Trackers => {
                (0..self.rows(tab)).filter_map(|r| self.tracker_row(r)).map(TrackerRow::key).collect()
            }
            Tab::Peers => self.peers.iter().map(peer_key).collect(),
            _ => return Vec::new(),
        };
        let mut at = std::collections::HashMap::with_capacity(shown.len());
        for (row, key) in shown.iter().enumerate().rev() {
            at.insert(key.as_str(), row);
        }
        let mut rows: Vec<usize> = keys.iter().filter_map(|k| at.get(k.as_str()).copied()).collect();
        let mut seen = std::collections::HashSet::new();
        rows.retain(|r| seen.insert(*r));
        rows
    }

    /// Puts the Trackers tab's rows in [`Detail::sort_of`]'s order; ties (and no sort) keep the
    /// engine's order, the tiers'.
    fn sort_trackers(&mut self) {
        let sort = self.tracker_sort;
        // the status text is made once per row, not at each comparison
        let status: Vec<String> = match sort {
            Some((1, _)) => self.trackers.iter().map(|t| capped(tracker_status(t))).collect(),
            _ => Vec::new(),
        };
        sort_rows(&mut self.trackers, &mut self.tracker_pos, |(a, i), (b, j)| match sort {
            None => std::cmp::Ordering::Equal,
            Some((1, desc)) => {
                let o = crate::columns::natural_cmp(&status[i], &status[j]);
                if desc { o.reverse() } else { o }
            }
            Some((col, desc)) => tracker_cmp(col, desc, a, b),
        });
    }

    /// Puts the Peers tab's rows in [`Detail::sort_of`]'s order; ties go by address, so equal
    /// rows do not swap at each update. No sort keeps the engine's order.
    fn sort_peers(&mut self) {
        let Some((col, desc)) = self.peer_sort else {
            sort_rows(&mut self.peers, &mut self.peer_pos, |_, _| std::cmp::Ordering::Equal);
            return;
        };
        // the client (a name the peer chose, as long as it liked) and the flag letters are
        // made once per row and capped, not at each comparison
        let text: Vec<String> = match col {
            1 => self.peers.iter().map(|p| capped(p.client.clone())).collect(),
            2 => self.peers.iter().map(peer_flags).collect(),
            _ => Vec::new(),
        };
        sort_rows(&mut self.peers, &mut self.peer_pos, |(a, i), (b, j)| {
            let o = match col {
                1 => crate::columns::natural_cmp(&text[i], &text[j]),
                2 => text[i].cmp(&text[j]),
                _ => peer_cmp(col, a, b),
            };
            (if desc { o.reverse() } else { o }).then_with(|| peer_order(a, b))
        });
    }

    /// Changes each time the Files tab's rows are put in a new order (a sort, or progress or
    /// priorities moving rows of a sorted list): a view whose selection is by row puts it back
    /// with [`Detail::file_marks`] taken before and [`Detail::file_rows_of`] after.
    pub fn file_order(&self) -> u64 {
        self.file_order
    }

    /// What Files tab rows `rows` show, to find them again after the rows moved.
    pub fn file_marks(&self, rows: &[usize]) -> FileMarks {
        match &self.tree {
            Some(t) => FileMarks {
                tree: Some(self.tree_gen),
                ids: t.nodes_of_rows(rows).into_iter().flatten().collect(),
            },
            None => FileMarks {
                tree: None,
                ids: rows.iter().filter_map(|&r| self.file_rows.get(r).map(|&f| f as usize)).collect(),
            },
        }
    }

    /// The rows that show what `marks` named now, in the marks' order; none of them when the
    /// view switched between the tree and the plain list since, or the tree was built anew.
    pub fn file_rows_of(&self, marks: &FileMarks) -> Vec<usize> {
        match &self.tree {
            Some(t) if marks.tree == Some(self.tree_gen) => t.rows_of_nodes(&marks.ids),
            None if marks.tree.is_none() => {
                let mut at = vec![usize::MAX; self.files.as_ref().map_or(0, |f| f.len())];
                for (row, &f) in self.file_rows.iter().enumerate() {
                    if let Some(a) = at.get_mut(f as usize) {
                        *a = row;
                    }
                }
                marks.ids.iter().filter_map(|&f| at.get(f).copied().filter(|&r| r != usize::MAX)).collect()
            }
            _ => Vec::new(),
        }
    }

    /// Puts the Files tab's rows in [`Detail::file_sort`]'s order: the tree's while it shows
    /// one, else the plain list's (whose order the tree does not use; switching to the plain
    /// list sorts it).
    fn sort_files(&mut self) {
        self.file_order += 1;
        self.put_files_in_order();
    }

    /// [`Detail::sort_files`] without counting a new order.
    fn put_files_in_order(&mut self) {
        let sort = self.file_sort;
        let files = self.files.clone();
        let files = files.as_deref().unwrap_or(&[]);
        if let Some(t) = &mut self.tree {
            sort_file_tree(t, sort, files);
            return;
        }
        match sort {
            None => self.file_rows.sort_unstable(),
            Some((col, desc)) => {
                let done = &self.file_done;
                let key = |i: u32| {
                    let f = &files[i as usize];
                    (f, done.get(i as usize).copied().unwrap_or(0))
                };
                self.file_rows.sort_unstable_by(|&a, &b| {
                    let o = flat_file_cmp(col, key(a), key(b));
                    (if desc { o.reverse() } else { o }).then(a.cmp(&b))
                });
            }
        }
    }

    /// Completed bytes per file, empty until the engine reported them.
    pub fn file_done(&self) -> &[u64] {
        &self.file_done
    }

    /// Whether the Files tab shows the folder tree (the default) rather than 2.2.1's plain
    /// list of paths (D62).
    pub fn files_tree(&self) -> bool {
        !self.flat_files
    }

    /// Switches the Files tab between the folder tree and the plain list; true when it changed
    /// (the view must reload its rows). The tree starts with every folder open.
    pub fn set_files_tree(&mut self, on: bool) -> bool {
        if self.flat_files != on {
            return false;
        }
        self.flat_files = !on;
        self.tree = match (&self.files, on) {
            (Some(files), true) => Some(self.build_tree(files)),
            _ => None,
        };
        self.tree_gen += 1;
        if self.file_sort.is_some() {
            self.sort_files();
        }
        true
    }

    /// Whether the Files tab shows its piece bars (D84): the column of
    /// [`file_columns`]`(true)` and the engine's `PieceHave` while the tab is shown.
    pub fn piece_bars(&self) -> bool {
        self.piece_bars
    }

    /// Whether the Peers tab shows its Port column ([`PEERS_PORT_KEY`]; issue #18).
    pub fn peer_port_column(&self) -> bool {
        !self.port_joined
    }

    /// Shows or hides the Peers tab's Port column; true when it changed (the view adds or
    /// removes the column, see [`peer_columns_shown`]). Hidden, the IP column shows each
    /// address with its port, and a sort by port goes back to the engine's order (the caller
    /// keeps [`Detail::sort_of`] under [`PEERS_SORT_KEY`] again).
    pub fn set_peer_port_column(&mut self, on: bool) -> bool {
        if self.port_joined != on {
            return false;
        }
        self.port_joined = !on;
        if !on && self.peer_sort.is_some_and(|(c, _)| c == PEER_PORT_COLUMN) {
            self.peer_sort = None;
            self.sort_peers();
        }
        true
    }

    /// Whether the Peers tab shows its Peer dl. column ([`PEERS_DL_KEY`]; issue #17).
    pub fn peer_dl_column(&self) -> bool {
        !self.dl_hidden
    }

    /// Shows or hides the Peers tab's Peer dl. column; true when it changed (the view adds or
    /// removes the column). A sort by it goes back to the engine's order when it goes (the
    /// caller keeps [`Detail::sort_of`] under [`PEERS_SORT_KEY`] again).
    pub fn set_peer_dl_column(&mut self, on: bool) -> bool {
        if self.dl_hidden != on {
            return false;
        }
        self.dl_hidden = !on;
        if !on && self.peer_sort.is_some_and(|(c, _)| c == PEER_DL_COLUMN) {
            self.peer_sort = None;
            self.sort_peers();
        }
        true
    }

    /// Turns the Files tab's piece bars on or off; true when it changed (the view adds or
    /// removes the column).
    pub fn set_piece_bars(&mut self, on: bool) -> bool {
        if self.piece_bars == on {
            return false;
        }
        self.piece_bars = on;
        true
    }

    /// The tick's question for the piece bars ([`piece_have_due`]), counting the ticks:
    /// `pieces_had` is the selected torrent's `TorrentStatus::num_pieces`.
    pub fn piece_have_due(&mut self, pieces_had: Option<u32>) -> bool {
        self.have_ticks += 1;
        let due = piece_have_due(self.have.as_ref(), pieces_had, self.have_ticks);
        if due {
            self.have_ticks = 0;
        }
        due
    }

    /// The engine's pieces of the selected torrent ([`rookparcel_core::Alert::PieceHave`] or
    /// the `have` of `PieceInfo`); true when they differ from those known, so a view that shows
    /// only them need not redraw a torrent whose pieces stand still.
    pub fn set_have(&mut self, have: Bitfield) -> bool {
        if self.have.as_ref() == Some(&have) {
            return false;
        }
        self.have = Some(have);
        true
    }

    /// The piece bar of the Files tab row `row` drawn `columns` wide, as
    /// [`crate::app::drawn::piece_bar_runs`]: the file's pieces from its first to its last (a
    /// piece shared with the next file counts in both), each 1 when we have it. `None` for a
    /// folder row; no runs while the pieces are not known.
    pub fn file_piece_runs(&self, row: usize, columns: usize) -> Option<Vec<(usize, usize, f32)>> {
        let f = self.files.as_ref()?.get(self.file_index(row)? as usize)?;
        Some(file_piece_runs(f, self.have.as_ref(), columns))
    }

    /// The Files tab's tree while it shows one, for views that draw indents and expanders or
    /// keep their own expansion (macOS's outline view uses its nodes).
    pub fn file_tree(&self) -> Option<&FileTree> {
        self.tree.as_ref()
    }

    /// Row `row` of the Files tab as a tree row (name, depth, folder state); `None` in the
    /// plain list.
    pub fn file_tree_row(&self, row: usize) -> Option<crate::add::Row<'_>> {
        self.tree.as_ref()?.row(row)
    }

    /// Expands (`Some(true)`), collapses (`Some(false)`) or toggles (`None`) the folder in a
    /// Files tab row; true when the rows changed. See [`FileTree::set_expanded`].
    pub fn set_file_folder_expanded(&mut self, row: usize, to: Option<bool>) -> bool {
        self.tree.as_mut().is_some_and(|t| t.set_expanded(row, to))
    }

    /// The row of the folder holding a Files tab row (tree only), for Left on a file.
    pub fn file_parent_row(&self, row: usize) -> Option<usize> {
        self.tree.as_ref()?.parent_row(row)
    }

    /// Sets the Files tab's filter text; true when the visible rows may have changed.
    pub fn set_file_filter(&mut self, text: &str) -> bool {
        if !self.file_filter.set_text(text) {
            return false;
        }
        if let Some(files) = &self.files {
            self.file_rows = self.file_filter.rows(files);
            // the tree keeps its order under a filter
            if self.file_sort.is_some() && self.tree.is_none() {
                self.sort_files();
            }
        }
        if let Some(t) = &mut self.tree {
            t.set_filter(text);
        }
        true
    }

    /// The files (indices into the torrent's file list) in the given Files tab rows, ascending
    /// and once each: a folder row stands for its shown files. What the menu's priorities,
    /// Prioritize by File Order and Ctrl+A's selection act on.
    pub fn file_indexes(&self, rows: &[usize]) -> Vec<u32> {
        match &self.tree {
            Some(t) => t.files_under_rows(rows),
            None => {
                let mut v: Vec<u32> = rows.iter().filter_map(|&r| self.file_rows.get(r).copied()).collect();
                v.sort_unstable();
                v.dedup();
                v
            }
        }
    }

    /// The torrent's files without pad files, for "Prioritize by File Order", which orders the
    /// whole torrent whatever the filter shows.
    pub fn all_files(&self) -> Vec<u32> {
        self.files.as_deref().map(|f| FileFilter::default().rows(f)).unwrap_or_default()
    }

    /// The count beside the Files tab's filter box while a filter is on ("12 of 3,400
    /// files"), empty otherwise.
    pub fn file_filter_count(&self) -> String {
        match &self.files {
            Some(files) if self.file_filter.is_on() => {
                let total = files.iter().filter(|f| !f.pad_file).count();
                tr!(FilesFilterCount, shown = fmt::count(self.file_rows.len()), total = fmt::count(total))
            }
            _ => String::new(),
        }
    }

    pub fn push_log(&mut self, line: String) {
        if self.log.len() == LOG_LINES {
            self.log.pop_front();
        }
        self.log.push_back(line);
    }

    /// The country of the Peers tab's row `row` ([`peer_country`]), for its flag.
    pub fn peer_country(&self, row: usize) -> Option<crate::geoip::Country> {
        self.peers.get(row).and_then(peer_country)
    }

    /// The engine's peer list for the Peers tab (see [`listed_peers`]), in
    /// [`Detail::sort_of`]'s order.
    pub fn set_peers(&mut self, peers: Vec<PeerInfo>) {
        self.peers = listed_peers(peers);
        self.peer_pos = (0..self.peers.len() as u32).collect();
        self.sort_peers();
    }

    pub fn push_speed(&mut self, down: u32, up: u32) {
        if self.speed.len() == SPEED_SAMPLES {
            self.speed.pop_front();
        }
        self.speed.push_back((down, up));
    }

    pub fn rows(&self, tab: Tab) -> usize {
        match tab {
            Tab::Trackers => self.sources.len() + self.trackers.len(),
            Tab::Peers => self.peers.len(),
            Tab::Pieces => self.partial.len(),
            Tab::Files => self.tree.as_ref().map_or(self.file_rows.len(), FileTree::len),
            Tab::Logger => self.log.len(),
            _ => 0,
        }
    }

    pub fn cell(&self, tab: Tab, row: usize, col: usize) -> String {
        match tab {
            Tab::Trackers => self.tracker_row(row).map(|r| r.cell(col)),
            Tab::Peers if col == 0 && self.port_joined => self.peers.get(row).map(peer_address),
            Tab::Peers => self.peers.get(row).map(|p| peer_cell(p, col)),
            Tab::Pieces => self.partial.get(row).map(|p| piece_cell(p, col)),
            Tab::Files => match &self.tree {
                Some(t) => t.row_node(row).map(|n| self.file_node_cell(n, col)),
                None => self.file_rows.get(row).and_then(|&i| {
                    let f = self.files.as_ref()?.get(i as usize)?;
                    Some(file_cell(f, self.file_done.get(i as usize).copied(), col))
                }),
            },
            Tab::Logger => self.log.get(row).cloned(),
            _ => None,
        }
        .unwrap_or_default()
    }

    /// A Files tab cell of tree node `node` ([`FileTree::children`]): a file's name (not its
    /// path) and columns, or a folder's sums (size, done, %), its one priority or "Mixed",
    /// and no piece columns.
    pub fn file_node_cell(&self, node: usize, col: usize) -> String {
        let Some(r) = self.tree.as_ref().and_then(|t| t.node(node)) else { return String::new() };
        let done = (!self.file_done.is_empty()).then_some(r.done);
        if let Some(fi) = r.file {
            let Some(f) = self.files.as_ref().and_then(|f| f.get(fi)) else { return String::new() };
            return match col {
                0 => r.name.to_owned(),
                _ => file_cell(f, done, col),
            };
        }
        match col {
            0 => r.name.to_owned(),
            1 => fmt::size(r.size),
            2 => done.map(fmt::size).unwrap_or_default(),
            3 => done.map(|d| percent_text(d, r.size)).unwrap_or_default(),
            6 => match r.priority {
                Some(p) => priority_text(p).to_owned(),
                None => tr!(AddMixed).to_owned(),
            },
            _ => String::new(),
        }
    }

    /// File index (into the torrent's file list) of a Files tab row; `None` for a folder.
    pub fn file_index(&self, row: usize) -> Option<u32> {
        match &self.tree {
            Some(t) => t.row(row)?.file.map(|f| f as u32),
            None => self.file_rows.get(row).copied(),
        }
    }

    /// Where a Files tab row's file (or folder, in the tree) is on disk, for Open and Open
    /// Containing Folder; see [`file_path`].
    pub fn file_path(&self, row: usize, save_path: &str) -> Option<PathBuf> {
        if let Some(t) = &self.tree {
            return file_path(save_path, &t.node_path(t.row_node(row)?));
        }
        let i = *self.file_rows.get(row)? as usize;
        file_path(save_path, &self.files.as_ref()?.get(i)?.path)
    }

    /// How many files the filter shows (all but pad files without one).
    pub fn shown_files(&self) -> usize {
        self.file_rows.len()
    }
}

/// `done` of `size` against `done2` of `size2` as fractions, without rounding (an empty file
/// counts as complete, as [`percent_text`] shows it).
fn fraction_cmp((done, size): (u64, u64), (done2, size2): (u64, u64)) -> std::cmp::Ordering {
    let (d, s) = if size == 0 { (1, 1) } else { (done.min(size), size) };
    let (d2, s2) = if size2 == 0 { (1, 1) } else { (done2.min(size2), size2) };
    (d as u128 * s2 as u128).cmp(&(d2 as u128 * s as u128))
}

/// µTorrent's priority levels in order (Don't Download, Low, Normal, High), as
/// [`priority_text`] names them; a folder whose files differ ("Mixed") after them.
fn priority_rank(p: Option<DownloadPriority>) -> u8 {
    match p.map(|p| p.0) {
        Some(0) => 0,
        Some(1..=3) => 1,
        Some(4) => 2,
        Some(_) => 3,
        None => 4,
    }
}

/// Both file trees use the Files tab's column numbers here. Only the piece columns
/// need the session's file entries, so the Add dialog passes an empty slice.
pub(crate) fn sort_file_tree(tree: &mut FileTree, sort: Option<FileSort>, files: &[FileEntry]) {
    match sort {
        None => tree.sort_nodes(None),
        Some((col, desc)) => tree.sort_nodes(Some(&|a, b| {
            let o = tree_row_cmp(col, files, a, b);
            if desc { o.reverse() } else { o }
        })),
    }
}

/// The Files tab's ascending order by column `col` for two tree nodes as rows (folders are
/// only compared with folders: they have no piece columns, so those keep them in order).
fn tree_row_cmp(col: usize, files: &[FileEntry], a: &Row<'_>, b: &Row<'_>) -> std::cmp::Ordering {
    let pieces = |r: &Row<'_>| {
        r.file.and_then(|f| files.get(f)).map(|f| (f.last_piece.saturating_sub(f.first_piece), f.first_piece))
    };
    match col {
        0 => crate::columns::natural_cmp(a.name, b.name),
        1 => a.size.cmp(&b.size),
        2 => a.done.cmp(&b.done),
        3 => fraction_cmp((a.done, a.size), (b.done, b.size)),
        4 => pieces(a).map(|p| p.0).cmp(&pieces(b).map(|p| p.0)),
        5 => pieces(a).map(|p| p.1).cmp(&pieces(b).map(|p| p.1)),
        6 => priority_rank(a.priority).cmp(&priority_rank(b.priority)),
        _ => std::cmp::Ordering::Equal,
    }
}

/// The plain list's ascending order by column `col` for two files and their completed bytes.
fn flat_file_cmp(col: usize, (a, da): (&FileEntry, u64), (b, db): (&FileEntry, u64)) -> std::cmp::Ordering {
    match col {
        0 => crate::columns::natural_cmp(&a.path, &b.path),
        1 => a.size.cmp(&b.size),
        2 => da.cmp(&db),
        3 => fraction_cmp((da, a.size), (db, b.size)),
        4 => a.last_piece.saturating_sub(a.first_piece).cmp(&b.last_piece.saturating_sub(b.first_piece)),
        5 => a.first_piece.cmp(&b.first_piece),
        6 => priority_rank(Some(a.priority)).cmp(&priority_rank(Some(b.priority))),
        _ => std::cmp::Ordering::Equal,
    }
}

/// "99.9 %": rounded down, so only a complete file reads 100.
fn percent_text(done: u64, size: u64) -> String {
    if size > 0 {
        format!("{:.1} %", (done as f64 / size as f64 * 1000.0).floor() / 10.0)
    } else {
        "100.0 %".to_owned()
    }
}

/// The Files tab's quick filter (D50): the box's words, each matched case-insensitively
/// anywhere in a file's path as the tab shows it (folders included), all of them needed, as
/// the toolbar's torrent filter matches a name (D35).
#[derive(Clone, Default, Debug)]
pub struct FileFilter {
    /// The box's text as given.
    text: String,
    /// Its words, lowercased.
    words: Vec<String>,
}

impl FileFilter {
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Whether the filter hides anything (the box has a word).
    pub fn is_on(&self) -> bool {
        !self.words.is_empty()
    }

    /// Sets the box's text; true when the words changed, so the rows must be rebuilt.
    pub fn set_text(&mut self, text: &str) -> bool {
        let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
        self.text = text.to_owned();
        if words == self.words {
            return false;
        }
        self.words = words;
        true
    }

    /// Whether a file's path passes.
    pub fn matches(&self, path: &str) -> bool {
        self.words.iter().all(|w| crate::model::name_matches(path, w))
    }

    /// The visible rows of `files`: the indices of the files that are not padding and pass, in
    /// the torrent's order.
    pub fn rows(&self, files: &[FileEntry]) -> Vec<u32> {
        let pass = |f: &FileEntry| !f.pad_file && self.matches(&f.path);
        (0..files.len() as u32).filter(|&i| pass(&files[i as usize])).collect()
    }
}

/// Where the file the torrent names `path` (from [`file_path`], [`Detail::file_path`] or
/// `<save path>/<name>`) is on disk now, for Open and Open Containing Folder (D77): `path` when
/// it exists, else `path` with `.!ut` after it (an incomplete file while
/// `Settings::append_incomplete_ext` is on, or one µTorrent left), else with `.!qB` (one
/// qBittorrent left, until the engine renames it); `path` itself when none exists. A folder
/// exists under its own name, so it comes back unchanged. Relocate keeps the name without the
/// suffix: the engine puts the suffix on the new name itself.
pub fn on_disk_path(path: &std::path::Path) -> PathBuf {
    if path.exists() {
        return path.to_path_buf();
    }
    for ext in [".!ut", ".!qB"] {
        let mut s = path.as_os_str().to_owned();
        s.push(ext);
        let p = PathBuf::from(s);
        if p.is_file() {
            return p;
        }
    }
    path.to_path_buf()
}

/// `<save path>/<path>` for a file's `/`-separated path in its torrent, or None when the save
/// path is not absolute or the path is anything but plain names, so what Open runs can never
/// be outside the save path (as Open Folder's target, SEC-18).
pub fn file_path(save_path: &str, path: &str) -> Option<PathBuf> {
    use std::path::{Component, Path};
    let mut full = PathBuf::from(save_path);
    if !full.is_absolute() || path.is_empty() {
        return None;
    }
    for part in path.split('/') {
        let mut c = Path::new(part).components();
        match (c.next(), c.next()) {
            (Some(Component::Normal(n)), None) => full.push(n),
            _ => return None,
        }
    }
    Some(full)
}

impl Detail {
    /// The piece map's colour for piece `i`: on disk, being downloaded, or by how many peers
    /// have it.
    pub fn piece_shade(&self, i: usize) -> PieceShade {
        if self.have.as_ref().is_some_and(|h| h.get(i)) {
            PieceShade::Have
        } else if self.partial.binary_search_by_key(&(i as u32), |p| p.piece).is_ok() {
            PieceShade::Downloading
        } else {
            PieceShade::Available(self.availability.get(i).copied().unwrap_or(0).min(4) as u8)
        }
    }

    /// The text above the piece map.
    pub fn pieces_summary(&self) -> String {
        let Some(have) = &self.have else { return String::new() };
        match self.partial.len() {
            0 => tr!(PiecesSummary, count = have.len(), done = have.count()),
            k => tr!(PiecesSummaryDownloading, count = have.len(), done = have.count(), downloading = k),
        }
    }
}

/// How the piece map shows a piece.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PieceShade {
    Have,
    Downloading,
    /// Peers that have it, capped at 4.
    Available(u8),
}

/// The General tab's texts for one torrent: labels with their values, in µTorrent 2.2.1's
/// layout.
pub struct General {
    /// The Downloaded and Availability bars' labels and values.
    pub bars: [(&'static str, String); 2],
    /// The Transfer section: four rows of three.
    pub transfer: [[(&'static str, String); 3]; 4],
    /// The Transfer section's last line, across the width.
    pub status: (&'static str, String),
    /// The General section: three rows of two (the left one wider).
    pub general: [[(&'static str, String); 2]; 3],
    /// The General section's last line.
    pub hash: (&'static str, String),
}

pub fn general(st: &TorrentStatus, user_paused: bool) -> General {
    let remaining = st.total_wanted.saturating_sub(st.total_wanted_done);
    let pieces = if st.piece_length > 0 {
        tr!(
            GenPiecesValue,
            count = st.pieces_total,
            size = fmt::size(st.piece_length as u64),
            have = st.num_pieces
        )
    } else {
        String::new()
    };
    General {
        bars: [
            (tr!(GenDownloaded), fmt::percent(st.progress_ppm)),
            (tr!(GenAvailability), fmt::availability(st.distributed_copies)),
        ],
        transfer: [
            [
                (tr!(GenTimeElapsed), fmt::duration(st.active_duration)),
                (tr!(GenRemaining), if st.is_finished { String::new() } else { fmt::eta(st.eta()) }),
                (tr!(GenWasted), fmt::size(st.total_failed_bytes + st.total_redundant_bytes)),
            ],
            [
                (tr!(GenDownloaded), fmt::size(st.all_time_download)),
                (tr!(GenUploaded), fmt::size(st.all_time_upload)),
                (
                    tr!(GenSeeds),
                    tr!(GenConnected, count = st.num_seeds, total = st.num_complete.unwrap_or(st.list_seeds)),
                ),
            ],
            [
                (tr!(GenDownloadSpeed), fmt::speed_always(st.download_payload_rate)),
                (tr!(GenUploadSpeed), fmt::speed_always(st.upload_payload_rate)),
                (
                    tr!(GenPeers),
                    tr!(
                        GenConnected,
                        count = st.num_peers.saturating_sub(st.num_seeds),
                        total = st.num_incomplete.unwrap_or(st.list_peers.saturating_sub(st.list_seeds))
                    ),
                ),
            ],
            [
                (tr!(GenDownLimit), limit(st.download_limit)),
                (tr!(GenUpLimit), limit(st.upload_limit)),
                (tr!(GenShareRatio), fmt::ratio(st.ratio())),
            ],
        ],
        status: (tr!(GenStatus), status_text(st, user_paused)),
        general: [
            [(tr!(GenSaveAs), st.save_path.clone()), (tr!(GenRemaining), fmt::size(remaining))],
            [(tr!(GenTotalSize), fmt::size(st.total)), (tr!(GenAddedOn), fmt::date_time(st.added_time))],
            [(tr!(GenPieces), pieces), (tr!(GenCompletedOn), fmt::date_time(st.completed_time))],
        ],
        hash: (tr!(GenHash), st.info_hashes.key_hex().to_uppercase()),
    }
}

/// The General tab's Copy All (issue #34): one `Label: value` line per field in the order the
/// tab shows them, the fields without a value left out.
pub fn general_copy_all<'a>(fields: impl IntoIterator<Item = (&'a str, &'a str)>) -> String {
    let lines: Vec<String> = fields
        .into_iter()
        .map(|(label, value)| (label.trim(), value.trim()))
        .filter(|(_, value)| !value.is_empty())
        .map(|(label, value)| format!("{label} {value}"))
        .collect();
    lines.join("\n")
}

/// The General tab's Comment line: none for an empty comment, and the text on one line (a
/// comment's line breaks and runs of spaces as single spaces), as the Add dialog shows it.
pub fn comment_row(comment: &str) -> Option<(&'static str, String)> {
    let text = comment.split_whitespace().collect::<Vec<_>>().join(" ");
    (!text.is_empty()).then(|| (tr!(GenComment), text))
}

/// A rate limit: `∞` for none.
pub fn limit(v: u32) -> String {
    if v == 0 { "∞".to_owned() } else { fmt::speed_always(v) }
}

/// The Speed graph's top: the highest sample (at least 10 kB/s) rounded up to 1, 2 or 5 × 10ⁿ
/// kB/s.
pub fn speed_scale(speed: &VecDeque<(u32, u32)>) -> u64 {
    let max = speed.iter().map(|&(a, b)| a.max(b)).max().unwrap_or(0).max(10 * 1024) as u64;
    let mut base = 1024u64;
    loop {
        for m in [1, 2, 5] {
            if base * m >= max {
                return base * m;
            }
        }
        base *= 10;
    }
}

pub const TRACKER_COLUMNS: [ColumnDef; 6] = [
    (S::ColName, 300, false),
    (S::ColStatus, 200, false),
    (S::ColUpdateIn, 80, true),
    (S::ColSeeds, 60, true),
    (S::ColPeers, 60, true),
    (S::ColDownloaded, 80, true),
];

/// A row of the Trackers tab ([`Detail::tracker_row`]).
#[derive(Clone, Copy, Debug)]
pub enum TrackerRow<'a> {
    /// The DHT, Local Peer Discovery or Peer Exchange (issue #16).
    Source(&'a PeerSourceEntry),
    Tracker(&'a AnnounceEntry),
}

impl TrackerRow<'_> {
    pub fn cell(self, col: usize) -> String {
        match self {
            TrackerRow::Source(s) => source_cell(s, col),
            TrackerRow::Tracker(t) => tracker_cell(t, col),
        }
    }

    /// What finds the row again after an update ([`Detail::row_keys`]): a tracker's URL, a
    /// source's name in brackets, which no URL is.
    pub fn key(self) -> String {
        match self {
            TrackerRow::Source(s) => source_name(s.kind).to_owned(),
            TrackerRow::Tracker(t) => t.url.clone(),
        }
    }
}

/// A peer source's name in the Trackers tab, µTorrent's.
pub fn source_name(kind: PeerSourceKind) -> &'static str {
    match kind {
        PeerSourceKind::Dht => tr!(SourceDht),
        PeerSourceKind::Lsd => tr!(SourceLsd),
        PeerSourceKind::Pex => tr!(SourcePex),
    }
}

/// A peer source's Status cell: nothing while the torrent is stopped.
pub fn source_status(state: PeerSourceState) -> &'static str {
    match state {
        PeerSourceState::Idle => "",
        PeerSourceState::Waiting => tr!(SourceWaiting),
        PeerSourceState::Working => tr!(TrackerWorking),
        PeerSourceState::NotWorking => tr!(SourceNotWorking),
        PeerSourceState::Disabled => tr!(SourceDisabled),
        PeerSourceState::Private => tr!(SourcePrivate),
    }
}

/// A peer source's row under the Trackers tab's columns ([`TRACKER_COLUMNS`]): its name, its
/// state, and the seeds and other peers it found while it runs; no Update In or Downloaded, as
/// µTorrent.
pub fn source_cell(s: &PeerSourceEntry, col: usize) -> String {
    let counts =
        matches!(s.state, PeerSourceState::Waiting | PeerSourceState::Working | PeerSourceState::NotWorking);
    match col {
        0 => source_name(s.kind).to_owned(),
        1 => source_status(s.state).to_owned(),
        3 if counts => s.seeds.to_string(),
        4 if counts => s.peers.to_string(),
        _ => String::new(),
    }
}

pub fn tracker_cell(t: &AnnounceEntry, col: usize) -> String {
    let opt = |v: Option<u32>| v.map(|v| v.to_string()).unwrap_or_default();
    match col {
        0 => t.url.clone(),
        1 => tracker_status(t),
        2 => t.next_announce.map(|s| fmt::duration(s as u64)).unwrap_or_default(),
        3 => opt(t.scrape_complete),
        4 => opt(t.scrape_incomplete),
        5 => opt(t.scrape_downloaded),
        _ => String::new(),
    }
}

pub fn tracker_status(t: &AnnounceEntry) -> String {
    match t.status {
        TrackerStatus::NotContacted => String::new(),
        TrackerStatus::Working if t.message.is_empty() => tr!(TrackerWorking).to_owned(),
        TrackerStatus::Working => tr!(TrackerWorkingMessage, message = t.message),
        TrackerStatus::Updating => tr!(Updating).to_owned(),
        TrackerStatus::Error if t.message.is_empty() => tr!(TrackerError).to_owned(),
        TrackerStatus::Error => t.message.clone(),
    }
}

/// The Peers tab's columns by index, the index the sort and `Detail::cell` use. The Port column
/// (issue #18, [`PEER_PORT_COLUMN`]) and the Peer dl. column (issue #17, [`PEER_DL_COLUMN`])
/// come last by index, so the sorts kept before them (`ui.peers_sort`) still name the same
/// columns; the Port column is shown after the IP column, Peer dl. last, as in µTorrent
/// ([`peer_columns_shown`]). The IP column keeps the width that fits a country flag, the
/// longest IPv4 address with its port and " [uTP]", for the Port column off; on, it has room
/// for most IPv6 addresses.
pub const PEER_COLUMNS: [ColumnDef; 11] = [
    (S::ColIp, 190, false),
    (S::ColClient, 130, false),
    (S::ColFlags, 60, false),
    (S::ColPercent, 50, true),
    (S::ColDownSpeed, 75, true),
    (S::ColUpSpeed, 75, true),
    (S::ColReqs, 50, true),
    (S::ColDownloaded, 75, true),
    (S::ColUploaded, 75, true),
    (S::ColPort, 55, true),
    (S::ColPeerDl, 75, true),
];

/// The Peers tab's Port column in [`PEER_COLUMNS`] (issue #18).
pub const PEER_PORT_COLUMN: usize = 9;

/// The Peers tab's Peer dl. column in [`PEER_COLUMNS`] (issue #17, D96): each peer's own
/// download rate, estimated by the engine from the pieces it announces.
pub const PEER_DL_COLUMN: usize = 10;

/// The Peers tab's columns while the Port and Peer dl. columns are on or off, by index in
/// [`PEER_COLUMNS`], in index order: a view that adds and removes columns (Win32) builds these,
/// its column `i` showing `peer_columns(..)[i]`, then puts them in [`peer_columns_shown`]'s
/// order.
pub fn peer_columns(port: bool, dl: bool) -> Vec<usize> {
    let mut cols: Vec<usize> = (0..PEER_PORT_COLUMN).collect();
    cols.extend(port.then_some(PEER_PORT_COLUMN));
    cols.extend(dl.then_some(PEER_DL_COLUMN));
    cols
}

/// The Peers tab's columns as shown, left to right, by their index in [`PEER_COLUMNS`]: the
/// Port column after the IP column while it is on, not there while it is off (the port is then
/// in the IP column, [`Detail::cell`]); the Peer dl. column last while it is on.
pub fn peer_columns_shown(port: bool, dl: bool) -> Vec<usize> {
    let mut cols = vec![0];
    cols.extend(port.then_some(PEER_PORT_COLUMN));
    cols.extend(1..PEER_PORT_COLUMN);
    cols.extend(dl.then_some(PEER_DL_COLUMN));
    cols
}

/// Orders `items` (with `pos`, each one's place in the engine's list) by `cmp`, ties by `pos`:
/// with a `cmp` that finds every pair equal, back to the engine's order.
///
/// `cmp` gets each item with its index in `items` as they were, for keys made beforehand.
fn sort_rows<T>(
    items: &mut Vec<T>,
    pos: &mut Vec<u32>,
    cmp: impl Fn((&T, usize), (&T, usize)) -> std::cmp::Ordering,
) {
    if pos.len() != items.len() {
        *pos = (0..items.len() as u32).collect();
    }
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by(|&a, &b| cmp((&items[a], a), (&items[b], b)).then(pos[a].cmp(&pos[b])));
    if order.iter().enumerate().all(|(i, &j)| i == j) {
        return;
    }
    let mut old: Vec<Option<T>> = std::mem::take(items).into_iter().map(Some).collect();
    let old_pos = std::mem::take(pos);
    for i in order {
        if let Some(item) = old[i].take() {
            items.push(item);
            pos.push(old_pos[i]);
        }
    }
}

/// Two counts or times where one may be unknown: by value in the sort's direction, the unknown
/// last either way.
fn known_first_cmp(a: Option<u32>, b: Option<u32>, desc: bool) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    match (a, b) {
        (Some(a), Some(b)) if desc => b.cmp(&a),
        (Some(a), Some(b)) => a.cmp(&b),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

/// The bytes of a peer's or tracker's text a sort compares: the start of a long one, cut at a
/// character (a client name or tracker message is as long as the other side made it).
fn capped(mut s: String) -> String {
    const SORT_TEXT: usize = 128;
    if s.len() > SORT_TEXT {
        let mut end = SORT_TEXT;
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        s.truncate(end);
    }
    s
}

/// Two trackers by Trackers tab column `col`, in the sort's direction (the Status column by
/// text made beforehand, [`Detail::sort_trackers`]).
fn tracker_cmp(col: usize, desc: bool, a: &AnnounceEntry, b: &AnnounceEntry) -> std::cmp::Ordering {
    let dir = |o: std::cmp::Ordering| if desc { o.reverse() } else { o };
    match col {
        0 => dir(crate::columns::natural_cmp(&a.url, &b.url)),
        2 => known_first_cmp(a.next_announce, b.next_announce, desc),
        3 => known_first_cmp(a.scrape_complete, b.scrape_complete, desc),
        4 => known_first_cmp(a.scrape_incomplete, b.scrape_incomplete, desc),
        5 => known_first_cmp(a.scrape_downloaded, b.scrape_downloaded, desc),
        _ => std::cmp::Ordering::Equal,
    }
}

/// Two peers by Peers tab column `col`, ascending (the Client and Flags columns by text made
/// beforehand, [`Detail::sort_peers`]).
fn peer_cmp(col: usize, a: &PeerInfo, b: &PeerInfo) -> std::cmp::Ordering {
    match col {
        0 => peer_order(a, b),
        3 => a.progress_ppm.cmp(&b.progress_ppm),
        4 => a.down_speed.cmp(&b.down_speed),
        5 => a.up_speed.cmp(&b.up_speed),
        6 => (a.download_queue_length, a.upload_queue_length)
            .cmp(&(b.download_queue_length, b.upload_queue_length)),
        7 => a.total_download.cmp(&b.total_download),
        8 => a.total_upload.cmp(&b.total_upload),
        // web seeds (no port shown) after the peers
        PEER_PORT_COLUMN => (a.url.is_some(), a.ip.port()).cmp(&(b.url.is_some(), b.ip.port())),
        PEER_DL_COLUMN => a.remote_dl_rate.cmp(&b.remote_dl_rate),
        _ => std::cmp::Ordering::Equal,
    }
}

/// Peers by address (IPv4 before IPv6, by number, then port), web seeds after them by URL.
fn peer_order(a: &PeerInfo, b: &PeerInfo) -> std::cmp::Ordering {
    match (&a.url, &b.url) {
        (None, None) => a.ip.cmp(&b.ip),
        (Some(x), Some(y)) => crate::columns::natural_cmp(x, y),
        (None, Some(_)) => std::cmp::Ordering::Less,
        (Some(_), None) => std::cmp::Ordering::Greater,
    }
}

/// What finds a Peers tab row again: a web seed's URL, a peer's address and port.
fn peer_key(p: &PeerInfo) -> String {
    p.url.clone().unwrap_or_else(|| p.ip.to_string())
}

/// The peers the Peers tab lists: those past the handshake, as in µTorrent, whose tab showed
/// the connected peers its Peers column counts. A connection still being made or in its
/// handshake has no client, no progress and no flags yet, and would show as an empty row.
pub fn listed_peers(peers: Vec<PeerInfo>) -> Vec<PeerInfo> {
    let mut peers = peers;
    peers.retain(|p| !p.flags.intersects(PeerFlags::CONNECTING | PeerFlags::HANDSHAKE));
    peers
}

/// A peer's country (D82), drawn as a flag before its address: `None` while peer countries are
/// off ([`crate::geoip::current`]), for a web seed and for an address of no country.
pub fn peer_country(p: &PeerInfo) -> Option<crate::geoip::Country> {
    if p.url.is_some() {
        return None;
    }
    crate::geoip::lookup(p.ip.ip())
}

/// A peer's cell by [`PEER_COLUMNS`] index. A web seed shows its URL in the IP column (its
/// `client` is the server's `Server` header) and no port, as µTorrent did; a uTP peer's address
/// ends with " [uTP]", as in µTorrent (issue #10). The IP column holds the address alone, the
/// Port column its port (issue #18); [`peer_address`] is the IP column with the port, while the
/// Port column is off. Only the shown text: sorting and finding the row again use the address.
pub fn peer_cell(p: &PeerInfo, col: usize) -> String {
    match col {
        0 => match &p.url {
            Some(url) => url.clone(),
            None if p.flags.contains(PeerFlags::UTP_SOCKET) => format!("{} [uTP]", p.ip.ip()),
            None => p.ip.ip().to_string(),
        },
        PEER_PORT_COLUMN => match &p.url {
            Some(_) => String::new(),
            None => p.ip.port().to_string(),
        },
        1 => p.client.clone(),
        2 => peer_flags(p),
        3 => format!("{:.1}", p.progress_ppm as f64 / 10_000.0),
        4 => fmt::speed(p.down_speed),
        5 => fmt::speed(p.up_speed),
        6 => format!("{} | {}", p.download_queue_length, p.upload_queue_length),
        7 => fmt::size(p.total_download),
        8 => fmt::size(p.total_upload),
        // empty while unknown, for a seed and for a web seed
        PEER_DL_COLUMN => fmt::speed(p.remote_dl_rate),
        _ => String::new(),
    }
}

/// The IP column with the peer's port ("1.2.3.4:6881", "[2001:db8::1]:6881"), shown while the
/// Port column is off ([`PEERS_PORT_KEY`]); a web seed's URL as in [`peer_cell`].
pub fn peer_address(p: &PeerInfo) -> String {
    match &p.url {
        Some(url) => url.clone(),
        None if p.flags.contains(PeerFlags::UTP_SOCKET) => format!("{} [uTP]", p.ip),
        None => p.ip.to_string(),
    }
}

/// µTorrent's peer flags: `D`/`d` downloading from them (unchoked / choked), `U`/`u` uploading
/// to them (unchoked / choked), `O` optimistic unchoke, `S` snubbed, `I` incoming, `E`/`e`
/// encrypted (RC4 / header only), `P` uTP, `H` DHT, `X` PEX, `L` local discovery.
pub fn peer_flags(p: &PeerInfo) -> String {
    let f = p.flags;
    let mut s = String::new();
    if f.contains(PeerFlags::INTERESTING) {
        s.push(if f.contains(PeerFlags::REMOTE_CHOKED) { 'd' } else { 'D' });
    }
    if f.contains(PeerFlags::REMOTE_INTERESTED) {
        s.push(if f.contains(PeerFlags::CHOKED) { 'u' } else { 'U' });
    }
    if f.contains(PeerFlags::OPTIMISTIC_UNCHOKE) {
        s.push('O');
    }
    if f.contains(PeerFlags::SNUBBED) {
        s.push('S');
    }
    if p.source.contains(PeerSource::INCOMING) {
        s.push('I');
    }
    if f.contains(PeerFlags::RC4_ENCRYPTED) {
        s.push('E');
    } else if f.contains(PeerFlags::PLAINTEXT_ENCRYPTED) {
        s.push('e');
    }
    if f.contains(PeerFlags::UTP_SOCKET) {
        s.push('P');
    }
    if p.source.contains(PeerSource::DHT) {
        s.push('H');
    }
    if p.source.contains(PeerSource::PEX) {
        s.push('X');
    }
    if p.source.contains(PeerSource::LSD) {
        s.push('L');
    }
    s
}

/// The Pieces tab's list of pieces being downloaded. The Blocks cell is drawn, not text: one
/// mark per block, coloured by [`block_kind`].
pub const PIECE_COLUMNS: [ColumnDef; 5] = [
    (S::ColPiece, 60, true),
    (S::ColSize, 75, true),
    (S::ColBlockCount, 75, true),
    (S::ColBlocks, 320, false),
    (S::ColBlocksCompleted, 75, true),
];

/// The Blocks column's index in [`PIECE_COLUMNS`].
pub const PIECE_BLOCKS_COLUMN: usize = 3;

pub fn piece_cell(p: &PartialPiece, col: usize) -> String {
    match col {
        0 => p.piece.to_string(),
        1 => fmt::size(p.size as u64),
        2 => p.blocks.len().to_string(),
        4 => p.finished().to_string(),
        _ => String::new(),
    }
}

/// How the Blocks cell shows a block, in drawing order from empty to done.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BlockKind {
    Free,
    Requested,
    Writing,
    Finished,
}

impl BlockKind {
    /// One letter per kind, for the Web UI's block strings.
    pub fn letter(self) -> char {
        match self {
            BlockKind::Free => '-',
            BlockKind::Requested => 'r',
            BlockKind::Writing => 'w',
            BlockKind::Finished => 'f',
        }
    }
}

pub fn block_kind(b: BlockState) -> BlockKind {
    match b {
        BlockState::Free => BlockKind::Free,
        BlockState::Requested(_) => BlockKind::Requested,
        BlockState::Writing => BlockKind::Writing,
        BlockState::Finished => BlockKind::Finished,
    }
}

/// The blocks as runs of one kind: (kind, first block, count), in order.
pub fn block_runs(p: &PartialPiece) -> Vec<(BlockKind, usize, usize)> {
    let mut runs: Vec<(BlockKind, usize, usize)> = Vec::new();
    for (i, &b) in p.blocks.iter().enumerate() {
        let k = block_kind(b);
        match runs.last_mut() {
            Some((last, _, n)) if *last == k => *n += 1,
            _ => runs.push((k, i, 1)),
        }
    }
    runs
}

pub const FILE_COLUMNS: [ColumnDef; 7] = [
    (S::ColName, 300, false),
    (S::ColSize, 75, true),
    (S::ColDone, 75, true),
    (S::ColPercent, 50, true),
    (S::ColPieceCount, 60, true),
    (S::ColFirstPiece, 70, true),
    (S::ColPriority, 90, false),
];

/// [`FILE_COLUMNS`] and, last, the drawn piece bar of each file (D84), while it is on.
pub const FILE_COLUMNS_WITH_BARS: [ColumnDef; 8] = [
    (S::ColName, 300, false),
    (S::ColSize, 75, true),
    (S::ColDone, 75, true),
    (S::ColPercent, 50, true),
    (S::ColPieceCount, 60, true),
    (S::ColFirstPiece, 70, true),
    (S::ColPriority, 90, false),
    (S::ColPieceBar, 200, false),
];

/// The Files tab's drawn piece bar column in [`FILE_COLUMNS_WITH_BARS`] (no text, no sort).
pub const FILE_PIECE_BAR_COLUMN: usize = 7;

/// The Files tab's columns: with the piece bars' column when they are on (D84).
pub fn file_columns(piece_bars: bool) -> &'static [ColumnDef] {
    if piece_bars { &FILE_COLUMNS_WITH_BARS } else { &FILE_COLUMNS }
}

/// Every how many ticks the Files tab's piece bars ask for the pieces though their count stood
/// still ([`piece_have_due`]).
pub const PIECE_HAVE_REFRESH: u64 = 10;

/// D84: whether a tick asks the engine for the pieces again for the Files tab's piece bars: when
/// none are known, when the torrent's count of pieces had (`TorrentStatus::num_pieces`, `None`:
/// not known) differs from theirs, and every [`PIECE_HAVE_REFRESH`]th tick (a piece lost and
/// another gained between two ticks leave the count). A stopped or finished torrent's bars so
/// cost a request every ten seconds, not one a second.
pub fn piece_have_due(known: Option<&Bitfield>, pieces_had: Option<u32>, tick: u64) -> bool {
    match (known, pieces_had) {
        (Some(have), Some(n)) => have.count() != n as usize || tick % PIECE_HAVE_REFRESH == 0,
        _ => true,
    }
}

/// A file's piece bar `columns` wide (see [`Detail::file_piece_runs`]).
pub fn file_piece_runs(f: &FileEntry, have: Option<&Bitfield>, columns: usize) -> Vec<(usize, usize, f32)> {
    let Some((have, range)) = have.and_then(|h| Some((h, file_piece_range(f, h.len())?))) else {
        return Vec::new();
    };
    let first = *range.start();
    crate::app::drawn::piece_bar_runs(range.count(), columns, |i| if have.get(first + i) { 1.0 } else { 0.0 })
}

/// The pieces of a file's bar (D84) in a torrent of `pieces` pieces: its first to its last,
/// a piece shared with a neighbour included; `None` when the list does not reach the file.
pub fn file_piece_range(f: &FileEntry, pieces: usize) -> Option<std::ops::RangeInclusive<usize>> {
    let first = f.first_piece as usize;
    let last = (f.last_piece as usize).min(pieces.checked_sub(1)?);
    (first <= last).then_some(first..=last)
}

/// `done` is the file's completed bytes, if known.
pub fn file_cell(f: &FileEntry, done: Option<u64>, col: usize) -> String {
    match col {
        0 => f.path.clone(),
        1 => fmt::size(f.size),
        2 => done.map(fmt::size).unwrap_or_default(),
        3 => done.map(|d| percent_text(d, f.size)).unwrap_or_default(),
        4 => (u64::from(f.last_piece.saturating_sub(f.first_piece)) + 1).to_string(),
        5 => f.first_piece.to_string(),
        6 => priority_text(f.priority).to_owned(),
        _ => String::new(),
    }
}

/// µTorrent's three file priorities plus "skip".
pub fn priority_text(p: DownloadPriority) -> &'static str {
    match p.0 {
        0 => tr!(PrioDontDownload),
        1..=3 => tr!(PrioLow),
        4 => tr!(PrioNormal),
        _ => tr!(PrioHigh),
    }
}

/// The priorities the Files tab's menu offers, in menu order. As µTorrent 2.2.1's, the menu
/// has the first three in a Priority submenu by their short names ([`priority_text`]) and
/// Don't Download after it.
pub const PRIORITIES: [(S, DownloadPriority); 4] = [
    (S::PrioHighItem, DownloadPriority::TOP),
    (S::PrioNormalItem, DownloadPriority::NORMAL),
    (S::PrioLowItem, DownloadPriority::LOW),
    (S::PrioDontDownload, DownloadPriority::DONT_DOWNLOAD),
];

/// "Prioritize by File Order" for `files` (indices into the torrent's file list): the first in
/// the torrent gets the top priority and each later one the same or a lower one, down to Low,
/// so the piece picker finishes them in that order. More than seven files share the levels in
/// runs.
pub fn by_file_order(files: &[u32]) -> Vec<(u32, DownloadPriority)> {
    let mut files = files.to_vec();
    files.sort_unstable();
    files.dedup();
    let (n, top) = (files.len(), DownloadPriority::TOP.0 as usize);
    files.into_iter().enumerate().map(|(i, f)| (f, DownloadPriority((top - i * top / n) as u8))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peer(flags: PeerFlags, source: PeerSource) -> PeerInfo {
        PeerInfo {
            ip: "10.0.0.1:6881".parse().unwrap(),
            client: "qBittorrent 5.2.4".into(),
            flags,
            source,
            progress_ppm: 500_000,
            down_speed: 0,
            up_speed: 0,
            remote_dl_rate: 0,
            total_download: 0,
            total_upload: 0,
            download_queue_length: 3,
            upload_queue_length: 0,
            num_hashfails: 0,
            is_web_seed: false,
            url: None,
        }
    }

    /// Issue #34: Copy All gives a line per field with a value, in order.
    #[test]
    fn copy_all_lists_the_fields_with_values() {
        let text = general_copy_all([("Save As:", "/data/x"), ("Remaining:", ""), ("Hash:", " AB12 ")]);
        assert_eq!(text, "Save As: /data/x\nHash: AB12");
        assert_eq!(general_copy_all([]), "");
    }

    #[test]
    fn the_comment_row_is_one_line_and_absent_when_empty() {
        assert_eq!(comment_row(""), None);
        assert_eq!(comment_row(" \r\n\t "), None);
        assert_eq!(
            comment_row("Ripped by X\r\nhttps://example.org  "),
            Some((tr!(GenComment), "Ripped by X https://example.org".to_owned()))
        );
    }

    #[test]
    fn the_peers_tab_lists_connected_peers_only() {
        let mut d = Detail::default();
        d.set_peers(vec![
            peer(PeerFlags::CONNECTING, PeerSource::DHT),
            peer(PeerFlags::HANDSHAKE | PeerFlags::OUTGOING_CONNECTION, PeerSource::TRACKER),
            peer(PeerFlags::INTERESTING, PeerSource::PEX),
        ]);
        assert_eq!(d.rows(Tab::Peers), 1);
        assert_eq!(d.cell(Tab::Peers, 0, 1), "qBittorrent 5.2.4");
        assert_eq!(d.cell(Tab::Peers, 0, 2), "DX");
    }

    #[test]
    fn peer_flag_letters() {
        let p = peer(
            PeerFlags::INTERESTING | PeerFlags::REMOTE_INTERESTED | PeerFlags::CHOKED,
            PeerSource::INCOMING,
        );
        assert_eq!(peer_flags(&p), "DuI");
        let p = peer(
            PeerFlags::INTERESTING | PeerFlags::REMOTE_CHOKED | PeerFlags::RC4_ENCRYPTED,
            PeerSource::TRACKER,
        );
        assert_eq!(peer_flags(&p), "dE");
        assert_eq!(peer_cell(&p, 3), "50.0");
        assert_eq!(peer_cell(&p, 6), "3 | 0");
        // the address and its port in columns of their own (issue #18), or together
        assert_eq!(peer_cell(&p, 0), "10.0.0.1");
        assert_eq!(peer_cell(&p, PEER_PORT_COLUMN), "6881");
        assert_eq!(peer_address(&p), "10.0.0.1:6881");
        // a uTP peer: µTorrent's " [uTP]" after the address (issue #10), and the P flag
        let u = PeerInfo { flags: p.flags | PeerFlags::UTP_SOCKET, ..p.clone() };
        assert_eq!(peer_cell(&u, 0), "10.0.0.1 [uTP]");
        assert_eq!(peer_address(&u), "10.0.0.1:6881 [uTP]");
        // IPv6: the address without brackets alone, with them before a port
        let v6 = PeerInfo { ip: "[2001:db8::1]:51413".parse().unwrap(), ..p.clone() };
        assert_eq!(peer_cell(&v6, 0), "2001:db8::1");
        assert_eq!(peer_cell(&v6, PEER_PORT_COLUMN), "51413");
        assert_eq!(peer_address(&v6), "[2001:db8::1]:51413");
        assert_eq!(peer_flags(&u), "dEP");
        // a web seed: the URL in the IP column, the server header as the client
        let w = PeerInfo {
            is_web_seed: true,
            url: Some("http://mirror.example/ubuntu.iso".into()),
            client: "nginx".into(),
            ..p
        };
        assert_eq!(peer_cell(&w, 0), "http://mirror.example/ubuntu.iso");
        assert_eq!(peer_cell(&w, PEER_PORT_COLUMN), "", "a web seed has no port to show");
        assert_eq!(peer_address(&w), "http://mirror.example/ubuntu.iso");
        assert_eq!(peer_cell(&w, 1), "nginx");
    }

    #[test]
    fn the_port_column_shows_after_the_ip_column_or_joins_it() {
        assert_eq!(PEER_COLUMNS[PEER_PORT_COLUMN].0, S::ColPort);
        assert_eq!(Tab::Peers.columns().len(), 11);
        // the columns before it keep their indexes (the sorts kept as `ui.peers_sort`)
        let before = [S::ColIp, S::ColClient, S::ColFlags, S::ColPercent, S::ColDownSpeed];
        assert!(before.iter().enumerate().all(|(i, &t)| PEER_COLUMNS[i].0 == t));
        assert_eq!(PEER_COLUMNS[8].0, S::ColUploaded);
        assert_eq!(peer_columns_shown(true, false), [0, 9, 1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(peer_columns_shown(false, false), [0, 1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(peer_columns(true, true), (0..PEER_COLUMNS.len()).collect::<Vec<_>>());
        assert_eq!(peer_columns(false, false).len(), PEER_PORT_COLUMN);

        let mut d = Detail::default();
        assert!(d.peer_port_column(), "on by default");
        let p = |ip: &str| PeerInfo {
            ip: ip.parse().unwrap(),
            ..peer(PeerFlags::INTERESTING, PeerSource::TRACKER)
        };
        d.set_peers(vec![p("10.0.0.2:51413"), p("10.0.0.1:6881"), p("10.0.0.3:80")]);
        assert_eq!(d.cell(Tab::Peers, 0, 0), "10.0.0.2");
        assert_eq!(d.cell(Tab::Peers, 0, PEER_PORT_COLUMN), "51413");
        // the port sorts by number, ascending first
        assert_eq!(d.toggle_sort_of(Tab::Peers, PEER_PORT_COLUMN), Some((PEER_PORT_COLUMN, false)));
        let ports = |d: &Detail| (0..3).map(|r| d.cell(Tab::Peers, r, PEER_PORT_COLUMN)).collect::<Vec<_>>();
        assert_eq!(ports(&d), ["80", "6881", "51413"]);
        assert_eq!(d.toggle_sort_of(Tab::Peers, PEER_PORT_COLUMN), Some((PEER_PORT_COLUMN, true)));
        assert_eq!(ports(&d), ["51413", "6881", "80"]);
        assert!(!d.set_peer_port_column(true), "no change");

        // off: the address with its port in the IP column, a sort by port back to the
        // engine's order, and no sort by the column it does not show
        assert!(d.set_peer_port_column(false));
        assert!(!d.peer_port_column());
        assert_eq!(d.sort_of(Tab::Peers), None);
        let ips = |d: &Detail| (0..3).map(|r| d.cell(Tab::Peers, r, 0)).collect::<Vec<_>>();
        assert_eq!(ips(&d), ["10.0.0.2:51413", "10.0.0.1:6881", "10.0.0.3:80"]);
        assert!(!d.set_sort_of(Tab::Peers, Some((PEER_PORT_COLUMN, false))));
        assert_eq!(d.sort_of(Tab::Peers), None);
        // another sort stays through the switch
        assert!(d.set_sort_of(Tab::Peers, Some((0, false))));
        assert_eq!(ips(&d), ["10.0.0.1:6881", "10.0.0.2:51413", "10.0.0.3:80"]);
        assert!(d.set_peer_port_column(true));
        assert_eq!(d.sort_of(Tab::Peers), Some((0, false)));
        assert_eq!(ips(&d), ["10.0.0.1", "10.0.0.2", "10.0.0.3"]);
        // a kept sort by port reads back while the column is on
        assert_eq!(sort_from_pref_of(Tab::Peers, "9:desc"), Some((9, true)));
    }

    #[test]
    fn the_peer_dl_column_shows_each_peers_own_rate() {
        assert_eq!(PEER_COLUMNS[PEER_DL_COLUMN].0, S::ColPeerDl);
        // last, as in µTorrent, with or without the Port column
        assert_eq!(peer_columns_shown(true, true), [0, 9, 1, 2, 3, 4, 5, 6, 7, 8, 10]);
        assert_eq!(peer_columns_shown(false, true), [0, 1, 2, 3, 4, 5, 6, 7, 8, 10]);
        // the columns a view builds, in index order: Peer dl. without the Port column
        assert_eq!(peer_columns(false, true), [0, 1, 2, 3, 4, 5, 6, 7, 8, 10]);
        assert_eq!(peer_columns(true, false), [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);

        let p = |ip: &str, rate: u32| PeerInfo {
            ip: ip.parse().unwrap(),
            remote_dl_rate: rate,
            ..peer(PeerFlags::INTERESTING, PeerSource::TRACKER)
        };
        let mut d = Detail::default();
        assert!(d.peer_dl_column(), "on by default");
        d.set_peers(vec![p("10.0.0.1:1", 0), p("10.0.0.2:1", 2048), p("10.0.0.3:1", 3 << 20)]);
        let rates = |d: &Detail| (0..3).map(|r| d.cell(Tab::Peers, r, PEER_DL_COLUMN)).collect::<Vec<_>>();
        assert_eq!(rates(&d), ["", "2.0 kB/s", "3.0 MB/s"], "nothing while unknown");
        // the fastest first, as the other speeds
        assert_eq!(d.toggle_sort_of(Tab::Peers, PEER_DL_COLUMN), Some((PEER_DL_COLUMN, true)));
        assert_eq!(rates(&d), ["3.0 MB/s", "2.0 kB/s", ""]);
        assert!(!d.set_peer_dl_column(true), "no change");
        // off: a sort by it goes, and it cannot be sorted by
        assert!(d.set_peer_dl_column(false));
        assert!(!d.peer_dl_column());
        assert_eq!(d.sort_of(Tab::Peers), None);
        assert!(!d.set_sort_of(Tab::Peers, Some((PEER_DL_COLUMN, true))));
        // the Port column's switch leaves it alone
        assert!(d.set_peer_port_column(false));
        assert!(d.set_peer_dl_column(true));
        assert!(d.set_sort_of(Tab::Peers, Some((PEER_DL_COLUMN, false))));
        assert!(d.set_peer_port_column(true));
        assert_eq!(d.sort_of(Tab::Peers), Some((PEER_DL_COLUMN, false)));
        assert_eq!(sort_from_pref_of(Tab::Peers, "10:desc"), Some((10, true)));
    }

    #[test]
    fn the_trackers_and_peers_tabs_sort_by_their_columns() {
        let mut d = Detail::default();
        let p = |ip: &str, client: &str, down: u32| PeerInfo {
            ip: ip.parse().unwrap(),
            client: client.into(),
            down_speed: down,
            ..peer(PeerFlags::INTERESTING, PeerSource::TRACKER)
        };
        // with the Port column off, the IP column shows each port too
        d.set_peer_port_column(false);
        let ips = |d: &Detail| (0..d.rows(Tab::Peers)).map(|r| d.cell(Tab::Peers, r, 0)).collect::<Vec<_>>();
        let engine = || {
            vec![
                p("10.0.0.9:1", "Transmission 4.0", 500),
                p("10.0.0.10:1", "qBittorrent 5.2", 0),
                p("[::1]:7", "Deluge 2.1", 500),
                p("10.0.0.2:1", "libtorrent", 9000),
            ]
        };
        d.set_peers(engine());
        assert_eq!(ips(&d), ["10.0.0.9:1", "10.0.0.10:1", "[::1]:7", "10.0.0.2:1"], "the engine's order");

        // the speed starts with the fastest; equal speeds go by address, IPv4 first
        assert_eq!(d.toggle_sort_of(Tab::Peers, 4), Some((4, true)));
        assert_eq!(ips(&d), ["10.0.0.2:1", "10.0.0.9:1", "[::1]:7", "10.0.0.10:1"]);
        let keys = d.row_keys(Tab::Peers, &[0, 2]);
        assert_eq!(keys, ["10.0.0.2:1", "[::1]:7"]);
        // an update re-sorts; the selection's rows are found again, a peer gone is left out
        let mut next = engine();
        next[3].down_speed = 0;
        next.remove(2);
        d.set_peers(next);
        assert_eq!(ips(&d), ["10.0.0.9:1", "10.0.0.2:1", "10.0.0.10:1"]);
        assert_eq!(d.rows_of_keys(Tab::Peers, &keys), [1]);
        // reversed, then the engine's order again
        assert_eq!(d.toggle_sort_of(Tab::Peers, 4), Some((4, false)));
        assert_eq!(ips(&d), ["10.0.0.2:1", "10.0.0.10:1", "10.0.0.9:1"]);
        assert_eq!(d.toggle_sort_of(Tab::Peers, 4), None);
        assert_eq!(ips(&d), ["10.0.0.9:1", "10.0.0.10:1", "10.0.0.2:1"]);
        // the address column sorts by number, the client by name
        assert_eq!(d.toggle_sort_of(Tab::Peers, 0), Some((0, false)));
        assert_eq!(ips(&d), ["10.0.0.2:1", "10.0.0.9:1", "10.0.0.10:1"]);
        assert_eq!(d.toggle_sort_of(Tab::Peers, 1), Some((1, false)));
        assert_eq!(d.cell(Tab::Peers, 0, 1), "libtorrent");
        // a client name compares by its start (cut at a character), the cell keeps all of it
        let mut long = engine();
        long[0].client = "Z".repeat(10_000);
        long[1].client = format!("{}é", "Y".repeat(127));
        long[2].flags = PeerFlags::INTERESTING | PeerFlags::SNUBBED;
        d.set_peers(long);
        assert_eq!(ips(&d), ["[::1]:7", "10.0.0.2:1", "10.0.0.10:1", "10.0.0.9:1"]);
        assert_eq!(d.cell(Tab::Peers, 3, 1).len(), 10_000);
        // the flags by their letters, ties by address
        assert_eq!(d.toggle_sort_of(Tab::Peers, 2), Some((2, false)));
        assert_eq!(ips(&d), ["10.0.0.2:1", "10.0.0.9:1", "10.0.0.10:1", "[::1]:7"]);
        assert_eq!(d.cell(Tab::Peers, 3, 2), "DS");
        assert!(d.set_sort_of(Tab::Peers, Some((1, false))));

        // trackers: counts start with the most, unknown counts last either way
        let t = |url: &str, seeds: Option<u32>| AnnounceEntry {
            url: url.into(),
            scrape_complete: seeds,
            ..Default::default()
        };
        let urls =
            |d: &Detail| (0..d.rows(Tab::Trackers)).map(|r| d.cell(Tab::Trackers, r, 0)).collect::<Vec<_>>();
        d.set_trackers(vec![t("udp://b", None), t("udp://a", Some(5)), t("udp://c", Some(40))], Vec::new());
        assert_eq!(d.toggle_sort_of(Tab::Trackers, 3), Some((3, true)));
        assert_eq!(urls(&d), ["udp://c", "udp://a", "udp://b"]);
        assert_eq!(d.toggle_sort_of(Tab::Trackers, 3), Some((3, false)));
        assert_eq!(urls(&d), ["udp://a", "udp://c", "udp://b"]);
        assert_eq!(d.toggle_sort_of(Tab::Trackers, 0), Some((0, false)), "another column starts anew");
        assert_eq!(urls(&d), ["udp://a", "udp://b", "udp://c"]);
        assert_eq!(d.rows_of_keys(Tab::Trackers, &d.row_keys(Tab::Trackers, &[2])), [2]);
        assert!(d.set_sort_of(Tab::Trackers, None));
        assert_eq!(urls(&d), ["udp://b", "udp://a", "udp://c"], "the tiers' order");
        assert!(!d.set_sort_of(Tab::Trackers, Some((6, false))), "no such column: no sort");
        assert!(!d.set_sort_of(Tab::Pieces, Some((0, false))), "Pieces does not sort");
        // the status by its text: not contacted (empty), an error's message, Working
        let mut ts = vec![t("udp://b", None), t("udp://a", Some(5)), t("udp://c", Some(40))];
        ts[0].status = TrackerStatus::Working;
        ts[1].status = TrackerStatus::Error;
        ts[1].message = "timed out".into();
        d.set_trackers(ts, Vec::new());
        assert_eq!(d.toggle_sort_of(Tab::Trackers, 1), Some((1, false)));
        assert_eq!(urls(&d), ["udp://c", "udp://a", "udp://b"]);
        assert_eq!(d.toggle_sort_of(Tab::Trackers, 1), Some((1, true)));
        assert_eq!(urls(&d), ["udp://b", "udp://a", "udp://c"]);
        assert!(d.set_sort_of(Tab::Trackers, None));

        // the sorts are kept per tab; another torrent keeps them
        d.select(Some(TorrentId::from_raw(7)));
        assert_eq!(d.sort_of(Tab::Peers), Some((1, false)));
        assert_eq!(d.rows(Tab::Peers), 0);
        assert_eq!(sort_key(Tab::Peers), Some(PEERS_SORT_KEY));
        assert_eq!(sort_key(Tab::Logger), None);
        assert_eq!(sort_from_pref_of(Tab::Trackers, "5:desc"), Some((5, true)));
        assert_eq!(sort_from_pref_of(Tab::Trackers, "6:desc"), None);
        assert_eq!(sort_from_pref_of(Tab::Peers, "8"), Some((8, false)));
        assert_eq!(sort_from_pref_of(Tab::Logger, "0:asc"), None);
        assert_eq!(file_sort_from_pref("6:desc"), Some((6, true)));
    }

    #[test]
    fn piece_rows_and_block_runs() {
        let p = PartialPiece {
            piece: 41,
            size: 4 * 16 * 1024,
            blocks: vec![
                BlockState::Finished,
                BlockState::Finished,
                BlockState::Writing,
                BlockState::Requested(2),
                BlockState::Free,
            ],
        };
        let cells: Vec<String> = (0..PIECE_COLUMNS.len()).map(|c| piece_cell(&p, c)).collect();
        assert_eq!(cells, ["41", "64.0 kB", "5", "", "2"]);
        assert_eq!(PIECE_COLUMNS[PIECE_BLOCKS_COLUMN].0, S::ColBlocks);
        assert_eq!(
            block_runs(&p),
            [
                (BlockKind::Finished, 0, 2),
                (BlockKind::Writing, 2, 1),
                (BlockKind::Requested, 3, 1),
                (BlockKind::Free, 4, 1)
            ]
        );
        let letters: String = p.blocks.iter().map(|&b| block_kind(b).letter()).collect();
        assert_eq!(letters, "ffwr-");
        assert!(block_runs(&PartialPiece { piece: 0, size: 0, blocks: Vec::new() }).is_empty());
    }

    /// The DHT, Local Peer Discovery and Peer Exchange (issue #16, D97): the Trackers tab's first
    /// rows whatever the sort, with µTorrent's names, their state, and their seeds and peers
    /// while they run; their icons and keys find them again as the trackers'.
    #[test]
    fn the_peer_sources_lead_the_trackers_tab() {
        use PeerSourceState as S;
        let mut d = Detail::default();
        d.select(Some(TorrentId::from_raw(1)));
        let src = |kind, state, seeds, peers| PeerSourceEntry { kind, state, seeds, peers };
        let sources = vec![
            src(PeerSourceKind::Dht, S::Waiting, 0, 0),
            src(PeerSourceKind::Lsd, S::NotWorking, 0, 0),
            src(PeerSourceKind::Pex, S::Working, 3, 12),
        ];
        let t = |url: &str, seeds| AnnounceEntry {
            url: url.into(),
            scrape_complete: Some(seeds),
            ..Default::default()
        };
        d.set_trackers(vec![t("udp://b", 1), t("udp://a", 9)], sources);
        assert_eq!(d.rows(Tab::Trackers), 5);
        let column = |d: &Detail, c| {
            (0..d.rows(Tab::Trackers)).map(|r| d.cell(Tab::Trackers, r, c)).collect::<Vec<_>>()
        };
        assert_eq!(
            column(&d, 0),
            ["[DHT]", "[Local Peer Discovery]", "[Peer Exchange]", "udp://b", "udp://a"]
        );
        assert_eq!(column(&d, 1)[..3], ["Waiting for announce...", "Not working", "Working"]);
        assert_eq!(column(&d, 2)[..3], ["", "", ""], "no Update In");
        assert_eq!(column(&d, 3), ["0", "0", "3", "1", "9"]);
        assert_eq!(column(&d, 4)[..3], ["0", "0", "12"]);
        assert_eq!(column(&d, 5)[..3], ["", "", ""], "no Downloaded");
        // a sort orders the trackers under them
        assert_eq!(d.toggle_sort_of(Tab::Trackers, 3), Some((3, true)));
        assert_eq!(column(&d, 0)[2..], ["[Peer Exchange]", "udp://a", "udp://b"]);
        assert_eq!(d.toggle_sort_of(Tab::Trackers, 0), Some((0, false)));
        assert_eq!(column(&d, 0)[..4], ["[DHT]", "[Local Peer Discovery]", "[Peer Exchange]", "udp://a"]);
        // selections are found again by their rows' names
        let keys = d.row_keys(Tab::Trackers, &[0, 2, 4]);
        assert_eq!(keys, ["[DHT]", "[Peer Exchange]", "udp://b"]);
        assert_eq!(d.rows_of_keys(Tab::Trackers, &keys), [0, 2, 4]);
        // icons: waiting as updating, not working as an error, working
        use crate::icons::StateIcon as I;
        let icons: Vec<_> = (0..5).map(|r| d.tracker_row_icon(r)).collect();
        assert_eq!(icons[..3], [Some(I::TrackerUpdating), Some(I::TrackerError), Some(I::TrackerWorking)]);
        assert_eq!(d.tracker_row_icon(5), None);
        // off: no counts, grey; a stopped torrent: nothing to say
        let sources = vec![
            src(PeerSourceKind::Dht, S::Private, 0, 0),
            src(PeerSourceKind::Lsd, S::Disabled, 0, 0),
            src(PeerSourceKind::Pex, S::Idle, 0, 0),
        ];
        d.set_trackers(Vec::new(), sources);
        assert_eq!(column(&d, 1), ["Disabled for private torrents", "Disabled", ""]);
        assert_eq!(column(&d, 3), ["", "", ""]);
        assert!((0..3).all(|r| d.tracker_row_icon(r) == Some(I::TrackerNotContacted)));
        // another torrent starts with none
        d.select(Some(TorrentId::from_raw(2)));
        assert_eq!(d.rows(Tab::Trackers), 0);
    }

    #[test]
    fn trackers_and_files() {
        let mut t = AnnounceEntry { url: "udp://t.example:1/announce".into(), ..Default::default() };
        assert_eq!(tracker_cell(&t, 1), "");
        t.status = TrackerStatus::Error;
        t.message = "timed out".into();
        assert_eq!(tracker_cell(&t, 1), "timed out");
        t.next_announce = Some(125);
        assert_eq!(tracker_cell(&t, 2), "2m 5s");

        let f = FileEntry {
            path: "a/b.iso".into(),
            size: 1000,
            offset: 0,
            first_piece: 2,
            last_piece: 5,
            pad_file: false,
            priority: DownloadPriority::NORMAL,
        };
        assert_eq!(file_cell(&f, Some(999), 3), "99.9 %");
        assert_eq!(file_cell(&f, None, 2), "");
        assert_eq!(file_cell(&f, None, 4), "4");
        assert_eq!(file_cell(&f, None, 6), "Normal");
        assert_eq!(priority_text(DownloadPriority::TOP), "High");
    }

    #[test]
    fn prioritize_by_file_order() {
        let levels =
            |files: &[u32]| by_file_order(files).into_iter().map(|(f, p)| (f, p.0)).collect::<Vec<_>>();
        assert_eq!(levels(&[]), []);
        assert_eq!(levels(&[5]), [(5, 7)]);
        assert_eq!(levels(&[9, 2, 4, 2]), [(2, 7), (4, 5), (9, 3)], "in the torrent's order, once each");
        let seven: Vec<u8> = levels(&[0, 1, 2, 3, 4, 5, 6]).into_iter().map(|(_, p)| p).collect();
        assert_eq!(seven, [7, 6, 5, 4, 3, 2, 1]);
        let many = levels(&(0..100).collect::<Vec<_>>());
        assert!(many.windows(2).all(|w| w[0].1 >= w[1].1));
        assert_eq!((many[0].1, many[99].1), (7, 1), "never Don't Download");
        assert_eq!(priority_text(DownloadPriority(6)), "High");
    }

    /// D84: a file's bar is its own pieces, a piece shared with the next file in both; a
    /// folder row has none, and pieces not yet known draw an empty bar.
    #[test]
    fn a_files_piece_bar_is_its_pieces() {
        let entry = |path: &str, first, last| FileEntry {
            path: path.into(),
            size: 10,
            offset: 0,
            first_piece: first,
            last_piece: last,
            pad_file: false,
            priority: DownloadPriority::NORMAL,
        };
        let (a, b) = (entry("t/x/a", 0, 2), entry("t/b", 2, 3));
        let have = Bitfield::from_bytes(&[0b1011_0000], 4).unwrap();
        assert_eq!(file_piece_runs(&a, Some(&have), 3), [(0, 1, 1.0), (2, 1, 1.0)]);
        assert_eq!(file_piece_runs(&b, Some(&have), 2), [(0, 2, 1.0)]);
        // wider than its pieces, narrower: the share of each column
        assert_eq!(file_piece_runs(&a, Some(&have), 6), [(0, 2, 1.0), (4, 2, 1.0)]);
        assert_eq!(file_piece_runs(&entry("t/c", 0, 3), Some(&have), 2), [(0, 1, 0.5), (1, 1, 1.0)]);
        assert!(file_piece_runs(&a, None, 3).is_empty());
        // a list that does not reach the file (an empty or short bitfield) draws nothing
        assert!(file_piece_runs(&entry("t/d", 5, 6), Some(&have), 3).is_empty());

        assert_eq!(file_columns(false), &FILE_COLUMNS[..]);
        assert_eq!(&file_columns(true)[..FILE_COLUMNS.len()], &FILE_COLUMNS[..]);
        assert_eq!(file_columns(true)[FILE_PIECE_BAR_COLUMN].0, S::ColPieceBar);

        let mut d = Detail::default();
        assert!(!d.piece_bars() && d.set_piece_bars(true) && !d.set_piece_bars(true));
        d.set_files(Arc::from(vec![a, b]));
        let tree_rows = d.rows(Tab::Files);
        assert_eq!(tree_rows, 3, "the folder x, its file and the other file");
        assert_eq!(d.file_piece_runs(0, 3), None, "the folder");
        assert_eq!(d.file_piece_runs(1, 3), Some(Vec::new()), "no pieces known yet");
        assert!(d.set_have(have.clone()));
        assert!(!d.set_have(have), "the same pieces again: nothing to redraw");
        assert_eq!(d.file_piece_runs(1, 3), Some(vec![(0, 1, 1.0), (2, 1, 1.0)]));
        assert!(d.set_files_tree(false));
        assert_eq!(d.file_piece_runs(1, 2), Some(vec![(0, 2, 1.0)]));
        // asked for again when the count moves, else every tenth tick
        let have = d.have.clone();
        assert!(piece_have_due(None, Some(3), 1));
        assert!(piece_have_due(have.as_ref(), None, 1));
        assert!(!piece_have_due(have.as_ref(), Some(3), 1));
        assert!(piece_have_due(have.as_ref(), Some(4), 1));
        assert!(piece_have_due(have.as_ref(), Some(3), PIECE_HAVE_REFRESH));
        let due: Vec<bool> = (0..20).map(|_| d.piece_have_due(Some(3))).collect();
        assert_eq!(due.iter().filter(|&&b| b).count(), 2, "{due:?}");
        // the bar's column does not sort
        assert_eq!(d.toggle_file_sort(FILE_PIECE_BAR_COLUMN), None);
        assert_eq!(d.toggle_file_sort(1), Some((1, false)));
        assert_eq!(d.toggle_file_sort(FILE_PIECE_BAR_COLUMN), Some((1, false)));
    }

    fn file(path: &str, pad_file: bool) -> FileEntry {
        FileEntry {
            path: path.into(),
            size: 1,
            offset: 0,
            first_piece: 0,
            last_piece: 0,
            pad_file,
            priority: DownloadPriority::NORMAL,
        }
    }

    #[test]
    fn the_file_filter_matches_every_word_in_the_path() {
        let files: Arc<[FileEntry]> = Arc::from(vec![
            file("Show/Season 1/Show.S01E03.mkv", false),
            file("Show/.pad/0", true),
            file("Show/Subs/S01E03.ENG.srt", false),
            file("Show/Season 1/Show.S01E04.mkv", false),
            file("Show/Ünïcode Ä.txt", false),
        ]);
        let rows = |text: &str| {
            let mut f = FileFilter::default();
            f.set_text(text);
            f.rows(&files)
        };
        let none: [u32; 0] = [];
        assert_eq!(rows(""), [0, 2, 3, 4], "no filter: every file but the padding");
        assert_eq!(rows("   "), [0, 2, 3, 4]);
        assert_eq!(rows("s01e03"), [0, 2], "ignores case");
        assert_eq!(rows("subs/"), [2], "folders count");
        assert_eq!(rows("show mkv  e04"), [3], "every word must match, in any order");
        assert_eq!(rows("ä"), [4], "non-ASCII ignores case too");
        assert_eq!(rows("pad"), none, "padding never shows");
        assert_eq!(rows("nothing"), none);
        let mut f = FileFilter::default();
        assert!(!f.is_on() && !f.set_text(" "), "spaces are no filter");
        assert!(f.set_text("Show") && f.is_on() && f.text() == "Show");
        assert!(!f.set_text("show "), "the same words: nothing to rebuild");
    }

    #[test]
    fn the_files_tab_maps_rows_through_the_filter() {
        let files: Arc<[FileEntry]> =
            Arc::from(vec![file("a/one.mkv", false), file("pad", true), file("b/two.mkv", false)]);
        let mut d = Detail::default();
        d.set_files_tree(false);
        assert!(d.set_file_filter("TWO"), "a filter before any file list");
        d.set_files(files.clone());
        assert_eq!((d.rows(Tab::Files), d.file_index(0)), (1, Some(2)));
        assert_eq!(d.cell(Tab::Files, 0, 0), "b/two.mkv");
        assert_eq!(d.file_filter_count(), "Files: 1 of 2");
        assert_eq!(d.all_files(), [0, 2], "Prioritize by File Order takes them all");
        // the text stays with another torrent and applies to its files
        d.select(Some(TorrentId::from_raw(7)));
        assert_eq!((d.rows(Tab::Files), d.file_filter.text()), (0, "TWO"));
        d.set_files(files);
        assert_eq!(d.file_index(0), Some(2));
        assert!(d.set_file_filter(""));
        assert_eq!((d.rows(Tab::Files), d.file_index(1)), (2, Some(2)));
        assert_eq!(d.file_filter_count(), "", "no count without a filter");
        assert!(!d.set_file_filter(""));
    }

    fn entry(path: &str, size: u64, prio: u8, pad_file: bool) -> FileEntry {
        FileEntry {
            path: path.into(),
            size,
            offset: 0,
            first_piece: 0,
            last_piece: 0,
            pad_file,
            priority: DownloadPriority(prio),
        }
    }

    /// Show/Season 1/{e01,e02}.mkv, Show/Subs/e01.srt, a pad file, Show/info.nfo.
    fn show() -> Arc<[FileEntry]> {
        Arc::from(vec![
            entry("Show/Season 1/e01.mkv", 1000, 4, false),
            entry("Show/Season 1/e02.mkv", 3000, 7, false),
            entry("Show/.pad/12", 12, 0, true),
            entry("Show/Subs/e01.srt", 10, 0, false),
            entry("Show/info.nfo", 5, 2, false),
        ])
    }

    fn names(d: &Detail) -> Vec<String> {
        (0..d.rows(Tab::Files)).map(|r| d.cell(Tab::Files, r, 0)).collect()
    }

    #[test]
    fn the_files_tab_shows_a_folder_tree_by_default() {
        let mut d = Detail::default();
        assert!(d.files_tree());
        d.set_files(show());
        // the torrent's folder is left out, as in the Add dialog
        assert_eq!(names(&d), ["Season 1", "e01.mkv", "e02.mkv", "Subs", "e01.srt", "info.nfo"]);
        let season = d.file_tree_row(0).unwrap();
        assert_eq!((season.folder, season.depth), (Some(true), 0));
        assert_eq!(d.file_tree_row(1).unwrap().depth, 1);
        assert_eq!(d.cell(Tab::Files, 0, 1), fmt::size(4000));
        assert_eq!(d.cell(Tab::Files, 0, 2), "", "no progress yet");
        assert_eq!(d.cell(Tab::Files, 0, 4), "", "no piece columns for folders");
        assert_eq!(d.cell(Tab::Files, 0, 6), "Mixed", "Normal and High");
        assert_eq!(d.cell(Tab::Files, 3, 6), "Don't Download");
        assert_eq!(d.cell(Tab::Files, 5, 6), "Low");
        assert_eq!(d.cell(Tab::Files, 1, 4), "1", "files keep their columns");
        assert_eq!((d.file_index(0), d.file_index(2), d.file_index(5)), (None, Some(1), Some(4)));

        d.set_file_done(vec![500, 3000, 0, 10, 0]);
        assert_eq!(d.file_done(), [500, 3000, 0, 10, 0]);
        assert_eq!(d.cell(Tab::Files, 0, 2), fmt::size(3500));
        assert_eq!(d.cell(Tab::Files, 0, 3), "87.5 %");
        assert_eq!(d.cell(Tab::Files, 1, 3), "50.0 %");

        // actions on a folder take its files
        assert_eq!(d.file_indexes(&[0]), [0, 1]);
        assert_eq!(d.file_indexes(&[5, 0, 1]), [0, 1, 4], "ascending, once each");
        let all: Vec<usize> = (0..d.rows(Tab::Files)).collect();
        assert_eq!(d.file_indexes(&all), d.all_files());
        let save = if cfg!(windows) { r"C:\dl" } else { "/dl" };
        assert_eq!(d.file_path(0, save), Some(PathBuf::from(save).join("Show").join("Season 1")));
        assert_eq!(d.file_path(4, save), Some(PathBuf::from(save).join("Show").join("Subs").join("e01.srt")));
        assert_eq!(d.file_parent_row(4), Some(3));
    }

    #[test]
    fn the_files_tab_sorts_by_its_columns() {
        let mut d = Detail::default();
        d.set_files(show());
        let torrent_order = ["Season 1", "e01.mkv", "e02.mkv", "Subs", "e01.srt", "info.nfo"];
        assert_eq!(d.file_sort(), None);
        // Size: ascending first, folders before files in each folder
        assert_eq!(d.toggle_file_sort(1), Some((1, false)));
        assert_eq!(names(&d), ["Subs", "e01.srt", "Season 1", "e01.mkv", "e02.mkv", "info.nfo"]);
        assert_eq!(d.toggle_file_sort(1), Some((1, true)));
        assert_eq!(names(&d), ["Season 1", "e02.mkv", "e01.mkv", "Subs", "e01.srt", "info.nfo"]);
        // a third click goes back to the torrent's order
        assert_eq!(d.toggle_file_sort(1), None);
        assert_eq!(names(&d), torrent_order);
        // Priority starts with the top: Mixed, High, Normal, Low, Don't Download
        assert_eq!(d.toggle_file_sort(6), Some((6, true)));
        assert_eq!(names(&d), ["Season 1", "e02.mkv", "e01.mkv", "Subs", "e01.srt", "info.nfo"]);

        // the plain list sorts its paths
        let marks = d.file_marks(&[1]);
        assert!(d.set_files_tree(false));
        assert_eq!(
            names(&d),
            ["Show/Season 1/e02.mkv", "Show/Season 1/e01.mkv", "Show/info.nfo", "Show/Subs/e01.srt"]
        );
        assert_eq!(d.file_rows_of(&marks), Vec::<usize>::new(), "tree marks do not name list rows");
        let marks = d.file_marks(&[0, 3]);
        let order = d.file_order();
        assert!(d.set_file_sort(Some((0, false))));
        assert!(!d.set_file_sort(Some((0, false))), "unchanged");
        assert!(d.file_order() > order);
        assert_eq!(
            names(&d),
            ["Show/info.nfo", "Show/Season 1/e01.mkv", "Show/Season 1/e02.mkv", "Show/Subs/e01.srt"]
        );
        assert_eq!(d.file_rows_of(&marks), [2, 3], "the same files, where they are now");
        assert_eq!(d.file_indexes(&[0, 1]), [0, 4], "actions take the files the rows show");

        // progress moves rows of a list sorted by it; the same progress again does not
        assert!(d.set_file_sort(Some((3, true))));
        d.set_file_done(vec![500, 3000, 0, 10, 0]);
        assert_eq!(
            names(&d),
            ["Show/Season 1/e02.mkv", "Show/Subs/e01.srt", "Show/Season 1/e01.mkv", "Show/info.nfo"]
        );
        let order = d.file_order();
        d.set_file_done(vec![500, 3000, 0, 10, 0]);
        assert_eq!(d.file_order(), order);
        d.set_file_done(vec![900, 3000, 0, 10, 5]);
        assert!(d.file_order() > order);
        assert_eq!(
            names(&d),
            ["Show/Season 1/e02.mkv", "Show/Subs/e01.srt", "Show/info.nfo", "Show/Season 1/e01.mkv"]
        );
        // progress that moves no row is not a new order (the views would reload every row)
        let order = d.file_order();
        d.set_file_done(vec![950, 3000, 0, 10, 5]);
        assert_eq!(d.file_order(), order, "e01 still last");
        assert!(d.set_files_tree(true));
        let order = d.file_order();
        d.set_file_done(vec![960, 3000, 0, 10, 5]);
        assert_eq!(d.file_order(), order, "nor in the tree");
        d.set_file_done(vec![960, 0, 0, 10, 5]);
        assert!(d.file_order() > order, "e02.mkv moves below e01.mkv in its folder");
        assert!(d.set_files_tree(false));
        d.set_file_done(vec![900, 3000, 0, 10, 5]);
        // a filter keeps the sort
        assert!(d.set_file_filter("mkv"));
        assert_eq!(names(&d), ["Show/Season 1/e02.mkv", "Show/Season 1/e01.mkv"]);
        assert!(d.set_file_filter(""));

        // back in the tree, by name; a new list of the same files keeps the order
        assert!(d.set_files_tree(true));
        assert!(d.set_file_sort(Some((0, true))));
        assert_eq!(names(&d), ["Subs", "e01.srt", "Season 1", "e02.mkv", "e01.mkv", "info.nfo"]);
        let marks = d.file_marks(&[3]);
        d.set_files(show());
        assert_eq!(names(&d), ["Subs", "e01.srt", "Season 1", "e02.mkv", "e01.mkv", "info.nfo"]);
        assert!(d.set_file_sort(None));
        assert_eq!(names(&d), torrent_order);
        assert_eq!(d.file_rows_of(&marks), [2], "e02.mkv");

        // a rename builds the tree anew, whose node ids may name other files: marks of the
        // old tree name nothing
        let marks = d.file_marks(&[2]);
        let mut renamed = show().to_vec();
        renamed[3].path = "Show/Extras/e01.srt".into();
        d.set_files(Arc::from(renamed));
        assert_eq!(d.file_rows_of(&marks), Vec::<usize>::new());
        assert_eq!(d.file_rows_of(&d.file_marks(&[2])), [2], "marks of the new tree do");
        // a piece range read from a remote daemon cannot underflow the Pieces column's sort
        let mut odd = show().to_vec();
        odd[0].last_piece = 0;
        odd[0].first_piece = 3;
        d.set_files(Arc::from(odd));
        assert!(d.set_file_sort(Some((4, false))));
        assert!(d.set_files_tree(false));
    }

    #[test]
    fn the_files_column_order_preference() {
        // nothing saved, or nothing usable: the table's order
        assert_eq!(column_order(None, 7), (0..7).collect::<Vec<_>>());
        assert_eq!(column_order(Some("x,,9"), 3), vec![0, 1, 2]);
        // a dragged order; doubles and unknown columns are left out, the rest come after
        assert_eq!(column_order(Some("6,0,6,99,2"), 7), vec![6, 0, 2, 1, 3, 4, 5]);
        // saved with the piece bars on, shown with them off: the bars' column is skipped
        assert_eq!(column_order(Some("0,7,6,1"), 7), vec![0, 6, 1, 2, 3, 4, 5]);
        // the bars turned on after an order saved without them: their column comes last
        assert_eq!(column_order(Some("6,0"), 8), vec![6, 0, 1, 2, 3, 4, 5, 7]);
        // the table's own order removes the key
        assert_eq!(column_order_pref(&[0, 1, 2], None), None);
        assert_eq!(column_order_pref(&[1, 0, 2], Some("0,1,2")).as_deref(), Some("1,0,2"));
        // a column not shown now keeps its place after the one it followed
        assert_eq!(
            column_order_pref(&[6, 0, 1, 2, 3, 4, 5], Some("0,7,6,1")).as_deref(),
            Some("6,0,7,1,2,3,4,5")
        );
        // and the round trip gives the shown order back
        let kept = column_order_pref(&[6, 0, 1, 2, 3, 4, 5], Some("0,7,6,1"));
        assert_eq!(column_order(kept.as_deref(), 7), vec![6, 0, 1, 2, 3, 4, 5]);
        assert_eq!(column_order(kept.as_deref(), 8), vec![6, 0, 7, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn the_files_sort_preference() {
        assert_eq!(file_sort_pref(Some((3, true))).as_deref(), Some("3:desc"));
        assert_eq!(file_sort_pref(None), None);
        assert_eq!(file_sort_from_pref("3:desc"), Some((3, true)));
        assert_eq!(file_sort_from_pref("0:asc"), Some((0, false)));
        assert_eq!(file_sort_from_pref("1"), Some((1, false)));
        assert_eq!(file_sort_from_pref("7:asc"), None, "no such column");
        assert_eq!(file_sort_from_pref("name"), None);
    }

    /// 100,000 files in one folder sort by name in the tree and in the plain list; run with
    /// `--release --ignored` to see the times.
    #[test]
    #[ignore]
    fn sorting_a_hundred_thousand_files() {
        let files: Vec<FileEntry> = (0..100_000u64)
            .map(|i| {
                entry(&format!("Big/Part {}/file {:06} name.bin", i % 7, (i * 7919) % 100_000), i, 4, false)
            })
            .collect();
        let mut d = Detail::default();
        let t = std::time::Instant::now();
        d.set_files(Arc::from(files));
        let built = t.elapsed();
        for (col, desc) in [(0, false), (0, true), (1, true), (3, true), (6, true)] {
            let t = std::time::Instant::now();
            d.set_file_sort(Some((col, desc)));
            eprintln!("tree, column {col} desc {desc}: {:?} (built in {built:?})", t.elapsed());
        }
        d.set_files_tree(false);
        for (col, desc) in [(0, false), (0, true), (1, true)] {
            let t = std::time::Instant::now();
            d.set_file_sort(Some((col, desc)));
            eprintln!("list, column {col} desc {desc}: {:?}", t.elapsed());
        }
    }

    #[test]
    fn the_tree_keeps_collapsed_folders_when_priorities_change() {
        let mut d = Detail::default();
        d.set_files(show());
        assert!(d.set_file_folder_expanded(0, Some(false)));
        assert_eq!(names(&d), ["Season 1", "Subs", "e01.srt", "info.nfo"]);
        // the engine reads the list back after Normal on the folder: same files, new priorities
        let mut again = show().to_vec();
        again[1].priority = DownloadPriority::NORMAL;
        d.set_files(again.clone().into());
        assert_eq!(names(&d), ["Season 1", "Subs", "e01.srt", "info.nfo"], "still collapsed");
        assert_eq!(d.cell(Tab::Files, 0, 6), "Normal");
        // levels that read alike are not mixed (Prioritize by File Order gives 7, 6, 5)
        again[0].priority = DownloadPriority(7);
        again[1].priority = DownloadPriority(6);
        d.set_files(again.clone().into());
        assert_eq!(d.cell(Tab::Files, 0, 6), "High");
        // a renamed file (Relocate) is another list: the tree starts again, all open
        again[3].path = "Show/Subs/e01.eng.srt".into();
        d.set_files(again.into());
        assert_eq!(names(&d)[..3], ["Season 1", "e01.mkv", "e02.mkv"]);
        assert_eq!(d.cell(Tab::Files, 4, 0), "e01.eng.srt");
        // another torrent starts again
        d.set_file_folder_expanded(0, Some(false));
        d.select(Some(TorrentId::from_raw(3)));
        assert_eq!(d.rows(Tab::Files), 0);
        d.set_files(show());
        assert_eq!(d.rows(Tab::Files), 6);
    }

    #[test]
    fn the_filter_and_the_toggle_in_the_tree() {
        let mut d = Detail::default();
        d.set_files(show());
        d.set_file_folder_expanded(3, Some(false));
        assert!(d.set_file_filter("e01"));
        assert_eq!(names(&d), ["Season 1", "e01.mkv", "Subs", "e01.srt"], "folders open while filtering");
        assert_eq!(d.file_filter_count(), "Files: 2 of 4");
        assert_eq!(d.file_indexes(&[0]), [0], "a folder stands for its shown files");
        // the torrent's folder is part of every path, as in the plain list
        d.set_file_filter("show nfo");
        assert_eq!(names(&d), ["info.nfo"]);
        d.set_file_filter("");
        assert_eq!(names(&d), ["Season 1", "e01.mkv", "e02.mkv", "Subs", "info.nfo"], "Subs stays collapsed");

        // the plain list of 2.2.1
        assert!(d.set_files_tree(false) && !d.set_files_tree(false));
        assert!(!d.files_tree() && d.file_tree_row(0).is_none());
        assert_eq!(
            names(&d),
            ["Show/Season 1/e01.mkv", "Show/Season 1/e02.mkv", "Show/Subs/e01.srt", "Show/info.nfo"]
        );
        assert_eq!(d.file_indexes(&[3, 0, 0]), [0, 4]);
        // the list comes back with the filter, the progress and every folder open
        d.set_file_done(vec![1000, 0, 0, 0, 0]);
        d.set_file_filter("mkv");
        assert!(d.set_files_tree(true));
        assert_eq!(names(&d), ["Season 1", "e01.mkv", "e02.mkv"]);
        assert_eq!(d.cell(Tab::Files, 1, 3), "100.0 %");
        // no tree is built in the plain list
        d.set_files_tree(false);
        d.set_files(show());
        assert!(d.file_tree().is_none());
    }

    #[test]
    fn single_file_and_flat_torrents_in_the_tree() {
        let mut d = Detail::default();
        d.set_files(Arc::from(vec![entry("ubuntu.iso", 7, 4, false)]));
        assert_eq!(names(&d), ["ubuntu.iso"]);
        let save = if cfg!(windows) { r"C:\dl" } else { "/dl" };
        assert_eq!(d.file_path(0, save), Some(PathBuf::from(save).join("ubuntu.iso")));
        // files under different top folders keep them all
        d.select(Some(TorrentId::from_raw(1)));
        d.set_files(Arc::from(vec![entry("a/x", 1, 4, false), entry("b/y", 1, 4, false)]));
        assert_eq!(names(&d), ["a", "x", "b", "y"]);
        assert_eq!(d.file_path(3, save), Some(PathBuf::from(save).join("b").join("y")));
    }

    /// Open stays inside the save path whatever the torrent's file paths are.
    #[test]
    fn the_on_disk_path_finds_an_incomplete_files_suffix() {
        let dir = std::env::temp_dir().join(format!("rp-on-disk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("folder")).unwrap();
        let file = dir.join("film.mkv");
        assert_eq!(on_disk_path(&file), file, "nothing there: the name itself");
        std::fs::write(dir.join("film.mkv.!qB"), b"q").unwrap();
        assert_eq!(on_disk_path(&file), dir.join("film.mkv.!qB"));
        std::fs::write(dir.join("film.mkv.!ut"), b"u").unwrap();
        assert_eq!(on_disk_path(&file), dir.join("film.mkv.!ut"), ".!ut before .!qB");
        std::fs::write(&file, b"f").unwrap();
        assert_eq!(on_disk_path(&file), file, "the plain name first");
        assert_eq!(on_disk_path(&dir.join("folder")), dir.join("folder"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn file_paths_stay_in_the_save_path() {
        let save = if cfg!(windows) { r"C:\Downloads" } else { "/downloads" };
        let p = file_path(save, "Show/Season 1/e01.mkv").unwrap();
        assert_eq!(p, PathBuf::from(save).join("Show").join("Season 1").join("e01.mkv"));
        for bad in ["", "..", "a/../b", "a//b", "/x", "a/", "./a", r"\\host\share\x", r"C:\x", "C:x", r"a\b"]
        {
            // a backslash and a colon are plain name characters off Windows
            if cfg!(windows) || !bad.contains(['\\', ':']) {
                assert_eq!(file_path(save, bad), None, "{bad}");
            }
        }
        assert_eq!(file_path("relative", "a"), None);

        let mut d = Detail::default();
        let entry = |path: &str, pad_file| FileEntry {
            path: path.into(),
            size: 1,
            offset: 0,
            first_piece: 0,
            last_piece: 0,
            pad_file,
            priority: DownloadPriority::NORMAL,
        };
        d.set_files(vec![entry("T/.pad/1", true), entry("T/a.txt", false)].into());
        assert_eq!(d.file_path(0, save), Some(PathBuf::from(save).join("T").join("a.txt")));
        assert_eq!(d.file_path(1, save), None);
    }

    #[test]
    fn the_pieces_rows_follow_the_selected_torrent() {
        let mut d = Detail::default();
        d.select(Some(TorrentId::from_raw(1)));
        d.partial = vec![PartialPiece {
            piece: 12,
            size: 32 * 1024,
            blocks: vec![BlockState::Finished, BlockState::Requested(1)],
        }];
        let mut have = Bitfield::new(20, false);
        have.set(3, true);
        d.have = Some(have);
        d.availability = vec![7; 20];
        assert_eq!(d.rows(Tab::Pieces), 1);
        assert!(!Tab::Pieces.is_list(), "a drawn tab holding its own list");
        let cells: Vec<String> = (0..5).map(|c| d.cell(Tab::Pieces, 0, c)).collect();
        assert_eq!(cells, ["12", "32.0 kB", "2", "", "1"]);
        assert_eq!(d.piece_shade(3), PieceShade::Have);
        assert_eq!(d.piece_shade(12), PieceShade::Downloading);
        assert_eq!(d.piece_shade(0), PieceShade::Available(4));
        assert_eq!(d.pieces_summary(), tr!(PiecesSummaryDownloading, count = 20, done = 1, downloading = 1));
        d.select(Some(TorrentId::from_raw(2)));
        assert_eq!(d.rows(Tab::Pieces), 0);
        assert_eq!(d.pieces_summary(), "");
    }

    #[test]
    fn tabs_log_and_speed_scale() {
        for t in Tab::ALL {
            assert_eq!(Tab::from_key(t.key()), Some(t));
            assert_eq!(Tab::ALL[t.index()], t);
        }
        assert_eq!(Tab::from_key("nope"), None);
        let mut d = Detail::default();
        for i in 0..LOG_LINES + 5 {
            d.push_log(i.to_string());
        }
        assert_eq!(d.rows(Tab::Logger), LOG_LINES);
        assert_eq!(d.cell(Tab::Logger, 0, 0), "5");
        assert_eq!(speed_scale(&d.speed), 10 * 1024);
        d.push_speed(30 * 1024, 1);
        assert_eq!(speed_scale(&d.speed), 50 * 1024);
        d.push_speed(0, 101 * 1024);
        assert_eq!(speed_scale(&d.speed), 200 * 1024);
        assert_eq!(limit(0), "∞");
    }
}
