# Changelog

Recent completed changes, issues and decisions. Timestamps: `YYYY-MM-DD_HHMMSS_<unix epoch>` (Europe/Budapest).

Earlier history: [archive index](docs/archive/README.md), including all 148 original entries from 2026-10-15 through 2026-10-23. Open archived entries only for a specific historical question. Current work: [PLAN.md](PLAN.md).

## 2026-12-05_212341_1796502221: 1.2.145, the release of the fake download check (D93)

- **The release review** (docs/SECURITY-REVIEW.md "Release 1.2.145"): nothing critical or high.
  Fixed: the check was quadratic in program files (a crafted 100,000-file torrent took 6 s per
  check in a release build; now 82 ms), a v2-only magnet's mark was lost at restart once its
  metadata brought a v1 hash, course words beside a film's name only warned about a torrent of
  programs, a `.jar` was excused under any `bdmv` folder, Enter twice released a held torrent on
  Windows (the review now defaults to Keep on hold, the question to No; Cancel on GTK, no Return
  on the Mac), and a browser's mark value could outlive the Windows host's own.
- **Release text:** docs/releases/1.2.145.md (carries 1.2.142-1.2.144), the Flatpak metainfo,
  the version lines of the README and the wiki.

## 2026-12-05_203239_1796499159: 1.2.144 (branch `fake-download-check`), the fake download check ready (D93)

- **The owner accepted the trial**; the rules were reworked (D93 addendum, wiki "Torrents that
  look fake"): a film- or episode-named torrent (`BluRay`, `x264`, `WEB-DL`, `1080p`, `S01E02`)
  holding only a program is held, and those words beat software and course words; samples and
  trailers are not the film; disc images are a disc release's video; a scene release with its
  `.sfv` is not "no video", and "no video" needs a name that claims video (a "4K" tool raised it);
  a book's code folders may hold scripts; more program types and disguises; password and
  "download elsewhere" words in many languages. 18 samples as a table test.
- **Restart:** resume data keeps no upload mode, so held and waiting torrents came back without
  it; the tracker restores it (and stops a held one, outside the queue) at their first status.
  Checked on the hidden desktop with the real engine: two held samples stayed held over two
  restarts and Start All, and nothing was written to the download folder.
- **Review fixes:** an add of a torrent already held (the Add window's or not, also before the
  first status after a restart) no longer replaces its hold, and one that names a torrent restored but not shown yet leaves it as it was; Recheck no longer starts a held
  torrent (it got stuck stopped); a magnet's check waits for its status to say whether it is
  private; Skip Flagged Files sets only the flagged files (a Files tab edit made while held
  stands); a status's key is worked out only while a mark read back is still unmatched.
- **The Windows-hosted Web UI's adds** without the dialog are checked in its nox and handed to
  the host; a magnet waiting when the check is turned off is let go; a warning icon for the
  Suspicious category (the set's warning sign, 70 navigation icons).
- **Validation:** frontend 547 (fake_ 43), nox, Win32 216, the settings fixture, workspace and GTK clippy; GTK run on the Xubuntu VM (holds, marks, the review and its choices, Start, a restart, the Add window: all as expected; notes in BACKLOG).

## 2026-12-05_194823_1796496503: 1.2.143 (branch `fake-download-check`), the fake download check everywhere (D93)

- **Every interface now has it** (it was Windows only in 1.2.142): GTK and the Mac hold and mark,
  with the Suspicious category, Why Suspicious?, the Add window's warning and the General tab's
  line. Standalone nox keeps its own tracker (`webui.json`) and holds its adds without a dialog
  (API, RSS, watched folder, search); its Web UI shows the marks, the Suspicious category, Why
  Suspicious? (`GET`/`POST suspicious`), the Add dialog's warning and "Download anyway" on OK.
  A Web UI hosted by the Windows app shows the host's marks from the settings mirror and sends
  choices back as `torrent.<hash>.fake = choose:...`, which the host carries out.
- **Holds stay holds:** a Start from the Web UI, the shim or a remote window is undone on its
  resume alert; Run Program's "added" program waits while the check holds a torrent. A window
  connected to a server does not check (the server does); it shows no marks yet (BACKLOG).
- **Translations:** the 34 strings in the 34 other tables (machine-made; five "Held:
  suspicious" that collided with Paused or Queued fixed by hand). Native review open.
- **Mac specifics:** Why Suspicious? in the menu bar is greyed rather than hidden when it does
  not apply; the review is an NSAlert sheet (no title; Return picks nothing, Escape keeps it on
  hold).
- **Found:** the engine's check creates the files empty even in upload mode (libtorrent does
  the same); a held torrent writes no data, but removing it leaves empty files (BACKLOG).
- Tests: `a_held_magnet_writes_no_data_until_it_is_let_go` (engine swarm),
  `the_fake_download_check_holds_adds_without_the_dialog` (nox), the hosted relay
  (`the_hosts_fake_check_marks_show_and_choices_go_back_to_it`), the host's
  `choose_from_web`, the Mac's menu and command tests; frontend 532, Win32 216, nox, Mac 35
  (on the Mac over SSH), workspace and GTK cross clippy `-D warnings`, the Mac's clippy. The Web
  UI checked live against a mock nox (hold, Why Suspicious?, Start reopening it, General line,
  Add dialog banner). Not run on a desktop: GTK and the Mac GUI.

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
