# Changelog archive: Changelog 1.2.111-1.2.112

Moved verbatim from the root `CHANGELOG.md` on 2026-12-04_123733_1796384253.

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
