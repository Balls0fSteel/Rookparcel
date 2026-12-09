<#
A fresh, unattended Windows Server install on a new Hetzner Cloud server, reachable over SSH (key)
and RDP (Administrator, random password) when this returns. No snapshot, so any location works.

    .\new-windows-vm.ps1 -TokenFile C:\dev\Hetzner_API_Key.md
    .\remove-windows-vm.ps1 -TokenFile C:\dev\Hetzner_API_Key.md -Id <server id>

How: the server boots the rescue system with the Windows ISO attached; rescue-prepare.sh copies the
ISO and the virtio drivers (from Hetzner's virtio-win ISO) to a second partition, adds the drivers
and payload\pe.cmd to boot.wim, and installs GRUB. On reboot WinPE loads vioscsi and runs Setup with
payload\autounattend.xml; payload\post.ps1 then enables sshd, RDP and the guest tools and gives the
installer partition back to C:. See README.md.

-TokenFile holds "MAIN TOKEN: <64 chars>" (used here) and "BENCH TOKEN: <64 chars>" (left on the
server, readable by administrators only, when -DeadlineHours is above 0, so it deletes itself then).
Neither is printed. The Administrator password and the SSH key stay in -WorkDir.
#>
param(
    [Parameter(Mandatory)][string]$TokenFile,
    [string]$Type = 'cx33',
    [string[]]$Locations = @('nbg1', 'fsn1', 'hel1'),
    [string]$Edition = 'Windows Server 2025 SERVERSTANDARD',
    [string]$IsoName = 'SW_DVD9_Win_Server_STD_CORE_2025_24H2_64Bit_English_DC_STD_MLF_X23-81891.iso',
    # Same build, other language: blobs that Hetzner's storage cannot read come from here.
    [string]$DonorIsoName = 'SW_DVD9_Win_Server_STD_CORE_2025_24H2_64Bit_German_DC_STD_MLF_X23-81893.iso',
    [string]$DriverDir = '2k25',
    [double]$DeadlineHours = 4,
    [int]$InstallerGiB = 7,
    [string]$Name = "winlab-$(Get-Date -Format yyyyMMdd-HHmm)",
    [string]$WorkDir = (Join-Path $env:TEMP "hetzner-windows-$Name"),
    # Keep a server whose install failed, for a look (it is deleted otherwise).
    [switch]$Keep
)
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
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
function Invoke-ServerAction([string]$Act, $Body) {
    Wait-Action (Invoke-Hcloud POST "/servers/$($server.id)/actions/$Act" $Body).action
}

# ISOs: the Windows one by name, the newest virtio-win one
$isos = @(); $page = 1
do {
    $r = Invoke-Hcloud GET "/isos?per_page=50&page=$page"; $isos += $r.isos; $page = $r.meta.pagination.next_page
} while ($page)
$winIso = $isos | Where-Object name -EQ $IsoName
if (-not $winIso) { throw "no ISO named $IsoName" }
$donorIso = $isos | Where-Object name -EQ $DonorIsoName
$virtioIso = $isos | Where-Object name -Match '^virtio-win-0\.1\.(\d+)\.iso$' |
    Sort-Object { [int]([regex]::Match($_.name, '0\.1\.(\d+)').Groups[1].Value) } | Select-Object -Last 1

New-Item -ItemType Directory -Force $WorkDir | Out-Null
$key = Join-Path $WorkDir 'id_winlab'
ssh-keygen -q -t ed25519 -N '' -C $Name -f $key
$ssh = @('-i', $key, '-o', 'StrictHostKeyChecking=no', '-o', "UserKnownHostsFile=$(Join-Path $WorkDir known_hosts)",
         '-o', 'ConnectTimeout=15', '-o', 'ServerAliveInterval=30', '-o', 'BatchMode=yes')

# Payload: CRLF for Windows, the password and the edition filled in
$chars = 'abcdefghijkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789'.ToCharArray()
$password = 'Wl-' + (-join (1..18 | ForEach-Object { $chars[[Security.Cryptography.RandomNumberGenerator]::GetInt32($chars.Length)] })) + '9a'
[IO.File]::WriteAllText((Join-Path $WorkDir 'administrator-password.txt'), $password)
$payload = Join-Path $WorkDir 'payload'
New-Item -ItemType Directory -Force $payload | Out-Null
foreach ($f in Get-ChildItem (Join-Path $here 'payload')) {
    $t = (Get-Content -Raw $f.FullName) -replace "`r`n", "`n" -replace "`n", "`r`n"
    $t = $t.Replace('@ADMINPW@', [Security.SecurityElement]::Escape($password)).Replace('@IMAGE@', $Edition)
    [IO.File]::WriteAllText((Join-Path $payload $f.Name), $t, [Text.UTF8Encoding]::new($false))
}
Copy-Item "$key.pub" (Join-Path $payload 'administrators_authorized_keys')
$prep = (Get-Content -Raw (Join-Path $here 'rescue-prepare.sh')) -replace "`r`n", "`n"
[IO.File]::WriteAllText((Join-Path $WorkDir 'rescue-prepare.sh'), $prep, [Text.UTF8Encoding]::new($false))
Copy-Item (Join-Path $here 'wimfix.py') $WorkDir

function Remove-Server {
    if (-not $script:server) { return }
    try { Invoke-Hcloud DELETE "/servers/$($script:server.id)" | Out-Null } catch {}  # a failed create may be gone already
    $script:server = $null
}
function Invoke-Rescue([string]$Step) {
    ssh @ssh "root@$ip" "sh /root/rescue-prepare.sh $Step" | Out-Host
    $LASTEXITCODE
}

$keyId = (Invoke-Hcloud POST /ssh_keys @{ name = $Name; public_key = (Get-Content -Raw "$key.pub").Trim()
                                          labels = @{ purpose = 'winlab' } }).ssh_key.id
$server = $null
try {
    try {
        foreach ($loc in $Locations) {
            try {
                $created = Invoke-Hcloud POST /servers @{
                    name = $Name; server_type = $Type; image = 'ubuntu-24.04'; location = $loc; ssh_keys = @($keyId)
                    start_after_create = $false; labels = @{ purpose = 'winlab' } }
            } catch { Say "no $Type in ${loc}: $($_.ErrorDetails.Message)"; continue }
            $server = $created.server
            $ip = $server.public_net.ipv4.ip
            Say "server $($server.id) $Type in $loc, $ip"
            # Rescue needs the public IP, which the create action attaches. The action can also fail
            # later with "resource is currently unavailable": then the next location.
            try {
                Wait-Action $created.action
                foreach ($a in $created.next_actions) { Wait-Action $a }
            } catch { Say "$_; next location"; Remove-Server; continue }
            Invoke-ServerAction enable_rescue @{ type = 'linux64'; ssh_keys = @($keyId) }
            Invoke-ServerAction attach_iso @{ iso = "$($winIso.id)" }
            Invoke-ServerAction poweron
            for ($i = 0; $i -lt 40; $i++) { ssh @ssh "root@$ip" true 2>$null; if ($LASTEXITCODE -eq 0) { break }; Start-Sleep 5 }
            if ($LASTEXITCODE) { throw 'rescue system did not answer on SSH' }
            Say 'rescue system up'
            scp @ssh -r -q $payload (Join-Path $WorkDir 'rescue-prepare.sh') (Join-Path $WorkDir 'wimfix.py') "root@${ip}:/root/"
            if ($LASTEXITCODE) { throw 'scp to rescue failed' }
            if (Invoke-Rescue "disk $InstallerGiB") { throw 'disk step failed' }
            Say 'copying the Windows ISO'
            $rc = Invoke-Rescue media
            if ($rc -eq 4 -and $donorIso) {
                Say "repairing install.wim from $($donorIso.name)"
                Invoke-ServerAction attach_iso @{ iso = "$($donorIso.id)" }
                $rc = Invoke-Rescue repair
            }
            if ($rc -eq 3 -or $rc -eq 4) { Say "unusable ISO reads in $loc; next location"; Remove-Server; continue }
            if ($rc) { throw 'media step failed' }
            break
        }
        if (-not $server) { throw "no usable server in $($Locations -join ', ')" }

        Invoke-ServerAction attach_iso @{ iso = "$($virtioIso.id)" }
        if (Invoke-Rescue "drivers $DriverDir") { throw 'driver step failed' }
        if (Invoke-Rescue finish) { throw 'finish step failed' }
        Invoke-ServerAction detach_iso
        Invoke-ServerAction reset
        Say "Windows Setup running ($($virtioIso.name)); waiting for sshd"
    } finally {
        # Only rescue used the Hetzner key; Windows gets it through administrators_authorized_keys.
        Invoke-Hcloud DELETE "/ssh_keys/$keyId" | Out-Null
    }

    # The installed system answers on port 22 once post.ps1 has run (about 20 minutes).
    $shots = Join-Path $WorkDir 'shots'
    New-Item -ItemType Directory -Force $shots | Out-Null
    $py = Join-Path $env:USERPROFILE '.venv-win\Scripts\python.exe'
    $until = (Get-Date).AddMinutes(60); $n = 0
    while ($true) {
        $tcp = [Net.Sockets.TcpClient]::new()
        try { if ($tcp.ConnectAsync($ip, 22).Wait(3000) -and $tcp.Connected) { break } } catch {} finally { $tcp.Dispose() }
        if ((Get-Date) -gt $until) { throw "no sshd after 60 minutes; console screenshots in $shots" }
        if (Test-Path $py) { $n++; & $py (Join-Path $here 'vncshot.py') $server.id (Join-Path $shots ('{0:d3}.png' -f $n)) $TokenFile *> $null }
        Start-Sleep 30
    }
    $win = "Administrator@$ip"
    # Windows has its own host key; keep it apart from the rescue system's.
    $ssh = $ssh -replace '^UserKnownHostsFile=.*', "UserKnownHostsFile=$(Join-Path $WorkDir known_hosts_windows)"
    $done = $false
    for ($i = 0; $i -lt 20 -and -not $done; $i++) {
        $done = (ssh @ssh $win 'Test-Path C:\Windows\Setup\Scripts\post-done.txt' 2>$null) -match 'True'
        if (-not $done) { Start-Sleep 15 }
    }
    if (-not $done) { throw 'sshd answers, but post.ps1 did not finish' }
    Say 'sshd up, post-install done'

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
        $out = $arm | ssh @ssh $win 'powershell -NoProfile -Command -'
        if (-not ($out -match 'armed')) { throw 'could not arm the self-delete task' }
        Say "deletes itself at $at (UTC)"
    }
} catch {
    if ($server -and $Keep) { Say "failed: $_ (server $($server.id) kept; remove-windows-vm.ps1 deletes it)" }
    elseif ($server) { Say "failed: $_ (deleting server $($server.id))"; Remove-Server }
    throw
}

$hours = ((Get-Date) - $started).TotalHours
$loc = (Invoke-Hcloud GET "/servers/$($server.id)").server.datacenter.location.name
$price = (Invoke-Hcloud GET "/server_types?name=$Type").server_types[0].prices | Where-Object location -EQ $loc
@"

server  $($server.id) ($Name, $Type, $loc), $ip
ssh     ssh -i $key -o UserKnownHostsFile=$(Join-Path $WorkDir known_hosts_windows) $win
rdp     mstsc /v:$ip   (Administrator, password in $(Join-Path $WorkDir administrator-password.txt))
took    $([math]::Round($hours * 60)) min, about EUR $([math]::Round($hours * [double]$price.price_hourly.gross, 3)) so far
"@
