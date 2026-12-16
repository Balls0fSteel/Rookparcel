# Run in the disposable VM's signed-in desktop session after build.ps1 -UpgradePair.
# Requires temporary trust of prototype.cer in LocalMachine\TrustedPeople.
param([Parameter(Mandatory)][string]$Unpackaged, [switch]$PackageFirst,
      [switch]$Transfer, [ValidateSet('tcp','utp')][string]$Transport='tcp',
      [ValidateSet('x64','arm64')][string]$Arch='x64')
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot\..\..").Path
$dir = "$root\dist\msix\prototype"
$files = @(Get-ChildItem "$dir\rookparcel-*-$Arch.msix" | Sort-Object Name)
if ($files.Count -ne 2) { throw 'Expected exactly two prototype packages.' }
$plain = (Resolve-Path -LiteralPath $Unpackaged).Path
if (Test-Path (Join-Path (Split-Path $plain) 'rookparcel.ini')) { throw 'Portable comparison copy.' }
if (Get-AppxPackage -Name Rookparcel.Prototype) { throw 'Existing prototype. Use a clean VM.' }
if (Get-Process rookparcel -ErrorAction SilentlyContinue) { throw 'Close Rookparcel first.' }
$cer = [Security.Cryptography.X509Certificates.X509Certificate2]::new("$dir\prototype.cer")
foreach ($file in $files) {
    $sig = Get-AuthenticodeSignature $file.FullName
    if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Thumbprint -ne $cer.Thumbprint) {
        throw 'Package signature does not match the trusted test certificate.'
    }
}
# ActivateApplication sends arguments to a registered package without needing
# an execution alias. Never use the real default profile in this test.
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
public static class Activation {
    [DllImport("kernel32.dll", CharSet=CharSet.Unicode, ExactSpelling=true)]
    static extern int GetPackageFullName(IntPtr process, ref uint n, System.Text.StringBuilder text);
    public static string Package(IntPtr handle) {
        uint n = 256;
        var name = new System.Text.StringBuilder((int)n);
        int error = GetPackageFullName(handle,ref n,name);
        if (error == 15700) return ""; // APPMODEL_ERROR_NO_PACKAGE
        if (error != 0) throw new System.ComponentModel.Win32Exception(error);
        return name.ToString();
    }
    public static uint Launch(string app, string args) {
        uint pid;
        ((IActivationManager)new ActivationManager()).ActivateApplication(app,args,0,out pid);
        return pid;
    }
}
'@
$name = 'msix-' + [guid]::NewGuid().ToString('N').Substring(0,10)
$profileDir = "$env:APPDATA\Rookparcel\profiles\$name"
$save = "$root\dist\msix\$name"
$base = 'http://127.0.0.1:38091/api/v2'
$pass = [guid]::NewGuid().ToString('N')
$salt = [guid]::NewGuid().ToByteArray()
$kdf = [Security.Cryptography.Rfc2898DeriveBytes]::new($pass,$salt,100000,[Security.Cryptography.HashAlgorithmName]::SHA256)
function Hex($bytes) { [BitConverter]::ToString($bytes).Replace('-','').ToLowerInvariant() }
$hash = 'pbkdf2-sha256:100000:' + (Hex $salt) + ':' + (Hex $kdf.GetBytes(32))
$kdf.Dispose()
$arguments = "--profile $name"
function Start-Client([bool]$packaged, [bool]$minimized=$false) {
    if ($packaged) {
        $p = Get-AppxPackage -Name Rookparcel.Prototype
        $launchArgs = $arguments
        if ($minimized) { $launchArgs += ' --minimized' }
        $procId = [Activation]::Launch("$($p.PackageFamilyName)!Rookparcel",$launchArgs)
        $script:client = Get-Process -Id $procId
    } else {
        $script:client = Start-Process $plain -ArgumentList $arguments -PassThru
    }
    $identity = [Activation]::Package($client.Handle)
    if (($packaged -and $identity -ne $p.PackageFullName) -or (!$packaged -and $identity)) {
        throw 'Unexpected process package identity.'
    }
    $script:session = New-Object Microsoft.PowerShell.Commands.WebRequestSession
    for ($i=0; $i -lt 30; $i++) {
        if ($client.HasExited) { throw "Early exit ($packaged)" }
        if (Get-NetTCPConnection -LocalPort 38091 -State Listen -OwningProcess $client.Id -ErrorAction SilentlyContinue) { break }
        Start-Sleep -Milliseconds 300
    }
    if ($i -eq 30) { throw "No Web UI ($packaged)." }
    $r = Invoke-WebRequest -UseBasicParsing -WebSession $session -Method Post "$base/auth/login" -Body @{username='admin';password=$pass}
    if ($r.Content.Trim() -ne 'Ok.') { throw 'Test login failed.' }
    $script:active = $true
    if ($minimized) {
        $client.Refresh()
        if ($client.MainWindowHandle -ne [IntPtr]::Zero) { throw 'Expected a hidden startup.' }
        Write-Host 'Minimized launch passed'
    }
    Write-Host "Web UI login passed (packaged=$packaged)"
}
function Stop-Client {
    Invoke-WebRequest -UseBasicParsing -WebSession $session -Method Post "$base/app/shutdown" | Out-Null
    if (!$client.WaitForExit(20000)) { throw 'Shutdown timed out.' }
    $script:active = $false
}
function Add-Magnet([string]$key) {
    $r = Invoke-WebRequest -UseBasicParsing -WebSession $session -Method Post "$base/torrents/add" -Body @{urls="magnet:?xt=urn:btih:$key";stopped='true';savepath=$save}
    if ($r.Content.Trim() -ne 'Ok.') { throw 'Magnet rejected.' }
}
function Read-Library([string]$label, [string[]]$expected) {
    for ($i=0; $i -lt 10; $i++) {
        $info = Invoke-RestMethod -WebSession $session "$base/torrents/info"
        $missing = @($expected | Where-Object { $_ -notin $info.hash })
        if (!$missing.Count) { break }
        Start-Sleep -Milliseconds 300
    }
    Write-Host "$label - $(@($info).Count) torrents, $($missing.Count) missing"
    if ($missing.Count) { $script:failed = $true }
}
function Test-Transfer {
    $nox = Join-Path (Split-Path $plain) 'rookparcel-nox.exe'
    $source = "$save\seed"
    New-Item -ItemType Directory $source | Out-Null
    $data = New-Object byte[] (2MB)
    [Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($data)
    [IO.File]::WriteAllBytes("$source\sample.bin",$data)
    $torrent = "$save\sample file.torrent"
    & $nox create "$source\sample.bin" --private --v1 -o $torrent | Out-Null
    if ($LASTEXITCODE) { throw 'Fixture creation failed.' }
    $seed = Start-Process $nox -WindowStyle Hidden -PassThru -ArgumentList (
        'add "{0}" --save "{1}" --state-dir "{1}\state" --seed --no-update-check --listen 127.0.0.1:38093 --seconds 100 --ul-limit 128' -f $torrent,$source)
    try {
        $app = Get-AppxPackage -Name Rookparcel.Prototype
        $appId = "$($app.PackageFamilyName)!Rookparcel"
        $null = [Activation]::Launch($appId, ('{0} --shell "{1}"' -f $arguments,$torrent))
        $resumed = $false
        for ($i=0; $i -lt 100; $i++) {
            Start-Sleep -Milliseconds 500
            $row = Invoke-RestMethod -WebSession $session "$base/torrents/info" | ForEach-Object { $_ } | Where-Object name -eq 'sample.bin'
            if ($row -and $row.progress -eq 1) { break }
            if ($row -and !$resumed -and $row.progress -gt 0) {
                Stop-Client
                Start-Client $false
                Read-Library 'Partial transfer reopened in plain client' @($row.hash)
                $restored = Invoke-RestMethod -WebSession $session "$base/torrents/info" | ForEach-Object { $_ } | Where-Object name -eq 'sample.bin'
                if ($restored.progress -lt $row.progress) { throw 'Partial progress lost.' }
                if ($restored.progress -ge 1) { throw 'Transfer finished before resume could be tested.' }
                Write-Host "Restored $Transport transfer at $($restored.progress)"
                $resumed = $true
            }
            if ($row -and $i % 6 -eq 0) {
                Invoke-WebRequest -UseBasicParsing -WebSession $session -Method Post "$base/torrents/addPeers" -Body @{hashes=$row.hash;peers='127.0.0.1:38093'} | Out-Null
            }
        }
        if (!$row) { throw 'File activation failed.' }
        if (!$resumed) { throw 'No partial transfer observed.' }
        if ($row.progress -ne 1) { throw "Transfer stalled ($($row.state))." }
        $script:expectedHash = (Get-FileHash "$source\sample.bin").Hash
        return $row.hash
    } finally {
        if (!$seed.HasExited) { Stop-Process -Id $seed.Id -Force; $seed.WaitForExit() }
    }
}
$active = $false
$failed = $false
$client = $null
$a = [guid]::NewGuid().ToString('N') + '00000001'
$b = [guid]::NewGuid().ToString('N') + '00000002'
New-Item -ItemType Directory $profileDir,$save | Out-Null
try {
    $off = if ($Transport -eq 'tcp') { 'utp' } else { 'tcp' }
    @("lt.enable_outgoing_$off=false","lt.enable_incoming_$off=false",
      'ui.setup_guide_seen=1','ui.show_add_dialog=0',"ui.whats_new_seen=$((Get-Item $plain).VersionInfo.FileVersion)",'update.check=0','ui.check_assoc=0',
      'lt.enable_dht=false','lt.enable_lsd=false','lt.enable_upnp=false','lt.enable_natpmp=false',
      'lt.listen_interfaces=127.0.0.1:38092',"dir.download=$save",
      'webui.enabled=1','webui.username=admin',"webui.password=$hash",
      'webui.listen=127.0.0.1:38091','webui.https=0') | Set-Content -Encoding UTF8 "$profileDir\rookparcel.ini"
    Add-AppxPackage -Path $files[0].FullName
    $app = Get-AppxPackage -Name Rookparcel.Prototype
    if (!$app) { throw 'Installation failed.' }
    $xml = Get-AppxPackageManifest $app
    $extensions = $xml.Package.Applications.Application.Extensions.Extension
    $categories = $extensions.Category
    foreach ($kind in 'windows.protocol','windows.fileTypeAssociation','windows.startupTask') {
        if ($kind -notin $categories) { throw "Missing $kind" }
    }
    $shell = '--shell "%1"'
    if ($extensions.Protocol.Parameters -ne $shell -or $extensions.FileTypeAssociation.Parameters -ne $shell) {
        throw 'Missing shell argument boundary.'
    }
    $startup = $extensions | Where-Object Category -eq 'windows.startupTask'
    if ($startup.StartupTask.Enabled -ne 'false' -or $startup.Parameters -ne '--minimized') {
        throw 'Incorrect startup registration.'
    }
    Write-Host "Installed $($app.Version) with $categories"
    if (!$PackageFirst) {
        Start-Client $false
        Add-Magnet $a
        Read-Library 'Unpackaged baseline' @($a)
        Stop-Client
    }
    Start-Client $true
    if ($PackageFirst) {
        $null = [Activation]::Launch("$($app.PackageFamilyName)!Rookparcel","$arguments --shell magnet:?xt=urn:btih:$a")
    }
    Read-Library 'First package launch' @($a)
    $second = Start-Process $plain -ArgumentList $arguments -PassThru
    if (!$second.WaitForExit(10000)) {
        Stop-Process -Id $second.Id -Force
        throw 'Second writer was not excluded.'
    }
    if ($client.HasExited) { throw 'First writer exited.' }
    Write-Host 'Second writer excluded'
    Add-Magnet $b
    $expected = @($a,$b)
    if ($Transfer) { $expected += Test-Transfer }
    Read-Library 'Library after add' $expected
    Stop-Client
    if ($Transfer) {
        if ((Get-FileHash "$save\sample.bin").Hash -ne $expectedHash) { throw 'Hash mismatch.' }
        Write-Host '2 MiB loopback transfer passed SHA-256'
    }
    # Small libraries are journal-only until the first compaction.
    foreach ($leaf in 'state\resume.log','state\metadata.pack','rookparcel.ini') {
        if (!(Test-Path (Join-Path $profileDir $leaf))) {
            Write-Warning "Missing outside the package: $leaf"
            $failed = $true
        } else { Write-Host "Visible outside package: $leaf" }
    }
    Start-Client $false
    Read-Library 'Before upgrade, unpackaged' $expected
    Stop-Client
    Add-AppxPackage -Path $files[1].FullName
    $next = Get-AppxPackage -Name Rookparcel.Prototype
    if ([version]$next.Version -le [version]$app.Version) { throw 'Upgrade failed.' }
    Start-Client $true $true
    Read-Library "Upgraded to $($next.Version)" $expected
    Stop-Client
    Remove-AppxPackage $next.PackageFullName
    if (Get-AppxPackage -Name Rookparcel.Prototype) { throw 'Removal failed.' }
    Start-Client $false
    Read-Library 'After uninstall, unpackaged' $expected
    Stop-Client
    if ($Transfer -and (Get-FileHash "$save\sample.bin").Hash -ne $expectedHash) { throw 'Lost download.' }
    if ($failed) { throw 'Shared library check failed.' }
} finally {
    if ($active) { try { Stop-Client } catch { Write-Warning $_ } }
    if ($client -and !$client.HasExited) { Stop-Process -Id $client.Id -Force }
    Get-AppxPackage -Name Rookparcel.Prototype | Remove-AppxPackage
    Remove-Item -LiteralPath $profileDir,$save -Recurse -Force
}
