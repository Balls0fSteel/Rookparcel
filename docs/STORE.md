# Rookparcel for the Microsoft Store (MSIX)

**Start with a local Windows test.** It needs no Partner Center account,
reservation or purchased certificate. The first question is whether a torrent
added in the Store build still appears in the setup build after removing the
MSIX. Test that before reserving the name.

[Decision D46](DECISIONS.md) approves a free x64 Win32 GUI, shared profiles,
an individual publisher, all markets and the 34 listing languages agreed then.
Use the Postal Rook (D60). Keep the standalone nox executable and Windows
service in the existing distribution. As of 1.3.31 (2026-12-14), the
[release job](../.github/workflows/release.yml) builds a ZIP and NSIS setup.
The [executable manifest](../crates/win32/res/rookparcel.exe.manifest) sets
process options. The MSIX manifest, build and Windows tests are still pending.

## What the owner needs to do

1. **Register or check the account.** For a new account, start at
   [storedeveloper.microsoft.com](https://storedeveloper.microsoft.com/).
   Microsoft's [free individual registration](https://learn.microsoft.com/en-us/windows/apps/publish/whats-new-individual-developer)
   uses a Microsoft account, ID and selfie. Complete verification and agreements
   directly with Microsoft. Confirm [policy 10.14](https://learn.microsoft.com/en-us/windows/apps/publish/store-policies)
   fits first. Publishing on behalf of a business, in a professional capacity
   or under a name that implies a business can require a company account.
2. **Reserve Rookparcel when close to submission.** In Partner Center go to
   **Apps & games → New product → MSIX or PWA app**. Enter `Rookparcel`,
   choose **Check availability**, then **Reserve product name** if available.
   [Unused reservations expire after three months](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/reserve-your-apps-name).
   Account status and name availability have not been checked.
3. **Provide the package details.** In **Product management**, open
   [Product identity](https://learn.microsoft.com/en-us/windows/apps/publish/view-app-identity-details).
   Copy the values below exactly into local or protected CI configuration.
   Keep the real values out of Git. No password, ID image, login code, API
   token or private signing key is needed for the build.
4. **Before submission**, approve the public privacy and support URLs, licence
   terms, listing and screenshots. Complete the age rating questionnaire and
   review the permissions and release settings. Use Partner Center in the
   browser for the first submission. Leave automated publishing for later.

| Value to record | Where it goes |
|---|---|
| Reserved product name | App and package display name |
| `Package/Identity/Name` | Manifest identity, even if different from the display name |
| `Package/Identity/Publisher` | Manifest publisher, including the complete `CN=…` value |
| `Package/Properties/PublisherDisplayName` | Publisher text shown to customers |
| Store ID | Help link to the product page, distinct from the package family name |

## First test — one library across both installations

[Windows can redirect newly created AppData files](https://learn.microsoft.com/en-us/windows/msix/desktop/desktop-to-uwp-behind-the-scenes)
to a private location that disappears on uninstall. An existing profile can
appear to work while new files are invisible to setup.

Build a minimal x64 package with a disposable identity. Use the Windows SDK's
[MakeAppx](https://learn.microsoft.com/en-us/windows/msix/package/create-app-package-with-makeappx-tool)
and [SignTool](https://learn.microsoft.com/en-us/windows/msix/package/sign-msix-package-guide).
The test certificate subject must match the test manifest publisher. Trust
only the public certificate on disposable Windows 10 and 11 test machines.
Run Rookparcel as a standard user with synthetic data.

| Test on each OS | Passing result |
|---|---|
| Install setup first, then MSIX. Repeat in reverse on a clean machine. | Each build can reopen profiles created by the other. The default uses `%APPDATA%\Rookparcel`. The named profile uses `profiles\work` below it. |
| In each build change settings, add a torrent, download part of it, quit and resume in the other. | Settings, progress, save path and metadata agree both ways. Inspect `rookparcel.ini`, `resume.db`, `metadata.pack` and temporary file replacements from outside the package. |
| Launch the other build while the same profile is open. | It forwards the request or refuses to open. Only one process writes to the profile. Check [the profile lock](../crates/core/src/util/lockfile.rs). |
| Upgrade to a higher MSIX version, then uninstall it with setup still installed. | Setup opens both profiles, including torrents created by MSIX. Verify downloaded file hashes. Repeat removal with MSIX as the only installation, then install setup. |

**If the files diverge, stop the release.** Windows 11 can exclude just
`$(KnownFolder:RoamingAppData)\Rookparcel` from redirection. Windows 10 from
1903 has a [broader AppData setting](https://learn.microsoft.com/en-us/windows/msix/desktop/flexible-virtualization).
Both require [`unvirtualizedResources`](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/app-capability-declarations).
Microsoft limits its intended uses. Confirm eligibility before relying on
it and repeat the tests on the oldest supported build. If sharing is
infeasible, bring the evidence back to the owner before changing D46 Q4
to migration or separate storage.

## Engineering checklist

- [ ] **Isolate the Store build.** Build `cargo build --release --locked -p rookparcel`
  in its own target directory with `ROOKPARCEL_STORE=1` and
  `ROOKPARCEL_NO_UPDATE_CHECK=1`. Today the first flag only disables the
  downloadable [Jackett helper](../crates/frontend/src/search/helper/mod.rs).
  The [update checker](../crates/frontend/src/update.rs) uses the second.
  Disable [portable mode](../crates/frontend/src/profile.rs) and the
  [setup updater](../crates/win32/src/updater.rs) in this build. The current
  [Help menu](../crates/win32/src/app.rs) hides the update command when checks
  are off. Add a [Store link](https://learn.microsoft.com/en-us/windows/apps/develop/launch/launch-store-app)
  using `ms-windows-store://pdp/?ProductId=<Store ID>` and identify the build
  in About and the title. Leave `update.txt` alone.
- [ ] **Package the GUI.** Create `packaging/msix/AppxManifest.xml` for
  `rookparcel.exe` with `runFullTrust` and the tested Windows desktop minimum.
  Include the [Postal Rook assets](../assets/patina-icons/exports/app/04-postal-rook),
  [licence](../LICENSE.md) and [third-party notices](../THIRD-PARTY-NOTICES.md).
  Use a stable identity and application ID. Derive the [package version](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/app-package-requirements)
  from the workspace, e.g. `1.3.31.0`. Keep the fourth component zero and
  increase the version for each update. Justify any additional capability.
- [ ] **Replace [registry integration](../crates/win32/src/integration.rs).**
  Declare `windows.fileTypeAssociation` for `.torrent`, `windows.protocol` for
  `magnet` and an opt-in [startup task](https://learn.microsoft.com/en-us/uwp/schemas/appxpackage/uapmanifestschema/element-desktop-startuptask).
  Let Windows handle defaults. Skip legacy registry repairs and installer
  switches. Preserve the `--shell` rule in the [argument parser](../crates/win32/src/app.rs).
  A file or URI must never supply options such as `--profile` or `--reset-lock`.
  Test activation from Explorer and a browser with the GUI closed and running.
  Verify named profiles, login minimised, disabling startup through Windows
  and [shortcuts](../crates/win32/src/shortcut.rs) after the install path changes.
- [ ] **Test the release package.** Verify tray, firewall prompt, inbound TCP
  and uTP, UPnP and NAT-PMP, other drives and NAS, remote mode, hosted Web UI
  and Auto Shutdown. Check for zero update, setup and helper downloads.
  Retest normal ZIP and setup behaviour. Run the Windows App Certification Kit
  and the [clean machine, keyboard and screen reader checks](https://learn.microsoft.com/en-us/windows/apps/publish/store-readiness-checklist).
- [ ] **Produce a separate submission artifact.** Rebuild with the real
  product identity. Keep the unsigned x64 `.msix` separate from any locally
  signed test copy. [Partner Center accepts the MSIX](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/upload-app-packages)
  and recommends `.msixupload`, which requires a separate packaging step.
  Microsoft signs the Store release. Record verified steps in [RELEASING.md](RELEASING.md).

## Submission material to prepare

- **Privacy and support.** Publish a public privacy policy URL for Win32.
  Expand the [existing FAQ](../site/faq.html#privacy) to cover the Store build.
  Explain what peers, trackers, DHT, feeds, search providers and remote clients
  receive, retention and protection of local data, uninstall behaviour and
  user controls. Review consent and withdrawal under [policies 10.5.1–2](https://learn.microsoft.com/en-us/windows/apps/publish/store-policies).
  The FAQ currently describes the regular updater. Provide a public support link.
- **Licence and donations.** Put PolyForm Noncommercial 1.0.0 and the required
  notice in the package. Use [Additional license terms](https://learn.microsoft.com/windows/apps/publish/publish-your-app/msix/add-additional-information)
  for the licence text or a public link including the notice. Leaving this
  blank selects Microsoft's standard terms. Review PayPal and GitHub Sponsors
  in both Help and the hosted Web UI against policy 10.8.2 before including them.
- **Listing.** Prepare the description, features, category, free pricing and
  all available markets. The [language table](../crates/frontend/src/lang/mod.rs)
  has English plus 34 translations. Plan for 35 listings including English.
  Check the [Store languages](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/app-package-requirements)
  again when preparing the listings.
  Use `sr-Cyrl` for [Serbian](../crates/frontend/lang/sr.lng) because the Store
  groups `sr` with Latin. Keep both Portuguese and both Chinese variants.
  Capture four current desktop views with `--demo 20` and synthetic data.
  [Microsoft requires at least one PNG](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/screenshots-and-images)
  at 1366 × 768 or larger. Check for private paths and unrelated branding.
- **Certification.** Supply a small lawful test torrent and magnet link,
  with steps to add, pause, reopen, resume and verify the download. Explain
  user-configured sources and the absent helper. Check policies 11.1, 11.8
  and 11.12 for content, sharing and any applicable reporting obligations.
  Include a permission explanation in the [submission](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/create-app-submission?pivots=store-installer-msix).
  Certification remains open.

### Draft justification for `runFullTrust`

> Rookparcel is a native Win32 BitTorrent client. It runs under the signed-in
> user's account to read and write files in folders the user selects, resume
> transfers, connect to peers and keep transfers running in the system tray.
> It does not require administrator privileges or install a Windows service.
