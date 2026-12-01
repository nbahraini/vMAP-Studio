"""Text diagram interchange (Phase 9).

Import Mermaid flowcharts, PlantUML activity diagrams and Graphviz DOT
graphs into native documents, and export documents back to Mermaid.
Parsers cover the common subsets and report anything they skip; layout
is shared with the AI engine (diagram/ai.py layout_document).
"""
from __future__ import annotations

import re
from typing import Any

from vmap.diagram.ai import layout_document
from vmap.diagram.model import DiagramDocument

_ID = r"[A-Za-z0-9_]+"
_NODE_FORMS = [  # (regex on the text after the id, kind, group with the label)
    (r"\[\((.*?)\)\]", "database"),
    (r"\(\((.*?)\)\)", "ellipse"),
    (r"\(\[(.*?)\]\)", "terminator"),
    (r"\[\[(.*?)\]\]", "rect"),
    (r"\[(.*?)\]", "rect"),
    (r"\((.*?)\)", "rounded_rect"),
    (r"\{(.*?)\}", "diamond"),
    (r">\s*(.*?)\]", "document"),
    (r"\[/\s*(.*?)/\]", "parallelogram"),
    (r"\[\\\s*(.*?)\\\]", "parallelogram"),
]
_EDGE_RE = re.compile(
    r"(?P<label1>--\s*(?P<ltext>[^-]+?)\s*-->|"
    r"-\.\s*(?P<dtext>[^.]+?)\s*\.->|"
    r"-->\s*\|(?P<plabel>[^|]*)\||"
    r"<-->|-->|---|-\.->|==>|--)")


def _clean_label(text: str) -> str:
    return text.strip().strip('"').strip()


def _parse_mermaid_node(token: str, nodes: dict[str, dict]) -> str | None:
    match = re.match(rf"^({_ID})", token.strip())
    if not match:
        return None
    node_id = match.group(1)
    rest = token.strip()[match.end():]
    kind, label = "rect", node_id
    for pattern, form_kind in _NODE_FORMS:
        form = re.match(pattern, rest, re.S)
        if form:
            kind, label = form_kind, _clean_label(form.group(1))
            break
    if node_id not in nodes:
        nodes[node_id] = {"name": node_id, "kind": kind, "text": label}
    elif label != node_id:
        nodes[node_id].update(kind=kind, text=label)
    return node_id


def import_mermaid(text: str) -> tuple[DiagramDocument, list[str]]:
    notes: list[str] = []
    nodes: dict[str, dict] = {}
    connectors: list[dict[str, str]] = []
    body = []
    for raw in text.splitlines():
        line = raw.split("%%")[0].strip()
        if not line:
            continue
        if re.match(r"^(flowchart|graph)\b", line):
            continue
        if line.startswith(("subgraph", "end", "classDef", "class ", "style ", "click ")):
            if line.startswith("subgraph"):
                notes.append("Subgraphs are imported flat (grouping not preserved).")
            continue
        body.append(line)
    for line in body:
        for statement in line.split(";"):
            statement = statement.strip()
            if not statement:
                continue
            edges: list[tuple[str, str]] = []
            spans = [(m.start(), m.end(), m) for m in _EDGE_RE.finditer(statement)]
            if not spans:
                _parse_mermaid_node(statement, nodes)
                continue
            tokens = []
            pos = 0
            for start, end, m in spans:
                tokens.append(statement[pos:start])
                label = (m.group("ltext") or m.group("dtext") or m.group("plabel") or "")
                edges.append((m.group(0), _clean_label(label)))
                pos = end
            tokens.append(statement[pos:])
            ids = [_parse_mermaid_node(tok, nodes) for tok in tokens]
            for i, (op, label) in enumerate(edges):
                if ids[i] and ids[i + 1]:
                    connectors.append({"from": ids[i], "to": ids[i + 1], "label": label})
    if not nodes:
        raise ValueError("No Mermaid nodes found — expected a flowchart definition.")
    spec = {"title": "Mermaid Import", "shapes": list(nodes.values()),
            "connectors": connectors}
    document, report = layout_document(spec)
    return document, notes + report


def import_plantuml(text: str) -> tuple[DiagramDocument, list[str]]:
    notes: list[str] = []
    shapes: list[dict] = []
    connectors: list[dict[str, str]] = []
    counter = [0]

    def new_node(kind: str, label: str) -> str:
        counter[0] += 1
        name = f"n{counter[0]}"
        shapes.append({"name": name, "kind": kind, "text": label})
        return name

    tails: list[str] = []
    pending_label: dict[str, str] = {}
    if_stack: list[tuple[str, list[str], list[str]]] = []  # (diamond, then_tails, labels)
    loop_start: list[str] = []
    awaiting_body: list[bool] = [False]

    def connect(new: str) -> None:
        for tail in tails:
            connectors.append({"from": tail, "to": new,
                               "label": pending_label.pop(tail, "")})
        if awaiting_body[0]:
            loop_start.append(new)
            awaiting_body[0] = False

    for raw in text.splitlines():
        line = raw.strip()
        if not line or line.startswith(("'", "@")):
            continue
        if line == "start":
            node = new_node("terminator", "Start")
            connect(node)
            tails = [node]
        elif line in ("stop", "end"):
            node = new_node("terminator", "End")
            connect(node)
            tails = [node]
        elif line.startswith(":") and line.endswith(";"):
            node = new_node("rect", line[1:-1].strip())
            connect(node)
            tails = [node]
        elif line.startswith("if ") or line.startswith("if("):
            match = re.search(r"\((.*?)\)\s*then\s*(?:\((.*?)\))?", line)
            cond = match.group(1) if match else line
            label = (match.group(2) if match and match.group(2) else "yes")
            diamond = new_node("diamond", cond.strip())
            connect(diamond)
            if_stack.append((diamond, [], []))
            tails = [diamond]
            pending_label[diamond] = label
        elif line.startswith("else"):
            match = re.search(r"\((.*?)\)", line)
            label = match.group(1) if match else "no"
            diamond, _then, _l = if_stack[-1]
            if_stack[-1] = (diamond, list(tails), [])
            tails = [diamond]
            pending_label[diamond] = label
        elif line.startswith("endif"):
            diamond, then_tails, _l = if_stack.pop()
            tails = then_tails + tails
        elif line == "repeat":
            awaiting_body[0] = True
        elif line.startswith("repeat while"):
            match = re.search(r"\((.*?)\)", line)
            diamond = new_node("diamond", (match.group(1) if match else "again?").strip())
            connect(diamond)
            start_node = loop_start.pop() if loop_start else ""
            if start_node:
                connectors.append({"from": diamond, "to": start_node, "label": "yes"})
            pending_label[diamond] = "no"
            tails = [diamond]
        elif line.startswith("|"):
            notes.append(f"Swimlane marker '{line}' ignored (imported flat).")
        elif line.startswith(("fork", "end fork", "split", "end split")):
            notes.append(f"'{line.split()[0]}' treated as sequential flow.")
        else:
            notes.append(f"Skipped line: {line[:48]}")
    if not shapes:
        raise ValueError("No PlantUML activity elements found.")
    spec = {"title": "PlantUML Import", "shapes": shapes, "connectors": connectors}
    document, report = layout_document(spec)
    return document, notes + report


_DOT_SHAPES = {"box": "rect", "diamond": "diamond", "ellipse": "ellipse", "circle": "ellipse",
               "cylinder": "database", "parallelogram": "parallelogram", "note": "note",
               "folder": "document", "record": "rect", "plaintext": "text"}


def _dot_attrs(text: str) -> dict[str, str]:
    attrs = {}
    for match in re.finditer(r'(\w+)\s*=\s*("(?:[^"\\]|\\.)*"|[^\s,\]]+)', text):
        attrs[match.group(1)] = match.group(2).strip('"')
    return attrs


def import_dot(text: str) -> tuple[DiagramDocument, list[str]]:
    notes: list[str] = []
    nodes: dict[str, dict] = {}
    connectors: list[dict[str, str]] = []
    inner = text
    brace = text.find("{")
    if brace >= 0:
        inner = text[brace + 1:text.rfind("}") if "}" in text else len(text)]
    statements = re.split(r"[;\n]", inner)
    for statement in statements:
        statement = statement.strip()
        if not statement or statement.startswith(("//", "#")):
            continue
        if re.match(r"^(graph|node|edge)\b", statement):
            continue
        if re.match(r"^\w+\s*=\s*", statement) and "->" not in statement:
            continue  # graph attribute
        if "->" in statement:
            chain = re.split(r"->", statement)
            attr_text = ""
            last = chain[-1]
            bracket = last.find("[")
            if bracket >= 0:
                attr_text = last[bracket:]
                chain[-1] = last[:bracket]
            label = _dot_attrs(attr_text).get("label", "")
            ids = []
            for part in chain:
                node_match = re.search(rf"({_ID})", part)
                if not node_match:
                    continue
                node_id = node_match.group(1)
                if node_id not in nodes:
                    nodes[node_id] = {"name": node_id, "kind": "rect", "text": node_id}
                ids.append(node_id)
            for i in range(len(ids) - 1):
                connectors.append({"from": ids[i], "to": ids[i + 1], "label": label})
            continue
        node_match = re.match(rf"^({_ID})\s*(?:\[(.*)\])?", statement, re.S)
        if node_match:
            node_id = node_match.group(1)
            attrs = _dot_attrs(node_match.group(2) or "")
            kind = _DOT_SHAPES.get(attrs.get("shape", "box"), "rect")
            nodes[node_id] = {"name": node_id, "kind": kind,
                              "text": attrs.get("label", node_id)}
    if not nodes:
        raise ValueError("No DOT nodes found — expected a digraph definition.")
    spec = {"title": "DOT Import", "shapes": list(nodes.values()), "connectors": connectors}
    document, report = layout_document(spec)
    return document, notes + report


def detect_format(text: str) -> str:
    if "@startuml" in text:
        return "plantuml"
    if "digraph" in text or "->" in text and "{" in text and "flowchart" not in text:
        return "dot"
    return "mermaid"


_IMPORTERS = {"mermaid": import_mermaid, "plantuml": import_plantuml, "dot": import_dot}


def import_text(text: str, fmt: str = "auto") -> tuple[DiagramDocument, list[str]]:
    chosen = detect_format(text) if fmt == "auto" else fmt
    return _IMPORTERS[chosen](text)


_MERMAID_BRACKETS = {"diamond": ("{", "}"), "database": ("[(", ")]"),
                     "terminator": ("([", "])"), "ellipse": ("((", "))"),
                     "document": (">", "]"), "parallelogram": ("[/", "/]"),
                     "rounded_rect": ("(", ")")}


def export_mermaid(document: DiagramDocument) -> str:
    page = document.page
    lines = ["flowchart TD"]
    ids: dict[str, str] = {}
    for i, shape in enumerate(page.shapes):
        node_id = re.sub(r"[^A-Za-z0-9_]", "_", shape.name or f"n{i + 1}") or f"n{i + 1}"
        if node_id in ids.values():
            node_id = f"{node_id}_{i + 1}"
        ids[shape.id] = node_id
        label = (shape.text or shape.name or node_id).replace('"', "'")
        open_b, close_b = _MERMAID_BRACKETS.get(shape.kind, ("[", "]"))
        lines.append(f'    {node_id}{open_b}"{label}"{close_b}')
    by_id = {s.id: s for s in page.shapes}
    for conn in page.connectors:
        if conn.source_id in ids and conn.target_id in ids:
            label = f"|{conn.label}|" if conn.label else ""
            lines.append(f"    {ids[conn.source_id]} -->{label} {ids[conn.target_id]}")
    return "\n".join(lines) + "\n"
