# Rookparcel for Homebrew and direct Mac downloads

Updated: 2026-12-13_165852_1797177532

## Stopped after two Apple rejections

The owner asked to stop if the retry returned code 7000. Both submissions
did. Apple reported that the team is not yet configured for notarization.
No Homebrew package was published. Do not retry unless the owner reopens this.

| Submitted (UTC) | Result |
|---|---|
| 2026-12-13 15:35 | Rejected, 7000 |
| 2026-12-12 15:18 | Rejected, 7000 |

Both logs listed zero artifact issues and matched the submitted SHA-256
`8d9ec0044abb9179b9b80c30c4f27e155882fbae089d88b62890adba26e3f04a`.

The test image at `target/sign-test/Rookparcel-1.3.21-test.dmg` contains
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
