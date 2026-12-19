# Changelog

Recent completed changes, issues and decisions. Timestamps: `YYYY-MM-DD_HHMMSS_<unix epoch>`.

Earlier history: [archive index](docs/archive/README.md), including all 148 original entries from 2026-10-15 through 2026-10-23. Open archived entries only for a specific historical question. Current work: [PLAN.md](PLAN.md).

## 2026-12-19_181219_1797700339 — Backups driven in the real windows on every system; three fixes (1.3.55)

- **GUI drivers** (`tools/gui-drive/`): Windows through its own UI Automation from PowerShell
  (no install), GTK through AT-SPI under Xvfb with its own session bus, macOS through background
  accessibility; a shared generator of private test torrents with their data.
- **Passed** on Windows (VM), Linux (Debian VM) and macOS: the menu, export with and without
  secrets, refusals with Copy Report, Add, a new profile, Replace across a restart (also killed
  midway, and started twice), GTK's two folders, every system importing the other two's zips
  through the folders page to 100 %; the Store build's private folder, the regular exe importing
  the Store copy, Store → uninstall → regular → Replace (data SHA-256 unchanged), and back.
- **Fixed:** a stopped torrent restored at 0 % (it now checks, then stops: `stop_when_ready` in
  resume data and records); the Store app and a regular exe sharing one instance (now keyed by
  the real folder); the Logger after Replace names GTK's data folder too; accessible names for
  GTK's wizard fields; macOS printed the restore message twice.
- **Not covered:** `setup.exe` (no NSIS in the VM), macOS's system file panels (test hooks).

## 2026-12-19_095210_1797670330 — Backups in every window: File > Export/Import (D109, 1.3.54)

- **Menus:** File > Export/Import on Win32, GTK and macOS holds Export Backup..., Import
  Backup..., then the qBittorrent and µTorrent imports; greyed in remote windows.
- **Export:** a dialog with "Include passwords and keys" (off); the engine writes every
  torrent's state first, the settings are saved as at exit, the zip is written on a worker.
- **Import wizard:** source (a zip; the Store copy in a non-Store Windows build; guides for the
  regular version and other computers), the refusal report with Copy Report, the warnings, the
  folders page across systems, then Add its torrents, a new profile or Replace this profile.
  Replace stages, quits, and starts the profile again with `--after-restore`, which waits for
  the old process instead of handing it the start; every start applies a staged Replace right
  after taking the lock. macOS adds through the new `Core::import_backup`.
- **Store build:** Open Profile Folder and About show the package's real folder.
- **Strings:** the 63 new keys in all 34 languages (Claude workers; checked for placeholders,
  line breaks, access keys and their clashes); each language's own word for AI. Three menu help
  texts. What's New gets a Backups page, for the windows only (`Entry::web`: the Web UI and nox
  have no backups).
- **Wiki:** "Backing up and moving Rookparcel" in en, de, es, fr, hu; the files, import and
  install pages updated (the Store version keeps its own settings). A test checks the linked
  pages exist. A fuzz target for torrent records; `cargo fmt` over the backup code.
- **Checked:** core, frontend, macOS and nox tests (2,266) and clippy on macOS; clippy for
  Windows x64; GTK and frontend tests (679) and clippy on the Debian VM under xvfb; the Win32
  tests (242) and clippy on the Windows VM (ARM64, now 12 GB). **Not run:** any GUI by hand,
  the VM end-to-end checks.

## 2026-12-19_091359_1797668039 — Backups, shared part: export, checked import, three restores (D109, 1.3.52-1.3.53)

- **1.3.52 (core):** CRC-32, an in-house zip writer and reader (fixtures from Info-ZIP, `ditto`
  and Python; a fuzz target), a read-only store reader, `library` (torrent records as editable
  `key=value` text, `.torrent` files with v2 layers). `ditto.zip` was rebuilt without extended
  attributes, which macOS stamps with a per-machine provenance id.
- **1.3.53 (frontend `backup/`, no GUI yet):** export (secrets only when asked, list addresses
  without their user names and passwords, remote windows' settings, Web UI themes, RSS,
  statistics); a strict reader whose report names file, line and reason (zips repacked by
  Archive Utility or Explorer read the same); folder mapping across Windows, Linux and macOS;
  add to this list, a new profile, or replace this profile through a staged swap with a journal
  that a crash resumes; the Store copy read in place; the wizard's model and 78 English strings.
- **Decided on the way:** restored torrents follow D36 (pieces checked again, renamed files kept
  in the save folder); the store writes `resume.db` only when it compacts, so "holds a profile"
  checks all three library files; v2 piece layers are not carried by Add (the engine reads only
  `info` from a resume record).
- **Checked:** 1327 core and 631 frontend tests on the Mac, clippy for macOS and Windows.
- **Blocked:** the 34 translations of the new strings. Claude was at 87 % of its week, Codex at
  92 %, and Gemini had no quota and no prepaid credit (HTTP 402). Until then the tables show
  English for them; the language tests list the keys (`awaiting_translation`).

## 2026-12-19_081319_1797664399 — Store-only install: where the profile goes (desk check)

- With no setup copy, the Store build creates `%APPDATA%\Rookparcel` itself. MSIX virtualization
  then puts the whole profile in the package's private store, which unpackaged programs cannot
  see and uninstall deletes. Setup installed later gets a separate, empty library with its own
  lock. D46 Q4's shared folder holds only when setup ran first; earlier tests always seeded the
  folder. The fix is the owner's choice (docs/work/msix.md); this check has not been run on Windows yet.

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
