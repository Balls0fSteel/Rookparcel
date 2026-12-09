# Changelog

Recent completed changes, issues and decisions. Timestamps: `YYYY-MM-DD_HHMMSS_<unix epoch>` (Europe/Budapest).

Earlier history: [archive index](docs/archive/README.md), including all 148 original entries from 2026-10-15 through 2026-10-23. Open archived entries only for a specific historical question. Current work: [PLAN.md](PLAN.md).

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

## 2026-12-09_120244_1796814164: 1.2.149 (branch `claude/macos-liquid-glass-702414`), the Mac app in the system look (D95)

- **Researched** Apple's guidance (HIG, "Adopting Liquid Glass", WWDC25 310/219/356, WWDC26 289,
  the macOS 26 and 27 release notes) and audited `crates/cocoa`: findings, sources and the
  change list in [docs/work/macos-liquid-glass.md](docs/work/macos-liquid-glass.md).
- **The release linked the macOS 15 SDK** (`macos-15`, Xcode 16.4), so the published app got no
  Liquid Glass at all. The release and CI Mac jobs now run on `macos-26` (Xcode 26.6); the
  release stops if the SDK is older than 26. The deployment target stays macOS 11.
- **The main window:** full-size content (the sidebar is a full-height floating glass pane on 26,
  the list scrolls under the toolbar), a tracking separator so the buttons sit over the
  content, the system's search item (`NSSearchToolbarItem`; ⌘F opens it when it has folded into
  a button), system-height sidebar rows. **Preferences:** a full-height sidebar. Every API used
  is macOS 11 or older, so 11-15 get their own (Big Sur-style) layout.
- **`macos-look.yml`** (run by hand): pictures of the app on a chosen runner (`macos-15`,
  `macos-15-intel`, `macos-26`), built with the 26 SDK.
- **Validation:** NoMac (macOS 26.6.2, $0.20): before and after in light and dark, Preferences,
  ⌘F into the folded search. macOS 27.2 here in the background: it runs; the app's own snapshots
  cannot draw glass (blank sidebar, also on 26 where the screen shows it right). macOS 15
  (Sequoia, still supported by Apple) not run: no cloud Mac here offers it; `macos-look.yml`
  on `macos-15` once on GitHub. Open for the owner: the list's row height and the status bar's
  place.

## 2026-12-09_115319_1796813599: 1.2.148, the Port column checked; nextest; a Windows snapshot

- **Rebased:** the Port column was built on a main that lacked the released 1.2.146 and 1.2.147,
  so it ships as 1.2.148 (D94 stays; the 1.2.137-1.2.138 archive move was already on main).
- **Strings:** Gemini and Codex reviewed the two new strings in the 34 tables; hr
  („Priključak”) and sr („Порт“) fixed. Hebrew's פתחה against פורט is left to a native speaker
  (BACKLOG).
- **Seen:** Win32 at 100, 150 and 200 % in the light theme, column on and off (Hetzner Windows
  Server 2025; `LogPixels` and a restart, as the 1024x768 screen caps the live override at
  125 %); the Mac at 2x on a NoMac Mac: column, both toggles, sort, the ini, the Accessibility
  tree. The wiki's `tab-peers.png` retaken.
- **cargo nextest:** `.config/nextest.toml` runs the UPnP tests one at a time (their fake router
  answers on the network and `IGD_LOCK` only works inside one process). The workspace on the Mac
  in 56 s against 155 s for `cargo test`; Win32's 217 under nextest in the desktop session on a CX33 at
  100 % (at 200 % on the server's 1024x768 screen six window-size tests fail: windows larger
  than the screen).
- **Windows snapshot:** `tools/hetzner-windows/make-windows-image.ps1` turns a fresh cx23 server
  into the `winlab-image` snapshot (VS Build Tools, Rust, Git; no token left on it);
  `new-from-snapshot.ps1` starts any type from it, grows C: and arms the deadline. The launcher's
  known_hosts paths no longer carry a Windows backslash on macOS.

## 2026-12-09_094909_1796806149: 1.2.148, the Peers tab's Port column (issue #18, D94)

- **Issue #18** (Nemo-qB): each peer's port now has a column of its own after the IP column,
  on by default, sortable by number (web seeds last). **Show Port Column** in the Peers tab's
  menu and View ▾ turns it off and puts `address:port` back in the IP column (`ui.peers_port`;
  the Web UI keeps `pa.peersPort` per browser). Win32, GTK, the Mac and the Web UI; the two new
  strings machine-translated into the 34 other tables; wiki pages (en, fr, es, de, hu) and
  WEBUI.md updated.
- **Design:** the column is the last of `PEER_COLUMNS` by index (9) and shown second, so the
  kept `ui.peers_sort` needs no migration; turning the column off while sorted by it returns
  the engine's order and drops the kept sort. The Web UI's peer rows carry `a` (address with
  port) as their key.
- **Validation:** Mac: frontend 551, the Mac program 35, nox, clippy; the Mac window and the Web
  UI in a browser looked at with the column on, off and toggled. Linux (Hetzner CX33): workspace
  clippy and all 41 test suites; GTK under Xvfb with a real torrent (sort by port, off, kept
  over a restart). Windows (Hetzner CX33, Server 2025): workspace clippy, the workspace tests,
  Win32 217 in the logged-on desktop session (the lock and F1-tip tests need one; they fail over
  SSH). The Win32 header-click sort test was updated to the new columns.
- The rule for cloud test servers (shared vCPUs unless timing) went into the shared agent
  guidelines.

## 2026-12-06_103137_1796549497: 1.2.147, the release: a listen port with none set

- **Release text:** docs/releases/1.2.147.md, the Flatpak metainfo, the version lines of the
  README and the wiki; docs/SECURITY-REVIEW.md "Release 1.2.147".

## 2026-12-06_085025_1796543425: 1.2.147: a session with no listen port no longer gives up when both protocols' draws are refused

- **Problem:** CI's Windows test job failed on c20e44cf (5 listen tests) and before on 25 Nov
  (3) and 22 Nov (20 swarm tests): "failed to listen on 127.0.0.1:0 (Tcp)", os error 10013,
  then "giving up on binding listen sockets". The entry below wrongly called the earlier
  failures fixed. The runners reserve blocks of ports for TCP and for UDP. With no port
  configured, UDP refused the port TCP drew, so UDP drew the next, and TCP
  refused each of those: Windows draws ephemeral ports nearly in sequence per protocol, so
  all four tries stayed in the blocks. A user with port 0 and Hyper-V or WinNAT could meet it.
- **Fix (engine):** once TCP refuses a port, the tries draw random ports of the dynamic range
  (49152-65535) for both protocols, with up to 7 tries instead of 4. The failure alert names
  the port refused last, not `:0`, when no port is configured (a configured port is still
  named as configured: the status bar's "port in use" reads it).
- **Tests:** `random_ports_when_both_protocols_keep_drawing_ports_the_other_refuses` holds the
  ports after both protocols' next draws: it fails with the old tries (10048, the session
  gave up) and passes now. The older port-holding test moved to 127.0.0.3 (the new one uses
  127.0.0.4) so the ports it holds cannot refuse other tests' sessions on 127.0.0.1. Gate:
  fmt, workspace clippy, core/frontend/nox tests; the listen tests 5 runs in a row.

## 2026-12-06_082537_1796541937: CI: the web seed `.!ut` test no longer races on macOS

- **Problem:** `a_web_seed_download_with_ut_names` failed CI's macOS job on the 1.2.145 news
  commit and on 1a19fd11 ("the files carried .!ut while downloading"). The test server looked
  for `.!ut` files only as each request came in, and the leech pipelines its requests, so on a
  fast machine all of them could arrive before it had written anything. 1 of 15 runs failed on
  the real Mac.
- **Fix (test only):** from the second request on, until it has seen a `.!ut` file, the server
  waits up to 1 s for one to appear (every file shares a piece with the next, so none can
  finish while a later request is unanswered). Real Mac: 0 of 15 runs of the test and 0 of
  15 of the whole file failed; Windows 5 of 5 passed. The earlier CI failures were
  already fixed (the Add dialog's rescale test on a small screen in b9379bd8, a fmt slip). The
  "cancelled" Pages run at each release is GitHub replacing a waiting run with the site news
  push's run, which deploys the same state.

## 2026-12-05_232113_1796509273: 1.2.146, the release: the files of a suspicious torrent (D93)

- **Release text:** docs/releases/1.2.146.md, the Flatpak metainfo, the version lines of the
  README and the wiki; docs/SECURITY-REVIEW.md "Release 1.2.146" (the review's findings,
  fixed in the entry below).

## 2026-12-05_230629_1796508389: 1.2.146 review: a crafted torrent's names in the file list and the tooltips (D93)

- **Security review** of the file list and the Files tab marks (an independent reviewer, then
  checked here): no injection (plain text in all four GUIs and the Web UI; no TaskDialog links).
  Fixed, as display spoofing by a .torrent's names: a long name lost its end, so `film.mp4` and
  200 spaces then `.exe` read as a film (runs of spaces are one now, and a long name loses its
  middle, never its end, also in the reasons); U+2028/U+2029 (and the rest of the format
  characters) started a line of their own, so a flagged file could show an unmarked line or a
  forged "…and N more" (written out now, `[U+2028]`); a name could start with ⚠ and fake the
  mark (written out in the review and the tooltips; the Files tab's name cell still shows the
  real name). The tooltips show the name as the review does (`fake_hold::file_tip`). The list's
  paths are cut at 72 characters, not 160: on Windows (no scroll bar) 20 long paths made the
  review 832 px tall, its buttons under a laptop screen's edge; now 547 px. The Web UI
  sends each reason text once per refresh (`fake_why`), not per row: 100,000 flagged files no
  longer add their reasons 100,000 times.
- **GTK:** the expanded list was cut to two lines (an open window grows only to its contents'
  minimum, and a wrapped label in a scrolled window measures short): one line per file, cut in
  the middle when long (tooltip whole), at most 260 px, then it scrolls. Seen on the Xubuntu VM
  with a 31-file stress torrent (long names, a direction override, a newline, a ⚠ name): the
  list, the marks, the tooltip, Return (Keep on Hold) and Escape left it held. Also seen with it:
  Windows (hidden desktop), the Mac VM (`tools/mac-vm/fake-files.applescript`: both reviews'
  file boxes, Escape left them held, the Files tab's marks) and the Web UI (one reason text
  for both flagged files, the cut name in the tooltip; the engine had already made the
  newline in a name `_`). Gate: fmt, the fixture, frontend 552, nox, Win32 216, clippy for
  the workspace, GTK and the Mac.
