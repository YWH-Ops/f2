@echo off
rem Start stardust-mock outside the agent session so it survives context/session reaping.
rem Double-click this file (or run from cmd) whenever the game cannot connect.
cd /d "%~dp0"
taskkill /IM stardust-mock.exe /F >nul 2>&1
echo Starting stardust-mock on 0.0.0.0:9100 (advertise 10.0.2.2) ...
start "stardust-mock" /MIN "%~dp0target\release\stardust-mock.exe" --advertise-host 10.0.2.2 --game-port 9100
timeout /t 2 >nul
netstat -ano | findstr ":9100" | findstr LISTENING
echo Done. Close this window - the server keeps running in its own window (minimized).
