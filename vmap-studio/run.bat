@echo off
REM vMAP-Studio launcher for Windows.
REM
REM First run: creates a local virtual environment (.venv) and downloads the
REM required libraries (PySide6) into it. Later runs reuse them - libraries
REM are only refreshed when requirements.txt changes. Then the app starts.
REM
REM Usage: double-click run.bat, or from a terminal:  run.bat [app arguments...]
setlocal EnableDelayedExpansion
cd /d "%~dp0"
set "VENV=%CD%\.venv"
set "REQ=%CD%\requirements.txt"
set "STAMP=%VENV%\.requirements.sha"

echo == vMAP-Studio launcher ==

REM 1) Find Python >= 3.11 (py launcher first, then python on PATH).
set "PY="
py -3.11 -c "import sys" >nul 2>&1 && set "PY=py -3.11"
if not defined PY py -3 -c "import sys; exit(0 if sys.version_info >= (3, 11) else 1)" >nul 2>&1 && set "PY=py -3"
if not defined PY python -c "import sys; exit(0 if sys.version_info >= (3, 11) else 1)" >nul 2>&1 && set "PY=python"
if not defined PY (
  echo ERROR: Python 3.11 or newer was not found.
  echo Install it from https://www.python.org/downloads/
  echo and tick "Add python.exe to PATH" during setup.
  pause
  exit /b 1
)
for /f "delims=" %%v in ('%PY% --version 2^>^&1') do echo Python: %%v

REM 2) Create the virtual environment once; it is kept between runs.
if not exist "%VENV%\Scripts\python.exe" (
  echo Creating virtual environment in .venv ...
  %PY% -m venv "%VENV%"
  if errorlevel 1 (
    echo ERROR: could not create the virtual environment.
    pause
    exit /b 1
  )
)
set "VPY=%VENV%\Scripts\python.exe"

REM 3) Download / refresh the required libraries only when requirements change.
set "CUR_HASH="
for /f "skip=1 tokens=1" %%h in ('certutil -hashfile "%REQ%" SHA256 2^>nul') do if not defined CUR_HASH set "CUR_HASH=%%h"
set "OLD_HASH="
if exist "%STAMP%" set /p OLD_HASH=<"%STAMP%"
set "DO_INSTALL="
if not exist "%STAMP%" set "DO_INSTALL=1"
if /i not "%CUR_HASH%"=="%OLD_HASH%" set "DO_INSTALL=1"
if defined DO_INSTALL (
  echo Installing required libraries (PySide6) - first run can take a few minutes ...
  "%VPY%" -m pip install --disable-pip-version-check -r "%REQ%"
  if errorlevel 1 (
    echo ERROR: library installation failed. Check your internet connection and try again.
    pause
    exit /b 1
  )
  >"%STAMP%" echo %CUR_HASH%
) else (
  echo Libraries already up to date.
)

REM 4) Run the app (extra arguments are passed through).
echo Starting vMAP-Studio ...
"%VPY%" -m vmap %*
if errorlevel 1 (
  echo.
  echo vMAP-Studio exited with an error (code !ERRORLEVEL!).
  pause
)
endlocal
