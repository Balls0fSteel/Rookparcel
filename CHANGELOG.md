# Changelog

Recent completed changes, issues and decisions. Timestamps: `YYYY-MM-DD_HHMMSS_<unix epoch>` (Europe/Budapest).

Earlier history: [archive index](docs/archive/README.md), including all 148 original entries from 2026-10-15 through 2026-10-23. Open archived entries only for a specific historical question. Current work: [PLAN.md](PLAN.md).

## 2026-12-02_073759_1796193479: 1.2.96, the release's security review and its two fixes

- **The owner asked** to plan the release and carry it out. RELEASING.md and the per-release security review first: a fresh reviewer read `v1.2.81..HEAD` (crates and the mirror workflow) for what an attacker controls; SECURITY-REVIEW.md "Release 1.2.96" has the findings and what was judged fine. No critical or high.
- **Medium, fixed:** `geoip-mirror.yml` gave `GH_TOKEN` with `contents: write` to the whole job, the cargo build of the checker (every dependency's build script) included, and checkout kept the token in `.git/config`. Now two jobs: `fetch` (read-only token, `persist-credentials: false`) downloads, builds and checks, and hands the files over as an artifact; `publish` has the write token and runs only `gh`.
- **Low, fixed:** with the 4 MiB uTP window (D85) each accepted socket could hold 4 MiB of out-of-order data before any BitTorrent handshake (about 400 sockets at the default limit: 1.6 GB). A socket now starts at libtorrent's 1 MiB and grows to 4 MiB once the application has read 1 MiB from it in order. `-RP1015-` was never published, so the peer ID stays.
- **Release texts:** `docs/releases/1.2.96.md` sums up 1.2.82-1.2.96 for users of 1.2.81 (none of them was published); README and the wiki name 1.2.96.

## 2026-12-02_065958_1796191198: 1.2.95, a GitHub mirror of the country list as a fallback (D89)

- **The owner asked** for the country data to be mirrored ("i swear it won't work for some by default ... do it as a fallback"). The flags were never at risk (embedded in each binary); DB-IP's download was the one outside dependency.
- **Built (D89):** `.github/workflows/geoip-mirror.yml`, daily: this month's and last month's file missing from the release `geoip` (pre-release, tag not a version) is downloaded from DB-IP, read whole by `crates/frontend/examples/geoip_check.rs` (the programs' `parse_csv`, at least 100,000 ranges, DB-IP's file name) and uploaded unchanged; the three newest months stay. `geoip::fetch_month` tries `Source::DbIp`, then `Source::Mirror` when DB-IP fails or answers with no list; "not found" from either moves to the month before. Help text and THIRD-PARTY-NOTICES name the mirror; the release notes carry DB-IP's attribution.
- **Checked:** the checker on DB-IP's real 2026-12 and 2026-11 files (711,085 and 732,642 ranges, about 4.5 MB each) and refusing a renamed and a truncated one; a test of the source order; the updater already downloads GitHub release files through the same `http_get` (redirects to GitHub's file host).
- **Tried after the push (the owner: "try it in a build after, like the main is unreachable"):** the first run of "GeoIP mirror" (run 46822348544) downloaded both months from DB-IP on GitHub's runner, read them (711,085 and 732,642 ranges) and made the `geoip` pre-release with the two files; 1.2.81 stays "Latest". A release `rookparcel-nox` behind a local CONNECT proxy that refuses `*.db-ip.com` (scratch state, loopback listen, peers through the proxy): with peer countries turned on through the API, the proxy logged `download.db-ip.com:443 blocked`, then `github.com` and `release-assets.githubusercontent.com` tunnelled, and the daemon logged "Peer countries: 711085 address ranges from DB-IP (2026-12)" and wrote `geoip.bin` (4.9 MB). CI, FreeBSD and Fuzz green for `5e0e1c9d`, the first CI of 1.2.82-1.2.95.

## 2026-12-02_054308_1796186588: 1.2.94, the release review of 1.2.82-1.2.93 and its fixes

- **The owner asked** for a check of the new code before the release ("We have to make sure the release is solid"), then to note the findings and fix them all. Five parallel reviewers each read one area of `v1.2.81..35714c1d`; every finding was checked against the source. The list: BACKLOG "Release review 1.2.93".
- **Blocker:** the Mac menu tests of 1.2.89 called the macOS-only `detail` module, so `cargo test --workspace` no longer compiled on Windows, Linux or FreeBSD. None of the 23 commits had been through CI. Gated to macOS.
- **Fixed:** a seed under check ranked 0 by `seed_rank` (its fresh picker knows no piece) and was paused for queued seeds while a seed limit bound; it now ranks as a seed. GeoIP never fetched a new month's list in a running process; no longer re-fetches last month's list it holds while this month's is not out; an off/on during a fetch waits for it instead of starting a second. Auto-scrape now stops for `session_halted()` (a network-rule hold), not only a pause. The check takes file stamps outside the check-point lock; a continued check reports its real count at once. An IPv6 range starting in the previous range's last /64 is trimmed, not dropped. Win32's Show Piece Bars keeps the other Files columns' widths. `nox <torrent>` adds get the per-torrent upload slots. `changed_status`'s doc line is back.
- **Not changed:** Linux's 208 KiB UDP buffer cap without raised `rmem_max` (the log shows the granted size); the Web UI's Peers context menu replacing the browser's.
- **Problems:** a Python edit inserted at the top of a CRLF file (`rfind("

")` found nothing); redone with line endings normalised.

## 2026-12-01_172634_1796142394: 1.2.93, the Setup Guide asks for the connection; Preferences explains uTP (D88)

- **The owner asked** to put the uTP/TCP choice in the start wizard and explain it in the settings ("home, 4G/5G ... uTP, high-speed fiber (above 1gbps) ... TCP"), worded so users have full knowledge and choose.
- **Built (D88):** Setup Guide page 3 "Your connection" (now five pages): "Home, office or mobile (4G/5G): uTP and TCP" or "Fiber of 1 Gbit/s or more, or a server: TCP only", setting both uTP directions as the Enable uTP box does. Its note gives the measured trade-offs, including the caveat the measurements forced on the mobile answer (uTP suffers far more from packet loss: try TCP only if downloads stay slow) and what TCP only gives up (no yielding to other traffic; peers that accept only uTP). A note under Enable uTP in every GUI and the Web UI, and fuller help text for the box. 34 translations (subagent), wiki pages in English, French, Spanish, German and Hungarian.
- **Problems:** a new help entry placed between another entry and its source note failed `help_texts_are_set_and_shipped`; Win32's guide tests counted four pages.
- **Checked:** frontend 477 and the Win32 tests on the hidden desktop (`lower_integrity_processes_cannot_forward` fails there only: a low-integrity child cannot start on that desktop, 0xC0000142); the guide page and Preferences > BitTorrent pictured in English and audited for cut-off text in every language; core, nox, clippy, fmt.

## 2026-12-01_170727_1796141247: the 300 MB/s TCP ceiling is DigitalOcean's, not Rookparcel's (tools only)

- **The owner asked** to investigate the 300 MB/s TCP seeding cap. Every DigitalOcean run at 300-307 MB/s had one connection; the runs at 540-613 (qBittorrent) had two, one over the droplets' private network. On a Hetzner CCX23 with two network namespaces and the same 0.44 ms round trip (`tc netem`), Rookparcel seeded 670-700 MB/s a second over one connection, as qBittorrent did. The 10 Gbps entry below and BACKLOG "uTP and seeding" are corrected.
- **Found on the way:** `lt-swarm loopback` ran over uTP; `--tcp` now turns outgoing uTP off. With 0.5 ms of delay, 8 disk reads in flight per peer gave 755 MB/s and 64 gave 960-980 (BACKLOG). A 4 GiB loopback run does not fit an 8 GB tmpfs `/tmp`.
- **Cost:** about €0.10 (one CCX23, about 35 min); 0 servers and 0 keys left.

## 2026-12-01_163534_1796139334: uTP and TCP at 10 Gbps on DigitalOcean (measurement only)

- **The owner asked** for a 10 Gbps run on DigitalOcean. Two `g-4vcpu-16gb-intel` droplets in sfo3 (the 10 Gbps sizes are only in sfo3 and nyc2), 0.44 ms apart, an 8 GiB payload; 1.2.92 seeding throughout. A scratch launcher kept the token on this PC, with a local watchdog in place of a self-delete.
- **uTP:** 1.2.92 177-182 MB/s with no receive-buffer drops; 1.2.89 7-8 MB/s with 2,700-3,800 drops (Ubuntu's default 208 KiB buffer); qBittorrent 5 10 MB/s with 5,100 drops. Not CPU-bound: the downloader's network thread at 31 %, the seeder's at 53 %.
- **TCP:** Rookparcel 304-307 MB/s every time, both builds; qBittorrent 540 and 613, over two connections (corrected in the next entry: the path's limit per connection).
- **Cost:** about $0.25 (two droplets, about 30 min); 0 droplets left, the run's key deleted.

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
