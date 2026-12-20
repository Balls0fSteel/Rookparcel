# The D109 hand checks (docs/work/backup.md) as functions, driven through RpApp.ps1. run.ps1
# calls them; each prints PASS/FAIL lines through Write-RpResult and leaves no Rookparcel
# running. Checks 1-6 work on the default profile of the logged-on user, restored from
# $Xos\baseline (the three test torrents, 'folder' labelled, 'small' stopped) before each.
. "$PSScriptRoot\RpApp.ps1"

function Invoke-RpStep([string]$Check, [scriptblock]$Body) {
    <# Runs one check; an exception is a FAIL line with a screenshot of the screen in $XosOut. #>
    try { & $Body }
    catch {
        $shot = "$XosOut\fail-$($Check -replace '[^\w-]', '_')-$(Get-Date -Format HHmmss).png"
        try { Save-RpScreenshot -Path $shot } catch { $shot = '(no screenshot)' }
        Write-RpResult $Check $false "stopped: $($_.Exception.Message) at $($_.InvocationInfo.ScriptLineNumber); screen: $shot"
    } finally { Stop-RpAll }
}

function Test-RpZipLayout([string]$Check, $Zip, [string]$Secrets) {
    $want = @('rookparcel-backup.ini', 'README.txt', 'settings/rookparcel.ini')
    foreach ($h in $Hashes.Values) { $want += "torrents/$h.torrent", "torrents/$h.ini" }
    $missing = @($want | Where-Object { -not $Zip.Contains($_) })
    $m = $Zip['rookparcel-backup.ini']
    $man = @{}
    foreach ($k in 'format', 'version', 'os', 'gui', 'secrets', 'torrents', 'store') { $man[$k] = Get-RpIniValue $m $k }
    $ok = -not $missing -and $man.format -eq 'rookparcel-backup' -and $man.version -eq '1' -and $man.os -eq 'windows' -and
          $man.gui -eq 'win32' -and $man.secrets -eq $Secrets -and $man.torrents -eq '3'
    Write-RpResult $Check $ok ("entries: $($Zip.Count), missing: [$($missing -join ', ')]; manifest format=$($man.format) version=$($man.version) os=$($man.os) gui=$($man.gui) store=$($man.store) secrets=$($man.secrets) torrents=$($man.torrents)")
    $man
}

# ---- 1. The submenu

function Test-RpCheck1 {
    Invoke-RpStep '1 menu' {
        Restore-RpBaseline
        $app = Start-Rp
        $menu = Open-RpMenu $app.Window @('File', 'Export/Import')
        $items = @(Get-RpMenuItems $menu | Where-Object { -not $_.Separator })
        Close-RpMenus $app.Window
        $names = @($items | ForEach-Object Name)
        $want = @('Export Backup', 'Import Backup', 'Import from qBittorrent', "Import from $([char]0xB5)Torrent")
        $ok = ($names -join '|') -eq ($want -join '|') -and -not ($items | Where-Object { -not $_.Enabled })
        Write-RpResult '1 menu: File > Export/Import items and order' $ok ($names -join ' | ')
        # a remote window on this one's Web UI (File > Connect to Remote... starts rookparcel --remote)
        $remote = Start-Rp -Arguments '--remote' -NoWindow
        $dlg = Wait-RpWindow -ProcessId $remote.Process.Id -Title 'Connect to Remote*' -TimeoutSec 20
        Set-RpText (Find-RpControl -Parent $dlg -AutomationId '100' -ControlType Edit) '127.0.0.1'
        Set-RpText (Find-RpControl -Parent $dlg -AutomationId '101' -ControlType Edit) "$WebPort"
        Set-RpText (Find-RpControl -Parent $dlg -AutomationId '102' -ControlType Edit) 'admin'
        Set-RpText (Find-RpControl -Parent $dlg -AutomationId '103' -ControlType Edit) $WebPass
        Set-RpCheck (Find-RpControl -Parent $dlg -AutomationId '104' -ControlType CheckBox) -Off
        Push-RpButton $dlg -AutomationId '1'
        # plain HTTP on loopback: a question first
        try { Close-RpMessageBox (Wait-RpMessageBox -ProcessId $remote.Process.Id -TimeoutSec 5) 'Yes' } catch { }
        $remote.Window = Get-RpMainWindow $remote.Process.Id 30
        $menu = Open-RpMenu $remote.Window @('File', 'Export/Import')
        $items = @(Get-RpMenuItems $menu | Where-Object { -not $_.Separator })
        Close-RpMenus $remote.Window
        $greyed = @($items | Where-Object { -not $_.Enabled }).Count
        Write-RpResult '1 menu: greyed in a remote window' ($greyed -eq $items.Count -and $items.Count -eq 4) "$greyed of $($items.Count) greyed (window '$($remote.Window.Name)')"
        Stop-Rp $remote
        Stop-Rp $app
    }
}

# ---- 2. Export

function Test-RpCheck2 {
    Invoke-RpStep '2 export' {
        Restore-RpBaseline
        $app = Start-Rp
        $plain = "$XosOut\plain.zip"; $secret = "$XosOut\secrets.zip"
        $msg = Export-RpBackup -App $app -Path $plain -Shot "$XosOut\export-dialog.png"
        Write-RpResult '2 export: without passwords, the zip is written' ((Test-Path $plain) -and $msg -like 'Saved the settings and torrent list to *Torrents: 3.*') $msg
        $z = Read-RpZip $plain
        Test-RpZipLayout '2 export: zip layout (no secrets)' $z '0' | Out-Null
        $hash = Get-RpIniValue (Get-Content -Raw "$AppData\rookparcel.ini") 'webui.password'
        $leak = @($z.Keys | Where-Object { $z[$_] -like "*$hash*" -or $z[$_] -match '(?m)^webui\.password=' })
        Write-RpResult '2 export: no Web UI password without the box' (-not $leak -and $hash) "password hash in the profile: $([bool]$hash); found in: [$($leak -join ', ')]"
        $f = $z["torrents/$($Hashes.folder).ini"]; $s = $z["torrents/$($Hashes.small).ini"]
        $ok = (Get-RpIniValue $f 'pref.label') -eq 'xos-label' -and ((Get-RpIniValue $s 'paused') -eq '1' -or (Get-RpIniValue $s 'pref.paused') -eq '1')
        Write-RpResult '2 export: records carry the label and the stop' $ok "folder pref.label=$(Get-RpIniValue $f 'pref.label'); small paused=$(Get-RpIniValue $s 'paused') pref.paused=$(Get-RpIniValue $s 'pref.paused')"
        $msg = Export-RpBackup -App $app -Path $secret -Secrets
        $z = Read-RpZip $secret
        Test-RpZipLayout '2 export: zip layout (with secrets)' $z '1' | Out-Null
        $inZip = Get-RpIniValue $z['settings/rookparcel.ini'] 'webui.password'
        Write-RpResult '2 export: the Web UI password in plain text with the box' ($inZip -and $inZip -eq $hash) "settings/rookparcel.ini webui.password=$(if ($inZip) { $inZip.Substring(0, [Math]::Min(30, $inZip.Length)) + '...' })"
        Copy-Item -Force $plain "$XosOut\windows.zip"
        Stop-Rp $app
    }
}

# ---- 3. Refusals

function Test-RpCheck3 {
    Invoke-RpStep '3 refusals' {
        $plain = "$XosOut\plain.zip"
        if (-not (Test-Path $plain)) { throw 'plain.zip is missing: run check 2 first' }
        $broken = "$XosOut\broken-record.zip"; $notzip = "$XosOut\not-a-zip.zip"
        $entry = "torrents/$($Hashes.single).ini"
        Edit-RpZipEntry -Zip $plain -Out $broken -Name $entry -Change {
            param($t)
            $lines = [Collections.Generic.List[string]]($t -split "`n")
            $lines.Insert(3, 'this line has no equals sign')
            $lines -join "`n"
        }
        $badLine = 4
        Set-Content -Path $notzip -Value 'This is a text file, not a zip.' -Encoding ASCII
        Restore-RpBaseline
        $app = Start-Rp
        $web = Connect-RpWeb
        $before = Get-RpFingerprint
        $list = (Get-RpTorrents $web | ForEach-Object hash | Sort-Object) -join ','
        Set-RpClipboard 'empty'
        $wiz = Open-RpImport $app
        $r = Open-RpImportZip -App $app -Wizard $wiz -Zip $broken
        $report = if ($r -eq 'refused') { Get-RpWizardReport $wiz } else { '' }
        $ok = $r -eq 'refused' -and $report -like "*$entry*" -and $report -match "line $badLine\b|:$badLine\b" -and $report -like '*this line has no equals sign*'
        Write-RpResult '3 refusals: a broken record line is reported with file, line and reason' $ok "page: $r; report: $($report -replace "`r?`n", ' / ')"
        if (-not $ok) { Save-RpScreenshot $wiz "$XosOut\fail-3-broken.png" }
        Push-RpButton $wiz 'Copy Report'
        Start-Sleep -Milliseconds 500
        $clip = Get-RpClipboard
        $same = $clip -and ($clip -replace "`r`n", "`n").Trim() -eq ($report -replace "`r`n", "`n").Trim()
        Write-RpResult '3 refusals: Copy Report puts the report on the clipboard' $same "clipboard $($clip.Length) chars, report $($report.Length)"
        Push-RpButton $wiz '< Back'
        Wait-RpUntil -TimeoutSec 5 -What 'the source page' -Condition { Find-RpControl -Parent $wiz -Name 'Where is the backup?' -ControlType Text -TimeoutSec 0 } | Out-Null
        $r = Open-RpImportZip -App $app -Wizard $wiz -Zip $notzip
        $report = if ($r -eq 'refused') { Get-RpWizardReport $wiz } else { $r }
        Write-RpResult '3 refusals: a file that is not a zip is refused' ($r -eq 'refused' -or $r -like 'box:*') "page: $r; report: $($report -replace "`r?`n", ' / ')"
        Push-RpButton $wiz 'Cancel'
        Wait-RpWindowGone $wiz
        $after = Get-RpFingerprint
        $list2 = (Get-RpTorrents $web | ForEach-Object hash | Sort-Object) -join ','
        Write-RpResult '3 refusals: nothing in the profile changed' ($before -eq $after -and $list -eq $list2) "files same: $($before -eq $after); list same: $($list -eq $list2)"
        Stop-Rp $app
    }
}

# ---- 4. Add

function Test-RpCheck4 {
    Invoke-RpStep '4 add' {
        Restore-RpBaseline
        $app = Start-Rp
        $web = Connect-RpWeb
        Invoke-RpWeb $web 'torrents/delete' @{ hashes = $Hashes.single; deleteFiles = 'false' } | Out-Null
        Wait-RpUntil -TimeoutSec 10 -What 'single removed' -Condition { -not (Get-RpTorrents $web | Where-Object hash -eq $Hashes.single) } | Out-Null
        $wiz = Open-RpImport $app
        $r = Open-RpImportZip -App $app -Wizard $wiz -Zip "$XosOut\plain.zip"
        if ($r -ne 'opened') { throw "the backup did not open: $r" }
        $log = Complete-RpImport -App $app -Wizard $wiz -How Add
        Write-RpResult '4 add: the question' ($log.Question -like 'Add from backup* (Torrents: 1)*') ($log.Question -replace "`r?`n", ' / ')
        $done = Wait-RpMessageBox -ProcessId $app.Process.Id -TimeoutSec 30
        $text = $done.Text
        Close-RpMessageBox $done 'OK'
        Write-RpResult '4 add: the summary says one added, two left out' ($text -like '*Torrents added from the backup: 1.*' -and $text -like '*Skipped: 2.*') ($text -replace "`r?`n", ' / ')
        $rows = Wait-RpSettled $web $Hashes.Values 120
        $bad = Test-RpTestState $rows
        Write-RpResult '4 add: all three in the list at 100 % (label and stop kept)' (-not $bad) $(if ($bad) { $bad } else { 'single back, rechecked to 100 %' })
        $lines = @(Get-RpLoggerLines $app.Window)
        $in = @($lines | Where-Object { $_ -like '*Imported from the backup: xos-single.bin*' })
        $out = @($lines | Where-Object { $_ -like '*Not imported from the backup:*already in the list*' })
        Write-RpResult '4 add: Logger lines' ($in.Count -eq 1 -and $out.Count -eq 2) (($in + $out) -join ' / ')
        Stop-Rp $app
    }
}

# ---- 5. A new profile

function Test-RpCheck5 {
    Invoke-RpStep '5 new profile' {
        Restore-RpBaseline
        $app = Start-Rp
        $name = 'xos-new'
        $wiz = Open-RpImport $app
        $r = Open-RpImportZip -App $app -Wizard $wiz -Zip "$XosOut\plain.zip"
        if ($r -ne 'opened') { throw "the backup did not open: $r" }
        $log = Complete-RpImport -App $app -Wizard $wiz -How New -Name $name
        Write-RpResult '5 new profile: the question' ($log.Question -like "*$name*") ($log.Question -replace "`r?`n", ' / ')
        # the new profile starts once its message is answered
        try { $box = Wait-RpMessageBox -ProcessId $app.Process.Id -TimeoutSec 20; $said = $box.Text; Close-RpMessageBox $box 'OK' } catch { $said = '(no message)' }
        $new = Wait-RpProcess -Like "*--profile*$name*" -Not @($app.Process.Id) -TimeoutSec 60
        $dir = "$AppData\profiles\$name"
        $ini = if (Test-Path "$dir\rookparcel.ini") { Get-Content -Raw "$dir\rookparcel.ini" } else { '' }
        $ok = (Test-Path "$dir\state") -and (Get-RpIniValue $ini 'webui.listen') -eq "127.0.0.1:$WebPort" -and (Get-RpIniValue $ini 'dir.download') -eq $XosDl
        Write-RpResult '5 new profile: made with the backup''s settings, started in its own process' $ok "pid $($new.Process.Id) '$($new.CommandLine)'; window '$($new.Window.Name)'; $said"
        $rows = Wait-RpUntil -TimeoutSec 90 -PollMs 1000 -What 'three finished rows' -Condition {
            $l = Find-RpControl -Parent $new.Window -AutomationId '12' -ClassName SysListView32 -TimeoutSec 0
            if (-not $l) { return $null }
            $rr = @(Get-RpListRows $l -Headers)
            if ($rr.Count -eq 3 -and -not ($rr | Where-Object { $_.Status -notin 'Seeding', 'Finished', 'Stopped' })) { , $rr } else { $null }
        }
        $label = ($rows | Where-Object Name -eq 'xos-folder').Label
        $small = ($rows | Where-Object Name -eq 'xos-small.txt').Status
        # a stopped torrent at 100 % says Finished; Stopped is one at less (not checked)
        $running = @($rows | Where-Object { $_.Name -ne 'xos-small.txt' -and $_.Status -ne 'Seeding' })
        Write-RpResult '5 new profile: its window lists the three torrents, checked, label and stop kept' ($label -eq 'xos-label' -and $small -eq 'Finished' -and -not $running) (($rows | ForEach-Object { "$($_.Name)=$($_.Status)/$($_.Label)" }) -join ', ')
        Stop-Rp $new
        Stop-Rp $app
        Remove-Item -Recurse -Force $dir -ErrorAction SilentlyContinue
    }
}

# ---- 6. Replace

function Test-RpCheck6 {
    Invoke-RpStep '6 replace' {
        Restore-RpBaseline
        $app = Start-Rp
        $web = Connect-RpWeb
        $limit0 = (Invoke-RpWeb $web 'app/preferences').up_limit
        Invoke-RpWeb $web 'app/setPreferences' @{ json = '{"up_limit":123456}' } | Out-Null
        Invoke-RpWeb $web 'torrents/delete' @{ hashes = $Hashes.small; deleteFiles = 'false' } | Out-Null
        Start-Sleep 1
        $limit1 = (Invoke-RpWeb $web 'app/preferences').up_limit
        # the backup with passwords and keys: without them the Web UI has no login afterwards
        $wiz = Open-RpImport $app
        $r = Open-RpImportZip -App $app -Wizard $wiz -Zip "$XosOut\secrets.zip"
        if ($r -ne 'opened') { throw "the backup did not open: $r" }
        $old = $app.Process.Id
        $log = Complete-RpImport -App $app -Wizard $wiz -How Replace
        Write-RpResult '6 replace: the question' ($log.Question -like 'Replace this profile*') ($log.Question -replace "`r?`n", ' / ')
        $exited = $app.Process.WaitForExit(60000)
        $new = Wait-RpProcess -Like '*--after-restore*' -Not @($old) -TimeoutSec 60
        Write-RpResult '6 replace: Rookparcel quits and starts again with --after-restore' $exited "old pid $old exited: $exited; new pid $($new.Process.Id): $($new.CommandLine)"
        $web = Connect-RpWeb
        $rows = Wait-RpSettled $web $Hashes.Values 120
        $bad = Test-RpTestState $rows
        $limit2 = (Invoke-RpWeb $web 'app/preferences').up_limit
        Write-RpResult '6 replace: the backup''s torrents and settings are back' (-not $bad -and $limit2 -eq $limit0) "torrents: $(if ($bad) { $bad } else { 'all three, label and stop' }); up_limit $limit0 -> $limit1 -> $limit2"
        $lines = @(Get-RpLoggerLines $new.Window | Where-Object { $_ -like '*before-restore*' })
        $kept = @(Get-ChildItem -Directory $AppData -Filter 'before-restore-*') + @(Get-ChildItem -Directory "$AppData\state" -Filter 'before-restore-*' -ErrorAction SilentlyContinue)
        $oldIni = @($kept | ForEach-Object { Join-Path $_.FullName 'rookparcel.ini' } | Where-Object { Test-Path $_ })
        $oldHasLimit = $oldIni -and ((Get-Content -Raw $oldIni[0]) -match 'up_limit|upload_rate|ul_limit|123456')
        Write-RpResult '6 replace: the Logger names where the old files went, and they are there' ($lines.Count -ge 1 -and $kept.Count -ge 1 -and $oldIni) ("Logger: $($lines -join ' / '); folders: $(($kept | ForEach-Object { $_.FullName.Substring($AppData.Length) }) -join ', '); old settings kept: $([bool]$oldIni), with the changed limit: $oldHasLimit")
        $pending = Test-Path "$AppData\.restore-pending"
        Write-RpResult '6 replace: nothing left staged' (-not $pending) ".restore-pending present: $pending"

        # the restarted process killed at once: the next start finishes the swap or refuses cleanly
        Invoke-RpWeb $web 'torrents/delete' @{ hashes = $Hashes.single; deleteFiles = 'false' } | Out-Null
        Start-Sleep 1
        $app = $new
        $wiz = Open-RpImport $app
        $r = Open-RpImportZip -App $app -Wizard $wiz -Zip "$XosOut\secrets.zip"
        $old = $app.Process.Id
        Complete-RpImport -App $app -Wizard $wiz -How Replace | Out-Null
        $killed = Wait-RpProcess -Like '*--after-restore*' -Not @($old) -TimeoutSec 60 -NoWindow
        Stop-Process -Id $killed.Process.Id -Force
        $app.Process.WaitForExit(30000) | Out-Null
        $stagedAfterKill = Test-Path "$AppData\.restore-pending"
        Write-RpResult '6 replace: restarted process killed at once' $true "pid $($killed.Process.Id) killed; .restore-pending left: $stagedAfterKill"
        $again = Start-Rp
        $boxes = @(Get-RpMessageBoxes $again.Process.Id)
        $web = Connect-RpWeb
        $rows = Wait-RpSettled $web $Hashes.Values 120
        $bad = Test-RpTestState $rows
        $pending = Test-Path "$AppData\.restore-pending"
        $kept2 = @(Get-ChildItem -Directory $AppData -Filter 'before-restore-*').Count
        Write-RpResult '6 replace: a plain start after the kill ends with the backup''s state' (-not $bad -and -not $pending) "torrents: $(if ($bad) { $bad } else { 'all three' }); staged left: $pending; before-restore folders: $kept2; boxes: $(($boxes | ForEach-Object Text) -join ' / ')"
        # a second start while one runs: forwarded, not a second writer
        $second = Start-Process $Exe -PassThru
        $gone = $second.WaitForExit(15000)
        Write-RpResult '6 replace: a second start hands over and exits' ($gone -and -not $again.Process.HasExited) "second exited: $gone"
        Stop-Rp $again
    }
}

# ---- 7. Other systems' backups

function Test-RpCheck7 {
    param([string[]]$Zips = @(Get-ChildItem "$Xos\zips\*.zip" -ErrorAction SilentlyContinue | Where-Object Name -ne 'windows.zip' | ForEach-Object FullName))
    if (-not $Zips) { Write-RpResult '7 cross-OS' $false "no other system's zip in $Xos\zips"; return }
    foreach ($zip in $Zips) {
        $os = [IO.Path]::GetFileNameWithoutExtension($zip)
        Invoke-RpStep "7 $os" {
            New-RpEmptyProfile
            Reset-RpData
            $z = Read-RpZip $zip
            # what the other system had: each torrent's folder, label and stop, from its records
            $want = @{}
            foreach ($n in 'single', 'folder', 'small') {
                $rec = $z["torrents/$($Hashes[$n]).ini"]
                $paused = (Get-RpIniValue $rec 'paused') -eq '1' -and (Get-RpIniValue $rec 'auto_managed') -ne '1'
                $want[$n] = [pscustomobject]@{ Save = (Get-RpIniValue $rec 'save_path'); Label = [string](Get-RpIniValue $rec 'pref.label'); Stopped = $paused }
            }
            $saveFrom = $want.single.Save
            $app = Start-Rp
            $web = Connect-RpWeb
            $wiz = Open-RpImport $app
            $r = Open-RpImportZip -App $app -Wizard $wiz -Zip $zip
            if ($r -ne 'opened') { throw "the backup did not open: $r" }
            # the folders page lists roots: the torrents' folder or one above it. The root goes to
            # a folder here in which the rest of the path leads to this computer's copy of the data
            # (a junction), and every other folder of the other system there too.
            Push-RpButton $wiz 'Next >'
            Wait-RpUntil -TimeoutSec 10 -What 'the folders page' -Condition { Find-RpControl -Parent $wiz -Name 'In the backup' -ControlType Text -TimeoutSec 0 } | Out-Null
            $roots = @()
            for ($i = 0; $i -lt 64; $i++) {
                $from = Find-RpControl -Parent $wiz -AutomationId ([string](2000 + 5 * $i)) -TimeoutSec 0
                if (-not $from) { break }
                $roots += Get-RpText $from
            }
            Push-RpButton $wiz '< Back'
            Wait-RpUntil -TimeoutSec 10 -What 'the about page' -Condition { Find-RpControl -Parent $wiz -Name 'Made by Rookparcel' -Like -ControlType Text -TimeoutSec 0 } | Out-Null
            $root = $roots | Where-Object { $saveFrom -eq $_ -or $saveFrom.StartsWith($_.TrimEnd('/') + '/') } | Sort-Object Length -Descending | Select-Object -First 1
            Write-RpResult "7 ${os}: the folders page shows the other system's folder" ([bool]$root) "save_path in the zip: $saveFrom; rows: $($roots -join ' | ')"
            $here = "$Xos\map\$os"
            if (Test-Path $here) { cmd /c rmdir /s /q $here }
            New-Item -ItemType Directory -Force $here | Out-Null
            $rest = if ($root) { $saveFrom.Substring($root.TrimEnd('/').Length).Trim('/') } else { '' }
            if ($rest) {
                $link = Join-Path $here ($rest -replace '/', '\')
                New-Item -ItemType Directory -Force (Split-Path $link) | Out-Null
                cmd /c mklink /J "$link" "$XosDl" | Out-Null
                $map = @{ $root = $here }
            } else { $map = @{ $root = $XosDl } }
            $log = Complete-RpImport -App $app -Wizard $wiz -How Add -Map $map -MapRest $here -ShotDir $XosOut
            try { $done = Wait-RpMessageBox -ProcessId $app.Process.Id -TimeoutSec 30; Close-RpMessageBox $done 'OK'; $said = $done.Text } catch { $said = '(no summary)' }
            $rows = Wait-RpSettled $web $Hashes.Values 120
            $bad = @()
            foreach ($n in 'single', 'folder', 'small') {
                $row = $rows | Where-Object hash -eq $Hashes[$n]
                if (-not $row) { $bad += "$n missing"; continue }
                if ($row.progress -lt 1) { $bad += "$n at $([math]::Round($row.progress * 100, 1)) % ($($row.state))" }
                if ($row.category -ne $want[$n].Label) { $bad += "$n label '$($row.category)', the zip says '$($want[$n].Label)'" }
                $stopped = $row.state -match 'stopped|paused'
                if ($stopped -ne $want[$n].Stopped) { $bad += "$n stopped=$stopped, the zip says $($want[$n].Stopped)" }
            }
            $paths = ($rows | ForEach-Object { $_.save_path } | Sort-Object -Unique) -join ', '
            $wanted = ($want.Keys | ForEach-Object { "$_ label='$($want[$_].Label)' stopped=$($want[$_].Stopped)" }) -join '; '
            if ($bad) { Get-RpLoggerLines $app.Window | Set-Content -Encoding UTF8 "$XosOut\7-$os-logger.txt" }
            Write-RpResult "7 ${os}: Add brings all three to 100 % with the zip's labels and stops" (-not $bad) "$(if ($bad) { $bad -join '; ' } else { 'ok' }); zip: $wanted; save paths here: $paths; $($said -replace "`r?`n", ' / ')"
            Stop-Rp $app
        }
    }
}
