# Changelog archive: 1.2.116-1.2.120

Moved verbatim from the root changelog on 2026-12-04_182143_1796404903.

## 2026-12-04_123733_1796384253: 1.2.120, follow-up checks of the backlog pass

- **Update box after the UI lock (Win32, GTK):** a newer version found while locked (the window
  hidden, so the box was held) is asked about at unlock when the main window comes back; it
  stayed held before, though recorded as seen.
- **Win32 test fixture:** its stand-in IP filter hook answers a blank address as
  `IpFilterList::status_for` does (`IpFilterStatusNoUrl`); the real hook already went through it.
- **Checked:** the stale-key rule of 1.2.118 against the engine (`restore` posts no
  `TorrentAdded`, the remote wire replays none); the Mac crate cross-linted on main; the Web UI's
  new status lines run in the built-in browser against a mock nox (IP filter: asks for an
  address, then "not downloaded yet", empty with the box off; Trackers: the same; peer
  countries empty while off), no script errors.
- Win32 202 tests, clippy `-D warnings`, GTK cross-linted.

## 2026-12-04_123112_1796383872: 1.2.119, five new fuzz targets; v2 and hybrid check-continue test

- **Fuzz:** `ip_filter_list` (the fetched list's parser, gzip included), `patterns` (the `*`/`?`
  matcher against a plain reference, `exclude::to_stored` and `mask`), `tags` (normalising,
  lists, `cmp` a total order), `import` (qBittorrent and µTorrent records read from a scratch
  folder, then `prepare`) and `hash_picker` (merkle tree and picker: no reply may put a wrong
  node in the tree). In CI's matrix; each ran 60 s locally without a crash. `import` skips a
  µTorrent record with a path separator, so the input cannot make it read `/dev/zero`.
- **Found by `hash_picker`, not reachable today:** `verify_block_hashes` (no engine caller)
  leads to block-hash requests whose proof `validate_hash_request` rejects when it reaches the
  root. In BACKLOG; to fix when it is wired up.
- **D83:** `a_stopped_check_continues_for_v2_and_hybrid_torrents` (through `PieceHasher`'s SHA-256
  path and file padding). `core::fuzzing` re-exports the hash picker's types.
- Merged from a helper's worktree and reviewed. Core disk tests, clippy (the fuzz crate too),
  a 30 s `import` run after the separator rule; `fuzz/Cargo.lock` follows the version again.

## 2026-12-04_121820_1796383100: 1.2.118, engine and nox fixes: listen port, v2 paths, keep ping low, search pool, excluded files kept

- **Listen port:** with port 0, a kept listener that gains its UDP socket and is refused it now
  moves every socket to a new port, as a full reopen does since 1.2.101.
- **Security (1.1.32 review):** a v2 file tree's directory paths are capped at 16× the info
  section (at least 1 MiB), refused as too large; keep ping low's uTP signal needs busy peers on
  three hosts (an IPv4 address or an IPv6 /64), so one host's sockets cannot hold the caps at
  their floors (the loopback tests and the bloated-line lab use several addresses now); search
  fetches run on a shared pool of 32 threads, and a replaced or stopped search's queued fetches
  are never made.
- **Excluded file names:** a magnet added without the Add window keeps its patterns over a
  restart (`torrent.<key>.exclude`), in Win32, GTK, the Mac and nox (not hosted). A key left by a
  torrent removed while the program was closed is dropped when that magnet is added again, so it
  never overrides the Add window's choices.
- **nox:** a second search, RSS or Add-dialog add of a torrent before the first is listed gets
  409 (the shim and `/pa/add` keep their 200). **Logger:** a failed rename's paths use one
  separator on Windows.
- Merged from a helper's worktree and reviewed; the stale-key rule and the Win32 wiring added
  here. Core, frontend, nox and Win32 suites, clippy `-D warnings`, GTK cross-linted. Not run:
  the bloated-line lab (Linux netns), a real restart with a waiting magnet.

## 2026-12-04_121401_1796382841: 1.2.117, Web UI and list fixes: conditional IP filter fetch, status lines, GeoIP

- **IP filter list:** fetched with `If-None-Match` / `If-Modified-Since` (the kept copy's
  validators in its info file, never for a trial). A 304 keeps the copy and counts as fetched;
  a copy that no longer reads as a list is fetched whole (`an_unchanged_list_is_not_downloaded_again`).
- **Status lines:** the IP filter line asks for an address while its box is ticked and the
  address is blank (`IpFilterStatusNoUrl`, every GUI). The Web UI's tracker and IP filter lines
  and the Mac's tracker line follow the page's box and address, as Win32's and GTK's do.
- **GeoIP:** the kept copy's load at start is logged (`LogGeoipKept`); `GeoIp::status()` gives
  the list in use or the last error, shown in the Web UI under Resolve Countries (the desktop
  GUIs do not show it yet).
- **Web UI:** exporting more than 50 torrents says how many went (`ExportTooMany`). nox: a
  hand-edited `trackers.list` not in its tidy form no longer counts as a change at every commit.
- **Win32:** the General tab's "Your address as trackers see it" line repaints when the address
  changes.
- Merged from a helper's worktree and reviewed. 4 new strings, machine-made in 34 tables.
  Frontend 490 tests, nox (webui 71), Win32 202, clippy `-D warnings` (the Mac crate
  cross-linted by the helper). No browser or Mac run.

## 2026-12-04_120254_1796382174: 1.2.116, the update box waits for the window; the network part's own tooltip

- **Update box held (Win32, GTK):** an automatic check that finds a new version while the
  window is in the tray or minimized (a `--minimized` start) no longer pops its box over the
  desktop; the box is asked when the window is shown. The status-bar notice shows at once and
  the version counts as seen, so a user who never opens the window keeps only the notice.
- **Network part tooltip (Win32, D54):** the status bar's network part has its own tooltip
  control (`help::part_tip`), moved only when the part or its text changes; the native part
  tip showed only when the text was cut off. Unit-tested, not hovered live.
- Win32 202 tests, clippy `-D warnings` (GTK cross-linted for Linux).
