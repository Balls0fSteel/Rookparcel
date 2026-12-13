# Changelog archive — 2026-12-11

Moved verbatim from the root changelog on 2026-12-13_232610_1797200770.

## 2026-12-11_212635_1797020795: 1.3.20, the pacing run on the test SD card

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
