@echo off
powershell.exe -NoProfile -ExecutionPolicy Bypass -File %WINDIR%\Setup\Scripts\post.ps1 > %WINDIR%\Setup\Scripts\post.log 2>&1
