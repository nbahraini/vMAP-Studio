# vMAP-Studio

Mind mapping and professional diagramming (Visio-compatible) studio.
The application lives in the [`vmap-studio/`](vmap-studio/) folder.

## Install (auto-download)

**Windows** — in PowerShell:

```powershell
irm https://raw.githubusercontent.com/nbahraini/vMAP-Studio/main/install.ps1 | iex
```

or download this repo and double-click `install.bat`.

**Linux / macOS** — in a terminal:

```bash
curl -fsSL https://raw.githubusercontent.com/nbahraini/vMAP-Studio/main/install.sh | bash
```

The installer finds or installs Python 3.11+, downloads the latest
release, creates a private virtual environment with the Qt runtime
(PySide6-Essentials), and adds shortcuts:

- Windows: Desktop + Start Menu shortcuts; app in `%LOCALAPPDATA%\vMAP-Studio`
- Linux: a `vmap-studio` command + application-menu entry; app in `~/.local/share/vmap-studio`
- macOS: a `vmap-studio` command + a double-clickable `vMAP-Studio.command` on the Desktop

Re-running the installer updates to the latest version.
Uninstall: `bash install.sh --uninstall` (Linux/macOS) or
`.\install.ps1 -Uninstall` (Windows).

## Run from source

```bash
cd vmap-studio
bash run.sh        # Windows: run.bat
```
