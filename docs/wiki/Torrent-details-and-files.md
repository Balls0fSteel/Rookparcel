# Torrent details and files

This page explains the detail tabs under the torrent list (General, Trackers, Peers, Pieces, Files, Speed and Logger), how to choose which files to download and in what order, and the Torrent Properties window with a torrent's trackers, limits and seeding goal.

Select a torrent in the list to fill the tabs. **Options > Show Detailed Info** shows or hides them; drag the border above them to change their height. Rookparcel remembers the open tab.

## General

![The General tab](images/tab-general.png)

The overview of one torrent.

- **Downloaded:** a bar with one stripe per piece you have, and the percentage done.
- **Availability:** a bar showing which pieces the connected peers have, and how many complete copies they hold together. Below 1, nobody connected has every piece.

**Transfer**

| Field | Meaning |
|---|---|
| **Time Elapsed:** | how long the torrent has been running |
| **Remaining:** | estimated time left |
| **Wasted:** | data thrown away: pieces that failed their check, and duplicates |
| **Downloaded:**, **Uploaded:** | totals for this torrent |
| **Seeds:**, **Peers:** | "3 of 120 connected": connected, and the total the tracker reports |
| **Download Speed:**, **Upload Speed:** | current speeds |
| **Down Limit:**, **Up Limit:** | the torrent's own limits; ∞ for none |
| **Share Ratio:** | uploaded divided by downloaded |
| **Status:** | the same text as the Status column |

**General**

| Field | Meaning |
|---|---|
| **Save As:** | the folder the files are in |
| **Remaining:** | how much is left to download |
| **Total Size:** | the whole torrent, skipped files included |
| **Added On:**, **Completed On:** | dates |
| **Pieces:** | "1200 x 1.00 MB (have 800)": the number of pieces, their size, and how many you have |
| **Hash:** | the torrent's info-hash |
| **Comment:** | the comment written into the `.torrent` file, on one line; not shown when it has none. *New in 1.3.6.* |
| **Your address as trackers see it:** | your public address, so you can tell whether your VPN is in use. *New in 1.1.58.* |

## Trackers

![The Trackers tab](images/tab-trackers.png)

The torrent's trackers, one row each.

| Column | Meaning |
|---|---|
| **Name** | the tracker's address |
| **Status** | **Working**, **Working:** with the tracker's message, **Updating...**, or **Error** / the tracker's error message; empty when it was not contacted yet |
| **Update In** | time until the next announce |
| **Seeds**, **Peers**, **Downloaded** | the swarm's numbers as the tracker reports them |

Above the trackers, three more rows show the torrent's other ways of finding peers, as µTorrent did: **[DHT]**, **[Local Peer Discovery]** and **[Peer Exchange]**. Their **Status** is **Waiting for announce...** until the DHT or local discovery has announced the torrent since it started, then **Working**; **Not working** when local discovery has no network to announce on; **Disabled** when it is switched off in the settings or for this torrent; **Disabled for private torrents** for a private torrent, which uses only its trackers; and empty while the torrent is stopped. **Seeds** and **Peers** count the peers each one found that Rookparcel still knows, the known seeds under **Seeds**. These rows stay on top whatever the sort. *New in 1.2.151.*

To contact the trackers now, use **Update Tracker** in the right-click menu. To add, remove or reorder trackers, use [Properties](#torrent-properties).

Click a column header to sort the trackers by it, as in the [file list](#sorting-the-file-list): **Seeds**, **Peers** and **Downloaded** start with the most, the other columns from the smallest; a second click reverses the order, a third goes back to the torrent's own order (its tiers). A tracker that has not reported a number stays at the bottom either way. Rookparcel remembers the sort. *New in 1.2.69.*

## Peers

![The Peers tab](images/tab-peers.png)

The peers you are connected to. A web seed shows its address in the **IP** column.

| Column | Meaning |
|---|---|
| **IP** | the peer's address, followed by [uTP] when the connection uses uTP *(new in 1.2.97)* |
| **Port** | the peer's port *(new in 1.2.148)* |
| **Client** | the peer's BitTorrent program |
| **Flags** | see below |
| **%** | how much of the torrent the peer has |
| **Down Speed**, **Up Speed** | speed from and to this peer |
| **Reqs** | requests waiting, from us and to us |
| **Downloaded**, **Uploaded** | totals with this peer |
| **Peer dl.** | how fast the peer itself is downloading, from anyone, estimated from the pieces it tells us it got over the last minute; empty for a seed and until it has told us of a few pieces *(new in 1.2.150)* |

**Show Port Column** in the tab's right-click menu and under **View ▾** turns the **Port** column off: the port then follows the address in the **IP** column (`1.2.3.4:6881`), as before 1.2.148. Rookparcel remembers the choice (the Web UI in each browser). *New in 1.2.148.*

**Show Peer Download Speed**, beside it, turns the **Peer dl.** column off and on. Rookparcel remembers that choice too. *New in 1.2.150.*

Click a column header to sort the peers by it: **%**, the speeds, **Reqs** and the totals start with the most, **IP**, **Port**, **Client** and **Flags** from the smallest (addresses by number); a second click reverses the order, a third goes back to the order the peers came in. The list keeps its sort as peers come and go and their numbers change, and the selected peers stay selected. Rookparcel remembers the sort. *New in 1.2.69.*

The **Flags** are µTorrent's letters:

| Flag | Meaning |
|---|---|
| D / d | you are downloading from the peer / you want to, but it is not sending now |
| U / u | you are uploading to the peer / it wants data, but you are not sending now |
| O | optimistic unchoke: you are giving the peer a chance |
| S | snubbed: the peer has stopped sending |
| I | the peer connected to you |
| E / e | the connection is encrypted / only its handshake is |
| P | the connection uses uTP |
| H | the peer was found through the DHT |
| X | the peer was found through Peer Exchange |
| L | the peer was found on your local network |

## Pieces

A map with one square per piece. Blue squares are pieces you have. Orange ones are being downloaded. The others are shades of green: the darker, the more connected peers have that piece; white means none has it. The line above the map counts the pieces. When there are more than fit, the map ends with "... more".

The list below the map shows the pieces being downloaded now: their number (**#**), **Size**, **# of Blocks**, a **Blocks** bar, and how many blocks are **Completed**. In the bar, blue blocks are on disk, green ones are being written, orange ones are requested from a peer, white ones are still free.

## Files

![The Files tab](images/tab-files.png)

The torrent's files in their folders, as the [Add New Torrent window](Adding-torrents#torrent-contents) shows them.

| Column | Meaning |
|---|---|
| **Name** | the file's or folder's name; folders open and close with the arrow beside them |
| **Size** | its size |
| **Done** | how much of it is downloaded |
| **%** | the same in percent |
| **# Pieces** | how many pieces it spans |
| **First Piece** | the number of its first piece |
| **Priority** | **High**, **Normal**, **Low** or **Don't Download**; **Mixed** for a folder whose files differ |

A folder row adds up its files' **Size** and **Done**; it has no piece columns.

Drag a column header sideways to move its column, in the windows and the Web UI. Rookparcel remembers the order (the Web UI in each browser), the **Pieces** column too while piece bars are on. *New in 1.2.98.*

The same goes for the **Trackers**, **Peers** and **Pieces** tabs, and **right-click a column header** in any of the four tables for a list of its columns with a check mark on each one shown: click a column to hide it or bring it back (the first column stays). Rookparcel remembers which columns are hidden and their order for each tab (the Web UI in each browser); the Port, Peer dl. and Piece bars switches are the same columns. A tab sorted by a column you hide goes back to its own order. *New in 1.3.7, issue #24.*

**View ▾** at the left of the strip over the Files tab has the tab's display options: **Tree View** and **Show Piece Bars**. Over the Peers tab it has **Resolve Countries**, **Show Port Column** and **Show Peer Download Speed**. The right-click menus keep them too. *New in 1.2.103 in the Windows window, in the GTK window, the macOS app and the Web UI in 1.2.105; it replaces the Tree view button that sat beside the filter box.*

### Sorting the file list

*New in 1.2.65 in the Windows window; in the GTK window and the macOS app new in 1.2.67.*

Click a column header to sort the files by it; an arrow in the header shows the column and direction.

- The first click sorts names, sizes and pieces from the smallest, and **Done**, **%** and **Priority** from the top. A second click reverses the order, and a third goes back to the torrent's own order.
- In the tree, the files and folders inside each folder are sorted, with folders first.
- A list sorted by **Done** or **%** moves as the download goes on, and one sorted by **Priority** when you change priorities. The selected files stay selected.
- Rookparcel remembers the sort. **Prioritize by File Order** still follows the order in the torrent, whatever the sort.

### Tree view or one list

*New in 1.2.21.*

**View ▾ > Tree View**, or **Tree View** in the right-click menu, switches between the folders and µTorrent 2.2.1's single list of paths (the torrent's own folder included). Rookparcel remembers the choice. In the tree:

- Click the arrow, double-click a folder, or press <kbd>Right</kbd> / <kbd>Left</kbd> to open or close it. <kbd>Left</kbd> on a file goes to its folder.
- Folders stay open or closed while the list updates and after you change priorities. Selecting another torrent opens every folder again.
- A priority, **Don't Download** or **Prioritize by File Order** chosen on a folder applies to all the files in it (only the shown ones while a filter is on). **Open** and **Open Containing Folder** on a folder open that folder; **Relocate...** is for single files.

### Choosing files and their order

Select one or more files and right-click:

| Item | Does |
|---|---|
| **Open** | opens the file in its default program, as a double-click in Explorer would; nothing happens while it is not on disk yet |
| **Open Containing Folder** | opens its folder in Explorer, with the file selected once it exists; until then, the nearest folder of the torrent that exists |
| **Prioritize by File Order** | gives the selected files falling priorities in their order in the torrent, so they finish one after another; files you had skipped are downloaded again |
| **Priority > High Priority / Normal Priority / Low Priority** | sets the priority; higher-priority files get their pieces first |
| **Don't Download** | skips the files |
| **Relocate...** | picks a new place for one file and moves it there; for a file not on disk, tells the torrent to look for it there |

Double-clicking a file, or pressing <kbd>Enter</kbd> on it, opens it like **Open**.

**Don't Download** is how you skip files after adding a torrent. Choosing a priority again downloads a skipped file. To skip files before the download starts, untick them in the [Add New Torrent window](Adding-torrents#torrent-contents). To skip files with certain names in every torrent you add, use **Do not download files named:** in Preferences > UI Settings ([Files left out by name](Adding-torrents#files-left-out-by-name); *new in 1.2.63*).

After **Relocate...** to a file that was not on disk, run **Force Re-Check** so Rookparcel counts what it found there. Relocate never replaces a file that is already at the new place.

### Filtering the file list

*New in 1.1.56.*

A torrent with thousands of files is easier to handle with the **Filter files** box at the top right of the Files tab.

1. Click the box, or press <kbd>Ctrl</kbd>+<kbd>F</kbd> while the Files tab has the focus.
2. Type one or more words. The list shows only the files whose path, folders included, contains every word, ignoring case; in the tree, their folders are shown open. "12 of 3,400 files" beside the box says how many match.
3. Select the files you want and use the right-click menu. <kbd>Ctrl</kbd>+<kbd>A</kbd> selects only the files shown.
4. <kbd>Esc</kbd> empties the box; <kbd>Enter</kbd> goes to the list.

The text stays when you select another torrent, so you can apply the same filter to several. It is not saved when Rookparcel closes. **Prioritize by File Order** orders all of the torrent's files, even while a filter is on.

For example, type `sample` and set the matching files to **Don't Download**, or type `s01 mkv` to find the first season's video files.

## Speed

A graph of the download (green) and upload (red) speed of all torrents together over the last ten minutes, with the current values at the top.

## Logger

Rookparcel's log for this session, each line with the time. It shows torrents added and finished, moves, scheduler and Auto Shutdown changes, problems with watched folders and the IP filter, RSS downloads, imports and more. It keeps the last 1000 lines.

A tracker that does not answer is shown on the [Trackers tab](#trackers), not here: with public torrents that is common and harmless, because peers also come from the DHT and peer exchange. The exception is a private torrent, which has only its trackers: when none of them answers, the Logger says so once, with the last error.

When something does not work as expected, look here first. See also [Troubleshooting and FAQ](Troubleshooting-and-FAQ).

## Torrent Properties

![The Torrent Properties window](images/properties.png)

Open it with **Properties** in the right-click menu, <kbd>Enter</kbd> in the torrent list, or a double-click on a torrent that is not finished. The title shows the torrent's name, or "Properties - 3 torrents" with several selected.

**Trackers (a blank line between tiers)**

One tracker address per line. A blank line starts a new tier: Rookparcel tries the trackers of the first tier first and moves to the next tier only when they all fail. Each line must start with `http://`, `https://` or `udp://`; a repeated address is dropped.

**Bandwidth Settings**

| Setting | Meaning |
|---|---|
| **Maximum upload rate (kB/s): [0: unlimited]** | this torrent's upload limit |
| **Maximum download rate (kB/s): [0: unlimited]** | this torrent's download limit |
| **Override default number of upload slots** and **Number of upload slots: [0: unlimited]** | how many peers this torrent uploads to at once, instead of the default from Preferences > BitTorrent |

**Seeding Goal**

Tick **Override default settings** to give this torrent its own goal instead of the one in Preferences > Queueing:

| Setting | Meaning |
|---|---|
| **Minimum ratio (%): [0: no ratio goal]** | upload this percentage of what was downloaded; 150 means one and a half times |
| **Minimum seeding time (minutes): [0: no time goal]** | seed at least this long |

With both set, both must be reached. What happens then is set in Preferences > Queueing; see [Queueing and seeding](Queueing-and-seeding). A torrent started with Force Start never reaches its goal.

**Other Settings**

| Setting | Meaning |
|---|---|
| **Initial Seeding** | as in the right-click menu; only for torrents that are seeding |
| **Enable DHT** | lets this torrent find peers through the DHT |
| **Peer Exchange** | lets this torrent learn about peers from other peers |
| **Download in sequential order** | downloads the pieces in order, as **Advanced > Download in Sequential Order** in the right-click menu does; greyed out when every torrent is finished |
| **Download first and last pieces first** | downloads both ends of each wanted file first, as **Advanced > Download First and Last Pieces First** does |

*The two download order boxes are new in 1.2.63.* See [Managing torrents](Managing-torrents#download-order) for when they help.

Private torrents never use the DHT or Peer Exchange.

**OK** applies what you changed.

### Several torrents at once

Select several torrents and open Properties to change them together. A field whose value differs between them loads empty, and a check box shows a third, mixed state. A field you leave as it loaded is left alone on every torrent; only what you change is applied to all.

## In the GTK version (Linux, BSD)

- The same seven tabs with the same columns, the same Files tab menu and filter box, and the same Properties window.
- **Open** and **Open Containing Folder** use your desktop's default programs and file manager.

## In the macOS app

- The same seven tabs and columns, the same Files tab menu (with **Open** and **Open Containing Folder** in Finder), **Tree View** and **Filter files** box, and the same Properties window.

## In the Web UI

- The same seven tabs. The General tab also shows **Created On:**, **Created By:** and **Trackers:**.
- Click a column header in a tab's table to sort by it.
- The Files tab has the **Filter files** box too. Its right-click menu has the four priorities: **High Priority**, **Normal Priority**, **Low Priority** and **Don't Download**. Opening files and Relocate are not available from a browser.
- **Properties** in the torrent menu opens the same Torrent Properties window.

In a window connected with **File > Connect to Remote...**, the Files tab's menu has no **Open**, **Open Containing Folder** or **Relocate...**, since the files are on the other computer. See [Remote control](Remote-control).

## Related pages

- [Managing torrents](Managing-torrents)
- [The main window](The-main-window)
- [Queueing and seeding](Queueing-and-seeding)
- [Speed limits and scheduler](Speed-limits-and-scheduler)
