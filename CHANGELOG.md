# Changelog

Recent completed changes, issues and decisions. Timestamps: `YYYY-MM-DD_HHMMSS_<unix epoch>`.

Earlier history: [archive index](docs/archive/README.md), including all 148 original entries from 2026-10-15 through 2026-10-23. Open archived entries only for a specific historical question. Current work: [PLAN.md](PLAN.md).

## 2026-12-17_135950_1797512390 — Downgrade to the Store's 1.3.35 checked

- **Why:** the Store copy (1.3.35) lags the setup and zip, and a user can switch between the two
  on one profile. Tested on macOS: current 1.3.51 → 1.3.35 → 1.3.51 on one folder.
- **nox** (`webui.json`, `resume.log`, `usage.dat`): 1.3.35 restored the seeding torrent, kept the
  proxy, and kept the `lt.transfer_cap_*` lines it cannot read and `ui.whats_new_seen=1.3.51`.
  Back on 1.3.51 the options were identical to before the downgrade. Nothing was held and no line
  was flagged as unreadable. Each version change left a `.bak` (D70).
- **GUI path** (`rookparcel.ini`, the code behind the Windows Store GUI): 1.3.35's Preferences OK
  (`store`, `guard::confirm`, `mark_seen`) on a file 1.3.51 wrote kept the cap's seven lines and
  the proxy and added its own change. 1.3.51 then read the cap, the proxy and the change, and
  offered no What's New pages again.
- **Limit (by design, not fixable in old builds):** while 1.3.35 runs, the transfer cap is not
  enforced and its traffic is not counted in `usage.dat`.

## 2026-12-17_135040_1797511840 — Transfer cap review fixes (1.3.51)

- **Review:** after the push, Codex (the engine), agy/Gemini (metered detection, the Web UI) and
  six Claude Haiku reviewers (frontend, Windows, GTK, macOS, translations, wiki) read the six
  commits; every finding was checked against the code before acting on it.
- **Fixed:** an amount that is a whole number of GB typed in MB (2048 MB) was saved as 2 MB; the
  Transfer Cap page shared access keys between controls in 29 languages (new test
  `a_pages_access_keys_differ` over every Preferences page); Windows rounded negative UTC offsets
  a minute short (UTC-05:00 as -04:59, pre-existing, now also the cap's day boundary); the GUIs'
  periodic batch scrape ran while the cap stopped traffic; GIO's fallback monitor (FreeBSD,
  Linux without NetworkManager) always says "not metered", which turned a metered-only cap off,
  so only the NetworkManager and portal monitors are trusted; nox stopped watching NetworkManager
  for good after one failed `busctl` and kept a stale answer; Windows' metered poll could
  re-enter from COM's wait; the Mac's metered handler borrowed the app; GTK's scale labels ran off
  the right edge in right-to-left languages and its status bar click put the port before the cap;
  nox numbered cap notices from 0 again after a Cleared (a dismissed banner text stayed hidden),
  the Transfer Cap page stopped polling after one failed read and could draw an older answer over
  a newer one, and the Speed tab kept asking from a replaced view; the wiki said "On metered
  connections" never counts when the system cannot tell (it does).
- **CI:** FreeBSD failed `transfer_cap_usage_and_its_commands` (409 for Resume Anyway): its
  `cargo test` runs many nox test servers in one process, and the Web UI read the frontend's
  process-wide cap status; nox now reads its own server's stats and history. macOS CI failed the same test for the same reason. Windows CI failed `whats_new_in_the_guides_window`: the new What's New page comes first and shows its check box (the Windows GUI's tests do not run on the Mac; run on the Windows Arm64 VM this time: 237 passed).
- **Rejected:** the Speed tab combo box being laid out 200 px tall (a drop list's window rect is
  its closed box; the 200 sizes the list). Left for later: BACKLOG "Transfer cap".
- Checked: 2225 workspace tests (nextest), nox's tests under `cargo test` in one process, clippy
  for macOS and Windows, GTK clippy and 44 tests and the GIO monitor type on the Debian VM, the
  Web UI's Speed tab in a browser.

## 2026-12-17_120527_1797505527 — Transfer cap, as in µTorrent 2.2.1, on every UI (1.3.45-1.3.50, D108)

- **What:** Preferences > Transfer Cap stops every transfer when an amount of traffic is reached,
  over the last N days or each month from a billing day, counting all of Rookparcel's wire bytes.
  Beyond µTorrent: a warning at 90 % (re-armed below 80 %), "On metered connections" or one
  adapter as the scope, Resume Anyway, local-day history in `usage.dat` (400 days), Help >
  Statistics' Today and cap lines, and the Speed tab's Transfer Cap and Transfer History graphs.
  The cap lives in the engine, so nox, the hosted Web UI and remote windows share it (protocol 30).
- **Steps:** 1.3.45 ledger; 1.3.46 enforcement; 1.3.47 the page, status, notices and charts on
  Windows, GTK, macOS and the Web UI; 1.3.48 metered detection (Windows `INetworkCostManager`,
  macOS `nw_path_monitor`, GTK `GNetworkMonitor`, nox NetworkManager through `busctl`); 1.3.49
  the Speed tab; 1.3.50 What's New (offered while the cap is off), wiki page in five languages,
  a website feature (marked "coming in the next release"), WEBUI.md's `?graph=` query.
- **Found and fixed on the way:** the cap line drew red beside red upload bars (now the text
  colour, the running total blue); the Web UI's date labels overlapped; the macOS and Web UI
  Speed tab graphs were empty for 30 s after being chosen, as the first answer comes before the
  engine's history (both ask again at once now); a pt-PT name clashed with the page title.
- **Checked:** workspace tests (2224 on the Mac), clippy for macOS and Windows targets, GTK clippy
  and 44 tests on the Debian VM, screenshots from GTK (Xvfb), a macOS 26 VM and the Web UI in a
  browser. Open checks (Windows by hand, end to end with a seed, metered by hand) are in BACKLOG
  "Transfer cap". Translations of the new strings are machine-made.

## 2026-12-17_101410_1797498850 — More nox-static tests; a second SIGTERM no longer loses state (1.3.44)

- **Tests** of the GitHub-built aarch64 `rookparcel-nox-static` in the Debian VM (Podman): the
  Arch Linux 2026.12.01 ISO torrent (no tracker; DHT and hundreds of HTTPS web seeds) downloaded at
  about 50 MB/s in a Fedora container and matched Arch's SHA-256; 35 minutes of seeding after
  (1.04 GB uploaded, 46 MB RSS, 17 s CPU at 4 minutes, clean `--seconds` stop); the Web UI over
  HTTPS with its own certificate (TLS 1.3, login, "Fails." for a wrong password, 403 without the
  cookie, HTTP redirected); the shipped system unit on the VM itself with its whole sandbox
  (`Type=notify` status text, a torrent added through the API, `systemctl reload`, stop in
  0.05 s with exit 0; unit, account and files removed after); `SSL_CERT_FILE` in an empty
  busybox. The Fedora image there was the amd64 one from the qemu run; the binary is aarch64 and
  reads only its certificate files.
- **Found:** a rootless Podman container stopped at the user's logout lost its progress. nox got
  two SIGTERMs (systemd's and conmon's), and a second stop during shutdown meant "quit at once,
  without saving" (exit 143). That is right for a second Ctrl+C at a console, not for a SIGTERM
  that can have two senders; SIGKILL is the forced stop, as `docker stop` and systemd use after
  their timeouts. **1.3.44:** only a second SIGINT (and on Windows, as before, Ctrl+C or
  Ctrl+Break) quits at once; the stop line names that only for those. The GTK GUI made the same
  choice in 1.2.54. DAEMON.md, the wiki's nox and Docker pages (five languages) updated.
- Checked: the new test `only_a_repeated_interrupt_quits_at_once` and nox's other signal test,
  clippy for macOS and Windows; the static 1.3.44 build in the VM at the same logout stopped
  cleanly ("SIGTERM received", "stopped"), and a resume restored the torrent at 36.6 %, not 0.
  Also seen: resume data is saved every 30 s, so both earlier kills (at 25 and 29 s) predated the
  first save.
- Website: "Security first" and "Performance" in the home page's features (five languages).

## 2026-12-17_090521_1797494721 — nox-static passes on GitHub

- Pushed dca532a1 and ran the Release workflow by hand (run 50002786612). Both `nox-static`
  jobs passed: x86_64 static-pie and aarch64 static, 5.9 and 5.8 MB archives; `--version` in
  busybox; the HTTPS update check in Alpine, Debian, Fedora, openSUSE (and Arch on x86_64); the
  empty trust store refused. Windows, Linux, AppImage, Docker and macOS jobs passed as well.
- Both Flatpak jobs stopped at "The metainfo's release is the workspace version" (1.3.39 against
  1.3.43): expected between releases, as the metainfo gains its entry when a release is
  prepared. Publishing jobs run only on a tag and were skipped.

## 2026-12-17_083704_1797493024 — rookparcel-nox-static (D107, 1.3.43)

- **New release file** (the owner: "just one executable for arm64 and amd64 Linux"):
  `rookparcel-nox-static-<version>-linux-x86_64.tar.gz` and `-aarch64`, `rookparcel-nox` built
  in Alpine for musl with OpenSSL 3 linked in: no interpreter, no shared library. The archive has
  the systemd units, the licences and `licenses/` (musl 1.2.6's COPYRIGHT, OpenSSL's Apache-2.0).
  `packaging/nox-static/build.sh` (Docker or Podman) and `test.sh`; release job `nox-static` on
  both architectures' runners; site, README, RELEASING, DAEMON.md and the wiki's install pages
  (five languages) name it "from 1.3.43".
- **TLS in a musl build** (`net/tls/openssl.rs`, musl only): openSUSE's `/etc/ssl/openssl.cnf`
  stopped every TLS context ("unknown option": it is for the system's OpenSSL), so a static
  build reads no config file unless `OPENSSL_CONF` names one; and it adds the first distribution
  CA bundle found (Fedora's lives outside `/etc/ssl`) unless `SSL_CERT_FILE`/`SSL_CERT_DIR` is set.
- **Checked** in the Debian VM with Podman (installed there for this): aarch64 natively (58 s
  build), x86_64 under qemu (11 min); both start in busybox and pass the HTTPS update check in
  Alpine, Debian, Fedora, openSUSE and (x86_64) Arch, and fail it with an empty trust store.
  Clippy and the TLS tests pass on glibc and on musl. Not yet run: the release job itself.
- **musl's allocator** (`tools/bench` many, 10,000 torrents, two rounds, aarch64 VM): adding
  them took 4.2 s CPU against glibc's 3.8 s (+13%); restart 0.32 s and idle CPU under 0.12% for
  both; memory after a restart 46 MB against 71 MB RSS. No allocator crate needed.
- **nox AppImage:** it bundled OpenSSL without its licence; it now carries
  `usr/share/licenses/openssl/LICENSE.txt`, and THIRD-PARTY-NOTICES says which builds ship OpenSSL.

## 2026-12-17_074959_1797490199 — Microsoft Store on the website

- **Store live:** the Store catalogue lists Rookparcel (publisher B0S, free, 1.3.35, x64).
- **Download page** (all five languages): the Windows card has a "Get it from the Microsoft
  Store" button beside the download, and the Windows section new "Microsoft Store" and "Scoop"
  parts (what the Store edition leaves out, the shared `%APPDATA%\Rookparcel`, the review
  delay; the bucket's two commands); Updating lists both. The home page's Windows line links the
  Store. README too.
- **News:** "Rookparcel is in the Microsoft Store", the first entry that is not a release; the
  news tests now accept word ids for announcements (docs/WEBSITE.md).
- **Status:** winget-pkgs#506957 still waits for a moderator (no change since 2026-12-15). The
  Scoop bucket is unchanged since its arm64 entry. Windows Arm64 files are not released yet (1.3.42
  is unreleased); the Download page lists them by itself once a release has them.

## 2026-12-16_220733_1797455253 — Security checkup

- Reviewed Web UI authentication, request parsing, path policy, URL fetching and update trust;
  no new exploitable issue confirmed. Focused Web UI tests (114) and URL fetch tests (27) passed.
- Corrected SECURITY.md's stale 1.0.x support claim to match the current and maintained 1.2 lines.

## 2026-12-16_160800_1797433680 — Store updates tested; libtorrent check before releases

- **libtorrent check:** AGENTS.md and RELEASING step 0: before tagging, look for a libtorrent
  release newer than the last one triaged in PORTING.md (2.0.16 and 2.1.3 now; none newer on
  2026-12-16) and tell the owner before releasing, since parts may need porting.
- **Store updates:** new `packaging/msix/upgrade-test.ps1`. From the 1.3.35 Store build (x64)
  of a set-up profile to 1.3.42, all three ways Windows applies a Store update passed on the
  Arm64 VM: forced shutdown mid-download (to Arm64), deferred while running (to Arm64, applied
  at the next launch) and closed (to x64). Torrents, category, tags, preferences and settings
  kept; the interrupted download resumed and both files matched. Details: [msix.md](docs/work/msix.md).
- **Store update notice:** already as wanted, no change: Store builds have no update check or
  notice, and Help > Check for Updates opens Rookparcel's Store page.

## 2026-12-16_145042_1797429042 — Arm64 for Scoop now, and for the Microsoft Store (D106)

- **Scoop:** Excavator updates only the architectures a manifest already has, so the live
  bucket (and `packaging/scoop`) got an `arm64` entry now, on 1.3.39's x64 zip (what Arm64 PCs
  got through the fallback); autoupdate moves it to the Arm64 zip from the next release, with
  no hand step. Bucket commit `456e1b1`.
- **winget:** unchanged. The pending first PR (1.3.39) has no Arm64 setup to list, and editing
  it would requeue the moderation; the release workflow's PRs carry arm64 from 1.3.42.
- **Microsoft Store:** `packaging/msix/build.ps1` and `test.ps1` take `-Arch arm64`. The Arm64
  prototype pair passed the full test in both orders on the Arm64 VM ([msix.md](docs/work/msix.md)).
  The next submission should carry both packages; the Store gives each PC its own.

## 2026-12-16_143618_1797428178 — Native Arm64 Windows build (D106, 1.3.42)

- The release builds `rookparcel-<version>-windows-arm64.zip` and `-windows-arm64-setup.exe`
  natively on `windows-11-arm`, with the same install, update and uninstall test as x64, and a
  check that each zip's executables are for the job's machine. CI tests the workspace on
  `windows-11-arm` too. The NSIS script takes `/DARCH=arm64`: that setup refuses a PC that is not
  Arm64. The in-app updater fetches its own architecture's setup. The website keeps x64 as the
  Windows button and links the Arm64 files beside it. winget's PR takes both setups; Scoop's
  autoupdate has an `arm64` entry (the bucket needs it added once by hand, RELEASING step 7).
- Checked on the owner's Arm64 Windows 11 VM: native release build (both executables machine
  0xAA64), all 2,439 workspace tests pass (desktop session), and the release job's setup test
  passes for the Arm64 setup: install, associations, `/UPDATE` restart, clean uninstall. Over SSH
  the restart step fails for lack of a desktop; in the desktop session it passes. NSIS 3.13
  (pinned checksum) is now in the VM at `C:\Tools\NSIS`. Not checked: the Arm64 setup's refusal
  on an x64 PC (no x64 Windows at hand).

## 2026-12-16_142129_1797427289 — Local Debian ARM64 build VM

- Set up the owner's new Debian 13 ARM64 VM for builds: SSH, Rust 1.100 with nextest, GTK 4.18,
  and an amd64 cross toolchain (multiarch GTK and OpenSSL, `qemu-user` for tests). From 1.3.41:
  the GTK and nox release build took 47 s native and 43 s for amd64; the 44 GTK tests passed
  under Xvfb on both. See "Local Linux builds" in AGENTS.md.

## 2026-12-16_141251_1797426771 — rookparcel-nox 1.3.39 public in the Snap Store

- At the owner's request: released `rookparcel-nox` revisions 1 (amd64) and 2 (arm64) to
  `latest/stable` and set the snap to Public. The Store API shows 1.3.39 on stable for both
  architectures (<https://snapcraft.io/rookparcel-nox>). The GTK `rookparcel` stays private,
  waiting for the D-Bus review.
