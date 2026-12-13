# Changelog

Recent completed changes, issues and decisions. Timestamps: `YYYY-MM-DD_HHMMSS_<unix epoch>`.

Earlier history: [archive index](docs/archive/README.md), including all 148 original entries from 2026-10-15 through 2026-10-23. Open archived entries only for a specific historical question. Current work: [PLAN.md](PLAN.md).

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

## 2026-12-13_165852_1797177532 — Homebrew release stopped

- Apple rejected the [verified test DMG](docs/work/macos-homebrew.md) again with code 7000.
  The team still lacks notarization access. Both logs matched the checksum and listed
  zero artifact issues. Stopped after the approved retry without publishing.

## 2026-12-13_164535_1797176735 — 1.3.25, Mac Add window freeze

- Add and Files now put the outline in its scroll view before loading rows. AppKit could
  create cells for the entire tree and spend minutes removing them. Add also skips the
  initial expansion when folders start closed and omits free space for a missing volume.
- [Mac VM checks](docs/work/done/mac-add-tree.md) reproduced the freeze on local storage
  in 1.3.21. The fix passed with 50,000 synthetic files and after ejecting a test volume.
- All 2,177 enabled tests passed after fixing a race in the disk-cache test (50 repeats).
  Mac Clippy on both architectures, Rust 1.85 check and formatting passed. Archived 1.3.18.

## 2026-12-13_141809_1797167889 — Windows seeding investigation (#30)

- Started two [48-hour tests](docs/work/seeding-stall.md) on Windows 11 with the released
  1.3.21 nox. Both served repeated, byte-checked local downloads. One also joined the
  Arch Linux and Ubuntu Server swarms and records peer interest and upload totals per ISO.
  The reported stall remains unconfirmed.

## 2026-12-13_134627_1797165987 — 1.3.24, Win32 file tree clicks (#28)

- Add New Torrent now lets Windows query the row indent during hit testing. Clicking a nested
  check box could fold the folder or do nothing. Add and Files now show clickable arrows
  next to folders unless a filter holds them open.
- [Regression checks](docs/work/done/file-tree-clicks.md) passed on Windows 11 ARM64
  (228 passed, 3 ignored) and x64 (both tree tests, light and dark Add dialog). Windows x64
  Clippy and formatting passed. Verified direct clicks on macOS, GTK and the Web UI.

## 2026-12-13_132652_1797164812 — 1.3.23, Win32 resize trails (#29)

- Dragging the Details divider could leave copies of the scrollbar and tab borders until the
  mouse stopped. Both dividers and window resizing now finish pending paints after layout.
- The [resize test](docs/work/done/win32-resize.md) compares 95 frames with fresh repaints.
  All test windows now use the app's panel redraw styles, fixing a test-order failure on Speed.
- Windows 11 ARM64 VM, 227 passed and 3 ignored. The test also passed three times at
  1920×1200. Windows x64 Clippy passed. Archived the 1.3.17 entry.

## 2026-12-13_102858_1797154138 — Build output cleanup

- `target/` had reached 233 GB, about 200 GB of it Windows `.pdb`/`.exe` build output
  from the old PC. Ran `cargo clean` and removed 26 stale agent worktrees
  (their fuzz corpus and the fake-check trial package moved to `fuzz/corpus` and `dist/`).
- `.cargo/config.toml` now turns off incremental builds. AGENTS.md "Disk space" adds a
  junk check after each release.

## 2026-12-12_182156_1797096116 — Apple notarization blocked by team setup

- Apple rejected the test DMG with code 7000. The log matched the uploaded checksum
  and listed no artifact issues. [Support steps](docs/work/macos-homebrew.md).

## 2026-12-12_163341_1797089621 — Mac test DMG submitted to Apple

- Verified the approved image checksum and submitted it for notarization.
  Apple reported In Progress after 15 minutes. [Resume the submission](docs/work/macos-homebrew.md).

## 2026-12-12_161605_1797088565 — Mac Developer ID signing

- Verified the certificate against the original key and request. Signed the universal
  1.3.21 development app and [test DMG](docs/work/macos-homebrew.md). Verified the
  mounted copy and restored keychain settings. Notarization awaits upload approval.

## 2026-12-12_113600_1797071760 — Test timing validation

- [Ubuntu and Windows measurements](docs/work/done/test-time.md). Ubuntu median fell from 60.46 to 53.99 s with the same six tests started early. All six valid runs passed the same 2,208 tests.
- On a shared Windows VM, 17 of 20 release test binaries ran no ignored cases. Building three targets plus doctests took 440 s versus 1,152 s once. Both passed the same 11 cases. Keep full CI coverage pending a guard for new tests.

## 2026-12-12_104126_1797068486 — Test timing investigation

- [Measurements and reproduction](docs/work/done/test-time.md). Starting six long tests early cut local median wall time from 53.26 to 43.14 s. All 2,176 enabled tests passed in both orders. One default-run leak warning did not repeat in 50 focused runs.
- A Web UI fixture experiment saved 4.92 s in isolation. Timed three headless Mac VM launches and checked regression detection in temporary copies. Windows release test compilation dominated CI. No test, runner or workflow changes.

## 2026-12-12_090637_1797062797 — 1.3.22, simpler setup, update links and Auto

- The opening page asks only for the download folder. Finish keeps other settings. Advanced opens the remaining pages, including moving completed downloads on the disk page.
- Update links open the website download page. Windows installer downloads and verification are unchanged. Site navigation links to Discussions as Forum.
- Desktop and Web UI omit Auto download caps above twice current traffic or at least as high as a configured limit. Cached writes and file gaps can produce large caps. Disk pacing and diagnostics are unchanged.
- 48 frontend, six nox and 44 website tests passed. Checked macOS and nox builds and cross-checked Windows including test code. Native windows, GTK build and SD card untested. [Test timing investigation](docs/work/test-time.md) planned.

## 2026-12-12_005111_1797033071: Mac signing preparation

- Both 1.3.21 GUI architectures built. Created a private key and certificate request outside Git.
  Apple returned HTTP 403 on issuance. [Account Holder step and plan](docs/work/macos-homebrew.md).

## 2026-12-11_230406_1797026646: 1.3.21 published

- **Published:** <https://github.com/Balls0fSteel/Rookparcel/releases/tag/v1.3.21> (17 files,
  `SHA256SUMS` checked), the container image `:1.3.21` and `:latest`, the website's news
  entry, `update.txt` at `stable=1.3.21`, and the GitHub wiki (65 pages, five languages).
- **Tried before publishing:** the macOS dmg (universal, signed ad hoc, `LSMinimumSystemVersion`
  26.0, `--version` 1.3.21) and nox tarball here; the release job's Mac and AppImage start
  pictures; the Linux aarch64 tarball and both AppImages (Ubuntu VM: `--version`, and the GTK
  AppImage started over a 1.3.3 settings file showed What's New); the Windows zip on the ARM64
  VM (nox `--version`, the GUI over a 1.3.3 settings file showed What's New). The installer was
  checked by the release job only; Docker by its build and start in the job.
- **Note:** What's New names the internal versions (New in version 1.3.16, 1.3.15, ...), which
  were never released on their own, as the wiki's "New in" markers do (D37).

## 2026-12-11_220225_1797022945: 1.3.21, the release is 1.3.21: a language test raced the others on CI

- **Found by CI on `main` (Windows):** 15 Win32 tests failed with texts in Czech, Danish,
  Hungarian and others: two tests that walk every language (Expand / Collapse All in the Add
  window, Preferences' When Adding group; 1.3.11-1.3.12) switched the process's language while
  the other tests ran beside them. The VM runs had used one thread, which hid it.
- **Fixed:** `lang::for_this_thread` gives one thread its own language (the texts, the help,
  the code and right to left), and the two tests use it; a test checks that other threads keep
  theirs. Win32 226 passed twice in parallel on the Windows VM.
- **Release:** the version is 1.3.21; notes (`docs/releases/1.3.21.md`), Flatpak metainfo,
  README and the wiki's version lines follow. Everything in the 1.3.20 entry stands.

## 2026-12-11_214321_1797021801: release 1.3.20 (1.3.4-1.3.20 since 1.3.3)

- **Release:** 1.3.20 is the release of 1.3.4-1.3.20: disk pacing and in-order downloads
  (D103), FAT32's 4 GB limit (D104), What's New (D105), detail table columns (#24), status-bar
  limits, Done bar colours and the Comment line (#21, D99, D100), Expand / Collapse All (#22,
  D102), the Web UI password from outside the Web UI (D101), movable Web UI dialogs, the Win32
  fixes for #23 and #25, menu letters, and the release review's fixes. Notes in
  `docs/releases/1.3.20.md`; Flatpak metainfo, README and the wiki's version lines (five
  languages) at 1.3.20. Remote protocol 28 (was 26 in 1.3.3). `PEER_ID_PREFIX` stays
  `-RP1016-`: no change of what goes over the wire (the pacing only changes how fast, the
  in-order picking is opt-in and within the rarest-first rules).
- **Changelog:** 1.3.13-1.3.14's entries archived.

## 2026-12-11_212635_1797020795: 1.3.20, the pacing run on the test SD card

- **Ran:** `lt-swarm download-disk --trace` on the owner's 512 GB SD card (FAT32, USB reader),
  1 GiB, four local seeds, 21 runs, 1.3.19 against 1.3.17 (built from `52c67c34`) in turns,
  and the internal SSD. Figures in DISKIO.md "Part B as built".
- **Found and fixed:** 1.3.18's change to when a drive counts as behind (two batches unsynced
  instead of more than one) let the cap go while a sync ran; the card then stalled again (at
  20 MB/s: 128 s, and 104 s with the old test restored). Taken back, with why in the code.
- **Result:** in order 57 s at 40 MB/s and 82-86 s at 20 MB/s (best so far); part A alone the
  same as 1.3.17 within the card's spread (the start's zero-filling, 14-56 s, decides the
  totals); unpaced runs still sat up to 46 s at 0 MB/s, paced at most 12 s; no peer ever
  dropped; the SSD unchanged. The card holds only what it held before (the bench folder went).
