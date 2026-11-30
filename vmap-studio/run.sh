#!/usr/bin/env bash
# vMAP-Studio launcher for Linux / macOS.
#
# First run: creates a local virtual environment (.venv) and downloads the
# required libraries (PySide6) into it. Later runs reuse them — libraries
# are only refreshed when requirements.txt changes. Then the app starts.
#
# Usage:  ./run.sh [app arguments...]      (or:  bash run.sh)
set -euo pipefail

cd "$(dirname "$0")"
APP_DIR="$(pwd)"
VENV="$APP_DIR/.venv"
REQ="$APP_DIR/requirements.txt"
STAMP="$VENV/.requirements.sha"

echo "== vMAP-Studio launcher =="

# 1) Find Python >= 3.11
PY=""
for cand in python3.13 python3.12 python3.11 python3; do
  if command -v "$cand" >/dev/null 2>&1 \
     && "$cand" -c 'import sys; sys.exit(0 if sys.version_info >= (3, 11) else 1)' 2>/dev/null; then
    PY="$cand"
    break
  fi
done
if [ -z "$PY" ]; then
  echo "ERROR: Python 3.11 or newer was not found."
  echo "Install it, e.g. on Debian/Ubuntu:  sudo apt install python3 python3-venv"
  exit 1
fi
echo "Python: $($PY --version 2>&1)"

# 2) Create the virtual environment once; it is kept between runs.
if [ ! -x "$VENV/bin/python" ]; then
  echo "Creating virtual environment in .venv ..."
  if ! "$PY" -m venv "$VENV"; then
    echo "ERROR: could not create the virtual environment."
    echo "On Debian/Ubuntu you may need:  sudo apt install python3-venv"
    exit 1
  fi
fi
VPY="$VENV/bin/python"

# 3) Download / refresh the required libraries only when requirements change.
CUR_HASH="$( (sha256sum "$REQ" 2>/dev/null || shasum -a 256 "$REQ") | awk '{print $1}')"
OLD_HASH=""
if [ -f "$STAMP" ]; then OLD_HASH="$(cat "$STAMP")"; fi
if [ "$CUR_HASH" != "$OLD_HASH" ]; then
  echo "Installing required libraries (PySide6) — first run can take a few minutes ..."
  "$VPY" -m pip install --disable-pip-version-check -r "$REQ"
  echo "$CUR_HASH" > "$STAMP"
else
  echo "Libraries already up to date."
fi

# 4) Run the app (extra arguments are passed through).
echo "Starting vMAP-Studio ..."
set +e
"$VPY" -m vmap "$@"
CODE=$?
set -e
if [ "$CODE" -ne 0 ]; then
  echo
  echo "vMAP-Studio exited with code $CODE."
  echo "If the error mentions the Qt platform plugin or missing shared libraries,"
  echo "install the Qt runtime libraries, e.g. on Debian/Ubuntu:"
  echo "  sudo apt install libgl1 libegl1 libxkbcommon0 libxkbcommon-x11-0 \\"
  echo "    libfontconfig1 libglib2.0-0 libdbus-1-3 libxcb-cursor0 libxcb-icccm4 \\"
  echo "    libxcb-keysyms1 libxcb-image0 libxcb-render-util0 libxcb-shape0 \\"
  echo "    libxcb-xinerama0 libxcb-xkb1 libxcb-randr0"
fi
exit "$CODE"
