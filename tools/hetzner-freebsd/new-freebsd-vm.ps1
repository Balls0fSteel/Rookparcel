<#
A fresh FreeBSD server on Hetzner Cloud, reachable as root over SSH (key only) when this returns,
with packages installed and a deadline after which it deletes itself.

    .\new-freebsd-vm.ps1 -TokenFile C:\dev\Hetzner_API_Key.md
    .\remove-freebsd-vm.ps1 -TokenFile C:\dev\Hetzner_API_Key.md -Id <server id>

How: Hetzner Cloud has no FreeBSD image, only installer ISOs. The server boots the Linux rescue
system; rescue-write.sh downloads the official BASIC-CLOUDINIT VM image from download.freebsd.org,
checks it against CHECKSUM.SHA256, writes it to the disk and puts a NoCloud seed (FAT labelled
CIDATA) into the image's empty config-drive partition. On the first boot nuageinit runs the seed's
user-data script, which gives root the run's key and allows key-only root login. See README.md.

-TokenFile holds "MAIN TOKEN: <64 chars>" (used here) and "BENCH TOKEN: <64 chars>" (left on the
server in a root-only file when -DeadlineHours is above 0, so it deletes itself then). Neither is
printed. The SSH key, known_hosts and state.json stay in -WorkDir.

The run takes 10 to 20 minutes, longer than an agent's foreground tool limit: run it in the
background with its output going to a log, e.g.
    pwsh -NoProfile -File new-freebsd-vm.ps1 -TokenFile ... *> $env:TEMP\freebsd-launch.log
#>
param(
    [Parameter(Mandatory)][string]$TokenFile,
    [string[]]$Types = @('cx33', 'cpx31', 'ccx13'),
    [string[]]$Locations = @('fsn1', 'nbg1'),
    [string]$Release = '15.1-RELEASE',
    [string]$ImageFile = '',
    [string[]]$Packages = @('rust', 'python3', 'curl', 'git', 'bash'),
    [double]$DeadlineHours = 4,
    [string]$Name = "freebsd-$(Get-Date -Format yyyyMMdd-HHmm)",
    [string]$WorkDir = (Join-Path $env:TEMP "hetzner-freebsd-$Name"),
    [string]$Purpose = 'rookparcel-freebsd',
    # Keep a server whose setup failed, for a look (it is deleted otherwise).
    [switch]$Keep
)
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
$started = Get-Date
function Say([string]$m) { "{0:HH:mm:ss} +{1,4:n1} min  {2}" -f (Get-Date), ((Get-Date) - $started).TotalMinutes, $m }

function Get-Field([string]$file, [string]$label, [string]$pattern) {
    $m = [regex]::Match((Get-Content -Raw $file), "(?m)^$label\s*($pattern)")
    if (-not $m.Success) { throw "no '$label' in $file" }
    $m.Groups[1].Value
}
$main = Get-Field $TokenFile 'MAIN TOKEN:' '[A-Za-z0-9]{64}'
if ($DeadlineHours -gt 0) { $bench = Get-Field $TokenFile 'BENCH TOKEN:' '[A-Za-z0-9]{64}' }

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
function Write-Lf([string]$path, [string]$text) {
    [IO.File]::WriteAllText($path, ($text -replace "`r`n", "`n"), [Text.UTF8Encoding]::new($false))
}

if (-not $ImageFile) { $ImageFile = "FreeBSD-$Release-amd64-BASIC-CLOUDINIT-ufs.raw.xz" }
$base = "https://download.freebsd.org/releases/VM-IMAGES/$Release/amd64/Latest"

New-Item -ItemType Directory -Force $WorkDir | Out-Null
$key = Join-Path $WorkDir 'id_freebsd'
Remove-Item -Force -ErrorAction SilentlyContinue $key, "$key.pub", "$WorkDir\known_hosts", "$WorkDir\known_hosts_rescue"
ssh-keygen -q -t ed25519 -N '' -C $Name -f $key
$pub = (Get-Content -Raw "$key.pub").Trim()
$common = @('-i', $key, '-o', 'ConnectTimeout=15', '-o', 'ServerAliveInterval=30', '-o', 'BatchMode=yes')
# The rescue system and FreeBSD have different host keys: known_hosts holds FreeBSD's only.
$sshRescue = $common + @('-o', 'StrictHostKeyChecking=no', '-o', "UserKnownHostsFile=$WorkDir\known_hosts_rescue")
$ssh = $common + @('-o', 'StrictHostKeyChecking=accept-new', '-o', "UserKnownHostsFile=$WorkDir\known_hosts")

# NoCloud seed. The user-data must start with "#!": with none, nuageinit makes user freebsd with
# password freebsd, and the image's sshd_config allows password logins.
$seed = Join-Path $WorkDir 'seed'
New-Item -ItemType Directory -Force $seed | Out-Null
Write-Lf (Join-Path $seed 'meta-data') "instance-id: $Name`nlocal-hostname: $Name`n"
Write-Lf (Join-Path $seed 'user-data') @"
#!/bin/sh
# nuageinit runs this once, at rc.local time on the first boot.
mkdir -p /root/.ssh && chmod 700 /root/.ssh
grep -qF '$pub' /root/.ssh/authorized_keys 2>/dev/null || echo '$pub' >> /root/.ssh/authorized_keys
chmod 600 /root/.ssh/authorized_keys
sed -i '' -e '/^PasswordAuthentication /d' -e '/^KbdInteractiveAuthentication /d' -e '/^PermitRootLogin /d' /etc/ssh/sshd_config
printf 'PermitRootLogin prohibit-password\nPasswordAuthentication no\nKbdInteractiveAuthentication no\n' >> /etc/ssh/sshd_config
service sshd restart
echo seed-done > /root/.seed-done
"@
Write-Lf (Join-Path $WorkDir 'rescue-write.sh') (Get-Content -Raw (Join-Path $here 'rescue-write.sh'))
Write-Lf (Join-Path $WorkDir 'deadline.sh') (Get-Content -Raw (Join-Path $here 'deadline.sh'))

$state = [ordered]@{ name = $Name; key = $key; purpose = $Purpose }
function Save-State { $state | ConvertTo-Json | Set-Content (Join-Path $WorkDir 'state.json') }

$keyId = (Invoke-Hcloud POST /ssh_keys @{ name = $Name; public_key = $pub; labels = @{ purpose = $Purpose } }).ssh_key.id
$state.key_id = $keyId; Save-State
$server = $null
function Remove-Key {
    if (-not $script:keyId) { return }
    try { Invoke-Hcloud DELETE "/ssh_keys/$($script:keyId)" | Out-Null } catch {}
    $script:keyId = $null; $state.key_id = $null; Save-State
}
function Remove-Server {
    if (-not $script:server) { return }
    try { Invoke-Hcloud DELETE "/servers/$($script:server.id)" | Out-Null } catch {}  # a failed create may be gone already
    $script:server = $null
}

try {
    try {
        foreach ($loc in $Locations) {
            foreach ($type in $Types) {
                try {
                    $created = Invoke-Hcloud POST /servers @{
                        name = $Name; server_type = $type; image = 'ubuntu-24.04'; location = $loc; ssh_keys = @($keyId)
                        start_after_create = $false; labels = @{ purpose = $Purpose } }
                } catch { Say "no $type in ${loc}: $($_.ErrorDetails.Message)"; continue }
                $server = $created.server
                $ip = $server.public_net.ipv4.ip
                $state.server_id = $server.id; $state.ip = $ip; $state.type = $type; $state.location = $loc; Save-State
                Say "server $($server.id) $type in $loc, $ip"
                # Rescue needs the public IP, which the create action attaches. The action can also
                # fail later with "resource is currently unavailable": then the next type or location.
                try {
                    Wait-Action $created.action
                    foreach ($a in $created.next_actions) { Wait-Action $a }
                } catch { Say "$_; trying the next one"; Remove-Server; continue }
                break
            }
            if ($server) { break }
        }
        if (-not $server) { throw "no server in $($Locations -join ', ')" }

        Invoke-ServerAction enable_rescue @{ type = 'linux64'; ssh_keys = @($keyId) }
        Invoke-ServerAction poweron
        for ($i = 0; $i -lt 40; $i++) { ssh @sshRescue "root@$ip" true 2>$null; if ($LASTEXITCODE -eq 0) { break }; Start-Sleep 5 }
        if ($LASTEXITCODE) { throw 'rescue system did not answer on SSH' }
        Say 'rescue system up'
        scp @sshRescue -r -q $seed (Join-Path $WorkDir 'rescue-write.sh') "root@${ip}:/root/"
        if ($LASTEXITCODE) { throw 'scp to rescue failed' }
        ssh @sshRescue "root@$ip" "sh /root/rescue-write.sh $base $ImageFile" | Out-Host
        if ($LASTEXITCODE -eq 3) { throw 'image checksum mismatch' }
        if ($LASTEXITCODE) { throw 'writing the image failed' }
        Say 'image written; booting FreeBSD'
        # enable_rescue holds for one boot only: the reset boots the disk.
        Invoke-ServerAction reset
    } finally {
        # FreeBSD gets the key from the seed; the account key served the rescue system only.
        Remove-Key
    }

    # First boot: growfs, nuageinit, firstboot-pkg-upgrade (which may reboot). Ready when root logs
    # in, /firstboot is gone and the boot time stays the same for 30 s.
    $until = (Get-Date).AddMinutes(20); $boot = $null
    while ($true) {
        $b = ssh @ssh "root@$ip" 'test -e /firstboot || test -e /firstboot-reboot || sysctl -n kern.boottime' 2>$null
        if ($LASTEXITCODE -eq 0 -and $b) {
            if ($boot -and $b -eq $boot) { break }
            $boot = $b
        } else { $boot = $null }
        if ((Get-Date) -gt $until) {
            $py = Join-Path $env:USERPROFILE '.venv-win\Scripts\python.exe'
            $shot = Join-Path $WorkDir 'console.png'
            if (Test-Path $py) { & $py (Join-Path $here '..\hetzner-windows\vncshot.py') $server.id $shot $TokenFile *> $null }
            throw "FreeBSD did not let root in within 20 minutes (console: $shot)"
        }
        Start-Sleep 15
    }
    Say 'FreeBSD up, first boot done'

    if ($DeadlineHours -gt 0) {
        $atEpoch = [DateTimeOffset]::UtcNow.AddHours($DeadlineHours).ToUnixTimeSeconds()
        $at = [DateTimeOffset]::FromUnixTimeSeconds($atEpoch).UtcDateTime.ToString('yyyy-MM-dd HH:mm:ss')
        scp @ssh -q (Join-Path $WorkDir 'deadline.sh') "root@${ip}:/root/deadline.sh"
        if ($LASTEXITCODE) { throw 'scp of deadline.sh failed' }
        "TOKEN=$bench`nID=$($server.id)`nAT=$atEpoch`n" |
            ssh @ssh "root@$ip" 'umask 077; tr -d "\r" > /root/.hcloud-deadline'
        $out = @"
install -m 700 /root/deadline.sh /usr/local/sbin/hcloud-deadline && rm /root/deadline.sh
grep -q hcloud-deadline /etc/crontab || printf '*/5\t*\t*\t*\t*\troot\t/usr/local/sbin/hcloud-deadline >> /var/log/hcloud-deadline.log 2>&1\n' >> /etc/crontab
/usr/local/sbin/hcloud-deadline check
"@ | ssh @ssh "root@$ip" 'tr -d "\r" | sh'
        if (-not ($out -match '^HTTP/1\.1 200')) { throw "deadline check failed: $out" }
        $state.deadline_utc = $at; Save-State
        Say "deadline armed: deletes itself at $at UTC (API check: $out)"
    }

    if ($Packages) {
        Say "pkg install $($Packages -join ' ')"
        ssh @ssh "root@$ip" "env ASSUME_ALWAYS_YES=yes pkg install -y $($Packages -join ' ') > /root/pkg-install.log 2>&1; rc=`$?; tail -n 5 /root/pkg-install.log; exit `$rc" | Out-Host
        if ($LASTEXITCODE) { throw 'pkg install failed' }
    }
    $info = @'
uname -a; freebsd-version -ku | tr '\n' ' '; echo
command -v rustc >/dev/null && rustc --version; command -v cargo >/dev/null && cargo --version
command -v python3 >/dev/null && python3 --version
sysctl kern.ipc.maxsockbuf net.inet.udp.recvspace net.inet.udp.maxdgram
sshd -T | grep -iE '^(permitrootlogin|passwordauthentication|kbdinteractiveauthentication) '
pw usershow freebsd >/dev/null 2>&1 && echo 'WARNING: user freebsd exists' || echo 'no default user'
df -h / | tail -1
'@ | ssh @ssh "root@$ip" 'tr -d "\r" | sh'
    $info | Out-Host
    $info | Set-Content (Join-Path $WorkDir 'info.txt')
} catch {
    Remove-Key
    if ($server -and $Keep) { Say "failed: $_ (server $($server.id) kept; remove-freebsd-vm.ps1 deletes it)" }
    elseif ($server) { Say "failed: $_ (deleting server $($server.id))"; Remove-Server }
    throw
}

$hours = ((Get-Date) - $started).TotalHours
$price = (Invoke-Hcloud GET "/server_types?name=$($state.type)").server_types[0].prices | Where-Object location -EQ $state.location
@"

server  $($server.id) ($Name, $($state.type), $($state.location)), $ip
ssh     ssh -i $key -o UserKnownHostsFile=$WorkDir\known_hosts root@$ip
until   $($state.deadline_utc) UTC (then it deletes itself)
took    $([math]::Round($hours * 60)) min, about EUR $([math]::Round($hours * [double]$price.price_hourly.gross, 3)) so far
"@
