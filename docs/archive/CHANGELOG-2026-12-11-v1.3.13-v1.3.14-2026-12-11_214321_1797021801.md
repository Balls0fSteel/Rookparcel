# Changelog archive: 1.3.13 to 1.3.14

Moved verbatim from the root changelog on 2026-12-11_214321_1797021801. Links keep their repository-root context.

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

