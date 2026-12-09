# Changelog

Recent completed changes, issues and decisions. Timestamps: `YYYY-MM-DD_HHMMSS_<unix epoch>` (Europe/Budapest).

Earlier history: [archive index](docs/archive/README.md), including all 148 original entries from 2026-10-15 through 2026-10-23. Open archived entries only for a specific historical question. Current work: [PLAN.md](PLAN.md).

## 2026-12-09_094909_1796806149: 1.2.148, the Peers tab's Port column (issue #18, D94)

- **Issue #18** (Nemo-qB): each peer's port now has a column of its own after the IP column,
  on by default, sortable by number (web seeds last). **Show Port Column** in the Peers tab's
  menu and View ▾ turns it off and puts `address:port` back in the IP column (`ui.peers_port`;
  the Web UI keeps `pa.peersPort` per browser). Win32, GTK, the Mac and the Web UI; the two new
  strings machine-translated into the 34 other tables; wiki pages (en, fr, es, de, hu) and
  WEBUI.md updated.
- **Design:** the column is the last of `PEER_COLUMNS` by index (9) and shown second, so the
  kept `ui.peers_sort` needs no migration; turning the column off while sorted by it returns
  the engine's order and drops the kept sort. The Web UI's peer rows carry `a` (address with
  port) as their key.
- **Validation:** Mac: frontend 551, the Mac program 35, nox, clippy; the Mac window and the Web
  UI in a browser looked at with the column on, off and toggled. Linux (Hetzner CX33): workspace
  clippy and all 41 test suites; GTK under Xvfb with a real torrent (sort by port, off, kept
  over a restart). Windows (Hetzner CX33, Server 2025): workspace clippy, the workspace tests,
  Win32 217 in the logged-on desktop session (the lock and F1-tip tests need one; they fail over
  SSH). The Win32 header-click sort test was updated to the new columns.
- The rule for cloud test servers (shared vCPUs unless timing) went into the shared agent
  guidelines.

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

## 2026-12-05_224542_1796507142: 1.2.146, why a torrent was marked: its files in the review and the Files tab (D93)

- **Show the files (N)** in Why Suspicious?: the torrent's files, those the reasons name first
  with ⚠, the torrent's own folder left off, at most 20 and then "…and N more. The Files tab
  lists them all." Win32: the task dialog's expandable part; GTK: the review is now its own
  window with an expander (it was an AlertDialog); the Mac: the alert's accessory view (a
  scrolling text box); the Web UI: a folding list. A torrent held before its file list arrived
  asks the engine for it once.
- **The Files tab marks those files** with ⚠ in Win32, GTK, the Mac and both Web UIs; on Windows,
  GTK and the Web UI the tooltip gives the reasons (the Mac has none). Two strings, machine-
  translated into the 34 tables.
- **Validation:** frontend 551, nox, Win32 216, workspace, GTK and Mac clippy, the real Mac
  (clippy, 35 + 47 tests). Seen: Win32 on the hidden desktop (the Files tab marks; the review
  collapsed, and expanded in a build with the list open by default, since posted input does not
  reach the task dialog's expander), the Web UI in the built-in browser with a real nox (marks,
  tooltips, the review's list). GTK and the Mac not seen running (BACKLOG).

## 2026-12-05_212341_1796502221: 1.2.145, the release of the fake download check (D93)

- **The release review** (docs/SECURITY-REVIEW.md "Release 1.2.145"): nothing critical or high.
  Fixed: the check was quadratic in program files (a crafted 100,000-file torrent took 6 s per
  check in a release build; now 82 ms), a v2-only magnet's mark was lost at restart once its
  metadata brought a v1 hash, course words beside a film's name only warned about a torrent of
  programs, a `.jar` was excused under any `bdmv` folder, Enter twice released a held torrent on
  Windows (the review now defaults to Keep on hold, the question to No; Cancel on GTK, no Return
  on the Mac), and a browser's mark value could outlive the Windows host's own.
- **Release text:** docs/releases/1.2.145.md (carries 1.2.142-1.2.144), the Flatpak metainfo,
  the version lines of the README and the wiki.

## 2026-12-05_203239_1796499159: 1.2.144 (branch `fake-download-check`), the fake download check ready (D93)

- **The owner accepted the trial**; the rules were reworked (D93 addendum, wiki "Torrents that
  look fake"): a film- or episode-named torrent (`BluRay`, `x264`, `WEB-DL`, `1080p`, `S01E02`)
  holding only a program is held, and those words beat software and course words; samples and
  trailers are not the film; disc images are a disc release's video; a scene release with its
  `.sfv` is not "no video", and "no video" needs a name that claims video (a "4K" tool raised it);
  a book's code folders may hold scripts; more program types and disguises; password and
  "download elsewhere" words in many languages. 18 samples as a table test.
- **Restart:** resume data keeps no upload mode, so held and waiting torrents came back without
  it; the tracker restores it (and stops a held one, outside the queue) at their first status.
  Checked on the hidden desktop with the real engine: two held samples stayed held over two
  restarts and Start All, and nothing was written to the download folder.
- **Review fixes:** an add of a torrent already held (the Add window's or not, also before the
  first status after a restart) no longer replaces its hold, and one that names a torrent restored but not shown yet leaves it as it was; Recheck no longer starts a held
  torrent (it got stuck stopped); a magnet's check waits for its status to say whether it is
  private; Skip Flagged Files sets only the flagged files (a Files tab edit made while held
  stands); a status's key is worked out only while a mark read back is still unmatched.
- **The Windows-hosted Web UI's adds** without the dialog are checked in its nox and handed to
  the host; a magnet waiting when the check is turned off is let go; a warning icon for the
  Suspicious category (the set's warning sign, 70 navigation icons).
- **Validation:** frontend 547 (fake_ 43), nox, Win32 216, the settings fixture, workspace and GTK clippy; GTK run on the Xubuntu VM (holds, marks, the review and its choices, Start, a restart, the Add window: all as expected; notes in BACKLOG).

## 2026-12-05_194823_1796496503: 1.2.143 (branch `fake-download-check`), the fake download check everywhere (D93)

- **Every interface now has it** (it was Windows only in 1.2.142): GTK and the Mac hold and mark,
  with the Suspicious category, Why Suspicious?, the Add window's warning and the General tab's
  line. Standalone nox keeps its own tracker (`webui.json`) and holds its adds without a dialog
  (API, RSS, watched folder, search); its Web UI shows the marks, the Suspicious category, Why
  Suspicious? (`GET`/`POST suspicious`), the Add dialog's warning and "Download anyway" on OK.
  A Web UI hosted by the Windows app shows the host's marks from the settings mirror and sends
  choices back as `torrent.<hash>.fake = choose:...`, which the host carries out.
- **Holds stay holds:** a Start from the Web UI, the shim or a remote window is undone on its
  resume alert; Run Program's "added" program waits while the check holds a torrent. A window
  connected to a server does not check (the server does); it shows no marks yet (BACKLOG).
- **Translations:** the 34 strings in the 34 other tables (machine-made; five "Held:
  suspicious" that collided with Paused or Queued fixed by hand). Native review open.
- **Mac specifics:** Why Suspicious? in the menu bar is greyed rather than hidden when it does
  not apply; the review is an NSAlert sheet (no title; Return picks nothing, Escape keeps it on
  hold).
- **Found:** the engine's check creates the files empty even in upload mode (libtorrent does
  the same); a held torrent writes no data, but removing it leaves empty files (BACKLOG).
- Tests: `a_held_magnet_writes_no_data_until_it_is_let_go` (engine swarm),
  `the_fake_download_check_holds_adds_without_the_dialog` (nox), the hosted relay
  (`the_hosts_fake_check_marks_show_and_choices_go_back_to_it`), the host's
  `choose_from_web`, the Mac's menu and command tests; frontend 532, Win32 216, nox, Mac 35
  (on the Mac over SSH), workspace and GTK cross clippy `-D warnings`, the Mac's clippy. The Web
  UI checked live against a mock nox (hold, Why Suspicious?, Start reopening it, General line,
  Add dialog banner). Not run on a desktop: GTK and the Mac GUI.

## 2026-12-05_181736_1796491056: 1.2.142 (branch `fake-download-check`), the fake download check (D93)

- **What:** the owner asked for OrbTorrent's "Fake Download Check" idea without its extension
  system or VirusTotal (D93; credit to Sanjevi Rau in the README and the wiki). Our own rules
  (`frontend::fake_check`, nine, by file names, sizes and the torrent's name) and the tracker that
  holds (`frontend::fake_hold`): strong signs hold a torrent before it downloads or reserves
  anything (magnets wait in upload mode for their file list; a fake `.torrent` is added stopped
  in upload mode), weak signs mark it. The Add New Torrent window only informs and marks.
- **Windows only for the trial:** the Status column, the Suspicious category, Why Suspicious?
  (Skip flagged files, Download anyway, Remove torrent, Keep on hold / clear the warning), Start
  and Start All leave held torrents held, the Add dialog's warning with flagged files unticked and
  "Download anyway" on OK, the General tab's reason, Logger lines, the Preferences box. GTK, the
  Mac and the Web UI only compile with it (BACKLOG "Fake download check").
- **Strings:** English only; the other tables carry the English text until the wording is
  settled after the trial.
- **Fixed after rendering the trial build:** Skip flagged files (and the Add window's unticking)
  is offered only when what is left is most of the torrent by size, so a disguised program with
  only a readme beside it is not "skipped" into a readme download; the Add banner no longer
  names a warning symbol the file list does not have. The checks stay off on a remote session
  (the far nox's adds are not ours to hold).
- Tests: 24 frontend (rules, holds, restarts, Skip flagged files, the Add window's unticking),
  the Win32 Preferences box and the Add window's warning; Windows clippy `-D warnings`, fmt,
  Win32 and workspace tests; GTK type-checked for Linux from Windows; the Mac crate not built.
  Hidden-desktop screenshots of the list, General tab, Why Suspicious? and both Add warnings.

## 2026-12-05_120256_1796468576: 1.2.141, no pre-allocation in upload mode

- **Found while checking the review's fixes:** a magnet waiting for its Add Torrent dialog is in
  upload mode, but its check still pre-allocated its files where it was added; choosing another
  folder in the dialog (a reset save path) left them behind at full size. A storage in upload
  mode reserves nothing now (set at its start and on every change of the flag); the first
  write reserves the file. Wiki (five languages) and release notes say so.
- **Tests:** an engine test drives the stale check and priority answers and the upload mode
  flag; a disk test checks a storage in upload mode makes nothing; Windows fmt, clippy and
  core; core and nox on the Xubuntu VM. Release text now `docs/releases/1.2.141.md` (1.2.138
  to 1.2.140 not published).

## 2026-12-05_114945_1796467785: 1.2.140, the release review's findings

- **Release review** (one reviewer, SECURITY-REVIEW.md "Release 1.2.140"): no critical, high or
  medium finding. Fixed: a move that kept a file found at the new path, or a reset save path,
  left that file in the record of pre-allocated files, so Delete Data after a restart deleted
  another client's `.!ut` (the move now names the files it did not bring); files made by a
  check that a pause overtook were not recorded; `rp-allocated` indices beyond the torrent's
  files are dropped; the GTK remote window leaves the box to the engine. The rest is in BACKLOG
  "Release review 1.2.140".
- **Tests:** a new swarm test for the move (fails without the fix on the VM's ext4), the move
  tests check the reported files; Windows fmt, workspace clippy, clippy of GTK and core for
  Linux; core on Windows; core and nox on the Xubuntu VM.
- **Release texts:** `docs/releases/1.2.140.md` (1.2.138 and 1.2.139 were not published), the
  Flatpak metainfo.

## 2026-12-05_110538_1796465138: 1.2.139, pre-allocation tested on the rest

- **Asked for by the owner** ("set it all up and test"): Btrfs and XFS reserve without writing
  (VM, `btrfs-progs` and `xfsprogs` installed there). SMB against a Windows server (a temporary
  user, share and firewall rule on the Windows VM, all removed): the server's file gets valid
  data length 0 and a write at the end fills 3 GiB, so the skip is right.
- **Hard disk read-back** (the owner's USB mirror, uncached reads of the VM's file layouts):
  XFS 81-85 MB/s fragmented against 157-163 reserved, ext4 145-148 against 157-162 (165 in
  order). The wiki gives the times; DISKIO.md the method.
- **New swarm tests:** a full download with the box on fills its reserved `.!ut` files and ends
  plain and whole; pre-allocated files go with Delete Data after a restart (fails without the
  record). They pass on Windows, ext4, XFS, NTFS (the skip), and the real Mac on APFS, exFAT and
  HFS+; core passes on the VM and the Mac.
- **Seen live:** GTK on the VM (the box, its tooltip, the ini, files reserved on add and on Don't
  Download to Normal, Delete Data after a restart, the NTFS Logger line); the Mac app on the Mac
  VM through the Preferences tour's new D92 steps (enabled, tooltip and help line, ini).
- **Test notes:** Ubuntu 26.04's Rust `dd` refuses `iflag=direct`; VMware serves a guest's disk
  reads from the host cache, so read the disk image unbuffered on the host instead.
