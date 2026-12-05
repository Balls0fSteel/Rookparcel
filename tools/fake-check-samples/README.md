# Fake download check samples

`make_samples.py` writes 18 made-up `.torrent` files that show every reason the fake download
check (D93, `crates/frontend/src/fake_check.rs`) gives: 7 held, 7 marked, 4 clean. They are
metadata only: the piece hashes are random and no tracker is listed, so no peer can ever have
their data and nothing downloads. The same seed gives the same files each run.

```powershell
~\.venv-win\Scripts\python.exe tools\fake-check-samples\make_samples.py C:\temp\fake-samples
```

Add them with **Show a window that displays the files inside the torrent** off (Preferences >
UI Settings > When Adding Torrents) to see the holds and marks in the list, or with it on to
see the Add window's warning. A held torrent downloads nothing; a marked one starts, finds
nothing to download and writes no file.

| Sample | Expected |
| --- | --- |
| 01 a film that is a program (`.mp4.exe`) | held (a disguised program; no video) |
| 02 a hidden zero-width character before `.exe` | held |
| 03 a film locked in an archive with a password file | held (a locked archive; a link elsewhere) |
| 04 a codec in a film | held, Skip flagged files offered |
| 05 a program in an album | held, Skip offered |
| 06 a script in a book | held, Skip offered |
| 07 several reasons at once | held with four reasons, Skip offered |
| 08 too small for 1080p | marked |
| 09 a year still to come | marked |
| 10 only WMV video | marked |
| 11 a link to watch elsewhere | marked |
| 12 a film without video | marked |
| 13 the video only in an archive | marked |
| 14 a program in a course | marked |
| 15-18 an ordinary film, software, a film with RARBG's small exe, an album | clean |

A right-to-left override character (`Film\u202E4pm.exe`) is not among them: the engine strips
direction characters from file names when it reads a torrent (`metainfo/sanitize.rs`), so that
trick never reaches the disk or the check.
