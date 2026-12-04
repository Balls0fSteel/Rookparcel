# Changelog

Recent completed changes, issues and decisions. Timestamps: `YYYY-MM-DD_HHMMSS_<unix epoch>` (Europe/Budapest).

Earlier history: [archive index](docs/archive/README.md), including all 148 original entries from 2026-10-15 through 2026-10-23. Open archived entries only for a specific historical question. Current work: [PLAN.md](PLAN.md).

## 2026-12-04_174906_1796402946: 1.2.129, one `&mut` dialog state at a time

- **Audit** (after the 1.2.127 review's Add Torrent finding): ten dialogs held a `&mut State`
  from `DWLP_USER` while a call re-entered their procedure and derived another (a message box's
  or menu's loop, `SetWindowPos`, `SetFocus`, a control's notification). Some nested calls
  changed state the outer code then read (Closing's list under its question, Search and RSS
  refreshing under boxes); Search Results' `DestroyWindow` freed its state under a live
  reference. The main window was already guarded (`with_app`).
- **Fix:** `dialogs::with_state` lends a window's state once at a time; a nested call gets
  `None`, and the window is redrawn once the state is free. Every dialog (Add, Preferences,
  Properties, Create, Closing, Setup Guide, Updater, Search Results and Sources, the helper's
  picker, RSS and its feed editor, the schedule grid) goes through it. Work that relied on a
  nested notification is now called directly (Add's and Preferences' filters, the tracker
  status after a reopen, RSS's picked folder); messages turned away under a box are kept and
  done afterwards (Preferences' DPI, screen and adapter messages; Search's fetched results,
  sources and starts; RSS changes); boxes open with the state free where that keeps the window
  live (Closing's question, Create's and Properties' errors). Search Results is closed after
  its state is returned, and freed later if it is destroyed while lent.
- **Left:** Search Results' list is blank where it repaints under an Add dialog opened from a
  result, until Add closes (BACKLOG).
- Win32 212 tests (5 new), clippy `-D warnings`; capture of 34 views, old against new: the same
  but for timing and folder names.

## 2026-12-04_170906_1796400546: 1.2.128, the 1.2.127 review's open items

- **Add Torrent's re-entrant state (soundness):** `SetWindowPos` and `layout` send
  `WM_GETMINMAXINFO` and `WM_SIZE` back into the dialog procedure, which derived a second
  `&mut State` while the resize code held one. The sizing fields (`base`, `rects`, `min`,
  `min_at_open`, `rescaling`, `cut`) are now `Cell`/`RefCell`; the resize path and those two
  messages use `&State`, and `layout` works on a copy of the rects. Behaviour unchanged.
- **Workflow tokens:** `fuzz.yml`, `ci.yml`, `freebsd.yml` and `macos-gate8.yml` run with
  `permissions: contents: read` (none of them writes back; the Docker job only loads its image).
- Win32 207 tests (both rescale tests among them), clippy `-D warnings`.

## 2026-12-04_162232_1796397752: 1.2.127 released; the release review's two Low findings fixed

- **Release 1.2.127** (1.2.103-1.2.126 unpublished): notes in
  [docs/releases/1.2.127.md](docs/releases/1.2.127.md).
- **Security review** ([SECURITY-REVIEW.md](docs/SECURITY-REVIEW.md#release-12127-since-v12102)):
  nothing critical, high or medium. Fixed: the v2 path budget now charges what the file storage
  really holds per directory (`2 * len + 64`, about half the earlier ceiling); the cursor depth
  for tooltips no longer slices past a smaller mask, which would have aborted the GUI. Open in
  the backlog: Add Torrent's re-entrant `&mut State` (soundness) and `fuzz.yml` permissions.
- Core metainfo 179 tests, Win32 207 tests, clippy `-D warnings`.

## 2026-12-04_160012_1796396412: 1.2.126, Preferences reopens on any screen; the setup guide laid out again after a rescale

- **Run (owner's PC):** Preferences (Advanced page), Search Sources, Add Torrent from URL,
  About, Donate and the setup guide dragged onto the 150 % display and back. Each returned to
  its exact size at 100 %.
- **Found:** Preferences dragged alone onto the 150 % display ran 73 px above the screen's top
  (1100x1153 on 1080 lines): it reopened at the fitting size only on its owner's monitor.
  **Fixed:** as Properties does, it reopens at the size that fits the screen it is on
  (`dialogs::reopen_points`), with the page and edits kept. Seen: 992x977 at 150 %, title bar on
  the screen, Advanced still shown; back at 100 %, 770x697 as at open.
- **Found:** the setup guide's texts kept the heights measured at open; at 150 % the first
  page's text wraps to three lines and lost the third. **Fixed:** the guide is laid out again
  after a rescale and kept on the screen. Unit-tested.
- **Not ours:** About is Windows' message box; dragged to 150 % it keeps a grey block of its
  old button strip (Windows' own painting). Connect to Remote was not tried (no dialog in the
  demo).
- Win32 207 tests, clippy `-D warnings`.

## 2026-12-04_155200_1796395920: 1.2.125, list columns scale by the dialog's units; RSS tried on a second monitor

- **Run (owner's PC):** the RSS window with two feeds, two filters and a mock feed's items
  (the demo's `rss.dat`), dragged onto the 150 % display and back, both tabs; Add RSS Feed opened
  there. Laid out and fitted cleanly both ways.
- **Found:** History's columns ran past their list at 150 %. 1.2.124 scaled columns by the DPI
  (1.5), but Windows scales a dialog's controls by its font (about 1.43 here). **Fixed:**
  `rescale_columns` scales by the dialog's units (`MapDialogRect`, which Windows updates by
  `WM_DPICHANGED`). Seen again: History and Search Results keep their 100 % proportions at 150 %,
  and are pixel-identical back at 100 %.
- Win32 206 tests, clippy `-D warnings`.

## 2026-12-04_154328_1796395408: 1.2.124, list columns follow a dialog's scale; Search Results tried on a second monitor

- **Run (owner's PC):** Search Results against a mock Torznab source (40 results), dragged onto
  the 150 % display and back. Its layout (from dialog units at each `WM_SIZE`) held both ways.
- **Found:** its list columns kept their 100 % pixel widths at 150 % (every column cut off, a
  third of the list empty). Windows rescales a per-monitor dialog's fonts but not list column
  widths. **Fixed for every dialog:** `dialogs::rescale_columns`, through
  `theme::dialog_message`, scales each list's columns from the DPI they were set at. Search
  Results also gets the shared rescale handling (kept on the screen, its smallest size again).
- **Found:** Add Torrent opened at its smallest size and dragged to 150 % stopped about 50 px
  short of its right edge. Windows scales a dialog by its font (about 1.43 here), and the
  smallest size at 150 % held the window wider than the controls were placed for. **Fixed:** the
  smallest size waits while Windows rescales, then the window grows to it and is laid out.
  Seen again: clean at 150 % (1126x1080) and back at 100 %.
- Win32 206 tests, clippy `-D warnings`.

## 2026-12-04_141325_1796390005: 1.2.123, Add Torrent laid out right after a scale change

- **Found (owner's PC, a generated 6-file `.torrent` opened in the `--demo`):** Add Torrent dragged
  onto the 150 % display jumbled its top half (the Name box above its label, Label's box a row
  up, the torrent's details over the check boxes); dragged back, it stayed 1126x990.
- **Cause:** Windows sizes the window and moves the controls between `WM_GETDPISCALEDSIZE` and
  `WM_DPICHANGED`; its `WM_SIZE` comes first, so `layout` put the anchored controls back from
  their rects at the old scale, and the smallest size (also from the old scale) held the window
  large on the way back. Traced live: 0x2E4, `WM_SIZE`, then 0x2E0.
- **Fixed:** at `WM_GETDPISCALEDSIZE` the smallest size scales (from the one at open, so no pixel
  drift) and `layout` waits; once rescaled it takes the controls' rects where Windows put them.
  Seen again: clean at 150 % and back at 100 % (1071x660), the smallest size 750x660 holds. A
  unit test drives the messages.
- Win32 205 tests, clippy `-D warnings`.

## 2026-12-04_140006_1796389206: 1.2.122, Properties reopens at the size that fits a rescaled screen

- **Properties (Win32):** moved onto a monitor where another font size fits (`fit_points` of the
  screen it is on), it closes and opens again there at that size with the fields as edited, as
  Preferences does on its owner's monitor; not while a message box of its is open. Seen on the
  owner's PC: dragged to the 150 % display it reopens at 697x980, title bar on the screen (was
  772x1156 cut off, then 1080 tall with the title bar above the top); dragged back, 541x699 as
  at open; a plain move does the same. Statistics fits at 150 % (415x725). `REOPEN`,
  `centre_of` and `centre_at` are shared in `dialogs`.
- **Test:** `the_pointer_s_depth_follows_the_scale` measures the arrow, not the live pointer; it
  failed with a text cursor under the user's mouse (5 px).
- Win32 204 tests, clippy `-D warnings`.

## 2026-12-04_125714_1796385434: 1.2.121, multi-monitor run on the owner's PC; dialogs kept on a rescaled screen

- **Run (owner's PC, two 1920x1080 displays, one set to 150 % for the test and set back):** a
  portable `--demo` copy, windows moved by `SetWindowPos` and by a framed drag
  (`WM_ENTERSIZEMOVE` .. `WM_EXITSIZEMOVE`). Main window 900x620 → 1350x930 on 150 % and back to
  exactly 900x620; Preferences opened on 150 % (992x977) dragged to 100 % (663x609) and back,
  and moved without a drag: laid out cleanly each time.
- **Found:** Properties dropped on the 150 % display ran off its bottom (772x1156 on a
  1080-line screen, OK and Cancel unreachable); Properties, Add Torrent and Create Torrent had
  no `WM_DPICHANGED` handling after open. **Fixed:** `dialogs::rescale_message` fits their
  texts again, shrinks a resizable one to the work area and keeps it on the screen; during a drag
  it waits for the drop. Seen again live: Properties ends at the screen's bottom (title bar above
  the top, Alt+Space still moves it), Create Torrent fits (772x1050). A unit test covers the
  immediate, dragged and unscaled-drag cases.
- Win32 tests, clippy `-D warnings`.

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
