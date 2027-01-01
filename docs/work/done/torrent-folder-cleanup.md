# Delete Data and leftover folders (1.3.68–1.3.69)

Delete torrent data by the current file list. Remove empty torrent folders and folders
containing only Finder or Explorer metadata. Keep the save folder and extra user content.

- [x] Limit folder cleanup to ancestors of torrent files, deepest first, below the save folder.
- [x] Use the same three metadata names on every platform, including on shared drives.
- [x] Check changed paths, links, incomplete files and updates during a directory scan.
- [x] Exercise Delete Data and ordinary Remove through the local daemon.

## Scope

The file pass uses the current mapped names and D77 partial-file ownership rules. A
regular file placed at the exact path of a listed plain file is still subject to deletion.
The engine has no persistent file identity for telling an unrelated replacement from the
original file. The folder pass must never reconsider a listed name that the first pass
kept, such as a plain `desktop.ini` beside a downloaded `desktop.ini.!ut`.

The folder pass matches `.DS_Store` exactly and `Thumbs.db` and `desktop.ini` without
regard to ASCII case. A name is enough to identify an otherwise unlisted, ordinary,
single-link file as metadata. Even an empty user subfolder prevents cleanup. Added
subtrees are never searched. [qBittorrent's file pass](https://github.com/qbittorrent/qBittorrent/blob/master/src/base/bittorrent/torrentcontentremover.cpp)
also uses a list. Its [folder pass](https://github.com/qbittorrent/qBittorrent/blob/master/src/base/utils/fs.cpp#L121-L168)
covers more names and subdirectories. We keep `.directory` and editor backups ending in `~`.

## Filesystem checks

- The original code could delete a matching file and an empty directory through a
  replaced parent, before the previous Finder check. Both passes now check parents.
  A symlink chosen as the save folder still works.
- Unix uses `openat` without following links below the save folder and `unlinkat` relative
  to checked directories. The OS bindings come from the same `libc` version as `mio`.
  Holding metadata files open prevents inode reuse during the scan. Device and inode
  checks precede unlinking. These two system calls are separate.
- Windows guards parent directories against renames, skips reparse points, and checks
  and deletes entries using the same handles. Explorer can mark a customized folder
  read-only. The deletion check leaves the attributes of surviving folders intact.
- A scan error stops cleanup. Folder removal is always nonrecursive. An unrelated file
  arriving after the scan prevents folder removal, though some metadata may already
  have been deleted. Filesystem permissions, sharing conflicts and unsupported operations
  can leave metadata or a folder behind.

## Verification

The disk tests use disposable folders. They include links and junctions, hard links,
a user directory in place of a listed file, relocation, partial names, metadata lookalikes,
locked or read-only entries, and files added or replaced between scanning and deletion.
The local Web UI and API checks cover v1, v2 and hybrid torrents, keep-data removal,
renamed files, added folders, links and editor backups.
