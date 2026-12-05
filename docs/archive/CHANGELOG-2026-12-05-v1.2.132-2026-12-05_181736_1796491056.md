# Changelog archive: 1.2.132

Moved verbatim from the root changelog on 2026-12-05_181736_1796491056.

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
