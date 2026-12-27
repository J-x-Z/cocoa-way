@echo off
setlocal EnableExtensions
title Cocoa-Way / Windows ARM64
if /i not "%SystemDrive%"=="X:" exit /b 1
if not exist X:\Windows\System32\wpeutil.exe exit /b 1
if not exist "%~dp0sources\install.swm" exit /b 1
if not exist "%~dp0sources\install2.swm" exit /b 1
if exist W:\ exit /b 1
if exist S:\ exit /b 1
echo CW: prepare blank NVMe namespace
diskpart /s "%~dp0cwdisk.txt" || goto error
if not exist W:\ goto error
if not exist S:\ goto error
if exist W:\Windows goto error
echo CW: applying Windows ARM64
mkdir W:\Scratch || goto error
dism /English /Apply-Image /ImageFile:"%~dp0sources\install.swm" /SWMFile:"%~dp0sources\install*.swm" /Index:1 /ApplyDir:W:\ /ScratchDir:W:\Scratch /LogPath:W:\Scratch\cw-dism.log || goto error
if not exist W:\Windows\System32\ntoskrnl.exe goto error
echo CW: installing UEFI boot manager
bcdboot W:\Windows /s S: /f UEFI || goto error
if not exist S:\EFI\Microsoft\Boot\bootmgfw.efi goto error
if not exist S:\EFI\Microsoft\Boot\BCD goto error
if not exist S:\EFI\Boot\bootaa64.efi goto error
echo CW: boot files verified
echo cw-pe-apply-v1>S:\CWREADY.TXT
wpeutil shutdown
exit /b 0
:error
echo CW: deployment stopped, error %errorlevel%
exit /b 1
