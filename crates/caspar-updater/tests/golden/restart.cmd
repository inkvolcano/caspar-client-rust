@echo off
set /a TRIES=0
:wait
set /a TRIES+=1
if %TRIES% GTR 60 exit /b 1
tasklist /fi "PID eq 14952" 2>nul | find "14952" >nul
if errorlevel 1 goto :start
ping -n 2 127.0.0.1 >nul
goto :wait
:start
start "" "C:\Program Files\CasparCG Client\casparcg-client.exe"
