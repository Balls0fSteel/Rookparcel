# Changelog archive: 1.2.133-1.2.136

Moved verbatim from the root changelog on 2026-12-05_193934_1796495974.

## 2026-12-04_231430_1796422470: 1.2.136, the write cache's box on the Disk Cache page

- **Enable caching of disk writes** (`use_write_cache`, D3) on the Disk Cache page of every
  GUI and the Web UI, in a Disk Write Cache group between the read cache and the disk queue;
  the size stays in the Advanced table (owner: power users experiment there). Two new strings
  (`PrefWriteCache`, `PrefWriteCacheEnable`) in 34 translations, after the read cache's; the
  box's help text; the wiki's Write cache section in five languages.
- Tests: `write_cache_box_on_disk_cache` (Win32), the page lookup in `pref_pages`; frontend,
  nox and Win32 suites. GTK and the Mac take the box from the shared page model; not seen live.

## 2026-12-04_224040_1796420440: 1.2.135, six backlog items fixed

- **Web UI dates in the browser's zone** (owner's choice): the page sends an `rp_tz` cookie;
  `fmt::with_utc_offset` formats each request's and WebSocket's dates in it (a thread's own
  offset); nox sets its own zone as the fallback and follows a daylight saving change.
- **Hosted Web UI:** the host's "Trackers for new downloads" list is no longer sent to the page
  or the qBittorrent API (empty, as the other host-only values).
- **Run Program "added":** a magnet's program waits for its metadata and its Add dialog's OK,
  never runs on Cancel (`RunProgram::on_alert_held`, `AwaitingMetadata::cancel`), in all GUIs
  and nox.
- **Trackers page:** Win32 and GTK refuse a changed text that cannot be stored instead of
  dropping it (a line that is no tracker, more than 200 trackers: new `TrackersErrTooMany`,
  34 translations; a non-https address, an unrunnable Run Program line), as the Mac and the
  Web UI; nox's check refuses more than 200 too.
- **Settings copies:** `.bak` and `.damaged-` copies leave secret keys out (omitted, never
  empty); older copies are cleaned at start (`guard::scrub_copies`). Wiki in five languages.
- **Unmounted save path** (PORTING.md divergence): a file to be made while the save path has
  fallen onto the file system above its mount stops the torrent with an error
  (`disk/save_device.rs`); Unix only; existing files and reads unaffected.
- Three subagents in worktrees, reviewed and merged here. Tests: `a_threads_own_offset`,
  `dates_are_in_the_browsers_zone`, `the_hosts_tracker_list_is_read_by_no_session`,
  `a_magnets_added_program_waits_for_its_metadata` and `..._dialogs_ok`,
  `the_added_program_runs_for_a_magnet_after_its_dialogs_ok_only`,
  `a_changed_text_that_cannot_be_stored_is_refused_with_its_box_off`, `a_backup_keeps_no_secret`
  and three more guard tests, `no_file_is_made_where_the_save_path_was_unmounted` and three
  `save_device` tests. Not run: GTK tests, any live GUI or browser check, a real mount.

## 2026-12-04_203321_1796412801: 1.2.134, the release review's findings fixed

- **Release review** (SECURITY-REVIEW.md "Release 1.2.134"): one Medium, four Low, all fixed.
  A redirect cycle between a web seed and fresh URLs no longer adds seeds without end (a seed a
  redirect lands on takes the deeper depth); request lines carry no `#` fragment; a failed
  restore writes the piece's held blocks before dropping it, so smart ban reads real data;
  hold and read-cache expiries also run on a busy disk thread; `write_cache_size` is capped at
  4 GiB (help text and wiki say so).
- Release notes `docs/releases/1.2.134.md` (1.2.128-1.2.133 unpublished), Flatpak metainfo.
- Tests: `a_redirect_cycle_reaches_the_depth_limit`, `a_fragment_is_not_sent`,
  `a_failed_restore_writes_the_held_blocks_first`; workspace clippy `-D warnings` and tests.

## 2026-12-04_193208_1796409128: 1.2.133, a crash with blocks held blames no peer

- **Review of the hold:** resume data counts held blocks as finished. After a killed process
  those pieces fail their hash, and the peers that sent the rest lost trust (a few such pieces
  ban them). A failed piece with blocks restored from the resume data now blames no peer; smart
  ban still records its blocks and compares them once the piece passes (PORTING divergence).
  The loss itself (up to 64 MiB downloaded again) stays; before 1.2.131 a killed process lost
  nothing, as the system's cache kept the writes.
- Tests: `a_failed_piece_with_restored_blocks_blames_no_peer` (engine, with the blamed control),
  `a_failed_write_out_reports_the_error_and_holds_nothing` (disk: a held piece whose folder is a
  file reports the error at completion and at a stop, and nothing stays counted); workspace
  clippy `-D warnings` and tests, `rookparcel-mac` clippy for x86_64-apple-darwin.
