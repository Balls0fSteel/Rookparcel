# Distribution options for Rookparcel 1.3.29

Investigated 2026-12-13. **Start with the GTK Snap.** Prepare Debian and RPM
packages independently of where they will be hosted. Keep the existing
[PolyForm Noncommercial licence](../../../LICENSE.md). The [MSIX plan](../../STORE.md)
has the owner's approval under D46, with shared settings still to prove.

| Channel | First owner action for publication | Work possible before that |
|---|---|---|
| Snap Store | Register `rookparcel` if available | Build and test a local strict snap |
| openSUSE public Build Service | Request a distribution NonFree exception | Build RPMs locally |
| Ubuntu PPA | Ask Canonical to approve the licence for a public PPA | Build and test Debian source and binary packages |
| Microsoft Store | Verify a Partner Center account and reserve Rookparcel | Test a signed development MSIX with a temporary identity |

No accounts or name availability were checked. No requests were sent and no
packages were built or published.

## Snap Store

The [Store accepts proprietary software](https://snapcraft.io/about).
[snapd lists the exact licence](https://github.com/canonical/snapd/blob/master/spdx/licenses.go)
as `PolyForm-Noncommercial-1.0.0`. Use it in the metadata and explain the
noncommercial restriction in the listing. The publisher must have the rights
to let Canonical test and distribute the snap under the
[Store terms, sections 4–6](https://canonical.com/legal/terms-and-policies/snap-store-terms).

1. Use Ubuntu One to [register the name](https://snapcraft.io/account/register-snap)
   or run `snapcraft login` and `snapcraft register rookparcel`. The owner
   should control the name. A local build needs no publishing credentials.
2. Add `snap/snapcraft.yaml` for amd64 and arm64. Use `core24`, strict confinement
   and the [GNOME extension](https://forum.snapcraft.io/t/the-gnome-extension/31449).
   Build `rookparcel-gtk` from source as the `rookparcel` command. Adapt the
   [desktop entry](../../../contrib/linux/io.github.balls0fsteel.Rookparcel.desktop)
   to invoke it with `%U` and include the [Postal Rook icons](../../../assets/patina-icons/exports/app/04-postal-rook).
   Defer nox service setup to a separate test of daemon permissions and storage.
3. Use [network](https://snapcraft.io/docs/reference/interfaces/network-interface/)
   and [network-bind](https://snapcraft.io/docs/reference/interfaces/network-bind-interface/)
   for outbound and listening sockets. [Home](https://snapcraft.io/docs/reference/interfaces/home-interface/)
   covers ordinary non-hidden user files. For downloads on mounted drives, declare
   [removable-media](https://snapcraft.io/docs/reference/interfaces/removable-media-interface/)
   and document `sudo snap connect rookparcel:removable-media`. Expect manual connection.
4. [GTK integration](../../../crates/gtk/src/integration.rs) only recognises
   Flatpak as packaged. Let the desktop own associations and test the snap
   launcher for autostart and named profiles. Check magnets and torrents from
   outside the sandbox, tray, notifications, shutdown and completion commands.
   Verify incoming TCP and UDP, DHT and seeding. Confirm that downloads land in
   the intended host folder and that profiles and resume data survive a refresh
   and rollback. [Snap remaps home](https://snapcraft.io/docs/reference/development/environment-variables/),
   so existing hidden XDG settings may need an explicit import.
5. Test a local `snapcraft pack` build on Linux with snapd. After approval to
   publish, [upload](https://snapcraft.io/docs/releasing-your-app/) to
   `candidate`, test a Store install and upgrade on each architecture, then
   promote the tested revisions to `stable`. For automation, store a
   [scoped, expiring credential](https://snapcraft.io/docs/snapcraft-authentication/)
   in protected CI secrets. Limit it to this snap and the channels it needs.

## openSUSE Build Service

The [public host's rules](https://build.opensuse.org/code_of_conduct) point to
the [licence policy and exception procedure](https://en.opensuse.org/Application_Black_List).
The usual requirement is an OSI-approved licence, including for home projects.
The documented exception is distribution inclusion through a NonFree project.
File a distribution bug with the source, licence, required notice and redistribution
terms. Wait for the permitted project and scope before uploading. Approval for
openSUSE would give no assurance about hosting other distributions' builds there.

> **Draft request for openSUSE**
>
> Could you review Rookparcel for inclusion in openSUSE:Factory:NonFree?
> It is a BitTorrent client with a GTK desktop application and a separate daemon.
> The source and licence are public. PolyForm Noncommercial 1.0.0 permits
> redistribution with notices and restricts use to permitted purposes. Can OBS
> build and redistribute the source and binaries under these terms? Which
> project should receive the package if approved?

With an [openSUSE account](https://openbuildservice.org/help/manuals/obs-user-guide/art-obs-bg),
use the web UI or `osc` for the authorised project. Prepare a spec, `.changes`,
versioned sources, vendored crates and build requirements. Start with Tumbleweed
and check the GTK and Rust versions before adding other targets. If declined,
publish signed RPMs or a signed repository independently.

## Ubuntu PPA

Canonical's [PPA terms](https://canonical.com/legal/launchpad-terms-of-service)
exclude noncommercial-only software from the Ubuntu main/restricted eligibility
route. The listed Creative Commons exceptions do not cover PolyForm.
[Launchpad policy](https://ubuntu.com/docs/launchpad/user/reference/launchpad-and-community/legal/launchpad-policies/)
allows case-by-case approval. [Contact the Launchpad team](https://ubuntu.com/docs/launchpad/help/)
before uploading. The terms also name the Launchpad users mailing list.

> **Draft request for Canonical**
>
> Would Canonical approve a public Ubuntu PPA for Rookparcel under PolyForm
> Noncommercial 1.0.0? The proposed uploads are Debian source packages for a
> GTK BitTorrent client and its daemon, including the locked Rust dependencies.
> The attached source and licence links include the required copyright notice.
> Please confirm whether Launchpad may build and publish these packages and
> whether any additional permission is needed.

Include the public repository URL and a link to `LICENSE.md` at the intended
release tag with each request.

- **Owner.** After approval, [activate a PPA](https://ubuntu.com/docs/launchpad/user/how-to/packaging/create-ppa/)
  on a Launchpad user or team, accept its terms, register the uploader's public
  OpenPGP key and choose a public packaging name and email. Supply the PPA
  address (e.g. `ppa:<owner>/rookparcel`) and target series. Enable
  [arm64 explicitly](https://ubuntu.com/docs/launchpad/user/reference/packaging/ppas/ppa/)
  alongside amd64. Keep the private key local.
- **Packaging.** Start with [Ubuntu 24.04 LTS and 26.04 LTS](https://wiki.ubuntu.com/Releases). Create `debian/`
  with control, rules, changelog, copyright, source format and per-binary install
  files. Test in clean build environments. Use distinct versions per Ubuntu
  series, e.g. `1.3.29-1~ppa1~24.04.1` for Noble. [Sign and upload the source](https://ubuntu.com/docs/launchpad/user/how-to/packaging/build-deb-packages-in-launchpad/)
  with `debsign` and `dput`. Launchpad builds the binaries and signs the archive.
  If declined, the same packages can go on Releases or into a separately hosted
  signed APT repository.

## Build evidence

- [x] Reviewed [release jobs](../../../.github/workflows/release.yml), Linux
  assets and the Windows Store build flag. Linux already builds GTK and nox on
  Ubuntu 24.04 for both architectures. Use Rust/Cargo 1.85 or newer, GTK 4.12+
  and OpenSSL 3. Noble has [versioned Rust and Cargo packages](https://packages.ubuntu.com/en/noble-updates/rustc-1.85).
- [x] Ran Cargo 1.85 `vendor --locked --offline` using the local cache.
  With the generated source replacement in an otherwise empty Cargo home,
  `metadata --frozen --filter-platform` resolved the workspace for both
  `x86_64-unknown-linux-gnu` and `aarch64-unknown-linux-gnu` from the 77 vendored
  crates. This checks dependency resolution only. Generate the vendor archive
  from each release lockfile and test an offline build on each distribution.
- [x] Identified packaging changes. Set `ROOKPARCEL_NO_UPDATE_CHECK=1` at build
  time for managed updates. This also disables the downloadable Jackett helper.
  Include `LICENSE.md` with its required notice and `THIRD-PARTY-NOTICES.md`.
  For Debian and RPM, split `rookparcel-gtk` and `rookparcel-nox`. Adapt the
  [systemd units](../../../contrib/systemd) to the packaged executable path
  (`/usr/bin`), and test service startup as an unprivileged user.
