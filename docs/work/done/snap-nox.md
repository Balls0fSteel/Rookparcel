# Headless Snap, 1.3.31

Build a separate, strictly confined `rookparcel-nox` snap and test the installed
CLI and optional service on Ubuntu. Keep the artifacts local.

- [x] Share the [native builder](../../../packaging/snap/build.sh) with GTK. Keep
  GNOME, Mesa, desktop launchers and desktop permissions out of the headless snap.
- [x] Leave the [service](../../DAEMON.md#headless-snap) disabled on install.
  Drop privileges using [Snap's system account](https://snapcraft.io/docs/explanation/snap-development/system-usernames/)
  before starting the engine. Bind the Web UI to loopback. Keep the library and
  downloads in separate private directories under `SNAP_COMMON` so paths stay
  valid across revisions. Limit home and optional mounted-drive access to the CLI.
- [x] Test on Ubuntu 26.04 ARM64 with core24. The [smoke test](../../../packaging/snap/nox/smoke.sh)
  creates a private torrent, seeds it from the CLI and checks all 256 KiB downloaded
  by the service. It checks denied anonymous access, a password change, the save
  boundary, normal restart and recovery after killing the service process.
- [x] Snap builds skip two denied sysfs hardware attributes. Disk type can be
  unknown. Disk keys, manual overrides and write pacing are unchanged. The repeat
  run logged no further AppArmor denials for nox.
- [x] The service stayed enabled and the login, torrent and bytes survived a
  local upgrade to `1.3.31-dev.refresh` and a revert to `1.3.31`. The smoke
  test refused a nonempty library. Checked both licence files and the binary.

The tested `rookparcel-nox_1.3.31_arm64.snap` is 3,198,976 bytes. SHA-256
`166d597f3ac4dc53f2f9792190b29d8f5913989f3fe3e2c6a9f368b4ab0a8fa6`.
All 260 enabled nox tests passed. The external Torznab test stayed ignored.
All 11 enabled drive tests passed both with and without Snap settings. Clippy,
formatting, ShellCheck and AMD64 Linux `cargo check` passed. Native AMD64
packaging and testing need an AMD64 Ubuntu runner. No Store upload.
