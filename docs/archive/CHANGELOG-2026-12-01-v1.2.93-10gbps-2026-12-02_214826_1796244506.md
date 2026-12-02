# Changelog archive: 2026-12-01 (10 Gbps measurements, 1.2.93)

Moved verbatim from the root `CHANGELOG.md` on 2026-12-02_214826_1796244506. Links and paths keep their original repository-root context.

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
