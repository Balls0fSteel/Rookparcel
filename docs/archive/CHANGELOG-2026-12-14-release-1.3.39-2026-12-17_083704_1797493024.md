# Changelog, 2026-12-14 (1.3.35-1.3.39 and the 1.3.39 release)

Moved verbatim from the root CHANGELOG.md on 2026-12-17_083704_1797493024.

## 2026-12-14_154926_1797259766 — Build output cleanup

- `cargo clean` freed 17.9 GiB after the 1.3.39 release: 16.5 GiB in `target`, 1.0 GiB in `fuzz/target`, 364 MiB in the `release/1.2` worktree. No stale agent worktrees.

## 2026-12-14_151536_1797257736 — [1.3.39 published](https://github.com/Balls0fSteel/Rookparcel/releases/tag/v1.3.39)

- CI was green on `f546a573` (Windows, Linux, macOS, FreeBSD, MSRV, Docker, 32 fuzz targets; `import` passed on rerun after a runner mirror error). The Release workflow built all 16 files and both container images.
- All `SHA256SUMS` entries matched. The macOS nox and universal `.app` report 1.3.39. Windows and Linux binaries carry `-RP1017-`. Two released macOS nox processes completed a 12 MB loopback transfer through the Web UI and qBittorrent API with an identical payload, and both stopped cleanly.
- Live: `update.txt` `stable=1.3.39`, the news entry, FAQ peer IDs and the wiki in five languages. Not checked by hand: the Windows setup on a clean machine, and the GTK AppImage and Flatpak on a Linux desktop (CI started both AppImages).

## 2026-12-14_144251_1797255771 — Rookparcel 1.3.39

- [Release notes](docs/releases/1.3.39.md) for 1.3.27–1.3.39: seeding at the connection limit
  and UPnP renewals (#30), the bulk-check stack overflow, Selected Size (#33), Peer dl. on
  fast torrents (#32), both donation providers, GTK free space under `/mnt`.
- Remote protocol 29 (from 28) and peer ID prefix `-RP1017-` (from `-RP1016-`). README,
  wiki and Flatpak metainfo updated; website news and FAQ wait on a branch for publication.

## 2026-12-14_143529_1797255329 — 1.3.39, review of the #30, UPnP, disk and #33 changes

- A bug and security sweep of everything since 1.3.23 confirmed three problems; six areas came back clean (peer turnover accounting, UPnP renewals, deferred file checks, Selected Size and Peer dl., the Win32 and Mac changes, Web UI and parsers).
- Fixed: one remote host could open connections from many ports and use 1.3.38's incoming replacement to push out every idle peer. Now each host (IPv4 address or IPv6 /64, loopback exempt) can displace at most one.
- Fixed: a silent socket could hold the single trial slot at the limit for the whole 10 s handshake timeout and block all incoming peers. The trial now gets 3 s, and a host whose trial timed out waits 60 s for another.
- Fixed (GTK, from 1.3.26): ordinary folders under `/mnt`, such as `/mnt/data`, lost their free-space figure. Only the mount folder itself, or an empty one left by an ejected drive, now counts as missing.
- All 1,279 enabled core tests and the 233-seed turnover test passed on macOS. The GTK helper was tested on its own; the GTK crate builds only in Linux CI.

## 2026-12-14_141233_1797253953 — 1.3.38, incoming peers at the connection limit (#30)

- Allow one pending TCP or uTP handshake at capacity. A valid peer can replace an idle connection. Unattached handshakes now time out. Peer ID counter advanced to RP1017.
- [Windows simulation](docs/work/seeding-stall.md) accepted 44/44 inbound probes in each layout. All 1,278 enabled core tests passed on macOS.

## 2026-12-14_133701_1797251821 — 1.3.37, fixed a stack overflow by processing deferred file checks in the disk worker loop. Verified 233 checks in debug and release, 2,330 in debug.

## 2026-12-14_133217_1797251537 — 1.3.36, peer turnover at the global limit (#30)

- When other torrents have peers ready to connect, release idle connections across the session. Preserve interested peers and pending transfers.
- [233-seed regression](docs/work/seeding-stall.md) with a 200-connection limit went from 0/11 to 11/11 waiting seeds served. All 1,275 enabled core tests passed.

## 2026-12-14_123953_1797248393 — Published and verified the privacy page. Partner Center saved the x64 MSIX, English listing, properties and full-trust rationale as a draft. Verified the listing export.

## 2026-12-14_122121_1797247281 — 1.3.35, Microsoft Store listing and privacy

- Removed donation links from Store Help and the hosted Web UI only. Prepared the [privacy policy](site/privacy.html), [listing](packaging/msix/listing/README.md) and [unsigned candidate](docs/work/msix.md). Nothing published.
