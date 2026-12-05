# Changelog archive: 1.2.137-1.2.138

Moved verbatim from the root changelog on 2026-12-05_224542_1796507142.

## 2026-12-05_093407_1796459647: 1.2.138, the pre-allocation review

- **Fixed before release:** two threads could both create a file and one shorten the other's
  data (now `create_new`; a file found is opened as it is); Delete Data kept pre-allocated
  `.!ut` files after a restart (the files made are recorded with the torrent, `rp-allocated`);
  a check that failed on a later file left the earlier ones behind (each one it made is deleted);
  with `.!ut` names on, a finished file moved away came back as a full-size file of zeros under
  its real name (now left to its first write); a priority change reserved before its priorities
  were stored; a write path's error deleted a file another thread may already use.
- **File systems that write zeros anyway** (the owner's question): measured on the Xubuntu VM
  and the real Mac, NTFS on Linux takes `fallocate` and then fills 3 GiB before a write near the
  end (8.6 s against 2.1 s without), FAT writes the whole length in the call, and macOS FAT and
  exFAT write zeros too. Linux now refuses NTFS, FAT, exFAT and SMB by `fstatfs` type, macOS
  reserves only on APFS and HFS+; they take the Logger path. DISKIO.md has the table.
- **Dropped FreeBSD:** its `posix_fallocate` writes zeros on UFS (`vop_stdallocate`) and ZFS
  refuses it, so the box is grey there like on Windows; Linux only on x86_64 and aarch64 (other
  ABIs number errno differently); macOS retries without CONTIG on any error.
- **Documented costs:** full rechecks, full copies on a move to another drive, a Don't Download
  set later keeps the file's size, and the resume length test no longer catches a power cut
  (as in libtorrent's allocate mode); a cifs share on Linux is not measured.
- **Tests:** new core tests for the rollback, the record and Delete Data, the `.!ut` skip and
  the priority path; Windows fmt, clippy (also for Linux, macOS and FreeBSD targets) and the
  core, frontend, nox and Win32 suites; core and nox on the Xubuntu VM, the allocate and
  prealloc tests there on ext4, an 8 MiB tmpfs, ntfs3, FAT and exFAT, and on the real Mac on
  APFS, HFS+, FAT32 and exFAT images (core and swarm pass there with `ulimit -n 8192`; the SSH
  default of 256 fails swarm tests before this work too). Wiki in all five languages.

## 2026-12-05_090050_1796457650: 1.2.138, Pre-allocate all files (issue #13, D92)

- **Researched first:** on Windows the only way to reserve space is to write zeros (a non-sparse
  file's valid data length; one write at the end of a new 4 GiB file took 28 s on the USB disk
  mirror), and `SetFileValidData` needs a privilege and exposes old data. The owner chose Unix
  only: no zero-fill, no new status.
- **Built:** `disk/allocate.rs` (Linux `fallocate`, FreeBSD `posix_fallocate`, macOS
  `F_PREALLOCATE` + `ftruncate`; hand-written externs, no new dependency). The check makes the
  wanted files not on disk once it passes, a file set from priority 0 is made at once, a first
  write or export makes its file at full length; files on disk are untouched. No call on the
  file system: the file is removed and the Logger says so once; ENOSPC fails the check. Setting
  `preallocate_files` (remote protocol 24), the box on General > When Downloading in all GUIs
  and the Web UI (grey on Windows, fixed on a Windows nox; the shim's `preallocate_all`), help
  text with the per-platform reasons, 34 translations, the wiki in five languages.
- **Measured** (Xubuntu VM, ext4; DISKIO.md "Pre-allocation"): 4 GiB in 3 extents against 56-123,
  1 GiB at 5 MB/s in 2 against 108-123; reserving 4 GiB took 0.002 s.
- **Tests:** new core, Win32, nox and Web UI tests; Windows fmt, clippy and the core, frontend,
  nox and Win32 suites; core and nox on Linux, plus by hand on the VM: 64 MiB on an 8 MiB tmpfs
  gives StorageFull and leaves no file, exFAT gives Unsupported and leaves no file, and the
  check test with its folder on exFAT takes the Logger path. Mac VM (APFS): the allocate tests
  (blocks kept after close), 64 MiB on a 16 MiB volume gives StorageFull, FAT reserves. Not run:
  a real Mac, FreeBSD (CI), read-back on a real Unix hard disk, the GTK and Mac boxes live.
- **Checked after the commit:** a pre-allocated unfinished file is made as `name.!ut` with
  `append_incomplete_ext` on (test, passes on ext4); the grey Win32 box keeps its hover help (the
  greyed-control rectangle tip and pane); a full disk shows the system's "No space left on
  device", not "disk full", so the help text and wiki say that; exFAT on Linux named as the
  file system without the call.

## 2026-12-05_001237_1796425957: 1.2.137, the release review's findings

- **Release review** (SECURITY-REVIEW.md "Release 1.2.137"): five Low. Fixed: nox's Run
  Program for a magnet cancelled in one alert batch with its removal; the Web UI's check refuses
  changed tracker and list texts with their boxes off, as the GUIs; the list addresses'
  credentials left out of settings copies. Open in BACKLOG: the "added" program after a
  restart, a status from before OK's rename or move, and the review's Info items.
- Release notes `docs/releases/1.2.137.md` (1.2.135-1.2.136 unpublished), Flatpak metainfo.
