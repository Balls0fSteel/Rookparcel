//! Which columns the detail tabs' tables show and in what order (issue #24): the Trackers,
//! Peers, Pieces and Files tabs. Every GUI offers the same two things on a table's header: a
//! right-click menu that ticks each column on or off, and dragging a header into another place.
//! This module is what they share: the preferences that keep both, and the list of columns a
//! view builds from them. A column of the model keeps its index whatever is shown ([`Tab::columns`],
//! the sorts, [`Detail::cell`]); a view that builds only the shown columns maps its own column
//! numbers through [`Detail::shown_columns`].

use super::*;

/// The tabs whose tables have a column menu and a column order.
pub fn configurable(tab: Tab) -> bool {
    matches!(tab, Tab::Trackers | Tab::Peers | Tab::Pieces | Tab::Files)
}

/// The preference that keeps the columns a tab hides (`"2,5"`: the model's column indexes), or
/// `None` for a tab without a column menu. The Peers tab's Port and Peer dl. columns and the
/// Files tab's piece bars have their own switches ([`PEERS_PORT_KEY`], [`PEERS_DL_KEY`],
/// [`FILES_PIECE_BARS_KEY`]) and are not in this list.
pub fn hidden_key(tab: Tab) -> Option<&'static str> {
    Some(match tab {
        Tab::Trackers => "ui.cols_hidden.trackers",
        Tab::Peers => "ui.cols_hidden.peers",
        Tab::Pieces => "ui.cols_hidden.pieces",
        Tab::Files => "ui.cols_hidden.files",
        _ => return None,
    })
}

/// The preference that keeps the order a tab's columns were dragged into ([`column_order_pref`]'s
/// format: model column indexes, left to right); the Files tab's is [`FILES_ORDER_KEY`].
pub fn order_key(tab: Tab) -> Option<&'static str> {
    Some(match tab {
        Tab::Trackers => "ui.cols_order.trackers",
        Tab::Peers => "ui.cols_order.peers",
        Tab::Pieces => "ui.cols_order.pieces",
        Tab::Files => FILES_ORDER_KEY,
        _ => return None,
    })
}

/// The columns a tab's model has, with the Files tab's piece bars' column when `piece_bars`.
pub fn column_defs(tab: Tab, piece_bars: bool) -> &'static [ColumnDef] {
    if tab == Tab::Files { file_columns(piece_bars) } else { tab.columns() }
}

/// A column that always stays: the first one (name, address, piece), which a row is named by.
pub fn column_is_required(tab: Tab, col: usize) -> bool {
    col == 0 && configurable(tab)
}

/// The columns a tab shows when nothing was changed, left to right: the Peers tab has its Port
/// column after the IP column and Peer dl. last (issues #17, #18), the others their model's order.
pub fn default_column_order(tab: Tab, piece_bars: bool) -> Vec<usize> {
    let n = column_defs(tab, piece_bars).len();
    if tab == Tab::Peers { peer_columns_shown(true, true) } else { (0..n).collect() }
}

/// A saved column order as the tab shows it: all `n` columns of the model, left to right
/// ([`column_order`] of the saved order, the default's order where none is saved).
pub fn full_column_order(tab: Tab, piece_bars: bool, saved: Option<&str>) -> Vec<usize> {
    let n = column_defs(tab, piece_bars).len();
    if saved_order(saved).is_empty() {
        return default_column_order(tab, piece_bars);
    }
    column_order(saved, n)
}

/// The value to keep as a tab's order after its shown columns were dragged into `shown`: the
/// columns that are not shown now keep their place ([`column_order_pref`]); `None` (remove the
/// key) for the tab's default order.
pub fn column_order_pref_of(tab: Tab, shown: &[usize], saved: Option<&str>) -> Option<String> {
    let n = column_defs(tab, true).len();
    let base = full_column_order(tab, true, saved);
    let mut out = shown.to_vec();
    for (pos, &c) in base.iter().enumerate() {
        if out.contains(&c) || c >= n {
            continue;
        }
        let at = base[..pos].iter().rev().find_map(|p| out.iter().position(|x| x == p)).map_or(0, |i| i + 1);
        out.insert(at, c);
    }
    let default = default_column_order(tab, true);
    if out == default {
        return None;
    }
    Some(out.iter().map(usize::to_string).collect::<Vec<_>>().join(","))
}

/// The hidden-columns bit mask from a saved list; the required column and indexes past the
/// tab's columns are dropped.
pub fn hidden_mask_from_pref(tab: Tab, saved: Option<&str>) -> u64 {
    saved_order(saved)
        .into_iter()
        .filter(|&c| c < column_defs(tab, true).len())
        .filter(|&c| !column_is_required(tab, c) && Detail::column_uses_own_pref(tab, c).is_none())
        .fold(0, |m, c| m | 1u64 << c)
}

impl Detail {
    /// Whether the tab shows model column `col`. The Port and Peer dl. columns and the piece
    /// bars follow their own switches.
    pub fn column_shown(&self, tab: Tab, col: usize) -> bool {
        if col >= column_defs(tab, true).len() {
            return false;
        }
        match tab {
            Tab::Peers if col == PEER_PORT_COLUMN => self.peer_port_column(),
            Tab::Peers if col == PEER_DL_COLUMN => self.peer_dl_column(),
            Tab::Files if col == FILE_PIECE_BAR_COLUMN => self.piece_bars,
            _ => !self.mask_bit(tab, col),
        }
    }

    fn mask_bit(&self, tab: Tab, col: usize) -> bool {
        col < 64 && self.hidden[tab.index()] >> col & 1 == 1
    }

    /// Sets the columns a tab hides from its saved list ([`hidden_key`]); true when it changed.
    pub fn set_hidden_pref(&mut self, tab: Tab, saved: Option<&str>) -> bool {
        let mask = hidden_mask_from_pref(tab, saved);
        if self.hidden[tab.index()] == mask {
            return false;
        }
        self.hidden[tab.index()] = mask;
        self.drop_hidden_sort(tab);
        true
    }

    /// The value to keep under [`hidden_key`]: the hidden columns' indexes, `None` for none.
    pub fn hidden_pref(&self, tab: Tab) -> Option<String> {
        let mask = self.hidden[tab.index()];
        if mask == 0 {
            return None;
        }
        let cols: Vec<String> = (0..64).filter(|c| mask >> c & 1 == 1).map(|c| c.to_string()).collect();
        Some(cols.join(","))
    }

    /// Shows or hides a column of the tab's table; true when it changed. The first column
    /// stays. The Peers tab's Port and Peer dl. columns and the Files tab's piece bars go
    /// through their own switches ([`Detail::set_peer_port_column`] and the others, whose
    /// preferences the caller keeps; [`Detail::column_uses_own_pref`]). A sort by a column that
    /// goes returns to the rows' own order; the caller keeps [`Detail::sort_of`] again.
    pub fn set_column_shown(&mut self, tab: Tab, col: usize, on: bool) -> bool {
        if !configurable(tab) || col >= column_defs(tab, true).len() || column_is_required(tab, col) {
            return false;
        }
        match (tab, col) {
            (Tab::Peers, PEER_PORT_COLUMN) => return self.set_peer_port_column(on),
            (Tab::Peers, PEER_DL_COLUMN) => return self.set_peer_dl_column(on),
            (Tab::Files, FILE_PIECE_BAR_COLUMN) => return self.set_piece_bars(on),
            _ => {}
        }
        if self.column_shown(tab, col) == on {
            return false;
        }
        self.hidden[tab.index()] ^= 1u64 << col;
        self.drop_hidden_sort(tab);
        true
    }

    /// The preference that keeps a column's switch when it has its own, and its key
    /// (`PEERS_PORT_KEY` and the others), else [`hidden_key`]'s list.
    pub fn column_uses_own_pref(tab: Tab, col: usize) -> Option<&'static str> {
        match (tab, col) {
            (Tab::Peers, PEER_PORT_COLUMN) => Some(PEERS_PORT_KEY),
            (Tab::Peers, PEER_DL_COLUMN) => Some(PEERS_DL_KEY),
            (Tab::Files, FILE_PIECE_BAR_COLUMN) => Some(FILES_PIECE_BARS_KEY),
            _ => None,
        }
    }

    fn drop_hidden_sort(&mut self, tab: Tab) {
        if let Some((col, _)) = self.sort_of(tab) {
            if !self.column_shown(tab, col) {
                self.set_sort_of(tab, None);
            }
        }
    }

    /// The tab's shown columns by model index, in index order: what a view that builds only
    /// the columns it shows has, its column `i` being `shown_columns(tab)[i]`.
    pub fn shown_columns(&self, tab: Tab) -> Vec<usize> {
        (0..column_defs(tab, true).len()).filter(|&c| self.column_shown(tab, c)).collect()
    }

    /// The shown columns left to right as `saved` (the tab's [`order_key`] value) orders them.
    pub fn shown_in_order(&self, tab: Tab, saved: Option<&str>) -> Vec<usize> {
        full_column_order(tab, true, saved).into_iter().filter(|&c| self.column_shown(tab, c)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_column_goes_and_comes_back_with_its_sort_and_keeps() {
        let mut d = Detail::default();
        assert_eq!(d.shown_columns(Tab::Trackers), [0, 1, 2, 3, 4, 5]);
        assert!(!d.set_column_shown(Tab::Trackers, 0, false), "the first column stays");
        assert!(d.set_sort_of(Tab::Trackers, Some((3, true))));
        assert!(d.set_column_shown(Tab::Trackers, 3, false));
        assert_eq!(d.shown_columns(Tab::Trackers), [0, 1, 2, 4, 5]);
        assert_eq!(d.sort_of(Tab::Trackers), None, "no sort by a hidden column");
        assert!(!d.set_sort_of(Tab::Trackers, Some((3, false))));
        assert_eq!(d.hidden_pref(Tab::Trackers).as_deref(), Some("3"));
        assert!(!d.set_column_shown(Tab::Trackers, 3, false), "no change");
        assert!(d.set_column_shown(Tab::Trackers, 3, true));
        assert_eq!(d.hidden_pref(Tab::Trackers), None);

        // read back at the next start; the first column and a stray index do not count
        assert!(d.set_hidden_pref(Tab::Pieces, Some("0,2,99,x")));
        assert_eq!(d.shown_columns(Tab::Pieces), [0, 1, 3, 4]);
        assert_eq!(d.hidden_pref(Tab::Pieces).as_deref(), Some("2"));
        assert!(!d.set_hidden_pref(Tab::Pieces, Some("2")));
        // a column with a switch of its own is never in the list: an edited file cannot make
        // the list and the switch disagree
        assert!(!d.set_hidden_pref(Tab::Peers, Some("9,10")));
        assert!(d.column_shown(Tab::Peers, PEER_PORT_COLUMN));
        assert_eq!(d.hidden_pref(Tab::Peers), None);
    }

    #[test]
    fn the_peers_and_files_switches_are_the_same_columns_in_the_menu() {
        let mut d = Detail::default();
        assert_eq!(d.shown_columns(Tab::Peers).len(), 11);
        assert!(d.set_column_shown(Tab::Peers, PEER_PORT_COLUMN, false));
        assert!(!d.peer_port_column());
        assert_eq!(d.hidden_pref(Tab::Peers), None, "its own preference keeps it");
        assert_eq!(Detail::column_uses_own_pref(Tab::Peers, PEER_PORT_COLUMN), Some(PEERS_PORT_KEY));
        assert!(d.set_column_shown(Tab::Peers, PEER_DL_COLUMN, false));
        assert_eq!(d.shown_columns(Tab::Peers), [0, 1, 2, 3, 4, 5, 6, 7, 8]);
        assert!(d.set_column_shown(Tab::Peers, 4, false));
        assert_eq!(d.shown_columns(Tab::Peers), [0, 1, 2, 3, 5, 6, 7, 8]);

        assert_eq!(d.shown_columns(Tab::Files), [0, 1, 2, 3, 4, 5, 6]);
        assert!(d.set_column_shown(Tab::Files, FILE_PIECE_BAR_COLUMN, true));
        assert!(d.piece_bars());
        assert_eq!(d.shown_columns(Tab::Files).len(), 8);
        assert!(!d.set_column_shown(Tab::General, 1, false));
    }

    #[test]
    fn dragged_orders_keep_the_hidden_columns_places() {
        let d = Detail::default();
        // the default: the Port column after the IP column, Peer dl. last
        assert_eq!(d.shown_in_order(Tab::Peers, None), [0, 9, 1, 2, 3, 4, 5, 6, 7, 8, 10]);
        assert_eq!(column_order_pref_of(Tab::Peers, &[0, 9, 1, 2, 3, 4, 5, 6, 7, 8, 10], None), None);
        assert_eq!(column_order_pref_of(Tab::Trackers, &[0, 1, 2, 3, 4, 5], None), None);
        let v = column_order_pref_of(Tab::Trackers, &[0, 2, 1, 3, 4, 5], None);
        assert_eq!(v.as_deref(), Some("0,2,1,3,4,5"));
        assert_eq!(d.shown_in_order(Tab::Trackers, v.as_deref()), [0, 2, 1, 3, 4, 5]);
        // column 3 hidden meanwhile: it keeps its place after the column it followed
        let mut h = Detail::default();
        h.set_column_shown(Tab::Trackers, 3, false);
        assert_eq!(h.shown_in_order(Tab::Trackers, v.as_deref()), [0, 2, 1, 4, 5]);
        let w = column_order_pref_of(Tab::Trackers, &[5, 0, 2, 1, 4], v.as_deref());
        assert_eq!(w.as_deref(), Some("5,0,2,1,3,4"));
        h.set_column_shown(Tab::Trackers, 3, true);
        assert_eq!(h.shown_in_order(Tab::Trackers, w.as_deref()), [5, 0, 2, 1, 3, 4]);
        // the Files tab's key and the old format still read
        assert_eq!(order_key(Tab::Files), Some(FILES_ORDER_KEY));
        assert_eq!(d.shown_in_order(Tab::Files, Some("6,0")), [6, 0, 1, 2, 3, 4, 5]);
        assert_eq!(hidden_key(Tab::Speed), None);
    }
}
