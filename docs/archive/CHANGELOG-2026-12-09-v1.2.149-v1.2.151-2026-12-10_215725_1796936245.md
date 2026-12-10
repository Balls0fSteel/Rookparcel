# Changelog archive: 1.2.149-1.2.151

Moved verbatim from the root CHANGELOG.md on 2026-12-10_215725_1796936245. Paths are relative to the repository root.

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
