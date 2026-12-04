# Changelog

Recent completed changes, issues and decisions. Timestamps: `YYYY-MM-DD_HHMMSS_<unix epoch>` (Europe/Budapest).

Earlier history: [archive index](docs/archive/README.md), including all 148 original entries from 2026-10-15 through 2026-10-23. Open archived entries only for a specific historical question. Current work: [PLAN.md](PLAN.md).

## 2026-12-04_192307_1796408587: 1.2.132, the write hold measured in the engine; write errors; peer ID `-RP1016-`

- **Engine A/B** (`lt-swarm download-disk --write-cache both`, the USB mirror, PC in use so CPU
  is noise): 1 GiB at 5 MB/s, hold on 390-392 fragments and 114-116 MB/s read back, off 594-635
  and 105-106 (1.2.130: 614, 97); 4 GiB at full speed, the time to disk unchanged (37.4 s on,
  36.1 off, 37.5 for 1.2.130), layout the same. The default stays on; tables in DISKIO.md "The
  write hold".
- **Write errors** (review of the hold): the disk drops a piece's hash state on a write error,
  but the picker freed only the failed block, so the piece's finished blocks (with the hold, maybe
  never written) could never complete it until a recheck. `PiecePicker::write_failed` now frees
  the whole piece (PORTING divergence). A crash loses what was held: resume data counts it as
  finished, the blocks fail their hash after the restart and are downloaded again.
- **Peer ID `-RP1016-`**: 1.2.130's PEX and DHT fixes change what we send (README, site FAQ and
  wiki FAQ updated).
- Tests: picker `a_write_error_frees_the_whole_piece`; workspace clippy `-D warnings` and tests.

## 2026-12-04_185854_1796407134: 1.2.131, the write hold (issue #12's write cache)

- **Measured first** (`lt-swarm write-disk`, new: one 4 GiB file written as a download would,
  16 KiB blocks of pieces in flight at once, then read back cold; the owner's USB hard disks, a
  Storage Spaces mirror). At full speed, blocks and whole pieces through the OS cache came out
  the same (37 s to disk, about 2,100-2,600 fragments, 114-119 MB/s back). At 5 MB/s with 4 MiB
  pieces, blocks scattered the file into about 1,500 fragments that read back at 62 MB/s, whole
  pieces into about 400 at 117-120 MB/s. libtorrent 2.1's Windows default (write-through and a
  flush per piece) left one fragment per piece and 62 MB/s; unbuffered writes no better; a file
  allocated in full first was one fragment at 149 MB/s but took twice as long to write.
- **The write hold** (`disk/write_hold.rs`, D3's write-back cache): a piece's blocks wait in
  memory, hashed as they come in order, and the complete piece is written before its verdict,
  one call per run of adjacent blocks, through the OS cache. Budget 64 MiB for all disk
  threads (`write_cache_size`, -1 automatic, 0 off), written down to 7/8 largest piece first;
  blocks idle two minutes are written; reads, checks, moves, renames, stops and shutdown write a
  storage's held blocks first. `use_write_cache` (default on) and `write_cache_size` are in the
  Advanced table (remote protocol 23); a Disk Cache page box is in BACKLOG.
- `lt-swarm download-disk` (the real engine into a chosen folder; `--write-cache off|on|both`)
  for the engine A/B, `--rate` for slow lines.
- Tests: core (3 new hold tests), workspace clippy `-D warnings` and tests; settings fixture 1.2.131.

## 2026-12-04_184719_1796406439: 1.2.130, fixes from libtorrent 2.0.16 and 2.1.3

- **Survey** (issue #12): every ChangeLog line of 2.0.16 and 2.1.3 against the port; what
  applies is in, the rest in BACKLOG. The engine stays a 2.0.11 port; 2.1's disk cache is the
  next entry's subject.
- **DHT:** lookups don't count the short timeout as a failure and never query our own ID;
  a routing-table split keeps its replacements and `depth()` no longer sticks at -1;
  `get_peers` and `sample_infohashes` sample without bias; one IPv6 /56 holds at most 16
  announces per info-hash.
- **Trackers and web seeds:** dot segments after `/announce` fail the SSRF check; redirect
  URLs over 4096 bytes are refused; announce intervals are capped at a week; a web-seed
  redirect chain stops after 5, and seeds left with no files by redirects no longer use up
  web-seed connections.
- **PEX:** an incoming peer's listen port goes through the port filter and the privileged-port
  rule before we pass it on.
- **v2 and renames:** hash replies for files that share a root are matched; a torrent whose
  files share a root but not a size is refused (`TorrentInconsistentFileRoots`); a rename back
  to a sanitized duplicate name survives a restart.
- **Peer ID:** `-RP1016-` from 1.2.132, as the PEX and DHT fixes change what we send.
- Tests: upstream's new DHT, storage, tracker, PEX, web-seed (`redirect_chain`,
  `redirect_chain_limit`) and rename tests ported; core suite passes.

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
