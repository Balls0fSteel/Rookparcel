# Preferences reference

This page lists every page of the Preferences window and what each setting on it does, in the order the window shows them. Each section links to the page that explains the topic in full.

## Opening Preferences

Open **Options > Preferences**, press <kbd>Ctrl</kbd>+<kbd>P</kbd>, or click **Preferences** on the toolbar. The pages are listed on the left; **Disk Cache**, **Trackers**, **Run Program** and **UI Lock** sit under **Advanced**. **OK** saves and closes, **Apply** saves and keeps the window open, **Cancel** forgets the changes.

Help is built in:

- Point at a setting and a tooltip explains it. The pane under the pages shows the same text for the setting under the pointer, or else for the one that has the keyboard focus.
- Press <kbd>F1</kbd> and the focused setting's help appears beside it.

*The help texts, tooltips and F1 are new in 1.1.57.*

The texts below are short versions of that built-in help. Rates on the pages are in kB/s; 0 means unlimited unless the label says otherwise.

## General

![Preferences, General page](images/prefs-general.png)

| Setting | What it does |
|---|---|
| **User interface:** (Language) | The language of menus, dialogs and the Web UI. The first choice follows the system's language. The desktop windows switch at their next start. *New in 1.3.60.* If your system or your selection calls for a language marked **(download)**, Rookparcel fetches its text file from GitHub and keeps it with your settings. Restart the desktop app after the download. The Web UI served by rookparcel-nox switches automatically. |
| **Associate with .torrent files** | Makes this copy of Rookparcel the program that opens `.torrent` files, for your user account only. A program chosen in the system's own default apps settings wins over this. |
| **Associate with magnet: links** | Makes this copy of Rookparcel the program that opens `magnet:` links clicked in a browser, for your user account only. With profiles, only one profile can hold them. |
| **Check association on startup** | At start, asks whether to take over `.torrent` files and `magnet:` links when Rookparcel is not the program that opens them. Off by default. |
| **Start Rookparcel on system startup** | Starts Rookparcel when you log in. Each profile has its own entry. |
| **Start minimized** | With the automatic start, Rookparcel starts without showing its window, in the tray where there is one. |
| **Default apps...** (Windows only) | Opens Windows Settings at Default apps. A program chosen there wins over the boxes above, and only you can change that choice. |
| **Check for updates automatically** (Privacy) | About ten seconds after start and then every 12 hours, asks the project website whether a newer release is out. Nothing is downloaded or installed without asking. **Help > Check for Updates** works either way. |
| **Update to beta versions** (Privacy) | Also offers pre-release (beta) versions when checking for updates. |
| **Append .!ut to incomplete files** (When Downloading) | A file still downloading is stored with `.!ut` after its name (`film.mkv.!ut`) and gets its normal name as soon as all of it has downloaded and passed its check. Turning it on or off renames the files of running torrents at once, those of stopped torrents when they start. Off by default. |
| **Pre-allocate all files** (When Downloading) | Makes each file at its full size with its disk space reserved before it downloads, so a download that does not fit stops at its start and files stay in few pieces on a hard disk. Linux and macOS only; grey on Windows and FreeBSD. Off by default. |

On Windows the integration boxes are under **Windows Integration**; in the GTK version the group is called **Desktop Integration**.

*Append .!ut to incomplete files is new in 1.2.63.* Files left as `.!ut` by µTorrent or as `.!qB` by qBittorrent are picked up whether the box is ticked or not. A file another program holds open keeps its name until it can be renamed. A file whose name with `.!ut` is another file of the same torrent keeps its plain name, and Remove And > Delete Data deletes a `.!ut` or `.!qB` file only when it holds this torrent's data.

*Pre-allocate all files is new in 1.2.141.* Files already on disk and files set to Don't Download are left as they are; where the file system cannot reserve space without writing to the files (NTFS, FAT and exFAT drives, SMB shares), the Logger says so and files are made as they download. Details and the reason Windows has no such option: [Disk and storage](Disk-and-storage#pre-allocating-files).

More: [Tray, notifications and startup](Tray-notifications-and-startup), [Adding torrents](Adding-torrents), [Updating Rookparcel](Updating-Rookparcel), [Profiles](Profiles), [Disk and storage](Disk-and-storage#incomplete-files-and-ut).

## UI Settings

| Setting | What it does |
|---|---|
| **Confirm when deleting torrents** | Asks before removing torrents from the list, saying whether their files are deleted too. Off, **Remove** acts at once. |
| **Theme** (Windows) | The window's colours: **System (light or dark)** follows Windows' *Choose your mode* for apps, **Light** and **Dark** fix them. Windows High Contrast keeps its own colours. Dark needs Windows 10 version 1809 or later; an older Windows says so under the box and stays light ([Dark mode](Dark-mode)). |
| **Icons** (Windows, GTK, macOS) | **Built-in** is Rookparcel's own icons; each installed icon pack is listed by name. The toolbar, torrent state and list icons change at once; an icon the pack does not have stays the built-in one ([Icon packs](Icon-packs)). *New in 1.2.100.* |
| **Theme** (Web UI only) | The Web UI page's colours for everyone who opens it: System (light or dark), Light, Dark, Midnight, Slate, Solarized Dark, Solarized Light, High Contrast, Postal Rook, and your own CSS files from the `webui/themes` folder under the settings folder ([Web UI](Web-UI)). |
| **Theme in this browser** (Web UI only) | A theme for this browser only, kept on this device and used instead of the server's choice. **Server default** follows the server's theme again. |
| **Alternate list background color** | Shades every other row of the lists. |
| **Show current speed in the title bar** | Puts the current download and upload speeds at the start of the main window's title, which also shows on the taskbar. |
| **Show balloon notifications in tray** | Shows a notification, with the torrent's name, when a download completes. |
| **Close to tray** (System Tray) | The window's close button hides Rookparcel in the tray instead of exiting, so transfers go on. Exit from the menu or the tray icon's menu. |
| **Minimize to tray** (System Tray) | Minimizing hides the window in the tray instead of the taskbar. Click the tray icon to bring it back. |
| **Don't start the download automatically** (When Adding Torrents) | New torrents are added stopped and outside the queue, so nothing is downloaded until you start them. |
| **Activate the program window** | Brings the main window to the front when another program, such as a browser, hands Rookparcel a torrent. Off, only the Add New Torrent window comes up. |
| **Show a window that displays the files inside the torrent** | Opens the Add New Torrent window for a single torrent, to choose the folder and the files first; for a magnet link, once its file list has arrived. Off, torrents are added at once with the defaults. |
| **Show the batch dialog when adding multiple torrents** | *New in 1.3.78.* Review two or more files together. Turn this off to add groups with the defaults. The single-torrent setting is independent. |
| **Do not download files named:** (When Adding Torrents) | Files whose names match one of the patterns in the box below start unticked, so they are not downloaded, in torrents you add from now on. Separate the patterns with semicolons; `*` stands for any characters and `?` for one, and case does not matter, as in `*.lnk; Thumbs.db; *sample*`. Only a file's own name counts, not its folders. Off by default. |
| **Check new torrents for signs of a fake download** (When Adding Torrents) | Before a torrent you add downloads anything, its file names and sizes are checked for signs of a fake: a program posing as a video, a program in a film, album or book, or a video locked in an archive with a password file. Such a torrent is held until you decide; weaker signs only mark it as suspicious. Nothing is sent anywhere. On by default. *New in 1.2.145.* See [Adding torrents](Adding-torrents#torrents-that-look-fake). |

*Do not download files named is new in 1.2.63.* You can still tick such a file in the Add New Torrent window, or later on the Files tab. A torrent whose every file matches is left alone. The list also applies to torrents added without the Add New Torrent window, such as from the watched folder, RSS or Sonarr and Radarr, but not to torrents already in the list. See [Adding torrents](Adding-torrents#files-left-out-by-name).

More: [Tray, notifications and startup](Tray-notifications-and-startup), [Adding torrents](Adding-torrents), [Managing torrents](Managing-torrents), [The main window](The-main-window).

## Directories

| Setting | What it does |
|---|---|
| **Put new downloads in:** | The folder new torrents are saved in, unless you choose another one when adding them. |
| **Move completed downloads to:** | When a torrent finishes downloading, its files are moved to this folder and it keeps seeding from there. Applies to torrents that finish from now on. |
| **Append the torrent's label** | Moves a finished torrent that has a label into a folder named after the label, inside the folder for completed downloads. |
| **Only move from the default download directory** | Moves only torrents saved in the folder for new downloads; torrents you saved somewhere else stay where they are. |
| **Store .torrents in:** | Keeps a copy of every added `.torrent` file in this folder, named after the torrent. A magnet link's copy is stored once its metadata has arrived. |
| **Move .torrents for finished jobs to:** | When a torrent finishes downloading, its stored `.torrent` copy moves to this folder. |
| **Automatically load .torrents from:** | Watches this folder and adds each new `.torrent` file put there, without the Add New Torrent window. A loaded file is renamed to `.torrent.loaded`. |
| **Delete loaded .torrents** | Deletes an automatically loaded `.torrent` file once its torrent is added, instead of renaming it. |

*New in 1.3.73.* If the destination name is taken, Rookparcel reuses an identical copy or tries a numbered name such as `film.1.torrent`. If it detects that the stored file changed, it leaves it in place. After a restart it looks up the copy by name and info-hash, so it cannot detect every earlier edit.

More: [Disk and storage](Disk-and-storage), [Adding torrents](Adding-torrents), [Queueing and seeding](Queueing-and-seeding).

## Connection

![Preferences, Connection page](images/prefs-connection.png)

| Setting | What it does |
|---|---|
| **Port used for incoming connections:** | The port other peers connect to. Allow it in the firewall and forward it in the router, or let UPnP or NAT-PMP do that. A change applies at once. |
| **Random port** (button) | Fills in a random port from 10000 to 60000. It is used once you apply it. |
| **Randomize port each start** | Picks a new random port at every start. A port forwarded by hand in the router then no longer matches. |
| **Enable UPnP port mapping** | Asks a UPnP router to forward the listening port to this computer. Turn it off when you forward the port yourself or the router misbehaves. |
| **Enable NAT-PMP port mapping** | Asks the router to forward the port through NAT-PMP or PCP, which many routers offer besides UPnP or instead of it. |
| **Type:** (Proxy Server) | The kind of proxy: **Socks4**, **Socks5** or **HTTP**. **(none)** connects directly. |
| **Proxy:** and **Port:** | The proxy server's host name or IP address, and the port it listens on (such as 1080 for many SOCKS servers). |
| **Authentication**, **Username:**, **Password:** | Logs in to the proxy. A SOCKS4 proxy gets only the user name. |
| **Resolve hostnames through proxy** | Lets the proxy look up the names of trackers and web seeds, so your own DNS server does not see them. |
| **Use proxy for peer-to-peer connections** | Sends connections to peers and web seeds through the proxy. Incoming connections are then refused, and port mapping and Local Peer Discovery stay off; uTP and the DHT need a SOCKS5 proxy. |
| **Use proxy for tracker connections** | Sends tracker announces through the proxy, so trackers see the proxy's address instead of yours. |
| **Network:** (Use Only This Network) | Keeps all torrent traffic on one network adapter: **Any VPN adapter**, one adapter by name, or **Address range (below)**. **Any network (off)** turns this off. The Web UI and remote connections are not bound. |
| **Address range:** | A range such as `10.2.0.0/16` or `fd00::/8`, for the **Address range** choice: the adapter holding an address in it carries the torrent traffic. |
| **Pause torrents while this network is missing** | While no adapter matches (the VPN is down), running torrents wait and show "Waiting for the network", then carry on by themselves. |

*The Use Only This Network group is new in 1.1.58.*

More: [Connection, ports and firewall](Connection-ports-and-firewall).

## Bandwidth

![Preferences, Bandwidth page](images/prefs-bandwidth.png)

| Setting | What it does |
|---|---|
| **Maximum upload rate (kB/s)** | The most all torrents together upload per second. 0 means unlimited. The scheduler's Limited hours and [Keep ping low](Keep-ping-low) (on the Gaming page) can lower it for a while. |
| **Maximum download rate (kB/s)** | The same for downloads. |
| **Apply rate limit to transport overhead** | Counts the TCP/IP headers of peer traffic against the limits, so they match what the line carries. Off by default. |
| **Apply rate limit to uTP connections** | Applies the limits to uTP peers too. Off, uTP peers are slowed only by uTP's own delay control. On by default. |
| **Global maximum number of connections:** | The most peer connections open at once across all torrents. Lower it if the router struggles. |
| **Maximum number of connected peers per torrent** | The most peers one torrent connects to; 0 means no limit. Applies to torrents added from now on. |
| **Number of upload slots per torrent** | How many peers one torrent uploads to at once; 0 means no limit. Applies to torrents added from now on. |
| **Global number of upload slots** | How many peers all torrents together upload to at once; -1 means no limit. Fewer slots give each peer more speed. |

More: [Speed limits and scheduler](Speed-limits-and-scheduler).

## BitTorrent

![Preferences, BitTorrent page](images/prefs-bittorrent.png)

| Setting | What it does |
|---|---|
| **Enable DHT Network** | Finds peers through the DHT, without a tracker; most magnet links need it. Private torrents never use it. |
| **Enable Local Peer Discovery** | Finds peers for the same torrents on your local network. Private torrents never use it. |
| **Enable Peer Exchange** | Lets connected peers tell each other about more peers. Private torrents never use it. |
| **Enable uTP (UDP transport with bandwidth management)** | Connects to and accepts peers over uTP as well as TCP. uTP slows down when the network is busy. Unticked, only TCP: faster on very fast or lossy lines, but nothing gives way to other traffic by itself (see [the Setup Guide](First-start-and-the-Setup-Guide#page-3-your-connection)). |
| **Outgoing:** (Protocol Encryption) | **Disabled**: never encrypt. **Enabled**: plain and encrypted attempts alternate per peer, keeping what worked. **Forced**: encrypted only, losing peers that cannot encrypt. |
| **Allow incoming legacy connections** | Accepts incoming connections that are not encrypted. Off, only encrypted ones are accepted. |
| **Enable IP filter** | Blocks peers whose addresses are in the block list, in eMule `ipfilter.dat` or PeerGuardian P2P format, or CIDR lines such as `10.0.0.0/8`. An empty path means `ipfilter.dat` in the settings folder. |
| **Reload** | Loads the block list now and shows how many rules it holds. The IP filter must be enabled. |
| **Get the block list from this address (https):** | Takes the block list from the `https://` address below instead of the file above, through the proxy when one is set. The copy downloaded last from that address is used at once at start, and the list is downloaded again once a day. While it is ticked, the file and **Reload** are greyed. |
| **Update Now** | Downloads the block list from the address now. The line below shows how many rules it holds and when it was downloaded, or why the last download failed. |

*The block list from an address is new in 1.2.63.* The list can be in `ipfilter.dat`, PeerGuardian P2P or CIDR (`10.0.0.0/8`) form, plain or gzip-compressed; zip archives are not supported. When a download fails or is not such a list, the rules in use stay. A new address keeps the old address's copy until a list from the new one has been downloaded, so a failed first download loses nothing; in the Windows program, **Update Now** with an address not applied yet only tries it until **OK** or **Apply**.

More: [Connection, ports and firewall](Connection-ports-and-firewall#ip-filter).

## Transfer Cap

*New in 1.3.47.*

The page stops every transfer once the traffic of a period reaches a cap, as µTorrent 2.2.1's did. Its settings are **Enable Transfer Cap**, **Limit type:**, **Bandwidth cap:** (with **MB** or **GB**), **Time period:** (**The last days** with **Days:**, or **Each month** with **Starts on day:**), **Count traffic:** (**Always**, **On metered connections** or **While *adapter* is connected**) and **Warn me at 90 % of the cap**. **Usage history for selected period** has the period's usage, a chart, **Reset History** and **Resume Anyway**.

More: [Transfer cap](Transfer-cap).

## Queueing

![Preferences, Queueing page](images/prefs-queueing.png)

| Setting | What it does |
|---|---|
| **Maximum number of active torrents (upload or download)** | The most queued torrents running at once; the rest wait. -1 means no limit. Forced torrents run outside the queue. |
| **Maximum number of active downloads** | The most queued torrents downloading at once. -1 means no limit. |
| **Maximum number of active seeds** | The most finished queued torrents seeding at once. -1 means no limit. |
| **Don't count slow torrents toward these limits** | A torrent moving less than about 2 kB/s for a minute stops taking a slot, so another can start. |
| **Minimum ratio (%)** (Seeding Goal) | Upload this percentage of what was downloaded; 150 means one and a half times. 0 means no ratio goal. Does nothing until the box below is ticked. |
| **Minimum seeding time (minutes)** | Seed for this many minutes. 0 means no time goal. With both goals set, both must be reached. Does nothing until the box below is ticked. |
| **Limit the upload rate to (kB/s): [0: stop]** | Puts the seeding goal in force. Ticked, a torrent that reached the goal is stopped (0) or keeps seeding with its upload rate capped at the number. Off, as it is at first, torrents seed on past the goal. |

More: [Queueing and seeding](Queueing-and-seeding).

## Scheduler

![Preferences, Scheduler page](images/prefs-scheduler.png)

| Setting | What it does |
|---|---|
| **Enable Scheduler** | Follows the weekly table hour by hour, in local time. Off, Rookparcel always runs at full speed. |
| **Scheduler Table** | One cell per hour of the week; click or drag to cycle **Full speed**, **Limited**, **Turn off** and **Seeding only**. |
| **Limited upload rate (kB/s)** and **Limited download rate (kB/s)** | The limits during the Limited hours, in place of the normal ones. 0 means unlimited. |
| **Disable DHT when turning off** | Also switches the DHT off during the Turn off hours. On by default. |

More: [Speed limits and scheduler](Speed-limits-and-scheduler).

## Web UI

![Preferences, Web UI page](images/prefs-webui.png)

This page is in the Windows version only. It lets a browser control the torrents of this window.

| Setting | What it does |
|---|---|
| **Enable Web UI** | Serves the Web UI from this window while Rookparcel runs. It needs a user name and a password. |
| **Username:** and **Password:** | The login. The password is stored only as a hash; leave it blank to keep the stored one. A new password logs out every other browser. |
| **Accept an API key (Authorization: Bearer)** | Lets apps such as Sonarr or Radarr use the Web UI with the key below, without logging in. Off by default. |
| **API key (at least 16 characters):** | The key apps send. Stored only as a hash and never shown again. |
| **Bypass authentication for clients in these subnets** | Clients in these networks use the Web UI without logging in. List only networks you trust as much as the password. |
| **Listening port:** | The port the Web UI listens on; 8080 is proposed, or the next free port. |
| **Allow connections from other computers** | Listens on every network address, so other computers and phones can reach it. They also need a Windows Firewall rule for `rookparcel.exe`. |
| **Use HTTPS (self-signed certificate)** | Serves the Web UI over HTTPS with a certificate Rookparcel makes itself. Browsers warn about it until you accept it. |
| **Server domains** | Host names the Web UI answers to besides IP addresses and localhost, such as this computer's name for an app in Docker. |
| **Open Web UI** | Opens the running Web UI in your browser. |

More: [Web UI](Web-UI), [Sonarr, Radarr and Prowlarr](Sonarr-Radarr-and-Prowlarr).

## Gaming

*New in 1.2.79.* Settings that keep the computer and the line responsive while Rookparcel works. **Keep ping low** moved here from Bandwidth, and the Disk I/O page moved here from Advanced.

**Ping**

| Setting | What it does |
|---|---|
| **Keep ping low (limit speeds automatically)** | Measures the delay on your line and caps uploads and downloads automatically while it grows, for games and calls. It never raises your own limits; the status bar shows the cap as "auto". |

**Checking**

| Setting | What it does |
|---|---|
| **Check torrents gently (low priority, give way to other programs)** | Checks torrents at the system's background disk priority and pauses while reads are slower than usual, so the computer stays responsive. Checks take longer while the disk is busy. |
| **Limit checking to (MB/s):** | Caps each check's reading speed, for a disk that still lags during gentle checks. Off by default. |
| **Drives checked at once (one torrent per drive):** | How many drives are checked at the same time; torrents on the same drive wait their turn. -1 means no limit. |

**Drives**

| Setting | What it does |
|---|---|
| **Tune for the drive type (SSD, hard disk, network)** | Detects whether each save folder is on an SSD, a hard disk, a removable drive or a network share, and adjusts how many disk jobs run at once. |

**When the Disk Is Busy**

| Setting | What it does |
|---|---|
| **Slow downloads down (disk writes)** | On by default since 1.3.15. Downloads follow what each drive really writes: while a drive falls behind (a memory card, a USB stick, a busy hard disk), the download is limited a little under the rate the drive takes. |
| **Download in order while the disk is too slow** | Off by default. While downloads are slowed for a drive, its torrents download their pieces mostly in order, which a memory card or hard disk writes much faster. |
| **Slow uploads down (disk reads)** | While a drive answers reads clearly slower than usual, halves the upload rate step by step, never below 50 kB/s, and lets it grow again once the disk is quiet. |

A drive whose type is detected wrongly can be corrected with `drive_overrides` on the Advanced page. **Tune for the drive type** and **Slow downloads down (disk writes)** are on at first; the other boxes are off.

More: [Keep ping low](Keep-ping-low), [Disk and storage](Disk-and-storage).

## Advanced

![Preferences, Advanced page](images/prefs-advanced.png)

The Advanced page is a table of the engine's own settings, under their libtorrent names. Type part of a name in **Filter:** to narrow the list. Select a row, type a new value in **Value:** (or choose **True** or **False** for a switch), and click **Set**. **Reset** puts the selected setting back to its default. A `*` marks a value that differs from the default. As everywhere in Preferences, the change takes effect with **OK** or **Apply**. Rates here are in bytes per second, not kB/s.

Most rows are the same settings the other pages show under friendlier names. The rest fall into these groups:

| Group | Examples |
|---|---|
| Identity | `user_agent`, `peer_fingerprint` (rarely need changing) |
| Listening and port mapping | `listen_interfaces`, `max_retry_port_bind`, `upnp_lease_duration`, `natpmp_gateway` |
| Queue | `active_dht_limit`, `active_tracker_limit`, `inactive_down_rate`, `auto_manage_interval` |
| Connections and peers | `connection_speed`, `max_peerlist_size`, `peer_timeout`, `peer_turnover` |
| DHT | `dht_announce_interval`, `dht_upload_rate_limit`, `dht_bootstrap_nodes` and its protection switches |
| uTP and TCP | `enable_incoming_tcp`, `utp_target_delay`, `mixed_mode_algorithm`, `bt.transp_disposition` |
| Encryption | `out_enc_policy`, `in_enc_policy`, `allowed_enc_level`, `prefer_rc4` |
| Trackers | `announce_to_all_tiers`, `announce_to_all_trackers`, `num_want`, `stop_tracker_timeout` |
| Disk | `cache_size`, `max_queued_disk_bytes`, `file_pool_size`, `drive_overrides` |
| Web seeds | `max_web_seed_connections`, `urlseed_timeout`, `ssrf_mitigation` |
| Proxy | `proxy_type`, `proxy_send_host_in_connect`, `socks5_udp_send_local_ep` |
| Keep ping low | `auto_limit_delay_ms`, `auto_limit_probe_hosts` |

Rows that are often worth knowing:

| Setting | What it does |
|---|---|
| `listen_interfaces` | Comma-separated addresses and ports to accept peers on. `0.0.0.0` and `[::]` mean every interface. |
| `connection_speed` | New outgoing connection attempts per second, shared by all torrents. Higher finds peers faster but can overload weak routers. Default 30. |
| `announce_to_all_trackers` | On: every tracker in a tier is contacted, not just the first working one. Can find more peers at the cost of more tracker traffic. Off by default. |
| `upnp_lease_duration` | Seconds a UPnP port mapping is asked for. 0 asks for a permanent mapping, which some routers need. Default 3600. |
| `stop_tracker_timeout` | Seconds Rookparcel waits on exit for trackers and routers. Default 5. Lower it to exit faster. |
| `auto_limit_delay_ms` | Milliseconds of extra ping Keep ping low allows above the line's idle ping. Lower keeps games smoother; higher allows more speed. Default 15. |
| `drive_overrides` | Corrects drives whose type is detected wrongly, as path=type pairs such as `D:/=hdd, /mnt/nas=network`. |
| `bt.transp_disposition` | Allowed connection types as bits added together: 1 outgoing TCP, 2 outgoing uTP, 4 incoming TCP, 8 incoming uTP. Default 15 allows all; 5 is TCP only. |

Each row's full help shows in the pane under the table when you select it.

## Disk Cache

| Setting | What it does |
|---|---|
| **Enable caching of disk reads** | Keeps recently read pieces in memory, which saves disk seeks when seeding. Downloads have their own write cache (Advanced: `use_write_cache`). |
| **Override the automatic cache size (MB):** | Uses this size instead of the automatic 32 MB for the read cache. A bigger cache can help busy seeding, at the cost of memory. |
| **Remove blocks unused for more than (seconds):** | Drops cached blocks no peer has asked for in that time. Off, they stay until newer blocks push them out. |
| **Disk write queue (kB):** | How much downloaded data may wait to be written; above it, Rookparcel stops reading from peers until the disk catches up. Values below 4 MB act as 4 MB. |
| **Maximum number of open files:** | The most files kept open at once. Raise it when many torrents or files are busy at the same time. |
| **Disk I/O threads (used from the next start):** | The threads that read and write torrent data. |
| **Hashing threads (not used):** | Kept for compatibility; this version does not use it. Checks run one per drive, set on the Gaming page. |

More: [Disk and storage](Disk-and-storage).

## Trackers

*New in 1.2.40.* Trackers that every torrent you add from now on gets besides its own. Both boxes are off at first.

| Setting | What it does |
|---|---|
| **Add these trackers to new downloads:** | Adds the trackers in the box, one address per line (`http://`, `https://` or `udp://`); a blank line starts a new tier. They come after the torrent's own trackers. |
| **Add the trackers of this list on the web (https):** | Reads a text file of tracker addresses from the `https://` address below, at the start and then once a day, and adds its trackers after the box's. |
| **Update Now** | Reads the list from the address now. The line below the button says how many trackers the list has and when it was read, or why the last try failed. |

Good to know:

- **Private torrents never get these trackers**, and neither do torrents already in the list, torrents you create, or ones imported from another client. A magnet link gets them once its details have arrived and show that it is not private.
- **The list on the web is only ever read as a list.** The address must start with `https://`. Only lines that are tracker addresses are used, at most 200 of them, and a file that is something else (an error page, a program) is ignored: the last good list stays in use. Nothing in the file is ever run.
- **Whoever runs that address chooses its trackers**, and those trackers then see your address and your public downloads. Use a list you trust.
- In the Web UI the page's settings change only with the current password, and the qBittorrent-compatible API cannot change them.
- `rookparcel-nox` keeps these settings with the Web UI's, so it needs `--webui` to use them.

## Run Program

*New in 1.2.41.* Starts a program of yours when a torrent is added or finishes. Both boxes are off at first.

| Setting | What it does |
|---|---|
| **Run this program when a torrent is added:** | Starts the program on the line below for each new torrent. Not for one that was already in the list, nor for the torrents loaded at the start. |
| **Run this program when a torrent finishes downloading:** | Starts the program for each torrent that finishes. Not after a re-check or a restart, and not for a torrent whose data was complete when you added it. |

Write the program's path first, in double quotes if it has spaces, then its arguments, for example `"C:\Tools\notify.exe" --name "%N" --path "%F"`. In the arguments these codes stand for the torrent's details:

| Code | Stands for |
|---|---|
| `%N` | the torrent's name |
| `%L` | its label |
| `%F` | where its data is: the file, or the folder of a torrent with several files |
| `%D` | the folder it was saved in |
| `%Z` | its size in bytes |
| `%T` | its current tracker |
| `%I`, `%J` | its info hash, v1 and v2 (`-` when it has none) |
| `%K` | its id: the v1 hash, or the shortened v2 hash |
| `%%` | a percent sign |

Good to know:

- **The program is started directly, without a command shell.** Pipes, `>` and `&&` do nothing; to use them, run a script and put them in the script. To run a script, name its interpreter first where the system needs one (`powershell -File ...`, `/bin/sh /path/script.sh`).
- **A torrent's name can never become a command.** Each code is put inside its own argument, quotes or not, and the program's own path takes no code. A name can still begin with a dash, which some programs read as an option: write `--name=%N` or put `--` before it where that matters.
- **No codes for a shell or interpreter told to run a string.** Such a program would read the name as commands, so a line like `cmd /c ... %N`, `powershell -Command ...`, `sh -c "... %N"`, `python -c`, `perl -e`, `node -e`, `osascript -e`, `ssh host ... %N` or `wsl bash -c` is refused with a code in it, also behind `env`, `nohup`, `nice`, `timeout`, `sudo` and similar wrappers (whose program takes no code either). So is a code in `awk` or `sed` program text, in a `find -exec` command that runs a shell, and after a shell or interpreter that another program starts (`gnome-terminal -- bash -c "... %N"`). Programs that run a string of their line as code are refused with a code anywhere in it too: `script`, `expect`, `forfiles`, `wmic`, editors such as `vim` and `emacs`, and debuggers such as `gdb`. Name the script instead and pass the codes to it: `powershell -File C:\Tools\done.ps1 "%N"`, `/bin/sh /path/done.sh "%N"`, `python /path/done.py "%N"`, `wsl -e /path/done.sh "%N"`. Other programs' own options are theirs: `notify-send -e "%N"`, `rsync -c "%F" /backup` and `/path/done.sh -c "%L"` are fine. A line saved by an older version that is refused now is switched off, and the Logger says so (the line and why) at the start.
- The program gets no window and no input, at most four run at once, and each start and end is written to the Logger.
- The program runs on the computer that has the torrents: in a window connected to a remote `rookparcel-nox`, this page's lines do nothing; set them on the server.
- **Who can change the lines.** Whoever can change them can run programs under your account, so: the desktop programs on their own computer; the Web UI only from a browser on the same computer, with the current password; never the qBittorrent-compatible API, and never a remote connection. A server you can only reach from elsewhere (Docker, for one) needs `--webui-remote-run-program` on its command line: see [Running rookparcel-nox](Running-rookparcel-nox). Think before you give it: with it, the Web UI's password is all that stands between a visitor and running programs on the server.
- **Behind a reverse proxy.** If the Web UI is reached through a proxy or tunnel on the server itself (nginx, HAProxy, stunnel, an SSH tunnel), the server sees every visitor as a browser on the same computer unless the proxy says otherwise. Make the proxy add the visitor's address (`X-Forwarded-For`; for nginx: `proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;`). Without that header, anyone who reaches the proxy and knows the password can change these lines, exactly as with `--webui-remote-run-program`.

## UI Lock

The PIN that locks Rookparcel's windows, and the switch that turns the lock off. Unlike the rest of Preferences, everything on this page takes effect at once: **OK**, **Apply** and **Cancel** do not change it. *New in 1.2.63; before, the PIN was set in **Options > Lock PIN**.*

| Setting | What it does |
|---|---|
| **Allow locking Rookparcel with a PIN** | On by default. Off, there is no **File > Lock Rookparcel**, no <kbd>Ctrl</kbd>+<kbd>L</kbd> and no **Lock Rookparcel** in the tray menu. Turning it off asks for the PIN, if one is set, and removes it. |
| **Set PIN...** | Asks for a new PIN of 4 to 6 digits, twice. Only while no PIN is set. |
| **Change PIN...** | Asks for the current PIN, then a new one twice. |
| **Remove PIN...** | Asks for the current PIN, then removes it. **Lock Rookparcel** then asks for a new PIN before it locks. |

The line under the buttons says whether a PIN is set. More: [Locking Rookparcel](Locking-Rookparcel).

## Differences in the GTK version

The GTK version (Linux, BSD) has the same pages and settings, with these differences:

- There is no **Web UI** page.
- **UI Settings** has no **Theme** setting: GTK follows the desktop's theme ([Dark mode](Dark-mode)). The tray and notification boxes (**Show balloon notifications in tray**, **Close to tray**, **Minimize to tray**) show only while a tray icon is on screen.
- **General** has **Desktop Integration** instead of Windows Integration, and no **Default apps...** button. In a Flatpak the association boxes are greyed under a note: choose the default program in your desktop's settings. The **Privacy** group is not shown in a Flatpak, which Flathub updates.
- <kbd>Escape</kbd> closes the window like **Cancel**.

## Differences on macOS

The macOS app opens Preferences from **Rookparcel > Preferences** (<kbd>⌘</kbd>+<kbd>,</kbd>). It has the GTK version's pages, listed in a sidebar, and these differences:

- Each change applies at once, as in other Mac apps: there is no **OK**, **Cancel** or **Apply**. A box or list applies when you change it; a text or number field when you press <kbd>Return</kbd>, leave the field or close the window.
- A value that is not allowed, such as a port out of range, is shown in red under its field, and the last good value stays in use. Closing the window puts the good value back in the field.
- The association boxes work only in `Rookparcel.app` and only in the default profile.

*The native macOS app is new in 1.2.19.*

## Differences in the Web UI

The Web UI (of `rookparcel-nox`, or the one the Windows window serves) has a **Preferences** window with the same pages. Changed values on its Advanced page are shown in bold instead of with a `*`. Other differences:

- **General**: the association and autostart boxes are greyed with the note "File associations and autostart belong to the desktop client." `rookparcel-nox` has its own **Privacy** group for its update check; the Web UI a Windows window serves does not.
- **UI Settings** has only **Confirm when deleting torrents**, the two theme settings, **Don't start the download automatically**, **Show a window that displays the files inside the torrent**, **Show the batch dialog when adding multiple torrents** and **Do not download files named:**.
- **BitTorrent**: changing the IP filter's address, or the box above it, needs the current password, typed in **Current password:** on the Web UI page. The Web UI the Windows window serves has no address, **Update Now** or status line: the window's own Preferences hold them.
- **Bandwidth** in `rookparcel-nox` has **Alternative Rate Limits**: **Alternative upload rate**, **Alternative download rate** and **Use the alternative rate limits now**, which apps that toggle qBittorrent's speed limits mode also switch.
- **Queueing** has the box **Stop the torrent or limit its upload rate** above **Limit the upload rate to (kB/s): [0: stop]**; the box puts the seeding goal in force.
- **Web UI** adds **Current password:** (needed to change the login and the security settings), **Bypass authentication for clients on localhost**, **Listening address:** (shown for reference), **Enable Host header validation**, **Enable Cross-Site Request Forgery (CSRF) protection**, and a **Security** group with **Ban client after consecutive failures:**, **Ban for (seconds):** and **Session timeout (seconds):**.
- <kbd>Ctrl</kbd>+<kbd>Enter</kbd> works as **OK**; <kbd>Enter</kbd> in the Advanced value field sets the value.

See [Web UI](Web-UI) and [Running rookparcel-nox](Running-rookparcel-nox).
