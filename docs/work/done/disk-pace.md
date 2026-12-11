# Writing at the disk's pace (D103)

Goal (the owner, 2026-12-11): downloading to an SD card "chokes up as soon as it starts to download faster"; a storage agnostic smart throttle, not tuning per kind of storage. Design and measurements: [DISKIO.md "Writing at the disk's pace"](../DISKIO.md#writing-at-the-disks-pace-proposed-d103).

## Owner's answers (2026-12-11_142312_1796995392)

- Q1: A first, then B.
- Q2: A on by default; B an opt-in box on the Gaming page, and offered in the Setup Guide too.
- Q3: A replaces "Slow downloads down (disk writes)" (`disk_slow_downloads`, now on by default).

## Done means

- A: on the owner's card, `lt-swarm download-disk --trace` runs without multi-second zero stretches or peers timing out, and gets the data onto the card faster than without (291 s for 2 GiB, 85-192 s for 1 GiB); an SSD run is no slower.
- B: in-order picking while A's cap holds, with its box (Gaming page, every GUI and the Web UI, Setup Guide), measured on the card.
- Wiki, DISKIO.md, CHANGELOG; version bumps.

## Checklist

- [x] A in core: per-drive syncer (`disk/pace.rs`), writers wait past a backlog, drain measured, engine cap from it (`engine/disk_limit.rs`); `disk_slow_downloads` default on (1.3.15).
- [x] A measured on the card (DISKIO.md "Part A as built"); tests; the SSD without a limit (no slower).
- [x] A's help texts and wiki.
- [x] B in the picker, the setting, its box on the Gaming page in four UIs, the Setup Guide option, strings in 34 languages (1.3.16).
- [x] B measured on the card (DISKIO.md "Part B as built").

## Findings

- 2026-12-11 Python on the card, 512 MiB in random order paced at about 100 MB/s, waiting for the card (`fsync`) every 16 or 64 MiB: on the card in 38 s or 27 s (13.4 / 19.1 MiB/s), the slowest sync 8.9 / 6.3 s. Without the waits, 1 GiB took 387 s. Larger batches do better (the system sorts within a batch).
- 2026-12-11_151401_1796998441: A in the engine, 1 GiB on the card: 113 s at 20 MB/s (unpaced 131 s), 70 s at 40 MB/s (unpaced 96 s); peers never dropped. The FAT start stall (20-70 s) is B's.
- `std`'s `sync_data` on Apple is `F_FULLFSYNC` (empties the drive's own cache too): the syncer calls `fsync` itself there.
- 2026-12-11_160540_1797001540: B in 1.3.16. A's syncing thread missed small batches after a fast sync (30 s idle wait), held files open and synced thousands of tiny files one by one: fixed (Linux and Windows test runs found it). Done; left: a hard disk, a share and a real swarm, never measured.
