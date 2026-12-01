"""Data linking and data graphics (Phase 6).

External data (CSV or JSON) is loaded as a *dataset* stored on the
document. Rows are linked to shapes by matching a key column against the
shape text (or name); the row's fields are copied into the shape's custom
properties — the same properties that round-trip into VSDX shape-data
sections — and the shape remembers its link, so Refresh can re-read the
source file and update values in place.

Data graphics rules live on the document and are re-applied after every
link/refresh: colour-by-value (numeric gradient or categorical palette)
and text callouts (a field rendered under the shape's own text).
"""
from __future__ import annotations

import csv
import json
from pathlib import Path
from typing import Any

from vmap.diagram.model import DiagramDocument, DiagramShape

CATEGORY_COLORS = ["#f8cecc", "#d5e8d4", "#ffe6cc", "#dae8fc", "#e1d5e7",
                   "#fff2cc", "#d4e1f5", "#fce5cd", "#cfe2f3", "#ead1dc"]
GRADIENT_LOW = (213, 232, 212)    # #d5e8d4
GRADIENT_HIGH = (248, 206, 204)   # #f8cecc


def load_dataset(path: str | Path) -> dict[str, Any]:
    """Load a CSV or JSON file as a dataset dict (stored on the document)."""
    path = Path(path)
    if path.suffix.lower() == ".csv":
        with path.open(newline="", encoding="utf-8-sig") as handle:
            rows = [{k: (v if v is not None else "") for k, v in row.items() if k is not None}
                    for row in csv.DictReader(handle)]
    elif path.suffix.lower() == ".json":
        raw = json.loads(path.read_text(encoding="utf-8"))
        if not isinstance(raw, list) or not all(isinstance(r, dict) for r in raw):
            raise ValueError("JSON data must be a list of row objects.")
        rows = [{str(k): ("" if v is None else str(v)) for k, v in row.items()} for row in raw]
    else:
        raise ValueError("Data files must be .csv or .json.")
    columns: list[str] = []
    for row in rows:
        for key in row:
            if key not in columns:
                columns.append(key)
    if not rows or not columns:
        raise ValueError("The data file has no rows.")
    return {"name": path.stem, "source_path": str(path), "columns": columns, "rows": rows}


def get_dataset(document: DiagramDocument, name: str) -> dict[str, Any] | None:
    return next((d for d in document.datasets if d["name"] == name), None)


def _row_index(dataset: dict[str, Any], key_column: str) -> dict[str, dict[str, str]]:
    index: dict[str, dict[str, str]] = {}
    for row in dataset["rows"]:
        key = str(row.get(key_column, "")).strip()
        if key and key not in index:
            index[key] = row
    return index


def link_dataset(document: DiagramDocument, dataset: dict[str, Any],
                 key_column: str, match: str = "text") -> list[str]:
    """Attach a dataset to the document and link its rows to shapes.

    A shape links when its text (or name, when match="name") equals a row's
    key value. Linked shapes get the row's fields as custom properties.
    Returns a human-readable report.
    """
    if key_column not in dataset["columns"]:
        raise ValueError(f"Key column '{key_column}' is not in the data "
                         f"(columns: {', '.join(dataset['columns'])}).")
    dataset = {**dataset, "key_column": key_column}
    existing = get_dataset(document, dataset["name"])
    if existing is not None:
        document.datasets[document.datasets.index(existing)] = dataset
    else:
        document.datasets.append(dataset)
    index = _row_index(dataset, key_column)
    linked, used = 0, set()
    for page in document.pages:
        for shape in page.shapes:
            candidate = (shape.text if match == "text" else shape.name).strip()
            row = index.get(candidate)
            if row is None:
                continue
            _apply_row(shape, dataset["name"], candidate, row)
            linked += 1
            used.add(candidate)
    apply_data_graphics(document)
    report = [f"Linked {linked} shape(s) to dataset '{dataset['name']}' "
              f"by {match} = '{key_column}'."]
    unmatched = [k for k in index if k not in used]
    if unmatched:
        report.append(f"{len(unmatched)} data row(s) matched no shape: "
                      + ", ".join(unmatched[:8]) + ("…" if len(unmatched) > 8 else ""))
    if linked == 0:
        report.append("No shapes matched — check that shape text equals the key values.")
    return report


def _apply_row(shape: DiagramShape, dataset_name: str, key: str, row: dict[str, str]) -> None:
    shape.data_link = {"dataset": dataset_name, "key": key}
    shape.properties.update({k: v for k, v in row.items()})


def refresh_datasets(document: DiagramDocument) -> list[str]:
    """Re-read every dataset's source file and update linked shapes."""
    report: list[str] = []
    for dataset in list(document.datasets):
        source = Path(dataset.get("source_path", ""))
        if not source.exists():
            report.append(f"Dataset '{dataset['name']}': source file not found "
                          f"({source}); stored rows kept.")
            continue
        try:
            fresh = load_dataset(source)
        except (OSError, ValueError) as exc:
            report.append(f"Dataset '{dataset['name']}': refresh failed ({exc}).")
            continue
        key_column = dataset.get("key_column", fresh["columns"][0])
        fresh = {**fresh, "key_column": key_column}
        document.datasets[document.datasets.index(dataset)] = fresh
        index = _row_index(fresh, key_column)
        updated, missing = 0, 0
        for page in document.pages:
            for shape in page.shapes:
                if not shape.data_link or shape.data_link.get("dataset") != fresh["name"]:
                    continue
                row = index.get(str(shape.data_link.get("key", "")))
                if row is None:
                    missing += 1
                    continue
                _apply_row(shape, fresh["name"], str(shape.data_link["key"]), row)
                updated += 1
        report.append(f"Dataset '{fresh['name']}': refreshed from {source.name}; "
                      f"{updated} linked shape(s) updated"
                      + (f", {missing} key(s) no longer in the data." if missing else "."))
    apply_data_graphics(document)
    return report


# ------------------------------------------------------------------ graphics

def _hex_to_rgb(value: str) -> tuple[int, int, int]:
    value = value.lstrip("#")
    return tuple(int(value[i:i + 2], 16) for i in (0, 2, 4))  # type: ignore[return-value]


def _rgb_to_hex(rgb: tuple[float, float, float]) -> str:
    return "#" + "".join(f"{max(0, min(255, round(c))):02x}" for c in rgb)


def apply_data_graphics(document: DiagramDocument) -> None:
    """(Re)apply the document's data-graphics rule to all linked shapes."""
    rule = document.data_graphics or {}
    field = rule.get("field", "")
    mode = rule.get("mode", "")
    linked = [shape for page in document.pages for shape in page.shapes if shape.data_link]
    if not field or not mode:
        return
    if mode == "callout":
        for shape in linked:
            if field in shape.properties:
                shape.extras["callout"] = f"{field}: {shape.properties[field]}"
        return
    values = [str(shape.properties.get(field, "")) for shape in linked]
    if mode == "category":
        distinct = sorted({v for v in values if v})
        colors = {value: CATEGORY_COLORS[i % len(CATEGORY_COLORS)]
                  for i, value in enumerate(distinct)}
        rule["legend"] = colors
        for shape in linked:
            value = str(shape.properties.get(field, ""))
            if value in colors:
                shape.fill = colors[value]
    elif mode == "numeric":
        numbers = []
        for value in values:
            try:
                numbers.append(float(value))
            except ValueError:
                pass
        if not numbers:
            return
        low, high = min(numbers), max(numbers)
        rule["legend"] = {"min": low, "max": high}
        for shape in linked:
            try:
                number = float(shape.properties.get(field, ""))
            except (TypeError, ValueError):
                continue
            t = 0.5 if high == low else (number - low) / (high - low)
            shape.fill = _rgb_to_hex(tuple(
                GRADIENT_LOW[i] + (GRADIENT_HIGH[i] - GRADIENT_LOW[i]) * t for i in range(3)))


def set_data_graphics(document: DiagramDocument, field: str, mode: str) -> None:
    """Set the active data-graphics rule and apply it."""
    document.data_graphics = {"field": field, "mode": mode}
    apply_data_graphics(document)


def clear_data_graphics(document: DiagramDocument) -> None:
    document.data_graphics = {}
    for page in document.pages:
        for shape in page.shapes:
            shape.extras.pop("callout", None)
