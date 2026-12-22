//! SF Symbols names for the toolbar, the menus (macOS 26 and later only, where the system's own
//! menus carry symbols), the detail tabs and the Preferences pages (D61). Only names from the SF
//! Symbols 2 set, which macOS 11 has (convention 5); `images::symbol` falls back to the D27 PNGs
//! when one is missing all the same.
//!
//! Pure Rust, compiled and tested on every system.

use rookparcel_frontend::detail::Tab;
use rookparcel_frontend::lang::S;

use crate::commands::Command;

/// The symbol of a command's toolbar item or menu item.
pub fn command(cmd: Command) -> Option<&'static str> {
    use Command::*;
    Some(match cmd {
        AddTorrent => "plus",
        AddUrl => "link",
        CreateTorrent => "square.and.pencil",
        Remove => "xmark",
        RemoveAndDelete => "trash",
        Start | ForceStart | StartAll => "play.fill",
        Pause => "pause.fill",
        Stop | StopAll => "stop.fill",
        QueueUp => "arrow.up",
        QueueDown => "arrow.down",
        QueueTop => "arrow.up.to.line",
        QueueBottom => "arrow.down.to.line",
        Rss => "dot.radiowaves.up.forward",
        Preferences => "gearshape",
        OpenFolder | ProfileFolder => "folder",
        Recheck => "arrow.clockwise",
        UpdateTracker => "antenna.radiowaves.left.and.right",
        Properties => "info.circle",
        SetLocation => "folder.badge.gearshape",
        NewLabel => "tag",
        RemoveLabel => "tag.slash",
        Find => "magnifyingglass",
        Website => "globe",
        Notices => "doc.text",
        Donate => "heart",
        Statistics => "chart.bar",
        CheckUpdates => "arrow.down.circle",
        ImportQbt | ImportUt | ImportBackup => "square.and.arrow.down",
        ExportBackup => "square.and.arrow.up",
        ConnectRemote => "network",
        NewProfile => "person.badge.plus",
        About => "info.circle",
        SetupGuide => "wand.and.stars",
        Lock => "lock",
        WhatsNew => "sparkles",
        WhySuspicious => "exclamationmark.triangle",
        CopyMagnet => "doc.on.doc",
        ExportTorrent => "square.and.arrow.up",
        NewTag | SidebarNewTag => "tag",
        ClearTags | DeleteTag => "tag.slash",
        ToggleToolbar => "rectangle.topthird.inset.fill",
        ToggleSidebar => "sidebar.left",
        ToggleStatusBar | ToggleDetails => "rectangle.bottomthird.inset.fill",
        ToggleWindow => "macwindow",
        LimitCustom | ManageSources => "slider.horizontal.3",
        FileOpen => "doc",
        FileOpenFolder => "folder",
        FileByOrder => "list.number",
        FilePriority(i) => priority(i.into()),
        FileRelocate => "folder.badge.plus",
        FeedAdd => "plus",
        FeedEdit => "pencil",
        FeedToggle => "power",
        FeedUpdate => "arrow.clockwise",
        FeedDelete => "trash",
        FeedRss => "dot.radiowaves.up.forward",
        FeedDownload | UpdateNotice => "arrow.down.circle",
        NetworkStatus => "network",
        BarDownLimit => "arrow.down",
        BarUpLimit => "arrow.up",
        GeoipLink => "globe",
        // AppKit's bare Quit, a disabled explanatory row, and choices with check marks.
        Quit | LimitNote | Profile(_) | Label(_) | Tag(_) | AutoShutdown(_) | WhenDone(_)
        | InitialSeeding | Sequential | FirstLast | DownLimit(_) | UpLimit(_) | GlobalDownLimit(_)
        | GlobalUpLimit(_) | SearchNames | SearchSource(_) | SearchAllSources | FilesTree
        | FilesPieceBars | ResolveCountries | PeersPortColumn | PeersDlColumn => return None,
        // Non-menu controls. The Add dialog supplies its own symbols for local actions.
        Dialog(_) | Pref(_) | Search | FileFilter | SpeedGraph | StatusItem | QuitNow | CancelShutdown => {
            return None;
        }
    })
}

/// In frontend::detail::PRIORITIES order, shared with the Add dialog.
pub fn priority(i: usize) -> &'static str {
    match i {
        0 => "arrow.up",
        1 => "equal",
        2 => "arrow.down",
        _ => "nosign",
    }
}

/// A detail tab's symbol.
pub fn tab(t: Tab) -> &'static str {
    match t {
        Tab::General => "info.circle",
        Tab::Trackers => "antenna.radiowaves.left.and.right",
        Tab::Peers => "person.2",
        Tab::Pieces => "square.grid.3x3",
        Tab::Files => "doc.on.doc",
        Tab::Speed => "speedometer",
        Tab::Logger => "list.bullet.rectangle",
    }
}

/// A Preferences page's symbol, by its title.
pub fn page(title: S) -> &'static str {
    match title {
        S::PageGeneral => "gearshape",
        S::PageUi => "paintbrush",
        S::PageDirectories => "folder",
        S::PageConnection => "network",
        S::PageBandwidth => "speedometer",
        S::PageBitTorrent => "arrow.up.arrow.down",
        S::PageQueueing => "list.number",
        S::PageScheduler => "calendar",
        S::PageWebUi => "globe",
        // D80
        S::PageGaming => "gamecontroller",
        S::PageAdvanced => "slider.horizontal.3",
        S::PageDiskCache => "internaldrive",
        S::PageTrackers => "antenna.radiowaves.left.and.right",
        S::PageRunProgram => "terminal",
        // D71: Advanced > UI Lock
        S::PageUiLock => "lock",
        _ => "gearshape.2",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names are SF Symbols 2's: a typo would only show at run time, as the PNG fallback.
    #[test]
    fn names_look_like_symbols() {
        let names = crate::commands::ALL
            .iter()
            .filter_map(|&c| command(c))
            .chain(Tab::ALL.iter().map(|&t| tab(t)))
            .chain([
                page(S::PageGeneral),
                page(S::PageGaming),
                page(S::PageAdvanced),
                page(S::PageTrackers),
                page(S::PageRunProgram),
                page(S::PageUiLock),
            ]);
        for n in names {
            assert!(
                !n.is_empty() && n.chars().all(|c| c.is_ascii_lowercase() || c == '.' || c.is_ascii_digit()),
                "{n}"
            );
        }
    }
}
