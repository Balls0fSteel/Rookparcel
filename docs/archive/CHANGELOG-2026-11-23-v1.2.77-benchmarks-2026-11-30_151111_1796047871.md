# Changelog, 2026-11-23 (1.2.77 and the benchmarks)

Moved verbatim from the root changelog on 2026-11-30_151111_1796047871.

## 2026-11-23_133237_1795437157: charts beside every benchmark table

- `summarize.py --fill` puts a grid of small bar charts beside each table on the benchmarks page (one per column or measure; median from zero, a whisker for the range across runs, the hover title gives both) and range whiskers on the existing charts; `--fill-add` charts the adding-only run of 2026-11-23. Plain HTML and CSS, no script; checked in the preview in dark and light themes and at phone width (no sideways scroll).

## 2026-11-23_131433_1795436073: 1.2.77's adding measured on a Hetzner server

- Published releases 1.2.77, 1.2.76 and 1.2.46 beside qBittorrent, `many` only, three rounds, on a CCX23 (fsn1), 1 h 44 min, about €0.35; the server uploaded and deleted itself (0 servers, 0 keys left). 10,000 torrents added in 1.59 s by 1.2.77, 16.2 s by 1.2.76, 2.33 s by 1.2.46, 2.16 s by qBittorrent; 1,000 in 0.48 / 1.58 / 0.38 / 0.25 s. 1.2.76 was 3x slower than in the 2026-11-22 run: the flush's cost depends on the server's disk. Raw: `docs/benchmarks/2026-11-23-hetzner-ccx23-1.2.77-add.jsonl`; the website shows it.
- `launch-hetzner.ps1 -Scenarios many -Clients rookparcel,qbittorrent` (`BENCH_SCENARIOS`, `BENCH_CLIENTS` in `run.sh`) runs a shorter check.

## 2026-11-23_071655_1795414615: 1.2.77, adding no longer waits for a settings flush per torrent

- **Published** 2026-11-23 (release build green; the draft's 13 digests match `SHA256SUMS`, the zip holds the four files at 1.2.77, its nox adds 10,000 torrents in 2.6 s; RELEASING step 5 by hand not done). The README, the wiki in five languages and the site's news name it.

- **Cause of the 3x slower add (1.2.57-1.2.76):** found by timing the published Windows builds of every release between 1.2.46 and 1.2.69 (1,000 torrents in batches of 100: 1.2.54 0.58 s, 1.2.57 1.59 s). 1.2.57 (D70) flushes every settings write to the disk (`sync_all` in `private_file::write`), and nox's `Shared::save` rewrote `webui.json` after every added torrent although usually nothing in it changed, so each torrent waited for the disk. The earlier note ruling out that `sync_all` was wrong.
- **Fix:** nox's `Shared::save` and the desktop programs' `Prefs::save` (also one save per add) go through the new `private_file::write_if_changed`, which compares with the file on disk (opened without following links; on Unix only a 0600 regular file counts as unchanged) and writes only a different one. D70's crash safety stays as it was. The release review (SECURITY-REVIEW "Release 1.2.77") moved nox off a first in-memory copy of the last text, which left a file deleted or widened by another program alone, and added the no-link open.
- **Measured** on the owner's PC: 10,000 torrents 3.0 s (1.2.46 6.4 s, 1.2.69 28.6 s), 1,000 0.25 s. Tests added for both paths; core, frontend and nox suites and clippy pass. The website says what it was and that 1.2.77 fixes it; the server figures follow once 1.2.77 is published (BACKLOG).

## 2026-11-23_023517_1795397717: the website's benchmarks show six published releases; adding is 3x slower since 1.2.46

- **On the owner's word** ("queue the tests on Hetzner with old versions too ... like an evolution"): `launch-hetzner.ps1 -Published` with the new `fetch.sh` downloads the published Linux releases and checks each against its `SHA256SUMS` (tested from Git Bash for 1.2.76 and 1.0.1; WSL is off and the Xubuntu VM was down). One CCX23 run, 5 h 15 min, about €0.95, self-deleted (0 servers, 0 keys): 1.2.76 against 1.2.69, 1.2.46, 1.2.29, 1.1.40 and 1.0.1; 109 of 110 runs (one rTorrent API timeout). BENCHMARKS.md "Version history, 2026-11-22".
- **Website:** filled from that run; "Since 1.0.1" is back with six columns, the clients are published releases again, and the page says plainly that adding got slower and is being looked into.
- **Found:** adding 10,000 torrents takes 5.3-5.4 s in 1.2.69 and 1.2.76 against 1.8 s up to 1.2.46 (1,000: 0.55 s against 0.17-0.19 s); qBittorrent 2.0 s. Not yet explained; bisecting plan in BACKLOG "Disk and storage".
