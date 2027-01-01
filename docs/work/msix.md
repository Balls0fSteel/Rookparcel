# Microsoft Store validation

**Goal** — free x64 and Arm64 GUI packages that preserve active transfers
and settings through Store updates (D46, D106, D109). See the
[release checklist](../STORE.md) and [build and test commands](../../packaging/msix/README.md).

## 1.3.78 Store update (2027-01-01)

- [x] Submitted x64 and Arm64 1.3.78.0 together in Submission 2. The original 1.3.35.0 package was superseded in the draft. Retained the English listing and excluded 91 empty listing drafts without changing package languages. Kept the existing runFullTrust explanation, pricing and availability.
- [x] Selected automatic publication for this submission at the owner's request. Partner Center confirmed certification in progress and publication on approval.
- [ ] Verify both architectures in the public catalogue and check Store installation.

## 1.3.67 Store update (2026-12-30)

- [x] Built both unsigned packages from `v1.3.67` with corrected MSIX resource names.
  Windows 11 rejected `ckb`, then `ha` and `uz`, even though MakeAppx succeeded.
  [The metadata check](../../.github/scripts/test_windows_languages.py) now maps 12
  additional tags. Windows registered all 92. Esperanto remains in the app and
  the draft translations, outside the Store resource list.
- [x] Verified the existing product identity, version 1.3.67.0, architecture,
  block hashes, artwork, licences, file handlers, opt-in startup and Store link.
  No nox, signatures, test certificates, donation URLs or local build paths.
- [x] On Windows 11 Arm64, 259 selected Store-mode tests passed for each target,
  including sorting, update behaviour and the hosted Web UI. The x64 build ran
  under emulation. The Windows App Certification Kit was absent from the SDK.
- [x] Tested the exact Store executables under a disposable package identity.
  Both architectures passed the TCP and uTP runs against the released ZIP clients.
  All four restored partial progress, matched the 2 MiB seed, excluded a second
  writer and kept three torrents through upgrade and removal on a shared profile.
- [x] Rebuilt the original 1.3.35 x64 client from `a5c001be`. Forced, deferred and
  closed-app upgrades to each architecture kept all four torrents, preferences,
  categories, tags and save paths. The 12 MiB download reopened at 16–18% and
  finished. Both files matched their seeds in every run.
- [x] Tested the new `upgrade-test.ps1 -PrivateProfile` path. A deferred update
  to Arm64 and a forced update to x64 kept settings and the resume journal
  inside package storage. Neither created a shared profile. Both files matched
  their seeds in each case.

## A Store-only install from scratch (desk check 2026-12-19_081319_1797664399)

The [1.3.55 backup tests](backup.md) later confirmed private storage, Open Profile Folder,
export, removal and migration on Windows 11. The original desk check follows.

From Microsoft's MSIX docs and our code. The shipped manifest has no
virtualization opt-out, and the Store build uses `%APPDATA%\Rookparcel` like setup (`app_root`).
Windows (10 1903+, 11) writes **newly created** AppData files and folders to a private per-user,
per-package store and merges it into the app's own view. Existing files are changed in place.
All earlier tests seeded the folder first, which is why they passed. With no setup copy ever:

- The package creates `%APPDATA%\Rookparcel` itself, so the whole tree (`rookparcel.ini`,
  `state\`, `profiles\`, the lock) goes to the private store. The Microsoft pages do not name the
  path. The usual one is `%LOCALAPPDATA%\Packages\<PFN>\LocalCache\Roaming\Rookparcel`. The app
  works normally, but Explorer and every unpackaged program see no folder. So File > Open
  Profile Folder probably shows a missing folder (untested).
- **Uninstalling the Store app deletes settings, the library and resume data.** Downloads
  outside AppData stay. Package updates should keep the private store (standard behaviour; ours
  were tested only with a seeded folder).
- Setup installed later (Store copy still present) starts empty in a real folder of the same
  name: two libraries. Reads try the private copy first, file by file, so the Store copy keeps its
  own files and falls back to setup's where it has none (for example a profile setup made).
  Each takes its lock in a different place, so both can run at once. Both default windows use
  the class `RookparcelMainWnd`, so one may take the other's magnets and `.torrent` files.
- D46 Q4 (one folder shared with setup) holds only when setup ran first. The owner chose
  (2026-12-19, D109) not to opt out of virtualization: File > Export/Import moves a profile
  between the copies ([backup](backup.md)).

## A lagging Store copy on a newer profile (2026-12-17_135950_1797512390)

- [x] On macOS, 1.3.51 → 1.3.35 (the Store's) → 1.3.51 on one profile: torrents, the proxy and the
  transfer cap's settings all came back. 1.3.35 keeps the lines it cannot read, and What's New
  does not ask again. While the old copy runs, the cap is neither enforced nor counted
  (CHANGELOG).
- [ ] Not run: the same switch with the real Win32 Store and setup copies on the Windows VM.

## Store updates of a set-up copy (2026-12-16_160800_1797433680)

- [x] `upgrade-test.ps1` on the Windows 11 ARM64 VM, from the 1.3.35 Store build (rebuilt from
  `a5c001be`, x64, the version in the Store) to 1.3.42. Before each update the old app had
  preferences set, a category, two tags, two magnets, a finished 2 MiB download and a 12 MiB one
  at 15-16 %. All three passed: **forced** to Arm64 (shut down mid-download; reopened at 17 %),
  **deferred** to Arm64 (applied at the next launch; the relaunched process ran from the new
  package; reopened at 18 %), **closed** to x64 (reopened at 16 %). Every run kept all four
  torrents with their category, tags and save path, the preferences and every settings key
  (84-94 before, 94 after: new keys only), and both files matched their seeds. So the Store can
  move an Arm64 PC from the x64 package to the Arm64 one in place.
- Store builds and updates: no update check or notice, the Preferences boxes greyed out, and
  Help > Check for Updates opens the product page (`ms-windows-store://pdp/?ProductId=`); no
  change needed.

## Arm64 package (D106, 2026-12-16_145042_1797429042)

- [x] `build.ps1 -Arch arm64` and `test.ps1 -Arch arm64`. On the Windows 11 ARM64 VM: a signed
  1.3.42.0/1.3.42.1 prototype pair (manifest `arm64`, `rookparcel.exe` machine 0xAA64, no nox)
  passed `test.ps1` in both orders with `-Transfer` (TCP and uTP): identity, Web UI login,
  second writer excluded, 2 MiB transfer with matching SHA-256, minimized launch, upgrade and
  uninstall keeping all three torrents. Test trust and package removed after.
- [ ] Run the App Certification Kit on the Arm64 package when available.

## 1.3.35 (Submission 1)

- [x] Built the unsigned Store candidate and a separate test pair. Verified
  the product identity, licence and version. The Store executable contains
  none of the project donation page, PayPal or GitHub Sponsors URLs present
  in 1.3.32. The version suffix now displays as `-store`.
- [x] Windows 11 ARM64 passed 230 selected tests per build (Win32 and the
  hosted donation regression, 282 skipped per run). A window-size test
  initially failed during a display change for screenshots. Both full
  selections passed on a stable display. Verified both test signatures
  under temporary trust, then removed that trust.
- [x] Tested desktop and phone layouts in a headless browser using simulated
  server responses. The donation controls disappear for Store responses
  and return for regular ones. All 45 site tests and strict fixture build
  passed. The FAQ opens the policy at desktop and mobile widths.
- [x] Published the [policy](https://balls0fsteel.github.io/Rookparcel/privacy.html)
  and verified the live page and FAQ link. Partner Center marks Packages,
  Store listings, Properties and Submission Options complete. The export
  includes seven features, seven keywords and four captioned desktop images.
  Only en-US is listed. The package requests runFullTrust pending review.
- [x] Submitted in Partner Center as Submission 1 (last modified 2026-12-14). It
  passed certification and waited for a manual release. The owner had
  Publish now clicked on 2026-12-16 at 12:24 UTC; the status turned to
  "In publishing" (Store ID 9P2XGGT0T8D3).
- [x] Live (checked 2026-12-17 in the Store catalogue): "Rookparcel" by B0S, free,
  `B0S.Rookparcel_1.3.35.0_x64`. The website's Download page (five languages), home page,
  README and a News entry link to <https://apps.microsoft.com/detail/9P2XGGT0T8D3>.
- [ ] An install from the live Store listing on a real PC.
- [ ] Review the [privacy page](../../site/privacy.html), contact method,
  [listing](../../packaging/msix/listing/README.md), translations and screenshots.
  The earlier certification and transfer results below apply to 1.3.32.

## 1.3.32 prototype on Windows 11

- [x] Built the x64 GUI under Windows 11 ARM64 (build 26100), using Windows'
  x64 emulation, Windows SDK MakeAppx and SignTool. Development identity only.
  No Store credentials or additional virtualization capability. Also checked
  the unsigned package path with a mock identity and verified the manifest.
- [x] Verified signatures and running process package identity. The desktop
  activation API launched a named profile with the packaged and regular
  clients in both orders. The test creates a settings file first. The session
  files are new. The default profile and system defaults are untouched.
- [x] Checked the loopback Web UI login, magnet and file arguments, second
  writer exclusion, settings, resume journal and metadata visible outside
  the package. A small library uses `state/resume.log` until compaction.
- [x] Completed a 2 MiB loopback download. Repeated with a capped local
  seed and interrupted it in the packaged client. The ordinary client resumed
  at 11.7% with TCP and 17.2% with uTP. The upgraded package started hidden
  with `--minimized` and served the Web UI.
- [x] Installed 1.3.32.0, upgraded to 1.3.32.1 and removed it. These are
  test revisions of one binary. The unpackaged client retained all three
  torrents and the downloaded file matched its original SHA-256.
- [x] Win32 nextest passed in both Store and ordinary modes, 229 tests each
  with three skipped per run. Shared frontend passed 600 tests on macOS,
  three skipped. Windows cross-check and Store Clippy passed.

## Windows 11 ARM64 desktop follow-up

- [x] Tested the installed package's Windows shell handlers with a synthetic
  default profile. Used `ShellExecuteEx` with `SEE_MASK_CLASSNAME` and the
  two registered AppX ProgIDs. Opened a private torrent with a space in
  its path and a unique magnet link in both orders. Each handler launched
  the package from cold and forwarded to the running instance. Checked the
  process identity and the new library entry after each request. Restored
  the original profile and verified its settings hash. No default changes.
- [x] The stricter transfer test passed with the published 1.3.26 ZIP.
  TCP and uTP each reopened at 8.6% in the desktop client and completed
  with matching SHA-256. Both orders retained all three torrents after
  upgrade and removal. The peer stayed online throughout.
- [x] Repeated with a fresh x64 release build of 1.3.32. TCP resumed at
  5.5% and uTP at 7.8%. Both completed with verified hashes. Each run
  excluded a second writer, passed minimized startup after upgrade and
  retained all three torrents after uninstall. Removed the prototype
  and temporary certificate trust.

## 1.3.32 on native x64 Windows Server 2025

- [x] Tested the signed prototype with the published 1.3.26 per-user
  installer. With setup first, a named profile retained three torrents
  and the verified download after package upgrade and removal.
- [x] Reversed the order with a fresh default profile seeded with test
  settings. The package created the resume journal outside its private
  storage. Setup read the torrent, then the upgraded package still had it
  after setup was removed. Both tests used the same disposable server.
- [x] Separately built the unsigned x64 1.3.32.0 candidate locally with
  the registered product identity. Checked the manifest and embedded Store
  ID. Only development packages were installed. No upload.
- [x] Windows App Certification Kit 10.0.26100.9457 reported **PASS** for
  the signed 1.3.32.0 prototype by file path. Of 24 checks, 23 passed.
  The optional Blocked executables check failed on process launch APIs and
  strings including cmd, PowerShell and bash. The GUI opens folders and
  starts other profiles. The [command validator](../../crates/core/src/run_program.rs)
  also names shells it checks. Review user-configured program execution
  before submission. The scan alone cannot establish what ran.
- Direct `ActivateForFile` on Server returned an unsupported contract
  error before the magnet test. Both handlers passed via the Windows 11
  shell as described above.
- [ ] Repeat the stricter TCP and uTP checks on native x64. With 1.3.26
  setup the transfer was already complete when reopened. A separate
  1.3.32 run restored 8.6% over TCP but stalled after the test killed and
  restarted its only seed. The harness now leaves the seed running at
  half the original rate and rejects a completed transfer at reopen.

## Earlier manual checks

- [ ] Repeat as a standard user on Windows 10 and 11 x64 desktops. Include
  first run without seeded settings, journal compaction, settings replacements
  and setup installed after removing the only MSIX installation.
- [ ] Open a file in Explorer and a magnet in a browser with the GUI closed
  and running. The targeted shell tests bypassed the default app chooser.
  Check real login startup and Windows settings.
- [ ] Check the firewall prompt, inbound traffic, port mapping, other drives,
  network shares, remote mode, Auto Shutdown and keyboard and screen reader
  use. Repeat the Windows App Certification Kit on the final release build.
- [ ] Confirm licensing, account type, age ratings and reviewer instructions
  with the owner before submission.
