<#
Two Hetzner Cloud servers for utp_test.py: A (the seeder, builds rookparcel-nox from the working
tree, runs the tracker) and B (the leecher, which drives the cases and reaches A over SSH). Both
get a deadline timer that uploads nothing much and deletes the server (bench-finish), so a
forgotten pair costs at most -DeadlineHours. The run is interactive: this script prints the SSH
command; `-Teardown` deletes both servers and the key and lists what is left.

    .\launch-hetzner.ps1 -TokenFile C:\dev\Hetzner_API_Key.md -StorageFile C:\dev\Hetzner_Storage_Bench.md
    .\launch-hetzner.ps1 -TokenFile ... -StorageFile ... -Teardown
#>
param(
    [Parameter(Mandatory)][string]$TokenFile,
    [Parameter(Mandatory)][string]$StorageFile,
    [string[]]$Types = @('ccx23', 'ccx33'),
    [string]$LocationA = 'fsn1',
    [string]$LocationB = 'hel1',
    # 'a' alone: one Linux server (a seeder or peer for a machine of another kind, e.g. Windows)
    [string[]]$Roles = @('a', 'b'),
    [string]$Image = 'ubuntu-26.04',
    [double]$DeadlineHours = 4,
    [string]$RunName = "$(Get-Date -Format yyyy-MM-dd-HHmm)-utp-test",
    [string]$WorkDir = (Join-Path $env:TEMP 'rookparcel-utp-test'),
    [switch]$Teardown
)
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
$repo = (Resolve-Path (Join-Path $here '..\..')).Path
$stateFile = Join-Path $WorkDir 'state.json'

function Get-Field([string]$file, [string]$label, [string]$pattern = '\S+') {
    $m = [regex]::Match((Get-Content -Raw $file), "(?m)^$label\s*($pattern)")
    if (-not $m.Success) { throw "no '$label' in $file" }
    $m.Groups[1].Value
}
$main = Get-Field $TokenFile 'MAIN TOKEN:' '[A-Za-z0-9]{64}'
function Invoke-Hcloud([string]$Method, [string]$Path, $Body) {
    $a = @{ Method = $Method; Uri = "https://api.hetzner.cloud$Path"; Headers = @{ Authorization = "Bearer $main" }
            ContentType = 'application/json' }
    if ($Body) { $a.Body = $Body | ConvertTo-Json -Depth 6 }
    Invoke-RestMethod @a
}

if ($Teardown) {
    $st = Get-Content -Raw $stateFile | ConvertFrom-Json
    foreach ($id in $st.servers) { try { Invoke-Hcloud DELETE "/v1/servers/$id" | Out-Null; "deleted server $id" } catch { "server ${id}: $_" } }
    try { Invoke-Hcloud DELETE "/v1/ssh_keys/$($st.key_id)" | Out-Null; "deleted key $($st.key_id)" } catch { "key: $_" }
    Start-Sleep 5
    $left = (Invoke-Hcloud GET '/v1/servers').servers | Where-Object { $_.labels.purpose -eq 'rookparcel-bench' }
    "servers left: $(@($left).Count); keys left: $(@((Invoke-Hcloud GET '/v1/ssh_keys').ssh_keys).Count)"
    return
}

$bench = Get-Field $TokenFile 'BENCH TOKEN:' '[A-Za-z0-9]{64}'
$sHost = Get-Field $StorageFile 'HOST:'; $sUser = Get-Field $StorageFile 'USER:'; $sPass = Get-Field $StorageFile 'PASSWORD:'
New-Item -ItemType Directory -Force $WorkDir | Out-Null
# the working tree as it is (uncommitted switches included), not HEAD
$tree = git -C $repo stash create
if (-not $tree) { $tree = 'HEAD' }
$tar = Join-Path $WorkDir 'src.tar'
git -C $repo archive --format=tar -o $tar $tree
if ($LASTEXITCODE) { throw 'git archive failed' }
$key = Join-Path $WorkDir 'id_ut'
Remove-Item -Force -ErrorAction SilentlyContinue $key, "$key.pub", (Join-Path $WorkDir 'known_hosts')
ssh-keygen -q -t ed25519 -N '' -C "rookparcel-utp $RunName" -f $key
$ssh = @('-i', $key, '-o', 'StrictHostKeyChecking=accept-new', '-o', "UserKnownHostsFile=$WorkDir\known_hosts",
         '-o', 'ConnectTimeout=15', '-o', 'ServerAliveInterval=30', '-o', 'BatchMode=yes')
$keyId = (Invoke-Hcloud POST /v1/ssh_keys @{ name = $RunName; public_key = (Get-Content -Raw "$key.pub").Trim() }).ssh_key.id
$servers = @{}
try {
    foreach ($role in $Roles) {
        $loc = if ($role -eq 'a') { $LocationA } else { $LocationB }
        $made = $null
        foreach ($t in $Types) {
            try {
                $made = (Invoke-Hcloud POST /v1/servers @{
                    name = "$RunName-$role"; server_type = $t; image = $Image; location = $loc; ssh_keys = @($keyId)
                    labels = @{ purpose = 'rookparcel-bench' }; public_net = @{ enable_ipv4 = $true; enable_ipv6 = $true } }).server
                "server $role $($made.id) $t in $loc"
                break
            } catch { "no $t in ${loc}: $($_.ErrorDetails.Message)" }
        }
        if (-not $made) { throw "no server for $role" }
        $servers[$role] = $made.id
    }
    $state = @{ servers = @($Roles | ForEach-Object { $servers[$_] }); key_id = $keyId; key = $key; run = $RunName }
    $ips = @{}
    foreach ($role in $Roles) {
        do { Start-Sleep 5; $s = (Invoke-Hcloud GET "/v1/servers/$($servers[$role])").server } while ($s.status -ne 'running')
        $ips[$role] = $s.public_net.ipv4.ip
    }
    $state.a = $ips.a; $state.b = $ips.b
    $state | ConvertTo-Json | Set-Content $stateFile
    foreach ($role in $Roles) {
        $ip = $ips[$role]
        for ($i = 0; $i -lt 40; $i++) { ssh @ssh "root@$ip" true 2>$null; if ($LASTEXITCODE -eq 0) { break }; Start-Sleep 5 }
        ssh @ssh "root@$ip" 'mkdir -p /root/utp-test /root/.ssh'
        scp @ssh (Join-Path $here 'utp_test.py') (Join-Path $here 'setup.sh') "root@${ip}:/root/utp-test/"
        scp @ssh (Join-Path $repo 'tools\bench\cloud\finish-hetzner.sh') "root@${ip}:/root/"
        if ($LASTEXITCODE) { throw 'scp failed' }
        @"
HCLOUD_TOKEN='$bench'
STORAGE_HOST='$sHost'
STORAGE_USER='$sUser'
STORAGE_PASS='$sPass'
RUN_NAME='$RunName-$role'
SSH_KEY_ID='$keyId'
"@ | ssh @ssh "root@$ip" 'umask 077; tr -d "\r" > /etc/bench-finish.env'
        $at = (Get-Date).ToUniversalTime().AddHours($DeadlineHours).ToString('yyyy-MM-dd HH:mm:ss')
        @"
sed -i 's/\r$//' /root/*.sh /root/utp-test/*
install -m 700 /root/finish-hetzner.sh /usr/local/sbin/bench-finish
printf '[Unit]\nDescription=bench deadline\n[Service]\nType=oneshot\nExecStart=/usr/local/sbin/bench-finish deadline\n' > /etc/systemd/system/bench-deadline.service
printf '[Unit]\nDescription=bench deadline\n[Timer]\nOnCalendar=$at UTC\nPersistent=true\n[Install]\nWantedBy=timers.target\n' > /etc/systemd/system/bench-deadline.timer
systemctl daemon-reload && systemctl enable --now bench-deadline.timer >/dev/null && echo armed $at UTC
"@ | ssh @ssh "root@$ip" 'tr -d "\r" | bash'
        if ($LASTEXITCODE) { throw "arming the deadline on $role failed" }
    }
    if ($Roles -contains 'b') {
        # B reaches A with the run's key
        scp @ssh $key "root@$($ips.b):/root/.ssh/id_ut"
        ssh @ssh "root@$($ips.b)" 'chmod 600 /root/.ssh/id_ut'
    }
    scp @ssh $tar "root@$($ips.a):/root/src.tar"
    "A $($ips.a)  B $($ips.b)"
    "ssh -i $key -o UserKnownHostsFile=$WorkDir\known_hosts root@<ip>"
} catch {
    "launch failed: deleting what was made"
    foreach ($id in $servers.Values) { try { Invoke-Hcloud DELETE "/v1/servers/$id" | Out-Null } catch {} }
    try { Invoke-Hcloud DELETE "/v1/ssh_keys/$keyId" | Out-Null } catch {}
    throw
}
