"""Built-in shape libraries.

All geometry is original vector geometry authored for this project (see the
licensing register in docs/diagram-module-design.md). Icon-style masters are
original inline SVG artwork. Vendor stencil packs are never bundled; users
import their own (VSSX/SVG).
"""
from __future__ import annotations

from vmap.diagram.model import Master

_BASIC = [
    ("Rectangle", "rect", 120.0, 60.0),
    ("Rounded Rectangle", "rounded_rect", 120.0, 60.0),
    ("Ellipse", "ellipse", 110.0, 70.0),
    ("Diamond", "diamond", 110.0, 80.0),
    ("Parallelogram", "parallelogram", 130.0, 60.0),
    ("Hexagon", "hexagon", 130.0, 60.0),
    ("Triangle", "triangle", 100.0, 80.0),
    ("Text Box", "text", 120.0, 40.0),
]

_FLOWCHART = [
    ("Process", "rect", 130.0, 60.0),
    ("Decision", "diamond", 120.0, 80.0),
    ("Terminator", "terminator", 130.0, 50.0),
    ("Document", "document", 120.0, 70.0),
    ("Data", "parallelogram", 130.0, 60.0),
    ("Database", "database", 90.0, 80.0),
    ("Preparation", "hexagon", 140.0, 60.0),
]

# (name, kind, w, h, stroke_width)
_BPMN = [
    ("Start Event", "ellipse", 46.0, 46.0, 1.5),
    ("End Event", "ellipse", 46.0, 46.0, 4.0),
    ("Task", "rounded_rect", 120.0, 70.0, 1.5),
    ("Gateway", "diamond", 58.0, 58.0, 1.5),
    ("Data Object", "document", 70.0, 90.0, 1.5),
    ("Data Store", "database", 90.0, 70.0, 1.5),
    ("Pool", "rect", 520.0, 170.0, 1.5),
    ("Lane", "rect", 520.0, 85.0, 1.0),
    ("Message", "envelope", 95.0, 60.0, 1.5),
    ("Annotation", "note", 105.0, 60.0, 1.5),
]


def _svg(body: str, view_box: str = "0 0 100 80") -> str:
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{view_box}">'
            f'<g fill="#eef3fa" stroke="#40506b" stroke-width="3">{body}</g></svg>')


_SVG_ART = {
    "uml_class": _svg('<rect x="4" y="4" width="92" height="72"/>'
                      '<line x1="4" y1="28" x2="96" y2="28"/><line x1="4" y1="52" x2="96" y2="52"/>',
                      "0 0 100 80"),
    "actor": _svg('<circle cx="50" cy="14" r="10"/><line x1="50" y1="24" x2="50" y2="52"/>'
                  '<line x1="28" y1="36" x2="72" y2="36"/><line x1="50" y1="52" x2="32" y2="76"/>'
                  '<line x1="50" y1="52" x2="68" y2="76"/>', "0 0 100 80"),
    "component": _svg('<rect x="18" y="10" width="78" height="60"/>'
                      '<rect x="6" y="20" width="18" height="10" fill="#eef3fa"/>'
                      '<rect x="6" y="42" width="18" height="10" fill="#eef3fa"/>', "0 0 100 80"),
    "package": _svg('<path d="M4 22 L38 22 L46 10 L96 10 L96 74 L4 74 Z"/>'
                    '<line x1="4" y1="22" x2="96" y2="22"/>', "0 0 100 80"),
    "server": _svg('<rect x="26" y="4" width="48" height="92"/>'
                   '<line x1="26" y1="34" x2="74" y2="34"/><line x1="26" y1="64" x2="74" y2="64"/>'
                   '<circle cx="34" cy="19" r="3" fill="#40506b"/><circle cx="34" cy="49" r="3" fill="#40506b"/>'
                   '<circle cx="34" cy="79" r="3" fill="#40506b"/>', "0 0 100 100"),
    "router": _svg('<circle cx="50" cy="50" r="44"/>'
                   '<line x1="22" y1="50" x2="78" y2="50"/><line x1="50" y1="22" x2="50" y2="78"/>'
                   '<path d="M70 42 L80 50 L70 58" fill="none"/><path d="M30 42 L20 50 L30 58" fill="none"/>',
                   "0 0 100 100"),
    "switch": _svg('<rect x="4" y="24" width="92" height="34"/>'
                   '<path d="M18 34 L30 34 M26 28 L30 34 L26 40" fill="none"/>'
                   '<path d="M82 48 L70 48 M74 42 L70 48 L74 54" fill="none"/>'
                   '<path d="M18 48 L30 48 M26 42 L30 48 L26 54" fill="none"/>'
                   '<path d="M82 34 L70 34 M74 28 L70 34 L74 40" fill="none"/>', "0 0 100 80"),
    "cloud": _svg('<path d="M30 62 a14 12 0 1 1 4-22 a18 14 0 0 1 32-4 a13 11 0 1 1 6 26 Z"/>',
                  "0 0 100 80"),
    "firewall": _svg('<rect x="8" y="12" width="84" height="58"/>'
                     '<line x1="8" y1="31" x2="92" y2="31"/><line x1="8" y1="50" x2="92" y2="50"/>'
                     '<line x1="36" y1="12" x2="36" y2="31"/><line x1="64" y1="12" x2="64" y2="31"/>'
                     '<line x1="50" y1="31" x2="50" y2="50"/><line x1="36" y1="50" x2="36" y2="70"/>'
                     '<line x1="64" y1="50" x2="64" y2="70"/>', "0 0 100 80"),
    "workstation": _svg('<rect x="10" y="8" width="80" height="50"/>'
                        '<line x1="50" y1="58" x2="50" y2="68"/><line x1="32" y1="70" x2="68" y2="70"/>',
                        "0 0 100 80"),
}

# (name, svg_key, w, h)
_UML_SVG = [("Class", "uml_class", 140.0, 105.0), ("Actor", "actor", 55.0, 95.0),
            ("Component", "component", 120.0, 85.0), ("Package", "package", 125.0, 95.0)]
_UML_KIND = [("Interface", "ellipse", 95.0, 50.0), ("Use Case", "ellipse", 135.0, 62.0),
             ("Object", "rect", 120.0, 52.0), ("Note", "note", 105.0, 70.0)]
_NETWORK_SVG = [("Server", "server", 75.0, 110.0), ("Router", "router", 90.0, 90.0),
                ("Switch", "switch", 115.0, 62.0), ("Cloud", "cloud", 130.0, 82.0),
                ("Firewall", "firewall", 105.0, 82.0), ("Workstation", "workstation", 110.0, 82.0)]
_ERD_KIND = [("Entity", "rect", 135.0, 55.0), ("Relationship", "diamond", 115.0, 62.0),
             ("Attribute", "ellipse", 98.0, 46.0)]
_ERD_SVG = [("Table", "uml_class", 140.0, 105.0)]

_PALETTES = {"Basic Shapes": ("#dae8fc", "#6c8ebf"),
             "Flowchart": ("#d5e8d4", "#82b366"),
             "BPMN": ("#fff2cc", "#d6b656"),
             "UML": ("#e1d5e7", "#9673a6"),
             "Network": ("#dae8fc", "#6c8ebf"),
             "ERD": ("#f8cecc", "#b85450")}


def builtin_masters() -> list[Master]:
    """The built-in stencil: Basic, Flowchart, BPMN, UML, Network and ERD."""
    masters: list[Master] = []

    def add(category: str, name: str, kind: str, w: float, h: float,
            stroke_width: float = 1.5, svg: str = "") -> None:
        fill, stroke = _PALETTES[category]
        masters.append(Master(
            id=f"builtin-{category}-{name}".replace(" ", "-").lower(),
            name=name, kind=kind, width=w, height=h, fill=fill, stroke=stroke,
            stroke_width=stroke_width, category=category, svg=svg))

    for name, kind, w, h in _BASIC:
        add("Basic Shapes", name, kind, w, h)
    for name, kind, w, h in _FLOWCHART:
        add("Flowchart", name, kind, w, h)
    for name, kind, w, h, sw in _BPMN:
        add("BPMN", name, kind, w, h, sw)
    for name, key, w, h in _UML_SVG:
        add("UML", name, "rect", w, h, svg=_SVG_ART[key])
    for name, kind, w, h in _UML_KIND:
        add("UML", name, kind, w, h)
    for name, key, w, h in _NETWORK_SVG:
        add("Network", name, "rect", w, h, svg=_SVG_ART[key])
    add("Network", "Database", "database", 90.0, 80.0)
    for name, kind, w, h in _ERD_KIND:
        add("ERD", name, kind, w, h)
    for name, key, w, h in _ERD_SVG:
        add("ERD", name, "rect", w, h, svg=_SVG_ART[key])
    return masters


def categories(masters: list[Master]) -> list[str]:
    seen: list[str] = []
    for m in masters:
        if m.category not in seen:
            seen.append(m.category)
    return seen
