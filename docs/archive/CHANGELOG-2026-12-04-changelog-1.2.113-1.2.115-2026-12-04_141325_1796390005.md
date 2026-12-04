# Changelog archive: CHANGELOG 1.2.113-1.2.115

Moved verbatim from the root `CHANGELOG.md` on 2026-12-04_141325_1796390005.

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
