## 2026-12-17_150109_1797516069 — 1.3.51 published

- **GitHub:** [v1.3.51](https://github.com/Balls0fSteel/Rookparcel/releases/tag/v1.3.51)
  published 13:59 UTC. Release run 50066134690: all 19 jobs green (Windows x64 and Arm64
  install tests, AppImage starts, nox-static distro tests, Flatpak, Docker). The draft's 20 files
  were downloaded and all 19 checksums in `SHA256SUMS` matched. The macOS dmg holds a universal,
  validly signed 1.3.51 app. nox for macOS arm64 reports 1.3.51. The `macos-gui-start`
  screenshot shows the Setup Guide.
- **Went out:** `update.txt` `stable=1.3.51`; site news and the home page's transfer cap
  feature (no longer "coming"); `ghcr.io/balls0fsteel/rookparcel-nox:1.3.51` and `:latest`
  (one digest, amd64 and arm64); the GitHub wiki (55 pages: Transfer cap in five languages,
  version texts; it matched the 1.3.39 copy before, so no outside edits were lost).
- **Not yet:** winget (the workflow skipped: `WINGET_SUBMIT` unset; the 1.3.39 PR still waits),
  Scoop (Excavator, within hours), the Microsoft Store (x64 and arm64 MSIX, built on Windows, owner
  uploads), snaps (by hand). `target/` is 14 GB: no clean needed.

## 2026-12-17_143901_1797514741 — Release 1.3.51 (1.3.40-1.3.51)

- **In it:** the transfer cap (D108, 1.3.45-1.3.51), native Windows Arm64 zip and setup (D106,
  1.3.42), `rookparcel-nox-static` (D107, 1.3.43), Copy on the General tab (#34, 1.3.40-1.3.41),
  nox's second SIGTERM (1.3.44). Remote protocol 30; peer ID stays `-RP1017-` (no wire change:
  the engine only meters its traffic and halts for the cap). Notes: `docs/releases/1.3.51.md`.
- **Before tagging:** CI, Fuzz and FreeBSD green for 1.3.51; libtorrent has nothing newer than
  2.0.16 / 2.1.3. README, the wiki (five languages) and the Flatpak metainfo name 1.3.51; the
  wiki's "not in a published release yet" notes are gone (1.3.28-1.3.29's were stale since
  1.3.39). The website's news entry and the end of "Coming in the next release" go out after
  publishing (RELEASING step 2).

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
