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
- [x] `.github/workflows/winget.yml`, off until `WINGET_SUBMIT` is `true`.
- [ ] **Windows:** `winget validate`, then install, upgrade from 1.3.26, uninstall, in both
  scopes, from the local manifest; `scoop install` from the file, start from the shortcut,
  associate, `scoop update` (fake an older version), uninstall. Needs the Windows VM or a
  Hetzner Windows server (`tools/hetzner-windows`).
- [x] Forked microsoft/winget-pkgs to `Balls0fSteel/winget-pkgs` (2026-12-15, owner's go-ahead).
- [ ] Open the first PR from that fork, after the Windows run. Reviewers may ask about the unsigned setup, Defender results or the publisher name.
- [ ] **Owner:** after the merge, create a classic token (`public_repo`, `workflow`) as the secret
  `WINGET_TOKEN`, and set the variable `WINGET_SUBMIT` to `true`.
- [x] Created [Balls0fSteel/scoop-rookparcel](https://github.com/Balls0fSteel/scoop-rookparcel)
  from ScoopInstaller/BucketTemplate (2026-12-15): `bucket/rookparcel.json` (1.3.39), README,
  `auto-pr.ps1` pointed at it. Its CI (manifest tests, Windows PowerShell and pwsh) and a manual
  Excavator run passed; Excavator runs every 4 hours. `packaging/scoop/bucket` here is the source
  copy; the bucket repository is the live one once Excavator updates it.
- [ ] Optional: the `scoop-bucket` topic on the bucket repository, so scoop.sh lists it.
- [ ] Website download page, wiki "Installing Rookparcel" and "Updating Rookparcel" (five
  languages), README: the two commands, once they work.
- [ ] Extras: request it once the repository passes 100 stars or 50 forks.

## Open choices and follow-ups

- **Release cadence:** each published release becomes a winget-pkgs PR (validation and a
  moderator); `max-versions-to-keep: 5` prunes old versions. Daily releases are allowed but noisy.
- **winget upgrade while Rookparcel runs:** a silent setup cancels with NSIS's exit code 2 (the
  same as a user's Cancel). A dedicated code (`SetErrorLevel` before the `Abort` in `CheckFiles`)
  plus `ExpectedReturnCodes` with `ReturnResponse: packageInUse` would tell the user to close it.
  A program change: needs a version bump and a Windows run of the setup tests.
- **Scoop copy's update notice:** a zip copy's notice opens the download page; under
  `\scoop\apps\` it could say "scoop update rookparcel" instead (34 languages).
