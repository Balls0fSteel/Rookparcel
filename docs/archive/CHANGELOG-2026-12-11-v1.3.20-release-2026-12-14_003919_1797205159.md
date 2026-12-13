## 2026-12-11_214321_1797021801: release 1.3.20 (1.3.4-1.3.20 since 1.3.3)

- **Release:** 1.3.20 is the release of 1.3.4-1.3.20: disk pacing and in-order downloads
  (D103), FAT32's 4 GB limit (D104), What's New (D105), detail table columns (#24), status-bar
  limits, Done bar colours and the Comment line (#21, D99, D100), Expand / Collapse All (#22,
  D102), the Web UI password from outside the Web UI (D101), movable Web UI dialogs, the Win32
  fixes for #23 and #25, menu letters, and the release review's fixes. Notes in
  `docs/releases/1.3.20.md`; Flatpak metainfo, README and the wiki's version lines (five
  languages) at 1.3.20. Remote protocol 28 (was 26 in 1.3.3). `PEER_ID_PREFIX` stays
  `-RP1016-`: no change of what goes over the wire (the pacing only changes how fast, the
  in-order picking is opt-in and within the rarest-first rules).
- **Changelog:** 1.3.13-1.3.14's entries archived.
