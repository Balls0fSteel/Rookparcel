# uTP against TCP between two servers

Built for issue #8 and libtorrent issue 9031 (2026-12-01): measures one peer connection's
speed over uTP and TCP between two rented Linux servers, for Rookparcel, qBittorrent
(libtorrent) and Transmission (libutp), and how many of a seed's torrents Rookparcel serves.

- `launch-hetzner.ps1`: two Hetzner Cloud servers (A seeds, B downloads and drives the cases),
  a fresh SSH key, a deadline timer on each that deletes it (`tools/bench/cloud/finish-hetzner.sh`),
  the working tree (uncommitted changes included) copied to A. `-Teardown` deletes both and the
  key and lists what is left; check that both counts are 0.
- `setup.sh`: packages, Transmission's AppArmor profile off, tmpfs folders, and on A
  (`setup.sh build`) Rust and `rookparcel-nox`. Copy the binary to B from A.
- `utp_test.py`: `prepare --gib 4` and `tracker` on A, then `run A_IP CASE...` on B. A case is
  `SEED>LEECH:TRANSPORT[,KEY=VAL...]`, clients `rp`, `qbt`, `tr`, transports `tcp`, `utp`,
  `both`; `lt.<setting>=value` sets a Rookparcel engine setting on both ends, `x.verbose=1`
  runs nox with `--verbose` (each disconnect and its reason in `/root/ut/rp/stdout.log`).
  `preparemany 16 256` and `many A_IP LABEL SECONDS KIB [qBittorrent preferences]` measure
  seeding of many torrents to peers capped at KIB each. Results go to `/root/ut/results.jsonl`:
  rate, per-second rates, the transport of each peer connection, UDP receive-buffer drops and
  retransmits on both machines, CPU time. In both test drivers and the checked-in results,
  `peer-1`, `peer-2` and so on label endpoints within a case. Addresses stay out of the results.
- `utp_pcap.py capture.pcap`: reassembles one direction of a uTP connection from tcpdump
  (`tcpdump -s 256 -w cap.pcap udp and src host B and dst port 50413` on A) and reports resends
  whose bytes differ, the extension chains and where 0xffffffff appears in the stream.

Conditions are set by hand on the servers: Windows' 64 KiB UDP buffers with
`sysctl -w net.core.rmem_default=98304 net.core.wmem_default=98304` (Linux counts its
bookkeeping in the buffer, so 96 KB holds about what Windows' 64 KiB does), larger buffers for a
program that asks with `net.core.rmem_max=33554432 net.core.wmem_max=33554432`, random loss with
`tc qdisc add dev eth0 root netem loss 0.1% limit 100000` on A.

Findings and figures: CHANGELOG entry 2026-12-01 (1.2.90) and DECISIONS D85.
