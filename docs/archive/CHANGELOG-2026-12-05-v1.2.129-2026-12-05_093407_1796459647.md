# Changelog archive: 1.2.129

Moved verbatim from the root changelog on 2026-12-05_093407_1796459647.

## 2026-12-04_174906_1796402946: 1.2.129, one `&mut` dialog state at a time

- **Audit** (after the 1.2.127 review's Add Torrent finding): ten dialogs held a `&mut State`
  from `DWLP_USER` while a call re-entered their procedure and derived another (a message box's
  or menu's loop, `SetWindowPos`, `SetFocus`, a control's notification). Some nested calls
  changed state the outer code then read (Closing's list under its question, Search and RSS
  refreshing under boxes); Search Results' `DestroyWindow` freed its state under a live
  reference. The main window was already guarded (`with_app`).
- **Fix:** `dialogs::with_state` lends a window's state once at a time; a nested call gets
  `None`, and the window is redrawn once the state is free. Every dialog (Add, Preferences,
  Properties, Create, Closing, Setup Guide, Updater, Search Results and Sources, the helper's
  picker, RSS and its feed editor, the schedule grid) goes through it. Work that relied on a
  nested notification is now called directly (Add's and Preferences' filters, the tracker
  status after a reopen, RSS's picked folder); messages turned away under a box are kept and
  done afterwards (Preferences' DPI, screen and adapter messages; Search's fetched results,
  sources and starts; RSS changes); boxes open with the state free where that keeps the window
  live (Closing's question, Create's and Properties' errors). Search Results is closed after
  its state is returned, and freed later if it is destroyed while lent.
- **Left:** Search Results' list is blank where it repaints under an Add dialog opened from a
  result, until Add closes (BACKLOG).
- Win32 212 tests (5 new), clippy `-D warnings`; capture of 34 views, old against new: the same
  but for timing and folder names.
