## 2026-12-11_192203_1797013323: 1.3.19, the release review's open items settled

- **Menu letters:** the tray menu (with Show or Hide), the File menu and the torrent menu's
  Bandwidth submenu now have a letter per item in every language: 33 translations and English
  ("Set U&pload Limit", which shared U with Add URL) moved one item's letter each where two
  shared one (the File menu's clashes were older). A test checks every language.
- **Downgrade:** "Slow downloads down (disk writes)" ticked before 1.3.15 stays written now that
  it is the default (`settings::KEPT_AT_DEFAULT`), so 1.3.14 and older still read it as on; a
  default never chosen is not written.
- **D103:** a write job waits only for its own drive's pace; held pieces written out to other
  drives on the way no longer hold the disk thread. Kept as a known limit (DISKIO.md): a file
  renamed to an absolute path on another drive is paced as the save path's drive.
- **Mac:** What's New waits for the window's sheets (the translocation notice, the association
  question) and for an open Setup Guide, and comes when they close; the guide and What's New
  share one window by design (each menu item brings the open one forward). The status bar's
  limit menu is checked before it is measured (it opened too high the first time).
- **GTK:** the tray keeps the limit menu it laid out while the app is busy (it fell back to a
  made-up default); Torrent Properties sizes its page for the lowest screen.
- **Win32:** the comment tooltip's width follows the panel's DPI; the wheel over a General tab
  that fits does nothing (it scrolled by one pixel and repainted).
- **Tests:** macOS 2174, Linux 2175 (Ubuntu VM), Windows core/frontend/nox 2162 and Win32 226;
  clippy macOS, Linux, Windows x64. BACKLOG "Release review 1.3.18" removed: nothing left.
