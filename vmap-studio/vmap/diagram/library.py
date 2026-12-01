"""Built-in shape libraries.

All geometry is original vector geometry authored for this project (see the
licensing register in docs/diagram-module-design.md). Vendor stencil packs
are never bundled; users import their own (VSSX/SVG) in later phases.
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

_PALETTES = {"Basic Shapes": ("#dae8fc", "#6c8ebf"),
             "Flowchart": ("#d5e8d4", "#82b366")}


def builtin_masters() -> list[Master]:
    """The built-in stencil: Basic Shapes + Flowchart categories."""
    masters: list[Master] = []
    for category, entries in (("Basic Shapes", _BASIC), ("Flowchart", _FLOWCHART)):
        fill, stroke = _PALETTES[category]
        for name, kind, w, h in entries:
            masters.append(Master(id=f"builtin-{category}-{kind}-{name}".replace(" ", "-").lower(),
                                  name=name, kind=kind, width=w, height=h,
                                  fill=fill, stroke=stroke, category=category))
    return masters


def categories(masters: list[Master]) -> list[str]:
    seen: list[str] = []
    for m in masters:
        if m.category not in seen:
            seen.append(m.category)
    return seen
