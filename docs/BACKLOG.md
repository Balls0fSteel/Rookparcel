# Detailed backlog

Last updated: 2026-12-14_001327_1797203607.

Start with [PLAN.md](../PLAN.md) for priorities and release gates. Load only the
topic needed here. These are open checks, known limitations and conditional
improvements; their presence does not make every item a 1.0 blocker. Completed
work and the original wording remain in the [dated plan](archive/PLAN-2026-10-23.md).
Approved constraints are in [DECISIONS.md](DECISIONS.md); implementation differences
belong in [PORTING.md](PORTING.md); document deliberate setting-default changes.
Closed entries up to 2026-12-04 were moved to
[archive/BACKLOG-closed-2026-12-04_213959_1796416799.md](archive/BACKLOG-closed-2026-12-04_213959_1796416799.md).

## Road to 1.0 gates

Moved from PLAN.md on 2026-12-11_165619_1797004579 (kept whole; the gate numbers are referenced elsewhere).

Original gate numbers are retained for references in source comments and release docs. "Implemented" does not close a pending hand check. D19-D23 define the approved scope. Since D34 the open checks are 1.0.x validation, not release blockers; 1.0.1 shipped with them open (1.0.0's tagged build failed).

| # | Gate | Remaining work |
|---|---|---|
| 1 | BitTorrent v2 and hybrid (BEP 52) | Implemented, including v2 magnets, dual-hash announces and creation. Linux plain/RC4 interop passed with qBittorrent and Deluge. Keep the regression and final interop checks in item 12. |
| 2 | GTK 4 GUI | All five slices implemented, built and tested in CI; the owner approved a Linux run. Complete targeted GTK checks in the backlog, icon validation and packaging checks. |
| 3 | HTTPS Web UI and GUI remote mode | Implemented. Hand-check certificate pinning, reconnect/authentication failures and both GUIs driving nox. |
| 4 | Localisation | 67 tables compiled in (D110 wave 1 in 1.3.56: 33 new, with help texts), language selection and RTL implemented. Check GTK in RTL, remaining long-text layouts and machine translations with native speakers when available. |
| 5 | 100,000-torrent scale gate (D21) | Measure on low-end Windows and Linux (proposal: 2 cores, 4 GB RAM, HDD); measure GTK, the Web UI's per-client model and idle CPU, and bulk removal of 1,000 torrents (last observed 0.5-1.4 s of engine alerts). Fix measured bottlenecks. |
| 6 | Windows release zip | Done: the release job smoke-tests the zip and the installer (D31); both passed on a clean Windows 11 VM (2026-10-29, `tools/windows-clean`). Remaining, needing a desktop: SmartScreen on a real download, the wizard and UAC pages, "Run Rookparcel" not elevated, drag and drop, double-click associations. |
| 7 | Linux packages | x86_64/aarch64 tarballs, GUI/nox AppImages and Flatpaks build. Run desktop AppImage and Flatpak checks, including schemas, icons, tray, HTTPS, associations and the Background portal. Screenshots are in the metainfo (2026-12-02); Flathub is left to a volunteer ([FLATHUB.md](docs/FLATHUB.md)). |
| 8 | macOS (D61) | The native AppKit GUI (one universal dmg, macOS 26 since 1.2.149, D95; 11 before) since 1.2.18, validated on the Intel VM and GitHub's arm64 runner. The owner has no real Mac: arm64 by hand and Retina stay unchecked. |
| 9 | Manual GUI checks | Preferences (all pages, OK/Cancel/Apply, proxy and Advanced), Add (files/folders, priorities, labels, recent paths, real magnet OK/Cancel), Create, Properties (multi-select and DPI), RSS with a public feed, scheduler/hour boundary, Auto Shutdown with `ROOKPARCEL_POWER_DRY_RUN=1`, Windows integration on the real registry, moving completed data / Set Download Location across drives, seeding goals and .torrent folders. Check Pieces progress and newly resized/font-changed dialogs. |
| 10 | Icon integration and validation | Bold UI family (D27) integrated in both GUIs. Remaining: non-100% DPI, the Trackers tab with live trackers, GTK light/dark, tray/About and macOS Retina/light/dark menu bars. |
| 11 | Service integration | Run the nox Windows service under the real elevated SCM, including restart-on-failure and shutdown behavior. Install and exercise FreeBSD rc.d with root (only syntax-checked so far). |
| 12 | Final interop rerun | Use release builds: plain, RC4, TCP, uTP, uTP-only and super-seed with qBittorrent, Transmission and Deluge; v2/hybrid where supported. Transmission/Deluge uTP and super-seed switches remain unverified. Known Linux results: Transmission rejects v2-only and stalls on hybrid pad-file expectations; qBittorrent/Deluge v1/v2/hybrid plain/RC4 passed. |
| 13 | Web UI on a real phone | Android/iOS: detail/action sheets, drawer, sort, long-press multi-select, Back behavior, Properties and reconnection. Also verify desktop keyboard, selection, columns, Preferences and dark mode on the real engine. |
| 14 | Release engineering | `docs/releases/<version>.md` is the release text. Keep the parser/security review (SECURITY-REVIEW.md) at each release. Register `RP` (D59) with libtorrent, Transmission, WebTorrent and the BEP 20 list. |

## Backups (D109; built 2026-12-19, 1.3.52-1.3.55)

- **Checked by GUI drivers** (`tools/gui-drive/`, 2026-12-19) on all three systems, the Store
  cases and every cross-system import. Not covered: `setup.exe` itself (no NSIS in the Windows
  VM; the plain exe stood in), the remote window's greying on Linux and macOS, the system
  save/open panels on macOS (the app's `ROOKPARCEL_TEST_SAVE`/`_PICK` stood in).
- **File > Import (qBittorrent, µTorrent):** a torrent stopped there likely comes in at 0 %
  until started, as backups did before 1.3.55; `stop_when_ready` would fix it the same way.
- **Strings:** "Add 1 torrents": no plural forms anywhere in the tables yet.
- **nox and the Web UI:** no export or import. A `rookparcel-nox export|import` command and a Web
  UI page could reuse `backup::export`/`read`/`restore` (nox's layout is one folder).
- **Win32:** the language of the start after a Replace is read before `after_start`, so that one
  start speaks the old profile's language.
- **Strings:** file pickers name the filter "*.zip"; a `FilterBackups = "Backups (*.zip)"` key
  would read better (34 languages).
- **Scale:** export and import of a 10,000-torrent library: time and memory not measured.
- **Fuzzing:** `torrent_record` builds; give it and `zip` a long run.

## Transfer cap (D108; built 2026-12-17, 1.3.45-1.3.50)

Work file: [transfer-cap.md](work/done/transfer-cap.md). Checked: core and frontend tests, the
Web UI in a browser, macOS in a macOS 26 VM, GTK on the Debian VM (Xvfb), Windows only by clippy.
Open:

- Everything on Windows itself: the page and its chart, the Speed tab's drop-down and graphs, the
  status bar click, the balloons, `INetworkCostManager` with a metered network in the Arm64 VM.
- GTK clicks (Reset History, Resume Anyway, the status bar) and its notifications.
- End to end: a 50 MiB cap on a local seed (`lt-swarm`), the stop near 50 MiB, a restart that
  stays stopped, raising the cap, Resume Anyway, Reset History, a month rollover with a changed
  UTC offset; a remote window following its server's cap.
- Metered detection by hand: Low Data Mode on a Mac, `nmcli connection modify … connection.metered
  yes` on the Debian VM (its NetworkManager answered `u 4`, "guessed not metered").
- The adapter scope with real adapters (the mock engine lists none).

Review findings of 2026-12-17 (Codex, agy, Claude Haiku) left for later, each checked against
the code:

- **Counting gaps** (all undercount a little; the wiki says the provider's meter may differ):
  SOCKS5-relayed UDP tracker sends (`proxy.rs` `flush_tracker_udp`) and proxy tunnel handshakes
  are not metered; HTTPS trackers and web seeds count the plaintext above TLS, without
  handshakes, certificates and record overhead; a TCP read or write loop that ends in an error
  drops the bytes it moved before the error (`peer.rs`).
- **Scope changes:** bytes still in the meter when the adapter appears or goes, or when the scope
  setting changes, are counted under the new state (`network_rule.rs`, `apply_settings` replaces
  the settings before the meter drains).
- **Override across runs:** Resume Anyway's override is kept in `usage.dat` as a day only; a cap
  lowered by editing the settings while the program is closed does not clear it (a change while
  running does). Storing the rule with the override would.
- **Clock set back past the history:** with 400 days kept, a day older than all of them is dropped
  as soon as it is added, so nothing counts until the clock catches up; future-dated days stay.
- **Windows:** the metered check runs COM on the UI thread once a minute (a stalled `netprofm`
  freezes the window for that call); a worker thread would avoid it.
- **Small ones:** a GB amount above about 2 PiB is clamped without a word; GTK sends "not
  metered" while a connection is down; the Web UI's running-total line is invisible on a
  period's first day (one point); macOS can stack two Reset History sheets, and its Speed tab
  reads the applied cap type while the page's chart reads the unapplied one; a `u64` of exactly
  2^63 does not round-trip the remote wire.

## Releases 1.2.29-1.2.54 (open checks)

Moved from PLAN.md (details in the [2026-11-13 snapshot](archive/PLAN-2026-11-13.md)): RELEASING.md step 5 by hand for those versions (updates from 1.2.30 and 1.2.46-1.2.54, the UI lock); the machine translations of 1.2.34-1.2.43 and D69; 1.2.44's GTK line on the VMs; 1.2.33's fix with the installed client; a real Logger with private torrents; the GTK sizes; the dmg and first-run guide on real Macs; then dropping the Mac's legacy notification centre. BACKLOG: "Themes", "Files tab folder tree", "Localisation", "GTK desktop checks", "macOS", "Statistics, trackers and Run Program", "Seeding goals", "Disk and storage", "UI lock".

## Trackers tab peer sources (D97; issue #16; built 2026-12-09, 1.2.151)

`[DHT]`, `[Local Peer Discovery]` and `[Peer Exchange]` atop the Trackers tab with their state
and peer counts, in Win32, GTK, the Mac, the Web UI and the qBittorrent API
([work file](work/done/trackers-peer-sources.md)). Open:

- **Answer issue #16** (outward-facing: ask first) once 1.2.151 is released.
- **Translations:** the seven strings in the 34 tables are machine translations, unreviewed.
- **Not seen on a screen:** the Win32 and Mac tabs (their tests only).
- **Update In** stays empty, as µTorrent's; the DHT's and LSD's round-robin could give an
  estimate if users ask.

## Peer dl. column (D96; issue #17; built 2026-12-09, 1.2.150)

The engine's estimate of each peer's own download rate and the **Peer dl.** column with **Show
Peer Download Speed** in Win32, GTK, the Mac and the Web UI ([work file](work/done/peer-dl-column.md)).
[Fast peer checks](work/done/peer-rate.md) compared the estimate with a measured local download in 1.3.27 (#32).
Open:

- **Answer issue #17** (the owner: posting is outward-facing) once 1.2.150 is released.
- **Translations:** the two strings in the 34 tables are machine translations, unreviewed.
- Check the column in the Win32 and Mac windows on screen. Previous checks covered their tests,
  GTK under Xvfb and a real swarm in the Web UI.

## Peers tab Port column (D94; issue #18; built 2026-12-09, 1.2.148)

The Port column and **Show Port Column** in Win32, GTK, the Mac and the Web UI. Checked
2026-12-09: the two strings in the 34 tables by Gemini and Codex (hr and sr fixed); Win32 light at
100, 150 and 200 % with the column on and off (Hetzner Windows Server 2025, `capture.ps1`; 150
and 200 % through `LogPixels` and a restart, the 1024x768 screen caps the live override at
125 %); the Mac at 2x on a NoMac Mac (macOS 26.6, a HiDPI virtual display made the main one):
column, off from the right-click menu, on from View ▾, sort by port, kept in the ini, and the
Accessibility tree (what VoiceOver reads: IP, Port, Client... and the cells). The wiki picture
`images/tab-peers.png` was retaken at 100 %. Open:

- **Answer issue #18** (the owner: posting is outward-facing) once 1.2.148 is released.
- **Hebrew "port":** both reviewers prefer פורט to the table's פתחה; the table uses פתחה in ten
  places (Preferences, Connect to Remote), so ColPort keeps it. A native speaker could settle
  the term for the whole table.
- **Not seen:** a dragged Peers column order with the item turned off and on (the Port column
  comes back second); Win32 dark at 150/200 %; a real Retina Mac (the NoMac VM draws no GPU
  effects: its snapshots show the sidebar white and the tab strip black, as `tools/mac-vm`
  notes).
- GTK's IP column cuts long IPv6 addresses with the column off, as it did before (190 px).

## Fake download check (D93; released in 1.2.145)

In Win32, GTK, the Mac, nox and both Web UIs, with the 34 other tables machine-translated.
Open:

- **Native review of the machine translations** (Sonnet, 2026-12-05): the 34 D93 strings in the
  34 other tables; check the Status column's "Held: suspicious" fits a narrow column in the long
  languages (da, fi, de).
- **The file list in the review and the Files tab marks (1.2.146), leftovers:** the Mac's Files
  tab has no tooltip with the reasons (its table has no per-cell tooltips here). A flagged file
  set to Don't Download loses its ⚠ in the hosted Web UI while it is skipped (its reasons are
  worked out from the files as they are), and on the desktop after a restart (the reasons are
  worked out once, from the files then); the review keeps them. The Files tab's name cell shows
  a file's real name, so a clean file named `⚠ x` looks flagged there (the review and the
  tooltips write it out). The Windows review has no scroll bar: 20 lines of at most 72
  characters (547 px with long paths), so long paths lose their middle there and look alike.
- **Remote windows show no marks.** A window connected to a server does not check (the server's
  nox does), and the protocol forwards engine alerts only, so the server's holds show there as
  plain stopped torrents and its Start does not open the review (the server stops it again). Needs
  a mark field or a settings mirror in the remote protocol.
- **A held torrent's empty files.** The engine's check creates the torrent's own 0-byte files
  (files whose length is 0 in the torrent) even in upload mode, as libtorrent does; no other file
  is created and no data is written (the swarm test checks).
- **The Mac at run time:** seen on the Intel macOS 15.8 VM with the released 1.2.145 app and the
  18 samples (2026-12-05): 7 held, 14 in Suspicious with its warning icon, the General tab's
  Suspicious line, Why Suspicious? from the Torrent menu, the held review (Keep on Hold, Remove
  Torrent, Download Anyway) and Download Anyway's question; Return did nothing in either, Escape
  cancelled and the torrent stayed held; a marked one's review offers Not Fake, Remove, Close.
  Open: NSAlert puts the first choice, Download Anyway, at the right end, where a Mac's default
  button usually sits (none is default; putting Keep on Hold there would read safer); the Add
  window's banner (it wraps at the width the window opens with) not seen on screen. Why
  Suspicious? in the menu bar is greyed, not hidden, when it does not apply (hiding needs
  `ui/target.rs` and a look).
- **Review leftovers (2026-12-05):** the engine keeps no upload mode in resume data, so a
  restored magnet still waiting for its check runs without it until its first status (about a
  second; it has no metadata to write with unless that came in the gap); keeping the flag in
  resume data would close it. A hosted Web UI offers Skip Flagged Files from the files' priorities
  now, the host from those at the check; when they disagree the host refuses and the page gets
  no word. A mark read back whose torrent is gone (removed while the program was closed) is kept
  in the preferences for good. Download Anyway starts a torrent that was added stopped (by
  design: the button says download).
- **Seen on GTK (Xubuntu VM, 2026-12-05; everything worked):** at the default width the Status
  column cuts "Downloading · Suspicious" to "Downloading…" (Win32 is wider by default); a tooltip
  with the reason, or a wider default, would help. The Add window's banner gives only the main
  reason (all GUIs); its "the files the reasons name" covers the strong signs only. (Return on
  Download Anyway's question no longer confirms it since 1.2.145.)
- **Release review leftovers (1.2.145):** read-back marks whose torrent is gone are never
  dropped, and a stale one makes a later add of that torrent skip the check (expire marks still
  unmatched after the first full status, once that is known to name every restored torrent);
  the hosted Web UI's General tab runs the check on every refresh of a selected torrent (cache
  it per torrent); in-session, a v2-only magnet's mark is under its v2 hash while the hosted
  page looks under the v1 one, so the page shows no mark until a restart (the host still holds
  it); the review's shortened name can hide a trailing `.exe`; the Mac review has no default
  button.

## Release review 1.2.140 (2026-12-05)

- Left from SECURITY-REVIEW.md "Release 1.2.140" (D92): a failed reservation's rollback
  (`file_pool.rs` Unsupported and error paths, `make_all_allocated`'s Failed) can remove a file
  a second torrent with the same paths already opened (cross-seeding into one folder, a full
  disk at once); remove only files the pool never handed out, or accept. `create_dir_all` runs
  before the file-system answer, so a refused file system (NTFS, exFAT, SMB) keeps the empty
  folders of a torrent removed before it downloads; check the save path with `statfs` first.
  Files reserved by a first write or an export are not added to `rp-allocated` (a crash before
  the next save leaves a full-size `.!ut` that Delete Data keeps). The deny-list cannot see
  through overlayfs, ecryptfs or FUSE (mergerfs), and OpenZFS on Linux may answer `fallocate`
  without reserving (unchecked). A Linux or Mac remote window to a Windows engine shows the box
  enabled (the engine ignores it), as Win32's does. A check's answer that comes while the
  session shuts down is not read (the exit loop reads only moves and renames), so files it
  made in that moment are not recorded. A torrent in upload mode (also the scheduler's
  Seeding only hours) reserves its files at their first write, not at its start.

## Release review 1.2.137 (2026-12-05)

- Info items left (SECURITY-REVIEW.md "Release 1.2.137"): `rename_file` runs `create_dir_all`
  before its rename without the mount check (`disk/mod.rs`), as `PartFile::flush_metadata`
  does (Disk and storage); the host's "Trackers for new downloads" list is added to every new
  public download, so a hosted Web UI session sees it in that torrent's Trackers tab; a
  hand-edited stored list over 200 trackers, its box on, blocks every OK and Apply
  (`pref_pages::check`; `from_stored` does not cap it), as invalid lines already did; an old
  `.damaged-` copy of an ini file whose first byte is `{` is cleaned as JSON and keeps its
  `key=value` secrets.

## Release review 1.2.93 (2026-12-02)

- Left as they are: Linux caps the UDP buffers at `rmem_max`/`wmem_max` (208 KiB by default)
  unless raised, which the granted-size log shows; the Web UI's Peers menu replaces the browser's.

## Bug hunt findings (2026-11-21)

- **2026-11-21_114756_1795258076:** the GTK (25-27) and macOS (28) fixes passed on the
  VMs (BUGHUNT-2026-11-21.md "VM run"); 34 has no trigger and stays read only.
  **2026-11-21_233038_1795300238:** the owner decided the follow-ups (that file's "Follow-ups
  decided"): A-H fixed in 1.2.73, I-N accepted as known behaviour. The
  fixes' own follow-ups (forged-layer pieces kept as "have", a complete
  v2-only torrent unable to refetch layers from seeds, the shim hashing under the lock, and
  more) are listed at the end of that file's "Fixes in 1.2.71".

## Bug hunt findings (2026-11-05)

- Not run: the GTK tray's Exit during the closing window (it calls the same
  `quit_app`; a private bus has no tray). Driving GTK's save dialog under Xvfb: a close is ignored
  while that modal dialog is up, and it hands the file over about 0.5 s after Return.

## Security and TLS

- Open from the 1.1.32 review (2026-11-02_220138_1793653298; details and proposals in
  [SECURITY-REVIEW.md](SECURITY-REVIEW.md#open-2)): the self-update's checksum and setup share
  one origin (sign `SHA256SUMS` or the setup); `ROOKPARCEL_UPDATE_URL` / `_FILES` still work in
  release builds (https, or plain http to this machine only). The merkle tree and hash picker
  have a fuzz target since 1.2.119 (`hash_picker`); it found that `HashPicker::verify_block_hashes`
  (no engine caller yet) leads to block-hash requests whose proof `validate_hash_request` rejects
  when it reaches the root (the in-piece layers counted twice in `pick_hashes`, it seems): fix
  when it is wired up. Fixed in 1.2.118: search fetches run on a shared pool of 32 and a
  replaced or stopped search's queued fetches are never made (one in flight still runs to its
  30 s timeout: `http_get` has no cancel); a v2 file tree's directory paths are capped at 16×
  the info section, at least 1 MiB (`MetadataTooLarge`); keep ping low's uTP signal counts
  hosts (an IPv4 address or an IPv6 /64), not sockets.
- [SECURITY-REVIEW.md](SECURITY-REVIEW.md): fuzz runs are short (120 s per target
  per push). A peer's hash-work budget resets on reconnect; the reconnect delay
  bounds this. Spoofed uTP SYNs hold peer slots until the handshake timeout, as in
  libtorrent. Resent-SYN handling and `MAX_OUTSTANDING` need libutp interop.
- SSRF mitigation refuses loopback tracker paths outside `/announce`, including
  loopback scrapes. A local tracker on another path needs `ssrf_mitigation` off.
- Certificate revocation is not checked on the SChannel tracker path. Missing
  intermediates can still be fetched synchronously by SChannel; macOS trust
  evaluation may fetch intermediates or revocation data synchronously too. Move
  handshakes off the reactor if measurements show a stall.
- macOS Secure Transport is deprecated and supports TLS 1.2 at most. Replacing
  it with Network.framework requires handing over the socket; an alternative
  TLS library would change the current dependency policy. Server identities use
  the exported but undocumented `SecIdentityCreate` via `dlsym`; a temporary
  keychain is the public alternative if that symbol disappears. The backend
  requires macOS 10.14 APIs; the Mac GUI needs macOS 26 (D95).
- Web seeds and proxy tunnels need loopback HTTPS tests with a trusted test
  certificate. SChannel certificate-chain delivery needs a real CA-chain check.
- HTTPS Web UI: open in Firefox and Chrome, compare the printed fingerprint,
  accept the certificate, log in and verify live `wss://` updates. Prior checks
  used OpenSSL/curl and loopback tests. Check the LocalService CNG key store with
  a real Windows service. nox takes its certificate files on the command line only;
  the Win32 GUI's Web UI page has an HTTPS box (its own certificate), GTK has no Web UI
  page, the compatibility shim has no certificate fields, and listener changes need a restart.
- `schannel::tests::keys_left_by_processes_that_are_gone_are_swept` has used a per-run key
  name since `7f77205a` (2026-11-05). A Windows WebSocket thread can keep the persisted
  CNG key alive after server stop; closing and joining connections would release
  it at exit rather than the next start.
- When porting bundled code, update THIRD-PARTY-NOTICES.md's module list and each
  file's origin/copyright header. Implement the qBittorrent API from published
  API documentation; do not copy its source or Web UI assets. Click Help >
  Third-Party Notices in both GUIs to check the embedded text.

- Files tab menu (2026-11-02_230210_1793656930): matches µTorrent 2.2.1's since 1.1.35 but for Scan for viruses (no scanner to run; 2.2.1 greys it without one). Hand-check on a real PC: Open (an `.exe` in a torrent runs, as in µTorrent and Explorer), Relocate of a file on disk and of a missing one, and the GTK popover's Priority submenu.
## Owner hand-test findings (2026-10-27_225501_1793138101)

Reported by the owner on a Win32 build; fixed 2026-10-28_075806_1793170686 (see the
changelog) and awaiting the owner's re-test on a build that shows `1.0.2-dev.<commit>`
in its title bar. Still open from that round:

- **Re-test on Win32:** scheduler grid (no flicker while dragging; dark green / light
  green / white / light red cells, black lines; greyed table when the scheduler is off),
  toolbar Add / Add from URL / Remove and the four amber checking icons at 16 px and at
  150 % DPI, alternate row shading in the torrent list and the detail tabs (UI Settings
  box), a Stopped row's empty speed cells, no blank row after an add or while hovering rows
  (found and fixed 2026-10-28_083421_1793172861), and the new keys
  (Ctrl+S / Ctrl+T / Ctrl+Shift+P start / stop / pause, Enter for Properties, Del and
  Shift+Del shown on the context menu). Ctrl+Space was left to the list view, whose own
  key it is (toggle the focused row's selection).
- **Checking progress:** several newly added torrents sat at "Checking 0.0 %" together. Since
  1.2.70 a check waiting for its drive (one per drive, D48) reads "Queued for checking"
  (`TorrentStatus::check_queued`); re-check with many adds on one drive.
- **Hand-check on GTK:** alternate row shading (while scrolling, after a folder opens or
  closes in the Files tab, when sorting, selected and hovered rows, a dark theme, the UI
  Settings box on and off) and the Ctrl+S / Ctrl+T / Ctrl+Shift+P / Enter keys. The
  scheduler colours are shared.
- **Alternate colour:** the shade is the window colour at 15/16 (about `0xF0F0F0` on
  white), not sampled from 2.2.1; compare on the owner's machine.
- **Build string:** `cargo build` without `ROOKPARCEL_BUILD` reads git at build-script time
  and reruns when HEAD moves, so a plain cargo build in a dirty tree shows its last
  commit without `.dirty`; `1_build.bat` sets the exact suffix every time.

## UI icon coverage (audit 2026-10-28_090116_1793174476)

Before the audit the GUIs embedded 35 of the 131 bold symbols (11 toolbar, 24 runtime
states). Now `rookparcel_frontend::icons::UiIcon` (67 symbols) also covers the category list,
the detail tabs, the Preferences pages and the menus. File-type icons stay the OS's (Win32
`SHGetFileInfoW`, GTK `content_type_get_icon`).

- **Win32** (1.0.4–1.0.7): tree, tabs and Preferences tree via image lists; menus via
  `command_icon` (`app.rs`) and `icons::menu_icons` on the main menu, every `popup()` menu and
  the Add / RSS dialogs' menus. Greyed items get a grey copy; submenus and Disable / Enable
  Feed carry theirs in the item data (`icons::tag_item`). Without icons on purpose:
  check-marked items (the mark takes the place), Exit and Remove And.
- **GTK** (1.0.6–1.0.7), not yet seen running: sidebar, tabs and the Preferences page list
  (a `ListBox` in place of the `StackSidebar`, which shows no icons). Menus stay text only:
  GTK 4 popover menus show icons only in button rows.

Still to check: GTK on Linux (sidebar and Preferences row spacing, Alt+mnemonics on the tabs,
the dark palette, an error jumping to a Preferences page selecting its row); Win32 at
125–200 % (since 1.2.111 the Preferences page tree follows a live DPI change), RTL (mirrored menus may
mirror the bitmaps) and the tray menu on screen; the Web UI (`nox`) was not audited.

Toolbar redesign (2026-12-02, 1.2.99, D90): the owner found the bold toolbar icons hard to
read ("still look very potato") and chose candidate C of
[docs/art/toolbar-candidates-2026-12-02](art/toolbar-candidates-2026-12-02/README.md), redrawn in
`assets/toolbar-icons`. Seen in Win32 (light, dark, and 125/150 % on the Windows VM, 2026-12-03) and GTK (light, dark, 2x). Open: the menus and category list still use the bold set, so a matching restyle of those
is a possible follow-up if the owner wants one family. Optional (moved from PLAN.md): hand-drawn 20 px
globe and pylon, dedicated 48/64 px drawings, a Web UI globe matching the network globe.

## Win32 layout and dialogs

- Search Results lends its state for the whole of an Add dialog opened from a result (the host
  lives in the state): a repaint of its list meanwhile shows blank cells until Add closes. Taking
  `Host::add` out of the state needs `app.rs` changes (1.2.129).
- The system-message-font change needs visual checks on Properties, RSS,
  Remote, Auto Shutdown, notices and the remaining Preferences pages, especially
  long translations. Older changelog pixel sizes used Tahoma and are historical.
- Add New Torrent: `Advanced...` needs properties on `AddTorrentParams` before
  the torrent joins the session. The current Win32 dialog already has the
  resizable one-column layout and `Don't show this again`; do not re-add these.
  Check a multi-file torrent, folder deselection, priorities, labels, recent
  Save In folders, the renamed root, resizing and persisted size; confirm skipped
  files stay off disk. A failed add leaves its chosen label in `rookparcel.ini`
  (harmless). Adding an existing torrent refuses it rather than offering to merge
  trackers as 2.2.1 did.
- Preferences: click every page, OK/Cancel/Apply, Ctrl+P, toolbar, Browse, Reload
  with a real IP filter and Advanced at 150% DPI. The proxy controls and password
  sealing are implemented; verify DPAPI with a second Windows account (a copied
  sealed value becomes empty there). Unix proxy passwords remain plain text;
  libsecret is open. A new engine setting needs a `settings::TABLE` row.
- Preferences defaults for peer connections/upload slots apply to future adds,
  not existing torrents; setters now exist if live propagation is wanted. Both
  defaults are unlimited, unlike 2.2.1's remembered 50 and 4. `aio_threads` is
  read only at session start; `hashing_threads` by nothing. Win32 and shared
  `pref_pages` still have separate field tables and must be kept in sync.
- Dialog procedures hold `&mut State` across calls that can notify the same
  procedure; a `RefCell` pattern like `app.rs::with_app` would be stricter.
- Create New Torrent: click Add file/directory, Save As, progress, Cancel and
  Start seeding. Source tag, pad-file and DHT-node controls are possible extras,
  not part of the remembered 2.2.1 dialog. The Unix symlink/attribute creation
  tests changed to hybrids and need a Unix run; `resolve_duplicates` can now
  construct its fixture using `CreateTorrent`. Deprecated mutable-torrent cases
  remain unported.
- Torrent Properties: test one/several torrents, mixed boxes, invalid trackers,
  greying and 150% DPI. Compare 2.2.1's General tab, target-zero semantics, both
  targets needing to be reached, default 150%, and unchecked upload-limit action.
  Properties > Advanced and frontend-only `rss.*` Advanced rows still need a
  design based on the reference client in `z_exclude_uTorrent/`.
- Compare with the owner's real µTorrent 2.2.1 in `z_exclude_uTorrent/` (gitignored; moved
  from PLAN.md 2026-11-14): its Add dialog was inspected via scripted captures and control
  dumps, the remaining wording and behaviour need comparison. The owner captured all 15
  Preferences pages (General through Advanced > Run Program) as
  `z_exclude_uTorrent/screenshots/*.webp` on 2026-10-26: compare each page of our
  Preferences against them (Road to 1.0 item 9).
- Seeding goals lack an end-to-end app-loop check and a real Logger check of
  `seeding goal reached`. A goal's upload cap persists as the torrent's own limit
  after raising the goal; the upload-slot override has no separate stored flag.
  D68 (1.2.45, the default goal off unless its box is ticked, once per torrent)
  ran in tests only: an updated real profile, the three GUIs' Queueing pages and
  the Web UI's new box label are unchecked; the 3 new strings are machine-made
  in 34 tables. The Web UI's Statistics and qBittorrent's "Finished" filter were
  not looked at for torrents a goal stopped and the user started again.
  Properties waits up to 2 s for trackers on the GUI thread and leaves a blank
  unedited tracker box alone on timeout. Shim `addTrackers` gives each URL a new tier.
- Windows Integration: check actual HKCU registration, Explorer/browser opens,
  autostart and Start minimized after login, every box and Apply; tests touched
  scratch registry keys only. Check Default Apps on Windows 10. Windows'
  hash-protected `UserChoice` can override registration. Removing an association
  removes only entries naming this executable and does not restore the previous
  app. Startup checking defaults off and is skipped for `--minimized`.
- Main window: second-monitor `WM_DPICHANGED` tried in 1.2.121 (100 % ↔ 150 %, clean both
  ways; the run is in the 2026-12-04 archive of closed entries). Compare torrent-list
  columns and Pieces columns with 2.2.1; Pieces' first column cannot be right
  aligned in a Win32 list view. Pause does not toggle to running; Start resumes.
  The accepted empty-session working set is about 20 MB; measure before memory
  work such as lazy shell32 loading or the manifest's `SegmentHeap`.
- One old full Windows test run omitted the win32 result without a captured
  error; isolated and later full runs passed. If it recurs, capture exit code and
  full output to identify a crashing hidden-dialog test.
- "Show current speed in the title bar" (`ui.title_speed`, 1.1.22, off by default;
  `D:x U:y - Rookparcel <version>` as 2.2.1) is tested on the hidden main window and in a
  demo screenshot; check it live in both GUIs. Remote windows keep their own title. The
  Preferences dialog grew 30 dialog units for the Web UI page's new fields (1.1.22): check
  that every page still looks right at 100-200 % DPI.
- Torrent search (D41 slice 3, 2026-10-30_123154_1793359914): tried at 100 %
  in a portable `--demo 40` copy against the VM's Prowlarr (the drop-down's
  hint, Enter to Search Results, live results, Test "OK, 8 categories", the
  Edit dialog's empty key box). A second monitor's `WM_DPICHANGED` (100 % to
  150 % and back) was tried on the test PC (1.2.124). Still check by hand:
  200 % DPI; the translations' lengths in the arrow's menu, the hints and the
  results window's buttons (they widen to their text; the source dialogs use
  `fit_texts`); a live Add in a real session (the Add dialog on and off, a
  magnet and a `.torrent`, a result already in the list); the drop-down's
  look beside the box under other themes; Alt+Down and Escape in the box; RTL.
  As in GTK, no source can drop its stored key: remove and add it again.
- UI Automation (2026-12-21, 1.3.61 on the Windows ARM64 VM): selecting the Logger tab and
  expanding the Options menu bar item often return `UIA_E_ELEMENTNOTAVAILABLE` (0x80040200),
  though the tab does switch (the issue #42 check retried, and posted Ctrl+P's command for
  Preferences). `tools/gui-drive/windows` does neither yet. Find out whether the main
  window's tab strip and menu bar recreate their providers on the action (a screen reader
  would see the same).

## GTK desktop checks and limitations

- The default 780-pixel Add window on Debian GTK 4.18 shows only part of Priority
  and can hide its sort arrow. Widening the window to 1,000 pixels or scrolling
  horizontally reveals the whole column. Revisit the initial column widths with
  long translations and small displays.

- 2026-11-21_114756_1795258076 (bug hunt 25-27 VM run, all passed): two small notes. Ctrl+L
  did nothing while Create New Torrent was open (fixed in 1.2.73: every dialog has it); and after the tray
  came back from a panel restart, a main window shown while the panel was gone sat at y=0
  under the panel (the window manager placed it then).

- Hand check of the Files tab menu and label folders (Xubuntu, 2026-11-03_090534_1793693134,
  all passed). UX notes: after the file chooser's "Replace?" a refused Relocate now shows an
  error dialog (re-check); Prioritize by File Order on three files gives High, High, Low (priorities 7, 5, 3, and
  5 reads High); a torrent whose data checks complete on add logs "finished downloading" and
  notifies "Download Complete"; the torrent menu is taller than a 620 px window (Label and
  Properties need scrolling); re-check D50's Ctrl+A in the Files list on Linux. Not checked: the
  remote-window case, an empty label, nested labels.

- Lower buttons and fields (1.2.37, 2026-11-10_105049_1794304249; `CSS` in `crates/gtk/src/app.rs`):
  checked under Xvfb in GTK's default theme and Greybird. Open: the owner's look on a real
  desktop (is 26-28 px right beside Windows?), Add New Torrent, Properties, the search windows
  and the Setup Guide, Yaru/Arc/Breeze, a scaled display. Create New Torrent logs GTK's "natural
  size must be >= min size" for one box (older than this change): find the box.

CI builds/tests the GTK client, and the owner found the GUI fine on 2026-10-23.
That broad check does not establish that every detailed case below was tried.

- Add New Torrent: test default/narrow sizes, Save In/Label menus, picker/free
  space, folder expansion and keyboard navigation, mixed checkboxes, multi-row
  Space, priority readback, thousands of files and scroll position, renamed root,
  Escape/Cancel, a real magnet and a restart while awaiting metadata, and RTL
  arrows. GTK's `Don't show this again` and pre-add Advanced options remain absent.
- Preferences: check long captions, greying, pickers, Random Port, IP filter
  reload/status, Advanced filter/changed rows/Set/Reset/Enter/True/False, invalid
  values and focus/page changes, OK/Cancel/Apply/Escape, the language notice, and
  live rate/move/auto-load/seeding-goal effects. Web UI remains a missing page; Scheduler
  is present.
- Dialogs: test scheduler click/drag/fast drag, hover/legend, disabled state,
  long translations, Arabic layout and a live hour boundary. Neither GUI's grid
  has keyboard control. Test Properties' mixed-value cycle, invalid trackers and
  unfinished-torrent double-click; Create's big-folder progress, cancel/close
  while hashing, save name/folder and Start seeding; labels/limits, New Label,
  Set Download Location and Initial Seeding greying in context menus.
- Auto Shutdown: start with `ROOKPARCEL_POWER_DRY_RUN=1`, checking countdown,
  Cancel, new work cancelling it and Quit; then test real logind suspend. Power
  availability is read once at startup, so policy/battery changes need a restart.
  FreeBSD/OpenBSD/macOS can only Quit through this UI; logind is unavailable.
  Power entries are separate check actions so each can be disabled independently.
- RSS: test a public feed end to end, clipboard URL, status, filter preview,
  Quality, ordering, History/Clear, tree feeds/items, download double-click,
  menus/deleting the displayed feed and `rss.dat` persistence. While feed items
  show, torrent toolbar buttons still act on the hidden torrent selection.
- Torrent search (D41 slice 4, 2026-10-30_122748_1793359668): tried under Xvfb
  on Xubuntu against its Prowlarr (menu, All sources, results, a wrong key's
  401, header sort, double-click to the Add dialog, Test, Edit, a check box).
  Still check on a real desktop: GNOME/KDE themes, the menu button linked to
  the entry, keyboard-only use (Enter in the box, the menu by keyboard, Enter
  on a row, Escape), Stop while a slow source answers, closing the window
  mid-search, the Add dialog turned off (magnet and `.torrent`), a result
  already in the list, a Jackett `all` source, a source behind the proxy,
  RTL, long source names, a remote window (sources are its own, searched from
  this computer) and Add/Remove keeping the picked mode. No source can drop its
  stored key (the Web UI's `clear_key`): remove and add it again.
- Detail tabs: check narrow General layout, tab sizes, map height and scrolling,
  Blocks cells, dark-theme graph, Files priority menu/readback, Logger tailing
  only at the end, restored tab/split positions. The piece map now renders visible
  rows only; check it with many pieces on a real desktop. Details follow the
  first selected torrent, with no focused-row preference or View hide control.
  Bars/maps follow `frontend::palette::DARK` under a dark theme since the 2026-11-09 theme
  pass; the scheduler grid only picks a theme change up when its dialog is opened again.
- Desktop integration: check GNOME/KDE, X11/Wayland, every box and Apply,
  `xdg-mime` defaults, file-manager/browser opens, restart/moved executable,
  login autostart/minimized, startup question and a missing XDG applications
  directory. Turning an association off resets all user choices for the type,
  not only ours. Moving an AppImage invalidates its entries until set again.
  `GenericName` is always English; `Comment` uses the current language.
- Tray: check KDE Plasma, Xfce, GNOME AppIndicator and plain GNOME without a
  tray; panel sizes, tooltip rates, left-click, Show/Hide menu, every entry,
  close/minimize boxes, hidden Exit/Ctrl+Q, minimized login, watcher restart and
  completion notifications. Check X11/Wayland; compositors may not report
  minimized state, in which case minimize-to-tray stays a normal minimize.
  Tray menus lack Auto Shutdown in both GUIs (global limits since 1.3.4; check the GTK
  submenus on a real StatusNotifier host).
- Icons (D27): the bold artwork is integrated in both GUIs (state icons and toolbar from
  `frontend::icons`; see "UI icon coverage"). Check the actual toolkit rendering.
- Icons: check installed themed icons, tray `IconName`/`IconThemePath` across
  hosts, list/Trackers textures, About and DPIs beyond 100%. The chosen family is
  provisionally Verdigris via `app-icon.txt`; non-MSVC Windows builds retain a
  generic icon and Explorer may cache an old icon after a swap.
- amd64 under `qemu-user` on the Debian VM (2026-12-21): three tests fail there and pass
  natively, also on 1.3.60 (`081df894`): `webui::tests::a_cancelled_magnet_removed_in_the_same_batch_runs_no_added_program`,
  `unix::signals_stop_cleanly_and_notify_systemd` (nox daemon test) and
  `app::tests::the_added_program_runs_for_a_magnet_after_its_dialogs_ok_only`. All start
  programs or send signals, which qemu-user handles its own way; native amd64 CI is the
  reference. Copying the tree from the Mac with `tar` stores accented file names
  decomposed: normalise them to NFC on Linux, or `backup::guide::tests::the_pages_are_written` fails.

## Themes (researched 2026-11-02_110639_1793613999; theme pass 2026-11-09_152030_1794234030)

The owner's wish (PLAN, Future improvements): included themes and third-party ones, with no
extra resource use. What landed (D63): the Web UI's nine themes with third-party CSS files, a
server and a per-browser choice; `frontend::palette` for the drawn parts; GTK's bars, maps and
Blocks cells follow a dark theme (the GTK theme's name, `gtk-application-prefer-dark-theme` or
`GTK_THEME=<name>:dark`; the Settings portal's colour scheme was read in 1.2.23-1.2.28 and
dropped in 1.2.29, since plain GTK 4 widgets do not follow it and it put dark icons over light
widgets); the scheduler's Off cell is the surface colour in every UI. Still open:

- **Win32 dark mode (D64, 1.2.24-1.2.29):** built as [DARKMODE.md](DARKMODE.md) designed it.
  Checked on the Windows 11 VM (2026-11-09, 1.2.29; `tools/win32-shots` run in the console
  session through `tools/windows-clean/desktop/in-session.ps1`, 150/200 % through a 3840x2400
  screen mode and `SPI_SETLOGICALDPIOVERRIDE`, which offers only 125 % at 1024x768): the live
  flip of Windows' *Choose your mode* both ways with Preferences and the Add URL prompt open
  (`flip-test.ps1`), dark and light at 100, 150 and 200 %. Still to check by hand: a Windows 10
  1809 (17763) VM, where ordinal 135 is `AllowDarkModeForApp` and the DWM attribute is 19; the
  file picker (a system dialog) follows Windows' own mode, not the preference; the updater's
  marquee progress bar and the message boxes stay the system's (the marquee needs the visual
  style, `MessageBoxW` cannot be themed); the header's drag image stays light while a column is
  dragged; the Advanced page's `*` marks and the Preferences note under Theme are plain text;
  multi-line edits have `DarkMode_Explorer`'s light frame (the price of dark scroll bars). **Icon room (1.2.32, 2026-11-10):** the torrent
  list answers -1 instead of `I_IMAGENONE` outside the Name column, so no cell keeps an icon's
  room: the `#` column's `*` (found missing 2026-11-09) and Size are whole in light after a
  switch, and left-aligned cells start 18 px further left in both themes (kept by the
  owner, 2026-11-10). `controls::dark_cell_text` was written around that room and is
  probably no longer needed; removing it wants a dark pixel comparison first (after a switch
  to light, right-aligned numbers sit 2 px left of a fresh light start).
  **Column lines (1.2.31, 2026-11-10):** `theme::paint_list` takes `DarkMode_Explorer`'s column
  lines out of the area below a report list's rows. To check by hand: a selection rectangle
  dragged over the empty area, flicker while a column or the window is resized, and 150/200 %
  (the lines' width there was not measured). **Status bar (1.2.32):** the dark bar draws its
  simple-mode help text; to see by hand with the pointer over a toolbar button.
- **Icon skins:** icon packs are built (1.2.100, [ICON-PACKS.md](ICON-PACKS.md), D91); the 1.2.102 release review's Low finding (a size folder named `016` or `+16`) is fixed in 1.2.115; open: a converter for µTorrent `.btskin` skins (their tiles are documented, mapped in ICON-PACKS.md; no sample could be found online on 2026-12-03, and their colour file would need a colour-theme feature of its own). Earlier notes: 2.2.1 read replacement images from its settings folder (`toolbar.bmp`,
  `tstatus.bmp` and, from memory, others: confirm against the owner's copy; its exe is
  UPX-packed, so the names were not read from it) and people shared packs. We would load PNG
  strips from the settings folder at start, falling back to the built-in icons; nothing is
  loaded or kept when no pack is there. A colour file for the drawn parts (the
  `DrawPalette` fields) could sit beside the skin.
- **Hand checks of the themes:** each built-in on a real phone and in Safari; a third-party
  file on a hosted (Windows program) Web UI, whose settings folder is the themes folder's
  parent; Windows High Contrast (`forced-colors`) with the bars; the GTK bars under
  `HighContrastInverse` (`Adwaita:dark` and the portal's `prefer-dark` were run on the Xubuntu VM
  on 2026-11-09: dark icons and bars under the first, light widgets and icons under the second;
  the Mac app in dark was seen on the unlocked Mac VM's screen the same day and is right, while
  its `ROOKPARCEL_SNAPSHOTS` picture draws the tab strip white: a `cacheDisplayInRect` artefact);
  a GTK tray
  icon with a symbolic variant for dark panels; the macOS status item as a template image (today the
  coloured mark, D60).

## Done bar and Comment (issue #21, D99; built 2026-12-10, 1.3.6)

- **Not seen:** the GTK and Mac Comment lines in a window (code and tests shared with Win32,
  which was pictured); GTK's coloured bars under a real dark theme (pictured light under Xvfb);
  the Web UI's new bar classes in a browser (the theme test checks the colours).
- **Remote mode:** a GUI connected to a remote session shows no Comment line, since
  `TorrentHandle::metadata` does not cross the network; carrying it would need a remote command.

## Colours and cut-off text (D100; 2026-12-11, 1.3.6)

- **Audits do not see:** menus, tooltips, the toolbar, list headers on Win32 and GTK, tab
  labels on Win32, drawn text (General, Pieces, Speed, the Scheduler's day names), file
  choosers, Why Suspicious?, Connect to Remote, the closing and shutdown windows, error
  messages. zh-Hant's Win32 file picker opened after `capture.ps1`'s 4 s wait (raise it).
- **Left as they are:** GTK's Status cell in French (102 px text in a 97 px default column; the
  user widens it); the Add dialog's size and free-space line in Greek and French (a composed
  line, a few px; ellipsized with the frame); GTK's DHT cell in Persian and Arabic (reported 77
  px in 69 and 87 in 79, but an unellipsized label cannot get less than it needs: likely the aid
  measuring RTL text apart from GTK's layout). Wrapping the Add dialog's size line instead made
  the Greek window 812 px tall on an 800 px screen, so it stays one line.
- **Add window's info labels (Win32, seen 2026-12-11 in issue #22's screenshots):** German
  "Kommentar:" runs right up against its value; the labels are a fixed 36 units wide.

## Localisation

- Native speakers should review the 34 machine-translated tables; automated
  checks establish keys/placeholders/mnemonics, not wording. Edit
  `crates/frontend/lang/<code>.lng`; `ROOKPARCEL_LANG=<file>.lng` tries a loose table.
  Keep the English table as source/fallback and do not copy 2.2.1 translations.
- GTK RTL and the Web UI's RTL behavior still need desktop/phone checks. Bidi
  Latin-unit values can appear as `MB 91.6`; translated units could read better.
  Number/date formats are shared across languages. Plural rules are intentionally
  absent unless a translation needs them. Engine/OS errors, protocol values,
  CLI/console, API errors, gate diagnostics and Advanced setting names are not
  translated; API errors can reach the page's status bar.
- GUI language changes apply after restart; nox switches immediately and the
  applying page reloads, while other pages keep their texts until reloaded.
  Win32 remote windows share the base ini's language; GTK has its own ini and
  nox uses Web UI state. `ROOKPARCEL_LANG` overrides preferences. System selection
  uses preferred Windows UI languages, Unix locale variables and macOS CFLocale;
  daemons inherit their service account/environment. Registry descriptions use
  the language when written.
- Cut-off texts (2026-11-10_102840_1794302920, 1.2.35): `tools/win32-shots/capture.ps1
  -Audit` is clean for all 35 tables on the dialogs it opens with a fresh profile at 100 %.
  Not audited: texts that depend on state (errors, Web UI status, multi-torrent Properties),
  message boxes, menus, list columns, 125-200 %. `fit_texts` counts the Preferences tree as a
  control "before" a label, so a too-long label on a page moves 8 px left of its column.
  A native check of the shortened Greek `PrefWebUiNote` is wanted.
- Win32 fitting can still clip text or misalign fields after long labels grow.
  Recheck after the new font/layout: full translated screenshots did not cover
  every dialog/language. Notes on Advanced/Disk Cache wrap mid-word in some
  Russian/French/Greek texts even with fitting disabled; cause is unresolved.

## macOS and packaged Linux builds

- Both 1.3.67 AppImage jobs passed with a GitHub warning that
  `actions/cache/restore@v4` targets Node 20 and ran under Node 24.
  Update the restore and save actions together and test a fresh build and a cache hit.

- **rookparcel-nox-static (D107, 1.3.43, 2026-12-17).** Built and tested in the Debian VM
  (Podman): aarch64 natively, x86_64 under qemu; both static, `--version` in busybox, the HTTPS
  update check in Alpine, Debian, Fedora, openSUSE (and Arch, x86_64), refused with an empty
  trust store. The release job passed its first run
  on GitHub's runners (Docker, native x86_64 and aarch64; run 50002786612). 2026-12-17, aarch64
  in the VM: the Arch ISO (DHT and HTTPS web seeds only) downloaded with the right SHA-256, then
  35 minutes of seeding (1.04 GB up, 46 MB RSS), the HTTPS Web UI and qBittorrent API, the
  system unit's full sandbox (`Type=notify`, reload, stop in 0.05 s), `SSL_CERT_FILE` in
  busybox. Open: a real NAS or Raspberry Pi; an x86_64 download outside CI.

- 2026-11-21_114756_1795258076 (bug hunt 28 VM run): the app logs about 21 "Unable to
  simultaneously satisfy constraints" Auto Layout warnings at start, before any window is used
  (seen with and without the 1.2.72 fix, so older). Fixed in 1.2.73: the sidebar's cells,
  sized while the outline was 0 wide, now give way (0 warnings). Open: size the column once the
  sidebar has its width instead.

- **Native macOS GUI (D61, [MACOS_GUI.md](MACOS_GUI.md), 2026-11-06_094234_1793954554)** follow-ups outside its slices:
  move the GTK GUI onto `frontend::app` once the Mac GUI has proven it (about 1,500 fewer GTK
  lines, re-tested on Xubuntu); a macOS 26 VM, since the owner's VM runs 15.8 and the GUI
  needs 26 (D95); notarization, which needs an Apple developer account (the owner's question);
  status-bar speed-limit menus, absent in every GUI; a monochrome rook for the menu bar.
  The GTK notes below apply until slice K drops the GTK bundle on macOS.
  From wave 0 (2026-11-06_112123_1793960483): a 1024 px app icon source (the icns stops at
  512 px); native review of the 26 Mac menu strings (fa, sr, hr, bg, nb, pl, hu, it, zh-Hant
  and tr are the least sure); the dark-mode tab labels came out blank in one snapshot, to look at
  on an unlocked screen; macOS 15 shows "Preferences" as "Settings…" by itself.
  From wave 1 (2026-11-06_125550_1793966150): everything that needs a selected row, a mouse or
  the keyboard waits for an unlocked VM screen (context menus, sheets, check boxes, panels,
  shortcuts, drops; scripts in the slices' scratch folders).
  Slice G (2026-11-06_132853_1793968133): `UNUserNotificationCenter` refuses the ad-hoc-signed
  app, so notifications go through the deprecated `NSUserNotificationCenter` until a Developer
  ID signature; logout with a sheet open may still be held up (AppKit's own terminate, not
  `lifecycle::quit`); on the VM a 2-profile transfer with 256 KiB pieces connected but never
  downloaded while 16 KiB pieces worked: reproduce with nox on the VM and Linux to rule out an
  engine fault (1.2.19: 256 KiB pieces download over Windows loopback, a magnet through the Add
  dialog's flow and a stored `.torrent`; not the cause of (C) below; still unexplained).
  Slice L (2026-11-06_155728_1793977048, validated on the unlocked VM): the interactive checks
  above passed. Its four open items were worked in 1.2.19 (2026-11-06_162621_1793978781):
  (A) `RPAppDelegate` is now also `NSUserNotificationCenter`'s delegate and answers
  `shouldPresentNotification:` with YES. Checked (2026-11-06_200404_1793991844): on the VM the
  notifications were switched off in System Settings (`com.apple.ncprefs` flags without
  `0x02000000`, so `UNUserNotificationCenter` answered "not allowed"). Once the owner allowed
  them, the 1.2.19 release app showed "Download Complete" as a banner with Rookparcel in front
  and behind. **Follow-up (cosmetic):** usernoted files the id as a modern client, so the legacy
  centre is useless: its delegate, set at the start, only logs "You can't mix modern clients with
  legacy clients", and a legacy-only process was denied. Drop the legacy fallback and its delegate
  at the next Mac change.
  (C) Fixed in the
  engine: the stop came from the Add dialog ("Start torrent" unchecked: pause, then leave the
  metadata's upload mode), whose closed connections were reaped after upload mode had reset the
  peers' reconnect delay, so Start waited `min_reconnect_time` (60 s); a magnet added stopped
  keeps its `x.pe` peer across a restart (both in `tests/swarm.rs`). Not rechecked in the Mac GUI.
  A plain Stop and Start within 60 s still waits that long, as libtorrent 2.0.11 does.
  The 1.2.19 release dmg (2026-11-06_194729_1793990849): on GitHub's arm64 runner it ran 20 s and
  drew the Setup Guide; on the VM it mounted, verified, started portable and quit cleanly; its
  status icon is the coloured stamp, drawn the same in light and dark; `spctl` rejects a copy
  marked as downloaded. No real Mac is available (owner), so these stay open: arm64 by hand,
  Retina, the icon on a real dark menu bar, Open Anyway itself (it asks the owner's password on
  the VM), Hide Others, a drop on the Dock icon.
- macOS `.app` has started on the runner with Homebrew moved away, bundled
  libraries and strict codesign; a real Mac must check painted window contents,
  toolbar icons, file dialogs and interactions. The runner's local-network prompt
  obscures a black window body and names the runner host; a real display must
  distinguish a runner artifact from a paint bug.
- Check Finder `odoc`, browser `GURL` (including a link launching the app),
  AppKit event dispatch from GDK, `CFBundleGetMainBundle` after launcher exec,
  unregistered-bundle LaunchServices errors and login LaunchAgent behavior.
  Associations are available from the bundle, not a bare executable; disabling
  one points to Finder Get Info rather than resetting defaults.
- Check `NSStatusItem` clicks/menu/tooltip, Retina, light/dark menu bars,
  removal on Quit, Dock reopening and updates pausing while its menu is open.
  The item is visible in runner screenshots; its interactions are unverified.
  The GTK GUI bundle is arm64 only; Intel engine/nox build coverage does not
  establish an Intel GUI. GTK translations and fontconfig are not bundled.
  Network changes are detected by the 30 s reread rather than a PF_ROUTE socket.
- macOS-only flake: `a_tracker_reply_sets_the_external_address` sometimes misses
  a fake tracker reply in full suites, despite many targeted passes. The tracker
  accepted/read/answered at 0.12 s; no engine error/cause was found. Timeout
  diagnostics now request tracker state/session stats; inspect those on recurrence.
  A real affected announce times out after 30 s and retries.
- AppImages: open GUI/file dialog, schemas/loaders/icons/tray, `.torrent`
  association via `$APPIMAGE`, and HTTPS trackers using bundled OpenSSL on a
  desktop, including aarch64. Existing smoke checks of binaries and nox do not
  cover the GUI. The GTK plugin forces X11/XWayland; remove this only after a
  Wayland check. The AppImage catalog
  (AppImage/appimage.github.io#12506) starts the app on Ubuntu 22.04 (glibc 2.35):
  1.2.80 passed its lint but exited with "GLIBC_2.38 not found" (2026-11-25); 1.2.81
  builds them in 22.04 with GTK 4.14 built for them (D81). Open: the aarch64 AppImage on
  a real arm64 desktop, and a Wayland session on 22.04.
- [Headless Snap](work/done/snap-nox.md). Verify a Store install and refresh.
  ARM64 and [AMD64](work/done/snap-amd64.md) passed local revision changes
  and a loopback transfer. Ubuntu 24.04 blocked reads of parent cgroup CPU
  quotas during torrent creation. Hashes matched the unconfined build.
- [GTK Snap](work/snap.md). Before public release, test a real transfer,
  removable drives, Store updates and rollback, tray, notifications and
  desktop integration including autostart. System power actions correctly
  stay disabled when login1 is inaccessible. The strict build omits its host
  shortcut and autostart controls. [Public OBS and Launchpad](work/done/distribution-channels.md)
  need licence exceptions. Debian and RPM packages can be built independently.
- Flatpak: install/run both architectures on real desktops; check tray,
  notifications, associations and Background-portal autostart. Portal Apply is
  asynchronous, stores grants in `background.ini` and has no parent-window
  handle. The manifest's broad home access and logind permission need Flathub
  review; use download-folder access or document portals if required.
- Flathub submission still needs a git source, GTK screenshots/metainfo,
  verification of the `io.github.balls0fsteel` id, license acceptance and exception
  requests. The recorded Flathub policy requires the owner to write exception
  reasons; preserve that requirement from [RELEASING.md](RELEASING.md). Do not
  generate the owner's submission prose. Aarch64 bundles build but are untried
  on arm64 desktops. Plain Linux tarballs need the build baseline's glibc,
  OpenSSL 3 and GTK 4 libraries. FreeBSD packaging is later.
- **Container image (2026-11-07):** the first GHCR publish (1.2.21) passed: both jobs
  green, the package public from the start, `:1.2.21` and `:latest` (amd64, arm64) fetched without
  a login. Still to do: `docker pull` and a run of the published image, and run the arm64 image on a real arm64
  machine (a Raspberry Pi or an arm64 VM); only the amd64 image was built and run, on the
  Xubuntu VM with Docker 29's classic builder. Not tried: Podman, Docker Desktop on Windows or
  macOS, `--network host` with UPnP/NAT-PMP, Sonarr/Radarr/Prowlarr against the containerised
  nox (the arr-test harness ran nox on the host).

## Remote mode and Web UI

- **Repeated add race (2026-11-14):** nox answers a repeated add from its torrent list, which learns of a new torrent at its first status; a second add inside that gap gets 200 instead of 409 (`webui/search.rs`, `commands::add`, `rss.rs`); the engine still holds one torrent. Fixed in 1.2.118 for search, RSS and the Add dialog's adds (hashes handed to the engine are held for up to 60 s); the shim's `torrents/add` and native `/pa/add` keep answering 200 for a listed torrent.
- Both GUIs need remote hand checks against HTTPS nox: connect dialog focus,
  Enter/Escape, spinner/disabled controls and translated wrapping; bad port,
  password and absent listener; first certificate Cancel/accept, saved pin and
  changed certificate. Compare the printed fingerprint. Check title/list/add/
  pause/Properties/Preferences/Apply, typed server paths, Create with seeding
  disabled, completion notice and one disconnect message after stopping nox.
- Check local/remote process separation: a plain file-open targets the local
  instance; `--remote file.torrent` adds after connecting. GTK uses `NON_UNIQUE`;
  remote notifications use `org.freedesktop.Notifications` rather than
  `GNotification`, so Flatpak needs the corresponding permission instead of the
  notification portal. Each tray has its own bus connection/name.
- Remote windows run their own scheduler/RSS/seeding goals/folder automation/
  scrapes beside nox's, so two schedulers can conflict. Decide whether to disable
  or move these automations server-side. Labels belong to the window rather
  than nox categories. No automatic reconnect or stored passwords; DPAPI/libsecret
  could provide storage. Preferences folder pickers still browse the local
  computer; server paths in Add/Set Download Location are typed. GUI-only
  preference pages stay local; language is local and engine settings are remote.
- Web UI on Android Chrome/iOS Safari: real-phone long press, multiselect,
  scrolling, detail/action sheets, drawer, sort and Back closing the top layer.
  Desktop check: sorts, column drag/resize (the chooser opened on 2026-11-30), context menu, Shift/Ctrl
  selection, Delete/Space, dark mode, preferences validation/apply and magnet
  dialogs. Try native Properties on the real engine and in Firefox.
- Native Properties names individually selected torrents in GET URLs (about
  350 within the 16 KB head limit); Ctrl+A uses unlimited `all=1`. Tracker lists
  are fetched 32 at a time within one 5 s deadline, leaving blanks on timeout.
  Finished-torrent double-click cannot open the server's folder from a browser.
- A magnet's ready Add dialog appears in every page; first OK/Cancel wins and
  others close at the next tick. Other URL adds still bypass the page's Add
  dialog. Long-poll fallback is conditional on an actual deployment needing it.
- **Sonarr/Radarr/Prowlarr (audit 2026-10-29_161749_1793287069, from their source):**
  the ordered gap list is in [INTEGRATIONS.md](INTEGRATIONS.md) part 1. Share limits on
  add and the reported seed limits (Remove Completed) are fixed in 1.1.3. Decided: the strict
  Host check stays; its 400 names the setting (1.1.4). Real Sonarr, Radarr and Prowlarr
  passed against nox on Linux (2026-10-29, `tools/arr-test`), which found and fixed idle
  seeds' frozen seeding time (1.1.5). The hosted Web UI's paths are tested (1.1.6; its
  `removeCategories` now clears the window's label), and the live run against the Windows GUI
  passed (2026-10-29, `tools/arr-test` README). Still to run: a magnet
  grab with real peers, "First" priority / Force Start, and a mobile qBittorrent remote. Other shim
  gaps: logs, automatic management and cookies (tags are real since 1.2.61, D76; no-ops from 1.1.8).
  The shim's `search/*` is in since 1.1.19 (WEBUI.md): try it with a real qBittorrent remote
  app; its searches are in memory only, `descrLink` is empty and every source offers the
  same fixed categories.
  RSS exists but has the limitations described in the RSS section. The Bearer API key and the
  subnet whitelist exist since 1.1.10 and are off by default. A wrong-key failure is counted
  before the slow hash and undone on success, so a client's first burst of five or more parallel
  requests with a correct key could be banned for a moment, until one of them verifies. Not seen
  with the *arrs, which send their requests one at a time. Since 1.1.22 the Win32 Preferences >
  Web UI page sets both (tested in the dialog's test and a screenshot; hand-check a real key
  and subnet against the hosted server).
  States use documented `pausedDL`/`pausedUP`; change to 5.x `stoppedDL`/`stoppedUP`
  if a client needs it. `sync/maindata` stores roughly 50 field values per torrent
  per logged-in client; consider change counters at large scale/many clients.
- Restored `torrents/info.isPrivate` fills in at 128 per tick after a large restore.
  Saved Web UI preferences override CLI rate limits and port next start;
  revisit if surprising. The native page's 100k per-client model still needs
  measurement independently from the older whole-page gate.

## Web UI login outside the Web UI (investigated 2026-12-11_100945_1796980185; D101, 1.3.9)

Built in 1.3.9 (D101): a password typed into `webui.json` is hashed at the start, a damaged hash
is never the password (and the start says so), and `--webui-pass-file` / Docker's
`ROOKPARCEL_WEBUI_PASS_FILE` keep the password off the command line. Still open:

- A `login` command that stores a hash and exits (refusing while the state lock is held), so no
  short `run` is needed; `store_login` in service.rs made portable.
- A live change in a running nox (a pending-login file picked up by SIGHUP or polling): set aside
  by the owner on 2026-12-11.
- Hand checks: the Docker image with a real secret (`/run/secrets`), and `service install
  --webui-pass-file` on a real Windows service.

## Automation, RSS and daemon operations

- Scheduler: click the Win32 grid and verify a real hour boundary for Turn off,
  Seeding only and Limited. Clock polling can apply a mode up to 1 s late; Turn
  off shows per-torrent queued/stopped state rather than a scheduled status.
  nox runs scheduler only with `--webui`; shim scheduler preferences are unmapped.
- RSS: click Win32 layout at 100/150% DPI, Quality popup, feed tree menus/item
  list, filters/preview/History and a public feed through each GUI. Compare 2.2.1's
  Close-only dialog, tabs/toolbar/menu/item columns, 15 min refresh, smart repack,
  default label, interval/quality lists, episode syntax and per-episode filtering.
  A no-wildcard pattern matches anywhere, empty filters match nothing, and titles
  without episodes require an empty Episode filter. These choices need comparison.
- RSS limitations: page feed items live in its dialog rather than the torrent
  list; failed downloads remain in History and engine-refused adds stay marked
  added. `useRegex` is ignored (no regex engine),
  `mustContain` uses our wildcard syntax and RSS folders return 409. nox runs RSS
  only with `--webui`, with no persistence under `--no-state`. Feed fetches ignore
  the IP filter, and Atom HTML titles are not decoded twice. Conditional GET (ETag,
  Last-Modified, kept in `rss.dat`, sent only while the feed's items are in memory) and gzip
  are in since 1.1.22; try them against real feeds. Check URL add and HTTPS CONNECT fetching with the session proxy.
- Auto Shutdown: test real power calls/privileges on a test machine after dry
  runs; hibernate availability, tray/modal-dialog countdown, standby wake and
  cancellation. Compare 2.2.1 wording/separators/countdown/Quit/arming rules,
  persistence and menu position. No tray Auto Shutdown entry. `Everything
  completes` waits for seeds to stop, so a forced seed or one without a goal
  holds it indefinitely. nox `all` without Web UI waits for all torrents stopped
  and does not itself enforce seeding goals.
- .torrent folders: click Store/Move/Auto-load on Win32/Web UI, restart and
  cross-drive Store/Move. A restored metadata-less magnet gets no stored copy;
  cancelling after metadata leaves the copy, and nox command-line adds get none.
  Renaming breaks lookup by current torrent name; sharing Store and Auto-load
  produces `.loaded` duplicates. Win32 auto-load failures still show error boxes.
  Compare the 2 s poll/clash naming/duplicate handling with 2.2.1. nox watches
  only with `--webui`, with no standalone `run --watch DIR`.
- Windows nox service: run the real elevated SCM sequence from
  [DAEMON.md](DAEMON.md), including configuration/status, start/Web UI/reload/
  stop/uninstall, crash restart, preshutdown, LocalService state/log access and
  surviving user logoff. Start failures lack Event Log reporting; no per-service
  SID/reduced privilege list; progress heartbeat is capped at 2 min. Changing
  options requires reinstalling (`install --replace --now` does it in one go;
  the password is stored hashed since 1.1.1, no longer in the ImagePath).
  Console close/logoff/shutdown waiting is also untested.
- The Win32 GUI's hosted Web UI (1.1.2, D40) is tested through nox's hosted
  integration tests, the dialog's fake hook and a demo screenshot: hand-check a
  real session once (enable with a password, Open Web UI, log in, label and
  pause a torrent from each side, change a rate limit from the browser, HTTPS,
  the port in use, the box turned off, a browser `app/shutdown`). The page's RSS
  Downloader edits the window's own model (shared `Arc<Mutex<Rss>>`, WEBUI.md
  "Hosted by a desktop client"); hand-check it too: add, edit and remove a feed
  and a filter from the browser with the window's RSS dialog open and closed, an
  item's Download from the browser (label, paused, top of queue as the window's
  own RSS adds), a window-side fetch reloading the page's dialog, `rss.dat`
  saved after a browser change. Not in hosted mode: alternative speed limits
  (owner, 2026-10-30: the Win32 GUI gets none; the shim's `speedLimitsMode`
  answers 0), and a magnet
  added from the browser without metadata survives a window restart only in the
  window's Add dialog. The `--webui` daemon-only paths (`webui.json`) are
  unchanged.

  Since 1.1.9 the Win32 page has a Server domains field (`webui.domain_list`). GTK has no
  hosting page yet; the host side is in
  `crates/win32/src/webui_host.rs` and could move to `frontend`. The
  `rookparcel-nox service` improvements of 1.1.1 (`--replace`, `--now`, the
  hashed login) stay for the daemon; its UAC path is still a hand check.
- FreeBSD rc.d is syntax-checked but not installed/run with root. Daemon state
  directories have no shared lock, so different pid files can open one database.
  `--daemon` startup stderr goes to the terminal rather than the log. systemd and
  Unix signal/daemon behavior were exercised previously; do not treat that as
  proof of the unperformed service/rc.d cases.

## Disk and storage

- Checks, from the owner's journal (2026-11-10_230554_1794348354, changelog 1.2.46): (a) the
  same day, before 1.2.46 and on unknown versions (1.2.30-1.2.45), two seeds (Phonopolis, Lost
  in Play) came out of a check with no pieces and downloaded everything again
  (`total_downloaded` doubled), and others (Mixtape, The Midnight Walk, Repella Fella, Planet of
  Lana II, Moncage, Mr. Sleepy Man) were saved with an empty set and with the full one 30 s
  later. One possible cause, fixed in 1.2.70: a full check took every read error (a file
  another program held, no permission) as "piece not had", so a seed whose files could not be
  read came out with nothing; now, as libtorrent's `on_piece_hashed`, only a missing or short
  file means that, and any other error stops the torrent with a file error (Start once the file
  is free). Still open: a restart reads nothing while the resume data matches, so this needs a
  mismatch first; and since 1.2.75 (D79) a torrent none of whose files is found (a drive pulled
  or not ready, a share or mount not there) is held with a "files missing" error and starts
  again by itself when its path is back; one file of several gone still loses its pieces.
  Open: which error Windows gives for an unreachable share (a "not found" is held, another
  error stops the torrent as 1.2.70's); a real USB disk and `subst` drive by hand. Since
  1.2.135 a download running when a Unix mount is unmounted makes no new file in the empty
  mount point (`disk/save_device.rs`, DISKIO.md "An unmounted save path"). Still open there: a
  torrent started or rechecked while the mount is already gone notes the file system above
  (D79 holds it only when it has pieces); no automatic start when the mount is back;
  `PartFile::flush_metadata` can still make a `.parts` file holding only its header; Windows
  is not checked (no stable volume id in `std`); never tried on a real mount.
  (c) A file a virus scanner removes is downloaded again at every
  start (cheap since 1.2.46); a line that names the loop, or not fetching a file that vanished
  twice, would end it.
- **Hashing without SHA extensions (BENCHMARKS.md, 2026-11-18):** on a Xeon Platinum 8280 (no
  SHA-NI) a 2 GiB download cost Rookparcel 8.5 CPU s per GiB against 3.5-4.6 for qBittorrent,
  Deluge and rTorrent, mostly user time in the disk threads (about 13.4 s per 2 GiB); on the
  VM's i9 (SHA-NI) it is 1.01 against 1.86-1.93. Suspect: `crypto::sha1::compress_portable`
  (Steve Reid's one-block transform). Measure it alone on a CPU without SHA-NI (or with the
  detection forced off) against OpenSSL's SHA-1 before choosing a faster portable path
  (SSSE3/AVX2 message schedule, as OpenSSL's) or a crate. Intel desktop CPUs before the 11th
  generation and server CPUs before Ice Lake take this path (AMD has SHA-NI since Zen).
  2026-11-19, a Hetzner CCX23 (AMD EPYC Milan, SHA-NI): 1.89 s per GiB, the least of the five
  (qBittorrent 2.56, rTorrent 2.11); against qBittorrent in the same run 0.74 times its CPU,
  against 1.86 times on the Xeon. Stronger suspicion, but different CPUs: the direct measurement
  is still open.
- **10,000 torrents listed 0.04 s later after a restart in 1.2.70** than 1.2.69 (0.66-0.70 s
  against 0.63-0.65 s, three rounds each, under the harness's 0.1 s poll step; BENCHMARKS.md
  2026-11-18). Candidate: the per-torrent `CheckStarted` message of the resume check. Not
  reproduced on 2026-11-19's Hetzner CCX23: 0.22-0.23 s for both builds in all rounds; the
  listing is three times faster there, so the same share would be about 0.013 s, under what the
  harness resolves. Low priority; look again on a slow machine.
- Memory: `rookparcel-nox`'s update check (1.1.17) leaves about 5.5 MB resident after its one
  HTTPS request on Linux (empty session 15.5 MB, 10.4 MB with `--no-update-check`; BENCHMARKS.md
  "Release check, 1.1.40"). Find what stays (OpenSSL's state, allocator arenas of the fetch
  thread) and release it, or fetch in a short-lived thread whose arena is returned.
- Smart disk I/O (D48, 1.1.36-1.1.39, [DISKIO.md](DISKIO.md#implementation-status)): measure
  the busy-disk throttle on a real hard disk, the Samba share and a USB disk before choosing
  final allowances (SSD 10 ms, HDD/unknown 50 ms, network 100 ms) or turning it on by default;
  check that a gentle recheck leaves a game or a copy responsive on Windows and Linux; run drive
  detection on a real Mac and on FreeBSD hardware; FreeBSD's `da*` on umass is not detected as
  removable. Not built: whole-piece read cache lines for hard disks, two checks at once on one
  NVMe drive, a per-drive "slowed for the disk" tooltip.
- Block-buffer pooling is deferred. Preallocation is built for Linux and macOS since
  1.2.138 (D92; Windows and FreeBSD keep sparse files); read-back measured on a USB hard disk (DISKIO.md). The timer wheel is conditional on profiles showing tick cost.
  A full session-counter table remains open. D3's write-back cache is the write hold since
  1.2.131 (DISKIO.md "The write hold"). The Disk Cache page has its box since 1.2.136 (the size
  stays in the Advanced table). Open there: CPU and finish times on
  the test PC left idle (30-40 min, the commands in DISKIO.md; the 2026-12-04 runs had the PC
  in use); a measurement on a Linux hard disk and on a machine with little memory; whether a hold sized by the machine's memory
  beats the fixed 64 MiB; the reorder cache (`cached`) could join the hold's budget.
- Read cache: test Linux HDD seeding under competing load and evaluate
  `posix_fadvise(RANDOM)` against kernel/Btrfs/ZFS readahead. Whole-piece lines
  won on the Windows test disk; an adaptive bound could combine that with the
  32-block default. Newly written verified pieces are not retained explicitly
  (the OS cache already has them). Smart-ban reads use this cache and writes
  invalidate affected lines. Measure before choosing either enhancement.
- Move storage: hand-check same/cross-drive Windows moves and move-on-complete,
  Logger and errors; Unix copy paths were tested. A single-file Save As variant
  could rename while moving (current UI always selects a folder). Adding already
  complete data triggers move-on-complete; restored seeds do not. Its destination
  is not a recent Save In option. Large cross-volume copies hold one disk thread
  and that torrent's jobs; shutdown waits for an in-flight move.
- Rename: no Win32 Files-menu rename (2.2.1 also lacked it). Before metadata,
  direct rename fails but `renamed_files` is deferred correctly. Engine rename
  replaces an existing destination; shim checks only names used within a torrent.
  Use `/` separators because mapped names are stored verbatim. API rename returns
  before disk completion; errors appear only in nox console.
- Part files: already-existing skipped data stays in its file rather than
  moving into the part file. After restarting a completed torrent and unskipping
  a file, a redundant seed disconnect can impose a 60 s reconnect delay; libtorrent
  2.0.11 keeps it too (only leaving upload mode resets it, now ported), so resetting
  it on unskip would be a deliberate divergence. Resume tests still missing include torrent-file
  round trips and `preserve_*` magnet cases.
- Magnets: stopping drops partial metadata; `so=` default-don't-download and a
  custom name are lost after a pre-metadata restart. `TorrentSource::Resume`
  without an embedded info dictionary is rejected. Verify real-magnet Add OK/Cancel and restart while
  waiting: changed folder, unchecked files, removed row/part data on Cancel.
  Waiting uses forced upload mode, so it reads `[F] Downloading` with 0 B/s;
  queue-respecting metadata would wait behind active slots. Duplicate magnets
  are refused. Skip hash check cannot apply after metadata's check, but changing
  Save In rechecks there. `STOP_WHEN_READY` differs from libtorrent by stopping
  after metadata/check rather than when metadata fetching starts.

## Engine networking and protocol follow-ups

**Windows wakeups per read burst (issue #9, 1.2.102):** the waiting connections no longer spin, but peer TCP sockets and the UDP listen socket stay registered `READABLE | WRITABLE`. On Windows mio re-arms both after each read that ends in `WouldBlock`, so every read burst brings one extra writable wakeup (an AFD poll and a pass of the loop; no spin, as their handlers write only on writable events). Registering them `READABLE` alone and adding `WRITABLE` only after a write blocks (as `engine::interest` does), and stopping a TCP read on a short read with an explicit re-register (Windows only), would trim a download's "I/O other" count further. Measure ops per MB before and after; interop runs after the change.

**Finished torrent turned back into a download (1.2.64, the owner's "Downloading, no peers"; 1.2.65 keeps failing peers' delay and gives trackers without `min interval` libtorrent's 30 s / 60 s):** `resume_download` removes the two delays the swarm tests reproduced (the redundant-closed seeds' reconnect delay; no re-announce for up to an interval). Nothing shows these were what the owner hit; a hand check with a real torrent is open. Since 1.2.70 the tick's connection attempts go round robin, downloads first and every tenth to a finished torrent (libtorrent `try_connect_more_peers`; before, the budget went greedily in slot order, so one torrent late in the order could be starved: `connection_attempts_go_round_robin_over_the_torrents`), and a finished torrent passes over seeds before it takes its best candidates (`is_connect_candidate`). Not ported: a setting for the every-tenth rule, `smooth_connects`, and deducting the boosts (start, tracker reply: 10 at once) from the tick's attempts. Also open: Force Re-Check and pause/resume still leave every peer in the 60 s reconnect delay (as libtorrent); the reap-before-forget ordering and the stopped branch's `needs_auto_manage` are reasoned, not tested; a per-torrent connection limit filled with leechers while finished leaves no room for seeds.

- **Keep ping low** (D49, [LOWPING.md](LOWPING.md)): slice 1 in 1.1.29 (2026-11-02_130357_1793621037),
  slice 2 (Linux and macOS pings) in 1.1.30 (2026-11-02_162406_1793633046), run on the Xubuntu
  VM (2026-11-02_165221_1793634741). Still to run on a Mac: `probe::tests::real_trace`, `real_pings` and
  `keep_ping_low_finds_the_router` (all `--ignored`); check `ping_group_range` on Debian, Alpine
  and for nox's system user.
  Slice 3 (the uTP delay signal, FreeBSD's only one) in 1.1.31 (2026-11-02_170156_1793635316, run on the FreeBSD VM).
  The bloated-line test (`tools/bloated-line/line.sh`, Xubuntu VM) passed in 1.1.32
  (2026-11-02_211916_1793650756): ping ~480 ms to 9 ms at 80-92% of the line, TCP and uTP.
  Open: a real connection during a game; the per-network memory of the caps; the status bar
  tooltip; a run with both directions busy at once (the test drives one); the upload's
  90% ping (69 ms) comes from the cap probing past the line, a gentler growth near the last cut
  could lower it.
- **2.2.1's "Stop transfers on user interaction"** (`sched_interaction`, a scheduler key, off by
  default): the last box of the Bandwidth group, not built. Nothing online documents it; try it
  in the owner's 2.2.1 (does it stop or limit, after how long idle, with the scheduler on only?)
  before building it (input idle time: Win32 `GetLastInputInfo`).
- Proxies: real Dante/Squid/Tor/ssh-D/3proxy runs; HTTPS tracker/web-seed TLS
  over tunnels, IPv6 proxy/relay and incoming uTP over relay remain untested.
  `proxy_send_host_in_connect` (not in 2.0.11) now defaults to true (SEC-15);
  check it against the libtorrent version that has it. I2P and `anonymous_mode` remain unported. New nox proxy
  scope flags need real-proxy checks; saved Web UI settings still win next start.
- Network changes: live FreeBSD PF_ROUTE and Windows adapter-change tests need
  privileged setup; OpenBSD offsets lack coverage. macOS/NetBSD/DragonFly poll
  every 30 s. Only one UDP socket per family is used by uTP/DHT when several
  device addresses bind; wildcard sockets are not split per address/BEP45 node.
  When all devices disappear, trackers keep the old port and old-socket uTP
  connections time out. SSL listen entries are explicitly unsupported.
- Port mapping: OpenBSD is not in CI; FreeBSD route layout assumes 64-bit long.
  NetBSD/DragonFly have no route backend, so NAT-PMP is off and UPnP tries all
  multicast interfaces. UPnP devices with hostname URLs are rejected rather
  than resolved. nox does not print mapping-deletion alerts after shutdown;
  router queries verified deletion. Keep both mappers disabled for loopback
  tests/interop to avoid forwarding their ports on a real router.
- DHT: BEP44 get/put/mutable/immutable/signing, direct-DHT tests and related
  storage tests are later. BEP51 answering exists; querying and matching tests
  are not ported. BEP55 holepunch remains later. Consider more bootstrap hosts
  if the single libtorrent default becomes a problem, documenting a deliberate
  default change in the porting notes.
- LSD: same-host clients are found on many interfaces; duplicate IDs prevent
  multiple connections but retries continue. A shared-ID/address hint could
  reduce them. Test another machine
  on a real Linux/FreeBSD LAN; `lo` may lack multicast flags.
- PEX: three-client interop should confirm our messages (interop disables PEX
  today); the Debian swarm did not drop us. Outgoing flags cover seed/encryption/
  uTP; received holepunch flags are discarded. Encryption support hints come
  from PEX only and are not persisted, matching current libtorrent behavior.
- uTP: `close_reason` is parsed/dropped and never sent; engine disconnect text
  has no libtorrent close-reason codes. `peer_connect_alert` and
  `incoming_connection_alert` are also unported. Send/receive delay statistics
  are tracked internally but absent from `PeerInfo`.
- uTP MTU assumes Ethernet/Teredo rather than interface MTU. OpenBSD/NetBSD/
  DragonFly probes fragment instead of using DF. A silent black hole can kill a
  connection; only after three failures is the next connection's ceiling reduced.
  Timer deadlines can be one 500 ms session tick late and do not drive reactor
  wakeups; congestion-window-blocked writes can keep the 100 ms bandwidth tick
  running, so profile this if many idle peers cost CPU. Shutdown does not wait
  for FIN acknowledgments, as in libtorrent.
- Mixed TCP/uTP mode and peer classes are implemented but need real-network
  checks. UDP loopback can lose tails under load (500 ms stalls); use TCP for
  timing-sensitive tests and measure socket-buffer defaults before increasing
  them. The retransmission-timer-on-ACK-progress rule deliberately differs from
  libtorrent.
- Super-seeding: compare `[S] Seeding` and Advanced-menu contents with 2.2.1.
  Reset Bans/Clear Peer List/Set Destination Name are absent; deprecated
  `strict_super_seeding` is unported. qBittorrent transport/super-seed checks pass;
  Transmission/Deluge remain. Check HAVE_NONE-to-HAVE_ALL acceptance when turning
  super-seeding off.
- IP filters: the IP filter's `PeerBlocked` lines are summed up per period (D115, issue #42); the
  port filter's and switched-off transports' blocks still log a line each, untranslated. nox
  takes filters per run.
  Add session export/get APIs only if a UI needs them. Privileged-port and invalid
  outgoing-interface block reasons need their unported settings. Gzip lists are
  supported, zip lists are not. Router external-IP votes use the unspecified
  source; a `SessionVoter` property/fuzz test could cover engine-side voting.
- Periodic scrape: compare stopped/queued behavior and interval with 2.2.1.
  Fixed config has no switch/frontend Advanced row. Tracker announce intervals
  are not persisted, so restored private torrents use 30 min until announcing.
  At 200 per 30 s, more than about 12k paused torrents exceed a 30 min cycle;
  startup's first pass is slow and HTTP may issue 200 requests at once. Visual
  Win32 checks remain; nox scrapes only with Web UI, none while scheduled off.
- At low connection limits, observe real peer turnover (e.g. 20 slots, 5 min).
  A readable peer still consumes remaining quota until the tick; libtorrent
  queues it when the channel runs short. Keep current even-split behavior unless
  measurements show starvation.
- Web seeds: check displayed URLs/client names in a running GUI. Partial-file availability/per-file
  redirects can leave an unaligned boundary piece without a usable seed, as in
  libtorrent.
- `dht::routing_table::tests::routing_table_v4` failed once on the Windows ARM64 VM
  (2026-12-21) at `table.size().0 >= bucket_size * 10`, the assertion libtorrent's own test
  makes, then passed 30 runs in a row. It recurred on 2026-12-29 and passed 100 repeats.
  Investigate the random node distribution before changing the bound.

### libtorrent 2.0.16 and 2.1.3 follow-ups (triaged 2026-12-04_184719_1796406439)

Ported in 1.2.130 (PORTING.md "Upstream fixes after 2.0.11"); 2.1's disk cache became the
write hold (1.2.131). Not taken:

- Auto-managed seeds paused before their share ratio or seed time is reached when the queue
  is full (2.1.3): conflicts with D87's seeding goals; needs the owner's call.
- The part file's header is written only when the file is released (2.1.3); ours writes it
  on every change. Measure before changing.
- `net/fetch.rs` (RSS, updater, search) has no redirect URL length cap like the tracker's.
- An engine-level test of a v2 magnet with identical files (upstream's simulation
  `magnet_identical_files`); only the hash-reply matching is unit tested.
- The uTP socket of a stalled connection can outlive its listen socket's close (2.1.3).
- `bind_to_device` on multihomed Windows (2.1.3): see D54.
- Optional, as before: the no-COW file flag on Btrfs, `peer_dscp`, `ip_ban_alert`.
- Commits after v2.1.3 without ChangeLog lines were not read.
- The DHT node's new tests sit inline in `dht/node.rs` (`fix_2_0_16_tests`); move them to
  `dht/node/tests.rs` with the next DHT change.

### libtorrent 2.0.12-2.1.2 follow-ups (triaged 2026-10-30_140531_1793365531)

What was ported is listed in PORTING.md "Upstream fixes after 2.0.11".

- The commits without ChangeLog lines (v2.0.11..v2.1.2, about 55) were triaged one by one
  on 2026-10-30_151918_1793369958 (1.1.20); verdicts are in PORTING.md. Latent from that
  sweep: 2e2cec4f81 (a v2 piece passing twice, needs `!have_piece` with block-hash trees).
  Our engine ignores a peer's BEP 21 `upload_only`, so upload-only partial seeds are never
  treated as redundant connections. Commits of the range not named as fixes were not read.
- Latent until v2 block-hash trees are used: merkle block-pass reporting
  (aa07b2349f, 12b662c938, 50c0450b22, af430f8973), the hash picker's
  `proof_layers` for block requests (b1f7172f5d), block requests with one
  block per piece (40851bd4b1, 8c0eba3462, 7be6ebc70b).
- With BEP 44: refuse mutable items whose salt exceeds 64 bytes (2.1.1).
- Ported in 1.1.21: `natpmp_gateway`, `natpmp_lease_duration`, the 160-bit DH exponent,
  `dont_count_slow_torrents` with 2.0.14's debounce (new `inactive_down_rate`,
  `inactive_up_rate`, `auto_manage_startup`; Advanced table only, no Queueing-page
  controls), and v2 partial-piece sizes in the download queue. Optional still: uTP
  `needs_resend` list; `peer_dscp`; a configurable part-file path;
  skipping v1 hashes of hybrids; `post_file_status`; `ip_ban_alert` with the
  DHT secret-id check; `proxy_hostnames` alone (without
  `proxy_send_host_in_connect`) keeping an HTTPS web seed's name off local DNS.
- Tracker URL host checks cover tracker URLs only; upstream checks every URL in
  `parse_url_components`. WebTorrent (2.1.0) is out of scope.
- `TorrentStatus::total` counts pad bytes (`total_size`); upstream reports
  `size_on_disk`. Check which the GUIs should show.
- Interop rerun 2026-11-02_221313_1793653993 (`tools/qbt-interop`, qBittorrent 5.3.0 on
  libtorrent 2.0.15 and 2.1.2, loopback on the Xubuntu VM): v2-only and hybrid with ten odd
  file sizes, our and qBittorrent's creator, 16 KiB / 4 MiB / 16 MiB pieces, both directions:
  48/48 (files equal, rechecks 100%, nothing wasted); RC4 forced, both directions: 8/8;
  slow-torrent queueing as specified (with `inactive_down_rate` raised: at the default 2048 B/s
  a 1 KiB/s source reads as active whenever a 16 KiB block lands, upstream the same). Not run:
  TCP-only / uTP-only matrices, Transmission and Deluge.
- **uTP "refused" by qBittorrent: explained (2026-11-02_223318_1793655198), a harness artefact.** For a few seconds after
  its check, qBittorrent keeps a newly added torrent paused inside libtorrent while its API
  already reports `stalledUP`. With no other torrent active, libtorrent's
  `session_impl::incoming_connection` drops every incoming connection ("rejected, no active
  torrents"; no alert, so nothing in qBittorrent's log). For uTP the socket was already created
  by the SYN, so dropping it sends a FIN that acks the SYN (seen in a capture, 0.1 ms after
  it); our socket, like libtorrent's, ignores a FIN before the SYN-ACK and waits
  `peer_connect_timeout` (15 s), then TCP gets in. The harness connected right after "checked":
  31 of 34 "down" runs. Shown by: a 5 s pause before connecting, or one unrelated active
  torrent in qBittorrent (then libtorrent accepts, closes the handshake for the paused torrent,
  and our reconnect succeeds within 1.5 s), each making every run connect over uTP at once;
  plain libtorrent 2.1.1 accepts our uTP every time. `tools/qbt-interop` now waits 5 s. Real
  peers hit this only when all their torrents are paused, where TCP is refused too. Optional
  divergence, not needed: take a FIN that acks our SYN as a refusal and count the attempt as
  failed at once instead of after 15 s. Not investigated: high loss counters on uTP from
  qBittorrent into us on loopback (824 lost, 8 timeouts) while 38.5 MB still finished in 1.5-12 s.
- Older queueing gap seen in the rerun: `active_checking` is used since smart disk I/O (D48); whether a complete torrent queued behind downloads is
  still checked only when it gets a download slot is unverified.

## Updates, installer and website

- The update check (D32) works end to end on Win32: Help > Check for Updates
  read the live `update.txt` over HTTPS ("You have the newest version"), and the
  notice was hand-checked with `ROOKPARCEL_UPDATE_URL`. Not checked:
  clicking the notice (opens the browser), the GTK link button and Help items on
  a desktop (CI compiles them), macOS, a proxy, and a check across sleep/resume.
- The box once per version and the standing notice (D44, 1.1.23) are unit-tested
  (`update::tests`) and compiled in both GUIs; GTK was linted only. Hand check with
  `ROOKPARCEL_UPDATE_URL` and a local `update.txt` of `stable=9.9.9`: the box about 10 s
  after the first start (Yes opens the release page), the notice staying and clearing on
  click, `update.seen=9.9.9` in the ini, no box on the second start, a box again for
  `9.9.10`, and Help > Check for Updates still answering in its box. Since 1.2.116 the
  box of an automatic check is held while the window is in the tray or minimized (a
  `--minimized` start) and asked when the window is shown (Win32, GTK; the status-bar
  notice shows at once). Unit-tested on Win32, GTK linted only; not seen live.
- The Windows GUI's own update (D45, 1.1.24): unit-tested (the streamed download in
  `core::fetch`, `update::download_setup` against a loopback server with a wrong checksum
  and a cancel, the Win32 folder comparison and setup arguments) and the setup's `/UPDATE=`
  is exercised by the CI and release jobs with a stand-in process (the wait, the relaunch).
  Run end to end on the Windows 11 VM 2026-11-02_221313_1793653993
  (`tools/windows-clean/desktop/drive-update.ps1`, a local "1.1.33" release): the box, the
  progress window ("24.1 % (768 kB / 3.11 MB)"), Cancel (no file left), "Close and install
  now?" Yes, the old Rookparcel gone within a second, the setup over the same folder for one
  user, the new one started not elevated. Still by hand: an all-users install (the UAC prompt
  is on the secure desktop), a real download from GitHub and through a proxy, and a failed
  install starting the old one. The downloaded setup stays in `%LOCALAPPDATA%\Rookparcel\update`
  until the next update clears it. Known limits: the box offers the install only when an Uninstall key names
  the exe's folder (a copied installed folder counts as portable); nothing resumes a broken download; the setup stays unsigned.
- nox's update check (D43, 2026-10-30): unit- and Web UI-tested with fake
  fetchers and a refused local URL only. Not checked: a live `update.txt`, the
  page's status-bar link in a browser, a proxy. Without `--webui` only
  `--no-update-check` turns it off (a stored `update.check` in `webui.json` is
  read only when the Web UI runs); nox has no manual "check now".
- The new strings (update check, Help items) are machine translations like the
  rest; a native speaker should review them with the tables (Localisation), and
  the installer's own texts in `packaging/windows/strings.nsh`.
- Installer (D31): a silent per-user install, upgrade, busy-file abort and
  uninstall were run locally, and the release job's build, NSIS checksum and
  smoke test passed in dry run 40470860315. Hand-check as RELEASING.md "Windows
  installer" lists: the wizard and language dialog (RTL too), all users through
  UAC (declining it, over-the-shoulder elevation, `/ALLUSERS`), the Finish
  page's launch, `--associate` on a real registry, a running `RookparcelNox`
  service, Windows on Arm, SmartScreen on the unsigned setup.
- Installer follow-ups (`ci.yml`'s `release-windows` builds, installs and
  uninstalls it since 2026-10-30_085840_1793347120 with a copy of
  `release.yml`'s steps: keep the two in step): associations of an all-users
  install are per user (HKLM or first-run handling?); `--unregister` leaves `.torrent`'s `Content Type` and an empty
  `OpenWithProgids`, as Preferences does; Authenticode signing of the exes and
  the setup. winget and Scoop: [work file](work/winget-scoop.md).
- Microsoft Store (approved D46, [STORE.md](STORE.md)). [Prototype checks](work/msix.md)
  cover Windows 11 ARM64 and native x64 Windows Server. Low priority (owner,
  2026-12-15): Windows 10 is out of support and not tested; only what certification asks for.
- Website (D33): live since 2026-10-27_090124_1793088084 (Pages source: GitHub Actions; the
  `github-pages` environment takes `main` and `v*` tags). The first release
  published after this will be the first release-event run. Its screenshots
  are from the Win32 demo; GTK and Web UI screenshots would help.
- Install guide (1.2.38, 2026-11-10_112228_1794306148): `site/install.html` and the dmg's
  `How to open Rookparcel.html`. Open: the dmg step on a Release run and the file opened from
  the mounted image; the macOS steps and dialog texts on a real Mac of 15 or newer and of
  11 to 14; the Windows drawings beside real SmartScreen and UAC windows; the page with
  JavaScript off and in Safari; real screenshots in place of the drawings; translations
  (with the multilingual guide, V2.0 goal 4).

## Profiles and portable mode (D42)

Built in 1.1.43-1.1.51 ([PROFILES_PLAN.md](PROFILES_PLAN.md#implementation-status)); checked by
tests, on this PC's hidden desktop and on the three VMs (CHANGELOG 2026-11-03_134710_1793710030:
both `tools/windows-clean` scripts, a profile's service under the real SCM, GTK profiles, File >
Profiles and portable mode under Xvfb, the systemd template, the rc.d profile variables). Open:

- **Building on an Intel Mac:** Homebrew no longer installs there, so the VM uses MacPorts
  (`gtk4 +quartz -x11`). `macos_bundle.py` cannot bundle MacPorts' SVG pixbuf loader (built
  without `-headerpad_max_install_names`, so `install_name_tool` has no room), and its own
  signing pass on that VM failed with "subcomponent not signed" (the launcher before
  `rookparcel-gtk`); `codesign --deep` afterwards signed it. Releases use Homebrew on Apple
  silicon and are not affected; fix both if Intel bundles are ever made from MacPorts.
- **Left out on purpose:** the Web UI's categories (`webui.json`) stay absolute in portable mode;
  the GTK Preferences page does not name the profile that owns the associations (Windows does);
  `PT_NOX_RUNNING` still names `sc stop RookparcelNox` only.
- **GNOME's late read of a new entry** (about 5 s; GIO in the program sees it within 1 ms): since
  1.1.54 a profile's first window waits 6 s under GNOME, the owner's choice
  (2026-11-03_230801_1793743681). Checked under headless GNOME 50, natively and in the Flatpak
  rebuilt from 1.1.54 (2026-11-03_231320_1793744000): a profile's first window gets its own entry
  and Rookparcel's badge.

## Startup and shutdown (investigated 2026-10-30_192440_1793384680)

The owner asked whether a progress indicator is needed when a start or an exit takes long
(NAS and network drives). Findings from the code, not from a measured slow case:

- **Startup needs no progress bar.** The Win32 window is up at once (`Session::start`
  returns immediately); the restore runs on `lt-network` without touching data files
  (100,000 torrents listed in 1.16 s), and file checks run one at a time on `lt-hash`,
  each shown as "Checking x%". The list is empty until the restore and the first
  auto-manage pass finish; the Win32 status bar shows "Restoring torrents..." until
  `Alert::TorrentsRestored` (GTK does not yet). Synchronous
  GUI-thread I/O at start: the IP filter and `rss.dat` (settings folder, local).
- **Shutdown is the real case.** Win32 `on_destroy` hides the window and the tray icon at
  once, then blocks the GUI thread in `Session::shutdown` (a join); GTK blocks with the
  window still visible (looks hung). The engine waits for in-flight moves and renames with
  no bound, saves every torrent's resume data, waits `stop_tracker_timeout` (5 s) for the
  stopped announces, then joins the disk threads and `lt-hash` with no bound. A check's
  stat pass (`resume_matches_files`, `export_unskipped`) ignores `abort`, so one in
  progress on a slow share runs to its end; pending writes and file closes on the share
  wait too. No alert reaches the GUI during this, so there is no phase to show. A relaunch
  meanwhile finds the mutex but no window: `instance::forward` gives up after 5 s and the
  new instance exits silently.
- **Done in 1.1.25 (2026-11-02_083027_1793604627):** the Win32 GUI handles
  `WM_QUERYENDSESSION` (`ShutdownBlockReasonCreate`, "Saving the torrent list and
  progress...") and `WM_ENDSESSION` (stops the engine there, window left as it is, then
  `DestroyWindow`); a check's stat pass, empty-file creation and part-file export stop at the
  next file once the torrent is stopped; a relaunch during shutdown waits for the first
  instance to end (the mutex is owned until exit, the window is marked `Rookparcel.Exiting`)
  and then starts as the first; both GUIs scan and read the auto-load folder on a thread
  (`torrent_folders::Watcher`). Hand checks: sign out with Rookparcel visible and in the tray
  (resume data saved? the reason listed?), double-click a `.torrent` while a slow exit runs,
  an auto-load folder on an unplugged share. Windows only waits for a visible window; a
  tray-only Rookparcel still gets the system's few seconds.
- **Done in 1.1.26 (2026-11-02_085028_1793605828, D47):** the Win32 closing window, shown after a second or at
  once at a sign-out: the step, each move's bytes and destination with a bar, the time, and
  Quit Now with a question listing what it gives up. Moves cancel cleanly (copies deleted,
  old folder kept); the resume data is always saved first. `ROOKPARCEL_DEMO_SLOW_EXIT=<secs>`
  with `--demo N` simulates a slow exit to look at it. Run on the Windows 11 VM
  2026-11-02_221313_1793653993 (`tools/windows-clean/desktop/drive-closing.ps1`, 12 GB and
  4 GB moved to a virtual disk): the window 2-3 s after Exit, "Waiting for files to finish
  moving", the question naming both moves, Quit Now ending 1 s after Yes with both copies
  deleted and the files whole in the old folder, a restart seeding from there; without Quit
  Now the exit waits for the moves (26 s). Its move list is not visible to UI Automation, so
  its rows were not read. Hand checks left: a real move to a NAS
  closed mid-way (Quit Now, then the old folder intact and the destination clean), a sign-out
  from the tray during a move (does Windows list Rookparcel and wait?), RTL and long
  translations in the window.
- **1.1.27 (2026-11-02_090224_1793606544):** the moves are a scrollable list (name, done of total or "Waiting",
  destination) that also shows queued moves, not only running ones; the Quit Now question
  names two moves and counts the rest. Seen in the demo with 20 moves in English and
  Hungarian; the Yes/No buttons of the question follow the Windows language, not Rookparcel's.
- **GTK, 1.1.28 (2026-11-02_092152_1793607712):** the closing window (shared texts in `frontend::closing`), the
  application held until the engine is done, `gtk_application_inhibit` for logout and
  suspend, `register-session` + `query-end` and SIGTERM / SIGINT quitting cleanly. Run on the
  Xubuntu VM with real slow moves (`tools/closing-test`): SIGTERM, the list (one running, one
  "Waiting"), a clean exit after the moves, Quit Now (partial copy deleted, sources kept,
  exit 2.2 s after Yes), and a restart with every torrent seeding. Xfce's portal refuses the
  logout inhibit ("Inhibiting other than idle not supported"), so on Xfce a logout does not
  wait; GNOME and KDE not tried. macOS's GTK build gets the window but no logout handling.
- Still open: a relaunch waiting during an exit shows nothing of its own. Moves
  across volumes no longer use `std::fs::copy` on Unix (a chunked copy with progress), so a
  copy-on-write clone (`copy_file_range`, reflinks) is not used there; measure if it matters.
- Owner's choice: whether the waits get a bound, e.g. a "Quit now" button after 30 s that
  abandons an unfinished move (today the wait is unbounded, as libtorrent's).

## V1.1: importers, search and hooks

Implemented 2026-10-27_112013_1793096413 (D35); see the changelog. Open:

- **µTorrent `started`:** mapped as 0 Stopped, 1 Force Started, 2 Started, 3 Paused,
  inferred; the owner's file has only a 2. Import one torrent in each state from the
  installed 2.2.1 to confirm. `targets` (renamed files) is read as `[index, name]` with the
  name relative to the torrent's folder; not yet seen in a real file. Per-torrent seeding
  goals (`wanted_ratio`, `override_seedsettings`) and `settings.dat` (port, limits,
  folders) are not imported.
- **µTorrent part file:** pieces shared with skipped files live in
  `~uTorrentPartFile_*.dat`, which is not read, so they are downloaded again (seen with the
  owner's torrent: its two wanted pieces were rechecked to 0). Reading that format would
  avoid it; low priority.
- **qBittorrent:** 4.x records (libtorrent 1.2) checked on 47 real files. There is no
  `qBt-stopped` key: stopped is libtorrent `paused` without `auto_managed` in 4.6 and 5.x
  (checked in qBittorrent's source), imported as our Stopped. The SQLite store
  (`torrents.db`) is not handled. Since 1.1.22 `qBt-ratioLimit` and `qBt-seedingTimeLimit`
  become per-torrent seeding goals; with both set only the ratio is taken (qBittorrent stops
  at either, ours needs both) unless 5.x `qBt-shareLimitsMode` is MatchAll. Not mapped: the
  inactive seeding time and the at-limit action. The incomplete folder (`qBt-downloadPath`)
  is not carried over: data stays at `save_path`. v2-only torrents come without piece
  layers and fetch them from peers.
- **Search:** the drop-down offers the name filter and the Torznab sources (D41, built in all
  three GUIs, 1.1.12-1.1.19). Win32 does not debounce (12-16 ms a keystroke at 100,000 rows);
  measure on the low-end machine (gate 5).
- **Web search engines** (2.2.1's Advanced > UI Extras "Search Engines [Format: name|URL]",
  reviewed 2026-11-02_110639_1793613999): not built; our UI Extras page has no such list.
  Worth it as a small faithful piece, with an **empty default list**: 2.2.1's defaults were
  Infospace (an ad partner) and Mininova (gone), and any default today would be dead, an ad
  partner or a piracy site, which also matters for the Store (D46). Cost: one multi-line box,
  the entries below the Torznab sources, Enter opens the browser at the URL plus the
  URL-encoded query. No engine change. Owner to approve.
- **Remote mode:** Import is disabled in both GUIs; importing into a remote nox goes through
  `nox run --import` on that machine.
- **Plugin hooks:** moved to V2.0 (D35) until a completion action, search source or column
  needs one.
- **Other V1.1 candidates** (owner to choose): the installer built in
  `ci.yml`; the qBittorrent shim gaps Sonarr and Radarr need (now listed
  in INTEGRATIONS.md); remote-mode automation conflicts; BEP 44 / 51
  / 55.

## Setup Guide (D53; built 2026-11-04, 1.1.62)

- Not run: a real Finish or Skip at a first start in either GUI (the registry and XDG writes,
  the main window afterwards, the D42 keys saved only when the guide closes); Ctrl+G and the menu
  item at run time; GTK's Next, Back, Finish and Skip under Xvfb; the Win32 dialog at 150-200 %
  DPI and in RTL. The translations are unreviewed machine output; the four buttons' mnemonics are
  distinct in sk, hr and sr (2026-11-05), a clash with page controls is unchecked.
- A second start during the first-start guide (a `.torrent` or link handed over): fixed in Win32
  in 1.1.64 (a hidden `<main class>.Waiting` window takes them, added when the main window
  exists); GTK already queued them in `PENDING`. Both run with two real processes 2026-11-04
  (Win32 on the hidden desktop, GTK under Xvfb on the Xubuntu VM): the second start exits at
  once, and after Skip the torrent's Add New Torrent dialog comes. Not run: a magnet link.
- An installed Windows copy hides page 4 at a first start, also for a new named profile the
  setup never asked about; Ctrl+G always shows it. The `GuideRouter` tooltip largely repeats
  the page's own text. The smart-disk box shows ticked only while all four D48 settings are on.

## Search helper (D51; built 2026-11-04, 1.1.59)

- **The real Jackett runs passed 2026-11-04 on Windows, the Xubuntu VM and the macOS VM**, the
  whole checklist ([SEARCH_HELPER.md](SEARCH_HELPER.md) "Verified"): install, loopback-only
  listener, sign-in, sites, a search with 100 results, an add through the `/dl/` link before and
  after the ten-minute idle stop, a proxy, Update, Remove, a second profile, the exit kill, and
  the GUI buttons and dialogs of Win32 (hidden desktop) and GTK (Xvfb). Not covered: a Windows
  account without administrator rights, Jackett's `%APPDATA%\Jackett` migration (no old
  Jackett here), "Open the Helper's Page" in a browser, and the macOS GUI (no GTK build check of
  the buttons there; the frontend path passed on that VM).
- No automatic "Update" offer when the helper fails to start (the error is shown, the button is
  beside it). On Linux and macOS a Rookparcel crash can leave `jackett` running until the next
  start (Windows has the job object since 1.1.63).
- nox and the Web UI got the buttons in 1.1.67 (tested against fakes; the question, an empty
  password and Cancel seen in a browser). Open: an install with the real Jackett from the Web
  UI (nox on Windows and Linux) and from a hosted Web UI; the shipped systemd units set
  `MemoryDenyWriteExecute=yes`, which likely stops Jackett (.NET): try it, then decide whether
  the units drop it or the docs keep the override. The Web UI size budget is 500 KB (owner, 2026-11-07, for the Files tree; browsers cache the files).
  Screenshots of the new Win32 button row
  (four 84-DLU buttons, long translations may crowd them) and the GTK window.

## Network binding for VPNs (D54; built 2026-11-04, 1.1.58)

- Run against a real VPN on Windows (WireGuard/Wintun, OpenVPN TAP, a vendor app such as
  Mullvad or ProtonVPN) and Linux (`wg0`, `tun0`): VPN detection, the hold on a tunnel drop and
  the resume on reconnect, and the external address shown. So far only loopback tests with
  127.0.0.2 as the tunnel, on Windows and Linux.
- macOS (`utun*`, the 30 s rescan; the loopback test needs a 127.0.0.2 alias) and FreeBSD were
  not compiled or run.
- NAT-PMP through VPNs that support it (ProtonVPN, PIA) for an open port behind the tunnel: out
  of scope in D54, its own slice.
- Win32: the status bar's network part has its own tooltip since 1.2.116 (the native part
  showed one only when its text was cut off; unit-tested, not hovered live); the General tab's "Your address as
  trackers see it" line repaints when the address changes since 1.2.117. A stored `adapter:` rule whose adapter is
  absent shows its GUID in the drop-down; remembering the friendly name would read better.
- DNS lookups (the system resolver) and keep ping low's probes are not bound: not torrent traffic.

## Files tab folder tree (D62; built 2026-11-07_084025_1794037225)

- **All:** a torrent with thousands of files (the tree is rebuilt on a new list and, in the Web UI, on every update and filter keystroke); RTL (Left/Right and the arrows are not mirrored, as in the Add dialog); dark themes; a remote window.
- **Win32:** Check the right-click menu and its Tree View check mark, Open on a folder and real mouse double clicks. Check the [1.3.24 folder arrows](work/done/file-tree-clicks.md) at 150–200% DPI, where the system small icons are not rescaled.
- **GTK:** Open / Open Containing Folder on files and folders, Prioritize by File Order and Relocate on real files, a dark theme. Re-check the row shading fix on older GTK 4 (Debian 12, the Flatpak runtime) and decide whether it needs a release of its own.
- **macOS:** clicks, real right-click (the clicked row as target), Select All, Open, Reveal and Relocate in the tree were not run (the VM's screen was locked; checks went through a tick-driven hack). Return does not open a file in the tree: the outline has no key hook (an `RPOutlineView` subclass needs approval).
- **Web UI:** a real phone (long press), Windows nox paths.

## Files tab sort and the unfocused selection (D78; built 2026-11-17_092503_1794903903, 1.2.64; released in 1.2.65)

- **Win32 sort:** checked by unit and window tests and one hidden-desktop picture (light, by Size descending from the profile). Not seen: real header clicks with the mouse, a sort by Done or % while a real download moves rows (the selection is put back on the same files, scrolling left alone), a 100,000-file torrent in the window (the model sorts one in 1-66 ms in a release build), the classic theme and 150-200 % DPI.
- **GTK and macOS Files sort (1.2.66, 2026-11-17_183218_1794936738):** both sort the Files tab like Win32 (the same cycle, `ui.files_sort`, the selection kept on the same files); Trackers and Peers still do not sort there. Seen: GTK under Xvfb on Xubuntu (all three clicks, Done descending first, the plain list, a priority change moving the selection, the sort after a restart and gone after the third click, 60 files scrolled); the Mac app on the Intel VM through Accessibility (tree and plain list, the cycle, the selection, priorities moving rows, restart). Not seen on either: a real download moving rows while sorted by Done or % (the code path is the one priority changes took); GTK's keyboard cursor stays at its row index when rows move in the background, not on the file; a sort by Done or % re-sorts at each progress update and redraws the whole list (the Mac tree reloads fully) whenever a row moves (1.2.67: no longer when none moves), a cost for tens of thousands of files; Mac dark mode, Retina and arm64.
- **Unfocused selection (Win32):** pictured light and dark on the hidden desktop (the main list without the focus). Not seen: a selection on a shaded row after a real Alt+Tab, custom system colours, High Contrast (keeps the highlight itself).

## Trackers and Peers tab sort (D78; built 2026-11-17_210056_1794945656, 1.2.68; released in 1.2.69)

- **All three GUIs** sort both tabs by a header click (`Detail::toggle_sort_of`; `ui.trackers_sort`, `ui.peers_sort`); the model sorts each update in place, ties by address (peers) or tier order (trackers), unknown tracker counts last. Seen: Win32 by window tests and one hidden-desktop picture (Peers by % from the profile, dark); GTK under Xvfb on Xubuntu against a mock `rookparcel-nox` in remote mode (all clicks, IP by number, the selection kept across 6 s of updates, restart, keys removed); the Mac app on the Intel VM through Accessibility (the same, with `--demo`).
- **Differences:** the Mac keeps a selected peer or tracker by key even while unsorted (peers coming and going no longer move it); Win32 and GTK only while sorted, by row otherwise as before. GTK's keyboard cursor stays at its row when rows move.
- **Not seen:** a speed or count sort changing the order live (the mocks give every peer the same speeds and both trackers the same counts); a real mouse click on Win32; GTK local mode (only remote); light theme on Win32; Mac dark mode, Retina and arm64. GTK has no `--demo`: its live checks need a mock nox (`run --mock-library N --active 1`) and `--remote`.

## Files tab filter and help text (D50, D55; built 2026-11-04)

- **D50 Files tab filter** (1.1.56): run the Web UI's box in a browser (layout, Ctrl+F against the
  browser's own, the phone layout); Prioritize by File Order with a filter on in both GUIs; a
  remote window; Win32 at 150-200 % DPI and under the classic theme. The × that empties the box
  (Win32 1.1.64; GTK's search entry and the Web UI's `type="search"` box have their own, except in
  Firefox) was seen on the hidden desktop at 100 % (shown while filtering, empties the box,
  hides); not at higher DPI or under the classic theme.
- **D55 help text** (1.1.57): the Win32 hover tooltips and the real F1 key were checked only by
  unit tests (the hidden desktop cannot move the cursor); GTK's pane and F1 and the Web UI's page
  (F1 against the browser's, phone, dark mode, RTL) not seen. The other dialogs (Add, Properties,
  RSS) and GTK's main-menu items have no help yet; `docs/HELP_TEXTS.md` is for the owner's review
  against the code. Translations of the help texts come with the wiki (fall back to English).
- **Add Torrent filter and type-ahead** (1.2.20): GTK not run (Escape order between the search entry and the window's shortcut is reasoned, not seen); macOS not run (Escape in an empty search field, type-select in the view-based outline, and clearing the filter re-expands every folder because the outline keeps its own expansion); Win32 at 150-200 % DPI and the classic theme; the Web UI on a phone and RTL. A Space typed within comctl's type-ahead timeout may join its prefix. The Web UI has no PageUp/PageDown in the add list (the static-size budget has about 1.4 KB left).
- **Win32 app tests hanging on failure:** fixed in 1.2.70: the tests that asserted before `DestroyWindow` hold their window in `util::TestWindow`, destroyed on drop (a forced failure now ends in 0.3 s instead of hanging). New window tests should use it.
- **Found while writing the texts:** `hashing_threads` is read by nothing (its label and help
  now say so); `tracker_receive_timeout` and `request_timeout` are unused;
  `max_queued_disk_bytes` acts as at least 4 MB, so the 1 MB default means 4 MB;
  `min_announce_interval` only matters when a tracker asks for less than a minute. Decide whether
  to wire them or drop the rows.

## Statistics, trackers and Run Program (D65-D67; 2026-11-10)

- **Release checks 2026-11-10 (1.2.42, 1.2.43):** every client ran the three features with
  real transfers (GTK under Xvfb and xfwm4 on Xubuntu, the Mac app on the Intel VM, Win32 on
  this PC and at 150/200 % on the Windows VM, nox from a second machine); see the changelog.
  Still open from those runs:
  - Retina and arm64 on a Mac; IPv6 from a second machine; the remote GUI protocol's refusal.
  - The Trackers status line with text at 150/200 % (Win32). Win32's status line follows the
    page's box and address since 1.2.115 (`TrackerList::status_for`, as GTK's); the Mac and the
    Web UI still read `status()`.
  - Win32 dark: the disabled multi-line tracker box keeps `DarkMode_Explorer`'s bright frame
    while the single-line field beside it is dimmed.
  - Mac: the box's bezel is a little darker than a disabled field's border; Create Torrent's
    boxes are only made read-only while it creates a torrent, not greyed.
  - GTK under xfwm4 (stock GTK): the menu bar item stays highlighted while the window it opened
    has the focus; the About dialog has no title and shows its name selected.
- **Found 2026-11-10 in the bug review before the release (1.2.44), not fixed:**
  - nox behind a proxy on the same computer that adds no `X-Forwarded-For`, `Forwarded` or
    `X-Real-IP` (nginx's bare `proxy_pass`, stunnel, `ssh -L`): every client is a loopback one,
    so Run Program's gate is open to whoever has the password, and nox prints no warning (it
    listens on loopback). The `Host` header does not tell (nginx sends the upstream's). Owner's
    choice (2026-11-10): documented, in WEBUI.md and the wiki's Preferences reference and nox
    page; an explicit "this is behind a proxy" option was not built.
  - Since 1.2.135 the "added" program of a magnet runs once its metadata is there and its Add
    dialog was answered with OK, never on Cancel (`RunProgram::on_alert_held`). Still: a
    magnet whose dialog is answered after a restart never runs it (the wait is not saved),
    and a status update from before OK's rename or move could reach it after the wait ends.
    The GTK side is cross-linted only, not run.
  - Since 1.2.135 Win32's and GTK's OK/Apply refuse a changed text that cannot be stored
    whatever its box says (a line that is no tracker, more than 200 trackers, a list or IP
    filter address that is not https, a Run Program line that cannot run), as the Mac and the
    Web UI do; GTK's not seen live.
  - Win32: fixed in 1.2.115: Update Now then Cancel kept the applied address's list deleted
    (lists of other addresses are now kept, unused, until replaced); a long fetch error is cut
    at 160 characters on the status line; Statistics and Search Results go to the tray with
    the main window (not seen live).
  - Mac (not verified): text typed in the tracker box, then its check box switched off while
    the box has the focus, may be shown and never stored.
  - nox: fixed in 1.2.117: a `trackers.list` in `webui.json` not in its tidy form (edited by
    hand) no longer counts as a tracker change at every commit (the tidied forms are compared).
    Still: such a list with a line that is no tracker, its box ticked, is refused by `validate`.
  - Web UI and Mac (1.2.117): the status line follows the page's box and address
    (`status_for`), as Win32's and GTK's; the Mac's fields send on Return or focus change, so
    its line follows then. Neither seen live (no runtime test of the JS).
- **Statistics (1.2.39), hand checks still open:** right-to-left in each client; a long
  translation in each client; the Web UI dialog in the nine themes and right-to-left; an
  upgrade of a real profile (the totals start from the torrents' sums).
- **Web UI dates (1.2.135):** in the browser's zone (owner, 2026-12-04): the page sets an
  `rp_tz` cookie, each request and WebSocket formats its dates in it, and nox's own zone is
  the fallback (the qBittorrent API's date texts, the console). Not seen in a real browser
  (no runtime test of the JS); a dialog filled before a daylight saving change keeps its
  texts until it is opened again.
- **`tools/nox-e2e/e2e.py`** reruns the three features end to end (two daemons on loopback);
  run it before a release that touches them. Windows only as written.
- **Run Program (1.2.41), hand checks:** a real program from the Mac and nox with a `.cmd`
  through a GUI; nox in Docker with `--webui-remote-run-program`; under the systemd unit and
  the Windows service (the program inherits that account and sandbox).
- **Run Program, not built:** %C, %R and %G; a state-change line (µTorrent's second field);
  a remote window's page says nothing about its lines doing nothing there; refused requests
  are not rate-limited in the `--log` file; no working-directory or environment options; nox
  without `--webui` has no Run Program. The safety note still says "only on this computer"
  when nox runs with `--webui-remote-run-program`. A magnet's "added" run gets the info hash
  as %N (the name comes with the metadata). `shell_reads_codes` (1.2.43, 1.2.44; widened in 1.2.72,
  bug hunt 2026-11-21 #22) also knows wrappers, shell-handing programs and the common
  interpreters' eval options; another program's own `-c`/`-e` is not guessed at, so an
  unlisted interpreter stays the user's own risk. A remote session that sends exactly the stored line gets "no
  change", which confirms a fully guessed line (it never reveals one).
- **Trackers for new downloads (1.2.40), hand checks:** a real https list through the Mac and
  the Web UI with a private torrent beside it (none added to it); the same list replaced by a
  web page (refused, the old list stays); nox restarted (the cache is read, nothing fetched
  for a day); a Web UI hosted by a GUI (no page).
- **Trackers, not built:** the fetched list is not shown on the page (only its count and
  time); a magnet gets the trackers only after its metadata, so they do not help to find it;
  nox without `--webui` has no list; a remote GUI's page stores local values that do nothing
  and does not say so; no test covers a magnet that turns out private (this engine's seeds do
  not serve a private torrent's metadata); qBittorrent's `add_trackers_from_url_enabled` /
  `add_trackers_url` API names are not exposed (unconfirmed).
- **Statistics, ideas not built:** a reset; all-time waste; the read queue (`disk_read_queue`
  is never filled); a Close button in the Mac window (it closes by the title bar or Cmd+W).

## UI lock (D69; built 2026-11-13, 1.2.47-1.2.50)

Checked so far: Windows on the hidden desktop (lock, prompt from a second start, wrong PINs and the wait, Exit while the prompt is open, locked and `--minimized` starts, `--reset-lock` at start and forwarded, Set PIN from Lock, light and dark pictures); GTK under Xvfb on the Xubuntu VM with and without a tray (the Xfce panel); the Mac app on the macOS VM through System Events (2026-11-13_220304_1794603784 changelog entry).

Hand checks still open:
- **Windows:** <kbd>Ctrl</kbd> held at start from the Start menu, a pinned taskbar icon and a double-clicked `.torrent` (the key reads 0 on a hidden desktop); a `.torrent` or magnet opened while locked; the tray after an Explorer restart while locked; the dialogs in German and at 125/150 % DPI; a remote window's own lock.
- **GTK:** a real KDE and GNOME (Wayland) session, plain GNOME without AppIndicator (the prompt standing in for the window), the digit filter with an input method; a countdown opened before the lock stays modal to the hidden main window (check under a window manager); the portal's file chooser stays on screen through a lock (another process).
- **macOS:** <kbd>⌥</kbd> held at launch and <kbd>⌥</kbd> with a Dock click on a real Mac (keys cannot be held over SSH); the status item's and the Dock's menus while locked; a minimized or full-screen window at lock time; sheets coming back attached; Auto Shutdown's Quit or a logout while the prompt is up; arm64.

Preferences > Advanced > UI Lock (D71, 1.2.58): checked on all three (2026-11-15_235800). Win32 on the hidden desktop, light and dark. GTK under Xvfb on the Xubuntu VM, without a tray:
- the page, Set PIN, and Cancel re-ticking the switch;
- off with the PIN, with File > Lock hidden by `hidden-when` and Ctrl+L ignored, then on again;
- Ctrl+L without a PIN asks for one, then locks.

The Mac on the macOS VM, light and dark:
- steps 1-6 as on GTK, plus Change PIN with a wrong PIN;
- ⌘L ignored while off; no Lock in the status item's or the Dock's menu;
- a lock and an unlock afterwards.

Open:
- **GTK:** a real session with a tray (the tray's Lock while off), KDE and GNOME.
- **macOS:** Lock without a PIN and Remove PIN were not driven. While Turn Off the Lock is open, the switch already shows ticked: the 1 s refresh reads the lock, which is still on.
- **Windows:** the page and the narrower PIN dialog at 125/150 % DPI and in a long language (German, Finnish).
- **Text:** the status line "A PIN is set. File > Lock Rookparcel hides the windows in the tray." says "tray" on the Mac too, where it is the menu-bar item. A Mac-only text would need the 34 translations again.
- **macOS, older than D71: not an app bug (2026-11-16).** The Preferences sidebar's symbols drawn nearly black on the dark sidebar are the VM's drawing. A source-list row (`NSTableViewStyle::SourceList`) tints its template symbols through an effect that VMware's software renderer draws black, also in light mode and with a `contentTintColor` (red stayed black). A 60-line Swift app with the same outline shows the same on the VM, and Finder's own sidebar icons there are black too instead of the accent colour. Symbols outside a source list (the browse buttons, a sidebar without an outline) draw right in both appearances. To check on the owner's real Mac (MACOS_GUI.md L).

Found and left:
- **macOS, a second copy:** started with `open -n` or from Terminal (only `--reset-lock` from Terminal needs one), it reaches the running copy, but on macOS 15 that copy stays behind the front app, as an unlocked one did before, so its prompt or question has no keyboard until clicked. Yielding activation to it (by bundle identifier or to each running copy) changed nothing on the VM. Opening the app again from Finder or the Dock starts no second copy and works.
- **macOS:** Quit is greyed while the PIN prompt is up (app-modal); Escape first.
- **All:** Exit while locked with moves under way shows the closing window (D47) with the moves' destinations.
- **Windows:** the reset question and "No lock PIN is set." have no owner, so they get a taskbar button; a locked start forgets the maximized state, as `--minimized` does; the Logger line after a reset was not read in the hidden run.
- **Windows:** a second forwarded `--reset-lock` while the question is open stacks another
  question and clears `asking_reset` early; only the order of the dialogs changes.

## Download order, magnet links and export (D72, D73; built 2026-11-16, 1.2.59)

2026-11-16_113648_1794825408. Open:

- **Windows:** Copy Magnet Link and Export .torrent (the Save As dialog and the folder export) were not clicked live; unit tests only.
- **Windows:** no icons on Copy Magnet Link and Export .torrent. The bold set has no copy or export symbol; an unused `copy.png` is in `assets/ui-icon-explorations`.
- **GTK:** the torrent menu is now taller than a 620 px window and scrolls.
- **GTK:** the Export save dialog opens in GTK's default folder.
- **Web UI:** the export saves through `fetch` and a hidden download link, and Copy Magnet Link writes through a `ClipboardItem` promise. Neither was seen in Safari, Firefox or on a phone.
- **Web UI:** more than 50 torrents exported at once stop at 50; since 1.2.117 a message says how many went and asks to export the rest again (`ExportTooMany`; not seen live).
- **qBittorrent API:** the shim's `magnet_uri` field still has no trackers (the status carries no tracker list).
- **Not tried:** a real video previewed while it downloads with both switches on.
- **Text:** the 15 new strings are machine-translated in 34 tables.
- **macOS:** see CHANGELOG 1.2.59.

## Excluded file names and the IP filter address (D74, D75; built 2026-11-16, 1.2.60)

2026-11-16_134225_1794832945. Open:

- **Excluded names, magnets:** fixed in 1.2.118: a magnet added without the window keeps its patterns over a restart (`torrent.<key>.exclude` in the preferences; Win32, GTK, the Mac through the shared core, nox but not hosted). A key left by a torrent removed while the program was closed is dropped when that magnet is added again; one never added again stays in the ini (harmless). Unit-tested; not run across a real restart.
- **Excluded names, nox command line:** `rookparcel-nox add` and `run <file|magnet>` bypass the list, as they bypass every Web UI preference.
- **IP filter address, live fetch:** run only in GTK on the Xubuntu VM against a local HTTPS server (a plain list, a gzipped one, an HTML page refused, the kept copy in force at restart). Not run in Win32 (no local HTTPS fixture) or on the Mac.
- **IP filter address, not tried:** a fetch through a real proxy, and a GUI run under the D70 hold.
- **IP filter address, status line:** since 1.2.117 it asks for an address while the box is ticked and the address is blank (`IpFilterStatusNoUrl`, every GUI through `status_for`; the Web UI's line follows the page too).
- **IP filter address, conditional GET (1.2.117):** the kept copy's `ETag` and `Last-Modified` are kept in its info file and sent with the next fetch of that address (never a trial's); a 304 keeps the copy and counts as fetched, a copy that no longer reads as a list is fetched whole. Unit-tested against a stand-in fetcher; not tried against a real server. Known gap: a kept copy the engine failed to load at start but that still parses stays out of force after a 304 until a restart or Reload.
- **macOS:** the Trackers page's Update Now now greys while its "from URL" box is unticked, a side effect of buttons greying with their row's field. Harmless, but it differs from the other interfaces.
- **Windows, remote window:** the address's status line is empty, and Update Now does nothing, as the Trackers page's (the fetch belongs to the server; OK sends the address).
- **Windows, Update Now:** with fields not applied yet it is a trial since 1.2.63: the line shows its result, and neither the rules in force nor the kept copy change until OK or Apply (Cancel leaves both). A new address keeps the old address's copy until the new one's list is saved. The shared help texts of both Update Now buttons still say "Applies the page", true of GTK and the Web UI only.
- **Excluded names, duplicate magnets:** a magnet of a torrent already in the session leaves it alone (1.2.60), as the owner's torrent list knows it. One added in the second before that list shows it (its first status) counts as new.
- **Web UI:** the new fields (the pattern list, the address, Update Now, the status line) not yet seen on a phone or in Safari or Firefox.
- **Text:** "block list" is a newly coined term in all 34 machine-translated tables; it wants a native speaker's review.
- **Formats:** no zip support (gzip only).

## Tags (D76; built 2026-11-16, 1.2.61)

2026-11-16_160533_1794841533. Open:

- **Add New Torrent:** no tag field; tags are given afterwards from the torrent menu (or by the API's `tags` on add).
- **Windows, GTK:** a tag only some of the selected torrents have shows unchecked in Torrent menu > Tags (no third state in a Win32 menu or a GMenu); only the Mac shows a mixed mark.
- **Text:** the tag words are machine-translated in 34 tables and want a native review. Weakest: es / ca "Marcas" / "Marques", pt-PT "Marcadores", el "Σημάνσεις", tr "İşaretler", hu "Jelölők", ro "Marcaje", zh "标记" / "標記". Accelerator clashes in the torrent menu: German `Ta&gs` with `Ei&genschaften`, Italian `Ta&g` with `Sposta &giù nella coda`.
- **Hosted Web UI, simultaneous New Tag:** `tags.list` travels whole between the window and the Web UI it serves. Both write it only when their known tags change (1.2.61), but an unused tag made in the window and another made in a browser before the window's change reaches the daemon (the window hands its changes over once a second) can lose one of the two, on one side or both. A real fix needs a three-way merge against the last list exchanged (or per-name changes); left as it is. Tags a torrent has are not lost (each side keeps every tag a torrent has).
- **Past 1024 names:** when the known list is read again with every torrent's tags (`set_known_tags`, the daemon's `reload_known_tags`) and they come to more than 1024 distinct names, the list is cut at 1024 and a torrent can keep a tag that is not in it: the Tags column shows it, no menu or sidebar row offers it.
- **GTK, category list:** a right-click on a tag row selects that row first, so the list filters by it before the menu opens (as a feed's row does there); the other interfaces open the menu without changing the filter.
- **API, duplicate add:** `torrents/add` with `tags` for a torrent already in the list adds the tags to it (a `category` sets its label likewise); qBittorrent leaves a duplicate's tags alone. Documented in WEBUI.md, not changed.
- **Icons:** no tag icons; the label icon is reused in the menus and the category list.
- **Sonarr / Radarr:** Sonarr 4.0.20 and Radarr cannot send tags, so the arr test replayed Sonarr's `addTags` call by hand. A run with a Sonarr build that has "Add Series Tags" is outstanding.
- **qBittorrent API:** the shim's tag calls follow qBittorrent's source and docs; not compared against a live qBittorrent.
- **Windows, hosted Web UI:** the round trip of tag changes between the window and the Web UI it serves is unit-tested only, not clicked live.
- **macOS:** the VM lost some scripted menu clicks during the tag checks, believed to be the VM's accessibility events, not the app.

## Append .!ut to incomplete files (D77; built 2026-11-16, 1.2.62)

2026-11-16_184948_1794851388. Open:

- **Stopped torrents:** turning the option on or off renames their files only when they start.
- **Cross-seeding:** an incomplete torrent renames a file to `.!ut` that another torrent in the list may be seeding from the same folder (that one then misses the file), as in µTorrent.
- **Delete while renaming:** Remove and Delete Data runs on a storage of its own, not ordered against a rename the stopped storage still has queued behind its writes; in that window a file renamed afterwards can be left behind. Starts wait for such renames (1.2.62); deletes do not.
- **Relocate onto a `.!ut` file:** picking `x.!ut` itself in the Relocate dialog makes `x.!ut` the file's name (and `x.!ut.!ut` while it is incomplete with the option on); picking `x` finds `x.!ut` there.
- **Long names:** names over 241 bytes keep their plain name (the suffix plus the part file's `.pa-export` would pass 255 bytes); a `.!ut` or `.!qB` file of such a name is still found and keeps its name until complete. A plain name of 246-255 bytes still cannot be taken out of the part file (older than D77).
- **Logger after Force Re-Check:** a full check knows no pieces in advance, so every complete file is expected as `.!ut` and logs "is not there; using" its plain name: one line per complete file at each recheck while the option is on.
- **Race test:** the swarm tests restart right after files complete, but cannot force a rename to wait behind a write backlog; the ordering the start relies on is unit-tested on the disk threads (`a_storage_made_after_the_names_answer_finds_the_new_names`).
- **Not tested:** real NAS / SMB shares; real qBittorrent and µTorrent profiles with partial files (only constructed records and files); pad files in a real hybrid swarm; a hard kill exactly between a rename and the resume save in a live run (unit-tested only); Files tab Open on an unfinished file by hand in Win32 and on the Mac; a kill-and-resume run on the Mac. Unix's `rename_no_replace` (link, then unlink) and its crash case have run only on the Xubuntu VM so far (unit tests and live runs); CI's Linux and FreeBSD jobs run them once pushed.
- **Loopback reconnect (not this feature's code):** once on the Xubuntu VM, the seeder kept a hard-killed loopback peer listed for about two minutes, so the restarted downloader could not reconnect. Needs its own look.
- **GTK:** the hover-help box under a Preferences page cuts this setting's long help at three lines; the tooltip shows all of it.
- **Text:** the two new strings are machine-translated in 34 tables; hu and nl start the check box with ".!ut", which wants a native review.

## Security review 1.2.67 (v1.2.65..1.2.67; SECURITY-REVIEW.md)

Left open by decision (Low, cosmetic):

- **A dropped header click:** a click while the app state is borrowed leaves the toolkit's own arrow until the next click (GTK `files_sort_changed`, Mac `Files::sort_clicked`).

## Security review 1.2.65 (v1.2.63..1.2.65; SECURITY-REVIEW.md)

Left open by decision (all Info):

- **Eager connect before queueing:** a file turned on in a finished auto-managed torrent connects up to 10 peers at once even when the download slots are full and the auto-manager then queues it; the connections close when it is paused.
- **Re-sort per progress alert:** sorted by Done or %, each progress alert re-sorts (tens of ms at 100,000 files) and may set a large partial selection back one row at a time. Throttle to every few seconds if it shows.
- The remote wire's `FileEntry` piece range is not validated on decode (the frontend's Files tab now saturates; nox's native page computes from the engine's own list).

## Security review 1.2.63 (v1.2.57..1.2.63; SECURITY-REVIEW.md)

Left open by decision:

- **Block list trusted whole:** a list that blocks every address is accepted; with a new address there are no rules until its first fetch lands.
- **Downloads:** no Mark-of-the-Web or quarantine attribute on downloaded files, and no question before Open of an unfinished or executable file (older than this range; with "Append .!ut" on, an unfinished file has an extension no shell runs).
- **Tracker list (D66):** still deletes its kept copy when the address changes (the block list keeps it since 1.2.63).
- **nox, magnets:** excluded names are matched against a magnet's file list under the State lock when its metadata arrives (with the fast matcher since 1.2.63).
- **Lock gate:** context menus inside the RSS and Add dialogs are not lock-gated (those dialogs are hidden while locked).
- **Tracker text:** a tracker's `failure reason` reaches the Trackers tab and the Logger uncleaned (the fetcher's reason phrases are cleaned since 1.2.63).
- **D77:** a user rename giving two files of a torrent the same name is allowed, as in libtorrent; `rename_no_replace` on a file system without hard links is check-then-rename; a µTorrent or qBittorrent partial that was adopted but never verified is kept on Remove and Delete Data.
- **Fuzzing:** since 1.2.119 targets reach `ip_filter_list::parse_list`, `patterns` and `exclude`, `tags` and `import.rs` (each run 60 s locally without a crash; CI's Linux runs not seen yet). The `import` target skips every µTorrent record holding a `/` or `\` byte (so no key can name a file outside its scratch folder), which also skips save paths and binary strings with one; filtering on the parsed keys only would cover more.

## Settings guard (D70; 2026-11-15, 1.2.55-)

Layer 1 (1.2.55): the loss paths closed and the engine hold. Layer 3: `crates/frontend/tests/settings_fixtures.rs`. Layer 2 (1.2.56): the stamp, the start comparison and the backups. Open:

- **By hand, layer 2:** an installed copy updated from 1.2.56 to the next version keeps `rookparcel.ini.1.2.56.bak` and stays quiet. A `check.guard` edited to name a proxy holds the transfers and lists the difference in the Logger.
- **By hand:** the status bar's "Transfers held: confirm the settings" in the Win32, GTK and macOS GUIs, and the Logger's lines. Try a `rookparcel.ini` with `lt.proxy_type=9` in a scratch profile (`--profile`), never on the real HKCU registrations. Preferences' OK lifts the hold.
- A GUI-hosted Web UI (D40) cannot confirm: its changes reach the host as a journal, which never confirms (limits and the qBittorrent API go that way too). The host window's Preferences confirm. A confirm message from the hosted page to the host would close it.
- Since 1.2.135 the `.bak` and `.damaged-` copies leave the secret keys out (passwords, the Web UI's hash and API key, the lock PIN, search keys), and older copies lose them at the next start. The Logger's "the original is kept as" lines still say original.
- The search helper process (Jackett, Prowlarr) is not stopped by the hold; searches fail while held, an already running helper keeps running.
- The auto-rate-limit's ping probes (D49) are not torrent traffic, so the hold does not stop them, just as the network rule does not bind them.

## Detail table columns (issue #24; 1.3.7)

- **Built:** see CHANGELOG 1.3.7. **Not seen by hand:** a real mouse drag of a header on GTK (xdotool cannot
  move GTK 4.22 columns; the saved order and the reorder call were tried) and on the Mac; the Mac's
  right-click menu (the main list's menu code); Win32's menu and drag on a screen (tests and the model
  only); touch drag in the Web UI (the phone uses View > Columns); RTL Web UI.
- Switch columns (Port, Peer dl., piece bars) are never in `ui.cols_hidden.*`: a hand-edited list naming them is ignored, so the list and the switch cannot disagree. `Core::set_column_shown` is the one path for the Mac (and the other Core GUIs).
- **Owner:** answer issue #24 once released.

## Column menu and peer countries (issue #4; 2026-11-30_140432_1796043872)

- **The Windows header menu (fixed in 1.2.82):** a right-click on the torrent list's header arrives
  as `WM_CONTEXTMENU` with the list view, not its header, as the target, so `column_menu` never
  opened (the torrent menu did with a selection). `context_on_header` now decides by the point.
  Tried: the Win32 demo copy (posted right-click, with and without a selection), the Web UI in a
  browser, GTK on the Xubuntu VM (Xvfb, xdotool button 3) and the Mac program on the Mac VM
  (right-click and Control-click, `tools/mac-vm/header-menu.applescript`) all open the menu.
  **Open:** the owner's own right-click on the 1.2.82 build.
- GTK's header menu's **Name** item is ticked and insensitive since 1.2.115 (Win32 greys it, the
  Mac leaves it out); cross-linted only, not seen under Xvfb.
- **Peer countries with flags (D82, built in 1.2.83):** flags in the IP cell and Resolve Countries in
  the Peers menu on all four front ends, the API's country fields. Tried with the demo table on Win32
  (100 %, dark), GTK (Xvfb), the Mac VM and the Web UI; one real DB-IP download (732,382 ranges,
  `geoip.bin` 5.1 MB) and a restart reusing it. **Open:** Win32 at 150/200 % and light theme, the
  Preferences label's fit in long languages (`capture.ps1 -Audit`); a real Retina Mac; the Mac
  menu's toggle and VoiceOver's country name by hand; Preferences open while the menu toggles
  (GTK's OK stores the dialog's older value, as for other menu toggles); memory while on (the
  table is ~5 MB). Since 1.2.117 the kept copy's load at start is logged (`LogGeoipKept`) and
  `GeoIp::status()` / `Core::geoip_status()` exist; the Web UI shows the line under Resolve
  Countries (not hosted; a snapshot of the page's opening, not polled). **Open:** that line in
  Win32, GTK and the Mac (needs a `pref_pages::Item` status row or a place per toolkit).

- **GeoIP mirror (D89, 2026-12-02_065958_1796191198):** the first run filled the `geoip`
  pre-release (two months, 1.2.81 still "Latest"), and a release nox with db-ip.com refused by a
  proxy loaded its list from the mirror (CHANGELOG 1.2.95). Open: the next Pages run and update
  check passing the release by (the site builder skips tags that are not versions); whether
  DB-IP ever refuses GitHub's runners (the run then leaves a notice and retries the next day);
  the GUIs' fallback by hand (same `frontend::geoip` code as nox).

## Check progress kept (D83, issue #5; built 2026-11-30, 1.2.84)

- **Built:** a full check (also behind resume data that did not match) keeps a checkpoint; a stop,
  an exit, a crash or a reboot costs at most a minute of it (`tools/check-resume`, CHANGELOG).
- **1.2.85:** a torrent stopped mid-check shows the checkpoint's good pieces (progress, Done, pieces)
  and a queued check its hashed share, instead of 0 % (status only: nothing is had before the check).
- **1.2.86:** the Files tab and piece map show them too (`file_progress`, `PostPieceInfo`).
- **Help texts (1.2.88):** Start, Force Start, Start All and the toolbar's Start say that a
  stopped check continues; Force Re-Check that it checks from the first piece, starts a stopped
  torrent and starts such a check over. English only, as every help text (translations fall back).
- **Open:** the GUIs and a Mac not tried by hand (the
  engine is shared); a v2-only and a hybrid torrent are unit-tested since 1.2.119
  (`a_stopped_check_continues_for_v2_and_hybrid_torrents`); a file replaced by one of the same length and modification time is trusted, as resume data is.
- **Owner:** answer issue #5 once released.

## Files tab piece bars (D84, issue #6; built 2026-12-01, 1.2.89)

- **Built:** Show Piece Bars in the Files tab's menu (Win32, GTK, Mac, Web UI), off by default;
  `PieceHave` asked for only while on, and then only when the count of pieces moved or every 10 s.
- **Measured** (CHANGELOG 2026-12-01_012954_1796084994): off equals 1.2.88; on costs about 5 ms/s of GTK CPU while 2,000
  files download, about 1 ms/s otherwise, and a few KiB/s on a remote link.
- **Open:** the Win32 GUI's CPU cost (needs the planned Windows server snapshot; this PC's runs
  were noise); the Mac app not seen running (the test account has no window session); GTK redraws the
  visible bars on every Files refresh even when the pieces stood still (about 1 ms/s); the Mac and
  Web UI rebuild the list when the bars are turned on (scroll and selection reset); no tooltip on a
  bar (no "x of y pieces" text in the tables yet).
- **Owner:** answer issue #6 once released.

## Files tab column order (2026-12-02, 1.2.98)

- **Built:** the Files tab's headers drag into another order in Win32, GTK, the Mac and the Web
  UI; `ui.files_order` keeps it (indexes of `FILE_COLUMNS_WITH_BARS`, the bars' column kept in
  place while off; `frontend::detail::column_order`, `column_order_pref`); the Web UI keeps it
  in the browser (`pa.filesOrder`).
- **Open:** a drag in the GTK window by hand: xdotool drags do not move GTK 4.22 columns on the
  Xubuntu VM, not even in a bare `GtkColumnView` (`set_reorderable(true)`), so only the restored
  order was seen there. GTK's last shown column takes the spare width, so a right-aligned one
  moved there (First Piece) puts its numbers at the far edge, as the Peers tab's last column
  already does. The Web UI's General tab aligns its label columns to the longest label, which
  leaves the hash less room on a narrow page (it ends in "..." at 800 px; the tooltip has it). At the phone layout the label column stops
  at 60 % of the width, so a label over about 215 px ends in "..." there (pseudo-locale's
  address label does; English fits).

## Discoverability (2026-12-03, 1.2.103-1.2.115)

- **Built:** View ▾ at the left of a strip over the Files and Peers tabs: Tree View and Show Piece
  Bars, or Resolve Countries, the same items as the tabs' right-click menus. Win32 in 1.2.103
  (Tree View's check box beside the filter gone in 1.2.104, the owner: "more space"); GTK (a
  `MenuButton`), the Mac app (a pull-down `NSPopUpButton` in the tab, not the menu bar: the
  owner, menu-bar items should be app-wide) and the Web UI in 1.2.105. Win32's strip is
  repainted whole on each layout (trails when the window was dragged narrower); the owner's own
  drag is the check for that fix.
- **Not built: a columns button in the header's corner.** Options/View > Columns and the
  headers' tooltip cover it, and it cannot be the same everywhere: GTK4 column headers hold no
  widgets, macOS shows no corner view beside overlay scrollers, and the Win32 header has no
  corner (the scroll bar runs beside it).
- **Open:**
  - Add Torrent and Create Torrent do not reopen on a live change (1.2.121): their texts are
    fitted again and they are shrunk to and kept on the screen (Create Torrent fits at 150 %,
    772x1050; Add Torrent laid out cleanly both ways since 1.2.123). Properties reopens at the
    size that fits (1.2.122). Search Results was tried live against a mock Torznab source
    (1.2.124): laid out cleanly both ways; its list columns, like every dialog's, now follow the
    dialog's units (1.2.125). RSS (both tabs) and Add RSS Feed were tried too (1.2.125); so
    were Preferences, Search Sources, Add Torrent from URL, Donate and the setup guide (1.2.126:
    Preferences reopens on any screen, the guide is laid out again), then Connect to Remote, a
    search source's Edit dialog and the Search Helper picker (sample sites, from a throwaway
    test: the real one needs Jackett): fine both ways. About (Windows' message
    box) keeps a grey block of its old button strip after a rescale: Windows' painting;
  - only the category tree's tooltip is placed by the pointer's depth; other comctl32 tips keep
    the offset cached at start;
  - the setup guide was checked at 150 % on its first page only; the carry-over after the VM
    run (read-only edits skipped, the typed Advanced value) is unit-tested only.

## Logger levels and debug capture (requested in issue #30, 2026-12-14)

- The #30 reporter asked for logging levels in the Logger tab and a way to capture debug logs
  to a file, to help track down long-run problems such as a seeding stall. Nothing designed yet:
  decide the levels, what each GUI and nox shows, where a capture is written and how it is
  rotated, and keep peer addresses out of anything users are asked to share.

## uTP and seeding (D85, D86, issue #8; 2026-12-01, 1.2.90-1.2.91)

- **Built (D85):** 4 MiB UDP buffers, a 4 MiB uTP window, the selective ACK capped at 252 bytes.
  Measured on Linux servers and on a Hetzner Windows Server 2025 (`tools/utp-test/win_test.py`:
  uTP downloads 45-70 MB/s against 1.2.89's 6.0-6.5). **1.2.92:** macOS over a residential connection
  behind its router (55 ms): uTP 79-80 MB/s against 1.2.89's 15 (1 MiB per round trip), TCP 61-69,
  4 MiB granted, no drops; FreeBSD 15.1 (Hetzner, 24 ms): uTP 48-54 against 1.2.89's 1.1-7.8 (476
  and 1,044 full-buffer drops; default `recvspace` 42080), TCP 64-98, 4 MiB granted, no drops.
  Windows counts no UDP receive errors for a full socket buffer (AFD drops after the UDP layer
  counted the datagram; only Winsock-AFD ETW event 1033 shows them, `tools/utp-test/README.md`).
- **10 Gbps (DigitalOcean, 2026-12-01):** uTP 177-182 MB/s (1.2.89: 7-8, qBittorrent 10, both
  with receive-buffer drops). TCP stopped at 300-307 MB/s per connection for every client: the
  runs at 540-613 had two connections, one over the droplets' private network. So it is the
  path's limit per connection, not ours (corrected 2026-12-01_170727_1796141247): two namespaces on a Hetzner CCX23
  with the same 0.44 ms round trip seed 670-700 MB/s a second over one connection, as qBittorrent
  does. `lt-swarm loopback --tcp` with 0.5 ms delay: 755 MB/s with 8 disk reads in flight per peer
  (`MAX_READS_IN_FLIGHT`), 960-980 with 64 (over uTP 64 was slower, 258 against 284; not
  changed). Rookparcel to qBittorrent over uTP moved nothing in one run (not looked at).
- **Memory:** a uTP peer the download limit keeps from being read holds up to 4 MiB (was 1): RSS +3 MiB with one such peer, so up to about 3 MiB more per busy uTP peer under a limit. A window that grows only while the application keeps up (as TCP autotuning does) would bound it.
- **Built (D86, 1.2.91):** `active_seeds` and `unchoke_slots_limit` -1 by default. **1.2.92:**
  libtorrent's `seed_rank` order of seeds and the auto-scrape of queued torrents, with the seed
  limits and scrape intervals as constants at libtorrent's defaults (settings would change the
  remote protocol; make them settings at the next protocol bump if anyone asks). The first
  auto-scrape comes 180 s after the start, so no test covers its timing.
- **Loss (not changed):** under 0.1 % random loss uTP managed 1.7 MB/s on a 36 ms path
  (qBittorrent 2.5, TCP 13): LEDBAT halves per loss and grows 3,000 bytes per round trip.
  `utp_loss_multiplier` and `utp_gain_factor` are settings; a run with them changed is in the
  CHANGELOG entry. A larger gain on long paths, or a loss reaction closer to CUBIC, would be our
  own congestion control and wants care (uTP exists to yield to other traffic).
- **Fragile under bursts:** libtorrent counts fast resends toward `utp_num_resends` (3), so a
  packet lost twice and then its ACK lost ends the connection at the next timeout. The simulator's
  `bursts_of_loss_both_ways_never_corrupt_the_streams` loses most connections that way at about 1 %
  bursty loss (`UTP_STRESS_SEEDS=300`). libutp gives up after 4 consecutive timeouts instead.
- **Peers' side:** uploads to a libtorrent peer stay at its 1 MiB per round trip and drop with its
  64 KiB buffers (5 MB/s from Rookparcel to qBittorrent with them). Trying TCP first for outgoing
  connections to such peers, or `prefer_tcp` mixed mode (the default is `peer_proportional`,
  which caps TCP while uTP peers are busy), was not measured.
- **Also:** under 0.1 % loss `utp_loss_multiplier` 80 gave 3.7 MB/s, `utp_gain_factor` 15000 4.5, both 8.6 (default 1.5, TCP 13); one run each.
- **Owner:** answer issue #8 and libtorrent issue 9031 with the figures once released (the
  1 MiB window and the OS's 64 KiB UDP buffers explain 9031 too).

## Validation and development environment

- [Windows ARM64 CI](https://github.com/Balls0fSteel/Rookparcel/actions/runs/52627695937)
  on the 1.3.67 website update timed out in `remote::tests::a_remote_session_over_tls`.
  Local paired runs reproduced the timeout waiting for torrent status and later
  for trackers. The test client saw an early disconnect. Plain sessions hit
  [Winsock 997](https://learn.microsoft.com/en-us/windows/win32/winsock/windows-sockets-error-codes-2)
  on both ends. In a temporary build, polling only the server still failed on
  the client at round 192. Using `WSAPoll` before reads at both ends passed
  500 pairs. Review the 20 ms [receive timeout](https://learn.microsoft.com/en-us/windows/win32/winsock/sol-socket-socket-options)
  in both places. Account for buffered input and partial frames before changing
  production reads. Report unexpected disconnects at the test call site.
  The nox HTTPS and remote file-priority tests both passed 100 repeats.
- The remaining 100k measurements are a low-end 2-core/4 GB/HDD machine on
  Windows/light Linux, GTK using the compact model, Web UI per-client models,
  idle CPU and responsiveness there, and deleting 1,000 torrents at once
  (currently 0.5–1.4 s of engine alerts). Turn measured baselines into CI
  regression gates; do not revive the dropped 12 MB empty-session target.
- Rerun release-mode interop after peer-wire/picker/disk changes and before
  tagging: plain/encrypted, v1/v2/hybrid, TCP/uTP/uTP-only, and super-seeding.
  Linux v1/v2/hybrid plain/RC4 already passed against qBittorrent/Deluge;
  Transmission refuses v2-only and its hybrid stalls on pad files. New transport/
  super-seed switches still need Transmission/Deluge/Linux paths, including
  their settings/file verification and WSL wildcard binding. Debug uTP+RC4 has
  unexplained 0.4–0.8 s stalls (11–80 s vs 0.27 s release); benchmark release.
  Add rTorrent/2.2.1 and three-client PEX cases to the ongoing matrix.
- **Idle CPU regression in 1.2.x: fixed in 1.2.30** (found and fixed 2026-11-10, BENCHMARKS.md
  "The idle CPU regression"): the Web UI's per-start metadata pass for the private flag, and
  `lsd_tick`'s walk over every slot. The full `tools/bench` run of a release with the fix is
  done (1.2.46, 2026-11-11: 0.07% at 10,000 torrents). Still open: the first start after an
  upgrade still does the pass once (records without `lt-private`), 128 torrents a second; the
  Win32 list is 0.1-0.2 s later (1.37-1.49 s) and 5-14 MB larger at 100,000 than 1.0.1; its
  working set rises to about 350 MB while it closes, with a core busy (1.0.1 does it too:
  300-330 MB); the engine's 100,000 restore is 1,314-1,352 ms against 1,160-1,180 ms for
  1.0.1 (four runs each, one 1.0.1 run at 1,459); memory right after adding 10,000 was 326 MB
  in two rounds of three (older versions 316-319); Deluge's transfer failed three times in
  the 2026-11-09 night run for no found reason (none on 2026-11-11). **The first download of
  a bench session is slow for whichever client goes first** (always Rookparcel in round 1):
  349 MiB/s and 21.6 s of system time in the disk threads on a freshly booted VM, about
  1,900 MiB/s on a warm one, 1.0.1 the same when put first; this also explains the 256 MiB
  smoke run that once cost 1.2.29 2.8 CPU s. Not looked into why (first touch of guest
  memory is the guess); `bench.py` could make one unmeasured warm-up download first. Other walks over every slot remain where they run on an event,
  not a tick (`torrent_ids` in the DHT, IP filter, listen and network-rule code).
- Benchmarks against other clients (`tools/bench`, docs/BENCHMARKS.md): the 2026-11-09 run is
  on the Xubuntu VM, where host load inflates CPU time; rerun on bare metal when possible, and
  before releases, with the last release as `--control`. Since 2026-11-18 a rented server
  (`tools/bench/cloud/`, 3.6 h on a DigitalOcean `c-4`; since 2026-11-19 `launch-hetzner.ps1`,
  3.5 h on a Hetzner CCX23 that uploads and deletes itself) takes the run off the test PC;
  its figures compare only within the same run. Not covered yet: 100,000 torrents (the corpus is ~3 GB of metadata, too big
  for the 8 GB VM's libtorrent clients), multi-peer swarms, uTP, seeding CPU, a current rTorrent
  (Ubuntu ships 0.9.8) and the GUIs (Win32 vs µTorrent 2.2.1 and qBittorrent on Windows). The
  VM keeps `~/bench` (harness, Rookparcel 1.0.1, 1.1.40, 1.2.29 and 1.2.46 under `pa/`, venv
  with deluge-client, `run-night-1.2.46.sh` with `args-1.2.46.txt`); the full run takes 4.3 hours; the two tmpfs mounts
  (`/mnt/benchram`, Transmission's downloads) do not survive a reboot.
- Preserve parser review before each release and ongoing fuzzing. UDP tracker,
  resume-data and remote-wire targets already exist; do not list them as missing.
  ARMv8 SHA acceleration remains later with ARM64 CI.
- MSRV is 1.85; avoid let-chains (`&& let`, 1.88+). The local pinned toolchain is
  1.90.0; stable CI/clippy can be newer. Before pushing run stable workspace
  clippy with all targets and warnings denied, stable workspace fmt and fuzz
  fmt; rely on CI's MSRV check when no local 1.85 exists. GTK uses gtk4-rs 0.10;
  0.11 needs Rust 1.92. Intentionally update the Ubuntu 24.04 CI pin.
- Windows can type-check Unix targets but cannot link without target libraries.
  Linux/FreeBSD targets are installed for 1.90; macOS arm64/x64 for 1.90 and
  arm64 for stable. Stable macOS clippy excludes GTK here (no SDK). A stand-in
  pkg-config with `PKG_CONFIG_ALLOW_CROSS=1` permits GTK cross checks only, not
  linking/runtime proof. Build and test GTK with real GTK libraries in CI/Linux.
- Windows fuzzing needs Visual Studio's ASan DLL (`5_fuzz.bat` finds it via
  vswhere); `-s none` does not link on MSVC. cargo-fuzz 0.13 needs 1.91+, so use
  stable for its install. CI's installed musl cargo-fuzz needs an explicit
  `--target x86_64-unknown-linux-gnu` for these jobs.
- Confirm test VM availability before SSH or interop tests. WSL2 stopped
  working and the Linux build VM disappeared. FreeBSD lacked sudo/root access.
  A git-archive copy permits testing without git on the target; old screenshots
  used Xvfb, throwaway XDG folders and `~/gtk-shot/gtk-shot.sh`.
- FreeBSD CI runs main/weekly; with a public repo it could run every push.
  macOS CI runs each push/PR, but Intel is build-only for non-GTK targets and
  OpenBSD lacks CI. Do not infer desktop coverage from these jobs.
- The version is bumped with every change set and the peer ID is a separate
  counter (D37, `-PA1010-` with 1.0.1, `-PA1011-` with 1.1.0, `-PA1012-` with 1.1.18, `-PA1013-` with 1.2.0,
  `-RP1014-` with the rename (D59), `-RP1015-` with 1.2.90, `-RP1016-` with 1.2.132, now `-RP1017-` (1.3.39); bump it only for a wire-behaviour
  change). Make release notes/tagged draft artifacts and request `RP`
  recognition from libtorrent, Transmission, webtorrent's peer-id parser and
  the BEP20 list. The DHT's `v` key follows the peer ID (`RP` and the counter,
  since 1.2.106; before, `PA` and a version capped at 15 per part). Keep stats/intervals/identity honest for private trackers;
  staff need a stable tagged release and may never whitelist a new client.
- The abandoned vcpkg cache (about 2 GB under `%LOCALAPPDATA%/vcpkg`) is an
  optional user cleanup only if no other project needs it.
- Win32 test binary heap fault (2026-11-05_152150_1793888510), source unknown. Five runs of
  `cargo test -p rookparcel` crashed (1.1.70 and 1.1.76) while several copies and builds ran
  at once: STATUS_HEAP_CORRUPTION, 0xC000041D (a panic out of a window procedure), and a
  capacity-overflow panic in `to_vec` (a garbage slice length) inside
  `preferences::tests::read_cache_controls_on_disk_cache`. Full page heap (an IFEO key on a
  renamed copy) caught one verifier stop (0xC0000421) in ~148 runs; none in the next 136
  with a stack tracer, so no culprit yet. Not seen in 29 runs without page heap and with a
  test-only red-zone and poisoning allocator. Ruled out: class name clashes, list-view text
  callbacks, `Rc` hosts, worker result posts, cross-process pointer messages, mmap, the
  DPAPI copy. Run the Win32 tests with `--test-threads=1` meanwhile. To resume, the
  allocator and a vectored-handler tracer are easy to rebuild (a `.CRT$XCU` initializer
  printing the test thread's name and a backtrace); attach a debugger (cdb) to page-heap
  runs for the stack.
- Windows CI runner flake (2026-11-25, CI run 45576510819 on the docs-only `253d8c45`): three
  engine tests (`listen::session_tests::udp_picks_the_port_when_tcp_keeps_drawing_ports_taken_for_udp`,
  `unchanged_interfaces_change_nothing`, `network_rule::tests::a_session_started_held_runs_nothing_until_let_go`)
  failed within 4 s with "failed to listen on 127.0.0.1:0 (Tcp) ... os error 10013" (WSAEACCES on
  an ephemeral port); the next commit's run passed. Watch for a recurrence; if it comes back,
  retry a bind that fails with 10013 in those tests.
  Again on 2026-12-03 (CI run 47064891693, `df4f6ba3`, passed on a re-run), a different path:
  `swarm::the_dht_is_switched_on_and_off_in_a_running_session` (uTP off) starts TCP-only on an
  ephemeral port; switching the DHT on reopens the listen socket on the kept port, and UDP there
  failed with 10013 (Windows reserves UDP port blocks), so the DHT did not start. The first bind
  already moves to a port UDP picks (`udp_first` in `engine/listen.rs`), the reopen (`!first`,
  one try) does not. Fixed in 1.2.101: with no port configured and every socket replaced, UDP
  refused on the kept port draws a new port for both (test
  `udp_refused_on_the_kept_port_moves_both_to_a_new_one`). Fixed in 1.2.118: a kept listener
  that only gains its UDP socket and is refused it moves every socket to a new port too (port 0
  only; a configured port still reports `ListenFailed`).
  The test itself flaked on 2026-12-04 (CI run 47410634844, `190ba8fa`, 1.2.134; passed on a
  re-run): in all ten tries it could not bind UDP on the session's TCP port ("the test takes UDP
  on the session's port", `listen.rs` 1009), presumably reserved blocks again. If it recurs,
  draw the session's port from a UDP bind first.
- macOS CI flake (2026-12-05, CI run 47513258041, `fba600cf`, 1.2.141; passed on a re-run):
  `web_seed::a_web_seed_download_with_ut_names` asserted "the files carried .!ut while
  downloading", which the server checks only when a request arrives: when every request came
  before the first write, it saw no `.!ut` file. Not related to D92 (the box is off there). If
  it recurs, watch the folder from the test thread while the download runs instead.
- FreeBSD CI flake (2026-12-07, scheduled run 47856139425 on `1203f763`, 1.2.147; every push
  run before and after passed): `listen::session_tests::a_device_listen_socket_follows_its_device`
  asserted "the listener is closed" 200 ms after the log said the socket closed: a connect to
  its old 127.0.0.1 port succeeded. Presumably another test's listener on 127.0.0.1 drew the
  freed port (FreeBSD hands out random ephemeral ports). If it recurs, give the test an address
  of its own (as the reserved-block test does) or check the session's sockets instead.
- Windows CI flake (2026-12-09, CI run 48413668366 on `9ff5184a`, 1.3.0; passed on a re-run of
  the job): `swarm::a_download_stopped_midway_resumes_with_its_names_and_pieces` asserted "the
  others carry .!ut" and found every file under its plain name: the whole 1.3 MB download
  finished between the first `FileCompleted` and the pause taking effect (the first file to
  complete can be the last piece's). If it recurs, pause on the first `FileCompleted` of a file
  that is not the last piece's, or lower the leech's rate.
