# Changelog

Recent completed changes, issues and decisions. Timestamps: `YYYY-MM-DD_HHMMSS_<unix epoch>`.

Earlier history: [archive index](docs/archive/README.md), including all 148 original entries from 2026-10-15 through 2026-10-23. Open archived entries only for a specific historical question. Current work: [PLAN.md](PLAN.md).

## 2026-12-13_102858_1797154138 — Build output cleanup

- `target/` had reached 233 GB, about 200 GB of it Windows `.pdb`/`.exe` build output
  from the old PC. Ran `cargo clean` and removed 26 stale agent worktrees
  (their fuzz corpus and the fake-check trial package moved to `fuzz/corpus` and `dist/`).
- `.cargo/config.toml` now turns off incremental builds. AGENTS.md "Disk space" adds a
  junk check after each release.

## 2026-12-12_182156_1797096116 — Apple notarization blocked by team setup

- Apple rejected the test DMG with code 7000. The log matched the uploaded checksum
  and listed no artifact issues. [Support steps](docs/work/macos-homebrew.md).

## 2026-12-12_163341_1797089621 — Mac test DMG submitted to Apple

- Verified the approved image checksum and submitted it for notarization.
  Apple reported In Progress after 15 minutes. [Resume the submission](docs/work/macos-homebrew.md).

## 2026-12-12_161605_1797088565 — Mac Developer ID signing

- Verified the certificate against the original key and request. Signed the universal
  1.3.21 development app and [test DMG](docs/work/macos-homebrew.md). Verified the
  mounted copy and restored keychain settings. Notarization awaits upload approval.

## 2026-12-12_113600_1797071760 — Test timing validation

- [Ubuntu and Windows measurements](docs/work/done/test-time.md). Ubuntu median fell from 60.46 to 53.99 s with the same six tests started early. All six valid runs passed the same 2,208 tests.
- On a shared Windows VM, 17 of 20 release test binaries ran no ignored cases. Building three targets plus doctests took 440 s versus 1,152 s once. Both passed the same 11 cases. Keep full CI coverage pending a guard for new tests.

## 2026-12-12_104126_1797068486 — Test timing investigation

- [Measurements and reproduction](docs/work/done/test-time.md). Starting six long tests early cut local median wall time from 53.26 to 43.14 s. All 2,176 enabled tests passed in both orders. One default-run leak warning did not repeat in 50 focused runs.
- A Web UI fixture experiment saved 4.92 s in isolation. Timed three headless Mac VM launches and checked regression detection in temporary copies. Windows release test compilation dominated CI. No test, runner or workflow changes.

## 2026-12-12_090637_1797062797 — 1.3.22, simpler setup, update links and Auto

- The opening page asks only for the download folder. Finish keeps other settings. Advanced opens the remaining pages, including moving completed downloads on the disk page.
- Update links open the website download page. Windows installer downloads and verification are unchanged. Site navigation links to Discussions as Forum.
- Desktop and Web UI omit Auto download caps above twice current traffic or at least as high as a configured limit. Cached writes and file gaps can produce large caps. Disk pacing and diagnostics are unchanged.
- 48 frontend, six nox and 44 website tests passed. Checked macOS and nox builds and cross-checked Windows including test code. Native windows, GTK build and SD card untested. [Test timing investigation](docs/work/test-time.md) planned.

## 2026-12-12_005111_1797033071: Mac signing preparation

- Both 1.3.21 GUI architectures built. Created a private key and certificate request outside Git.
  Apple returned HTTP 403 on issuance. [Account Holder step and plan](docs/work/macos-homebrew.md).

## 2026-12-11_230406_1797026646: 1.3.21 published

- **Published:** <https://github.com/Balls0fSteel/Rookparcel/releases/tag/v1.3.21> (17 files,
  `SHA256SUMS` checked), the container image `:1.3.21` and `:latest`, the website's news
  entry, `update.txt` at `stable=1.3.21`, and the GitHub wiki (65 pages, five languages).
- **Tried before publishing:** the macOS dmg (universal, signed ad hoc, `LSMinimumSystemVersion`
  26.0, `--version` 1.3.21) and nox tarball here; the release job's Mac and AppImage start
  pictures; the Linux aarch64 tarball and both AppImages (Ubuntu VM: `--version`, and the GTK
  AppImage started over a 1.3.3 settings file showed What's New); the Windows zip on the ARM64
  VM (nox `--version`, the GUI over a 1.3.3 settings file showed What's New). The installer was
  checked by the release job only; Docker by its build and start in the job.
- **Note:** What's New names the internal versions (New in version 1.3.16, 1.3.15, ...), which
  were never released on their own, as the wiki's "New in" markers do (D37).

## 2026-12-11_220225_1797022945: 1.3.21, the release is 1.3.21: a language test raced the others on CI

- **Found by CI on `main` (Windows):** 15 Win32 tests failed with texts in Czech, Danish,
  Hungarian and others: two tests that walk every language (Expand / Collapse All in the Add
  window, Preferences' When Adding group; 1.3.11-1.3.12) switched the process's language while
  the other tests ran beside them. The VM runs had used one thread, which hid it.
- **Fixed:** `lang::for_this_thread` gives one thread its own language (the texts, the help,
  the code and right to left), and the two tests use it; a test checks that other threads keep
  theirs. Win32 226 passed twice in parallel on the Windows VM.
- **Release:** the version is 1.3.21; notes (`docs/releases/1.3.21.md`), Flatpak metainfo,
  README and the wiki's version lines follow. Everything in the 1.3.20 entry stands.

## 2026-12-11_214321_1797021801: release 1.3.20 (1.3.4-1.3.20 since 1.3.3)

- **Release:** 1.3.20 is the release of 1.3.4-1.3.20: disk pacing and in-order downloads
  (D103), FAT32's 4 GB limit (D104), What's New (D105), detail table columns (#24), status-bar
  limits, Done bar colours and the Comment line (#21, D99, D100), Expand / Collapse All (#22,
  D102), the Web UI password from outside the Web UI (D101), movable Web UI dialogs, the Win32
  fixes for #23 and #25, menu letters, and the release review's fixes. Notes in
  `docs/releases/1.3.20.md`; Flatpak metainfo, README and the wiki's version lines (five
  languages) at 1.3.20. Remote protocol 28 (was 26 in 1.3.3). `PEER_ID_PREFIX` stays
  `-RP1016-`: no change of what goes over the wire (the pacing only changes how fast, the
  in-order picking is opt-in and within the rarest-first rules).
- **Changelog:** 1.3.13-1.3.14's entries archived.

## 2026-12-11_212635_1797020795: 1.3.20, the pacing run on the test SD card

- **Ran:** `lt-swarm download-disk --trace` on the owner's 512 GB SD card (FAT32, USB reader),
  1 GiB, four local seeds, 21 runs, 1.3.19 against 1.3.17 (built from `52c67c34`) in turns,
  and the internal SSD. Figures in DISKIO.md "Part B as built".
- **Found and fixed:** 1.3.18's change to when a drive counts as behind (two batches unsynced
  instead of more than one) let the cap go while a sync ran; the card then stalled again (at
  20 MB/s: 128 s, and 104 s with the old test restored). Taken back, with why in the code.
- **Result:** in order 57 s at 40 MB/s and 82-86 s at 20 MB/s (best so far); part A alone the
  same as 1.3.17 within the card's spread (the start's zero-filling, 14-56 s, decides the
  totals); unpaced runs still sat up to 46 s at 0 MB/s, paced at most 12 s; no peer ever
  dropped; the SSD unchanged. The card holds only what it held before (the bench folder went).

## 2026-12-11_192203_1797013323: 1.3.19, the release review's open items settled

- **Menu letters:** the tray menu (with Show or Hide), the File menu and the torrent menu's
  Bandwidth submenu now have a letter per item in every language: 33 translations and English
  ("Set U&pload Limit", which shared U with Add URL) moved one item's letter each where two
  shared one (the File menu's clashes were older). A test checks every language.
- **Downgrade:** "Slow downloads down (disk writes)" ticked before 1.3.15 stays written now that
  it is the default (`settings::KEPT_AT_DEFAULT`), so 1.3.14 and older still read it as on; a
  default never chosen is not written.
- **D103:** a write job waits only for its own drive's pace; held pieces written out to other
  drives on the way no longer hold the disk thread. Kept as a known limit (DISKIO.md): a file
  renamed to an absolute path on another drive is paced as the save path's drive.
- **Mac:** What's New waits for the window's sheets (the translocation notice, the association
  question) and for an open Setup Guide, and comes when they close; the guide and What's New
  share one window by design (each menu item brings the open one forward). The status bar's
  limit menu is checked before it is measured (it opened too high the first time).
- **GTK:** the tray keeps the limit menu it laid out while the app is busy (it fell back to a
  made-up default); Torrent Properties sizes its page for the lowest screen.
- **Win32:** the comment tooltip's width follows the panel's DPI; the wheel over a General tab
  that fits does nothing (it scrolled by one pixel and repainted).
- **Tests:** macOS 2174, Linux 2175 (Ubuntu VM), Windows core/frontend/nox 2162 and Win32 226;
  clippy macOS, Linux, Windows x64. BACKLOG "Release review 1.3.18" removed: nothing left.

## 2026-12-11_173031_1797006631: 1.3.18, release review of the unpushed 1.3.4-1.3.17

- **How:** five review agents read the 26 unpushed commits by area (engine, Web UI and nox,
  Win32, GTK and the Mac, the shared frontend); every finding below was checked and fixed here.
- **Engine (D103):** a handle the file pool opened again was counted from byte 0 at its first
  write, so batches filled with bytes never written and the cap stopped limiting on a card
  (its length is now read before the write; ends kept for every open handle). Writers wait
  for the drive after leaving its job slot (`pace::settle`) and give up after 30 s without a
  finished sync; a panicking syncing thread lets them go. A drive keeping up while a sync runs
  is no longer "behind". A cap that caught up now does grow straight to nine tenths of the
  rate (it never could: the drive was only reported while behind); a cap near 4 GB/s no longer
  overflows (a panic in debug builds). Mostly-small-file batches give no rate sample. Windows:
  a mapped network drive is not asked whether it is FAT (a disconnected one blocked).
- **What's New (D105):** a save before the window was answered (nox restarted before a browser
  came, a GUI started in the tray and quit) stamped this version and lost the pages: the
  version seen is now pinned at load (`whats_new::pin` in `guard::on_start_for`). Finish (and
  Options > Setup Guide) no longer undoes a limit set from the tray, status bar or a browser
  while the window was open (`setup_guide::rebase`). Win32: not over a modal window (Add
  Torrent at start, Preferences; asked again on `WM_ENABLE`). GTK: shown when a minimized start
  is restored from the dock. Web UI: not under Preferences (Ctrl+P), the phone's Back skips it,
  its Finish no longer confirms a held start (D70; `POST pa/prefs?confirm=0`); an older remote
  window no longer marks the server's newer features as seen.
- **Web UI:** the status-bar limit menus set the limits through `pa/session/limits` (the
  alternative ones while those are on) instead of a Preferences save, which lifted a D70 hold.
  A stored password that looks like another scheme's hash is no password (D101); the start
  says so when `webui.json` could not be rewritten with the hash; `--webui-pass-file` reads at
  most its limit and warns about permissions only for a file the account owns (not a Docker
  secret).
- **Win32:** the tray's limit menus while a modal window is up bring that window forward
  (a second Preferences could open); a pick sets the limit it showed, not the one at its
  position now; the detail header menu's commands moved from 3500, which the search menu's
  source ids reach with 98 sources (the range test now covers them); the sizable Add Torrent
  and notices windows show the program's icon; the General tab starts at the top for another
  torrent. GTK: tray limit entries keep their ids when a non-preset limit comes or goes.
- **Shared:** the Comment line asks the engine at most every 5 s while a magnet has no
  metadata (it waited on the engine at every paint); a Files sort by a hidden column is
  dropped wherever it is set; stored hidden columns past a tab's columns are dropped; the
  speed-limit menus read a limit as the engine does. `contrib/rookery`: `password` unpacks
  after stopping the service, starts it again whatever fails, reads the 0600 file as the
  service's account; `ExecStart` quoted.
- **Tests:** macOS workspace 2172, Linux 2173 (Ubuntu VM, xvfb), Windows core/frontend/nox 2160
  and Win32 226 (ARM64 VM); clippy macOS, Linux, Windows x64; MSRV 1.85. New tests for the pace
  handle lengths, stuck and dead syncing threads, the cap overflow, What's New surviving a save
  and a restart, `rebase`, foreign hashes and the GTK tray ids. Win32 What's New seen on screen.
- **Left (BACKLOG "Release review 1.3.18"):** see there.

## 2026-12-11_165619_1797004579: 1.3.17, What's New after an update (D105)

- **Owner's request:** new features should be offered to users, not buried in Preferences; in
  this version for every GUI and the Web UI; in remote mode answered wherever it shows first.
- **Done:** `frontend::whats_new` lists the features worth a look (1.3.16 in-order downloads,
  1.3.15 the disk's pace, 1.3.11 collapsed folders, 1.3.7 detail columns, 1.3.4 status-bar
  limits) with their Preferences fields and an `offer` check (a box already on is not asked).
  After an update the entries newer than `ui.whats_new_seen` (else `check.version`, D70) show
  once in the Setup Guide's window (`Guide::whats_new`; only Finish writes, only what changed):
  Win32, GTK and the Mac when the main window is first on screen (held through tray, minimized
  and locked starts), the Web UI when the page connects (`hello.whats_new`, `GET`/`POST
  /pa/whats-new`, a dialog drawn with the Preferences fields). Help > What's New (the Web UI's
  toolbar and phone menu) shows every entry. Seen is kept in `rookparcel.ini`, nox's
  `webui.json`, the window's own for its hosted Web UI, and the server's for a remote window
  (`Hello::whats_new_seen`, `Command::WhatsNewSeen`; remote protocol 28). First starts,
  `--no-state`, demos and unreadable settings ask nothing. 13 strings and a help text in 34
  languages (a helper agent; unsure spots: hu/tr version line, hr/sr address form); wiki
  "Updating Rookparcel" in five languages; WEBUI.md.
- **Tests:** macOS workspace 2167 (nextest), Linux GTK/frontend/nox 891 (Ubuntu VM, xvfb),
  Win32 226 (Windows ARM64 VM desktop, one thread); clippy macOS, Windows x64, Linux GTK, fuzz.
  New: frontend entry/version/marking/`Core` holding, Win32 dialog, nox upgrade flow and remote
  hello. **Seen on screen:** the Web UI (desktop and phone, headless Chrome: all five pages,
  Finish stored the box and the version, no second showing), GTK (Xvfb, Ubuntu VM), the Mac
  (tart VM). Not seen: the Win32 window by eye (its test builds and drives the real dialog).
- **Changelog:** 1.3.9-1.3.12's entries archived.
