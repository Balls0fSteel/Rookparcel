# Protect replaced torrent files during Delete Data (1.3.70)

Keep changed or unverified files without hashing or reading their contents during removal.
An unchanged file downloaded or checked by Rookparcel can still be removed, along with
its empty or metadata-only parent folders.

- [x] Check how other clients handle a file replaced at the same path.
- [x] Record local file identities, sizes and modification times across restarts.
- [x] Compare the record at deletion and log skipped files.
- [x] Check active and stopped torrents, resume, partial names, links and user additions.
- [x] Verify on macOS, Windows and Linux.

Older records lack a trusted comparison. Keep these files until a successful check
establishes one. Do not start a recheck just to delete a torrent.

## Other clients

[qBittorrent](https://github.com/qbittorrent/qBittorrent/blob/master/src/base/bittorrent/torrentcontentremover.cpp)
removes or trashes listed paths. [Transmission](https://github.com/transmission/transmission/blob/main/libtransmission/torrent-files.cc#L258-L333)
collects files it finds at the expected names for deletion. [Deluge](https://github.com/deluge-torrent/deluge/blob/develop/deluge/core/torrentmanager.py#L708-L718)
passes the flag to [libtorrent](https://github.com/arvidn/libtorrent/blob/RC_2_0/src/storage_utils.cpp#L326-L377),
which removes listed paths. None of these deletion paths compares a saved file identity.

## File records (D119)

- Record the volume and file ID, current size and full filesystem modification time
  on exclusive creation. Track partial downloads, pre-allocation, empty files and
  the hidden part file. Update the record around writes to the same file. A write to
  an existing unknown file leaves it unverified.
- A full check can establish a record for an existing file of the expected length
  when it reads and verifies every piece touching that file. Use the handle from
  before the first read. A failed check can revoke trust. A quick resume, a piece
  count, an old allocation list and a checkpoint alone cannot establish identity.
- Save `rp-file-marks` only in local resume data. Each slot holds four little-endian
  64-bit values. The first is for the hidden part file, then one per file index.
  A zero ID means unknown. Ignore records of the wrong length. Exclude these records
  from backups and discard them on import.
- A rename preserves identity. For a cross-volume copy, transfer the record only
  from a matching source to the destination of that copy. Clear the record for
  destinations kept by a move or adopted by resetting the path.
- Normal shutdown waits for disk writes before saving the records. Delete Data
  discards buffered writes, including pending writes from an immediately preceding
  stop. A running torrent uses its own disk queue, behind any move or rename.
- Compare at the point of deletion, including for `.!ut` and `.!qB`. The usual
  [folder checks](torrent-folder-cleanup.md) still apply. A listed file kept by
  this pass cannot be taken as stray metadata.

## Limits

An in-place edit can escape detection if the file ID, size and timestamp all stay
the same. Some filesystems round timestamps or reuse IDs. A changed drive ID, a
touch or an interrupted save can leave an unchanged file behind. On Unix the
no-follow stat and unlink are separate calls, so a concurrent change between them
is possible. Windows checks and disposes of the same handle and refuses open
writers. A write already in progress when removal starts cannot be undone.

## Verification

- macOS passed all 2,344 enabled workspace tests, three doc tests, Rust 1.85,
  Clippy, formatting and the Flatpak source check.
- Debian ARM64 passed 151 disk and engine tests, five restart and transfer tests
  and ten move tests. Windows ARM64 and x64 each passed 156 disk and engine tests.
  Windows ARM64 also passed the five transfer cases and a queued move.
- Twenty local Web UI and API cases covered v1, v2 and hybrid torrents. A profile
  created by 1.3.69 kept unverified files and logged the reason after upgrading.
  A successful recheck enabled removal of an unchanged file.
