# Windows PowerShell 5.1. No arguments builds a signed, local prototype.
# -StoreIdentity reads local JSON and produces an unsigned Store candidate only.
# -Arch arm64 packages the native Arm64 build (D106); the Store takes one package per
# architecture in the same submission.
[CmdletBinding()]
param([string]$StoreIdentity, [switch]$UpgradePair, [ValidateSet('x64','arm64')][string]$Arch = 'x64')
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if ($UpgradePair -and $StoreIdentity) { throw 'Upgrade pairs are for local testing only.' }
$root = (Resolve-Path "$PSScriptRoot\..\..").Path
# the SDK tools for the machine running this script, whatever the package's architecture
$hostArch = if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64') { 'arm64' } else { 'x64' }
$kits = (Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows Kits\Installed Roots').KitsRoot10
$sdk = Get-ChildItem "$kits\bin" -Directory | Where-Object {
    (Test-Path "$($_.FullName)\$hostArch\makeappx.exe") -and (Test-Path "$($_.FullName)\$hostArch\signtool.exe")
} | Sort-Object { [version]$_.Name } -Descending | Select-Object -First 1
if (!$sdk) { throw 'Install Windows SDK packaging tools.' }
$bin = "$($sdk.FullName)\$hostArch"
[xml]$manifest = Get-Content -Raw "$PSScriptRoot\AppxManifest.xml"
$pkg = $manifest.Package
$pkg.Identity.ProcessorArchitecture = $Arch
$flavour = 'prototype'
$storeId = $null
if ($StoreIdentity) {
    $id = Get-Content -Encoding UTF8 -Raw -LiteralPath $StoreIdentity | ConvertFrom-Json
    if ($id.StoreId -notmatch '^[A-Za-z0-9]+$' -or !$id.Name -or !$id.Publisher.StartsWith('CN=') -or
        !$id.PublisherDisplayName -or $id.DisplayName -cne 'Rookparcel') { throw 'Incomplete product identity.' }
    $pkg.Identity.Name = $id.Name
    $pkg.Identity.Publisher = $id.Publisher
    $pkg.Properties.PublisherDisplayName = $id.PublisherDisplayName
    $pkg.Properties.DisplayName = $id.DisplayName
    $pkg.Applications.Application.VisualElements.DisplayName = $id.DisplayName
    $storeId = $id.StoreId
    $flavour = 'store'
}
$out = "$root\dist\msix\$flavour"
$stage = "$root\target\msix\stage-$([guid]::NewGuid())"
$vars = 'ROOKPARCEL_STORE','ROOKPARCEL_STORE_ID','ROOKPARCEL_NO_UPDATE_CHECK','ROOKPARCEL_BUILD','CARGO_INCREMENTAL'
$prev = @{}
foreach ($key in $vars) { $prev[$key] = [Environment]::GetEnvironmentVariable($key) }
$cert = $null
Push-Location $root
try {
    $env:ROOKPARCEL_STORE = '1'
    $env:ROOKPARCEL_NO_UPDATE_CHECK = '1'
    $env:ROOKPARCEL_STORE_ID = $storeId
    $env:ROOKPARCEL_BUILD = '-store'
    $env:CARGO_INCREMENTAL = '0'
    $target = @{ x64 = 'x86_64-pc-windows-msvc'; arm64 = 'aarch64-pc-windows-msvc' }[$Arch]
    cargo build --locked --release --target $target --target-dir target/msix -p rookparcel
    if ($LASTEXITCODE) { throw 'Store build failed.' }
    New-Item -ItemType Directory -Force "$stage\Assets",$out | Out-Null
    Copy-Item "target\msix\$target\release\rookparcel.exe",LICENSE.md,THIRD-PARTY-NOTICES.md $stage
    $version = [version](Get-Item "$stage\rookparcel.exe").VersionInfo.FileVersion
    $base = $version.ToString(3)
    Add-Type -AssemblyName System.Drawing
    $family = (Get-Content -Raw assets\patina-icons\app-icon.txt).Trim()
    $image = [Drawing.Image]::FromFile("$root\assets\patina-icons\exports\app\$family\512.png")
    try {
        foreach ($item in @{StoreLogo=50; Tile=150; App=44}.GetEnumerator()) {
            $bitmap = [Drawing.Bitmap]::new($image, $item.Value, $item.Value)
            try { $bitmap.Save("$stage\Assets\$($item.Key).png", [Drawing.Imaging.ImageFormat]::Png) }
            finally { $bitmap.Dispose() }
        }
    } finally { $image.Dispose() }
    if (!$StoreIdentity) {
        $cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject $pkg.Identity.Publisher -KeyExportPolicy NonExportable -CertStoreLocation Cert:\CurrentUser\My -NotAfter (Get-Date).AddDays(7)
        Export-Certificate -Cert $cert -FilePath "$out\prototype.cer" | Out-Null
    }
    $versions = @("$base.0")
    if ($UpgradePair) { $versions += "$base.1" }
    foreach ($v in $versions) {
        $pkg.Identity.Version = $v
        $manifest.Save("$stage\AppxManifest.xml")
        $file = "$out\rookparcel-$v-$Arch.msix"
        & "$bin\makeappx.exe" pack /o /d $stage /p $file
        if ($LASTEXITCODE) { throw 'MakeAppx failed.' }
        if ($cert) {
            & "$bin\signtool.exe" sign /fd SHA256 /sha1 $cert.Thumbprint $file
            if ($LASTEXITCODE) { throw 'SignTool failed.' }
        }
        Get-FileHash $file
    }
} finally {
    if ($cert) { Remove-Item "Cert:\CurrentUser\My\$($cert.Thumbprint)" -DeleteKey }
    if (Test-Path $stage) { Remove-Item -LiteralPath $stage -Recurse -Force }
    foreach ($key in $vars) { [Environment]::SetEnvironmentVariable($key, $prev[$key]) }
    Pop-Location
}
