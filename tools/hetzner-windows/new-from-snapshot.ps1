<#
A Windows test server from the winlab-image snapshot (make-windows-image.ps1): Windows Server 2025
with VS 2022 Build Tools, Rust and Git, on SSH in a few minutes instead of the 20-30 of a fresh
install. Any type with at least the snapshot's disk (cx23 and up); C: grows to the whole disk.
-Type is a list tried in order, each in every location: by default the 16- and 8-core shared
types, since builds and tests spread over the cores and a run that ends sooner costs about the same.

    .\new-from-snapshot.ps1 -TokenFile ~/dev/Hetzner_API_Key.md [-Type cx53,cx43] [-DeadlineHours 4]
    .\remove-windows-vm.ps1 -TokenFile ~/dev/Hetzner_API_Key.md -Id <server id>

SSH as Administrator with -Key (default ~/.ssh/winlab-image); the Administrator password (RDP, the
auto-logon desktop session) is in <key>.password. A self-delete task with the BENCH TOKEN is armed
as in new-windows-vm.ps1. -Update runs `rustup update` before it returns.
#>
param(
    [Parameter(Mandatory)][string]$TokenFile,
    [string[]]$Type = @('cx53', 'cx43', 'cpx51', 'cpx41'),
    [string[]]$Locations = @('nbg1', 'fsn1', 'hel1'),
    [double]$DeadlineHours = 4,
    [string]$Name = "winlab-$(Get-Date -Format yyyyMMdd-HHmm)",
    [string]$Key = (Join-Path $HOME '.ssh/winlab-image'),
    [string]$WorkDir = (Join-Path ([IO.Path]::GetTempPath()) "hetzner-windows-$Name"),
    [switch]$Update
)
$ErrorActionPreference = 'Stop'
# `pwsh -File` passes `-Type cx43,cx53` as one string: split lists on commas.
$Type = @($Type -split ',' | ForEach-Object Trim | Where-Object { $_ })
$Locations = @($Locations -split ',' | ForEach-Object Trim | Where-Object { $_ })
$started = Get-Date
function Say([string]$m) { "{0:HH:mm:ss} +{1,3:n0} min  {2}" -f (Get-Date), ((Get-Date) - $started).TotalMinutes, $m }
function Get-Field([string]$file, [string]$label, [string]$pattern) {
    $m = [regex]::Match((Get-Content -Raw $file), "(?m)^$label\s*($pattern)")
    if (-not $m.Success) { throw "no '$label' in $file" }
    $m.Groups[1].Value
}
$main = Get-Field $TokenFile 'MAIN TOKEN:' '[A-Za-z0-9]{64}'
function Invoke-Hcloud([string]$Method, [string]$Path, $Body) {
    $a = @{ Method = $Method; Uri = "https://api.hetzner.cloud/v1$Path"; Headers = @{ Authorization = "Bearer $main" }
            ContentType = 'application/json' }
    if ($Body) { $a.Body = $Body | ConvertTo-Json -Depth 6 }
    Invoke-RestMethod @a
}
function Wait-Action($action) {
    while ($action.status -eq 'running') { Start-Sleep 2; $action = (Invoke-Hcloud GET "/actions/$($action.id)").action }
    if ($action.status -ne 'success') { throw "action $($action.command) failed: $($action.error.message)" }
}
if (-not (Test-Path $Key)) { throw "no key $Key (make-windows-image.ps1 writes it)" }

$image = (Invoke-Hcloud GET '/images?type=snapshot&label_selector=purpose%3Dwinlab-image').images |
    Sort-Object created | Select-Object -Last 1
if (-not $image) { throw 'no winlab-image snapshot (make one with make-windows-image.ps1)' }
Say "snapshot $($image.id): $($image.description)"

New-Item -ItemType Directory -Force $WorkDir | Out-Null
$known = Join-Path $WorkDir 'known_hosts'
$server = $null
try {
    :pick foreach ($t in $Type) {
        foreach ($loc in $Locations) {
            try {
                $created = Invoke-Hcloud POST /servers @{ name = $Name; server_type = $t; image = "$($image.id)"
                                                         location = $loc; labels = @{ purpose = 'winlab' } }
            } catch { Say "no $t in ${loc}: $($_.ErrorDetails.Message)"; continue }
            $server = $created.server
            try { Wait-Action $created.action; foreach ($a in $created.next_actions) { Wait-Action $a } }
            catch { Say "$_; next"; Invoke-Hcloud DELETE "/servers/$($server.id)" | Out-Null; $server = $null; continue }
            $Type = $t
            break pick
        }
    }
    if (-not $server) { throw "none of $($Type -join ', ') in $($Locations -join ', ')" }
    $ip = $server.public_net.ipv4.ip
    Say "server $($server.id) $Type in $loc, $ip; waiting for sshd"
    $ssh = @('-i', $Key, '-o', 'StrictHostKeyChecking=no', '-o', "UserKnownHostsFile=$known", '-o', 'BatchMode=yes',
             '-o', 'ConnectTimeout=10', '-o', 'ServerAliveInterval=30', "Administrator@$ip")
    $up = $false
    for ($i = 0; $i -lt 60 -and -not $up; $i++) {
        $up = (ssh @ssh 'hostname' 2>$null) -ne $null
        if (-not $up) { Start-Sleep 10 }
    }
    if (-not $up) { throw 'sshd did not answer in 10 minutes' }
    Say 'sshd up'

    # C: over the whole disk (the snapshot's disk may be smaller), then the self-delete task
    $grow = @'
$p = Get-Partition -DriveLetter C
$max = (Get-PartitionSupportedSize -DriveLetter C).SizeMax
if ($max -gt $p.Size + 1GB) { Resize-Partition -DriveLetter C -Size $max }
"C: {0:n0} GB, {1:n0} GB free" -f ((Get-Partition -DriveLetter C).Size / 1GB), ((Get-Volume C).SizeRemaining / 1GB)
'@
    ($grow | ssh @ssh 'powershell -NoProfile -Command -') | ForEach-Object { Say $_ }
    if ($DeadlineHours -gt 0) {
        $bench = Get-Field $TokenFile 'BENCH TOKEN:' '[A-Za-z0-9]{64}'
        $at = (Get-Date).ToUniversalTime().AddHours($DeadlineHours).ToString('yyyy-MM-ddTHH:mm:ssZ')
        $arm = @"
`$d = 'C:\winlab'; New-Item -ItemType Directory -Force `$d | Out-Null
icacls `$d /inheritance:r /grant 'Administrators:(OI)(CI)F' /grant 'SYSTEM:(OI)(CI)F' | Out-Null
Set-Content `$d\deadline.ps1 "Invoke-RestMethod -Method Delete -Uri https://api.hetzner.cloud/v1/servers/$($server.id) -Headers @{Authorization='Bearer $bench'}"
`$a = New-ScheduledTaskAction -Execute powershell.exe -Argument "-NoProfile -ExecutionPolicy Bypass -File `$d\deadline.ps1"
`$t = New-ScheduledTaskTrigger -Once -At ([datetime]::Parse('$at'))
Register-ScheduledTask -TaskName winlab-deadline -Action `$a -Trigger `$t -User SYSTEM -RunLevel Highest -Force | Out-Null
if (Get-ScheduledTask -TaskName winlab-deadline -ErrorAction SilentlyContinue) { 'armed' }
"@
        $out = $arm | ssh @ssh 'powershell -NoProfile -Command -'
        if (-not ($out -match 'armed')) { throw 'could not arm the self-delete task' }
        Say "deletes itself at $at (UTC)"
    }
    if ($Update) {
        (ssh @ssh 'cmd /c "%USERPROFILE%\.cargo\bin\rustup.exe update stable 2>&1"') | Select-Object -Last 2 | ForEach-Object { Say $_ }
    }
} catch {
    if ($server) { Say "failed: $_ (deleting server $($server.id))"; Invoke-Hcloud DELETE "/servers/$($server.id)" | Out-Null }
    throw
}

$hours = ((Get-Date) - $started).TotalHours
$price = (Invoke-Hcloud GET "/server_types?name=$Type").server_types[0].prices | Where-Object location -EQ $loc
@"

server  $($server.id) ($Name, $Type, $loc), $ip
ssh     ssh -i $Key -o UserKnownHostsFile=$known Administrator@$ip
rdp     $ip   (Administrator, password in $Key.password)
took    $([math]::Round($hours * 60)) min, about EUR $([math]::Round($hours * [double]$price.price_hourly.gross, 3)) so far
"@
