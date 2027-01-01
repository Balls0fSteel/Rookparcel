# Adding torrents

This page shows every way to give Rookparcel a torrent: a `.torrent` file, a magnet link, a web address, drag and drop, your browser and file manager, and a watched folder. It also explains the Add New Torrent window, where you pick the folder and the files before the download starts.

## The quick ways

| What you have | What to do |
|---|---|
| A `.torrent` file on your computer | **File > Add Torrent...** (<kbd>Ctrl</kbd>+<kbd>O</kbd>), or the first toolbar button. You can pick several files at once. |
| A magnet link | **File > Add Torrent from URL...** (<kbd>Ctrl</kbd>+<kbd>U</kbd>) and paste it. |
| A web address of a `.torrent` file (`http://` or `https://`) | **File > Add Torrent from URL...** and paste it. Rookparcel downloads the file and adds it. |
| A `.torrent` file in Explorer | Drag it onto the Rookparcel window, or double-click it if Rookparcel opens `.torrent` files. |
| A magnet link in your browser | Click it, if Rookparcel opens magnet links. |
| Many `.torrent` files that arrive over time | Let Rookparcel watch a folder. See [A watched folder](#a-watched-folder). |
| A search result | See [Searching for torrents](Searching-for-torrents). |

The tray icon's right-click menu also has **Add Torrent...** and **Add Torrent from URL...**.

## Add Torrent from URL

![The Add Torrent from URL window](images/add-url.png)

1. Copy the magnet link or the address of the `.torrent` file.
2. Choose **File > Add Torrent from URL...**. When the clipboard holds a link that starts with `magnet:`, `http://` or `https://`, the box is already filled in.
3. Click **OK**.

An address is downloaded in the background, through your proxy when Preferences > Connection sends tracker connections through one. Some sites answer the address with a magnet link instead of a file; Rookparcel follows that too. If the download fails, a message says "Could not download" with the address and the reason.

## Drag and drop

Drop one or more `.torrent` files from Explorer onto the main window.

## From your browser and file manager

Rookparcel can be the program Windows uses for `.torrent` files and `magnet:` links. Turn this on in **Options > Preferences > General** with **Associate with .torrent files** and **Associate with magnet: links**, or in the [Setup Guide](First-start-and-the-Setup-Guide). See [Tray, notifications and startup](Tray-notifications-and-startup) for the details, including what to do when Windows keeps another program.

When Rookparcel is already running and you open a torrent from your browser or Explorer, the running Rookparcel takes it. With **Activate the program window** on (Preferences > UI Settings, on by default), the main window comes to the front as well; with it off, only the Add New Torrent window appears.

You can also start Rookparcel with torrents on the command line: `rookparcel.exe file.torrent "magnet:?xt=..."`. Each `.torrent` path, `magnet:` link and `http(s)://` address is added. If Rookparcel is already running, they go to the running window.

If the running Rookparcel was started with administrator rights, Windows does not let a second copy hand it a torrent. Rookparcel then tells you so; add the torrent from the running window, or start Rookparcel without administrator rights.
## Adding several torrents

*New in 1.3.78.* Select or drop several `.torrent` files together. Choose a folder, label and start setting for the group on Windows, macOS, GTK or the Web UI.

Use **Edit** for one torrent or **Review individually** to step through the checked rows. Only the settings you change override the group. **Use batch settings** clears those changes for one row.

Filters leave the check marks alone. The total includes checked torrents hidden by a filter. Duplicates and unreadable files show up as skipped. Torrents with strong warnings stay on hold even if you choose to start the group.

If the desktop app loses its connection to the server, reconnect and select the same files again. The server skips those already added. In the Web UI, sign back in if prompted and confirm the remaining choices.

**Preferences > UI Settings > Show the batch dialog when adding multiple torrents** — Review two or more files together. Turn this off to add groups with the defaults. The single-torrent setting is independent.


## The Add New Torrent window

![The Add New Torrent window](images/add-new-torrent.png)

**For a single torrent.** With **Show a window that displays the files inside the torrent** on (Preferences > UI Settings, on by default), this window opens for the torrent. Turned off, torrents are added at once with the default folder and all files.

For a magnet link, the window opens once the torrent's file list has arrived from other peers. Until then the torrent waits in the list as "Downloading metadata". It writes nothing to disk while it waits. If you quit Rookparcel before the list arrives, the window comes back at the next start.

### Save In

The folder the torrent's files go into. The list holds the default download folder (from **Preferences > Directories > Put new downloads in:**) and the last ten folders you used. Type a path or click **...** to pick one. A folder that does not exist yet is created. The free space on that drive is shown after the size below.

**Name:** the name of the torrent's folder, or of its only file. Changing it renames the folder or file on disk.

### Torrent Options

| Option | What it does |
|---|---|
| **Skip hash check** | Treats the files already in the folder as complete, without checking them. Use it only when you know the data is complete and correct, for example after copying it from another computer. Greyed out for a magnet link: its files were already checked when the file list arrived. |
| **Start torrent** | On: the torrent goes into the queue and starts as the queue allows. Off: it is added stopped. It starts ticked unless **Don't start the download automatically** is on in Preferences > UI Settings. |
| **Add to top of queue** | Puts the torrent first in the queue, so it starts before the others. |
| **Label:** | Gives the torrent a label. Pick one in use or type a new one. See [Managing torrents](Managing-torrents#labels). |
| **Download in sequential order** | Downloads the pieces in order, from the start of the data to its end, so a video can be played while it downloads. Use it only for what you want to preview: the usual rarest-first order is better for the other peers. |
| **Download first and last pieces first** | Downloads the first and last pieces of each wanted file before the rest, so a player can read a video's header and index early. |

*The two download order boxes are new in 1.2.63.* Both start unticked for every torrent; Rookparcel does not remember them. To change them after adding, use **Advanced** in the right-click menu or Properties. See [Managing torrents](Managing-torrents#download-order).

### Torrent Contents

The top lines show the torrent's **Name:**, **Comment:**, **Size:** and **Date:**. The size says how much of the torrent you have selected, for example "1.20 GB of 3.40 GB selected", followed by the free disk space.

The file list shows the torrent's folders and files as a tree, each with a check box, its size and its priority.

*New in 1.3.67.* Click **Name**, **Size** or **Priority** to sort the files in each folder. Click the same heading again to reverse the order. A third click restores the order in the torrent. Sorting leaves your check marks and download priorities unchanged. In GTK, widen the window or scroll the list horizontally to see the full **Priority** column.

- Untick a file to skip it. A folder whose files are partly ticked shows "Mixed".
- **Select All** and **Select None** tick or untick everything.
- Click a folder's icon, or double-click it, to open or close it. <kbd>Right</kbd> and <kbd>Left</kbd> (or <kbd>+</kbd> and <kbd>-</kbd> on the number pad) do the same; <kbd>Space</kbd> ticks or unticks the selected rows.
- Right-click selected rows for **High Priority**, **Normal Priority**, **Low Priority**, **Don't Download**, **Check** and **Uncheck**. Choosing a priority ticks the files; **Don't Download** unticks them.

Files whose names match **Do not download files named:** (Preferences > UI Settings) start unticked here. Tick them if you want them after all: what you choose in this window always wins. See [Files left out by name](#files-left-out-by-name).

You can change the file choices and priorities later in the [Files tab](Torrent-details-and-files#files).

### OK, Cancel and Don't show this again

**OK** adds the torrent with your choices. **Cancel** adds nothing; for a magnet link it removes the waiting torrent. Ticking **Don't show this again** turns off **Show a window that displays the files inside the torrent**, so later torrents are added without this window. Turn it back on in Preferences > UI Settings.

Rookparcel remembers the window's size.

## Adding torrents stopped

To add torrents without downloading anything until you say so, turn on **Don't start the download automatically** in **Options > Preferences > UI Settings**. New torrents are added stopped and outside the queue. Start them with **Start** when you are ready. In the Add New Torrent window this shows as **Start torrent** being unticked.

## Files left out by name

*New in 1.2.63.* Some torrents carry files you never want, such as shortcuts, thumbnail caches or sample videos. Rookparcel can leave them out by name:

1. Open **Options > Preferences > UI Settings**.
2. Under **When Adding Torrents**, tick **Do not download files named:**.
3. In the box below it, type the names, separated by semicolons. `*` stands for any characters and `?` for one, and case does not matter. For example: `*.lnk; Thumbs.db; *sample*`.
4. Click **OK**.

Only a file's own name is compared, not the folders it is in. The list applies to torrents you add from now on:

- In the Add New Torrent window, the matching files start unticked, and you can tick them back.
- Torrents added without the window get the matching files set to **Don't Download**: with the window turned off, from the [watched folder](#a-watched-folder), from RSS, from a link, from the Web UI, and from apps such as Sonarr and Radarr. For a magnet link this happens once its file list has arrived.
- A torrent whose every file matches is added with all its files, as if the list were empty.
- Torrents already in the list, torrents brought back at start and imported torrents are not changed.

A magnet link added without the window whose file list arrives only after Rookparcel has been restarted downloads every file, and so does a torrent handed to `rookparcel-nox` on its command line (`add`, or `run` with a file or link). To get a skipped file later, give it a priority on the [Files tab](Torrent-details-and-files#files).

## Torrents that look fake

*New in 1.2.145.* Some torrents are not what their name says: a "film" that is really a program, or a video locked in an archive whose password you are told to buy somewhere. Before a torrent you add downloads anything, Rookparcel looks at its file names and sizes for such signs. It only reads the names and sizes; nothing is sent anywhere, and the files themselves are left to your antivirus.

**Held.** Strong signs stop the torrent before it downloads anything or reserves space on the disk:

- a program made to look like another kind of file, such as `Film.mp4.exe`, or one whose name hides its real ending with invisible characters;
- a program in a film, an episode, an album or a book, or a torrent named like a film or an episode (`1080p`, `BluRay`, `x264`, `S01E02`) that holds only a program;
- a video locked in an archive next to a file about a password (also in many other languages).

Scripts in a programming book's code folders (`code`, `src`, `examples`, `chapter 3`) do not count as programs, and a disc image (`.iso`) counts as a disc release's video.

A held torrent shows **Held: suspicious** in the Status column and stays held after a restart. **Start** and **Start All** leave it held. Right-click it and choose **Why Suspicious?** (or select it and click **Start**) to see the reasons and decide:

- **Skip flagged files** sets the files the reasons name to Don't Download and starts the rest. It is offered only when something worth downloading is left.
- **Download anyway** starts it with every file, after asking once more. It keeps a warning mark.
- **Remove torrent** removes it from the list. Nothing of a held torrent was downloaded.
- **Keep on hold** closes the window and leaves it held.

**Marked.** Weaker signs only mark the torrent, which downloads as usual and shows, for example, **Downloading · Suspicious**: a video too small for the quality its name claims (a 1080p film of 200 MB), a year that has not come yet, only `.wmv` or `.asf` video (fakes use them to make you install a "codec"), a link file telling you to download or watch somewhere else, a film's name with no video file (a scene release packed in numbered archives with its `.sfv` checksums is fine), or a program in a course. Samples and trailers do not count as the film. **Why Suspicious?** shows the reasons; **Not fake: clear the warning** takes the mark off.

To see for yourself, open **Show the files** in the same window: it lists the torrent's files, those the reasons name first with ⚠ (up to 20; the Files tab has them all). The [Files tab](Torrent-details-and-files#files) marks those files with ⚠ as well; on Windows, Linux and in the Web UI, pointing at one shows its reasons.

While any torrent is held or marked, the category list has a **Suspicious** entry under **Torrents**. The General tab shows the reasons under the status, and the Logger has a line for each torrent held or marked. The Windows, Linux and Mac windows and the Web UI all show the same marks and offer the same choices.

**In the Add New Torrent window** nothing is held: a warning over the contents gives the main reason, the files a strong sign names start unticked when that leaves something to download, and **OK** says **Download anyway** while one of them is ticked. What you choose there only marks the torrent, and **Why Suspicious?** lists every reason afterwards.

The check applies to torrents you add from now on, also those added without the window (the watched folder, RSS, links, Sonarr and Radarr, and the Web UI). A window [connected to a server](Remote-control) does not check: the server's own check (rookparcel-nox) does. A magnet link added without the window is checked once its file list arrives, and nothing is downloaded until then. Torrents already in the list, torrents brought back at start and imported torrents are not checked. Files left out by [name](#files-left-out-by-name) do not count. To turn the check off, untick **Check new torrents for signs of a fake download** in **Options > Preferences > UI Settings**.

No check of names can catch every fake, and now and then a real torrent looks suspicious: a held torrent is a question for you, not a verdict.

The idea for this check comes from Sanjevi Rau's ([github.com/sanjevirau](https://github.com/sanjevirau)) "Fake Download Check" extension for OrbTorrent. Thank you! Rookparcel's check is its own implementation, not a port of that code.

## A torrent that is already in the list

If you add a torrent that is already in the list, Rookparcel says "... is already in the torrent list." and adds nothing.

## A watched folder

Rookparcel can watch a folder and add every new `.torrent` file put there:

1. Open **Options > Preferences > Directories**.
2. Tick **Automatically load .torrents from:** and choose the folder.
3. Optionally tick **Delete loaded .torrents**.
4. Click **OK**.

Rookparcel adds a new file a few seconds after it stops changing, without the Add New Torrent window. A loaded file is renamed to `.torrent.loaded`, or deleted when **Delete loaded .torrents** is on. Problems are written to the [Logger tab](Torrent-details-and-files#logger).

*New in 1.3.73.* If the file changes between loading and cleanup, Rookparcel leaves it in place. If the `.torrent.loaded` name is already taken, it skips the rename and keeps both files.

The same page can keep a copy of every added `.torrent` file (**Store .torrents in:**). See [Disk and storage](Disk-and-storage) and the [Preferences reference](Preferences-reference).

## In the GTK version (Linux, BSD)

- The same menu items, shortcuts and Add New Torrent window.
- **Add Torrent from URL** fills in a link from the clipboard the same way. Text that is not a `magnet:` link or an `http(s)://` address gives "Not a link Rookparcel can add".
- *New in 1.3.78.* You can drop `.torrent` files onto the GTK window.
- On Linux and BSD, the file associations are under **Desktop Integration** on Preferences > General. In a Flatpak, choose the default program in your desktop's settings instead. See [Tray, notifications and startup](Tray-notifications-and-startup).

## In the Web UI

- **Add Torrent** uploads one or more `.torrent` files from the computer the browser runs on; **Add URL** asks for a magnet link or an address. A bare info-hash is taken as a magnet link too.
- You can drop `.torrent` files or a magnet link onto the page, or paste a magnet link anywhere outside a text box.
- The same Add New Torrent window opens in the page. **Save In** is a folder on the server, typed as a path.
- On a phone, **Add URL** is in the **More** menu (⋯).

See [Web UI](Web-UI). In a window connected with **File > Connect to Remote...**, the **...** button in Add New Torrent is greyed out: type a folder on the server. See [Remote control](Remote-control).

## Related pages

- [The main window](The-main-window)
- [Managing torrents](Managing-torrents)
- [Importing from µTorrent and qBittorrent](Importing-from-uTorrent-and-qBittorrent)
- [RSS Downloader](RSS-Downloader)
