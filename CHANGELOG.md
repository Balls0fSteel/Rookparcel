# Changelog

Recent completed changes, issues and decisions. Timestamps: `YYYY-MM-DD_HHMMSS_<unix epoch>`.

Earlier history: [archive index](docs/archive/README.md), including all 148 original entries from 2026-10-15 through 2026-10-23. Open archived entries only for a specific historical question. Current work: [PLAN.md](PLAN.md).

## 2026-12-16_140352_1797426232 — Snap 1.3.39 ready for a private upload

- The Snap Store lists `rookparcel` and `rookparcel-nox` as private because neither has a
  revision yet. Built both snaps from `v1.3.39` for amd64 and arm64 on temporary Hetzner Ubuntu
  24.04 servers (deleted after); all four passed the GTK and nox smoke tests under strict
  confinement with only the known AppArmor denials. Checksums in [work/snap.md](docs/work/snap.md).
  The upload waits for the owner's short-lived, upload-only Snap login; no channel release.

## 2026-12-16_135050_1797425450 — Release process: stores and catalogues; winget and Scoop checked

- RELEASING.md step 7: after a GitHub release, check the Microsoft Store (a certified submission
  waits at "Ready to publish" until Publish now is clicked), the winget-pkgs pull request and the
  Scoop bucket's Excavator. The MSIX section points to it.
- Checked: [winget-pkgs#506957](https://github.com/microsoft/winget-pkgs/pull/506957) passed all
  validation and the CLA and waits for a community moderator. The Scoop bucket names 1.3.39, the
  latest release; Excavator succeeded, though GitHub ran its 4-hourly schedule only once in its
  first day.

## 2026-12-16_132422_1797423862 — Microsoft Store release started

- At the owner's request: clicked Publish now on the certified MSIX submission in Partner Center
  (Store ID 9P2XGGT0T8D3) at 12:24 UTC. The status moved from "Ready to publish" to "In
  publishing". Still to check: the live listing and an install from the Store.

## 2026-12-16_131300_1797423180 — 1.3.41: copy from the Web UI's General tab (#34)

- The Web UI's General tab gets the same right-click Copy and Copy All. Before, its text could be
  selected, but the browser's own menu offered Copy only after a drag. A touch's long press keeps
  the browser's text selection. The copy runs the copy command on a hidden box inside the click,
  so it also works on plain HTTP over a LAN, which has no `navigator.clipboard`. The Clipboard API
  is the fallback.
- Checked in the in-app browser against `--mock-library 20`: the menu opens at the pointer, Copy
  gave the Uploaded value, and Copy All gave all 23 lines. The nox string tests pass.

## 2026-12-16_131000_1797423000 — 1.3.40: copy from the General tab (#34)

- [#34](https://github.com/Balls0fSteel/Rookparcel/issues/34): a right click on the General tab
  now offers Copy (the field under the pointer) and Copy All (every field shown, one
  `Label: value` line each). Win32 had no way to copy: the tab is painted, so it now records each
  field's rectangle while painting. GTK's labels were selectable, but their own menu copied only a
  selection, which needed a drag first; its new menu copies the selected part, or else the whole
  value. The Mac already copies from its selectable fields and is unchanged.
- Two new strings, `GenCopy` and `GenCopyAll`, translated into all 34 languages. No What's New
  page for a menu this small.
- Checked: frontend tests (594), Win32 tests on the Windows ARM64 VM (229, including a new check
  that the fields don't overlap and that Copy All lists them in order), GTK clippy and tests on the
  Ubuntu VM (44), clippy for Windows, Linux GTK and the Mac. Tried by hand in the running apps
  (Windows VM desktop, GTK under Xvfb): the menu opens at the pointer, and Copy and Copy All put the
  expected text on the clipboard.

## 2026-12-15_085844_1797321524 — AlternativeTo listing submitted

- At the owner's request: submitted Rookparcel to AlternativeTo
  (<https://alternativeto.net/software/rookparcel/>), now waiting in the free review queue (paid
  review declined). Listed as an alternative to µTorrent, qBittorrent, Transmission and Deluge.
  Author "DukeCorp1996"; no country, social links or package managers given (none is in an
  official catalogue yet). Add winget and Scoop there once they are in official catalogues.

## 2026-12-15_093850_1797323930 — winget and Scoop tested on Windows; winget-pkgs PR

- On a temporary Hetzner Windows Server 2025 (winget 1.30, Scoop 0.6; deleted after): both
  scopes install, upgrade from 1.3.26 and uninstall; Scoop installs, updates from 1.3.26 (refused
  while Rookparcel runs), keeps settings and associations. Details in the
  [work file](docs/work/winget-scoop.md).
- Problem: winget's install of the unsigned setup stops at SmartScreen ("Windows protected your
  PC") until the user clicks through. Signing is the only fix.
- Fix: `scoop uninstall` left `.torrent` and `magnet:` pointing at a deleted exe; the bucket
  manifest now runs `rookparcel.exe --unregister` on uninstall (tested).
- Opened [microsoft/winget-pkgs#506957](https://github.com/microsoft/winget-pkgs/pull/506957);
  it waits for the owner to sign the Microsoft CLA.

## 2026-12-15_085132_1797321092 — winget-pkgs fork and Scoop bucket

- At the owner's request: forked microsoft/winget-pkgs to `Balls0fSteel/winget-pkgs`, and created
  [Balls0fSteel/scoop-rookparcel](https://github.com/Balls0fSteel/scoop-rookparcel) from Scoop's
  BucketTemplate with the 1.3.39 manifest. The bucket's CI (7 manifest tests, both PowerShells)
  and a manual Excavator run passed. No install on Windows yet; no winget PR yet.

## 2026-12-15_084734_1797320854 — winget and Scoop packaging drafted

- GitHub numbers (14 days to Dec 13): 112 unique visitors, views rising to 100-190 a day; 2,884
  release downloads in all, mostly Windows; 13 stars, none since Dec 6; Neowin and iguru.gr
  referrals. The owner chose winget and Scoop next, and does not want more MSIX work
  (Windows 10 is out of support).
- [Work file](docs/work/winget-scoop.md): winget manifests for 1.3.39 (`DukeCorp1996.Rookparcel`,
  both scopes from the NSIS setup) and a Scoop manifest of the zip, both checked against their
  JSON schemas; `.github/workflows/winget.yml` submits each published release once the owner
  turns it on. Scoop Extras needs 100 stars or 50 forks, so a bucket of our own comes first.
  Not yet run on Windows. No version bump: no program changed.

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

## 2026-12-14_121710_1797247030 — 1.3.34, UPnP renewal recovery

- One lost reply disabled renewals for both protocols. Each mapping now retries independently.
  The Logger shows the protocol, port, failure and retry delay. [Investigation](docs/work/seeding-stall.md).
- Loopback router recovery and cancellation passed. Core tests passed (1,274, 11 skipped).
  The effect on the reported seeding stall remains unconfirmed.

## 2026-12-14_120257_1797246177 — MSIX shell and resume checks

- [Windows 11 ARM64](docs/work/msix.md) passed cold and running shell activation for torrent files and magnets. TCP and uTP resumed in both 1.3.26 and 1.3.32 desktop clients with verified files after MSIX removal.

## 2026-12-14_104023_1797241223 — MSIX candidate and native x64 validation

- Built the unsigned 1.3.32.0 Store candidate locally. The signed prototype shared profiles with 1.3.26 setup in both installation orders on Windows Server 2025. The certification kit passed overall with one optional failure. See [test details and open desktop checks](docs/work/msix.md). No upload.

## 2026-12-14_101144_1797239504 — 1.3.32, Windows MSIX prototype

- [Store GUI](docs/work/msix.md) passed signed install, upgrade, removal and shared named profile tests on Windows 11 ARM64. The ordinary GUI resumed TCP and uTP transfers. Both Win32 builds passed 229 tests each. No submission.

## 2026-12-14_010358_1797206638 — Microsoft Store checklist

- [MSIX requirements](docs/STORE.md) cover the Partner Center handoff, Windows
  tests, licence, privacy and listing materials. The first test needs no account.
  Packaging and certification are pending.

## 2026-12-14_005710_1797206230 — AMD64 Snaps

- Both [1.3.31 packages](docs/work/done/snap-amd64.md) passed native Ubuntu 24.04 checks including local revision changes and rollback. 303 nextest cases and the standalone search helper passed.
- Restored executable modes for all six Snap scripts in clean checkouts.

## 2026-12-14_003919_1797205159 — 1.3.31, headless Snap

- [ARM64 nox](docs/work/done/snap-nox.md) ships a CLI and an opt-in service.
  The Web UI binds to loopback. Login, torrent and file contents survived a
  restart, forced crash, local upgrade and rollback. All 260 enabled nox tests passed.
- Snap builds skip two denied disk type checks. No further nox denials in the
  repeat run. GTK desktop activation passed. Cleared 2.0 GiB of VM build output.

## 2026-12-14_001327_1797203607 — 1.3.30, GTK Snap

- [ARM64 snap](docs/work/snap.md) passed strict confinement startup, magnet forwarding and restart. Both GTK builds passed 43 tests. Private upload stopped at CLI authentication.

## 2026-12-13_232610_1797200770 — Linux distribution options and Microsoft Store readiness

- [Snap, openSUSE and Ubuntu](docs/work/done/distribution-channels.md). Snap supports
  our licence. Public OBS and Launchpad PPAs need exceptions. Cargo 1.85 resolved
  both Linux targets offline with 77 vendored crates. No packages built or uploaded.
- [MSIX](docs/STORE.md) is approved under D46. Only the search helper checks the
  Store flag. Documented how to test shared profiles before relying on an AppData
  exclusion. Archived the 1.3.20 pacing test.

## 2026-12-13_223013_1797197413 — 1.3.29, PayPal and GitHub Sponsors

- All five home pages show both links near the title. Help > Donate and the Web UI now offer both providers directly and keep the project page as the default.
- [Checks](docs/work/done/donation-links.md) passed on Windows, macOS, GTK and the desktop and phone Web UI, along with 45 website tests and 2,182 workspace tests.

## 2026-12-13_220422_1797195862 — 1.3.28, Selected Size (#33)

- The optional Selected Size column sums the files chosen for download. Size now counts all files. Both exclude padding. Progress and Remaining still count whole pieces.
- Saved selections survive a restart. Remote protocol 29 carries the sizes, so upgrade the desktop client and nox together.
- Windows x64 checks exposed a tree view alignment crash. Fixed both callers and made two tests wait briefly for Windows to release their temporary files.
- [Platform checks](docs/work/done/selected-size.md) cover Windows, macOS, Linux, FreeBSD and the desktop and phone Web UI layouts.

## 2026-12-13_200309_1797188589 — Privacy cleanup in archived snapshots

- Redacted private hosts, accounts, machine details and location references. Preserved historical measurements and release times.
- Pinned the four Flatpak captures to `v1.2.102`. They match the original images byte for byte and remain accessible when commit IDs change.

## 2026-12-13_192447_1797186287 — Privacy cleanup in documentation and test tools

- Removed account and signing identifiers, private paths and VM details from active notes. Event times in prose use UTC. VM tools now use local SSH settings and the current test account.
- Replaced peer addresses with per-run labels in the uTP drivers and saved results. Verified all 145 JSON records and checked that transport and timing data stayed intact.
- Retired a Flatpak screenshot showing a local path. Verified the four remaining images against their pinned revisions. Shell and PowerShell checks and simulated VM transfers passed.

## 2026-12-13_190614_1797185174 — 1.3.27, Peer dl. on fast torrents (#32)

- Sampling cumulative bytes removes the fixed ceiling of 31 pieces per five seconds. [Loopback tests](docs/work/done/peer-rate.md) reproduced both reported speeds and verified the fix on a 192 MiB download.
- All 2,178 enabled macOS tests passed, along with macOS and Windows x64 Clippy, Rust 1.85 core checks and formatting.

## 2026-12-13_175804_1797181084 — [1.3.26 published](https://github.com/Balls0fSteel/Rookparcel/releases/tag/v1.3.26)

- [Release checks](docs/work/done/release-1.3.26.md) passed on the tagged commit, including
  all 32 fuzz targets after one package-feed retry. Verified all 15 downloads, the public
  checksum list, both container tags, the wiki in five languages and `stable=1.3.26`.
- The packaged Mac app passed both large-tree cases. Tested Linux ARM64 builds and the
  extracted Flatpak and container programs. Hosted Windows installation, update and
  removal passed. The local Windows guest was unreachable for a full upgrade check.
- Build output was below the cleanup threshold (3.7 GiB plus 1.0 GiB for fuzzing).
  No stale worktrees or build artifacts removed.

## 2026-12-13_171406_1797178446 — Rookparcel 1.3.26

- [Release notes](docs/releases/1.3.26.md) for 1.3.22–1.3.26. The Setup Guide now needs
  only a download folder. Update notices link to the website and the status bar hides
  misleading Auto limits. Windows fixes cover nested checkboxes (#28) and resize trails
  (#29). Large file trees open promptly on Mac. Mac and GTK omit space for absent drives.
- Remote protocol 28 and peer ID prefix `-RP1016-` are unchanged from 1.3.21.

## 2026-12-13_170429_1797177869 — 1.3.26, GTK free space on missing drives

- Add checks the mount under `/media`, `/run/media` and `/mnt` before showing free space.
  An ejected drive could leave the host disk's capacity in the dialog.
- [Desktop checks](docs/work/done/mac-add-tree.md) passed with 50,000 synthetic files
  on Windows x64 and GTK, including a missing drive letter and three temporary Linux
  mounts before and after unmounting. All 2,209 enabled Ubuntu tests passed, as did
  GTK and Windows x64 Clippy and formatting.

