# Rookparcel for Homebrew and direct Mac downloads

Updated: 2026-12-30_120449_1798628689

## Blocked by Apple after three rejections

The owner reopened this on 2026-12-30. All three submissions returned code 7000:
the team is not yet configured for notarization. No Homebrew package was
published. Rebuilding or re-signing cannot fix this. Retry only after
Developer Programs Support says the team is enabled.

| Submitted (UTC) | Result |
|---|---|
| 2026-12-30 11:04 | Rejected, 7000 (1.3.67) |
| 2026-12-13 15:35 | Rejected, 7000 |
| 2026-12-12 15:18 | Rejected, 7000 |

No log listed artifact issues. The December 12 and 13 logs matched the submitted SHA-256
`8d9ec0044abb9179b9b80c30c4f27e155882fbae089d88b62890adba26e3f04a`.

### The 1.3.67 submission

Built from tag `v1.3.67`, SHA-256
`77ff880302e07f79c47ec15c837d22172b3a0b9db0bc3dfe9cd791ab7b6661b3`, kept as
`target/sign-test/Rookparcel-1.3.67-signed-test.dmg`. `packaging/macos/notarize.sh`
signs (`sign`), then submits, staples and checks (`submit`); its steps after
acceptance have not run yet. Do not publish this image: a local build has the
builder's home paths in the binary. Build a public one with `--remap-path-prefix`
or sign the release workflow's app.

The app now carries the `com.apple.security.automation.apple-events` entitlement.
Without it the hardened runtime blocks the Apple events Auto Shutdown sends.
Before a release, try a real sleep from the signed app.

### The 1.3.21 submissions

The test image at `target/sign-test/Rookparcel-1.3.21-test.dmg` (since removed) contained
`1.3.21-dev.d8f6ad5`. Only documentation and site news changed between
`v1.3.21` and this revision. After the build cleanup, the exact image was
recovered from notarytool's temporary files. Its SHA-256, strict signature
and disk image checksum passed again. Keep this test build private and the
published 1.3.21 release intact. A new release needs its own notarization.

Apple directed the team to [Apple Developer Support](https://developer.apple.com/support/) under
**Development and Technical → Other Development or Technical Questions**.

The Developer ID Application certificate matches the original request and key.
Keep signing material outside the repository and confirm a secure backup before release.

## Verified locally

- [x] Checked the certificate inventory through App Store Connect. Initially no
  Developer ID Application identity was available. Issuance returned HTTP 403.
- [x] Generated a fresh RSA key and matching request in a private directory.
- [x] Built both GUI slices from 1.3.21 at d8f6ad51 using the release workflow's
  locked Cargo build with MACOSX_DEPLOYMENT_TARGET=26.0.
- [x] Verified the Apple code signing trust chain locally. Used the workflow's
  native bundle step and a temporary keychain to sign the universal app with
  hardened runtime and secure timestamp, then signed the DMG. Checked removal
  of the temporary keychain and restoration of the search list and default.
- [x] Verified macOS 26.0 minimum on both slices, the read-only image, notices,
  Applications link, absence of the workaround guide, and strict signature
  verification and version output from a copy of the mounted app.

## Release checks only if the owner reopens this and Apple enables notarization

- [ ] Automate the tested local signing steps for a reviewed release revision
  (started: `packaging/macos/notarize.sh`).
  Keep credentials off GitHub runners and out of logs, process arguments,
  artifacts and Git. Preserve keychain settings on failure.
- [ ] Once Apple reports Accepted, staple and validate the ticket.
  Check Gatekeeper on the image and the app copied from it, including offline
  first launch on a clean Mac. Record results without account details.
- [ ] Integrate with the draft release process in docs/RELEASING.md. Require the
  verified final DMG and regenerate SHA256SUMS after stapling. Use a new release,
  leave published 1.3.21 intact. Update release notes, README, site and wiki
  instructions when signed downloads ship. Keep legacy guidance for old builds.
- [ ] Prepare a rookparcel cask for macOS 26+ using the final GitHub release URL
  and digest. Run style, audit, install, upgrade and uninstall checks.
  Prefer a project tap. On 2026-12-13 the repository had 13 stars, two
  watchers and no forks, below [Homebrew's usual thresholds for an owner
  submission](https://docs.brew.sh/Package-Acceptance-Policy#notability).
  Check [cask eligibility](https://docs.brew.sh/Acceptable-Casks) again
  before proposing an official listing. Seek approval before publishing
  a tap or submitting a Homebrew PR.
- [ ] Evaluate a project tap for rookparcel-nox. PolyForm Noncommercial does
  not meet [homebrew/core licensing requirements](https://docs.brew.sh/Acceptable-Formulae).
  Keep the existing license. The GUI certificate test does not cover nox.
