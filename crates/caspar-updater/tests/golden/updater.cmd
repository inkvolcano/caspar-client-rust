@echo off
setlocal
title CasparCG Client update
echo Updating the CasparCG Client.
echo.

set "INSTALL=C:\Program Files\CasparCG Client"
set "ZIP=C:\Program Files\CasparCG Client\updates\casparcg-client-v2.3.1-209-windows.zip"
set "WORK=C:\Program Files\CasparCG Client\updates\staged"
set "BACKUP=C:\Program Files\CasparCG Client\updates\previous"

echo Waiting for the client to close...
set /a TRIES=0
:waitloop
set /a TRIES+=1
if %TRIES% GTR 60 goto :stillrunning
tasklist /fi "IMAGENAME eq casparcg-client.exe" 2>nul | find /i "casparcg-client.exe" >nul
if errorlevel 1 goto :closed
ping -n 2 127.0.0.1 >nul
goto :waitloop

:stillrunning
echo The client is still running after a minute. Nothing has been changed.
echo Close it and run this file again:
echo   C:\Program Files\CasparCG Client\updates\apply-update.cmd
pause
exit /b 1

:closed
echo Unpacking...
if exist "%WORK%" rmdir /s /q "%WORK%"
powershell -NoProfile -ExecutionPolicy Bypass -Command "Expand-Archive -LiteralPath '%ZIP%' -DestinationPath '%WORK%' -Force"
if errorlevel 1 goto :unpackfailed

set "SOURCE=%WORK%"
for /d %%D in ("%WORK%\*") do set "SOURCE=%%~fD"
if not exist "%SOURCE%\casparcg-client.exe" goto :noexe

echo Backing up the current build...
if exist "%BACKUP%" rmdir /s /q "%BACKUP%"
robocopy "%INSTALL%" "%BACKUP%" /E /XD "C:\Program Files\CasparCG Client\updates" /NFL /NDL /NP /NJH /NJS /R:1 /W:1 >nul
if errorlevel 8 goto :backupfailed
(echo 2.3.1 build 208)>"%BACKUP%\update-backup-of.txt"
if exist "C:\Users\venue\.CasparCG\Client\Database.s3db" copy /y "C:\Users\venue\.CasparCG\Client\Database.s3db" "%BACKUP%\Database-at-update.s3db" >nul

echo Installing...
robocopy "%SOURCE%" "%INSTALL%" /E /NFL /NDL /NP /NJH /NJS /R:3 /W:2 >nul
if errorlevel 8 goto :copyfailed

echo Done. Starting the new build.
start "" "C:\Program Files\CasparCG Client\casparcg-client.exe"
exit /b 0

:unpackfailed
echo Could not unpack the download. Nothing has been changed.
pause
exit /b 1

:noexe
echo The package does not contain casparcg-client.exe. Nothing has been changed.
pause
exit /b 1

:backupfailed
echo Could not back up the current build, so nothing was replaced.
pause
exit /b 1

:copyfailed
echo The copy failed. Putting the previous build back...
robocopy "%BACKUP%" "%INSTALL%" /E /XF update-backup-of.txt Database-at-update.s3db /NFL /NDL /NP /NJH /NJS /R:3 /W:2 >nul
if errorlevel 8 (
  echo The restore ALSO failed. The previous build is in:
  echo   %BACKUP%
) else (
  echo The previous build is back. Nothing has changed.
)
pause
exit /b 1
