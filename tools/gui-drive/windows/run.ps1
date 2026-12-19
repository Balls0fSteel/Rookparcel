# Runs the D109 hand checks in the logged-on desktop session and prints PASS/FAIL lines, then
# a summary; the exit code is the number of FAIL lines. In the desktop session (README.md):
#   powershell -NoProfile -ExecutionPolicy Bypass -File C:\rp\tools\gui-drive\windows\run.ps1 -Checks 1,2,3
# -Checks: 1-7 (docs/work/backup.md), 8a-8d (the Store build, store.ps1). -Fresh makes the
# baseline profile again.
param([string[]]$Checks = @('1', '2', '3', '4', '5', '6', '7'), [switch]$Fresh)
$ErrorActionPreference = 'Stop'
$Checks = @($Checks | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
. "$PSScriptRoot\checks.ps1"
if ($Checks | Where-Object { $_ -like '8*' }) { . "$PSScriptRoot\store.ps1" }
$start = Get-Date
if ($Fresh -and (Test-Path "$Xos\baseline")) { Remove-Item -Recurse -Force "$Xos\baseline" }
foreach ($c in $Checks) {
    Write-Host "== check $c ($(Get-Date -Format HH:mm:ss))"
    & "Test-RpCheck$c"
}
Write-Host "== summary ($([int]((Get-Date) - $start).TotalSeconds) s)"
Get-RpSummary | ForEach-Object { Write-Host $_ }
exit (Get-RpFailed)
