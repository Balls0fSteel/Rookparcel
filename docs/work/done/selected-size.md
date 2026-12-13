# Selected Size in the torrent list (#33)

[Issue 33](https://github.com/Balls0fSteel/Rookparcel/issues/33) asks for the combined
length of the files selected for download. Changing a file priority must update the
row and its sort position, including when a torrent is stopped.

- [x] Reproduce the discrepancy. Two files of 4 KiB and 1 KiB can share one piece.
  Selecting only the first still requires 5 KiB of piece data. The old Size column
  used that transfer counter. Size now shows 5 KiB and Selected Size shows 4 KiB.
  Skipping both gives 0 B selected. Unknown sizes stay blank. Both exclude padding.
- [x] Cache both sums when metadata or priorities change. Keep the piece mask for
  progress, Remaining and completion. Store the lengths in resume data and fill
  missing lengths for older multi-file records in short batches after startup.
  The common case still fits the stopped torrent size budget without an extra allocation.
- [x] Append the optional column to saved layouts and compare unrounded byte counts.
  The shared model covers Win32, AppKit, GTK and the Web UI. The phone view shows
  the chosen size when sorting by it. Remote protocol 29 carries both counts, so
  the desktop client and nox must be upgraded together.
- [x] Add the column heading and What's New entry in all languages and document
  the column in the five wiki guides.

## Windows checks

- [x] Repair a crash uncovered by the x64 column menu test. Thirteen window tests
  aborted when the tree view wrote a 64-bit item through a four-byte-aligned
  rectangle. Both callers now use a shared buffer aligned for either type.
- [x] Account for a short delay before Windows releases an executable after exit
  under x64 emulation. Only the test fixtures retry opening the temporary installer
  copy or moving the portable folder, for up to five seconds. The updater still
  checks the lock and refuses a changed file.

## Validation

- [x] Cover shared pieces, padding, a stopped partial download, restart, an old
  resume record, a remote priority change and a WebSocket update with no change
  in wanted pieces. Check older layouts and sorting of equal-looking sizes.
- [x] Exercise the desktop and phone layouts in headless Chrome with two stopped
  torrents. Check visibility, live reordering, reverse sort, reload, changing the
  phone sort, skipping every file and resizing back to desktop.
- [x] Check formatting, Rust 1.85, Clippy on macOS, Linux and Windows targets,
  the Intel Mac build and six macOS bundle dry-run tests.

| Platform | Enabled tests passed | Doctests passed |
|---|---:|---:|
| macOS arm64 | 2,182 | 3 |
| macOS x86-64 under Rosetta | 2,184 | 3 |
| Linux x86-64 | 2,216 | 3 |
| Linux arm64 | 2,214 | 3 |
| FreeBSD x86-64 | 2,216 | 3 |
| Windows 11 arm64 | 2,429 | 3 |
| Windows 11 x64 under emulation | 2,431 | 3 |

FreeBSD used `cargo test` because its package repository lacked nextest. The other
suites used nextest and `cargo test --doc`. Native Windows Server x64 separately
passed the Web UI file-priority test and seven focused Win32 tests covering columns,
tree redraws, the What's New window and the updater.
