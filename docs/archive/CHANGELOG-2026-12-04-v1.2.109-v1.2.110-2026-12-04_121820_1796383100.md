# Changelog archive: Changelog 1.2.109-1.2.110

Moved verbatim from the root `CHANGELOG.md` on 2026-12-04_121820_1796383100.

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
