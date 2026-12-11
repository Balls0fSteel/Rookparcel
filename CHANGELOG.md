# Changelog

Recent completed changes, issues and decisions. Timestamps: `YYYY-MM-DD_HHMMSS_<unix epoch>` (Europe/Budapest).

Earlier history: [archive index](docs/archive/README.md), including all 148 original entries from 2026-10-15 through 2026-10-23. Open archived entries only for a specific historical question. Current work: [PLAN.md](PLAN.md).

## 2026-12-11_212635_1797020795: 1.3.20, the pacing run on the owner's SD card

- **Ran:** `lt-swarm download-disk --trace` on the owner's 512 GB SD card (FAT32, USB reader),
  1 GiB, four local seeds, 21 runs, 1.3.19 against 1.3.17 (built from `52c67c34`) in turns,
  and the internal SSD. Figures in DISKIO.md "Part B as built".
- **Found and fixed:** 1.3.18's change to when a drive counts as behind (two batches unsynced
  instead of more than one) let the cap go while a sync ran; the card then stalled again (at
  20 MB/s: 128 s, and 104 s with the old test restored). Taken back, with why in the code.
- **Result:** in order 57 s at 40 MB/s and 82-86 s at 20 MB/s (best so far); part A alone the
  same as 1.3.17 within the card's spread (the start's zero-filling, 14-56 s, decides the
  totals); unpaced runs still sat up to 46 s at 0 MB/s, paced at most 12 s; no peer ever
  dropped; the SSD unchanged. The card holds only what it held before (the bench folder went).

## 2026-12-11_192203_1797013323: 1.3.19, the release review's open items settled

- **Menu letters:** the tray menu (with Show or Hide), the File menu and the torrent menu's
  Bandwidth submenu now have a letter per item in every language: 33 translations and English
  ("Set U&pload Limit", which shared U with Add URL) moved one item's letter each where two
  shared one (the File menu's clashes were older). A test checks every language.
- **Downgrade:** "Slow downloads down (disk writes)" ticked before 1.3.15 stays written now that
  it is the default (`settings::KEPT_AT_DEFAULT`), so 1.3.14 and older still read it as on; a
  default never chosen is not written.
- **D103:** a write job waits only for its own drive's pace; held pieces written out to other
  drives on the way no longer hold the disk thread. Kept as a known limit (DISKIO.md): a file
  renamed to an absolute path on another drive is paced as the save path's drive.
- **Mac:** What's New waits for the window's sheets (the translocation notice, the association
  question) and for an open Setup Guide, and comes when they close; the guide and What's New
  share one window by design (each menu item brings the open one forward). The status bar's
  limit menu is checked before it is measured (it opened too high the first time).
- **GTK:** the tray keeps the limit menu it laid out while the app is busy (it fell back to a
  made-up default); Torrent Properties sizes its page for the lowest screen.
- **Win32:** the comment tooltip's width follows the panel's DPI; the wheel over a General tab
  that fits does nothing (it scrolled by one pixel and repainted).
- **Tests:** macOS 2174, Linux 2175 (Ubuntu VM), Windows core/frontend/nox 2162 and Win32 226;
  clippy macOS, Linux, Windows x64. BACKLOG "Release review 1.3.18" removed: nothing left.

## 2026-12-11_173031_1797006631: 1.3.18, release review of the unpushed 1.3.4-1.3.17

- **How:** five review agents read the 26 unpushed commits by area (engine, Web UI and nox,
  Win32, GTK and the Mac, the shared frontend); every finding below was checked and fixed here.
- **Engine (D103):** a handle the file pool opened again was counted from byte 0 at its first
  write, so batches filled with bytes never written and the cap stopped limiting on a card
  (its length is now read before the write; ends kept for every open handle). Writers wait
  for the drive after leaving its job slot (`pace::settle`) and give up after 30 s without a
  finished sync; a panicking syncing thread lets them go. A drive keeping up while a sync runs
  is no longer "behind". A cap that caught up now does grow straight to nine tenths of the
  rate (it never could: the drive was only reported while behind); a cap near 4 GB/s no longer
  overflows (a panic in debug builds). Mostly-small-file batches give no rate sample. Windows:
  a mapped network drive is not asked whether it is FAT (a disconnected one blocked).
- **What's New (D105):** a save before the window was answered (nox restarted before a browser
  came, a GUI started in the tray and quit) stamped this version and lost the pages: the
  version seen is now pinned at load (`whats_new::pin` in `guard::on_start_for`). Finish (and
  Options > Setup Guide) no longer undoes a limit set from the tray, status bar or a browser
  while the window was open (`setup_guide::rebase`). Win32: not over a modal window (Add
  Torrent at start, Preferences; asked again on `WM_ENABLE`). GTK: shown when a minimized start
  is restored from the dock. Web UI: not under Preferences (Ctrl+P), the phone's Back skips it,
  its Finish no longer confirms a held start (D70; `POST pa/prefs?confirm=0`); an older remote
  window no longer marks the server's newer features as seen.
- **Web UI:** the status-bar limit menus set the limits through `pa/session/limits` (the
  alternative ones while those are on) instead of a Preferences save, which lifted a D70 hold.
  A stored password that looks like another scheme's hash is no password (D101); the start
  says so when `webui.json` could not be rewritten with the hash; `--webui-pass-file` reads at
  most its limit and warns about permissions only for a file the account owns (not a Docker
  secret).
- **Win32:** the tray's limit menus while a modal window is up bring that window forward
  (a second Preferences could open); a pick sets the limit it showed, not the one at its
  position now; the detail header menu's commands moved from 3500, which the search menu's
  source ids reach with 98 sources (the range test now covers them); the sizable Add Torrent
  and notices windows show the program's icon; the General tab starts at the top for another
  torrent. GTK: tray limit entries keep their ids when a non-preset limit comes or goes.
- **Shared:** the Comment line asks the engine at most every 5 s while a magnet has no
  metadata (it waited on the engine at every paint); a Files sort by a hidden column is
  dropped wherever it is set; stored hidden columns past a tab's columns are dropped; the
  speed-limit menus read a limit as the engine does. `contrib/rookery`: `password` unpacks
  after stopping the service, starts it again whatever fails, reads the 0600 file as the
  service's account; `ExecStart` quoted.
- **Tests:** macOS workspace 2172, Linux 2173 (Ubuntu VM, xvfb), Windows core/frontend/nox 2160
  and Win32 226 (ARM64 VM); clippy macOS, Linux, Windows x64; MSRV 1.85. New tests for the pace
  handle lengths, stuck and dead syncing threads, the cap overflow, What's New surviving a save
  and a restart, `rebase`, foreign hashes and the GTK tray ids. Win32 What's New seen on screen.
- **Left (BACKLOG "Release review 1.3.18"):** see there.

## 2026-12-11_165619_1797004579: 1.3.17, What's New after an update (D105)

- **Owner's request:** new features should be offered to users, not buried in Preferences; in
  this version for every GUI and the Web UI; in remote mode answered wherever it shows first.
- **Done:** `frontend::whats_new` lists the features worth a look (1.3.16 in-order downloads,
  1.3.15 the disk's pace, 1.3.11 collapsed folders, 1.3.7 detail columns, 1.3.4 status-bar
  limits) with their Preferences fields and an `offer` check (a box already on is not asked).
  After an update the entries newer than `ui.whats_new_seen` (else `check.version`, D70) show
  once in the Setup Guide's window (`Guide::whats_new`; only Finish writes, only what changed):
  Win32, GTK and the Mac when the main window is first on screen (held through tray, minimized
  and locked starts), the Web UI when the page connects (`hello.whats_new`, `GET`/`POST
  /pa/whats-new`, a dialog drawn with the Preferences fields). Help > What's New (the Web UI's
  toolbar and phone menu) shows every entry. Seen is kept in `rookparcel.ini`, nox's
  `webui.json`, the window's own for its hosted Web UI, and the server's for a remote window
  (`Hello::whats_new_seen`, `Command::WhatsNewSeen`; remote protocol 28). First starts,
  `--no-state`, demos and unreadable settings ask nothing. 13 strings and a help text in 34
  languages (a helper agent; unsure spots: hu/tr version line, hr/sr address form); wiki
  "Updating Rookparcel" in five languages; WEBUI.md.
- **Tests:** macOS workspace 2167 (nextest), Linux GTK/frontend/nox 891 (Ubuntu VM, xvfb),
  Win32 226 (Windows ARM64 VM desktop, one thread); clippy macOS, Windows x64, Linux GTK, fuzz.
  New: frontend entry/version/marking/`Core` holding, Win32 dialog, nox upgrade flow and remote
  hello. **Seen on screen:** the Web UI (desktop and phone, headless Chrome: all five pages,
  Finish stored the box and the version, no second showing), GTK (Xvfb, Ubuntu VM), the Mac
  (tart VM). Not seen: the Win32 window by eye (its test builds and drives the real dialog).
- **Changelog:** 1.3.9-1.3.12's entries archived.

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

