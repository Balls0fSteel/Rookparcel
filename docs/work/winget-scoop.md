# winget and Scoop

**Goal** — Rookparcel installable with `winget install DukeCorp1996.Rookparcel` and
`scoop install rookparcel`, with new releases following without hand work. Most users are on
Windows (1.3.39's first day: 46 of 92 downloads were the setup and the zip). Started
2026-12-15 at the owner's request ("Winget and scoop is a good idea").

**Done when** — both install, upgrade and uninstall on a real Windows 11; winget-pkgs has merged
the first version; the bucket repository exists and its excavator picks up a release.

## Findings (2026-12-15)

- **winget:** no popularity or signing rule for an `.exe` (signing is only required for MSIX);
  the installer must run silently and install and uninstall for admins and non-admins. Our NSIS
  setup has `/S`, `/CURRENTUSER`, `/ALLUSERS` (elevates itself) and an Uninstall key named
  `Rookparcel` with `DisplayVersion`, so one URL serves both scopes, as Obsidian's manifest does.
  Self-updates (D45) change `DisplayVersion`, which winget reads, so no `RequireExplicitUpgrade`.
  One manifest per PR, from a fork. Schema 1.28.0.
- **Scoop:** Extras wants at least 100 stars and/or 50 forks (we have 13 and 0) and an issue before
  the PR; the main bucket is for command-line tools only (500 stars). So: our own bucket now,
  Extras later. The bucket is best a separate small repository (Scoop clones it whole; this one is
  ~90 MB). Excavator keeps it current with no token.
- **Licence:** both take any SPDX identifier; `PolyForm-Noncommercial-1.0.0` is one. Neither
  rejects non-OSI licences.
- **Release line 1.2 (D98):** macOS only and not marked latest; the winget workflow skips a release
  without the Windows setup, and Scoop's `checkver` reads the latest release.

## Checklist

- [x] winget manifests for 1.3.39 ([packaging/winget](../../packaging/winget/README.md)),
  checked against the 1.28.0 JSON schemas.
- [x] Scoop manifest for 1.3.39 ([packaging/scoop](../../packaging/scoop/README.md)), checked
  against Scoop's schema; zip layout and hash checked against the release.
- [x] `.github/workflows/winget.yml`, enabled 2026-12-31.
- [x] **Windows run (2026-12-15, Hetzner cx33 from `winlab-image`, Windows Server 2025, winget
  1.30.320, Scoop 0.6.0; server and keys deleted after):** see "Windows results" below.
- [x] Forked microsoft/winget-pkgs to `Balls0fSteel/winget-pkgs` (2026-12-15, owner's go-ahead).
- [x] Opened [microsoft/winget-pkgs#506957](https://github.com/microsoft/winget-pkgs/pull/506957)
  (New package: DukeCorp1996.Rookparcel version 1.3.39), branch
  `DukeCorp1996.Rookparcel-1.3.39` on the fork.
- [x] **Owner:** signed the Microsoft CLA on that PR (2026-12-15).
- [x] #506957 merged 2026-12-30. Confirmed 1.3.39 via `winget show` on Windows 11 Arm64.
- [x] [Submitted 1.3.67](https://github.com/microsoft/winget-pkgs/pull/523240) on 2026-12-31.
  Both setups matched SHA256SUMS and GitHub digests. All three schemas and WinGet 1.30.320
  validation passed. Did not install this manifest locally.
- [x] Verified the repository secret name and `WINGET_SUBMIT=true` on 2026-12-31.
- [x] 1.3.67 merged. The automated [1.3.78 PR](https://github.com/microsoft/winget-pkgs/pull/523909) omitted both install scopes. Restored the accepted layout and verified both setup hashes. Scoop updated both architectures.
- [ ] Track 1.3.78 acceptance. Make future automatic submissions preserve both scopes.
- [x] Created [Balls0fSteel/scoop-rookparcel](https://github.com/Balls0fSteel/scoop-rookparcel)
  from ScoopInstaller/BucketTemplate (2026-12-15): `bucket/rookparcel.json` (1.3.39), README,
  `auto-pr.ps1` pointed at it. Its CI (manifest tests, Windows PowerShell and pwsh) and a manual
  Excavator run passed; Excavator is scheduled every 4 hours (in its first day GitHub ran
  the schedule only once, 2026-12-16 03:48 UTC; harmless while no release was newer than 1.3.39).
  `packaging/scoop/bucket` here is the source copy; the bucket repository is the live one once Excavator updates it.
- [ ] Optional: the `scoop-bucket` topic on the bucket repository, so scoop.sh lists it.
- [x] Website download page (five languages) and README: the Scoop commands (2026-12-17).
- [x] Published WinGet in the README and all five download pages, plus WinGet and Scoop
  in all five editions of the installation and update wiki pages (2026-12-31).
- [ ] Extras: request it once the repository passes 100 stars or 50 forks.

## Windows results (2026-12-15)

- **winget:** `winget validate` passed (1.6 and 1.30). `winget install --manifest` downloaded the
  setup and verified its hash, then **SmartScreen stopped it** ("Windows protected your PC",
  "More info" > "Run anyway"): winget marks the download as from the internet (zone 3), and the
  unsigned setup has no reputation. winget waits until the user answers; a user at the desktop
  can click through, an unattended install hangs. Not bypassed in the test. Only Authenticode
  signing (with reputation) removes it (BACKLOG "Installer follow-ups").
- With winget's switches run directly: `/S /CURRENTUSER` over a running Rookparcel exits 2 and
  changes nothing; after closing it, 1.3.26 → 1.3.39 in `%LOCALAPPDATA%\Programs\Rookparcel`,
  Start menu entry, `winget list` shows `ARP\User\X64\Rookparcel 1.3.39`. `/S /ALLUSERS` installs
  to `C:\Program Files\Rookparcel` (HKLM, all users' Start menu), and again over itself.
  `winget uninstall --manifest` removed both scopes (`uninstall.exe /S`; winget reports success
  before the uninstaller's copy in `%TEMP%` has finished, about 2 s later). Settings in
  `%APPDATA%\Rookparcel` stay, as designed. One machine uninstall failed once with a YAML scanner
  error on the unchanged manifest and passed on retry: not reproduced.
- **Scoop:** clean install from the bucket (1.3.39), Start menu shortcut to
  `apps\rookparcel\current\rookparcel.exe`, `rookparcel-nox` on `PATH`, settings in `%APPDATA%`,
  no `rookparcel.ini`. `checkver -Update` turned a 1.3.26 manifest into 1.3.39 with the hash
  from `SHA256SUMS`. From 1.3.26 (installed with `@1.3.26`, record pointed at the bucket):
  `scoop update` refuses while Rookparcel runs, then updates to 1.3.39; associations made from the
  shortcut's path name `current\` and stay valid. `scoop uninstall` left them pointing at a
  deleted exe, so the manifest's `uninstaller` now runs `current\rookparcel.exe --unregister`;
  rerun: associations gone after uninstall. Settings stay.

## Open choices and follow-ups

- **SmartScreen in winget installs:** the same prompt as for a browser download, but a winget
  user does not expect it and `--silent` cannot answer it. Signing is the fix; until then, say so
  on the download page once winget is live.

- **Release cadence:** each published release becomes a winget-pkgs PR (validation and a
  moderator); `max-versions-to-keep: 5` prunes old versions. Daily releases are allowed but noisy.
- **winget upgrade while Rookparcel runs:** a silent setup cancels with NSIS's exit code 2 (the
  same as a user's Cancel). A dedicated code (`SetErrorLevel` before the `Abort` in `CheckFiles`)
  plus `ExpectedReturnCodes` with `ReturnResponse: packageInUse` would tell the user to close it.
  A program change: needs a version bump and a Windows run of the setup tests.
- **Scoop copy's update notice:** a zip copy's notice opens the download page; under
  `\scoop\apps\` it could say "scoop update rookparcel" instead (34 languages).
