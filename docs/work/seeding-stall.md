# Seeding stops after hours ([#30](https://github.com/Balls0fSteel/Rookparcel/issues/30))

All uploads can fall to zero after several hours. Restarting restores traffic.
Find the first failing step while peers still want data, preserve evidence before a
restart and verify any fix under the same conditions. The reporter also asked for
Logger levels and debug capture.

## Windows baseline, 2026-12-13

- [x] Verify the released 1.3.21 Windows x64 zip against its published SHA-256.
  The engine is unchanged through 1.3.24. Both runs use nox, force-started torrents,
  isolated state, verbose logs, loopback Web UI and a 172800 s deadline.
- [x] Start a control at 13:14 UTC. Only one private synthetic torrent
  on loopback. A fresh TCP peer requests 64 blocks of 16 KiB, checks every byte
  against the 1 MiB source, disconnects and waits 15 s before reconnecting.
- [x] Start a separate session at 13:16 UTC with the same check plus the official
  [Arch Linux](https://archlinux.org/download/) 2026.12.01 and
  [Ubuntu Server](https://releases.ubuntu.com/24.04/) 24.04.5 amd64 torrents.
  DHT enabled, automatic port mapping and LAN discovery off. Limits of 8 MiB/s down
  and 256 KiB/s up. Both ISOs found peers. Both sessions passed the first local check.
- [x] Arch completed and matched the SHA-256 on its official download page.
- [x] Ubuntu completed. Both ISOs uploaded to public peers before and after sleep.
  The first 19 failed local handshakes preceded seeding both ISOs at 13:27:44 UTC.
  One further handshake failed on Dec 14 at 10:46 UTC while Ubuntu was uploading.
  The next check passed.
- [ ] Check both logs through 2026-12-15 13:17 UTC, excluding the sleep gap.

## UPnP renewal, 2026-12-14

The reporter uses UPnP. The Windows baseline has automatic mapping off, so it
cannot test this path. With the default one-hour lease the first renewal is due
after 45 minutes. In 1.3.21 a single timeout disabled the device, preventing
either protocol from renewing again. An expired mapping could reduce incoming
connections. It does not explain an established peer stopping mid-transfer.

- [x] Reproduce with the loopback router. Drop the first TCP renewal reply
  after successful TCP and UDP mappings. Verify that UDP renews and TCP
  retries the original port. Check the failure message, delay cap and deletion.
- [x] Start a third Windows x64 nox run at 11:22:53 UTC from 1.3.34
  (`b8fbed6d`). Both 1.3.21 processes continued. Use independent copies of both
  ISOs, separate state and ports, the same loopback probe and upload limit,
  UPnP on and NAT-PMP off. Request a 120 s lease for renewal every 90 s.
- [x] The router accepted both initial mappings and the first TCP and UDP
  renewals. All four initial local checks passed, including one spanning
  renewal. Ubuntu uploaded to a public peer.
- [ ] Check the 48-hour run through 2026-12-16 11:23 UTC. Compare renewal
  failures and retries with local checks and per-ISO uploads. Both public
  sessions share the laptop and compete for peers.
- [ ] Compare TCP and UDP mapping entries, Logger timestamps, incoming peers
  and peer interest during a real stall before restarting. Confirm whether
  the router lost a mapping and whether renewal restores incoming connections.

## Connection saturation, 2026-12-14

Local core simulation on 1.3.26 and 1.3.34. Check 233 distinct single-block
seeds, use the global peer class on loopback TCP, disable discovery and port
mapping, leave upload slots unlimited and cap connections at 200. Fill all
slots across 11 torrents. Verify a 16 KiB upload from each and keep the peers
connected but uninterested. Queue 11 listeners on 11 other torrents.

- With turnover every 2 s for four rounds, both versions served 0/11 waiting
  peers and accepted 0/44 new handshakes. All 11 established peers could
  request another block. Releasing 11 connections let all 11 listeners
  receive verified blocks without restarting. Starting with 189 connections
  on 1.3.34 also let all 11 through.
- Moving all listeners to the busiest torrent let four through in four
  rounds on each version. At the global cutoff, `peer_turnover` considers
  replacement candidates only on the busiest torrent.
- With normal turnover timing on 1.3.26, after 101 s the busiest torrent
  served one replacement in the control. Other torrents still served none
  in the separate run until slots opened. That run used an 8 MiB Rust
  thread stack after a debug file-check stack overflow during setup.
- With 200 connections spread across 200 seeds on 1.3.26, 11 previously
  active, the same wait ended when the live cap rose from 200 to 211.
  All 11 queued transfers verified in under a second.

This reproduces starvation of new demand when the cap stays full. It does
not explain an established interested peer failing to get data. During a
stall, record actual connection count and peer interest before changing
anything. If saturated, try raising only the cap and observe new transfers.

### 1.3.36 regression

At the hard limit, count torrents other than the busiest that can dial now.
Free at most one idle connection per waiting torrent, capped by the session
turnover share (eight at 4% of 200). The normal scheduler assigns the slots.
The cap and timing defaults are unchanged.

- The original two-second simulation served all 11 waiting peers by the
  third round in both layouts, before releasing connections or raising the
  limit. The original 11 peers could still request data.
- The checked-in test keeps the first 11 peers interested and checks each
  file sequentially to isolate turnover from bulk checking. On 1.3.35 all
  11 new peers timed out. On 1.3.36 all received verified blocks, and the
  first 11 received another block. The two-torrent case runs by default.
- For the full test allow over 400 sockets. Run
  `CARGO_INCREMENTAL=0 nice -n 19 cargo test -p rookparcel-core --test peer_turnover -- --include-ignored`.

### Windows x64 laptop, 1.3.37

On 2026-12-14 at 13:04 UTC the debug tests from `a9e5d4d7` passed with
the default thread stack. The disk worker completed all 233 checks in order
before shutdown. The checked-in turnover regression also passed.

With 200 connections across either 11 or 200 seeds, both two-second
simulations served 8/11 queued peers by the first sample and 11/11 by
the second (about 5.1 s from startup). All 11 original transfers verified
at the cap. Neither run accepted any of the 44 separate inbound probes.
These results demonstrate recovery for known peers the client can dial.
The three existing Windows runs continued throughout.

### Incoming connections at capacity, 1.3.38

The new inbound transfer check reproduced a connection reset on 1.3.37.
At capacity, one extra socket may now complete its handshake. Only a
validated peer can replace an idle connection. A full session with no
idle peer still refuses the newcomer. Per-torrent limits still apply.

On 2026-12-14 at 13:11 UTC both Windows x64 loopback simulations accepted
44/44 inbound handshakes, up from 0/44. Both served all 11 queued peers
by the second sample (about 5.2 s with two-second turnover) and verified
the original 11 transfers. The separate 233-seed regression verified
blocks for 11 additional inbound peers and measured 200 connected peers.
All six turnover tests passed on Windows and macOS, including uTP, invalid
and stalled handshakes and a fully busy session. All three laptop runs
continued. Internet reachability and the reporter's stall remain unverified.

## Sleep interruption, 2026-12-13

Both logs have an 83-minute gap from about 16:23 to 17:46 UTC.
Exclude it from stall measurements. Both original processes
resumed and verified local transfers. One Web API sample returned HTTP 403
after wake. The next sample succeeded. Before the gap, Arch had uploaded
21,512,192 bytes and Ubuntu 161,476,692 bytes. A public Ubuntu peer connected
after wake. The owner disabled the AC sleep timer. Both AC sleep and hibernate
timers now read zero. The original deadlines stand.

## Early handshake failures

The public session served four complete checks, then rejected nine consecutive
handshakes at 132–252 s while both ISOs were downloading. The first rejection
coincided with 200 active peers. After Arch finished the count dropped to 128
at 264 s. The next check verified all 64 blocks without a restart. The isolated
control passed its first 15 checks. Neither ISO had recorded a public upload yet.

`Engine::incoming_over_limit_with` counts all peer slots against the default
200, including connections in progress. The session line counts only active
peers. A reading just under 200 can still mean there is no room. In three
loopback trials on macOS with `connections_limit=2`, two peers received data,
a third handshake failed, and after one peer left a fresh connection verified
16 KiB in the same process. This explains a possible transient refusal during
downloads. It does not establish a sustained failure while seeding.

## Interpreting the run

The test account's `rook30` folder holds the scripts and the two run directories
(`test-20261213-141428`, `swarm-20261213-141645`). In each, `checks.log` records UTC,
resource use and transfer failures by phase. Match these against elapsed seconds
in `seed.log` and check `errors.log`. Keep peer addresses and credentials out of Git.
The tasks run once in the signed-in session and have no automatic restart.

Use the **per-ISO** uploaded byte counters, not session totals, which include the
test peer. Compare interested peers allowed to download (`U`) and choked (`u`)
with actual send rates. Zero upload with no interested peers is inconclusive.
If the test peer also stalls, compare TCP connect, handshake, unchoke and block
delivery with the control. Check for sleep, process exit or a blocked API before
attributing a gap to the engine.

A pass leaves the Win32 GUI, ordinary queue and goal settings, inbound reachability
and long idle periods untested. The periodic local peer itself keeps the session
active. If needed, repeat without that traffic and probe only after a stall.
