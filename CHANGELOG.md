# Changelog

Recent completed changes, issues and decisions. Timestamps: `YYYY-MM-DD_HHMMSS_<unix epoch>` (Europe/Budapest).

Earlier history: [archive index](docs/archive/README.md), including all 148 original entries from 2026-10-15 through 2026-10-23. Open archived entries only for a specific historical question. Current work: [PLAN.md](PLAN.md).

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
  Mac: the Add window is made `Resizable` (`dialogs::window`); GTK: default resizable window, no
  `set_resizable(false)`; the Web UI's dialog has no frame to drag. Only Win32 was affected.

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

## 2026-12-10_141639_1796908599: Site: the Download page starts with the visitor's download

- **Why (the owner):** a Mac visitor had to scroll past Windows and Linux to the disk image.
  Now a chooser at the top (`site/js/download.js`, built by `pick_block` in `site/build.py`)
  picks the visitor's system, shows one button with its main file (the installer, the dmg, the
  AppImage) and hides the other systems' sections; "Show all" brings them back. `#windows`,
  `#linux`, `#macos` or a link into one section picks that system. Without JavaScript the page
  is as before; nothing is stored or sent.
- **Linux:** the AppImage for the visitor's processor (ARM only when the user agent or
  Chromium's client hints say so, and only for a Linux visitor: a Mac's Chromium also says
  "arm"). Checked in the browser pane in English, French and Hungarian, at phone width.

## 2026-12-10_092954_1796891394: 1.3.3 released

- **Published** v1.3.3 (tag on `825e2912`, CI green on all three workflows): the draft's 15
  files matched SHA256SUMS and 1.3.0's set of files. The site's news went out after it
  (`217d0ea8`), Pages wrote `stable=1.3.3` to update.txt, and the wiki got the 20 changed pages
  (each wiki copy equal to 1.3.0's first, so nothing written there was lost).
- **Lesson:** a Windows-only test (`the_tags_column`) took Tags for the last column; clippy
  for the Windows target from the Mac does not run tests, so a change to `Column::ALL` needs
  the Win32 tests on Windows (or CI) before the tag.

## 2026-12-10_090000_1796889600: 1.3.3, the Seeding Time column at 120 px; the release is 1.3.3

- **Checked before the release (the owner asked):** the column in every GUI with a seeding
  torrent. Win32 (Windows Server 2025, cx33, the desktop session), GTK (Ubuntu 24.04 under Xvfb,
  cx53) and the Mac app (the Mini's macOS 26.6 VM) all show its time, and it carries on across
  restarts (GTK: 1m 9s after three runs). GTK's bold header cut the title at 100 px ("Seeding
  Tim"), so it starts at 120, as Tags does.
- **The release:** 1.3.2 (pushed, never tagged) becomes 1.3.3 under D37: the notes are
  docs/releases/1.3.3.md.

## 2026-12-10_083813_1796888293: 1.3.2, a Seeding Time column in the torrent list (issue #20); the release is 1.3.2

- **Asked:** juanpide: a Seeding Time column, for private trackers' hit-and-run rules.
- **Built:** `Column::SeedingTime`, the 26th list column (key `seedtime`, Web UI `seeding_time`),
  after Tags: off by default, 100 px, right-aligned, `fmt::duration` of the engine's
  `seeding_duration` (empty for a torrent that never seeded), sorted longest first on the
  first click. Every GUI, the Web UI and the saved layouts take it from `Column::ALL`; the
  value was already on the remote wire, so the protocol stays 26. Titles in all 34 tables,
  machine-made from each table's own words for seeding; the wiki's column table (five
  languages).
- **The owner:** one release with issue #19's fix, so 1.3.1 (pushed, never tagged) becomes
  1.3.2: the notes are docs/releases/1.3.2.md.
- **Validation:** Mac: workspace nextest 2117 (two tests that counted 25 columns now follow the
  list), clippy; the Web UI with nox's mock library in the in-app browser: the column turned on
  from the header menu, 27s for seeds, empty while downloading; 80 px cut its title, hence 100.

## 2026-12-10_082844_1796887724: 1.3.1, the release: DHT on Windows (issue #19)

- **Release text:** docs/releases/1.3.1.md, the Flatpak metainfo, the version lines of the
  README and the wiki; docs/SECURITY-REVIEW.md "Release 1.3.1". No wire change, so
  `PEER_ID_PREFIX` stays; no settings change. The `release/1.2` line (macOS 11-15) does not
  need it: macOS reports no such errors.

## 2026-12-10_000427_1796857467: 1.3.1, the DHT node count no longer falls to zero on Windows (issue #19)

- **Reported:** steelunicorn: DHT nodes above zero at start, zero 5-10 minutes later (a system
  proxy, no VPN adapter). Nemo-qB could not reproduce it.
- **Cause:** Windows reports ICMP errors for earlier datagrams as receive errors on the UDP
  socket: port unreachable as `WSAECONNRESET` (handled), TTL expired in transit as
  `WSAENETRESET` (10052, `ErrorKind::Uncategorized`), which ended the listen socket's read
  loop. mio re-arms a socket on Windows only after a read returns `WouldBlock`, so the socket
  never reported readable again: DHT replies (and uTP) went unread, the nodes timed out, and
  the routing table emptied. Linux and macOS do not report such errors on unconnected sockets.
- **Fixed:** `net::udp_recv`: every UDP read loop (listen, UDP trackers, LSD, UPnP, NAT-PMP)
  reads past any error until `WouldBlock`, as libtorrent's `udp_socket::read`; after 64 errors
  in one wakeup it stops and the tick reads the socket again, so a lasting error cannot spin
  the engine. The tracker loop had no cap; the others stopped at the first unknown error.
- **Test:** `a_socket_read_past_an_icmp_error_still_reports_later_datagrams` sends with TTL 1
  and checks later datagrams still wake the poll (skipped where no ICMP error comes back).
- **Validation:** Windows Server 2025 (cx33): a standalone mio program reproduced it (with
  1.3.0's loop 0 of 3 later datagrams reported after error 10052, with the fix 3 of 3); the
  new test passed there on the real error. The default Windows firewall drops these ICMPs
  (no error with it on), which may be why most users never see it. End to end, firewall off,
  1.3.0's nox and the fix side by side on one magnet: in 13 minutes neither met the error by
  chance; then one ICMP time-exceeded sent (raw socket) for each one's port left 1.3.0 deaf
  (no answer to a DHT ping; its nodes 138, then down to 108 seven minutes later) while the
  fix answered and grew from 205 to 281. Windows core tests: 1072 + integration, all passed.
  Mac: core nextest 1259 passed, workspace clippy clean.

## 2026-12-09_233354_1796855634: no Mac App Store version

- **Looked at:** the apple repository's Mac App Store lane (three SwiftUI apps on TestFlight)
  covers signing and upload; the store build would need the App Sandbox (security-scoped
  bookmarks for every folder outside Downloads), no update check, no search helper, no Donate
  link, no Run Program. App Review 5.2.3 ("should not facilitate illegal file sharing") is the
  bar: no stand-alone BitTorrent client was found on the Mac App Store.
- **The owner:** "scratch the idea then, due to Apple guidelines". Findings in
  docs/work/done/mac-app-store.md.

## 2026-12-09_232952_1796855392: 1.3.0 and 1.2.153 published

- **1.3.0** (tag on `9ff5184a`): CI green after one re-run of the Windows test job (a swarm-test
  flake, BACKLOG "Validation"); the draft's 15 files against `SHA256SUMS`, the Mac app
  (minimum 26.0, SDK 26.5) and nox at 1.3.0; published as GitHub's latest.
- **1.2.153** (`release/1.2`, `c6a98efd`): the dmg alone (minimum 11.0, SDK 15.5, arm64 and
  x86_64, the held-line reader in it); published without the "latest" mark. Its notes are
  copied to main (`docs/releases/1.2.153.md`).
- Site news for 1.3.0; the wiki pushed (version texts, the 1.2 line on the install page).
