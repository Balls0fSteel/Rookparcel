# Changelog

Recent completed changes, issues and decisions. Timestamps: `YYYY-MM-DD_HHMMSS_<unix epoch>`.

Earlier history: [archive index](docs/archive/README.md), including all 148 original entries from 2026-10-15 through 2026-10-23. Open archived entries only for a specific historical question. Current work: [PLAN.md](PLAN.md).

## 2026-12-17_074959_1797490199 — Microsoft Store on the website

- **Store live:** the Store catalogue lists Rookparcel (publisher B0S, free, 1.3.35, x64).
- **Download page** (all five languages): the Windows card has a "Get it from the Microsoft
  Store" button beside the download, and the Windows section new "Microsoft Store" and "Scoop"
  parts (what the Store edition leaves out, the shared `%APPDATA%\Rookparcel`, the review
  delay; the bucket's two commands); Updating lists both. The home page's Windows line links the
  Store. README too.
- **News:** "Rookparcel is in the Microsoft Store", the first entry that is not a release; the
  news tests now accept word ids for announcements (docs/WEBSITE.md).
- **Status:** winget-pkgs#506957 still waits for a moderator (no change since 2026-12-15). The
  Scoop bucket is unchanged since its arm64 entry. Windows Arm64 files are not released yet (1.3.42
  is unreleased); the Download page lists them by itself once a release has them.

## 2026-12-16_220733_1797455253 — Security checkup

- Reviewed Web UI authentication, request parsing, path policy, URL fetching and update trust;
  no new exploitable issue confirmed. Focused Web UI tests (114) and URL fetch tests (27) passed.
- Corrected SECURITY.md's stale 1.0.x support claim to match the current and maintained 1.2 lines.

## 2026-12-16_160800_1797433680 — Store updates tested; libtorrent check before releases

- **libtorrent check:** AGENTS.md and RELEASING step 0: before tagging, look for a libtorrent
  release newer than the last one triaged in PORTING.md (2.0.16 and 2.1.3 now; none newer on
  2026-12-16) and tell the owner before releasing, since parts may need porting.
- **Store updates:** new `packaging/msix/upgrade-test.ps1`. From the 1.3.35 Store build (x64)
  of a set-up profile to 1.3.42, all three ways Windows applies a Store update passed on the
  Arm64 VM: forced shutdown mid-download (to Arm64), deferred while running (to Arm64, applied
  at the next launch) and closed (to x64). Torrents, category, tags, preferences and settings
  kept; the interrupted download resumed and both files matched. Details: [msix.md](docs/work/msix.md).
- **Store update notice:** already as wanted, no change: Store builds have no update check or
  notice, and Help > Check for Updates opens Rookparcel's Store page.

## 2026-12-16_145042_1797429042 — Arm64 for Scoop now, and for the Microsoft Store (D106)

- **Scoop:** Excavator updates only the architectures a manifest already has, so the live
  bucket (and `packaging/scoop`) got an `arm64` entry now, on 1.3.39's x64 zip (what Arm64 PCs
  got through the fallback); autoupdate moves it to the Arm64 zip from the next release, with
  no hand step. Bucket commit `456e1b1`.
- **winget:** unchanged. The pending first PR (1.3.39) has no Arm64 setup to list, and editing
  it would requeue the moderation; the release workflow's PRs carry arm64 from 1.3.42.
- **Microsoft Store:** `packaging/msix/build.ps1` and `test.ps1` take `-Arch arm64`. The Arm64
  prototype pair passed the full test in both orders on the Arm64 VM ([msix.md](docs/work/msix.md)).
  The next submission should carry both packages; the Store gives each PC its own.

## 2026-12-16_143618_1797428178 — Native Arm64 Windows build (D106, 1.3.42)

- The release builds `rookparcel-<version>-windows-arm64.zip` and `-windows-arm64-setup.exe`
  natively on `windows-11-arm`, with the same install, update and uninstall test as x64, and a
  check that each zip's executables are for the job's machine. CI tests the workspace on
  `windows-11-arm` too. The NSIS script takes `/DARCH=arm64`: that setup refuses a PC that is not
  Arm64. The in-app updater fetches its own architecture's setup. The website keeps x64 as the
  Windows button and links the Arm64 files beside it. winget's PR takes both setups; Scoop's
  autoupdate has an `arm64` entry (the bucket needs it added once by hand, RELEASING step 7).
- Checked on the owner's Arm64 Windows 11 VM: native release build (both executables machine
  0xAA64), all 2,439 workspace tests pass (desktop session), and the release job's setup test
  passes for the Arm64 setup: install, associations, `/UPDATE` restart, clean uninstall. Over SSH
  the restart step fails for lack of a desktop; in the desktop session it passes. NSIS 3.13
  (pinned checksum) is now in the VM at `C:\Tools\NSIS`. Not checked: the Arm64 setup's refusal
  on an x64 PC (no x64 Windows at hand).

## 2026-12-16_142129_1797427289 — Local Debian ARM64 build VM

- Set up the owner's new Debian 13 ARM64 VM for builds: SSH, Rust 1.100 with nextest, GTK 4.18,
  and an amd64 cross toolchain (multiarch GTK and OpenSSL, `qemu-user` for tests). From 1.3.41:
  the GTK and nox release build took 47 s native and 43 s for amd64; the 44 GTK tests passed
  under Xvfb on both. See "Local Linux builds" in AGENTS.md.

## 2026-12-16_141251_1797426771 — rookparcel-nox 1.3.39 public in the Snap Store

- At the owner's request: released `rookparcel-nox` revisions 1 (amd64) and 2 (arm64) to
  `latest/stable` and set the snap to Public. The Store API shows 1.3.39 on stable for both
  architectures (<https://snapcraft.io/rookparcel-nox>). The GTK `rookparcel` stays private,
  waiting for the D-Bus review.

## 2026-12-16_140853_1797426533 — Snap D-Bus review: wait, with a declaration request

- The GTK snap's hold cannot be fixed cleanly: a strict snap owns its session bus name only
  through a `dbus` slot, which the Store grants once by hand. Avoiding it would replace
  GtkApplication's single instance with our own IPC for the Snap build. The owner chose to wait
  for the review. The forum request text and the steps after the grant are in
  [work/snap.md](docs/work/snap.md). No re-upload: it would be held the same way.

## 2026-12-16_140643_1797426403 — Snap 1.3.39 uploaded privately

- At the owner's request, with their upload-only login: uploaded the four tested 1.3.39 snaps,
  with no channel release. `rookparcel-nox` revisions 1 (amd64) and 2 (arm64) are ready to
  release. `rookparcel` revision 1 (amd64) waits for Canonical's manual review of the session
  D-Bus name; revision 2 (arm64) waits behind it. Both snaps stay private until released to a
  channel and set to Public ([work/snap.md](docs/work/snap.md)).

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
