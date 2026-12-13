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
