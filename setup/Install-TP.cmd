@echo off
echo TP (True Privacy) setup
echo.
set "TP_PAYLOAD=%~dp0app"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0install.ps1"
echo.
pause
