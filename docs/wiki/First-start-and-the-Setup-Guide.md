# First start and the Setup Guide

This page covers what happens the first time you start Rookparcel: the Setup Guide, a short window with five questions, what each answer sets, and how to open the guide again later.

*New in 1.1.62.* Up to 1.1.40 there is no guide: Rookparcel opens with its default settings, and everything below is set in **Options > Preferences** instead.

## When the guide opens

The Setup Guide opens by itself at the first start of Rookparcel: when its settings file has no settings in it yet. That is a new installation, a new portable folder, and every new [profile](Profiles). It opens before the main window, so nothing starts downloading before you have answered. A settings file that is there but cannot be read does not count as a first start.

It does not open by itself for someone who already used an older version: the settings are there. Open it from the menu instead (below).

![The Setup Guide's first page](images/setup-guide.png)

## Moving through it

Each page has a title, "Step 1 of 5" above it, a short text and its settings. The buttons:

| Button | What it does |
|---|---|
| **< Back** | the page before |
| **Next >** | the next page |
| **Finish** | saves your answers and closes the guide |
| **Skip** | closes the guide and keeps the settings as they are. <kbd>Esc</kbd> and the window's close box do the same |

Nothing is saved until **Finish**, and **Finish** changes only the answers you changed. Rest the mouse on a setting to see what it does; the help also shows under the settings.

After **Finish** or **Skip** the guide does not open by itself again.

## Page 1: Where downloads go

Pick the folder new downloads are saved in.

| Setting | Meaning |
|---|---|
| **Put new downloads in:** | the folder for new downloads. The default is your Downloads folder; in a portable folder it is the `Downloads` folder inside it |
| **Move completed downloads to:** | when ticked, finished downloads move to the folder beside it by themselves, from a fast disk to a big one, for example |

**Options > Preferences > Directories** has more folder settings. See [Disk and storage](Disk-and-storage).

## Page 2: Your router

Every connection to a peer takes a place in your router's connection table. Older routers and the basic boxes of internet providers have small tables; when one fills up, the router drops connections, slows down the whole house or restarts.

**Which router do you have?**

- **Modern (bought after about 2015), or not sure:** Rookparcel's normal numbers of connections.
- **Older, or the internet provider's basic box:** fewer connections: 100 in all, 40 per torrent, and 8 new ones a second.

The older answer is a starting point. You can change these numbers later in **Options > Preferences > Bandwidth** and **Advanced**. Answering modern later puts the normal numbers back.

The same page has **Keep ping low (limit speeds automatically)**. Tick it if you play games or make calls while Rookparcel runs: it holds the speeds down while your line is busy. It is also on **Options > Preferences > Gaming**. See [Keep ping low](Keep-ping-low).

## Page 3: Your connection

*New in 1.2.93.* Rookparcel reaches peers over two transports, TCP and uTP. uTP gives way by itself when your browsing, calls or games need the line; TCP gets the most out of very fast lines.

**What kind of connection is this?**

- **Home, office or mobile (4G/5G): uTP and TCP:** both transports, as before.
- **Fiber of 1 Gbit/s or more, or a server: TCP only:** uTP is turned off both ways.

What we measured (two machines, one download, one connection; see the [uTP measurements](https://github.com/Balls0fSteel/Rookparcel/blob/main/tools/utp-test/README.md)):

| Line | uTP | TCP |
|---|---|---|
| a home line behind its router, 55 ms away | 79-80 MB/s | 61-69 MB/s |
| servers in Germany and Finland, 24-36 ms | 45-100 MB/s | 64-121 MB/s |
| servers 0.44 ms apart, 10 Gbit/s | 177-182 MB/s | 300-307 MB/s |
| a path that loses 0.1 % of its packets | 1.7 MB/s | 13 MB/s |

What each choice gives up:

- **uTP and TCP:** on very fast lines and on lines that lose packets, as some mobile and Wi-Fi links do, uTP is slower than TCP. If downloads stay slow on such a line, try TCP only.
- **TCP only:** torrents no longer give way to your other traffic by themselves. A speed limit, or **Keep ping low** on **Options > Preferences > Gaming**, does that instead. Peers that accept only uTP cannot connect.

**Options > Preferences > BitTorrent > Enable uTP** changes this later: unticked is TCP only.

## Page 4: Your disks

**Use smart disk I/O** keeps the computer responsive while Rookparcel reads and writes:

- checks run at the system's background disk priority;
- each drive is tuned for its type (SSD, hard disk, network share);
- transfers slow down while a disk answers slowly.

The tuning per drive and, since 1.3.15, downloads at the disk's pace are on from the start. The box adds gentle checks and the slow-down of uploads while a disk is busy. Checks take longer while something else uses the disk. **Options > Preferences > Gaming** sets each part on its own. See [Disk and storage](Disk-and-storage).

*New in 1.3.16:* **Download in order while the disk is too slow**, on the same page, is a box of its own and off at first. Tick it if you download to a memory card, a USB stick or a hard disk: while the disk cannot keep up, pieces then come mostly in order, which such disks write much faster. See [Disk and storage](Disk-and-storage#when-the-disk-is-busy).

## Page 5: This computer

Rookparcel can start when you sign in, and open `.torrent` files and `magnet:` links from your browser and file manager.

| Setting | Meaning |
|---|---|
| **Start Rookparcel on system startup** | starts Rookparcel when you sign in |
| **Associate with .torrent files** | double-clicking a `.torrent` file opens it in Rookparcel |
| **Associate with magnet: links** | clicking a `magnet:` link in the browser opens it in Rookparcel |

**Options > Preferences > General** changes these later. See [Tray, notifications and startup](Tray-notifications-and-startup).

This page is left out where it does not apply:

- **The Windows installer** already asked about the associations, so an installed copy shows four pages at its first start. The page is there when you open the guide from the menu.
- **A window connected to a remote `rookparcel-nox`** shows four pages when you open the guide from the menu.
- **The Flatpak** shows only the startup box: the desktop decides which program opens `.torrent` files and `magnet:` links. So does macOS where Rookparcel cannot set the associations itself (a named profile, or a bare binary outside `Rookparcel.app`).

## Opening the guide again

Choose **Options > Setup Guide**, or press <kbd>Ctrl</kbd>+<kbd>G</kbd>. The guide shows your current settings, and **Finish** applies the answers you changed, as **OK** in Preferences does.

## GTK and the Web UI

- The GTK version (Linux, the BSDs) has the same guide, with the same pages, at the first start of each profile and under **Options > Setup Guide** (<kbd>Ctrl</kbd>+<kbd>G</kbd>).
- The macOS app has it too, under **Rookparcel > Setup Guide** (<kbd>⌘</kbd>+<kbd>G</kbd>).
- `rookparcel-nox` and the Web UI have no guide. Set them up in the Web UI's Preferences: see [Web UI](Web-UI) and [Running rookparcel-nox](Running-rookparcel-nox).

## After the guide

The main window opens. Next steps:

- [Adding torrents](Adding-torrents)
- [The main window](The-main-window)
- [Connection, ports and firewall](Connection-ports-and-firewall), if downloads stay slow
- [Preferences reference](Preferences-reference), for every other setting
