## 2026-12-11_165619_1797004579: 1.3.17, What's New after an update (D105)

- **Owner's request:** new features should be offered to users, not buried in Preferences; in
  this version for every GUI and the Web UI; in remote mode answered wherever it shows first.
- **Done:** `frontend::whats_new` lists the features worth a look (1.3.16 in-order downloads,
  1.3.15 the disk's pace, 1.3.11 collapsed folders, 1.3.7 detail columns, 1.3.4 status-bar
  limits) with their Preferences fields and an `offer` check (a box already on is not asked).
  After an update the entries newer than `ui.whats_new_seen` (else `check.version`, D70) show
  once in the Setup Guide's window (`Guide::whats_new`; only Finish writes, only what changed):
  Win32, GTK and the Mac when the main window is first on screen (held through tray, minimized
  and locked starts), the Web UI when the page connects (`hello.whats_new`, `GET`/`POST
  /pa/whats-new`, a dialog drawn with the Preferences fields). Help > What's New (the Web UI's
  toolbar and phone menu) shows every entry. Seen is kept in `rookparcel.ini`, nox's
  `webui.json`, the window's own for its hosted Web UI, and the server's for a remote window
  (`Hello::whats_new_seen`, `Command::WhatsNewSeen`; remote protocol 28). First starts,
  `--no-state`, demos and unreadable settings ask nothing. 13 strings and a help text in 34
  languages (a helper agent; unsure spots: hu/tr version line, hr/sr address form); wiki
  "Updating Rookparcel" in five languages; WEBUI.md.
- **Tests:** macOS workspace 2167 (nextest), Linux GTK/frontend/nox 891 (Ubuntu VM, xvfb),
  Win32 226 (Windows ARM64 VM desktop, one thread); clippy macOS, Windows x64, Linux GTK, fuzz.
  New: frontend entry/version/marking/`Core` holding, Win32 dialog, nox upgrade flow and remote
  hello. **Seen on screen:** the Web UI (desktop and phone, headless Chrome: all five pages,
  Finish stored the box and the version, no second showing), GTK (Xvfb, Ubuntu VM), the Mac
  (tart VM). Not seen: the Win32 window by eye (its test builds and drives the real dialog).
- **Changelog:** 1.3.9-1.3.12's entries archived.
