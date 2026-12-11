# Changelog

Recent completed changes, issues and decisions. Timestamps: `YYYY-MM-DD_HHMMSS_<unix epoch>` (Europe/Budapest).

Earlier history: [archive index](docs/archive/README.md), including all 148 original entries from 2026-10-15 through 2026-10-23. Open archived entries only for a specific historical question. Current work: [PLAN.md](PLAN.md).

## 2026-12-11_120758_1796987278: 1.3.13, Win32 General tab shows a long comment in full

- **Gap:** the Comment line ends in "..." when it is too long; Win32 was the one version with no
  way to read the rest (GTK, Mac and the Web UI have a tooltip).
- **Done:** `general` reports the Comment value's rectangle when it is cut (`PaintCtx::comment_cut`);
  the panel keeps a tooltip over it with the whole comment, wrapped at 360 px, and touches it only
  when the rectangle or text changes (`sync_comment_tip`), so a repaint does not close it.
- **Checked:** `cargo check --tests` for the Windows target and a new unit test (long comment cut,
  short one not). Not run in a Windows window.

## 2026-12-11_120141_1796986901: 1.3.12, issue #22 checked on screen

- **Seen:** the Add window and its setting on the Mac (tart VM), Win32 (Windows VM; en, de, hu,
  Preferences too), GTK (UbuntuARM, Xvfb; en, de, hu) and the Web UI (browser): the buttons fit,
  Collapse All and Expand All, the collapsed start, and the filter keeping its folders open.
- **Fixed:** the Web UI's centred Add dialog shrank when folders closed, moving Collapse All and
  the folder toggles from under the pointer; the list now keeps its height while the dialog is
  open (`--add-files-min`, capped at 50vh; a dragged or resized dialog is unchanged).
- **Translations:** Gemini's review of the three new strings; corrected da, nb, id, it ("compresse"
  meant zipped) and pt-PT.
- **Test aids:** an `addscript` file in the GTK and Mac snapshot folders drives the Add dialog
  (`shot`, `click` / `op`, `quit`). Mac, frontend, nox and Win32 tests pass.

## 2026-12-11_112047_1796984447: 1.3.11, Expand All / Collapse All in the Add window (issue #22, D102)

- **Asked:** a "Collapse All" or a default folder state for the Add New Torrent window, where
  every folder opens expanded.
- **Both:** Expand All and Collapse All buttons under the file tree (Win32: a row of their own
  over the filter, the window 16 units taller; GTK and Mac: beside Select All / None; Web UI: the
  same row) and in the tree's right-click menu on all four. Preferences > UI Settings > When
  Adding Torrents: "Show the folders collapsed in the Add New Torrent window" (`files.add_collapsed`,
  off by default, so nothing changes for anyone; an older settings file simply lacks the key).
  While the filter is on its folders stay open; the state set meanwhile applies once it is cleared. No remote-protocol change: the Web UI page gets
  `collapsed` in `/pa/torrent-info`.
- **Code:** `FileTree::{expand_all, collapse_all, set_all_expanded}`, `Setup::add_collapsed`;
  the Mac outline needs its own `set_folders_open` as AppKit keeps the open folders itself, and
  tells the tree its folders before a filter starts (`FileTree::remember_expanded`), so folders
  opened by hand come back as they were.
- **Checked:** frontend, nox and Mac crates pass (new: the tree's expand/collapse and the
  setting, `torrent_info`'s `collapsed`; settings fixture 1.3.11). Windows VM (ARM64, desktop
  session, nextest): 225 pass, including two new tests that build the Add window and the
  Preferences "When Adding Torrents" group in all 35 languages and check that Expand All /
  Collapse All do not touch, stay in the box and are not cut off (`fit_texts` copes; `capture.ps1
  -Audit` does not open the Add window). UbuntuARM: GTK builds, clippy clean, 42 tests pass under
  xvfb. Mac: with the filter on Collapse All changes only the tree's remembered state, restored
  to the outline when the filter is cleared. Not seen on a screen: any of the windows.

## 2026-12-11_110923_1796983763: 1.3.10, movable and resizable WebUI dialogs

- Drag the title or resize from any edge or corner in Add New Torrent, Preferences, Torrent
  Properties, RSS Downloader and Search Torrents. Dialogs stay within the browser window
  and reopen centered. Narrow screens retain full-screen dialogs.
- Headless Chrome checked all five frames, including a nested RSS dialog, right-to-left layout
  and a long Add Torrent file list. All 190 nox library and WebUI integration tests passed.

## 2026-12-11_103128_1796981488: 1.3.9, the Web UI password from outside the Web UI (D101)

- **Asked:** an easier way to set or change nox's Web UI password without the Web UI, "as user
  friendly as possible, as long as we don't compromise on security".
- **A password typed into `webui.json`** (top-level `"password"`, nox stopped) is hashed at the
  start, written over at once and logged as "stored as its hash now"; the stored user name stays.
  Before, it counted as no password: a temporary one, the name reset to `admin`. A value starting
  with `pbkdf2-sha256:` that does not parse is never the password (it is readable in the file): a
  temporary one and a "damaged" line. Empty is no password. The GUIs' hosted Web UI is unchanged.
- **`--webui-pass-file FILE`** (`run`, `add`, `service install`): the password from a one-line
  file (final line break and a BOM left out), so it is not in the process list. Empty, two lines,
  over 4 KiB, not UTF-8 or given with `--webui-pass` too: refused. On Unix a file others can read
  is a warning. `service install` reads it at install; neither it nor its name reaches the image
  path. Docker: `ROOKPARCEL_WEBUI_PASS_FILE` (a secret), refused together with
  `ROOKPARCEL_WEBUI_PASS`. contrib/rookery's `password` uses it when nox has it.
- **Checked:** 4 new Web UI tests (typed, damaged, empty, command line over typed) and the file
  parser's cases; nox and core 1522 tests, clippy, fmt; the Windows service tests (51) in the Windows
  VM; the real binary end to end (both messages, logins, the warning); rookery `password` in the
  Ubuntu VM with a 1.3.9 build, no nox process with the password in its arguments across 250
  snapshots, the login working, and a typed password picked up under systemd. Version-change copies
  already leave the password out (D70). BACKLOG "Web UI login outside the Web UI" keeps the rest.

## 2026-12-11_100945_1796980185: contrib/rookery, a service controller for nox on a server; AppImages under systemd

- **Asked:** check the owner's `rookery.sh` (a whiptail controller for the nox AppImage as a systemd
  service on their server, tied to an encrypted RAID mount), add it as an official helper with
  comments, and look into setting the Web UI password from outside the Web UI.
- **Found on the server:** the last service stop ended in `SIGBUS` before nox had saved. An AppImage
  runs nox from a FUSE mount served by a second process; systemd's stop sends SIGTERM to both, and the
  mount can vanish under nox while it saves. `KillMode=mixed` (tried in the Ubuntu VM) leaves a dead
  FUSE mount behind at every stop.
- **Fixed in `contrib/rookery/rookery.sh`:** the AppImage is unpacked once per version into
  `~/.cache/rookery/` and nox runs from there as the unit's only process (`NotifyAccess=main`, and
  `reload` now reaches nox). `password` ran nox for 2 s on the real state, loading every torrent, even
  with the RAID unmounted; it now uses an empty scratch state with the real config directory (labels
  and paused lists kept, checked), and checks that the hash changed instead of that one exists.
  `--config-dir` is given to both runs. IPv6 Web UI addresses get brackets; `logs` checks the journal
  groups; a bad `DATA_MOUNT` line stops it.
- **Generalized:** the RAID became optional `DATA_MOUNT` / `DATA_DEVICE` (mount unit by
  `systemd-escape`), `APP` takes an AppImage folder or a binary, `raid-hook` is now `mount-hook` (old
  name kept), installing as root is refused. A `rookery.conf` with no `DATA_MOUNT` line (the old
  script's) is refused rather than guessed, so the old setup cannot start with the RAID locked.
- **Checked** in the Ubuntu VM with the 1.3.3 aarch64 AppImage and a loop-mounted disk: install, 5 of
  5 stops saved cleanly, one process, reload, `password` with the service running (the new login works
  over the API, a wrong one is refused, the state untouched), short passwords refused, unmounting stops
  the service and `start` refuses, remounting starts it (`WantedBy=` the mount), `mount-hook`;
  ShellCheck clean at warning level. The owner's server still runs the old script.
- **Docs:** `contrib/rookery/README.md`; DAEMON.md and the wiki's systemd section (5 languages) warn
  against starting the AppImage itself from a unit. The login findings are in BACKLOG "Web UI login
  outside the Web UI". Older entries moved to `docs/archive/CHANGELOG-2026-12-09-v1.3.0-v1.3.3-2026-12-11_100945_1796980185.md`.

## 2026-12-11_094222_1796978542: 1.3.8, the Add Torrent window resizes by its border on Windows (issue #23)

- **Reported:** the resize cursor shows on the Add Torrent window's edges, but a drag changes nothing.
- **Cause:** the dialog is made from a fixed-frame template (`DS_MODALFRAME`) and got `WS_THICKFRAME` by
  `SetWindowLongPtr` after creation. The hit test follows the style (so the cursor shows), but the
  system menu was built at creation without a Size item, and Windows starts no sizing from the border
  without it (`WM_NCLBUTTONDOWN` arrived, no `WM_SYSCOMMAND`). The notices window had the same code.
- **Fix:** `Template::sizable` builds both with the sizing border and maximize box from the start
  (no `DS_MODALFRAME`).
- **Checked:** new ignored test `a_dragged_border_resizes_the_window` drives the real mouse (failed
  before, passes after; run it by hand, it takes the mouse) on the Windows VM; its 221 Win32 tests pass.
  Mac and GTK, run in their VMs (tahoe-base, UbuntuARM under Xvfb): the snapshot lists (`windows.txt`) now
  mark a window that cannot be resized as `fixed-size`; "Add New Torrent" has no mark on either (the Mac
  binary built on the Studio). The Web UI's dialog has no frame to drag. Only Win32 was affected.

## 2026-12-11_090015_1796976015: 1.3.7, column menu and order on every detail table (issue #24)

- **Asked (issue #24, Windows):** show or hide the Details Pane's columns from a right-click on the
  header (as uTorrent) and reorder them by dragging.
- **Built:** `frontend::detail::columns` (hidden masks, `ui.cols_hidden.<tab>`, `ui.cols_order.<tab>`,
  `Detail::set_column_shown`, `column_order_pref_of`) is the shared model: a column keeps its model
  index whatever is shown, the first column stays, a sort by a hidden column is dropped, and the Peers
  Port / Peer dl. and Files piece-bars switches are the same columns (their own prefs). Win32 rebuilds
  each list from `Detail::shown_columns` (`rebuild_detail_columns`, replacing the Peers-only mapping),
  GTK hides with `set_visible`, the Mac with `isHidden`, the Web UI keeps `pa.colsHidden.*` and
  `pa.colsOrder.*` (old `pa.filesOrder` still read). Trackers, Peers and Pieces now drag too.
- **Checked:** Win32 802 tests on the Windows VM (new `the_detail_tables_hide_and_reorder_their_columns`);
  GTK 42 on UbuntuARM under Xvfb with menus screenshotted; frontend, nox and Mac 871 here, the Mac's
  headers rendered offscreen with seeded prefs; Web UI driven in the browser (dark, light, phone).
  fmt and clippy clean.
- **Follow-up:** `Core::set_column_shown` now keeps the hidden lists for the Mac (it had its own bookkeeping),
  and the model ignores switch columns in `ui.cols_hidden.*`, so GTK's Port toggle cannot be overridden by
  an edited file. Mac, frontend 621 and GTK 42 re-run.

## 2026-12-11_012139_1796948499: 1.3.6, colours and cut-off text on every GUI (D100)

- **Asked (the owner, after issue #21):** "So colors and text overflow are all fixed on all
  platforms, right?" They were not; four pieces followed
  ([work file](docs/work/done/colours-and-overflow.md)).
- **Colours (D100):** the Mac's General bars, Pieces map, block bars and Speed graph now take
  `DrawPalette`'s colours as Win32 and GTK do (they were system colours). New tests hold text
  tokens at 4.5:1 and drawn graphics at 3:1, in the palette and in `style.css` and every Web UI
  theme. They caught: the palette's light green bar (2.6:1 on white) and orange requested blocks
  (2.2:1); the Web UI's light bars and blocks (orange blocks 1.8:1); the muted text of
  postal-rook and both Solarized themes (down to 2.2:1), the Solarized themes' error and accent
  text, and bar colours in high-contrast, postal-rook and the Solarized themes. Each now differs
  in lightness only. Win32's dark system colours already passed (lowest 4.9:1).
- **Win32 General tab scrolls** where the detail pane is lower than its content
  (`details::general_height`; a test paints into a memory DC and checks the two agree at 96 and
  192 DPI). Seen on the Windows VM with a 150 px pane. GTK and the Mac already scrolled.
- **Cut-off text audits in all 35 languages:** Win32 (`capture.ps1 -Audit`, now run by
  `tools/win32-shots/audit-all.ps1`) found nothing of ours. A new aid in GTK's and the Mac's
  `snapshots.rs` (an `audit` file in `ROOKPARCEL_SNAPSHOTS` tours every window and writes
  `cut.txt`; `tools/gui-audit/`) found 17 Mac list headers narrower than their translations and
  14 GTK texts. Fixes: Mac columns open at least as wide as their title; GTK's search boxes
  widen to their placeholder (up to 360 px), General captions wrap instead of ending in "…", the
  sidebar starts at 200 px, the Add dialog's Priority column at 100 px, and the Properties page
  scrolls on a low screen (Arabic and Persian made it 836 px on an 800 px screen).
- **Checked:** after the fixes, the Mac re-audit in all 35 languages found nothing and GTK's in
  the 16 affected languages only three left as they are (BACKLOG "Colours and cut-off text");
  Win32 220 tests on the Windows VM, GTK 41 on UbuntuARM, frontend, nox and mac here; fmt and
  clippy (also the Win32 cross-target) clean.

## 2026-12-10_224140_1796938900: 1.3.6, the Done bar's colours by state and the General tab's Comment (issue #21)

- **Asked (issue #21, and Nemo-qB on it):** a Comment line in the General tab, as µTorrent has;
  the Done column's bar coloured by state, and seeding apart from finished ("when you start the
  seeding it stays the same color green"). The owner: look over the colours on every OS.
- **Done bar (D99):** `status::done_bar` gives six states from `status_class`'s branches:
  downloading blue, seeding teal, finished green (complete and not uploading, however it
  stopped), stopped grey (incomplete and not downloading), checking or moving amber, error red.
  Their colours are in `palette::DrawPalette` (light and dark) and every GUI takes them from
  there: Win32 and GTK knew only blue and green or the theme's accent, the Mac only
  `systemBlue`/`systemGreen` with `labelColor` text (about 1.6:1 over green in the dark
  appearance). GTK styles its bars with a CSS provider swapped when the theme flips. The Web UI
  gets a `bar` field per row (`b-*` classes) and a `--bar-up` token in every theme.
- **Colours looked over:** a test now checks the bar text at 3:1 or better over every fill in
  the palette and in every Web UI theme. It caught five that failed: the checking amber with
  white text in the default dark set, `dark`, `midnight` and `slate` (2.0-2.4:1, now darker),
  solarized-dark's green and amber (2.97, 2.98) and solarized-light's red (2.8).
- **Comment:** `Detail::comment` reads the `.torrent`'s comment from the engine once per
  selection (again while a magnet has no metadata), on one line; Win32, GTK and the Mac show it
  under Hash when there is one (the Web UI already did). A GUI in remote mode shows none:
  `TorrentHandle::metadata` does not cross the network.
- **Checked:** frontend, nox and mac tests here; GTK with frontend 617 on UbuntuARM; Win32 219 on
  the Windows 11 ARM64 VM. Pictures: Win32 light and dark, the Mac light and dark (tahoe VM),
  GTK under Xvfb (the bars); the Comment line on Win32. Not seen: GTK's and the Mac's Comment
  line in a window (no torrent with a comment selected there).

## 2026-12-10_221328_1796937208: 1.3.5, General tab label gaps (issue #25)

- **Problem (issue #25, Dutch, Win32):** in the General tab's Transfer section "Downloadsnelheid:"
  touched its value ("0.0 kB/s"). Every label column was a fixed 105 px (the bars 110 px), and a
  bold translation that long fills it.
- **Fix (`crates/win32/src/details.rs`):** each label column (the bars, the Transfer section's
  three, the General section's two) is now as wide as its widest bold label plus 8 px, at least
  the old width, so English is unchanged. Status, Hash and the trackers' address line up with
  the column above unless their own label is longer. GTK and the Mac use grids sized to their
  content and had no such problem.
- **Checked:** before/after captures in Dutch on the Windows 11 ARM64 VM
  (`tools/win32-shots/capture.ps1 -Language nl`); Win32 tests 219 passed there; clippy x64.

## 2026-12-10_215715_1796936235: 1.3.4, speed limits from the status bar

- **Why (the owner):** the global limits were only in Preferences > Bandwidth; the status bar's
  speeds are where one looks when the line is busy. Now a click (left or right) on its download
  or upload part opens a menu: the scheduler's note while it limits, Unlimited and the presets
  (the per-torrent menu's `actions::LIMITS`, the configured one checked; a limit that is no
  preset comes first, checked), Custom... (Preferences > Bandwidth). The tray (Win32, GTK) and
  the Mac's Dock and status item menus get Set Download Limit / Set Upload Limit with the same
  items; the Web UI's status bar does the same through its Preferences request.
- **Shared model:** `frontend::limits` (menu, the limit in force, the setter); a pick goes
  through each GUI's Preferences path (`apply_options`, so the scheduler and a remote window's
  server take it as from Preferences) but does not confirm the settings guard (D70). Greyed
  while the scheduler limits: a checked choice would not take effect until its hours end.
- **The bar** shows the limit in force: "D: 1.2 MB/s (limit 500 kB/s) T: 3.4 GB" (new strings
  `BarDownCap`, `BarUpCap`, tooltips `BarDownTip`/`BarUpTip`, `MenuLimitCustom`, in all 34
  translations); Keep ping low's automatic cap still wins while it holds a direction. The Web
  UI's "[500 kB/s]" became the same text.
- **Checked:** the Mac app in the tahoe VM (`tools/mac-vm/limit-menu.applescript`: the menu
  above the bar, a pick stored as `lt.download_rate_limit=512000`, the greyed scheduler case);
  GTK on UbuntuARM under Xvfb (menu, Custom..., the tray's dbusmenu submenus through `gdbus`,
  scheduler greying); Win32 on the Windows 11 ARM64 VM (menu from real clicks, tooltip, tray
  submenus, Custom...; 219 tests, clippy ARM64 and x64); the Web UI in the browser pane. Tests:
  frontend, nox and mac 857, GTK with frontend 612 (VM).
