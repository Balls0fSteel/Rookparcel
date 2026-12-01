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
- `win_test.py`: Windows against one Linux server (`launch-hetzner.ps1 -Roles a`, which has run
  `prepare`, `preparemany 16 256` and `tracker`), on a Windows Server made by
  `tools/hetzner-windows/new-windows-vm.ps1`. It runs on the PC that launched both: `setup` copies
  nox builds (`--build NAME=PATH`) and opens the peer port in the firewall; `down` (Linux seeds,
  Windows downloads), `up` (Windows seeds the payload a `down` case completed), `fetchmany` and
  `many LABEL BUILD SECONDS KIB [lt.KEY=VAL...]` (Windows seeds the 16 torrents to qBittorrent on
  Linux, `leechmany` there). Windows' nox is started through WMI so that it outlives the SSH
  session, and reached through an SSH tunnel; its log shows the UDP buffers Windows granted.
  `udpdrops COUNT [BUFFER]` sends COUNT 1200-byte datagrams from Linux at a .NET socket on
  Windows that reads only after 6 s, and prints how many arrived against netstat's counters.
- **Windows does not count these drops.** A datagram that finds the socket's buffer full is
  dropped in AFD (afd.sys) after the UDP layer counted it as received, so `netstat -s -p udp`
  "Receive Errors", the `\UDPv4\Datagrams Received Errors` counter and pktmon all stay 0 (with
  the default 128 KiB buffer 110 of about 2,400 arrived datagrams reached the program, errors 0).
  Only an ETW trace shows them, event 1033 "Insufficient local buffer space":
  `logman start afd -p Microsoft-Windows-Winsock-AFD -o C:\ut\afd.etl -ets`, then
  `logman stop afd -ets` and count event 1033 with `Get-WinEvent -Path C:\ut\afd.etl -Oneline`
  (slow; the trace also slows a fast receiver about twofold).
- Elsewhere (`run` on macOS or FreeBSD, where `nstat` is missing, counters come from
  `netstat -s -p udp`): `UT_NOX` (the nox binary), `UT_W` (work folder), `UT_LEECH` (download
  folder), `UT_REMOTE_DIR` (this folder on A), `UT_SSH_KEY` and `UT_SSH_KNOWN`.
  `tools/hetzner-freebsd` makes a FreeBSD 15.1 server.
- `utp_pcap.py capture.pcap`: reassembles one direction of a uTP connection from tcpdump
  (`tcpdump -s 256 -w cap.pcap udp and src host B and dst port 50413` on A) and reports resends
  whose bytes differ, the extension chains and where 0xffffffff appears in the stream.

Conditions are set by hand on the servers: Windows' 64 KiB UDP buffers with
`sysctl -w net.core.rmem_default=98304 net.core.wmem_default=98304` (Linux counts its
bookkeeping in the buffer, so 96 KB holds about what Windows' 64 KiB does), larger buffers for a
program that asks with `net.core.rmem_max=33554432 net.core.wmem_max=33554432`, random loss with
`tc qdisc add dev eth0 root netem loss 0.1% limit 100000` on A.

Findings and figures: CHANGELOG entries 2026-12-01 (1.2.90, 1.2.91) and DECISIONS D85, D86.
