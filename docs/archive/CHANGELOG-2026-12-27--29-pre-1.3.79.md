# Changelog, 2026-12-27 through 2026-12-29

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
