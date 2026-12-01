@echo off
rem vMAP-Studio installer for Windows (double-click friendly wrapper).
rem Runs install.ps1 from this folder, or downloads it if missing.
setlocal
if exist "%~dp0install.ps1" (
    powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0install.ps1" %*
) else (
    powershell -NoProfile -ExecutionPolicy Bypass -Command "irm https://raw.githubusercontent.com/nbahraini/vMAP-Studio/main/install.ps1 | iex"
)
pause
