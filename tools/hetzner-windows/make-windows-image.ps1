<#
Turns a server made by new-windows-vm.ps1 into a reusable snapshot with the build tools, then
deletes the server. Build it on the smallest type (cx23, 40 GB disk): a snapshot starts only on
types with at least its disk, and new-from-snapshot.ps1 grows C: on bigger ones.

    .\new-windows-vm.ps1 -TokenFile ~/dev/Hetzner_API_Key.md -Type cx23 -WorkDir <dir>
    .\make-windows-image.ps1 -TokenFile ~/dev/Hetzner_API_Key.md -Id <server id> -WorkDir <dir>

On the server: Visual Studio 2022 Build Tools (C++ workload), Rust stable through rustup (minimal
profile, clippy, rustfmt) and Git. Then the self-delete task and its token (C:\winlab), the
installers and the temp folders go, the server shuts down and Hetzner takes the snapshot
(labels purpose=winlab-image, os=windows-server-2025). The SSH key and the Administrator password
of the install are copied to -KeyDir (default ~/.ssh/winlab-image, .pub, .password): every server
made from the snapshot takes that key and that password. No API token is left in the snapshot.

-ReplaceOld deletes older winlab-image snapshots once the new one is ready.
#>
param(
    [Parameter(Mandatory)][string]$TokenFile,
    [Parameter(Mandatory)][long]$Id,
    [Parameter(Mandatory)][string]$WorkDir,
    [string]$KeyDir = (Join-Path $HOME '.ssh'),
    [string]$Description = "winlab Windows Server 2025, VS 2022 Build Tools, Rust $(Get-Date -Format yyyy-MM-dd)",
    [switch]$ReplaceOld,
    # Leave the server after the snapshot (it is deleted otherwise).
    [switch]$KeepServer
)
$ErrorActionPreference = 'Stop'
$started = Get-Date
function Say([string]$m) { "{0:HH:mm:ss} +{1,3:n0} min  {2}" -f (Get-Date), ((Get-Date) - $started).TotalMinutes, $m }
$main = [regex]::Match((Get-Content -Raw $TokenFile), '(?m)^MAIN TOKEN:\s*([A-Za-z0-9]{64})').Groups[1].Value
if (-not $main) { throw "no MAIN TOKEN in $TokenFile" }
function Invoke-Hcloud([string]$Method, [string]$Path, $Body) {
    $a = @{ Method = $Method; Uri = "https://api.hetzner.cloud/v1$Path"; Headers = @{ Authorization = "Bearer $main" }
            ContentType = 'application/json' }
    if ($Body) { $a.Body = $Body | ConvertTo-Json -Depth 6 }
    Invoke-RestMethod @a
}
function Wait-Action($action) {
    while ($action.status -eq 'running') { Start-Sleep 5; $action = (Invoke-Hcloud GET "/actions/$($action.id)").action }
    if ($action.status -ne 'success') { throw "action $($action.command) failed: $($action.error.message)" }
}

$server = (Invoke-Hcloud GET "/servers/$Id").server
if ($server.labels.purpose -ne 'winlab') { throw "server $Id ($($server.name)) is not a winlab server" }
$ip = $server.public_net.ipv4.ip
$key = Join-Path $WorkDir 'id_winlab'
$known = Join-Path $WorkDir 'known_hosts_windows'
$ssh = @('-i', $key, '-o', 'StrictHostKeyChecking=no', '-o', "UserKnownHostsFile=$known", '-o', 'BatchMode=yes',
         '-o', 'ServerAliveInterval=30', "Administrator@$ip")
Say "server $Id ($($server.name), $($server.server_type.name), disk $($server.server_type.disk) GB), $ip"

# Runs a script on the server from a file: piped in on stdin, the native programs it starts
# (cmd, rustup-init) would read the rest of the script as their own input.
function Invoke-Remote([string]$Script, [string]$Name) {
    $local = Join-Path $WorkDir $Name
    [IO.File]::WriteAllText($local, ($Script -replace "`r?`n", "`r`n"))
    scp -q @($ssh[0..($ssh.Count - 2)]) $local "$($ssh[-1]):C:/Users/Administrator/$Name"
    if ($LASTEXITCODE) { throw "could not copy $Name" }
    ssh @ssh "powershell -NoProfile -ExecutionPolicy Bypass -File C:\Users\Administrator\$Name"
}

# Tools. PowerShell 5.1 turns a native program's stderr into errors, so they run through cmd.
$setup = @'
$ProgressPreference = 'SilentlyContinue'
New-Item -ItemType Directory -Force C:\t | Out-Null
Invoke-WebRequest https://aka.ms/vs/17/release/vs_buildtools.exe -OutFile C:\t\vs_buildtools.exe
$p = Start-Process C:\t\vs_buildtools.exe -Wait -PassThru -ArgumentList '--quiet','--wait','--norestart','--nocache','--add','Microsoft.VisualStudio.Workload.VCTools','--includeRecommended'
"vs_buildtools exit $($p.ExitCode)"
Invoke-WebRequest https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-msvc/rustup-init.exe -OutFile C:\t\rustup-init.exe
cmd /c "C:\t\rustup-init.exe -y --profile minimal --default-toolchain stable -c clippy -c rustfmt 2>&1" | Select-Object -Last 1
$git = (Invoke-RestMethod https://api.github.com/repos/git-for-windows/git/releases/latest).assets |
    Where-Object name -Match '^Git-[\d.]+-64-bit\.exe$' | Select-Object -First 1
Invoke-WebRequest $git.browser_download_url -OutFile C:\t\git.exe
$p = Start-Process C:\t\git.exe -Wait -PassThru -ArgumentList '/VERYSILENT','/NORESTART','/NOCANCEL','/SP-','/SUPPRESSMSGBOXES'
"git exit $($p.ExitCode)"
cmd /c "%USERPROFILE%\.cargo\bin\cargo.exe --version 2>&1"
cmd /c "%USERPROFILE%\.cargo\bin\cargo.exe clippy --version 2>&1"
cmd /c "`"C:\Program Files\Git\cmd\git.exe`" --version 2>&1"
'@
Say 'installing VS Build Tools, Rust and Git (about 10 min)'
$out = Invoke-Remote $setup 'winlab-setup.ps1'
$out | ForEach-Object { "    $_" }
if (-not ($out -match '^cargo \d') -or -not ($out -match 'vs_buildtools exit (0|3010)')) { throw 'the tools did not install' }

$clean = @'
Unregister-ScheduledTask -TaskName winlab-deadline -Confirm:$false -ErrorAction SilentlyContinue
Remove-Item -Recurse -Force C:\winlab, C:\t, "$env:TEMP\*", C:\Windows\Temp\*, C:\Users\Administrator\winlab-setup.ps1 -ErrorAction SilentlyContinue
Remove-Item -Recurse -Force "$env:USERPROFILE\.cargo\registry" -ErrorAction SilentlyContinue
Get-ChildItem C:\ProgramData\ssh\logs -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
cmd /c "dism /online /cleanup-image /startcomponentcleanup 2>&1" | Select-Object -Last 1
Remove-Item -Force $PSCommandPath -ErrorAction SilentlyContinue
if (Get-ScheduledTask -TaskName winlab-deadline -ErrorAction SilentlyContinue) { 'deadline left' }
elseif (Test-Path C:\winlab) { 'token folder left' } else { 'clean' }
'@
Say 'removing the self-delete task, its token and the installers'
$out = Invoke-Remote $clean 'winlab-clean.ps1'
if (-not ($out -match '^clean$')) { throw "clean-up failed: $out" }

New-Item -ItemType Directory -Force $KeyDir | Out-Null
$dst = Join-Path $KeyDir 'winlab-image'
Copy-Item -Force $key $dst; Copy-Item -Force "$key.pub" "$dst.pub"
Copy-Item -Force (Join-Path $WorkDir 'administrator-password.txt') "$dst.password"
if (-not $IsWindows) { chmod 600 $dst "$dst.password" }

Say 'shutting down'
Wait-Action (Invoke-Hcloud POST "/servers/$Id/actions/shutdown").action
for ($i = 0; $i -lt 60 -and (Invoke-Hcloud GET "/servers/$Id").server.status -ne 'off'; $i++) { Start-Sleep 5 }
if ((Invoke-Hcloud GET "/servers/$Id").server.status -ne 'off') { Wait-Action (Invoke-Hcloud POST "/servers/$Id/actions/poweroff").action }

Say 'taking the snapshot'
$r = Invoke-Hcloud POST "/servers/$Id/actions/create_image" @{ type = 'snapshot'; description = $Description
                                                              labels = @{ purpose = 'winlab-image'; os = 'windows-server-2025' } }
Wait-Action $r.action
$image = (Invoke-Hcloud GET "/images/$($r.image.id)").image
Say "snapshot $($image.id): $($image.image_size) GB stored, needs a $($image.disk_size) GB disk"

if ($ReplaceOld) {
    $old = (Invoke-Hcloud GET '/images?type=snapshot&label_selector=purpose%3Dwinlab-image').images | Where-Object id -NE $image.id
    foreach ($o in $old) { Invoke-Hcloud DELETE "/images/$($o.id)" | Out-Null; Say "deleted the older snapshot $($o.id)" }
}
if (-not $KeepServer) { Invoke-Hcloud DELETE "/servers/$Id" | Out-Null; Say "deleted server $Id" }
@"

image   $($image.id) ($($image.description))
key     $dst (and .pub, .password)
deploy  new-from-snapshot.ps1 -TokenFile <file>
"@
