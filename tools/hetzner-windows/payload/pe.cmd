@echo off
rem Runs inside WinPE (boot.wim index 2) instead of the Setup GUI.
rem Loads the virtio drivers, gives the installer partition the letter Z:, runs Setup
rem unattended without its reboot, then stages the first-boot scripts and reboots.
wpeinit
for %%f in (X:\winlab\drivers\vioscsi\vioscsi.inf X:\winlab\drivers\viostor\viostor.inf X:\winlab\drivers\NetKVM\netkvm.inf) do drvload %%f
(echo select disk 0& echo select partition 2& echo assign letter=Z) > X:\winlab\dp.txt
diskpart /s X:\winlab\dp.txt
if not exist Z:\sources\install.wim (
  echo installer partition not found
  goto fail
)
echo started > Z:\winlab\pe-started.txt
X:\sources\setup.exe /unattend:Z:\winlab\autounattend.xml /noreboot
set RC=%errorlevel%
echo setup rc=%RC% > Z:\winlab\setup-rc.txt
xcopy /e /i /y /q X:\Windows\Panther Z:\winlab\logs\panther-x >nul 2>&1
xcopy /e /i /y /q X:\$WINDOWS.~BT\Sources\Panther Z:\winlab\logs\panther-bt >nul 2>&1
set W=
for %%d in (C D E F G H I J) do if exist %%d:\Windows\System32\winload.exe set W=%%d:
echo windows=%W% >> Z:\winlab\setup-rc.txt
if "%W%"=="" goto fail
xcopy /e /i /y /q %W%\$WINDOWS.~BT\Sources\Panther Z:\winlab\logs\panther-w >nul 2>&1
xcopy /e /i /y /q %W%\Windows\Panther Z:\winlab\logs\panther-win >nul 2>&1
mkdir %W%\Windows\Setup\Scripts
copy /y Z:\winlab\SetupComplete.cmd %W%\Windows\Setup\Scripts\
copy /y Z:\winlab\post.ps1 %W%\Windows\Setup\Scripts\
copy /y Z:\winlab\administrators_authorized_keys %W%\Windows\Setup\Scripts\
copy /y Z:\virtio\virtio-win-guest-tools.exe %W%\Windows\Setup\Scripts\
rem Windows boot code in the MBR, so GRUB (which lives on partition 2) is no longer needed.
Z:\boot\bootsect.exe /nt60 %W% /mbr /force >> Z:\winlab\setup-rc.txt
echo staged > Z:\winlab\pe-done.txt
wpeutil reboot
goto :eof
:fail
echo FAILED > Z:\winlab\FAILED.txt
cmd
