# Rookparcel for Homebrew and direct Mac downloads

Updated: 2026-12-12_163341_1797089621

## Resume here

The signed local test image is at `target/sign-test/Rookparcel-1.3.21-test.dmg`.
It contains the development build `1.3.21-dev.d8f6ad5`. Keep the published
1.3.21 release intact. No publishing or pushing authorized.

The owner approved this image for Apple notarization. Submitted 2026-12-12
15:18 UTC. After the 15-minute local wait expired, Apple still reported
`In Progress`. Resume with the local App Store Connect credentials and
`xcrun notarytool info <submission-id>`. Do not resubmit.
The SHA-256 before stapling was
`8d9ec0044abb9179b9b80c30c4f27e155882fbae089d88b62890adba26e3f04a`.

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

## Remaining work and acceptance checks

- [ ] Automate the tested local signing steps for a reviewed release revision.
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
  and digest. Check [Homebrew eligibility](https://docs.brew.sh/Acceptable-Casks)
  including notability, run style, audit, install, upgrade and uninstall checks.
  Seek approval before publishing a tap or submitting a Homebrew PR.
- [ ] Evaluate a project tap for rookparcel-nox. PolyForm Noncommercial does
  not meet [homebrew/core licensing requirements](https://docs.brew.sh/Acceptable-Formulae).
  Keep the existing license. The GUI certificate test does not cover nox.
