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
from PySide6.QtWidgets import (QColorDialog, QComboBox, QDialog, QDockWidget,
                               QFileDialog, QHBoxLayout, QInputDialog, QLabel, QLineEdit,
                               QListWidget, QListWidgetItem, QMainWindow, QMenu,
                               QMessageBox, QPlainTextEdit, QPushButton, QSpinBox,
                               QToolBar, QVBoxLayout, QWidget)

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
        self._stencil_filter = ""
        self._load_user_masters()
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
        action(tr("Template…"), self.new_from_template)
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
        action(tr("Export VSDX…"), lambda: self.export_vsdx_file())
        toolbar.addSeparator()
        action(tr("Link Data…"), self.link_data_dialog)
        action(tr("Data Graphics…"), self.data_graphics_dialog)
        action(tr("Refresh Data"), self.refresh_data)
        action(tr("AI Diagram…"), self.ai_diagram_dialog)
        action(tr("AI Modify…"), self.ai_modify_dialog)
        action(tr("Import Text…"), self.import_text_dialog)
        action(tr("Export Mermaid…"), self.export_mermaid_dialog)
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

        # stencil dock: search + list + stencil engine buttons
        self.stencil_dock = QDockWidget(tr("Stencil"), self)
        stencil_panel = QWidget()
        stencil_layout = QVBoxLayout(stencil_panel)
        stencil_layout.setContentsMargins(4, 4, 4, 4)
        self.stencil_search = QLineEdit()
        self.stencil_search.setPlaceholderText(tr("Search shapes…"))
        self.stencil_search.textChanged.connect(self._stencil_search_changed)
        stencil_layout.addWidget(self.stencil_search)
        self.stencil = QListWidget()
        self.stencil.itemClicked.connect(self._arm_master)
        self.stencil.itemDoubleClicked.connect(self._add_master_centered)
        self.stencil.setContextMenuPolicy(Qt.ContextMenuPolicy.CustomContextMenu)
        self.stencil.customContextMenuRequested.connect(self._stencil_menu)
        stencil_layout.addWidget(self.stencil)
        row = QHBoxLayout()
        for text, slot in ((tr("＋ Shape"), lambda: self._add_selection_to_stencil()),
                           (tr("Open…"), self._open_stencil),
                           (tr("Save…"), self._save_stencil)):
            button = QPushButton(text)
            button.clicked.connect(slot)
            row.addWidget(button)
        stencil_layout.addLayout(row)
        self._fill_stencil()
        self.stencil_dock.setWidget(stencil_panel)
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
        needle = self._stencil_filter.strip().lower()
        self.stencil.clear()
        for category in categories(self.masters):
            shown = [m for m in self.masters if m.category == category
                     and (not needle or needle in m.name.lower())]
            if not shown:
                continue
            header = QListWidgetItem(category)
            header.setFlags(Qt.ItemFlag.NoItemFlags)
            font = header.font()
            font.setBold(True)
            header.setFont(font)
            self.stencil.addItem(header)
            for master in shown:
                item = QListWidgetItem(master.name)
                item.setData(Qt.ItemDataRole.UserRole, master.id)
                self.stencil.addItem(item)

    # --------------------------------------------------------- stencil engine
    def _stencil_search_changed(self, text: str) -> None:
        self._stencil_filter = text
        self._fill_stencil()

    def _master_by_id(self, master_id: str) -> Optional[Master]:
        return next((m for m in self.masters if m.id == master_id), None)

    def _is_user_master(self, master: Master) -> bool:
        return not master.id.startswith("builtin-")

    def _add_selection_to_stencil(self, name: Optional[str] = None) -> None:
        shape = self._selected_shape()
        if shape is None:
            QMessageBox.information(self, tr("Add to Stencil"),
                                    tr("Select a shape on the canvas first."))
            return
        if not name:
            name, ok = QInputDialog.getText(self, tr("Add to Stencil"), tr("Name:"),
                                            text=shape.name or shape.text or tr("Shape"))
            if not ok or not name.strip():
                return
        master = Master(name=name.strip(), kind=shape.kind, width=shape.w, height=shape.h,
                        fill=shape.fill, stroke=shape.stroke,
                        stroke_width=shape.stroke_width, category="My Shapes",
                        svg=shape.extras.get("svg", "") if shape.kind == "svg" else "")
        self.masters.append(master)
        self.document.masters.append(master)
        self._persist_user_masters()
        self._fill_stencil()
        self.statusBar().showMessage(tr("Added '{name}' to My Shapes.").format(name=master.name))

    def _stencil_menu(self, pos) -> None:
        item = self.stencil.itemAt(pos)
        if item is None:
            return
        master = self._master_by_id(item.data(Qt.ItemDataRole.UserRole) or "")
        if master is None or not self._is_user_master(master):
            return
        menu = QMenu(self)
        remove = menu.addAction(tr("Remove from stencil"))
        if menu.exec(self.stencil.mapToGlobal(pos)) == remove:
            self.masters.remove(master)
            if master in self.document.masters:
                self.document.masters.remove(master)
            self._persist_user_masters()
            self._fill_stencil()

    def _open_stencil(self) -> None:
        path, _ = QFileDialog.getOpenFileName(
            self, tr("Open Stencil"), "",
            tr("Stencils (*.vssx *.vssm *.json);;All files (*)"))
        if not path:
            return
        self.open_stencil_file(Path(path))

    def open_stencil_file(self, path: Path) -> bool:
        """Import a VSSX/VSSM package or a native JSON stencil."""
        from vmap.diagram.stencils import import_vssx, load_stencil_json
        try:
            if path.suffix.lower() == ".json":
                imported, report = load_stencil_json(path), []
            else:
                imported, report = import_vssx(path)
        except (ValueError, OSError) as exc:
            QMessageBox.warning(self, tr("Open Stencil"), str(exc))
            return False
        for master in imported:
            if self._master_by_id(master.id) is None:
                self.masters.append(master)
                self.document.masters.append(master)
        self._persist_user_masters()
        self._fill_stencil()
        if report:
            box = QMessageBox(self)
            box.setWindowTitle(tr("Stencil Import Report"))
            box.setText(report[0])
            box.setDetailedText("\n".join(report))
            box.exec()
        return True

    def _save_stencil(self) -> None:
        user = [m for m in self.masters if self._is_user_master(m)]
        if not user:
            QMessageBox.information(self, tr("Save Stencil"),
                                    tr("No custom shapes yet — add one with ＋ Shape first."))
            return
        path, _ = QFileDialog.getSaveFileName(self, tr("Save Stencil"), "my-stencil.json",
                                              tr("vMAP Stencil (*.json)"))
        if not path:
            return
        from vmap.diagram.stencils import save_stencil_json
        save_stencil_json(Path(path), user)

    def _persist_user_masters(self) -> None:
        if self.ctx is None:
            return
        import json
        user = [m.to_dict() for m in self.masters if self._is_user_master(m)]
        self.ctx.db.set("diagram/user_masters", json.dumps(user, ensure_ascii=False))

    def _load_user_masters(self) -> None:
        if self.ctx is None:
            return
        import json
        try:
            raw = self.ctx.db.get("diagram/user_masters")
            if raw:
                self.masters += [Master.from_dict(d) for d in json.loads(raw)]
        except Exception:
            pass  # a corrupt stencil cache must never break startup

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

    def _sync_page(self) -> None:
        """Rebuild the scene after model-level changes (data linking/graphics)."""
        self._reload_scene()

    def _set_document(self, document: DiagramDocument, path: Optional[Path] = None) -> None:
        self.document = document
        self.path = path
        self.stack.clear()
        self._page_index = 0
        self._refresh_page_box()
        self._reload_scene()
        self.stack.setClean()
        self._update_title()

    def new_document(self) -> None:
        if not self._maybe_save():
            return
        document = DiagramDocument()
        document.masters = list(self.masters)
        self._set_document(document)

    def new_from_template(self) -> None:
        if not self._maybe_save():
            return
        from vmap.diagram.templates import TEMPLATES
        names = [n for n in TEMPLATES if n != "Blank"]
        name, ok = QInputDialog.getItem(self, tr("New from Template"), tr("Template:"),
                                        names, 0, False)
        if not ok:
            return
        document = TEMPLATES[name]()
        for master in self.masters:
            if all(m.id != master.id for m in document.masters):
                document.masters.append(master)
        self._set_document(document)

    def open_document(self) -> None:
        if not self._maybe_save():
            return
        path, _ = QFileDialog.getOpenFileName(
            self, tr("Open Diagram"), "",
            tr("Diagrams (*.vdiag.json *.json *.vsdx *.vsd *.vsdm);;"
               "Visio Drawing (*.vsdx);;Legacy Visio (*.vsd *.vsdm)"))
        if not path:
            return
        suffix = Path(path).suffix.lower()
        if suffix == ".vsdx":
            self.open_vsdx_file(Path(path))
            return
        if suffix in (".vsd", ".vsdm"):
            self.open_vsd_file(Path(path))
            return
        try:
            data = json.loads(Path(path).read_text(encoding="utf-8"))
            document = DiagramDocument.from_dict(data)
        except (OSError, ValueError, json.JSONDecodeError) as exc:
            QMessageBox.warning(self, tr("Open Diagram"), str(exc))
            return
        self._set_document(document, Path(path))

    # ------------------------------------------------------------------ VSDX
    def _show_report(self, title: str, report: list[str]) -> None:
        if not report:
            return
        box = QMessageBox(self)
        box.setWindowTitle(title)
        box.setText(report[0])
        if len(report) > 1:
            box.setDetailedText("\n".join(report))
        box.exec()

    def open_vsdx_file(self, path: Path) -> bool:
        from vmap.diagram.vsdx import import_vsdx
        try:
            document, report = import_vsdx(path)
        except ValueError as exc:
            QMessageBox.warning(self, tr("Open VSDX"), str(exc))
            return False
        for master in self.masters:
            if all(m.id != master.id for m in document.masters):
                document.masters.append(master)
        self._set_document(document)  # native path stays None: Save writes .vdiag.json
        self._show_report(tr("VSDX Import Report"), report)
        return True

    # ------------------------------------------------------------ data (Ph.6)
    def link_data_file(self, path: Path, key_column: str, match: str = "text",
                       table: str = "") -> list[str]:
        from vmap.diagram.data import link_dataset, load_dataset
        try:
            dataset = load_dataset(path, table)
            report = link_dataset(self.document, dataset, key_column, match)
        except (OSError, ValueError) as exc:
            return [f"Link failed: {exc}"]
        self._sync_page()
        return report

    def link_data_dialog(self) -> None:
        path, _ = QFileDialog.getOpenFileName(
            self, tr("Link Data File"), "",
            tr("Data files (*.csv *.json *.xlsx *.db *.sqlite *.sqlite3)"))
        if not path:
            return
        from vmap.diagram.data import load_dataset, sqlite_tables
        table = ""
        if Path(path).suffix.lower() in (".db", ".sqlite", ".sqlite3"):
            try:
                tables = sqlite_tables(Path(path))
            except Exception as exc:  # sqlite3.Error without importing it here
                QMessageBox.warning(self, tr("Link Data"), str(exc))
                return
            if len(tables) > 1:
                table, ok = QInputDialog.getItem(
                    self, tr("Link Data"), tr("Table:"), tables, 0, False)
                if not ok:
                    return
            elif tables:
                table = tables[0]
        try:
            dataset = load_dataset(Path(path), table)
        except (OSError, ValueError) as exc:
            QMessageBox.warning(self, tr("Link Data"), str(exc))
            return
        key_column, ok = QInputDialog.getItem(
            self, tr("Link Data"), tr("Match shapes against which column?"),
            dataset["columns"], 0, False)
        if not ok:
            return
        match, ok = QInputDialog.getItem(
            self, tr("Link Data"), tr("Match the column against:"),
            ["shape text", "shape name"], 0, False)
        if not ok:
            return
        report = self.link_data_file(Path(path), key_column,
                                     "text" if match == "shape text" else "name", table)
        self._show_report(tr("Link Data Report"), report)

    def data_graphics_dialog(self) -> None:
        if not self.document.datasets:
            QMessageBox.information(self, tr("Data Graphics"),
                                    tr("Link a data file first."))
            return
        columns = self.document.datasets[-1]["columns"]
        field, ok = QInputDialog.getItem(
            self, tr("Data Graphics"), tr("Field:"), columns, 0, False)
        if not ok:
            return
        mode_label, ok = QInputDialog.getItem(
            self, tr("Data Graphics"), tr("Show it as:"),
            [tr("Colour by category"), tr("Colour by value (gradient)"),
             tr("Text callout under shape")], 0, False)
        if not ok:
            return
        mode = {"Colour by category": "category",
                "Colour by value (gradient)": "numeric",
                "Text callout under shape": "callout"}[mode_label]
        self.apply_data_graphics(field, mode)

    def apply_data_graphics(self, field: str, mode: str) -> None:
        from vmap.diagram.data import set_data_graphics
        set_data_graphics(self.document, field, mode)
        self._sync_page()

    def refresh_data(self) -> None:
        from vmap.diagram.data import refresh_datasets
        report = refresh_datasets(self.document)
        self._sync_page()
        if report:
            self._show_report(tr("Refresh Data"), report)

    # ------------------------------------------------------- text I/O (Ph.9)
    def import_text_content(self, text: str, fmt: str = "auto") -> tuple[bool, list[str]]:
        from vmap.diagram.textio import import_text
        try:
            document, report = import_text(text, fmt)
        except ValueError as exc:
            return False, [str(exc)]
        for master in self.masters:
            if all(m.id != master.id for m in document.masters):
                document.masters.append(master)
        self._set_document(document)
        return True, report

    def import_text_dialog(self) -> None:
        dialog = QDialog(self)
        dialog.setWindowTitle(tr("Import Text Diagram"))
        layout = QVBoxLayout(dialog)
        format_box = QComboBox()
        format_box.addItems(["auto", "mermaid", "plantuml", "dot"])
        layout.addWidget(format_box)
        editor = QPlainTextEdit()
        editor.setPlaceholderText(tr("Paste a Mermaid flowchart, PlantUML activity "
                                     "diagram or Graphviz DOT graph…"))
        editor.setMinimumSize(480, 220)
        layout.addWidget(editor)
        buttons = QHBoxLayout()
        load = QPushButton(tr("Load from File…"))
        cancel = QPushButton(tr("Cancel"))
        do_import = QPushButton(tr("Import"))
        buttons.addWidget(load)
        buttons.addStretch(1)
        buttons.addWidget(cancel)
        buttons.addWidget(do_import)
        layout.addLayout(buttons)
        cancel.clicked.connect(dialog.reject)

        def load_file() -> None:
            path, _ = QFileDialog.getOpenFileName(
                self, tr("Load Text Diagram"), "",
                tr("Text diagrams (*.mmd *.mermaid *.puml *.plantuml *.dot *.gv *.txt)"))
            if path:
                editor.setPlainText(Path(path).read_text(encoding="utf-8", errors="replace"))

        load.clicked.connect(load_file)

        def run() -> None:
            text = editor.toPlainText().strip()
            if not text:
                return
            ok, report = self.import_text_content(text, format_box.currentText())
            if ok:
                dialog.accept()
                self._show_report(tr("Import Text Diagram"), report)
            else:
                QMessageBox.warning(dialog, tr("Import Text Diagram"), "\n".join(report))

        do_import.clicked.connect(run)
        dialog.exec()

    def export_mermaid_dialog(self) -> None:
        from vmap.diagram.textio import export_mermaid
        text = export_mermaid(self.document)
        dialog = QDialog(self)
        dialog.setWindowTitle(tr("Export Mermaid"))
        layout = QVBoxLayout(dialog)
        editor = QPlainTextEdit(text)
        editor.setReadOnly(True)
        editor.setMinimumSize(480, 260)
        layout.addWidget(editor)
        buttons = QHBoxLayout()
        save = QPushButton(tr("Save as .mmd…"))
        close = QPushButton(tr("Close"))
        buttons.addStretch(1)
        buttons.addWidget(close)
        buttons.addWidget(save)
        layout.addLayout(buttons)
        close.clicked.connect(dialog.accept)

        def save_file() -> None:
            path, _ = QFileDialog.getSaveFileName(self, tr("Save Mermaid"),
                                                  "diagram.mmd", tr("Mermaid (*.mmd)"))
            if path:
                Path(path).write_text(text, encoding="utf-8")
                dialog.accept()

        save.clicked.connect(save_file)
        dialog.exec()

    # ------------------------------------------------------------ AI (Phase 8)
    def ai_generate(self, description: str, api_key: str = "",
                    transport=None) -> tuple[bool, list[str]]:
        """Generate a diagram from a description and open it as the document."""
        from vmap.diagram.ai import generate_diagram
        try:
            document, report = generate_diagram(description, api_key=api_key,
                                                transport=transport)
        except ValueError as exc:
            return False, [str(exc)]
        for master in self.masters:
            if all(m.id != master.id for m in document.masters):
                document.masters.append(master)
        self._set_document(document)
        return True, report

    def ai_diagram_dialog(self) -> None:
        import os
        dialog = QDialog(self)
        dialog.setWindowTitle(tr("AI Diagram (Gemini)"))
        layout = QVBoxLayout(dialog)
        layout.addWidget(QLabel(tr("Describe the diagram:")))
        description = QPlainTextEdit()
        description.setPlaceholderText(
            tr("e.g. Flowchart for user login: enter credentials, validate them, "
               "if valid open the dashboard, otherwise show an error and retry."))
        description.setMinimumSize(440, 110)
        layout.addWidget(description)
        layout.addWidget(QLabel(tr("Gemini API key (or set GEMINI_API_KEY):")))
        key_edit = QLineEdit(os.environ.get("GEMINI_API_KEY", ""))
        key_edit.setEchoMode(QLineEdit.EchoMode.Password)
        layout.addWidget(key_edit)
        buttons = QHBoxLayout()
        generate = QPushButton(tr("Generate"))
        cancel = QPushButton(tr("Cancel"))
        buttons.addStretch(1)
        buttons.addWidget(cancel)
        buttons.addWidget(generate)
        layout.addLayout(buttons)
        cancel.clicked.connect(dialog.reject)
        result: dict = {}
        def run() -> None:
            text = description.toPlainText().strip()
            if not text:
                return
            generate.setEnabled(False)
            generate.setText(tr("Generating…"))
            from PySide6.QtWidgets import QApplication
            QApplication.processEvents()
            ok, report = self.ai_generate(text, key_edit.text().strip())
            result["ok"] = ok
            if ok:
                dialog.accept()
                self._show_report(tr("AI Diagram"), report)
            else:
                QMessageBox.warning(dialog, tr("AI Diagram"), "\n".join(report))
                generate.setEnabled(True)
                generate.setText(tr("Generate"))
        generate.clicked.connect(run)
        dialog.exec()

    def ai_modify(self, instruction: str, api_key: str = "",
                  transport=None) -> tuple[bool, list[str]]:
        """Revise the current diagram from an instruction (Phase 10)."""
        from vmap.diagram.ai import modify_diagram
        try:
            document, report = modify_diagram(self.document, instruction,
                                              api_key=api_key, transport=transport)
        except ValueError as exc:
            return False, [str(exc)]
        for master in self.masters:
            if all(m.id != master.id for m in document.masters):
                document.masters.append(master)
        self._set_document(document)
        return True, report

    def ai_modify_dialog(self) -> None:
        import os
        dialog = QDialog(self)
        dialog.setWindowTitle(tr("AI Modify Diagram (Gemini)"))
        layout = QVBoxLayout(dialog)
        layout.addWidget(QLabel(tr("What should change in the current diagram?")))
        instruction = QPlainTextEdit()
        instruction.setPlaceholderText(
            tr("e.g. Add a password-reset branch after the validation step."))
        instruction.setMinimumSize(440, 80)
        layout.addWidget(instruction)
        layout.addWidget(QLabel(tr("Gemini API key (or set GEMINI_API_KEY):")))
        key_edit = QLineEdit(os.environ.get("GEMINI_API_KEY", ""))
        key_edit.setEchoMode(QLineEdit.EchoMode.Password)
        layout.addWidget(key_edit)
        buttons = QHBoxLayout()
        apply_button = QPushButton(tr("Apply Change"))
        cancel = QPushButton(tr("Cancel"))
        buttons.addStretch(1)
        buttons.addWidget(cancel)
        buttons.addWidget(apply_button)
        layout.addLayout(buttons)
        cancel.clicked.connect(dialog.reject)

        def run() -> None:
            text = instruction.toPlainText().strip()
            if not text:
                return
            apply_button.setEnabled(False)
            apply_button.setText(tr("Working…"))
            from PySide6.QtWidgets import QApplication
            QApplication.processEvents()
            ok, report = self.ai_modify(text, key_edit.text().strip())
            if ok:
                dialog.accept()
                self._show_report(tr("AI Modify"), report)
            else:
                QMessageBox.warning(dialog, tr("AI Modify"), "\n".join(report))
                apply_button.setEnabled(True)
                apply_button.setText(tr("Apply Change"))

        apply_button.clicked.connect(run)
        dialog.exec()

    def open_vsd_file(self, path: Path) -> bool:
        from vmap.diagram.vsd import import_vsd
        try:
            document, report = import_vsd(path)
        except ValueError as exc:
            QMessageBox.warning(self, tr("Open Legacy Visio"), str(exc))
            return False
        for master in self.masters:
            if all(m.id != master.id for m in document.masters):
                document.masters.append(master)
        self._set_document(document)
        self._show_report(tr("Legacy VSD Import Report"), report)
        return True

    def export_vsdx_file(self, path: Optional[Path] = None) -> bool:
        if path is None:
            chosen, _ = QFileDialog.getSaveFileName(self, tr("Export VSDX"), "diagram.vsdx",
                                                    tr("Visio Drawing (*.vsdx)"))
            if not chosen:
                return False
            path = Path(chosen)
        from vmap.diagram.vsdx import export_vsdx
        report = export_vsdx(self.document, path)
        self._show_report(tr("VSDX Export Report"), report)
        return True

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
