# Backups: File > Export/Import (D109)

**Goal:** export a profile to an editable zip and import it again strictly. Import validates
everything, aborts with a copyable report on any error, and changes nothing until the user
accepts. It works across Windows, Linux and macOS and between the Store and setup copies.
Approved plan of 2026-12-19_083953_1797665993; the owner's answers are in D109.

**Done when:**
- Every GUI (Win32, GTK, macOS) has File > Export/Import with Export Backup…, Import Backup…,
  and the two existing client imports.
- A zip round-trips: export → import → export gives the same records.
- A refused import names the file, line and problem.
- The three restore modes work.
- A non-Store Windows copy imports straight from the Store copy.
- The Store copy guides the user to export from the regular version.
- The strings are in all 35 languages and the wiki page is in the five wiki languages.
- The end-to-end runs below have passed.

## Zip format, version 1

```
Rookparcel-backup-<profile>-<YYYY-MM-DD>.zip
  rookparcel-backup.ini        the manifest (below)
  README.txt                   what each file is and how to edit it (English)
  settings/rookparcel.ini      the profile's settings without the torrent.<key>.* lines
  settings/rss.dat             RSS feeds and filters (bencode, as on disk)
  settings/remote.ini          remote connections
  settings/remote/<host>_<port>/rookparcel.ini
  settings/ipfilter.dat        the user's own IP filter file, when it is the default one
  settings/webui/themes/*.css  the user's Web UI themes
  settings/search-helper/helper.ini   only with secrets (it holds the helper's API key and password)
  library/stats.dat            Help > Statistics' totals (text, `rookparcel-stats 1`)
  library/usage.dat            the transfer cap's daily history (text, `rookparcel-usage 1`)
  torrents/<key>.torrent       the metainfo: info, piece layers (v2), announce lists, url-list,
                               comment; absent for a magnet that still waits for metadata
  torrents/<key>.ini           the torrent's record (below)
```

`<key>` is the store key: the v1 info-hash in lower-case hex, else the v2 one (`InfoHashes::key_hex`).

**Always left out:**
- Caches: `dht_state.dat`, `geoip.bin`, `trackers-url.txt`, `ipfilter-url.*`, `search-helper/app`
  and `search-helper/data`.
- Machine-only files: `rookparcel.lock`, `background.ini`, `*.tmp`, `*.part`, `*.bak`,
  `.damaged-*`.
- Other profiles' folders (`profiles/`), `nox/` and `icons/`.
- The downloads themselves.

**Secrets** (`prefs::is_secret_key`): the sealed keys, the Web UI password and API key hashes, the
UI lock PIN, plus `helper.ini` and the hosted Web UI's `webui-key.pem`.
- They go into the zip only when Export's "Include passwords and keys" is ticked.
- They are then written unsealed. Import seals them again (DPAPI on Windows).
- Without them the manifest says `secrets=0`; Import tells the user what to type again.

### The manifest: `rookparcel-backup.ini`

`key=value` lines in the `rookparcel.ini` style: `#` comments, a BOM and CRLF are accepted.

| Key | Value |
|---|---|
| `format` | `rookparcel-backup` (required) |
| `version` | `1` (required). A higher version is refused: "made by a newer Rookparcel" |
| `app` | the exporting version, `1.3.52`. A newer app version is a warning |
| `os` | `windows`, `linux`, `macos`, `freebsd`, … (`std::env::consts::OS`) |
| `gui` | `win32`, `gtk`, `mac` |
| `store` | `1` for the Microsoft Store build |
| `profile` | the profile's name, empty for the default |
| `portable` | `1` when the source was portable (its paths may be `./…`) |
| `created` | Unix time |
| `secrets` | `0` or `1` |
| `torrents` | the number of torrent records |
| `sha256.<path>` | each file's SHA-256 at export. Informational only: a mismatch says "edited by hand" |

### The torrent record: `torrents/<key>.ini`

- One `key=value` per line. The value is the rest of the line after the first `=`, verbatim, with
  no escapes (Windows paths stay readable).
- Strings never contain control characters: export replaces them with U+FFFD.
- Blank lines and `#` comments are allowed.
- Keys may come in any order. Unknown keys are errors.
- Repeated keys are allowed only where the table says so.

| Key | Value | From `ResumeData` |
|---|---|---|
| `info_hash` | v1, 40 hex | `info_hashes.v1` |
| `info_hash2` | v2, 64 hex | `info_hashes.v2` (one of the two is required) |
| `name` | text | `name` |
| `save_path` | a path, absolute or portable `./…` | `save_path` (required) |
| `paused`, `auto_managed` | `0`/`1` | as named |
| `sequential`, `super_seeding`, `first_last`, `disable_dht`, `disable_lsd`, `disable_pex`, `extra_trackers_pending`, `private` | `0`/`1` | as named |
| `added`, `completed`, `creation_date` | Unix time | `added_time`, `completed_time`, `creation_date` |
| `uploaded`, `downloaded`, `active_time`, `finished_time`, `seeding_time` | integer | `total_*`, `*_time` |
| `pieces` | `all`, `none`, or hex (MSB first, as on disk) | `pieces` |
| `wanted_pieces` | hex | `wanted_pieces` |
| `unfinished` | `<piece> <hex>`; repeated | `unfinished` |
| `num_pieces`, `piece_length`, `total_size`, `file_size`, `selected_size` | integer | as named, `file_sizes` |
| `file_priority` | comma list of 0-7, one per file | `file_priority` |
| `file` | `<index> <path>`, a renamed file; repeated | `mapped_files` |
| `allocated` | comma list of file indexes | `allocated` |
| `tracker` | `<tier> <url>`; repeated, in order | `trackers` |
| `url_seed`, `http_seed` | URL; repeated | `url_seeds`, `http_seeds` |
| `upload_limit`, `download_limit` | bytes/s, 0 = none | `*_rate_limit` |
| `max_connections`, `max_uploads` | integer, `-1` = none | as named |
| `queue_position` | integer | `queue_position` |
| `comment`, `created_by` | text | as named |
| `pref.<suffix>` | the frontend's `torrent.<key>.<suffix>` value (`label`, `tags`, `paused`, `seed_ratio`, `seed_time`, `goal_done`, `exclude`, `fake`, `awaiting`, …) | `rookparcel.ini` |

- **Left out on purpose:** saved peers (stale), the unfinished check's checkpoint (the check runs
  again), and the info dictionary (it is in the `.torrent`).
- **Cross-checks:**
  - the hashes match the file name;
  - the `.torrent`'s info section hashes to them;
  - `file_priority` has one entry per file;
  - `pieces` and `wanted_pieces` are `ceil(num_pieces / 8)` bytes;
  - `num_pieces` and `piece_length` agree with the metadata;
  - every `file` index exists and its path is relative, sanitized and inside the save folder.

## Import

**Sources:**
- a zip;
- on a non-Store Windows build, the Store copy's private folder
  (`%LOCALAPPDATA%\Packages\*\LocalCache\Roaming\Rookparcel`, found by scanning). It is read
  read-only (`store::read_only`) and refused while its `rookparcel.lock` is held.

**Report:**
- Errors abort: zip structure, the manifest, unreadable files, records, cross-checks, settings that
  `settings::unreadable`, `pref_pages::check` or `network::check_rule` refuse, and a damaged
  `rss.dat`, `stats.dat` or `usage.dat`.
- Warnings need an explicit Continue: unknown settings keys, hand edits (a SHA-256 mismatch),
  missing secrets, paths that need mapping, and a newer app version.
- The report text is plain and copyable for an AI or a forum: each item gives the file, line, the
  line itself and what was expected.

**Path mapping:**
- The distinct roots of the `dir.*` keys (`profile::is_path_key`), the records' `save_path` and
  RSS `save_in` are listed.
- A root from another OS, or one that does not exist here, gets a folder picker.
- `./` paths resolve against the new portable root, or against the folder the user picks.

**Targets:**
1. **Add torrents only:** the records become `TorrentSource::Resume` with the info embedded, like
   the qBittorrent import. Torrents already in the list are skipped, with Logger lines. The
   `pref.*` values become `torrent.<key>.*`. The backup's pieces are trusted (it is our own
   format); the engine's size and mtime check still runs.
2. **Into a new profile:** writes the target OS's layout (`frontend::app::dirs`, Win32 `state\`) and
   a fresh store (`store::write_snapshot`), then starts that profile.
3. **Replace this profile:**
   - stages the new layout in `<settings>/.restore-pending/` with `journal.ini`;
   - Rookparcel exits and starts again with `--after-restore`, which waits for the lock rather than
     forwarding;
   - `backup::apply_pending` runs right after the lock is taken. It moves the current files into
     `before-restore-<YYYY-MM-DD_HHMMSS>/` and the staged ones into place, step by step through the
     journal, so a crash midway resumes;
   - it never touches `profiles/`, `nox/`, `icons/` or `search-helper/app`.

## Checklist

- [x] Core (1.3.52): `crypto/crc32.rs`, `util/zip.rs` (shared `clean_name` with
  `search/helper/archive.rs`), `store::read_only`/`write_new`, `library` (records ⇄ text,
  `.torrent` files, `distrust`, `magnet_params`), the zip fuzz target; the record fuzz target
  `fuzz/fuzz_targets/torrent_record.rs` (1.3.54, built, not run long).
- [x] Frontend `backup/` (1.3.53): `manifest`, `export`, `read` + `report`, `paths`, `restore`
  (add, new profile, `stage`/`apply_pending`/`cancel`), `sources` (Store copy), `wizard`,
  `guide`, 20 tests; `Core::import_backup` and `Core::torrent_keys` (1.3.54).
- [x] Menus (1.3.54): File > Export/Import on Win32, GTK and macOS (Export Backup..., Import
  Backup..., then the two client imports); greyed in remote windows.
- [x] UIs (1.3.54): the export dialog (secrets box, the state saved first, the zip written on a
  worker) and the import wizard on each toolkit: `crates/win32/src/backup.rs`,
  `crates/gtk/src/app/backup.rs`, `crates/cocoa/src/backup/`.
- [x] Startup (1.3.54): `--after-restore` waits for the old process (Win32: its mutex and the
  lock; GTK: the lock, then its bus name; macOS: the lock) and never hands the start over;
  `after_start` runs on every start right after the lock, before the profile is read.
- [x] Store build (1.3.54): Open Profile Folder and About show the package's real folder
  (`backup::real_folder`, `GetCurrentPackageFamilyName`).
- [x] Strings (1.3.54): 63 keys in all 34 languages; three menu help texts.
- [x] Wiki (1.3.54): "Backing up and moving Rookparcel" in en, de, es, fr, hu; "Where Rookparcel
  keeps its files", the import page and Installing (the Store line) updated.
- [x] What's New entry (1.3.54, windows only: `Entry::web`). STORE.md and D46 Q4 updated.
- [x] Tests: zip round trip and outside zips (`zip`, `ditto`, Python); each report class; path
  mapping; `apply_pending` resume; export → import; the menus and `--after-restore` on each
  toolkit. Not yet: a 10k-torrent library.
- [x] Win32 tests on the Windows VM: 242 passed, clippy clean (2026-12-19).
- [x] Driven in the real windows (1.3.55, `tools/gui-drive/`): checks 1-7 (menu, export with
  and without secrets, refusals and Copy Report, Add, new profile, Replace with a kill and a
  double start, cross-OS imports with the folders page) on Windows, Linux and macOS; GTK's two
  folders and the bus-name handover; macOS's direct restart and `--demo`. Windows VM: Store-only
  install (private folder, Open Profile Folder), the regular exe importing the Store copy
  (refused while it runs), Store → export → uninstall → regular → Replace (SHA-256 unchanged),
  and a regular export into the Store build. Every pair of systems imported each other's zip.

## Decisions and findings

- 2026-12-19: export of a running session uses the existing `SessionHandle::save_resume_data`
  and its `Alert::ResumeDataSaved`, then reads the files with `store::read_only`. No new engine
  command is needed: the store's files are consistent once that alert comes, and a journal
  tail torn by a later append is cut off by the reader, as at startup.
- `ResumeData` is `pub(crate)`. The record ⇄ text conversion lives in core (`library`), and the
  frontend adds the `pref.*` lines.
- 2026-12-19 (implementation): restored torrents follow D36 like File > Import's: claimed and
  partial pieces dropped, renamed files cleaned into the save folder. A zip can come from
  anyone; the price is a recheck after an import.
- Export writes absolute paths (the manifest's `portable_root` names a portable folder); left
  out besides the caches: `webui-cert.pem`, `webui-key.pem` (made again) and
  `search-helper/helper.ini` (set up again). Without "Include passwords and keys" the list
  addresses (`trackers.url`, `ipfilter.url`) lose their user names and passwords too.
- The store writes `resume.log` and `metadata.pack`; `resume.db` only at compaction.
- Replace moves the old files to `before-restore-<time>` in each folder: on Windows the
  library's go to `state\before-restore-<time>`. Journal phases: `staged`, `old`, `new`.
- Add carries no v2 piece layers (the engine reads only `info` from a resume record): a v2
  torrent gets them from peers. A new profile and Replace keep them (`library::write`).
- The Windows GUI's lock is in its settings folder, GTK's and macOS's in the library folder
  (`Layout::lock_dir`).
- The Store copy is read without `Prefs::load` (which keeps a copy beside a damaged file), made
  into a backup with secrets (nothing leaves the computer) and checked as a zip is.
- 2026-12-19 (GUIs): Win32 and GTK drive the engine from their own `App`, so their Add calls
  `wizard::add` and their own add path; macOS goes through `Core::import_backup`. Export waits
  for `ResumeDataSaved` (Win32, GTK) or for an engine answer queued after the save (macOS:
  the engine writes the state before it answers the next command), 30 s at most.
- The language of the start after a Replace: GTK and macOS read the restored file; Win32 reads
  the language before `after_start`, so that one start speaks the old profile's.
- Replace is greyed in macOS's `--demo`; the folder mapping is applied to a copy, so Back and
  Next never apply it twice.
- 2026-12-19 (hand checks): a torrent the user had stopped came back at 0 % "Stopped" after any
  restore (its pieces dropped, D36, and a stopped torrent never checks). `distrust` now sets
  libtorrent's `stop_when_ready` instead of `paused` for a stopped torrent that claimed pieces:
  it checks, then stops. The resume format and the text record carry the key. A magnet without
  metadata stays stopped.
- The Store build used the regular build's instance mutex and window class, so a regular exe
  started beside the running Store app handed its start over and quit. Both are now keyed by the
  real folder (`app::instance_dir`).
- After Replace, the Logger names both folders of old files where they differ (GTK).
