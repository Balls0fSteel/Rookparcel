# Rookparcel for the Microsoft Store (MSIX)

**1.3.35 has a signed test pair and an unsigned [Store candidate](../packaging/msix/README.md#store-candidate).**
Rookparcel is registered as an MSIX or PWA app in Partner Center and remains
in draft. [Windows test results and outstanding checks](work/msix.md).
No package has been submitted.

[Decision D46](DECISIONS.md) approves a free x64 Win32 GUI, shared profiles,
an individual publisher, all markets and the 34 listing languages agreed then.
Use the Postal Rook (D60). Keep the standalone nox executable and Windows
service in the existing distribution. The
[release job](../.github/workflows/release.yml) builds a ZIP and NSIS setup.
The [executable manifest](../crates/win32/res/rookparcel.exe.manifest) sets
process options. The separate [package manifest](../packaging/msix/AppxManifest.xml)
and [build script](../packaging/msix/build.ps1) are local to the MSIX workflow.

## What the owner needs to do

1. **Done.** Account verification and product registration. Before submission
   recheck the publisher category against [policy 10.14](https://learn.microsoft.com/en-us/windows/apps/publish/store-policies)
   and the [three-month reservation period](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/reserve-your-apps-name).
2. **Identity confirmed.** In **Product management**, open
   [Product identity](https://learn.microsoft.com/en-us/windows/apps/publish/view-app-identity-details).
   Use the fields below for a Store candidate. Keep actual identifiers in
   local or protected CI configuration. No password, ID image, login code,
   API token or private signing key is needed for the build.
3. **Before submission**, approve the public privacy and support URLs, licence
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

## Release checks for shared profiles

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
| In each build change settings, add a torrent, download part of it, quit and resume in the other. | Settings, progress, save path and metadata agree both ways. Inspect `rookparcel.ini`, `state/resume.log`, `state/resume.db` after compaction, `state/metadata.pack` and temporary file replacements from outside the package. |
| Launch the other build while the same profile is open. | It forwards the request or refuses to open. Only one process writes to the profile. Check [the profile lock](../crates/core/src/util/lockfile.rs). |
| Upgrade to a higher MSIX version, then uninstall it with setup still installed. | Setup opens both profiles, including torrents created by MSIX. Verify downloaded file hashes. Repeat removal with MSIX as the only installation, then install setup. |

**Found 2026-12-19 (D109):** a Store copy that creates the folder itself keeps it private (docs/work/msix.md). The owner accepted separate storage, with File > Export/Import as the way between the copies; the opt-out below is not used.

**If the files diverge, stop the release.** Windows 11 can exclude just
`$(KnownFolder:RoamingAppData)\Rookparcel` from redirection. Windows 10 from
1903 has a [broader AppData setting](https://learn.microsoft.com/en-us/windows/msix/desktop/flexible-virtualization).
Both require [`unvirtualizedResources`](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/app-capability-declarations).
Microsoft limits its intended uses. Confirm eligibility before relying on
it and repeat the tests on the oldest supported build. If sharing is
infeasible, bring the evidence back to the owner before changing D46 Q4
to migration or separate storage.

## Engineering checklist

- [x] **Isolated x64 package.** The script sets `ROOKPARCEL_STORE` and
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
  values in the local candidate. Keep the unsigned x64 `.msix` separate from any locally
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
  and [67 localized descriptions](../packaging/msix/listing/descriptions.csv) (D110).
  Check [supported languages](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/app-package-requirements)
  against Partner Center before importing. Serbian uses `sr-Cyrl` and `sr-Latn`,
  Azerbaijani `az-Latn` (the Store's list has no bare `az`).
  [Screenshot requirements](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/screenshots-and-images)
  apply to every listing.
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
