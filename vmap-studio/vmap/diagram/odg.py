"""ODG (OpenDocument Graphics) reader — the bridge format for legacy Visio.

LibreOffice converts legacy binary VSD files into Draw documents; this
reader maps an .odg package's content.xml into the internal diagram model:
pages, rectangles/ellipses/custom shapes, connectors with their shape glue,
text, fills and strokes. Anything unrepresentable is counted in the
returned compatibility report.
"""
from __future__ import annotations

import math
import re
import zipfile
import xml.etree.ElementTree as ET
from pathlib import Path

from vmap.diagram.model import Connector, DiagramDocument, DiagramPage, DiagramShape

NS = {
    "office": "urn:oasis:names:tc:opendocument:xmlns:office:1.0",
    "draw": "urn:oasis:names:tc:opendocument:xmlns:drawing:1.0",
    "svg": "urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0",
    "style": "urn:oasis:names:tc:opendocument:xmlns:style:1.0",
    "text": "urn:oasis:names:tc:opendocument:xmlns:text:1.0",
    "fo": "urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0",
}
_LENGTH = re.compile(r"^\s*(-?[0-9]*\.?[0-9]+)\s*(cm|mm|in|pt|px)?\s*$")
_UNIT_PT = {"cm": 72.0 / 2.54, "mm": 72.0 / 25.4, "in": 72.0, "pt": 1.0, "px": 0.75, None: 72.0 / 2.54}


def _len(value: str | None, default: float = 0.0) -> float:
    if not value:
        return default
    match = _LENGTH.match(value)
    if not match:
        return default
    return float(match.group(1)) * _UNIT_PT[match.group(2)]


def _q(prefix: str, tag: str) -> str:
    return f"{{{NS[prefix]}}}{tag}"


def _text_of(el: ET.Element) -> str:
    paragraphs = []
    for p in el.iter(_q("text", "p")):
        paragraphs.append("".join(p.itertext()))
    return "\n".join(t for t in paragraphs if t).strip()


class _Styles:
    def __init__(self, root: ET.Element) -> None:
        self.graphic: dict[str, dict[str, str]] = {}
        self.paragraph: dict[str, dict[str, str]] = {}
        self.parents: dict[str, str] = {}
        for styles_el in root.iter(_q("office", "automatic-styles")):
            for style_el in styles_el.findall(_q("style", "style")):
                name = style_el.get(_q("style", "name"), "")
                family = style_el.get(_q("style", "family"), "")
                parent = style_el.get(_q("style", "parent-style-name"))
                if parent:
                    self.parents[name] = parent
                props: dict[str, str] = {}
                for child in style_el:
                    props.update(child.attrib)
                if family == "graphic":
                    self.graphic[name] = props
                elif family == "paragraph":
                    self.paragraph[name] = props

    def graphic_props(self, name: str | None) -> dict[str, str]:
        merged: dict[str, str] = {}
        seen = set()
        while name and name not in seen:
            seen.add(name)
            merged = {**self.graphic.get(name, {}), **merged}
            name = self.parents.get(name)
        return merged

    def paragraph_props(self, name: str | None) -> dict[str, str]:
        merged: dict[str, str] = {}
        seen = set()
        while name and name not in seen:
            seen.add(name)
            merged = {**self.paragraph.get(name, {}), **merged}
            name = self.parents.get(name)
        return merged


_CUSTOM_KINDS = {"diamond": "diamond", "ellipse": "ellipse", "parallelogram": "parallelogram",
                 "trapezoid": "parallelogram", "hexagon": "hexagon",
                 "right-triangle": "triangle", "triangle": "triangle",
                 "rectangle": "rect", "round-same-side-corner-rectangle": "rounded_rect",
                 "flowchart-database": "database", "flowchart-document": "document",
                 "flowchart-predefined-process": "rect", "flowchart-decision": "diamond"}


def _page_sizes(package: zipfile.ZipFile) -> dict[str, tuple[float, float]]:
    """Map master-page name -> (width, height) in points, from both XML parts."""
    sizes: dict[str, tuple[float, float]] = {}
    layouts: dict[str, tuple[float, float]] = {}
    masters: dict[str, str] = {}
    for part in ("content.xml", "styles.xml"):
        if part not in package.namelist():
            continue
        root = ET.fromstring(package.read(part))
        for layout in root.iter(_q("style", "page-layout")):
            props = layout.find(_q("style", "page-layout-properties"))
            if props is not None:
                layouts[layout.get(_q("style", "name"), "")] = (
                    _len(props.get(_q("fo", "page-width")), 841.89),
                    _len(props.get(_q("fo", "page-height")), 595.28))
        for master in root.iter(_q("style", "master-page")):
            masters[master.get(_q("style", "name"), "")] = \
                master.get(_q("style", "page-layout-name"), "")
    for name, layout_name in masters.items():
        if layout_name in layouts:
            sizes[name] = layouts[layout_name]
    return sizes


def import_odg(path: str | Path) -> tuple[DiagramDocument, list[str]]:
    """Import an .odg drawing. Returns (document, compatibility report)."""
    path = Path(path)
    report: list[str] = []
    try:
        package = zipfile.ZipFile(path)
    except (OSError, zipfile.BadZipFile) as exc:
        raise ValueError(f"not a readable ODG package: {exc}") from exc
    if "content.xml" not in package.namelist():
        raise ValueError("no content.xml part — not an OpenDocument drawing")
    root = ET.fromstring(package.read("content.xml"))
    styles = _Styles(root)
    sizes = _page_sizes(package)
    document = DiagramDocument(title=path.stem)
    document.pages = []
    drawing = root.find(f"{_q('office', 'body')}/{_q('office', 'drawing')}")
    if drawing is None:
        raise ValueError("no office:drawing body in content.xml")
    stats = {"custom": 0, "groups": 0, "skipped": 0, "free": 0}
    for page_el in drawing.findall(_q("draw", "page")):
        page = DiagramPage(name=page_el.get(_q("draw", "name"), "") or "Page")
        master_name = page_el.get(_q("draw", "master-page-name"), "")
        if master_name in sizes:
            page.width, page.height = sizes[master_name]
        _import_page_shapes(page_el, page, styles, report, stats)
        # Converters often emit an outline polygon plus an identical fill
        # polygon per shape; drop empty exact duplicates.
        seen: dict[tuple, DiagramShape] = {}
        kept: list[DiagramShape] = []
        for shape in page.shapes:
            key = (round(shape.x, 1), round(shape.y, 1), round(shape.w, 1), round(shape.h, 1))
            twin = seen.get(key)
            if twin is not None and not shape.text and twin.text:
                continue
            if twin is not None and shape.text and not twin.text:
                kept.remove(twin)
            seen[key] = shape
            kept.append(shape)
        page.shapes = kept
        document.pages.append(page)
    if not document.pages:
        document.pages.append(DiagramPage(name="Page 1"))
    if stats["custom"]:
        report.append(f"{stats['custom']} custom shape(s) approximated to the nearest built-in kind.")
    if stats["groups"]:
        report.append(f"{stats['groups']} group(s) flattened on import.")
    if stats["free"]:
        report.append(f"{stats['free']} unglued line(s) imported as free connectors.")
    if stats["skipped"]:
        report.append(f"{stats['skipped']} element(s) skipped (images/frames are not imported).")
    report.insert(0, f"Imported {len(document.pages)} page(s), "
                     f"{sum(len(p.shapes) for p in document.pages)} shape(s), "
                     f"{sum(len(p.connectors) for p in document.pages)} connector(s) "
                     f"from {path.name}.")
    return document, report


def _import_page_shapes(page_el: ET.Element, page: DiagramPage, styles: _Styles,
                        report: list[str], stats: dict[str, int]) -> None:
    by_xml_id: dict[str, DiagramShape] = {}
    pending: list[ET.Element] = []

    def style_for(el: ET.Element) -> dict[str, str]:
        return styles.graphic_props(el.get(_q("draw", "style-name")))

    def add_shape(el: ET.Element, kind: str) -> DiagramShape:
        props = style_for(el)
        x = _len(el.get(_q("svg", "x")))
        y = _len(el.get(_q("svg", "y")))
        w = _len(el.get(_q("svg", "width")), 120.0)
        h = _len(el.get(_q("svg", "height")), 60.0)
        fill = props.get(_q("draw", "fill-color"), "#dae8fc")
        if props.get(_q("draw", "fill")) == "none":
            fill = "#ffffff"
        stroke = props.get(_q("svg", "stroke-color"), "#6c8ebf")
        if props.get(_q("svg", "stroke")) == "none":
            stroke = fill
        stroke_width = _len(props.get(_q("svg", "stroke-width")), 1.5)
        rotation = 0.0
        transform = el.get(_q("draw", "transform"), "")
        match = re.search(r"rotate\s*\(\s*(-?[0-9.]+)", transform)
        if match:
            rotation = math.degrees(float(match.group(1)))
        font_size, bold, text_color = 11.0, False, "#1a1a1a"
        first_p = next(el.iter(_q("text", "p")), None)
        if first_p is not None:
            pprops = styles.paragraph_props(first_p.get(_q("text", "style-name")))
            if pprops.get(_q("fo", "font-size")):
                font_size = _len(pprops[_q("fo", "font-size")], 11.0)
            bold = pprops.get(_q("fo", "font-weight")) == "bold"
            text_color = pprops.get(_q("fo", "color"), text_color)
        shape = DiagramShape(
            kind=kind, name=el.get(_q("draw", "name"), "") or kind,
            x=x, y=y, w=w, h=h, text=_text_of(el), fill=fill, stroke=stroke,
            stroke_width=stroke_width or 1.5, rotation=rotation,
            font_size=font_size, bold=bold, text_color=text_color,
            layer_id=page.layers[0].id if page.layers else None)
        page.shapes.append(shape)
        xml_id = el.get("{http://www.w3.org/XML/1998/namespace}id") or el.get(_q("draw", "id"))
        if xml_id:
            by_xml_id[xml_id] = shape
        return shape

    def polygon_kind(el: ET.Element) -> str:
        raw = el.get(_q("draw", "points"), "").replace(",", " ").split()
        try:
            nums = [float(v) for v in raw]
        except ValueError:
            return "rect"
        points = list(zip(nums[::2], nums[1::2]))
        if len(points) == 4:
            xs = [p[0] for p in points]
            ys = [p[1] for p in points]
            w, h = max(xs) - min(xs), max(ys) - min(ys)
            if w > 0 and h > 0:
                cx = min(xs) + w / 2
                top = max(points, key=lambda p: p[1])
                bottom = min(points, key=lambda p: p[1])
                if abs(top[0] - cx) < w * 0.06 and abs(bottom[0] - cx) < w * 0.06:
                    return "diamond"
        return "rect"

    def walk(parent: ET.Element, in_group: bool = False) -> None:
        for el in parent:
            tag = el.tag.rsplit("}", 1)[-1]
            ns = el.tag[1:].split("}")[0] if el.tag.startswith("{") else ""
            if ns != NS["draw"]:
                continue
            if tag == "g":
                stats["groups"] += 1
                before = len(page.shapes)
                walk(el, in_group=True)
                # Converter output wraps each Visio shape in a group whose
                # text lives in a sibling text frame: hand it to the shape.
                group_text = _text_of(el)
                if group_text:
                    for shape in page.shapes[before:]:
                        if not shape.text:
                            shape.text = group_text
                            break
            elif tag == "rect":
                props = style_for(el)
                kind = "rounded_rect" if _q("draw", "corner-radius") in props else "rect"
                add_shape(el, kind)
            elif tag == "ellipse":
                add_shape(el, "ellipse")
            elif tag == "custom-shape":
                geometry = el.find(_q("draw", "enhanced-geometry"))
                gtype = geometry.get(_q("draw", "type"), "") if geometry is not None else ""
                kind = _CUSTOM_KINDS.get(gtype, "rect")
                if gtype not in _CUSTOM_KINDS:
                    stats["custom"] += 1
                add_shape(el, kind)
            elif tag in ("connector", "line", "path"):
                pending.append(el)
            elif tag in ("polygon", "polyline"):
                stats["custom"] += 1
                add_shape(el, polygon_kind(el))
            elif tag == "frame":
                if in_group:
                    continue  # its text is recovered by the group handler
                if _text_of(el):
                    add_shape(el, "text")
                else:
                    stats["skipped"] += 1
            elif tag in ("image", "object", "text-box"):
                stats["skipped"] += 1
            else:
                stats["skipped"] += 1

    def path_endpoints(el: ET.Element):
        d = el.get(_q("svg", "d"), "")
        numbers = [float(v) for v in re.findall(r"-?[0-9]*\.?[0-9]+", d)]
        if len(numbers) < 4:
            return None
        view_box = el.get(_q("svg", "viewBox"), "").replace(",", " ").split()
        x = _len(el.get(_q("svg", "x")))
        y = _len(el.get(_q("svg", "y")))
        w = _len(el.get(_q("svg", "width")))
        h = _len(el.get(_q("svg", "height")))
        if len(view_box) == 4 and float(view_box[2]) > 0 and float(view_box[3]) > 0:
            vb_x, vb_y, vb_w, vb_h = (float(v) for v in view_box)
            sx, sy = w / vb_w, h / vb_h
        else:
            vb_x = vb_y = 0.0
            sx = sy = 72.0 / 2540.0  # raw 1/100 mm
        begin = (x + (numbers[0] - vb_x) * sx, y + (numbers[1] - vb_y) * sy)
        end = (x + (numbers[-2] - vb_x) * sx, y + (numbers[-1] - vb_y) * sy)
        return begin, end

    walk(page_el)
    for el in pending:
        tag = el.tag.rsplit("}", 1)[-1]
        label = _text_of(el)
        if tag == "path":
            endpoints = path_endpoints(el)
            if endpoints is not None:
                props = style_for(el)
                stats["free"] += 1
                page.connectors.append(Connector(
                    label=label, stroke=props.get(_q("svg", "stroke-color"), "#404040"),
                    stroke_width=_len(props.get(_q("svg", "stroke-width")), 1.2) or 1.2,
                    arrow_end=False, arrow_start=False,
                    source_point=endpoints[0], target_point=endpoints[1]))
                continue
        props = style_for(el)
        stroke = props.get(_q("svg", "stroke-color"), "#404040")
        stroke_width = _len(props.get(_q("svg", "stroke-width")), 1.2)
        if tag == "connector":
            source = by_xml_id.get(el.get(_q("draw", "start-shape"), ""))
            target = by_xml_id.get(el.get(_q("draw", "end-shape"), ""))
            ctype = el.get(_q("draw", "type"), "standard")
            kind = {"curve": "curved", "line": "straight"}.get(ctype, "right_angle")
            if source is not None and target is not None:
                page.connectors.append(Connector(
                    source_id=source.id, target_id=target.id, label=label, kind=kind,
                    stroke=stroke, stroke_width=stroke_width or 1.2,
                    arrow_end=props.get(_q("draw", "marker-end")) is not None,
                    arrow_start=props.get(_q("draw", "marker-start")) is not None))
                continue
        stats["free"] += 1
        page.connectors.append(Connector(
            label=label, stroke=stroke, stroke_width=stroke_width or 1.2,
            arrow_end=props.get(_q("draw", "marker-end")) is not None,
            arrow_start=props.get(_q("draw", "marker-start")) is not None,
            source_point=(_len(el.get(_q("svg", "x1"))), _len(el.get(_q("svg", "y1")))),
            target_point=(_len(el.get(_q("svg", "x2"))), _len(el.get(_q("svg", "y2"))))))
