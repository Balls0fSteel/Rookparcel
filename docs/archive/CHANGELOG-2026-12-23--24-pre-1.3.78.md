## 2026-12-24_013231_1798072351 — Release review of 1.3.61–1.3.64, fixes and release notes (1.3.65)

- Five reviewers read everything since 1.3.60. libtorrent has nothing newer than 2.0.16 and 2.1.3.
- Fixed: Standby and Hibernate chosen in nox's own Web UI were announced and never carried out
  (the loop looked for `ResumeDataSaved` in a list it had already emptied).
- Fixed: choosing an action for a complete torrent while it was being checked started the
  countdown after the check, with nothing downloaded. The torrent now has to be seen
  downloading first. One that has not started yet can still be chosen.
- Fixed: nox now tells at the next start that Auto Shutdown ended the last run (D116). A new
  choice made during the countdown closes its window on the Mac, and in GTK after an unlock. On
  Windows the countdown has room for long names and the network tooltip keeps its lines apart.
  The Web UI's arrow keys no longer open the greyed submenu.
- The wiki's menu tables list When This Download Completes in all five languages.
- `tools/nox-e2e/when_done.py` checks all four actions end to end with dry-run power actions.
  1.3.64 fails it and 1.3.65 passes on Debian arm64 (Standby and Hibernate with a stand-in
  `busctl`, as the VM cannot suspend).
- Tests: 2,313 on the Mac, 978 on Debian arm64. 1,197 on Windows ARM64 (Windows app, nox, frontend).
- CI on `main` for 1.3.64 has no macOS result: GitHub had no runner free.

## 2026-12-23_014113_1797986473 — The GTK text audit runs in the Debian VM

- `tools/gui-audit/gtk.sh` uses the VM `debian` through `vm.sh` (`VM_SH`), or any SSH target in
  `LINUX_HOST`; `UBUNTU_IP` and `UTM_VM_SH` are gone with the old Ubuntu VM. A missing VM now
  stops it with a message. Checked with a full German run: the tour finished, no cut-off text.
