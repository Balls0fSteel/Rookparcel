# winget

`manifests/` mirrors the layout of [microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs):
the three files of `DukeCorp1996.Rookparcel` (schema 1.28.0) for the first submission, 1.3.39.
Status and open steps: [docs/work/winget-scoop.md](../../docs/work/winget-scoop.md).

- **Installer:** the NSIS setup (`InstallerType: nullsoft`, so winget passes `/S`), listed twice
  for the two scopes: `user` with `/CURRENTUSER`, `machine` with `/ALLUSERS` (the setup raises
  itself through UAC: `ElevationRequirement: elevatesSelf`). Same layout as Obsidian's manifest.
- **ProductCode `Rookparcel`** is the setup's Uninstall key name, so `winget list` and
  `winget upgrade` find a copy installed from the website too. `DisplayVersion` is the release
  version, so Rookparcel's own updates (D45) keep winget's view current.
- **`UpgradeBehavior: install`:** the setup installs over the old copy, keeping its folder and mode.
- **SmartScreen:** winget marks the downloaded setup as from the internet, so the unsigned setup
  shows "Windows protected your PC" and waits for More info > Run anyway (tested 2026-12-15).
- **Rookparcel running:** a silent setup cancels when Rookparcel is running (exit code 2), so
  `winget upgrade` fails until it is closed. See the work file for a clearer exit code.

## First submission (by hand)

From a Windows machine with winget (Windows Sandbox works):

```powershell
winget validate --manifest packaging\winget\manifests\d\DukeCorp1996\Rookparcel\1.3.39
winget settings --enable LocalManifestFiles   # as administrator
winget install --manifest packaging\winget\manifests\d\DukeCorp1996\Rookparcel\1.3.39
winget install --manifest packaging\winget\manifests\d\DukeCorp1996\Rookparcel\1.3.39 --scope machine
```

Then copy the folder into a fork of winget-pkgs at the same path and open one pull request, or
run `wingetcreate submit <folder>` / `komac submit <folder>`. If a newer release is out by then,
change the version, URLs, `InstallerSha256` (upper case, from the release's `SHA256SUMS`) and
`ReleaseDate` first.

## Later releases

[`.github/workflows/winget.yml`](../../.github/workflows/winget.yml) opens the pull request when
a release is published, once the repository variable `WINGET_SUBMIT` is `true` and the secret
`WINGET_TOKEN` is set (see the workflow's header). It starts from the manifest already in
winget-pkgs, so edits there (tags, description) carry over; this folder is not read again.
