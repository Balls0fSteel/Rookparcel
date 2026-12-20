# Driving Rookparcel's Windows GUI (UI Automation)

A small harness that drives the Win32 GUI as a user would, without a mouse: it finds windows
and controls by the names a user reads (or by control id), presses buttons, ticks boxes, picks
menu items and option buttons, types into edit boxes and file dialogs, reads texts, lists,
the clipboard and takes screenshots. It runs in Windows PowerShell 5.1 with nothing to
install: Windows' own UI Automation and the .NET Framework.

It was built for the D109 backup checks (`docs/work/backup.md`) and is meant to drive other
dialogs later.

| File | What it is |
|---|---|
| `RpUia.psm1` | The generic library: windows, controls, menus, message boxes, file dialogs, list views, clipboard, screenshots, PASS/FAIL lines. Nothing Rookparcel-specific. |
| `RpApp.ps1` | Rookparcel helpers: start and stop it (also the Store package), seed a test profile, the test set, the hosted Web UI on loopback for reading the list, Export Backup and the Import Backup wizard. |
| `checks.ps1` | Checks 1-7 of the backup hand checks. |
| `store.ps1` | Check 8: the Microsoft Store build (8a-8d). |
| `run.ps1` | Runs checks and prints `PASS`/`FAIL` lines and a summary; the exit code is the number of failures. |

## Running it

GUI work needs the **logged-on desktop session**: over plain SSH there is no desktop, every
window search finds nothing. Start PowerShell in that session, for example through a scheduled
task with an interactive principal (the owner's VM script has a `desktop` command that does
this, see the owner's machine notes), and run:

```
powershell -NoProfile -ExecutionPolicy Bypass -File C:\rp\tools\gui-drive\windows\run.ps1 -Checks 1,2,3,4,5,6,7
powershell -NoProfile -ExecutionPolicy Bypass -File C:\rp\tools\gui-drive\windows\run.ps1 -Checks 8a,8b,8c,8d
```

`-Fresh` makes the baseline profile again (after a new build). A run takes about 5 minutes for
1-7 and 3 for 8. From the Mac: copy the tree into the VM as a tarball (never through a git
remote), build there, then start the command above in the desktop session and read its output.

**What it changes on the Windows user:** the default profile `%APPDATA%\Rookparcel` is
replaced again and again (move a profile you want to keep out of the way first; check 8 moves
the regular one to `C:\xos\regular-aside`), `C:\xos\dl` is recreated from the test set, the
Store test package is installed and removed, and Explorer windows on a Rookparcel folder are
closed. The windows come to the front and keys are typed into file dialogs: use a VM.

### The test set

`C:\xos` (or `$env:RP_XOS`): `torrents\{single,folder,small}.torrent` (private, tracker on
`127.0.0.1:9`), `data\` with their complete data, `hashes.txt` (`name hash` lines), and
`zips\<os>.zip` from other systems for check 7. The harness writes to `dl\` (the download
folder), `out\` (zips, reports, screenshots of failures) and `baseline\`.

The test profile (`Write-RpSeed`) turns off DHT, LSD, UPnP and NAT-PMP, listens on
`127.0.0.1:38092`, saves to `C:\xos\dl`, skips the Setup Guide, What's New and the Add dialog,
and runs the Web UI on `127.0.0.1:38091` with a throwaway password; the regular build uses
38095/38096 while the Store copy has those ports (check 8). The checks read the list through
the Web UI (`/api/v2/torrents/info`) and the Logger tab through UI Automation.

### The Store package (check 8)

`packaging/msix/build.ps1 -Arch arm64` builds the Store GUI (`ROOKPARCEL_STORE=1`) and a
package signed with a new self-signed test certificate (`dist\msix\prototype\prototype.cer`;
the private key is deleted). Trust that certificate alone, from an elevated shell, before
check 8, and remove it afterwards:

```
$c = Import-Certificate -FilePath C:\rp\dist\msix\prototype\prototype.cer -CertStoreLocation Cert:\LocalMachine\TrustedPeople
...
Remove-Item "Cert:\LocalMachine\TrustedPeople\$($c.Thumbprint)"
```

Each build makes a new certificate: trust the new one (and uninstall a package signed by the
old one). `store.ps1` installs the package with `Add-AppxPackage` (no elevation), starts it
through the desktop activation API (`IApplicationActivationManager`, as `test.ps1` does) and
removes it at the end. There is no NSIS on the VM, so the "regular version" is the plain
`target\release\rookparcel.exe`.

## The library in short

```powershell
Import-Module .\RpUia.psm1
$w   = Wait-RpWindow -ProcessId $pid -Title 'Rookparcel*'
Invoke-RpMenu $w @('File', 'Export/Import', 'Export Backup...')
$dlg = Wait-RpWindow -ProcessId $pid -Title 'Export Backup'
Set-RpCheck (Find-RpControl -Parent $dlg -ControlType CheckBox -Name 'Include passwords and keys')
Get-RpAccessibility $dlg | Format-Table -Wrap # role, name, value and MissingName for keyboard controls
Show-RpTree $dlg 3        # names, types, automation ids: to find a control
Push-RpButton $dlg 'Save'
Complete-RpFileDialog -ProcessId $pid -Title 'Save Backup As' -Path C:\out\b.zip -Overwrite
$box = Wait-RpMessageBox -ProcessId $pid; $box.Text; Close-RpMessageBox $box 'OK'
```

Names are compared without the `&` of access keys, a tab and shortcut, or a trailing `...`;
`-Like` matches a part. A Win32 control's automation id is its control id (the Import
wizard's report is `1002`, the folder rows `2000 + 5 * row`). Waits throw after their
timeout with what they waited for; `Invoke-RpStep` in `checks.ps1` turns that into a FAIL line
with a screenshot.

## What was learned on the way

- **The .NET managed client sees nothing here.** `System.Windows.Automation` on Windows 11
  ARM64 shows every Win32 control as a nameless Pane and no menu bar: its client-side proxies
  do not load. Windows' native UI Automation (the COM API in `UIAutomationCore.dll`) sees them
  all, so `RpUia.psm1` makes an interop assembly from that DLL's type library once (as tlbimp
  would; cached in `%LOCALAPPDATA%\rp-gui-drive`) and wraps elements in a small C# class
  (`RpEl`) PowerShell can call: the UIA interfaces have no IDispatch.
- **Dialogs live inside their owner** in the UIA tree, and a dialog opened from a dialog
  inside that one (Save Backup As inside Export Backup): windows are searched in the
  descendants of each top-level window. Win32 popup menus (`#32768`) show inside the window
  that owns them too.
- **Buttons are pressed with a posted `BM_CLICK`**, which does not wait for the modal dialog it
  opens; other pattern calls (Invoke, Expand, Select) run on a worker thread for the same
  reason.
- **File dialogs go by what is typed.** Neither `WM_SETTEXT` nor UIA's Value pattern changes
  the name the Explorer-style dialog saves to (it saved the offered name instead): the path is
  typed into the focused file name box.
- **A multi-line edit is a Document** in UIA, not an Edit.
- **`check.guard` in `rookparcel.ini`** records the network settings the program last saw. A
  file changed outside it holds the transfers ("Transfers held: confirm the settings", D70):
  `Write-RpSeed` drops the guard, as a new file has none.
- The Store copy's AppData folder is private when it made the folder itself: unpackaged
  programs (this harness too) find it under `%LOCALAPPDATA%\Packages\<family>\LocalCache\Roaming\Rookparcel`.

## Keyboard and UI Automation

In an isolated Windows desktop session, from the repository root, run

```powershell
.\tools\gui-drive\windows\accessibility.ps1 -Exe .\target\debug\rookparcel.exe
```

This starts a private portable demo, walks the detail tabs, Preferences and major
dialogs, and reports empty names. It checks selection changes, General field
navigation, chart values, status text, scheduler edits, the Add Torrent filter
and Create progress names. Start with an unlocked test desktop. If another
process keeps focus, the driver stops before sending any more keys. It sends keys to the demo and
removes its temporary copy on exit. The count includes blank list cells. The
summary omits their IDs to keep the controls easy to find.

Run `Get-RpAccessibility $main` on each detail tab and on the active window of each
dialog or wizard page. Use a disposable demo profile. The dump skips password
values but may contain file names, URLs, paths and other private data.
For General, filter on `Class -eq 'RookparcelGeneralField'`. Check that Tab from
the tab strip enters the fields, arrows and Home/End reveal the focused field,
Ctrl+C copies its value, and Ctrl+Shift+C copies all fields. Change torrents
and compare the dump again. For Scheduler, enable the schedule, Tab into the
grid and compare the reported day, hour and mode before and after arrows and Space.
