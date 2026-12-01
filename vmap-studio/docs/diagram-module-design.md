# Diagramming & Visio Interoperability Module — Technical Design

Status: design approved for incremental implementation (Phase 1 implemented).
Scope source: project specification "Complete EdrawMax and Microsoft
Visio-Compatible Diagramming and Engineering Module" (sections 1–20).

## 1. Existing architecture — what is reused

vMAP-Studio is a PySide6 mind-mapping application. Inspection findings:

| Component | Location | Reuse for the diagram module |
|---|---|---|
| App shell, UI modes (Classic/Visio/EdrawMax), settings DB, icons | `vmap/ui/mainwindow.py`, `vmap/ui/uimodes.py`, `vmap/ui/context.py` | Direct: the module opens inside the same shell and inherits the app-wide UI mode stylesheets. |
| Format registry pattern | `vmap/formats/base.py`, `vmap/formats/universal.py` | Pattern reused: one adapter class per format with import/export + a compatibility report. |
| Undo (mind-map core) | `vmap/core/commands.py` (custom `Command` stack) | Pattern only. The diagram module uses `QUndoStack`/`QUndoCommand`, the Qt standard, because diagram edits are item-local. Documented divergence. |
| Canvas | `vmap/ui/canvas/view.py` (`MapView`, QGraphicsView) | Not reusable: it renders a topic tree. The diagram module has its own scene/view (`vmap/diagram/view.py`) on the same QGraphics stack. |
| Mind-map model | `vmap/core/model.py` (Workbook/Sheet/Topic tree) | Not reused: a tree cannot represent free-form diagrams. The diagram module has an independent document model (below). Mind maps are untouched. |
| Background tasks | `vmap/ui/tasks.py` | Reused later for large file import/export. |
| Themes engine | `vmap/themes/engine.py` | Colour conventions reused for default shape styling. |

Key architectural decision: **the diagram module is a sibling subsystem**
(`vmap/diagram/`), not a modification of the mind-map core. Existing
functionality cannot regress; the module integrates through the shell
(File menu, UI modes) and through the format-adapter pattern.

## 2. Subsystem map (spec §16)

| # | Subsystem | Package | Phase |
|---|---|---|---|
| 1 | Document Engine | `vmap/diagram/model.py` | 1 ✅ |
| 2 | Vector Graphics Engine | `vmap/diagram/view.py` (scene/items) | 1 ✅ (core), 2 (paths/nodes) |
| 3 | Shape Engine | `vmap/diagram/model.py` (geometry kinds) | 1 ✅, 2 |
| 4 | Stencil Engine | `vmap/diagram/library.py` | 1 ✅ (built-in), 3 (VSSX, custom) |
| 5 | Connector Engine | `vmap/diagram/model.py` + `view.py` | 1 ✅ (straight), 2 (routing) |
| 6 | Text Engine | item text now; rich text later | 2, 6 |
| 7 | Layout Engine | — | 7, 8 |
| 8 | Page Engine | `vmap/diagram/model.py` (pages) | 1 ✅ |
| 9 | Layer Engine | `vmap/diagram/model.py` (layers) | 1 ✅ (model), 2 (UI) |
| 10 | Data Engine | shape `properties` dict now | 6 |
| 11 | Visio Import Engine | `vmap/diagram/formats/vsdx.py` | 4 (VSDX), 5 (VSD) |
| 12 | Visio Export Engine | `vmap/diagram/formats/vsdx.py` | 4 |
| 13 | Template Engine | — | 3 |
| 14 | AI Diagram Engine | — (Gemini connector available) | 8 |
| 15 | File Conversion Engine | format adapters (SVG/PNG/PDF exist app-wide) | 2–4 |

## 3. Internal document model (spec §3)

Pure Python, Qt-free, JSON-serialisable (`schema` versioned):

- `DiagramDocument`: id, title, metadata, `pages[]`, `masters[]`.
- `DiagramPage`: id, name, width/height in **points** (1/72"), background,
  `layers[]`, `shapes[]` (z-order = list order), `connectors[]`.
- `DiagramShape`: id, name, `kind` (geometry), x/y/w/h (points, top-left
  origin, y-down — the VSDX adapter flips Y because Visio is y-up),
  rotation, flip flags, fill/stroke/stroke-width, text + text style,
  `layer_id`, `master_id`, `group_id`, locked/visible, `properties`
  (custom shape data), `data` (data-graphics fields).
- `Connector`: id, `source_id`/`target_id` (dynamic attachment — endpoints
  resolve from the attached shapes' anchor points, so connectors follow
  shapes), fallback endpoint points, kind (straight / right-angle /
  curved), waypoints, label, arrowheads.
- `Layer`: id, name, visible, locked.
- `Master`: id, name, kind, default size/style — stencil entries and
  imported Visio masters both land here; shapes reference masters by id.

Unsupported/unknown data is never dropped silently: adapters keep an
`extras` bag per element and every import produces a **compatibility
report** (imported / partial / unsupported / converted), per spec §13.

## 4. Format strategy

### VSDX (Phase 4) — OPC package, per spec §14
ZIP package; parts: `[Content_Types].xml`, `_rels/.rels`,
`visio/document.xml`, `visio/pages/page*.xml` + `pages.xml`,
`visio/masters/master*.xml` + `masters.xml`, `visio/theme/theme*.xml`,
`docProps/`. Implementation: `zipfile` + `xml.etree.ElementTree` with
explicit namespace handling; relationships resolved through each part's
`.rels`. Geometry sections (MoveTo/LineTo/EllipseTo…), Connects section
for connector glue, ShapeSheet cells (PinX/PinY/Width/Height/Angle,
FillForegnd, LineColor…) mapped to/from the internal model. Round-trip
fidelity tests per spec §18 compare structure before/after.

### VSD / VSS / VST legacy binary (Phase 5)
The binary VSD format (OLE/CFB) has no pure-Python writer and only
partial readers. Strategy, in order:
1. Optional external adapter: if LibreOffice is installed, convert
   VSD→VSDX/ODG headlessly (libvisio) and import the result; the report
   states the conversion path honestly.
2. Without LibreOffice: detect and report "legacy binary import requires
   the LibreOffice converter" — never pretend to parse it.
VSD **export** is not planned (no feasible serializer); editable output
is VSDX, as the spec allows ("clearly report the limitation").

### VSSX / VSTX / VSDM / VSSM / VSTM (Phases 3–4)
Same OPC structure as VSDX: stencils = masters parts; templates =
document parts; macro-enabled variants are parsed identically with
macro parts **preserved but never executed**.

### Other formats
SVG import/export (geometry-level), draw.io `.drawio` XML import,
Mermaid/PlantUML text import (Phase 8 with the AI engine), Graphviz DOT
import, PNG/JPEG/PDF export via the existing render pipeline.

## 5. Licensing register

- VSDX/VSSX/VSTX: covered by Microsoft's Open Specification Promise
  ([MS-VSDX]); implementation from the published specification is
  permitted. No Microsoft assets are redistributed.
- Built-in shape libraries: **original vector geometry authored in
  code** for this project (basic/flowchart/BPMN-style/UML-style
  primitives). No Microsoft, Cisco, AWS or other vendor stencil packs
  are bundled; vendor libraries arrive only as user-imported stencils.
  (AWS/Azure/GCP icon sets are usable only under their own terms —
  they are *not* bundled by default; this is flagged, not assumed.)
- libvisio/LibreOffice: LGPL/MPL — used only as an external, optional
  converter process, never linked or bundled.
- t.me/Linuxor (suggested by the project owner): a FOSS-discovery
  channel; no stencil library with a clear licence was found there.
  Anything sourced from Telegram requires per-item licence verification
  before bundling; default libraries stay original.

## 6. Roadmap & acceptance gates (spec §19)

Phase 1 ✅ — document model, canvas window, basic shapes, connectors,
layers/masters in the model, native `.vdiag.json` save/load, undo/redo.
Gate: test suite green, window verified visually.
Phase 2 ✅ — editing depth: inline text editing on canvas (double-click
or F2), grid snap while dragging, rotation/flip rendering + controls,
alignment/distribute, layers UI (add/rename/delete/show/lock/assign),
SVG page export and SVG import as a native vector shape. (Plain-text
inline editing only; rich-text runs arrive with the Phase 6 text work.)
Phase 3 ✅ — stencil/template engine: libraries grown to 44 masters
(Basic, Flowchart, BPMN, UML, Network, ERD; icon masters are original
inline SVG artwork), stencil search, custom "My Shapes" (add selection,
right-click remove, persisted in the settings DB, native JSON
save/open), VSSX/VSSM import with geometry approximation + preserved
master XML + a written compatibility report, and a template gallery
(Flowchart, Organization Chart, Network Diagram, UML Class Diagram).
VSSX export arrives with the Phase 4 VSDX writer.
Phase 4 ✅ — VSDX import/export (vmap/diagram/vsdx.py) + compatibility
reports + round-trip and foreign-file tests, validated externally by
rendering exports in LibreOffice/libvisio. Lessons baked into the writer:
OPC parts must use default (unprefixed) namespaces; Character Size and
LineWeight are stored in inches despite their PT display unit; connector
1-D shapes need a full pin frame (centre pin, bbox size, FlipX/FlipY,
TxtPin/TxtWidth) or renderers collapse them to the origin. Known limit:
libvisio does not draw LineEndArrow arrowheads (the cells are written
per spec; Visio itself honours them).
Phase 5 ✅ — legacy VSD via the LibreOffice adapter: soffice converts
VSD -> ODG and a native ODG reader (vmap/diagram/odg.py) maps pages,
shapes, glued connectors, text and styles into the model. The reader
handles real converter output: shape text recovered from group text
frames, draw:path routings become free connectors with preserved
endpoints, outline/fill polygon duplicates are removed. Verified
end-to-end on a real Visio binary file (Apache POI test corpus) and on
LibreOffice's own ODG output. Fidelity is bounded by the converter and
the import report says so, naming the LibreOffice version used.
Phase 6 ✅ (data half) — data linking (vmap/diagram/data.py): CSV/JSON
datasets stored on the document, rows linked to shapes by key column
matched against shape text or name, row fields copied into shape custom
properties (which round-trip to VSDX shape data), refresh re-reads the
source file and updates linked shapes in place. Data graphics: colour
by category, colour by numeric gradient, and text callouts rendered
under shapes. Still open from the original Phase 6 line: XLSX/SQLite
sources, containers,
groups v2, shape protection.
Phase 7 ✅ — engineering libraries: 38 new masters in four categories —
Electrical (10: resistor, capacitor, ground, battery, switch, lamp,
diode, transformer, motor, fuse), P&ID (9: pump, control/gate valves,
tank, heat exchanger, compressor, instrument, flow element, reactor),
HVAC (8: fan, coils, damper, VAV box, air handler, chiller, thermostat)
and Floor Plan (11: door, window, stairs, toilet, sink, bathtub, bed,
sofa, table, kitchen counter, wall). Standard functional glyphs drawn
as original geometric SVG in the house style; icon labels now get a
wider label box so long names are not clipped. (Rack/SAN sets from the
original line remain open.)
specialised tools.
Phase 8 ✅ — AI engine (vmap/diagram/ai.py): a natural-language
description is sent to Google Gemini, which returns a strict JSON
diagram spec; the app validates it (unknown kinds replaced, dangling
connectors dropped, duplicate ids renamed — all reported) and lays it
out in topological layers (Kahn layering, so retry loops don't drag
targets down). Bring-your-own-key: the app reads GEMINI_API_KEY or the
key entered in the AI Diagram dialog (memory only, never saved);
default model gemini-flash-latest because pinned versions retire.
Verified live against the real API (login flowchart: 7 shapes,
7 connectors, 6 layers). Still open from the original line:
modify-existing-diagram prompts, Mermaid/PlantUML text import.
diagram→Mermaid/PlantUML, analysis/suggestions (Gemini API connector).
Phase 9 — performance (thousands of shapes), autosave/crash recovery,
fidelity test corpus.
Phase 9 ✅ — text interchange (vmap/diagram/textio.py): Mermaid
flowchart, PlantUML activity and Graphviz DOT import (common subsets,
skips reported, shared AI layout engine) plus Mermaid export.
Phase 10 ✅ — completion pack: XLSX (stdlib reader) and SQLite data
sources for Phase 6 linking; Rack (6) and Storage / SAN (6) stencil
sets in the house SVG style; AI Modify — revise the current diagram
from an instruction via Gemini (full revised spec, layout regenerated,
datasets carried over). Still open: true containers/swimlanes with
drag semantics.

Each phase lands as its own commit with tests; no phase claims the
next phase's compatibility.
