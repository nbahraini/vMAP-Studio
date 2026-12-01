# vMAP-Studio installer / updater / uninstaller for Windows (PowerShell).
#
#   irm https://raw.githubusercontent.com/nbahraini/vMAP-Studio/main/install.ps1 | iex
#
# Re-run it any time to update to the latest version.
# Uninstall:  .\install.ps1 -Uninstall
#
# What it does:
#   1. Finds (or installs, via winget) Python >= 3.11.
#   2. Downloads the latest vMAP-Studio from GitHub into
#      %LOCALAPPDATA%\vMAP-Studio (override with the VMAP_HOME env var).
#   3. Creates a private virtual environment and installs PySide6.
#   4. Adds Desktop and Start Menu shortcuts.
param([switch]$Uninstall)

$ErrorActionPreference = 'Stop'
$RepoSlug = 'nbahraini/vMAP-Studio'
$Branch = 'main'
$InstallDir = if ($env:VMAP_HOME) { $env:VMAP_HOME } else { Join-Path $env:LOCALAPPDATA 'vMAP-Studio' }
$AppDir = Join-Path $InstallDir 'app'
$VenvDir = Join-Path $InstallDir '.venv'

function Say($msg) { Write-Host "==> $msg" -ForegroundColor Blue }

if ($Uninstall) {
    Say "Removing vMAP-Studio from $InstallDir"
    $desktopLink = Join-Path ([Environment]::GetFolderPath('Desktop')) 'vMAP-Studio.lnk'
    $startLink = Join-Path ([Environment]::GetFolderPath('StartMenu')) 'Programs\vMAP-Studio.lnk'
    Remove-Item $desktopLink, $startLink -ErrorAction SilentlyContinue
    Remove-Item $InstallDir -Recurse -Force -ErrorAction SilentlyContinue
    Say 'Uninstalled. (Python itself was left alone.)'
    return
}

# ------------------------------------------------------------ 1. Python
function Find-Python {
    foreach ($cmd in @('python', 'py')) {
        $found = Get-Command $cmd -ErrorAction SilentlyContinue
        if ($found) {
            try {
                $ok = & $found.Source -c "import sys; raise SystemExit(0 if sys.version_info >= (3, 11) else 1)" 2>$null
                if ($LASTEXITCODE -eq 0) { return $found.Source }
            } catch { }
        }
    }
    return $null
}

$Python = Find-Python
if (-not $Python) {
    if (Get-Command winget -ErrorAction SilentlyContinue) {
        Say 'Installing Python 3.12 via winget...'
        winget install -e --id Python.Python.3.12 --accept-source-agreements --accept-package-agreements | Out-Host
        # Refresh PATH from the registry so the new python is visible.
        $env:Path = [System.Environment]::GetEnvironmentVariable('Path', 'Machine') + ';' +
                    [System.Environment]::GetEnvironmentVariable('Path', 'User')
        $Python = Find-Python
    }
}
if (-not $Python) {
    throw 'Python 3.11+ not found. Install it from https://www.python.org/downloads/windows/ and re-run this installer.'
}
Say "Using Python: $Python"

# ------------------------------------------------------------ 2. Download
Say "Downloading vMAP-Studio ($Branch)..."
$Tmp = Join-Path ([System.IO.Path]::GetTempPath()) ('vmap-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $Tmp | Out-Null
try {
    $zip = Join-Path $Tmp 'src.zip'
    Invoke-WebRequest -Uri "https://codeload.github.com/$RepoSlug/zip/refs/heads/$Branch" -OutFile $zip
    Expand-Archive -Path $zip -DestinationPath $Tmp -Force
    $src = Get-ChildItem $Tmp -Directory | ForEach-Object { Join-Path $_.FullName 'vmap-studio' } |
           Where-Object { Test-Path $_ } | Select-Object -First 1
    if (-not $src) { throw 'Downloaded archive did not contain the vmap-studio folder.' }
    if (Test-Path $AppDir) { Remove-Item $AppDir -Recurse -Force }
    New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
    Copy-Item $src $AppDir -Recurse
} finally {
    Remove-Item $Tmp -Recurse -Force -ErrorAction SilentlyContinue
}
Say "Installed app files to $AppDir"

# ------------------------------------------------------------ 3. Virtualenv + deps
if (-not (Test-Path (Join-Path $VenvDir 'Scripts\python.exe'))) {
    Say 'Creating virtual environment...'
    & $Python -m venv $VenvDir
}
Say 'Installing dependencies (PySide6 - the first run downloads ~500 MB)...'
$VenvPython = Join-Path $VenvDir 'Scripts\python.exe'
& $VenvPython -m pip install --upgrade pip -q
& $VenvPython -m pip install -q --retries 10 --resume-retries 10 --timeout 60 `
    -r (Join-Path $AppDir 'requirements.txt')

# ------------------------------------------------------------ 4. Shortcuts
$PythonW = Join-Path $VenvDir 'Scripts\pythonw.exe'
$shell = New-Object -ComObject WScript.Shell
foreach ($folder in @([Environment]::GetFolderPath('Desktop'),
                      (Join-Path ([Environment]::GetFolderPath('StartMenu')) 'Programs'))) {
    $link = $shell.CreateShortcut((Join-Path $folder 'vMAP-Studio.lnk'))
    $link.TargetPath = $PythonW
    $link.Arguments = '-m vmap'
    $link.WorkingDirectory = $AppDir
    $link.Description = 'vMAP-Studio - mind mapping and diagramming'
    $link.Save()
}
$cli = Join-Path $InstallDir 'vmap-studio.bat'
"@echo off`r`ncd /d `"$AppDir`"`r`n`"$VenvPython`" -m vmap %*" | Set-Content $cli -Encoding ASCII

Say 'Done! Launch vMAP-Studio from the Desktop or Start Menu shortcut.'
Say "Update later by re-running this installer; uninstall with: .\install.ps1 -Uninstall"
