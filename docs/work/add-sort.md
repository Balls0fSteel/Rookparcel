# Add New Torrent file sorting (#46)

The Windows report shows Name, Size and Priority in the Add dialog. All three native
dialogs and the Web UI built the headers without connecting them to a sort.

- [x] Reproduce the report with a Windows list notification.
- [x] Share the Files tab's comparison rules across the native dialogs. Sort siblings,
  keep selection, check marks, priorities and folder state, and restore torrent order.
- [x] Check the same behavior in the Web UI, including keyboard use.
- [ ] Run platform suites, review the candidate and check upstream before tagging.
- [ ] Test the draft packages, publish, and verify downloads, updates, wiki and images.

The order belongs to the open dialog. No preference, protocol or peer ID change.

## Checks before publication

- The Windows 1.3.65 dialog kept `part10` first on a Name click on both architectures.
  The fixed test on both platforms also checks arrows, the Shift anchor, multi-selection, keyboard
  toggling after rows move, and the priorities returned by OK.
- Debian ARM64 and macOS each passed three doctests in addition to the workspace suites.
  Xvfb exercised the native GTK column sorter on ARM64 and on x86_64 under QEMU.
  The Mac outline test sorted 5,000 files in an initially expanded and a collapsed folder.
- Browser checks covered English and Arabic, keyboard sorting, filtering, closed folders
  and priority changes. A mobile check verified the submitted file indices.
- The upstream check found libtorrent 2.0.16 and 2.1.3, both already reviewed.
  The 1.2 line ships only the older Mac app. This display change introduces no parser,
  update or security fix for that line.

## Flatpak recovery

- [1.3.66 CI](https://github.com/Balls0fSteel/Rookparcel/actions/runs/52612299612),
  FreeBSD and fuzz passed all 43 jobs. [Release](https://github.com/Balls0fSteel/Rookparcel/actions/runs/52615010437)
  stopped before the draft. The ARM64 runner received HTTP 429 downloading the optional
  generator. The checked-in list lacked nine crates used by the Mac workspace member.
- Keep the 1.3.66 tag in place. Check and generate the list from Cargo.lock offline.
  Release 1.3.67 with the same application code and the packaging fix.
- Windows x64 passed 1,200 tests in the desktop session after a non-interactive run
  could not create some dialogs. Windows ARM64 passed 2,584 tests. A known intermittent
  DHT assertion passed 100 additional runs. Both platforms passed three doctests.
- The previous Windows ARM64 portable release ignored clicks on the actual headers.
  The Linux GTK app passed all nine sort states with real clicks on a virtual display.
