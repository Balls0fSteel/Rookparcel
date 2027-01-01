# Batch torrent additions (1.3.74, D123)

A drop of 52 files gets one review. In the reference case, 48 are ready, one will be held, and three are skipped. The button reads **Add 49** even while viewing only the skipped rows. Unchecking one ready torrent changes it to **Add 48**.

## Behavior

- [x] Open a group immediately for a drop, multi-file picker result or grouped desktop handoff. Collect separate desktop file opens for about 500 ms. Keep single files, links and automated additions on their existing paths.
- [x] Give batch review its own switch under **UI Settings → When Adding Torrents**. A fresh profile shows both dialogs. Older profiles inherit the old single-file choice until saved. Turning off review uses defaults and still checks the group.
- [x] Keep the folder, label and start controls above the list. **More options** contains queue position, sequential order, first and last pieces, and Skip hash check. The last starts off each time and warns that the selected files are assumed complete.
- [x] Double-click or use **Edit** for one torrent. **Review individually** walks the checked rows. Save only changed fields. A custom label follows subsequent changes to the shared folder. **Use batch settings** removes all overrides for that row. Cancel inside the editor stops the walk. Cancel in the outer dialog discards the whole draft.
- [x] Keep checked state independent of filters. Show the selected bytes and held count. Disable already listed torrents, repeated copies, unreadable files and invalid metainfo. If a file disappears or another user adds it before confirmation, report the failures together and continue.
- [x] Recheck the wanted files on confirmation. D93 strong warnings keep the torrent stopped in upload mode even with Start checked. Advisory warnings retain their normal behavior.

## Ownership and compatibility

The three desktop dialogs share `frontend::batch::Batch`. The usual Add editor gets a draft, including file priorities, without creating a folder or submitting a transfer. Local confirmation hands accepted torrents to the normal client scheduler and torrent storage path. The Web UI keeps the same draft rules in the page.

In a remote session use the server path or a recent folder. Local folder pickers stay disabled for remote paths. Protocol 32 requires upgrading both ends together. The server previews each row and checks it again at submission using the same exclusions, save policy, hash reservations and holds as the Web UI. Use the server's Web UI for later review of server holds. See [Web UI and native remote protocol](../../WEBUI.md).

## Verification

- [x] Shared tests cover the 52-file case, zero additions on cancel, changed input, per-field overrides, reset, and preference migration.
- [x] Loopback HTTP and remote tests cover priority edits, restricted paths, a held torrent, invalid metadata and two clients racing for one hash in a 60-file batch with a missing file and a replaced file.
- [x] `tools/gui-drive/web/batch.py` drives muted Chrome with a temporary library. It covers 53 inputs, nested edits, login recovery, phone-width drops, filtering, holds, cancellation and silent additions.
- [x] Native tests cover file grouping, draft editors, filters and preferences. Language table checks cover all 93 languages. Translations have not had native-speaker review.

## Mac walkthrough in 1.3.75

Used native AppKit snapshots and a portable demo profile on macOS 26.6.2. Passed grouped file paths at startup. The 52-input fixture used a duplicate, corrupt metainfo and a missing path as its three skipped rows. Checked the filters, toggle, reset, review sequence and cancellation. The confirmed run showed 49 torrents with one on hold, 48 shared labels and one custom label. Reopening the custom row showed the updated shared folder.

At 580 points the status used to shrink to an ellipsis. At 1,150 points the extra space went to Status while the long filename stayed truncated. Verified both widths after making Name the flexible column. The hash-check warning stayed visible with More options collapsed. A fresh final build accepted 60 distinct torrents in one dialog and held one for review.

## Desktop and browser walkthroughs in 1.3.76

Used isolated profiles and synthetic metainfo. Checked the Skip hash check warning with advanced settings collapsed and with individual settings. The warning follows checked rows only.

- Windows 11, local and connected to a temporary nox mock library. Each 52-input review added 50, with 49 shared labels, one exception and one hold. Widening the dialog from 797 to 1,044 pixels revealed the full long name. The remote editor disabled the local folder picker and omitted disk space.
- GTK on Debian under Xvfb, local and connected to a temporary nox mock library. Each 54-input review added 52 with 51 shared labels and one exception. Verified the narrow custom row, Priority sort arrow at 780 pixels, one server hold across reconnect and a repeat batch with Add disabled.
- Web UI in muted Chrome at desktop, 540-pixel dialog and 390-pixel phone widths. Of 53 inputs, 51 were eligible. Unchecked one and let another login add two. Confirmed 48 successful additions, one held, two readable conflicts and preserved labels. A separate 60-file run against the real loopback engine confirmed 58 shared labels, two from the competing session and one held.
- The remote list now shows server holds after confirmation. The server still owns review and release. Desktop editors omit local disk space for server paths. During remote review, missing or replaced local files retain their own skipped reasons.

Native checks passed on Debian (52 GTK tests) and Windows (26 Add tests, one real-mouse test ignored). Both Windows cancellation checks left the library unchanged.

## Recovery and scale checks in 1.3.77

Used isolated authenticated nox processes on loopback with the real engine and synthetic metainfo. Checked server state separately from what each dialog showed. Native recovery uses a fresh connection and a new review of the same files. The server skips hashes it already accepted. As before, each desktop keeps a local label list, so labels assigned by another client were verified on the server.

- macOS, hidden AppKit at 2× in dark mode. Tamil review of 1,000 inputs produced 997 shared labels, one held custom row and two competing labels. Verified the full Macedonian unreadable-file message with 52 inputs. A relay cut a separate 120-file submission after 32. The alert shrank from 1,542 to 218 points and retry added only 88.
- GTK on Debian, German dark mode at 2× under Xvfb. A second login won one hash in a 54-file review. Stopped the server during the 1,000-file run after 128 commits, restarted and added the remaining 872. Confirmed 1,052 unique paused torrents across the two runs, including two holds.
- Windows 11, German dark mode. A competing login won one hash in a 62-input review. After a TCP interruption in the 1,000-file run the server retained 143 shared labels and one exception. On reconnect the review skipped those 144 and added only 856. Verified 1,000 paused on the server.
- Web UI, German dark mode at 2× and 390, 620 and 1,000 CSS pixels wide. Lost the 17th response after the commit and let another login add two files. Explicit retry reported three duplicates. Verified 999 unique hashes, one hold and one unchecked input absent. In a separate 52-file run, expired login after three accepted rows and confirmed folder, labels, priority and unchecked state after signing back in. Interrupted a 500-input preview, reloaded and found 499 existing hashes and the previously unchecked file.

The native regression in `crates/nox/tests/remote.rs` cuts a loopback connection after the first 16 submissions. Run `tools/gui-drive/web/batch_remote.py` against a fresh debug build of nox with Chrome and Python Playwright. Its optional `--shots` directory receives local screenshots.

Windows scaling checks used 96 → 192 → 96 DPI messages on the native dialog and an offscreen render with doubled typography and checkbox metrics. The large window was rendered in a separate test build. Production keeps the normal font fitting policy. Verified list and button placement, minimum size and checkbox image dimensions. The Mac used 2× AppKit snapshots. These checks simulated display scaling without physical monitor changes. All 26 enabled Windows Add tests and 50 Mac tests passed. The Windows real-mouse check stayed ignored.
