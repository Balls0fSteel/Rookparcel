## 2026-12-11_160540_1797001540: 1.3.16, downloads in order while the disk is too slow (D103 part B); part A fixed

- **Done:** "Download in order while the disk is too slow" (`disk_in_order`, off; remote protocol
  27): while the download is capped for a drive (part A), its torrents pick a 128 MiB window
  after the first piece still wanted first, rarest first inside it, then the rest in order
  (`PiecePicker::set_disk_order`, `Engine::apply_disk_order`). On the Gaming page under the
  download box in every GUI and the Web UI, and on the Setup Guide's disks page. 34 translations
  (Gemini's review changed seven); help text; the wiki in five languages (Disk and storage,
  Preferences reference, Setup Guide, FAQ; the last three had missed 1.3.15's change too).
- **Measured on the test SD card (1 GiB):** 93 s at 20 MB/s (A alone 113 s, before 131 s),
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
- **Measured on the test SD card (1 GiB):** 113 s at 20 MB/s against 131 s unpaced (which
  sat about 60 s at 0 MB/s), 70 s at 40 MB/s against 96 s; peers never dropped. Fixed on the way:
  the first version took the card's zero-filling for a 50 kB/s drive and kept the cap there.
  Still there: 20-70 s at the start on FAT (part B's).
- **Tests:** pace batches, the writer's wait, gap counting, the cap from a measured rate;
  workspace 2153 (macOS); clippy for macOS, Linux (core, nox, frontend) and Windows (core). New
  settings fixture 1.3.15 (the default changed; old files keep what they stored).
  `lt-swarm download-disk --no-pace` replaces `--slow-downloads`.
