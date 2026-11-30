<#
D83 on a new Hetzner Cloud server: copies the committed source (git archive HEAD) and
tools/check-resume there, runs hetzner-run.sh (build, the stop/quit/kill/tamper cases, a reboot in
the middle of a check), and the server uploads its log to the Storage Box and deletes itself
(tools/bench/cloud/finish-hetzner.sh), or at a deadline that survives the reboot.

    .\launch-hetzner.ps1 -TokenFile X:\keys\hetzner.md -StorageFile X:\keys\storage.md

-TokenFile holds "MAIN TOKEN: <64 chars>" (used here) and "BENCH TOKEN: <64 chars>" (copied to
the server, root only, so it can delete itself). -StorageFile holds "HOST: ", "USER: " and
"PASSWORD: " lines of a Storage Box subaccount. Neither value is printed. Results land in the
Storage Box folder named by -RunName (run.log, results.jsonl, machine.txt).
#>
param(
    [Parameter(Mandatory)][string]$TokenFile,
    [Parameter(Mandatory)][string]$StorageFile,
    [string]$Type = 'cx33',
    [string]$Location = 'fsn1',
    [string]$Image = 'ubuntu-26.04',
    [int]$Gb = 24,
    [int]$Rate = 100,
    [double]$DeadlineHours = 3,
    [string]$RunName = "$(Get-Date -Format yyyy-MM-dd-HHmm)-check-resume-$Type",
    [string]$WorkDir = (Join-Path $env:TEMP "rookparcel-check-resume-$RunName")
)
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
$repo = (Resolve-Path (Join-Path $here '..\..')).Path

function Get-Field([string]$file, [string]$label, [string]$pattern = '\S+') {
    $m = [regex]::Match((Get-Content -Raw $file), "(?m)^$label\s*($pattern)")
    if (-not $m.Success) { throw "no '$label' in $file" }
    $m.Groups[1].Value
}
$main = Get-Field $TokenFile 'MAIN TOKEN:' '[A-Za-z0-9]{64}'
$bench = Get-Field $TokenFile 'BENCH TOKEN:' '[A-Za-z0-9]{64}'
$sHost = Get-Field $StorageFile 'HOST:'; $sUser = Get-Field $StorageFile 'USER:'; $sPass = Get-Field $StorageFile 'PASSWORD:'

function Invoke-Hcloud([string]$Method, [string]$Path, $Body) {
    $a = @{ Method = $Method; Uri = "https://api.hetzner.cloud$Path"; Headers = @{ Authorization = "Bearer $main" }
            ContentType = 'application/json' }
    if ($Body) { $a.Body = $Body | ConvertTo-Json -Depth 6 }
    Invoke-RestMethod @a
}

New-Item -ItemType Directory -Force $WorkDir | Out-Null
$tar = Join-Path $WorkDir 'src.tar'
git -C $repo archive --format=tar -o $tar HEAD
if ($LASTEXITCODE) { throw 'git archive failed' }
$key = Join-Path $WorkDir 'id_bench'
ssh-keygen -q -t ed25519 -N '' -C "rookparcel-check-resume $RunName" -f $key
$ssh = @('-i', $key, '-o', 'StrictHostKeyChecking=accept-new', '-o', "UserKnownHostsFile=$WorkDir\known_hosts",
         '-o', 'ConnectTimeout=15', '-o', 'ServerAliveInterval=30', '-o', 'BatchMode=yes')

$keyId = (Invoke-Hcloud POST /v1/ssh_keys @{ name = $RunName; public_key = (Get-Content -Raw "$key.pub").Trim() }).ssh_key.id
try {
    $server = (Invoke-Hcloud POST /v1/servers @{
        name = $RunName; server_type = $Type; image = $Image; location = $Location; ssh_keys = @($keyId)
        labels = @{ purpose = 'rookparcel-bench' }; public_net = @{ enable_ipv4 = $true; enable_ipv6 = $true } }).server
} catch {
    # no server (none of the type free there, say): the key goes too
    Invoke-Hcloud DELETE "/v1/ssh_keys/$keyId" | Out-Null
    throw
}
"server $($server.id) $Type in $Location, run $RunName"
$armed = $false
try {
    do { Start-Sleep 5; $s = (Invoke-Hcloud GET "/v1/servers/$($server.id)").server } while ($s.status -ne 'running')
    $ip = $s.public_net.ipv4.ip
    for ($i = 0; $i -lt 30; $i++) { ssh @ssh "root@$ip" true 2>$null; if ($LASTEXITCODE -eq 0) { break }; Start-Sleep 5 }
    ssh @ssh "root@$ip" 'mkdir -p /root/check-resume'
    scp @ssh $tar "root@${ip}:/root/src.tar"
    scp @ssh (Join-Path $here 'check_resume.py') (Join-Path $here 'hetzner-run.sh') "root@${ip}:/root/check-resume/"
    scp @ssh (Join-Path $repo 'tools\bench\cloud\finish-hetzner.sh') "root@${ip}:/root/"
    if ($LASTEXITCODE) { throw 'scp failed' }
    @"
HCLOUD_TOKEN='$bench'
STORAGE_HOST='$sHost'
STORAGE_USER='$sUser'
STORAGE_PASS='$sPass'
RUN_NAME='$RunName'
SSH_KEY_ID='$keyId'
"@ | ssh @ssh "root@$ip" 'umask 077; tr -d "\r" > /etc/bench-finish.env'
    # the deadline is a timer unit on disk, so it outlives the reboot of the test
    $at = (Get-Date).ToUniversalTime().AddHours($DeadlineHours).ToString('yyyy-MM-dd HH:mm:ss')
    $arm = @"
sed -i 's/\r$//' /root/*.sh /root/check-resume/*
install -m 700 /root/finish-hetzner.sh /usr/local/sbin/bench-finish
printf '[Unit]\nDescription=bench deadline\n[Service]\nType=oneshot\nExecStart=/usr/local/sbin/bench-finish deadline\n' > /etc/systemd/system/bench-deadline.service
printf '[Unit]\nDescription=bench deadline\n[Timer]\nOnCalendar=$at UTC\nPersistent=true\n[Install]\nWantedBy=timers.target\n' > /etc/systemd/system/bench-deadline.timer
systemctl daemon-reload && systemctl enable --now bench-deadline.timer && systemctl list-timers bench-deadline --no-pager | head -2
"@
    $arm | ssh @ssh "root@$ip" 'tr -d "\r" | bash'
    if ($LASTEXITCODE) { throw 'arming the deadline failed' }
    $armed = $true
    "deadline armed: the server deletes itself at $at UTC at the latest"
    ssh @ssh "root@$ip" "CR_GB=$Gb CR_RATE=$Rate nohup setsid bash /root/check-resume/hetzner-run.sh > /dev/null 2>&1 < /dev/null & sleep 2; echo started"
    "started on $ip (ssh -i $key root@$ip); results go to https://$sHost/$RunName/"
} catch {
    if (-not $armed) {
        "launch failed before the deadline was armed: deleting server $($server.id) and key $keyId"
        Invoke-Hcloud DELETE "/v1/servers/$($server.id)" | Out-Null
        Invoke-Hcloud DELETE "/v1/ssh_keys/$keyId" | Out-Null
    }
    throw
}
