# Changelog archive: 2026-11-30, 1.2.85 to 1.2.88

Moved verbatim from the root changelog on 2026-12-01_155624_1796136984. Links keep their repository-root context.

## 2026-11-30_203820_1796067500: the Win32 Statistics test flake (test only)

- **The owner asked** to fix the flake logged with 1.2.87: `the_drop_down_picks_a_source_and_enter_searches_and_adds` once found the Statistics window without the posted peer count. **Cause:** `on_alerts` (`properties::take_alerts`) appends the session's popped alerts behind the ones posted to `a.alerts`; the mock session answers the window's `PostSessionStats` timer with its own `SessionStats`, which, landing in the same batch, replaced the test's figures. **Fix:** the test posts its figures again (up to 20 times) until `a.stats` holds them, then checks the window. No program change, no version bump.
- **Checked:** the test 20 of 20 alone; the full `cargo test -p rookparcel` three times (187 passed, 2 ignored each); clippy.

## 2026-11-30_185735_1796061455: 1.2.88, the help of Start and Recheck (D83)

- **The owner asked** for BACKLOG's open item: the help texts did not say that Start continues a check stopped before it finished and Recheck starts over.
- **Changed:** `help_en.rs` texts and source notes of `MenuStart`, `MenuForceStart`, `MenuStartAll`, `ToolStart` (the check continues: `start_torrent` -> `Storage::set_check_point`) and `MenuRecheck` (from the first piece; a stopped torrent is started, as `actions::recheck` does in all three GUIs and the Web UI; such a check starts over: `force_recheck` clears the checkpoint). `en.lng` and `docs/HELP_TEXTS.md` regenerated (`ROOKPARCEL_WRITE_LNG=1`). Help texts have no translations; every language shows the English.
- **Checked:** frontend tests (the help table, en.lng, the deflated help-en.z equal to `help_en.rs`).

## 2026-11-30_171656_1796055416: 1.2.87, no placeholder row behind an add

- **The owner asked** to fix the `forcedDL` 0 % reading seen once after a restart in 1.2.86's run. **Cause:** at nox's start, `--import` adds the other client's torrents again; the engine answers a duplicate with `TorrentAdded` for the existing torrent, and the Web UI (`webui/mod.rs`) makes a row for an id it has not seen from a default `TorrentStatus` (no flags: the shim reads it as forced, at 0 %) until the next `post_torrent_updates`. A new add showed the same for up to a second.
- **Fix (engine):** `post_status_now` posts the torrent's status as a `StateUpdate` right behind each `TorrentAdded` (new and duplicate, `.torrent` and magnet; after `update_running` for a new one), so both arrive in one batch, which the Web UI takes under one lock. The torrent stays marked changed: a first version cleared the flag, and three `network_rule` tests, which drop alerts they do not wait for, never saw the torrent's status again.
- **Checked:** `an_add_posts_the_real_status_with_it` (a stopped torrent's first add and a duplicate add mid-check: the status behind `TorrentAdded` is paused, with the checkpoint's pieces); core 1010 and its integration tests, frontend 474, nox 103, win32 189 (one failure in a full parallel run, `the_drop_down_picks_a_source_and_enter_searches_and_adds` at the Statistics window's text, passed alone three times and in the next full run; in BACKLOG), clippy, fmt. By hand: six restarts of nox with `--import` and a torrent stopped mid-check at 36.48 %, 360 API reads from the first answer, all `pausedDL` 36.48 % (the race had shown once in four before, so the engine test is the proof).

## 2026-11-30_170617_1796054777: 1.2.86, the Files tab and piece map of a stopped check (D83)

- **The owner asked** to fix 1.2.85's open item: a torrent stopped mid-check showed its percentage, but the Files tab read 0 % per file and the piece map was empty.
- **Fix (engine only):** `Torrent::shown_have()` (1.2.85, now `pub(crate)`) also feeds `file_progress()` (only `PostFileProgress` uses it) and `PostPieceInfo`'s `have`. Names, moves, finished state, resume data and the seed logic keep `have_bits()`.
- **Checked:** the unit test on a two-file torrent (per-file progress from the good pieces, a failed shared piece left out, the piece map), the engine test with `PostPieceInfo` and `PostFileProgress`; core 1017, frontend, nox and win32 suites, clippy, fmt. By hand with nox (6 GB, five files, stopped at 36.83 %): the Web UI's Files tab 100 % / 84.1 % / 0 / 0 / 0 and Pieces tab "6145 pieces, 2263 done"; `torrents/files` and `pieceStates` agree; the same after restarts. Once, right after a restart, the API read the torrent `forcedDL` at 0.0 % for one poll (files and pieces right); 90 polls in three more restarts read `pausedDL` 36.86 %. Likely nox's start-up placeholder row, older than this; in BACKLOG.

## 2026-11-30_165155_1796053915: 1.2.85, a stopped check keeps its percentage (D83)

- **The owner asked** to fix 1.2.84's open item: a torrent stopped mid-check read "Stopped 0.0 %" in every front end, though its next check continued from, say, 38 %; a queued check read 0 % too, and `CheckStarted` set 0 before the disk's first report.
- **Fix (engine only):** `Torrent::status` counts `shown_have()`: the pieces had, or for a stopped torrent that knows only an unfinished check, the checkpoint's good pieces (progress, Done bytes, piece count; `done_of`/`wanted_of` split out of `total_done`/`wanted`). `checked_pieces_done()` gives a queued check its checkpoint's hashed count, and `CheckStarted` starts there. `is_finished`, `bytes_left`, resume data (`pieces` stays empty), the Files tab and the piece map are unchanged: nothing is had before the check confirms it.
- **Checked:** a unit test (shown figures, nothing had, another shape shows 0), the engine test extended (stopped status, queued progress); core 1017, frontend, nox and win32 suites, clippy, fmt. By hand on Windows with nox (6 GB imported, capped at 40 MB/s): stopped at 36.45 %, the API and the Web UI (built-in browser) showed "36.4 % Stopped" with 2.35 GB done; Start went on from 36.45 % with no 0 between; stopped at 54.61 % and nox restarted (clean shutdown), it still read 54.61 %.
