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

from PySide6.QtCore import Qt
from PySide6.QtGui import QAction, QColor, QUndoStack
from PySide6.QtWidgets import (QColorDialog, QComboBox, QDockWidget, QFileDialog,
                               QHBoxLayout, QLabel, QListWidget, QListWidgetItem,
                               QMainWindow, QMessageBox, QPlainTextEdit, QPushButton,
                               QSpinBox, QToolBar, QVBoxLayout, QWidget)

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
        scene.selectionChanged.connect(self._sync_properties)
        if not initial:
            self.view.setScene(scene)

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
        toolbar.addWidget(QLabel(tr("Page:")))
        self.page_box = QComboBox()
        self.page_box.currentIndexChanged.connect(self._switch_page)
        toolbar.addWidget(self.page_box)
        action(tr("+ Page"), self.add_page)
        self._refresh_page_box()

        # stencil dock
        dock = QDockWidget(tr("Stencil"), self)
        self.stencil = QListWidget()
        self.stencil.itemClicked.connect(self._arm_master)
        self.stencil.itemDoubleClicked.connect(self._add_master_centered)
        self._fill_stencil()
        dock.setWidget(self.stencil)
        self.addDockWidget(Qt.DockWidgetArea.LeftDockWidgetArea, dock)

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
        layout.addStretch(1)
        dock.setWidget(panel)
        self.addDockWidget(Qt.DockWidgetArea.RightDockWidgetArea, dock)

        self.statusBar().showMessage(tr("Select a shape in the stencil, then click the canvas."))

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
        self.scene = DiagramScene(self.document.pages[index], self)
        self._attach_scene(self.scene)
        self.view.fit_page()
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
