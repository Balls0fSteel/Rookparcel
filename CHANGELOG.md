# Changelog

Recent completed changes, issues and decisions. Timestamps: `YYYY-MM-DD_HHMMSS_<unix epoch>` (Europe/Budapest).

Earlier history: [archive index](docs/archive/README.md), including all 148 original entries from 2026-10-15 through 2026-10-23. Open archived entries only for a specific historical question. Current work: [PLAN.md](PLAN.md).

## 2026-12-11_160540_1797001540: 1.3.16, downloads in order while the disk is too slow (D103 part B); part A fixed

- **Done:** "Download in order while the disk is too slow" (`disk_in_order`, off; remote protocol
  27): while the download is capped for a drive (part A), its torrents pick a 128 MiB window
  after the first piece still wanted first, rarest first inside it, then the rest in order
  (`PiecePicker::set_disk_order`, `Engine::apply_disk_order`). On the Gaming page under the
  download box in every GUI and the Web UI, and on the Setup Guide's disks page. 34 translations
  (Gemini's review changed seven); help text; the wiki in five languages (Disk and storage,
  Preferences reference, Setup Guide, FAQ; the last three had missed 1.3.15's change too).
- **Measured on the owner's SD card (1 GiB):** 93 s at 20 MB/s (A alone 113 s, before 131 s),
  52-59 s at 40 MB/s (A alone 70 s, before 96 s).
- **Part A fixes (found running the core on Linux and Windows):** a small batch after a fast
  sync waited for the syncing thread's 30 s idle time; batches held files open (`Weak` now, so
  renames are never blocked); thousands of tiny files were synced one by one (now only files with
  256 KiB or more in the batch, and `sync_file_range` on Linux): a 3,000-file test went from over
  120 s to 0.7 s on Linux. SSD, 2 GiB unlimited: no slower than unpaced.
- **Also:** 1.3.13's Win32 test-only imports moved into the tests (x64 clippy) and `details.rs`
  formatted. **Tests:** macOS workspace, Linux core/GTK/nox (Ubuntu VM), Windows core 1280 and
  Win32 225 (ARM64 VM, `--test-threads=1`), Win32 cut-off audit in 35 languages (no new finding);
  clippy for macOS, Linux and Windows x64.

## 2026-12-11_151401_1796998441: 1.3.15, downloads at the disk's pace (D103 part A)

- **Owner's answers (2026-12-11_142312_1796995392):** A first, then B; A on by default and replacing "Slow downloads
  down (disk writes)"; B an opt-in box, also in the Setup Guide (D103).
- **Done (`disk/pace.rs`, `engine/disk_limit.rs`):** each drive's written data is synced in
  batches of about a second (8-256 MiB) by a thread of its own (`fsync`, `fdatasync` on Linux,
  `FlushFileBuffers`); a writer waits past two unsynced batches; a write past a file's end counts
  the gap (FAT fills it with zeros). While a drive falls behind, the download is capped at nine
  tenths of the rate it takes. `disk_slow_downloads` is on by default and no longer uses write
  times; uploads keep part 4. Tooltip, Setup Guide help and the wiki (five languages) updated.
- **Measured on the owner's SD card (1 GiB):** 113 s at 20 MB/s against 131 s unpaced (which
  sat about 60 s at 0 MB/s), 70 s at 40 MB/s against 96 s; peers never dropped. Fixed on the way:
  the first version took the card's zero-filling for a 50 kB/s drive and kept the cap there.
  Still there: 20-70 s at the start on FAT (part B's).
- **Tests:** pace batches, the writer's wait, gap counting, the cap from a measured rate;
  workspace 2153 (macOS); clippy for macOS, Linux (core, nox, frontend) and Windows (core). New
  settings fixture 1.3.15 (the default changed; old files keep what they stored).
  `lt-swarm download-disk --no-pace` replaces `--slow-downloads`.

## 2026-12-11_141836_1796995116: 1.3.14, files over 4 GB refused on FAT32 drives (D104)

- **Problem (the owner):** memory cards and sticks come as FAT32, which holds no file of 4 GiB or
  more; a torrent with such a file downloaded until a write past 4 GiB failed.
- **Done (`core::disk`):** `drive::is_fat` asks the save path's file system (`statfs` type
  `msdos`/`msdosfs`, Linux `MSDOS_SUPER_MAGIC`, Windows `GetVolumeInformationW` "FAT"/"FAT32";
  not exFAT, not shares). The check stops a torrent with a wanted file over 4 GiB on FAT with a
  `FileTooLarge` error naming the file ("too large for this drive (5.00 GB; ...) Choose a folder
  on another drive, set the file to Don't Download, or format the drive as exFAT") before
  anything is made; a file set from Don't Download and a move onto FAT are refused the same way.
  Other torrents pay nothing: the file system is asked only for one with such a file.
- **Checked:** a unit test with a hook (check, priority, move); `fat_drives` against the owner's
  SD card (`RP_TEST_FAT_DIR=/Volumes/FAT`, and a non-FAT folder failing it); the real engine adding
  a 5 GiB torrent to the card (stopped, nothing made) and to the SSD (runs). Core 1261 tests pass;
  clippy for macOS, Linux and Windows. FreeBSD only in CI. Wiki "Disk and storage" in five languages.

## 2026-12-11_133330_1796992410: Downloads onto a memory card stall; proposal to write at the disk's pace (proposed D103)

- **Problem (the owner):** downloading to an SD card "chokes up as soon as it starts to download
  faster". Measured on the owner's card (512 GB, USB reader, FAT32, macOS 26): bursts to
  170 MB/s, then 0 MB/s for up to three minutes, until the peers timed out; 2 GiB reached the
  card at 7.4 MB/s. In order, 1 GiB took 55 s with no stall. The engine kept answering in
  under 30 ms. A plain script writing in random order stalled the same way (`fsync` 357 s):
  the system writes the pieces back as they arrive, randomly, and FAT zero-fills each gap.
- **Not enough today:** the busy-disk throttle sees microsecond writes until one blocks for
  14-25 s; a fixed 10 MB/s cap still stalled every 300 MB.
- **Proposal ([DISKIO.md](docs/DISKIO.md#writing-at-the-disks-pace-proposed-d103), waiting for
  the owner):** (A) per drive, sync every few MB and cap downloads at the rate that really
  reaches the disk; (B) while that cap holds, pick pieces in a window ahead of each file's first
  missing piece. Both are triggered by measurements; the drive type (the OS cannot reliably tell
  a memory card from a USB SSD) only picks where A starts.
- **Tool:** `lt-swarm download-disk --trace`, `--sequential`, `--slow-downloads`.

## 2026-12-11_120758_1796987278: 1.3.13, Win32 General tab shows a long comment in full

- **Gap:** the Comment line ends in "..." when it is too long; Win32 was the one version with no
  way to read the rest (GTK, Mac and the Web UI have a tooltip).
- **Done:** `general` reports the Comment value's rectangle when it is cut (`PaintCtx::comment_cut`);
  the panel keeps a tooltip over it with the whole comment, wrapped at 360 px, and touches it only
  when the rectangle or text changes (`sync_comment_tip`), so a repaint does not close it.
- **Checked:** `cargo check --tests` for the Windows target and a new unit test (long comment cut,
  short one not). Not run in a Windows window.

## 2026-12-11_120141_1796986901: 1.3.12, issue #22 checked on screen

- **Seen:** the Add window and its setting on the Mac (tart VM), Win32 (Windows VM; en, de, hu,
  Preferences too), GTK (UbuntuARM, Xvfb; en, de, hu) and the Web UI (browser): the buttons fit,
  Collapse All and Expand All, the collapsed start, and the filter keeping its folders open.
- **Fixed:** the Web UI's centred Add dialog shrank when folders closed, moving Collapse All and
  the folder toggles from under the pointer; the list now keeps its height while the dialog is
  open (`--add-files-min`, capped at 50vh; a dragged or resized dialog is unchanged).
- **Translations:** Gemini's review of the three new strings; corrected da, nb, id, it ("compresse"
  meant zipped) and pt-PT.
- **Test aids:** an `addscript` file in the GTK and Mac snapshot folders drives the Add dialog
  (`shot`, `click` / `op`, `quit`). Mac, frontend, nox and Win32 tests pass.

## 2026-12-11_112047_1796984447: 1.3.11, Expand All / Collapse All in the Add window (issue #22, D102)

- **Asked:** a "Collapse All" or a default folder state for the Add New Torrent window, where
  every folder opens expanded.
- **Both:** Expand All and Collapse All buttons under the file tree (Win32: a row of their own
  over the filter, the window 16 units taller; GTK and Mac: beside Select All / None; Web UI: the
  same row) and in the tree's right-click menu on all four. Preferences > UI Settings > When
  Adding Torrents: "Show the folders collapsed in the Add New Torrent window" (`files.add_collapsed`,
  off by default, so nothing changes for anyone; an older settings file simply lacks the key).
  While the filter is on its folders stay open; the state set meanwhile applies once it is cleared. No remote-protocol change: the Web UI page gets
  `collapsed` in `/pa/torrent-info`.
- **Code:** `FileTree::{expand_all, collapse_all, set_all_expanded}`, `Setup::add_collapsed`;
  the Mac outline needs its own `set_folders_open` as AppKit keeps the open folders itself, and
  tells the tree its folders before a filter starts (`FileTree::remember_expanded`), so folders
  opened by hand come back as they were.
- **Checked:** frontend, nox and Mac crates pass (new: the tree's expand/collapse and the
  setting, `torrent_info`'s `collapsed`; settings fixture 1.3.11). Windows VM (ARM64, desktop
  session, nextest): 225 pass, including two new tests that build the Add window and the
  Preferences "When Adding Torrents" group in all 35 languages and check that Expand All /
  Collapse All do not touch, stay in the box and are not cut off (`fit_texts` copes; `capture.ps1
  -Audit` does not open the Add window). UbuntuARM: GTK builds, clippy clean, 42 tests pass under
  xvfb. Mac: with the filter on Collapse All changes only the tree's remembered state, restored
  to the outline when the filter is cleared. Not seen on a screen: any of the windows.

## 2026-12-11_110923_1796983763: 1.3.10, movable and resizable WebUI dialogs

- Drag the title or resize from any edge or corner in Add New Torrent, Preferences, Torrent
  Properties, RSS Downloader and Search Torrents. Dialogs stay within the browser window
  and reopen centered. Narrow screens retain full-screen dialogs.
- Headless Chrome checked all five frames, including a nested RSS dialog, right-to-left layout
  and a long Add Torrent file list. All 190 nox library and WebUI integration tests passed.

## 2026-12-11_103128_1796981488: 1.3.9, the Web UI password from outside the Web UI (D101)

- **Asked:** an easier way to set or change nox's Web UI password without the Web UI, "as user
  friendly as possible, as long as we don't compromise on security".
- **A password typed into `webui.json`** (top-level `"password"`, nox stopped) is hashed at the
  start, written over at once and logged as "stored as its hash now"; the stored user name stays.
  Before, it counted as no password: a temporary one, the name reset to `admin`. A value starting
  with `pbkdf2-sha256:` that does not parse is never the password (it is readable in the file): a
  temporary one and a "damaged" line. Empty is no password. The GUIs' hosted Web UI is unchanged.
- **`--webui-pass-file FILE`** (`run`, `add`, `service install`): the password from a one-line
  file (final line break and a BOM left out), so it is not in the process list. Empty, two lines,
  over 4 KiB, not UTF-8 or given with `--webui-pass` too: refused. On Unix a file others can read
  is a warning. `service install` reads it at install; neither it nor its name reaches the image
  path. Docker: `ROOKPARCEL_WEBUI_PASS_FILE` (a secret), refused together with
  `ROOKPARCEL_WEBUI_PASS`. contrib/rookery's `password` uses it when nox has it.
- **Checked:** 4 new Web UI tests (typed, damaged, empty, command line over typed) and the file
  parser's cases; nox and core 1522 tests, clippy, fmt; the Windows service tests (51) in the Windows
  VM; the real binary end to end (both messages, logins, the warning); rookery `password` in the
  Ubuntu VM with a 1.3.9 build, no nox process with the password in its arguments across 250
  snapshots, the login working, and a typed password picked up under systemd. Version-change copies
  already leave the password out (D70). BACKLOG "Web UI login outside the Web UI" keeps the rest.

## 2026-12-11_100945_1796980185: contrib/rookery, a service controller for nox on a server; AppImages under systemd

- **Asked:** check the owner's `rookery.sh` (a whiptail controller for the nox AppImage as a systemd
  service on their server, tied to an encrypted RAID mount), add it as an official helper with
  comments, and look into setting the Web UI password from outside the Web UI.
- **Found on the server:** the last service stop ended in `SIGBUS` before nox had saved. An AppImage
  runs nox from a FUSE mount served by a second process; systemd's stop sends SIGTERM to both, and the
  mount can vanish under nox while it saves. `KillMode=mixed` (tried in the Ubuntu VM) leaves a dead
  FUSE mount behind at every stop.
- **Fixed in `contrib/rookery/rookery.sh`:** the AppImage is unpacked once per version into
  `~/.cache/rookery/` and nox runs from there as the unit's only process (`NotifyAccess=main`, and
  `reload` now reaches nox). `password` ran nox for 2 s on the real state, loading every torrent, even
  with the RAID unmounted; it now uses an empty scratch state with the real config directory (labels
  and paused lists kept, checked), and checks that the hash changed instead of that one exists.
  `--config-dir` is given to both runs. IPv6 Web UI addresses get brackets; `logs` checks the journal
  groups; a bad `DATA_MOUNT` line stops it.
- **Generalized:** the RAID became optional `DATA_MOUNT` / `DATA_DEVICE` (mount unit by
  `systemd-escape`), `APP` takes an AppImage folder or a binary, `raid-hook` is now `mount-hook` (old
  name kept), installing as root is refused. A `rookery.conf` with no `DATA_MOUNT` line (the old
  script's) is refused rather than guessed, so the old setup cannot start with the RAID locked.
- **Checked** in the Ubuntu VM with the 1.3.3 aarch64 AppImage and a loop-mounted disk: install, 5 of
  5 stops saved cleanly, one process, reload, `password` with the service running (the new login works
  over the API, a wrong one is refused, the state untouched), short passwords refused, unmounting stops
  the service and `start` refuses, remounting starts it (`WantedBy=` the mount), `mount-hook`;
  ShellCheck clean at warning level. The owner's server still runs the old script.
- **Docs:** `contrib/rookery/README.md`; DAEMON.md and the wiki's systemd section (5 languages) warn
  against starting the AppImage itself from a unit. The login findings are in BACKLOG "Web UI login
  outside the Web UI". Older entries moved to `docs/archive/CHANGELOG-2026-12-09-v1.3.0-v1.3.3-2026-12-11_100945_1796980185.md`.
