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
- **Full Visio Insert ribbon** — Pages (New Page, Duplicate Page
  with connector remapping); Illustrations: Pictures (PNG/JPG/GIF/
  BMP/ICO embedded into the document as base64 and rendered as
  textures), Icons (insert any stencil master at the page centre),
  Chart (bar chart whose values are edited in the Properties pane),
  CAD Drawing (ASCII DXF import — LINE, LWPOLYLINE and CIRCLE
  entities become one SVG shape, Y axis flipped); Diagram Parts:
  Container and Container with Heading (transparent frames),
  Callouts (rectangular, rounded, oval) and the Connector tool;
  Links: a hyperlink on the selected shape, opened with
  Ctrl+double-click or from the Properties pane; Text: Text Box and
  Vertical Text Box, ScreenTip (hover tooltip on a shape), Object
  (embeds a file reference — double-click opens the file), Field
  (Page Number, Page Name, Date, Time and Document Title, computed
  live when drawn) and Symbol (a 60-glyph picker inserted as text).
  The AI Diagram / AI Modify / text import / Mermaid export tools
  live on the same tab in an "AI + Data" group.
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
- **Charts with embedded data** — Insert ▸ Chart: column, bar, line
  and pie charts whose data lives inside the shape (and the saved
  document). Import from Excel (.xlsx/.xlsm), LibreOffice (.ods) or
  CSV/TSV files — the first sheet's header row becomes series names
  and its first column the categories — then double-click the chart
  to edit the grid, switch type, or re-import; the chart redraws as
  you type.
- **File backstage + templates** — the File tab opens a Visio-style
  backstage (Home / New / Open / Info / Save / Print / Share /
  Export / Account / Feedback / Options) with recent and pinned
  documents, plus an EdrawMax-style template gallery: 27 built-in
  templates (flowchart, org chart, network, UML, BPMN, ERD, floor
  plan, rack, timeline, pyramid, SWOT, Gantt, Kanban, mind map,
  the fishbone family and more), searchable by name and category.
- **External file import** — File ▸ Import in the backstage, and
  Insert ▸ Import on the ribbon: SVG (as one scalable vector shape);
  Visio drawings (.vsdx) with every page converted to editable
  shapes and connectors keeping their text, fill and line colours;
  Visio stencils/shapes (.vssx/.vssm) laid out on a new page; legacy
  .vsd/.vss/.vst via a locally installed LibreOffice (a .vss stencil
  arrives as one vector sheet, not separate masters); Adobe Illustrator, EPS
  and PDF vector paths; and DXF. Every import ends with a short
  compatibility report (approximated arcs, master-only geometry,
  macros noted but never executed).
- **Draw tab (freehand ink)** — Visio-style Draw ribbon: Select,
  Draw with Touch, Stroke Eraser and Lasso Select tools; a Pens gallery
  (black/red/blue/green pens, grey pencil, yellow/cyan/green/magenta
  highlighters) with Color and Thickness menus. Strokes are stored as
  ink shapes in the document (they move, save and export to SVG as
  paths), and **Ink to Text** converts selected handwriting to a text
  box using Gemini vision (uses the same API key as AI Diagram).
- **Design tab** — Page Setup (Orientation, Size, Auto Size), a
  six-theme gallery with four variants per theme (themes recolor the
  document by theme slots and set the page background), Backgrounds,
  Borders & Titles (single/double page borders and a title block,
  rendered on canvas and in SVG export), and Layout: Re-Layout Page
  (hierarchical top-down or left-right, circular, grid) and a
  page-wide Connectors style switch.
- **Data tab** — data linking like Visio: Quick Import and Custom
  Import bring a spreadsheet (Excel/ODS/CSV) in as a data source stored
  in the document; shapes link to rows by a key column and carry the row
  as shape data (Shape Data window edits it; External Data window lists
  sources and rows and links rows to the selection). Refresh All re-reads
  the files and updates linked shapes. The Data Graphics gallery adds
  data bars, callouts (Position menu), color-by-category overlays and
  phone/mail icons; Insert Legend builds a color-by legend or a data
  summary; Link Data and the Advanced Data Graphics menu work on all
  linked shapes at once.
- **Process tab** — subprocesses (Create New page, Link to Existing,
  Create from Selection; double-clicking a subprocess shape opens its
  page), Diagram Validation (Check Diagram with rules for missing text,
  unconnected shapes, duplicate text and overlaps, an Issues window and
  per-issue Ignore), and workflow tools: Import/Export of workflow JSON,
  Stage Outline and Create Workflow.
- **Review tab** — Spelling with embedded English (370k words)
  and Persian (101k words) dictionaries and edit-distance suggestions
  (set the proofing language under Language; Persian text is checked
  with ZWNJ-aware tokenizing and Arabic-letter normalization), Thesaurus and Smart Lookup
  (live, via the Datamuse word API), Check Accessibility (missing text
  or alt text, tiny fonts, dark fills, missing document title), Language
  (proofing language plus Translate Selection through Gemini), shape
  Comments with a canvas badge and a comments pane, and Shape Reports
  with CSV export.
- **Mind maps** — topic tree with balanced layout, inline editing,
  Tab/Enter/Del shortcuts, drag to offset topics, JSON save/load.

Not yet ported (still available in v1): VSDX export,
CSV/XLSX/SQLite data linking with data graphics, and the
Classic/Visio/EdrawMax Python UI modes.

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
