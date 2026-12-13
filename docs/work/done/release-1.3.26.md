# Rookparcel 1.3.26

Ship [1.3.22 through 1.3.26](../../releases/1.3.26.md) on the stable channel.
The separate long-running test stays on its original build.

- [x] Match Cargo, the Windows manifest, Flatpak metadata and release notes.
  Remote protocol 28 and peer ID prefix `-RP1016-` stay unchanged.
- [x] Check [CI](https://github.com/Balls0fSteel/Rookparcel/actions/runs/49132759268),
  [FreeBSD](https://github.com/Balls0fSteel/Rookparcel/actions/runs/49132759267)
  and [all 32 fuzz targets](https://github.com/Balls0fSteel/Rookparcel/actions/runs/49132759422).
  One runner received HTTP 403 from a package feed before starting its test.
  That job passed on retry. Tag `v1.3.26` points to `7bd45264`.
- [x] Verify the [draft build](https://github.com/Balls0fSteel/Rookparcel/actions/runs/49134596735).
  All 15 jobs passed. The notes matched. All 15 downloads matched both the
  checksum list and the asset metadata. Checked archive contents and zip integrity.
- [x] Verify the disk image, the universal app's ad-hoc signature, minimum macOS 26,
  launch guide and both native version strings. In a headless Mac VM the packaged
  executable passed the [5,000-file test](../../../tools/mac-vm/add-tree.sh)
  with both folder states and with a missing drive.
- [x] Inspect the Mac and both AppImage startup pictures. On Ubuntu ARM64 the
  tarball, AppImages and extracted Flatpak executable reported 1.3.26. All three
  GTK builds rendered the Setup Guide under Xvfb. No local Flatpak runtime.
- [x] Check the Windows installer on the hosted runner, including update and
  uninstall. The local Windows VM did not respond for the additional portable
  zip and 1.3.21 upgrade checks. A second boot in disposable mode also failed to
  bring up the guest agent. All three guests were stopped after testing.
- [x] Confirm that the public container tags `1.3.26` and `latest` have the same
  amd64 and arm64 manifests. Both images started on their native runners. Without
  local Docker, tested the extracted arm64 daemon and entrypoint on Ubuntu.
  Both temporary and explicit passwords worked for Web UI login. SIGTERM stopped it cleanly.
- [x] Publish [1.3.26](https://github.com/Balls0fSteel/Rookparcel/releases/tag/v1.3.26)
  as Latest and update 20 wiki pages in five languages. The strict site build
  and 44 tests passed. Checked [Pages](https://github.com/Balls0fSteel/Rookparcel/actions/runs/49136563155),
  the home page, Atom feed, all download links, published checksums and updater.
