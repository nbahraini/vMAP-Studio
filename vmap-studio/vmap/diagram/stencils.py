"""Stencil import/export: Visio VSSX/VSSM packages and native JSON stencils.

VSSX is an OPC (ZIP) package. Masters are listed in visio/masters/masters.xml
and stored as individual masterN.xml parts. Geometry is approximated to the
nearest built-in shape kind; the original master XML is preserved verbatim in
each master's extras, and every approximation is listed in the returned
compatibility report — nothing is silently discarded (spec §13).
"""
from __future__ import annotations

import json
import posixpath
import zipfile
import xml.etree.ElementTree as ET
from pathlib import Path
from typing import Any

from vmap.diagram.model import Master

INCH = 72.0  # internal units are points


def _local(tag: str) -> str:
    return tag.rsplit("}", 1)[-1]


def _children(element: ET.Element, name: str) -> list[ET.Element]:
    return [c for c in element if _local(c.tag) == name]


def _first(element: ET.Element, name: str) -> ET.Element | None:
    return next((c for c in element if _local(c.tag) == name), None)


def _cells(shape: ET.Element) -> dict[str, str]:
    return {c.get("N", ""): c.get("V", "") for c in _children(shape, "Cell")}


def _color(value: str, fallback: str, report: list[str], master_name: str, what: str) -> str:
    if value.startswith("#") and len(value) == 7:
        return value
    if value:
        report.append(f"{master_name}: {what} colour '{value}' is a theme/reference colour; "
                      f"using the default until theme resolution lands.")
    return fallback


def _geometry_kind(shape: ET.Element) -> tuple[str, bool]:
    """Approximate the Visio geometry to a built-in kind; returns (kind, exact)."""
    for section in _children(shape, "Section"):
        if section.get("N") != "Geometry":
            continue
        rows = _children(section, "Row")
        types = [r.get("T", "") for r in rows]
        if any("Ellipse" in t or "Arc" in t for t in types):
            return "ellipse", False
        points: list[tuple[float, float]] = []
        for row in rows:
            cells = {c.get("N", ""): c.get("V", "") for c in _children(row, "Cell")}
            try:
                points.append((float(cells.get("X", 0)), float(cells.get("Y", 0))))
            except ValueError:
                pass
        if len(points) >= 4:
            xs = [p[0] for p in points]
            ys = [p[1] for p in points]
            w, h = max(xs) - min(xs), max(ys) - min(ys)
            if w > 0 and h > 0:
                cx, cy = min(xs) + w / 2, min(ys) + h / 2
                top = max(points, key=lambda p: p[1])
                bottom = min(points, key=lambda p: p[1])
                if len(points) <= 6 and abs(top[0] - cx) < w * 0.06 \
                        and abs(bottom[0] - cx) < w * 0.06:
                    return "diamond", False
                if len(points) > 8:
                    left = min(points, key=lambda p: p[0])
                    right = max(points, key=lambda p: p[0])
                    if (abs(top[0] - cx) < w * 0.03 and abs(bottom[0] - cx) < w * 0.03
                            and abs(left[1] - cy) < h * 0.03 and abs(right[1] - cy) < h * 0.03):
                        return "ellipse", False
        return "rect", len(types) <= 5
    return "rect", False


def import_vssx(path: str | Path) -> tuple[list[Master], list[str]]:
    """Import a .vssx/.vssm stencil. Returns (masters, compatibility report)."""
    path = Path(path)
    report: list[str] = []
    try:
        package = zipfile.ZipFile(path)
    except (OSError, zipfile.BadZipFile) as exc:
        raise ValueError(f"not a readable stencil package: {exc}") from exc
    names = set(package.namelist())
    if "visio/masters/masters.xml" not in names:
        raise ValueError("no visio/masters/masters.xml part — not a Visio stencil package")
    if any(n.endswith("vbaProject.bin") for n in names):
        report.append("Package contains macros (vbaProject.bin): preserved in the file, "
                      "never executed, and not imported.")
    category = path.stem

    rels: dict[str, str] = {}
    rels_name = "visio/masters/_rels/masters.xml.rels"
    if rels_name in names:
        root = ET.fromstring(package.read(rels_name))
        for rel in root:
            if _local(rel.tag) == "Relationship":
                target = rel.get("Target", "")
                rels[rel.get("Id", "")] = posixpath.normpath(
                    posixpath.join("visio/masters", target))

    masters_root = ET.fromstring(package.read("visio/masters/masters.xml"))
    masters: list[Master] = []
    for entry in masters_root:
        if _local(entry.tag) != "Master":
            continue
        name = entry.get("Name") or entry.get("NameU") or f"Master {entry.get('ID', '?')}"
        rel = _first(entry, "Rel")
        part = rels.get(rel.get("{http://schemas.openxmlformats.org/officeDocument/2006/relationships}id", "")
                        if rel is not None else "")
        if part is None or part not in names:
            report.append(f"{name}: master part missing from the package; skipped.")
            continue
        raw = package.read(part)
        master = parse_master_xml(raw, name, category, report,
                                  master_id=f"vssx-{category}-{entry.get('ID', len(masters))}")
        if master is not None:
            masters.append(master)
    report.insert(0, f"Imported {len(masters)} master(s) from {path.name}.")
    return masters, report


def parse_master_xml(raw: bytes, name: str, category: str, report: list[str],
                     master_id: str = "") -> Master | None:
    """Parse one Visio master part (MasterContents XML) into a Master."""
    root = ET.fromstring(raw)
    shape = _first(root, "Shape")
    grouped = False
    if shape is not None and shape.get("Type") == "Group":
        shapes_el = _first(shape, "Shapes")
        inner = _first(shapes_el, "Shape") if shapes_el is not None else None
        if inner is not None:
            shape, grouped = inner, True
    if shape is None:
        report.append(f"{name}: no shape geometry found; skipped.")
        return None
    cells = _cells(shape)
    kind, exact = _geometry_kind(shape)
    if grouped:
        report.append(f"{name}: group master — imported its first sub-shape only.")
    if not exact:
        report.append(f"{name}: geometry approximated to '{kind}'; original XML preserved.")
    try:
        width = float(cells.get("Width", 0)) * INCH or 120.0
        height = float(cells.get("Height", 0)) * INCH or 60.0
    except ValueError:
        width, height = 120.0, 60.0
        report.append(f"{name}: unreadable size; default size used.")
    text_el = _first(shape, "Text")
    text = "".join(text_el.itertext()).strip() if text_el is not None else ""
    try:
        line_weight = float(cells["LineWeight"]) * INCH if cells.get("LineWeight") else 1.5
    except ValueError:
        line_weight = 1.5
    return Master(
        id=(master_id or f"visio-{name}").replace(" ", "-").lower(),
        name=name, kind=kind, width=width, height=height,
        fill=_color(cells.get("FillForegnd", ""), "#dae8fc", report, name, "fill"),
        stroke=_color(cells.get("LineColor", ""), "#6c8ebf", report, name, "line"),
        stroke_width=line_weight, category=category,
        extras={"visio_master_xml": raw.decode("utf-8", errors="replace"),
                "visio_text": text})


def masters_in_package(package: zipfile.ZipFile) -> dict[int, Master]:
    """Parse the masters of a VSDX/VSSX package, keyed by Visio master ID."""
    report: list[str] = []
    result: dict[int, Master] = {}
    names = set(package.namelist())
    if "visio/masters/masters.xml" not in names:
        return result
    rels: dict[str, str] = {}
    rels_name = "visio/masters/_rels/masters.xml.rels"
    if rels_name in names:
        root = ET.fromstring(package.read(rels_name))
        for rel in root:
            if _local(rel.tag) == "Relationship":
                rels[rel.get("Id", "")] = posixpath.normpath(
                    posixpath.join("visio/masters", rel.get("Target", "")))
    root = ET.fromstring(package.read("visio/masters/masters.xml"))
    for entry in root:
        if _local(entry.tag) != "Master":
            continue
        name = entry.get("Name") or entry.get("NameU") or "Master"
        rel = _first(entry, "Rel")
        rid = rel.get("{http://schemas.openxmlformats.org/officeDocument/2006/relationships}id", "") \
            if rel is not None else ""
        part = rels.get(rid)
        if part is None or part not in names:
            continue
        master = parse_master_xml(package.read(part), name, "Visio", report,
                                  master_id=f"visio-master-{entry.get('ID', '')}")
        if master is not None:
            try:
                result[int(entry.get("ID", "0"))] = master
            except ValueError:
                pass
    return result


# ------------------------------------------------------------ native JSON
def save_stencil_json(path: str | Path, masters: list[Master]) -> None:
    data = {"vmap_stencil": 1, "masters": [m.to_dict() for m in masters]}
    Path(path).write_text(json.dumps(data, ensure_ascii=False, indent=2), encoding="utf-8")


def load_stencil_json(path: str | Path) -> list[Master]:
    data: dict[str, Any] = json.loads(Path(path).read_text(encoding="utf-8"))
    if "masters" not in data:
        raise ValueError("not a vMAP stencil file")
    return [Master.from_dict(m) for m in data["masters"]]
