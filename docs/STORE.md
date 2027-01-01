# Rookparcel for the Microsoft Store (MSIX)

**[Rookparcel](https://apps.microsoft.com/detail/9P2XGGT0T8D3) first shipped in the Store
as 1.3.35 for x64.** For updates, upload both [Store candidates](../packaging/msix/README.md#store-candidate)
(x64 and Arm64, D106) to the same submission. See [Windows test results and submission status](work/msix.md).

[Decision D46](DECISIONS.md) covers the free Win32 GUI and individual publisher.
The first submission used one English listing. D109 covers private profiles.
Use the Postal Rook (D60). Keep the standalone nox executable and Windows
service in the existing distribution. The
[release job](../.github/workflows/release.yml) builds a ZIP and NSIS setup.
The [executable manifest](../crates/win32/res/rookparcel.exe.manifest) sets
process options. The separate [package manifest](../packaging/msix/AppxManifest.xml)
and [build script](../packaging/msix/build.ps1) are local to the MSIX workflow.

## Product and update settings

1. **Done.** Account verification and product registration. Update the existing product.
2. **Identity confirmed.** In **Product management**, open
   [Product identity](https://learn.microsoft.com/en-us/windows/apps/publish/view-app-identity-details).
   Use the fields below for a Store candidate. Keep actual identifiers in
   local or protected CI configuration. No password, ID image, login code,
   API token or private signing key is needed for the build.
3. **Before submission**, check the privacy and support URLs, licence terms,
   listing, screenshots, age rating and permissions. Keep the manual publishing
   hold in Partner Center. Certification and publication are separate steps.

| Value to record | Where it goes |
|---|---|
| Reserved product name | App and package display name |
| `Package/Identity/Name` | Manifest identity, even if different from the display name |
| `Package/Identity/Publisher` | Manifest publisher, including the complete `CN=…` value |
| `Package/Properties/PublisherDisplayName` | Publisher text shown to customers |
| Store ID | Help link to the product page, distinct from the package family name |

## Release checks for shared profiles

[Windows can redirect newly created AppData files](https://learn.microsoft.com/en-us/windows/msix/desktop/desktop-to-uwp-behind-the-scenes)
to a private location that disappears on uninstall. An existing profile can
appear to work while new files are invisible to setup.

Build x64 and Arm64 test packages with a disposable identity. Use the Windows SDK's
[MakeAppx](https://learn.microsoft.com/en-us/windows/msix/package/create-app-package-with-makeappx-tool)
and [SignTool](https://learn.microsoft.com/en-us/windows/msix/package/sign-msix-package-guide).
The test certificate subject must match the test manifest publisher. Trust
only the public certificate on a disposable Windows 11 test machine.
Run Rookparcel as a standard user with synthetic data.

| Test on each OS | Passing result |
|---|---|
| Create a profile in setup and install MSIX. | Both builds can reopen the existing profile. The default uses `%APPDATA%\Rookparcel`. The named profile uses `profiles\work` below it. |
| In each build change settings, add a torrent, download part of it, quit and resume in the other. | Settings, progress, save path and metadata agree both ways. Inspect `rookparcel.ini`, `state/resume.log`, `state/resume.db` after compaction, `state/metadata.pack` and temporary file replacements from outside the package. |
| Launch the other build while the same profile is open. | It forwards the request or refuses to open. Only one process writes to the profile. Check [the profile lock](../crates/core/src/util/lockfile.rs). |
| Upgrade to a higher MSIX version, then uninstall it with setup still installed. | Setup opens both shared profiles, including torrents created by MSIX. Verify downloaded file hashes. |

**Store-only profiles (D109).** The shared-profile checks above apply to an
existing folder. When the Store app creates its own folder, Windows may keep
it private. Use File > Export/Import before uninstalling or switching editions.
Copy downloaded data separately. The package keeps Windows virtualization
enabled. An in-place Store update must preserve the library and settings.
Run `upgrade-test.ps1 -PrivateProfile` for this case.

## Engineering checklist

- [x] **Isolated x64 and Arm64 packages.** The script sets `ROOKPARCEL_STORE` and
  `ROOKPARCEL_NO_UPDATE_CHECK`. The Store build bypasses the [setup updater](../crates/win32/src/updater.rs),
  [portable mode](../crates/frontend/src/profile.rs) and [Jackett helper](../crates/win32/src/search_helper.rs).
  Help opens the Store, using the product ID when supplied. ZIP and setup keep
  their existing update channel. The prototype uses a test identity and
  development certificate. The [package version](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/app-package-requirements)
  follows the executable with a zero revision for Store submissions.
- [ ] **Finish desktop validation.** The manifest registers both handlers
  with `--shell` and an opt-in [startup task](https://learn.microsoft.com/en-us/uwp/schemas/appxpackage/uapmanifestschema/element-desktop-startuptask).
  Preferences directs the user to Windows settings. Both registered handlers
  passed targeted Windows 11 shell activation. Verify default app selection
  from Explorer and a browser with the GUI closed and running. Check sign-in,
  disabling startup and named profiles. The version-specific desktop shortcut
  command is hidden in this build. Verify the provisional Windows 10 minimum.
- [ ] **Test the release package.** Verify tray, firewall prompt, inbound TCP
  and uTP, UPnP and NAT-PMP, other drives and NAS, remote mode, hosted Web UI
  and Auto Shutdown. Check for zero update, setup and helper downloads.
  Retest normal ZIP and setup behaviour. Run the Windows App Certification Kit
  and the [clean machine, keyboard and screen reader checks](https://learn.microsoft.com/en-us/windows/apps/publish/store-readiness-checklist).
- [x] **Produce a separate submission artifact.** Verified all five product
  values in the local candidate. Keep both unsigned `.msix` files separate from any locally
  signed test copy. [Partner Center accepts the MSIX](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/upload-app-packages)
  and recommends `.msixupload`, which requires a separate packaging step.
  Microsoft signs the Store release. See [RELEASING.md](RELEASING.md#msix).

## Submission materials and owner review

- **Privacy and support.** Review the [policy](../site/privacy.html) and
  [FAQ](../site/faq.html#privacy) before publishing the site. Confirm a contact
  route for privacy requests. Verify the public page and review consent and
  withdrawal under [policies 10.5.1–2](https://learn.microsoft.com/en-us/windows/apps/publish/store-policies).
- **Licence and donations.** The package includes PolyForm Noncommercial 1.0.0
  with its notice. Include the link in [Additional license terms](https://learn.microsoft.com/windows/apps/publish/publish-your-app/msix/add-additional-information).
  The Store build omits donations from Help and the hosted Web UI. Other
  distributions and the public website retain them.
- **Listing.** Review the [copy, screenshots and certification notes](../packaging/msix/listing/README.md)
  and [92 localized drafts](../packaging/msix/listing/descriptions.csv) (D110).
  Check [supported languages](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/app-package-requirements)
  against Partner Center before importing. Check [resource tag mappings](../.github/scripts/test_windows_languages.py)
  and install the signed test package. MakeAppx accepts some codes that Windows rejects at registration.
  [Screenshot requirements](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/screenshots-and-images)
  apply to every listing.
- **Certification.** Supply a small lawful test torrent and magnet link,
  with steps to add, pause, reopen, resume and verify the download. Explain
  user-configured sources and the absent helper. Check policies 11.1, 11.8
  and 11.12 for content, sharing and any applicable reporting obligations.
  Include a permission explanation in the [submission](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/create-app-submission?pivots=store-installer-msix).

### Draft justification for `runFullTrust`

> Rookparcel is a native Win32 BitTorrent client. It runs under the signed-in
> user's account to read and write files in folders the user selects, resume
> transfers, connect to peers and keep transfers running in the system tray.
> It does not require administrator privileges or install a Windows service.
