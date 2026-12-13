# Peer download estimates on fast torrents (#32)

The [report](https://github.com/Balls0fSteel/Rookparcel/issues/32) showed several peers
at 3.1 MB/s on one torrent and 12.4 MB/s on another. The Peers tab should follow a change
in the rate at which a peer announces completed pieces, even above 32 pieces in five seconds.

- [x] Reproduce both values. In 1.3.26 the oldest of 32 HAVEs started the clock.
  At most 31 pieces contributed bytes and the divisor was at least five seconds.
  The resulting limits match 512 KiB and 2 MiB pieces respectively.
- [x] Keep 32 samples of cumulative bytes at least 200 ms apart (D96). A full history
  now covers at least 6.2 seconds. Every eligible HAVE adds its piece size between samples.
  The five-second minimum still smooths batches, and samples expire after one minute.
- [x] Run `cargo test -p rookparcel-core --lib util::stat::tests`. The new regression
  failed on 1.3.26. The tests cover a speed change, a batch over 4 GiB, a short final
  piece, idle decay, expiry and restart.

## Loopback checks on macOS

- [x] Use two scripted TCP peers with 512-piece torrents. After the five-second grace
  period, send 20 new HAVEs per second for 12 seconds, then 10 per second for 12 seconds.
  Read `PeerInfo` through the shared Peers tab model. The cell stayed blank during the
  grace period, after duplicates and just one new piece, and when the peer became a seed.

| Piece size | Expected MiB/s | 1.3.26 display | 1.3.27 display |
|---|---|---|---|
| 512 KiB | 10 → 5 | 3.1 → 3.1 MB/s | 10.0 → 5.0 MB/s |
| 2 MiB | 40 → 20 | 12.4 → 12.4 MB/s | 39.9 → 19.9 MB/s |

- [x] Transfer 192 MiB with 512 KiB pieces between two Rookparcel sessions, limiting
  the downloader to 10 MiB/s. From second 6 to second 14 it received 10,462,926 B/s.
  The seed estimated 10,448,521 B/s at second 14 (10.0 MB/s displayed). All bytes
  matched. These checks exercised the shared cell text headlessly.
