"""Legacy Visio (.vsd/.vsdm/.vss/.vst) import via a LibreOffice adapter.

The legacy binary format is never parsed directly (design doc §4): the file
is converted to ODG by a headless LibreOffice (`soffice`) and the result is
read by the native ODG reader. Fidelity is therefore bounded by the
converter; the report says so and names the converter version.
"""
from __future__ import annotations

import shutil
import subprocess
import tempfile
from pathlib import Path

from vmap.diagram.model import DiagramDocument
from vmap.diagram.odg import import_odg


def libreoffice_path() -> str | None:
    return shutil.which("soffice") or shutil.which("libreoffice")


def import_vsd(path: str | Path) -> tuple[DiagramDocument, list[str]]:
    """Import a legacy Visio file through LibreOffice. Returns (document, report)."""
    path = Path(path)
    soffice = libreoffice_path()
    if soffice is None:
        raise ValueError("Opening legacy .vsd files needs LibreOffice (soffice) on this "
                         "machine — it is the conversion adapter for the binary format.")
    version = ""
    try:
        out = subprocess.run([soffice, "--version"], capture_output=True, text=True, timeout=30)
        version = out.stdout.strip()
    except (OSError, subprocess.TimeoutExpired):
        pass
    with tempfile.TemporaryDirectory(prefix="vmap-vsd-") as tmp:
        try:
            result = subprocess.run(
                [soffice, "--headless", "--norestore", "--convert-to", "odg",
                 "--outdir", tmp, str(path)],
                capture_output=True, text=True, timeout=180)
        except subprocess.TimeoutExpired as exc:
            raise ValueError("LibreOffice conversion timed out after 180 s.") from exc
        converted = Path(tmp) / (path.stem + ".odg")
        if result.returncode != 0 or not converted.exists():
            raise ValueError(f"LibreOffice could not convert {path.name}: "
                             f"{(result.stdout + result.stderr).strip()[:200]}")
        document, report = import_odg(converted)
    document.title = path.stem
    report.insert(0, f"Converted from legacy format by {version or 'LibreOffice'} "
                     f"(VSD -> ODG -> native model); fidelity is bounded by the converter.")
    return document, report
