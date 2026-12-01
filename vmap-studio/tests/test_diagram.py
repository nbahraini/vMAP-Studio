"""Diagramming module tests: model, connectors, libraries, editor window."""
import json

import pytest

from vmap.diagram.library import builtin_masters, categories
from vmap.diagram.model import (Connector, DiagramDocument, DiagramPage,
                                DiagramShape)


def test_document_round_trip():
    doc = DiagramDocument(title="Net")
    page = doc.page
    a = DiagramShape(name="A", kind="rect", x=10, y=20, w=100, h=50, text="Server")
    b = DiagramShape(name="B", kind="database", x=300, y=20, text="DB")
    page.shapes += [a, b]
    page.connectors.append(Connector(source_id=a.id, target_id=b.id, label="reads"))
    doc.pages.append(DiagramPage(name="Page 2"))
    clone = DiagramDocument.from_dict(json.loads(json.dumps(doc.to_dict())))
    assert clone.title == "Net" and len(clone.pages) == 2
    shapes = clone.page.shapes
    assert [s.name for s in shapes] == ["A", "B"]
    assert shapes[1].kind == "database"
    conn = clone.page.connectors[0]
    assert conn.source_id == shapes[0].id and conn.target_id == shapes[1].id


def test_connector_endpoints_follow_shapes():
    page = DiagramPage()
    a = DiagramShape(x=0, y=0, w=100, h=60)
    b = DiagramShape(x=300, y=0, w=100, h=60)
    page.shapes += [a, b]
    conn = Connector(source_id=a.id, target_id=b.id)
    start, end = conn.endpoints(page)
    assert start == (100.0, 30.0) and end == (300.0, 30.0)   # east of A, west of B
    b.x = 0.0
    b.y = 200.0                                              # move B directly below A
    start, end = conn.endpoints(page)
    assert start == (50.0, 60.0) and end == (50.0, 200.0)     # south of A, north of B


def test_builtin_library_categories():
    masters = builtin_masters()
    assert categories(masters) == ["Basic Shapes", "Flowchart"]
    kinds = {m.kind for m in masters}
    assert {"rect", "diamond", "database", "document", "terminator"} <= kinds
    assert all(m.id for m in masters) and len({m.id for m in masters}) == len(masters)


@pytest.fixture
def diagram_window(qapp, tmp_path):
    pytest.importorskip("PySide6")
    from vmap.diagram.window import DiagramWindow
    win = DiagramWindow()
    win.show()
    qapp.processEvents()
    yield win
    win.stack.setClean()
    win.close()
    qapp.processEvents()


def test_window_places_shape_and_connects(diagram_window, qapp):
    from PySide6.QtCore import QPointF
    win = diagram_window
    master = next(m for m in win.masters if m.name == "Process")
    win.view.set_tool("shape", master=master)
    win.view._place_shape(QPointF(200, 150))
    win.view.set_tool("shape", master=master)
    win.view._place_shape(QPointF(450, 150))
    page = win.scene.page
    assert len(page.shapes) == 2
    first, second = page.shapes
    win.view._connector_source = first
    win.view._connector_click(QPointF(450, 150))
    assert len(page.connectors) == 1
    conn = page.connectors[0]
    assert {conn.source_id, conn.target_id} == {first.id, second.id}
    # undo removes the connector, then the shapes
    win.stack.undo()
    assert len(page.connectors) == 0
    win.stack.undo()
    win.stack.undo()
    assert len(page.shapes) == 0
    win.stack.redo()
    assert len(page.shapes) == 1


def _place(win, name, x, y):
    from PySide6.QtCore import QPointF
    master = next(m for m in win.masters if m.name == name)
    win.view.set_tool("shape", master=master)
    win.view._place_shape(QPointF(x, y))
    return win.scene.page.shapes[-1]


def test_align_and_distribute(diagram_window):
    win = diagram_window
    a = _place(win, "Process", 100, 100)
    b = _place(win, "Process", 300, 160)
    c = _place(win, "Process", 520, 130)
    for item in win.scene.shape_items.values():
        item.setSelected(True)
    win.view.align_selection("left")
    assert a.x == b.x == c.x == min(s.x for s in (a, b, c))
    win.view.align_selection("top")
    assert a.y == b.y == c.y
    # spread them unevenly, then distribute horizontally by centres
    a.x, b.x, c.x = 0.0, 130.0, 600.0
    win.view.distribute_selection("h")
    centres = sorted(s.x + s.w / 2 for s in (a, b, c))
    gaps = [centres[i + 1] - centres[i] for i in range(2)]
    assert abs(gaps[0] - gaps[1]) < 0.01
    win.stack.undo()
    win.stack.undo()
    win.stack.undo()


def test_layers_hide_lock_and_assign(diagram_window):
    win = diagram_window
    shape = _place(win, "Process", 200, 200)
    item = win.scene.shape_items[shape.id]
    assert item.isVisible()
    win._add_layer()
    assert len(win.scene.page.layers) == 2
    layer2 = win.scene.page.layers[1]
    win.layers_list.setCurrentRow(1)
    win._assign_selected_to_layer()
    assert shape.layer_id == layer2.id
    layer2.visible = False
    win.scene.apply_layers()
    assert not item.isVisible()
    layer2.visible = True
    layer2.locked = True
    win.scene.apply_layers()
    from PySide6.QtWidgets import QGraphicsItem
    assert not item.flags() & QGraphicsItem.GraphicsItemFlag.ItemIsMovable
    win._delete_layer()
    assert len(win.scene.page.layers) == 1
    assert shape.layer_id == win.scene.page.layers[0].id


def test_svg_export_and_import(diagram_window, tmp_path):
    win = diagram_window
    shape = _place(win, "Process", 240, 200)
    shape.text = "Exported"
    out = tmp_path / "page.svg"
    assert win.export_svg(out)
    text = out.read_text(encoding="utf-8")
    assert "<svg" in text and "Exported" in text

    source = tmp_path / "icon.svg"
    source.write_text('<svg xmlns="http://www.w3.org/2000/svg" width="80" height="40">'
                      '<rect width="80" height="40" fill="#ff0000"/></svg>', encoding="utf-8")
    assert win.import_svg(source)
    imported = win.scene.page.shapes[-1]
    assert imported.kind == "svg" and imported.w == 80.0 and imported.h == 40.0
    clone = DiagramDocument.from_dict(win.document.to_dict())
    assert clone.page.shapes[-1].extras["svg"].startswith("<svg")


def test_window_save_and_reopen(diagram_window, tmp_path):
    from PySide6.QtCore import QPointF
    win = diagram_window
    master = next(m for m in win.masters if m.name == "Database")
    win.view.set_tool("shape", master=master)
    win.view._place_shape(QPointF(300, 200))
    target = tmp_path / "d.vdiag.json"
    win.path = target
    assert win.save_document()
    data = json.loads(target.read_text(encoding="utf-8"))
    assert data["pages"][0]["shapes"][0]["kind"] == "database"
    clone = DiagramDocument.from_dict(data)
    assert clone.page.shapes[0].name == "Database"
