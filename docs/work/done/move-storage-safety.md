# Move Storage safety (1.3.72, D121)

## Goal

Keep user files, folders and the last usable copy safe during Move Storage,
including a cancellation, a failed move and changes made during a long copy.
Keep the existing overwrite choice for normal moves. This covers Set Download
Location and moving completed downloads, including the hidden part file.

## Checks and recovery

- Inspect the source and destination names before transferring anything.
  Check the save roots, intervening folders and regular files. Reject redirected
  parents, unexpected links, special files, mismatches with known records and
  overwrites that would consume another payload or relocated file.
- A move requested for older or unverified files can use a fresh snapshot of
  those paths. This protects against changes during the move. It cannot say
  what was at the path beforehand. Moving the file gives it no new permission
  for [Delete Data](delete-data-review.md).
- `AlwaysReplaceFiles` can replace a regular file present and unchanged since
  the first scan. Park it under a unique sibling `.rp-move-*.bak` until the
  batch succeeds. For `.!ut` and `.!qB`, defer removing a displaced plain name.
  Respect other naming variants for `DontReplace` and `FailIfExist`. Never
  overwrite an unrelated hidden part file or adopt it for future writes.
- On a different volume, create a private `.rp-move-*.tmp` exclusively, copy
  and flush it, and install it without overwriting an occupied name. Check all
  transfers before cleanup. Check both ends again before removing a duplicate.
  A cancellation during copying also has to account for a missing original.
- On failure, reverse the steps in order from last to first. Restore a rename
  or a backup only if its recorded identity still matches and the former name
  is vacant. Only discard a copy if the unchanged original still exists.
  If recovery cannot safely proceed, keep the files and log the relevant paths.
  If a rename cannot be undone, retire the old name even if someone put a hard
  link to the same file there. Persist this change even after failed moves.
- Only prune known, empty folders below the save root that held transferred
  files. During rollback prune only empty folders made by this move. Never
  search the tree or run the Finder and Explorer metadata pass during a move.
  Quit Now warns that both folders may contain files. The warning has a new
  key so an older cached translation cannot promise that copies will be deleted.

## Review and platform findings

- An independent review found a plain-name and partial-name overlap that could
  consume the last link to a file. Reject displaced names sharing any source
  identity. The review also called for flushing the actual Windows copy handle.
- Windows pins each parent, opens the file without write or delete sharing,
  and renames by handle without replacement. A successful NTFS rename may
  change the creation time. Read it on the checked handle. NTFS can also
  report success when the destination already links to the same file, so
  explicitly reject an occupied name while holding that handle. Keep a
  duplicate of the `CopyFileExW` destination handle through the final flush.
- Unix opens each parent relative to the preceding directory without following
  links. Use exclusive rename on macOS and Linux, or an exclusive hard link
  and checked unlink where necessary. Never fall back to overwriting rename.
- The Mac FAT32 and exFAT test volumes supported neither exclusive rename
  nor hard links. Use exclusive creation at the actual destination, including
  on the same volume. This requires space for the copy and a vacant name.
  Learn an empty exFAT file's new identifier after first allocation only
  through the matching open file. If a Mac resource fork contains data, copy
  and check it on APFS or HFS+. Refuse a byte copy to other filesystems that
  could lose the resource fork or collide with a separate AppleDouble file.

## Limits

The checks compare file identity, size and modification time without hashing
the torrent again. An in-place edit preserving those values can escape detection,
particularly on filesystems with coarse timestamps. Unix does not combine the
last name check with rename or unlink in a single operation. Concurrent
changes can leave extra copies. A crash or forced process termination can
also interrupt recovery. Check both locations and the log before retrying.

## Verification

- All 2,395 enabled macOS workspace tests and all three doc tests passed.
  The 29 move-safety tests passed 20 consecutive runs each. Rosetta passed
  213 disk, session, library and resume tests.
- Debian ARM64 passed 213 focused tests, six transfers and ten moves,
  including an extra round trip to a different filesystem. Debian x86-64
  passed 39 move and copy tests.
- Windows ARM64 and x64 each passed 215 focused tests, including the NTFS
  hard-link regression and junctions. ARM64 also passed six transfers and
  ten integration moves. Forced copies exercised the Windows copy path.
  The manual real-drives test stayed disabled on each platform.
- All 43 local daemon cases passed. The native and qBittorrent-compatible APIs
  covered v1, v2 and hybrid torrents, Move Storage followed by Delete Data,
  changes during live moves, backup recovery paths, and hard-link protection
  through a restart and recheck. Resource forks survived transfers to APFS
  and HFS+. Transfers to FAT32 and exFAT kept the originals with their forks.
- The Mac disk-image tests covered both directions of cross-volume moves,
  active and stopped torrents, empty files, part files and collisions.
  All ten move integration tests also ran on FAT32 and exFAT.
- Passed Rust 1.85, formatting, native and cross-target Clippy, workspace and
  fuzz Clippy, the Flatpak source check and all 93 language table checks.
  The Mac app and daemon built. Existing stub dependency and unrelated
  rustdoc link warnings are tracked in the plan.
