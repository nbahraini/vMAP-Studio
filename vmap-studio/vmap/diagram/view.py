"""Diagram canvas: scene, shape/connector items, tools and undo commands.

Rendering is QGraphics-based (same stack as the mind-map canvas). Items are
bound to the pure-Python model in vmap.diagram.model; the scene keeps model
and items in sync, and every user edit goes through a QUndoCommand.
"""
from __future__ import annotations

import math
from typing import Callable, Optional

from PySide6.QtCore import QPointF, QRectF, Qt
from PySide6.QtGui import (QBrush, QColor, QFont, QPainter, QPainterPath,
                           QPainterPathStroker, QPen, QUndoCommand, QUndoStack)
from PySide6.QtWidgets import (QGraphicsItem, QGraphicsPathItem, QGraphicsRectItem,
                               QGraphicsScene, QGraphicsView, QInputDialog)

from vmap.diagram.model import (Connector, DiagramPage, DiagramShape, Master)
from vmap.i18n import tr

GRID = 10.0
MIN_SIZE = 12.0


def shape_path(kind: str, rect: QRectF) -> QPainterPath:
    """Original vector geometry for each shape kind, inside `rect`."""
    path = QPainterPath()
    x, y, w, h = rect.x(), rect.y(), rect.width(), rect.height()
    if kind == "rounded_rect":
        path.addRoundedRect(rect, 10, 10)
    elif kind == "terminator":
        path.addRoundedRect(rect, h / 2.0, h / 2.0)
    elif kind == "ellipse":
        path.addEllipse(rect)
    elif kind == "diamond":
        path.moveTo(x + w / 2, y)
        path.lineTo(x + w, y + h / 2)
        path.lineTo(x + w / 2, y + h)
        path.lineTo(x, y + h / 2)
        path.closeSubpath()
    elif kind == "parallelogram":
        off = min(18.0, w / 4)
        path.moveTo(x + off, y)
        path.lineTo(x + w, y)
        path.lineTo(x + w - off, y + h)
        path.lineTo(x, y + h)
        path.closeSubpath()
    elif kind == "hexagon":
        off = w / 4
        path.moveTo(x + off, y)
        path.lineTo(x + w - off, y)
        path.lineTo(x + w, y + h / 2)
        path.lineTo(x + w - off, y + h)
        path.lineTo(x + off, y + h)
        path.lineTo(x, y + h / 2)
        path.closeSubpath()
    elif kind == "triangle":
        path.moveTo(x + w / 2, y)
        path.lineTo(x + w, y + h)
        path.lineTo(x, y + h)
        path.closeSubpath()
    elif kind == "document":
        path.moveTo(x, y)
        path.lineTo(x + w, y)
        path.lineTo(x + w, y + h * 0.82)
        path.cubicTo(x + w * 0.66, y + h * 1.05, x + w * 0.33, y + h * 0.6, x, y + h * 0.82)
        path.closeSubpath()
    elif kind == "database":
        body = QPainterPath()
        body.moveTo(x, y + h * 0.14)
        body.lineTo(x, y + h * 0.86)
        body.arcTo(x, y + h * 0.72, w, h * 0.28, 180, 180)
        body.lineTo(x + w, y + h * 0.14)
        top = QPainterPath()
        top.addEllipse(x, y, w, h * 0.28)
        path = body.united(top)
    elif kind == "line":
        path.moveTo(x, y + h)
        path.lineTo(x + w, y)
    else:  # rect, text, unknown kinds fall back to a rectangle outline
        path.addRect(rect)
    return path


class _Handle(QGraphicsRectItem):
    """Corner resize handle, child of a ShapeItem."""

    SIZE = 9.0

    def __init__(self, parent: "ShapeItem", corner: str) -> None:
        super().__init__(-self.SIZE / 2, -self.SIZE / 2, self.SIZE, self.SIZE, parent)
        self.corner = corner
        self.setBrush(QBrush(QColor("#ffffff")))
        self.setPen(QPen(QColor("#2f7de1"), 1.2))
        self.setZValue(10)
        self.setAcceptedMouseButtons(Qt.MouseButton.LeftButton)
        self._start: Optional[QPointF] = None
        self._geom: Optional[tuple[float, float, float, float]] = None

    def mousePressEvent(self, event) -> None:
        self._start = event.scenePos()
        s = self.parentItem().model
        self._geom = (s.x, s.y, s.w, s.h)
        event.accept()

    def mouseMoveEvent(self, event) -> None:
        if self._start is None or self._geom is None:
            return
        dx, dy = event.scenePos().x() - self._start.x(), event.scenePos().y() - self._start.y()
        x, y, w, h = self._geom
        if "e" in self.corner:
            w = max(MIN_SIZE, w + dx)
        if "s" in self.corner:
            h = max(MIN_SIZE, h + dy)
        if "w" in self.corner:
            new_x = min(x + w - MIN_SIZE, x + dx)
            w, x = x + w - new_x, new_x
        if "n" in self.corner:
            new_y = min(y + h - MIN_SIZE, y + dy)
            h, y = y + h - new_y, new_y
        item = self.parentItem()
        item.model.x, item.model.y, item.model.w, item.model.h = x, y, w, h
        item.sync_from_model()
        item.scene().refresh_connectors()
        event.accept()

    def mouseReleaseEvent(self, event) -> None:
        if self._geom is not None:
            item = self.parentItem()
            s = item.model
            new = (s.x, s.y, s.w, s.h)
            if new != self._geom:
                item.scene().geometry_committed(item, self._geom, new)
        self._start = None
        self._geom = None
        event.accept()


class ShapeItem(QGraphicsItem):
    def __init__(self, shape: DiagramShape) -> None:
        super().__init__()
        self.model = shape
        self.setPos(shape.x, shape.y)
        self.setFlags(QGraphicsItem.GraphicsItemFlag.ItemIsSelectable
                      | QGraphicsItem.GraphicsItemFlag.ItemIsMovable
                      | QGraphicsItem.GraphicsItemFlag.ItemSendsGeometryChanges)
        self.setVisible(shape.visible)
        self._handles = {c: _Handle(self, c) for c in ("nw", "ne", "sw", "se")}
        for handle in self._handles.values():
            handle.setVisible(False)
        self._place_handles()

    def _place_handles(self) -> None:
        w, h = self.model.w, self.model.h
        positions = {"nw": (0, 0), "ne": (w, 0), "sw": (0, h), "se": (w, h)}
        for corner, (hx, hy) in positions.items():
            self._handles[corner].setPos(hx, hy)

    def boundingRect(self) -> QRectF:
        return QRectF(-3, -3, self.model.w + 6, self.model.h + 6)

    def sync_from_model(self) -> None:
        self.prepareGeometryChange()
        self.setPos(self.model.x, self.model.y)
        self.setVisible(self.model.visible)
        self._place_handles()
        self.update()

    def itemChange(self, change, value):
        if change == QGraphicsItem.GraphicsItemChange.ItemSelectedHasChanged:
            for handle in self._handles.values():
                handle.setVisible(bool(value) and not self.model.locked)
        if change == QGraphicsItem.GraphicsItemChange.ItemPositionHasChanged:
            self.model.x, self.model.y = value.x(), value.y()
            scene = self.scene()
            if scene is not None:
                scene.refresh_connectors()
        return super().itemChange(change, value)

    def paint(self, painter: QPainter, option, widget=None) -> None:
        s = self.model
        rect = QRectF(0, 0, s.w, s.h)
        path = shape_path(s.kind, rect)
        painter.setRenderHint(QPainter.RenderHint.Antialiasing)
        if s.kind != "text":
            painter.setBrush(QBrush(QColor(s.fill)))
            painter.setPen(QPen(QColor(s.stroke), s.stroke_width))
            painter.drawPath(path)
        if s.text:
            font = QFont()
            font.setPointSizeF(s.font_size)
            font.setBold(s.bold)
            painter.setFont(font)
            painter.setPen(QPen(QColor(s.text_color)))
            painter.drawText(rect.adjusted(6, 4, -6, -4),
                             Qt.AlignmentFlag.AlignCenter | Qt.TextFlag.TextWordWrap, s.text)
        if self.isSelected():
            painter.setBrush(Qt.BrushStyle.NoBrush)
            painter.setPen(QPen(QColor("#2f7de1"), 1.2, Qt.PenStyle.DashLine))
            painter.drawRect(rect)


class ConnectorItem(QGraphicsPathItem):
    def __init__(self, connector: Connector, page: DiagramPage) -> None:
        super().__init__()
        self.connector = connector
        self.page = page
        self.setFlag(QGraphicsItem.GraphicsItemFlag.ItemIsSelectable)
        self.refresh()

    def refresh(self) -> None:
        c = self.connector
        start, end = c.endpoints(self.page)
        points = [QPointF(*start)] + [QPointF(*p) for p in c.waypoints] + [QPointF(*end)]
        path = QPainterPath(points[0])
        if c.kind == "right_angle" and len(points) == 2:
            (x1, y1), (x2, y2) = start, end
            mid_x = (x1 + x2) / 2.0
            path.lineTo(mid_x, y1)
            path.lineTo(mid_x, y2)
            path.lineTo(x2, y2)
        elif c.kind == "curved" and len(points) == 2:
            (x1, y1), (x2, y2) = start, end
            bend = max(30.0, abs(x2 - x1) / 2.0)
            path.cubicTo(x1 + bend, y1, x2 - bend, y2, x2, y2)
        else:
            for point in points[1:]:
                path.lineTo(point)
        self.setPath(path)
        self.setPen(QPen(QColor(c.stroke), c.stroke_width))

    def paint(self, painter: QPainter, option, widget=None) -> None:
        super().paint(painter, option, widget)
        c = self.connector
        if not (c.arrow_end or c.arrow_start):
            return
        path = self.path()
        if path.length() <= 0:
            return
        painter.setPen(QPen(QColor(c.stroke), c.stroke_width))
        ends = ((True,) if c.arrow_end else ()) + ((False,) if c.arrow_start else ())
        for at_end in ends:
            t = 1.0 if at_end else 0.0
            point = path.pointAtPercent(t)
            angle = path.angleAtPercent(t)
            if not at_end:
                angle += 180.0
            radians = math.radians(-angle)
            for sign in (-1, 1):
                a = radians + math.pi + sign * 0.42
                tip = QPointF(point.x() + 11.0 * math.cos(a),
                              point.y() + 11.0 * math.sin(a))
                painter.drawLine(point, tip)

    def shape(self) -> QPainterPath:  # wider hit area for selection
        stroker = QPainterPathStroker()
        stroker.setWidth(10.0)
        return stroker.createStroke(self.path())


# ---------------------------------------------------------------- commands
class _SceneCommand(QUndoCommand):
    def __init__(self, scene: "DiagramScene", text: str) -> None:
        super().__init__(text)
        self.scene = scene


class AddShapeCommand(_SceneCommand):
    def __init__(self, scene, shape: DiagramShape) -> None:
        super().__init__(scene, tr("Add Shape"))
        self.shape = shape

    def redo(self) -> None:
        self.scene.add_shape(self.shape)

    def undo(self) -> None:
        self.scene.remove_shape(self.shape)


class AddConnectorCommand(_SceneCommand):
    def __init__(self, scene, connector: Connector) -> None:
        super().__init__(scene, tr("Add Connector"))
        self.connector = connector

    def redo(self) -> None:
        self.scene.add_connector(self.connector)

    def undo(self) -> None:
        self.scene.remove_connector(self.connector)


class DeleteSelectionCommand(_SceneCommand):
    def __init__(self, scene, shapes: list[DiagramShape], connectors: list[Connector]) -> None:
        super().__init__(scene, tr("Delete"))
        self.shapes = shapes
        self.connectors = connectors  # includes connectors attached to deleted shapes

    def redo(self) -> None:
        for connector in self.connectors:
            self.scene.remove_connector(connector)
        for shape in self.shapes:
            self.scene.remove_shape(shape, cascade=False)

    def undo(self) -> None:
        for shape in self.shapes:
            self.scene.add_shape(shape)
        for connector in self.connectors:
            self.scene.add_connector(connector)


class MoveShapesCommand(_SceneCommand):
    def __init__(self, scene, moves: list[tuple[DiagramShape, tuple, tuple]]) -> None:
        super().__init__(scene, tr("Move"))
        self.moves = moves

    def redo(self) -> None:
        for shape, _old, new in self.moves:
            self.scene.move_shape(shape, *new)

    def undo(self) -> None:
        for shape, old, _new in self.moves:
            self.scene.move_shape(shape, *old)


class ResizeShapeCommand(_SceneCommand):
    def __init__(self, scene, shape: DiagramShape, old: tuple, new: tuple) -> None:
        super().__init__(scene, tr("Resize"))
        self.shape, self.old, self.new = shape, old, new

    def _apply(self, geom: tuple) -> None:
        s = self.shape
        s.x, s.y, s.w, s.h = geom
        item = self.scene.shape_items.get(s.id)
        if item is not None:
            item.sync_from_model()
        self.scene.refresh_connectors()

    def redo(self) -> None:
        self._apply(self.new)

    def undo(self) -> None:
        self._apply(self.old)


class SetShapeTextCommand(_SceneCommand):
    def __init__(self, scene, shape: DiagramShape, new_text: str) -> None:
        super().__init__(scene, tr("Edit Text"))
        self.shape, self.new_text = shape, new_text
        self.old_text = shape.text

    def redo(self) -> None:
        self.shape.text = self.new_text
        item = self.scene.shape_items.get(self.shape.id)
        if item is not None:
            item.update()

    def undo(self) -> None:
        self.shape.text = self.old_text
        item = self.scene.shape_items.get(self.shape.id)
        if item is not None:
            item.update()


class SetShapeStyleCommand(_SceneCommand):
    def __init__(self, scene, shape: DiagramShape, key: str, new_value) -> None:
        super().__init__(scene, tr("Change Style"))
        self.shape, self.key, self.new_value = shape, key, new_value
        self.old_value = getattr(shape, key)

    def redo(self) -> None:
        setattr(self.shape, self.key, self.new_value)
        item = self.scene.shape_items.get(self.shape.id)
        if item is not None:
            item.sync_from_model()

    def undo(self) -> None:
        setattr(self.shape, self.key, self.old_value)
        item = self.scene.shape_items.get(self.shape.id)
        if item is not None:
            item.sync_from_model()


# ---------------------------------------------------------------- scene
class DiagramScene(QGraphicsScene):
    def __init__(self, page: DiagramPage, parent=None) -> None:
        super().__init__(parent)
        self.page = page
        self.shape_items: dict[str, ShapeItem] = {}
        self.connector_items: dict[str, ConnectorItem] = {}
        self.on_geometry_committed: Optional[Callable] = None
        self.on_changed: Optional[Callable] = None
        margin = 500.0
        self.setSceneRect(-margin, -margin, page.width + 2 * margin, page.height + 2 * margin)
        for shape in page.shapes:
            self._make_item(shape)
        for connector in page.connectors:
            self._make_connector_item(connector)
        self.refresh_connectors()

    # -- model <-> item synchronisation
    def _make_item(self, shape: DiagramShape) -> ShapeItem:
        item = ShapeItem(shape)
        layer = self.page.layer(shape.layer_id)
        if layer is not None:
            item.setVisible(shape.visible and layer.visible)
            item.setFlag(QGraphicsItem.GraphicsItemFlag.ItemIsMovable, not layer.locked)
        self.addItem(item)
        self.shape_items[shape.id] = item
        return item

    def _make_connector_item(self, connector: Connector) -> ConnectorItem:
        item = ConnectorItem(connector, self.page)
        item.setZValue(-1)
        self.addItem(item)
        self.connector_items[connector.id] = item
        return item

    def add_shape(self, shape: DiagramShape) -> None:
        if shape not in self.page.shapes:
            self.page.shapes.append(shape)
        self._make_item(shape)
        self._changed()

    def remove_shape(self, shape: DiagramShape, cascade: bool = True) -> None:
        if cascade:
            for connector in list(self.page.connectors):
                if connector.source_id == shape.id or connector.target_id == shape.id:
                    self.remove_connector(connector)
        if shape in self.page.shapes:
            self.page.shapes.remove(shape)
        item = self.shape_items.pop(shape.id, None)
        if item is not None:
            self.removeItem(item)
        self._changed()

    def add_connector(self, connector: Connector) -> None:
        if connector not in self.page.connectors:
            self.page.connectors.append(connector)
        self._make_connector_item(connector)
        self._changed()

    def remove_connector(self, connector: Connector) -> None:
        if connector in self.page.connectors:
            self.page.connectors.remove(connector)
        item = self.connector_items.pop(connector.id, None)
        if item is not None:
            self.removeItem(item)
        self._changed()

    def move_shape(self, shape: DiagramShape, x: float, y: float) -> None:
        shape.x, shape.y = x, y
        item = self.shape_items.get(shape.id)
        if item is not None:
            item.sync_from_model()
        self.refresh_connectors()

    def refresh_connectors(self) -> None:
        for item in self.connector_items.values():
            item.refresh()

    def geometry_committed(self, item: ShapeItem, old: tuple, new: tuple) -> None:
        if self.on_geometry_committed is not None:
            self.on_geometry_committed(item.model, old, new)

    def _changed(self) -> None:
        if self.on_changed is not None:
            self.on_changed()

    # -- background: page sheet + grid
    def drawBackground(self, painter: QPainter, rect: QRectF) -> None:
        painter.fillRect(rect, QColor("#9a9a9a"))
        page_rect = QRectF(0, 0, self.page.width, self.page.height)
        painter.fillRect(page_rect, QColor(self.page.background))
        painter.setPen(QPen(QColor("#c8c8c8"), 0.5))
        grid = GRID * 5
        left = max(0.0, rect.left())
        top = max(0.0, rect.top())
        x = left - (left % grid)
        while x < min(rect.right(), self.page.width):
            painter.drawLine(QPointF(x, max(0.0, rect.top())), QPointF(x, min(rect.bottom(), self.page.height)))
            x += grid
        y = top - (top % grid)
        while y < min(rect.bottom(), self.page.height):
            painter.drawLine(QPointF(max(0.0, rect.left()), y), QPointF(min(rect.right(), self.page.width), y))
            y += grid
        painter.setPen(QPen(QColor("#666666"), 1.2))
        painter.drawRect(page_rect)


# ---------------------------------------------------------------- view
class DiagramView(QGraphicsView):
    """Canvas with tools: select / shape placement / text / connector."""

    def __init__(self, scene: DiagramScene, stack: QUndoStack, parent=None) -> None:
        super().__init__(scene, parent)
        self.stack = stack
        self.tool = "select"
        self._pending_master: Optional[Master] = None
        self._pending_kind: Optional[str] = None
        self._connector_source: Optional[DiagramShape] = None
        self.connector_kind = "straight"
        self._press_positions: dict[str, tuple[float, float]] = {}
        self.setRenderHint(QPainter.RenderHint.Antialiasing)
        self.setDragMode(QGraphicsView.DragMode.RubberBandDrag)
        self.setTransformationAnchor(QGraphicsView.ViewportAnchor.AnchorUnderMouse)
        scene.on_geometry_committed = self._on_geometry_committed

    # -- tools
    def set_tool(self, tool: str, master: Optional[Master] = None, kind: Optional[str] = None) -> None:
        self.tool = tool
        self._pending_master = master
        self._pending_kind = kind
        self._connector_source = None
        self.setDragMode(QGraphicsView.DragMode.NoDrag if tool != "select"
                         else QGraphicsView.DragMode.RubberBandDrag)
        self.viewport().setCursor(Qt.CursorShape.CrossCursor if tool != "select"
                                  else Qt.CursorShape.ArrowCursor)

    def zoom_factor(self) -> float:
        return self.transform().m11()

    def set_zoom(self, factor: float) -> None:
        factor = max(0.1, min(6.0, factor))
        current = self.zoom_factor()
        if current > 0:
            self.scale(factor / current, factor / current)

    def fit_page(self) -> None:
        page = self.scene().page
        self.fitInView(QRectF(0, 0, page.width, page.height), Qt.AspectRatioMode.KeepAspectRatio)

    # -- editing helpers
    def selected_shapes(self) -> list[DiagramShape]:
        return [item.model for item in self.scene().selectedItems() if isinstance(item, ShapeItem)]

    def _on_geometry_committed(self, shape: DiagramShape, old: tuple, new: tuple) -> None:
        self.stack.push(ResizeShapeCommand(self.scene(), shape, old, new))

    def delete_selection(self) -> None:
        scene = self.scene()
        shapes = self.selected_shapes()
        connectors = [item.connector for item in scene.selectedItems()
                      if isinstance(item, ConnectorItem)]
        attached = [c for c in scene.page.connectors
                    if c.source_id in {s.id for s in shapes} or c.target_id in {s.id for s in shapes}]
        all_connectors = list({c.id: c for c in connectors + attached}.values())
        if shapes or all_connectors:
            self.stack.push(DeleteSelectionCommand(scene, shapes, all_connectors))

    # -- mouse
    def mousePressEvent(self, event) -> None:
        scene_pos = self.mapToScene(event.pos())
        if event.button() == Qt.MouseButton.LeftButton and self.tool in ("shape", "text"):
            self._place_shape(scene_pos)
            event.accept()
            return
        if event.button() == Qt.MouseButton.LeftButton and self.tool == "connector":
            self._connector_click(scene_pos)
            event.accept()
            return
        super().mousePressEvent(event)
        if event.button() == Qt.MouseButton.LeftButton:
            # capture after Qt applies the click selection; positions only
            # change during the drag that follows, so these are pre-drag values
            self._press_positions = {item.model.id: (item.model.x, item.model.y)
                                     for item in self.scene().selectedItems()
                                     if isinstance(item, ShapeItem)}

    def mouseReleaseEvent(self, event) -> None:
        super().mouseReleaseEvent(event)
        if event.button() == Qt.MouseButton.LeftButton and self._press_positions:
            moves = []
            for item in self.scene().selectedItems():
                if isinstance(item, ShapeItem) and item.model.id in self._press_positions:
                    old = self._press_positions[item.model.id]
                    new = (item.model.x, item.model.y)
                    if old != new:
                        moves.append((item.model, old, new))
            self._press_positions = {}
            if moves:
                # positions already applied by dragging; push records them for undo
                command = MoveShapesCommand(self.scene(), moves)
                command.setObsolete(False)
                self.stack.push(command)

    def _place_shape(self, pos: QPointF) -> None:
        master = self._pending_master
        kind = self._pending_kind or (master.kind if master else "rect")
        w = master.width if master else 120.0
        h = master.height if master else 60.0
        shape = DiagramShape(kind=kind, x=pos.x() - w / 2, y=pos.y() - h / 2, w=w, h=h,
                             fill=master.fill if master else "#dae8fc",
                             stroke=master.stroke if master else "#6c8ebf",
                             text="" if kind != "text" else "Text",
                             name=master.name if master else "",
                             master_id=master.id if master else None,
                             layer_id=self.scene().page.layers[0].id if self.scene().page.layers else None)
        self.stack.push(AddShapeCommand(self.scene(), shape))
        self.set_tool("select")
        item = self.scene().shape_items.get(shape.id)
        if item is not None:
            self.scene().clearSelection()
            item.setSelected(True)

    def _connector_click(self, pos: QPointF) -> None:
        scene = self.scene()
        target_item = next((i for i in scene.items(pos) if isinstance(i, ShapeItem)), None)
        if target_item is None:
            self._connector_source = None
            return
        if self._connector_source is None:
            self._connector_source = target_item.model
            target_item.setSelected(True)
            return
        if target_item.model is not self._connector_source:
            connector = Connector(kind=self.connector_kind,
                                  source_id=self._connector_source.id,
                                  target_id=target_item.model.id)
            self.stack.push(AddConnectorCommand(scene, connector))
        self._connector_source = None
        self.set_tool("select")

    def wheelEvent(self, event) -> None:
        factor = 1.15 if event.angleDelta().y() > 0 else 1 / 1.15
        self.set_zoom(self.zoom_factor() * factor)
        event.accept()

    def keyPressEvent(self, event) -> None:
        if event.key() == Qt.Key.Key_Delete:
            self.delete_selection()
            event.accept()
            return
        super().keyPressEvent(event)

    def mouseDoubleClickEvent(self, event) -> None:
        scene_pos = self.mapToScene(event.pos())
        item = next((i for i in self.scene().items(scene_pos) if isinstance(i, ShapeItem)), None)
        if item is not None:
            text, ok = QInputDialog.getMultiLineText(self, tr("Edit Text"), tr("Text:"),
                                                     item.model.text)
            if ok and text != item.model.text:
                self.stack.push(SetShapeTextCommand(self.scene(), item.model, text))
            event.accept()
            return
        super().mouseDoubleClickEvent(event)
