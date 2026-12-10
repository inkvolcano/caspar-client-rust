@echo off
setlocal
title CasparCG Client - put back the previous build
echo Putting back the previous CasparCG Client build.
echo.

set "INSTALL=C:\Program Files\CasparCG Client"
set "BACKUP=C:\Program Files\CasparCG Client\updates\previous"
set "SWAP=C:\Program Files\CasparCG Client\updates\replaced"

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
echo   C:\Program Files\CasparCG Client\updates\restore-previous.cmd
pause
exit /b 1

:closed
if not exist "%BACKUP%\casparcg-client.exe" goto :nobackup

echo Keeping the build being replaced...
if exist "%SWAP%" rmdir /s /q "%SWAP%"
robocopy "%INSTALL%" "%SWAP%" /E /XD "C:\Program Files\CasparCG Client\updates" /NFL /NDL /NP /NJH /NJS /R:1 /W:1 >nul
if errorlevel 8 goto :keepfailed
(echo 2.3.1 build 208)>"%SWAP%\update-backup-of.txt"

echo Putting the previous build back...
robocopy "%BACKUP%" "%INSTALL%" /E /XF update-backup-of.txt Database-at-update.s3db /NFL /NDL /NP /NJH /NJS /R:3 /W:2 >nul
if errorlevel 8 goto :copyfailed

rmdir /s /q "%BACKUP%"
move "%SWAP%" "%BACKUP%" >nul
if errorlevel 1 echo The replaced build could not be renamed and is in %SWAP%.

echo Done. Starting the previous build.
start "" "C:\Program Files\CasparCG Client\casparcg-client.exe"
exit /b 0

:nobackup
echo There is no previous build kept in %BACKUP%. Nothing has been changed.
pause
exit /b 1

:keepfailed
echo Could not keep a copy of the build being replaced, so nothing was changed.
pause
exit /b 1

:copyfailed
echo The copy failed. Putting the build that was running back...
robocopy "%SWAP%" "%INSTALL%" /E /XF update-backup-of.txt /NFL /NDL /NP /NJH /NJS /R:3 /W:2 >nul
if errorlevel 8 (
  echo That ALSO failed. The build that was running is in:
  echo   %SWAP%
) else (
  echo The build that was running is back. Nothing has changed.
)
pause
exit /b 1
