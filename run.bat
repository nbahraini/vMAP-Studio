@echo off
REM vMAP-Studio launcher (repository root) for Windows.
REM Delegates to vmap-studio\run.bat, which creates a kept .venv, installs
REM the required libraries (PySide6) when needed, and starts the app.
REM Usage: double-click run.bat, or from a terminal:  run.bat [app arguments...]
cd /d "%~dp0"
call "%~dp0vmap-studio\run.bat" %*
exit /b %ERRORLEVEL%
