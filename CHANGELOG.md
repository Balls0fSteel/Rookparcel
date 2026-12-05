# Changelog

Recent completed changes, issues and decisions. Timestamps: `YYYY-MM-DD_HHMMSS_<unix epoch>` (Europe/Budapest).

Earlier history: [archive index](docs/archive/README.md), including all 148 original entries from 2026-10-15 through 2026-10-23. Open archived entries only for a specific historical question. Current work: [PLAN.md](PLAN.md).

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

## 2026-12-04_192307_1796408587: 1.2.132, the write hold measured in the engine; write errors; peer ID `-RP1016-`

- **Engine A/B** (`lt-swarm download-disk --write-cache both`, the USB mirror, PC in use so CPU
  is noise): 1 GiB at 5 MB/s, hold on 390-392 fragments and 114-116 MB/s read back, off 594-635
  and 105-106 (1.2.130: 614, 97); 4 GiB at full speed, the time to disk unchanged (37.4 s on,
  36.1 off, 37.5 for 1.2.130), layout the same. The default stays on; tables in DISKIO.md "The
  write hold".
- **Write errors** (review of the hold): the disk drops a piece's hash state on a write error,
  but the picker freed only the failed block, so the piece's finished blocks (with the hold, maybe
  never written) could never complete it until a recheck. `PiecePicker::write_failed` now frees
  the whole piece (PORTING divergence). A crash loses what was held: resume data counts it as
  finished, the blocks fail their hash after the restart and are downloaded again.
- **Peer ID `-RP1016-`**: 1.2.130's PEX and DHT fixes change what we send (README, site FAQ and
  wiki FAQ updated).
- Tests: picker `a_write_error_frees_the_whole_piece`; workspace clippy `-D warnings` and tests.

## 2026-12-04_185854_1796407134: 1.2.131, the write hold (issue #12's write cache)

- **Measured first** (`lt-swarm write-disk`, new: one 4 GiB file written as a download would,
  16 KiB blocks of pieces in flight at once, then read back cold; the owner's USB hard disks, a
  Storage Spaces mirror). At full speed, blocks and whole pieces through the OS cache came out
  the same (37 s to disk, about 2,100-2,600 fragments, 114-119 MB/s back). At 5 MB/s with 4 MiB
  pieces, blocks scattered the file into about 1,500 fragments that read back at 62 MB/s, whole
  pieces into about 400 at 117-120 MB/s. libtorrent 2.1's Windows default (write-through and a
  flush per piece) left one fragment per piece and 62 MB/s; unbuffered writes no better; a file
  allocated in full first was one fragment at 149 MB/s but took twice as long to write.
- **The write hold** (`disk/write_hold.rs`, D3's write-back cache): a piece's blocks wait in
  memory, hashed as they come in order, and the complete piece is written before its verdict,
  one call per run of adjacent blocks, through the OS cache. Budget 64 MiB for all disk
  threads (`write_cache_size`, -1 automatic, 0 off), written down to 7/8 largest piece first;
  blocks idle two minutes are written; reads, checks, moves, renames, stops and shutdown write a
  storage's held blocks first. `use_write_cache` (default on) and `write_cache_size` are in the
  Advanced table (remote protocol 23); a Disk Cache page box is in BACKLOG.
- `lt-swarm download-disk` (the real engine into a chosen folder; `--write-cache off|on|both`)
  for the engine A/B, `--rate` for slow lines.
- Tests: core (3 new hold tests), workspace clippy `-D warnings` and tests; settings fixture 1.2.131.

## 2026-12-04_184719_1796406439: 1.2.130, fixes from libtorrent 2.0.16 and 2.1.3

- **Survey** (issue #12): every ChangeLog line of 2.0.16 and 2.1.3 against the port; what
  applies is in, the rest in BACKLOG. The engine stays a 2.0.11 port; 2.1's disk cache is the
  next entry's subject.
- **DHT:** lookups don't count the short timeout as a failure and never query our own ID;
  a routing-table split keeps its replacements and `depth()` no longer sticks at -1;
  `get_peers` and `sample_infohashes` sample without bias; one IPv6 /56 holds at most 16
  announces per info-hash.
- **Trackers and web seeds:** dot segments after `/announce` fail the SSRF check; redirect
  URLs over 4096 bytes are refused; announce intervals are capped at a week; a web-seed
  redirect chain stops after 5, and seeds left with no files by redirects no longer use up
  web-seed connections.
- **PEX:** an incoming peer's listen port goes through the port filter and the privileged-port
  rule before we pass it on.
- **v2 and renames:** hash replies for files that share a root are matched; a torrent whose
  files share a root but not a size is refused (`TorrentInconsistentFileRoots`); a rename back
  to a sanitized duplicate name survives a restart.
- **Peer ID:** `-RP1016-` from 1.2.132, as the PEX and DHT fixes change what we send.
- Tests: upstream's new DHT, storage, tracker, PEX, web-seed (`redirect_chain`,
  `redirect_chain_limit`) and rename tests ported; core suite passes.
