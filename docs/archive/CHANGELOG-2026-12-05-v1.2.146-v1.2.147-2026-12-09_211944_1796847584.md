# Changelog archive: 1.2.146-1.2.147

Moved verbatim from the root `CHANGELOG.md` on 2026-12-09_211944_1796847584.

## 2026-12-06_103137_1796549497: 1.2.147, the release: a listen port with none set

- **Release text:** docs/releases/1.2.147.md, the Flatpak metainfo, the version lines of the
  README and the wiki; docs/SECURITY-REVIEW.md "Release 1.2.147".

## 2026-12-06_085025_1796543425: 1.2.147: a session with no listen port no longer gives up when both protocols' draws are refused

- **Problem:** CI's Windows test job failed on c20e44cf (5 listen tests) and before on 25 Nov
  (3) and 22 Nov (20 swarm tests): "failed to listen on 127.0.0.1:0 (Tcp)", os error 10013,
  then "giving up on binding listen sockets". The entry below wrongly called the earlier
  failures fixed. The runners reserve blocks of ports for TCP and for UDP. With no port
  configured, UDP refused the port TCP drew, so UDP drew the next, and TCP
  refused each of those: Windows draws ephemeral ports nearly in sequence per protocol, so
  all four tries stayed in the blocks. A user with port 0 and Hyper-V or WinNAT could meet it.
- **Fix (engine):** once TCP refuses a port, the tries draw random ports of the dynamic range
  (49152-65535) for both protocols, with up to 7 tries instead of 4. The failure alert names
  the port refused last, not `:0`, when no port is configured (a configured port is still
  named as configured: the status bar's "port in use" reads it).
- **Tests:** `random_ports_when_both_protocols_keep_drawing_ports_the_other_refuses` holds the
  ports after both protocols' next draws: it fails with the old tries (10048, the session
  gave up) and passes now. The older port-holding test moved to 127.0.0.3 (the new one uses
  127.0.0.4) so the ports it holds cannot refuse other tests' sessions on 127.0.0.1. Gate:
  fmt, workspace clippy, core/frontend/nox tests; the listen tests 5 runs in a row.

## 2026-12-06_082537_1796541937: CI: the web seed `.!ut` test no longer races on macOS

- **Problem:** `a_web_seed_download_with_ut_names` failed CI's macOS job on the 1.2.145 news
  commit and on 1a19fd11 ("the files carried .!ut while downloading"). The test server looked
  for `.!ut` files only as each request came in, and the leech pipelines its requests, so on a
  fast machine all of them could arrive before it had written anything. 1 of 15 runs failed on
  the real Mac.
- **Fix (test only):** from the second request on, until it has seen a `.!ut` file, the server
  waits up to 1 s for one to appear (every file shares a piece with the next, so none can
  finish while a later request is unanswered). Real Mac: 0 of 15 runs of the test and 0 of
  15 of the whole file failed; Windows 5 of 5 passed. The earlier CI failures were
  already fixed (the Add dialog's rescale test on a small screen in b9379bd8, a fmt slip). The
  "cancelled" Pages run at each release is GitHub replacing a waiting run with the site news
  push's run, which deploys the same state.

## 2026-12-05_232113_1796509273: 1.2.146, the release: the files of a suspicious torrent (D93)

- **Release text:** docs/releases/1.2.146.md, the Flatpak metainfo, the version lines of the
  README and the wiki; docs/SECURITY-REVIEW.md "Release 1.2.146" (the review's findings,
  fixed in the entry below).

## 2026-12-05_230629_1796508389: 1.2.146 review: a crafted torrent's names in the file list and the tooltips (D93)

- **Security review** of the file list and the Files tab marks (an independent reviewer, then
  checked here): no injection (plain text in all four GUIs and the Web UI; no TaskDialog links).
  Fixed, as display spoofing by a .torrent's names: a long name lost its end, so `film.mp4` and
  200 spaces then `.exe` read as a film (runs of spaces are one now, and a long name loses its
  middle, never its end, also in the reasons); U+2028/U+2029 (and the rest of the format
  characters) started a line of their own, so a flagged file could show an unmarked line or a
  forged "…and N more" (written out now, `[U+2028]`); a name could start with ⚠ and fake the
  mark (written out in the review and the tooltips; the Files tab's name cell still shows the
  real name). The tooltips show the name as the review does (`fake_hold::file_tip`). The list's
  paths are cut at 72 characters, not 160: on Windows (no scroll bar) 20 long paths made the
  review 832 px tall, its buttons under a laptop screen's edge; now 547 px. The Web UI
  sends each reason text once per refresh (`fake_why`), not per row: 100,000 flagged files no
  longer add their reasons 100,000 times.
- **GTK:** the expanded list was cut to two lines (an open window grows only to its contents'
  minimum, and a wrapped label in a scrolled window measures short): one line per file, cut in
  the middle when long (tooltip whole), at most 260 px, then it scrolls. Seen on the Xubuntu VM
  with a 31-file stress torrent (long names, a direction override, a newline, a ⚠ name): the
  list, the marks, the tooltip, Return (Keep on Hold) and Escape left it held. Also seen with it:
  Windows (hidden desktop), the Mac VM (`tools/mac-vm/fake-files.applescript`: both reviews'
  file boxes, Escape left them held, the Files tab's marks) and the Web UI (one reason text
  for both flagged files, the cut name in the tooltip; the engine had already made the
  newline in a name `_`). Gate: fmt, the fixture, frontend 552, nox, Win32 216, clippy for
  the workspace, GTK and the Mac.
