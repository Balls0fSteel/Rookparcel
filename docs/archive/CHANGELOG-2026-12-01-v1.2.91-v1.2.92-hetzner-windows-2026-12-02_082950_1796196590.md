# Changelog archive: 2026-12-01 (Windows test VMs, 1.2.91 and 1.2.92)

Moved verbatim from the root `CHANGELOG.md` on 2026-12-02_082950_1796196590. Links and paths keep their original repository-root context.

## 2026-12-01_160204_1796137324: 1.2.92, queued seeds start by demand (D87); uTP measured on macOS and FreeBSD

- **The owner asked** to port the seed ranking, to test macOS and FreeBSD, and to find out why Windows counted no UDP receive errors.
- **D87 built:** `auto_manage` orders seeds by `Torrent::seed_rank` (libtorrent's flags: below the ratio or seeding-time goal, no seeds in the swarm, started in the last 30 min, then downloaders per seed from the scrape or the peer list); ties keep list order. Queued auto-managed torrents are scraped round-robin, every 1800 s / n, at least 300 s apart, first after 180 s. Goals and intervals are constants (new settings would need protocol 23). Test `the_seed_with_demand_takes_the_one_seed_slot` fails with list order.
- **Windows' zero count:** a datagram that finds the socket buffer full is dropped by AFD after the UDP layer counted it as received, so netstat, the perf counter and pktmon all show 0. `win_test.py udpdrops`: with the default 128 KiB buffer the program read 110 of about 2,400 arrived datagrams, errors 0; with 4 MiB, 2,474. Only an ETW trace of Microsoft-Windows-Winsock-AFD (event 1033, "Insufficient local buffer space") shows the drops: 1.2.89 downloading over uTP at 2.5 MB/s had 264-426 per 30 s, 1.2.91 none. The trace halves a fast receiver (1.2.91 11-12 MB/s traced, 26.6 untraced on this run).
- **macOS** (the owner's Mac over its home line and router, 55 ms to Hetzner hel1): uTP 1.2.89 15.0-15.2 MB/s, 1.2.91 78.7-79.9; TCP 61-69. **FreeBSD 15.1** (`tools/hetzner-freebsd`, new: rescue system, the BASIC-CLOUDINIT image, a config-drive seed): uTP 1.2.89 7.8 and 1.1 MB/s with 1,044 and 476 full-buffer drops, 1.2.91 54 and 48 with none; TCP 64-98. Both granted 4 MiB. `utp_test.py` runs there (`netstat` counters, `UT_*` paths).
- **Cost:** about €0.15 (Windows CX33, Linux CCX23, FreeBSD CX33); 0 servers and 0 keys left. Results in `tools/utp-test/results/2026-12-01-{macos,freebsd}-results.jsonl` and `-windows-drops.jsonl`.
- **Checked:** core, frontend and nox suites, clippy, fmt.

## 2026-12-01_130625_1796126785: 1.2.91, seeding without the queue's caps (D86, issue #8); uTP measured on Windows

- **The owner asked** to fix the queue bug and run the uTP test, using the new Windows servers ("we can change the defaults too if you think that could help").
- **Queue:** the port's `auto_manage` matches libtorrent's `auto_manage_torrents`, pausing (inactive flag cleared) included; only `seed_rank` ordering and the auto-scrape of queued seeds are missing (BACKLOG). So the cause of #8 was libtorrent's defaults, 5 active seeds and 8 global upload slots. **D86 built:** both -1; the 4 per-torrent slots and `active_limit` 500 stay; with unlimited global slots one optimistic slot still rotates among peers their torrent's `max_uploads` keeps choked (was none; libtorrent's optimistic unchoke also ignores `max_uploads`). Users at the defaults move to the new ones (D70 stores only changed settings).
- **Also:** the UDP socket logs the buffer sizes the OS granted. The mock's 1,000-torrent update test pins `active_seeds` 5 (with no limit all seeds run). Settings fixture 1.2.91.
- **Measured** (`tools/utp-test/win_test.py`, new; `launch-hetzner.ps1 -Roles a`): a Windows Server 2025 CX33 in fsn1 (`tools/hetzner-windows`, 25 min to SSH, the ISO repair again) against a CCX23 in hel1, 36 ms. Linux to Windows over uTP, 60 s, three runs each: 1.2.89 6.0-6.5 MB/s, 1.2.91 45-70 (Windows granted 4 MiB both ways); TCP 111 and 93. Windows to Linux over uTP: 31-40 MB/s for both builds (two runs each), TCP 102. Windows seeding 16 torrents to qBittorrent taking 1 MiB/s each, two runs each: 1.2.91's defaults 16 of 16 at 16.4-16.9 MB/s; the old limits on the same build 5 uploading, 11 "queuedUP", 5.2-5.3. Windows' `netstat` UDP "Receive Errors" stayed 0 throughout, the old build's 6 MB/s included, so it does not count these drops. About €0.15; 0 servers and 0 keys left. Results in `tools/utp-test/results/2026-12-01-windows-*`.
- **Checked:** core, frontend and nox suites, clippy, fmt.

## 2026-12-01_112301_1796120581: Windows test VMs on Hetzner, installed from scratch (tools only)

- **The owner asked** for a way to deploy Windows on Hetzner Cloud through the API without the console. A snapshot only starts in its own location, so the owner wanted a fresh install per run.
- **`tools/hetzner-windows`** (new):
  - The server boots the rescue system with Hetzner's Server 2025 ISO attached, and the disk becomes its own installer.
  - The virtio drivers come from Hetzner's virtio-win ISO and go into `boot.wim`. A `winpeshl.ini` runs `pe.cmd`, which runs `setup.exe` with an answer file.
  - `post.ps1` sets up sshd with a key, RDP and the guest tools, gives the installer partition back to C:, and Administrator logs on automatically.
  - A scheduled task deletes the server at a deadline, using the BENCH token.
- **Problems found:**
  - Hetzner's ISO storage often cannot read one MiB of the English ISO, in any location: LBAs 417280–417791, inside `MpAsBase.vdm`. `wimfix.py` zero-fills those sectors and copies the blob from the German ISO, matched by SHA-1. The fault is worth reporting to Hetzner.
  - After an ISO swap, the rescue kernel needs a CD rescan.
  - The Windows ISO needs a UDF mount.
  - The API calls race unless each action is awaited.
  - Server 2025's sshd firewall rule covers only the Private profile.
  - CX33 capacity ran out in nbg1 and hel1 at times.
- **Validation:** the final run went from start to SSH in 23 min, including a repair and a capacity retry. The reset-to-sshd part took 8 min. It cost about one cent on a CX33. Windows Server 2025 Standard came up with C: at 76 GB and the console logged on, and the server deleted itself at its deadline. 0 servers and 0 keys were left.
