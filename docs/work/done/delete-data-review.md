# Delete Data safety review (1.3.71, D120)

Protect user files, links and directories when deleting a torrent with its data.
Keep cleanup of empty and metadata-only folders. Use disposable fixtures for all checks.

- [x] Get an independent review of the deletion and history code.
- [x] Reproduce credible risks and add regression tests.
- [x] Preserve new entries and unverified files without hashing the download at deletion.
- [x] Verify on the supported desktops and through both daemon APIs.

## What qualifies for cleanup

Rookparcel can remove a folder below the save directory if it created that exact
folder, or if the first full check found and verified all the original nonempty
payloads under it. The latter is the owner's explicit choice for existing seeds.
A successful check proves the data matched but cannot tell us who made the folder.
An empty folder, a quick resume, missing data and a later recheck cannot establish
this permission. A later check can still verify files for deletion. There are no
pieces covering an empty file, so keep it unless we recorded creating it.

Remember each directory's identity against its original path. Compare every parent,
including the chosen save folder's target. A replacement in the same place fails
this check even if it contains files with the right names or a hard link to an
original file. Never remove the save folder or a relocated file's outside parent.
Keep a directory if its identity or creation time is unavailable.

Remove known payloads first. Inspect only the immediate entries of eligible
directories, deepest first. A regular, single-link, unlisted file called
`.DS_Store`, `Thumbs.db` or `desktop.ini` counts as metadata on all platforms.
The Explorer names also match other ASCII capitalizations. Leave the metadata
beside any other entry, even an empty directory or a broken link. Never recursively
delete a tree. The filesystem checks that the folder is empty at removal.

## Findings and changes

- The independent review found that recording every ancestor of a known file
  could adopt a pre-existing or replaced directory. Record exclusive directory
  creation separately from observation. Snapshot first-check candidates before
  initialization and require a complete read and matching identities throughout.
- After a failed write or a concurrent edit, the old code could accept an
  unexpected file length. Invalidate the record on failure, check the final
  length after concurrent writes and serialize the first writable open of each
  file. This also covers partial downloads and the hidden part file.
- A retargeted save link or relocated parent could redirect removal. On Unix
  descend by directory descriptor with no-follow opens, hold the checked file
  open and repeat the no-follow stat immediately before unlink. On Windows pin
  parents, reject reparse points below the save folder and delete via the checked
  handle with write and delete sharing disabled.
- Use full-width volume and file identifiers, including Windows 128-bit IDs.
  Compare birth times where available to reduce the risk of recycled IDs.
- Further tests exposed alternate names for the same file. Bind each record to
  one path. A partial-name probe or interrupted rename cannot transfer permission
  to a second hard link. Remember payload identities during cleanup so that a
  surviving link named like metadata cannot turn into junk after the original
  is unlinked. A forced recheck using an alternative name cannot transfer
  the original permission either. If rename recovery retired the original,
  retain its ID without granting deletion of any remaining name.
- Do not borrow permission from a previous add's still-open part file. Create
  export temporaries exclusively, skip existing names and check identity before
  failed allocation or export cleanup. A move onto the same location keeps the
  original records. An interrupted Unix copy cannot unlink a destination it
  never opened or one replaced before cancellation.

## Local records and limits

The [file checks from D119](delete-changed-files.md) still apply. In local resume
data, `rp-file-marks-v2` holds 56 bytes per file and one slot for the part file.
`rp-folder-marks` holds 48 bytes per observed directory, including a cleanup flag.
Its presence records that the first check ran, even if no directory qualified.
The path key uses the first eight bytes of SHA-256 over a normalized path,
with zero reserved for the part file and payloads whose names were retired.
Delete Data never hashes the download. It ignores older records, keeps
unverified files and logs the reason. Backups and imports convey no local
permissions.

A personal file deliberately given one of the three unlisted metadata names
is indistinguishable by name. An edit preserving the same identity, size and
modification time can go undetected, particularly during another write or on
filesystems with coarse timestamps. Unix cannot make the final stat and unlink
one atomic operation. These checks reduce accidental loss without promising
protection against a process racing every filesystem operation.

## Verification

- All 33 local daemon cases passed for v1, v2 and hybrid torrents, including
  the native Web UI API, the qBittorrent-compatible API, empty placeholders,
  hard links under metadata names, repeated rechecks after a partial-name
  change and removal without data.
- A profile upgraded from 1.3.70 kept unverified files and logged why. A recheck
  allowed deletion of matching files and preserved the original pre-existing folders.
- Twelve disk, creation, copy and rename tests each passed 100 consecutive runs.
- macOS passed all 2,366 enabled workspace tests, three doc tests, Rust 1.85,
  formatting, workspace and fuzz Clippy and the Flatpak source check. The
  Intel macOS test binary also passed 184 focused tests under Rosetta.
- Debian ARM64 passed 185 disk, session, library and resume tests, six transfer
  cases and ten moves. Linux x86-64 passed 48 focused tests.
- Windows ARM64 and x64 each passed 189 focused tests, including the junction
  cases. ARM64 also passed six transfers, all ten moves and Clippy. The manual
  real-drives test stayed disabled on each platform.
