"""Diagramming module: free-form diagram document model, canvas and (later)
Visio interoperability. Independent of the mind-map core; see
docs/diagram-module-design.md for the architecture and roadmap."""
from vmap.diagram.model import (Connector, DiagramDocument, DiagramPage,
                                DiagramShape, Layer, Master)

__all__ = ["Connector", "DiagramDocument", "DiagramPage", "DiagramShape",
           "Layer", "Master"]
