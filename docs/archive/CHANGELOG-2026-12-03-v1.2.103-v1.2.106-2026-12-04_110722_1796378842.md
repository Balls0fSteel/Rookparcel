# Changelog archive: 2026-12-03 to 2026-12-04 (1.2.103 to 1.2.106)

Moved verbatim from the root `CHANGELOG.md` on 2026-12-04_110722_1796378842.

## 2026-12-04_005033_1796341833: 1.2.106, the DHT names Rookparcel; the peer ID documented

- **The owner asked** where the peer ID was documented: nowhere for users, and the wiki FAQ (five languages) still said `-PA`. README now has a table of what goes to trackers and peers (peer ID `-RP1015-`, User-Agent, BEP 10 `v`, DHT `v`); the wiki and site FAQs (five languages each) give the full peer ID; RELEASING lists these pages for the next counter bump.
- **Fixed:** the DHT's `v` key still sent `PA` (PaTorrent) plus `major, minor << 4 | tiny` with each part capped at 15 (1.2.105 went out as 1.2.15). It now sends `RP` and the peer ID's counter as a big-endian u16, both read from `PEER_ID_PREFIX`. libtorrent's nibble layout cannot hold D37 versions, so the bytes carry the counter instead.
- **Peer ID not bumped:** D37 bumps it for a change in engine behaviour on the wire; this changes only the DHT's self-label, and the peer ID itself is unchanged. `-RP1015-` stays.
- **Checked:** core lib 1019 passed (`version_key` now checks the bytes against `PEER_ID_PREFIX`), clippy `-D warnings` and fmt clean on the core crate, site tests 41.

## 2026-12-04_002712_1796340432: 1.2.105, View ▾ in the GTK window, the macOS app and the Web UI

- **The owner asked** for View ▾ in every front end, the Mac included: there it is a pull-down in the tab, not a menu-bar item, since the menu bar is for things that act on the whole app (the owner: people expect universal things there).
- **Built:** a strip over the Files and Peers tabs with View ▾ at its left, holding the same items as the end of the tabs' right-click menus: Tree View and Show Piece Bars on Files, Resolve Countries on Peers. GTK: a `MenuButton` on `files_view_menu()` / `peers_menu()`, sharing the window actions. Mac: a pull-down `NSPopUpButton` on `menu::files_view_items()` / `peer_items()`, check marks from `validateMenuItem:` (`setAltersStateOfSelectedItem(false)`). Web UI: a `.tab-bar` with a `view-btn` opening `viewItems()`, a bottom sheet on phones. The Tree view toggle beside the filter is gone from all three, as from Win32 in 1.2.104.
- **Checked:** GTK on the Xubuntu VM (cross-clippy 1.90, 35 tests, light, dark and Hebrew RTL screenshots); Mac on the VM with `tools/mac-vm/view-strip.applescript` (both menus, the marks after each pick, the flat list, the flags), and clippy and 31 tests on the real Mac; Web UI in a browser against a mock nox (both menus, Resolve Countries, phone layout); frontend, nox and Win32 tests. Wiki (five languages) and WEBUI.md updated.

## 2026-12-03_232620_1796336780: 1.2.104, Tree View only under View ▾ (Win32)

- **The owner asked** to move the Files tab's Tree View check box into View ▾ ("just keep filter. more space"). It was already the menu's first item, so the box (`IDC_FILES_TREE`, D62's since 1.2.21) is gone from the Windows window: the strip is View ▾, the count and the filter. GTK, the Mac and the Web UI keep their Tree view buttons until they get View ▾ too (BACKLOG "Discoverability").
- **Checked:** the folder tree's Win32 test now switches through `cmd::FILES_TREE` and reads the model; Win32 tests 192; clippy; the strip on the hidden desktop, wide and narrow.

## 2026-12-03_231915_1796336355: 1.2.103, a View button over the Files and Peers tabs; the Files strip no longer smears (Win32)

- **The owner asked** how users are meant to find options that only a right-click reaches ("usability wise I don't feel like we are on top of our game"). Issue #4 had asked for a column menu and columns that already existed. Gemini (neon-high) was asked for a second opinion. Its top three were a View menu, a column button on the list header and buttons in the Files tab's filter strip. The owner picked a button at the left end of that strip, with the strip added to the Peers tab too.
- **Built (Win32):** **View ▾** (`IDC_DETAIL_VIEW`, `DetailView`, tooltip `DetailViewTip`, 34 translations) at the left of a strip over the Files and Peers tabs. It opens that tab's display options under it: Tree View and Show Piece Bars on Files, Resolve Countries on Peers. These are the same items as the right-click menus, which keep them.
- **Fixed (the owner's report):** dragging the window's edge left trails of the Tree View check box and the filter box across the strip until the window was minimized. The strip's controls are now placed with `SWP_NOCOPYBITS`, and the strip (the tab control's body and every control on it) is repainted whole after each layout. Not reproduced on the hidden desktop (no DWM there; synthetic resizes drew cleanly before and after), so the fix rests on the cause read from the code; the owner's own drag is the check.
- **Checked:** Win32 on the hidden desktop in light: the button on both tabs, both menus, narrow and wide windows. Frontend tests (the translations complete), Win32 tests. Not done: GTK, Mac and Web UI (BACKLOG "Discoverability").
