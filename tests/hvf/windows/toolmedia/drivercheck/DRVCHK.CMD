@echo off
setlocal EnableExtensions DisableDelayedExpansion
set "ERRORLEVEL="
set "VOL=%~d0"
if not "%VOL:~1%"==":" exit /b 2
if not "%~dp0"=="%VOL%\" exit /b 2
if /i "%VOL%"=="%SystemDrive%" exit /b 2
if /i not "%PROCESSOR_ARCHITECTURE%"=="ARM64" exit /b 2
if not exist "%~dp0BIN\ARM64.EXE" exit /b 2
if not exist "%~dp0DRV06\VERIFY.EXE" exit /b 2
pushd "%~dp0" || exit /b 2
set "PATH=%SystemRoot%\System32"
if exist DRVLOG goto failed
md DRVLOG || goto failed
set "RC=0"
>DRVLOG\STATE.LOG echo arch=ARM64
ver >DRVLOG\ENV.TXT
"%SystemRoot%\System32\chcp.com" >>DRVLOG\ENV.TXT 2>&1
if errorlevel 1 set "RC=2"
for %%V in (EditionID DisplayVersion CurrentBuildNumber UBR) do (
    "%SystemRoot%\System32\reg.exe" query "HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion" /v %%V >>DRVLOG\ENV.TXT 2>&1
    if errorlevel 1 set "RC=2"
)
"%SystemRoot%\System32\reg.exe" query "HKLM\SYSTEM\CurrentControlSet\Control\SecureBoot\State" /v UEFISecureBootEnabled >>DRVLOG\ENV.TXT 2>&1
if errorlevel 1 set "RC=2"
>>DRVLOG\STATE.LOG echo environment=%RC%
"%SystemRoot%\System32\pnputil.exe" /enum-devices /connected /class Display /deviceids /drivers >DRVLOG\DISP.TXT 2>&1
set "DISP=%ERRORLEVEL%"
>>DRVLOG\STATE.LOG echo display=%DISP%
if not "%DISP%"=="0" set "RC=2"
"%SystemRoot%\System32\pnputil.exe" /enum-devices /connected /bus PCI /deviceids /drivers >DRVLOG\PCI.TXT 2>&1
set "PCI=%ERRORLEVEL%"
>>DRVLOG\STATE.LOG echo pci=%PCI%
if not "%PCI%"=="0" set "RC=2"
"%~dp0DRV06\VERIFY.EXE" "%~dp0DRV06\GPU" >DRVLOG\GPU.JSN 2>DRVLOG\GPU.ERR
set "GPU=%ERRORLEVEL%"
>>DRVLOG\STATE.LOG echo gpu=%GPU%
if not "%GPU%"=="0" set "RC=2"
"%~dp0DRV06\VERIFY.EXE" "%~dp0DRV06\DOD" >DRVLOG\DOD.JSN 2>DRVLOG\DOD.ERR
set "DOD=%ERRORLEVEL%"
>>DRVLOG\STATE.LOG echo dod=%DOD%
if not "%DOD%"=="1" set "RC=2"
for %%F in (DRVLOG\GPU.JSN DRVLOG\DOD.JSN DRVLOG\DISP.TXT DRVLOG\PCI.TXT) do (
    if "%%~zF"=="" set "RC=2"
    if "%%~zF"=="0" set "RC=2"
)
for %%F in (DRVLOG\GPU.ERR DRVLOG\DOD.ERR) do if not "%%~zF"=="0" set "RC=2"
>>DRVLOG\STATE.LOG echo done
echo Evidence only: "%~dp0DRVLOG". No install, load, kernel policy or 3D test.
echo GPU exit=%GPU% DOD exit=%DOD%. Review both JSON reports and PCI IDs.
popd
exit /b %RC%
:failed
echo Cannot create a new DRVLOG. Use a fresh writable test disk.
popd
exit /b 2
