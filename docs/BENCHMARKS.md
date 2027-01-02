# Benchmarks against other clients

Rookparcel's daemon (`rookparcel-nox`) measured beside the daemons of qBittorrent, Transmission,
Deluge and rTorrent, on the same machine with the same torrents. The
[website](../site/benchmarks.html) shows selected comparisons. This file includes
the latest measurements and the method for repeating them.
The harness is `tools/bench/bench.py` (Python 3, standard library; Deluge's RPC needs
`pip install deluge-client`) and `tools/bench/summarize.py` turns its JSON lines into tables.

## Five clients across two DigitalOcean regions, 2027-01-02

[Raw client measurements](benchmarks/2027-01-02-digitalocean-c4-network.jsonl) ·
[TCP checks](benchmarks/2027-01-02-digitalocean-c4-iperf.jsonl) ·
[Benchmark code](../tools/bench/bench.py)

Two DigitalOcean CPU-Optimized c-4 machines each had four dedicated vCPUs, 8 GiB
of RAM and Ubuntu 26.04.1 x86-64. One qBittorrent seed in London (Xeon Platinum
8280) served each client in turn in Amsterdam (Xeon Platinum 8358). The receiver
did not expose the SHA-NI CPU flag. The route used public IPv4 addresses and
could stay on DigitalOcean's network. Home connections, disks, desktop UIs and
swarms with more peers can give different results.

### Downloading 1 GiB from one seed

Medians of five runs per client. Parentheses show the minimum and maximum.

| Client | Add to done (s) | First bytes (s) | First bytes to done (s) | Payload rate (Mbit/s) | CPU (s/GiB) |
|---|---:|---:|---:|---:|---:|
| Rookparcel 1.3.78 | 9.79 (8.79–9.81) | 3.43 | 6.36 | 1,351 (1,346–1,603) | 8.07 |
| qBittorrent 5.3.2 | 10.01 (10.00–10.06) | 4.36 | 5.65 | 1,520 (1,512–1,523) | 4.14 |
| Transmission 4.1.5 | 48.52 (48.03–48.53) | 22.82 | 25.65 | 335 (333–340) | 6.47 |
| Deluge 2.2.0 | 9.29 (9.02–9.80) | 4.38 | 4.91 | 1,749 (1,585–1,816) | 6.36 |
| rTorrent 0.16.33 | 6.53 (6.28–7.52) | 0.06 | 6.47 | 1,328 (1,151–1,381) | 4.92 |

rTorrent finished first overall. Deluge had the highest median payload rate
after the first bytes arrived. Rookparcel got its first bytes sooner than
qBittorrent, then took longer to transfer the file. The 0.22 s gap in median
total time is smaller than one completion poll. Rookparcel used 1.95 times
as much CPU per GiB as qBittorrent on this receiver. The test did not isolate
the cost of hashing.

Each of five rounds rotated the starting client by one. All 25 downloads passed
an independent whole-file SHA-1 check. Both hosts generated the same private
torrent with 1 MiB pieces using Python 3.14.4. The payload lived on tmpfs.
Each run used a fresh profile and a local tracker that returned just the remote
seed. The seed accepted TCP from the receiver only.

- **Add to done** starts at the add request and ends when the client reports
  completion, polled about every 250 ms. **First bytes** is the delay from add
  until Linux first shows bytes received on the peer connection, sampled about
  every 50 ms. This can include the handshake.
- **Payload rate** divides the file size in decimal megabits by the time from
  first bytes to completion in each run, then takes the median. The raw
  `mib_per_s` field measures only the middle 10–80%. The last socket sample can
  miss bytes as the connection closes. File verification uses the saved data.
- **CPU** counts user and system time of the receiving client from add to
  completion. It excludes the seed and the independent file check.
- **Link checks** used iperf3 3.20 in reverse mode for three 512 MiB transfers
  before and three after. Both sets had a median of 1,429 Mbit/s. Five checks
  lasted 3.005 s and one lasted 4.005 s (1,072 Mbit/s). These short, fixed-size
  checks establish gigabit connectivity. Their coarse timing and different
  measurement boundaries make them unsuitable as a speed ceiling.

### Adding and restoring 10,000 torrents

Medians of three runs per client. Parentheses show the minimum and maximum.

| Client | Add (s) | RSS after add (MiB) | Restart and list all (s) | RSS after restart (MiB) |
|---|---:|---:|---:|---:|
| Rookparcel 1.3.78 | 4.87 (4.83–5.29) | 338.2 | 0.72 (0.72–0.76) | 75.1 (75.1–75.4) |
| qBittorrent 5.3.2 | 3.14 (2.68–3.25) | 759.7 | 2.13 (2.06–2.21) | 724.4 (724.3–725.2) |
| Transmission 4.1.5 | 12.38 (12.32–12.47) | 329.8 | 2.93 (2.87–2.97) | 328.5 (328.4–328.7) |
| Deluge 2.2.0 | 522.88 (521.98–523.03) | 893.3 | 8.12 (7.95–8.16) | 701.6 (701.3–702.0) |
| rTorrent 0.16.33 | 40.48 (39.83–41.88) | 1,381.8 | 2.23 (2.23–2.24) | 1,426.3 (1,423.2–1,427.4) |

All 15 runs restored exactly 10,000 entries. Rookparcel listed the full library
in the shortest time after restart and used the least memory then, about 90%
less than qBittorrent. qBittorrent added the library fastest. Transmission had
the lowest RSS immediately after adding. Deluge spent almost all of its add time
inside the batch requests.

The receiver ran these tests after all downloads. Each client added the same
synthetic torrents through its own API, with no payload files and an unreachable
local tracker. Times include API and batching overhead. Restart time ends when
the client lists all 10,000. RSS is resident memory across the process tree,
measured after 15 seconds to settle and 15 seconds idle following each add or
restart. Transmission ran under its service account. Its proportional memory
(PSS) was unreadable, so its PSS fields are recorded as `null` in place of
the harness's original zero placeholders. RSS was available for all clients.
The January 1 measurements used 60 seconds for each interval, different
hardware and a local seed. Compare clients within a run.

### Versions and reproduction

We used the latest stable client releases available for this run and checked the
versions reported by the running clients.

- [Rookparcel 1.3.78](https://github.com/Balls0fSteel/Rookparcel/releases/tag/v1.3.78)
  used the published Linux x86-64 daemon checked against `SHA256SUMS`.
- [qBittorrent 5.3.2](https://www.qbittorrent.org/download.html) used the team's
  stable Ubuntu PPA on both machines, with libtorrent-rasterbar
  `2.1.3.git20261224.f842b09db3`.
- [Transmission 4.1.5](https://github.com/transmission/transmission/releases/tag/4.1.5)
  was built from the upstream source archive with CMake in Release mode, targeting
  `transmission-daemon`.
- [Deluge 2.2.0](https://pypi.org/project/deluge/2.2.0/) used a separate virtual
  environment with Ubuntu's libtorrent-rasterbar 2.0.12 Python bindings. The
  qBittorrent PPA's newer bindings lacked an API this Deluge version uses.
- [rTorrent 0.16.33](https://github.com/rakshasa/rtorrent/releases/tag/v0.16.33)
  was built with matching Rakshasa libtorrent 0.16.33, debug disabled and
  XMLRPC-C enabled. We checked the SHA-256 digests of all three source archives
  before building.

Start with the [Linux setup](#running-it-again) on disposable hosts. Put the
intended binaries first on the receiver's PATH, set `ROOKPARCEL` to the released
daemon path and use a new output file. Allow the receiver alone to reach TCP
ports 49160 and 5201 on the seed. Keep all control interfaces on loopback.
Run the seed command first, with `iperf3 -s` running separately on that host.

```sh
~/.venv-linux/bin/python tools/bench/bench.py seed --mib 1024 --seed-port 49160 --timeout 1800
```

On the receiver, set `SEED_IPV4` to the seed address and wait for the seed to announce.

```sh
clients=rookparcel,qbittorrent,transmission,deluge,rtorrent
for i in 1 2 3; do iperf3 -c "$SEED_IPV4" -R -n 512M -J; sleep 2; done
~/.venv-linux/bin/python tools/bench/bench.py transfer --remote-seed "$SEED_IPV4" --seed-port 49160 \
  --mib 1024 --runs 5 --clients "$clients" --rookparcel "$ROOKPARCEL" --timeout 150 --out results.jsonl
for i in 1 2 3; do iperf3 -c "$SEED_IPV4" -R -n 512M -J; sleep 2; done
~/.venv-linux/bin/python tools/bench/bench.py many --count 10000 --runs 3 --clients "$clients" \
  --rookparcel "$ROOKPARCEL" --settle 15 --window 15 --timeout 180 --out results.jsonl
~/.venv-linux/bin/python tools/bench/summarize.py results.jsonl
```

## Rookparcel vs qBittorrent, 2027-01-01

One Hetzner CCX23 with four dedicated AMD EPYC Milan vCPUs, 16 GB RAM and Ubuntu 26.04.1
x86-64. We checked the released Linux binary of `rookparcel-nox` 1.3.78 against its release’s
`SHA256SUMS` and used Ubuntu’s `qbittorrent-nox` 5.1.4. We alternated which client ran first
in each round. Compare these columns with each other. The November five-client test used
an older Rookparcel release on a different server.

[Raw measurements](benchmarks/2027-01-01-hetzner-ccx23-1.3.78.jsonl) · [Test harness](../tools/bench/bench.py)

| Median (range) | Rookparcel 1.3.78 | qBittorrent 5.1.4 |
|---|---:|---:|
| Add 10,000 torrents (s) | 2.50 (2.31–3.00) | 2.26 (2.18–2.41) |
| RSS after adding (MiB) | 337.1 (321.4–347.9) | 629.1 (627.3–630.5) |
| Restart and list all (s) | 0.33 (0.33–0.33) | 1.74 (1.68–1.75) |
| RSS after restart (MiB) | 74.8 (74.7–74.9) | 611.3 (611.2–611.3) |
| Idle after restart (% of one core) | 0.033 (0.033–0.033) | 0.067 (0.050–0.067) |
| Add to completion, 2 GiB (s) | 6.05 (6.04–7.02) | 7.04 (6.80–8.51) |
| First byte to completion (s) | 2.60 (2.54–3.58) | 2.56 (2.36–4.03) |
| CPU s per GiB, whole download | 1.88 (1.84–1.93) | 2.66 (2.62–2.85) |
| Throughput, 10–80% (MiB/s) | 1358.5 (943.1–1378.3) | 1015.3 (914.8–1106.8) |
| CPU s per GiB, 10–80% | 1.82 (1.76–1.91) | 2.52 (2.38–2.69) |

All six library runs restored all 10,000 entries. Both RSS samples follow a 60 s settling
period and a 60 s idle window. Fields ending in `_mb` are bytes divided by 1,048,576.
qBittorrent added the library faster. Rookparcel restored it faster and used less memory.

All ten downloaded files matched the original. We used one local qBittorrent seed, TCP
loopback and tmpfs. For each run, subtract `first_byte_s` from `seconds` before taking the
median. The observed gap is below the 250 ms completion polling interval. The middle of
the transfer alone gives a different picture because it excludes the final pieces.
Whole-download CPU time covers the downloading client from add to completion, excluding
the seed and the harness’s independent file check. Internet or desktop results may differ.

To reproduce, use the [Linux setup](#running-it-again), start with a fresh results file and
set `ROOKPARCEL` to the verified release binary. Run the following in the repository root.

```sh
~/.venv-linux/bin/python tools/bench/bench.py transfer --mib 2048 --runs 5 --clients rookparcel,qbittorrent --rookparcel "$ROOKPARCEL" --timeout 150 --out results.jsonl
~/.venv-linux/bin/python tools/bench/bench.py many --count 10000 --runs 3 --clients rookparcel,qbittorrent --rookparcel "$ROOKPARCEL" --timeout 180 --out results.jsonl
```

## Engine, 2026-12-09 (1.2.151's peer-source rows against 1.2.149, on a Hetzner CCX23)

Did the Trackers tab's DHT, LSD and PeX rows (D97) slow the engine? `lt-swarm` built from 1.2.149 (`8caa87ef`) and 1.2.151 (`70678f6b`) on a CCX23 (4 dedicated AMD EPYC Milan vCPUs, fsn1, Ubuntu 26.04, Rust 1.100.1), five rounds alternating which goes first, the 100,000-torrent load in the first three; about 40 minutes. Raw output: `docs/benchmarks/2026-12-09-hetzner-ccx23-1.2.151-peer-sources.txt`. Medians, range in brackets:

| Measure | 1.2.149 | 1.2.151 |
|---|---|---|
| Loopback 1 GiB over uTP (MB/s; ns of CPU per byte) | 228 (177-231); 10.8 | 231 (142-234); 10.7 |
| Loopback 1 GiB over TCP | 569 (443-629); 4.6 | 598 (321-640); 4.4 |
| Loopback 512 MiB, 16 KiB pieces, TCP | 352 (292-378); 7.3 | 376 (322-382); 6.9 |
| 100,000 saved torrents restored (ms) | 1,570 (1,550-1,824) | 1,571 (1,551-1,574) |
| Heap per torrent (bytes) | 1,133 | 1,133 |
| Idle 60 s, polled each second (% of a core) | 0.03 (0.03-0.05) | 0.05 (0.05) |
| One status request, CPU (µs) | 50 (40-60) | 20 (20-50) |

- **No slowdown.** Every difference is inside the other version's range. The idle CPU is one 10 ms clock tick in 60 s apart, and `scale` (the simulated engine, which this change does not touch) moved within its own noise: a full update of 10,000 in 11.9 and 13.0 ms.
- **The rows' own cost** is paid only while a Trackers tab is open, once a second for the one torrent shown: three passes over its peer list. With a full list of 3,000 peers they took 5.7 µs on the M-series Mac (release build, 20,000 repeats, a throwaway test), about 0.0006% of a core. The announced sets live in the DHT and LSD sessions, so `Torrent` and the heap per torrent did not grow.

## Version history, 2026-11-22 (published 1.0.1 to 1.2.76, on a Hetzner CCX23)

The website's run: the published Linux releases 1.2.76 (the measured client), 1.2.69, 1.2.46, 1.2.29, 1.1.40 and 1.0.1 (the last two as PaTorrent), each checked against its release's `SHA256SUMS` by `fetch.sh`, beside the four other clients, on a Hetzner CCX23 (4 dedicated AMD EPYC Milan vCPUs with SHA extensions, 16 GB, Ubuntu 26.04.1, fsn1). 2026-11-22 20:11 to 2026-11-23 01:27 UTC, 5 h 15 min (transfer 24 min, 1,000 torrents 2 h 11 min, 10,000 torrents 2 h 40 min), about €0.95; the server uploaded and deleted itself, 0 servers and 0 keys left. 109 of 110 runs finished: one rTorrent transfer timed out at its API (120 s). Raw results: `docs/benchmarks/2026-11-22-hetzner-ccx23-1.2.76-history.jsonl`. The table is `summarize.py FILE --versions`.

| Measure | 1.0.1 | 1.1.40 | 1.2.29 | 1.2.46 | 1.2.69 | 1.2.76 |
|---|---|---|---|---|---|---|
| Download, MiB/s (median of 5, range) | 1,425 (1,333–1,455) | 1,401 (1,233–1,468) | 1,459 (1,386–1,534) | 1,425 (1,375–1,507) | 1,439 (1,310–1,470) | 1,469 (1,007–1,576) |
| Download, CPU s per GiB | 1.81 (1.79–1.85) | 1.81 (1.79–1.91) | 1.82 (1.69–1.86) | 1.83 (1.72–1.91) | 1.85 (1.79–1.90) | 1.80 (1.67–1.87) |
| 1,000 torrents: add (s) | 0.17 (0.16–0.20) | 0.16 (0.16–0.19) | 0.18 (0.16–0.19) | 0.19 (0.18–0.20) | 0.56 (0.54–0.57) | 0.55 (0.53–0.56) |
| 1,000 torrents: memory after a restart (MB) | 15.1 (15.1–15.2) | 21.0 (20.9–21.1) | 21.4 (21.4–21.6) | 21.4 (21.3–21.6) | 21.7 (21.7–21.9) | 21.9 (21.7–21.9) |
| 1,000 torrents: idle CPU (%) | 0.05 (0.03–0.05) | 0.03 (0.03–0.05) | 0.03 (0.03–0.05) | 0.03 (0.03–0.03) | 0.03 (0.02–0.03) | 0.03 (0.03–0.03) |
| 10,000 torrents: add (s) | 1.76 (1.60–1.78) | 1.81 (1.74–1.86) | 1.82 (1.80–1.83) | 1.85 (1.80–1.95) | 5.26 (5.10–10.86) | 5.39 (5.35–5.53) |
| 10,000 torrents: start with all listed (s) | 0.22 (0.22–0.22) | 0.23 (0.22–0.23) | 0.22 (0.22–0.23) | 0.22 (0.22–0.25) | 0.22 (0.22–0.22) | 0.22 (0.22–0.22) |
| 10,000 torrents: memory after a restart (MB) | 60.3 (60.3–60.4) | 66.3 (66.1–66.4) | 66.9 (66.8–67.0) | 67.2 (67.2–67.9) | 67.3 (67.2–69.4) | 67.5 (67.4–69.4) |
| 10,000 torrents: idle CPU (%) | 0.05 (0.03–0.05) | 0.07 (0.05–0.07) | 0.22 (0.22–0.22) | 0.03 (0.02–0.03) | 0.03 (0.02–0.05) | 0.03 (0.03–0.03) |
| Empty session, memory (MB) | 9.6 (9.5–9.7) | 15.4 (15.4–15.8) | 15.8 (15.7–16.0) | 16.1 (15.6–16.1) | 16.1 (16.0–16.3) | 16.0 (15.9–16.1) |

- **Adding is about three times slower since a release after 1.2.46** and before 1.2.69: 10,000 torrents in 5.3-5.4 s against 1.8 s, 1,000 in 0.55 s against 0.17-0.19 s; qBittorrent took 2.0 s for 10,000 here. The 2026-11-19 run's 1.2.69 (5.25 s) agrees. *Found 2026-11-23:* 1.2.57's flush (`sync_all`, D70) in every settings write, and nox wrote its `webui.json` after every added torrent even unchanged; 1.2.77 writes only a changed file. The published Windows builds on the test PC, 1,000 torrents in batches of 100: 1.2.46 0.61 s, 1.2.54 0.58 s, 1.2.57 1.59 s, 1.2.63-1.2.69 1.61-1.70 s, 1.2.77 0.25 s; 10,000: 1.2.46 6.4 s, 1.2.54 10.0 s, 1.2.69 28.6 s, 1.2.77 3.0 s.
- **1.2.77 measured, 2026-11-23** (another CCX23, fsn1, 10:28–12:12 UTC, `many` only, three rounds, 1.2.77 / 1.2.76 / 1.2.46 published releases and qBittorrent; `2026-11-23-hetzner-ccx23-1.2.77-add.jsonl`): 10,000 torrents added in 1.59 s (1.49-1.76; 2.0 CPU s) / 16.2 s / 2.33 s, qBittorrent 2.16 s (5.0 CPU s); 1,000 in 0.48 / 1.58 / 0.38 s, qBittorrent 0.25 s. 1.2.76 took three times as long as on 2026-11-22's server: the flush waits for that server's disk. Start-up, memory and idle CPU match across the three.
- **1.2.29's idle CPU at 10,000** (0.22 %, the metadata re-read and the local peer discovery walk) is gone from 1.2.30 on, as on the VM in 2026-11-10; everything else is flat across the six, apart from the 1.1.17 update check's ~6 MB.
- **Against the other clients** Rookparcel 1.2.76 is the fastest and cheapest download (1,469 MiB/s, 1.80 CPU s per GiB; qBittorrent 1,080 and 2.46, Deluge 1,033 and 2.45, rTorrent 712 and 2.05, Transmission 62.4 and 4.06), the smallest after a restart with 10,000 (67.5 MB; qBittorrent 612) and the quietest idle (0.03 %).
- The first download of the session was slow again (1.2.76, round 1: 1,007 MiB/s): the position effect described under 2026-11-11.

## Release check again, 2026-11-19 (1.2.70, on a Hetzner CCX23)

The same check on a rented Hetzner Cloud server (CCX23: 4 dedicated vCPUs of an AMD EPYC "Milan" under KVM, with SHA extensions, 16 GB, Hetzner's Ubuntu 26.04 image, Falkenstein), 2026-11-19 from 09:04 to 12:34 UTC, 3 h 30 min (transfer 21 min, 1,000 torrents 80 min, 10,000 torrents 109 min); all 66 runs finished. Started with `launch-hetzner.ps1` (see "Running it on a rented machine"). Rookparcel was built on the server from `main` at `d28b2220` (it reports `1.2.70-dev.d28b222`; the engine is that of `52f0eda3`, only benchmark files changed) and from the `v1.2.69` tag as the control, Rust 1.100.0. Raw results: `docs/benchmarks/2026-11-19-hetzner-ccx23-1.2.70.jsonl`. These figures compare with each other only, not with the DigitalOcean run below or the VM. Since 2026-11-22 the website shows this run (the owner's request), with the source-built Rookparcel named as such.

| Measure | 1.2.69 | 1.2.70-dev.d28b222 |
|---|---|---|
| Download, MiB/s (median of 5, range) | 1,413 (1,235–1,491) | 1,371 (980–1,470) |
| Download, CPU s per GiB | 1.87 (1.78–1.97) | 1.89 (1.79–1.98) |
| 1,000 torrents: add (s) | 0.52 (0.47–0.57) | 0.52 (0.51–0.56) |
| 1,000 torrents: start with all listed (s) | 0.08 (0.08–0.08) | 0.08 (0.08–0.08) |
| 1,000 torrents: memory after a restart (MB) | 21.9 (21.7–22.0) | 22.0 (21.9–22.0) |
| 1,000 torrents: idle CPU (%) | 0.02 (0.02–0.03) | 0.02 (0.02–0.03) |
| 10,000 torrents: add (s) | 5.25 (5.12–5.30) | 5.29 (5.20–5.57) |
| 10,000 torrents: start with all listed (s) | 0.22 (0.22–0.23) | 0.22 (0.22–0.23) |
| 10,000 torrents: memory after a restart (MB) | 67.6 (67.6–67.7) | 67.6 (67.5–69.4) |
| 10,000 torrents: memory right after adding (MB) | 322 (321–332) | 322 (310–337) |
| 10,000 torrents: idle CPU (%) | 0.03 (0.03–0.03) | 0.05 (0.03–0.05) |
| Empty session, memory (MB) | 16.3 (16.3–16.4) | 16.3 (16.2–16.4) |

- **Idle CPU: no difference at this resolution.** At 10,000 torrents the after-restart median (the table's) is one 10 ms tick higher again, as on DigitalOcean (ticks 3, 2, 3 against 2, 2, 2), but the window right after adding leans the other way in both runs; over both windows 1.2.70 counted 15 ticks against 14 here and 22 against 23 there.
- **The 10,000-listed delay did not reproduce:** 0.22-0.23 s for both builds in all three rounds. The listing is three times faster here, so the same share would be about 0.013 s, under what the harness resolves: not reproduced, not refuted (BACKLOG "Disk and storage").
- **With SHA extensions Rookparcel's download costs the least CPU of the five** (1.89 s per GiB; rTorrent 2.11, qBittorrent 2.56, Deluge 2.62, Transmission 4.09) and is the fastest (1,371 MiB/s; qBittorrent 1,015, Deluge 996, rTorrent 689, Transmission 62.5). Against qBittorrent in the same run it used 0.74 times its CPU per GiB here and 1.86 times on the Xeon without SHA extensions, which points at the portable SHA-1 again; it is still not measured alone.
- **The other clients with 10,000 torrents after a restart:** qBittorrent 612 MB and 0.05 % idle, Transmission 328 MB and 0.45 %, Deluge 701 MB and 0.20 %, rTorrent 2,143 MB, 1.93 % and 30 s to list them all; Rookparcel 67.6 MB, 0.05 % and 0.22 s.
- The first download of the session was slow again (1.2.70, round 1: 980 MiB/s, the seed at 3.3 CPU s against 2.1-2.7 later): the position effect described under 2026-11-11.

## Release check, 2026-11-18 (1.2.70 before its release, on a rented server)

The full run on a rented DigitalOcean server (`c-4`: 4 dedicated vCPUs of an Intel Xeon Platinum 8280 at 2.7 GHz under KVM, 8 GB, DigitalOcean's Ubuntu 26.04 image, Amsterdam), 2026-11-18 from 20:12 to 23:50 UTC, 3 h 38 min; all 66 runs finished. Set up with `tools/bench/cloud/` (see "Running it on a rented machine"). Rookparcel was built on the server with the release command from `main` at `52f0eda3` (it reports `1.2.70-dev.52f0eda`) and from the `v1.2.69` tag as the control, Rust 1.100.0: not the published tarballs, so these figures check 1.2.70 and stay off the website. Raw results: `docs/benchmarks/2026-11-18-digitalocean-c4-1.2.70.jsonl`. **Not comparable with the VM's tables below:** a slower CPU, half the vCPUs, and no SHA extensions.

| Measure | 1.2.69 | 1.2.70-dev.52f0eda |
|---|---|---|
| Download, MiB/s (median of 5, range) | 350 (344–354) | 354 (248–358) |
| Download, CPU s per GiB | 8.56 (8.50–8.71) | 8.49 (8.41–10.57) |
| 1,000 torrents: add (s) | 0.74 (0.73–0.80) | 0.74 (0.73–0.78) |
| 1,000 torrents: start with all listed (s) | 0.59 (0.58–0.62) | 0.59 (0.58–0.59) |
| 1,000 torrents: memory after a restart (MB) | 21.8 (21.8–22.0) | 21.9 (21.8–21.9) |
| 1,000 torrents: idle CPU (%) | 0.03 (0.03–0.05) | 0.03 (0.03–0.03) |
| 10,000 torrents: add (s) | 7.56 (7.46–8.98) | 7.79 (7.49–8.32) |
| 10,000 torrents: start with all listed (s) | 0.64 (0.63–0.65) | 0.68 (0.66–0.70) |
| 10,000 torrents: memory after a restart (MB) | 67.5 (64.9–67.5) | 67.5 (67.4–68.0) |
| 10,000 torrents: memory right after adding (MB) | 312 (310–312) | 312 (310–312) |
| 10,000 torrents: idle CPU (%) | 0.05 (0.05–0.07) | 0.07 (0.05–0.07) |
| Empty session, memory (MB) | 16.2 (16.1–16.3) | 16.2 (16.1–16.2) |

- **The round-robin connect loop costs no measurable idle CPU:** the same ranges at 1,000 and 10,000 torrents; the 10,000 medians are one 10 ms clock tick apart over the 60 s window (0.0167 % per tick).
- **To watch:** with 10,000 torrents, 1.2.70 listed all of them 0.04 s later after a restart in all three rounds (the ranges do not touch). The harness polls every 0.1 s, so this is under one poll step; the per-torrent `CheckStarted` message of the resume check is a candidate.
- **The other clients here** (same packages as on the VM): download 528 MiB/s for qBittorrent (4.56 CPU s per GiB), 533 for Deluge (4.63), 528 for rTorrent (3.45), 62.4 for Transmission (5.70). With 10,000 torrents after a restart: qBittorrent 592 MB and 0.08 % idle, Transmission 327 MB and 1.33 %, Deluge 701 MB and 0.30 %, rTorrent 2,143 MB, 3.87 % and 77 s to list them all.
- **Rookparcel's download costs about twice the others' CPU on this CPU** (8.5 s per GiB against 3.5-4.6), the reverse of the VM (1.01 against 1.86-1.93). Most of it is user time in the ten disk threads, about 1.34 s each per 2 GiB. The Xeon 8280 has no SHA extensions, so Rookparcel's portable SHA-1 runs instead of its SHA-NI path; that is the suspect, not yet measured on its own (BACKLOG "Disk and storage").
- The first download of the session was slow again (1.2.70, round 1: 248 MiB/s, the seed at 7.6 CPU s against about 3 later): the position effect described under 2026-11-11.

## Results, 2026-11-11 (Rookparcel 1.2.46)

Run on the VMware VM described under Limits (8 GB), 2026-11-11 from 00:11 to 04:30 with the host left alone; raw results in `docs/benchmarks/2026-11-11-ubuntu-vm-1.2.46.jsonl`. Transfer: 2 GiB, 5 runs each, medians with the range; throughput and CPU between 10% and 80% of the payload. Many torrents: 3 runs per count, medians; memory and idle CPU after the restart. All 88 runs finished, Deluge's too. The other clients are the same packages as before and measure as on 2026-10-27 and 2026-11-09.

- Right after adding 10,000, Rookparcel used 326 MB (qBittorrent 635, Transmission 328, Deluge 904, rTorrent 2,102).
- rTorrent still slows to about 32 MB/s near the end of a download; Transmission still holds 62.3-62.4 MiB/s from one peer.
- **The session's first download is slow for whichever client makes it,** and round 1 starts with Rookparcel. This time, minutes after the VM had booted, it ran at 349 MiB/s with 21.6 s of CPU, all of it system time in the eight disk threads (2,124 MiB/s on 2026-10-27 and 2026-11-09). Checked afterwards (`2026-11-11-ubuntu-vm-first-run-check.jsonl`): the four Rookparcel versions alone on the warm VM, 1.2.46 first: 1,924 MiB/s in its first run, 3,140 median; then 1.0.1 put first, twice: 1,955 and 1,822 MiB/s, with 1.2.46 right after it at 3,161 and 3,599. So it is the position, not the version; the medians are not touched by it. Why the first writer to the tmpfs pays is not looked into (the guest's memory being touched for the first time is the guess).

### Transfer

| Client | Version | Runs | Throughput (MiB/s) | range | CPU s per GiB | range | First byte to done (s) |
|---|---|---|---|---|---|---|---|
| Rookparcel | rookparcel-nox 1.2.46 | 5 of 5 | 3,148 | 349–3,160 | 1.01 | 0.99–13.48 | 1.5 |
| qBittorrent | v5.1.4 | 5 of 5 | 1,550 | 1,247–1,766 | 1.93 | 1.81–2.11 | 2.6 |
| Transmission | Transmission 4.1.1 (56442e2929) | 5 of 5 | 62.3 | 62.3–62.4 | 2.75 | 2.74–2.79 | 41.3 |
| Deluge | Deluge 2.2.1.dev0+20250824 (libtorrent 2.0.12.0) | 5 of 5 | 1,661 | 1,467–1,896 | 1.86 | 1.67–1.96 | 1.7 |
| rTorrent | rTorrent 0.9.8 (libtorrent 0.13.8) | 5 of 5 | 1,870 | 1,526–1,985 | 0.89 | 0.86–1.02 | 127 |

### 1,000 torrents

| Client | Add (s) | Start with all listed (s) | Memory, RSS (MB) | PSS (MB) | Idle CPU (%) | Empty RSS (MB) |
|---|---|---|---|---|---|---|
| Rookparcel | 0.1 | 0.07 | 21.5 | 14.3 | 0.07 | 15.8 |
| qBittorrent | 0.1 | 0.17 | 105 | 89.5 | 0.05 | 53.6 |
| Transmission | 0.5 | 0.10 | 52.4 | 39.8 | 0.12 | 20.9 |
| Deluge | 51.2 | 0.84 | 135 | 120 | 0.13 | 68.3 |
| rTorrent | 1.2 | 0.56 | 230 | 219 | 0.07 | 16.4 |

### 10,000 torrents

| Client | Add (s) | Start with all listed (s) | Memory, RSS (MB) | PSS (MB) | Idle CPU (%) | Empty RSS (MB) |
|---|---|---|---|---|---|---|
| Rookparcel | 1.2 | 0.20 | 67.1 | 59.9 | 0.07 | 15.6 |
| qBittorrent | 1.2 | 0.86 | 612 | 596 | 0.10 | 53.6 |
| Transmission | 5.1 | 1.01 | 327 | 314 | 1.13 | 20.8 |
| Deluge | 518 | 5.91 | 701 | 686 | 0.42 | 68.4 |
| rTorrent | 25.1 | 21.70 | 2,142 | 2,132 | 1.70 | 16.5 |

### Rookparcel 1.0.1, 1.1.40, 1.2.29 and 1.2.46 in the same rounds

The published 1.0.1, 1.1.40 and 1.2.29 Linux releases ran as `--control` entries beside 1.2.46. Medians with the range.

| Measure | 1.0.1 | 1.1.40 | 1.2.29 | 1.2.46 |
|---|---|---|---|---|
| Download, MiB/s (median of 5, range) | 3,132 (3,071–3,180) | 3,158 (3,081–3,614) | 3,164 (2,739–3,631) | 3,148 (349–3,160) |
| Download, CPU s per GiB | 1.02 (0.96–1.04) | 1.01 (0.91–1.03) | 1.06 (0.88–1.16) | 1.01 (0.99–13.48) |
| 1,000 torrents: add (s) | 0.12 (0.12–0.12) | 0.12 (0.11–0.12) | 0.11 (0.11–0.13) | 0.12 (0.11–0.12) |
| 1,000 torrents: start with all listed (s) | 0.07 (0.07–0.07) | 0.07 (0.07–0.07) | 0.07 (0.07–0.07) | 0.07 (0.07–0.08) |
| 1,000 torrents: memory after a restart (MB) | 15.0 (15.0–15.0) | 20.9 (20.8–20.9) | 21.5 (21.4–21.5) | 21.5 (21.4–21.6) |
| 1,000 torrents: memory right after adding (MB) | 50.1 (50.1–50.1) | 55.9 (55.8–56.0) | 56.5 (56.5–56.5) | 56.5 (56.5–56.5) |
| 1,000 torrents: idle CPU (%) | 0.05 (0.03–0.10) | 0.07 (0.05–0.12) | 0.10 (0.05–0.12) | 0.07 (0.02–0.07) |
| 10,000 torrents: add (s) | 1.06 (1.04–1.24) | 1.39 (1.08–1.40) | 1.37 (1.30–1.39) | 1.18 (1.12–1.36) |
| 10,000 torrents: start with all listed (s) | 0.20 (0.19–0.20) | 0.20 (0.19–0.20) | 0.20 (0.20–0.20) | 0.20 (0.20–0.20) |
| 10,000 torrents: memory after a restart (MB) | 60.2 (60.2–60.3) | 66.2 (66.1–66.2) | 67.0 (66.8–67.0) | 67.1 (67.1–67.1) |
| 10,000 torrents: memory right after adding (MB) | 319 (319–321) | 316 (316–326) | 316 (316–317) | 326 (318–327) |
| 10,000 torrents: idle CPU (%) | 0.13 (0.12–0.15) | 0.12 (0.10–0.15) | 0.35 (0.25–0.37) | 0.07 (0.07–0.07) |
| Empty session, memory (MB) | 9.4 (9.4–9.4) | 15.5 (15.4–15.5) | 15.7 (15.7–15.8) | 15.6 (15.6–15.8) |

- **The idle CPU regression is gone in a published release:** 0.07% with 10,000 torrents in all three rounds, against 0.35% for 1.2.29 beside it and 0.12-0.13% for 1.0.1 and 1.1.40.
- **Unchanged:** download speed and CPU per GiB, add, start, memory after a restart.
- **To watch:** memory right after adding 10,000 was 326 MB in two rounds of three (318 in the third) against 316-319 for the older versions; the ranges touch, three runs do not settle it.

## Engine and GUIs, 2026-11-11 (1.2.46 against 1.2.29 and 1.0.1)

On the development PC (Windows 11, i9-13900K) right after the VM run, release builds; raw output in `docs/benchmarks/2026-11-11-engine-1.2.46.txt` and `2026-11-11-win32-gui-100k-1.2.46.txt`.

**Engine alone** (`lt-swarm` built from each tag, the CI set, alternating, three rounds): no difference. 10,000 simulated torrents update in 7-9 ms; 256 MiB over loopback at 296-317 MB/s (one 1.2.29 round at 143); 5,000 torrents parsed in 130-169 ms (1.0.1: 155-159, 1.2.29: 174-178); 1,000 saved torrents restored in 15-21 ms (1.0.1: 22-24, 1.2.29: 24-33). `load --count 100000 --idle 60`, four runs each: restored in 1,314-1,352 ms (1.2.29: 1,274-1,305; 1.0.1: 1,160-1,459), 184 MB (184; 182), idle 0.03-0.16% (0.03-0.10%; 0.00-0.05%; one or two 15.6 ms clock ticks apart).

**Win32 GUI, 100,000 saved torrents** (the published zips, each on state its own `lt-swarm` wrote, a fresh copy per run, `ROOKPARCEL_BENCH=1` on the hidden desktop, three rounds with the first version rotating):

| Measure | 1.0.1 | 1.2.29 | 1.2.46 |
|---|---|---|---|
| All rows listed after start (s) | 1.27 | 1.36-1.38 | 1.37-1.49 |
| Idle 60 s, GUI thread (% of a core) | 0.13-0.26 | 0.13-0.23 | 0.10-0.21 |
| Idle 60 s, whole process (%) | 0.29-0.44 | 0.81-0.86 | 0.21-0.42 |
| Working set after 60 s idle (MB) | 258 | 271-279 | 263-272 |
| Sort by Name / Size / Status (ms) | 45-53 / 18-19 / 57-59 | 51-57 / 19-22 / 57-65 | 49-53 / 18 / 61-64 |
| Select All (ms) | 4.1-5.0 | 3.5-4.0 | 3.6-3.9 |
| Add a magnet / remove one, until painted (ms) | 14-18 / 16-19 | 14-18 / 12-15 | 13-16 / 11-18 |
| Remove 1,000, wall (ms) | 484-604, once 1,463 | 470-502 | 480-611 |

- **Fixed:** the process's idle CPU is back at 1.0.1's level (1.2.30's fix, now measured on a published build).
- **Still there:** the list comes 0.1-0.2 s later than in 1.0.1 (two of three 1.2.46 runs and a trial run at 1.47-1.50 s, one at 1.37 s), and 5-14 MB more memory. While closing, every version's working set rises (last 2 s sample 343-352 MB for 1.2.46, 344-346 for 1.2.29, 298-334 for 1.0.1), with about 2 s of CPU per 2 s: not new in 1.2.x.
- The faster Name sort seen for 1.2.29 on 2026-11-10 (32-36 ms) did not repeat: all three versions sort in 45-57 ms.

**Mac GUI** (release build of 1.2.46 on the Intel macOS 15.8 VM, `--demo 100000`, three runs, the owner back at the PC): the list after 0.50-0.57 s, 188-189 MB by `top` (0.54-0.57 s and 191 MB on 2026-11-10).

## Earlier results, 2026-11-09 (Rookparcel 1.2.29)

Run on the VMware VM described under Limits, again with 8 GB, in the night of 2026-11-09 to 2026-11-10; raw results in `docs/benchmarks/2026-11-09-ubuntu-vm-1.2.29.jsonl`. Transfer: 2 GiB, 5 runs each, medians with the range; throughput and CPU between 10% and 80% of the payload. Many torrents: 3 runs per count, medians; memory and idle CPU after the restart. The other clients are the same packages as on 2026-10-27 and measure the same as then, which says the VM does too.

- Deluge finished two of its five transfer runs (run 3: its daemon did not answer the harness, `FailedToReconnectException`; runs 4 and 5: no byte in 600 s; cause not found). Five more runs afterwards in a session of its own, beside qBittorrent, all finished; they are in the file as runs 6 to 10 with a `note`, and the table's medians are over the seven good runs.
- rTorrent still slows to about 32 MB/s once some 1.7 GiB of memory-mapped pieces wait to be flushed; Transmission still holds 62.4 MiB/s from one peer.
- Right after adding 10,000, Rookparcel used 318 MB (qBittorrent 636, Transmission 328, Deluge 883, rTorrent 2,102).

### Transfer

| Client | Version | Runs | Throughput (MiB/s) | range | CPU s per GiB | range | First byte to done (s) |
|---|---|---|---|---|---|---|---|
| Rookparcel | rookparcel-nox 1.2.29 | 5 of 5 | 3,154 | 2,124–3,539 | 0.99 | 0.88–1.02 | 1.6 |
| qBittorrent | v5.1.4 | 5 of 5 | 1,475 | 1,398–1,667 | 1.96 | 1.87–2.00 | 2.3 |
| Transmission | Transmission 4.1.1 (56442e2929) | 5 of 5 | 62.4 | 62.3–62.4 | 2.77 | 2.72–2.80 | 41.5 |
| Deluge | Deluge 2.2.1.dev0+20250824 (libtorrent 2.0.12.0) | 7 of 10 | 1,471 | 1,268–1,890 | 1.98 | 1.82–2.04 | 2.0 |
| rTorrent | rTorrent 0.9.8 (libtorrent 0.13.8) | 5 of 5 | 1,769 | 1,216–2,033 | 0.89 | 0.81–1.06 | 127 |

### 1,000 torrents

| Client | Add (s) | Start with all listed (s) | Memory, RSS (MB) | PSS (MB) | Idle CPU (%) | Empty RSS (MB) |
|---|---|---|---|---|---|---|
| Rookparcel | 0.1 | 0.07 | 21.4 | 14.2 | 0.08 | 15.8 |
| qBittorrent | 0.1 | 0.18 | 105 | 89.4 | 0.08 | 53.7 |
| Transmission | 0.5 | 0.10 | 52.4 | 39.8 | 0.23 | 20.8 |
| Deluge | 51.7 | 0.83 | 135 | 120 | 0.33 | 68.4 |
| rTorrent | 1.1 | 0.56 | 230 | 219 | 0.13 | 16.4 |

### 10,000 torrents

| Client | Add (s) | Start with all listed (s) | Memory, RSS (MB) | PSS (MB) | Idle CPU (%) | Empty RSS (MB) |
|---|---|---|---|---|---|---|
| Rookparcel | 1.3 | 0.20 | 67.0 | 59.7 | 0.33 | 15.6 |
| qBittorrent | 1.2 | 0.86 | 612 | 596 | 0.10 | 53.4 |
| Transmission | 5.1 | 1.00 | 327 | 314 | 1.10 | 20.7 |
| Deluge | 517 | 6.02 | 701 | 686 | 0.30 | 68.4 |
| rTorrent | 25.2 | 21.44 | 2,142 | 2,132 | 1.55 | 16.4 |

### Rookparcel 1.0.1, 1.1.40 and 1.2.29 in the same rounds

The published 1.0.1 and 1.1.40 Linux releases ran as `--control` entries beside 1.2.29: the same seed, the same rounds, the first client rotating. Medians with the range.

| Measure | 1.0.1 | 1.1.40 | 1.2.29 |
|---|---|---|---|
| Download, MiB/s (median of 5, range) | 3,160 (3,145–3,187) | 3,156 (3,139–3,169) | 3,154 (2,124–3,539) |
| Download, CPU s per GiB | 0.96 (0.94–0.99) | 0.98 (0.95–0.99) | 0.99 (0.88–1.02) |
| 1,000 torrents: add (s) | 0.12 (0.11–0.13) | 0.11 (0.11–0.12) | 0.12 (0.11–0.12) |
| 1,000 torrents: start with all listed (s) | 0.07 (0.07–0.07) | 0.07 (0.07–0.07) | 0.07 (0.07–0.07) |
| 1,000 torrents: memory after a restart (MB) | 15.0 (14.9–15.0) | 20.9 (20.8–21.0) | 21.4 (21.3–21.5) |
| 1,000 torrents: memory right after adding (MB) | 50.2 (50.1–50.2) | 56.1 (55.9–57.4) | 56.4 (56.4–56.4) |
| 1,000 torrents: idle CPU (%) | 0.10 (0.07–0.10) | 0.08 (0.07–0.12) | 0.08 (0.08–0.12) |
| 10,000 torrents: add (s) | 1.34 (1.06–1.42) | 1.13 (1.09–1.34) | 1.28 (1.07–1.36) |
| 10,000 torrents: start with all listed (s) | 0.20 (0.19–0.20) | 0.19 (0.19–0.20) | 0.20 (0.20–0.20) |
| 10,000 torrents: memory after a restart (MB) | 60.3 (60.2–60.3) | 66.1 (66.1–66.1) | 67.0 (66.9–67.1) |
| 10,000 torrents: memory right after adding (MB) | 319 (309–319) | 316 (305–325) | 318 (315–326) |
| 10,000 torrents: idle CPU (%) | 0.07 (0.07–0.08) | 0.10 (0.07–0.12) | 0.33 (0.25–0.37) |
| Empty session, memory (MB) | 9.5 (9.4–9.5) | 15.4 (15.3–15.4) | 15.6 (15.6–15.8) |

- **Unchanged:** download speed and CPU per GiB, add, start, memory right after adding.
- **Memory:** about 6 MB more since 1.1.17's update check (see the 1.1.40 check below), and 0.5 to 0.9 MB more in 1.2.29 than in 1.1.40.
- **Regression, idle CPU with 10,000 torrents:** 0.33% of one core (0.25 to 0.37) against 0.07% for 1.0.1 and 0.10% for 1.1.40; the ranges do not overlap. Not at 1,000 torrents. Still under the 1% target of `docs/ARCHITECTURE.md`, but above qBittorrent's 0.10% now. Found and fixed in 1.2.30: see "The idle CPU regression" below.
- The first Rookparcel run of the session was the slow one again (2,124 MiB/s, as on 2026-10-27).

## Engine and GUIs, 2026-11-10 (1.2.29 against 1.0.1)

On the development PC (Windows 11, i9-13900K), nothing else running, release builds; not part of the comparison with other clients.

**Engine alone** (`lt-swarm`, the CI set, 1.0.1's and 1.2.29's builds alternating, three rounds): no difference. 10,000 simulated torrents update in 8-9 ms; 256 MiB over loopback at 298-315 MB/s (one 1.2.29 round at 187); 5,000 torrents parsed in 104-113 ms (one cold 1.0.1 round at 163); 1,000 saved torrents restored in 14-22 ms (1.0.1: 25-39 ms). `load --count 100000 --idle 60`, once each: restored in 1,318 ms (1.0.1: 1,199 ms), 184 MB (183), idle 0.00% (0.03%).

**Win32 GUI, 100,000 saved torrents** (`lt-swarm load --count 100000 --keep`, a portable copy, `ROOKPARCEL_BENCH=1` on the hidden desktop, three runs each; 1.0.1 is the published zip on state its own `lt-swarm` wrote):

| Measure | 1.0.1 | 1.2.29 |
|---|---|---|
| All rows listed after start (s) | 1.26-1.28 | 1.37-1.38 |
| Idle 60 s, GUI thread (% of a core) | 0.05-0.18 | 0.16-0.18 |
| Idle 60 s, whole process (%) | 0.08-0.36 | 0.81-0.96 |
| Working set after 60 s idle (MB) | 249-252 | 264-269 |
| Sort by Name / Size / Status (ms) | 49-53 / 20 / 57-61 | 32-36 / 18-19 / 56-59 |
| Select All (ms) | 4.3-4.5 | 3.7-3.9 |
| Add a magnet / remove one, until painted (ms) | 17-20 / 15-28 | 16-20 / 12 |
| Remove 1,000, wall (ms) | 510-536 | 463-502 |

- **Regressions:** the process's idle CPU about three times 1.0.1's (off the GUI thread; fixed in 1.2.30, below), the list 0.1 s later, 15 MB more memory.
- **Better:** the Name sort.
- With `--demo 100000` (2,000 torrents moving, three runs): rows after 0.16-0.29 s, sorts 32-48 / 19-23 / 56-61 ms, GUI thread 1.2-1.4%, working set 221-225 MB: as on 2026-10-23.
- While it closes, 1.2.29's working set rose from 270 MB to 358 MB twice and 640 MB once (one sample each, 5 s apart; 1.0.1 not sampled there): to be looked at.

**Mac GUI** (release build on the Intel macOS 15.8 VM, `--demo 100000`, three runs): the list after 0.54-0.57 s (0.48 s on 2026-11-06, one run), 191 MB by `top` (194 MB). The sort was not timed again.

## The idle CPU regression, found and fixed 2026-11-10 (1.2.30)

Two causes, both work that grew with the number of torrents:

- **The daemon after a restart (the 0.33%).** Since 1.1.78 the Web UI asked the engine for every restored torrent's metadata, 128 torrents per status tick, to learn its private flag (`isPrivate` in the list). Each answer read and parsed the info dictionary from `metadata.pack`: about 1.2% of a core on the engine thread for 78 s with 10,000 torrents, of which the idle window (60 to 120 s after the start) caught the end. Found by per-thread CPU in 20 s steps and `strace` (an `lseek` and a `read` of the pack per torrent). A release-by-release run put it between 1.1.40 (0.10%) and 1.2.0 (0.32%); 1.2.5, 1.2.19 and 1.2.21 measured 0.37, 0.28 and 0.22%. Fix: the engine keeps the flag (`TorrentStatus::private`, `lt-private` in resume data, remote protocol 17), so nothing is read. Records written before 1.2.30 are asked once, as before, and the engine saves the answer: the first start after the upgrade still has the pass, the second has not (checked on 1.2.29's records).
- **The engine with many stopped torrents (the Win32 process at 100,000).** `lsd_tick` counted the running torrents on every tick by walking every slot (since the staggered LSD of 2026-10-30, 1.1.x). `perf` on a build with line tables, 100,000 stopped torrents in `rookparcel-nox`: 66% of the engine thread's idle time in that walk, 23 clock ticks in 30 s (0.77% of a core); 1 tick with the fix, which walks the active torrents only. `lt-swarm load --idle` never showed it because it runs without LSD.

Measured with the fix (`docs/benchmarks/2026-11-10-ubuntu-vm-idle-fix-1.2.30.jsonl`; 10,000 torrents, three rounds, medians with the range; the 1.2.30 binary built on the VM from the working tree, with line tables):

| | 1.0.1 | 1.2.29 | 1.2.30 (fix) |
|---|---:|---:|---:|
| Idle CPU after a restart (%) | 0.10 (0.08–0.10) | 0.33 (0.33–0.35) | 0.12 (0.10–0.12) |
| Idle CPU after adding (%) | 0.08 (0.07–0.12) | 0.08 (0.08–0.12) | 0.10 (0.08–0.10) |
| Add (s) | 1.26 | 1.30 | 1.33 |
| Memory after a restart (MB) | 60.3 | 67.1 | 67.4 |

Win32 at 100,000 real torrents on the development PC, two runs: the process idles at 0.36-0.39% (1.2.29: 0.81-0.96%; 1.0.1 the same morning: 0.26%), its engine thread uses 60-95 ms of CPU in the idle minute (1.2.29: about 350 ms; 1.0.1: about 50 ms). The full run of a release with the fix is the 2026-11-11 one above (1.2.46), which the site's tables show.

## Earlier results, 2026-10-27 (Rookparcel 1.0.1)

Run on the VMware VM described under Limits; raw results in `docs/benchmarks/2026-10-27-ubuntu-vm.jsonl`. Transfer: 2 GiB, 5 runs each, medians with the range; throughput and CPU between 10% and 80% of the payload; *first byte to done* includes the end of the download (rTorrent slows to about 32 MB/s once some 1.7 GiB of memory-mapped pieces wait to be flushed; Transmission holds 62.4 MiB/s from one peer). Many torrents: one run per count; memory and idle CPU after the restart. Right after adding 10,000, Rookparcel used 319 MB (qBittorrent 636, Transmission 328, Deluge 905, rTorrent 2,101): it keeps metadata only for active torrents, which a restart leaves out.

### Transfer

| Client | Version | Runs | Throughput (MiB/s) | range | CPU s per GiB | range | First byte to done (s) |
|---|---|---|---|---|---|---|---|
| Rookparcel | rookparcel-nox 1.0.1 | 5 of 5 | 3,592 | 2,124–3,605 | 1.04 | 0.94–1.16 | 1.6 |
| qBittorrent | v5.1.4 | 5 of 5 | 1,471 | 1,380–1,662 | 2.14 | 2.06–2.22 | 2.5 |
| Transmission | Transmission 4.1.1 (56442e2929) | 5 of 5 | 62.4 | 62.4–62.5 | 2.66 | 2.66–2.72 | 41.2 |
| Deluge | Deluge 2.2.1.dev0+20250824 (libtorrent 2.0.12.0) | 5 of 5 | 1,566 | 1,217–1,670 | 2.11 | 1.97–2.22 | 2.0 |
| rTorrent | rTorrent 0.9.8 (libtorrent 0.13.8) | 5 of 5 | 1,924 | 1,721–2,056 | 0.85 | 0.81–0.94 | 126 |

### 1,000 torrents

| Client | Add (s) | Start with all listed (s) | Memory, RSS (MB) | PSS (MB) | Idle CPU (%) | Empty RSS (MB) |
|---|---|---|---|---|---|---|
| Rookparcel | 0.1 | 0.07 | 15.1 | 10.9 | 0.05 | 9.5 |
| qBittorrent | 0.1 | 0.18 | 105 | 90.1 | 0.07 | 53.6 |
| Transmission | 0.5 | 0.09 | 52.4 | 40.4 | 0.20 | 20.9 |
| Deluge | 51.6 | 0.91 | 135 | 120 | 0.22 | 68.5 |
| rTorrent | 1.1 | 0.55 | 230 | 219 | 0.10 | 16.5 |

### 10,000 torrents

| Client | Add (s) | Start with all listed (s) | Memory, RSS (MB) | PSS (MB) | Idle CPU (%) | Empty RSS (MB) |
|---|---|---|---|---|---|---|
| Rookparcel | 1.3 | 0.19 | 60.2 | 56.1 | 0.07 | 9.5 |
| qBittorrent | 1.2 | 0.86 | 612 | 597 | 0.07 | 53.5 |
| Transmission | 4.9 | 1.00 | 327 | 315 | 0.77 | 20.8 |
| Deluge | 517 | 5.76 | 701 | 686 | 0.28 | 68.4 |
| rTorrent | 24.7 | 22.62 | 2,142 | 2,132 | 1.25 | 16.4 |

## Release check, 1.1.40 (2026-11-03)

The same VM, now with 4 GB of RAM instead of 8, so the transfer was 1 GiB (the 2 GiB one does not fit in tmpfs twice); Rookparcel and qBittorrent only, with the published 1.0.1 binary run beside 1.1.40 the same day as the control. Raw results: `docs/benchmarks/2026-11-03-ubuntu-vm-4gb-1.1.40.jsonl`. It was not published.

- **Transfer, 1 GiB, 10 runs each, alternating:** 1.1.40 2,123 MiB/s and 1.17 CPU s/GiB, 1.0.1 2,099 MiB/s and 1.23: the same. Both are lower than the published 2 GiB run, and so is qBittorrent (1,256 MiB/s, 2.23 s/GiB): the smaller VM and payload.
- **10,000 torrents, add:** three alternating runs each, 1.0.1 1.37-1.84 s (median 1.68), 1.1.40 1.71-2.16 s (median 1.78): within run-to-run noise. Start with all listed, memory after adding and idle CPU unchanged.
- **Memory after a restart:** 66 MB at 10,000 torrents (60 for 1.0.1), 21 MB at 1,000 (15), 15.5 MB empty (9.5). The difference is `rookparcel-nox`'s update check (since 1.1.17): its one HTTPS request 10-20 s after start adds about 5.5 MB that stays (10.4 MB with `--no-update-check`, measured at 40 s). The smart disk I/O threads add about 0.1 MB.

## What is measured

**Many torrents** (`bench.py many --count N`). Every client gets the same N generated torrents,
the shape of `tools/swarm`'s corpus: 10 MB to 20 GB (log-uniform), about 1,500 pieces each, 40%
single-file and 60% with 2 to 41 files, one tracker that refuses connections, and no data on
disk. They are added started, through each client's own API, in batches where it has them.

- *Add*: from the first add request until the client's API lists all N.
- *Start with all listed*: the client is stopped (SIGTERM, letting it save its state) and
  started again; the time from starting the process until its API lists all N.
- *Memory* after the restart and 60 s of settling: RSS (resident memory) and PSS (RSS with
  shared libraries divided among the processes using them), summed over the client's processes.
- *Idle CPU*: the client's CPU time over the next 60 s, untouched (no API calls), as a percentage
  of one core.
- `--runs N` repeats all of it N times, a different client first each round; the tables show
  medians (one run on 2026-10-27, three since 2026-11-09).

**Transfer** (`bench.py transfer --mib 2048 --runs 5`). One 2 GiB file of random data in one
torrent (1 MiB pieces), on a tmpfs so the disk is not measured. A reference qBittorrent seeds it,
taking TCP only so every client uses the same transport; a tracker in the harness gives each
side the other's address. Each client downloads it with a fresh profile, five times, a
different client first each round.

- The bytes the downloader received from the seed are read from the kernel's per-connection
  counters (`ss -ti`) every 50 ms: the same for every client, where the clients' own APIs lag by
  up to a second.
- *Throughput* and *CPU per GiB* are taken between 10% and 80% of the payload, leaving out the
  announce, the connection and the end of the download.
- Each download ends when the client says every piece is verified; the harness then stops the
  client and compares the file's SHA-1 with the original.

## Fair-play rules

- Every client runs from a throwaway profile with DHT, local peer discovery, peer exchange and
  port mapping off (no outside peers), everything else at its defaults: queueing, caches,
  connection limits and encryption are each client's own. Nothing is tuned for Rookparcel.
- Rookparcel is a published release (`rookparcel-1.2.46-linux-x86_64.tar.gz` for the current
  results; 1.0.1 and 1.1.40 were `patorrent-<version>-linux-x86_64.tar.gz`), each checked
  against its `SHA256SUMS`, not a local build. The other clients are the distribution's packages.
- Ubuntu confines `transmission-daemon` with an AppArmor profile to its service user's folders,
  so the harness runs it as that user (`debian-transmission`), as the packaged service does,
  with its downloads on a tmpfs of its own. The others run as the logged-in user.
- CPU time is user plus system time from `/proc`, summed over the client's processes and
  threads; a `sudo runuser` that only starts a client is left out.
- Results are medians; the range across runs is shown with them.

## Limits

- One machine, a virtual one (VMware Workstation, 8 vCPUs and 8 GB on an Intel i9-13900K host,
  Ubuntu 26.04.1; the 2026-11-18 and 2026-11-19 release checks ran on rented servers instead, described there). VMware gives the guest no steal time, so a busy host shows up as extra CPU
  time in the guest; runs are repeated and interleaved for that reason, and a single run should
  not be read on its own.
- Transfers between two processes on one machine show what a client's code costs, not how it
  behaves on the internet: there is no latency, no packet loss and no swarm.
- Because the seed takes TCP only, clients that try uTP first (Rookparcel, qBittorrent, Deluge,
  Transmission) wait for that attempt to fail before connecting; the time to the first byte is
  recorded but not compared.
- The Windows GUI and the GTK GUI are not measured here; `docs/ARCHITECTURE.md` and PLAN.md
  have the 100,000-torrent measurements of the Windows GUI.

## Running it again

On a Linux machine with the clients installed (Ubuntu: `qbittorrent-nox transmission-daemon
deluged deluge-console rtorrent`) and Rookparcel's Linux tarball unpacked (`--rookparcel PATH`
names its `rookparcel-nox`; without it `~/bench/pa/rookparcel-nox`). Add these to each `bench.py`
line below:

```bash
A="--rookparcel ~/bench/pa/rookparcel-1.2.46-linux-x86_64/rookparcel-nox"
sudo mount -t tmpfs -o size=6g,uid=$(id -u),gid=$(id -g) tmpfs /mnt/benchram
sudo mount -t tmpfs -o size=6g,uid=debian-transmission,gid=debian-transmission,mode=0755 \
    tmpfs /var/lib/transmission-daemon/downloads
python3 -m venv ~/.venv-linux && ~/.venv-linux/bin/pip install deluge-client
~/.venv-linux/bin/python tools/bench/bench.py transfer --mib 2048 --runs 5 --out results.jsonl $A
~/.venv-linux/bin/python tools/bench/bench.py many --count 1000 --runs 3 --out results.jsonl $A
~/.venv-linux/bin/python tools/bench/bench.py many --count 10000 --runs 3 --out results.jsonl $A
python3 tools/bench/summarize.py results.jsonl
python3 tools/bench/summarize.py results.jsonl --fill site/benchmarks.html
python3 tools/bench/summarize.py add-only.jsonl --fill-add site/benchmarks.html charts-add-run2
```

`--fill` writes the tables and, beside each, a grid of small bar charts (one per column or
measure: the median from zero, a whisker for the range across runs); `--fill-add` puts an
adding-only run (such as 2026-11-23's) into its own chart block.

All of it took 4 h 17 min on 2026-11-09 (transfer 45 min, of which 20 were two Deluge timeouts;
1,000 torrents 1.5 h; 10,000 torrents 2 h): most is the two 60 s settle and two 60 s idle
windows per client and run. On 2026-11-11, with a fourth Rookparcel version and no Deluge
timeout: 4 h 19 min (transfer 21 min, 1,000 torrents 1 h 45, 10,000 torrents 2 h 12). The two tmpfs mounts do not survive a reboot.

`--control LABEL=PATH` (several allowed) measures another `rookparcel-nox`, an older release, in
the same rounds as client `rookparcel@LABEL`; `summarize.py results.jsonl --versions` puts the
versions side by side, and the published tables leave those rows out. A regression is only
shown by such a control: numbers from another day or another VM size do not compare.

`--clients rookparcel,qbittorrent` picks clients; `--keep` leaves the profiles in `~/bench/work`.
Transmission needs root through `sudo -n` (the AppArmor note above). The raw results of each
published run are in `docs/benchmarks/`.

### Running it on a rented machine

Since 2026-11-18 the full run can go to a rented virtual server instead of a VM on a desktop
that has to be left alone for hours. `tools/bench/cloud/` has the three steps for a fresh
Ubuntu 26.04 server, reached over SSH:

```bash
sudo bash setup.sh        # as root: the clients' packages, a sudo user `bench`, the two tmpfs
bash build.sh v1.2.69     # as bench: rookparcel-nox from main and from each control tag
nohup setsid bash run.sh 1.2.69 > ~/bench/run.log 2>&1 < /dev/null &   # hours; ends with ALL DONE
```

`build.sh` builds with the release workflow's command, so `main` and the controls come from the
same compiler on the same machine; `main` reports itself as `<version>-dev.<commit>`. Use
dedicated CPUs: shared ones add other tenants' load to the idle figures. Delete the server
afterwards; a stopped one is still billed.

On Hetzner Cloud, `launch-hetzner.ps1` does all of it from a Windows PC and needs no watching:
it creates the server and a one-off SSH key, sends a project token and a Storage Box
subaccount's login over SSH into a root-only file, arms a deadline timer, then sets up, builds
and starts `run.sh`. At its end, or at the deadline, `finish-hetzner.sh` uploads the results,
the logs and `machine.txt` (`lscpu`, versions) to the Storage Box over WebDAV and deletes the
SSH key and the server. `-SelfTest -Type cx23` checks that path first for a cent, calling it as
the `bench` user through sudo as a real run does. A full run took 3 h 30 min on a CCX23 (4
dedicated AMD vCPUs), about €0.62 at €0.175 an hour; the default 6 h deadline is the cap. Numbers
from different providers, or different days, do not compare: only the controls of the same run do.

For the website, measure the published releases instead of builds: `-Published 1.2.76 -Controls
1.2.69,1.2.46,1.2.29,1.1.40,1.0.1` runs `fetch.sh`, which downloads each version's Linux tarball
from GitHub, checks it against that release's `SHA256SUMS` (PaTorrent's names up to 1.2.0) and
puts the first version where `run.sh` expects `main`. No Rust is needed. If the fetch fails, the
server uploads its log and deletes itself at once. Every extra Rookparcel version adds roughly
25 minutes, so give a long run a matching `-DeadlineHours`. A check of one measure needs less:
`-Scenarios many` leaves out the transfer and `-Clients rookparcel,qbittorrent` the other clients
(the controls are always measured); `run.sh` reads them as `BENCH_SCENARIOS` and `BENCH_CLIENTS`.
