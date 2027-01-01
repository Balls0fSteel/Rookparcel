# Changelog

Recent completed changes, issues and decisions. Timestamps: `YYYY-MM-DD_HHMMSS_<unix epoch>`.

Earlier history: [archive index](docs/archive/README.md), including all 148 original entries from 2026-10-15 through 2026-10-23. Open archived entries only for a specific historical question. Current work: [PLAN.md](PLAN.md).

## 2027-01-02_000348_1798844628 — Search Console

The Pages build now adds Google’s verification tag to the root homepage from a repository variable. Tests cover its scope, omission and malformed input.

## 2027-01-01_233907_1798843147 — Search pages and Linux benchmarks

Added [guide indexes and a Transmission comparison](docs/work/done/search-pages.md) in five languages, canonical links and a 78-page sitemap. Updated the qBittorrent pages with [16 verified runs](docs/BENCHMARKS.md). All 52 site tests, the strict build and 224 browser checks passed. The update manifest is unchanged.

## 2027-01-01_225837_1798840717 — Homepage and switching guides

Reworked the README and five homepages. Added [seven guides in five languages](docs/work/done/site-guides.md) covering migration, performance, gaming and home servers. Fixed Windows links that offered only Arm64 when GitHub listed it first. All 50 site tests, the strict build and 120 browser layout checks passed.

## 2027-01-01_113912_1798799952 — Store submissions for 1.3.78

- Microsoft accepted both Windows packages for certification with automatic publication. Kept the English listing and all 92 package languages.
- Verified [rookparcel-nox](https://snapcraft.io/rookparcel-nox) 1.3.78 on stable for amd64 and arm64. The [GTK uploads](docs/work/snap.md) are blocked by the earlier review.

## 2027-01-01_025035_1798768235 — Rookparcel 1.3.78 published

- [GitHub](https://github.com/Balls0fSteel/Rookparcel/releases/tag/v1.3.78) published batch review and storage fixes on 2027-01-01 at 01:46 UTC. Upgrade remote clients and servers together for protocol 32.
- All 43 checks and 18 release jobs passed. Verified 20 public assets, the updater, five site and wiki editions, Docker latest and Scoop. Corrected the WinGet PR. [Package tests and remaining Store and Snap steps](docs/work/release-1.3.78.md).
- Removed 46.4 GiB of Cargo build output and 232.7 MiB from fuzz after release.

## 2027-01-01_020930_1798765770 — FreeBSD folder checks and language order (1.3.78)

FreeBSD returns EMLINK when a link blocks directory traversal. Delete Data now skips that path without a spurious error. Reordered 45 language tables without changing their text. The 1.3.77 candidate stopped before tagging. See [1.3.78](docs/releases/1.3.78.md).

## 2027-01-01_015804_1798765084 — Rookparcel 1.3.77 release candidate

Since 1.3.67, all four clients support batch review, including remote sessions on protocol 32. Delete Data, Move Storage and automatic torrent moves protect changed files. See the [release notes](docs/releases/1.3.78.md).

## 2026-12-31_164109_1798731669 — Large batches and interrupted remote sessions (1.3.77)

- The Web UI stops on connection loss, offers Reload for interrupted previews and keeps the remaining choices for explicit confirmation after login. Native clients group repeated errors into a count and example.
- Fixed clipped Mac translations and Windows scaling of the Add dialogs. Kept desktop reconnect behavior and the remote protocol unchanged.
- [Real engine walkthroughs](docs/work/done/batch-add.md) with 1,000 inputs per client, competing sessions, connection loss, dark mode and scaled layouts. Workspace tests passed (2,419 passed, 18 ignored). The final browser checks also covered a 500-file reload and expiry during a 52-file submission.

## 2026-12-31_161741_1798730261 — Batch review walkthroughs (1.3.76)

- Fixed hidden Skip hash check warnings on Windows, GTK and the Web UI. Made the Windows dialog resizable, kept GTK row actions and Priority visible, and made browser conflicts readable at phone width.
- Remote lists show server holds. Desktop editors omit local free space for server paths and distinguish missing or replaced input files from connection failures.
- [Walkthroughs](docs/work/done/batch-add.md) with 52–60 files covered local and remote desktops, concurrent browser logins and a real loopback engine. Workspace tests passed (2,418 passed, 18 ignored), as did formatting and Clippy.

## 2026-12-31_151231_1798726351 — macOS batch review (1.3.75)

- Let the name column absorb width changes so narrow windows still show holds and skipped reasons. Keep the Skip hash check warning visible when More options is collapsed and when a checked individual draft enables it.
- [AppKit walkthrough](docs/work/done/batch-add.md) on macOS 26.6.2 with 52 and 60 inputs. Verified one held torrent in each run, custom labels, cancellation and resizing. Mac and frontend tests and Clippy passed.

## 2026-12-31_145259_1798725179 — Batch torrent additions (1.3.74, D123)

- [One review per group](docs/work/done/batch-add.md) in Win32, macOS, GTK and the Web UI. Added GTK file drops and a separate batch preference. Individual edits inherit unchanged fields. Skipped files stay visible and strong warnings stay on hold.
- Remote protocol 32 adds server previews and conditional adds. Upgrade desktop clients and servers together. The peer ID is unchanged.
- Passed 2,416 workspace tests, 255 Windows tests and 52 GTK tests on Debian. A Windows layout test caught a clipped Tamil label. Corrected it and reran all languages. Muted Chrome covered 53 inputs, phone drops and login recovery. Two remote clients confirmed a competing add preserves the original torrent. Additional server preference and invalid input checks passed.

## 2026-12-31_134933_1798721373 — WinGet

- Confirmed 1.3.39 in the Windows catalog. Validated and [submitted 1.3.67](https://github.com/microsoft/winget-pkgs/pull/523240) for x64 and Arm64. Enabled automatic submissions for future releases.
- Published README, download and wiki instructions. All 49 site tests passed. Checked both commands on all five live download pages.

## 2026-12-31_091850_1798705130 — Protect automatic .torrent moves and watched files (1.3.73)

- [Automatic .torrent moves](docs/work/done/torrent-copy-safety.md) use the checked operations from Move Storage (D122). Keep edited files, refuse overwrites and check both copies before removing a duplicate. Apply current daemon save roots to both folders.
- Watch-folder cleanup checks the file actually loaded and keeps both files if the `.loaded` name is taken. Mac FAT and exFAT writes expose their final IDs and timestamps before close.
- Both new daemon regressions failed on 1.3.72. All 2,404 enabled macOS tests and three doc tests passed, plus 228 repeated checks, 47 local daemon scenarios and focused tests on Windows and Linux ARM64 and x86-64.

## 2026-12-30_235631_1798671391 — Protect files during Move Storage and rollback (1.3.72)

- [Move Storage](docs/work/done/move-storage-safety.md) checks both locations before removing a copy or replacing an existing file (D121). Keep changed files and the last usable copy. Preserve displaced destinations until the batch succeeds and log paths if recovery is blocked.
- Include hidden part files, incomplete names and directory identities. Protect reoccupied hard links through restart and recheck. Warn that cancelling a move can leave files in both folders.
- All 2,395 enabled macOS tests and three doc tests passed. Verified 580 repeat runs, 43 local daemon scenarios, Windows and Linux ARM64 and x86-64, Mac APFS, HFS+, FAT32 and exFAT volumes, and 93 language tables.

## 2026-12-30_224712_1798667232 — Protect user folders and extra links during Delete Data (1.3.71)

- [Safety review](docs/work/done/delete-data-review.md) (D120). Clean up only the exact folders Rookparcel created or that held fully verified original data at the first check. Keep replacements, unverified empty files and extra hard links, including after restarts and rechecks.
- Record the original name and parent identities. Reject redirected paths and unexpected write lengths. Protect user files during incomplete-file renames, temporary exports and failed Unix copies.
- All 2,366 enabled macOS workspace tests and three doc tests passed. Verified on macOS, Linux and Windows on ARM64 and x86-64, in 33 daemon scenarios and in 1,200 stress test runs. An upgrade from 1.3.70 kept unverified files and logged why.

## 2026-12-30_212016_1798662016 — Keep changed and unverified files when deleting torrent data (1.3.70)

- [Delete Data](docs/work/done/delete-changed-files.md) compares local file IDs, sizes and modification times without rehashing (D119). It keeps and logs changed files and older downloads missing a record. A successful file check can establish one.
- Record files on creation, follow writes and moves, and exclude these records from imports and backups. Drop buffered writes when deleting an active torrent. Folder cleanup leaves preserved files alone.
- All 2,344 enabled macOS workspace tests and three doc tests passed. Checked Debian and Windows ARM64 and x64, 20 local Web UI and API cases and an upgrade from 1.3.69.

## 2026-12-30_190020_1798653620 — Clean up Finder and Explorer metadata on all platforms (1.3.69)

- Delete Data removes folders left with any combination of `.DS_Store`, `Thumbs.db` and `desktop.ini`. It keeps the save folder, unlisted subfolders and metadata beside other entries. It respects plain files kept beside partial downloads.
- Fixed deletion through a replaced parent folder. Unix uses the already locked `libc` directly for directory-relative operations. Windows checks handles and can remove read-only Explorer folders without changing their attributes. [Scope and checks](docs/work/done/torrent-folder-cleanup.md).
- Verified deletion on macOS, Debian and Windows ARM64 and x64. All 2,331 enabled macOS workspace tests, three doc tests and 12 local Web UI and API cases passed.

## 2026-12-30_182000_1798651200 — Remove torrent folders containing only `.DS_Store` (1.3.68)

- Delete Data now removes Finder’s `.DS_Store` and its folder when that regular file is the only entry left. Cleanup works from the deepest folder up and stops before the save folder. Any other remaining file or subfolder keeps both in place.
- Reproduced the leftover folders on 1.3.67. The deletion tests passed on macOS, Debian and Windows, including link checks on Unix. All 2,319 enabled macOS workspace tests and six local Web UI and API checks passed, covering v1, v2, hybrid and ordinary Remove.

## 2026-12-30_120449_1798628689 — Apple notarization still blocked (code 7000)

- At the owner's request, built 1.3.67 from its tag, signed it with the Developer ID and submitted it. Apple rejected it with code 7000, "Team is not yet configured for notarization", and listed no issues. [Details and next step](docs/work/macos-homebrew.md).
- `packaging/macos/notarize.sh` now repeats the signing and submission. `Rookparcel.entitlements` allows Apple events, which the hardened runtime otherwise blocks: Auto Shutdown needs them. A real sleep or shutdown from a signed build is untested. Published builds are unchanged.

## 2026-12-30_094923_1798620563 — Rookparcel 1.3.67 Microsoft Store packages

- Built the x64 and Arm64 packages from the released program sources. Fixed the Store resource declarations after Windows rejected `ckb`, `ha` and `uz` at registration. The metadata test covers the 92 Store tags and all 93 app languages.
- [Windows 11 validation](docs/work/msix.md) passed 259 selected tests per architecture, four TCP and uTP transfers and all six shared-profile update scenarios from 1.3.35. Added and passed private-profile upgrades on both architectures. The Store submission and manual publication are separate.

## 2026-12-30_090120_1798617680 — Scoop updated to 1.3.67

- [Excavator updated the bucket](https://github.com/Balls0fSteel/scoop-rookparcel/commit/68ecb3643ce4066334344f56bcddd2383955701b) on 2026-12-30 at 06:51 UTC. Both Windows ZIP URLs and SHA-256 digests matched the verified x64 and ARM64 downloads.
- At 08:00 UTC the [Microsoft Store catalogue](https://displaycatalog.mp.microsoft.com/v7.0/products/9P2XGGT0T8D3?market=US&languages=en-US) still offered 1.3.35.0 for x64 only. The 1.3.67 release workflow excludes Store submissions.

## 2026-12-29_235333_1798584813 — Rookparcel 1.3.67 published

- [GitHub](https://github.com/Balls0fSteel/Rookparcel/releases/tag/v1.3.67) marked 1.3.67 stable on 2026-12-29 at 22:28 UTC. Closed [#46](https://github.com/Balls0fSteel/Rookparcel/issues/46). Name, Size and Priority sort the Add dialog on Windows, macOS, Linux, FreeBSD and the Web UI.
- All 43 checks on the tagged commit and all 18 release jobs passed. Verified 20 public downloads, the updater, five site and wiki editions, news feed and Docker `latest` on both architectures. [Package checks and limitations](docs/work/done/add-sort.md).
- At publication Scoop listed 1.3.65 on both architectures. The winget workflow skipped submission and the 1.3.39 PR was still open. The nox Snap listed 1.3.39. Microsoft Store and Snap uploads remain separate. No Flathub submission was found.
- CI and FreeBSD passed on the website update after a Windows ARM64 rerun. Tracked an intermittent remote session timeout in [BACKLOG](docs/BACKLOG.md#validation-and-development-environment). The nox HTTPS and remote file-priority tests each passed 100 local repeats.

## 2026-12-29_224733_1798580853 — Check file identity during a Unix rename

- Ubuntu CI caught the instant between linking the completed file and removing its
  `.!ut` name. The transfer test now checks that both names refer to one file and
  still requires the old name to disappear and the final bytes to match.
- Confirmed with hard links and separate copies on Debian and macOS. All 82 Web UI
  integration tests passed on both. Only the test changed.

## 2026-12-29_221842_1798579122 — Check the Flatpak crate list offline (1.3.67)

- The 1.3.66 tag passed all 43 checks. Its release stopped before the draft when the
  Flatpak source generator download hit a rate limit and the fallback lacked nine crates.
- Generate the vendored sources directly from Cargo.lock. CI and the release builders
  now reject stale lists without downloading a generator. No application code changed.

## 2026-12-29_215624_1798577784 — Sort files in Add New Torrent (#46, 1.3.66)

- The Add window showed headers but ignored clicks. Name, Size and Priority now sort
  within each folder in Win32, GTK, AppKit and the Web UI. Click again to reverse the
  order, then once more to restore torrent order. File choices follow the files.
- Reproduced on 1.3.65 on Windows x64 and ARM64. The regression passed on both.
  Passed 2,315 macOS tests, 2,355 Debian tests, 50 x86_64 GTK tests under emulation,
  78 browser accessibility checks and both 5,000-file Mac dialog runs.
- Linux and FreeBSD CI start a virtual display for the GTK test. Fixed the Clippy
  warning in the closing window's progress calculation. [Release checks](docs/work/done/add-sort.md).

## 2026-12-27_234244_1798411364 — Rookparcel 1.3.65 published

- [GitHub](https://github.com/Balls0fSteel/Rookparcel/releases/tag/v1.3.65) marked 1.3.65 stable on 2026-12-27 at 22:39 UTC. Per-torrent Auto Shutdown (#44), IP filter logging (#42) and remote protocol 31. Update the desktop and nox together.
- The release job stopped at the 25th state icon. CI now builds both packs and checks declarations without a fixed count. Published the CI packs with the original tagged binaries. All 20 digests and 19 checksums matched.
- Verified the updater, all five download pages and wiki editions, news feed and Docker latest for amd64 and arm64. [Package checks and limitations](docs/work/done/release-1.3.65.md).
- Store and Snap submissions remain separate. The winget workflow skipped submission and the 1.3.39 PR was still open. Scoop listed 1.3.60.
- Post-tag CI on main flagged an existing Clippy warning in the closing window. The tagged commit passed all 43 pre-release jobs.
