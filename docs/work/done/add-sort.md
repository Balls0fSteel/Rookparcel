# Add New Torrent file sorting (#46)

The Windows report shows Name, Size and Priority in the Add dialog. All three native
dialogs and the Web UI built the headers without connecting them to a sort.

- [x] Reproduce the report with a Windows list notification.
- [x] Share the Files tab's comparison rules across the native dialogs. Sort siblings,
  keep selection, check marks, priorities and folder state, and restore torrent order.
- [x] Check the same behavior in the Web UI, including keyboard use.
- [x] Run platform suites, review the candidate and check upstream before tagging.
- [x] Test the draft packages, publish, and verify downloads, updates, wiki and images.

The order belongs to the open dialog. No preference, protocol or peer ID change.

## Checks before publication

- The Windows 1.3.65 dialog kept `part10` first on a Name click on both architectures.
  The fixed test on both platforms also checks arrows, the Shift anchor, multi-selection, keyboard
  toggling after rows move, and the priorities returned by OK.
- Debian ARM64 and macOS each passed three doctests in addition to the workspace suites.
  Xvfb exercised the native GTK column sorter on ARM64 and on x86_64 under QEMU.
  The Mac outline test sorted 5,000 files in an initially expanded and a collapsed folder.
- Browser checks covered English and Arabic, keyboard sorting, filtering, closed folders
  and priority changes. A mobile check verified the submitted file indices.
- The upstream check found libtorrent 2.0.16 and 2.1.3, both already reviewed.
  The 1.2 line ships only the older Mac app. This display change introduces no parser,
  update or security fix for that line.

## Flatpak recovery

- [1.3.66 CI](https://github.com/Balls0fSteel/Rookparcel/actions/runs/52612299612),
  FreeBSD and fuzz passed all 43 jobs. [Release](https://github.com/Balls0fSteel/Rookparcel/actions/runs/52615010437)
  stopped before the draft. The ARM64 runner received HTTP 429 downloading the optional
  generator. The checked-in list lacked nine crates used by the Mac workspace member.
- Kept the 1.3.66 tag in place. The 1.3.67 build uses the same application code.
  The new packaging script generates and checks the list offline from Cargo.lock.
- Windows x64 passed 1,200 tests in the desktop session after a non-interactive run
  could not create some dialogs. Windows ARM64 passed 2,584 tests. A known intermittent
  DHT assertion passed 100 additional runs. Both platforms passed three doctests.
- Both previous Windows portable builds ignored clicks on the actual headers.
  GTK passed all nine sort states with real clicks on a virtual display.

## Final candidate

- The offline Flatpak list matched 77 crates. Built GTK from that list and passed the
  Debian workspace tests with no registry access.
- [Ubuntu CI](https://github.com/Balls0fSteel/Rookparcel/actions/runs/52616263024)
  sampled a Unix file rename between link and unlink. Verified with two names for one
  file and a separate copy of the same bytes. The corrected test rejects the copy,
  checks the final names and contents, and leaves the application unchanged.
- All 82 Web UI integration tests passed on Debian, macOS and both Windows architectures
  after the test fix. Full local reruns passed 2,355 tests on Debian and 2,315 on
  macOS, plus three doctests on each.
- The browser checks covered Chrome, Firefox and WebKit. A 2,048-file torrent kept
  the original indices of three excluded files. A separate test with repeated names
  in three folders excluded only the requested copy after filtering and sorting.
- The Intel macOS suite under Rosetta passed 2,317 tests and three doctests. The
  x86_64 GTK suite under QEMU passed all 50 tests, including the header test.
- Hosted suites for `cc023a82` passed on Windows x64 (2,589), Windows ARM64 (2,587),
  Ubuntu (2,360), [FreeBSD](https://github.com/Balls0fSteel/Rookparcel/actions/runs/52621008952)
  (2,359) and macOS (2,318). These totals include doctests and exclude ignored tests.
- All 43 jobs passed, including [CI](https://github.com/Balls0fSteel/Rookparcel/actions/runs/52621009176)
  and [34 fuzz targets](https://github.com/Balls0fSteel/Rookparcel/actions/runs/52621009202).
  Verified upstream again and pushed the annotated tag `v1.3.67` for that commit.

## Tagged packages

- [Release workflow](https://github.com/Balls0fSteel/Rookparcel/actions/runs/52623391466).
  Both Windows ZIPs passed the header, selection, filter, collapse and priority checks.
  Pressing OK added a stopped torrent that skipped only the intended file. One x64
  run missed a synthetic mouse click. Three runs with paired mouse messages and one
  using Windows accessibility actions passed all states.
- Upgraded both Windows installations from 1.3.65. Settings survived, both installed
  executables matched their ZIPs and both uninstalls succeeded. The x64 VM passed
  38 installer checks, two Web UI logins, separate profiles and portable resume paths.
  The ARM64 installer refused x64. These were VM tests with silent installers.
- The GNOME 51 Flatpaks, GTK tarballs and AppImages all passed the virtual-display
  header checks and saved priorities in original file order on Debian ARM64 and
  x86_64 under QEMU. The emulated AppImage ran via its extracted launcher.
  All six normal, static and AppImage daemon builds reported 1.3.67.
- Reproduced the report's eight-file order with synthetic mixed-case episode numbers
  and Cyrillic text. GTK sorted 1–8, reversed and reset. Priority moved the one
  unchecked file to the bottom. Widening the window revealed the entire header.
- The Debian daemon restored 10,000 torrents in 0.35 s after restart. Three 1 GiB
  loopback downloads from qBittorrent 5.1.0 matched the source hash.
- All 18 release jobs succeeded. Downloaded the draft and verified all 20 GitHub
  digests and 19 checksums, both regenerated icon packs, archive contents, machine
  types, notes and the container digest. The 14 Windows and Linux downloads were
  byte-for-byte identical to the tagged packages tested above.
- Verified the DMG, ad-hoc app signature, both app and daemon architectures and
  system libraries. The packaged daemon passed the browser, mobile, large-list and
  nested-folder tests and 78 English and Arabic accessibility checks.
- On macOS 26.6.2 both slices of the packaged app passed the 5,000-file tests
  with folders open and closed. The Intel slice ran under Rosetta. On Apple
  silicon the eight mixed-case episodes also passed all three column checks.
- Pulled the versioned image on native amd64 and arm64 hosts. Both matched the
  draft digest and tagged commit, served the updated Web UI, accepted temporary
  and configured logins, and shut down cleanly on SIGTERM. Verified deletion of
  all three temporary cloud servers and both test SSH keys.

## Publication

- [1.3.67](https://github.com/Balls0fSteel/Rookparcel/releases/tag/v1.3.67)
  went live on 2026-12-29 at 22:28:50 UTC. GitHub closed
  [#46](https://github.com/Balls0fSteel/Rookparcel/issues/46) at 22:29:17 UTC.
  Downloaded all 20 public files without signing in and verified their SHA-256 digests.
- All 49 site tests and strict builds passed. After [deployment](https://github.com/Balls0fSteel/Rookparcel/actions/runs/52627695988),
  checked the news page, Atom feed and all 20 download links and the home page
  in each of five languages. The updater serves 1.3.67 and keeps the Mac app
  below macOS 26 on 1.2.153. Updated 20 wiki pages and verified all 208 against source.
- After [Docker promotion](https://github.com/Balls0fSteel/Rookparcel/actions/runs/52627631381),
  `latest` and `1.3.67` had the same tested index digest for amd64 and arm64.
- Exercised both published Mac daemons with 360 randomized sorts, filters, check
  marks and priority edits in Chrome, Firefox and WebKit (English, Russian and
  Arabic). Compared each step with an independent ordering model and checked
  all 37 saved names, indices and API priorities per run.
- Build output measured 17 GiB in the workspace and 78 MiB in fuzz, both below the cleanup threshold.

## Follow-up checks

- [FreeBSD](https://github.com/Balls0fSteel/Rookparcel/actions/runs/52627696017)
  passed on the website commit. In [CI](https://github.com/Balls0fSteel/Rookparcel/actions/runs/52627695937)
  a Windows ARM64 loopback test timed out waiting for an alert. The
  [rerun](https://github.com/Balls0fSteel/Rookparcel/actions/runs/52627695937/job/162865576298)
  passed all 2,587 active tests and CI passed all eight jobs. The engine, remote
  tests and nox connection code are unchanged since 1.3.65.
- The Windows ARM64 core suite passed all 1,145 active tests locally. Repeated
  pairs of plain and TLS sessions failed on round 24 on Windows and passed
  100 rounds on macOS. Separately, the nox server passed 100 HTTPS sessions and
  100 remote file-priority checks on Windows ARM64.
- A temporary Windows build that checked socket readiness before reading at
  both ends passed 500 pairs. Recorded [the comparison](../../BACKLOG.md#validation-and-development-environment)
  for separate investigation. No networking changes shipped.
