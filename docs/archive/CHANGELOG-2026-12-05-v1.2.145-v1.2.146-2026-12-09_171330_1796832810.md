# Changelog archive: 1.2.145-1.2.146

Moved verbatim from the root `CHANGELOG.md` on 2026-12-09_171330_1796832810.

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
