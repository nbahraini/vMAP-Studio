"""Diagram editor window: stencil palette, canvas, properties, pages.

Phase 1 scope (see docs/diagram-module-design.md): basic shapes and
flowchart stencil, straight/right-angle/curved connectors that stay glued
to shapes, layers in the model, multi-page documents, undo/redo, and
native .vdiag.json save/load. VSDX arrives in Phase 4.
"""
from __future__ import annotations

import json
from pathlib import Path
from typing import Optional

from PySide6.QtCore import QByteArray, QRectF, QSize, Qt
from PySide6.QtGui import QAction, QColor, QPainter, QUndoStack
from PySide6.QtSvg import QSvgGenerator, QSvgRenderer
from PySide6.QtWidgets import (QColorDialog, QComboBox, QDockWidget, QFileDialog,
                               QHBoxLayout, QInputDialog, QLabel, QListWidget,
                               QListWidgetItem, QMainWindow, QMessageBox,
                               QPlainTextEdit, QPushButton, QSpinBox, QToolBar,
                               QVBoxLayout, QWidget)

from vmap.diagram.library import builtin_masters, categories
from vmap.diagram.model import DiagramDocument, DiagramPage, Master
from vmap.diagram.view import (DiagramScene, DiagramView, SetShapeStyleCommand,
                               SetShapeTextCommand)
from vmap.i18n import tr

YES = QMessageBox.StandardButton.Yes


class DiagramWindow(QMainWindow):
    def __init__(self, ctx=None, parent=None) -> None:
        super().__init__(parent)
        self.ctx = ctx
        self.document = DiagramDocument()
        self.masters: list[Master] = builtin_masters()
        self.document.masters = list(self.masters)
        self.stack = QUndoStack(self)
        self.path: Optional[Path] = None
        self._page_index = 0
        self._snap_enabled = True
        self.scene = DiagramScene(self.document.pages[0], self)
        self.view = DiagramView(self.scene, self.stack, self)
        self._attach_scene(self.scene, initial=True)
        self.stack.indexChanged.connect(self._on_stack_index_changed)
        self._build_ui()
        self._update_title()
        self.resize(1280, 840)
        self._fitted = False

    def showEvent(self, event) -> None:
        super().showEvent(event)
        if not self._fitted:
            self._fitted = True
            self.view.fit_page()

    def _attach_scene(self, scene: DiagramScene, initial: bool = False) -> None:
        """Wire a (new) scene into the view with all callbacks."""
        scene.on_changed = self._on_scene_changed
        scene.on_geometry_committed = self.view._on_geometry_committed
        scene.snap_enabled = self._snap_enabled
        scene.selectionChanged.connect(self._sync_properties)
        if not initial:
            self.view.setScene(scene)
        if hasattr(self, "layers_list"):
            self._refresh_layers()
            self._refresh_layer_box()

    def _reload_scene(self) -> None:
        self.scene = DiagramScene(self.document.pages[self._page_index], self)
        self._attach_scene(self.scene)
        self.view.fit_page()

    # ------------------------------------------------------------------ UI
    def _build_ui(self) -> None:
        self.setCentralWidget(self.view)
        toolbar = QToolBar(tr("Diagram Tools"), self)
        self.addToolBar(toolbar)

        def action(text, slot, shortcut=None):
            a = QAction(text, self)
            a.triggered.connect(slot)
            if shortcut:
                a.setShortcut(shortcut)
            toolbar.addAction(a)
            return a

        action(tr("New"), self.new_document)
        action(tr("Open…"), self.open_document)
        action(tr("Save"), self.save_document, "Ctrl+S")
        toolbar.addSeparator()
        self.a_undo = self.stack.createUndoAction(self, tr("Undo"))
        self.a_undo.setShortcut("Ctrl+Z")
        toolbar.addAction(self.a_undo)
        self.a_redo = self.stack.createRedoAction(self, tr("Redo"))
        self.a_redo.setShortcut("Ctrl+Shift+Z")
        toolbar.addAction(self.a_redo)
        toolbar.addSeparator()
        action(tr("Select"), lambda: self.view.set_tool("select"))
        action(tr("Text"), lambda: self.view.set_tool("text", kind="text"))
        action(tr("Connector"), lambda: self.view.set_tool("connector"))
        self.connector_kind_box = QComboBox()
        self.connector_kind_box.addItems(["straight", "right_angle", "curved"])
        self.connector_kind_box.currentTextChanged.connect(
            lambda kind: setattr(self.view, "connector_kind", kind))
        toolbar.addWidget(self.connector_kind_box)
        action(tr("Delete"), self.view.delete_selection, "Del")
        toolbar.addSeparator()
        action(tr("Fit Page"), self.view.fit_page)
        action(tr("100%"), lambda: self.view.set_zoom(1.0))
        toolbar.addSeparator()
        action(tr("Export SVG…"), lambda: self.export_svg())
        action(tr("Import SVG…"), lambda: self.import_svg())
        toolbar.addSeparator()
        toolbar.addWidget(QLabel(tr("Page:")))
        self.page_box = QComboBox()
        self.page_box.currentIndexChanged.connect(self._switch_page)
        toolbar.addWidget(self.page_box)
        action(tr("+ Page"), self.add_page)
        self._refresh_page_box()

        arrange = QToolBar(tr("Arrange"), self)
        self.addToolBarBreak()
        self.addToolBar(arrange)

        def arrange_action(text, slot):
            a = QAction(text, self)
            a.triggered.connect(slot)
            arrange.addAction(a)
            return a

        arrange_action(tr("Align Left"), lambda: self.view.align_selection("left"))
        arrange_action(tr("Center"), lambda: self.view.align_selection("hcenter"))
        arrange_action(tr("Align Right"), lambda: self.view.align_selection("right"))
        arrange_action(tr("Align Top"), lambda: self.view.align_selection("top"))
        arrange_action(tr("Middle"), lambda: self.view.align_selection("middle"))
        arrange_action(tr("Align Bottom"), lambda: self.view.align_selection("bottom"))
        arrange.addSeparator()
        arrange_action(tr("Distribute ↔"), lambda: self.view.distribute_selection("h"))
        arrange_action(tr("Distribute ↕"), lambda: self.view.distribute_selection("v"))
        arrange.addSeparator()
        arrange_action(tr("Rotate 90°"), self._rotate_selected)
        arrange_action(tr("Flip ↔"), lambda: self._flip_selected("flip_h"))
        arrange_action(tr("Flip ↕"), lambda: self._flip_selected("flip_v"))
        arrange.addSeparator()
        self.snap_action = QAction(tr("Snap to Grid"), self)
        self.snap_action.setCheckable(True)
        self.snap_action.setChecked(True)
        self.snap_action.toggled.connect(self._set_snap)
        arrange.addAction(self.snap_action)

        # stencil dock
        self.stencil_dock = QDockWidget(tr("Stencil"), self)
        self.stencil = QListWidget()
        self.stencil.itemClicked.connect(self._arm_master)
        self.stencil.itemDoubleClicked.connect(self._add_master_centered)
        self._fill_stencil()
        self.stencil_dock.setWidget(self.stencil)
        self.addDockWidget(Qt.DockWidgetArea.LeftDockWidgetArea, self.stencil_dock)

        # layers dock (tabbed with the stencil)
        self.layers_dock = QDockWidget(tr("Layers"), self)
        self.layers_dock.setWidget(self._build_layers_panel())
        self.addDockWidget(Qt.DockWidgetArea.LeftDockWidgetArea, self.layers_dock)
        self.tabifyDockWidget(self.stencil_dock, self.layers_dock)
        self.stencil_dock.raise_()

        # properties dock
        dock = QDockWidget(tr("Properties"), self)
        panel = QWidget()
        layout = QVBoxLayout(panel)
        layout.addWidget(QLabel(tr("Text")))
        self.text_edit = QPlainTextEdit()
        self.text_edit.setMaximumHeight(70)
        layout.addWidget(self.text_edit)
        apply_text = QPushButton(tr("Apply Text"))
        apply_text.clicked.connect(self._apply_text)
        layout.addWidget(apply_text)
        row = QHBoxLayout()
        self.fill_button = QPushButton(tr("Fill…"))
        self.fill_button.clicked.connect(lambda: self._pick_color("fill"))
        self.stroke_button = QPushButton(tr("Line…"))
        self.stroke_button.clicked.connect(lambda: self._pick_color("stroke"))
        row.addWidget(self.fill_button)
        row.addWidget(self.stroke_button)
        layout.addLayout(row)
        row = QHBoxLayout()
        row.addWidget(QLabel(tr("Font size")))
        self.font_spin = QSpinBox()
        self.font_spin.setRange(6, 72)
        self.font_spin.setValue(11)
        self.font_spin.valueChanged.connect(
            lambda v: self._apply_style("font_size", float(v)))
        row.addWidget(self.font_spin)
        layout.addLayout(row)
        row = QHBoxLayout()
        row.addWidget(QLabel(tr("Rotation")))
        self.rotation_spin = QSpinBox()
        self.rotation_spin.setRange(0, 359)
        self.rotation_spin.setSuffix("°")
        self.rotation_spin.valueChanged.connect(
            lambda v: self._apply_style("rotation", float(v)))
        row.addWidget(self.rotation_spin)
        layout.addLayout(row)
        row = QHBoxLayout()
        row.addWidget(QLabel(tr("Layer")))
        self.layer_box = QComboBox()
        self.layer_box.currentIndexChanged.connect(self._layer_box_changed)
        row.addWidget(self.layer_box)
        layout.addLayout(row)
        layout.addStretch(1)
        dock.setWidget(panel)
        self.addDockWidget(Qt.DockWidgetArea.RightDockWidgetArea, dock)

        self.statusBar().showMessage(tr("Select a shape in the stencil, then click the canvas."))
        self._refresh_layers()
        self._refresh_layer_box()

    def _fill_stencil(self) -> None:
        self.stencil.clear()
        for category in categories(self.masters):
            header = QListWidgetItem(category)
            header.setFlags(Qt.ItemFlag.NoItemFlags)
            font = header.font()
            font.setBold(True)
            header.setFont(font)
            self.stencil.addItem(header)
            for master in (m for m in self.masters if m.category == category):
                item = QListWidgetItem(master.name)
                item.setData(Qt.ItemDataRole.UserRole, master.id)
                self.stencil.addItem(item)

    def _master(self, item: QListWidgetItem) -> Optional[Master]:
        master_id = item.data(Qt.ItemDataRole.UserRole)
        return next((m for m in self.masters if m.id == master_id), None)

    def _arm_master(self, item: QListWidgetItem) -> None:
        master = self._master(item)
        if master is not None:
            self.view.set_tool("shape", master=master)
            self.statusBar().showMessage(tr("Click the canvas to place: {name}").format(name=master.name))

    def _add_master_centered(self, item: QListWidgetItem) -> None:
        master = self._master(item)
        if master is None:
            return
        page = self.scene.page
        from PySide6.QtCore import QPointF
        self.view.set_tool("shape", master=master)
        self.view._place_shape(QPointF(page.width / 2, page.height / 2))

    # ---------------------------------------------------------------- layers
    def _build_layers_panel(self) -> QWidget:
        panel = QWidget()
        layout = QVBoxLayout(panel)
        layout.setContentsMargins(4, 4, 4, 4)
        self.layers_list = QListWidget()
        self.layers_list.itemChanged.connect(self._layer_item_changed)
        layout.addWidget(self.layers_list)
        row = QHBoxLayout()
        for text, slot in ((tr("Add"), self._add_layer), (tr("Rename"), self._rename_layer),
                           (tr("Delete"), self._delete_layer), (tr("Lock"), self._toggle_layer_lock)):
            button = QPushButton(text)
            button.clicked.connect(slot)
            row.addWidget(button)
        layout.addLayout(row)
        assign = QPushButton(tr("Assign Selected Shapes to Layer"))
        assign.clicked.connect(self._assign_selected_to_layer)
        layout.addWidget(assign)
        note = QLabel(tr("Tick = layer visible. Lock prevents moving its shapes."))
        note.setWordWrap(True)
        layout.addWidget(note)
        return panel

    def _refresh_layers(self) -> None:
        if not hasattr(self, "layers_list"):
            return
        self.layers_list.blockSignals(True)
        self.layers_list.clear()
        for layer in self.scene.page.layers:
            item = QListWidgetItem(layer.name)
            item.setData(Qt.ItemDataRole.UserRole, layer.id)
            item.setFlags(item.flags() | Qt.ItemFlag.ItemIsUserCheckable)
            item.setCheckState(Qt.CheckState.Checked if layer.visible else Qt.CheckState.Unchecked)
            if layer.locked:
                item.setText(f"{layer.name} 🔒")
            self.layers_list.addItem(item)
        self.layers_list.blockSignals(False)

    def _current_layer(self):
        item = self.layers_list.currentItem() if hasattr(self, "layers_list") else None
        if item is None:
            return None
        return self.scene.page.layer(item.data(Qt.ItemDataRole.UserRole))

    def _layer_item_changed(self, item: QListWidgetItem) -> None:
        layer = self.scene.page.layer(item.data(Qt.ItemDataRole.UserRole))
        if layer is not None:
            layer.visible = item.checkState() == Qt.CheckState.Checked
            self.scene.apply_layers()
            self._on_scene_changed()

    def _add_layer(self) -> None:
        from vmap.diagram.model import Layer
        page = self.scene.page
        page.layers.append(Layer(name=tr("Layer {n}").format(n=len(page.layers) + 1)))
        self._refresh_layers()
        self._refresh_layer_box()
        self._on_scene_changed()

    def _rename_layer(self) -> None:
        layer = self._current_layer()
        if layer is None:
            return
        name, ok = QInputDialog.getText(self, tr("Rename Layer"), tr("Name:"), text=layer.name)
        if ok and name.strip():
            layer.name = name.strip()
            self._refresh_layers()
            self._refresh_layer_box()
            self._on_scene_changed()

    def _delete_layer(self) -> None:
        page = self.scene.page
        layer = self._current_layer()
        if layer is None or len(page.layers) <= 1:
            return
        fallback = next(l for l in page.layers if l is not layer)
        for shape in page.shapes:
            if shape.layer_id == layer.id:
                shape.layer_id = fallback.id
        page.layers.remove(layer)
        self._reload_scene()
        self._refresh_layers()
        self._refresh_layer_box()
        self._on_scene_changed()

    def _toggle_layer_lock(self) -> None:
        layer = self._current_layer()
        if layer is None:
            return
        layer.locked = not layer.locked
        self.scene.apply_layers()
        self._refresh_layers()
        self._on_scene_changed()

    def _assign_selected_to_layer(self) -> None:
        layer = self._current_layer()
        if layer is None:
            return
        for shape in self.view.selected_shapes():
            if shape.layer_id != layer.id:
                self.stack.push(SetShapeStyleCommand(self.scene, shape, "layer_id", layer.id))
        self.scene.apply_layers()

    def _refresh_layer_box(self) -> None:
        if not hasattr(self, "layer_box"):
            return
        self.layer_box.blockSignals(True)
        self.layer_box.clear()
        for layer in self.scene.page.layers:
            self.layer_box.addItem(layer.name, layer.id)
        self.layer_box.blockSignals(False)

    def _layer_box_changed(self, _index: int) -> None:
        shape = self._selected_shape()
        layer_id = self.layer_box.currentData()
        if shape is not None and layer_id and shape.layer_id != layer_id:
            self.stack.push(SetShapeStyleCommand(self.scene, shape, "layer_id", layer_id))
            self.scene.apply_layers()

    # ---------------------------------------------------------------- arrange
    def _set_snap(self, on: bool) -> None:
        self._snap_enabled = on
        self.scene.snap_enabled = on

    def _rotate_selected(self) -> None:
        shape = self._selected_shape()
        if shape is not None:
            self._apply_style("rotation", (shape.rotation + 90.0) % 360.0)

    def _flip_selected(self, key: str) -> None:
        shape = self._selected_shape()
        if shape is not None:
            self._apply_style(key, not getattr(shape, key))

    # -------------------------------------------------------------------- SVG
    def export_svg(self, path: Optional[Path] = None) -> bool:
        if path is None:
            chosen, _ = QFileDialog.getSaveFileName(self, tr("Export SVG"), "diagram.svg",
                                                    tr("SVG Image (*.svg)"))
            if not chosen:
                return False
            path = Path(chosen)
        page = self.scene.page
        generator = QSvgGenerator()
        generator.setFileName(str(path))
        generator.setSize(QSize(int(page.width), int(page.height)))
        generator.setViewBox(QRectF(0, 0, page.width, page.height))
        generator.setTitle(self.document.title)
        painter = QPainter(generator)
        self.scene.render(painter, QRectF(0, 0, page.width, page.height),
                          QRectF(0, 0, page.width, page.height))
        painter.end()
        return True

    def import_svg(self, path: Optional[Path] = None) -> bool:
        if path is None:
            chosen, _ = QFileDialog.getOpenFileName(self, tr("Import SVG"), "",
                                                    tr("SVG Image (*.svg *.svgz)"))
            if not chosen:
                return False
            path = Path(chosen)
        try:
            source = path.read_text(encoding="utf-8", errors="strict")
        except (OSError, UnicodeDecodeError) as exc:
            QMessageBox.warning(self, tr("Import SVG"), str(exc))
            return False
        renderer = QSvgRenderer(QByteArray(source.encode("utf-8")))
        if not renderer.isValid():
            QMessageBox.warning(self, tr("Import SVG"), tr("That file is not a valid SVG."))
            return False
        size = renderer.defaultSize()
        w = float(size.width()) if size.width() > 0 else 120.0
        h = float(size.height()) if size.height() > 0 else 90.0
        scale = min(1.0, 300.0 / max(w, h))
        page = self.scene.page
        from vmap.diagram.model import DiagramShape
        from vmap.diagram.view import AddShapeCommand
        shape = DiagramShape(kind="svg", name=path.stem,
                             x=page.width / 2 - w * scale / 2, y=page.height / 2 - h * scale / 2,
                             w=w * scale, h=h * scale, fill="", stroke="",
                             layer_id=page.layers[0].id if page.layers else None,
                             extras={"svg": source})
        self.stack.push(AddShapeCommand(self.scene, shape))
        return True

    # ------------------------------------------------------------- properties
    def _selected_shape(self):
        shapes = self.view.selected_shapes()
        return shapes[0] if shapes else None

    def _sync_properties(self) -> None:
        if not hasattr(self, "text_edit"):
            return
        shape = self._selected_shape()
        if shape is not None:
            self.text_edit.setPlainText(shape.text)
            self.font_spin.blockSignals(True)
            self.font_spin.setValue(int(shape.font_size))
            self.font_spin.blockSignals(False)
            self.rotation_spin.blockSignals(True)
            self.rotation_spin.setValue(int(shape.rotation) % 360)
            self.rotation_spin.blockSignals(False)
            self.layer_box.blockSignals(True)
            index = self.layer_box.findData(shape.layer_id)
            if index >= 0:
                self.layer_box.setCurrentIndex(index)
            self.layer_box.blockSignals(False)

    def _apply_text(self) -> None:
        shape = self._selected_shape()
        if shape is not None and self.text_edit.toPlainText() != shape.text:
            self.stack.push(SetShapeTextCommand(self.scene, shape, self.text_edit.toPlainText()))

    def _apply_style(self, key: str, value) -> None:
        shape = self._selected_shape()
        if shape is not None and getattr(shape, key) != value:
            self.stack.push(SetShapeStyleCommand(self.scene, shape, key, value))

    def _pick_color(self, key: str) -> None:
        shape = self._selected_shape()
        if shape is None:
            return
        color = QColorDialog.getColor(QColor(getattr(shape, key)), self, tr("Choose colour"))
        if color.isValid():
            self._apply_style(key, color.name())

    # ---------------------------------------------------------------- pages
    def _refresh_page_box(self) -> None:
        self.page_box.blockSignals(True)
        self.page_box.clear()
        for page in self.document.pages:
            self.page_box.addItem(page.name)
        self.page_box.setCurrentIndex(self._page_index)
        self.page_box.blockSignals(False)

    def _switch_page(self, index: int) -> None:
        if index < 0 or index == self._page_index or index >= len(self.document.pages):
            return
        self._page_index = index
        self._reload_scene()
        self._update_title()

    def add_page(self) -> None:
        page = DiagramPage(name=tr("Page {n}").format(n=len(self.document.pages) + 1))
        self.document.pages.append(page)
        self._refresh_page_box()
        self.page_box.setCurrentIndex(len(self.document.pages) - 1)
        self._update_title(modified=True)

    # -------------------------------------------------------------- document
    def _on_stack_index_changed(self, _index: int) -> None:
        self._update_title()

    def _on_scene_changed(self) -> None:
        self._update_title(modified=True)

    def _update_title(self, modified: Optional[bool] = None) -> None:
        dirty = (not self.stack.isClean()) if modified is None else modified
        name = self.path.name if self.path else tr("Untitled Diagram")
        self.setWindowTitle(f"{name}{' •' if dirty else ''} — {tr('Diagram')}")

    def new_document(self) -> None:
        if not self._maybe_save():
            return
        self.document = DiagramDocument()
        self.document.masters = list(self.masters)
        self.path = None
        self.stack.clear()
        self._page_index = 0
        self._refresh_page_box()
        self.scene = DiagramScene(self.document.pages[0], self)
        self._attach_scene(self.scene)
        self.view.fit_page()
        self.stack.setClean()
        self._update_title()

    def open_document(self) -> None:
        if not self._maybe_save():
            return
        path, _ = QFileDialog.getOpenFileName(self, tr("Open Diagram"), "",
                                              tr("VMap Diagram (*.vdiag.json *.json)"))
        if not path:
            return
        try:
            data = json.loads(Path(path).read_text(encoding="utf-8"))
            document = DiagramDocument.from_dict(data)
        except (OSError, ValueError, json.JSONDecodeError) as exc:
            QMessageBox.warning(self, tr("Open Diagram"), str(exc))
            return
        self.document = document
        self.path = Path(path)
        self.stack.clear()
        self._page_index = 0
        self._refresh_page_box()
        self.scene = DiagramScene(self.document.pages[0], self)
        self._attach_scene(self.scene)
        self.view.fit_page()
        self.stack.setClean()
        self._update_title()

    def save_document(self) -> bool:
        if self.path is None:
            path, _ = QFileDialog.getSaveFileName(self, tr("Save Diagram"), "diagram.vdiag.json",
                                                  tr("VMap Diagram (*.vdiag.json)"))
            if not path:
                return False
            self.path = Path(path)
        try:
            self.path.write_text(json.dumps(self.document.to_dict(), ensure_ascii=False, indent=2),
                                 encoding="utf-8")
        except OSError as exc:
            QMessageBox.warning(self, tr("Save Diagram"), str(exc))
            return False
        self.stack.setClean()
        self._update_title()
        return True

    def _maybe_save(self) -> bool:
        if self.stack.isClean():
            return True
        answer = QMessageBox.question(
            self, tr("Unsaved Changes"), tr("Save changes to this diagram?"),
            QMessageBox.StandardButton.Save | QMessageBox.StandardButton.Discard
            | QMessageBox.StandardButton.Cancel)
        if answer == QMessageBox.StandardButton.Save:
            return self.save_document()
        return answer == QMessageBox.StandardButton.Discard

    def closeEvent(self, event) -> None:
        if self._maybe_save():
            try:
                self.stack.indexChanged.disconnect(self._on_stack_index_changed)
            except (RuntimeError, TypeError):
                pass
            event.accept()
        else:
            event.ignore()
