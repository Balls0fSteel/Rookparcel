# Changelog

Recent completed changes, issues and decisions. Timestamps: `YYYY-MM-DD_HHMMSS_<unix epoch>` (Europe/Budapest).

Earlier history: [archive index](docs/archive/README.md), including all 148 original entries from 2026-10-15 through 2026-10-23. Open archived entries only for a specific historical question. Current work: [PLAN.md](PLAN.md).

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

## 2026-12-09_224755_1796852875: 1.3.0 instead of 1.2.152; kept lines for dropped platforms (D98)

- **The owner:** "come up with a way for dropping unsupported platforms ... we could still give
  them security release for example, until its totally end of life", then "Yes, make it 1.3.0".
  The release prepared as 1.2.152 (not tagged) is 1.3.0: dropping a platform bumps the minor
  version, and macOS 11-15 keep the 1.2 line for `Rookparcel.app` (1.2.153 from
  `release/1.2`, cut at `v1.2.147`).
- **Update check:** `update.txt`'s `stable-<program>-below-<floor>=` (`update::Manifest::parse_for`,
  `update::set_platform`; the Mac app reports `macos-app` and its macOS version). The site build
  writes the line from its `HELD` table once the main line is past it, and the home and download
  pages point macOS 11-15 to it (four translations). Copies older than 1.3.0 and 1.2.153 read
  only `stable=`.
- Docs: D98, WEBSITE.md's contract, RELEASING.md "Dropping a platform", the notes
  (docs/releases/1.3.0.md), the wiki's install page (five languages), the site news.
- **Validation:** frontend update tests (12, one new), site tests (43, two new), a strict site
  build against the real releases plus simulated 1.3.0 and 1.2.153 (`stable-macos-app-below-26=1.2.153`,
  the pages' links in every language).

## 2026-12-09_223645_1796852205: 1.2.152, the release: Port and Peer dl. columns, the Trackers tab's peer sources, the Mac in the system look

- **Release text:** docs/releases/1.2.152.md (1.2.148-1.2.152; macOS 15 and older keep 1.2.147,
  as D95 chose), the Flatpak metainfo, the version lines of the README and the wiki;
  docs/SECURITY-REVIEW.md "Release 1.2.152". The wiki's icon-pack pages no longer say 1.2.100
  is unpublished (in all five languages).

## 2026-12-09_211944_1796847584: 1.2.152, no trail of Tags buttons when the side panel is widened (issue #15)

- **Reported:** Nemo-qB, Windows: widening the side panel smeared copies of the Tags icon
  along the Tags row until Tags was expanded. The owner had seen the same with the Tree View
  box on the Files strip (fixed in 1.2.103).
- **Cause:** the + (New Tag) and a selected tag's delete button are drawn by us at the
  category list's right edge. A tree view keeps its pixels when it is resized and paints only
  the strip it uncovers, so each step of a drag drew the button further right and left the
  old one: no Rust quirk, the same as the strip's copied bits.
- **Fixed:** the list's subclass paints the buttons' column again, at the old edge and the new,
  whenever its width changes (the splitter, the window's edge, a DPI change). Narrowing had
  the opposite fault, no button until the next repaint; fixed by the same.
- **Test:** `the_tree_buttons_leave_no_trail_when_the_panel_is_resized` widens and narrows the
  real list and reads its update region: both buttons' old and new places are covered.
- **Validation:** Windows (cx43, the desktop session): Win32 218 passed with the new test,
  clippy clean; with the repaint taken out, the test failed with the old buttons unpainted.
  Mac: clippy for the Windows target.

## 2026-12-09_190901_1796839741: 1.2.151, DHT, LSD and PeX rows in the Trackers tab (issue #16, D97)

- **Asked:** Nemo-qB, µTorrent's `[DHT]`, `[Local Peer Discovery]` and `[Peer Exchange]` rows,
  "what is working ... Like available peers", disabled for private torrents.
- **Built:** the engine sends the three with the tracker list (`Alert::TrackerList::sources`,
  remote protocol 26): each one's state for the torrent (waiting for announce, working, not
  working, disabled, disabled for private torrents, empty while stopped) and the seeds and
  other peers it found that the peer list holds. Win32, GTK, the Mac and the Web UI show them
  on top of the Trackers tab whatever the sort; the qBittorrent API's `** [DHT] **` rows,
  which were on/off from the settings alone, now carry the same states and counts.
- **Size:** two "announced" bools grew `Torrent` past D21's 704 bytes; the DHT and LSD keep
  their own sets of announced torrents instead, pruned to the running ones.
- **Private, stopped:** a stopped torrent may have no metadata loaded; the rows read the private
  flag kept with it (`Torrent::known_private`), as the Web UI test of a restored private torrent
  showed.
- Strings in 34 tables (machine translations), wiki (5 languages), WEBUI.md, D97.
- **Validation:** Mac: workspace 2113 tests, clippy (Mac, and Windows from the Mac). Linux
  (cpx62): clippy, nextest 2147, doc tests; GTK under Xvfb on the Ubuntu 26.10 swarm: `[DHT]`
  Working with 107 seeds and 433 peers, LSD Working 0/0, PeX Working 128/12. Windows (cx23,
  the only type with room; a cpx62 never booted the snapshot, now in its README): Win32 217
  in the desktop session, clippy, the workspace; six disk and swarm tests timed out on the two
  cores and passed run alone.

## 2026-12-09_171330_1796832810: 1.2.150, the Peers tab's Peer dl. column (issue #17, D96)

- **Asked:** Nemo-qB, µTorrent's estimated download speed of each peer, "If its cpu intensive
  then its not needed"; the owner: optional in the view, as the Port column.
- **The estimate is ours:** libtorrent 2.0's `remote_dl_rate` is always 0. `HaveRate` keeps a
  peer's newest 32 HAVEs of the last minute (one deque push per new piece); the rate is their
  bytes but the first over the time since the first, at least 5 s, so whole pieces and batched
  HAVEs do not jump. HAVEs in a connection's first 5 s (a lazy bitfield) are not counted; seeds
  and web seeds show nothing. `PeerInfo::remote_dl_rate`, remote protocol 25.
- **The column:** "Peer dl.", index 10 and shown last, on by default; **Show Peer Download
  Speed** in the right-click menu and View ▾ on Win32, GTK, the Mac and the Web UI (`ui.peers_dl`,
  `pa.peersDl`); a sort by it goes when it goes. Win32's list now maps its column numbers to
  the model's (`model_col`, `list_col`), as the two optional columns can leave a gap; the Web UI
  takes its rows' cells in the order of the columns it shows. Two strings in the 34 tables
  (machine translations), help text, wiki (5 languages), WEBUI.md, D96.
- **Validation:** Mac: core and frontend (1825), nox (248), the Mac program (35), clippy.
  Linux (cx43): clippy, `cargo nextest run --workspace` 2143 passed after the GTK menu test
  learnt its third item, doc tests; the GTK Peers tab under Xvfb with a real swarm (Peer dl.
  last). Windows (cx33, snapshot): clippy, the workspace tests, Win32 217 passed in the desktop
  session after two tests learnt the 11th column (sort arrows; a column back at its own width).
  A real swarm (Ubuntu 26.10, nox at
  400 kB/s): the leechers that sent HAVEs read 9-15 kB/s, the rest and the seeds stay empty;
  the Web UI's column, sort and both switches in every combination in a browser.

## 2026-12-09_143450_1796823290: 1.2.149, the site says macOS 26 (D95)

- The home, Download and Install pages in all five languages, the dmg row's text in
  `site/build.py` and its i18n, and the dmg's `How to open Rookparcel.html` say macOS 26 Tahoe
  for `Rookparcel.app`. The install guide's and the dmg page's "macOS 11 to 14" way past
  Gatekeeper is gone (the guide's `#macos-15` path is now `#macos-26`). nox and the old GTK
  dmg keep their own floors. Site tests (41) and a `--strict` offline build pass.
- The dmg text is not tied to a release, so a site built before 1.2.149 ships would say 26
  for 1.2.147 too: publish with the release (PLAN).

## 2026-12-09_142358_1796822638: 1.2.149, the Mac app needs macOS 26 (D95 amended)

- **The owner:** "I mean, lets just do MacOS 26. even Intel Mac can do Mac 26.", replacing the
  morning's "support older OSX versions too". `MACOSX_DEPLOYMENT_TARGET=26.0` in `release.yml`,
  `macos-look.yml` and `macos-gate8.yml` (both now default to `macos-26`) and
  `tools/mac-vm/build.sh`; `macos_bundle.py` writes at least 26.0 into `LSMinimumSystemVersion`.
  Still one universal app (26 is the last macOS for Intel); nox keeps its own floor.
- **Why it mattered:** a build for macOS 11 crashed at launch on macOS 15.7.7: objc2 panics
  when `NSSplitViewItemAccessoryViewController` (macOS 26) is missing. The commit's own binaries
  name no such class; only the uncommitted status-bar prototype did (work file).
- README, the wiki (5 languages), RELEASING, MACOS_GUI (rule 5: a class above the floor needs
  `available!`), BACKLOG and PLAN say macOS 26; the site waits for the release (PLAN).
