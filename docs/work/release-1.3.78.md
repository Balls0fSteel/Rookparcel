# Release 1.3.78

Publish the batch review and storage fixes on every available channel.

- [x] Check upstream versions (2.0.16 and 2.1.3), protocol 32, unchanged peer ID, notes and Flatpak metadata.
- [x] Verify CI, tag, check draft downloads and publish.
- [x] Verify updates, Docker, website, wiki, WinGet submission and Scoop.
- [ ] Track Store and Snap submissions and publication. Apple notarization remains blocked by team eligibility.

## Validation

- The first candidate stopped before tagging on FreeBSD link handling and language order. 1.3.78 passed [CI](https://github.com/Balls0fSteel/Rookparcel/actions/runs/53067180115), [FreeBSD](https://github.com/Balls0fSteel/Rookparcel/actions/runs/53067180155) and [34 fuzz jobs](https://github.com/Balls0fSteel/Rookparcel/actions/runs/53067180140).
- All 18 [release jobs](https://github.com/Balls0fSteel/Rookparcel/actions/runs/53069456303) passed. Verified 19 payload checksums, all 20 asset digests, the universal DMG, ad-hoc signature, startup screenshot and macOS arm64 daemon version.
- On Debian, all six GTK packages displayed three ready torrents. All six daemon builds reported 1.3.78. Used native arm64 and emulated x86_64, extracted AppImages and isolated GNOME 51 Flatpaks. The arm64 AppImage logged a GVfs symbol mismatch with the host. Local input worked.
- Both [Snap jobs](https://github.com/Balls0fSteel/Rookparcel/actions/runs/53069454909) passed native Ubuntu 24.04 confinement, handoff, restart, transfer and recovery checks. All four checksums matched.
- Store candidates passed manifest, privacy and block integrity checks. Both architectures resumed TCP and uTP transfers with matching hashes under a disposable identity. WACK unavailable.
- The 1.2 line still has the older storage code. Track the serious storage fixes separately under D98. Batch review and protocol 32 belong to 1.3.
- Both Windows portable ZIPs and setup programs passed on Windows 11 Arm64 (x64 emulated). Verified private profiles, Web UI logins, busy upgrade refusal, upgrade from 1.3.67, both install scopes, matching payloads and removal. Left file associations and services untouched. German remote review handled 62 inputs on each architecture, preserving the competing add, held item and individual override.

## Distribution

Published at 01:46:59 UTC on 2027-01-01. Verified the public asset digests, stable update feed, news, five website editions, wiki head, amd64 and arm64 Docker index and Scoop hashes. [WinGet](https://github.com/microsoft/winget-pkgs/pull/523909) needed a correction to restore user and machine options on each architecture.

## Store submissions on 2027-01-01

- [x] [Microsoft](msix.md) accepted both 1.3.78.0 packages in Submission 2. Publishing begins automatically after certification.
- [ ] Verify public Store availability for both architectures after certification.
- [x] [Headless Snap](snap.md) 1.3.78 released to latest/stable and verified on amd64 and arm64.
- [ ] Both GTK uploads received revision numbers but could not be processed until the old review finishes. Check the D-Bus grant before resubmitting or publishing.
