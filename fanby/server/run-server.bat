@echo off
cd /d %~dp0
set ADV=10.0.2.2
set PORT=9100
if not "%~1"=="" set ADV=%~1
if not "%~2"=="" set PORT=%~2
echo stardust-mock: advertise=%ADV%:%PORT%
echo Close this window to stop the server.
target\release\stardust-mock.exe --advertise-host %ADV% --game-port %PORT%
pause
