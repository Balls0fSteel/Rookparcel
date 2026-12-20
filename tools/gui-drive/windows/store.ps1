# Check 8: the Microsoft Store build (MSIX) on the same Windows user as the regular build
# (docs/work/msix.md, "A Store-only install from scratch"; docs/work/backup.md). Dot-sourced by
# run.ps1 after checks.ps1. Needs the signed test package from packaging/msix/build.ps1 and its
# certificate trusted (README.md). The regular build's own profile is moved to
# $Xos\regular-aside first, so the Store copy starts with no regular data.
$Msix = if ($env:RP_MSIX) { $env:RP_MSIX } else { @(Get-ChildItem 'C:\rp\dist\msix\prototype\rookparcel-*-arm64.msix' -ErrorAction SilentlyContinue | Sort-Object Name)[-1].FullName }
$RegularPort = 38095      # the regular build's Web UI while the Store copy has $WebPort
$RegularListen = 38096

function Install-RpStore {
    if (Get-RpStorePackage) { Remove-AppxPackage (Get-RpStorePackage).PackageFullName }
    Add-AppxPackage -Path $Msix
    $p = Get-RpStorePackage
    if (-not $p) { throw "Installing $Msix failed" }
    $p
}

function Uninstall-RpStore {
    $p = Get-RpStorePackage
    if ($p) { Remove-AppxPackage $p.PackageFullName }
}

function Get-RpExplorerFolders {
    <# The folders open in Explorer windows now: Path and the window's COM object (for Quit). #>
    foreach ($w in @((New-Object -ComObject Shell.Application).Windows())) {
        try { [pscustomobject]@{ Path = $w.Document.Folder.Self.Path; Window = $w } } catch { }
    }
}

function Clear-RpRegularProfile {
    <# No regular data: the default profile goes to $Xos\regular-aside (replacing an older one). #>
    Stop-RpAll
    if (Test-Path "$Xos\regular-aside") { Remove-Item -Recurse -Force "$Xos\regular-aside" }
    if (Test-Path $AppData) { Move-Item $AppData "$Xos\regular-aside" }
}

function Wait-RpWizardOpened($App, $Wizard) {
    <# After Next on a source that reads at once: 'opened', 'refused', or 'box: <text>'. #>
    Wait-RpUntil -TimeoutSec 30 -What 'the next wizard page' -Condition {
        if (Find-RpControl -Parent $Wizard -Name 'Made by Rookparcel' -Like -ControlType Text -TimeoutSec 0) { return 'opened' }
        $next = Find-RpControl -Parent $Wizard -Name 'Next >' -ControlType Button -TimeoutSec 0
        if ((Find-RpControl -Parent $Wizard -Name 'Copy Report' -ControlType Button -TimeoutSec 0) -and $next -and -not $next.IsEnabled) { return 'refused' }
        $m = Get-RpMessageBoxes $App.Process.Id | Select-Object -First 1
        if ($m) { $t = $m.Text; Close-RpMessageBox $m 'OK'; return "box: $t" }
        $null
    }
}

function Get-RpDataHashes {
    @(Get-ChildItem -Recurse -File $XosDl | Sort-Object FullName | ForEach-Object { '{0} {1}' -f $_.FullName.Substring($XosDl.Length), (Get-FileHash $_.FullName).Hash }) -join "`n"
}

function Get-RpPristineHashes {
    @(Get-ChildItem -Recurse -File $XosData | Sort-Object FullName | ForEach-Object { '{0} {1}' -f $_.FullName.Substring($XosData.Length), (Get-FileHash $_.FullName).Hash }) -join "`n"
}

# ---- 8a. A Store-only install

function Test-RpCheck8a {
    Invoke-RpStep '8a store only' {
        Clear-RpRegularProfile
        Reset-RpData
        $pkg = Install-RpStore
        $folder = Get-RpStoreFolder
        Write-RpResult '8a store: installed' $true "$($pkg.PackageFullName) from $Msix; private folder before the first start: $(Test-Path $folder)"
        $app = Start-Rp -Store -NoWindow
        $app.Window = Complete-RpFirstRun $app.Process
        Stop-Rp $app
        $seen = Test-Path $AppData
        $real = Test-Path "$folder\rookparcel.ini"
        Write-RpResult '8a store: its files are in the private folder, %APPDATA%\Rookparcel does not exist outside' ($real -and -not $seen) "$folder\rookparcel.ini: $real; $AppData seen by an unpackaged program: $seen; files: $((Get-ChildItem -Recurse -File $folder | ForEach-Object { $_.FullName.Substring($folder.Length) }) -join ', ')"
        # set up as a test profile (the Web UI on loopback), then the torrents opened as a user does
        Write-RpSeed -Dir $folder
        $app = Start-Rp -Store
        $web = Connect-RpWeb
        $rows = Add-RpTestTorrents -App $app -Web $web -Store
        $bad = Test-RpTestState $rows
        Write-RpResult '8a store: the three test torrents added, checked, labelled, one stopped' (-not $bad) $(if ($bad) { $bad } else { 'ok' })
        $ident = [RpActivation]::Package($app.Process.Handle)
        Get-RpExplorerFolders | Where-Object { $_.Path -like '*Rookparcel*' } | ForEach-Object { $_.Window.Quit() }
        Invoke-RpMenu $app.Window @('File', 'Profiles', 'Open Profile Folder')
        $opened = Wait-RpUntil -TimeoutSec 20 -What 'an Explorer window on the profile folder' -Condition { Get-RpExplorerFolders | Where-Object { $_.Path -like '*Rookparcel*' } | Select-Object -First 1 }
        $ok = $opened.Path -eq $folder
        Write-RpResult '8a store: Open Profile Folder opens the real folder' $ok "Explorer shows '$($opened.Path)'; process package: $ident"
        $opened.Window.Quit()
        Stop-Rp $app
    }
}

# ---- 8b. The regular build imports straight from the Store copy

function Test-RpCheck8b {
    Invoke-RpStep '8b regular from store' {
        if (-not (Get-RpStorePackage) -or -not (Test-Path "$(Get-RpStoreFolder)\state")) { throw 'run 8a first (the Store copy with its torrents)' }
        New-RpEmptyProfile -Port $RegularPort -Listen $RegularListen
        $store = Start-Rp -Store
        $app = Start-Rp
        $web = Connect-RpWeb -Port $RegularPort
        $wiz = Open-RpImport $app
        $page = Get-RpWizardPage $wiz
        $text = 'The Microsoft Store version of Rookparcel on this computer'
        $offered = [bool](Find-RpControl -Parent $wiz -ControlType RadioButton -Name $text -TimeoutSec 3)
        Write-RpResult '8b store copy: offered on the source page' $offered (($page -split "`n" | Where-Object { $_ -match 'version|backup|computer' }) -join ' / ')
        Select-RpWizardOption $wiz $text
        Push-RpButton $wiz 'Next >'
        $r = Wait-RpWizardOpened $app $wiz
        Write-RpResult '8b store copy: refused while the Store app runs' ($r -like 'box:*running*') $r
        Stop-Rp $store
        Select-RpWizardOption $wiz $text
        Push-RpButton $wiz 'Next >'
        $r = Wait-RpWizardOpened $app $wiz
        $about = Get-RpWizardPage $wiz
        Write-RpResult '8b store copy: read once the Store app is closed' ($r -eq 'opened' -and $about -like '*Microsoft Store version*') (($about -split "`n" | Select-Object -First 3) -join ' / ')
        $log = Complete-RpImport -App $app -Wizard $wiz -How Add
        $done = Wait-RpMessageBox -ProcessId $app.Process.Id -TimeoutSec 30
        $said = $done.Text; Close-RpMessageBox $done 'OK'
        $rows = Wait-RpSettled $web $Hashes.Values 120
        $bad = Test-RpTestState $rows
        Write-RpResult '8b store copy: Add brings its torrents over' (-not $bad) "$(if ($bad) { $bad } else { 'all three, label and stop' }); $($said -replace "`r?`n", ' / ')"
        Stop-Rp $app
    }
}

# ---- 8c. Store -> zip -> uninstall -> regular build -> import

function Test-RpCheck8c {
    Invoke-RpStep '8c store zip to regular' {
        if (-not (Get-RpStorePackage)) { throw 'run 8a first' }
        $folder = Get-RpStoreFolder
        $zip = "$XosOut\store.zip"
        $store = Start-Rp -Store
        $msg = Export-RpBackup -App $store -Path $zip -Secrets
        Stop-Rp $store
        $z = Read-RpZip $zip
        $man = Test-RpZipLayout '8c store export: zip layout' $z '1'
        Write-RpResult '8c store export: the manifest says store=1' ($man.store -eq '1') "$msg"
        $before = Get-RpDataHashes
        Uninstall-RpStore
        Start-Sleep 2
        Write-RpResult '8c uninstall: the private folder is gone' (-not (Test-Path $folder) -and -not (Get-RpStorePackage)) "$folder exists: $(Test-Path $folder)"
        New-RpEmptyProfile -Port $RegularPort -Listen $RegularListen
        $app = Start-Rp
        $wiz = Open-RpImport $app
        $r = Open-RpImportZip -App $app -Wizard $wiz -Zip $zip
        if ($r -ne 'opened') { throw "the backup did not open: $r" }
        $old = $app.Process.Id
        $log = Complete-RpImport -App $app -Wizard $wiz -How Replace
        $app.Process.WaitForExit(60000) | Out-Null
        $new = Wait-RpProcess -Like '*--after-restore*' -Not @($old) -TimeoutSec 60
        # the Store copy's settings now: its Web UI port and login (the zip has the keys)
        $web = Connect-RpWeb -Port $WebPort
        $rows = Wait-RpSettled $web $Hashes.Values 120
        $bad = Test-RpTestState $rows
        $after = Get-RpDataHashes
        $sha = $before -eq $after -and $after -eq (Get-RpPristineHashes)
        Write-RpResult '8c regular build (plain exe): Replace with the Store zip brings every torrent back at 100 %' (-not $bad) $(if ($bad) { $bad } else { 'all three, label and stop' })
        Write-RpResult '8c data files: SHA-256 unchanged' $sha "same before and after: $($before -eq $after); same as the test set: $($after -eq (Get-RpPristineHashes))"
        Stop-Rp $new
    }
}

# ---- 8d. A regular export into the Store build

function Test-RpCheck8d {
    Invoke-RpStep '8d regular zip to store' {
        $zip = "$XosOut\regular.zip"
        if (-not (Test-Path "$AppData\state")) { Restore-RpBaseline; Write-RpSeed -Dir $AppData -Port $RegularPort -Listen $RegularListen }
        $app = Start-Rp
        Export-RpBackup -App $app -Path $zip -Secrets | Out-Null
        Stop-Rp $app
        # a Store copy that finds %APPDATA%\Rookparcel uses it (setup first, D46): this one starts
        # with no regular data, so it makes its own private folder
        Clear-RpRegularProfile
        Install-RpStore | Out-Null
        $store = Start-Rp -Store -NoWindow
        $store.Window = Complete-RpFirstRun $store.Process
        $wiz = Open-RpImport $store
        $text = 'The regular Windows version (installed with setup, or from the zip)'
        $sources = @(Find-RpControl -Parent $wiz -ControlType RadioButton -All -TimeoutSec 5 | ForEach-Object { ConvertTo-RpPlain $_.Name })
        Write-RpResult '8d store build: the source page offers the regular version' ($sources -contains $text) ($sources -join ' | ')
        Select-RpWizardOption $wiz $text
        Push-RpButton $wiz 'Next >'
        $choose = Find-RpControl -Parent $wiz -ControlType Button -Name 'Choose the Backup' -TimeoutSec 10
        $page = Get-RpWizardPage $wiz
        $guide = $page -like '*keeps its files apart from the regular version*' -and $page -like '*Export Backup*'
        Write-RpResult '8d store build: its page shows the guide text and Choose the Backup' ($guide -and $choose) (($page -split "`n" | Where-Object { $_ -and $_ -notin '< Back', 'Next >', 'Cancel', 'Import' }) -join ' / ')
        Save-RpScreenshot $wiz "$XosOut\8d-guide.png"
        $r = Open-RpImportZip -App $store -Wizard $wiz -Zip $zip -ViaChoose
        if ($r -ne 'opened') { throw "the backup did not open: $r" }
        Complete-RpImport -App $store -Wizard $wiz -How Add | Out-Null
        $done = Wait-RpMessageBox -ProcessId $store.Process.Id -TimeoutSec 30
        $said = $done.Text; Close-RpMessageBox $done 'OK'
        $rows = Wait-RpUntil -TimeoutSec 120 -PollMs 1000 -What 'three settled rows' -Condition {
            $l = Find-RpControl -Parent $store.Window -AutomationId '12' -ClassName SysListView32 -TimeoutSec 0
            if (-not $l) { return $null }
            $rr = @(Get-RpListRows $l -Headers)
            if ($rr.Count -eq 3 -and -not ($rr | Where-Object { $_.Status -like 'Checking*' -or $_.Status -like 'Queued*' })) { , $rr } else { $null }
        }
        $label = ($rows | Where-Object Name -eq 'xos-folder').Label
        $small = ($rows | Where-Object Name -eq 'xos-small.txt').Status
        $running = @($rows | Where-Object { $_.Name -ne 'xos-small.txt' -and $_.Status -ne 'Seeding' })
        Write-RpResult '8d store build: Add brings the regular copy''s torrents in' ($said -like 'Torrents added from the backup: 3.*' -and $label -eq 'xos-label' -and $small -eq 'Finished' -and -not $running) ((($rows | ForEach-Object { "$($_.Name)=$($_.Status)/$($_.Label)" }) -join ', ') + "; $($said -replace "`r?`n", ' / ')")
        Stop-Rp $store
        Uninstall-RpStore
    }
}
