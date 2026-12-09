# Changelog archive: 1.2.144

Moved verbatim from the root `CHANGELOG.md` on 2026-12-09_142358_1796822638.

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
