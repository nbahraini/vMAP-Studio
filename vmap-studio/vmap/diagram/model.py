"""Diagram document model (pure Python, Qt-free, JSON-serialisable).

Units are points (1/72 inch); the page origin is top-left with y growing
downwards (the VSDX adapter converts to Visio's y-up inches). Z-order is
list order inside a page. Connectors attach to shapes by id and resolve
their endpoints from the shapes' anchor points, so they follow shapes
when shapes move or resize.
"""
from __future__ import annotations

import uuid
from dataclasses import dataclass, field
from typing import Any, Optional

SCHEMA = 1

SHAPE_KINDS = ("rect", "rounded_rect", "ellipse", "diamond", "parallelogram",
               "terminator", "hexagon", "triangle", "document", "database",
               "envelope", "note", "text", "line", "svg")
CONNECTOR_KINDS = ("straight", "right_angle", "curved")

# A4 portrait in points; pages default to A4 landscape.
PAGE_SIZES = {"A4": (595.0, 842.0), "Letter": (612.0, 792.0), "A3": (842.0, 1191.0)}


def _uid() -> str:
    return uuid.uuid4().hex[:16]


@dataclass
class Layer:
    id: str = field(default_factory=_uid)
    name: str = "Layer 1"
    visible: bool = True
    locked: bool = False

    def to_dict(self) -> dict[str, Any]:
        return {"id": self.id, "name": self.name, "visible": self.visible,
                "locked": self.locked}

    @classmethod
    def from_dict(cls, d: dict[str, Any]) -> "Layer":
        return cls(id=d.get("id") or _uid(), name=d.get("name", "Layer 1"),
                   visible=bool(d.get("visible", True)), locked=bool(d.get("locked", False)))


@dataclass
class Master:
    """A reusable shape definition (built-in stencil entry or Visio master).

    When `svg` is non-empty the master is artwork-backed: placing it creates
    an "svg" shape carrying that artwork. `extras` preserves source data
    (e.g. the original Visio master XML) for fidelity.
    """
    id: str = field(default_factory=_uid)
    name: str = ""
    kind: str = "rect"
    width: float = 120.0
    height: float = 60.0
    fill: str = "#dae8fc"
    stroke: str = "#6c8ebf"
    stroke_width: float = 1.5
    category: str = ""
    svg: str = ""
    extras: dict[str, Any] = field(default_factory=dict)

    def to_dict(self) -> dict[str, Any]:
        return {"id": self.id, "name": self.name, "kind": self.kind,
                "width": self.width, "height": self.height, "fill": self.fill,
                "stroke": self.stroke, "stroke_width": self.stroke_width,
                "category": self.category, "svg": self.svg, "extras": self.extras}

    @classmethod
    def from_dict(cls, d: dict[str, Any]) -> "Master":
        return cls(id=d.get("id") or _uid(), name=d.get("name", ""), kind=d.get("kind", "rect"),
                   width=float(d.get("width", 120.0)), height=float(d.get("height", 60.0)),
                   fill=d.get("fill", "#dae8fc"), stroke=d.get("stroke", "#6c8ebf"),
                   stroke_width=float(d.get("stroke_width", 1.5)),
                   category=d.get("category", ""), svg=d.get("svg", ""),
                   extras=d.get("extras", {}))


@dataclass
class DiagramShape:
    id: str = field(default_factory=_uid)
    name: str = ""
    kind: str = "rect"
    x: float = 0.0
    y: float = 0.0
    w: float = 120.0
    h: float = 60.0
    rotation: float = 0.0
    flip_h: bool = False
    flip_v: bool = False
    fill: str = "#dae8fc"
    stroke: str = "#6c8ebf"
    stroke_width: float = 1.5
    text: str = ""
    font_size: float = 11.0
    bold: bool = False
    text_color: str = "#1a1a1a"
    layer_id: Optional[str] = None
    master_id: Optional[str] = None
    group_id: Optional[str] = None
    locked: bool = False
    visible: bool = True
    properties: dict[str, Any] = field(default_factory=dict)   # custom shape data
    extras: dict[str, Any] = field(default_factory=dict)       # preserved unknown data
    data_link: Optional[dict[str, Any]] = None                 # {"dataset": name, "key": value}

    def anchor(self, side: str) -> tuple[float, float]:
        """Absolute position of a side's anchor point (center of that side)."""
        cx, cy = self.x + self.w / 2.0, self.y + self.h / 2.0
        return {"center": (cx, cy), "n": (cx, self.y), "s": (cx, self.y + self.h),
                "w": (self.x, cy), "e": (self.x + self.w, cy)}[side]

    def best_anchor(self, toward: tuple[float, float]) -> tuple[float, float]:
        """The side anchor facing a target point (used for dynamic glue)."""
        cx, cy = self.x + self.w / 2.0, self.y + self.h / 2.0
        dx, dy = toward[0] - cx, toward[1] - cy
        if abs(dx) >= abs(dy):
            return self.anchor("e" if dx >= 0 else "w")
        return self.anchor("s" if dy >= 0 else "n")

    def to_dict(self) -> dict[str, Any]:
        return {"id": self.id, "name": self.name, "kind": self.kind, "x": self.x,
                "y": self.y, "w": self.w, "h": self.h, "rotation": self.rotation,
                "flip_h": self.flip_h, "flip_v": self.flip_v, "fill": self.fill,
                "stroke": self.stroke, "stroke_width": self.stroke_width,
                "text": self.text, "font_size": self.font_size, "bold": self.bold,
                "text_color": self.text_color, "layer_id": self.layer_id,
                "master_id": self.master_id, "group_id": self.group_id,
                "locked": self.locked, "visible": self.visible,
                "properties": self.properties, "extras": self.extras,
                "data_link": self.data_link}

    @classmethod
    def from_dict(cls, d: dict[str, Any]) -> "DiagramShape":
        known = {f for f in cls.__dataclass_fields__}
        values = {k: v for k, v in d.items() if k in known and k != "id"}
        shape = cls(id=d.get("id") or _uid(), **values)
        return shape


@dataclass
class Connector:
    id: str = field(default_factory=_uid)
    name: str = ""
    kind: str = "straight"
    source_id: Optional[str] = None
    target_id: Optional[str] = None
    source_point: tuple[float, float] = (0.0, 0.0)   # fallback when unglued
    target_point: tuple[float, float] = (0.0, 0.0)
    waypoints: list[tuple[float, float]] = field(default_factory=list)
    label: str = ""
    stroke: str = "#404040"
    stroke_width: float = 1.5
    arrow_end: bool = True
    arrow_start: bool = False
    layer_id: Optional[str] = None
    properties: dict[str, Any] = field(default_factory=dict)
    extras: dict[str, Any] = field(default_factory=dict)

    def endpoints(self, page: "DiagramPage") -> tuple[tuple[float, float], tuple[float, float]]:
        """Resolve (start, end); glued ends follow their shapes dynamically."""
        start, end = tuple(self.source_point), tuple(self.target_point)
        source = page.shape(self.source_id) if self.source_id else None
        target = page.shape(self.target_id) if self.target_id else None
        if target is not None:
            end = target.best_anchor(start if source is None else
                                     source.anchor("center"))
        if source is not None:
            start = source.best_anchor(end)
        return start, end

    def to_dict(self) -> dict[str, Any]:
        return {"id": self.id, "name": self.name, "kind": self.kind,
                "source_id": self.source_id, "target_id": self.target_id,
                "source_point": list(self.source_point),
                "target_point": list(self.target_point),
                "waypoints": [list(p) for p in self.waypoints], "label": self.label,
                "stroke": self.stroke, "stroke_width": self.stroke_width,
                "arrow_end": self.arrow_end, "arrow_start": self.arrow_start,
                "layer_id": self.layer_id, "properties": self.properties,
                "extras": self.extras}

    @classmethod
    def from_dict(cls, d: dict[str, Any]) -> "Connector":
        return cls(id=d.get("id") or _uid(), name=d.get("name", ""),
                   kind=d.get("kind", "straight"), source_id=d.get("source_id"),
                   target_id=d.get("target_id"),
                   source_point=tuple(d.get("source_point", (0.0, 0.0))),
                   target_point=tuple(d.get("target_point", (0.0, 0.0))),
                   waypoints=[tuple(p) for p in d.get("waypoints", [])],
                   label=d.get("label", ""), stroke=d.get("stroke", "#404040"),
                   stroke_width=float(d.get("stroke_width", 1.5)),
                   arrow_end=bool(d.get("arrow_end", True)),
                   arrow_start=bool(d.get("arrow_start", False)),
                   layer_id=d.get("layer_id"), properties=d.get("properties", {}),
                   extras=d.get("extras", {}))


@dataclass
class DiagramPage:
    id: str = field(default_factory=_uid)
    name: str = "Page 1"
    width: float = 842.0    # A4 landscape
    height: float = 595.0
    background: str = "#ffffff"
    layers: list[Layer] = field(default_factory=list)
    shapes: list[DiagramShape] = field(default_factory=list)
    connectors: list[Connector] = field(default_factory=list)

    def __post_init__(self) -> None:
        if not self.layers:
            self.layers = [Layer()]

    def shape(self, shape_id: Optional[str]) -> Optional[DiagramShape]:
        if not shape_id:
            return None
        return next((s for s in self.shapes if s.id == shape_id), None)

    def layer(self, layer_id: Optional[str]) -> Optional[Layer]:
        return next((l for l in self.layers if l.id == layer_id), None)

    def to_dict(self) -> dict[str, Any]:
        return {"id": self.id, "name": self.name, "width": self.width,
                "height": self.height, "background": self.background,
                "layers": [l.to_dict() for l in self.layers],
                "shapes": [s.to_dict() for s in self.shapes],
                "connectors": [c.to_dict() for c in self.connectors]}

    @classmethod
    def from_dict(cls, d: dict[str, Any]) -> "DiagramPage":
        page = cls(id=d.get("id") or _uid(), name=d.get("name", "Page 1"),
                   width=float(d.get("width", 842.0)), height=float(d.get("height", 595.0)),
                   background=d.get("background", "#ffffff"),
                   layers=[Layer.from_dict(l) for l in d.get("layers", [])],
                   shapes=[DiagramShape.from_dict(s) for s in d.get("shapes", [])],
                   connectors=[Connector.from_dict(c) for c in d.get("connectors", [])])
        return page


@dataclass
class DiagramDocument:
    id: str = field(default_factory=_uid)
    title: str = "Untitled Diagram"
    pages: list[DiagramPage] = field(default_factory=list)
    masters: list[Master] = field(default_factory=list)
    metadata: dict[str, Any] = field(default_factory=dict)
    datasets: list[dict[str, Any]] = field(default_factory=list)  # see diagram/data.py
    data_graphics: dict[str, Any] = field(default_factory=dict)   # active data-graphics rule

    def __post_init__(self) -> None:
        if not self.pages:
            self.pages = [DiagramPage()]

    @property
    def page(self) -> DiagramPage:
        return self.pages[0]

    def to_dict(self) -> dict[str, Any]:
        return {"schema": SCHEMA, "id": self.id, "title": self.title,
                "pages": [p.to_dict() for p in self.pages],
                "masters": [m.to_dict() for m in self.masters],
                "metadata": self.metadata,
                "datasets": self.datasets, "data_graphics": self.data_graphics}

    @classmethod
    def from_dict(cls, d: dict[str, Any]) -> "DiagramDocument":
        if int(d.get("schema", 0)) > SCHEMA:
            raise ValueError(f"diagram schema {d.get('schema')} is newer than supported {SCHEMA}")
        return cls(id=d.get("id") or _uid(), title=d.get("title", "Untitled Diagram"),
                   pages=[DiagramPage.from_dict(p) for p in d.get("pages", [])],
                   masters=[Master.from_dict(m) for m in d.get("masters", [])],
                   metadata=d.get("metadata", {}),
                   datasets=d.get("datasets", []),
                   data_graphics=d.get("data_graphics", {}))
