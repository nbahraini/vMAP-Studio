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
    assert categories(masters) == ["Basic Shapes", "Flowchart", "BPMN", "UML", "Network", "ERD",
                                   "Electrical", "P&ID", "HVAC", "Floor Plan",
                                   "Rack", "Storage / SAN"]
    kinds = {m.kind for m in masters}
    assert {"rect", "diamond", "database", "document", "terminator"} <= kinds
    assert all(m.id for m in masters) and len({m.id for m in masters}) == len(masters)
    import xml.etree.ElementTree as ET
    for master in masters:
        if master.svg:
            ET.fromstring(master.svg)  # artwork must be valid XML
    assert len(masters) >= 92
    for category in ("Electrical", "P&ID", "HVAC", "Floor Plan"):
        assert sum(1 for m in masters if m.category == category) >= 8
    for category in ("Rack", "Storage / SAN"):
        assert sum(1 for m in masters if m.category == category) >= 6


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


def _write_vssx(path):
    import zipfile
    ns = 'xmlns="http://schemas.microsoft.com/office/visio/2012/main"'
    rns = 'xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"'
    masters = (f'<Masters {ns} {rns}>'
               '<Master ID="2" NameU="Rectangle" Name="Rectangle"><Rel r:id="rId1"/></Master>'
               '<Master ID="5" NameU="Ellipse" Name="Ellipse"><Rel r:id="rId2"/></Master></Masters>')
    rels = ('<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
            '<Relationship Id="rId1" Type="t" Target="master1.xml"/>'
            '<Relationship Id="rId2" Type="t" Target="master2.xml"/></Relationships>')
    rows = "".join(f'<Row T="RelLineTo"><Cell N="X" V="{x}"/><Cell N="Y" V="{y}"/></Row>'
                   for x, y in ((1, 0), (1, 1), (0, 1), (0, 0)))
    master1 = (f'<MasterContents {ns}><Shape ID="1" Type="Shape">'
               '<Cell N="Width" V="1.5"/><Cell N="Height" V="0.75"/>'
               '<Cell N="FillForegnd" V="#FF8800"/><Cell N="LineColor" V="#003366"/>'
               f'<Section N="Geometry">{rows}</Section><Text>Box</Text>'
               '</Shape></MasterContents>')
    master2 = (f'<MasterContents {ns}><Shape ID="2" Type="Shape">'
               '<Cell N="Width" V="1"/><Cell N="Height" V="1"/>'
               '<Section N="Geometry"><Row T="EllipseTo"><Cell N="X" V="1"/>'
               '<Cell N="Y" V="0.5"/></Row></Section></Shape></MasterContents>')
    with zipfile.ZipFile(path, "w") as package:
        package.writestr("[Content_Types].xml", "<Types/>")
        package.writestr("visio/masters/masters.xml", masters)
        package.writestr("visio/masters/_rels/masters.xml.rels", rels)
        package.writestr("visio/masters/master1.xml", master1)
        package.writestr("visio/masters/master2.xml", master2)


def test_vssx_import(tmp_path):
    from vmap.diagram.stencils import import_vssx
    path = tmp_path / "acme-shapes.vssx"
    _write_vssx(path)
    masters, report = import_vssx(path)
    assert len(masters) == 2
    rect, ellipse = masters
    assert rect.name == "Rectangle" and rect.kind == "rect"
    assert rect.width == pytest.approx(108.0) and rect.height == pytest.approx(54.0)  # inches -> points
    assert rect.fill == "#FF8800" and rect.stroke == "#003366"
    assert rect.category == "acme-shapes"
    assert rect.extras["visio_master_xml"].startswith("<MasterContents")
    assert rect.extras["visio_text"] == "Box"
    assert ellipse.kind == "ellipse"
    assert report and "Imported 2" in report[0]


def test_templates_build_documents():
    from vmap.diagram.templates import TEMPLATES
    flow = TEMPLATES["Flowchart"]()
    assert len(flow.page.shapes) >= 6 and len(flow.page.connectors) >= 5
    network = TEMPLATES["Network Diagram"]()
    assert network.page.shapes and all(s.kind == "svg" for s in network.page.shapes)
    assert len(TEMPLATES["Organization Chart"]().page.shapes) == 10
    roundtrip = DiagramDocument.from_dict(TEMPLATES["UML Class Diagram"]().to_dict())
    assert len(roundtrip.page.shapes) == 3


class _FakeDB:
    def __init__(self):
        self.store = {}

    def get(self, key, default=None):
        return self.store.get(key, default)

    def set(self, key, value):
        self.store[key] = value


class _FakeCtx:
    def __init__(self):
        self.db = _FakeDB()


def test_custom_stencil_persists(qapp, tmp_path):
    from vmap.diagram.window import DiagramWindow
    ctx = _FakeCtx()
    win = DiagramWindow(ctx=ctx)
    shape = _place(win, "Process", 300, 300)
    win.scene.shape_items[shape.id].setSelected(True)
    win._add_selection_to_stencil(name="My Widget")
    assert any(m.category == "My Shapes" and m.name == "My Widget" for m in win.masters)
    win.stack.setClean()
    win.close()
    win2 = DiagramWindow(ctx=ctx)
    assert any(m.name == "My Widget" for m in win2.masters)
    win2.stack.setClean()
    win2.close()


def test_vsdx_round_trip(tmp_path):
    from vmap.diagram.model import Connector, DiagramShape, Layer
    from vmap.diagram.vsdx import export_vsdx, import_vsdx
    doc = DiagramDocument(title="Round Trip")
    page = doc.page
    page.layers.append(Layer(name="Background"))
    a = DiagramShape(kind="rect", x=100, y=80, w=140, h=60, text="Start Here",
                     fill="#ffcc00", stroke="#333333", properties={"Owner": "Ops"})
    b = DiagramShape(kind="ellipse", x=100, y=240, w=120, h=80, text="Check",
                     rotation=15.0, layer_id=page.layers[1].id)
    page.shapes += [a, b]
    page.connectors.append(Connector(source_id=a.id, target_id=b.id, label="flow"))
    out = tmp_path / "round.vsdx"
    report = export_vsdx(doc, out)
    assert report and out.exists()
    import zipfile
    with zipfile.ZipFile(out) as package:
        names = set(package.namelist())
    assert {"[Content_Types].xml", "visio/document.xml", "visio/pages/pages.xml",
            "visio/pages/page1.xml", "_rels/.rels"} <= names
    doc2, _report2 = import_vsdx(out)
    shapes = doc2.page.shapes
    assert len(shapes) == 2 and len(doc2.page.connectors) == 1
    ra = next(s for s in shapes if s.text == "Start Here")
    assert ra.kind == "rect" and abs(ra.x - 100) < 1 and abs(ra.w - 140) < 1
    assert ra.fill == "#ffcc00" and ra.properties.get("Owner") == "Ops"
    el = next(s for s in shapes if s.text == "Check")
    assert el.kind == "ellipse" and abs(el.rotation - 15.0) < 0.5
    background = next(l for l in doc2.page.layers if l.name == "Background")
    assert el.layer_id == background.id
    conn = doc2.page.connectors[0]
    assert {conn.source_id, conn.target_id} == {ra.id, el.id} and conn.label == "flow"


def _write_foreign_vsdx(path):
    import zipfile
    ns = 'xmlns="http://schemas.microsoft.com/office/visio/2012/main"'
    rns = 'xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"'
    prns = 'xmlns="http://schemas.openxmlformats.org/package/2006/relationships"'
    masters = (f'<Masters {ns} {rns}>'
               '<Master ID="2" NameU="Process" Name="Process"><Rel r:id="rId1"/></Master></Masters>')
    mrels = f'<Relationships {prns}><Relationship Id="rId1" Type="t" Target="master1.xml"/></Relationships>'
    rows = "".join(f'<Row T="RelLineTo"><Cell N="X" V="{x}"/><Cell N="Y" V="{y}"/></Row>'
                   for x, y in ((1, 0), (1, 1), (0, 1), (0, 0)))
    master1 = (f'<MasterContents {ns}><Shape ID="1" Type="Shape">'
               '<Cell N="Width" V="1.5"/><Cell N="Height" V="0.75"/>'
               f'<Section N="Geometry">{rows}</Section></Shape></MasterContents>')
    pages = (f'<Pages {ns} {rns}><Page ID="0" NameU="Page-1" Name="Page-1">'
             '<PageSheet><Cell N="PageWidth" V="11"/><Cell N="PageHeight" V="8.5"/>'
             '<Section N="Layer"><Row IX="0"><Cell N="Name" V="Background"/>'
             '<Cell N="Visible" V="1"/><Cell N="Lock" V="0"/></Row></Section></PageSheet>'
             '<Rel r:id="rId1"/></Page></Pages>')
    prels = f'<Relationships {prns}><Relationship Id="rId1" Type="t" Target="page1.xml"/></Relationships>'
    page1 = (f'<PageContents {ns}><Shapes>'
             '<Shape ID="1" NameU="Process" Name="Process" Type="Shape" Master="2">'
             '<Cell N="PinX" V="2"/><Cell N="PinY" V="6"/><Cell N="LayerMember" V="0"/>'
             '<Text>From Master</Text></Shape>'
             '<Shape ID="2" NameU="Ellipse" Name="Ellipse" Type="Shape">'
             '<Cell N="PinX" V="5"/><Cell N="PinY" V="6"/><Cell N="Width" V="1.4"/>'
             '<Cell N="Height" V="1"/>'
             '<Section N="Geometry"><Row T="EllipseTo"><Cell N="X" V="1.4"/>'
             '<Cell N="Y" V="0.5"/></Row></Section><Text>Oval</Text></Shape>'
             '<Shape ID="3" NameU="Connector" Name="Connector" Type="Shape">'
             '<Cell N="BeginX" V="2.75"/><Cell N="BeginY" V="6"/>'
             '<Cell N="EndX" V="4.3"/><Cell N="EndY" V="6"/>'
             '<Cell N="LineEndArrow" V="4"/></Shape>'
             '</Shapes><Connects>'
             '<Connect FromSheet="3" FromCell="BeginX" ToSheet="1" ToCell="PinX"/>'
             '<Connect FromSheet="3" FromCell="EndX" ToSheet="2" ToCell="PinX"/>'
             '</Connects></PageContents>')
    with zipfile.ZipFile(path, "w") as package:
        package.writestr("[Content_Types].xml", "<Types/>")
        package.writestr("visio/masters/masters.xml", masters)
        package.writestr("visio/masters/_rels/masters.xml.rels", mrels)
        package.writestr("visio/masters/master1.xml", master1)
        package.writestr("visio/pages/pages.xml", pages)
        package.writestr("visio/pages/_rels/pages.xml.rels", prels)
        package.writestr("visio/pages/page1.xml", page1)


def test_vsdx_import_foreign_file(tmp_path):
    from vmap.diagram.vsdx import import_vsdx
    path = tmp_path / "foreign.vsdx"
    _write_foreign_vsdx(path)
    doc, report = import_vsdx(path)
    page = doc.page
    assert abs(page.width - 792.0) < 1 and abs(page.height - 612.0) < 1
    assert len(page.shapes) == 2 and len(page.connectors) == 1
    from_master = next(s for s in page.shapes if s.text == "From Master")
    assert from_master.kind == "rect"  # kind/size inherited from the master
    assert abs(from_master.w - 108.0) < 1 and abs(from_master.x - 90.0) < 1
    assert abs(from_master.y - 153.0) < 1
    background = next(l for l in page.layers if l.name == "Background")
    assert from_master.layer_id == background.id
    oval = next(s for s in page.shapes if s.text == "Oval")
    assert oval.kind == "ellipse"
    conn = page.connectors[0]
    assert {conn.source_id, conn.target_id} == {from_master.id, oval.id}
    assert conn.arrow_end is True
    assert "Imported 1 page" in report[0]


def _write_odg(path):
    import zipfile
    office = 'xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"'
    draw = 'xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0"'
    svg = 'xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0"'
    style = 'xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"'
    text = 'xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"'
    fo = 'xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0"'
    content = f'''<office:document-content {office} {draw} {svg} {style} {text} {fo}>
<office:automatic-styles>
<style:style style:name="gr1" style:family="graphic">
<style:graphic-properties draw:fill="solid" draw:fill-color="#FF8800"
 svg:stroke-color="#003366" svg:stroke-width="0.05cm"/>
</style:style>
<style:style style:name="pa1" style:family="paragraph">
<style:text-properties fo:font-size="12pt" fo:font-weight="bold"/>
</style:style>
<style:page-layout style:name="pm1"><style:page-layout-properties
 fo:page-width="29.7cm" fo:page-height="21cm"/></style:page-layout>
</office:automatic-styles>
<office:styles>
<style:master-page style:name="Default" style:page-layout-name="pm1"/>
</office:styles>
<office:body><office:drawing>
<draw:page draw:name="Page1" draw:master-page-name="Default">
<draw:rect xml:id="s1" draw:style-name="gr1" svg:x="1cm" svg:y="1cm"
 svg:width="4cm" svg:height="2cm"><text:p text:style-name="pa1">Box One</text:p></draw:rect>
<draw:ellipse xml:id="s2" draw:style-name="gr1" svg:x="8cm" svg:y="1cm"
 svg:width="3cm" svg:height="3cm"><text:p>Oval</text:p></draw:ellipse>
<draw:connector draw:start-shape="s1" draw:end-shape="s2" draw:type="line"/>
<draw:line svg:x1="2cm" svg:y1="6cm" svg:x2="9cm" svg:y2="6cm"/>
</draw:page>
</office:drawing></office:body></office:document-content>'''
    with zipfile.ZipFile(path, "w") as package:
        package.writestr("mimetype", "application/vnd.oasis.opendocument.graphics")
        package.writestr("content.xml", content)


def test_odg_import(tmp_path):
    from vmap.diagram.odg import import_odg
    path = tmp_path / "legacy.odg"
    _write_odg(path)
    doc, report = import_odg(path)
    page = doc.page
    assert abs(page.width - 841.9) < 1 and abs(page.height - 595.3) < 1
    assert len(page.shapes) == 2
    rect = next(s for s in page.shapes if s.text == "Box One")
    assert rect.kind == "rect" and rect.fill == "#FF8800" and rect.stroke == "#003366"
    assert abs(rect.x - 28.35) < 0.1 and abs(rect.w - 113.4) < 0.1
    assert rect.bold is True and rect.font_size == 12.0
    oval = next(s for s in page.shapes if s.text == "Oval")
    assert oval.kind == "ellipse"
    glued = [c for c in page.connectors if c.source_id]
    free = [c for c in page.connectors if not c.source_id]
    assert len(glued) == 1 and len(free) == 1
    assert {glued[0].source_id, glued[0].target_id} == {rect.id, oval.id}
    assert glued[0].kind == "straight"
    assert "Imported 1 page" in report[0]


def test_vsd_adapter_requires_libreoffice(monkeypatch):
    import vmap.diagram.vsd as vsd
    monkeypatch.setattr(vsd, "libreoffice_path", lambda: None)
    with pytest.raises(ValueError, match="LibreOffice"):
        vsd.import_vsd("anything.vsd")


def _servers_doc():
    doc = DiagramDocument(title="Servers")
    a = DiagramShape(kind="rect", x=0, y=0, text="web-01")
    b = DiagramShape(kind="rect", x=200, y=0, text="db-01")
    c = DiagramShape(kind="rect", x=400, y=0, text="cache-01")
    doc.page.shapes += [a, b, c]
    return doc, a, b, c


def test_data_link_csv_and_graphics(tmp_path):
    from vmap.diagram.data import (link_dataset, load_dataset, refresh_datasets,
                                   set_data_graphics)
    csv_path = tmp_path / "servers.csv"
    csv_path.write_text("host,status,load\nweb-01,up,20\ndb-01,down,95\nghost-01,up,5\n",
                        encoding="utf-8")
    doc, a, b, c = _servers_doc()
    dataset = load_dataset(csv_path)
    report = link_dataset(doc, dataset, "host")
    assert a.data_link == {"dataset": "servers", "key": "web-01"}
    assert a.properties["status"] == "up" and b.properties["load"] == "95"
    assert c.data_link is None
    assert any("ghost-01" in line for line in report)
    set_data_graphics(doc, "status", "category")
    assert a.fill != b.fill  # up vs down get different colours
    set_data_graphics(doc, "load", "numeric")
    assert a.fill != b.fill  # gradient: 20 vs 95
    set_data_graphics(doc, "status", "callout")
    assert a.extras["callout"] == "status: up"
    # refresh picks up edited values
    csv_path.write_text("host,status,load\nweb-01,down,88\ndb-01,up,10\n", encoding="utf-8")
    refresh_datasets(doc)
    assert a.properties["status"] == "down"
    assert a.extras["callout"] == "status: down"
    # datasets + links survive a document round-trip
    clone = DiagramDocument.from_dict(json.loads(json.dumps(doc.to_dict())))
    assert clone.datasets and clone.datasets[0]["name"] == "servers"
    assert clone.page.shapes[0].data_link["key"] == "web-01"
    assert clone.data_graphics["mode"] == "callout"


def test_data_link_json(tmp_path):
    from vmap.diagram.data import link_dataset, load_dataset
    json_path = tmp_path / "nodes.json"
    json_path.write_text('[{"node": "web-01", "role": "frontend"}]', encoding="utf-8")
    doc, a, _b, _c = _servers_doc()
    link_dataset(doc, load_dataset(json_path), "node")
    assert a.properties["role"] == "frontend"


def test_window_link_data(diagram_window, tmp_path):
    csv_path = tmp_path / "hosts.csv"
    csv_path.write_text("host,state\nAlpha,on\nBeta,off\n", encoding="utf-8")
    win = diagram_window
    from vmap.diagram.model import DiagramShape
    win.document.page.shapes.append(DiagramShape(kind="rect", text="Alpha"))
    report = win.link_data_file(csv_path, "host")
    assert any("Linked 1 shape" in line for line in report)
    shape = win.document.page.shapes[-1]
    assert shape.properties["state"] == "on"
    win.apply_data_graphics("state", "callout")
    assert shape.extras["callout"] == "state: on"


_AI_ANSWER = """```json
{"title": "Login Flow",
 "shapes": [{"name": "start", "kind": "terminator", "text": "Start"},
            {"name": "enter", "kind": "rect", "text": "Enter credentials"},
            {"name": "check", "kind": "diamond", "text": "Valid?"},
            {"name": "dash", "kind": "rect", "text": "Dashboard"},
            {"name": "err", "kind": "rect", "text": "Show error"},
            {"name": "weird", "kind": "hologram", "text": "Mystery"}],
 "connectors": [{"from": "start", "to": "enter"},
                {"from": "enter", "to": "check"},
                {"from": "check", "to": "dash", "label": "Yes"},
                {"from": "check", "to": "err", "label": "No"},
                {"from": "err", "to": "enter"},
                {"from": "check", "to": "nowhere"}]}
```"""


def test_ai_pipeline_with_fake_transport():
    from vmap.diagram.ai import generate_diagram
    seen = {}
    def fake(prompt):
        seen["prompt"] = prompt
        return _AI_ANSWER
    doc, report = generate_diagram("login flowchart", transport=fake)
    assert "login" in seen["prompt"]
    assert doc.title == "Login Flow"
    texts = {s.name: s for s in doc.page.shapes}
    assert len(texts) == 6
    assert texts["weird"].kind == "rect"            # unknown kind replaced
    assert len(doc.page.connectors) == 5            # bad-endpoint connector dropped
    assert any("nowhere" in note for note in report)
    ys = {name: s.y for name, s in texts.items()}
    assert ys["start"] < ys["enter"] < ys["check"] < ys["dash"]
    assert ys["dash"] == ys["err"]                  # same layer, side by side
    labels = {c.label for c in doc.page.connectors}
    assert {"Yes", "No"} <= labels


def test_ai_requires_key_without_transport():
    from vmap.diagram.ai import generate_diagram
    import os
    old = os.environ.pop("GEMINI_API_KEY", None)
    try:
        with pytest.raises(ValueError, match="API key"):
            generate_diagram("anything")
    finally:
        if old is not None:
            os.environ["GEMINI_API_KEY"] = old


def test_window_ai_generate(diagram_window):
    win = diagram_window
    ok, report = win.ai_generate("login", transport=lambda prompt: _AI_ANSWER)
    assert ok and win.document.title == "Login Flow"
    assert len(win.document.page.shapes) == 6


def test_mermaid_import_and_export():
    from vmap.diagram.textio import export_mermaid, import_mermaid
    doc, _report = import_mermaid(
        "flowchart TD\n"
        "    A([Start]) --> B[Enter data]\n"
        "    B --> C{Valid?}\n"
        "    C -->|Yes| D[(Database)]\n"
        "    C -->|No| B\n")
    by_text = {s.text: s for s in doc.page.shapes}
    assert by_text["Start"].kind == "terminator"
    assert by_text["Valid?"].kind == "diamond"
    assert by_text["Database"].kind == "database"
    labels = {c.label for c in doc.page.connectors}
    assert {"Yes", "No"} <= labels
    out = export_mermaid(doc)
    assert out.startswith("flowchart TD")
    assert '-->|Yes|' in out and '{' in out


def test_plantuml_import():
    from vmap.diagram.textio import import_plantuml
    doc, _report = import_plantuml(
        "@startuml\nstart\n:Receive order;\nif (In stock?) then (yes)\n"
        ":Ship order;\nelse (no)\n:Backorder;\nendif\n:Send invoice;\nstop\n@enduml\n")
    texts = [s.text for s in doc.page.shapes]
    assert "In stock?" in texts and "Ship order" in texts and "Backorder" in texts
    invoice = next(s for s in doc.page.shapes if s.text == "Send invoice")
    incoming = [c for c in doc.page.connectors if c.target_id == invoice.id]
    assert len(incoming) == 2  # both branches merge


def test_dot_import():
    from vmap.diagram.textio import import_dot
    doc, _report = import_dot(
        'digraph G {\n a [label="Web", shape=box];\n b [label="Store", shape=cylinder];\n'
        ' a -> b [label="writes"];\n}\n')
    by_text = {s.text: s for s in doc.page.shapes}
    assert by_text["Store"].kind == "database"
    assert doc.page.connectors[0].label == "writes"


def test_xlsx_and_sqlite_datasets(tmp_path):
    import sqlite3
    import zipfile
    from vmap.diagram.data import load_dataset
    xlsx = tmp_path / "inv.xlsx"
    shared = ('<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">'
              "<si><t>host</t></si><si><t>web-01</t></si></sst>")
    sheet = ('<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">'
             '<sheetData><row r="1"><c r="A1" t="s"><v>0</v></c></row>'
             '<row r="2"><c r="A2" t="s"><v>1</v></c></row></sheetData></worksheet>')
    with zipfile.ZipFile(xlsx, "w") as package:
        package.writestr("xl/sharedStrings.xml", shared)
        package.writestr("xl/worksheets/sheet1.xml", sheet)
    dataset = load_dataset(xlsx)
    assert dataset["columns"] == ["host"] and dataset["rows"][0]["host"] == "web-01"
    db = tmp_path / "inv.db"
    conn = sqlite3.connect(db)
    conn.execute("CREATE TABLE hosts (host TEXT, state TEXT)")
    conn.execute("INSERT INTO hosts VALUES ('db-01', 'on')")
    conn.commit()
    conn.close()
    dataset = load_dataset(db)
    assert dataset["rows"][0] == {"host": "db-01", "state": "on"}


def test_ai_modify_with_fake_transport():
    from vmap.diagram.ai import generate_diagram, modify_diagram
    doc, _ = generate_diagram("login", transport=lambda prompt: _AI_ANSWER)
    revised_answer = _AI_ANSWER.replace(
        '{"name": "weird", "kind": "hologram", "text": "Mystery"}',
        '{"name": "reset", "kind": "rect", "text": "Reset password"}').replace(
        '{"from": "check", "to": "nowhere"}', '{"from": "err", "to": "reset"}')
    seen = {}
    def fake(prompt):
        seen["prompt"] = prompt
        return revised_answer
    revised, report = modify_diagram(doc, "add a password reset step", transport=fake)
    assert "Login Flow" in seen["prompt"] and "Enter credentials" in seen["prompt"]
    assert any(s.text == "Reset password" for s in revised.page.shapes)
    assert any("Layout was regenerated" in line for line in report)


def test_window_import_text(diagram_window):
    win = diagram_window
    ok, _report = win.import_text_content("flowchart TD\n A[One] --> B[Two]\n")
    assert ok and len(win.document.page.shapes) == 2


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
