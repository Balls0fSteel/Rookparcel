# First private Snap upload

The owner needs a tested GTK revision of `rookparcel` in the Snap Store
without releasing to a channel. Verify the uploaded revision and its status
with the dashboard or `snapcraft revisions rookparcel`.

- [x] Confirmed the registered name under [My snaps](https://snapcraft.io/snaps).
  The [registration form](https://snapcraft.io/register-snap) allows uploads
  while the name awaits manual review. Its target for review is 30 days.
- [x] Built 1.3.30 for ARM64 with the [native packaging script](../../packaging/snap/build.sh).
  Used the installed `snap pack` tool with a small staging directory so the
  VM needs no system-wide Snapcraft installation. GNOME 46 and Mesa supply
  the launchers and libraries. Checked that no local build paths remain.
- [x] Sideloaded into an Ubuntu 26.04 ARM64 VM under strict confinement with
  core24. Fixed the missing libproxy path and denied GTK session bus name.
  Verified the installed command, desktop file and MIME types, first-run guide
  with the host Downloads folder, named profile, second-instance magnet handoff
  and restart with the synthetic torrent. All 43 GTK tests passed in both
  configurations. GTK Clippy with Snap settings and workspace formatting passed.
- [x] Repeated the GTK startup, magnet and restart tests with the shared
  [1.3.31 nox builder](done/snap-nox.md). GTK's separate login1 `CanSuspend`
  query was denied. SHA-256 of `rookparcel_1.3.31_arm64.snap` is
  `b051c5250d6db588bff6f9b8dcfc0b8b32fd42168698cbb062ef81908c0b0f90`.
- [x] [Native AMD64 checks](done/snap-amd64.md) passed on Ubuntu 24.04.
  Confirmed that GTK disables denied power actions and leaves Quit enabled.
  Local revision changes and rollback preserved the profile.
- [x] **Why the dashboard says "Private" (checked 2026-12-16):** both `rookparcel` and
  `rookparcel-nox` are registered in the Global store with **no revisions**. A name with nothing
  uploaded is shown as private, and its settings page offers no visibility switch until a first
  revision exists ("No published revision yet"). So nothing is wrong with the account; the
  upload below has simply not happened. After an upload, a revision is visible to the public
  only once it is released to a channel and the snap's Settings say Public.
- [ ] Upload the GTK build privately with
  [no channel](../RELEASING.md#snap). The original ARM64 1.3.30 attempt
  stopped at CLI authentication. Browser sign-in is separate. Use the owner's
  short-lived, snap-specific login.
- [ ] Record the Store revision and check for review requests. The session
  [D-Bus slot](https://snapcraft.io/docs/reference/interfaces/dbus-interface/)
  may require a separate declaration review. GTK owns the application name
  to forward files and magnet links to the existing window for each profile.

The [initial investigation](done/distribution-channels.md) covers the other
distribution channels. Public release and account changes are outside this task.
