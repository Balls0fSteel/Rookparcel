# Changelog

Recent completed changes, issues and decisions. Timestamps: `YYYY-MM-DD_HHMMSS_<unix epoch>` (Europe/Budapest).

Earlier history: [archive index](docs/archive/README.md), including all 148 original entries from 2026-10-15 through 2026-10-23. Open archived entries only for a specific historical question. Current work: [PLAN.md](PLAN.md).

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

## 2026-12-03_141201_1796303521: 1.2.102 released

- **The owner asked** to release 1.2.102 (it carries the unpublished 1.2.97-1.2.101).
- **Release review** (SECURITY-REVIEW.md "Release 1.2.102"): nothing critical, high or medium; one Low in icon packs (a size folder named `016` is checked, `16/` is read), left for the next version (BACKLOG "Icon skins").
- **CI:** the first push failed only `fmt` (a line in `idle_wait.rs` that the earlier fmt check predated); after the fix every job passed except macOS, which GitHub never gave a runner ("capacity constraints"); macOS had passed on the commit before, whose code differs by that line alone. Tagged `cff53571`.
- **Also:** Flatpak metainfo, site news (pushed after publishing), README and wiki version lines.

## 2026-12-03_110322_1796292202: 1.2.102, no busy wait on Windows while a connection waits for a reply (issue #9)

- **Report:** "I/O other" in Task Manager climbing fast with one torrent. The issue's GIF shows a steady ~59,000 a second, CPU flat at 13 % (one core of eight) and memory unchanged: a spin, not traffic.
- **Cause:** mio on Windows emulates edge triggering. Every call that returns `WouldBlock` re-arms the socket's whole registered interest, and a connected TCP socket is nearly always writable. Web seeds, HTTP trackers, UPnP's HTTP requests, proxy handshakes and the SOCKS5 UDP associate were registered `READABLE | WRITABLE`, and their handlers read to `WouldBlock` on every event, so each read brought an immediate writable event and another round. That lasted until the reply came, and the SOCKS5 associate never ends. Each round re-submits an AFD poll and makes a `recv`, both "I/O other". epoll and kqueue report writability once, so only Windows had it.
- **Fixed:** `engine::interest::WriteInterest`. Those connections are registered `WRITABLE` only while they connect or have bytes waiting (`Tunnel::wants_write`, `TlsStream::wants_write`: ciphertext out, or request bytes once the handshake is over), and `READABLE` alone otherwise. The associate is `READABLE` once up, and a peer is `READABLE` while it waits for its proxy's reply. Peer connections already read only on readable events and were not affected.
- **Measured (nox; operation counts only on this PC, CPU only on Hetzner):** a web seed on a loopback server that never answers made 375,000 "other" ops/s before the fix and 10/s after. Debian 13.8 netinst (764 MB; the torrent has an `https://` `url-list`) took 3.84 M before and 185 k after, over TCP alone 1.6 M and 378 k: one run per build, different swarm peers each time, so the ratio is rough. On a fresh Hetzner Windows Server 2025 (CX33, deleted after), the silent web seed cost the published 1.2.96 nox 11,000 ops/s and 878 ms/s of CPU, the fixed build 10/s and 6 ms/s.
- **Checked:** the new Windows tests `idle_wait.rs` (in a test binary of their own, one at a time; the process's `OtherOperationCount` over one second): a web seed and a tracker on a silent loopback server fail without the fix and pass with it; a SOCKS5 proxy that grants UDP ASSOCIATE and holds the connection made 111,000 ops/s with the associate's changes undone and passes with them. An `https://` web seed (Debian's, a private copy of the torrent so no peer could help) still downloads, through its redirect, and an `https://` announce gets its reply. Core tests on Windows, Linux (Xubuntu VM) and macOS (`ssh mac`); clippy; fmt. UPnP's HTTP requests and peers waiting for their proxy rest on reading the code. On Windows, peer TCP sockets and the UDP listen socket still take one extra wakeup per read burst (BACKLOG "Engine networking"). `docs/releases/1.2.102.md`.

## 2026-12-03_100227_1796288547: 1.2.101, a new listen port when UDP is refused on the kept one

- **The owner asked** to fix the engine gap behind the Windows CI flake below ("now we have a proper CI").
- **Fixed:** `open_listen_socket` reopening every socket on the kept port with no port configured (`:0`) now draws a new port for TCP and UDP when UDP is refused there, as the first bind already did (`udp_first`), with a Logger line "UDP refused on port N: listening on a new port". A session started with the DHT and uTP off could draw a TCP port in a block Windows reserves for UDP, and switching the DHT on then left it without a UDP socket. A configured port never moves. Not covered: a kept listener that only gains UDP (`open_udp_for`; BACKLOG).
- **Checked:** the new test `udp_refused_on_the_kept_port_moves_both_to_a_new_one` (the test holds UDP on the session's port, a stand-in for the reservation; a session whose port it cannot take is started again, since the Windows-only test beside it holds blocks of UDP ports) fails without the fix with the CI run's error and passes with it; core (lib and integration, the swarm DHT switch included), frontend and nox tests; clippy on the workspace; fmt. `docs/releases/1.2.101.md`.
