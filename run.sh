#!/usr/bin/env bash
# vMAP-Studio launcher (repository root) for Linux / macOS.
# Delegates to vmap-studio/run.sh, which creates a kept .venv, installs the
# required libraries (PySide6) when needed, and starts the app.
# Usage:  ./run.sh [app arguments...]      (or:  bash run.sh)
set -euo pipefail
cd "$(dirname "$0")"
exec bash vmap-studio/run.sh "$@"
