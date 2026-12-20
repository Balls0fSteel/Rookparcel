# Changelog

Recent completed changes, issues and decisions. Timestamps: `YYYY-MM-DD_HHMMSS_<unix epoch>`.

Earlier history: [archive index](docs/archive/README.md), including all 148 original entries from 2026-10-15 through 2026-10-23. Open archived entries only for a specific historical question. Current work: [PLAN.md](PLAN.md).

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

## 2026-12-20_170129_1797782489 — Keyboard navigation, menu icons and accessibility (1.3.58)

- Windows exposes General's drawn fields through UI Automation. Tab enters the panel,
  arrows select a field, Ctrl+C copies its value and Ctrl+Shift+C copies the whole panel.
  Windows uses the existing menu artwork and macOS 26 uses SF Symbols. GTK keeps native menus.
- All four schedulers support keyboard editing. Added chart summaries, control names and focus
  indicators. Shared access-key groups now cover menus and dialogs in all 68 languages.
- Windows passed 246 tests, GTK 49 and the combined Mac, frontend and daemon run 951.
  The Web UI passed 78 axe checks. UI Automation and AT-SPI checks covered keyboard navigation.
  [Work notes](docs/work/menus-a11y-languages.md) list outstanding screen reader and visual checks.

## 2026-12-20_164601_1797781561 — Release checks and Docker publication

- The macOS bundle test checks the app's language registry instead of expecting 35 entries.
  CI includes the zip and torrent record targets. Reformatted the shared download code.
- Docker builds a versioned image for the draft. Only a published stable release on main
  that GitHub marks latest can promote that same image. The draft keeps its digest in a
  hidden comment. See [Releasing](docs/RELEASING.md#container-image).
- Six bundle tests and four offline promotion tests passed. Live promotion needs publication.

## 2026-12-20_012440_1797726280 — Languages downloaded when chosen (D111, 1.3.57)

- **Decision (owner, Q5: "Core set plus downloads"):** English and the 34 languages from
  before D110 stay compiled in; the 33 of wave 1, and every later one, are listed with their
  name and the SHA-256 of their table and downloaded when chosen (or when "System default"
  means one). `rookparcel-nox` shrinks from 7.28 MB to 5.95 MB (1.32 MB per binary).
- **How:** `frontend::lang::download::Downloads`, shaped like GeoIP: `lang/<code>.lng` from
  `raw.githubusercontent.com` at the release tag (a test build: its commit, also under
  `ROOKPARCEL_BUILD`), through the session's proxy, not while the transfers are held, 1 MiB at
  most, no redirects; written as `.part` and renamed into `<settings>/lang/` only when its
  texts hash to the binary's. Failures go to the Logger and are retried after an hour, or at
  once with OK in Preferences. A kept table of an older version is used while the new one is
  fetched. The desktop windows show it from the next start; nox switches its Web UI at once.
  `ROOKPARCEL_LANG_FILES` (a folder URL, https or local http) is for hand tests.
- **UI:** the language list shows "<name> (download)" for one not here; four new strings and
  the Language help text, in all 67 tables (Codex, `gpt-6.3-astra` medium). What's New's
  language page is now offered when the system's language is a new one and not chosen yet
  (the first start after the update is still English).
- **Privacy page:** a line on the language download (GitHub sees the address and the language).
- **Tests:** the hash in the binary equals the repository file's (any line endings); a
  tampered table is refused and nothing kept; the real one is kept and loads. The feature
  `all-tables` compiles every table into the GUIs' tests. Mac: 2,286 workspace tests; Windows
  ARM64 VM: all 242 Win32 tests (the fit tests in all 68 languages) and 631 frontend tests;
  Debian VM: 952 GTK, frontend and nox tests. By hand: nox with Hindi chosen fetched `hi.lng`
  from a local server, kept it byte-identical and served the Web UI in Hindi at once. A Sonnet
  review found the dev-build ref (fixed), the same-language retry (fixed) and a test race on the
  tables folder (now per thread in tests).
- **Not yet:** a download from the real tag (needs 1.3.57 tagged); the PaTorrent
  folder-in-use dialog and nox's first start-up lines show English for a downloaded language.

## 2026-12-20_002857_1797722937 — 33 more languages (D110 wave 1, 1.3.56)

- **Tables:** hi, bn, ur (RTL), ta, te, mr, gu, kn, ml, pa, ms, fil, sw, af, es-419, sr-Latn,
  lt, lv, et, sl, mk, sq, bs, be, is, gl, eu, ka, hy, az, kk, uz and nn, each with all 1,302
  strings and 371 help texts: 68 languages. Written by Codex (`gpt-6.3-astra`, medium) from a
  brief per language; reviewed by Claude agents through blind back-translation of a 60-key
  sample; sw, af, fil, ta and az proofread whole and passed a second sample; six weak keys
  compared across all 33 ([work file](docs/work/menus-a11y-languages.md#c2-wave-1-large-speaker-bases-strong-machine-translation-33--done-in-1356)).
  Unreviewed by native speakers. Plural forms not done first (C0): the new tables word counts
  as the old ones do.
- **Detection:** `es_MX` and the other Latin American locales pick es-419, Serbian in Latin
  script (`sr-Latn`, `@latin`, `sr_ME`) sr-Latn, `tl` Filipino, `no`/`nb` Bokmål, `nn`
  Nynorsk; `pa-Arab` (Shahmukhi) stays English.
- **What's New:** a page for the new languages with the Language choice, offered when the
  language shown is a new one (Automatic switched to it).
- **Setup and Store:** NSIS has 20 of the 33 (the setup's 14 texts translated); es-419 gets
  Spanish, 12 get English. The MSIX declares all 68 languages (`az-Latn`, `sr-Cyrl`); the
  listing CSV has 67 descriptions.
- **Tools:** `tools/lang/check_lng.py` checks a table without a build (placeholders, line
  breaks, access keys per menu and page, the tray menu included); [TRANSLATING.md](docs/TRANSLATING.md).
  It shows Options-menu access-key clashes in 24 of the older tables (B1).
- **Fixed in older tables:** Serbian's certificate warning ("someone may be in between") and
  Queued Seed; en.rs's notes for Search Helper's "(all)" and the Postal Rook.
- **Size:** the 33 tables add 1.30 MB to every binary (40 KB each deflated; the 34 older ones
  without help texts are 0.62 MB).
- **Validation:** workspace tests (2,282) and clippy on macOS; Win32's tests on the Windows VM,
  where the per-language fit tests found two Malayalam check boxes too wide (shortened). Not
  checked: GTK under Linux, how each new script looks (C0), the setup build (CI's makensis).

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
