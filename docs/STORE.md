# Microsoft Store release (D46)

**The owner approved D46 on 2026-11-04. Packaging is still pending.**
Checked against 1.3.29 on 2026-12-13. The [Windows release job](../.github/workflows/release.yml) builds
a ZIP and an NSIS installer. The existing [Win32 manifest](../crates/win32/res/rookparcel.exe.manifest)
sets process options. There is no MSIX package manifest, packaging job or
Store installation test.

[Decision D46](DECISIONS.md) settled the owner's questions on
2026-11-04_224953_1793828993. Q1–Q3 specify a free MSIX under an individual
account. Q4 requires the same `%APPDATA%\Rookparcel` as the setup build.
Q5 covers all markets and all 34 listing languages agreed then. Q6 now uses
the Postal Rook (D60 superseded D57). Ship the Win32 GUI only. Keep nox and
its service in the existing distribution.

## First test — can both installations use the same library?

The main risk is losing access to new torrents when switching installations.
[Windows can redirect newly created AppData files](https://learn.microsoft.com/en-us/windows/msix/desktop/desktop-to-uwp-behind-the-scenes)
in a virtualized package even when existing files can be modified. Reading an
old profile successfully proves only one direction.

1. Make a development MSIX with a test identity and a local test certificate.
   In disposable Windows 10 and 11 environments, try both install orders
   with synthetic data. In each build create and edit a default and a named
   profile, add torrents, stop and resume, and reopen in the other build.
2. Check the actual settings, resume database and metadata files from outside
   the package, including replacements and new files. Confirm that launching
   the other build cannot open a second writer. Test upgrade and removal of
   the package with the setup copy still installed. Verify that settings,
   torrents and downloaded files survive.
3. If writes diverge, investigate [folder exclusions on Windows 11 and the
   broader Windows 10 option](https://learn.microsoft.com/en-us/windows/msix/desktop/flexible-virtualization).
   Even a [single directory exclusion](https://learn.microsoft.com/en-us/uwp/schemas/appxpackage/uapmanifestschema/element-virtualization-excludeddirectory)
   requires `unvirtualizedResources`. [Microsoft's capability guidance](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/app-capability-declarations)
   limits its intended uses. Confirm eligibility with Microsoft before relying
   on it. If sharing is infeasible, return to the owner for a choice about
   migration or separate storage. Q4 remains in force.

## Package and application work

- **Separate build.** Today `ROOKPARCEL_STORE` only disables the downloadable
  [Jackett helper](../crates/frontend/src/search/helper/mod.rs). The
  [update checker](../crates/frontend/src/update.rs) has its own switch,
  `ROOKPARCEL_NO_UPDATE_CHECK`. Set both at build time, exclude the
  [setup updater](../crates/win32/src/updater.rs) and disable
  [portable mode](../crates/frontend/src/profile.rs). Point Help > Check for
  Updates to `ms-windows-store://pdp/?productid=<id>` and identify the Store
  build in About and the title. Keep ordinary ZIP and installer behaviour
  covered by tests and leave `update.txt` unchanged.
- **Manifest.** Add `packaging/msix/AppxManifest.xml` for the full-trust x64
  GUI with `runFullTrust`, [Postal Rook artwork](../assets/patina-icons/exports/app/04-postal-rook),
  `windows.fileTypeAssociation` for `.torrent`, `windows.protocol` for `magnet`
  and a [startup task](https://learn.microsoft.com/en-us/uwp/api/windows.applicationmodel.startuptask).
  Replace [registry integration](../crates/win32/src/integration.rs) in this
  build with Windows default-app settings and startup task controls. Preserve
  the `--shell` argument boundary for external inputs. Include both licence
  and third-party notices. Check which network capabilities the full-trust
  app actually needs before adding any.
- **Build and verify.** [MakeAppx](https://learn.microsoft.com/en-us/windows/msix/package/create-app-package-with-makeappx-tool)
  creates an `.msix`. [Partner Center accepts it](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/upload-app-packages)
  and recommends an `.msixupload`, which takes a separate packaging step.
  [Microsoft signs Store packages](https://learn.microsoft.com/en-us/windows/msix/package/sign-msix-package-guide).
  No purchased signing certificate is needed for this route. Keep the
  development certificate and the unsigned submission artifact separate.
- **Windows checks.** Test file and magnet activation from other apps, the
  tray, login with `--minimized`, firewall prompt, incoming TCP and uTP,
  UPnP and NAT-PMP, moves to other drives and NAS, remote mode, the hosted
  Web UI and Auto Shutdown. Confirm no download of setup or Jackett.
  Add release instructions to [RELEASING.md](RELEASING.md) once verified.

## Owner and submission

1. Complete [Partner Center registration](https://learn.microsoft.com/en-us/windows/apps/publish/whats-new-individual-developer)
   and identity verification directly with Microsoft. Confirm the individual
   account fits policy 10.14. Reserve Rookparcel. Use the exact
   [product identity values](https://learn.microsoft.com/en-us/windows/apps/publish/store-readiness-checklist)
   for package name, publisher and publisher display name, plus the Store
   product ID for the link. Supply these through local or CI configuration.
2. Prepare a public privacy policy. [Store policies](https://learn.microsoft.com/windows/apps/publish/store-policies)
   require one for Win32 apps. Explain what peers, trackers, DHT, feeds,
   optional search providers and remote clients receive, what stays on disk
   and which choices the user controls. Review the PayPal and GitHub Sponsors
   links against section 10.8.2, including the hosted Web UI.
3. Prepare the [submission](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/create-app-submission?pivots=store-installer-msix)
   with licence terms, capability justifications, IARC answers, support details,
   localised listings and `--demo` screenshots of synthetic torrents. Map the current
   [language list](../crates/frontend/src/lang/mod.rs) to supported Store locales.
   Use only Rookparcel branding. Give reviewers a lawful test download and
   explain user-configured sources and the absent helper. Check sections 11.1,
   11.8 and 11.12 for content and sharing. Certification is still open.
