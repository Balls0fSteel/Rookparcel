# A Store update of a set-up Rookparcel: install -Old, set it up through the app (settings,
# a category and tags, a finished download, one in progress), then update to -New as the Store
# would and check that everything is still there and the download finishes intact.
# -Mode closed: the app is closed first. deferred: the update waits while the app runs and
# takes effect when it closes (Add-AppxPackage -DeferRegistrationWhenPackagesAreInUse).
# forced: the app is shut down mid-download (-ForceApplicationShutdown).
# -PrivateProfile seeds the package's own AppData as on a Store-only installation.
# Run in the disposable VM's signed-in desktop session, with both packages' test certificates
# trusted (README.md). -Nox is a rookparcel-nox.exe for the local seeds.
param([Parameter(Mandatory)][string]$Old, [Parameter(Mandatory)][string]$New,
      [Parameter(Mandatory)][string]$Nox,
      [ValidateSet('closed','deferred','forced')][string]$Mode = 'forced',
      [switch]$PrivateProfile)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot\..\..").Path
$Old = (Resolve-Path -LiteralPath $Old).Path
$New = (Resolve-Path -LiteralPath $New).Path
$Nox = (Resolve-Path -LiteralPath $Nox).Path
if (Get-AppxPackage -Name Rookparcel.Prototype) { throw 'Existing prototype. Remove it first.' }
if (Get-Process rookparcel -ErrorAction SilentlyContinue) { throw 'Close Rookparcel first.' }
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
[ComImport, Guid("45BA127D-10A8-46EA-8AB7-56EA9078943C")]
class ActivationManager {}
[ComImport, Guid("2E941141-7F97-4756-BA1D-9DECDE894A3D"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IActivationManager {
    void ActivateApplication([MarshalAs(UnmanagedType.LPWStr)] string app,
        [MarshalAs(UnmanagedType.LPWStr)] string args, uint options, out uint pid);
}
public static class UpgradeActivation {
    public static uint Launch(string app, string args) {
        uint pid;
        ((IActivationManager)new ActivationManager()).ActivateApplication(app,args,0,out pid);
        return pid;
    }
}
'@
$name = 'msix-up-' + [guid]::NewGuid().ToString('N').Substring(0,8)
$sharedDir = "$env:APPDATA\Rookparcel\profiles\$name"
$save = "$root\dist\msix\$name"
$base = 'http://127.0.0.1:38091/api/v2'
$pass = [guid]::NewGuid().ToString('N')
$salt = [guid]::NewGuid().ToByteArray()
$kdf = [Security.Cryptography.Rfc2898DeriveBytes]::new($pass,$salt,100000,[Security.Cryptography.HashAlgorithmName]::SHA256)
function Hex($bytes) { [BitConverter]::ToString($bytes).Replace('-','').ToLowerInvariant() }
$hash = 'pbkdf2-sha256:100000:' + (Hex $salt) + ':' + (Hex $kdf.GetBytes(32))
$kdf.Dispose()
$client = $null
$session = $null
$seeds = @()

function Start-Packaged {
    $p = Get-AppxPackage -Name Rookparcel.Prototype
    $procId = [UpgradeActivation]::Launch("$($p.PackageFamilyName)!Rookparcel", "--profile $name")
    $script:client = Get-Process -Id $procId
    $script:session = New-Object Microsoft.PowerShell.Commands.WebRequestSession
    for ($i = 0; $i -lt 60; $i++) {
        if ($client.HasExited) { throw 'Early exit.' }
        if (Get-NetTCPConnection -LocalPort 38091 -State Listen -OwningProcess $client.Id -ErrorAction SilentlyContinue) { break }
        Start-Sleep -Milliseconds 300
    }
    if ($i -eq 60) { throw 'No Web UI.' }
    $r = Invoke-WebRequest -UseBasicParsing -WebSession $session -Method Post "$base/auth/login" -Body @{username='admin';password=$pass}
    if ($r.Content.Trim() -ne 'Ok.') { throw 'Login failed.' }
    $p = Get-AppxPackage -Name Rookparcel.Prototype
    Write-Host "Started $($p.Version) ($($p.Architecture)), Web UI login passed"
}
function Stop-Packaged {
    Invoke-WebRequest -UseBasicParsing -WebSession $session -Method Post "$base/app/shutdown" | Out-Null
    if (!$client.WaitForExit(30000)) { throw 'Shutdown timed out.' }
}
function Post($path, $body) {
    $r = Invoke-WebRequest -UseBasicParsing -WebSession $session -Method Post "$base/$path" -Body $body
    if ($r.StatusCode -ne 200) { throw "$path answered $($r.StatusCode)" }
}
function Rows { @(Invoke-RestMethod -WebSession $session "$base/torrents/info" | ForEach-Object { $_ }) }
function New-Seed([string]$label, [int]$size, [int]$limit, [int]$port) {
    $dir = "$save\seed-$label"
    New-Item -ItemType Directory $dir | Out-Null
    $data = New-Object byte[] $size
    [Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($data)
    [IO.File]::WriteAllBytes("$dir\$label.bin", $data)
    $torrent = "$save\$label.torrent"
    & $Nox create "$dir\$label.bin" --private --v1 -o $torrent | Out-Null
    if ($LASTEXITCODE) { throw 'Fixture creation failed.' }
    $p = Start-Process $Nox -WindowStyle Hidden -PassThru -ArgumentList (
        'add "{0}" --save "{1}" --state-dir "{1}\state" --seed --no-update-check --listen 127.0.0.1:{2} --seconds 900 --ul-limit {3}' -f $torrent,$dir,$port,$limit)
    $script:seeds += $p
    [pscustomobject]@{ Torrent = $torrent; Hash = (Get-FileHash "$dir\$label.bin").Hash; Port = $port; Name = "$label.bin" }
}
function Wait-Row([string]$file, [scriptblock]$done, [int]$port, [int]$seconds = 120) {
    for ($i = 0; $i -lt $seconds * 2; $i++) {
        $row = Rows | Where-Object name -eq $file
        if ($row -and (& $done $row)) { return $row }
        if ($row -and $i % 6 -eq 0) { Post 'torrents/addPeers' @{hashes=$row.hash;peers="127.0.0.1:$port"} }
        Start-Sleep -Milliseconds 500
    }
    throw "$file did not get there ($($row.state), $($row.progress))."
}
function Read-Ini { $h = [ordered]@{}; foreach ($l in Get-Content "$profileDir\rookparcel.ini") { if ($l -match '^([^=;#\[]+)=(.*)$') { $h[$Matches[1].Trim()] = $Matches[2] } }; $h }

if (Test-Path -LiteralPath $sharedDir) { throw 'Test profile already exists.' }
New-Item -ItemType Directory $save | Out-Null
$profileCreated = $false
try {
    Add-AppxPackage -Path $Old
    $before = Get-AppxPackage -Name Rookparcel.Prototype
    if (!$before) { throw 'Expected the old prototype.' }
    $profileDir = $sharedDir
    if ($PrivateProfile) {
        $profileDir = "$env:LOCALAPPDATA\Packages\$($before.PackageFamilyName)\LocalCache\Roaming\Rookparcel\profiles\$name"
    }
    New-Item -ItemType Directory $profileDir | Out-Null
    $profileCreated = $true
    @('ui.setup_guide_seen=1','ui.show_add_dialog=0','update.check=0','ui.check_assoc=0',
      'lt.enable_dht=false','lt.enable_lsd=false','lt.enable_upnp=false','lt.enable_natpmp=false',
      'lt.enable_outgoing_utp=false','lt.enable_incoming_utp=false',
      'lt.listen_interfaces=127.0.0.1:38092',"dir.download=$save",
      'webui.enabled=1','webui.username=admin',"webui.password=$hash",
      'webui.listen=127.0.0.1:38091','webui.https=0') | Set-Content -Encoding UTF8 "$profileDir\rookparcel.ini"
    Start-Packaged

    # set it up through the app, as a user would
    $prefs = @{ up_limit = 307200; max_connec = 55; max_connec_per_torrent = 33; max_uploads = 9; max_active_downloads = 4 }
    Post 'app/setPreferences' @{ json = ($prefs | ConvertTo-Json -Compress) }
    Post 'torrents/createCategory' @{ category = 'Linux ISOs'; savePath = '' }
    Post 'torrents/createTags' @{ tags = 'keep,upgrade-test' }
    $magnets = @(([guid]::NewGuid().ToString('N') + '00000001'), ([guid]::NewGuid().ToString('N') + '00000002'))
    foreach ($m in $magnets) { Post 'torrents/add' @{ urls = "magnet:?xt=urn:btih:$m"; stopped = 'true'; savepath = $save } }
    Post 'torrents/setCategory' @{ hashes = $magnets[0]; category = 'Linux ISOs' }
    Post 'torrents/addTags' @{ hashes = ($magnets -join '|'); tags = 'keep,upgrade-test' }
    $done = New-Seed 'finished' 2MB 4096 38093
    $slow = New-Seed 'partial' 12MB 96 38094
    # opened as a double-clicked .torrent would be (the package's file association)
    $family = (Get-AppxPackage -Name Rookparcel.Prototype).PackageFamilyName
    foreach ($t in $done, $slow) {
        $null = [UpgradeActivation]::Launch("$family!Rookparcel", ('--profile {0} --shell "{1}"' -f $name, $t.Torrent))
        $row = $null
        for ($i = 0; $i -lt 40 -and !$row; $i++) { Start-Sleep -Milliseconds 250; $row = Rows | Where-Object name -eq $t.Name }
        if (!$row) { throw "$($t.Name) was not added" }
        Post 'torrents/setCategory' @{ hashes = $row.hash; category = 'Linux ISOs' }
    }
    $null = Wait-Row $done.Name { param($r) $r.progress -eq 1 } $done.Port
    Write-Host 'Finished download complete before the update'
    $partial = Wait-Row $slow.Name { param($r) $r.progress -gt 0.15 } $slow.Port
    Write-Host ("Partial download at {0:P0} before the update" -f $partial.progress)
    $snapRows = Rows
    $snapPrefs = Invoke-RestMethod -WebSession $session "$base/app/preferences"

    switch ($Mode) {
        'closed' {
            Stop-Packaged
            $iniBefore = Read-Ini
            Add-AppxPackage -Path $New
        }
        'deferred' {
            Add-AppxPackage -Path $New -DeferRegistrationWhenPackagesAreInUse
            if ($client.HasExited) { throw 'The deferred update closed the app.' }
            $still = Get-AppxPackage -Name Rookparcel.Prototype
            Write-Host "Deferred: $($still.Version) still registered while the app runs"
            Stop-Packaged
            $iniBefore = Read-Ini
            Start-Sleep 5
            Write-Host "Deferred: $((Get-AppxPackage -Name Rookparcel.Prototype).Version) registered after the app closed; the next launch applies the update"
        }
        'forced' {
            $iniBefore = Read-Ini
            Add-AppxPackage -Path $New -ForceApplicationShutdown
            if (!$client.WaitForExit(30000)) { throw 'The forced update left the app running.' }
            Write-Host 'Forced: the app was shut down mid-download'
        }
    }
    # a deferred update is applied when the app is next launched, as the Store's is
    Start-Packaged
    $after = Get-AppxPackage -Name Rookparcel.Prototype
    if ([version]$after.Version -le [version]$before.Version) { throw "Not updated: still $($after.Version)" }
    $exe = (Get-CimInstance Win32_Process -Filter "ProcessId=$($client.Id)").ExecutablePath
    if ($exe -notlike "$($after.InstallLocation)\*") { throw "The app runs from $exe, not the new package" }
    Write-Host "Updated $($before.Version) ($($before.Architecture)) -> $($after.Version) ($($after.Architecture))"
    $categories = (Get-AppxPackageManifest $after).Package.Applications.Application.Extensions.Extension.Category
    foreach ($kind in 'windows.protocol','windows.fileTypeAssociation','windows.startupTask') {
        if ($kind -notin $categories) { throw "Missing $kind after the update" }
    }
    $failed = @()
    $rows = Rows
    foreach ($s in $snapRows) {
        $r = $rows | Where-Object hash -eq $s.hash
        if (!$r) { $failed += "lost torrent $($s.name)"; continue }
        if ($r.category -ne $s.category) { $failed += "$($s.name): category '$($r.category)' was '$($s.category)'" }
        if ($r.tags -ne $s.tags) { $failed += "$($s.name): tags '$($r.tags)' were '$($s.tags)'" }
        if ($r.save_path -ne $s.save_path) { $failed += "$($s.name): save path changed" }
    }
    Write-Host "After the update: $($rows.Count) torrents (had $($snapRows.Count))"
    $p2 = Invoke-RestMethod -WebSession $session "$base/app/preferences"
    foreach ($k in $prefs.Keys) {
        if ($p2.$k -ne $snapPrefs.$k) { $failed += "preference $k is $($p2.$k), was $($snapPrefs.$k)" }
    }
    $cats = Invoke-RestMethod -WebSession $session "$base/torrents/categories"
    if (!$cats.'Linux ISOs') { $failed += 'category Linux ISOs lost' }
    $tags = Invoke-RestMethod -WebSession $session "$base/torrents/tags"
    foreach ($t in 'keep','upgrade-test') { if ($t -notin $tags) { $failed += "tag $t lost" } }
    $fin = $rows | Where-Object name -eq $done.Name
    if ($fin.progress -ne 1) { $failed += "the finished download is at $($fin.progress)" }
    $resumedAt = ($rows | Where-Object name -eq $slow.Name).progress
    Write-Host ("Partial download reopened at {0:P0}" -f $resumedAt)
    if ($resumedAt -le 0) { $failed += 'the partial download restarted from zero' }
    Post 'torrents/start' @{ hashes = 'all' }
    $null = Wait-Row $slow.Name { param($r) $r.progress -eq 1 } $slow.Port 600
    Stop-Packaged
    foreach ($t in $done, $slow) {
        if ((Get-FileHash "$save\$($t.Name)").Hash -ne $t.Hash) { $failed += "$($t.Name) differs from the seed" }
    }
    Write-Host 'Both downloads match their seeds (SHA-256)'
    if ($PrivateProfile) {
        if (Test-Path -LiteralPath $sharedDir) { throw 'Private profile leaked into shared AppData.' }
        if (!(Test-Path -LiteralPath "$profileDir\state\resume.log")) { throw 'Private resume journal missing.' }
        Write-Host 'Profile and resume journal stayed in package storage'
    }
    $iniAfter = Read-Ini
    foreach ($k in $iniBefore.Keys) {
        if (!$iniAfter.Contains($k)) { $failed += "setting $k dropped" }
        elseif ($iniAfter[$k] -ne $iniBefore[$k] -and $k -notmatch '^(check\.|ui\.whats_new|ui\.window|ui\.splitter|ui\.col|stats\.|session\.)') {
            Write-Host "  setting $k changed: '$($iniBefore[$k])' -> '$($iniAfter[$k])'"
        }
    }
    Write-Host "Settings: $($iniBefore.Count) keys before, $($iniAfter.Count) after"
    if ($failed) { $failed | ForEach-Object { Write-Warning $_ }; throw "$($failed.Count) problem(s) after the update" }
    Write-Host "PASSED: $Mode update kept settings, categories, tags and both downloads"
} finally {
    if ($client -and !$client.HasExited) { try { Stop-Packaged } catch { Stop-Process -Id $client.Id -Force } }
    foreach ($s in $seeds) { if (!$s.HasExited) { Stop-Process -Id $s.Id -Force; $s.WaitForExit() } }
    Get-AppxPackage -Name Rookparcel.Prototype | Remove-AppxPackage
    if ($profileCreated) { Remove-Item -LiteralPath $profileDir -Recurse -Force -ErrorAction SilentlyContinue }
    Remove-Item -LiteralPath $save -Recurse -Force -ErrorAction SilentlyContinue
}
