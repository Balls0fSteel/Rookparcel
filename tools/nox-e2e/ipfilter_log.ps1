# End-to-end check of the IP filter's Logger lines (issue #42) on Windows, without Python: the
# PowerShell twin of ipfilter_log.py (same steps, same expectations; see its notes).
#
#   powershell -NoProfile -File ipfilter_log.ps1 -Nox <rookparcel-nox.exe> -LangDir <lang folder>
#       [-Codes en,de,ja|all] [-Work <folder>] [-Parallel 8]
#
# Every nox runs at idle priority with no window; one PowerShell process per language.
param(
    [string]$Nox,
    [string]$LangDir,
    [string]$Codes = "all",
    [string]$Work = "",
    [int]$Parallel = 8,
    # internal: one language's run
    [string]$One = "",
    [int]$Index = 0,
    [int]$SeedPort = 0,
    [string]$Torrent = "",
    [string]$Password = "",
    # the seeder's session cookie (name=value): one login for all, since parallel logins from
    # one address count towards the Web UI's ban until each password check ends (SEC-03)
    [string]$SeedCookie = ""
)
$ErrorActionPreference = "Stop"
$Nox = [IO.Path]::GetFullPath($Nox)
$LangDir = [IO.Path]::GetFullPath($LangDir)
if (-not $Work) { $Work = Join-Path ([IO.Path]::GetTempPath()) ("rp-ipf-e2e-" + [guid]::NewGuid().ToString("N").Substring(0, 8)) }
New-Item -ItemType Directory -Force $Work | Out-Null

function Read-Table($code) {
    $t = @{}
    foreach ($line in [IO.File]::ReadAllLines((Join-Path $LangDir "$code.lng"), [Text.Encoding]::UTF8)) {
        if (-not $line -or $line.StartsWith("#") -or -not $line.Contains("=")) { continue }
        $i = $line.IndexOf("=")
        $t[$line.Substring(0, $i)] = $line.Substring($i + 1)
    }
    $t
}

# a regex for a filled template: {path} matches anything, the others their values
function Pattern($template, $values) {
    $rx = ""
    foreach ($part in [regex]::Split($template, "(\{[a-z]+\})")) {
        if ($part -match "^\{([a-z]+)\}$") {
            $name = $Matches[1]
            if ($name -eq "path") { $rx += ".+" } else { $rx += [regex]::Escape([string]$values[$name]) }
        } else {
            $rx += [regex]::Escape($part)
        }
    }
    "^" + $rx + "$"
}

function Start-Nox($tag, $web, $port, $save, $lang) {
    $state = Join-Path $Work "$tag-state"
    New-Item -ItemType Directory -Force $state, $save | Out-Null
    $psi = New-Object Diagnostics.ProcessStartInfo $Nox
    $psi.Arguments = "run --state-dir `"$state`" --config-dir `"$state`" --save `"$save`" --listen 127.0.0.1:$port " +
        "--webui 127.0.0.1:$web --webui-pass $Password --no-update-check"
    $psi.UseShellExecute = $false
    $psi.RedirectStandardInput = $true
    $psi.CreateNoWindow = $true
    $psi.WorkingDirectory = $Work
    if ($lang) { $psi.EnvironmentVariables["ROOKPARCEL_LANG"] = $lang }
    $p = [Diagnostics.Process]::Start($psi)
    $p.PriorityClass = "Idle"
    $n = @{ Tag = $tag; Web = $web; Port = $port; State = $state; Proc = $p; Session = $null }
    for ($i = 0; $i -lt 150; $i++) {
        try { Login $n; return $n } catch { Start-Sleep -Milliseconds 200 }
    }
    throw "$tag did not come up"
}

function Stop-Nox($n) {
    if ($n -and -not $n.Proc.HasExited) {
        try { $n.Proc.StandardInput.WriteLine("q"); $n.Proc.StandardInput.Flush() } catch {}
        if (-not $n.Proc.WaitForExit(30000)) { $n.Proc.Kill() }
    }
}

function Req($n, $method, $path, $body, $ctype) {
    $h = @{ "X-Requested-With" = "Rookparcel"; "Origin" = "http://127.0.0.1:$($n.Web)" }
    $p = @{ Uri = "http://127.0.0.1:$($n.Web)$path"; Method = $method; Headers = $h; UseBasicParsing = $true; TimeoutSec = 20 }
    if ($n.Session) { $p.WebSession = $n.Session } else { $p.SessionVariable = "sv" }
    if ($null -ne $body) { $p.Body = $body; $p.ContentType = $ctype }
    try {
        $r = Invoke-WebRequest @p
        if (-not $n.Session) { $n.Session = $sv }
        @{ Status = [int]$r.StatusCode; Text = [string]$r.Content }
    } catch [Net.WebException] {
        $resp = $_.Exception.Response
        if (-not $resp) { throw }
        $text = (New-Object IO.StreamReader $resp.GetResponseStream()).ReadToEnd()
        @{ Status = [int]$resp.StatusCode; Text = $text }
    }
}

function Login($n) {
    $n.Session = $null
    $r = Req $n POST "/api/v2/auth/login" "username=admin&password=$Password" "application/x-www-form-urlencoded"
    if ($r.Text.Trim() -ne "Ok.") { throw "login: $($r.Status) $($r.Text)" }
}

function Form($n, $path, $kv) {
    $body = ($kv.GetEnumerator() | ForEach-Object { [uri]::EscapeDataString($_.Key) + "=" + [uri]::EscapeDataString($_.Value) }) -join "&"
    Req $n POST $path $body "application/x-www-form-urlencoded"
}

function Add-Torrent($n, $file, $save) {
    $b = "----e2e" + [guid]::NewGuid().ToString("N")
    $enc = [Text.Encoding]::UTF8
    $ms = New-Object IO.MemoryStream
    foreach ($kv in @(@("savepath", $save), @("paused", "false"))) {
        $x = $enc.GetBytes("--$b`r`nContent-Disposition: form-data; name=`"$($kv[0])`"`r`n`r`n$($kv[1])`r`n"); $ms.Write($x, 0, $x.Length)
    }
    $x = $enc.GetBytes("--$b`r`nContent-Disposition: form-data; name=`"torrents`"; filename=`"t.torrent`"`r`nContent-Type: application/x-bittorrent`r`n`r`n"); $ms.Write($x, 0, $x.Length)
    $x = [IO.File]::ReadAllBytes($file); $ms.Write($x, 0, $x.Length)
    $x = $enc.GetBytes("`r`n--$b--`r`n"); $ms.Write($x, 0, $x.Length)
    Req $n POST "/api/v2/torrents/add" $ms.ToArray() "multipart/form-data; boundary=$b"
}

# ---- the Web UI's Logger tab through its WebSocket (/pa/ws), as the page reads it
function Ws-Connect($w) {
    $n = $w.Nox
    $w.Tcp = New-Object Net.Sockets.TcpClient("127.0.0.1", $n.Web)
    $w.Stream = $w.Tcp.GetStream()
    $cookie = ($n.Session.Cookies.GetCookies("http://127.0.0.1:$($n.Web)/") | ForEach-Object { "$($_.Name)=$($_.Value)" }) -join "; "
    $key = [Convert]::ToBase64String((1..16 | ForEach-Object { [byte](Get-Random -Max 256) }))
    $hs = "GET /pa/ws HTTP/1.1`r`nHost: 127.0.0.1:$($n.Web)`r`nUpgrade: websocket`r`nConnection: Upgrade`r`n" +
        "Sec-WebSocket-Key: $key`r`nSec-WebSocket-Version: 13`r`nOrigin: http://127.0.0.1:$($n.Web)`r`nCookie: $cookie`r`n`r`n"
    $x = [Text.Encoding]::ASCII.GetBytes($hs); $w.Stream.Write($x, 0, $x.Length)
    $w.Buf = New-Object Collections.Generic.List[byte]
    $w.Tcp.ReceiveTimeout = 5000
    while ($true) {
        $chunk = New-Object byte[] 4096
        $got = $w.Stream.Read($chunk, 0, 4096)
        if ($got -le 0) { throw "the WebSocket closed during the handshake" }
        $w.Buf.AddRange([byte[]]$chunk[0..($got - 1)])
        $text = [Text.Encoding]::ASCII.GetString($w.Buf.ToArray())
        $end = $text.IndexOf("`r`n`r`n")
        if ($end -ge 0) {
            if ($text -notmatch "^HTTP/1\.1 101 ") { throw "no WebSocket: $($text.Split("`r")[0])" }
            $w.Buf.RemoveRange(0, $end + 4)
            break
        }
    }
    Ws-Send $w 1 ([Text.Encoding]::UTF8.GetBytes((@{ t = "detail"; id = $w.Hash; tab = "logger" } | ConvertTo-Json -Compress)))
}

function Ws-Send($w, $op, [byte[]]$data) {
    $mask = [byte[]](1..4 | ForEach-Object { [byte](Get-Random -Max 256) })
    $head = New-Object Collections.Generic.List[byte]
    $head.Add([byte](0x80 -bor $op))
    if ($data.Length -lt 126) { $head.Add([byte](0x80 -bor $data.Length)) }
    else { $head.Add([byte](0x80 -bor 126)); $head.Add([byte]($data.Length -shr 8)); $head.Add([byte]($data.Length -band 0xFF)) }
    $head.AddRange($mask)
    for ($i = 0; $i -lt $data.Length; $i++) { $head.Add([byte]($data[$i] -bxor $mask[$i % 4])) }
    $x = $head.ToArray(); $w.Stream.Write($x, 0, $x.Length)
}

function Ws-Need($w, $count, $deadline) {
    while ($w.Buf.Count -lt $count) {
        $left = [int](($deadline - [DateTime]::UtcNow).TotalMilliseconds)
        if ($left -le 0) { return $false }
        $w.Tcp.ReceiveTimeout = [Math]::Max(50, $left)
        $chunk = New-Object byte[] 65536
        try { $got = $w.Stream.Read($chunk, 0, 65536) } catch [IO.IOException] { return $false }
        if ($got -le 0) { throw "closed" }
        $w.Buf.AddRange([byte[]]$chunk[0..($got - 1)])
    }
    $true
}

function Ws-Pump($w, $secs) {
    $deadline = [DateTime]::UtcNow.AddSeconds($secs)
    while ([DateTime]::UtcNow -lt $deadline) {
        try {
            if (-not (Ws-Need $w 2 $deadline)) { return }
            $op = $w.Buf[0] -band 0x0F; $len = $w.Buf[1] -band 0x7F; $at = 2
            if ($len -eq 126) {
                if (-not (Ws-Need $w 4 $deadline)) { return }
                $len = ([int]$w.Buf[2] -shl 8) -bor $w.Buf[3]; $at = 4
            } elseif ($len -eq 127) {
                if (-not (Ws-Need $w 10 $deadline)) { return }
                $len = 0; for ($i = 2; $i -lt 10; $i++) { $len = $len * 256 + $w.Buf[$i] }; $at = 10
            }
            if (-not (Ws-Need $w ($at + $len) ([DateTime]::UtcNow.AddSeconds(10)))) { return }
            $payload = [byte[]]$w.Buf.GetRange($at, $len).ToArray()
            $w.Buf.RemoveRange(0, $at + $len)
        } catch {
            # as the page does: connect again; the first message has the whole tail
            $w.Reconnects += 1
            try { $w.Tcp.Close() } catch {}
            Start-Sleep -Milliseconds 500
            Ws-Connect $w
            continue
        }
        if ($op -eq 1) {
            $msg = [Text.Encoding]::UTF8.GetString($payload) | ConvertFrom-Json
            if ($msg.t -eq "detail" -and $msg.tab -eq "logger") {
                $lines = @($msg.lines | ForEach-Object { [string]$_[1] })
                if ($msg.all) { $w.Lines = New-Object Collections.Generic.List[string] }
                foreach ($l in $lines) { $w.Lines.Add($l) }
            }
        } elseif ($op -eq 9) {
            Ws-Send $w 10 $payload
        } elseif ($op -eq 8) {
            $w.Reconnects += 1
            try { $w.Tcp.Close() } catch {}
            Start-Sleep -Milliseconds 500
            Ws-Connect $w
        }
    }
}

function Any-Match($lines, $rx) { foreach ($l in $lines) { if ($l -match $rx) { return $true } }; $false }

# ---- one language
if ($One) {
    $t = Read-Table $One
    $fails = New-Object Collections.Generic.List[string]
    $tag = "leech-$One"
    $save = Join-Path $Work "$tag-data"
    $state = Join-Path $Work "$tag-state"
    New-Item -ItemType Directory -Force $state | Out-Null
    [IO.File]::WriteAllText((Join-Path $state "ipfilter.dat"), "127.0.0.1`nnot a rule`n")
    $L = $null; $w = $null
    try {
        $L = Start-Nox $tag (19100 + $Index) (19600 + $Index) $save (Join-Path $LangDir "$One.lng")
        $r = Add-Torrent $L $Torrent $save
        if ($r.Status -ne 200) { $fails.Add("add the torrent: $($r.Text)") }
        $hash = $null
        for ($i = 0; $i -lt 60 -and -not $hash; $i++) {
            $list = (Req $L GET "/api/v2/torrents/info" $null $null).Text | ConvertFrom-Json
            if (@($list).Count -gt 0) { $hash = @($list)[0].hash } else { Start-Sleep -Milliseconds 500 }
        }
        if (-not $hash) { throw "the torrent is not listed" }
        $w = @{ Nox = $L; Hash = $hash; Lines = (New-Object Collections.Generic.List[string]); Reconnects = 0 }
        Ws-Connect $w
        Ws-Pump $w 2
        if (-not (Any-Match $w.Lines (Pattern $t.LogIpFilterUnused @{}))) { $fails.Add("1 unused list named at start") }
        $prefs = @{ "ipfilter.enable" = $true; "ip_filter_log_minutes" = 1; "webui.current_password" = $Password } | ConvertTo-Json -Compress
        $r = Req $L POST "/pa/prefs" ([Text.Encoding]::UTF8.GetBytes($prefs)) "application/json"
        if ($r.Status -ne 200 -and $r.Status -ne 204) { $fails.Add("2 filter on: $($r.Text)") }
        Ws-Pump $w 2
        $rules = Pattern $t.LogIpFilterRules @{ count = 1 }
        $skipped = Pattern $t.LogIpFilterSkipped @{ count = 1 }
        $iR = -1; $iS = -1
        for ($i = 0; $i -lt $w.Lines.Count; $i++) {
            if ($iR -lt 0 -and $w.Lines[$i] -match $rules) { $iR = $i }
            if ($iS -lt 0 -and $w.Lines[$i] -match $skipped) { $iS = $i }
        }
        if ($iR -lt 0) { $fails.Add("2 the rule count") }
        if ($iS -lt 0 -or ($iR -ge 0 -and $iS -ne $iR + 1)) { $fails.Add("2 the skipped line right after") }
        $seed = @{ Web = $SeedPort - 500; Port = $SeedPort; Session = (New-Object Microsoft.PowerShell.Commands.WebRequestSession) }
        $ck = $SeedCookie.Split("=", 2)
        $seed.Session.Cookies.Add((New-Object Net.Cookie($ck[0], $ck[1], "/", "127.0.0.1")))
        for ($k = 0; $k -lt 3; $k++) {
            Form $L "/api/v2/torrents/addPeers" @{ hashes = $hash; peers = "127.0.0.1:$SeedPort" } | Out-Null
            Form $seed "/api/v2/torrents/addPeers" @{ hashes = $hash; peers = "127.0.0.1:$($L.Port)" } | Out-Null
            Ws-Pump $w 1.5
        }
        $blocked = Pattern $t.LogIpFilterBlocked @{ addr = "127.0.0.1" }
        $nb = @($w.Lines | Where-Object { $_ -match $blocked }).Count
        if ($nb -ne 1) { $fails.Add("3 the blocked address once ($nb lines)") }
        $summary = Pattern $t.LogIpFilterBlockedSummary @{ minutes = 1; count = 1 }
        $end = [DateTime]::UtcNow.AddSeconds(150)
        while ([DateTime]::UtcNow -lt $end -and -not (Any-Match $w.Lines $summary)) { Ws-Pump $w 2 }
        if (-not (Any-Match $w.Lines $summary)) { $fails.Add("4 the summary") }
        if (Any-Match $w.Lines "peer 127\.0\.0\.1:\d+ blocked \(IpFilter\)") { $fails.Add("a per-block engine line") }
    } catch {
        $fails.Add("run: $_")
    } finally {
        if ($w -and $w.Tcp) { try { $w.Tcp.Close() } catch {} }
        Stop-Nox $L
    }
    $prefixes = @("LogIpFilterUnused", "LogIpFilterRules", "LogIpFilterSkipped", "LogIpFilterBlocked", "LogIpFilterBlockedSummary") |
        ForEach-Object { $t[$_].Split("{")[0] }
    $sample = @()
    if ($w) { $sample = @($w.Lines | Where-Object { $l = $_; @($prefixes | Where-Object { $l.StartsWith($_) }).Count -gt 0 } | Select-Object -First 8) }
    $result = @{ code = $One; fails = @($fails); sample = $sample; reconnects = $(if ($w) { $w.Reconnects } else { 0 }) }
    [IO.File]::WriteAllText((Join-Path $Work "result-$One.json"), ($result | ConvertTo-Json -Compress -Depth 4), [Text.Encoding]::UTF8)
    exit 0
}

# ---- the run: a seeder, then the languages, $Parallel at a time
$Password = "e2e-" + [guid]::NewGuid().ToString("N").Substring(0, 10)
if ($Codes -eq "all") { $list = Get-ChildItem $LangDir -Filter *.lng | ForEach-Object { $_.BaseName } | Sort-Object }
else { $list = $Codes.Split(",") | ForEach-Object { $_.Trim() } | Where-Object { $_ } }
Write-Output "work folder $Work; $($list.Count) languages, $Parallel at a time"
$seedDir = Join-Path $Work "seed-data"
New-Item -ItemType Directory -Force $seedDir | Out-Null
$data = Join-Path $seedDir "ipf-e2e.bin"
$bytes = New-Object byte[] (256 * 1024); (New-Object Random).NextBytes($bytes); [IO.File]::WriteAllBytes($data, $bytes)
$torrentFile = Join-Path $Work "t.torrent"
& $Nox create $data -o $torrentFile --v1 | Out-Null
$S = Start-Nox "seed" 19098 19598 $seedDir $null
$r = Add-Torrent $S $torrentFile $seedDir
if ($r.Status -ne 200) { throw "seeder add: $($r.Text)" }
$seedCookie = ($S.Session.Cookies.GetCookies("http://127.0.0.1:$($S.Web)/") | Select-Object -First 1 | ForEach-Object { "$($_.Name)=$($_.Value)" })
$running = @()
$i = 0
$self = $MyInvocation.MyCommand.Path
foreach ($code in $list) {
    while (@($running | Where-Object { -not $_.HasExited }).Count -ge $Parallel) { Start-Sleep -Milliseconds 300 }
    $a = "-NoProfile -ExecutionPolicy Bypass -File `"$self`" -Nox `"$Nox`" -LangDir `"$LangDir`" -Work `"$Work`" " +
        "-One $code -Index $i -SeedPort 19598 -Torrent `"$torrentFile`" -Password $Password -SeedCookie $seedCookie"
    $running += Start-Process powershell -ArgumentList $a -NoNewWindow -PassThru `
        -RedirectStandardOutput (Join-Path $Work "ps-$code.out") -RedirectStandardError (Join-Path $Work "ps-$code.err")
    $i++
}
$running | ForEach-Object { $_.WaitForExit() }
Stop-Nox $S
$bad = 0
foreach ($code in $list) {
    $f = Join-Path $Work "result-$code.json"
    if (-not (Test-Path $f)) { Write-Output "FAIL ${code}: no result ($(Get-Content (Join-Path $Work "ps-$code.err") -Raw))"; $bad++; continue }
    $res = [IO.File]::ReadAllText($f, [Text.Encoding]::UTF8) | ConvertFrom-Json
    if (@($res.fails).Count -gt 0) { Write-Output "FAIL ${code}: $($res.fails -join '; ')"; $bad++ }
    else { Write-Output "PASS ${code}" }
}
Write-Output ""
Write-Output "$($list.Count - $bad)/$($list.Count) languages passed"
foreach ($c in @("en", "de", "hu", "ja", "ar", "zh-Hans")) {
    $f = Join-Path $Work "result-$c.json"
    if (Test-Path $f) {
        $res = [IO.File]::ReadAllText($f, [Text.Encoding]::UTF8) | ConvertFrom-Json
        Write-Output "  ${c}: $($res.sample -join ' | ') (reconnects $($res.reconnects))"
    }
}
if ($bad -eq 0) { Remove-Item -Recurse -Force $Work -ErrorAction SilentlyContinue }
exit $bad
