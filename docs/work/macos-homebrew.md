# Rookparcel for Homebrew and direct Mac downloads

Updated: 2026-12-12_005111_1797033071

## Resume here

The owner approved requesting one reusable Developer ID Application certificate
and submitting a test DMG for notarization. Waiting for the Account Holder to
sign in with two-factor authentication. No publishing or pushing authorized.

1. Open [Apple Certificates](https://developer.apple.com/account/resources/certificates/list).
   Check for an existing Developer ID Application certificate first. If none,
   click + and select **Developer ID Application** (G2 if offered).
2. In the upload picker press Shift-Command-G and enter
   `<private-signing-directory>/DeveloperID.certSigningRequest`.
   Upload only this public request. Keep the matching private key on this Mac.
   Do not generate a second key or revoke any certificate.
3. Download the issued .cer to Downloads. Tell the agent it is ready.
   No need to share a key, password, login code or certificate in chat.

[Apple's instructions](https://developer.apple.com/help/account/certificates/create-developer-id-certificates/)
specify the Account Holder role and a limit of five Developer ID Application
certificates. One can sign multiple apps and updates. Signed apps identify the
developer and team publicly. This distribution route needs no App Store listing.

## Verified locally

- [x] Read the local release setup in the local signing guide. The existing
  App Store Connect credentials under <private-signing-directory> worked for certificate
  inventory. No Developer ID Application identity was available locally or in
  the returned inventory. Apple's issuance API returned HTTP 403 FORBIDDEN_ERROR.
- [x] Generated a fresh RSA key and matching request outside Git in the private
  directory above (0700, files 0600). Keep the key and request together.
- [x] Built both GUI slices from 1.3.21 at d8f6ad51 using the release workflow's
  locked Cargo build with MACOSX_DEPLOYMENT_TARGET=26.0. No signing, notarization,
  workflow edits, GitHub changes or Homebrew submissions yet.

## Remaining work and acceptance checks

- [ ] Verify the downloaded certificate's public key matches the request and
  private key, check validity and Apple trust chain, and keep it alongside the
  key. Ensure a secure backup before relying on this identity for releases.
- [ ] Add a local signing step following .github/workflows/release.yml and
  .github/scripts/macos_bundle.py. Build from the reviewed release revision,
  verify both architectures and macOS minimum, use a temporary keychain with
  cleanup on failure, and preserve the user's default keychain and search list.
  Keep credentials off GitHub runners and out of logs, process arguments,
  artifacts and Git. Use the existing local Apple setup for authentication.
- [ ] Sign Rookparcel.app with Developer ID, hardened runtime and secure timestamp.
  Verify with codesign, package the universal app, Applications link and notices
  without the ad-hoc workaround guide, and sign the DMG. Submit the test image
  with xcrun notarytool, require Accepted, staple and validate the ticket.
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
