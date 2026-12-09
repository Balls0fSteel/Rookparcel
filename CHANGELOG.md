# Changelog

Recent completed changes, issues and decisions. Timestamps: `YYYY-MM-DD_HHMMSS_<unix epoch>` (Europe/Budapest).

Earlier history: [archive index](docs/archive/README.md), including all 148 original entries from 2026-10-15 through 2026-10-23. Open archived entries only for a specific historical question. Current work: [PLAN.md](PLAN.md).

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
