# Changelog

Recent completed changes, issues and decisions. Timestamps: `YYYY-MM-DD_HHMMSS_<unix epoch>`.

Earlier history: [archive index](docs/archive/README.md), including all 148 original entries from 2026-10-15 through 2026-10-23. Open archived entries only for a specific historical question. Current work: [PLAN.md](PLAN.md).

## 2026-12-27_234244_1798411364 — Rookparcel 1.3.65 published

- [GitHub](https://github.com/Balls0fSteel/Rookparcel/releases/tag/v1.3.65) marked 1.3.65 stable on 2026-12-27 at 22:39 UTC. Per-torrent Auto Shutdown (#44), IP filter logging (#42) and remote protocol 31. Update the desktop and nox together.
- The release job stopped at the 25th state icon. CI now builds both packs and checks declarations without a fixed count. Published the CI packs with the original tagged binaries. All 20 digests and 19 checksums matched.
- Verified the updater, all five download pages and wiki editions, news feed and Docker latest for amd64 and arm64. [Package checks and limitations](docs/work/done/release-1.3.65.md).
- Store and Snap submissions remain separate. The winget workflow skipped submission and the 1.3.39 PR was still open. Scoop listed 1.3.60.
- Post-tag CI on main flagged an existing Clippy warning in the closing window. The tagged commit passed all 43 pre-release jobs.

## 2026-12-24_013231_1798072351 — Release review of 1.3.61–1.3.64, fixes and release notes (1.3.65)

- Five reviewers read everything since 1.3.60. libtorrent has nothing newer than 2.0.16 and 2.1.3.
- Fixed: Standby and Hibernate chosen in nox's own Web UI were announced and never carried out
  (the loop looked for `ResumeDataSaved` in a list it had already emptied).
- Fixed: choosing an action for a complete torrent while it was being checked started the
  countdown after the check, with nothing downloaded. The torrent now has to be seen
  downloading first. One that has not started yet can still be chosen.
- Fixed: nox now tells at the next start that Auto Shutdown ended the last run (D116). A new
  choice made during the countdown closes its window on the Mac, and in GTK after an unlock. On
  Windows the countdown has room for long names and the network tooltip keeps its lines apart.
  The Web UI's arrow keys no longer open the greyed submenu.
- The wiki's menu tables list When This Download Completes in all five languages.
- `tools/nox-e2e/when_done.py` checks all four actions end to end with dry-run power actions.
  1.3.64 fails it and 1.3.65 passes on Debian arm64 (Standby and Hibernate with a stand-in
  `busctl`, as the VM cannot suspend).
- Tests: 2,313 on the Mac, 978 on Debian arm64. 1,197 on Windows ARM64 (Windows app, nox, frontend).
- CI on `main` for 1.3.64 has no macOS result: GitHub had no runner free.

## 2026-12-23_014113_1797986473 — The GTK text audit runs in the Debian VM

- `tools/gui-audit/gtk.sh` uses the VM `debian` through `vm.sh` (`VM_SH`), or any SSH target in
  `LINUX_HOST`; `UBUNTU_IP` and `UTM_VM_SH` are gone with the old Ubuntu VM. A missing VM now
  stops it with a message. Checked with a full German run: the tour finished, no cut-off text.

## 2026-12-22_234020_1797979220 — The torrent Auto Shutdown waits for stands out in the list (issue #44, 1.3.64)

- Its state icon and Status text take turns with a red power icon and "Shut Down when done",
  two seconds each (D118), on Windows, GTK and the Mac; the Web UI keeps the icon and swaps the
  text. With animations turned off nothing swaps and both are shown. The row keeps its place.
- The Status column starts at 160 pixels instead of 110, for new profiles only: saved widths stay.
- Icon packs can replace the new `states/power`. No new texts: the one in the status bar is
  used without the torrent's name, checked in all 93 languages.
- Tests: 975 on the Mac, 977 on Debian arm64, 538 of 539 on Windows ARM64 (the one that cannot
  pass on a hidden desktop, as in 1.3.63). Seen on screen on Windows, Debian, the Mac and in a
  browser (desktop and phone size). The animations-off view was seen on Debian only.

## 2026-12-22_232302_1797978182 — Auto Shutdown in the Web UI, and only what the system allows (issue #44, 1.3.63)

- The Web UI has Advanced > When This Download Completes, the choice in the status bar and the
  countdown with Cancel on every open page (D117). Hosted by the Windows app it is the window's
  own choice; under nox, nox runs it.
- The system is asked before, not at the end. Windows greys Shut Down, Standby and Hibernate for
  an account without the shutdown right. The GTK window says when Linux will ask for a password.
  macOS asks for its Automation permission when the action is chosen. nox offers only what works
  without a password, and checks again before it acts.
- Tests: 973 on the Mac, 975 on Debian arm64 (two timing tests failed under load and passed
  alone), nox's 288 and the Windows app's 251 on Windows ARM64. One Windows app test
  (`lower_integrity_processes_cannot_forward`) cannot pass on the hidden desktop used this time.
- Driven: the Web UI in a browser and over HTTP (nox as user and as root, and the Windows app),
  the GTK and Mac windows, all with dry-run power actions. One real shutdown: nox as root powered
  off the Debian VM. Not tried: a real shutdown on Windows or macOS, and the macOS permission
  question itself (macOS reports that consent is required).
- Four new texts in 92 languages, by agents, no native review.

## 2026-12-22_215922_1797973162 — Auto Shutdown for one torrent (issue #44, 1.3.62)

- Advanced > When This Download Completes on one unfinished torrent: Quit, Standby, Hibernate or
  Shut Down when that download is done (D116). It shares the one Auto Shutdown setting: Options >
  Auto Shutdown shows it as an extra marked line, the status bar shows any choice, and the
  countdown names the torrent. A stop, error, check or move never sets it off.
- After Auto Shutdown quits or shuts down, global modes included, the next start's Logger says so
  once, with the time and the choice.
- Fixed on Windows: in time zones west of UTC every date and time shown was one minute ahead (the
  offset was rounded towards zero).
- What's New entry, help texts and 92 translations (by agents, no native review; least sure: qu,
  yo, ig, ug, tt). The wiki page in five languages.
- Driven end to end in the real GTK, Win32 and Mac windows with dry-run power actions: choose,
  countdown, cancel, quit and the next start. GTK and Win32 also read the Logger line; GTK also
  checked that a stop does not fire.
- Suites: 968 tests on the Mac (frontend, nox, Mac app), 971 on Debian arm64 (frontend, nox,
  GTK), 906 on Windows ARM64 (frontend, Win32). Cleaned 30 GB of old debug builds off the
  Windows VM.

## 2026-12-21_180246_1797872566 — IP filter Logger lines tested on every platform (issue #42, 1.3.61)

- Real loopback runs blocked a seeder with an `ipfilter.dat` holding a non-rule line, with the
  period at 1 minute. Every run showed: the unused list at start, the rule count and skipped
  line, one blocked line for repeated connects, and the summary a minute later.
- nox Web UI (`tools/nox-e2e/ipfilter_log.py`, `.ps1`): all 93 tables passed on the Mac, on
  Debian arm64 and on Windows ARM64. 12 languages passed on amd64 under qemu.
- GUIs: the Mac app in Hungarian; GTK in en, hu, ar and ja (20 checks); Win32 in en, hu, ar
  and ko (24 checks). GTK and Win32 showed `ip_filter_log_minutes` at 1 on Advanced. Arabic
  displays right to left on screen.
- Suites: 45 Mac app tests passed. On Debian arm64, 2,303 tests passed (core, frontend, nox,
  GTK). On Windows, 2,529 of 2,530 passed; one DHT flake passed 30 reruns. Three qemu-only
  amd64 failures also occur on 1.3.60; all are in `docs/BACKLOG.md`.
- Parallel Web UI logins from one address can trip the 5-failure ban, since each counts as
  failed until its hash check ends (SEC-03). The PowerShell check logs in once.

## 2026-12-21_171313_1797869593 — Microsoft Store profile warning on Download

- The Windows chooser now warns that uninstalling removes the Store app’s private profile.
  All five editions explain how to import it before switching and which downloads stay on disk.
- Passed 49 site tests, a strict build with published release data and 40 headless browser
  checks of the download pages and backup links with and without JavaScript.

## 2026-12-21_161832_1797866312 — IP filter status in the Logger (issue #42, 1.3.61)

- The filter is off by default, and then nothing was logged even with an `ipfilter.dat` in
  place, which made a working filter and an unused list look alike. At start a filter that is
  off now says when a list is there unused, and every load counts the lines that were not rules.
- Blocked peers no longer log a line per block (D115): an address is logged the first time it is
  blocked in a period (at most 20 a period), and one line counts the addresses at the period's
  end. The period is the new Advanced row `ip_filter_log_minutes` (default 60, at most 60, 0 for
  none) in all four frontends, so the remote protocol is 31. Four strings and one help text are
  in all 92 tables, and the five wiki editions describe the lines.
- 2,253 tests passed for core, frontend (all tables) and nox on the Mac. The Win32 crate checks
  for `x86_64-pc-windows-msvc`. GTK was built and tested on the Debian VM.

## 2026-12-21_000035_1797807635 — Website navigation and button contrast

- Fixed cream text on white buttons in the home page's light theme. The header now uses
  the full Postal Rook stamp at both pixel densities, a clearer FAQ symbol and a book for
  Guide. Compact language links and larger system buttons fit phone screens.
- The strict offline build and 48 site tests passed. Checked all 34 pages in headless Chrome
  at seven widths in both themes. The two guide buttons measured at least 8:1 contrast
  across the sampled default, hover and keyboard focus states.

## 2026-12-20_232112_1797805272 — Rookparcel 1.3.60 published

- [GitHub](https://github.com/Balls0fSteel/Rookparcel/releases/tag/v1.3.60) marked 1.3.60 stable at 22:18 UTC on 2026-12-20. Verified all 20 download links in each of the five website languages, the news feed and `update.txt`. Macs below macOS 26 stay on 1.2.153.
- Published 55 wiki pages including the five backup guides. All 208 source files matched the wiki. Docker `latest` and `1.3.60` share the release digest for Linux amd64 and arm64.
- An Apple silicon upgrade from 1.3.51 preserved all 10,000 test torrent IDs through two starts. Both daemons restarted in a median 0.356 s. All 14 local 1 GiB transfers verified.
- Store and Snap submissions remain separate. Automatic winget submission was disabled. Scoop still listed 1.3.51 at publication.

## 2026-12-20_213825_1797799105 — Rookparcel 1.3.60 draft verified

- Tagged `19cee277` after 43 green jobs. All 18 release jobs passed. Checked every
  GitHub asset digest and every entry of SHA256SUMS. The published Docker latest
  still matched 1.3.51 while the 1.3.60 draft was under review.
- Both Windows installers upgraded 1.3.51, matched their portable programs and
  uninstalled without changing the existing settings. Verified the universal app
  signature and both Mac architectures. The Mac daemon downloaded Hindi from the
  release tag, showed it in the Web UI and loaded the same table after restart.
- The ARM64 Linux tarball, AppImage and Flatpak opened Setup Guide. The three
  headless packages and both Docker architectures reported 1.3.60.
  [Test record](docs/work/done/menus-a11y-languages.md#release-verification).
- Post-build cleanup freed 29.8 GiB from the workspace and 66.6 MiB from fuzz builds.

## 2026-12-20_210755_1797797275 — Windows line endings in the language test

- The Windows CI checkouts already used CRLF. Expanding every LF again introduced
  a second carriage return in the test. Construct both inputs from LF and check each
  against the built table. All 633 enabled frontend tests passed on Windows with
  all 93 tables in CRLF. No change to the programs or language files.

## 2026-12-20_205158_1797796318 — Release candidate 1.3.60 (since 1.3.51)

- Desktop backups move settings and torrents across systems. All six cross-system
  exchanges passed. Clarified when Windows editions can share existing files.
- 93 languages, 35 built in and 58 downloaded. Added 25 after the second review,
  filled 12,614 missing help entries and checked all 371 per table. System default
  and English come first, then native names. Headless Chrome selected every language
  and verified the downloaded files and text direction against a local mirror.
- Count-neutral text, keyboard scheduling, menu icons and screen reader access.
  Fixed translated Windows General labels obscuring values, unnamed Mac and Windows
  controls and keyboard access to Web UI help. VoiceOver and Orca were sampled.
  Windows UI Automation passed. Live Narrator and clipboard writes were unverified.
- Passed 2,289 workspace tests and three doctests, 248 Windows and 49 GTK tests,
  formatting, Clippy, settings fixtures, 78 Web UI scans, metadata checks, test
  installers and the staged site's strict build and 47 tests.
- Debian ARM64 verified three 1 GiB transfers. All 10,000 torrents returned after
  restart on both runs. With a concurrent build, adding took 8.62 s and restart 0.42 s.
  Without it, adding took 2.55 s and restart 0.33 s at 75.9 MiB RSS and 0.067% idle CPU.
- Local ARM64 release sizes in bytes, 1.3.59 → 1.3.60 (GUI, nox). Windows
  8,284,672 → 9,030,144 and 6,297,600 → 7,044,096. macOS 6,935,312 → 7,695,008
  and 5,971,184 → 6,714,352. Linux 6,955,064 → 7,741,496 and 6,430,960 → 7,217,392.
- Docker latest waits for publication. Website news and the stable-version links
  stay separate until the owner publishes. [Release notes](docs/releases/1.3.60.md).

## 2026-12-20_170924_1797782964 — Count-neutral messages and Web UI language switching (1.3.59)

- All 68 languages now use one wording per count. Tests exercise 0, 1, 2 and 100000,
  including backup confirmations and chart summaries. The Windows Add dialog gives
  the file count more space after four languages clipped at six digits.
- The Web UI follows the actual downloaded table, including an updated copy in the same
  language. It defers reload while edits are open. Headless checks passed a delayed
  download, offline restart, stale cache, failed refresh and explicit retry.
- Mac, frontend and daemon tests passed (952), as did GTK (49) and Windows (247).
  Orca's Braille monitor reported changes of day, hour and mode in GTK's scheduler.
  Updated the README and five wiki languages. Site publication remains separate.
