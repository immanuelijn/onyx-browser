@echo off
echo Onyx setup
echo.
set "ONYX_PAYLOAD=%~dp0app"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0install.ps1"
echo.
pause
