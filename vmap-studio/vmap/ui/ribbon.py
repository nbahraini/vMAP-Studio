"""Ribbon bar, palette panel and colour strip used by the Visio / Edraw UI modes.

The ribbon re-uses the window's existing QActions, so every button keeps its
shortcut, enabled state and behaviour from Classic mode. The palette panel is
the left dock content in ribbon modes ("Shapes" in Visio mode, "Libraries" in
Edraw mode); the colour strip is Edraw mode's bottom fill-colour palette.
"""
from __future__ import annotations

from typing import Optional, Sequence

from PySide6.QtCore import QSize, Qt, Signal
from PySide6.QtGui import QAction, QColor, QIcon, QPainter, QPalette, QPen, QPixmap
from PySide6.QtWidgets import (QFrame, QGridLayout, QHBoxLayout, QLabel, QMenu,
                               QScrollArea, QTabWidget, QToolButton, QVBoxLayout,
                               QWidget)

from vmap.i18n import tr
from vmap.mindmap.layouts import STRUCTURES
from vmap.themes.engine import SHAPES, ThemeRegistry
from vmap.ui.inspector import SHAPE_NAMES

RibbonSpec = Sequence[tuple[str, Sequence[tuple[str, Sequence[object]]]]]


class RibbonBar(QWidget):
    """Tabbed ribbon (File / Home / Insert / ...) built from action groups."""

    def __init__(self, parent: Optional[QWidget] = None) -> None:
        super().__init__(parent)
        layout = QVBoxLayout(self)
        layout.setContentsMargins(0, 0, 0, 0)
        layout.setSpacing(0)
        self.tabs = QTabWidget()
        self.tabs.setDocumentMode(True)
        self.tabs.setUsesScrollButtons(True)
        layout.addWidget(self.tabs)

    def set_mode_selector(self, widget: QWidget) -> None:
        self.tabs.setCornerWidget(widget, Qt.Corner.TopRightCorner)

    def rebuild(self, spec: RibbonSpec) -> None:
        while self.tabs.count():
            page = self.tabs.widget(0)
            self.tabs.removeTab(0)
            if page is not None:
                page.deleteLater()
        for title, groups in spec:
            page = QWidget()
            row = QHBoxLayout(page)
            row.setContentsMargins(6, 4, 6, 2)
            row.setSpacing(4)
            for i, (label, items) in enumerate(groups):
                if i:
                    line = QFrame()
                    line.setFrameShape(QFrame.Shape.VLine)
                    row.addWidget(line)
                row.addWidget(self._group(label, items))
            row.addStretch(1)
            self.tabs.addTab(page, title)

    def _group(self, label: str, items: Sequence[object]) -> QWidget:
        box = QWidget()
        v = QVBoxLayout(box)
        v.setContentsMargins(2, 0, 2, 0)
        v.setSpacing(1)
        buttons = QHBoxLayout()
        buttons.setSpacing(1)
        for item in items:
            action = item.menuAction() if isinstance(item, QMenu) else item
            if not isinstance(action, QAction):
                continue
            button = QToolButton()
            button.setDefaultAction(action)
            button.setToolButtonStyle(Qt.ToolButtonStyle.ToolButtonTextUnderIcon)
            button.setIconSize(QSize(22, 22))
            if isinstance(item, QMenu):
                button.setPopupMode(QToolButton.ToolButtonPopupMode.InstantPopup)
            buttons.addWidget(button)
        v.addLayout(buttons)
        caption = QLabel(tr(label))
        caption.setAlignment(Qt.AlignmentFlag.AlignHCenter)
        v.addWidget(caption)
        return box


def _shape_icon(shape: str, color: QColor) -> QIcon:
    pm = QPixmap(40, 28)
    pm.fill(Qt.GlobalColor.transparent)
    painter = QPainter(pm)
    painter.setRenderHint(QPainter.RenderHint.Antialiasing)
    painter.setPen(QPen(color, 2))
    painter.setBrush(color)
    if shape == "rounded_rect":
        painter.drawRoundedRect(3, 5, 34, 18, 5, 5)
    elif shape == "pill":
        painter.drawRoundedRect(3, 5, 34, 18, 9, 9)
    elif shape == "rect":
        painter.drawRect(3, 5, 34, 18)
    elif shape == "ellipse":
        painter.drawEllipse(3, 5, 34, 18)
    elif shape == "underline":
        painter.drawLine(6, 8, 34, 8)
        painter.drawLine(6, 14, 28, 14)
        painter.drawLine(3, 23, 37, 23)
    painter.end()
    return QIcon(pm)


class PalettePanel(QScrollArea):
    """Left-dock content for ribbon modes: Visio shapes / Edraw libraries."""

    shape_chosen = Signal(str)
    structure_chosen = Signal(str)
    theme_chosen = Signal(str)

    def __init__(self, themes: ThemeRegistry, parent: Optional[QWidget] = None) -> None:
        super().__init__(parent)
        self._themes = themes
        self.setWidgetResizable(True)
        self.setFrameShape(QFrame.Shape.NoFrame)
        self._content: Optional[QWidget] = None

    def set_mode(self, mode: str) -> None:
        content = QWidget()
        layout = QVBoxLayout(content)
        layout.setContentsMargins(8, 8, 8, 8)
        layout.setSpacing(6)
        if mode == "visio":
            self._fill_shapes(layout)
        else:
            self._fill_libraries(layout)
        layout.addStretch(1)
        if self._content is not None:
            self._content.deleteLater()
        self._content = content
        self.setWidget(content)

    def _fill_shapes(self, layout: QVBoxLayout) -> None:
        layout.addWidget(QLabel(tr("Basic Shapes")))
        grid = QGridLayout()
        grid.setSpacing(4)
        color = self.palette().color(QPalette.ColorRole.ButtonText)
        for i, shape in enumerate(SHAPES):
            button = QToolButton()
            button.setIcon(_shape_icon(shape, color))
            button.setIconSize(QSize(40, 28))
            button.setText(tr(SHAPE_NAMES.get(shape, shape)))
            button.setToolButtonStyle(Qt.ToolButtonStyle.ToolButtonTextUnderIcon)
            button.setToolTip(tr(SHAPE_NAMES.get(shape, shape)))
            button.clicked.connect(lambda checked=False, s=shape: self.shape_chosen.emit(s))
            grid.addWidget(button, i // 2, i % 2)
        layout.addLayout(grid)

    def _fill_libraries(self, layout: QVBoxLayout) -> None:
        layout.addWidget(QLabel(tr("Structures")))
        grid = QGridLayout()
        grid.setSpacing(4)
        for i, (sid, name) in enumerate(STRUCTURES.items()):
            button = QToolButton()
            button.setText(tr(name))
            button.setToolButtonStyle(Qt.ToolButtonStyle.ToolButtonTextOnly)
            button.clicked.connect(
                lambda checked=False, s=sid: self.structure_chosen.emit(s))
            grid.addWidget(button, i // 2, i % 2)
        layout.addLayout(grid)
        layout.addWidget(QLabel(tr("Themes")))
        grid = QGridLayout()
        grid.setSpacing(4)
        for i, theme in enumerate(self._themes.all()):
            button = QToolButton()
            button.setText(theme.name)
            button.setToolButtonStyle(Qt.ToolButtonStyle.ToolButtonTextOnly)
            button.clicked.connect(
                lambda checked=False, t=theme.id: self.theme_chosen.emit(t))
            grid.addWidget(button, i // 2, i % 2)
        layout.addLayout(grid)


STRIP_COLORS = ("#000000", "#404040", "#808080", "#c0c0c0", "#ffffff",
                "#e60012", "#f39800", "#fff100", "#009944", "#0068b7",
                "#1d2088", "#920783", "#f19ec2", "#f8b500", "#aacf52",
                "#00a0e9", "#35b558", "#cab8d9", "#955629", "#ffd966")


class ColorStrip(QWidget):
    """Edraw-style bottom palette: one click sets the selected topics' fill."""

    fill_chosen = Signal(str)

    def __init__(self, parent: Optional[QWidget] = None) -> None:
        super().__init__(parent)
        row = QHBoxLayout(self)
        row.setContentsMargins(6, 3, 6, 3)
        row.setSpacing(3)
        label = QLabel(tr("Fill"))
        row.addWidget(label)
        for hex_color in STRIP_COLORS:
            button = QToolButton()
            button.setFixedSize(18, 18)
            button.setStyleSheet(
                f"background: {hex_color}; border: 1px solid #9a9a9a; border-radius: 2px;")
            button.setToolTip(hex_color)
            button.clicked.connect(
                lambda checked=False, c=hex_color: self.fill_chosen.emit(c))
            row.addWidget(button)
        row.addStretch(1)
