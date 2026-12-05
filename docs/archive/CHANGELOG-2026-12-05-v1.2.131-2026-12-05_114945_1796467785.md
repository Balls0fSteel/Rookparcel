# Changelog archive: 1.2.131

Moved verbatim from the root changelog on 2026-12-05_114945_1796467785.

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
