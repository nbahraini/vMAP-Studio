"""Application UI modes: Classic (native), Visio (dark ribbon), Edraw (light ribbon).

A mode restyles the whole application chrome (palette + stylesheet). The
ribbon, palette panel and colour strip widgets live in vmap.ui.ribbon; this
module only owns the mode registry and the visual styles.
"""
from __future__ import annotations

from PySide6.QtGui import QColor, QPalette
from PySide6.QtWidgets import QApplication

UI_MODES = ("classic", "visio", "edraw")
UI_MODE_NAMES = {"classic": "Classic", "visio": "Visio", "edraw": "EdrawMax"}
RIBBON_MODES = ("visio", "edraw")

_system_palette: QPalette | None = None


def _dark_palette() -> QPalette:
    p = QPalette()
    base, window, text = QColor("#1e1e1e"), QColor("#252526"), QColor("#e8e8e8")
    p.setColor(QPalette.ColorRole.Window, window)
    p.setColor(QPalette.ColorRole.WindowText, text)
    p.setColor(QPalette.ColorRole.Base, base)
    p.setColor(QPalette.ColorRole.AlternateBase, QColor("#2d2d2d"))
    p.setColor(QPalette.ColorRole.Text, text)
    p.setColor(QPalette.ColorRole.Button, QColor("#2d2d2d"))
    p.setColor(QPalette.ColorRole.ButtonText, text)
    p.setColor(QPalette.ColorRole.Highlight, QColor("#2b579a"))
    p.setColor(QPalette.ColorRole.HighlightedText, QColor("#ffffff"))
    p.setColor(QPalette.ColorRole.ToolTipBase, QColor("#2d2d2d"))
    p.setColor(QPalette.ColorRole.ToolTipText, text)
    p.setColor(QPalette.ColorRole.PlaceholderText, QColor("#9a9a9a"))
    disabled = QColor("#7a7a7a")
    for role in (QPalette.ColorRole.WindowText, QPalette.ColorRole.Text,
                 QPalette.ColorRole.ButtonText):
        p.setColor(QPalette.ColorGroup.Disabled, role, disabled)
    return p


def _light_palette() -> QPalette:
    p = QPalette()
    p.setColor(QPalette.ColorRole.Window, QColor("#f3f3f3"))
    p.setColor(QPalette.ColorRole.Base, QColor("#ffffff"))
    p.setColor(QPalette.ColorRole.Highlight, QColor("#2f7de1"))
    p.setColor(QPalette.ColorRole.HighlightedText, QColor("#ffffff"))
    p.setColor(QPalette.ColorRole.Link, QColor("#2f7de1"))
    return p


VISIO_QSS = """
QMainWindow, QDialog { background: #252526; }
QWidget { color: #e8e8e8; }
QMenuBar { background: #1b1b1b; color: #e8e8e8; }
QMenuBar::item:selected { background: #2b579a; }
QMenu { background: #252526; color: #e8e8e8; border: 1px solid #3f3f46; }
QMenu::item:selected { background: #2b579a; }
QToolBar { background: #1b1b1b; border: none; }
QToolButton { background: transparent; border: 1px solid transparent; border-radius: 3px; padding: 3px; }
QToolButton:hover { background: #3e3e42; }
QToolButton:pressed, QToolButton:checked { background: #2b579a; }
QToolButton:disabled { color: #7a7a7a; }
QDockWidget { color: #e8e8e8; }
QDockWidget::title { background: #1b1b1b; padding: 6px; text-align: left; }
QTabWidget::pane { border: none; background: #252526; }
QTabBar::tab { background: #1b1b1b; color: #c8c8c8; padding: 6px 14px; border: none; }
QTabBar::tab:selected { background: #252526; color: #ffffff; border-bottom: 2px solid #4a7ebb; }
QTabBar::tab:hover { color: #ffffff; }
QLineEdit, QPlainTextEdit, QTextEdit, QComboBox, QSpinBox {
    background: #1e1e1e; color: #e8e8e8; border: 1px solid #3f3f46; border-radius: 3px; padding: 3px; }
QComboBox::drop-down { border: none; }
QComboBox QAbstractItemView { background: #252526; color: #e8e8e8; selection-background-color: #2b579a; }
QPushButton { background: #2d2d2d; color: #e8e8e8; border: 1px solid #3f3f46; border-radius: 3px; padding: 5px 14px; }
QPushButton:hover { background: #3e3e42; }
QPushButton:default { background: #2b579a; border-color: #2b579a; }
QCheckBox, QRadioButton { color: #e8e8e8; }
QScrollBar:vertical { background: #1e1e1e; width: 12px; }
QScrollBar:horizontal { background: #1e1e1e; height: 12px; }
QScrollBar::handle { background: #4f4f4f; border-radius: 5px; min-height: 24px; min-width: 24px; }
QScrollBar::handle:hover { background: #6a6a6a; }
QScrollBar::add-line, QScrollBar::sub-line { height: 0; width: 0; }
QStatusBar { background: #1b1b1b; color: #c8c8c8; }
QLabel { color: #e8e8e8; }
QGroupBox { border: 1px solid #3f3f46; border-radius: 4px; margin-top: 10px; }
QGroupBox::title { color: #9db8dd; subcontrol-origin: margin; left: 8px; }
RibbonBar { background: #1b1b1b; }
RibbonBar QTabWidget::pane { background: #252526; border-bottom: 1px solid #3f3f46; }
RibbonBar QTabBar::tab { padding: 5px 16px; font-size: 13px; }
RibbonBar QTabBar::tab:selected { background: #252526; }
RibbonBar QLabel { color: #9a9a9a; }
PalettePanel { background: #1e1e1e; }
PalettePanel QLabel { color: #9db8dd; }
ColorStrip { background: #1b1b1b; }
"""

EDRAW_QSS = """
QMainWindow, QDialog { background: #f3f3f3; }
QMenuBar { background: #ffffff; }
QMenuBar::item:selected { background: #dcecfb; }
QMenu { background: #ffffff; border: 1px solid #d0d0d0; }
QMenu::item:selected { background: #dcecfb; }
QToolBar { background: #ffffff; border: none; border-bottom: 1px solid #e0e0e0; }
QToolButton { background: transparent; border: 1px solid transparent; border-radius: 3px; padding: 3px; }
QToolButton:hover { background: #e8f1fc; border-color: #bcd6f7; }
QToolButton:pressed, QToolButton:checked { background: #dcecfb; border-color: #2f7de1; }
QDockWidget::title { background: #ffffff; padding: 6px; border-bottom: 1px solid #e0e0e0; }
QTabWidget::pane { border: none; background: #ffffff; }
QTabBar::tab { background: #f3f3f3; padding: 6px 14px; border: none; color: #444444; }
QTabBar::tab:selected { background: #ffffff; color: #2f7de1; border-bottom: 2px solid #2f7de1; }
QLineEdit, QPlainTextEdit, QTextEdit, QComboBox, QSpinBox {
    background: #ffffff; border: 1px solid #c8c8c8; border-radius: 3px; padding: 3px; }
QComboBox::drop-down { border: none; }
QPushButton { background: #ffffff; border: 1px solid #c8c8c8; border-radius: 3px; padding: 5px 14px; }
QPushButton:hover { background: #e8f1fc; }
QPushButton:default { background: #2f7de1; color: #ffffff; border-color: #2f7de1; }
QScrollBar:vertical { background: #f0f0f0; width: 12px; }
QScrollBar:horizontal { background: #f0f0f0; height: 12px; }
QScrollBar::handle { background: #c4c4c4; border-radius: 5px; min-height: 24px; min-width: 24px; }
QScrollBar::handle:hover { background: #a6a6a6; }
QScrollBar::add-line, QScrollBar::sub-line { height: 0; width: 0; }
QStatusBar { background: #ffffff; border-top: 1px solid #e0e0e0; }
QGroupBox { border: 1px solid #d8d8d8; border-radius: 4px; margin-top: 10px; }
QGroupBox::title { color: #2f7de1; subcontrol-origin: margin; left: 8px; }
RibbonBar { background: #ffffff; }
RibbonBar QTabWidget::pane { background: #ffffff; border-bottom: 1px solid #e0e0e0; }
RibbonBar QTabBar::tab { padding: 5px 16px; font-size: 13px; }
RibbonBar QTabBar::tab:selected { background: #ffffff; }
RibbonBar QLabel { color: #808080; }
PalettePanel { background: #ffffff; }
PalettePanel QLabel { color: #2f7de1; }
ColorStrip { background: #ffffff; border-top: 1px solid #e0e0e0; }
"""

_STYLES = {"visio": VISIO_QSS, "edraw": EDRAW_QSS}


def apply_ui_mode(app: QApplication, mode: str) -> None:
    """Apply a mode's palette + stylesheet to the whole application."""
    global _system_palette
    if _system_palette is None:
        _system_palette = QPalette(app.palette())
    if mode == "visio":
        app.setPalette(_dark_palette())
        app.setStyleSheet(VISIO_QSS)
    elif mode == "edraw":
        app.setPalette(_light_palette())
        app.setStyleSheet(EDRAW_QSS)
    else:
        app.setPalette(QPalette(_system_palette))
        app.setStyleSheet("")
