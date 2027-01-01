# Automatic .torrent moves (1.3.73)

Keep a stored or watched file safe when another program changes a name or
edits the file. Preserve the existing folder settings and numbered names.

- [x] Trace both paths and compare other clients.
- [x] Use the checked rename, copy and removal operations from Move Storage.
- [x] Exercise edits, collisions, links, duplicate files and cross-volume moves.
- [x] Test real completions and restarts through the daemon.

## Behavior

- An info-hash identifies a download. It does not cover the whole `.torrent`.
  Keep the folder and file IDs, length, exact modification time and SHA-256
  of the bounded metadata in memory. Carry that record from creation or
  reading to completion. The downloaded files are never read for this check.
- Keep the existing restart lookup by name and info-hash. Skip multiple
  matches found by the lookup. A single match supplies a fresh record.
  It cannot establish whether the user changed a tracker or comment before
  that read. No new database fields, sidecar files or preferences.
- An occupied name leads to a numbered name unless the destination holds a
  duplicate. Never overwrite a file that appears after the lookup. Check
  both copies before removing one. An extra hard link, a changed identity or
  a resource fork that could be lost prevents removal. If a checked copy
  cannot be removed safely, both files can remain.
- Check the original watched file on successful add and on duplicate add.
  Leave an occupied `.torrent.loaded` name and the input in place. The
  daemon also applies its current save roots to the two stored-copy folders.
- On Unix the last name check and unlink are separate calls. Directory
  handles and a final identity check narrow the window for a concurrent
  rename. They cannot exclude every change by another writer.
- On macOS, FAT32 and exFAT test images sometimes deferred the new file ID
  and modification time until close. Use `O_DSYNC` for FAT and exFAT writes
  so the checked handle sees the final values. This can slow small writes
  on those volumes. Keep the normal write mode elsewhere.

## Checks

- Both new daemon regression tests failed on 1.3.72. One moved a file with
  an edited tracker. The other used a saved folder outside a new save root.
- macOS ARM64 passed 2,404 enabled tests, three doc tests and 12 rounds of
  19 focused tests. macOS x86-64 passed 17 focused tests. The final FAT32
  and exFAT runs each passed the ten Move Storage integration tests and
  three focused file checks with the test directory on that volume.
- All 47 local daemon scenarios passed, including same-size edits, swapped
  files and folders, links, duplicate and occupied names, restarts and
  transfers in both directions on APFS, HFS+, FAT16, FAT32 and exFAT.
  Checked preservation of Mac resource forks and refused unsafe transfers.
- Windows ARM64 and x86-64 passed 20 focused tests each. Debian ARM64
  passed 20 and x86-64 passed 16. Checked a two-way Linux move between
  separate filesystems, a late arrival and a replaced duplicate.
- Checked formatting, Clippy, Rust 1.85, fuzz targets, Flatpak sources and
  the 93 language files. The peer ID and protocol are unchanged.
