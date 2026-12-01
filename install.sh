#!/usr/bin/env bash
# vMAP-Studio installer / updater / uninstaller for Linux and macOS.
#
#   curl -fsSL https://raw.githubusercontent.com/nbahraini/vMAP-Studio/main/install.sh | bash
#
# Re-run it any time to update to the latest version.
# Uninstall:  bash install.sh --uninstall
#
# What it does:
#   1. Finds (or installs) Python >= 3.11.
#   2. Downloads the latest vMAP-Studio from GitHub into
#      ~/.local/share/vmap-studio (override with VMAP_HOME).
#   3. Creates a private virtual environment and installs PySide6.
#   4. Adds a `vmap-studio` command, a Linux desktop entry, and on macOS
#      a double-clickable vMAP-Studio.command on the Desktop.
set -euo pipefail

REPO_SLUG="nbahraini/vMAP-Studio"
BRANCH="main"
INSTALL_DIR="${VMAP_HOME:-$HOME/.local/share/vmap-studio}"
APP_DIR="$INSTALL_DIR/app"
VENV_DIR="$INSTALL_DIR/.venv"
BIN_DIR="$HOME/.local/bin"
OS="$(uname -s)"

say()  { printf '\033[1;34m==>\033[0m %s\n' "$*"; }
warn() { printf '\033[1;33m!!\033[0m %s\n' "$*" >&2; }
die()  { printf '\033[1;31mERROR:\033[0m %s\n' "$*" >&2; exit 1; }

if [ "${1:-}" = "--uninstall" ]; then
    say "Removing vMAP-Studio from $INSTALL_DIR"
    rm -rf "$INSTALL_DIR"
    rm -f "$BIN_DIR/vmap-studio"
    rm -f "$HOME/.local/share/applications/vmap-studio.desktop"
    rm -f "$HOME/Desktop/vMAP-Studio.command"
    say "Uninstalled. (Python itself was left alone.)"
    exit 0
fi

# ------------------------------------------------------------ 1. Python
python_ok() {
    command -v "$1" >/dev/null 2>&1 || return 1
    "$1" -c 'import sys; raise SystemExit(0 if sys.version_info >= (3, 11) else 1)' 2>/dev/null
}

find_python() {
    for candidate in python3.13 python3.12 python3.11 python3 python; do
        if python_ok "$candidate"; then
            command -v "$candidate"
            return 0
        fi
    done
    return 1
}

install_python() {
    if [ "$OS" = "Darwin" ]; then
        if command -v brew >/dev/null 2>&1; then
            say "Installing Python via Homebrew…"
            brew install python@3.12
        else
            die "Python 3.11+ not found. Install it from https://www.python.org/downloads/macos/ (or install Homebrew from https://brew.sh) and re-run this installer."
        fi
    elif [ -f /etc/debian_version ]; then
        say "Installing Python via apt (sudo)…"
        sudo apt-get update -qq
        sudo apt-get install -y python3 python3-venv python3-pip curl
    elif command -v dnf >/dev/null 2>&1; then
        say "Installing Python via dnf (sudo)…"
        sudo dnf install -y python3 curl
    elif command -v pacman >/dev/null 2>&1; then
        say "Installing Python via pacman (sudo)…"
        sudo pacman -Sy --noconfirm python curl
    else
        die "Python 3.11+ not found and no supported package manager detected. Install Python from https://www.python.org/downloads/ and re-run."
    fi
}

PYTHON_BIN="$(find_python || true)"
if [ -z "$PYTHON_BIN" ]; then
    install_python
    PYTHON_BIN="$(find_python || true)"
fi
[ -n "$PYTHON_BIN" ] || die "Python 3.11+ is still not available."
say "Using Python: $PYTHON_BIN ($($PYTHON_BIN --version 2>&1))"

# ------------------------------------------------------------ 2. Download
say "Downloading vMAP-Studio ($BRANCH)…"
TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT
mkdir -p "$INSTALL_DIR"
if command -v curl >/dev/null 2>&1; then
    curl -fsSL "https://codeload.github.com/$REPO_SLUG/tar.gz/refs/heads/$BRANCH" -o "$TMP_DIR/src.tar.gz"
elif command -v wget >/dev/null 2>&1; then
    wget -q "https://codeload.github.com/$REPO_SLUG/tar.gz/refs/heads/$BRANCH" -O "$TMP_DIR/src.tar.gz"
else
    die "Neither curl nor wget found — install one and re-run."
fi
tar -xzf "$TMP_DIR/src.tar.gz" -C "$TMP_DIR"
SRC_DIR="$(find "$TMP_DIR" -maxdepth 2 -type d -name vmap-studio | head -1)"
[ -n "$SRC_DIR" ] || die "Downloaded archive did not contain the vmap-studio folder."
rm -rf "$APP_DIR.new"
cp -R "$SRC_DIR" "$APP_DIR.new"
rm -rf "$APP_DIR"
mv "$APP_DIR.new" "$APP_DIR"
say "Installed app files to $APP_DIR"

# ------------------------------------------------------------ 3. Virtualenv + deps
if [ ! -x "$VENV_DIR/bin/python" ]; then
    say "Creating virtual environment…"
    if ! "$PYTHON_BIN" -m venv "$VENV_DIR" 2>/dev/null; then
        if [ -f /etc/debian_version ]; then
            warn "venv creation failed — installing python3-venv (sudo)…"
            sudo apt-get install -y python3-venv || true
            "$PYTHON_BIN" -m venv "$VENV_DIR" || die "Could not create a virtual environment."
        else
            die "Could not create a virtual environment (python3 -m venv failed)."
        fi
    fi
fi
say "Installing dependencies (PySide6-Essentials)…"
"$VENV_DIR/bin/python" -m pip install --upgrade pip -q
"$VENV_DIR/bin/python" -m pip install -q --retries 10 --resume-retries 10 --timeout 60 \
    -r "$APP_DIR/requirements.txt"

# Minimal Linux systems may lack the Qt runtime libraries (desktops have
# them already). Verify Qt can load; if not, install them on Debian-likes.
if [ "$OS" = "Linux" ] && ! "$VENV_DIR/bin/python" -c "from PySide6.QtWidgets import QApplication" 2>/dev/null; then
    if [ -f /etc/debian_version ]; then
        warn "Qt runtime libraries are missing — installing them (sudo)…"
        sudo apt-get install -y libegl1 libgl1 libxkbcommon0 libfontconfig1 libdbus-1-3 libxcb-cursor0 || true
    fi
    "$VENV_DIR/bin/python" -c "from PySide6.QtWidgets import QApplication" 2>/dev/null \
        || warn "Qt still cannot load — on other distros install: libEGL, libGL, libxkbcommon, fontconfig, dbus, libxcb-cursor."
fi

# ------------------------------------------------------------ 4. Launchers
mkdir -p "$BIN_DIR"
cat > "$BIN_DIR/vmap-studio" <<EOF
#!/usr/bin/env bash
cd "$APP_DIR" && exec "$VENV_DIR/bin/python" -m vmap "\$@"
EOF
chmod +x "$BIN_DIR/vmap-studio"

if [ "$OS" = "Linux" ]; then
    mkdir -p "$HOME/.local/share/applications"
    cat > "$HOME/.local/share/applications/vmap-studio.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=vMAP-Studio
Comment=Mind mapping and diagramming studio
Exec=$BIN_DIR/vmap-studio
Terminal=false
Categories=Office;Graphics;
EOF
elif [ "$OS" = "Darwin" ]; then
    mkdir -p "$HOME/Desktop"
    cat > "$HOME/Desktop/vMAP-Studio.command" <<EOF
#!/usr/bin/env bash
cd "$APP_DIR" && exec "$VENV_DIR/bin/python" -m vmap "\$@"
EOF
    chmod +x "$HOME/Desktop/vMAP-Studio.command"
fi

say "Done! Launch with:  vmap-studio"
case ":$PATH:" in
    *":$BIN_DIR:"*) ;;
    *) warn "$BIN_DIR is not on your PATH — add it, or run: $BIN_DIR/vmap-studio" ;;
esac
say "Update later by re-running this installer; uninstall with: bash install.sh --uninstall"
