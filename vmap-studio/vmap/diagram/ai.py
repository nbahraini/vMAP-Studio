"""AI-assisted diagram generation (Phase 8).

A natural-language description is sent to Google Gemini, which answers
with a strict JSON diagram spec; this module validates that spec and
lays it out into a native document (layered top-to-bottom by connector
topology). The transport is injectable for tests; the shipped transport
calls the Gemini REST API with a user-supplied API key (environment
variable GEMINI_API_KEY or the AI dialog — held in memory only, never
saved by the app).
"""
from __future__ import annotations

import json
import os
import urllib.error
import urllib.request
from typing import Any, Callable

from vmap.diagram.library import builtin_masters
from vmap.diagram.model import Connector, DiagramDocument, DiagramShape

DEFAULT_MODEL = "gemini-flash-latest"  # tracks a current Flash; pinned versions retire
_API_ROOT = "https://generativelanguage.googleapis.com/v1beta/models"
KINDS = ["rect", "rounded_rect", "ellipse", "diamond", "parallelogram", "hexagon",
         "triangle", "terminator", "document", "database", "envelope", "note", "text"]
_KIND_SIZE = {"terminator": (150.0, 55.0), "diamond": (150.0, 85.0), "database": (110.0, 80.0),
              "document": (150.0, 65.0), "ellipse": (140.0, 65.0)}
_DEFAULT_SIZE = (160.0, 65.0)


def build_prompt(description: str) -> str:
    return (
        "You are a diagram generator for a Visio-like editor. Convert the user's "
        "description into ONE JSON object and output ONLY that JSON — no markdown, "
        "no commentary.\n\n"
        "Schema:\n"
        '{"title": "short title",\n'
        ' "shapes": [{"name": "unique-id", "kind": "rect", "text": "label"}],\n'
        ' "connectors": [{"from": "unique-id", "to": "unique-id", "label": ""}]}\n\n'
        f"Allowed kinds: {', '.join(KINDS)}.\n"
        "Rules: every shape needs a unique short id in 'name' (letters, digits, dashes); "
        "'text' is the human label; use 'terminator' for start/end, 'diamond' for "
        "decisions, 'database' for data stores, 'document' for documents; connectors "
        "must reference shape ids that exist; at most 20 shapes; keep labels short.\n\n"
        f"Description:\n{description}"
    )


def extract_json(text: str) -> str:
    text = text.strip()
    if text.startswith("```"):
        lines = text.splitlines()
        lines = lines[1:-1] if lines and lines[-1].strip().startswith("```") else lines[1:]
        text = "\n".join(lines).strip()
    start, end = text.find("{"), text.rfind("}")
    if start < 0 or end <= start:
        raise ValueError("The model did not return a JSON object.")
    return text[start:end + 1]


def parse_spec(text: str) -> tuple[dict[str, Any], list[str]]:
    """Validate a model answer into a clean spec; returns (spec, notes)."""
    notes: list[str] = []
    raw = json.loads(extract_json(text))
    if not isinstance(raw, dict) or not isinstance(raw.get("shapes"), list):
        raise ValueError("The model's JSON has no 'shapes' list.")
    shapes, seen = [], set()
    for entry in raw["shapes"][:24]:
        if not isinstance(entry, dict):
            continue
        name = str(entry.get("name") or entry.get("id") or f"shape-{len(shapes) + 1}").strip()
        base, suffix = name, 2
        while name in seen:
            name = f"{base}-{suffix}"
            suffix += 1
        seen.add(name)
        kind = str(entry.get("kind", "rect")).lower()
        if kind not in KINDS:
            notes.append(f"Shape '{name}': unknown kind '{kind}' replaced with rect.")
            kind = "rect"
        shapes.append({"name": name, "kind": kind,
                       "text": str(entry.get("text") or name)})
    if not shapes:
        raise ValueError("The model returned no usable shapes.")
    connectors = []
    for entry in raw.get("connectors", []):
        if not isinstance(entry, dict):
            continue
        source, target = str(entry.get("from", "")), str(entry.get("to", ""))
        if source in seen and target in seen and source != target:
            connectors.append({"from": source, "to": target,
                               "label": str(entry.get("label", ""))})
        else:
            notes.append(f"Dropped a connector with unknown endpoints ({source} -> {target}).")
    return {"title": str(raw.get("title") or "AI Diagram"),
            "shapes": shapes, "connectors": connectors}, notes


def layout_document(spec: dict[str, Any]) -> tuple[DiagramDocument, list[str]]:
    """Lay a validated spec out in topological layers, top to bottom."""
    masters = {m.name: m for m in builtin_masters()}
    names = [s["name"] for s in spec["shapes"]]
    edges = [(c["from"], c["to"]) for c in spec["connectors"]]
    # Kahn layering: back-edges (retry loops) don't drag their targets down.
    indegree = {name: 0 for name in names}
    for _source, target in edges:
        indegree[target] += 1
    depth: dict[str, int] = {}
    queue = [name for name in names if indegree[name] == 0]
    for name in queue:
        depth[name] = 0
    while queue:
        source = queue.pop(0)
        for from_name, target in edges:
            if from_name != source or target in depth:
                continue
            depth[target] = max(depth.get(target, 0), depth[source] + 1)
            indegree[target] -= 1
            if indegree[target] <= 0:
                queue.append(target)
    for name in names:  # anything left sits in a pure cycle: put it last
        if name not in depth:
            preds = [depth[f] for f, t in edges if t == name and f in depth]
            depth[name] = (max(preds) + 1) if preds else (max(depth.values(), default=-1) + 1)
    rows: dict[int, list[str]] = {}
    for name in names:
        rows.setdefault(depth[name], []).append(name)
    document = DiagramDocument(title=spec["title"])
    page = document.page
    by_name: dict[str, DiagramShape] = {}
    for level in sorted(rows):
        row = rows[level]
        total_w = len(row) * 230 - 70
        for i, name in enumerate(row):
            entry = next(s for s in spec["shapes"] if s["name"] == name)
            w, h = _KIND_SIZE.get(entry["kind"], _DEFAULT_SIZE)
            shape = DiagramShape(kind=entry["kind"], name=name, text=entry["text"],
                                 x=90 + i * 230 + (700 - total_w) / 2, y=60 + level * 160,
                                 w=w, h=h,
                                 layer_id=page.layers[0].id if page.layers else None)
            page.shapes.append(shape)
            by_name[name] = shape
    for conn in spec["connectors"]:
        page.connectors.append(Connector(source_id=by_name[conn["from"]].id,
                                         target_id=by_name[conn["to"]].id,
                                         label=conn["label"], kind="right_angle"))
    return document, [f"Generated '{spec['title']}': {len(page.shapes)} shape(s), "
                      f"{len(page.connectors)} connector(s) in {len(rows)} layer(s)."]


def gemini_generate(prompt: str, api_key: str, model: str = DEFAULT_MODEL) -> str:
    """Call the Gemini REST API and return the model's text answer."""
    if not api_key:
        raise ValueError("No Gemini API key — set the GEMINI_API_KEY environment "
                         "variable or enter your key in the AI dialog.")
    body = json.dumps({
        "contents": [{"parts": [{"text": prompt}]}],
        "generationConfig": {"temperature": 0.4, "responseMimeType": "application/json"},
    }).encode("utf-8")
    request = urllib.request.Request(
        f"{_API_ROOT}/{model}:generateContent", data=body, method="POST",
        headers={"Content-Type": "application/json", "x-goog-api-key": api_key})
    try:
        with urllib.request.urlopen(request, timeout=120) as response:
            payload = json.loads(response.read().decode("utf-8"))
    except urllib.error.HTTPError as exc:
        detail = exc.read().decode("utf-8", "replace")[:300]
        raise ValueError(f"Gemini API error {exc.code}: {detail}") from exc
    except (urllib.error.URLError, TimeoutError) as exc:
        raise ValueError(f"Could not reach the Gemini API: {exc}") from exc
    try:
        parts = payload["candidates"][0]["content"]["parts"]
        return "".join(part.get("text", "") for part in parts)
    except (KeyError, IndexError, TypeError) as exc:
        raise ValueError(f"Unexpected Gemini response: {json.dumps(payload)[:300]}") from exc


def generate_diagram(description: str, api_key: str = "", model: str = DEFAULT_MODEL,
                     transport: Callable[[str], str] | None = None
                     ) -> tuple[DiagramDocument, list[str]]:
    """Full pipeline: description -> prompt -> model -> spec -> document."""
    prompt = build_prompt(description)
    if transport is None:
        key = api_key or os.environ.get("GEMINI_API_KEY", "")
        transport = lambda p: gemini_generate(p, key, model)  # noqa: E731
    answer = transport(prompt)
    spec, notes = parse_spec(answer)
    document, report = layout_document(spec)
    return document, report + notes


def document_to_spec(document: DiagramDocument) -> dict[str, Any]:
    """Serialize the current page into the AI spec format (names as ids)."""
    page = document.page
    ids: dict[str, str] = {}
    shapes = []
    for i, shape in enumerate(page.shapes):
        name = shape.name or f"shape-{i + 1}"
        base, suffix = name, 2
        while name in ids.values():
            name = f"{base}-{suffix}"
            suffix += 1
        ids[shape.id] = name
        shapes.append({"name": name, "kind": shape.kind if shape.kind in KINDS else "rect",
                       "text": shape.text or name})
    connectors = [{"from": ids[c.source_id], "to": ids[c.target_id], "label": c.label}
                  for c in page.connectors
                  if c.source_id in ids and c.target_id in ids]
    return {"title": document.title, "shapes": shapes, "connectors": connectors}


def build_modify_prompt(document: DiagramDocument, instruction: str) -> str:
    current = json.dumps(document_to_spec(document), indent=1)
    return (
        "You are a diagram editor for a Visio-like tool. Here is the current diagram "
        "as JSON:\n\n" + current + "\n\nApply this change and output the COMPLETE "
        "revised diagram as ONE JSON object in exactly the same schema — no markdown, "
        "no commentary. Keep the ids of unchanged shapes identical so their identity "
        f"is preserved.\n\nChange:\n{instruction}"
    )


def modify_diagram(document: DiagramDocument, instruction: str, api_key: str = "",
                   model: str = DEFAULT_MODEL,
                   transport: Callable[[str], str] | None = None
                   ) -> tuple[DiagramDocument, list[str]]:
    """Revise a diagram from an instruction. Layout is regenerated."""
    prompt = build_modify_prompt(document, instruction)
    if transport is None:
        key = api_key or os.environ.get("GEMINI_API_KEY", "")
        transport = lambda p: gemini_generate(p, key, model)  # noqa: E731
    answer = transport(prompt)
    spec, notes = parse_spec(answer)
    revised, report = layout_document(spec)
    revised.datasets = document.datasets
    return revised, report + ["Layout was regenerated for the revised diagram."] + notes
