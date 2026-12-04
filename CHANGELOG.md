# Changelog

Recent completed changes, issues and decisions. Timestamps: `YYYY-MM-DD_HHMMSS_<unix epoch>` (Europe/Budapest).

Earlier history: [archive index](docs/archive/README.md), including all 148 original entries from 2026-10-15 through 2026-10-23. Open archived entries only for a specific historical question. Current work: [PLAN.md](PLAN.md).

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

## 2026-12-04_105310_1796377990: 1.2.112, Preferences fits the screen (Win32)

- **The owner asked** to make Preferences fit after a live DPI change. Measured first (Windows 11 VM): it also overflows when opened fresh. At 1080p 150 % it is 1100x1153 against a 1008 px work area, with OK / Cancel / Apply off-screen; it also overflows at 175 % and at 2560x1440 200 %, and at 1280x720 100 % the buttons sit behind the taskbar.
- **Built:** `dialogs::fit_points` predicts the window size (`dialog_size`: the font's cell height and average letter width, the dialog manager's base units, plus the frame for the DPI). On open, Preferences takes the largest point size from the system's 9 pt down to 7 pt that fits the owner monitor's work area (`Template::with_points`). 7 pt is the floor: at 6 pt a check-box row is shorter than the box at 150 %.
  - Result: 8 pt at 1080p 150 % (992x977) and at 1280x720; 7 pt at 175 % and at 1440p 200 %. 125 % and 1366x768 stay at 9 pt with unchanged sizes.
  - The cost: smaller text in Preferences on those screens.
  - The test `a_dialog_s_size_is_known_before_it_opens` compares the prediction with a real dialog.
- **Live change:** a live dialog keeps its template's font size, so Windows still rescales it to 1100x1153 at 150 %. It is now moved with its bottom on the work area: the buttons are on screen, the title bar is above it (Alt+Space moves it). It is not moved while the user drags it.
- **Tried and dropped:** `SetDialogDpiChangeBehavior(DDC_DISABLE_ALL)` inside `WM_DPICHANGED` does not stop the change being handled; it applies to the next one, which then resized the frame but left the 150 % font and layout (back at 100 % the buttons were outside the client). Reopening at a smaller size was ruled out: nothing tracks unapplied edits, and Apply is always enabled.
- **Checked on the VM:**
  - 15 pages × 7 fresh-open cases: no control outside the client area, no clipped or overlapping text; 150 % also in dark;
  - live 100 → 150 → 100 % and 100 → 125 → 100 % with unapplied edits on Connection and Web UI: edits intact, buttons on screen, tree icons 24 / 16 px, clean 770x697 back at 100 %;
  - Win32 195 tests, clippy `-D warnings`.
- **Not checked:** dragging between monitors of different scale (the VM has one monitor).
- **Left open (BACKLOG "Discoverability"):** Properties, Add Torrent and Create Torrent also run past the screen at 1080p 150 %; "Address range:" wraps after a live change to 125 %.

## 2026-12-04_094704_1796374024: 1.2.111, the trees follow a live DPI change

- **The owner asked** to check the Win32 tooltips over a live DPI change too.
- **Tooltips, Windows 11 VM:** at 1920x1080, 100 → 150 → 100 % with the app running, in light and dark.
  - The header, "+", Delete Tag and clipped-name tips rescale (20 → 30 px tall).
  - The buttons' hit areas follow the drawn icon (16 ↔ 24 px), and the old places give no tip.
  - Dark backgrounds stay dark.
- **Fixed:** back at 100 %, the category tree kept the 150 % indent (27 instead of 19) and clipped its labels; a tree view widens its indent for a bigger image list but never narrows it. New `controls::set_tree_images` sets the list, then the indent shifted by the change in image width; the main window and Preferences use it (test `a_tree_s_indent_follows_its_symbols_both_ways`).
- **Fixed:** the Preferences page tree, made once at the dialog's DPI, kept 16 px icons at 150 %; it now rebuilds them on `WM_DPICHANGED` (VM: 24 px and indent 27 at 150 %, 16 px and 19 back at 100 %).
- **Left open (BACKLOG "Discoverability"):** comctl32 keeps the start's pointer offset for tooltips after a live change, and Preferences grows past a 1080 px screen at 150 %.
- **Checked:** Win32 194 tests; clippy `-D warnings` on this PC's toolchain and 1.100.1. The VM's mode, DPI and theme were put back.

## 2026-12-04_092113_1796372473: 1.2.110, the main window's tooltips follow a live switch to dark

- **The owner asked** to check the Win32 tooltips in dark mode and at 150 %.
- **Found (Windows 11 VM):** after a live light→dark switch, the header's tooltip and View ▾'s stayed light (#F9F9F9 over the dark list). `help::control_tip` themed its tooltip only when made, and `theme_controls` re-themed only the controls' own tooltips.
- **Fixed:** `control_tip` and `part_tip` record their tooltips; `help::theme_control_tips` (from `theme_controls`) themes the live ones again. The tree buttons' tooltip now goes through it too.
- **Checked on the VM:**
  - dark at 100 % and at 150 %, and light at 150 %: header, "+", Delete Tag, View ▾ and the clipped tag name (only "Delete Tag" on the button); at 150 % the hit area is the drawn 24 px icon;
  - live switches both ways: header, "+", Delete Tag, View ▾ and the Files filter's × follow the mode (#2B2B2B and #F9F9F9);
  - Win32 193 tests and clippy `-D warnings` on this PC.
  - The VM's theme, DPI and screen mode were put back.

## 2026-12-04_090402_1796371442: 1.2.109, the column headers say what a right-click does

- **The owner asked** for "the rest of the work": what 1.2.108 left, the header tooltips and the leftover checks. The header corner button was weighed and left out (BACKLOG "Discoverability": GTK4 headers hold no widgets, macOS hides the corner beside overlay scrollers, Win32's header has no corner).
- **Built:** `HeaderTip` ("Click to sort, right-click to choose columns", 34 languages) on the torrent list's headers: Win32 a tooltip on the header window, GTK the column view's header row, Mac every column's `headerToolTip`, Web UI each header's `title` after its name.
- **Fixed (found on the Windows VM):** with a clipped tag name, the tree's own full-name tip came back on its timer beside "Delete Tag" (TTM_POP lasts only until then). The tree's tooltip is now off (`TTM_ACTIVATE`) while the pointer is on a row button; the tool also moves when the button's rectangle changes under a still pointer.
- **Checked under a real pointer:** Win32 on the Windows 11 VM (header, "+", Delete Tag, the clipped name: 8 trials only "Delete Tag" at 0.6, 2 and 5 s, the full name back on the name); GTK on Xvfb (tooltip, the header's right-click menu); Mac VM in English light and Hebrew dark, and the narrowest sidebar in dark and in Hebrew. Win32 193, frontend 489 and nox tests pass; clippy `-D warnings` on 1.100.1 for Win32, GTK and both Mac targets; the Web UI's titles read in the built-in browser.
- **Seen in passing:** a portable `--demo` start probes port 8080 on 0.0.0.0 (`webui_host::first_free_port`), which raises Windows' firewall prompt on a new exe path; a real start's BitTorrent listener raises it anyway, so it is left as is. Windows added two Block rules for the VM's test path.

## 2026-12-04_081650_1796368610: 1.2.108, tooltips on the Win32 tag buttons; 1.2.107's open checks

- **The owner asked** for the three things 1.2.107 left: tooltips on the Win32 tree buttons, the Mac in right to left and with a narrow sidebar, and GTK clippy on the newest stable.
- **Win32:** `help::part_tip`, a tooltip with one rectangle tool on the tree. The tree's subclass, installed after the tooltip's own so it runs first, moves the tool onto the button under the pointer (or onto nothing) with the menu's text (`lang::plain`). It resets on scroll, size and selection change, pops on a click, and pops the tree's own clipped-text tip over a button. It follows the dark mode with the tree's tooltip.
- **Mac, no code change:** Hebrew in light and dark: the menus mirror, "+" and "−" sit at the trailing (left) end clear of the text, and both, ⌫ and ⌘⌫ ask as in English. At the narrowest sidebar (140 pt) a 41-character tag truncates before the "−" and both buttons work. `columns-tags.applescript` now finds menus by position (any language) and takes the sidebar's side, a tag name and a divider drag.
- **Checked:** Rust 1.100.1 (the newest stable, installed beside the others): clippy `-D warnings` clean on GTK (cross, stand-in `pkg-config`), Win32 and both Mac targets. Win32 193 tests; `columns_and_tags_need_no_right_click` now also checks the tool's text and rectangle on and off the button.
- **Not checked:** the Win32 tooltip appearing under a real pointer (a hidden desktop has none; the test checks the tool); the Mac narrow sidebar in dark or right to left.

## 2026-12-04_012211_1796343731: 1.2.107, columns and tags without a right-click

- **The owner asked** for both things that still opened only with a right-click: choosing the torrent list's columns, and New Tag / Delete Tag in the sidebar.
- **Columns:** Options > Columns ▸ (Win32, GTK), View > Columns ▸ (macOS, between Show Status Bar and Full Screen), Columns ▸ under ⋯ (Web UI, not on phones, where the list has no columns). Each is filled from the header's own menu as it opens, so the two always agree; Name stays greyed or absent. New key `MenuColumns` in all 34 languages, with its Win32 help text.
- **Tags:** a "+" at the end of the Tags heading makes a tag (the create-only New Tag), and a delete button on the selected tag's row deletes it after asking. Win32 draws both with tree custom draw and takes the click in a subclass (no selection, no drag); GTK uses symbolic icons with the menu texts as tooltips; the Mac uses `plus` / `minus.circle` through new table hooks; the Web UI uses + and ×.
- **Delete key:** in the category list it now deletes the selected tag (after asking) and does nothing elsewhere; before, in Win32 and GTK it removed the list's selected torrents. On the Mac ⌫ and ⌘⌫ on a tag delete it; ⌘⌫ elsewhere in the sidebar still removes torrents as before.
- **Mac:** the Tags heading can no longer be collapsed: its show/hide control would sit where the "+" is.
- **Checked:** Win32 clippy `-D warnings`, 193 tests (new `columns_and_tags_need_no_right_click`) and hidden-desktop screenshots; frontend lang tests; Web UI in the built-in browser against a mock nox, desktop and phone; GTK cross-clippy on 1.90 and 38 tests plus screenshots on the Xubuntu VM; Mac clippy for both targets, 33 tests on the real Mac, and the macOS VM in light and dark (`tools/mac-vm/columns-tags.applescript`). Wiki pages updated in five languages.
- **Not done:** tooltips on the Win32 tree buttons; Mac right-to-left and narrow-sidebar checks (BACKLOG "Discoverability").
