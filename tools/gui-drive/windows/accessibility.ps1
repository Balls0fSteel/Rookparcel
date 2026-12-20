# Exercise the UIA providers in a disposable portable demo, in the test VM.
# As with run.ps1, this uses keyboard input in the guest's interactive session.
param([Parameter(Mandatory)][string]$Exe)
$ErrorActionPreference = 'Stop'
Import-Module "$PSScriptRoot\RpUia.psm1" -DisableNameChecking
$dir = Join-Path $env:TEMP ("rp-accessibility-" + [guid]::NewGuid())
New-Item -ItemType Directory $dir | Out-Null
$demo = Join-Path $dir 'rookparcel.exe'
Copy-Item $Exe $demo
@('ui.language=en','ui.setup_guide_seen=1','ui.check_assoc=0','update.check=0','ui.details=1') |
    Set-Content -Encoding ASCII "$dir\rookparcel.ini"

function Press-Key([string]$Keys) {
    $id = [uint32]0
    [void][RpNative]::GetWindowThreadProcessId([RpNative]::GetForegroundWindow(), [ref]$id)
    for ($retry = 0; $id -ne $proc.Id -and $retry -lt 3; $retry++) {
        $top = Get-RpTopWindows $proc.Id | Where-Object IsEnabled | Select-Object -First 1
        if ($top) { Set-RpFront $top }
        Start-Sleep -Milliseconds 300
        [void][RpNative]::GetWindowThreadProcessId([RpNative]::GetForegroundWindow(), [ref]$id)
    }
    if ($id -ne $proc.Id) {
        $name = (Get-Process -Id $id -ErrorAction SilentlyContinue).ProcessName
        throw "Demo lost focus before $Keys (foreground process $name)"
    }
    [System.Windows.Forms.SendKeys]::SendWait($Keys)
    Start-Sleep -Milliseconds 250
}

function Audit-Page($Window, [string]$Page) {
    $rows = @(Get-RpAccessibility $Window)
    $missing = @($rows | Where-Object MissingName)
    $ids = ($missing | Where-Object { $_.Id -notlike 'ListViewSubItem-*' } | ForEach-Object { "$($_.Class)#$($_.Id)" }) -join ','
    Write-Host "$Page ($($rows.Count) controls) unnamed $($missing.Count) $ids"
}

# Demo instances do not take forwarded files. Supply the fixture to the
# original mock engine so no real session opens or touches this profile.
$proc = $null
try {
    $fixture = Join-Path $dir 'sample.torrent'
    [IO.File]::WriteAllText($fixture, 'd4:infod6:lengthi1e4:name6:sample12:piece lengthi16384e6:pieces20:01234567890123456789ee', [Text.Encoding]::ASCII)
    $proc = Start-Process $demo -ArgumentList ('--demo 4 "' + $fixture + '"') -PassThru
    $add = Wait-RpWindow -ProcessId $proc.Id -Title 'Add New Torrent*' -TimeoutSec 15
    Audit-Page $add 'Add New Torrent'
    $filter = Find-RpControl $add -AutomationId 117 -ClassName Edit
    if ($filter.Name -ne 'Filter files') { throw 'Missing Add Torrent filter name' }
    (Find-RpControl $add -Name Cancel -ControlType Button).Invoke()
    Wait-RpWindowGone $add -TimeoutSec 15

    $w = Wait-RpUntil -What 'demo window' -Condition {
        Get-RpTopWindows $proc.Id | Where-Object ClassName -Like 'RookparcelMainWnd*' | Select-Object -First 1
    }
    Set-RpFront $w
    Start-Sleep -Milliseconds 600
    $list = Find-RpControl $w -AutomationId 12 -ClassName SysListView32
    $list.Focus()
    Press-Key '{HOME}'
    $tabs = Find-RpControl $w -AutomationId 13 -ControlType Tab
    $general = Find-RpControl $tabs -Name General -ControlType TabItem
    $general.Select()
    $hash = Find-RpControl $w -Name 'Hash:' -ClassName RookparcelGeneralField
    if (!$hash.Value) { throw 'Missing General hash value' }
    $first = $hash.Value
    $list.Focus()
    Press-Key '{DOWN}'
    Wait-RpUntil -What 'a new selection' -Condition {
        $h = Find-RpControl $w -Name 'Hash:' -ClassName RookparcelGeneralField -TimeoutSec 0
        $h -and $h.Value -and ($h.Value -ne $first)
    } | Out-Null
    $tabs.Focus()
    Press-Key '{TAB}'
    $focus = [RpUiaCore]::Focused()
    if ($focus.ClassName -ne 'RookparcelGeneralField') { throw "Tab focused $focus" }
    Press-Key '{END}'
    $last = [RpUiaCore]::Focused()
    if ($last.ClassName -ne $focus.ClassName -or $last.Handle -eq $focus.Handle) { throw 'End failed' }
    Write-Host 'PASS General values, selection, Tab, End'
    # The native status bar exposes its text on individual pane children.
    $status = Find-RpControl $w -AutomationId 14 -ClassName msctls_statusbar32
    Wait-RpUntil -What 'status bar text' -Condition {
        @($status.Find($true, '', 0, '') | Where-Object { $_.Name -like 'DHT nodes:*' }).Count -gt 0
    } | Out-Null
    foreach ($tab in $tabs.Find($true, '', 50019, '')) {
        $tab.Select()
        Start-Sleep -Milliseconds 250
        Audit-Page $w $tab.Name
        if ($tab.Name -in 'Pieces','Speed') {
            $panel = Find-RpControl $w -ClassName RookparcelPanel -ControlType Image
            if (!$panel.Value) { throw "No summary on $tab" }
        }
    }
    Set-RpFront $w
    Press-Key '^p'
    $prefs = Wait-RpWindow -ProcessId $proc.Id -Title '*Preferences*'
    foreach ($page in $prefs.Find($true, '', 50024, '')) {
        $page.Select()
        Start-Sleep -Milliseconds 200
        Audit-Page $prefs $page.Name
        if ($page.Name -eq 'Scheduler') {
            Set-RpCheck (Find-RpControl $prefs -AutomationId 1801)
            $grid = Find-RpControl $prefs -ClassName RookparcelSchedGrid
            $grid.Focus()
            $before = $grid.Value
            Press-Key '{RIGHT}'
            $after = $grid.Value
            Press-Key ' '
            if (!$before -or !$after -or $before -eq $after -or $after -eq $grid.Value) { throw 'Scheduler did not update' }
            Write-Host 'PASS Scheduler arrow and Space'
        }
        if ($page.Name -eq 'Transfer Cap') {
            $chart = Find-RpControl $prefs -ClassName RookparcelCapChart
            if (!$chart.Value) { throw 'Missing transfer cap summary' }
        }
    }
    Press-Key '{ESC}'
    Wait-RpWindowGone $prefs
    foreach ($case in @(
        @{Keys='^n'; Title='Create New Torrent'},
        @{Keys='^g'; Title='Setup Guide'},
        @{Menu=@('Options','RSS Downloader'); Title='RSS Downloader'},
        @{Menu=@('File','Export/Import','Export Backup'); Title='Export Backup'},
        @{Menu=@('File','Export/Import','Import Backup'); Title='Import Backup'},
        @{Keys='{ENTER}'; Title='Properties*'}
    )) {
        Set-RpFront $w
        $list.Focus()
        if ($case.ContainsKey('Menu')) { Invoke-RpMenu $w $case.Menu } else { Press-Key $case.Keys }
        $dlg = Wait-RpWindow -ProcessId $proc.Id -Title $case.Title -TimeoutSec 5
        Audit-Page $dlg $case.Title
        if ($case.Title -eq 'Create New Torrent') {
            $progress = Find-RpControl $dlg -AutomationId 111 -ClassName msctls_progress32
            if ($progress.Name -ne $case.Title) { throw 'Missing creation progress name' }
        }
        Press-Key '{ESC}'
        Wait-RpWindowGone $dlg -TimeoutSec 5
    }
} finally {
    if ($proc -and !$proc.HasExited) { Stop-Process -Id $proc.Id -Force; $proc.WaitForExit() }
    Remove-Item -Recurse -Force $dir
}
