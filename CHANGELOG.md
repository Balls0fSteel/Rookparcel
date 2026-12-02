# Changelog

Recent completed changes, issues and decisions. Timestamps: `YYYY-MM-DD_HHMMSS_<unix epoch>` (Europe/Budapest).

Earlier history: [archive index](docs/archive/README.md), including all 148 original entries from 2026-10-15 through 2026-10-23. Open archived entries only for a specific historical question. Current work: [PLAN.md](PLAN.md).

## 2026-12-02_213606_1796243766: Flathub left to a volunteer

- **The owner decided** not to submit to Flathub ("I don't want to fight anti-LLM folks"). `docs/FLATHUB.md` is a help-wanted guide: Flathub's AI policy and what it means for this project, what a volunteer writes by hand (manifest, permission reasons, PRs), what the repository provides (tags, metainfo, screenshots, icons), and the open questions for the owner (licence, upstream's own Flatpak, verification). Linked from the README's "How can I help?", RELEASING.md and PLAN.md.

## 2026-12-02_111012_1796206212: Flathub screenshots

- **The owner asked** for the screenshots a hand-written Flathub submission needs. Five window shots of the 1.2.96 Flatpak (main window, Speed, Trackers, Preferences > Bandwidth, dark style) on a headless GNOME Shell 50 on the Xubuntu VM, with real Arch, Debian and Ubuntu ISO torrents: `packaging/flatpak/screenshots/`, linked from the metainfo at a pinned commit (`appstreamcli validate` passes). The Peers tab was left out (other people's addresses).
- **How:** `org.gnome.Shell.Screenshot` refuses callers that are not on its allow list, so `tools/flathub-shots/shot.py` owns `org.gnome.SettingsDaemon.MediaKeys` first; Wayland input goes through `org.gnome.Mutter.RemoteDesktop` (`rd.py`). The VM was left clean (ISOs deleted, Flatpak uninstalled).

## 2026-12-02_093638_1796200598: Flathub submission stopped at its AI policy

- **The owner asked** to go ahead with Flathub. Flathub's current requirements (Generative AI policy) bar AI-generated or AI-assisted content in the manifest, bar AI tools from opening or writing submission PRs, and require disclosing AI-generated code, with acceptance at the reviewers' discretion. No submission material was prepared; RELEASING.md and PLAN.md record the terms, and the decision stays with the owner. The GitHub `.flatpak` bundles are unaffected.

## 2026-12-02_084916_1796197756: 1.2.96's files tried by hand (RELEASING.md step 5)

- **The owner asked** for the step 5 checks ("you check. if its okay, we good"), on the published files.
- **Linux (Xubuntu VM, Xvfb):** checksums; the x86_64 tarball (its files, `rookparcel-nox --version`, nox with its Web UI: login, stop with "* stopped"; `rookparcel-gtk` opens the five-page Setup Guide); the GTK AppImage (the guide); the nox AppImage (`--version`, the Web UI, Ctrl+C and SIGTERM to its process group both end with "* stopped"); the Flatpak (installed beside GNOME 51 from Flathub, the guide, uninstalled). Two first failures were my script's: a signal to the AppImage launcher alone, and a scratch `HOME` that hid the user's Flatpak installation.
- **Docker (Xubuntu):** `ghcr.io/balls0fsteel/rookparcel-nox:1.2.96` pulled; the temporary password is in `docker logs` and logs in; `docker stop -t 60` ends with "* stopped"; `ROOKPARCEL_WEBUI_PASS` logs in.
- **macOS:** on the owner's Apple-silicon Mac (no GUI session for `x`): checksums, the dmg holds the app and "How to open Rookparcel.html", `codesign --verify --deep --strict` passes, the app is universal (x86_64, arm64), minimum 11.0, links only system libraries, `--version` 1.2.96; the arm64 nox tarball runs its Web UI and stops. On the Intel macOS 15.8 VM the app from the dmg, portable, opens the Setup Guide (screenshot) and quits.
- **Windows (2026-12-02_092641_1796200001, the owner: "Use Hetzner Windows"):** a fresh Windows Server 2025 on Hetzner (`tools/hetzner-windows`, 31 min with the ISO repair, deleted after: 0 servers and 0 keys left). `zip-test.ps1`: versions, nox's and the portable GUI's Web UIs log in, `%APPDATA%` untouched, a profile beside it, portable `./Downloads`, no Defender detections. `setup-test.ps1 -OldVersion 1.2.81`: 0 failures (the upgrade over 1.2.81 into the same folder with one entry, shortcuts, associations and settings kept, the refusal while the GUI runs, a profile's service holding the uninstall, the silent uninstall, all users). The update through the program itself, against the real `update.txt` and GitHub: a fresh 1.2.81 showed "Rookparcel 1.2.96 is available. You have 1.2.81.", Download and install took 2 s, "Close and install now?" Yes, and 1.2.96 started from the same folder with the entry at 1.2.96 and nothing left in `%TEMP%\Rookparcel-update` (pictures). The session user is the built-in Administrator, so "starts not elevated" could not be judged there. All of RELEASING.md step 5 is done for 1.2.96 except SmartScreen, UAC prompts and drag and drop, which need a person.

## 2026-12-02_082950_1796196590: 1.2.96 published

- **The owner asked** to plan the release and go ahead. Done as RELEASING.md: the security review (1.2.96's two fixes), CI green, tag `v1.2.96`, the Release run (all 15 jobs green, 14 files), the draft checked, published as Latest, the site's news pushed after it, the wiki pushed (30 pages: the connection page in five languages and the version lines).
- **Checked on the draft:** `SHA256SUMS` equal to GitHub's own digests of all 13 files; the Windows zip holds the four files, `rookparcel.exe` version 1.2.96 (no `-dev`), `rookparcel-nox --version` 1.2.96, unsigned as always; the zip's `rookparcel.exe --demo`, portable, on the hidden desktop opens the five-page Setup Guide; the run's own pictures show the GTK AppImage on Ubuntu 22.04 and the Mac app doing the same; `ghcr.io/balls0fsteel/rookparcel-nox:1.2.96` answers. After publishing: `update.txt` says `stable=1.2.96`; the news entry and the download links are live; the site build ignores the `geoip` release (checked against the real API before publishing).
- **Release texts:** 1.2.82-1.2.95 were never published, so `docs/releases/1.2.96.md` sums up everything since 1.2.81 (with links to each version's notes) and its Updating section names the two default changes and remote protocol 22.
- **Problems:** deleting a mirror file by hand (to try the new two-job workflow) sent a release event for the `geoip` tag, and that Pages run failed at deploy (the environment allows `main` and `v*` only). `pages.yml` now skips release events of tags that are not versions. The workflow's own uploads use its token and start nothing.
- **Not done:** RELEASING.md step 5 by hand (the setup on a clean Windows, an update from 1.2.81 through Check for Updates, the Linux packages on a desktop, the Mac app on a Mac, `docker run`); the GUIs with db-ip.com blocked; the replies to issues #4-#6 and #8 and libtorrent 9031.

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
