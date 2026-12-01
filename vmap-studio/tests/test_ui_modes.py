"""UI mode tests: Classic / Visio (dark ribbon) / EdrawMax (light ribbon)."""
import pytest

pytest.importorskip("PySide6")


@pytest.fixture
def window(qapp, tmp_path):
    from vmap.ui.context import AppContext
    from vmap.ui.mainwindow import MainWindow
    ctx = AppContext.create(tmp_path / "data")
    win = MainWindow(ctx)
    win.show()
    qapp.processEvents()
    yield win
    win.document.undo_stack.set_clean()
    win.close()
    qapp.processEvents()
    win.deleteLater()
    qapp.processEvents()
    ctx.db.close()


def test_default_mode_is_classic(window):
    assert window._ui_mode == "classic"
    assert window.menuBar().isVisible()
    assert window.ribbon.isHidden()
    assert window.color_strip.isHidden()
    assert window.nav_dock.windowTitle() == "Overview"


def test_visio_mode_shows_dark_ribbon_and_shapes(window, qapp):
    window._apply_ui_mode("visio")
    qapp.processEvents()
    assert window._ui_mode == "visio"
    assert window.ribbon.isVisible()
    assert not window.menuBar().isVisible()
    assert window.color_strip.isHidden()
    assert window.nav_dock.windowTitle() == "Shapes"
    assert window.ribbon.tabs.count() == 10
    assert window._pref("ui/mode") == "visio"
    # the Shapes palette sets the selected topic's shape
    root = window.view.sheet.root
    window.palette_panel.shape_chosen.emit("ellipse")
    assert root.style.get("shape") == "ellipse"


def test_edraw_mode_libraries_and_colour_strip(window, qapp):
    window._apply_ui_mode("edraw")
    qapp.processEvents()
    assert window.ribbon.isVisible()
    assert window.color_strip.isVisible()
    assert window.nav_dock.windowTitle() == "Libraries"
    assert window.ribbon.tabs.count() == 7
    root = window.view.sheet.root
    window.color_strip.fill_chosen.emit("#e60012")
    assert root.style.get("fill") == "#e60012"
    window.palette_panel.structure_chosen.emit("orgchart")
    assert window.view.sheet.structure == "orgchart"


def test_switch_back_to_classic_restores_menus(window, qapp):
    window._apply_ui_mode("visio")
    window._apply_ui_mode("classic")
    qapp.processEvents()
    assert window.menuBar().isVisible()
    assert window.ribbon.isHidden()
    assert window.nav_dock.windowTitle() == "Overview"
    assert window.mode_actions["classic"].isChecked()


def test_mode_survives_restart(qapp, tmp_path):
    from vmap.ui.context import AppContext
    from vmap.ui.mainwindow import MainWindow
    data = tmp_path / "data"
    ctx = AppContext.create(data)
    win = MainWindow(ctx)
    win._apply_ui_mode("edraw")
    win.document.undo_stack.set_clean()
    win.close()
    qapp.processEvents()
    ctx.db.close()

    ctx2 = AppContext.create(data)
    win2 = MainWindow(ctx2)
    try:
        assert win2._ui_mode == "edraw"
        assert win2.nav_dock.windowTitle() == "Libraries"
    finally:
        win2.document.undo_stack.set_clean()
        win2.close()
        qapp.processEvents()
        ctx2.db.close()
