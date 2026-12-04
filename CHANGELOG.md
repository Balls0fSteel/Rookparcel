# Changelog

Recent completed changes, issues and decisions. Timestamps: `YYYY-MM-DD_HHMMSS_<unix epoch>` (Europe/Budapest).

Earlier history: [archive index](docs/archive/README.md), including all 148 original entries from 2026-10-15 through 2026-10-23. Open archived entries only for a specific historical question. Current work: [PLAN.md](PLAN.md).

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

## 2026-12-04_115531_1796381731: 1.2.115, backlog pass: the tray, the Trackers page, menu help, an icon-pack Low

- **The owner asked** to work on the rest of the backlog. This first change set takes the items
  that need no owner decision and no other machine; three helpers work the engine, the Web UI and
  fuzzing in parallel (their own entries follow).
- **Preferences dropped on another scale:** a scale change while the dialog is dragged is now
  handled when it is dropped (reopened at the fitting size or fitted again). Before, only the
  rescale itself was skipped, and a dialog dropped on a 150 % monitor kept the oversize layout
  (`a_drop_after_a_rescale_fits_the_dialog_again`).
- **To the tray:** Statistics and Search Results go with the main window into the tray and come
  back with it (they stayed on the screen). Uses the UI lock's hide and restore; not seen live.
- **Trackers page:** Update Now on an address, then Cancel, no longer deletes the applied
  address's kept list: a list of another address is kept, never used, until the new address's
  list replaces it, as the block list does since 1.2.63. The new address is still fetched at
  once (the old list's date no longer counts for it). The Win32 status line follows the page's
  own box and address (`status_for`, as GTK's), live as they change. A long fetch error is cut
  at 160 characters on the line (the Logger has it whole), so it no longer grows over the help
  pane.
- **Status-bar help** for Tree View, Show Piece Bars and Resolve Countries (Win32 menus).
- **UI lock:** "Try again in 1 second." in the last second (`LockWaitOne`, 35 tables).
- **GTK:** the header menu's Name item is ticked and greyed, as Win32's.
- **Security (Low, 1.2.102 review):** an icon pack's size folder counts only when named as the
  plain number (`16`, not `016` or `+16`).
- Win32 202 tests, frontend 489, clippy `-D warnings` (GTK cross-linted for Linux).

## 2026-12-04_113733_1796380653: 1.2.114, Preferences reopens on a live DPI change; the Discoverability open list settled (Win32)

- **The owner asked** to fix Add Torrent's Size line and settle the other open items of BACKLOG "Discoverability". Other BACKLOG sections were not part of this pass.
- **Add Torrent:** the Size line is 244 dialog units wide, so it stops before Select All / None. The test `no_controls_overlap` checks the visible controls by their `WS_VISIBLE` style, since `IsWindowVisible` is false in a hidden dialog. It fails at the old width.
- **Preferences on a live scale change:** this supersedes 1.2.112's "reopening was ruled out". When the scale's fitting font size differs from the open one, the dialog records every unapplied value and ends with `REOPEN`, then opens again at the new size and puts them back. The values are edits (read-only ones skipped), check boxes and radios, combos, the schedule grid, the page and Advanced row, and the centre.
  - VM: 100 → 150 % reopened at 8 pt (992x977) on the Web UI page with all edits; Apply wrote them. 150 → 100 % reopened at 9 pt (770x697). At 125 % it does not reopen.
  - It keeps 1.2.112's placement instead while the dialog is dragged, while it is disabled (a message box or picker over it), or while it is on another monitor than the main window.
  - `SetDialogDpiChangeBehavior` stays unused.
  - Tests `edits_survive_opening_again_at_another_size`, `fitting_again_moves_nothing_that_fits`.
- **Refit after a rescale:** labels, notes and tooltips are fitted again after `WM_DPICHANGED`. "Address range:" is whole at 125 % (VM, 0 issues).
- **Tree tooltip:** comctl32 places tips by the cursor size cached at start, so after a live 100 → 150 % change a tag button's tip sat 18 px below the pointer and hid when the pointer reached it. `TTN_SHOW` now places it under the pointer's drawn depth (`help::place_below_pointer`, from the cursor's alpha or mask), clamped to the work area and flipped above it at the bottom edge. VM: 19 px at 100 %, 29 at 150 %, live or fresh; the tip stays.
- **Advanced value:** a value typed on Advanced and not applied was lost on visiting another page and coming back; it is now kept (`a_typed_advanced_value_stays_across_pages`). This was found on the VM and is unit-tested only.
- **Checked, nothing to fix:** in Edge, the Web UI header shows its native tooltip "Status / Click to sort, right-click to choose columns". The setup guide fits at 150 % (822x782; first page only).
- **Not testable:** dragging between monitors of different scale, and the drag skip itself (the VM has one display).
- Win32 201 tests, clippy `-D warnings`. The fixes made after the VM run (the read-only skip, the tip clamp, the Advanced value) are covered by unit tests only.

## 2026-12-04_110722_1796378842: 1.2.113, Properties, Add Torrent and Create Torrent fit the screen (Win32)

- **The owner asked** to fit the three dialogs 1.2.112 found too tall at 1080p 150 %. Before: Properties 772x1156 against a 1008 px work area, its OK / Cancel off-screen; Add Torrent 1072x1090 and Create Torrent 772x1050, their buttons behind the taskbar.
- **Built:** each takes its font size from `dialogs::fit_points` as Preferences does. Add Torrent's sizing border, added once open, keeps the window's size, so the same prediction holds.
  - Add Torrent also cuts a remembered size to the screen.
  - Closed at the cut size, the remembered size is kept for a larger screen; resized, the new size is kept (test `a_remembered_size_larger_than_the_screen_is_kept`). Without this, the VM showed 1400x1000 saved back as 1280x672 after one open at 150 %.
- **Checked on the Windows 11 VM**, fresh opens of all three:
  - 8 pt at 1080p 150 % (Properties 697x980, Add 967x925, Create 697x891);
  - 7 pt at 175 %;
  - 1280x720: Properties at 8 pt, the other two still at 9;
  - 125 %: all three at 9 pt with the predicted sizes;
  - buttons inside the work area in every case; no control outside its client area, no clipped text;
  - Add's columns fill the list; a remembered 1400x1000 opens cut to the work area at 150 %.
  - Win32 196 tests, clippy `-D warnings`.
- **Seen:** Add Torrent's "Size" line overlaps the top of Select All / Select None by 2-3 px at every size, 9 pt included (the template's rows). Nothing visible collides.
