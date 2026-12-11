# audit-all.ps1 -- capture.ps1 -Audit in every language, on several hidden desktops at once.
#
#   powershell.exe -NoProfile -ExecutionPolicy Bypass -File audit-all.ps1 `
#       -ExePath C:\rp\target\debug\rookparcel.exe -WorkDir C:\scratch\audit `
#       -LangDir C:\rp\crates\frontend\lang -RunHidden $HOME\run\run_hidden\run_hidden.ps1
#
# Copies the exe and capture.ps1 into WorkDir first (app1, app2, ...: one portable copy per
# worker, each with its own rookparcel.ini), so a rebuild of the source tree during the run
# changes nothing. Worker N runs every Nth language on desktop <DesktopPrefix>N. Each language
# lands in WorkDir\<code> (audit.txt, capture-log.txt, manifest.txt); at the end
# WorkDir\audit-all.txt holds every finding and WorkDir\audit-summary.txt the count per language
# and the runs that failed. Must run in the logged-on desktop session (run_hidden needs it).
param(
    [Parameter(Mandatory = $true)][string]$ExePath,
    [Parameter(Mandatory = $true)][string]$WorkDir,
    [Parameter(Mandatory = $true)][string]$LangDir,
    [string]$RunHidden = (Join-Path $HOME 'run\run_hidden\run_hidden.ps1'),
    [string]$Capture = (Join-Path $PSScriptRoot 'capture.ps1'),
    [int]$Workers = 2,
    [string]$DesktopPrefix = 'AgentAudit',
    [string[]]$Languages,     # default: every *.lng in LangDir
    [switch]$NoCopy           # reuse the copies already in WorkDir
)
$ErrorActionPreference = 'Stop'
(Get-Process -Id $PID).PriorityClass = 'BelowNormal'

New-Item -ItemType Directory -Force $WorkDir | Out-Null
$cap = Join-Path $WorkDir 'capture.ps1'
if (-not $NoCopy) {
    Copy-Item $Capture $cap -Force
    for ($w = 1; $w -le $Workers; $w++) {
        $d = Join-Path $WorkDir "app$w"
        New-Item -ItemType Directory -Force $d | Out-Null
        Copy-Item $ExePath (Join-Path $d 'rookparcel.exe') -Force
        Set-Content -Path (Join-Path $d 'rookparcel.ini') -Value '' -NoNewline
    }
}
if (-not $Languages) { $Languages = (Get-ChildItem (Join-Path $LangDir '*.lng')).BaseName | Sort-Object }

$procs = @()
for ($w = 1; $w -le $Workers; $w++) {
    $mine = @(for ($i = $w - 1; $i -lt $Languages.Count; $i += $Workers) { $Languages[$i] })
    if (-not $mine) { continue }
    $exe = Join-Path $WorkDir "app$w\rookparcel.exe"
    $wlog = Join-Path $WorkDir "worker$w.log"
    $lines = @('$ErrorActionPreference = ''Continue''')
    foreach ($l in $mine) {
        $lines += "`"[`$(Get-Date -Format HH:mm:ss)] $l`""
        $lines += "& powershell.exe -NoProfile -ExecutionPolicy Bypass -File '$cap' -ExePath '$exe' -OutDir '$(Join-Path $WorkDir $l)' -ResetIni -Language '$l' -Audit -NoShots -SkipMenu -DemoCount 5 -Desktop '$DesktopPrefix$w' -RunHidden '$RunHidden' 2>&1 | Out-Null"
        $lines += "`"  exit `$LASTEXITCODE`""
    }
    $ws = Join-Path $WorkDir "worker$w.ps1"
    Set-Content -Path $ws -Value $lines -Encoding UTF8
    $procs += Start-Process powershell.exe -WindowStyle Hidden -PassThru -RedirectStandardOutput $wlog `
        -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $ws
    Start-Sleep -Seconds 3
}
$procs | Wait-Process

$all = New-Object System.Collections.Generic.List[string]
$sum = New-Object System.Collections.Generic.List[string]
foreach ($l in $Languages) {
    $d = Join-Path $WorkDir $l
    $a = Join-Path $d 'audit.txt'
    $log = Join-Path $d 'capture-log.txt'
    $views = if (Test-Path (Join-Path $d 'manifest.txt')) { @(Get-Content (Join-Path $d 'manifest.txt') | Where-Object { $_ -match '\.png \|' }).Count } else { 0 }
    # capture.ps1 writes no audit.txt when nothing was cut; a run that ended normally logs its stop
    $ended = (Test-Path $log) -and (Select-String -Path $log -Pattern '^stopping pid' -Quiet)
    if (-not (Test-Path $a) -and -not $ended) { $sum.Add("$l | FAILED: no audit.txt, run did not finish | views $views"); continue }
    $f = if (Test-Path $a) { @(Get-Content $a -Encoding UTF8 | Where-Object { $_.Trim() }) } else { @() }
    $all.AddRange([string[]]$f)
    $warn = if (Test-Path $log) { @(Get-Content $log | Where-Object { $_ -match 'nothing opened|did not|not found|leftover|no window' }) -join '; ' } else { 'no log' }
    $sum.Add("$l | $($f.Count) findings | views $views$(if ($warn) { " | $warn" })")
}
$all | Set-Content -Encoding UTF8 (Join-Path $WorkDir 'audit-all.txt')
$sum | Set-Content -Encoding UTF8 (Join-Path $WorkDir 'audit-summary.txt')
$sum
