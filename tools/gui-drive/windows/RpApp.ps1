# Rookparcel-specific helpers for the hand checks, on top of RpUia.psm1. Dot-source it:
#   . "$PSScriptRoot\RpApp.ps1"
# It starts and stops Rookparcel (the plain exe or the installed Store package), seeds a test
# profile, reads the torrent list through the hosted Web UI (loopback only) and drives the
# windows through RpUia. Nothing here touches the network beyond 127.0.0.1.
Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'
Import-Module "$PSScriptRoot\RpUia.psm1" -Force -DisableNameChecking

# ---- Where things are (override with environment variables before dot-sourcing)

$Xos = if ($env:RP_XOS) { $env:RP_XOS } else { 'C:\xos' }   # the shared test set, copied in
$XosTorrents = "$Xos\torrents"                                 # single, folder, small .torrent
$XosData = "$Xos\data"                                         # their complete data, pristine
$XosDl = "$Xos\dl"                                             # the download folder the torrents use
$XosOut = "$Xos\out"                                           # zips, reports, screenshots
$Exe = if ($env:RP_EXE) { $env:RP_EXE } else { 'C:\rp\target\release\rookparcel.exe' }
$AppData = "$env:APPDATA\Rookparcel"
$WebPort = 38091
$WebPass = 'xos-hand-check'        # the seeded Web UI password (a throwaway test value)
$Hashes = @{}
foreach ($l in (Get-Content "$Xos\hashes.txt")) { $n, $h = $l -split '\s+'; $Hashes[$n] = $h }
New-Item -ItemType Directory -Force $XosOut | Out-Null

# ---- The Store package

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
[ComImport, Guid("45BA127D-10A8-46EA-8AB7-56EA9078943C")]
class RpActivationManager {}
[ComImport, Guid("2E941141-7F97-4756-BA1D-9DECDE894A3D"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IRpActivationManager {
    void ActivateApplication([MarshalAs(UnmanagedType.LPWStr)] string app,
        [MarshalAs(UnmanagedType.LPWStr)] string args, uint options, out uint pid);
}
public static class RpActivation {
    [DllImport("kernel32.dll", CharSet=CharSet.Unicode, ExactSpelling=true)]
    static extern int GetPackageFullName(IntPtr process, ref uint n, System.Text.StringBuilder text);
    public static string Package(IntPtr handle) {
        uint n = 256;
        var name = new System.Text.StringBuilder((int)n);
        int error = GetPackageFullName(handle, ref n, name);
        if (error == 15700) return "";
        if (error != 0) throw new System.ComponentModel.Win32Exception(error);
        return name.ToString();
    }
    public static uint Launch(string app, string args) {
        uint pid;
        ((IRpActivationManager)new RpActivationManager()).ActivateApplication(app, args, 0, out pid);
        return pid;
    }
}
'@ -ErrorAction SilentlyContinue

function Get-RpStorePackage { Get-AppxPackage -Name 'Rookparcel.Prototype' -ErrorAction SilentlyContinue }

function Get-RpStoreFolder {
    <# The Store copy's private Rookparcel folder: %LOCALAPPDATA%\Packages\<family>\LocalCache\Roaming\Rookparcel. #>
    $p = Get-RpStorePackage
    if (-not $p) { return $null }
    "$env:LOCALAPPDATA\Packages\$($p.PackageFamilyName)\LocalCache\Roaming\Rookparcel"
}

# ---- Profiles

function New-RpWebHash([string]$Password) {
    $salt = [guid]::NewGuid().ToByteArray()
    $kdf = New-Object Security.Cryptography.Rfc2898DeriveBytes($Password, $salt, 100000, [Security.Cryptography.HashAlgorithmName]::SHA256)
    $hex = { param($b) [BitConverter]::ToString($b).Replace('-', '').ToLowerInvariant() }
    $h = 'pbkdf2-sha256:100000:' + (& $hex $salt) + ':' + (& $hex $kdf.GetBytes(32))
    $kdf.Dispose()
    $h
}

function Write-RpSeed {
    <# A test profile's rookparcel.ini in $Dir (made if missing): no Setup Guide or What's New, no
       DHT/LSD/UPnP, loopback only, the downloads in $XosDl, no Add dialog, and the Web UI on
       127.0.0.1:$WebPort with $WebPass unless -NoWeb. Keeps lines already there unless -Fresh. #>
    param([Parameter(Mandatory)][string]$Dir, [switch]$NoWeb, [switch]$Fresh, [int]$Listen = 38092, [int]$Port = $WebPort)
    New-Item -ItemType Directory -Force $Dir | Out-Null
    $ini = Join-Path $Dir 'rookparcel.ini'
    $ver = (Get-Item $Exe).VersionInfo.FileVersion
    $seed = [ordered]@{
        'ui.setup_guide_seen' = '1'; 'ui.show_add_dialog' = '0'; 'ui.whats_new_seen' = $ver; 'update.check' = '0'
        'ui.check_assoc' = '0'; 'lt.enable_dht' = 'false'; 'lt.enable_lsd' = 'false'; 'lt.enable_upnp' = 'false'
        'lt.enable_natpmp' = 'false'; 'lt.listen_interfaces' = "127.0.0.1:$Listen"; 'dir.download' = $XosDl
    }
    if (-not $NoWeb) {
        $seed['webui.enabled'] = '1'; $seed['webui.username'] = 'admin'; $seed['webui.password'] = (New-RpWebHash $WebPass)
        $seed['webui.listen'] = "127.0.0.1:$Port"; $seed['webui.https'] = '0'
    }
    $lines = @()
    if ((Test-Path $ini) -and -not $Fresh) {
        # check.guard records the network settings Rookparcel last saw: changed outside it, the
        # transfers are held until the user confirms (D70). A seeded file has none, like a new one.
        $lines = @(Get-Content -Encoding UTF8 $ini | Where-Object { $k = ($_ -split '=', 2)[0].Trim(); -not $seed.Contains($k) -and $k -notlike 'check.*' })
    }
    $lines += @($seed.GetEnumerator() | ForEach-Object { "$($_.Key)=$($_.Value)" })
    [IO.File]::WriteAllLines($ini, [string[]]$lines, (New-Object Text.UTF8Encoding($false)))
}

function Reset-RpData {
    <# The download folder as the test set has it (a fresh copy of $XosData). #>
    if (Test-Path $XosDl) { Remove-Item -Recurse -Force $XosDl }
    Copy-Item -Recurse $XosData $XosDl
}

# ---- Starting and stopping

function Get-RpMainWindow([int]$ProcessId, [int]$TimeoutSec = 30) {
    try {
        Wait-RpUntil -TimeoutSec $TimeoutSec -What "Rookparcel's main window (pid $ProcessId)" -Condition {
            Get-RpTopWindows -ProcessId $ProcessId | Where-Object { $_.ClassName -like 'RookparcelMainWnd*' -or $_.ClassName -eq 'RookparcelRemoteWnd' } | Select-Object -First 1
        }
    } catch {
        $seen = @(Get-RpTopWindows | Where-Object { $_.ClassName -like 'Rookparcel*' -or $_.Name -like 'Rookparcel*' } | ForEach-Object { "$_ pid=$($_.ProcessId)" })
        throw "$($_.Exception.Message); windows now: $($seen -join '; ')"
    }
}

function Start-Rp {
    <# Starts Rookparcel (-Store: the installed package through the desktop activation API) with
       $Arguments; returns @{ Process; Window } once its main window is there (-NoWindow: once
       the process runs). #>
    param([string]$Arguments = '', [switch]$Store, [switch]$NoWindow, [string]$ExePath = $Exe)
    if ($Store) {
        $p = Get-RpStorePackage
        if (-not $p) { throw 'The Store package is not installed' }
        $procId = [RpActivation]::Launch("$($p.PackageFamilyName)!Rookparcel", $Arguments)
        $proc = Get-Process -Id $procId
    } elseif ($Arguments) {
        $proc = Start-Process $ExePath -ArgumentList $Arguments -PassThru
    } else {
        $proc = Start-Process $ExePath -PassThru
    }
    if ($NoWindow) { return [pscustomobject]@{ Process = $proc; Window = $null } }
    $w = Get-RpMainWindow $proc.Id
    [pscustomobject]@{ Process = $proc; Window = $w }
}

function Stop-Rp {
    <# File > Exit in $App's window, then waits for the process to end (-Kill after the wait). #>
    param([Parameter(Mandatory)]$App, [int]$TimeoutSec = 30)
    if ($App.Process.HasExited) { return }
    try { Invoke-RpMenu $App.Window @('File', 'Exit') } catch { Write-Host "  (File > Exit: $_; closing the window)"; [RpNative]::PostMessageW($App.Window.Handle, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
    if (-not $App.Process.WaitForExit($TimeoutSec * 1000)) {
        Write-Host "  Rookparcel $($App.Process.Id) did not exit in $TimeoutSec s: killed"
        Stop-Process -Id $App.Process.Id -Force
        $App.Process.WaitForExit(10000) | Out-Null
    }
}

function Stop-RpAll {
    Get-Process rookparcel -ErrorAction SilentlyContinue | Stop-Process -Force
    Start-Sleep -Milliseconds 500
}

# ---- The Web UI (loopback): reading the list, and the setup steps that are not under test

function Connect-RpWeb([int]$Port = $WebPort, [int]$TimeoutSec = 30) {
    $s = New-Object Microsoft.PowerShell.Commands.WebRequestSession
    Wait-RpUntil -TimeoutSec $TimeoutSec -What "the Web UI on $Port" -Condition {
        try {
            $r = Invoke-WebRequest -UseBasicParsing -WebSession $s -Method Post "http://127.0.0.1:$Port/api/v2/auth/login" -Body @{ username = 'admin'; password = $WebPass } -TimeoutSec 5
            $r.Content.Trim() -eq 'Ok.'
        } catch { $false }
    } | Out-Null
    [pscustomobject]@{ Session = $s; Base = "http://127.0.0.1:$Port/api/v2" }
}

function Invoke-RpWeb($Web, [string]$Path, [hashtable]$Body) {
    if ($Body) { return (Invoke-WebRequest -UseBasicParsing -WebSession $Web.Session -Method Post "$($Web.Base)/$Path" -Body $Body).Content }
    Invoke-RestMethod -WebSession $Web.Session "$($Web.Base)/$Path"
}

function Get-RpTorrents($Web) { @(Invoke-RpWeb $Web 'torrents/info' | ForEach-Object { $_ }) }

function Wait-RpComplete {
    <# Waits until every hash in $Want is in the list at 100 % (after its check). Returns the rows;
       on a timeout the error names each torrent's progress and state. #>
    param($Web, [string[]]$Want, [int]$TimeoutSec = 120)
    try {
        Wait-RpUntil -TimeoutSec $TimeoutSec -PollMs 1000 -What "torrents at 100 %" -Condition {
            $rows = Get-RpTorrents $Web
            $ok = $true
            foreach ($h in $Want) {
                $r = $rows | Where-Object hash -eq $h
                if (-not $r -or $r.progress -lt 1 -or $r.state -like 'checking*' -or $r.state -like '*metaDL*') { $ok = $false }
            }
            if ($ok) { , $rows } else { $null }
        }
    } catch {
        $now = @(Get-RpTorrents $Web | ForEach-Object { "$($_.name)=$([math]::Round($_.progress * 100, 1))%/$($_.state)" })
        throw "$($_.Exception.Message): $($now -join ', ')"
    }
}

function Wait-RpSettled {
    <# Waits until every hash in $Want is in the list, none is checking and every running one is
       at 100 % (a stopped one may be at less: Test-RpTestState says so). Returns the rows. #>
    param($Web, [string[]]$Want, [int]$TimeoutSec = 120)
    try {
        Wait-RpUntil -TimeoutSec $TimeoutSec -PollMs 1000 -What 'the torrents to settle' -Condition {
            $rows = Get-RpTorrents $Web
            $ok = $true
            foreach ($h in $Want) {
                $r = $rows | Where-Object hash -eq $h
                if (-not $r -or $r.state -like 'checking*' -or $r.state -like 'queuedForChecking*' -or $r.state -like '*metaDL*' -or
                    ($r.progress -lt 1 -and $r.state -notmatch 'stopped|paused')) { $ok = $false }
            }
            if ($ok) { , $rows } else { $null }
        }
    } catch {
        $now = @(Get-RpTorrents $Web | ForEach-Object { "$($_.name)=$([math]::Round($_.progress * 100, 1))%/$($_.state)" })
        throw "$($_.Exception.Message): $($now -join ', ')"
    }
}

function Add-RpTestTorrents {
    <# Adds the three test torrents as a user does when opening .torrent files (the exe with the
       file; no Add dialog in the seeded profile), labels 'folder' as xos-label and stops 'small'. #>
    param([Parameter(Mandatory)]$App, [Parameter(Mandatory)]$Web, [switch]$Store, [string]$Arguments = '')
    foreach ($n in 'single', 'folder', 'small') {
        $f = "$XosTorrents\$n.torrent"
        if ($Store) {
            $p = Get-RpStorePackage
            [RpActivation]::Launch("$($p.PackageFamilyName)!Rookparcel", ("$Arguments --shell `"$f`"").Trim()) | Out-Null
        } else {
            Start-Process $Exe -ArgumentList ("$Arguments `"$f`"").Trim() -Wait
        }
    }
    $rows = Wait-RpComplete $Web $Hashes.Values 120
    Invoke-RpWeb $Web 'torrents/createCategory' @{ category = 'xos-label'; savePath = '' } | Out-Null
    Invoke-RpWeb $Web 'torrents/setCategory' @{ hashes = $Hashes.folder; category = 'xos-label' } | Out-Null
    Invoke-RpWeb $Web 'torrents/stop' @{ hashes = $Hashes.small } | Out-Null
    Start-Sleep 2
    Get-RpTorrents $Web
}

function Test-RpTestState {
    <# The three torrents at 100 %, 'folder' labelled xos-label, 'small' stopped. Returns a text of
       what differs, empty when all is right. #>
    param([Parameter(Mandatory)]$Rows, [string[]]$Names = @('single', 'folder', 'small'), [switch]$NoState)
    $bad = @()
    foreach ($n in $Names) {
        $r = $Rows | Where-Object hash -eq $Hashes[$n]
        if (-not $r) { $bad += "$n missing"; continue }
        if ($r.progress -lt 1) { $bad += "$n at $([math]::Round($r.progress * 100, 1)) %" }
        if ($NoState) { continue }
        if ($n -eq 'folder' -and $r.category -ne 'xos-label') { $bad += "folder's label is '$($r.category)'" }
        if ($n -eq 'small' -and $r.state -notmatch 'stopped|paused') { $bad += "small is $($r.state), not stopped" }
        if ($n -ne 'small' -and $r.state -match 'stopped|paused') { $bad += "$n is stopped" }
    }
    $bad -join '; '
}

# ---- The windows under test

function Get-RpLoggerLines {
    <# The Logger tab's lines in $Window (the tab is picked first). #>
    param([Parameter(Mandatory)]$Window)
    $tab = Find-RpControl -Parent $Window -ControlType TabItem -Name 'Logger' -TimeoutSec 5
    Select-RpOption $tab
    Start-Sleep -Milliseconds 500
    $lists = Find-RpControl -Parent $Window -ClassName 'SysListView32' -All -TimeoutSec 5
    $lines = @()
    foreach ($l in $lists) {
        try {
            if ($l.IsOffscreen) { continue }
            $rows = @(Get-RpListRows $l)
            if ($rows | Where-Object { ($_ -join ' ') -match '^\[\d\d:\d\d:\d\d\] ' }) { $lines += @($rows | ForEach-Object { $_ -join ' ' }) }
        } catch { }
    }
    $lines
}

function Export-RpBackup {
    <# File > Export/Import > Export Backup... in $App's window: ticks or clears "Include passwords
       and keys", Save..., types $Path, and returns the closing message's text. #>
    param([Parameter(Mandatory)]$App, [Parameter(Mandatory)][string]$Path, [switch]$Secrets, [string]$Shot)
    if (Test-Path $Path) { Remove-Item -Force $Path }
    Invoke-RpMenu $App.Window @('File', 'Export/Import', 'Export Backup...')
    $dlg = Wait-RpWindow -ProcessId $App.Process.Id -Title 'Export Backup'
    if ($Shot) { Save-RpScreenshot $dlg $Shot }
    $box = Find-RpControl -Parent $dlg -ControlType CheckBox -Name 'Include passwords and keys'
    Set-RpCheck $box -Off:(-not $Secrets)
    Push-RpButton $dlg 'Save'
    Complete-RpFileDialog -ProcessId $App.Process.Id -Title 'Save Backup As' -Path $Path -Overwrite
    $msg = Wait-RpMessageBox -ProcessId $App.Process.Id -TimeoutSec 60
    $text = $msg.Text
    Close-RpMessageBox $msg 'OK'
    $text
}

function Open-RpImport {
    <# File > Export/Import > Import Backup...: the wizard's window. #>
    param([Parameter(Mandatory)]$App)
    Invoke-RpMenu $App.Window @('File', 'Export/Import', 'Import Backup...')
    Wait-RpWindow -ProcessId $App.Process.Id -Title 'Import Backup'
}

function Get-RpWizardPage {
    <# The wizard page's texts (headings, notes, options, the report), joined by new lines. #>
    param([Parameter(Mandatory)]$Wizard)
    Get-RpAllText $Wizard
}

function Select-RpWizardOption {
    param([Parameter(Mandatory)]$Wizard, [Parameter(Mandatory)][string]$Name, [switch]$Like)
    $o = Find-RpControl -Parent $Wizard -ControlType RadioButton -Name $Name -Like:$Like
    Select-RpOption $o
}

function Open-RpImportZip {
    <# In the wizard: "A backup file (.zip)", Next, the Open dialog with $Zip. Returns 'opened'
       (the about page), 'refused' (the report page) or the error box's text. #>
    param([Parameter(Mandatory)]$App, [Parameter(Mandatory)]$Wizard, [Parameter(Mandatory)][string]$Zip, [switch]$ViaChoose)
    if ($ViaChoose) {
        Push-RpButton $Wizard 'Choose the Backup'
    } else {
        Select-RpWizardOption $Wizard 'A backup file (.zip)'
        Push-RpButton $Wizard 'Next >'
    }
    Complete-RpFileDialog -ProcessId $App.Process.Id -Title 'Open Backup' -Path $Zip
    Wait-RpUntil -TimeoutSec 30 -What 'the next wizard page' -Condition {
        if (Find-RpControl -Parent $Wizard -Name 'Copy Report' -ControlType Button -TimeoutSec 0) {
            $next = Find-RpControl -Parent $Wizard -Name 'Next >' -ControlType Button -TimeoutSec 0
            if ($next -and -not $next.IsEnabled) { return 'refused' }
        }
        if (Find-RpControl -Parent $Wizard -Name 'Made by Rookparcel' -Like -ControlType Text -TimeoutSec 0) { return 'opened' }
        try { $m = Wait-RpMessageBox -ProcessId $App.Process.Id -TimeoutSec 1; $t = $m.Text; Close-RpMessageBox $m 'OK'; return "box: $t" } catch { }
        $null
    }
}

function Complete-RpImport {
    <# From the about page on: Next; on the folders page each row's 'On this computer' set from
       $Map (backup folder -> folder here); a row not in it keeps its answer, or with -MapRest
       gets that folder when it is not a Windows path; Next; the way
       ('Add', 'New', 'Replace'; -Name for New); Import; Yes. Returns the pages' texts and the
       question asked. #>
    param([Parameter(Mandatory)]$App, [Parameter(Mandatory)]$Wizard, [Parameter(Mandatory)][ValidateSet('Add', 'New', 'Replace')][string]$How,
          [string]$Name, [hashtable]$Map = @{}, [string]$MapRest, [string]$ShotDir)
    $log = [ordered]@{}
    $log.About = Get-RpWizardPage $Wizard
    Push-RpButton $Wizard 'Next >'
    $page = Wait-RpUntil -TimeoutSec 10 -What 'the folders or way page' -Condition {
        if (Find-RpControl -Parent $Wizard -Name 'How should it be imported?' -ControlType Text -TimeoutSec 0) { return 'how' }
        if (Find-RpControl -Parent $Wizard -Name 'In the backup' -ControlType Text -TimeoutSec 0) { return 'paths' }
        $null
    }
    if ($page -eq 'paths') {
        $log.Paths = Get-RpWizardPage $Wizard
        if ($ShotDir) { Save-RpScreenshot $Wizard "$ShotDir\paths.png" }
        $rows = @()
        for ($r = 0; $r -lt 64; $r++) {
            $from = Find-RpControl -Parent $Wizard -AutomationId ([string](2000 + 5 * $r)) -TimeoutSec 0
            if (-not $from) { break }
            $rows += [pscustomobject]@{ Row = $r; From = (Get-RpText $from); To = (Find-RpControl -Parent $Wizard -AutomationId ([string](2001 + 5 * $r)) -TimeoutSec 0) }
        }
        foreach ($row in $rows) {
            $hit = $false
            foreach ($k in $Map.Keys) {
                if ($row.From.TrimEnd('\', '/') -eq $k.TrimEnd('\', '/')) { Set-RpText $row.To $Map[$k]; $hit = $true }
            }
            if (-not $hit -and $MapRest -and $row.From -notmatch '^[A-Za-z]:\\') { Set-RpText $row.To $MapRest }
        }
        $log.Rows = ($rows | ForEach-Object { "$($_.From) -> $(Get-RpText $_.To)" }) -join "`n"
        Push-RpButton $Wizard 'Next >'
        Wait-RpUntil -TimeoutSec 10 -What 'the way page' -Condition {
            if (Find-RpControl -Parent $Wizard -Name 'How should it be imported?' -ControlType Text -TimeoutSec 0) { return $true }
            try { $m = Wait-RpMessageBox -ProcessId $App.Process.Id -TimeoutSec 1; $t = $m.Text; Close-RpMessageBox $m 'OK'; throw "folders refused: $t" } catch [System.Management.Automation.RuntimeException] { if ("$_" -like 'folders refused*') { throw } }
            $null
        } | Out-Null
    }
    $label = @{ Add = 'Add its torrents to this list'; New = 'Make a new profile from it'; Replace = 'Replace this profile with it' }[$How]
    Select-RpWizardOption $Wizard $label
    if ($How -eq 'New') {
        $edit = Find-RpControl -Parent $Wizard -AutomationId '1008'
        Wait-RpUntil -TimeoutSec 5 -What 'the name box enabled' -Condition { $edit.IsEnabled } | Out-Null
        Set-RpText $edit $Name
    }
    $log.How = Get-RpWizardPage $Wizard
    if ($ShotDir) { Save-RpScreenshot $Wizard "$ShotDir\how.png" }
    Push-RpButton $Wizard 'Import'
    $q = Wait-RpMessageBox -ProcessId $App.Process.Id -TimeoutSec 10
    $log.Question = $q.Text
    Close-RpMessageBox $q 'Yes'
    $log
}

# ---- First start, processes, profiles

function Complete-RpFirstRun {
    <# A first start with no settings: the Setup Guide gets $XosDl as the download folder and
       Finish; any other box that comes up then is answered with OK/Close. Returns the main window. #>
    param([Parameter(Mandatory)]$Process, [int]$TimeoutSec = 30)
    $guide = $null
    try { $guide = Wait-RpWindow -ProcessId $Process.Id -Title 'Setup Guide' -TimeoutSec $TimeoutSec } catch { }
    if ($guide) {
        Set-RpText (Find-RpControl -Parent $guide -AutomationId '1010' -ControlType Edit) $XosDl
        Push-RpButton $guide 'Finish'
        Wait-RpWindowGone $guide 15
    }
    $main = Get-RpMainWindow $Process.Id
    Start-Sleep 2
    foreach ($box in @(Get-RpMessageBoxes $Process.Id)) {
        if (-not $box) { continue }
        Write-Host "  first start also showed: $($box.Title): $($box.Text)"
        $b = @('OK', 'Close', 'No') | Where-Object { $box.Buttons -contains $_ } | Select-Object -First 1
        if ($b) { Close-RpMessageBox $box $b }
    }
    $main
}

function Get-RpCommandLines {
    <# Rookparcel's processes now: Id and CommandLine. #>
    @(Get-CimInstance Win32_Process -Filter "Name='rookparcel.exe'" | ForEach-Object { [pscustomobject]@{ Id = [int]$_.ProcessId; CommandLine = $_.CommandLine } })
}

function Wait-RpProcess {
    <# A new Rookparcel process (not in -Not) whose command line matches -Like; returns @{ Process; Window }. #>
    param([string]$Like = '*', [int[]]$Not = @(), [int]$TimeoutSec = 60, [switch]$NoWindow)
    $c = Wait-RpUntil -TimeoutSec $TimeoutSec -PollMs 100 -What "a Rookparcel process like '$Like'" -Condition {
        Get-RpCommandLines | Where-Object { $Not -notcontains $_.Id -and $_.CommandLine -like $Like } | Select-Object -First 1
    }
    $p = Get-Process -Id $c.Id
    if ($NoWindow) { return [pscustomobject]@{ Process = $p; Window = $null; CommandLine = $c.CommandLine } }
    [pscustomobject]@{ Process = $p; Window = (Get-RpMainWindow $p.Id 60); CommandLine = $c.CommandLine }
}

function New-RpEmptyProfile {
    <# The default profile made empty: a seeded rookparcel.ini only. #>
    param([string]$Dir = $AppData, [int]$Port = $WebPort, [int]$Listen = 38092)
    Stop-RpAll
    if (Test-Path $Dir) { Remove-Item -Recurse -Force $Dir }
    Write-RpSeed -Dir $Dir -Fresh -Port $Port -Listen $Listen
}

function Save-RpBaseline {
    <# The default profile with the three torrents (added, checked, labelled, one stopped), kept in
       $Xos\baseline for Restore-RpBaseline. #>
    New-RpEmptyProfile
    Reset-RpData
    $app = Start-Rp
    $web = Connect-RpWeb
    $rows = Add-RpTestTorrents -App $app -Web $web
    $bad = Test-RpTestState $rows
    Stop-Rp $app
    if ($bad) { throw "Baseline: $bad" }
    if (Test-Path "$Xos\baseline") { Remove-Item -Recurse -Force "$Xos\baseline" }
    Copy-Item -Recurse $AppData "$Xos\baseline"
}

function Restore-RpBaseline {
    Stop-RpAll
    if (-not (Test-Path "$Xos\baseline")) { Save-RpBaseline; return }
    if (Test-Path $AppData) { Remove-Item -Recurse -Force $AppData }
    Copy-Item -Recurse "$Xos\baseline" $AppData
}

function Get-RpFingerprint {
    <# The profile's files (relative name, size, SHA-256) as one text: equal texts, nothing changed
       (the lock left out). #>
    param([string]$Dir = $AppData)
    # the lock is held open by the running copy and says nothing about the profile
    @(Get-ChildItem -Recurse -File $Dir | Where-Object Name -ne 'rookparcel.lock' | Sort-Object FullName | ForEach-Object {
        $h = try { (Get-FileHash $_.FullName -ErrorAction Stop).Hash } catch { 'unreadable' }
        '{0} {1} {2}' -f $_.FullName.Substring($Dir.Length), $_.Length, $h
    }) -join "`n"
}

# ---- Zips

Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem

function Read-RpZip {
    <# A zip's entries: name -> text (UTF-8), for the small text and binary files of a backup. #>
    param([Parameter(Mandatory)][string]$Path)
    $out = [ordered]@{}
    $z = [IO.Compression.ZipFile]::OpenRead($Path)
    try {
        foreach ($e in $z.Entries) {
            $r = New-Object IO.StreamReader($e.Open(), [Text.Encoding]::UTF8)
            try { $out[$e.FullName] = $r.ReadToEnd() } finally { $r.Dispose() }
        }
    } finally { $z.Dispose() }
    $out
}

function Edit-RpZipEntry {
    <# Copies $Zip to $Out with entry $Name's text changed by $Change (a script block given the text). #>
    param([string]$Zip, [string]$Out, [string]$Name, [scriptblock]$Change)
    Copy-Item -Force $Zip $Out
    $z = [IO.Compression.ZipFile]::Open($Out, 'Update')
    try {
        $e = $z.GetEntry($Name)
        $r = New-Object IO.StreamReader($e.Open(), [Text.Encoding]::UTF8)
        $text = $r.ReadToEnd(); $r.Dispose()
        $e.Delete()
        $n = $z.CreateEntry($Name)
        $w = New-Object IO.StreamWriter($n.Open(), (New-Object Text.UTF8Encoding($false)))
        $w.Write((& $Change $text)); $w.Dispose()
    } finally { $z.Dispose() }
}

function Get-RpIniValue([string]$Text, [string]$Key) {
    foreach ($l in ($Text -split "`r?`n")) { if ($l -match "^\s*$([regex]::Escape($Key))\s*=(.*)$") { return $Matches[1] } }
    $null
}

function Get-RpWizardReport($Wizard) {
    # a multi-line edit: UIA calls it a Document
    $e = Find-RpControl -Parent $Wizard -AutomationId '1002' -TimeoutSec 5
    Get-RpText $e
}
