"""Built-in document templates: starter diagrams built on the native model."""
from __future__ import annotations

from vmap.diagram.library import builtin_masters
from vmap.diagram.model import Connector, DiagramDocument, DiagramShape


def _shape(kind: str, x: float, y: float, w: float, h: float, text: str,
           fill: str = "#d5e8d4", stroke: str = "#82b366", **kw) -> DiagramShape:
    return DiagramShape(kind=kind, x=x, y=y, w=w, h=h, text=text, name=text,
                        fill=fill, stroke=stroke, **kw)


def _connect(a: DiagramShape, b: DiagramShape, label: str = "") -> Connector:
    return Connector(source_id=a.id, target_id=b.id, label=label)


def blank() -> DiagramDocument:
    return DiagramDocument(title="Untitled Diagram")


def flowchart() -> DiagramDocument:
    doc = DiagramDocument(title="Flowchart")
    page = doc.page
    start = _shape("terminator", 330, 30, 160, 50, "Start")
    read = _shape("parallelogram", 325, 130, 170, 60, "Read input")
    process = _shape("rect", 330, 240, 160, 60, "Process data")
    decision = _shape("diamond", 340, 350, 140, 90, "Valid?")
    fix = _shape("rect", 570, 365, 150, 60, "Fix errors", fill="#f8cecc", stroke="#b85450")
    end = _shape("terminator", 330, 500, 160, 50, "End")
    page.shapes += [start, read, process, decision, fix, end]
    page.connectors += [_connect(start, read), _connect(read, process),
                        _connect(process, decision), _connect(decision, end, "Yes"),
                        _connect(decision, fix, "No"), _connect(fix, read)]
    return doc


def org_chart() -> DiagramDocument:
    doc = DiagramDocument(title="Organization Chart")
    page = doc.page
    style = {"fill": "#dae8fc", "stroke": "#6c8ebf"}
    ceo = _shape("rect", 330, 30, 170, 55, "Chief Executive", **style)
    page.shapes.append(ceo)
    for i, title in enumerate(("Engineering", "Operations", "Finance")):
        manager = _shape("rect", 90 + i * 250, 160, 170, 55, title, **style)
        page.shapes.append(manager)
        page.connectors.append(_connect(ceo, manager))
        for j in range(2):
            report = _shape("rect", 55 + i * 250 + j * 105, 290, 95, 48, "Team", **style)
            page.shapes.append(report)
            page.connectors.append(_connect(manager, report))
    return doc


def network() -> DiagramDocument:
    doc = DiagramDocument(title="Network Diagram")
    page = doc.page
    masters = {m.name: m for m in builtin_masters()}

    def device(name: str, x: float, y: float, label: str) -> DiagramShape:
        master = masters[name]
        return DiagramShape(kind="svg", x=x, y=y, w=master.width, h=master.height,
                            name=label, text=label, master_id=master.id,
                            extras={"svg": master.svg})

    internet = device("Cloud", 340, 20, "Internet")
    router = device("Router", 360, 150, "Router")
    switch = device("Switch", 350, 290, "Core Switch")
    server = device("Server", 200, 430, "Server")
    workstation = device("Workstation", 520, 430, "Workstation")
    page.shapes += [internet, router, switch, server, workstation]
    page.connectors += [_connect(internet, router), _connect(router, switch),
                        _connect(switch, server), _connect(switch, workstation)]
    return doc


def uml_class() -> DiagramDocument:
    doc = DiagramDocument(title="UML Class Diagram")
    page = doc.page
    masters = {m.name: m for m in builtin_masters()}
    master = masters["Class"]

    def cls(x: float, y: float, label: str) -> DiagramShape:
        return DiagramShape(kind="svg", x=x, y=y, w=master.width, h=master.height,
                            name=label, text=label, master_id=master.id,
                            extras={"svg": master.svg})

    animal = cls(320, 40, "Animal")
    dog = cls(170, 260, "Dog")
    cat = cls(480, 260, "Cat")
    page.shapes += [animal, dog, cat]
    page.connectors += [_connect(dog, animal), _connect(cat, animal)]
    return doc


TEMPLATES = {"Blank": blank, "Flowchart": flowchart, "Organization Chart": org_chart,
             "Network Diagram": network, "UML Class Diagram": uml_class}
