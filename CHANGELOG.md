# Changelog

Recent completed changes, issues and decisions. Timestamps: `YYYY-MM-DD_HHMMSS_<unix epoch>` (Europe/Budapest).

Earlier history: [archive index](docs/archive/README.md), including all 148 original entries from 2026-10-15 through 2026-10-23. Open archived entries only for a specific historical question. Current work: [PLAN.md](PLAN.md).

## 2026-12-05_181736_1796491056: 1.2.142 (branch `fake-download-check`), the fake download check (D93)

- **What:** the owner asked for OrbTorrent's "Fake Download Check" idea without its extension
  system or VirusTotal (D93; credit to Sanjevi Rau in the README and the wiki). Our own rules
  (`frontend::fake_check`, nine, by file names, sizes and the torrent's name) and the tracker that
  holds (`frontend::fake_hold`): strong signs hold a torrent before it downloads or reserves
  anything (magnets wait in upload mode for their file list; a fake `.torrent` is added stopped
  in upload mode), weak signs mark it. The Add New Torrent window only informs and marks.
- **Windows only for the trial:** the Status column, the Suspicious category, Why Suspicious?
  (Skip flagged files, Download anyway, Remove torrent, Keep on hold / clear the warning), Start
  and Start All leave held torrents held, the Add dialog's warning with flagged files unticked and
  "Download anyway" on OK, the General tab's reason, Logger lines, the Preferences box. GTK, the
  Mac and the Web UI only compile with it (BACKLOG "Fake download check").
- **Strings:** English only; the other tables carry the English text until the wording is
  settled after the trial.
- **Fixed after rendering the trial build:** Skip flagged files (and the Add window's unticking)
  is offered only when what is left is most of the torrent by size, so a disguised program with
  only a readme beside it is not "skipped" into a readme download; the Add banner no longer
  names a warning symbol the file list does not have. The checks stay off on a remote session
  (the far nox's adds are not ours to hold).
- Tests: 24 frontend (rules, holds, restarts, Skip flagged files, the Add window's unticking),
  the Win32 Preferences box and the Add window's warning; Windows clippy `-D warnings`, fmt,
  Win32 and workspace tests; GTK type-checked for Linux from Windows; the Mac crate not built.
  Hidden-desktop screenshots of the list, General tab, Why Suspicious? and both Add warnings.

## 2026-12-05_120256_1796468576: 1.2.141, no pre-allocation in upload mode

- **Found while checking the review's fixes:** a magnet waiting for its Add Torrent dialog is in
  upload mode, but its check still pre-allocated its files where it was added; choosing another
  folder in the dialog (a reset save path) left them behind at full size. A storage in upload
  mode reserves nothing now (set at its start and on every change of the flag); the first
  write reserves the file. Wiki (five languages) and release notes say so.
- **Tests:** an engine test drives the stale check and priority answers and the upload mode
  flag; a disk test checks a storage in upload mode makes nothing; Windows fmt, clippy and
  core; core and nox on the Xubuntu VM. Release text now `docs/releases/1.2.141.md` (1.2.138
  to 1.2.140 not published).

## 2026-12-05_114945_1796467785: 1.2.140, the release review's findings

- **Release review** (one reviewer, SECURITY-REVIEW.md "Release 1.2.140"): no critical, high or
  medium finding. Fixed: a move that kept a file found at the new path, or a reset save path,
  left that file in the record of pre-allocated files, so Delete Data after a restart deleted
  another client's `.!ut` (the move now names the files it did not bring); files made by a
  check that a pause overtook were not recorded; `rp-allocated` indices beyond the torrent's
  files are dropped; the GTK remote window leaves the box to the engine. The rest is in BACKLOG
  "Release review 1.2.140".
- **Tests:** a new swarm test for the move (fails without the fix on the VM's ext4), the move
  tests check the reported files; Windows fmt, workspace clippy, clippy of GTK and core for
  Linux; core on Windows; core and nox on the Xubuntu VM.
- **Release texts:** `docs/releases/1.2.140.md` (1.2.138 and 1.2.139 were not published), the
  Flatpak metainfo.

## 2026-12-05_110538_1796465138: 1.2.139, pre-allocation tested on the rest

- **Asked for by the owner** ("set it all up and test"): Btrfs and XFS reserve without writing
  (VM, `btrfs-progs` and `xfsprogs` installed there). SMB against a Windows server (a temporary
  user, share and firewall rule on the Windows VM, all removed): the server's file gets valid
  data length 0 and a write at the end fills 3 GiB, so the skip is right.
- **Hard disk read-back** (the owner's USB mirror, uncached reads of the VM's file layouts):
  XFS 81-85 MB/s fragmented against 157-163 reserved, ext4 145-148 against 157-162 (165 in
  order). The wiki gives the times; DISKIO.md the method.
- **New swarm tests:** a full download with the box on fills its reserved `.!ut` files and ends
  plain and whole; pre-allocated files go with Delete Data after a restart (fails without the
  record). They pass on Windows, ext4, XFS, NTFS (the skip), and the real Mac on APFS, exFAT and
  HFS+; core passes on the VM and the Mac.
- **Seen live:** GTK on the VM (the box, its tooltip, the ini, files reserved on add and on Don't
  Download to Normal, Delete Data after a restart, the NTFS Logger line); the Mac app on the Mac
  VM through the Preferences tour's new D92 steps (enabled, tooltip and help line, ini).
- **Test notes:** Ubuntu 26.04's Rust `dd` refuses `iflag=direct`; VMware serves a guest's disk
  reads from the host cache, so read the disk image unbuffered on the host instead.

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

## 2026-12-04_231430_1796422470: 1.2.136, the write cache's box on the Disk Cache page

- **Enable caching of disk writes** (`use_write_cache`, D3) on the Disk Cache page of every
  GUI and the Web UI, in a Disk Write Cache group between the read cache and the disk queue;
  the size stays in the Advanced table (owner: power users experiment there). Two new strings
  (`PrefWriteCache`, `PrefWriteCacheEnable`) in 34 translations, after the read cache's; the
  box's help text; the wiki's Write cache section in five languages.
- Tests: `write_cache_box_on_disk_cache` (Win32), the page lookup in `pref_pages`; frontend,
  nox and Win32 suites. GTK and the Mac take the box from the shared page model; not seen live.

## 2026-12-04_224040_1796420440: 1.2.135, six backlog items fixed

- **Web UI dates in the browser's zone** (owner's choice): the page sends an `rp_tz` cookie;
  `fmt::with_utc_offset` formats each request's and WebSocket's dates in it (a thread's own
  offset); nox sets its own zone as the fallback and follows a daylight saving change.
- **Hosted Web UI:** the host's "Trackers for new downloads" list is no longer sent to the page
  or the qBittorrent API (empty, as the other host-only values).
- **Run Program "added":** a magnet's program waits for its metadata and its Add dialog's OK,
  never runs on Cancel (`RunProgram::on_alert_held`, `AwaitingMetadata::cancel`), in all GUIs
  and nox.
- **Trackers page:** Win32 and GTK refuse a changed text that cannot be stored instead of
  dropping it (a line that is no tracker, more than 200 trackers: new `TrackersErrTooMany`,
  34 translations; a non-https address, an unrunnable Run Program line), as the Mac and the
  Web UI; nox's check refuses more than 200 too.
- **Settings copies:** `.bak` and `.damaged-` copies leave secret keys out (omitted, never
  empty); older copies are cleaned at start (`guard::scrub_copies`). Wiki in five languages.
- **Unmounted save path** (PORTING.md divergence): a file to be made while the save path has
  fallen onto the file system above its mount stops the torrent with an error
  (`disk/save_device.rs`); Unix only; existing files and reads unaffected.
- Three subagents in worktrees, reviewed and merged here. Tests: `a_threads_own_offset`,
  `dates_are_in_the_browsers_zone`, `the_hosts_tracker_list_is_read_by_no_session`,
  `a_magnets_added_program_waits_for_its_metadata` and `..._dialogs_ok`,
  `the_added_program_runs_for_a_magnet_after_its_dialogs_ok_only`,
  `a_changed_text_that_cannot_be_stored_is_refused_with_its_box_off`, `a_backup_keeps_no_secret`
  and three more guard tests, `no_file_is_made_where_the_save_path_was_unmounted` and three
  `save_device` tests. Not run: GTK tests, any live GUI or browser check, a real mount.

## 2026-12-04_203321_1796412801: 1.2.134, the release review's findings fixed

- **Release review** (SECURITY-REVIEW.md "Release 1.2.134"): one Medium, four Low, all fixed.
  A redirect cycle between a web seed and fresh URLs no longer adds seeds without end (a seed a
  redirect lands on takes the deeper depth); request lines carry no `#` fragment; a failed
  restore writes the piece's held blocks before dropping it, so smart ban reads real data;
  hold and read-cache expiries also run on a busy disk thread; `write_cache_size` is capped at
  4 GiB (help text and wiki say so).
- Release notes `docs/releases/1.2.134.md` (1.2.128-1.2.133 unpublished), Flatpak metainfo.
- Tests: `a_redirect_cycle_reaches_the_depth_limit`, `a_fragment_is_not_sent`,
  `a_failed_restore_writes_the_held_blocks_first`; workspace clippy `-D warnings` and tests.

## 2026-12-04_193208_1796409128: 1.2.133, a crash with blocks held blames no peer

- **Review of the hold:** resume data counts held blocks as finished. After a killed process
  those pieces fail their hash, and the peers that sent the rest lost trust (a few such pieces
  ban them). A failed piece with blocks restored from the resume data now blames no peer; smart
  ban still records its blocks and compares them once the piece passes (PORTING divergence).
  The loss itself (up to 64 MiB downloaded again) stays; before 1.2.131 a killed process lost
  nothing, as the system's cache kept the writes.
- Tests: `a_failed_piece_with_restored_blocks_blames_no_peer` (engine, with the blamed control),
  `a_failed_write_out_reports_the_error_and_holds_nothing` (disk: a held piece whose folder is a
  file reports the error at completion and at a stop, and nothing stays counted); workspace
  clippy `-D warnings` and tests, `rookparcel-mac` clippy for x86_64-apple-darwin.
