# Snap distribution

## 1.3.78 (2027-01-01)

- [x] Checked all four local builds against the native job hashes. The nox builds passed review. Published revisions 3 (amd64) and 4 (arm64) to latest/stable and verified both versions using the public Store API.
- [ ] GTK revisions 3 (amd64) and 4 (arm64) were recorded but processing stopped behind the previous review. Neither can be released. The name is private. Check the original D-Bus request and grant in the publisher dashboard. Keep the existing review pending. If a replacement upload is necessary after the grant, use 1.3.78, never the older builds. Verify public visibility and both architectures after publication.

## First private Snap upload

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
- [x] **1.3.39 built and tested for upload (2026-12-16):** from the `v1.3.39` tag (the latest
  GitHub release) on two temporary Hetzner Ubuntu 24.04 servers (amd64 `cpx62`, arm64 `cax41`,
  Rust 1.100.1, snapd 2.78; servers and key deleted after). Both architectures: GTK sideloaded
  under strict confinement, desktop entry valid, named profile, second-launch magnet handoff and
  restart passed (`smoke.sh`); nox passed the unprivileged service, loopback Web UI, password
  change, save root, 256 KiB transfer, restart and crash recovery (`nox/smoke.sh`). The only
  AppArmor denials were the known ones: GTK's login1 `Can*` probes and nox's four cgroup reads.
  Files in `dist/` (ignored by Git):

  | File | Bytes | SHA-256 |
  |---|---:|---|
  | `rookparcel_1.3.39_amd64.snap` | 3,919,872 | `ccab4bcffcec7b2a5e498dd4e34d30935917c67656bdfaf606c388553d45cf47` |
  | `rookparcel_1.3.39_arm64.snap` | 3,547,136 | `06a601aabde4d720e1662e3f12fdb5a7195542c34320db66667a4f99906edbcf` |
  | `rookparcel-nox_1.3.39_amd64.snap` | 3,563,520 | `ad0b476e7db6c76cb07f0beaa0d687f70a2418f24cfb47586d63a2855b732050` |
  | `rookparcel-nox_1.3.39_arm64.snap` | 3,203,072 | `9e9c0480df1147dfa83138d54a055de5a773bc74538cb55ea324256205d6f804` |

- [x] **Owner:** made a short-lived upload-only login (`package_access`, `package_push`, no
  release right; expires 2026-12-17 22:59 UTC).
- [x] **Uploaded 2026-12-16 13:05-13:06 UTC, no channel.** `rookparcel-nox` revisions 1 (amd64)
  and 2 (arm64): "ready to release". `rookparcel` revision 1 (amd64): "will need manual review"
  ("human review required due to 'deny-connection' constraint (interface attributes)", the session
  D-Bus slot). `rookparcel` revision 2 (arm64) was created but stopped with "Waiting for previous
  upload(s) to complete their review process"; if it is not reviewed with revision 1, upload it
  again once revision 1 is approved.
- [x] **Can the review be avoided? (2026-12-16) No, not cleanly.** Under strict confinement a
  snap owns a session bus name only through a `dbus` slot, and the Store holds every slot for a
  one-time human grant (a snap declaration). Once granted, later uploads pass automatically.
  Dropping the slot would mean replacing GtkApplication's single instance (second-launch
  handoff, one instance per profile) with our own IPC for the Snap build only, and
  `GNotification` also needs the bus name. Owner's choice: wait for the review.
- [ ] **Owner: post the declaration request** on <https://forum.snapcraft.io>, category
  "store-requests" > "privileged-interfaces" (reviewers usually answer within about a day):

  > **Title:** D-Bus slot declaration request: rookparcel (session bus)
  >
  > - **name:** rookparcel
  > - **description:** Lightweight BitTorrent client with a GTK 4 desktop interface
  > - **snapcraft:** <https://github.com/Balls0fSteel/Rookparcel/blob/main/packaging/snap/snap.yaml.in>
  > - **upstream:** <https://github.com/Balls0fSteel/Rookparcel>
  > - **upstream-relation:** I am the upstream developer
  > - **interfaces:**
  >   - **dbus** (slot `application`), `bus: session`, `name: io.github.balls0fsteel.Rookparcel`
  >     - **request-type:** installation (slot declaration), plus connection/auto-connection
  >       if needed
  >     - **reasoning:** the app is a GtkApplication whose id is its reverse-DNS app id (the
  >       same as its desktop file and Flatpak id). It owns that name on the session bus for
  >       single-instance behaviour: a second launch, such as opening a `.torrent` file or a
  >       `magnet:` link from the browser, is handed to the running window. Each named profile
  >       (`--profile NAME`) runs as `io.github.balls0fsteel.Rookparcel.profile_NAME`. The name
  >       is our own and impersonates no other service. Revision 1 (amd64) is held with
  >       "human review required due to 'deny-connection' constraint (interface attributes)".

- [ ] **After the grant:** revision 1 may pass with it; a revision held before the grant may
  stay held and need "Reject and remove from review queue" on the dashboard and a fresh upload
  (revision 2, arm64, certainly needs re-uploading: `dist/rookparcel_1.3.39_arm64.snap`, checksum
  in the table above). The current upload login expires 2026-12-17 22:59 UTC; make a new one the
  same way if needed.
- [x] **`rookparcel-nox` public (2026-12-16, owner's request):** revisions 1 (amd64) and 2
  (arm64) released to `latest/stable` from the snapcraft.io Releases page, and Settings >
  Visibility set to Public. The Store API lists 1.3.39 on stable for both; `sudo snap install
  rookparcel-nox` works for anyone. <https://snapcraft.io/rookparcel-nox>
- [ ] **`rookparcel` (GTK) public:** after the D-Bus review, release to `latest/stable` and set
  Visibility to Public the same way.
- [ ] Mention `snap install rookparcel-nox` on the website download page, README and the wiki's
  install page (with the service note from [DAEMON.md](../DAEMON.md#headless-snap)); the GTK
  snap once it is public.

The [initial investigation](done/distribution-channels.md) covers the other
distribution channels. Public release and account changes are outside this task.
