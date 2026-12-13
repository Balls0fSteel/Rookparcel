# AMD64 Snap checks for 1.3.31

Build and sideload both [Snaps](../../RELEASING.md#snap) on a fresh x86-64 Ubuntu
24.04 host. Verify strict confinement, the installed binaries, licensing files,
real desktop and daemon behavior, and preservation of data across revisions.
Keep the tested files locally. No upload or release.

- [x] Correct the Git executable modes for all six Snap scripts. A fresh export
  reproduced the missing execute bits. The application and script contents
  are unchanged from 1.3.31.
- [x] Run the GTK and nox test suites with Snap settings. Include the Flatpak
  manifest and the repository's throwaway TLS fixtures in a reduced checkout.
  43 GTK and 260 nox tests passed in nextest. The standalone search helper
  harness passed via Cargo. The live Torznab test stayed ignored. ShellCheck,
  Clippy with warnings denied and formatting passed.
- [x] Test the unprivileged nox service and CLI. Confirmed the opt-in service,
  loopback Web UI, login and password change, save restrictions, a byte-checked
  256 KiB torrent transfer, restart and automatic crash recovery. The login,
  torrent and file also survived a local revision change and revert. The smoke
  test refused to overwrite the resulting library.
- [x] Ubuntu blocked the CLI's optional reads of parent cgroup CPU quotas
  during torrent creation. The confined and unconfined binaries produced
  byte-identical v1, v2 and hybrid torrents from a 2 MiB file with dates omitted.
  No additional permissions requested.
- [x] GTK passed desktop entry validation and second-launch magnet forwarding
  under Xvfb with software rendering. A named profile restored the magnet on
  restart, after a local revision change and after reverting. The running
  window's GActions confirmed that both Quit options remained enabled and
  all six system power actions were disabled when login1 denied the probes.
- [x] Verified both installed x86-64 binaries, their licence files, strict
  confinement and both copied files against their SHA-256 digests. Removed the
  temporary host, public IP, SSH key and local transfer directory.

The second local revision changes only the package title. This exercises snapd's
revision handling with the same application version. A Store refresh and migration
between application versions are separate tests.

| File in `dist/` | Bytes | SHA-256 |
|---|---:|---|
| `rookparcel_1.3.31_amd64.snap` | 3,907,584 | `0159eaf3c2e09b876bd7e0ba2d675a5ec90a4d55f14802c062b61f59681e651a` |
| `rookparcel-nox_1.3.31_amd64.snap` | 3,555,328 | `da348b8c7b67e792525bca1ec50bb7b63dc61d9a7d8ed83eb9d39b57937551cc` |
