"""VSDX import/export (Microsoft Visio drawing packages).

VSDX is an OPC (ZIP) package of XML parts. Coordinates convert between
Visio space (inches, origin bottom-left, y up, shape position = centre pin)
and the internal model (points, origin top-left, y down, position = corner).

Fidelity contract (spec §13): everything the internal model cannot represent
is either preserved in `extras` or named in the returned compatibility
report. Export writes standalone shapes (no master dependency), glued
connectors via Connects, layers, character formatting and shape data.
Curved geometry exports as sampled polygons — noted in the report.
"""
from __future__ import annotations

import math
import posixpath
import zipfile
import xml.etree.ElementTree as ET
from pathlib import Path

from vmap.diagram.model import (Connector, DiagramDocument, DiagramPage,
                                DiagramShape, Layer, Master)
from vmap.diagram.stencils import (INCH, _cells, _children, _color, _first,
                                   _geometry_kind, _local, masters_in_package)

NS = "http://schemas.microsoft.com/office/visio/2012/main"
RNS = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
PKG_RNS = "http://schemas.openxmlformats.org/package/2006/relationships"
CT_NS = "http://schemas.openxmlformats.org/package/2006/content-types"
REL = "http://schemas.microsoft.com/visio/2010/relationships"
ET.register_namespace("", NS)
ET.register_namespace("r", RNS)

_RID = f"{{{RNS}}}id"


def _f(value: str | None, default: float = 0.0) -> float:
    try:
        return float(value) if value not in (None, "") else default
    except ValueError:
        return default


def _num(value: float) -> str:
    text = f"{value:.4f}".rstrip("0").rstrip(".")
    return text if text not in ("", "-0") else "0"


# ------------------------------------------------------------------ import
def _section(shape: ET.Element, name: str) -> ET.Element | None:
    return next((s for s in _children(shape, "Section") if s.get("N") == name), None)


def _row_cells(row: ET.Element) -> dict[str, str]:
    return {c.get("N", ""): c.get("V", "") for c in _children(row, "Cell")}


def _shape_data(shape: ET.Element) -> dict[str, str]:
    data: dict[str, str] = {}
    section = _section(shape, "Property")
    if section is None:
        return data
    for row in _children(section, "Row"):
        cells = _row_cells(row)
        label = cells.get("Label") or row.get("N", "")
        value = cells.get("Value", "")
        if label and value != "":
            data[label] = value
    return data


def _char_format(shape: ET.Element) -> tuple[float, str, bool]:
    size, color, bold = 11.0, "#000000", False
    section = _section(shape, "Character")
    if section is not None:
        rows = _children(section, "Row")
        if rows:
            cells = _row_cells(rows[0])
            size = _f(cells.get("Size")) * INCH or 11.0  # stored in inches
            if cells.get("Color", "").startswith("#"):
                color = cells["Color"]
            bold = bool(int(_f(cells.get("Style"))) & 1)
    return size, color, bold


def import_vsdx(path: str | Path) -> tuple[DiagramDocument, list[str]]:
    """Import a .vsdx drawing. Returns (document, compatibility report)."""
    path = Path(path)
    report: list[str] = []
    try:
        package = zipfile.ZipFile(path)
    except (OSError, zipfile.BadZipFile) as exc:
        raise ValueError(f"not a readable VSDX package: {exc}") from exc
    names = set(package.namelist())
    if "visio/pages/pages.xml" not in names:
        raise ValueError("no visio/pages/pages.xml part — not a Visio drawing package")
    if any(n.endswith("vbaProject.bin") for n in names):
        report.append("Package contains macros (vbaProject.bin): never executed, not imported.")

    masters = masters_in_package(package)
    document = DiagramDocument(title=path.stem)
    document.pages = []  # the constructor seeds one blank page; import replaces it
    document.masters = list(masters.values())
    if "docProps/core.xml" in names:
        try:
            core = ET.fromstring(package.read("docProps/core.xml"))
            title = next((e.text for e in core.iter()
                          if _local(e.tag) == "title" and e.text), None)
            if title:
                document.title = title
        except ET.ParseError:
            pass

    rels: dict[str, str] = {}
    if "visio/pages/_rels/pages.xml.rels" in names:
        root = ET.fromstring(package.read("visio/pages/_rels/pages.xml.rels"))
        for rel in root:
            if _local(rel.tag) == "Relationship":
                rels[rel.get("Id", "")] = posixpath.normpath(
                    posixpath.join("visio/pages", rel.get("Target", "")))

    pages_root = ET.fromstring(package.read("visio/pages/pages.xml"))
    for page_entry in pages_root:
        if _local(page_entry.tag) != "Page":
            continue
        rel = _first(page_entry, "Rel")
        part = rels.get(rel.get(_RID, "") if rel is not None else "")
        page = DiagramPage(name=page_entry.get("Name") or page_entry.get("NameU") or "Page")
        sheet = _first(page_entry, "PageSheet")
        page_layers: list[Layer] = []
        if sheet is not None:
            cells = _cells(sheet)
            page.width = _f(cells.get("PageWidth"), 11.0) * INCH
            page.height = _f(cells.get("PageHeight"), 8.5) * INCH
            layer_section = _section(sheet, "Layer")
            if layer_section is not None:
                for row in _children(layer_section, "Row"):
                    rc = _row_cells(row)
                    page_layers.append(Layer(name=rc.get("Name", "Layer"),
                                             visible=rc.get("Visible", "1") != "0",
                                             locked=rc.get("Lock", "0") == "1"))
        if page_layers:
            page.layers = page_layers
        if part is None or part not in names:
            report.append(f"{page.name}: page part missing; imported as an empty page.")
            document.pages.append(page)
            continue
        _import_page_contents(package.read(part), page, masters, report)
        document.pages.append(page)
    if not document.pages:
        document.pages.append(DiagramPage(name="Page 1"))
    report.insert(0, f"Imported {len(document.pages)} page(s), "
                     f"{sum(len(p.shapes) for p in document.pages)} shape(s), "
                     f"{sum(len(p.connectors) for p in document.pages)} connector(s) "
                     f"from {path.name}.")
    return document, report


def _import_page_contents(raw: bytes, page: DiagramPage, masters: dict[int, Master],
                          report: list[str]) -> None:
    root = ET.fromstring(raw)
    glue: dict[tuple[int, str], int] = {}
    connects = _first(root, "Connects")
    if connects is not None:
        for connect in _children(connects, "Connect"):
            try:
                glue[(int(connect.get("FromSheet", "0")), connect.get("FromCell", ""))] = \
                    int(connect.get("ToSheet", "0"))
            except ValueError:
                pass
    shapes_el = _first(root, "Shapes")
    if shapes_el is None:
        return
    by_id: dict[int, DiagramShape] = {}
    pending_connectors: list[ET.Element] = []

    def add_shape(el: ET.Element) -> None:
        cells = _cells(el)
        if "BeginX" in cells and "EndX" in cells:
            pending_connectors.append(el)
            return
        if el.get("Type") == "Group":
            inner = _first(el, "Shapes")
            if inner is not None:
                report.append(f"{page.name}: group '{el.get('Name', '')}' flattened on import.")
                for child in _children(inner, "Shape"):
                    add_shape(child)
            return
        try:
            visio_id = int(el.get("ID", "0"))
        except ValueError:
            visio_id = 0
        master_ref = (el.get("Master") or "").lstrip("-")
        master = masters.get(int(master_ref)) if master_ref.isdigit() else None
        w = _f(cells.get("Width")) * INCH or (master.width if master else 120.0)
        h = _f(cells.get("Height")) * INCH or (master.height if master else 60.0)
        pin_x = _f(cells.get("PinX")) * INCH
        pin_y = _f(cells.get("PinY")) * INCH
        kind, exact = _geometry_kind(el)
        if _section(el, "Geometry") is None and master is not None:
            kind, exact = master.kind, True
        if not exact:
            report.append(f"{page.name}/{el.get('Name', kind)}: geometry approximated to '{kind}'.")
        size, text_color, bold = _char_format(el)
        text_el = _first(el, "Text")
        text = "".join(text_el.itertext()).strip() if text_el is not None else ""
        layer_id = page.layers[0].id if page.layers else None
        member = cells.get("LayerMember", "")
        if member and page_layers_ok(page):
            try:
                index = int(member.split(";")[0].split(",")[0])
                if 0 <= index < len(page.layers):
                    layer_id = page.layers[index].id
            except ValueError:
                pass
        shape = DiagramShape(
            kind=kind, name=el.get("Name", "") or (master.name if master else ""),
            x=pin_x - w / 2, y=page.height - (pin_y + h / 2), w=w, h=h, text=text,
            fill=_color(cells.get("FillForegnd", ""), master.fill if master else "#dae8fc",
                        report, el.get("Name", ""), "fill"),
            stroke=_color(cells.get("LineColor", ""), master.stroke if master else "#6c8ebf",
                          report, el.get("Name", ""), "line"),
            stroke_width=(_f(cells["LineWeight"]) * INCH if cells.get("LineWeight") else 1.5),
            rotation=-_f(cells.get("Angle")),
            flip_h=cells.get("FlipX") == "1", flip_v=cells.get("FlipY") == "1",
            font_size=size, text_color=text_color, bold=bold,
            master_id=master.id if master else None, layer_id=layer_id,
            properties=_shape_data(el), extras={"visio_id": visio_id})
        page.shapes.append(shape)
        by_id[visio_id] = shape

    for el in _children(shapes_el, "Shape"):
        add_shape(el)
    for el in pending_connectors:
        cells = _cells(el)
        try:
            cid = int(el.get("ID", "0"))
        except ValueError:
            cid = 0
        source = by_id.get(glue.get((cid, "BeginX"), -1))
        target = by_id.get(glue.get((cid, "EndX"), -1))
        text_el = _first(el, "Text")
        label = "".join(text_el.itertext()).strip() if text_el is not None else ""
        if source is None or target is None:
            report.append(f"{page.name}: unglued connector '{el.get('Name', '')}' skipped "
                          "(the internal model glues connectors to shapes).")
            continue
        page.connectors.append(Connector(
            source_id=source.id, target_id=target.id, label=label,
            stroke=_color(cells.get("LineColor", ""), "#404040", report,
                          el.get("Name", ""), "line"),
            stroke_width=(_f(cells["LineWeight"]) * INCH if cells.get("LineWeight") else 1.2),
            arrow_start=cells.get("LineBeginArrow") not in (None, "", "0"),
            arrow_end=cells.get("LineEndArrow") not in (None, "", "0"),
            extras={"visio_id": cid}))


def page_layers_ok(page: DiagramPage) -> bool:
    return bool(page.layers)


# ------------------------------------------------------------------ export
def _el(tag: str, **attrs: str) -> ET.Element:
    return ET.Element(f"{{{NS}}}{tag}", attrs)


def _sub(parent: ET.Element, tag: str, **attrs: str) -> ET.Element:
    return ET.SubElement(parent, f"{{{NS}}}{tag}", attrs)


def _cell(parent: ET.Element, name: str, value: object) -> ET.Element:
    cell = _sub(parent, "Cell", N=name, V=_num(value) if isinstance(value, float) else str(value))
    return cell


def _xml_bytes(root: ET.Element, default_ns: str = NS) -> bytes:
    # ElementTree namespace registration is global: set the default namespace
    # immediately before serialising. OPC parts ([Content_Types].xml, .rels)
    # MUST use a default namespace — prefixed serialisations are rejected by
    # strict package readers (verified against LibreOffice/libvisio).
    ET.register_namespace("", default_ns)
    ET.register_namespace("r", RNS)
    return (b'<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n'
            + ET.tostring(root, encoding="utf-8"))


def _rels_bytes(rels: list[tuple[str, str, str]]) -> bytes:
    root = ET.Element(f"{{{PKG_RNS}}}Relationships")
    for rid, rtype, target in rels:
        ET.SubElement(root, f"{{{PKG_RNS}}}Relationship",
                      {"Id": rid, "Type": rtype, "Target": target})
    return _xml_bytes(root, PKG_RNS)


def _local_points(kind: str, w: float, h: float) -> list[tuple[float, float]]:
    """Outline polygon in model space (points, y down) for geometry export."""
    if kind == "diamond":
        return [(w / 2, 0), (w, h / 2), (w / 2, h), (0, h / 2)]
    if kind == "parallelogram":
        skew = min(20.0, w * 0.2)
        return [(skew, 0), (w, 0), (w - skew, h), (0, h)]
    if kind == "hexagon":
        inset = w * 0.25
        return [(inset, 0), (w - inset, 0), (w, h / 2), (w - inset, h), (inset, h), (0, h / 2)]
    if kind == "triangle":
        return [(w / 2, 0), (w, h), (0, h)]
    if kind == "note":
        fold = min(14.0, w / 4, h / 4)
        return [(0, 0), (w, 0), (w, h - fold), (w - fold, h), (0, h)]
    if kind == "rounded_rect":
        r = min(12.0, w / 4, h / 4)
        pts: list[tuple[float, float]] = []
        for cx, cy, start in ((w - r, r, -90), (w - r, h - r, 0), (r, h - r, 90), (r, r, 180)):
            for i in range(4):
                a = math.radians(start + i * 30)
                pts.append((cx + r * math.cos(a), cy + r * math.sin(a)))
        return pts
    if kind in ("ellipse", "terminator"):
        rx, ry = w / 2, h / 2
        if kind == "terminator":
            rx = max(rx, ry)
            pts = []
            for i in range(15):  # right cap + left cap stadium
                a = math.radians(-90 + i * (180 / 14))
                pts.append((w - ry + ry * math.cos(a), ry + ry * math.sin(a)))
            for i in range(15):
                a = math.radians(90 + i * (180 / 14))
                pts.append((ry + ry * math.cos(a), ry + ry * math.sin(a)))
            return pts
        return [(rx + rx * math.cos(math.radians(i * 360 / 28)),
                 ry + ry * math.sin(math.radians(i * 360 / 28))) for i in range(28)]
    if kind == "database":
        rim = min(14.0, h * 0.25)
        pts = []
        for i in range(13):  # top rim, left -> right over the top
            a = math.radians(180 - i * (180 / 12))
            pts.append((w / 2 + (w / 2) * math.cos(a), rim / 2 - (rim / 2) * math.sin(a)))
        pts.append((w, h - rim / 2))
        for i in range(1, 13):  # bottom rim, right -> left under the bottom
            a = math.radians(-i * (180 / 12))
            pts.append((w / 2 + (w / 2) * math.cos(a), h - rim / 2 - (rim / 2) * math.sin(a)))
        return pts
    if kind == "document":
        wave = min(10.0, h * 0.18)
        pts = [(0, 0), (w, 0), (w, h - wave)]
        for i in range(1, 9):
            x = w - i * (w / 8)
            pts.append((x, h - wave + (wave / 2) * math.sin(math.pi * i / 4)))
        pts.append((0, h - wave))
        return pts
    return [(0, 0), (w, 0), (w, h), (0, h)]  # rect, envelope, svg fallback


def _geometry_section(shape: DiagramShape) -> ET.Element | None:
    if shape.kind == "text":
        return None
    section = _el("Section", N="Geometry", IX="0")
    w_in, h_in = shape.w / INCH, shape.h / INCH
    if shape.kind == "line":
        points = [(0.0, shape.h), (shape.w, 0.0)]
        closed = False
    else:
        points = _local_points(shape.kind, shape.w, shape.h)
        closed = True
    for i, (px, py) in enumerate(points):
        row = _sub(section, "Row", T="MoveTo" if i == 0 else "LineTo", IX=str(i + 1))
        _cell(row, "X", px / INCH)
        _cell(row, "Y", (shape.h - py) / INCH)
    if closed and points:
        row = _sub(section, "Row", T="LineTo", IX=str(len(points) + 1))
        _cell(row, "X", points[0][0] / INCH)
        _cell(row, "Y", (shape.h - points[0][1]) / INCH)
    _ = (w_in, h_in)
    return section


def _shape_element(shape: DiagramShape, page: DiagramPage, visio_id: int,
                   layer_index: dict[str, int]) -> ET.Element:
    el = _el("Shape", ID=str(visio_id), NameU=shape.name or shape.kind,
             Name=shape.name or shape.kind, Type="Shape")
    pin_x = (shape.x + shape.w / 2) / INCH
    pin_y = (page.height - (shape.y + shape.h / 2)) / INCH
    _cell(el, "PinX", pin_x)
    _cell(el, "PinY", pin_y)
    _cell(el, "Width", shape.w / INCH)
    _cell(el, "Height", shape.h / INCH)
    _cell(el, "LocPinX", shape.w / INCH / 2)
    _cell(el, "LocPinY", shape.h / INCH / 2)
    if shape.rotation:
        _cell(el, "Angle", -shape.rotation)
    if shape.flip_h:
        _cell(el, "FlipX", 1)
    if shape.flip_v:
        _cell(el, "FlipY", 1)
    if shape.kind == "text":
        _cell(el, "FillPattern", 0)
        _cell(el, "LinePattern", 0)
    else:
        if shape.fill:
            _cell(el, "FillForegnd", shape.fill)
            _cell(el, "FillPattern", 1)
        if shape.stroke:
            _cell(el, "LineColor", shape.stroke)
            _cell(el, "LineWeight", shape.stroke_width / INCH)  # stored in inches
        else:
            _cell(el, "LinePattern", 0)
    if shape.layer_id in layer_index:
        _cell(el, "LayerMember", layer_index[shape.layer_id])
    char = _sub(el, "Section", N="Character", IX="0")
    row = _sub(char, "Row", IX="0")
    _cell(row, "Size", shape.font_size / INCH)  # stored in inches despite U='PT'
    _cell(row, "Color", shape.text_color)
    _cell(row, "Style", 1 if shape.bold else 0)
    if shape.properties:
        prop = _sub(el, "Section", N="Property", IX="0")
        for i, (key, value) in enumerate(sorted(shape.properties.items())):
            prow = _sub(prop, "Row", N=key.replace(" ", "_"), IX=str(i))
            _cell(prow, "Label", key)
            _cell(prow, "Value", value)
    geometry = _geometry_section(shape)
    if geometry is not None:
        el.append(geometry)
    if shape.text:
        text_el = _sub(el, "Text")
        text_el.text = shape.text
    return el


def _connector_element(connector: Connector, page: DiagramPage, visio_id: int,
                       begin: tuple[float, float], end: tuple[float, float]) -> ET.Element:
    el = _el("Shape", ID=str(visio_id), NameU="Connector", Name="Connector", Type="Shape")
    bx, by = begin[0] / INCH, (page.height - begin[1]) / INCH
    ex, ey = end[0] / INCH, (page.height - end[1]) / INCH
    # A Visio 1-D shape's local frame is the axis-aligned bounding box of its
    # endpoints (verified against real Visio files): centre pin, |dx| x |dy|
    # size, and FlipX/FlipY so local (0,0) always lands on the begin point.
    width, height = abs(ex - bx), abs(ey - by)
    _cell(el, "PinX", (bx + ex) / 2)
    _cell(el, "PinY", (by + ey) / 2)
    _cell(el, "Width", width)
    _cell(el, "Height", height)
    _cell(el, "LocPinX", width / 2)
    _cell(el, "LocPinY", height / 2)
    if ex < bx:
        _cell(el, "FlipX", 1)
    if ey < by:
        _cell(el, "FlipY", 1)
    _cell(el, "TxtPinX", width / 2)
    _cell(el, "TxtPinY", height / 2)
    _cell(el, "TxtWidth", max(math.hypot(ex - bx, ey - by), 0.6))
    _cell(el, "TxtHeight", 0.2)
    _cell(el, "TxtLocPinX", max(math.hypot(ex - bx, ey - by), 0.6) / 2)
    _cell(el, "TxtLocPinY", 0.1)
    _cell(el, "BeginX", bx)
    _cell(el, "BeginY", by)
    _cell(el, "EndX", ex)
    _cell(el, "EndY", ey)
    _cell(el, "LineColor", connector.stroke)
    _cell(el, "LineWeight", connector.stroke_width / INCH)  # stored in inches
    if connector.arrow_end:
        _cell(el, "LineEndArrow", 4)
    if connector.arrow_start:
        _cell(el, "LineBeginArrow", 4)
    section = _sub(el, "Section", N="Geometry", IX="0")
    row = _sub(section, "Row", T="MoveTo", IX="1")
    _cell(row, "X", 0.0)
    _cell(row, "Y", 0.0)
    row = _sub(section, "Row", T="LineTo", IX="2")
    _cell(row, "X", width)
    _cell(row, "Y", height)
    if connector.label:
        text_el = _sub(el, "Text")
        text_el.text = connector.label
    return el


def export_vsdx(document: DiagramDocument, path: str | Path) -> list[str]:
    """Export the document as a .vsdx package. Returns an export report."""
    report: list[str] = []
    parts: dict[str, bytes] = {}
    page_rels: list[tuple[str, str, str]] = []
    pages_el = _el("Pages")
    svg_count = 0
    for index, page in enumerate(document.pages, start=1):
        rid = f"rId{index}"
        page_rels.append((rid, f"{REL}/page", f"page{index}.xml"))
        entry = _sub(pages_el, "Page", ID=str(index - 1),
                     NameU=page.name, Name=page.name)
        sheet = _sub(entry, "PageSheet")
        _cell(sheet, "PageWidth", page.width / INCH)
        _cell(sheet, "PageHeight", page.height / INCH)
        layer_index: dict[str, int] = {}
        if page.layers:
            section = _sub(sheet, "Section", N="Layer")
            for li, layer in enumerate(page.layers):
                layer_index[layer.id] = li
                row = _sub(section, "Row", IX=str(li))
                _cell(row, "Name", layer.name)
                _cell(row, "Color", 255)
                _cell(row, "Visible", 1 if layer.visible else 0)
                _cell(row, "Lock", 1 if layer.locked else 0)
        rel_el = _sub(entry, "Rel")
        rel_el.set(_RID, rid)

        contents = _el("PageContents")
        shapes_el = _sub(contents, "Shapes")
        connects_el = _sub(contents, "Connects")
        id_of: dict[str, int] = {}
        next_id = 1
        for shape in page.shapes:
            id_of[shape.id] = next_id
            if shape.kind == "svg":
                svg_count += 1
            shapes_el.append(_shape_element(shape, page, next_id, layer_index))
            next_id += 1
        for connector in page.connectors:
            begin, end = connector.endpoints(page)
            shapes_el.append(_connector_element(connector, page, next_id, begin, end))
            for cell_name, target, part in (("BeginX", connector.source_id, "9"),
                                            ("EndX", connector.target_id, "12")):
                if target in id_of:
                    _sub(connects_el, "Connect", FromSheet=str(next_id), FromCell=cell_name,
                         FromPart=part, ToSheet=str(id_of[target]), ToCell="PinX", ToPart="3")
            next_id += 1
        parts[f"visio/pages/page{index}.xml"] = _xml_bytes(contents)
    parts["visio/pages/pages.xml"] = _xml_bytes(pages_el)
    parts["visio/pages/_rels/pages.xml.rels"] = _rels_bytes(page_rels)

    document_el = _el("VisioDocument")
    _sub(document_el, "DocumentSettings")
    pages_ref = _sub(document_el, "Pages")
    ref = _sub(pages_ref, "Rel")
    ref.set(_RID, "rId1")
    parts["visio/document.xml"] = _xml_bytes(document_el)
    parts["visio/_rels/document.xml.rels"] = _rels_bytes(
        [("rId1", f"{REL}/pages", "pages/pages.xml")])
    parts["_rels/.rels"] = _rels_bytes(
        [("rId1", f"{REL}/document", "visio/document.xml")])

    ET.register_namespace("cp", "http://schemas.openxmlformats.org/package/2006/metadata/core-properties")
    ET.register_namespace("dc", "http://purl.org/dc/elements/1.1/")
    core = ET.Element("{http://schemas.openxmlformats.org/package/2006/metadata/core-properties}coreProperties")
    dc_title = ET.SubElement(core, "{http://purl.org/dc/elements/1.1/}title")
    dc_title.text = document.title
    creator = ET.SubElement(core, "{http://purl.org/dc/elements/1.1/}creator")
    creator.text = "vMAP-Studio"
    parts["docProps/core.xml"] = _xml_bytes(
        core, "http://schemas.openxmlformats.org/package/2006/metadata/core-properties")
    app = ET.Element("{http://schemas.openxmlformats.org/officeDocument/2006/extended-properties}Properties")
    app_name = ET.SubElement(
        app, "{http://schemas.openxmlformats.org/officeDocument/2006/extended-properties}Application")
    app_name.text = "vMAP-Studio"
    parts["docProps/app.xml"] = _xml_bytes(
        app, "http://schemas.openxmlformats.org/officeDocument/2006/extended-properties")

    types = ET.Element(f"{{{CT_NS}}}Types")
    ET.SubElement(types, f"{{{CT_NS}}}Default",
                  {"Extension": "xml", "ContentType": "application/xml"})
    ET.SubElement(types, f"{{{CT_NS}}}Default",
                  {"Extension": "rels",
                   "ContentType": "application/vnd.openxmlformats-package.relationships+xml"})
    overrides = [("/visio/document.xml", "application/vnd.ms-visio.drawing.main+xml"),
                 ("/visio/pages/pages.xml", "application/vnd.ms-visio.pages+xml")]
    overrides += [(f"/visio/pages/page{i}.xml", "application/vnd.ms-visio.page+xml")
                  for i in range(1, len(document.pages) + 1)]
    overrides += [("/docProps/core.xml",
                   "application/vnd.openxmlformats-package.core-properties+xml"),
                  ("/docProps/app.xml",
                   "application/vnd.openxmlformats-officedocument.extended-properties+xml")]
    for part_name, content_type in overrides:
        ET.SubElement(types, f"{{{CT_NS}}}Override",
                      {"PartName": part_name, "ContentType": content_type})
    parts["[Content_Types].xml"] = _xml_bytes(types, CT_NS)

    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as package:
        package.writestr("[Content_Types].xml", parts.pop("[Content_Types].xml"))
        for name, data in parts.items():
            package.writestr(name, data)
    if svg_count:
        report.append(f"{svg_count} SVG-artwork shape(s) exported as rectangles — "
                      "the artwork itself stays in the .vdiag.json document.")
    curved = sum(1 for p in document.pages for s in p.shapes
                 if s.kind in ("ellipse", "database", "terminator", "rounded_rect", "document"))
    if curved:
        report.append(f"{curved} curved shape(s) exported as sampled polygon geometry.")
    routed = sum(1 for p in document.pages for c in p.connectors if c.kind != "straight")
    if routed:
        report.append(f"{routed} routed connector(s) exported as straight lines "
                      "(endpoints and glue preserved).")
    report.insert(0, f"Exported {len(document.pages)} page(s) to {Path(path).name}.")
    return report
