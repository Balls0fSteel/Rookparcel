//! The English string table: the key of every user-visible string with its English text, the
//! source of every translation. Keys are grouped by where they show; `///` lines are notes for
//! translators and go into `lang/en.lng` as comments.
//!
//! Add new strings at the end of their group. A key is never reused for a different meaning:
//! rename it, so translations of the old text drop out.

macro_rules! strings {
    ($( $(#[doc = $note:literal])* $key:ident = $text:literal; )*) => {
        /// A string's key; [`crate::tr!`] gives its text in the current language.
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
        pub enum S { $($key),* }

        impl S {
            /// Every key, in table order.
            pub const ALL: &'static [S] = &[$(S::$key),*];
        }

        pub(super) const KEYS: &[&str] = &[$(stringify!($key)),*];
        pub(super) const ENGLISH: &[&str] = &[$($text),*];
        #[cfg(test)]
        pub(super) const NOTES: &[&str] = &[$(concat!($($note, "\n"),*)),*];
    };
}

strings! {
    // ---- The torrent list's Status column

    /// {error} is the engine's error message, in English.
    StatusError = "Error: {error}";
    /// Moving the torrent's files to another folder.
    StatusMoving = "Moving";
    StatusQueuedForChecking = "Queued for checking";
    /// {percent} is like "45.3 %".
    StatusChecking = "Checking {percent}";
    StatusQueuedSeed = "Queued Seed";
    StatusQueued = "Queued";
    StatusPaused = "Paused";
    StatusFinished = "Finished";
    StatusStopped = "Stopped";
    StatusDownloadingMetadata = "Downloading metadata";
    StatusSeeding = "Seeding";
    StatusDownloading = "Downloading";
    /// [S] marks initial seeding (super-seeding); keep the [S].
    StatusSuperSeeding = "[S] Seeding";
    /// [F] marks a torrent started with Force Start, outside the queue; keep the [F]. {status}
    /// is one of the statuses above.
    StatusForced = "[F] {status}";
    /// Preferences > Connection > "Use only this network" finds no matching network adapter
    /// (the VPN is down): the torrent resumes by itself when it comes back.
    StatusWaitingNetwork = "Waiting for the network";

    // ---- The category list

    CatTorrents = "Torrents";
    CatDownloading = "Downloading";
    CatCompleted = "Completed";
    CatActive = "Active";
    CatInactive = "Inactive";

    // ---- Column titles: the torrent list and the detail tabs' tables

    ColName = "Name";
    /// The queue position column; a short symbol.
    ColQueue = "#";
    ColSize = "Size";
    ColDone = "Done";
    ColStatus = "Status";
    ColSeeds = "Seeds";
    ColPeers = "Peers";
    ColDownSpeed = "Down Speed";
    ColUpSpeed = "Up Speed";
    /// Estimated time left.
    ColEta = "ETA";
    ColUploaded = "Uploaded";
    ColDownloaded = "Downloaded";
    ColRatio = "Ratio";
    /// Availability, abbreviated.
    ColAvailability = "Avail.";
    ColLabel = "Label";
    ColAddedOn = "Added On";
    ColCompletedOn = "Completed On";
    ColTracker = "Tracker";
    ColDownLimit = "Down Limit";
    ColUpLimit = "Up Limit";
    ColRemaining = "Remaining";
    ColSeedsPeers = "Seeds/Peers";
    /// Where the torrent's files are saved.
    ColSaveAs = "Save As";
    /// Bytes thrown away (failed hash checks, duplicates).
    ColWasted = "Wasted";
    /// Trackers tab: time until the next announce.
    ColUpdateIn = "Update In";
    ColIp = "IP";
    /// Peers tab: the peer's port number, in a column of its own (issue #18).
    ColPort = "Port";
    /// Peers tab: the peer's own download speed, estimated from the pieces it tells us it got
    /// (issue #17). µTorrent's column name; keep it short.
    ColPeerDl = "Peer dl.";
    /// Peers tab: the peer's BitTorrent program.
    ColClient = "Client";
    ColFlags = "Flags";
    ColPercent = "%";
    /// Peers tab: requests queued in each direction.
    ColReqs = "Reqs";
    /// Pieces tab: the piece number.
    ColPiece = "#";
    ColBlockCount = "# of Blocks";
    ColBlocks = "Blocks";
    /// Pieces tab: blocks of the piece completed.
    ColBlocksCompleted = "Completed";
    ColPieceCount = "# Pieces";
    ColFirstPiece = "First Piece";
    ColPriority = "Priority";
    /// RSS: the episode number of a feed item.
    ColEpisode = "Episode";
    /// RSS: the release's qualities (HDTV, 720p...).
    ColFormat = "Format";
    ColDate = "Date";
    ColFeed = "Feed";
    ColUrl = "URL";
    /// The torrent list (D76): the torrent's tags, names it can have any number of (unlike its
    /// one label), separated by commas.
    ColTags = "Tags";
    /// The torrent list (issue #20): how long the torrent has seeded, all told, as "3d 4h".
    ColSeedingTime = "Seeding Time";
    /// Sum of the sizes of the files chosen for download in this torrent.
    ColSelectedSize = "Selected Size";

    // ---- Trackers tab: a tracker's status

    TrackerWorking = "Working";
    /// {message} is the tracker's own message.
    TrackerWorkingMessage = "Working: {message}";
    Updating = "Updating...";
    TrackerError = "Error";

    // ---- Trackers tab: the peer sources above the trackers (issue #16), µTorrent's names

    SourceDht = "[DHT]";
    SourceLsd = "[Local Peer Discovery]";
    SourcePex = "[Peer Exchange]";
    /// The DHT or Local Peer Discovery has not announced the torrent since it started.
    SourceWaiting = "Waiting for announce...";
    /// Local Peer Discovery is on but has no network to announce on.
    SourceNotWorking = "Not working";
    /// Switched off in the settings or for this torrent.
    SourceDisabled = "Disabled";
    /// Private torrents never use the DHT, Local Peer Discovery or Peer Exchange.
    SourcePrivate = "Disabled for private torrents";

    // ---- File priorities

    PrioDontDownload = "Don't Download";
    PrioLow = "Low";
    PrioNormal = "Normal";
    PrioHigh = "High";
    PrioHighItem = "High Priority";
    PrioNormalItem = "Normal Priority";
    PrioLowItem = "Low Priority";

    // ---- Units and times (sizes, speeds, ETAs)

    /// Bytes.
    UnitB = "B";
    /// Kibibytes, written kB as µTorrent did.
    UnitKb = "kB";
    UnitMb = "MB";
    UnitGb = "GB";
    UnitTb = "TB";
    UnitPb = "PB";
    UnitKbPerSec = "kB/s";
    UnitMbPerSec = "MB/s";
    /// Short durations: s seconds, m minutes, h hours, d days, w weeks.
    DurSeconds = "{s}s";
    DurMinutes = "{m}m {s}s";
    DurHours = "{h}h {m}m";
    DurDays = "{d}d {h}h";
    DurWeeks = "{w}w {d}d";

    // ---- Menus (& marks the mnemonic)

    MenuFile = "&File";
    MenuOptions = "&Options";
    MenuHelp = "&Help";
    MenuAddTorrent = "&Add Torrent...";
    MenuAddUrl = "Add Torrent from &URL...";
    MenuCreate = "&Create New Torrent...";
    /// Connect this window to a rookparcel-nox on another computer.
    MenuConnectRemote = "Connect to &Remote...";
    /// File > Profiles (D42): the profiles, each started in a window of its own.
    MenuProfiles = "Pro&files";
    /// The default profile's item in File > Profiles (the named ones show their names).
    MenuProfileDefault = "Default";
    MenuProfileNew = "&New Profile...";
    /// A desktop shortcut (Windows) or an applications menu item (Linux) for this profile.
    MenuProfileShortcut = "Create &Shortcut...";
    MenuProfileFolder = "&Open Profile Folder";
    ProfileNewTitle = "New Profile";
    ProfileNewPrompt = "Name (letters a-z, digits and hyphens):";
    ProfileShortcutDesktop = "The shortcut is on your desktop:\n{path}";
    ProfileShortcutMenu = "{name} is in your applications menu now.";
    MenuExit = "E&xit";
    MenuPreferences = "&Preferences";
    MenuRss = "&RSS Downloader...";
    MenuShowToolbar = "Show &Toolbar";
    MenuShowDetails = "Show &Detailed Info";
    MenuShowStatus = "Show &Status Bar";
    MenuShowTree = "Show &Category List";
    /// Options menu (macOS: View): the submenu of the torrent list's columns, each checked
    /// while shown; the same choice as the list header's right-click menu.
    MenuColumns = "Col&umns";
    MenuAutoShutdown = "&Auto Shutdown";
    MenuCloseToTray = "Close to Tra&y";
    MenuMinimizeToTray = "&Minimize to Tray";
    MenuAbout = "&About Rookparcel";
    /// Help menu: opens a window with the licence texts of the code Rookparcel is built on
    /// (THIRD-PARTY-NOTICES.md); without the mnemonic it is also the window's title.
    MenuNotices = "Third-Party &Notices";
    /// Help menu: asks the project website whether a newer Rookparcel is out; without the &
    /// it is also the title of the message box that answers.
    MenuCheckUpdates = "Check for &Updates";
    /// Help menu: opens the project website in the browser.
    MenuWebsite = "Rookparcel &Website";
    /// Help menu: opens a small window that asks for a donation; without the & it is also
    /// that window's title.
    MenuDonate = "&Donate";
    /// Help menu: opens a small window with the totals below; without the & it is also that
    /// window's title.
    MenuStatistics = "&Statistics";
    /// Help menu (D105): shows the What's New window again, with what the latest versions
    /// added; without the & it is also that window's title (WhatsNewTitle).
    MenuWhatsNew = "W&hat's New";
    /// The Ctrl key, as menus write shortcuts (Ctrl+O).
    KeyCtrl = "Ctrl";
    /// The Shift key, as menus write shortcuts (Shift+Del).
    KeyShift = "Shift";
    /// The Delete key, as menus write shortcuts (Del).
    KeyDel = "Del";
    /// The Enter key, as menus write shortcuts (Enter).
    KeyEnter = "Enter";
    MenuHide = "&Hide Rookparcel";
    MenuShow = "&Show Rookparcel";
    MenuStartAll = "S&tart All Torrents";
    MenuStopAll = "St&op All Torrents";
    /// Shown when one finished torrent is selected.
    MenuOpenFolder = "Open &Containing Folder";
    MenuOpenFolderMany = "Open &Containing Folder";
    /// The Files tab's menu: opens the file in its default program.
    MenuOpenFile = "&Open";
    /// The Files tab's menu: the selected files download in their order in the torrent.
    MenuPrioritizeByOrder = "Prioritize by &File Order";
    /// The Files tab's menu: moves the file, or points it at where it is now.
    MenuRelocate = "&Relocate...";
    PickRelocate = "Select the file's new location";
    MenuForceStart = "&Force Start";
    MenuStart = "&Start";
    MenuPause = "&Pause";
    MenuStop = "S&top";
    MenuQueueUp = "Move &Up Queue";
    MenuQueueDown = "Move &Down Queue";
    MenuQueueTop = "Move to Top of &Queue";
    MenuQueueBottom = "Move to Bott&om of Queue";
    MenuRemove = "&Remove";
    /// "Remove And" > "Delete Data": remove the torrent and delete its files.
    MenuRemoveAnd = "Remove &And";
    MenuDeleteData = "Delete &Data";
    MenuRecheck = "Force Re-Chec&k";
    MenuUpdateTracker = "Update Track&er";
    MenuAdvanced = "Ad&vanced";
    MenuSetLocation = "Set &Download Location...";
    MenuInitialSeeding = "&Initial Seeding";
    /// A submenu for one torrent, with the five texts below: Disabled (ShutdownDisabled), Quit,
    /// Standby, Hibernate, Shut Down.
    MenuWhenDone = "&When This Download Completes";
    MenuBandwidth = "&Bandwidth Allocation";
    MenuSetDownLimit = "Set &Download Limit";
    MenuSetUpLimit = "Set U&pload Limit";
    MenuUnlimited = "Unlimited";
    MenuLabel = "&Label";
    MenuNewLabel = "&New Label...";
    MenuRemoveLabel = "&Remove Label";
    MenuProperties = "Propert&ies";
    MenuDownload = "&Download";
    MenuAddFeed = "&Add RSS Feed...";
    MenuEditFeed = "&Edit Feed...";
    MenuDisableFeed = "&Disable Feed";
    MenuEnableFeed = "E&nable Feed";
    MenuUpdateFeed = "&Update Feed";
    MenuDeleteFeed = "De&lete Feed";
    MenuCheck = "&Check";
    MenuUncheck = "&Uncheck";
    MenuSelectAll = "Select &All";
    MenuSelectNone = "Select N&one";
    /// Options menu (D53): opens the Setup Guide, the few questions asked at a profile's first
    /// start; µTorrent 2.2.1's item.
    MenuSetupGuide = "Setup &Guide";
    /// Torrent menu > Advanced (D72): the torrent's pieces download in order, from the start
    /// of the data to its end, so a video can be played while it downloads. Checked when every
    /// selected torrent has it.
    MenuSequential = "Download in Se&quential Order";
    /// Torrent menu > Advanced (D72): the first and last pieces of each file download before
    /// the rest, so a player can read a video's header and index early. Checked when every
    /// selected torrent has it.
    MenuFirstLast = "Download &First and Last Pieces First";
    /// Torrent menu (D73): puts the selected torrents' magnet links on the clipboard, one per
    /// line. "Magnet link" is the usual name of a magnet: link.
    MenuCopyMagnet = "Copy &Magnet Link";
    /// Torrent menu (D73): saves the selected torrents' .torrent files where you choose; keep
    /// ".torrent" as it is.
    MenuExportTorrent = "E&xport .torrent...";
    /// Torrent menu (D76): the submenu of tags, names a torrent can have any number of (unlike
    /// its one label). Its items are the tags, each checked when every selected torrent has it.
    MenuTags = "Ta&gs";
    /// Torrent menu > Tags (D76): asks for a new tag's name and gives the tag to the selected
    /// torrents. Also in the category list's menu on the Tags group, where it only makes the
    /// tag.
    MenuNewTag = "&New Tag...";
    /// Torrent menu > Tags (D76): takes every tag off the selected torrents; the tags stay.
    MenuRemoveAllTags = "&Remove All Tags";
    /// The category list's menu on a tag (D76): deletes the tag itself, which takes it off
    /// every torrent that has it.
    MenuDeleteTag = "&Delete Tag";

    // ---- Toolbar buttons (tooltips)

    ToolAddTorrent = "Add Torrent";
    ToolAddUrl = "Add Torrent from URL";
    ToolCreate = "Create New Torrent";
    ToolRemove = "Remove";
    ToolStart = "Start";
    ToolPause = "Pause";
    ToolStop = "Stop";
    ToolQueueUp = "Move Up Queue";
    ToolQueueDown = "Move Down Queue";
    ToolRss = "RSS Downloader";
    ToolPreferences = "Preferences";

    // ---- The category list, more

    CatLabels = "Labels";
    CatNoLabel = "No Label";
    CatFeeds = "Feeds";
    /// The group of tags (D76), under Labels: each row is a tag with its torrent count.
    CatTags = "Tags";
    /// The row of the torrents without any tag (D76), as "No Label" is for labels.
    CatNoTag = "No Tag";

    // ---- Detail tabs and the General tab

    TabGeneral = "General";
    TabTrackers = "Trackers";
    TabPeers = "Peers";
    TabPieces = "Pieces";
    TabFiles = "Files";
    TabSpeed = "Speed";
    TabLogger = "Logger";
    /// Logger tab: the column of log lines.
    ColMessage = "Message";
    GenSelectTorrent = "Select a torrent to see its details.";
    GenDownloaded = "Downloaded:";
    GenAvailability = "Availability:";
    /// Section heading.
    GenTransfer = "Transfer";
    /// Section heading.
    GenGeneral = "General";
    GenTimeElapsed = "Time Elapsed:";
    GenRemaining = "Remaining:";
    GenWasted = "Wasted:";
    GenUploaded = "Uploaded:";
    GenSeeds = "Seeds:";
    GenPeers = "Peers:";
    /// {count} connected of {total} in the swarm.
    GenConnected = "{count} of {total} connected";
    GenDownloadSpeed = "Download Speed:";
    GenUploadSpeed = "Upload Speed:";
    GenDownLimit = "Down Limit:";
    GenUpLimit = "Up Limit:";
    GenShareRatio = "Share Ratio:";
    GenStatus = "Status:";
    GenSaveAs = "Save As:";
    GenTotalSize = "Total Size:";
    GenAddedOn = "Added On:";
    GenPieces = "Pieces:";
    GenCompletedOn = "Completed On:";
    GenCreatedOn = "Created On:";
    GenCreatedBy = "Created By:";
    GenHash = "Hash:";
    GenTrackers = "Trackers:";
    GenComment = "Comment:";
    /// The General tab's right-click menu (issue #34): puts the value of the field under the
    /// pointer on the clipboard.
    GenCopy = "&Copy";
    /// The same menu: puts every field on the clipboard, one "Label: value" line each.
    GenCopyAll = "Copy &All";
    /// {count} pieces of {size} each, {have} of them downloaded.
    GenPiecesValue = "{count} x {size} (have {have})";
    PiecesWaiting = "Waiting for piece information...";
    PiecesSelectTorrent = "Select a torrent.";
    /// The Pieces tab's summary: {count} pieces, {done} downloaded.
    PiecesSummary = "Pieces: {count}. Complete: {done}. Darker squares are pieces more peers have.";
    /// The same with {downloading} pieces being downloaded, drawn orange.
    PiecesSummaryDownloading = "Pieces: {count}. Complete: {done}. Downloading (orange): {downloading}. Darker squares are pieces more peers have.";
    /// Below the piece map when it does not fit: {count} pieces not drawn.
    PiecesMore = "... {count} more";
    /// Speed tab legend; {rate} is like "12.0 kB/s".
    SpeedDownload = "Download: {rate}";
    SpeedUpload = "Upload: {rate}";
    /// General tab: the public address trackers report back to us (an IPv4 and an IPv6
    /// address, or NetExternalUnknown), so the user can see whether a VPN is in use.
    GenExternal = "Your address as trackers see it:";

    // ---- The status bar and the tray

    NetOk = "Network OK";
    NetNoIncoming = "No incoming connections";
    /// The listen port is held by another program (often another Rookparcel profile); a click
    /// opens Preferences > Connection.
    NetPortInUse = "Port {port} in use";
    BarDht = "DHT nodes: {count}";
    /// D = download, T = total.
    BarDown = "D: {rate} T: {total}";
    /// U = upload, T = total.
    BarUp = "U: {rate} T: {total}";
    /// The tray icon's tooltip; D = download, U = upload; {version} is Rookparcel's (1.0.0).
    TrayTip = "Rookparcel {version}\nD: {down} U: {up}";
    BalloonComplete = "Download Complete";
    /// The window title of a window connected to a rookparcel-nox; {label} is host:port.
    TitleRemote = "Rookparcel {version} - {label} (remote)";
    TitleDisconnected = "Rookparcel {version} - {label} (disconnected)";
    /// The main window's title with "Show current speed in the title bar" on: D = download,
    /// U = upload; {title} is the normal title (Rookparcel 1.0.0).
    TitleSpeed = "D:{down} U:{up} - {title}";
    /// BarDown and BarUp while Keep ping low limits the speed: {cap} is the automatic limit,
    /// a speed like 450 kB/s.
    BarDownAuto = "D: {rate} (auto {cap}) T: {total}";
    BarUpAuto = "U: {rate} (auto {cap}) T: {total}";
    /// BarDown and BarUp while a global speed limit is set (Preferences > Bandwidth, the
    /// status bar's menu, or the scheduler's): {cap} is that limit, a speed like 500 kB/s.
    BarDownCap = "D: {rate} (limit {cap}) T: {total}";
    BarUpCap = "U: {rate} (limit {cap}) T: {total}";
    /// The tooltip of the status bar's download part: a click opens a menu of global limits.
    BarDownTip = "Click to set the download limit";
    BarUpTip = "Click to set the upload limit";
    /// The last entry of the status bar's and tray's limit menus: opens Preferences > Bandwidth.
    MenuLimitCustom = "&Custom...";
    /// The status bar's network part while "Use only this network" finds no matching network
    /// adapter (the VPN is down); torrents wait until it comes back.
    NetWaiting = "Waiting for the network";
    /// The status bar's network part while the transfers are held until the user confirms the
    /// settings (D70: a proxy setting this version cannot read, an unreadable settings file).
    NetHeld = "Transfers held: confirm the settings";
    /// Before the network part of the status bar at start, until the saved torrents are back in
    /// the list (a settings folder on a slow drive can take a while).
    BarRestoring = "Restoring torrents...";
    /// The status bar's network tooltip: {address} is one or two IP addresses, or
    /// NetExternalUnknown.
    NetExternal = "Your address as trackers see it: {address}";
    /// No tracker has told us our public address yet.
    NetExternalUnknown = "not known yet";

    // ---- Logger lines the frontends write ({name} is a torrent's name)

    LogAdded = "{name}: added";
    LogFinished = "{name}: finished downloading";
    LogMovingCompleted = "{name}: moving the completed download to {dir}";
    LogMovingTo = "{name}: moving to {dir}";
    /// {mode} is a scheduler mode (Full speed, Limited...).
    LogScheduler = "Scheduler: {mode}";
    LogShutdownNewWork = "Auto Shutdown: new work, the countdown is off until it is done";
    /// {what} is one of the four below; {secs} seconds.
    LogShutdownDone = "Auto Shutdown: done, {what} in {secs} s";
    LogShutdownCancelled = "Auto Shutdown: cancelled, now Disabled";
    /// {what} is one of the four below, or a menu item, or an error.
    LogShutdown = "Auto Shutdown: {what}";
    ShutdownWhatQuit = "quitting";
    ShutdownWhatStandby = "standby";
    ShutdownWhatHibernate = "hibernating";
    ShutdownWhatShutDown = "shutting down";
    /// {name} is a torrent.
    LogShutdownGone = "Auto Shutdown: {name} was removed, now Disabled";
    /// At the next start. {time} is a date and time, {what} the Auto Shutdown item that was
    /// chosen (ShutdownWhenDone or an item like "Quit When Downloads Complete").
    LogShutdownLast = "Auto Shutdown ended the last run on {time}: {what}";
    LogPrefsNotSaved = "could not save the preferences: {error}";
    /// D70, at start: {file} is the settings file's path, {error} why it could not be read.
    LogSettingsUnreadable = "cannot read the preferences file {file}: {error}. Nothing is saved over it in this run.";
    /// D70, at start: {copy} is the path of the copy kept of the file as it was.
    LogSettingsDamaged = "the preferences file {file} was not valid text: it was read with the bad characters replaced, and the original is kept as {copy}";
    LogSettingsNoCopy = "the preferences file {file} was not valid text and no copy of it could be made: nothing is saved over it in this run";
    /// D70, at start: no settings file (or an empty one) beside saved torrents.
    LogSettingsMissing = "there are no settings in {file}, but there are saved torrents: the settings may have been lost, so this is no first start";
    /// D70, at start: {name}={value} is the line as the file has it (a newer version may have
    /// written it).
    LogSettingUnreadable = "this version cannot read the setting {name}={value}: it is at its default for now and stays in the file";
    /// D70: after the lines above, when the transfers are held.
    LogSettingsHeld = "transfers are held until you confirm the settings: check them in Preferences, then press OK";
    /// D70, at start: the settings that decide where traffic goes read differently from how
    /// {old} (a version number) read them when it saved the file; LogSettingChanged lines follow.
    LogSettingsChanged = "these settings read differently from how Rookparcel {old} saved them:";
    /// D70: {field} is a short technical name (proxy, rule, listen, enc, ipfilter) and {before},
    /// {now} its values then and now, as the program writes them (not translated).
    LogSettingChanged = "{field}: {before} → {now}";
    /// D70, at the first start of another version: {copy} is the path of the copy of the file.
    LogSettingsBackup = "the preferences as Rookparcel {old} left them are kept as {copy}";
    /// {file} is a path.
    LogNotSaved = "could not save {file}: {error}";
    LogAutoloadError = "Automatically load .torrents: {error}";
    /// {line} is a .torrent folder Logger line.
    LogAlreadyInList = "{line} (already in the list)";
    LogIpFilterOff = "IP filter off";
    LogIpFilterRules = "IP filter: {path} (rules loaded: {count})";
    LogIpFilterError = "IP filter: {path}: {error}";
    /// The same, when the rules loaded before stay in force.
    LogIpFilterKept = "IP filter: {path}: {error} (the old rules stay)";
    /// {title} is an RSS item's title.
    LogRssAlreadyInList = "RSS: {title}: already in the torrent list";
    /// {version} is a newer Rookparcel's version (1.0.1), {url} its download page.
    LogUpdateAvailable = "Rookparcel {version} is available: {url}";
    LogUpdateFailed = "Update check failed: {error}";
    /// {what} is one of the two below.
    LogSeedingGoal = "{name}: seeding goal reached, {what}";
    SeedingGoalStopped = "stopped";
    SeedingGoalLimited = "upload limited to {rate}";
    /// In brackets after the line above, what was reached: {ratio} and {goal} are share
    /// ratios like 1.523.
    SeedingGoalRatio = "ratio {ratio}, goal {goal}";
    /// The same for the seeding time: {time} and {goal} are durations like 2h 5m.
    SeedingGoalTime = "seeded {time}, goal {goal}";
    /// Torrent menu > Export .torrent: {path} is the .torrent file written.
    ExportDone = "Exported {name} to {path}";
    /// {error} says why: the system's message, or the text below.
    ExportFailed = "Could not export {name}: {error}";
    /// Why a torrent added from a magnet link cannot be exported yet: it has no .torrent until
    /// its metadata comes from peers.
    ExportNoMetadata = "its metadata has not been downloaded yet";
    /// Web UI, Export .torrent with too many torrents selected: only the first {count} (by
    /// name) were saved; {total} is the number selected.
    ExportTooMany = "Selected torrents: {total}. Exported from the start of the list: {count}. Select the rest and export them again.";
    /// Issue #42, at start while the IP filter is off: {path} is the block list (a file, or the
    /// web address the list comes from) that would be loaded if it were on.
    LogIpFilterUnused = "IP filter off: {path} is not used";
    /// After LogIpFilterRules: {count} lines of the list were neither a rule, a comment nor
    /// blank (the list is partly or wholly in another format).
    LogIpFilterSkipped = "IP filter: {path}: lines skipped (not a rule): {count}";
    /// A peer the IP filter blocked, logged the first time its address is blocked in each
    /// period; {addr} is an IP address.
    LogIpFilterBlocked = "IP filter: blocked {addr}";
    /// The period's summary: {count} different addresses were blocked in the last {minutes}
    /// minutes.
    LogIpFilterBlockedSummary = "IP filter: peers blocked (last {minutes} min): {count}";

    // ---- Message boxes and errors

    ErrEngineStart = "Cannot start the BitTorrent engine:\n{error}";
    AskAssociate = "Rookparcel is not the program that opens .torrent files and magnet: links.\n\nAssociate them with Rookparcel?\n\n(Preferences > General > \"Check association on startup\" turns this question off.)";
    /// {note} says which program Windows still uses.
    AskDefaultApps = "{note}\n\nWindows keeps a program chosen in Windows itself, and only you can change that choice, in Settings > Default apps. Open Default apps now?";
    ErrAssociate = "Could not associate Rookparcel:\n{error}";
    ErrIntegration = "Could not change the Windows integration:\n{error}";
    ErrDesktopIntegration = "Could not change the desktop integration:\n{error}";
    AssocTorrent = "Windows still opens .torrent files with {program}.";
    AssocMagnet = "Windows still opens magnet: links with {program}.";
    AssocBoth = "Windows still opens .torrent files and magnet: links with {program}.";
    AssocEach = "Windows still opens .torrent files with {torrent}, magnet: links with {magnet}.";
    /// {note} is one of the four above.
    AssocChoose = "{note} Choose Rookparcel in Default apps.";
    /// Another profile of this Rookparcel owns the associations (D42); `{profile}` is its name
    /// (`default` for the default profile).
    AssocOtherProfile = "The Rookparcel profile \"{profile}\" opens them now; ticking a box makes this profile open them instead.";
    /// Windows' name for the .torrent file type (Explorer's Type column).
    AssocTorrentType = "Torrent File";
    /// Windows' name for magnet: links.
    AssocMagnetType = "Magnet link";
    /// Rookparcel's description in Windows' Default apps.
    AppDescription = "BitTorrent client";
    ErrAddTorrent = "Could not add {name}:\n{error}";
    /// {label} is host:port, {message} what went wrong.
    ErrRemoteLost = "The connection to {label} was lost:\n{message}\n\nThe list shows the torrents as they were. Close this window and use File > Connect to Remote... to connect again.";
    ErrMoveFiles = "Could not move the files of {name}:\n{error}";
    /// {url} is a web address.
    ErrDownloadUrl = "Could not download {url}:\n{error}";
    /// {path} is a file.
    ErrOpenFile = "Could not open {path}:\n{error}";
    InfoAlreadyInList = "\"{name}\" is already in the torrent list.";
    AskRemove = "Remove \"{name}\" from the list?";
    AskRemoveMany = "Remove the selected torrents ({count}) from the list?";
    AskRemoveData = "Remove \"{name}\" and delete the downloaded data?";
    AskRemoveDataMany = "Remove the selected torrents ({count}) and delete the downloaded data?";
    /// Under the questions above.
    RemoveKeepsData = "Downloaded data stays on disk.";
    /// Windows: deleted files skip the Recycle Bin.
    RemoveDeletesData = "The files cannot be recovered from the Recycle Bin.";
    /// Linux, BSD and the Web UI.
    RemoveDeletesDataTrash = "The files are deleted from the disk, not moved to the trash.";
    BtnRemove = "Remove";
    /// Message headings; the error follows on its own.
    CannotStartEngine = "Cannot start the BitTorrent engine";
    CannotAdd = "Could not add {name}";
    CannotOpen = "Could not open {path}";
    CannotDownload = "Could not download {url}";
    /// The Files tab's Relocate (or a rename) refused, for example by a file already there.
    CannotRelocate = "Could not move or rename a file of {name}";
    ErrNotALink = "Not a link Rookparcel can add";
    /// Keep the example links as they are.
    UrlPlaceholder = "magnet:?xt=… or https://…/file.torrent";
    /// Remove the torrent and delete its files (one menu item).
    MenuRemoveAndDelete = "Remove &And Delete Data";
    AboutShort = "A BitTorrent client in the spirit of µTorrent 2.2.1, on a Rust port of libtorrent.";
    AskDeleteFeed = "Delete the feed \"{name}\"?";
    ErrNotRunning = "not running";
    /// In the status bar, until clicked, when a newer Rookparcel is out ({version}, like 1.0.1);
    /// clicking it opens the download page.
    UpdateNotice = "Rookparcel {version} is available - click here to download it";
    /// Help > Check for Updates; {version} is the newer one, {current} the running one.
    UpdateNewer = "Rookparcel {version} is available. You have {current}.\n\nOpen its download page?";
    UpdateNewest = "You have the newest version, Rookparcel {version}.";
    UpdateFailed = "Could not check for updates: {error}";
    /// The same question on Windows for an installed Rookparcel, which can update itself: the
    /// buttons are the two texts below and Cancel.
    UpdateInstallAsk = "Rookparcel {version} is available. You have {current}.\n\nDownload and install it now?";
    UpdateInstallBtn = "Download and install";
    UpdateOpenPageBtn = "Open download page";
    /// The title of the small window with the progress bar while the setup downloads.
    UpdateDownloading = "Downloading Rookparcel {version}...";
    /// {error} is the download's or the checksum's error, in English.
    UpdateDownloadFailed = "Could not download Rookparcel {version}: {error}";
    /// The setup is downloaded and checked; Rookparcel has to close for it to install.
    UpdateInstallNow = "Rookparcel {version} is downloaded. To install it, Rookparcel closes now and starts again when Setup is done.\n\nClose and install now?";
    /// {version} is like 1.0.0, {path} the settings file. Keep the names and licences as they are.
    AboutText = "Rookparcel {version}\n\nA re-creation of µTorrent 2.2.1, built on a Rust port of libtorrent-rasterbar 2.0.11.\n\nCopyright 2026 DukeCorp1996. Free for noncommercial use under the PolyForm Noncommercial License 1.0.0.\n\nPorted libtorrent code: Copyright (c) 2003-2020, Arvid Norberg and contributors, BSD-3-Clause. License texts: LICENSE.md, THIRD-PARTY-NOTICES.md, or run rookparcel-nox --license.\n\nNot affiliated with libtorrent, qBittorrent, µTorrent or BitTorrent, Inc.\n\nSettings: {path}";
    /// Help > Donate: the text above the providers, donation page and Close.
    DonateText = "Rookparcel is free and shows no ads. If you like it, a donation helps to keep the project going.\n\nPlease give only if you can comfortably afford it: your own financial well-being comes first.";
    /// Help > Donate: the button that opens the donation page in the web browser.
    DonateOpen = "&Open Donation Page";
    /// Help > Statistics, a group's title: the totals of every session since the date below.
    StatsAllTime = "All Time";
    /// Help > Statistics, a group's title: the totals since Rookparcel was started.
    StatsSession = "This Session";
    /// Help > Statistics, a group's title: the disk queue and the read cache.
    StatsDisk = "Disk";
    /// Help > Statistics: the date and time the all-time totals began to be counted.
    StatsSince = "Counted Since:";
    /// Help > Statistics: the number of peers connected now, over all torrents.
    StatsPeers = "Connected Peers:";
    /// Help > Statistics: the size of the downloaded data that waits to be written to disk.
    StatsWriteQueue = "Write Queue:";
    /// Help > Statistics: the memory the read cache holds now.
    StatsReadCache = "Read Cache:";
    /// Help > Statistics: the share of the blocks sent to peers that came from the read cache
    /// rather than the disk, as a percentage.
    StatsCacheHits = "Read Cache Hits:";
    /// Message heading for Torrent menu > Export .torrent; the error follows on its own.
    CannotExport = "Could not export {name}";
    /// The category list's Delete Tag (D76): {name} is the tag.
    AskDeleteTag = "Delete the tag \"{name}\"? Every torrent that has it loses it.";

    // ---- Small dialogs: Add Torrent from URL, New Label, folder pickers, file filters

    BtnOk = "OK";
    BtnCancel = "Cancel";
    BtnApply = "&Apply";
    BtnClose = "Close";
    AddUrlTitle = "Add Torrent from URL";
    AddUrlPrompt = "Please enter the location of the torrent you want to open (a URL or a magnet link):";
    NewLabelTitle = "New Label";
    NewLabelPrompt = "Enter the name of the new label:";
    PickLocation = "Select the new download location";
    /// File dialog filters.
    FilterTorrents = "Torrents (*.torrent)";
    FilterAllFiles = "All Files (*.*)";
    PickTorrent = "Select a .torrent to open";
    PickFile = "Select a file";
    /// The title of the Save As dialog of Torrent menu > Export .torrent (one torrent
    /// selected); keep ".torrent" as it is.
    ExportTitle = "Export .torrent";
    /// The folder picker of Torrent menu > Export .torrent when several torrents are selected:
    /// each is saved there as "<its name>.torrent".
    ExportFolderTitle = "Select the folder to export the .torrent files to";
    /// The title of Torrent menu > Tags > New Tag's small window (D76).
    NewTagTitle = "New Tag";
    NewTagPrompt = "Enter the name of the new tag:";
    /// A tag name refused (D76): empty, or with a comma (it separates tags in lists), a tab or a
    /// line break.
    TagInvalid = "A tag cannot be empty or contain a comma, a tab or a line break.";
    /// A new tag refused (D76): {max} is the most tags there can be (1024).
    TagTooMany = "There can be at most {max} tags. Delete one before making another.";

    // ---- Add New Torrent

    AddTitle = "Add New Torrent";
    BatchTitle = "Add torrents";
    BatchReview = "Review individually";
    BatchEdit = "Edit";
    BatchReset = "Use batch settings";
    BatchCustom = "Custom";
    BatchMore = "More options";
    BatchWarning = "Skip hash check assumes all selected files are already complete.";
    BatchSave = "Save changes";
    BatchStatus = "Status";
    BatchStart = "Start torrents";
    BatchReady = "Ready";
    BatchHeld = "On hold";
    BatchSkipped = "Skipped";
    BatchUnavailable = "Server unavailable";
    BatchInvalid = "Invalid torrent";
    BatchUnreadable = "Cannot read file";
    BatchDuplicate = "Duplicate in batch";
    BatchExisting = "Already added";
    BatchAdd = "Add {count}";
    BatchNew = "Review multiple torrent files in one window. Set the folder and label once or edit individual torrents before adding them.";
    PrefShowBatchDialog = "Show the batch dialog when adding multiple torrents";
    AddSaveIn = "Save In";
    AddName = "&Name";
    AddOptions = "Torrent Options";
    AddSkipCheck = "Skip &hash check";
    AddStart = "&Start torrent";
    AddTopOfQueue = "Add to &top of queue";
    AddLabel = "&Label:";
    AddContents = "Torrent Contents";
    AddTorrentName = "Name:";
    AddComment = "Comment:";
    AddSize = "Size:";
    AddDate = "Date:";
    /// A folder whose files have different priorities.
    AddMixed = "Mixed";
    AddPickFolder = "Select the folder to save the torrent in";
    AddNoFolder = "Please choose the folder to save the torrent in.";
    /// After the size: free space on the save folder's drive.
    AddDiskSpace = "(disk space: {free} free)";
    /// The check box that turns Preferences' "Show a window that displays the files inside the torrent" off.
    AddDontShowAgain = "Don't show this again";
    /// The Name field's label on a line (the Win32 dialog; `AddName` titles a box in the others).
    AddNameLine = "&Name:";

    // ---- Create New Torrent

    CreateTitle = "Create New Torrent";
    CreateSource = "Select So&urce";
    CreateAddFile = "Add &file";
    CreateAddDir = "Add &directory";
    CreateSkip = "S&kip Files";
    CreateProps = "Torrent Properties";
    CreateTrackers = "&Trackers:";
    CreateWebSeeds = "&Web Seeds:";
    CreateComment = "C&omment:";
    CreatePieceSize = "&Piece size:";
    /// The BitTorrent version: v1, v2 or both.
    CreateVersion = "Versio&n:";
    CreateOther = "Other";
    CreateSeed = "&Start seeding";
    CreatePrivate = "P&rivate torrent";
    CreatePreserveOrder = "Preser&ve file order";
    CreateSave = "&Create and save as...";
    CreatePickDir = "Select a directory to create the torrent from";
    CreatePickSave = "Select where to save the torrent";
    CreateFailed = "Could not create the torrent:\n{error}";

    // ---- Torrent Properties

    /// {name} is a torrent's name.
    PropsTitle = "Properties - {name}";
    PropsTitleMany = "Properties - Torrents: {count}";
    PropsTrackers = "Trackers (a blank line between tiers)";
    PropsBandwidth = "Bandwidth Settings";
    PropsUpRate = "Maximum upload rate (kB/s): [0: unlimited]";
    PropsDownRate = "Maximum download rate (kB/s): [0: unlimited]";
    PropsSlots = "Number of upload slots: [0: unlimited]";
    PropsOverrideSlots = "Override default number of upload slots";
    PropsSeedingGoal = "Seeding Goal";
    PropsOverrideGoal = "Override default settings";
    PropsRatio = "Minimum ratio (%): [0: no ratio goal]";
    PropsSeedTime = "Minimum seeding time (minutes): [0: no time goal]";
    PropsOther = "Other Settings";
    PropsInitialSeeding = "Initial Seeding";
    PropsDht = "Enable DHT";
    PropsPex = "Peer Exchange";
    /// Other Settings: as Torrent menu > Advanced > Download in Sequential Order.
    PropsSequential = "Download in sequential order";
    /// Other Settings: as Torrent menu > Advanced > Download First and Last Pieces First.
    PropsFirstLast = "Download first and last pieces first";

    // ---- Connect to Remote

    RemoteTitle = "Connect to Remote";
    RemoteHost = "&Host:";
    RemotePort = "&Port:";
    RemoteUser = "&User name:";
    RemotePassword = "Pass&word:";
    RemoteHttps = "Use HTTP&S";
    RemoteNote = "The Web UI login of a rookparcel-nox started with --webui. Its torrents stay on that computer.";
    RemoteConnect = "Connect";
    RemoteBadAddress = "Enter the server's host name or address, and its port (1 to 65535).";
    /// {name} is host:port, {error} what went wrong.
    RemoteCertChanged = "The certificate of {name} is not the one you accepted before:\n{error}\n\nIf it was replaced on purpose (a new --webui-cert, or webui-cert.pem renewed), connect again to check the new one. Otherwise someone may be in between.";
    RemoteCannotConnect = "Cannot connect to {name}:\n{error}";
    RemoteHintNotNox = "Is it a rookparcel-nox with its Web UI on this port (--webui)?";
    RemoteHintHttps = "If the server's Web UI uses HTTPS (--webui-https), tick Use HTTPS.";
    RemoteNoHttps = "Cannot reach {name} over HTTPS:\n{error}";
    /// {fingerprint} is a long hexadecimal number.
    RemoteTrust = "{name} presents a certificate that this computer does not trust (a self-signed one, as rookparcel-nox --webui-https makes).\n\nSHA-256 fingerprint:\n{fingerprint}\n\nCompare it with the \"certificate SHA-256\" line rookparcel-nox printed when it started. Trust this certificate for {name}?";
    /// Asked before connecting without HTTPS to a host other than this computer.
    RemotePlaintext = "{name} is another computer, and without HTTPS your user name, password and every command cross the network unencrypted: anyone on it can read or change them.\n\nConnect without HTTPS anyway?";
    ErrStartRookparcel = "Cannot start Rookparcel: {error}";
    /// A second copy was started with a torrent while the first runs with administrator rights.
    ForwardRefused = "Rookparcel is already running as administrator, and Windows does not let this copy hand it what to add. Add it from the running Rookparcel, or start Rookparcel without administrator rights.";
    /// The folder's `rookparcel.lock` is held: another user session, or another computer that
    /// opened the same folder over a share (D42).
    FolderInUse = "Another Rookparcel is already using this folder, in another session or on another computer that shares it:\n\n{folder}\n\nClose that Rookparcel first.";
    /// macOS runs a quarantined Rookparcel.app from a temporary read-only copy (App
    /// Translocation), where a portable `rookparcel.ini` beside it is not seen (D42).
    MacTranslocated = "macOS is running Rookparcel from a temporary copy, so a rookparcel.ini beside Rookparcel.app is not seen. Move Rookparcel.app to the folder you want (or to Applications) with Finder and start it again.";
    /// Portable mode (a `rookparcel.ini` beside the program) in a folder that cannot be written
    /// (D42): Rookparcel does not fall back to the user's own folder.
    PortableReadOnly = "This portable Rookparcel cannot write to its folder:\n\n{folder}\n{error}\n\nMove the folder where you can write, or remove rookparcel.ini beside the program to keep the settings in your user folder.";
    /// `--profile` with a name that cannot be used (D42); `{name}` is what was given.
    ProfileBadName = "\"{name}\" cannot be a profile name. A profile name has 1 to 32 characters: letters a-z, digits and hyphens (-), starting with a letter.";
    /// Asked at the first start of a named profile, before its folder is made.
    ProfileCreate = "The profile \"{name}\" does not exist yet. Create it?\n\nIt starts empty, like a new installation, in:\n{folder}";
    /// Windows lists it beside Rookparcel while it holds up a sign-out or shutdown to save its
    /// state.
    EndSessionSaving = "Saving the torrent list and progress...";
    /// Preferences > General on macOS, when an association box is cleared: macOS has no way
    /// to give a file type or link type back to "no default program".
    MacAssocKept = "macOS keeps Rookparcel as the program for .torrent files and magnet: links until another one is chosen: for .torrent files in Finder (Get Info, Open with, Change All), for magnet: links in the other program's settings.";

    // ---- The window shown while Rookparcel closes (after a second, or at a Windows sign-out)

    ExitTitle = "Rookparcel is closing";
    /// {time} is minutes:seconds, like 1:05.
    ExitElapsed = "Closing for {time}";
    ExitStopping = "Stopping the torrents...";
    ExitMoving = "Waiting for files to finish moving. Closing in the middle could leave a torrent half in one folder and half in another, so Rookparcel waits.";
    /// The list of moves: a column title, then its cells. {done} and {total} are sizes like
    /// 1.2 GB; a move that has not started yet shows ExitMoveWaiting.
    ExitColMoveTo = "Moving to";
    ExitMoveProgress = "{done} of {total}";
    ExitMoveWaiting = "Waiting";
    ExitSaving = "Saving the torrent list and progress. This step always finishes, so that nothing already downloaded is lost.";
    ExitTrackers = "Telling the trackers that Rookparcel stopped...";
    /// {size} is like 3.2 MB.
    ExitWriting = "Writing the last downloaded data to disk and closing files ({size} left)...";
    /// The button; the same & rules as the menus.
    ExitQuitNow = "&Quit Now";
    /// Asked after Quit Now; {list} is one or more of the lines below, each starting with "• ".
    ExitAskQuit = "Quit now, without waiting?\n\n{list}\n\nThe torrent list and progress are saved first in any case.";
    /// {name} is the torrent, {folder} its original folder and {dest} its destination.
    ExitCancelMove = "• The move of \"{name}\" stops. Files may remain in both {folder} and {dest}.";
    /// After two ExitCancelMove lines when more torrents are moving; {count} is 2 or more.
    ExitAbortMoreMoves = "• Additional torrents whose moves will also stop: {count}.";
    ExitAbortTrackers = "• The trackers are not told that Rookparcel stopped; they forget it by themselves after a while.";
    /// {size} is like 3.2 MB.
    ExitAbortWrites = "• {size} that was downloaded but not yet written is downloaded again next time. Nothing already on disk is affected.";

    // ---- Auto Shutdown

    ShutdownTitle = "Auto Shutdown";
    ShutdownDownloadsDone = "All downloads have completed.";
    ShutdownEverythingDone = "All torrents have completed.";
    /// Shown once Standby, Hibernate or Shut Down is chosen on a system that will ask for a
    /// password (Linux); "it" is the computer.
    ShutdownNeedsPassword = "This computer asks for a password before it does this. If nobody is there to enter it, it stays on.";
    /// The {error} of ShutdownErrStandby, ShutdownErrHibernate and ShutdownErrShutDown.
    ShutdownNotAllowed = "This account is not allowed to do this.";
    /// macOS, the {error} of ShutdownErrStandby and ShutdownErrShutDown: the names of System
    /// Settings' panes as macOS shows them in the language ("&&" is a plain &).
    ShutdownAutomationDenied = "macOS does not let Rookparcel do this. Allow it in System Settings > Privacy && Security > Automation.";
    /// The Web UI, before Standby, Hibernate or Shut Down is chosen: a question with OK and Cancel.
    WebWhenDoneConfirm = "This acts on the computer Rookparcel runs on, which may not be the one in front of you. Continue?";
    /// Shown while the window is locked, so it does not name the torrent.
    ShutdownTorrentDone = "The chosen download has completed.";
    /// {time} is minutes:seconds, like 0:30.
    ShutdownWillQuit = "Rookparcel will quit in {time}.";
    ShutdownWillStandby = "The computer will go on standby in {time}.";
    ShutdownWillHibernate = "The computer will hibernate in {time}.";
    ShutdownWillShutDown = "The computer will shut down in {time}.";
    ShutdownErrStandby = "Could not put the computer on standby:\n{error}";
    ShutdownErrHibernate = "Could not hibernate the computer:\n{error}";
    ShutdownErrShutDown = "Could not shut down the computer:\n{error}";
    /// A test mode: {name} is an environment variable, {what} one of the three below.
    ShutdownDryRun = "{name} is set: did not {what}.";
    PowerStandby = "put the computer on standby";
    PowerHibernate = "hibernate the computer";
    PowerShutDown = "shut down the computer";

    // ---- Preferences: pages and controls

    PrefTitle = "Preferences";
    PageGeneral = "General";
    PageUi = "UI Settings";
    PageDirectories = "Directories";
    PageConnection = "Connection";
    PageBandwidth = "Bandwidth";
    PageBitTorrent = "BitTorrent";
    PageQueueing = "Queueing";
    PageScheduler = "Scheduler";
    PageWebUi = "Web UI";
    /// Preferences > Gaming (a Rookparcel page above Advanced): what keeps games, calls and
    /// the computer responsive while torrents run (Keep ping low, how checking and the disk
    /// threads treat the drives).
    PageGaming = "Gaming";
    PageAdvanced = "Advanced";
    PageDiskCache = "Disk Cache";
    PrefLanguage = "Language";
    PrefUiLanguage = "User interface:";
    PrefIntegration = "Windows Integration";
    /// The GTK client's group on Preferences > General (Linux, the BSDs).
    PrefDesktopIntegration = "Desktop Integration";
    PrefAssocTorrent = "Associate with .torrent files";
    PrefAssocMagnet = "Associate with magnet: links";
    PrefCheckAssoc = "Check association on startup";
    PrefAutostart = "Start Rookparcel on system startup";
    PrefStartMinimized = "Start minimized";
    /// Under Desktop Integration when the GTK client runs as a Flatpak (the boxes are greyed).
    PrefDesktopPackaged = "Rookparcel runs as a Flatpak: the desktop offers it for .torrent files and magnet: links. Choose the default program in your desktop's settings.";
    PrefDefaultApps = "Default apps...";
    /// Preferences > General, as in µTorrent 2.2.1: the update check.
    PrefPrivacy = "Privacy";
    PrefCheckUpdates = "Check for updates automatically";
    /// Pre-releases (release candidates) are offered too.
    PrefUpdateBeta = "Update to beta versions";
    PrefDisplay = "Display Options";
    PrefConfirmDelete = "Confirm when deleting torrents";
    /// Every other row of the torrent list (and the other lists) gets a light grey background.
    PrefAlternateRows = "Alternate list background color";
    /// The main window's title starts with the download and upload speeds (TitleSpeed).
    PrefTitleSpeed = "Show current speed in the title bar";
    PrefBalloons = "Show balloon notifications in tray";
    PrefTray = "System Tray";
    PrefCloseToTray = "Close to tray";
    PrefMinimizeToTray = "Minimize to tray";
    PrefWhenAdding = "When Adding Torrents";
    PrefDontStart = "Don't start the download automatically";
    PrefActivateWindow = "Activate the program window";
    PrefShowAddDialog = "Show a window that displays the files inside the torrent";
    PrefDownloadLocation = "Location of Downloaded Files";
    PrefNewDownloadsIn = "Put new downloads in:";
    PrefMoveCompleted = "Move completed downloads to:";
    PrefMoveOnlyDefault = "Only move from the default download directory";
    /// Under "Move completed downloads to:": moves into a sub-folder named after the label.
    PrefMoveAddLabel = "Append the torrent's label";
    PrefTorrentLocation = "Location of .torrents";
    PrefStoreTorrents = "Store .torrents in:";
    PrefMoveTorrents = "Move .torrents for finished jobs to:";
    PrefAutoload = "Automatically load .torrents from:";
    PrefAutoloadDelete = "Delete loaded .torrents";
    PrefListeningPort = "Listening Port";
    PrefPort = "Port used for incoming connections:";
    PrefRandomPort = "Random port";
    PrefRandomize = "Randomize port each start";
    PrefUpnp = "Enable UPnP port mapping";
    PrefNatPmp = "Enable NAT-PMP port mapping";
    PrefProxyServer = "Proxy Server";
    PrefProxyType = "Type:";
    PrefProxy = "Proxy:";
    PrefProxyPort = "Port:";
    PrefAuthentication = "Authentication";
    PrefUsername = "Username:";
    PrefPassword = "Password:";
    /// The Web UI's Preferences: needed to change the login or the security settings.
    PrefCurrentPassword = "Current password:";
    PrefProxyNames = "Resolve hostnames through proxy";
    PrefProxyPeers = "Use proxy for peer-to-peer connections";
    PrefProxyTrackers = "Use proxy for tracker connections";
    /// Proxy type: no proxy.
    PrefProxyNone = "(none)";
    /// Proxy types: protocol names, usually kept as they are.
    ProxySocks4 = "Socks4";
    ProxySocks5 = "Socks5";
    ProxyHttp = "HTTP";
    PrefUpLimiting = "Global Upload Rate Limiting";
    PrefUpRate = "Maximum upload rate (kB/s): [0: unlimited]";
    PrefDownLimiting = "Global Download Rate Limiting";
    PrefDownRate = "Maximum download rate (kB/s): [0: unlimited]";
    PrefConnections = "Number of Connections";
    PrefMaxConnections = "Global maximum number of connections:";
    PrefPeersPerTorrent = "Maximum number of connected peers per torrent: [0: no limit]";
    PrefSlotsPerTorrent = "Number of upload slots per torrent: [0: no limit]";
    PrefGlobalSlots = "Global number of upload slots: [-1: no limit]";
    PrefPerTorrentNote = "The per-torrent limits apply to torrents added from now on.";
    PrefBasicFeatures = "Basic BitTorrent Features";
    PrefDht = "Enable DHT Network";
    PrefLsd = "Enable Local Peer Discovery";
    PrefPex = "Enable Peer Exchange";
    PrefUtp = "Enable uTP (UDP transport with bandwidth management)";
    PrefEncryption = "Protocol Encryption";
    PrefOutgoing = "Outgoing:";
    PrefLegacy = "Allow incoming legacy connections";
    /// Encryption choices.
    EncDisabled = "Disabled";
    EncEnabled = "Enabled";
    EncForced = "Forced";
    PrefIpFilter = "IP Filter";
    PrefIpFilterEnable = "Enable IP filter";
    PrefReload = "Reload";
    PrefIpFilterLoaded = "Rules loaded: {count}.";
    /// The path field is empty: {path} is the file used instead.
    PrefIpFilterDefault = "Empty: {path}";
    PrefIpFilterOff = "The IP filter is off.";
    PrefQueue = "Queue Settings";
    PrefActive = "Maximum number of active torrents (upload or download): [-1: no limit]";
    PrefActiveDownloads = "Maximum number of active downloads: [-1: no limit]";
    PrefActiveSeeds = "Maximum number of active seeds: [-1: no limit]";
    PrefSlow = "Don't count slow torrents toward these limits";
    PrefSeedingGoal = "Seeding Goal";
    PrefRatio = "Minimum ratio (%): [0: no ratio goal]";
    PrefSeedTime = "Minimum seeding time (minutes): [0: no time goal]";
    PrefGoalReached = "When a torrent reaches the seeding goal (forced torrents never do):";
    PrefGoalLimit = "Limit the upload rate to (kB/s): [0: stop]";
    /// The Web UI's box for the line above; off, nothing happens at the goal.
    PrefGoalAct = "Stop the torrent or limit its upload rate";
    PrefAltUpRate = "Alternative upload rate (kB/s): [0: unlimited]";
    PrefAltDownRate = "Alternative download rate (kB/s): [0: unlimited]";
    PrefUseAltRates = "Use the alternative rate limits now";
    PrefScheduler = "Enable Scheduler";
    PrefSchedTable = "Scheduler Table";
    PrefSchedSettings = "Scheduler Settings";
    PrefSchedUp = "Limited upload rate (kB/s): [0: unlimited]";
    PrefSchedDown = "Limited download rate (kB/s): [0: unlimited]";
    PrefSchedDht = "Disable DHT when turning off";
    /// The scheduler grid's tooltip: {day}, {from} and {to} hours, {mode}.
    SchedHover = "{day} {from}:00 - {to}:00: {mode}";
    PrefWebUi = "Enable Web UI";
    /// Preferences > Web UI (Windows): this window serves the Web UI itself (D40).
    PrefWebUiNote = "The Web UI shows this window's torrents in a browser while Rookparcel is running (close to the tray to keep it up). Connections from other computers also need a Windows Firewall rule for rookparcel.exe. The page's RSS Downloader edits this window's feeds and filters.";
    /// Beside the password field: an empty field keeps the stored password.
    PrefWebUiPassKeep = "(blank: unchanged)";
    PrefWebUiConnectivity = "Connectivity";
    PrefWebUiPort = "Listening port:";
    PrefWebUiRemote = "Allow connections from other computers";
    PrefWebUiHttps = "Use HTTPS (self-signed certificate)";
    PrefWebUiOpen = "Open Web UI";
    /// The Web UI page's status line; {url} is the page's address.
    WebUiRunning = "The Web UI is running: {url}";
    WebUiStopped = "The Web UI is off.";
    WebUiNeedLogin = "Please enter a user name and a password for the Web UI.";
    /// {error}: why the server could not start (the port is in use, a bad certificate).
    WebUiFailed = "The Web UI could not start: {error}";
    /// `WebUiFailed`'s `{error}` when its port is taken (D42).
    WebUiPortInUse = "port {port} is in use, perhaps by another Rookparcel profile";
    /// A window driving a rookparcel-nox elsewhere (File > Connect to Remote) has no engine to serve.
    WebUiRemoteWindow = "A remote window cannot serve the Web UI; use the local window's Preferences.";
    PrefFilter = "Filter:";
    PrefValue = "Value:";
    PrefTrue = "True";
    PrefFalse = "False";
    PrefSet = "Set";
    PrefReset = "Reset";
    /// Preferences > Advanced: the list's columns.
    ColValue = "Value";
    PrefAdvancedNote = "libtorrent setting names; * marks a changed value. Values are applied with OK or Apply.";
    PrefDiskQueue = "Disk Queue and Files";
    PrefDiskWriteQueue = "Disk write queue (kB):";
    PrefOpenFiles = "Maximum number of open files:";
    PrefAioThreads = "Disk I/O threads (used from the next start):";
    /// Kept for libtorrent compatibility; this version reads it nowhere.
    PrefHashThreads = "Hashing threads (not used):";
    PrefBadNumber = "Please enter a number from {min} to {max}.";
    PrefNoProxyHost = "Please enter the proxy server's address.";
    PrefNoProxyPort = "Please enter the proxy server's port.";
    PrefNoDownloadDir = "Please choose a folder for new downloads.";
    PrefNoCompletedDir = "Please choose a folder for completed downloads.";
    PrefNoStoreDir = "Please choose a folder to store .torrents in.";
    PrefNoFinishedDir = "Please choose a folder for the .torrents of finished jobs.";
    PrefNoAutoloadDir = "Please choose a folder to load .torrents from.";
    PickDownloadDir = "Select the folder for new downloads";
    PickCompletedDir = "Select the folder for completed downloads";
    PickStoreDir = "Select the folder to store .torrents in";
    PickFinishedDir = "Select the folder for the .torrents of finished jobs";
    PickAutoloadDir = "Select the folder to load .torrents from";
    /// The language list's first entry: the system's language, {language} in its own name.
    LangSystemDefault = "System default ({language})";
    /// A language in the list that is downloaded when chosen (D111): {language} in its own name.
    LangToDownload = "{language} (download)";
    /// Error: a downloaded language's table was not the one this version was made with.
    LangDownloadMismatch = "the file is not this version's table";
    /// Logger: a language's texts were downloaded (D111); {size} is like "48 KB". The windows
    /// switch to it at their next start.
    LogLangDownloaded = "Downloaded the texts for {language} ({size}).";
    /// Logger: a language's texts could not be downloaded; it is tried again in an hour.
    LogLangDownloadFailed = "The texts for {language} could not be downloaded: {error}";
    /// After the language was changed in Preferences.
    LangRestart = "Rookparcel shows the new language from its next start.";
    /// Preferences > Disk Cache: the read cache's group and controls; the two ending in ":"
    /// have a number field beside them.
    PrefReadCache = "Disk Read Cache";
    PrefReadCacheEnable = "Enable caching of disk reads";
    PrefWriteCache = "Disk Write Cache";
    PrefWriteCacheEnable = "Enable caching of disk writes";
    PrefCacheOverride = "Override the automatic cache size (MB):";
    PrefCacheExpire = "Remove blocks unused for more than (seconds):";
    /// {mb} is the automatic cache size in MB. read_cache_line_size is a setting's name: keep it.
    PrefReadCacheNote = "Rookparcel caches disk reads: a block a peer asks for is read together with the blocks around it (read_cache_line_size on the Advanced page), which saves disk seeks when seeding. The automatic size is {mb} MB. Writes are left to the system's cache.";
    /// Preferences > Bandwidth: µTorrent 2.2.1's group and its boxes, then Rookparcel's own.
    PrefRateOptions = "Global Rate Limit Options";
    PrefRateOverhead = "Apply rate limit to transport overhead";
    PrefRateUtp = "Apply rate limit to uTP connections";
    /// Lowers the upload and download speeds while they make the internet line's queue (and
    /// so the ping of games and calls) grow.
    PrefKeepPingLow = "Keep ping low (limit speeds automatically)";
    /// auto_limit_probe_hosts is a setting's name: keep it. SQM and QoS are router features.
    PrefKeepPingLowNote = "Keep ping low pings the first router past your line, or else the hosts in auto_limit_probe_hosts on the Advanced page, whose operators see those pings. A router with SQM or gaming QoS does this better, for every device.";
    /// Group title on Preferences > Gaming: Keep ping low (ping: the delay a game or call sees
    /// on the internet line).
    PrefPingGroup = "Ping";
    /// Group title: checking a torrent's files against their hashes (Force Re-Check).
    PrefChecking = "Checking";
    /// Preferences > Advanced > Trackers (a Rookparcel page): trackers that every new download
    /// gets besides its own.
    PageTrackers = "Trackers";
    /// Group title on that page.
    PrefTrackersGroup = "Trackers for New Downloads";
    /// Check box above a box of tracker addresses, one per line.
    PrefTrackersAppend = "Add these trackers to new downloads:";
    /// Check box above a field for a web address (https://...) of a text file that lists
    /// tracker addresses.
    PrefTrackersFromUrl = "Add the trackers of this list on the web (https):";
    /// Button: fetches the list from the web address now.
    PrefTrackersUpdate = "Update Now";
    /// Keep https:// as it is. "Private torrents" are torrents of private trackers.
    PrefTrackersNote = "One tracker per line; a blank line starts a new tier. The trackers are added after the torrent's own, never to private torrents, and not to torrents already in the list. The list on the web is read again once a day; whoever runs that address chooses its trackers, which then see your address and your public downloads.";
    /// The list's status line: nothing fetched yet.
    TrackersStatusNone = "The list has not been downloaded yet.";
    /// The list's status line. {count} is a number, {time} a date and time.
    TrackersStatusOk = "Trackers: {count}. Downloaded {time}.";
    /// The list's status line; {error} says why. Shown before TrackersStatusOk's text when an
    /// older list is still in use.
    TrackersStatusFailed = "The last download failed: {error}.";
    /// Error: the list's address is not an https:// address. Keep https:// as it is.
    TrackersErrHttps = "The list's address must start with https://";
    /// Error: what the address returned is not a list of tracker addresses (a web page, say).
    TrackersErrNotList = "the file is not a list of tracker addresses";
    /// Error: the file at the address holds no tracker address.
    TrackersErrEmpty = "the file holds no tracker address";
    /// Error in the typed list. Keep http://, https:// and udp:// as they are.
    TrackersErrLine = "Every line of the tracker list must be a tracker address that starts with http://, https:// or udp://";
    /// Error in the typed list: it names more trackers than are kept. {max} is a number (200).
    TrackersErrTooMany = "The tracker list can hold at most {max} trackers.";
    /// Logger line. {count} and {old} are numbers of trackers.
    TrackersLogChanged = "The tracker list from the web changed. Trackers: {count} (previously {old}).";
    /// Preferences > Advanced > Run Program (µTorrent 2.2.1 has this page): programs started
    /// when a torrent is added or finishes. Also the group's title on the page.
    PageRunProgram = "Run Program";
    /// Check box above a field for a command line (a program's path and its arguments).
    PrefRunAdded = "Run this program when a torrent is added:";
    /// Check box above a field for a command line (a program's path and its arguments).
    PrefRunFinished = "Run this program when a torrent finishes downloading:";
    /// Keep the %N %L %F %D %Z %T %I %J %K codes exactly as they are.
    PrefRunNote = "Write the program's path first, in double quotes if it has spaces, then its arguments. In the arguments you can use: %N name, %L label, %F path of the data, %D save folder, %Z size in bytes, %T tracker, %I info hash (v1), %J info hash (v2), %K torrent ID. The program is started directly, without a command shell.";
    /// "Web UI" is the program's web interface; keep the name.
    PrefRunSafetyNote = "Whoever can change these lines can run programs under your account. They can be changed only on this computer: never through a remote connection, and in the Web UI only from this computer with the current password.";
    /// Error: a Run Program check box is on and its field is empty.
    RunErrEmpty = "Enter the program to run, or clear the check box.";
    /// Error: the command line has an opening double quote without a closing one.
    RunErrQuote = "The command line has a double quote that is never closed.";
    /// Error. Keep %N as it is.
    RunErrProgram = "The program's path must not contain a code such as %N: only the arguments may.";
    /// Error: the program is a command shell told to run a string (cmd, PowerShell -Command,
    /// sh -c) and a code is in its arguments. Keep "cmd", "PowerShell", "-File" and "sh -c".
    RunErrShell = "A command shell (cmd, PowerShell without -File, sh -c) would run a torrent's name as commands: name the script itself instead.";
    /// Error: the command line is too long or has a line break in it.
    RunErrLong = "The command line is too long or has a line break in it.";
    /// Error (Web UI): someone tried to change the Run Program lines from another computer.
    RunErrRemote = "Run Program can be changed only on the computer that runs Rookparcel.";
    /// Logger line; {error} says why. The list in use stays as it was.
    TrackersLogRejected = "The tracker list from the web was not used: {error}.";
    /// Checks run at the system's background disk priority and wait while other programs use
    /// the disk.
    PrefCheckGently = "Check torrents gently (low priority, give way to other programs)";
    /// A check box with a number field beside it.
    PrefCheckRateLimit = "Limit checking to (MB/s):";
    /// A number field: how many checks run at once, each on its own drive.
    PrefActiveChecking = "Drives checked at once (one torrent per drive):";
    /// Group title.
    PrefDrives = "Drives";
    /// Disk work is tuned per drive by its detected type: a solid-state drive, a hard disk or
    /// a network share.
    PrefTuneForDrive = "Tune for the drive type (SSD, hard disk, network)";
    /// Group title: while a drive answers more slowly than usual.
    PrefDiskBusy = "When the Disk Is Busy";
    PrefDiskSlowDownloads = "Slow downloads down (disk writes)";
    /// Indented under "Slow downloads down (disk writes)": while that slows a download because
    /// its drive cannot keep up, the pieces come mostly in order.
    PrefDiskInOrder = "Download in order while the disk is too slow";
    PrefDiskSlowUploads = "Slow uploads down (disk reads)";
    /// drive_overrides is a setting's name: keep it.
    PrefDiskIoNote = "To correct a drive whose type is detected wrongly, set it in drive_overrides on the Advanced page.";
    /// The one line at the bottom of Preferences saying where help is (D55): pointing at a
    /// setting shows its help in the box above, F1 on a setting shows it beside the setting.
    PrefHelpHint = "Hover a setting for help, F1 for the guide";
    /// Preferences > Connection, group title: torrent traffic uses only the network adapter
    /// chosen below (a VPN, typically) and nothing else.
    PrefUseNetwork = "Use Only This Network";
    /// The drop-down of NetRuleOff, NetRuleVpn, NetRuleRange and the computer's network
    /// adapters by name.
    PrefNetworkRule = "Network:";
    /// The text box for an address range such as 10.2.0.0/16, used with NetRuleRange.
    PrefNetworkRange = "Address range:";
    PrefNetworkPause = "Pause torrents while this network is missing";
    /// The drop-down's first choice: no binding, any network may be used.
    NetRuleOff = "Any network (off)";
    /// Whatever adapter looks like a VPN tunnel (WireGuard, OpenVPN, the VPN app's own).
    NetRuleVpn = "Any VPN adapter";
    /// The addresses in the range typed below, on whatever adapter has them.
    NetRuleRange = "Address range (below)";
    /// An adapter the setting names that is not on the computer now; {name} is its name or id.
    NetAdapterMissing = "{name} (not connected)";
    /// {range} is what the user typed.
    PrefBadRange = "\"{range}\" is not an address range such as 10.2.0.0/16 or fd00::/8.";
    /// Preferences > UI Settings > When Adding Torrents: check box above a field of file name
    /// patterns such as *.lnk; Thumbs.db. Files with such names start unchecked (not downloaded)
    /// when a torrent is added.
    PrefExcludeNames = "Do not download files named:";
    /// Preferences > BitTorrent > IP Filter: check box above a field for a web address
    /// (https://...) of a block list, used instead of the file above. Keep https as it is.
    PrefIpFilterFromUrl = "Get the block list from this address (https):";
    /// The IP filter's status line for the list from the web. {count} is a number of rules (blocked
    /// address ranges), {time} a date and time.
    IpFilterStatusOk = "Rules: {count}. Downloaded {time}.";
    /// The IP filter's status line while "Get the block list from this address" is ticked and
    /// the address is empty.
    IpFilterStatusNoUrl = "Enter the address of the block list to download.";
    /// Error: what the web address returned is not a block list (a web page, say). ipfilter.dat,
    /// P2P and CIDR are format names: keep them.
    IpFilterErrNotList = "the file is not a block list in ipfilter.dat, P2P or CIDR format";
    /// Preferences > General, as in µTorrent 2.2.1: the group of what happens while a torrent
    /// downloads.
    PrefWhenDownloading = "When Downloading";
    /// Check box (µTorrent 2.2.1's text): a file still downloading is named like "film.mkv.!ut"
    /// until it is complete. Keep ".!ut" as it is; & marks the mnemonic.
    PrefAppendIncomplete = "Append .!&ut to incomplete files";
    /// Check box (µTorrent 2.2.1's text), under the one above: each file is made at its full
    /// size, with its disk space reserved, before it downloads. & marks the mnemonic.
    PrefPreallocate = "Pr&e-allocate all files";
    /// Preferences > BitTorrent, under "Enable uTP": what turning it off changes. Keep ping low
    /// is the name of a check box on the Gaming page (PrefKeepPingLow); 1 Gbit/s is a line speed.
    PrefUtpNote = "uTP gives way by itself when other traffic needs the line, and suits home and mobile connections. Unticked, Rookparcel uses TCP only: faster on lines of 1 Gbit/s or more, but torrents no longer give way to other traffic by themselves (a speed limit or Keep ping low does that), and peers that accept only uTP cannot connect.";

    // ---- RSS Downloader

    RssTitle = "RSS Downloader";
    RssAddFeed = "Add RSS Feed";
    RssEditFeed = "Edit RSS Feed";
    RssFeedUrl = "Feed &URL:";
    RssAlias = "Custom &Alias:";
    RssSubscription = "Subscription";
    RssNoAuto = "Do &not automatically download all items";
    RssAuto = "Automatically &download all items published in feed";
    RssSmartAuto = "Use &smart episode filter";
    RssNoUrl = "Please enter the URL of the feed.";
    RssFeeds = "Feeds";
    RssFeedsAdd = "&Add...";
    RssFeedsEdit = "&Edit...";
    RssFeedsRemove = "Remo&ve";
    RssFeedsUpdate = "&Update";
    RssFilterAdd = "Add";
    RssFilterRemove = "Remove";
    RssFilterUp = "Up";
    RssFilterDown = "Down";
    RssName = "Name:";
    RssFilter = "Filter:";
    /// Titles matching this are skipped.
    RssNot = "Not:";
    RssSaveIn = "Save in:";
    RssFeed = "Feed:";
    RssQuality = "Quality:";
    RssEpisodes = "Episode number:";
    RssMinInterval = "Minimum interval:";
    RssLabel = "Label:";
    RssMatching = "Matching items in the feeds:";
    /// An example of the episode number syntax; keep 1x12-14.
    RssEpisodesExample = "[ex. 1x12-14]";
    RssSmart = "S&mart ep. filter";
    RssHighPriority = "Give download &highest priority";
    RssPaused = "Add torrent in &paused state";
    RssClearHistory = "&Clear History";
    RssTabFilters = "Filters";
    RssTabHistory = "History";
    RssColFilter = "Filter";
    RssAllFeeds = "All Feeds";
    /// {count} is the number of feeds.
    RssFeedCount = "Feeds: {count}";
    RssPickSaveDir = "Select the folder to save the downloads in";

    // ---- The Web UI (rookparcel-nox): the page, its dialogs and its Preferences

    WebUserName = "User name";
    WebPassword = "Password";
    WebLogIn = "Log in";
    WebLogOut = "Log out";
    WebWrongLogin = "Wrong user name or password.";
    WebCategories = "Categories";
    /// Short toolbar buttons.
    WebAdd = "Add";
    WebAddUrl = "Add URL";
    WebUp = "Up";
    WebDown = "Down";
    WebRss = "RSS";
    /// Ends the phone's selection mode.
    WebDone = "Done";
    WebEndSelection = "End the selection";
    WebMore = "More";
    WebSearch = "Search";
    WebSearchTorrents = "Search torrents";
    WebCloseDetails = "Close details";
    WebActions = "Actions";
    WebDetails = "Details";
    WebPrefPages = "Preference pages";
    WebConnecting = "Connecting…";
    /// {secs} seconds.
    WebReconnecting = "Disconnected, reconnecting in {secs} s";
    WebNoMatch = "No torrents match.";
    WebNoTorrents = "No torrents. Add one with the toolbar.";
    /// The status bar: {count} torrents selected.
    WebSelected = "Selected: {count}";
    WebSortBy = "Sort By";
    WebSortDescending = "Sort Descending";
    WebResetColumns = "Reset Columns";
    /// Why a menu item is grey.
    WebNotFromBrowser = "not from a browser";
    WebSetLocation = "Set Download Location\n\nMove the selected torrents' files to this folder on the server:";
    WebPiecesSummary = "Pieces: {count}. Complete: {done}.";
    WebPiecesSummaryDownloading = "Pieces: {count}. Complete: {done}. Downloading: {downloading}.";
    /// A piece's tooltip.
    WebBlocksDone = "Blocks complete: {done} of {count}";
    WebRssItems = "Items";
    /// A feed that is switched off.
    WebFeedDisabled = "{name} (disabled)";
    WebFeedNotSaved = "The feed could not be saved.";
    WebRssSaveIn = "Save in (a folder on the server; empty for the default download folder):";
    /// A password field left empty keeps the password.
    WebUnchanged = "(unchanged)";
    WebPrefsNotApplied = "The preferences could not be applied.";
    WebApplied = "Applied.";
    WebPropsNotSet = "The properties could not be set.";
    /// Preferences > Web UI.
    WebListenAddress = "Listening address:";
    WebBypassLocal = "Bypass authentication for clients on localhost";
    WebHostHeader = "Enable Host header validation";
    WebDomains = "Server domains (separate multiple entries with a semicolon):";
    WebCsrf = "Enable Cross-Site Request Forgery (CSRF) protection";
    WebBanAfter = "Ban client after consecutive failures:";
    WebBanFor = "Ban for (seconds):";
    WebSessionTimeout = "Session timeout (seconds):";
    PrefConnectivity = "Connectivity";
    PrefSecurity = "Security";
    PrefAltRates = "Alternative Rate Limits";
    /// {path} is the block list used when the field is empty.
    PrefIpFilterEmptyPath = "An empty path loads {path}.";
    PrefDesktopOnly = "File associations and autostart belong to the desktop client.";
    PrefAdvancedNoteWeb = "libtorrent setting names; changed values are shown in bold. Values are applied with OK or Apply.";
    PrefNoUsername = "Please enter a user name.";
    PrefNeedCurrentPassword = "Enter the current password to change the login or the Web UI's security settings.";
    /// "Bearer" and the header name are protocol words: keep them as they are.
    WebApiKeyEnabled = "Accept an API key (Authorization: Bearer)";
    /// A password field: left empty, the key stays as it is.
    WebApiKey = "API key (at least 16 characters):";
    WebAuthSubnets = "Bypass authentication for clients in these subnets (such as 192.168.1.0/24; separate multiple entries with a semicolon):";
    /// {count} is the shortest length taken.
    PrefApiKeyShort = "API key too short. Minimum length in characters: {count}.";
    /// {entry} is the entry of the subnet list that does not parse.
    PrefBadSubnet = "\"{entry}\" is not an IP address or a subnet (such as 192.168.1.0/24).";
    /// {count} is the number of hours in a week.
    SettingBadSchedule = "expected hours: {count}, each 0 (full speed), 1 (turn off), 2 (limited) or 3 (seeding only)";
    /// Preferences > UI Settings > Display Options in the Web UI (D63): the page's colours.
    PrefTheme = "Theme:";
    /// The same list, chosen for one browser only.
    PrefThemeBrowser = "Theme in this browser:";
    /// The browser-only list's first entry: use the server's theme.
    ThemeFollowServer = "Server default";
    /// The default theme: light or dark as the browser or system is set.
    ThemeSystem = "System (light or dark)";
    ThemeLight = "Light";
    ThemeDark = "Dark";
    /// A near-black theme.
    ThemeMidnight = "Midnight";
    /// A blue-grey theme.
    ThemeSlate = "Slate";
    /// The Solarized palette (a proper name) on its dark and light bases.
    ThemeSolarizedDark = "Solarized Dark";
    ThemeSolarizedLight = "Solarized Light";
    ThemeHighContrast = "High Contrast";
    /// The program's own colours, named after its icon, the postal rook: the bird (a crow), as a
    /// mail courier, not the chess piece.
    ThemePostalRook = "Postal Rook";
    /// The phone toolbar's More menu: the theme submenu.
    WebTheme = "Theme";
    PrefBadTheme = "A theme name is 1 to 40 lower-case letters, digits and dashes.";
    /// Under the Windows program's Theme drop-down when this Windows cannot show dark mode.
    PrefThemeUnavailable = "This Windows cannot show the dark theme; the light one is used.";
    /// Preferences > UI Settings in the three GUIs (D91): the icon pack in use.
    PrefIconPack = "Icons:";
    /// The Icons list's first entry: Rookparcel's own icons.
    IconPackBuiltIn = "Built-in";
    /// Copy Magnet Link when the browser does not let the page use the clipboard (a page not
    /// opened over https or from this computer): a small window shows the links, selected, to
    /// copy with Ctrl+C.
    CopyMagnetManual = "Copy the link below:";
    /// A change of tags the server refused or did not answer (D76): adding, removing, making or
    /// deleting a tag.
    WebTagsNotSet = "The tags could not be changed.";

    // ---- Create New Torrent: choices and errors

    /// Piece size: pick one from the total size.
    CreateAutoDetect = "(auto detect)";
    CreateHybrid = "Hybrid (v1 + v2)";
    CreateV1 = "v1";
    CreateV2Only = "v2 only";
    CreateNoSource = "Please select a file or a directory to create the torrent from.";
    CreateNoName = "The source has no usable name.";
    /// {path} is a file or folder.
    CreateNoFiles = "{path}: no files to put in the torrent (empty, or all skipped).";
    CreateDoesNotLoad = "The new torrent does not load: {error}";
    CreateNotUnicode = "{path}: the name is not valid Unicode";

    // ---- Torrent Properties: errors

    PropsBadUploadRate = "The maximum upload rate must be a whole number from 0 to {max}.";
    PropsBadDownloadRate = "The maximum download rate must be a whole number from 0 to {max}.";
    PropsBadUploadSlots = "The number of upload slots must be a whole number from 0 to {max}.";
    PropsBadRatio = "The minimum ratio must be a whole number from 0 to {max}.";
    PropsBadSeedTime = "The minimum seeding time must be a whole number from 0 to {max}.";
    PropsBadNumber = "The value must be a whole number from 0 to {max}.";
    PropsBadTracker = "\"{line}\" is not a tracker URL (http://, https:// or udp://).";

    // ---- Options > Auto Shutdown

    ShutdownDisabled = "&Disabled";
    ShutdownQuitDownloads = "&Quit When Downloads Complete";
    ShutdownQuitEverything = "Quit When &Everything Completes";
    ShutdownStandbyDownloads = "&Standby When Downloads Complete";
    ShutdownStandbyEverything = "Standby &When Everything Completes";
    ShutdownHibernateDownloads = "&Hibernate When Downloads Complete";
    ShutdownHibernateEverything = "Hibernate When E&verything Completes";
    ShutdownShutDownDownloads = "Shut Down When D&ownloads Complete";
    ShutdownShutDownEverything = "Shut Down When Everything &Completes";
    /// The four texts below: what to do when one torrent completes (MenuWhenDone).
    ShutdownQuit = "&Quit Rookparcel";
    ShutdownStandby = "&Standby";
    ShutdownHibernate = "&Hibernate";
    ShutdownShutDown = "Shut Do&wn";
    /// In the status bar and Options > Auto Shutdown: {action} is one of the four above, {name}
    /// a torrent.
    ShutdownWhenDone = "{action} when done: {name}";

    // ---- The scheduler

    /// Days of the week, short, Monday first.
    DayMon = "Mon";
    DayTue = "Tue";
    DayWed = "Wed";
    DayThu = "Thu";
    DayFri = "Fri";
    DaySat = "Sat";
    DaySun = "Sun";
    SchedFullSpeed = "Full speed";
    SchedLimited = "Limited";
    SchedTurnOff = "Turn off";
    SchedSeedingOnly = "Seeding only";
    /// The status bar while the scheduler limits the session.
    SchedStatusLimited = "Scheduler: limited";
    SchedStatusOff = "Scheduler: turned off";
    SchedStatusSeedingOnly = "Scheduler: seeding only";

    // ---- Add New Torrent

    /// {selected} and {total} are sizes like "1.20 GB".
    AddSizeSelected = "{selected} of {total} selected";
    /// Torrent Options check box: as Torrent menu > Advanced > Download in Sequential Order.
    AddSequential = "Download in se&quential order";
    /// Torrent Options check box: as Torrent menu > Advanced > Download First and Last Pieces
    /// First.
    AddFirstLast = "Download &first and last pieces first";

    // ---- .torrent folders (Logger lines)

    /// {name} is a torrent's name, {path} a file.
    FoldersStored = "{name}: .torrent stored as {path}";
    FoldersStoreFailed = "{name}: could not store the .torrent in {dir}: {error}";
    FoldersNotLoaded = "{path}: not loaded: {error}";
    FoldersMoved = "{name}: .torrent moved to {path}";
    FoldersMoveFailed = "{name}: could not move the .torrent to {dir}: {error}";
    FoldersLoadedRenamed = "{name}: loaded from {path}, renamed to {to}";
    FoldersLoadedDeleted = "{name}: loaded from {path}, deleted";
    FoldersLoadedKept = "{name}: loaded from {path}, which could not be renamed or deleted: {error}";

    // ---- Preferences > Advanced: errors

    /// {value} is what was typed.
    SettingNotBool = "expected true or false, not \"{value}\"";
    SettingOutOfRange = "{value} is outside {min}..{max}";
    SettingNotNumber = "\"{value}\" is not a number";
    /// {options} lists the choices.
    SettingNotOneOf = "\"{value}\" is not one of {options}";
    /// {name} is a setting's name.
    SettingUnknown = "unknown setting \"{name}\"";

    // ---- RSS

    RssDisabled = "Disabled";
    /// {error} is a network or feed error.
    RssError = "Error: {error}";
    /// {time} is a date and time, {count} the number of items in the feed.
    RssUpdated = "Updated {time}, items: {count}";
    RssNotUpdated = "Not updated yet";
    /// A filter's minimum interval that is not in the list.
    RssSeconds = "{secs} s";
    /// Quality: any.
    RssQualityAll = "All";
    /// The name of a filter just added.
    RssNewFilter = "New filter";
    RssInterval0 = "0 (Ignore)";
    RssInterval2h = "2 hours";
    RssInterval5h = "5 hours";
    RssInterval10h = "10 hours";
    RssInterval12h = "12 hours";
    RssInterval1d = "1 day";
    RssInterval2d = "2 days";
    RssInterval3d = "3 days";
    RssInterval4d = "4 days";
    RssInterval1w = "1 week";
    RssInterval2w = "2 weeks";
    RssInterval3w = "3 weeks";
    RssInterval1mo = "1 month";
    /// Logger lines; {name} is a feed's name, {title} an item's title.
    RssLogError = "RSS: {name}: {error}";
    RssLogDownloading = "RSS: {name}: downloading {title}";
    RssLogDownloadFailed = "RSS: could not download {title}: {error}";
    /// {url} is a web address.
    RssErrRedirect = "{url}: unsupported redirect";
    RssErrNotTorrent = "{url}: not a .torrent file";
    RssErrFeedRedirect = "{url}: redirected away from the feed";
    RssErrNotFeed = "{url}: not an RSS or Atom feed";

    // ---- The toolbar's search box (it filters the torrent list by name)

    /// The empty search box's grey hint.
    SearchCue = "Search torrent names";

    // ---- The Files tab's quick filter (D50)

    /// The empty filter box's grey hint, at the Files tab's top right.
    FilesFilterCue = "Filter files";
    /// Beside the filter box while it filters: {shown} files listed of the torrent's {total}.
    FilesFilterCount = "Files: {shown} of {total}";
    /// The tooltip of the × that empties the filter box (Win32; GTK's search entry has its own).
    FilesFilterClear = "Clear the filter (Esc)";

    // ---- The Files tab's folder tree (D62)

    /// The toggle button beside the filter box: on, the files show in their folders.
    FilesTree = "Tree view";
    /// The same toggle as a checked item of the Files tab's right-click menu.
    MenuFilesTree = "&Tree View";
    /// The toggle's tooltip and help text.
    FilesTreeTip = "Show the files in their folders, as Add New Torrent does; off: one list of paths";

    // ---- The Files tab's piece bars (D84)

    /// A checked item of the Files tab's right-click menu: on, each file gets a bar of its
    /// pieces, filled where they are downloaded.
    MenuFilesPieceBars = "Show &Piece Bars";
    /// The title of that bar's column.
    ColPieceBar = "Pieces";

    // ---- The View button over the Files and Peers tabs

    /// A button at the strip's left end (Win32): a ▾ follows it, and a click opens a menu of
    /// the tab's display options (Tree View, Show Piece Bars; Resolve Countries).
    DetailView = "View";
    /// Its tooltip.
    DetailViewTip = "Display options for this tab";
    /// The torrent list's column headers' tooltip: what a click and a right-click on them do
    /// (the right-click menu is the same as Options > Columns; macOS: View > Columns).
    HeaderTip = "Click to sort, right-click to choose columns";

    // ---- File > Import: torrents from another client; {client} is qBittorrent or µTorrent

    MenuImportQbt = "Import from &qBittorrent...";
    MenuImportUt = "Import from &µTorrent...";
    /// The folder picker's title when the client's usual folder is not there.
    ImportPickFolder = "Select the {client} folder";
    ImportRunning = "{client} is running. Close it, then import again: it rewrites its files when it exits.";
    ImportNoneFound = "No {client} torrents were found in {dir}.";
    /// The question before importing; {count} is a number.
    ImportConfirm = "Import from {client}? (Torrents: {count})\n\nThe data stays where it is and {client}'s files are not changed. Torrents already in the list are left out.";
    /// The answer after importing; {added} is a number.
    ImportDone = "Torrents added from {client}: {added}.";
    /// Follows ImportDone when some were not imported; {skipped} is a number.
    ImportLeftOut = "Skipped: {skipped}. See the Logger tab for details.";
    /// Logger lines; {name} is a torrent's name.
    LogImported = "Imported from {client}: {name}";
    LogImportSkipped = "Not imported from {client}: {name}: {reason}";
    /// Reasons a torrent is not imported.
    ImportInList = "already in the list";
    ImportNoTorrentFile = "its .torrent file is missing";
    ImportBadRecord = "its resume record cannot be read";
    ImportBadTorrent = "its .torrent file cannot be read: {error}";

    // ---- File > Export/Import (D109): a profile's settings and torrent list as a zip file

    /// The File menu's submenu holding the items below and the two Import from items above.
    MenuBackup = "&Export/Import";
    MenuExportBackup = "&Export Backup...";
    MenuImportBackup = "&Import Backup...";
    /// The export dialog: its title, the text above the box, the box and the note below it.
    BackupExportTitle = "Export Backup";
    BackupExportIntro = "Saves this profile's settings and torrent list in a zip file, to import on another computer, on another system or into another copy of Rookparcel. The downloaded files are not in it. The files in the zip are text you can read and edit.";
    BackupExportSecrets = "Include &passwords and keys";
    BackupExportSecretsNote = "Passwords and keys are written in plain text: anyone who has the file can read them. Without them, you type them again after the import.";
    /// The button that opens the save picker, and the picker's title.
    BackupExportSave = "&Save...";
    BackupExportSaveTitle = "Save Backup As";
    /// While the engine writes every torrent's state before it is read.
    BackupExportWorking = "Saving the torrents' state...";
    /// {count} is a number, {path} the zip file.
    BackupExportDone = "Saved the settings and torrent list to {path}. Torrents: {count}.";
    BackupExportFailed = "The backup could not be saved: {error}";
    /// The import wizard's title and its first page.
    ImportBackupTitle = "Import Backup";
    ImportFromWhere = "Where is the backup?";
    ImportSourceFile = "A backup &file (.zip)";
    ImportSourceFileNote = "Made with File > Export/Import > Export Backup... by Rookparcel on Windows, Linux or macOS.";
    /// Shown outside the Store version when the Store version's files are on this computer.
    ImportSourceStore = "The &Microsoft Store version of Rookparcel on this computer";
    ImportSourceStoreNote = "It keeps its settings and torrents apart from this copy's. Close it first.";
    /// Shown in the Store version.
    ImportSourceRegular = "The &regular Windows version (installed with setup, or from the zip)";
    ImportSourceElsewhere = "&Another computer or system";
    /// The page after "The regular Windows version" (Store version).
    ImportGuideRegular = "1. Start the regular Rookparcel.\n2. Choose File > Export/Import > Export Backup... and save the zip file.\n3. Close it, return here and click Choose the Backup.";
    /// The page after "Another computer or system".
    ImportGuideElsewhere = "On the other computer, choose File > Export/Import > Export Backup... in Rookparcel and save the zip file. Bring it here (a USB stick, a shared folder, an email), then choose Choose the Backup. Backups from Windows, Linux and macOS all work: the next steps move their folders to this computer's.";
    /// A button opening the guide on the wiki, in the user's language when it has one.
    ImportGuideMore = "More &Help";
    /// The button that opens the file picker, and the picker's title.
    ImportChooseZip = "&Choose the Backup...";
    ImportOpenTitle = "Open Backup";
    /// The Store version's profiles, when it has more than one.
    ImportStoreProfile = "Profile:";
    ImportStoreRunning = "The Microsoft Store version of Rookparcel is running. Close it (also from the notification area), then try again: it rewrites its files when it exits.";
    /// Above the list of problems in a backup that cannot be imported.
    ImportRefused = "This backup cannot be imported, and nothing was changed. Each problem below names its file and line. Fix those files in the zip (any text editor will do, or ask someone, or an AI, to fix them with this list), then import it again.";
    /// Above the warnings of a backup that can be imported.
    ImportWarnings = "Rookparcel can import this backup. Check these first:";
    ImportCopyReport = "&Copy Report";
    /// What the backup is; {version} is Rookparcel's version, {os} Windows, Linux or macOS,
    /// {date} the date it was made, {count} a number.
    ImportAbout = "Made by Rookparcel {version} on {os}, {date}. Includes settings. Torrents: {count}.";
    /// Follows ImportAbout for a backup of the Store version.
    ImportAboutStore = "From the Microsoft Store version.";
    /// Follows ImportAbout for a backup of a named profile; {name} is its name.
    ImportAboutProfile = "Profile: {name}.";
    /// The folders page: its text, its columns, its button and its problems.
    ImportPathsIntro = "The backup's folders are on another system, or not on this computer. Choose where each one is here: the folders inside it follow.";
    ImportPathsFrom = "In the backup";
    ImportPathsTo = "On this computer";
    /// A column: how many settings and torrents use the folder.
    ImportPathsUses = "Used by";
    ImportPathsBrowse = "Bro&wse...";
    /// {folder} is a folder of the backup.
    ImportPathsNeeded = "Choose a folder on this computer for {folder}.";
    ImportPathsNotFull = "{folder} is not a full path on this computer.";
    /// A folder of the same system that is not there now (a drive not plugged in).
    ImportPathsAbsent = "Not on this computer now (a drive that is not plugged in?): kept unless you choose another folder.";
    /// The last page: how to import, and its three choices.
    ImportHow = "How should it be imported?";
    ImportAddOnly = "&Add its torrents to this list";
    ImportAddOnlyNote = "This profile's settings stay as they are. Torrents already in the list are left out.";
    ImportNewProfile = "Make a &new profile from it";
    ImportNewProfileNote = "This profile stays as it is. The new one starts in a window of its own and is in File > Profiles.";
    ImportReplace = "&Replace this profile with it";
    ImportReplaceNote = "Rookparcel restarts, and this profile's settings and torrent list are replaced. The ones it has now are kept in a folder beside them.";
    /// {name} is a profile's name.
    ImportProfileExists = "There is a profile named {name} already.";
    /// The last page's button that imports.
    ImportGo = "&Import";
    /// The questions before the import; {count} is a number, {name} a profile's name.
    ImportConfirmAdd = "Add from backup? (Torrents: {count})";
    ImportConfirmNew = "Make the profile {name} from the backup and start it?";
    ImportConfirmReplace = "Replace this profile with the backup? Rookparcel restarts to do it.";
    /// Follows each question.
    ImportChecked = "Rookparcel checks the torrents' files before they resume, as after any import. Their files are expected in:";
    /// The answers after the import; {added} and {count} are numbers, {name} a profile's name.
    ImportBackupDone = "Torrents added from the backup: {added}.";
    ImportNewDone = "The profile {name} was made from the backup.";
    ImportBackupFailed = "The backup could not be imported: {error}";
    /// Logger lines; {name} is a torrent's name.
    LogImportedBackup = "Imported from the backup: {name}";
    LogImportSkippedBackup = "Not imported from the backup: {name}: already in the list";
    /// Help > What's New's page for backups: its title and text.
    NewBackupTitle = "Backups";
    NewBackupText = "File > Export/Import saves this profile's settings and torrent list in a zip file and brings them back: on another computer, on Windows, Linux or macOS, or between the Microsoft Store version and the regular one. The import checks every file first and changes nothing if one is wrong.";
    /// Help > What's New's page for the 58 new languages (D110): its title and text. Under it is
    /// the Language choice; its first entry follows the system's language.
    NewLanguagesTitle = "More languages";
    NewLanguagesText = "Rookparcel now speaks 93 languages, 58 of them new: from Hindi, Bengali and Urdu to Swahili, Icelandic and Georgian. Choose yours below. The first choice follows the system's language.";
    /// What’s New and scheduler help. Space is the key on the keyboard.
    NewSchedulerKeys = "In the scheduler table, use the arrow keys to select an hour and Space to change its mode.";
    /// What's New's page under the title ShutdownTitle; it names MenuAdvanced and MenuWhenDone.
    NewWhenDoneText = "Right-click a torrent and choose Advanced, When This Download Completes to quit Rookparcel or to put the computer on standby, hibernate it or shut it down when that one download is done, whatever the others do.";
    /// At the start after Replace this profile; {folder} is where the replaced files went.
    RestoreDone = "The backup was restored. The settings and torrent list from before are in {folder}.";
    /// At the start after Replace this profile, when moving the files did not finish.
    RestoreFailed = "Restoring the backup did not finish: {error}\n\nNothing else is changed until it does. Close what may hold the files (a file manager, a backup or antivirus scan), then start Rookparcel again.";

    // ---- Torrent search through the user's Prowlarr or Jackett (Torznab search sources)

    /// The search window's title and the toolbar button's tooltip.
    SearchTitle = "Search Torrents";
    /// The Web UI toolbar button that opens the search window (short).
    SearchFind = "Find";
    /// The empty query box's grey hint.
    SearchQueryCue = "Search with Prowlarr or Jackett";
    /// The category list: Newznab's main categories.
    SearchAllCategories = "All categories";
    SearchCatMovies = "Movies";
    SearchCatAudio = "Audio";
    /// Software and games for computers.
    SearchCatPc = "PC";
    SearchCatTv = "TV";
    SearchCatBooks = "Books";
    SearchCatOther = "Other";
    /// The source list's first choice: search every enabled source.
    SearchAllSources = "All sources";
    /// Result list columns (Name, Size, Seeds and Peers are the torrent list's).
    SearchColCategory = "Category";
    /// How long ago the indexer published the torrent.
    SearchColAge = "Age";
    /// Which search source returned the result.
    SearchColSource = "Source";
    /// A source's status line; {source} is its name.
    SearchSearching = "{source}: searching...";
    /// {count} is a number.
    SearchFound = "{source} — results: {count}";
    /// {error} is the reason, often in English.
    SearchFailed = "{source}: {error}";
    SearchStopped = "{source}: stopped";
    /// {count} is a number.
    SearchResultCount = "Results: {count}";
    SearchNoSources = "No search sources yet: add your Prowlarr or Jackett under Manage Sources.";
    /// A torrent added from the results; {name} is its name.
    SearchAdded = "Added: {name}";
    /// Adding a result refused: the .torrent or magnet its link gave has another info-hash than
    /// the result; {url} is the link (may be empty).
    SearchErrHashMismatch = "{url}: not the torrent of this result (its info-hash differs)";
    SearchManage = "Manage Sources...";
    /// The window listing the search sources.
    SearchSourcesTitle = "Search Sources";
    /// Asks the source for its categories, to check its URL and API key.
    SearchTest = "Test";
    SearchTesting = "{source}: testing...";
    /// {count} is a number.
    SearchTestOk = "{source}: OK. Categories: {count}";
    SearchAddSource = "Add Search Source";
    SearchEditSource = "Edit Search Source";
    SearchSourceName = "Name:";
    /// Torznab is the protocol's name: do not translate it.
    SearchSourceUrl = "Torznab URL:";
    /// Keep the URLs as they are.
    SearchSourceUrlHint = "Prowlarr: http://host:9696/1/api (one per indexer). Jackett: http://host:9117/api/v2.0/indexers/all/results/torznab/";
    SearchSourceKey = "API key:";
    /// The empty API key box's grey hint when editing a source: the stored key stays.
    SearchSourceKeyKept = "Unchanged";
    SearchSourceEnabled = "Search this source";
    SearchNoUrl = "Enter the source's Torznab URL.";
    /// {name} is a search source's name.
    AskRemoveSource = "Remove the search source {name}?";
    /// The Web UI asks for its own password before a source is added or its address changed.
    WebSearchPassword = "Current Web UI password:";
    WebSearchNeedPassword = "Enter the current Web UI password to add a search source or change its URL or API key.";

    // Search (Win32)

    /// The toolbar search box's drop-down: typing filters the torrent list by name.
    SearchFilterTorrents = "Filter torrents";
    /// The toolbar search box's grey hint when Enter searches one source; {source} is its name.
    SearchCueSource = "Search {source}";
    /// The toolbar search box's grey hint when Enter searches every source.
    SearchCueAll = "Search all sources";
    /// The tooltip of the arrow beside the toolbar search box, which opens its drop-down.
    SearchModeTip = "Filter the list or search your sources";

    // The search helper (D51): Jackett, downloaded at the user's click

    /// The search source the search helper adds. Keep the brackets with "all" translated in them: it
    /// searches all its sites.
    SearchHelperSource = "Search helper (all)";
    /// The button in Search Sources. Jackett is the program's name: do not translate it.
    SearchHelperGet = "Get the Search Helper (Jackett)...";
    SearchHelperChecking = "Looking for the newest search helper...";
    /// The box before the download. Keep "GPL-2.0" and the address as they are. {version} is
    /// the release (v0.24.3009), {size} its size (57.0 MB), {folder} where it goes.
    SearchHelperConfirm = "The search helper is Jackett, a separate program by its own authors under the GPL-2.0 licence, downloaded from github.com/Jackett/Jackett ({version}, {size}).\n\nIt goes into {folder} and runs on this computer only, only while you search. You then pick the public sites it searches.\n\nDownload it now?";
    /// {version} is the release (v0.24.3009).
    SearchHelperDownloading = "Downloading the search helper {version}...";
    /// {error} is the reason, often in English.
    SearchHelperDownloadFailed = "Could not get the search helper: {error}";
    SearchHelperNotInstalled = "The search helper is not installed.";
    /// {error} is the reason, often in English.
    SearchHelperFailed = "The search helper did not start: {error}";
    SearchHelperStarting = "Starting the search helper...";
    /// The button that opens the list of the helper's public sites.
    SearchHelperSites = "Pick Sites...";
    SearchHelperSitesTitle = "Search Helper Sites";
    SearchHelperSitesHint = "Tick the public sites the search helper searches; nothing is ticked for you. For private sites and their logins, open the helper's own page.";
    /// A column of the sites list: the site's language.
    SearchHelperColLanguage = "Language";
    /// A column of the sites list: public, semi-private or private.
    SearchHelperColType = "Type";
    /// A column of the sites list: why a site cannot be ticked.
    SearchHelperColNote = "Note";
    /// FlareSolverr is a program's name: do not translate it.
    SearchHelperNeedsFlaresolverr = "Needs FlareSolverr, which the helper does not include";
    SearchHelperSaving = "Setting up the sites...";
    /// {errors} lists the sites and their errors, one per line.
    SearchHelperSitesFailed = "Some sites could not be set up:\n{errors}";
    /// {count} is a number.
    SearchHelperSitesDone = "Search helper: sites selected: {count}.";
    SearchHelperOpenPage = "Open the Helper's Page";
    /// {password} is the generated password, shown so it can be typed on the page.
    SearchHelperPagePassword = "The helper's page opens in your browser. It asks for this password (copied to the clipboard):\n\n{password}";
    SearchHelperUpdate = "Update the Search Helper";
    /// {version} is the release (v0.24.3009).
    SearchHelperUpToDate = "The search helper is up to date ({version}).";
    /// {current} and {version} are releases, {size} the download's size.
    SearchHelperUpdateConfirm = "Update the search helper from {current} to {version} ({size})?";
    SearchHelperRemove = "Remove the Search Helper";
    /// {folder} is the folder deleted.
    SearchHelperRemoveConfirm = "Remove the search helper and its search source? Its folder is deleted:\n{folder}";
    /// The status line after an install or update; {version} is the release.
    SearchHelperInstalled = "Search helper {version} is installed.";
    SearchHelperRemoved = "The search helper was removed.";
    // The search helper in the Web UI (D51): it runs on the server, the browser may be elsewhere
    /// The download makes the server download and run a program: the Web UI asks for its password.
    WebHelperNeedPassword = "Enter the current Web UI password to download and run the search helper.";
    /// Manage Sources in a browser on another computer: the helper listens on the server only.
    WebHelperPageHostOnly = "The helper's own page opens only in a browser on the computer Rookparcel runs on, where the helper listens.";
    /// After "Open the Helper's Page": a link to the page and the password follow.
    WebHelperPagePassword = "The search helper runs. Its page asks for this password:";
    WebHelperBusy = "The search helper is busy with another step; try again when it is done.";
    /// A download or a step the user cancelled.
    WebHelperCancelled = "Cancelled.";
    // ---- Options > Setup Guide (D53): a few questions at a profile's first start
    /// The guide's window title.
    GuideTitle = "Setup Guide";
    /// Above each page's title; {step} and {count} are numbers.
    GuideStep = "Step {step} of {count}";
    /// The guide's buttons; Skip closes it and keeps the default settings.
    GuideBack = "< &Back";
    GuideNext = "&Next >";
    GuideFinish = "&Finish";
    GuideSkip = "&Skip";
    /// Page 1: the download folder.
    GuideSimple = "Simple setup";
    GuidePageDownloads = "Where downloads go";
    GuideDownloadsText = "Choose a download folder and select Finish to keep the other settings. Select Advanced for more options.";
    /// Page 2: the router's connection table.
    GuidePageRouter = "Your router";
    GuideRouterText = "Every connection to a peer takes a place in your router's connection table, and DHT and uTP add many short ones. When a small table fills up, the router drops connections, slows down the whole house or restarts. Older routers and the basic boxes of internet providers have small tables.";
    /// The question above the two answers below.
    GuideRouter = "Which router do you have?";
    GuideRouterModern = "Modern (bought after about 2015), or not sure";
    GuideRouterOlder = "Older, or the internet provider's basic box";
    /// {total}, {per_torrent} and {per_second} are numbers.
    GuideRouterNote = "The older choice lowers the connections to {total} in all, {per_torrent} per torrent and {per_second} new ones a second: a starting point that Preferences > Bandwidth and Advanced change later. For games and calls, Keep ping low holds the speeds down while the line is busy.";
    /// Page 3: smart disk I/O.
    GuidePageDisks = "Your disks";
    GuideDisksText = "Smart disk I/O keeps the computer responsive while Rookparcel reads and writes: checks run at the system's background priority, each drive is tuned for its type, and transfers slow down while a disk answers slowly. Checks take longer while something else uses the disk.";
    GuideSmartDisk = "Use smart disk I/O";
    GuideDisksNote = "Per-drive tuning is on from the start; the box adds gentle checks and the slow-down while a disk is busy. Preferences > Gaming sets each one.";
    /// Page 4: starting with the system and opening .torrent files and magnet: links.
    GuidePageComputer = "This computer";
    GuideComputerText = "Rookparcel can start when you sign in, and open .torrent files and magnet: links from your browser and file manager. Preferences > General changes this later.";
    /// Page 3 (before the disks): which transports to use. uTP and TCP are protocol names:
    /// keep them.
    GuidePageConnection = "Your connection";
    GuideConnectionText = "Rookparcel reaches peers over TCP and over uTP. uTP gives way by itself when your browsing, calls or games need the line; TCP gets the most out of very fast lines.";
    /// The question above the two answers below. 4G/5G are mobile networks; 1 Gbit/s a line speed.
    GuideConnection = "What kind of connection is this?";
    GuideConnectionHome = "Home, office or mobile (4G/5G): uTP and TCP";
    GuideConnectionFast = "Fiber of 1 Gbit/s or more, or a server: TCP only";
    /// Keep ping low is a check box on Preferences > Gaming (PrefKeepPingLow).
    GuideConnectionNote = "In our tests uTP was as fast as TCP on a home line of several hundred Mbit/s, while on 1 Gbit/s server lines TCP was 1.5 to 2 times faster. On a line that loses packets, as some mobile and Wi-Fi links do, uTP slows down far more than TCP: if downloads stay slow there, try TCP only. TCP only does not give way to other traffic by itself (a speed limit or Keep ping low does that), and peers that accept only uTP cannot connect. Preferences > BitTorrent > Enable uTP changes this later.";
    // ---- What's New (D105): after an update, the new features worth a look, once
    /// The window's title.
    WhatsNewTitle = "What's New";
    /// Above each page's title: the version that brought the feature ({version}: 1.3.16).
    WhatsNewVersion = "New in version {version}";
    /// 1.3.28: the optional Selected Size column in the torrent list.
    NewSelectedSizeText = "Size now counts all files in the torrent. To see the total for just the files you chose to download, right-click a column header and turn on Selected Size.";
    /// 1.3.16: downloads in order while the disk is too slow (Preferences > Gaming).
    NewDiskOrderTitle = "Slow disks can download in order";
    NewDiskOrderText = "While a drive cannot keep up with a download, its torrents can fetch their pieces mostly in order. A memory card or USB stick then writes much faster, and a hard disk seeks less. It stays off unless you tick the box below, here or in Preferences > Gaming.";
    /// 1.3.15: downloads follow the speed each drive really writes at (Preferences > Gaming).
    NewDiskPaceTitle = "Downloads at your disk's pace";
    NewDiskPaceText = "Downloads now go to each drive at the pace it really writes. A memory card, USB stick or busy hard disk no longer stalls for minutes and loses its peers: while a drive falls behind, the download is held a little under what it takes. A drive that keeps up is never slowed. It is on already: the box below turns it off, as Preferences > Gaming does.";
    /// 1.3.11: the Add New Torrent window's Expand All and Collapse All, and the setting below.
    NewAddCollapsedTitle = "Folders in the Add New Torrent window";
    NewAddCollapsedText = "For torrents with many folders, the Add New Torrent window has Expand All and Collapse All, as buttons and in the file list's right-click menu. It can also open with every folder collapsed.";
    /// 1.3.7: every detail tab's columns can be hidden, shown and moved.
    NewDetailColumnsTitle = "Columns in the detail tabs";
    NewDetailColumnsText = "The Trackers, Peers, Pieces and Files tabs hide and show their columns: right-click a column header. Drag a header to move its column. Each tab keeps its own columns.";
    /// 1.3.4: the global speed limits from a click on the status bar's speeds.
    NewSpeedLimitsTitle = "Speed limits in one click";
    NewSpeedLimitsText = "Click the download or upload speed in the status bar to set the global limit from a list of speeds. The tray icon's menu has the same lists.";

    // ---- macOS menus: the Mac GUI's own items, as macOS names them (no &: Mac menus have no mnemonics)

    /// The menu bar's Edit menu.
    MacMenuEdit = "Edit";
    /// The menu bar's View menu.
    MacMenuView = "View";
    /// The menu bar's menu of the selected torrents' commands (Start, Stop, Remove, ...).
    MacMenuTorrent = "Torrent";
    /// The menu bar's Window menu.
    MacMenuWindow = "Window";
    /// The application menu's submenu of the system's services.
    MacServices = "Services";
    /// Hides every other application's windows.
    MacHideOthers = "Hide Others";
    /// Shows every application's windows again.
    MacShowAll = "Show All";
    MacQuit = "Quit Rookparcel";
    MacUndo = "Undo";
    MacRedo = "Redo";
    MacCut = "Cut";
    MacCopy = "Copy";
    MacPaste = "Paste";
    MacDelete = "Delete";
    /// Edit menu: moves to the toolbar's search box.
    MacFind = "Find...";
    /// View menu, while the toolbar is shown (Show Toolbar is MenuShowToolbar).
    MacHideToolbar = "Hide Toolbar";
    /// View menu: the window where toolbar buttons are added, removed and moved.
    MacCustomizeToolbar = "Customize Toolbar...";
    /// View menu: the list of categories, labels and feeds at the window's left.
    MacShowSidebar = "Show Sidebar";
    MacHideSidebar = "Hide Sidebar";
    /// View menu, while the detail tabs are shown (Show Detailed Info is MenuShowDetails).
    MacHideDetails = "Hide Detailed Info";
    /// View menu, while the status bar is shown (Show Status Bar is MenuShowStatus).
    MacHideStatusBar = "Hide Status Bar";
    MacEnterFullScreen = "Enter Full Screen";
    /// Window menu: puts the window into the Dock.
    MacMinimize = "Minimize";
    /// Window menu: switches the window between its size and the screen's.
    MacZoom = "Zoom";
    MacBringAllToFront = "Bring All to Front";
    MacCloseWindow = "Close Window";
    /// Preferences > Advanced in the macOS GUI, under the table: there a value applies as soon as it is
    /// entered (no OK or Apply).
    MacPrefAdvancedNote = "libtorrent setting names; * marks a changed value. Double-click a value to change it; it applies at once.";

    // ---- The windows' lock (D69): a PIN of 4 to 6 digits hides Rookparcel's windows in the tray

    /// File menu and the tray menu: hides every Rookparcel window; showing them again asks for the PIN.
    MenuLock = "&Lock Rookparcel";
    /// Buttons on Preferences > Advanced > UI Lock (they were the Options menu's Lock PIN items).
    PrefLockSetPin = "&Set PIN...";
    PrefLockChangePin = "&Change PIN...";
    PrefLockRemovePin = "&Remove PIN...";
    /// The title of the window that asks for the PIN while Rookparcel is locked.
    LockTitle = "Rookparcel is locked";
    /// Above the PIN box of that window.
    LockPrompt = "Enter the PIN to show Rookparcel:";
    /// Under the PIN box after a wrong PIN.
    LockWrong = "Wrong PIN.";
    /// Under the PIN box after five wrong PINs; {secs} is a number.
    LockWait = "Too many wrong PINs. Try again in {secs} s.";
    /// The same in its last second.
    LockWaitOne = "Too many wrong PINs. Try again in 1 second.";
    /// Window titles; without the & they are the Lock PIN submenu's items.
    PinSetTitle = "Set PIN";
    PinChangeTitle = "Change PIN";
    PinRemoveTitle = "Remove PIN";
    /// Box labels in those windows.
    PinCurrent = "Current PIN:";
    PinNew = "New PIN (4 to 6 digits):";
    PinRepeat = "Repeat the new PIN:";
    /// Under the boxes when the new PIN is too short, too long or not all digits.
    PinBadLength = "A PIN has 4 to 6 digits.";
    PinMismatch = "The two PINs are not the same.";
    /// Asked when Rookparcel starts with --reset-lock (or with Ctrl or Option held), for a forgotten PIN.
    LockResetAsk = "Remove the lock PIN? Rookparcel will open without asking for it.";
    /// The answer to --reset-lock when there is nothing to remove.
    LockResetNone = "No lock PIN is set.";
    /// A Logger line after the reset removed the PIN.
    LogLockPinRemoved = "The lock PIN was removed.";

    // ---- Preferences > Advanced > UI Lock (D71): the lock's PIN and its off switch

    /// The page's name in the Preferences tree, under Advanced.
    PageUiLock = "UI Lock";
    /// The group box on that page.
    PrefLockGroup = "Lock Rookparcel's Windows";
    /// Check box. Off, there is no Lock Rookparcel command anywhere, and the PIN is removed.
    PrefLockEnable = "Allow locking Rookparcel with a PIN";
    /// The status line on that page, one of the three.
    PrefLockHasPin = "A PIN is set. File > Lock Rookparcel hides the windows in the tray.";
    PrefLockNoPin = "No PIN is set yet: Lock Rookparcel asks for one first.";
    PrefLockOff = "The lock is off: Rookparcel has no Lock command.";
    /// Under the group box.
    PrefLockNote = "The lock keeps your torrent list from others at this computer. It is for privacy, not security: it encrypts nothing, and the Web UI is not locked. This page acts at once, without OK. A forgotten PIN is removed by starting Rookparcel with --reset-lock (on Windows with Ctrl held, on a Mac with Option held).";
    /// The title of the window that asks for the PIN when the box above is unticked.
    PinOffTitle = "Turn Off the Lock";

    // ---- Peer countries (D82)

    /// Preferences > UI Settings > Display: check box. DB-IP is a company's name: keep it.
    /// While it is on, a free database of address ranges and their countries is downloaded from
    /// DB-IP and each peer's address gets its country's flag.
    PrefPeerCountries = "Show peer countries (downloads a free database from DB-IP)";
    /// The Peers tab's right-click menu: a check item that turns the same setting on and off.
    PeersResolveCountries = "Resolve Countries";
    /// The Peers tab's right-click menu and View ▾: a check item that shows each peer's port in a
    /// column of its own (on) or after its address in the IP column (off).
    PeersPortColumn = "Show Port Column";
    /// The Peers tab's right-click menu and View ▾: a check item that shows or hides the column
    /// of each peer's own download speed ("Peer dl.").
    PeersDlColumn = "Show Peer Download Speed";
    /// The attribution the database's licence asks for, shown as a link. Keep DB-IP.
    GeoipAttribution = "IP Geolocation by DB-IP";
    /// Logger: the database was downloaded and read. {count} is a number of address ranges.
    LogGeoipLoaded = "Peer countries: DB-IP ({month}). Address ranges: {count}";
    /// Logger: the database downloaded before was read from this computer (at start, or when
    /// peer countries are turned on). {count} is a number of address ranges, {month} like 2026-11.
    LogGeoipKept = "Peer countries: loaded the local copy ({month}). Address ranges: {count}";
    /// The status line under "Show peer countries": the database in use. {count} is a number of
    /// address ranges, {month} the database's month like 2026-11.
    GeoipStatusOk = "DB-IP list ({month}). Address ranges: {count}.";
    /// Logger: the download failed or was not such a database; {error} says why. The copy
    /// downloaded before (if any) stays in use.
    LogGeoipError = "Peer countries: the database could not be downloaded: {error}";
    /// Error: what was downloaded is not a list of address ranges and countries.
    GeoipErrNotList = "the file is not an IP to country list";

    // ---- The fake download check (D93)

    /// Preferences > UI Settings > When Adding Torrents: check box, on by default. Only names and
    /// sizes are looked at; nothing is sent anywhere.
    PrefFakeCheck = "Check new torrents for signs of a fake download";

    // ---- Folders in the Add New Torrent window (issue #22)

    /// Preferences > UI Settings > When Adding Torrents: check box, off by default.
    PrefAddCollapsed = "Show the folders collapsed in the Add New Torrent window";
    /// Add New Torrent window: opens every folder of the file list (button and menu item).
    AddExpandAll = "Expand All";
    /// Add New Torrent window: closes every folder of the file list (button and menu item).
    AddCollapseAll = "Collapse All";
    /// The Status column of a torrent held by the check: it downloads nothing until the user
    /// decides.
    StatusHeldSuspicious = "Held: suspicious";
    /// The Status column of a torrent the check only warns about: {status} is its usual status
    /// ("Downloading", "Seeding"...).
    StatusSuspicious = "{status} · Suspicious";
    /// The category list: torrents the check held or warns about. Shown only when there are any.
    CatSuspicious = "Suspicious";
    /// In a reason below: {file} is a file's name, {count} how many other files the same reason
    /// is about.
    FcFileAndMore = "{file} and {count} more";
    /// A reason: a program whose name ends like a video, a picture or a document (Film.mp4.exe),
    /// or hides its real end with invisible characters. {file} is its name.
    FcDisguisedProgram = "“{file}” is a program made to look like another kind of file.";
    /// A reason: a program in a torrent of films or episodes. {file} is its name.
    FcProgramInVideo = "“{file}” is a program. A film or an episode never needs one.";
    /// A reason: a program in a music album. {file} is its name.
    FcProgramInMusic = "“{file}” is a program. An album never needs one.";
    /// A reason: a program in an e-book. {file} is its name.
    FcProgramInBook = "“{file}” is a program. A book never needs one.";
    /// A reason: the video is inside an archive next to a file about a password.
    FcLockedArchive = "The video is locked in an archive with a password file. The password is usually sold or hidden somewhere else.";
    /// A reason: {quality} is like 1080p or 4K, {size} like 120 MB.
    FcTooSmall = "Too small for {quality} video: {size}.";
    /// A reason: a film's whole video is {size}, like 40 MB.
    FcTooSmallFilm = "Too small for a film: {size}.";
    /// A reason: the name gives a film's year, and that year has not come yet.
    FcFutureYear = "The name says {year}, a year that has not come yet.";
    /// A reason: .wmv and .asf are old Windows video formats; a "codec" is software that plays a
    /// format. Fake films use them to ask the viewer to install a "codec" that is malware.
    FcOnlyWmv = "The only video is .wmv or .asf, which fakes use to make you install a “codec”.";
    /// A reason: a web link file in the torrent says to download or watch the film on a website.
    FcLinkElsewhere = "“{file}” is a link telling you to download or watch somewhere else.";
    /// A reason: the torrent's name looks like a film's, but it has no video file.
    FcNoVideo = "The name says it is a video, but there is no video file.";
    /// A reason: the torrent's name looks like a film's, but the video is inside an archive.
    FcVideoInArchive = "The name says it is a video, but the video is inside an archive.";
    /// A reason: a program in a course. Only a warning, as courses often include software.
    FcProgramInCourse = "“{file}” is a program. Courses often include the software they teach, so take a look first.";
    /// The title of the window that shows why a torrent looks fake.
    FcTitle = "Suspicious Download";
    /// Above the reasons, for a torrent held before downloading. {name} is the torrent's name.
    FcHeldIntro = "Rookparcel held “{name}” before it downloaded anything:";
    /// Above the reasons, for a torrent that downloads but looks suspicious.
    FcWarnIntro = "“{name}” may be fake:";
    /// Opens (and closes) the torrent's file list inside the window; {count} is how many files
    /// it has. The files the reasons name come first, marked ⚠.
    FcShowFiles = "Show the files ({count})";
    /// The last line of that file list when it is cut short: {count} is how many files it leaves
    /// out. The Files tab is the tab of the same name under the torrent list.
    FcMoreFiles = "…and {count} more. The Files tab lists them all.";
    /// Below the reasons.
    FcNote ="Rookparcel only looks at the names and sizes of the files. Your antivirus checks the files themselves.";
    /// A button: set the files the reasons name to Don't Download and start the rest.
    FcSkipFlagged = "Skip flagged files";
    /// A button: start the torrent with all its files, as chosen.
    FcDownloadAnyway = "Download anyway";
    /// A button: remove the torrent from the list (its files stay).
    FcRemove = "Remove torrent";
    /// A button: close the window and leave the torrent held.
    FcKeepHeld = "Keep on hold";
    /// A button, for a torrent that only has a warning: take the warning off (the user knows the
    /// torrent is fine).
    FcClearWarning = "Not fake: clear the warning";
    /// The question after "Download anyway". {name} is the torrent's name.
    FcConfirmAnyway = "Download “{name}” anyway, with the files the warning is about? Only open them if you trust where they came from.";
    /// The torrent list's right-click menu: opens the window above. Shown for suspicious torrents.
    MenuWhySuspicious = "Wh&y Suspicious?";
    /// The General tab: a line under Status with the first reason.
    GenSuspicious = "Suspicious:";
    /// Logger: a torrent was held. {reason} is one of the reasons above.
    LogFakeHeld = "Held “{name}”: {reason}";
    /// Logger: a torrent looks suspicious but downloads.
    LogFakeWarned = "“{name}” may be fake: {reason}";
    /// The Add New Torrent window: above the reasons, when the torrent looks fake.
    AddSuspicious = "This torrent looks suspicious. The files the reasons name start unchecked.";
    /// The Add New Torrent window: the same, when no other file would be left to download.
    AddSuspiciousAll = "This torrent looks suspicious.";

    // ---- The transfer cap (D108): Preferences > Transfer Cap, the status bar, its notices

    /// Preferences: the page's name in the page tree (µTorrent 2.2.1's page).
    PageTransferCap = "Transfer Cap";
    /// Transfer Cap: the switch for the whole page.
    PrefCapEnable = "&Enable Transfer Cap";
    /// Transfer Cap: a group's title.
    PrefCapSettings = "Cap Settings";
    /// Transfer Cap: which traffic counts; one of the three choices below follows.
    PrefCapType = "&Limit type:";
    /// Transfer Cap: a Limit type choice.
    CapTypeUp = "Uploads";
    /// Transfer Cap: a Limit type choice.
    CapTypeDown = "Downloads";
    /// Transfer Cap: a Limit type choice.
    CapTypeBoth = "Uploads + Downloads";
    /// Transfer Cap: the amount of data; a unit (MB or GB) follows.
    PrefCapAmount = "&Bandwidth cap:";
    /// Transfer Cap: the span of days the cap covers; one of the two choices below follows.
    PrefCapPeriod = "Time &period:";
    /// Transfer Cap: a Time period choice: today and the days before it, as many as "Days" says.
    CapPeriodRolling = "The last days";
    /// Transfer Cap: a Time period choice: from a day of each month, as a phone plan's bill.
    CapPeriodMonthly = "Each month";
    /// Transfer Cap: how many days the last-days period covers (1 to 31).
    PrefCapDays = "&Days:";
    /// Transfer Cap: the day of the month a monthly period starts again (1 to 31).
    PrefCapResetDay = "&Starts on day:";
    /// Transfer Cap: when traffic counts toward the cap; one of the choices below follows.
    PrefCapScope = "&Count traffic:";
    /// Transfer Cap: a Count traffic choice.
    CapScopeAlways = "Always";
    /// Transfer Cap: a Count traffic choice: when the system says the connection is metered
    /// (a mobile plan, a hotspot).
    CapScopeMetered = "On metered connections";
    /// Transfer Cap: a Count traffic choice. {name} is a network adapter's name.
    CapScopeAdapter = "While {name} is connected";
    /// Transfer Cap: a check box.
    PrefCapWarn = "&Warn me at 90 % of the cap";
    /// Transfer Cap: a note under the settings.
    PrefCapNote = "Counts all of Rookparcel's traffic on the network, headers included, so your provider's meter may still differ a little. RSS feeds, searches and update checks are not counted.";
    /// Transfer Cap: a group's title (µTorrent 2.2.1's text).
    PrefCapHistory = "Usage history for selected period";
    /// Transfer Cap and the status bar's tooltip. {used} and {cap} are sizes, {percent} is like
    /// "45.3 %".
    CapUsedOf = "{used} of {cap} used ({percent})";
    /// Transfer Cap: shown instead of the usage while the cap is switched off.
    CapOff = "The transfer cap is off.";
    /// Transfer Cap: the period's uploads. {size} is like "1.25 GB".
    CapUploaded = "Uploaded: {size}";
    /// Transfer Cap: the period's downloads. {size} is like "1.25 GB".
    CapDownloaded = "Downloaded: {size}";
    /// Transfer Cap: {date} is the period's first day, like 2026-12-01.
    CapSince = "Since {date}";
    /// Transfer Cap: a monthly period's next start. {date} is like 2027-01-01.
    CapNextStart = "Starts again on {date}";
    /// Transfer Cap: the system does not say whether the connection is metered.
    CapScopeUnknown = "This system cannot tell whether the connection is metered, so all traffic counts.";
    /// Transfer Cap: the connection is not metered, or the chosen adapter is not connected.
    CapScopeOff = "The cap does not apply now: traffic does not count toward it.";
    /// Transfer Cap: the history file could not be read when Rookparcel started.
    CapProblemDamaged = "The usage history could not be read and started again.";
    /// Transfer Cap: the history file cannot be written.
    CapProblemSave = "The usage history cannot be saved.";
    /// Transfer Cap: a button (µTorrent 2.2.1's text).
    CapReset = "&Reset History";
    /// The question after Reset History.
    CapResetConfirm = "Reset the transfer cap's usage history? This cannot be undone.";
    /// Transfer Cap and the status bar's menu: transfers run past the cap until the period
    /// drops below it or the cap is changed.
    CapResume = "Resume &Anyway";
    /// The status bar while the cap holds every transfer (µTorrent 2.2.1's text).
    CapStopped = "Stopped by transfer cap";
    /// The status bar's tooltip on the text above (µTorrent 2.2.1's text).
    CapStoppedTip = "Click to open the transfer cap settings";
    /// The status bar after Resume Anyway, while the period is over the cap.
    CapOverridden = "Over the transfer cap";
    /// A notification and Logger line. {used} and {cap} are sizes, {percent} like "90.2 %".
    CapWarning = "Transfer cap: {percent} used ({used} of {cap}).";
    /// A notification and Logger line. {used} and {cap} are sizes.
    CapReached = "Transfer cap reached ({used} of {cap}): every transfer is stopped.";
    /// A notification and Logger line.
    CapCleared = "Transfer cap: transfers run again.";
    /// Preferences: why OK is refused (µTorrent 2.2.1's text).
    CapBadAmount = "The transfer cap must be greater than zero.";
    /// Preferences: why OK is refused: "While ... is connected" lost its adapter.
    CapBadAdapter = "Choose the network adapter whose traffic counts toward the cap.";
    /// Help > Statistics, a group's title: the bytes counted today on the network.
    StatsToday = "Today";
    /// Help > Statistics, a group's title.
    StatsCap = "Transfer Cap";
    /// Help > Statistics: the cap's usage, as CapUsedOf, or CapOff.
    StatsCapUsed = "Used:";
    /// Help > Statistics: the first day of the cap's period.
    StatsCapSince = "Period Since:";
    /// The Speed tab's graph drop-down (µTorrent 2.2.1's): every byte sent and received, a bar
    /// a day. Its other entries are CapTypeBoth (the rates) and PageTransferCap.
    SpeedGraphHistory = "Transfer History";
    /// What's New (D105): the transfer cap's page, under PageTransferCap as its title.
    NewTransferCapText = "As in µTorrent 2.2.1, Rookparcel can stop every transfer when your data allowance is used up. Set an amount for the last days or for each month in Options > Preferences > Transfer Cap. It warns you at 90 %, can count only while the connection is metered, and the Speed tab shows each day's traffic.";
}
