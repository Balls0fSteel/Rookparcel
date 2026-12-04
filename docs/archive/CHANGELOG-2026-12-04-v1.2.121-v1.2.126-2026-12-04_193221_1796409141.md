# Changelog archive: 1.2.121-1.2.126

Moved verbatim from the root changelog on 2026-12-04_193221_1796409141.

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
