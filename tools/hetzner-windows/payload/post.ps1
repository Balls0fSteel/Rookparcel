# Runs once as SYSTEM from SetupComplete.cmd, before the first logon.
$ErrorActionPreference = 'Continue'
$dir = 'C:\Windows\Setup\Scripts'
Start-Transcript "$dir\post-transcript.txt"

# OpenSSH server with the key in administrators_authorized_keys, PowerShell as the shell.
if (-not (Get-Service sshd -ErrorAction SilentlyContinue)) {
    Get-WindowsCapability -Online -Name 'OpenSSH.Server*' | Add-WindowsCapability -Online
}
New-Item -ItemType Directory -Force C:\ProgramData\ssh | Out-Null
$k = 'C:\ProgramData\ssh\administrators_authorized_keys'
Copy-Item "$dir\administrators_authorized_keys" $k -Force
icacls $k /inheritance:r /grant 'Administrators:F' /grant 'SYSTEM:F'
New-Item -Force HKLM:\SOFTWARE\OpenSSH | Out-Null
New-ItemProperty HKLM:\SOFTWARE\OpenSSH -Name DefaultShell -PropertyType String -Force `
    -Value 'C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe' | Out-Null
# Server 2025 ships this rule for the Private profile only; Hetzner's network is Public.
if (Get-NetFirewallRule -Name 'OpenSSH-Server-In-TCP' -ErrorAction SilentlyContinue) {
    Set-NetFirewallRule -Name 'OpenSSH-Server-In-TCP' -Profile Any -Enabled True
} else {
    New-NetFirewallRule -Name 'OpenSSH-Server-In-TCP' -DisplayName 'OpenSSH Server (sshd)' -Profile Any `
        -Enabled True -Direction Inbound -Protocol TCP -Action Allow -LocalPort 22 | Out-Null
}
Set-Service sshd -StartupType Automatic
Start-Service sshd

# Remote Desktop and ping.
Set-ItemProperty 'HKLM:\System\CurrentControlSet\Control\Terminal Server' fDenyTSConnections 0
Enable-NetFirewallRule -DisplayGroup 'Remote Desktop'
Enable-NetFirewallRule -Name 'FPS-ICMP4-ERQ-In' -ErrorAction SilentlyContinue

# virtio guest tools (balloon, qemu-ga, GPU and the rest of the drivers).
Start-Process "$dir\virtio-win-guest-tools.exe" -ArgumentList '/install', '/quiet', '/norestart' -Wait
Remove-Item "$dir\virtio-win-guest-tools.exe" -Force

# Drop the installer partition and give its space to C:.
if (Get-Partition -DiskNumber 0 -PartitionNumber 2 -ErrorAction SilentlyContinue) {
    Remove-Partition -DiskNumber 0 -PartitionNumber 2 -Confirm:$false
    Resize-Partition -DriveLetter C -Size (Get-PartitionSupportedSize -DriveLetter C).SizeMax
}
# No "why did the computer shut down" dialog after an API reset.
New-Item -Force 'HKLM:\SOFTWARE\Policies\Microsoft\Windows NT\Reliability' | Out-Null
Set-ItemProperty 'HKLM:\SOFTWARE\Policies\Microsoft\Windows NT\Reliability' ShutdownReasonOn 0 -Type DWord
Get-ScheduledTask -TaskName ServerManager -ErrorAction SilentlyContinue | Disable-ScheduledTask | Out-Null

'done' | Set-Content "$dir\post-done.txt"
Stop-Transcript
