# vMAP-Studio 2.0 — Rust port

A native Rust (egui) port of vMAP-Studio, developed on the `version-2`
branch. The Python implementation remains on `main` (v1); this is the
major-version-2 rewrite.

## UI

The default UI mirrors Microsoft Visio Professional: a ribbon
(File / Home / Insert / Design / View), a left **Shapes** pane with
search and stencil categories, rulers around a white page on a grey
canvas, page tabs, and a status bar with zoom. The mind-map editor is
the second mode (top-left switch).

## What's ported

- **Selection** — Ctrl+click (or Shift+click) toggles shapes in and
  out of the selection; drag on empty canvas for a marquee selection
  (left-to-right selects contained shapes, right-to-left selects
  touching ones); Home → Editing → Select switches between Rectangle
  Select and Lasso Select (freehand loop). Middle-mouse drag pans.
- **Drag-and-drop** — drag stencils from the Shapes pane straight onto
  the canvas (with a ghost preview), or click a stencil, then click
  the canvas. Ribbon icons use bundled DejaVu Sans + Noto Sans
  Symbols 2 fallback fonts (base64 in `assets/`, decoded at startup)
  so no icon renders as an empty box.
- **Full Visio Home ribbon** — Clipboard (Paste, Cut, Copy, Format
  Painter, plus Ctrl+C/X/V), Font (family, size list, grow/shrink,
  bold/italic/underline/strikethrough, text case, font colour),
  Paragraph (align, bullets, numbering, indent, vertical text), Tools
  (Pointer, Connector, Text, quick Shape menu, Connection Points),
  Shape Styles (Quick Styles gallery, Fill, Line, Effects/Shadow),
  Arrange (Align, Distribute, Position/flip/rotate, Bring to
  Front/Forward, Send to Back/Backward, Group/Ungroup) and Editing
  (Change Shape, Find & Replace, Layers, Select all/none/invert/by
  type). Multi-select with Shift+click; groups drag together.
- **Diagram editor** — all 94 stencil masters in 12 categories
  (Basic, Flowchart, BPMN, UML, Network, ERD, Electrical, P&ID, HVAC,
  Floor Plan, Rack, Storage/SAN) with the original SVG artwork rendered
  natively; place / move / resize / flip / rotate shapes, glued
  connectors (straight, right-angle, curved) with arrowheads and
  labels, layers with visibility, multi-page documents, properties
  pane with shape data, grid + rulers, zoom / fit.
- **File format** — reads and writes the same `.vdiag.json` documents
  as v1, so diagrams interchange between the Python and Rust builds.
  SVG page export included.
- **AI diagrams (Gemini)** — generate a diagram from a description and
  modify the current diagram from an instruction, using the same
  prompt contract, spec validation and topological layout as v1
  (bring your own Gemini API key).
- **Text interchange** — Mermaid flowchart, PlantUML activity and
  Graphviz DOT import; Mermaid export.
- **Mind maps** — topic tree with balanced layout, inline editing,
  Tab/Enter/Del shortcuts, drag to offset topics, JSON save/load.

Not yet ported (still available in v1): VSDX/VSD/VSSX file import and
VSDX export, CSV/XLSX/SQLite data linking with data graphics, the
Classic/Visio/EdrawMax Python UI modes, and templates.

## Build

```bash
cargo build --release
# binary: target/release/vmap-studio-rs(.exe)
```

Windows, Linux and macOS builds are produced by the
`Build vMAP-Studio 2.0 (Rust)` GitHub Actions workflow on this branch.

## Layout

- `src/main.rs` — app shell (mode switch)
- `src/mindmap.rs` — mind-map editor
- `src/diagram/` — `model.rs` (v1-compatible data model), `mod.rs`
  (Visio-style editor), `svg.rs` (stencil artwork renderer), `ai.rs`
  (Gemini generation/modify + layout), `textio.rs` (Mermaid/PlantUML/DOT)
- `assets/masters.json` — the stencil library, generated from v1
