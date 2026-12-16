# Rookparcel plan

Updated: 2026-12-16_131300_1797423180

[Open work](docs/BACKLOG.md) · [Decisions](docs/DECISIONS.md) · [History](docs/archive/README.md)

## Vision

A lean recreation of µTorrent 2.2.1: native look, small single-file binaries, and 100,000 torrents with low idle CPU and a responsive UI on a modest PC. The engine is our Rust port of libtorrent-rasterbar 2.0.11, used as a reference and never linked.

| Binary | Platform | Role |
|---|---|---|
| `rookparcel` | Windows 10+ x64 | Native Win32 GUI |
| `rookparcel-nox` | All supported platforms, Docker | Daemon, native push API, Web UI, qBittorrent-compatible shim |
| `rookparcel-gtk` | Linux / BSD | GTK 4 GUI on the shared frontend model |
| `rookparcel-mac` | macOS 26+ (universal; D95) | Native AppKit GUI on `frontend::app` (D61), shipped as `Rookparcel.app` |

Design: [ARCHITECTURE.md](docs/ARCHITECTURE.md), [PORTING.md](docs/PORTING.md), [WEBUI.md](docs/WEBUI.md), [INTEGRATIONS.md](docs/INTEGRATIONS.md). Release procedure: [RELEASING.md](docs/RELEASING.md).

## Current status

- **Privacy.** Coordinate publication of the rewritten history before fetching old branches or tags. Existing clones and release downloads may retain older files.
- **[1.3.39 published](docs/releases/1.3.39.md) (1.3.27–1.3.39, 2026-12-14).** #30 seeding at the limit and UPnP renewals, [Selected Size](docs/work/done/selected-size.md) (protocol 29), [Peer dl.](docs/work/done/peer-rate.md), [donations](docs/work/done/donation-links.md), peer ID `-RP1017-`. Answer #30, #32 and #33. Snaps: [GTK upload](docs/work/snap.md) needs CLI login.
- **[Mac signing and Homebrew](docs/work/macos-homebrew.md)** stopped at the owner's request after Apple returned code 7000 twice. Developer ID signing passed locally. The team lacks notarization access. No further retries planned.
- **[1.3.26](docs/work/done/release-1.3.26.md) (1.3.22–1.3.26).** Simpler setup, clearer Auto limits, update links, Windows tree and resize fixes, [large Mac file lists and missing drives](docs/work/done/mac-add-tree.md).
- **1.3.0 (2026-12-09), the release of 1.2.148-1.2.152 (D98: a minor version, as it drops macOS 11-15 for the Mac app):** issue #18's Port column (D94), issue #17's Peer dl. column (D96), issue #16's DHT, LSD and PeX rows in the Trackers tab (D97; remote protocol 26), issue #15's Tags button trail (Win32), and the Mac app in the system look on macOS 26 or later (D95). Open: answer issues #15-#18; BACKLOG "Peer dl. column" (the Win32 and Mac windows on a screen), "Trackers tab peer sources", issue #18's Hebrew string; the owner's two Mac choices (row height, status bar), [docs/work/macos-liquid-glass.md](docs/work/macos-liquid-glass.md). Tests: `cargo nextest run` (`.config/nextest.toml`); Windows servers from the `winlab-image` snapshot (`tools/hetzner-windows`).
- **1.3.3 (2026-12-10; 1.3.1 and 1.3.2 not tagged):** issue #20's Seeding Time column in the torrent list; issue #19, the DHT node count falling to zero on Windows: a UDP read that stopped at an ICMP error (WSAENETRESET) left the socket unread for good (`net::udp_recv`). Open: answer #19 and #20.
- **1.3.4-1.3.12 (released in 1.3.21; CHANGELOG and its archive):** status-bar limits (1.3.4), issue #25's label columns (1.3.5), issue #21's Done bar colours and contrast tests (D99, D100; 1.3.6), issue #24's detail columns (1.3.7), issue #23's resizable Add window (1.3.8), D101's Web UI password (1.3.9), movable WebUI dialogs (1.3.10), issue #22's Expand / Collapse All (D102; 1.3.11-1.3.12). Open: answer #21-#25; BACKLOG "GTK desktop checks", "Done bar and Comment", "Colours and cut-off text", "Detail table columns (issue #24)", "Web UI login outside the Web UI".
- **Memory cards (D103, 2026-12-11; [work file](docs/work/done/disk-pace.md)):** downloads onto the test SD card stalled for minutes. **1.3.15-1.3.16 (released in 1.3.21):** downloads at the disk's pace (on by default) and in order while the disk is too slow (opt-in box, also in the Setup Guide). Open: a hard disk, a share and a real swarm, never measured.
- **What's New after an update (D105, 1.3.17; [work file](docs/work/done/whats-new.md)):** each new feature gets an entry in `frontend::whats_new::ENTRIES`. Open: the Win32 window by eye; hu/tr and hr/sr strings by native speakers.
- **contrib/rookery (2026-12-11)** controls the nox service and fixes the AppImage SIGBUS on stop. On nox 1.2.147, `password` falls back to `--webui-pass` until the server is updated.
- **Kept lines (D98, [RELEASING](docs/RELEASING.md#dropping-a-platform-d98)):** `release/1.2` (from `v1.2.147`) for `Rookparcel.app` on macOS 11-15, security and serious fixes only, until Apple stops updating macOS 15 (about autumn 2027). A fix to the parsers, the Web UI or the update check goes there too.
- **Earlier:** 1.2.147, 1.2.146 and 1.2.145 (D93; open: BACKLOG "Fake download check"), 1.2.141 (issue #13, D92; open: answer #13, BACKLOG "Release review 1.2.140"), 1.2.137, 1.2.134 (issue #12), 1.2.127, 1.2.96 (D82-D89), 1.2.70-1.2.81; see CHANGELOG and the archive.
- **Settings guard (D70, 1.2.55-1.2.57):** hand checks in BACKLOG "Settings guard".
- **Native macOS GUI (D52, D61, [MACOS_GUI.md](docs/MACOS_GUI.md)):** since 1.2.19; arm64 and Retina by hand are open (BACKLOG "macOS").
- **Renamed PaTorrent to Rookparcel** (D59, 1.2.5). Open: upgrading a real PaTorrent 1.2 install on each platform.
- **Artwork:** the app icon is the Postal Rook (D60; [small marks](docs/art/postal-rook-small-2026-11-05/README.md), the stamp from 48 px in `assets/rookparcel-icons`); toolbar candidate C since 1.2.99 (D90, [candidates](docs/art/toolbar-candidates-2026-12-02/README.md)).
- **Releases.** [Notes](docs/releases/) through 1.3.39 and 1.2.153 (macOS 11–15). RELEASING.md step 5 by hand is open for 1.2.63-1.2.69. Open in BACKLOG: those features' sections, "Security review 1.2.63", "Files tab sort and the unfocused selection" (the owner's retest), "Trackers and Peers tab sort", a macOS swarm-test flake ("Validation").
- **Version texts.** README, the GitHub wiki and site news are at 1.3.39. Each release, check `git grep -l '1\.3\.39' -- docs/wiki` for the home, installation and update pages in all five languages. Skip BRIEF.md when copying to the wiki.
- **UI lock (D69, released in 1.2.54; D71's off switch in 1.2.63):** a 4-6 digit PIN hides all three GUIs' windows in the tray; Ctrl or Option at start, or `--reset-lock`, removes a forgotten one; wiki page `Locking-Rookparcel`. Open: BACKLOG "UI lock".
- **Benchmarks:** [BENCHMARKS.md](docs/BENCHMARKS.md) (on the website; 10,000 torrents in 67.5 MB, qBittorrent 612 MB). BACKLOG "Disk and storage": the SHA-1 suspect without SHA-NI, an unreproduced 10,000-listing delay.
- Scale baselines: [plan snapshot](docs/archive/PLAN-2026-11-13.md); the low-end gate (item 5) is open.

## Next steps

- **[#34](https://github.com/Balls0fSteel/Rookparcel/issues/34) copy from the General tab (1.3.40-1.3.41, not released).** Done on Win32, GTK and the Web UI (the Mac already could). Answer #34 after the release.
- **[Seeding stops after hours (#30)](docs/work/seeding-stall.md).** 1.3.38 admits incoming peers at the connection limit by replacing idle peers; 1.3.39 limits each remote host to one replacement and shortens the trial handshake. Check peer interest, connection count and router mappings during a real stall. Review Windows runs after Dec 15 13:17 UTC (UPnP off) and Dec 16 11:23 UTC (UPnP on).
- **1.3.26.** Answer [#28](https://github.com/Balls0fSteel/Rookparcel/issues/28) and [#29](https://github.com/Balls0fSteel/Rookparcel/issues/29) about the Windows fixes.
- **Windows validation.** When the local test VM answers SSH again, run `tools/windows-clean` on the 1.3.39 zip and setup and the upgrade from 1.3.26; check the GTK AppImage and Flatpak on a Linux desktop. Hosted installer checks passed.
- **macOS 11–15 (D98).** Check whether 1.2.153 also freezes with a large file tree. It attaches the outline after loading the data source. Assess the 1.3.25 fix for that line if reproduced.
- **Test time** ([measurements](docs/work/done/test-time.md)). Six early starts helped on Mac and Ubuntu. Before narrowing Windows CI, repeat on hosted Windows and guard the ignored-test inventory. Watch for another nextest `LEAK` on `piece_size2` (once in four default runs, none in 50 focused repeats).
- **[winget and Scoop](docs/work/winget-scoop.md).** Tested on Windows 2026-12-15. Scoop bucket [scoop-rookparcel](https://github.com/Balls0fSteel/scoop-rookparcel) is live. winget: [winget-pkgs#506957](https://github.com/microsoft/winget-pkgs/pull/506957) passed validation, CLA signed, waits for a moderator (checked 2026-12-16); after the merge the owner sets `WINGET_TOKEN` and `WINGET_SUBMIT`. SmartScreen stops winget installs of the unsigned setup (work file).
- **Setup and Auto.** Check Simple setup on Windows and Advanced on all desktops, refresh the wiki screenshot, and verify Auto during an SD card download.

**After 1.2.96:** step 5 done on every platform (CHANGELOG); answer issues #8 and libtorrent 9031 with the figures, and #4-#6; then BACKLOG "Column menu and peer countries", "Check progress kept", "uTP and seeding".

**Open from releases 1.2.29-1.2.54** (details in the [2026-11-13 snapshot](docs/archive/PLAN-2026-11-13.md)): RELEASING.md step 5 by hand for those versions (updates from 1.2.30 and 1.2.46-1.2.54, the UI lock); the machine translations of 1.2.34-1.2.43 and D69; 1.2.44's GTK line on the VMs; 1.2.33's fix with the installed client; a real Logger with private torrents; the GTK sizes; the dmg and first-run guide on real Macs; then dropping the Mac's legacy notification centre. BACKLOG: "Themes", "Files tab folder tree", "Localisation", "GTK desktop checks", "macOS", "Statistics, trackers and Run Program", "Seeding goals", "Disk and storage", "UI lock".

**Feature order chosen by the owner (2026-10-30_085652_1793347012):**

- **C-E** done: RSS in hosted mode and Torznab search (D41), no alternative speed limits in Win32 (owner); profiles and portable mode (D42, 1.2.0). Hand checks in BACKLOG ([profiles](docs/BACKLOG.md#profiles-and-portable-mode-d42)).
- **F.** [MSIX 1.3.35](docs/work/msix.md) (D46). Low priority (owner, 2026-12-15): no Windows 10 testing (out of support), no further work unless certification asks. Passed certification; publishing started 2026-12-16 at the owner's request. Next: check the live listing and a Store install.
- **G.** Smart disk I/O (D48) and Keep ping low (D49) shipped in 1.1.29-1.1.40. Open: real-disk busy-throttle measurements (BACKLOG "Disk and storage"), a gaming connection, a Mac run, 2.2.1's "Stop transfers on user interaction".
- **H.** D56: the theme pass (D63) and Win32 dark mode (D64) shipped by 1.2.29, hand checks in [BACKLOG "Themes"](docs/BACKLOG.md#themes-researched-2026-11-02_110639_1793613999-theme-pass-2026-11-09_152030_1794234030). Icon skins and web search engines remain, each designed before code.
- **I.** The owner's six points (D50-D55, [PROPOSALS.md](docs/PROPOSALS.md)) shipped; the 2026-11-05 hunt's 38 closed. **Open:** a real VPN run, a real first start through the guide, the GUI looks; the Win32 test binary's rare heap fault under parallel load (BACKLOG "Validation"; run its tests on one thread).

0. **Owner hand-test findings (2026-10-27):** fixed in 1.0.2-1.0.8; re-test on a fresh Win32 build ([BACKLOG](docs/BACKLOG.md#owner-hand-test-findings-2026-10-27_225501_1793138101)).
1. Run the installer's wizard and the all-users UAC path once on a real PC, and register `RP` with the client-ID lists (item 14).
2. Rerun `tools/bench` before each release and on bare metal when one is free ([BACKLOG](docs/BACKLOG.md#validation-and-development-environment)).
3. Hand-check V1.1 and keep the 1.0.x validation going. Refresh the hand-test set with the latest Win32 dialog changes, then check the remaining dialogs for clipped translations and layout problems in the new font.
4. Complete the manual checks in Road to 1.0 item 9, starting with Add Torrent from URL, Preferences and the changed Add dialog. Use [BACKLOG.md](docs/BACKLOG.md) for the relevant feature's exact gaps.
5. Finish the outstanding platform, scale and interop checks in items 5-8 and 11-13. Record what was actually run and what remains unverified.
6. **Security:** every audit finding is Fixed or Ruled out ([SECURITY.md](SECURITY.md)). Native review still wanted for `RemotePlaintext`, `ForwardRefused`, `PrefCurrentPassword`, `PrefNeedCurrentPassword`.
7. **Sonarr/Radarr/Prowlarr** ([INTEGRATIONS.md](docs/INTEGRATIONS.md)): real apps passed against nox and the hosted Web UI (`tools/arr-test`). Still open: a magnet grab with real peers, and "First" priority / Force Start.
8. Keep Windows, Linux, macOS and FreeBSD CI green. MSRV is 1.85; avoid let-chains. Before pushing code, use stable clippy and rustfmt, including the separate fuzz workspace. Interop reruns are needed after peer-wire, picker or disk changes.

## Road to 1.0

The 14 release gates (numbers kept for references in source comments and release docs) and what each still needs are in [BACKLOG "Road to 1.0 gates"](docs/BACKLOG.md#road-to-10-gates); since D34 they are 1.0.x validation, not release blockers.

## Decisions and open questions

The approved decisions D1-D40 remain active in [DECISIONS.md](docs/DECISIONS.md). Keep the one-thread mio engine, OS TLS, lazy shared-store persistence, minimal dependencies, static portable Windows binary (an installer beside the zip, D31) and faithful 2.2.1 layout. Scale takes priority over empty-session memory. The PolyForm Noncommercial licence, Rookparcel identity (D59) and honest peer ID remain fixed. New dependencies need a written justification and changelog entry.

Q1-Q15 are resolved; their answers and the original Q10 interop setup are in the [plan snapshot](docs/archive/PLAN-2026-10-23.md). Current testing constraints and setup notes are in [BACKLOG.md](docs/BACKLOG.md#validation-and-development-environment).

- Compare Properties > Advanced, `rss.*`, the Add dialog's wording and all 15 Preferences pages with the owner's µTorrent 2.2.1 captures in `z_exclude_uTorrent/` (BACKLOG "Win32 layout and dialogs"; Road to 1.0 item 9).
- D46 and D50-D94 are settled.
- Flathub (item 7): the owner will not submit (2026-12-02), given Flathub's Generative AI policy; a volunteer may, with [docs/FLATHUB.md](docs/FLATHUB.md). Agents keep the GitHub bundle building and never open Flathub PRs.

## V1.1

Released in 1.1.0 (D35: the name search, and importers from qBittorrent / µTorrent with D36). Hand checks are still open: the Win32 box at 100-200% DPI and its keys, the import dialogs in both GUIs, the µTorrent `started` mapping, and native review of the new strings. See [BACKLOG.md](docs/BACKLOG.md#v11-importers-search-and-hooks).

## V2.0 goals

Owner priorities recorded 2026-10-21 and reaffirmed 2026-10-23. Goals 1-3 are done: profiles and portable mode on every platform (D42, [PROFILES.md](docs/PROFILES.md), shipped in 1.2.0) and binaries on GitHub Releases.

4. A multilingual wiki/user guide in the D24 languages. The English guide is done (2026-11-04_211029_1793823029): 28 pages on the [GitHub wiki](https://github.com/Balls0fSteel/Rookparcel/wiki), source in `docs/wiki` (copy it to `Rookparcel.wiki.git` after edits; `docs/wiki/BRIEF.md` has the conventions). French, Spanish, German and Hungarian translations (`docs/wiki/<code>/`, names in BRIEF.md) are done (2026-11-22); when an English page changes, change its four copies too. Open: the other D24 languages; F1 could open the wiki (`help::WIKI_URL` is `None`); keep pages current as features change.
5. Compiled-in Rust plugin hooks (moved from V1.1, D35), once a completion action, search source or custom column needs one.

## Future improvements

- BEP 44 DHT items/ed25519, BEP 51 sample-infohash querying and BEP 55 holepunch after 1.0 unless cheap. Detailed remaining engine/test gaps are in the backlog.
- Split `core` only if compile times justify it; consider io_uring disk/network on Linux and IOCP file I/O on Windows.
- Continuous work: meaningful scale regression baselines, parser fuzzing, per-release security review and a wider interop matrix (including rTorrent and µTorrent).
- Theming (owner's wish: included and third-party themes, no extra resource use): the Web UI has them (D63) and the Windows program has dark mode (D64, [DARKMODE.md](docs/DARKMODE.md)); icon skins and the open checks are in [BACKLOG](docs/BACKLOG.md#themes-researched-2026-11-02_110639_1793613999-theme-pass-2026-11-09_152030_1794234030).

## Known TODOs

- On macOS, Cargo warns about unused dependencies in the Win32 and GTK stubs (`rookparcel-nox` and `rookparcel-frontend` respectively).

Use the topic headings in [BACKLOG.md](docs/BACKLOG.md) for unresolved implementation gaps, behavioral differences and specific unverified checks. Update the relevant topic when work lands; summarize its outcome in the changelog. Historical completed milestones belong in the [archive](docs/archive/README.md), not in this plan.
