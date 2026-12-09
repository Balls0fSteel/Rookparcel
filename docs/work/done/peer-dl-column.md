# Peer dl. column (issue #17, D96)

Started 2026-12-09_165754_1796831874.

## Goal

Issue #17 (Nemo-qB): "add something like this that shows the estimated speed from the peers in
the peerlist", µTorrent's **Peer dl.** column; "If its cpu intensive then its not needed". The
owner (issue comment): "I will just put it optional in the view like the others".

## Done means

- The engine estimates each peer's own download rate and hands it out in `PeerInfo`
  (`remote_dl_rate`), at no cost worth measuring (O(1) per HAVE, a few dozen bytes per peer).
- The Peers tab has a **Peer dl.** column, sortable, with a **Show Peer Download Speed** toggle
  in the tab's right-click menu and View ▾, on Win32, GTK, the Mac and the Web UI, kept as
  `ui.peers_dl` (the Web UI: `pa.peersDl`). On by default, like the Port column.
- Strings in all 34 tables; help text; docs (DECISIONS D96, WEBUI.md, wiki, PLAN, CHANGELOG).
- Tests for the estimate, the column, the toggle and its kept setting; every crate builds.

## Decisions

- **Estimate:** libtorrent 2.0 dropped `remote_dl_rate` (always 0), so ours is our own, after
  libtorrent 1.x's idea: the bytes of the pieces a peer announces with HAVE. Kept per peer:
  the newest 32 HAVEs of the last 60 s (time, piece size). Rate = the bytes of every HAVE but
  the first in the window over the time from the first to now: 0 with fewer than two, falling
  off once HAVEs stop, no spikes from big pieces. HAVEs in the first 5 s of a connection are
  not counted (a lazy bitfield sends the pieces it left out as HAVEs right away), nor redundant
  ones, nor anything before the metadata. Seeds and web seeds show nothing.
- **Column:** µTorrent's name and place: "Peer dl.", after Uploaded; last by index (10), so
  saved sorts still name the same columns.
- **Win32:** with two optional columns the list's subitems no longer equal the column indexes;
  the list builds `detail::peer_columns(port, dl)` and maps subitem to index through it.
- **Remote protocol 25:** `PeerInfo::remote_dl_rate` is a new positional field.

## Checklist

- [x] core: `HaveRate`, Peer field, HAVE hook, `PeerInfo::remote_dl_rate`, wire, protocol 25,
      mock, tests
- [x] frontend: column, toggle, sort, cell, key, app core command, tests
- [x] strings: en + 33 tables, help_en
- [x] Win32, GTK, Mac, Web UI (+ native.rs)
- [x] docs, version 1.2.150, CHANGELOG, PLAN
- [x] build all crates; nextest; Win32 on a Windows server; GTK builds on Linux

## Findings

- The Mac checks the Windows code (`cargo check/clippy --target x86_64-pc-windows-msvc`) but
  not GTK: the GTK crate builds to nothing on macOS (no pkg-config here), so GTK needs Linux.
- Real swarm (Ubuntu 26.10 desktop, 2026-12-09, nox at 400 kB/s down, 50 up, Web UI): 83
  peers, 79 seeds; after about 8 minutes the four leechers that had sent HAVEs read
  8.9-14.5 kB/s (256 KiB pieces: two or three a minute), the others empty. The column, the
  sort (fastest first on the second click, as the Web UI's other columns start ascending),
  Port off with Peer dl. on (the cells follow their columns), both off and both on again,
  kept in localStorage.
- Linux and Windows servers (2026-12-09): all green after three tests learnt the new column
  (GTK's menu count, Win32's sort-arrow strings, Win32's width on coming back: a column shown
  again starts at its own width, as the Port column does). The GTK window under Xvfb shows
  Peer dl. last, empty for seeds and peers at 0 %.

## Left

BACKLOG "Peer dl. column": answer issue #17 after the release, the machine translations, the
Win32 and Mac windows on a real screen, a swarm with fast leechers.
