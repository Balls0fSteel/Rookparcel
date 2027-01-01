# Local MSIX prototype (x64 and Arm64)

Use a disposable Windows desktop VM with the Windows SDK (MakeAppx and
SignTool), Visual Studio C++ x64 tools, Windows PowerShell 5.1 and the
Rust `x86_64-pc-windows-msvc` target. Run from the repository root.
The default identity is for development only. No Microsoft account is needed.

## Build

```powershell
$env:CARGO_INCREMENTAL = '0'
cargo build --locked --release --target x86_64-pc-windows-msvc -p rookparcel -p rookparcel-nox
.\packaging\msix\build.ps1 -UpgradePair
```

The first command after setting the environment builds an unpackaged comparison
client and a test peer. Only the Store GUI is staged by the second command.
It uses a separate Cargo target directory, signs two local revisions of the
same binary, exports the public certificate and deletes the private test key.
The files are under `dist\msix\prototype`. Without `-UpgradePair` only the
first version is built. Keep only the matching pair in this folder for tests.

`-Arch arm64` (D106) packages the native Arm64 GUI (`aarch64-pc-windows-msvc`, built on the
spot like x64) as `rookparcel-<version>-arm64.msix` with `ProcessorArchitecture="arm64"`;
the SDK tools are picked for the machine running the script. Pass the same `-Arch arm64` to
`test.ps1`, with an Arm64 `rookparcel.exe` as `-Unpackaged`, on an Arm64 machine.

After a language change, run `.github/scripts/test_windows_languages.py` and install the
signed prototype. Windows can reject a resource tag at registration even after MakeAppx
accepts it. Use [Store language codes](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/app-package-requirements#supported-languages)
and keep the app's own language keys unchanged.

## Check the prototype

On the disposable VM, check the certificate came from your own build.
In an elevated PowerShell window, temporarily trust that certificate alone.

```powershell
$cert = Import-Certificate -FilePath (Resolve-Path .\dist\msix\prototype\prototype.cer) -CertStoreLocation Cert:\LocalMachine\TrustedPeople
```

In a separate, non-elevated interactive PowerShell window, close existing
Rookparcel processes and run both orders with loopback ports 38091–38093 free.

```powershell
$plain = '.\target\x86_64-pc-windows-msvc\release\rookparcel.exe'
powershell -NoProfile -File .\packaging\msix\test.ps1 -Unpackaged $plain -PackageFirst -Transfer
powershell -NoProfile -File .\packaging\msix\test.ps1 -Unpackaged $plain -Transfer -Transport utp
```

The harness seeds a new named profile with settings and a random Web UI
password. It checks package identity, activation arguments, a second launch,
library contents in both builds, upgrade and removal. With `-Transfer` it
starts a private download in the packaged GUI from a local nox peer. The
test requires incomplete progress in the unpackaged GUI and compares
SHA-256 before and after uninstall. To test
an earlier setup release, pass its installed `rookparcel.exe` to
`-Unpackaged`. The nox peer must be alongside that executable.

### A Store update of a set-up copy

`upgrade-test.ps1` checks what a Store update does to a copy in use: it installs `-Old`, sets
it up through the app (preferences, a category and tags, a finished download and one in
progress from local `-Nox` seeds), updates to `-New` and checks the torrents, their category,
tags and save paths, the preferences, every settings key and both files' SHA-256. `-Mode`:
`closed` (the app closed first), `deferred` (`-DeferRegistrationWhenPackagesAreInUse` while it
runs: Windows applies it at the next launch, as the Store does for an app in use) or `forced`
(`-ForceApplicationShutdown` mid-download). Build the old package from the commit that was
released (each build signs with its own certificate: trust each one), for example:

```powershell
powershell -NoProfile -File .\packaging\msix\upgrade-test.ps1 -Old old-x64.msix -New new-arm64.msix -Nox .\target\release\rookparcel-nox.exe -Mode forced
```

Repeat with `-PrivateProfile` for Store-only users. This puts the test settings in
the old package's private AppData, checks that the new copy still has the resume
journal there and verifies no matching profile appeared in shared AppData.

The tests use the desktop activation API
with explicit arguments. Explorer, browser defaults and sign-in still need
interactive checks. No change to a user's default handlers is required.

Run the [Windows App Certification Kit](https://learn.microsoft.com/en-us/windows/uwp/debug-test-perf/windows-app-certification-kit)
in a dedicated elevated test session. With the kit directory on PATH,
select the signed revision zero by file path. On Windows Server the
installed-package mode could not find the manifest. Review the XML overall
result and individual tests, including optional failures.

```powershell
$pkg = @(Get-ChildItem .\dist\msix\prototype\*.0-x64.msix)
if ($pkg.Count -ne 1) { throw 'Expected one revision-zero prototype.' }
appcert.exe reset
appcert.exe test -appxpackagepath $pkg[0].FullName -reportoutputpath "$env:TEMP\rookparcel-wack.xml"
```

After testing, including on failure, remove the temporary trust in the
original elevated window.

```powershell
Remove-Item -LiteralPath "Cert:\LocalMachine\TrustedPeople\$($cert.Thumbprint)"
```

## Store candidate

Only for a separately reviewed release, pass `-StoreIdentity <local-json-path>`
to `build.ps1`. The JSON object contains `DisplayName`, `Name`, `Publisher`,
`PublisherDisplayName` and `StoreId` from [Partner Center](../../docs/STORE.md).
Keep this file outside Git. The script writes an unsigned package to
`dist\msix\store` and never submits it. Never distribute a test-signed file.
Build it twice, once with `-Arch arm64`, and upload both packages to the same submission's
Packages page: the Store offers each PC its own architecture (an x64-only submission still
reaches Arm64 PCs through emulation).

Check the executable for local paths, including Cargo registry paths in diagnostic strings.
For a clean build with the default Cargo home, run the following in a fresh PowerShell
process from the repository root before packaging. The flags include the static CRT setting
from `.cargo/config.toml` because Cargo's environment flags replace the target flags.

```powershell
$env:CARGO_ENCODED_RUSTFLAGS = @(
    '-C', 'target-feature=+crt-static',
    "--remap-path-prefix=$HOME=/build", "--remap-path-prefix=$PWD=/src"
) -join [char]31
```
