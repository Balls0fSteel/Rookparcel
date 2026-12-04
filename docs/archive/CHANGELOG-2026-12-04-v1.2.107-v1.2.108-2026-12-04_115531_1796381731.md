# Changelog archive: 2026-12-04 (1.2.107, 1.2.108)

Moved verbatim from the root `CHANGELOG.md` on 2026-12-04_115531_1796381731.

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
