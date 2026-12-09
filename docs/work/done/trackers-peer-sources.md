# DHT, Local Peer Discovery and Peer Exchange rows in the Trackers tab (issue #16)

## Goal

Issue #16 (2026-12-09, no owner comment yet): "Trackers tab; More info regarding DHT and such
... have more insight in what is working and if its working what the status from that is. Like
available peers and such. Screenshot is from uTorrent. For private torrents these can be seen
disabled by default." The user, 2026-12-09: "Yes, build #16".

The screenshot (µTorrent 3): three rows above the trackers, `[DHT]`, `[Local Peer Discovery]`,
`[Peer Exchange]`; Status "waiting for announce..." or "working"; Update In empty; Seeds and
Peers counts; Downloaded 0.

## Done means

- The engine reports, with the trackers, each source's state for the torrent and the peers it
  gave us (seeds, others); remote protocol 26.
- Win32, GTK, the Mac and the Web UI show the three rows on top of the Trackers tab, whatever
  the sort; the rows sort and keep their selection as before.
- Strings in en + 33 tables; wiki (5 languages), WEBUI.md if it lists the rows, D97.
- Tests in core, frontend and each GUI; Linux and Windows servers; a real swarm.

## Decisions

- **Rows, not a toggle:** µTorrent shows them always; no owner comment asked for a switch.
- **On top, fixed:** as µTorrent; a sort orders only the trackers below them.
- **States:** blank while the torrent is stopped or queued; "Waiting for announce..." until the
  DHT or LSD announced it since it started; "Working"; "Not working" for LSD with no socket or
  listen port; "Disabled" (the setting off, or the torrent's own flag); "Disabled for private
  torrents". PeX has no announce: Working while the torrent runs.
- **Counts:** the peers in the torrent's peer list that this source gave us; Seeds those we
  know to be seeds, Peers the rest. Saved (stopped) lists know only their resume-data source:
  0. Update In and Downloaded empty, as µTorrent.
- **Announced:** first two bools in `Torrent`; they grew it to 712 bytes, past D21's 704 test.
  Now a set per service (`engine::Announced`): an id goes in with its announce, out when the
  torrent is prioritized again (each start), and ids no longer live are dropped once the set
  is twice the running torrents (ids carry a generation, so a reused slot never inherits one).
- **Private:** `Torrent::known_private` reads the kept flag too: a stopped torrent restored
  from the store may have no metadata loaded (the Web UI test of a restored private torrent).
- **The qBittorrent API** already had `** [DHT] **` rows, on/off from the settings: they now
  take the engine's states (0 off, 1 idle, 2 working, 3 waiting, 4 not working) and counts.

## Checklist

- [x] core: `PeerSourceEntry`, states, counts, `Alert::TrackerList::sources`, wire, protocol
      26, mock, tests
- [x] frontend: rows on top, cell, icon, keys, strings, tests
- [x] Win32, GTK, Mac, Web UI (native.rs, app.js)
- [x] strings in 34 tables; docs; version 1.2.151; CHANGELOG, PLAN, BACKLOG
- [x] Mac, Linux, Windows tests; real swarm

## Findings

- Mac (2026-12-09): workspace 2113 tests, clippy for the Mac and for Windows.
- Linux (cpx62, hel1; cx and cpx41/51 had no room): clippy, nextest 2147, doc tests. The GTK
  window under Xvfb with the Ubuntu 26.10 swarm after about 2 minutes: `[DHT]` Working 107
  seeds 433 peers, `[Local Peer Discovery]` Working 0 0, `[Peer Exchange]` Working 128 12,
  then the two Ubuntu trackers; Update In and Downloaded empty on the three.
- Windows (cx23, nbg1; no cx type had room, and a cpx62 never answered SSH from the
  snapshot): Win32 217 passed in the desktop session (the tracker test with the three rows and
  their icons), clippy clean; the workspace's other tests passed but six disk, network-rule
  and swarm tests that timed out under the two cores' load, each passing run alone.
- Benchmark (CCX23, 1.2.149 against 1.2.151, docs/BENCHMARKS.md "Engine, 2026-12-09"): no
  slowdown in loopback transfers, the 100,000-torrent restore, idle CPU or the heap per
  torrent; the per-request counting is 5.7 µs on a full 3,000-peer list.

## Left

BACKLOG "Trackers tab peer sources": answer issue #16 after the release, the machine
translations, the Win32 and Mac tabs on a real screen.
