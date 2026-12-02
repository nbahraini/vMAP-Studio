//! External file import: SVG, Visio VSDX drawings, Visio VSSX/VSSM
//! stencils, and PDF / EPS / Adobe Illustrator vector files.
//!
//! Everything is converted into the app's own model: SVG files and
//! PDF/EPS/AI artwork become a single editable-size `svg` shape on the
//! current page; VSDX pages become real diagram pages whose shapes are
//! native `svg`-art shapes with their Visio text, fill and line colours;
//! stencil masters are laid out on a new page. Legacy binary .vsd files
//! are handled by the caller through LibreOffice conversion to SVG.
//!
//! Honest limits, also stated in each import report: Visio geometry
//! arcs are approximated by straight segments, shapes whose geometry
//! lives only in a master are approximated by an outline, PDF/AI
//! parsing covers path painting (no text, no images, no gradients),
//! and Visio macros are never executed.

use super::model::{next_id, Connector, Shape};
use std::collections::HashMap;
use std::io::Read;

pub enum ImportMode {
    /// Append the imported pages to the document.
    AppendPages,
    /// Insert the shapes of the single imported page onto the current page.
    InsertShapes,
}

pub struct ImportedPage {
    pub name: String,
    pub width: f32,
    pub height: f32,
    pub shapes: Vec<Shape>,
    pub connectors: Vec<Connector>,
}

pub struct ImportOutcome {
    pub mode: ImportMode,
    pub pages: Vec<ImportedPage>,
    pub report: Vec<String>,
}

const PX_PER_IN: f32 = 96.0;

fn svg_shape(svg: String, w: f32, h: f32, name: &str) -> Shape {
    let mut s = Shape::new(next_id("shape"), "svg", 0.0, 0.0, w.max(8.0), h.max(8.0));
    s.name = name.into();
    s.fill = "none".into();
    s.stroke = "none".into();
    s.extras = serde_json::json!({ "svg": svg });
    s
}

fn fit_size(w: f32, h: f32, max_w: f32, max_h: f32) -> (f32, f32) {
    let (w, h) = if w > 0.0 && h > 0.0 { (w, h) } else { (300.0, 200.0) };
    let k = (max_w / w).min(max_h / h).min(1.0);
    (w * k, h * k)
}

// ================================================================ SVG

fn svg_root_dims(text: &str) -> (f32, f32) {
    if let Some(i) = text.find("viewBox") {
        let nums = numbers_in(&text[i..text.len().min(i + 80)]);
        if nums.len() >= 4 && nums[2] > 0.0 && nums[3] > 0.0 {
            return (nums[2], nums[3]);
        }
    }
    let end = text.find('>').unwrap_or(text.len().min(400));
    let tag = &text[..end];
    let get = |n: &str| -> Option<f32> {
        let pat = format!("{n}=\"");
        let i = tag.find(&pat)?;
        let rest = &tag[i + pat.len()..];
        let raw: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
        let v: f32 = raw.parse().ok()?;
        let unit: String = rest[raw.len()..].chars().take_while(|c| c.is_ascii_alphabetic()).collect();
        Some(match unit.as_str() {
            "mm" => v * 3.78,
            "in" => v * 96.0,
            "pt" => v * 96.0 / 72.0,
            _ => v,
        })
    };
    (get("width").unwrap_or(300.0), get("height").unwrap_or(200.0))
}

fn numbers_in(text: &str) -> Vec<f32> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        if ch.is_ascii_digit() || ch == '.' || ch == '-' {
            if ch == '-' && !cur.is_empty() { if let Ok(v) = cur.parse() { out.push(v); } cur = String::new(); }
            cur.push(ch);
        } else {
            if let Ok(v) = cur.parse::<f32>() { out.push(v); }
            cur = String::new();
        }
    }
    if let Ok(v) = cur.parse::<f32>() { out.push(v); }
    out
}

pub fn import_svg(text: &str, name: &str) -> Result<ImportOutcome, String> {
    if !text.contains("<svg") {
        return Err("that file does not look like an SVG document".into());
    }
    let drawable = ["<rect", "<circle", "<ellipse", "<line", "<polyline",
                    "<polygon", "<path"].iter().any(|t| text.contains(t));
    if !drawable {
        return Err("the SVG contains no drawable vector elements".into());
    }
    let (w, h) = svg_root_dims(text);
    let (dw, dh) = fit_size(w, h, 640.0, 480.0);
    let shape = svg_shape(text.to_string(), dw, dh, name);
    Ok(ImportOutcome {
        mode: ImportMode::InsertShapes,
        pages: vec![ImportedPage { name: "SVG".into(), width: dw, height: dh,
                                   shapes: vec![shape], connectors: Vec::new() }],
        report: vec![format!("SVG imported as one scalable shape ({w:.0} x {h:.0} source units). \
                              It stays fully vector and can be resized freely.")],
    })
}

// ================================================================ tiny XML parser (for Visio packages)

#[derive(Debug, Default)]
struct Xml {
    name: String,
    attrs: Vec<(String, String)>,
    children: Vec<Xml>,
    text: String,
}

impl Xml {
    fn attr(&self, n: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k == n).map(|(_, v)| v.as_str())
    }
    fn child(&self, n: &str) -> Option<&Xml> {
        self.children.iter().find(|c| c.name == n)
    }
    fn children_named<'a>(&'a self, n: &str) -> Vec<&'a Xml> {
        self.children.iter().filter(|c| c.name == n).collect()
    }
    /// Visio `<Cell N="..." V="..."/>` child as a number.
    fn cell(&self, n: &str) -> Option<f32> {
        self.children.iter()
            .find(|c| c.name == "Cell" && c.attr("N") == Some(n))
            .and_then(|c| c.attr("V")).and_then(|v| v.parse().ok())
    }
    fn cell_str(&self, n: &str) -> Option<&str> {
        self.children.iter()
            .find(|c| c.name == "Cell" && c.attr("N") == Some(n))
            .and_then(|c| c.attr("V"))
    }
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let end = tail.find(';').map(|e| e + 1).unwrap_or(1);
        let ent = &tail[..end];
        match ent {
            "&lt;" => out.push('<'),
            "&gt;" => out.push('>'),
            "&amp;" => out.push('&'),
            "&quot;" => out.push('"'),
            "&apos;" => out.push('\''),
            _ if ent.starts_with("&#x") || ent.starts_with("&#X") => {
                if let Ok(n) = u32::from_str_radix(&ent[3..ent.len() - 1], 16) {
                    if let Some(c) = char::from_u32(n) { out.push(c); }
                }
            }
            _ if ent.starts_with("&#") => {
                if let Ok(n) = ent[2..ent.len() - 1].parse::<u32>() {
                    if let Some(c) = char::from_u32(n) { out.push(c); }
                }
            }
            _ => out.push_str(ent),
        }
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

fn parse_xml(text: &str) -> Option<Xml> {
    let b = text.as_bytes();
    let mut i = 0usize;
    let mut stack: Vec<Xml> = Vec::new();
    let mut root: Option<Xml> = None;
    let push_node = |stack: &mut Vec<Xml>, root: &mut Option<Xml>, node: Xml| {
        if let Some(top) = stack.last_mut() { top.children.push(node); }
        else if root.is_none() { *root = Some(node); }
    };
    while i < b.len() {
        if b[i] == b'<' {
            if text[i..].starts_with("<!--") {
                i = text[i..].find("-->").map(|e| i + e + 3).unwrap_or(b.len());
            } else if text[i..].starts_with("<![CDATA[") {
                let end = text[i..].find("]]>").map(|e| i + e).unwrap_or(b.len());
                if let Some(top) = stack.last_mut() { top.text.push_str(&text[i + 9..end]); }
                i = text[i..].find("]]>").map(|e| i + e + 3).unwrap_or(b.len());
            } else if text[i..].starts_with("<?") {
                i = text[i..].find("?>").map(|e| i + e + 2).unwrap_or(b.len());
            } else if text[i..].starts_with("<!") {
                i = text[i..].find('>').map(|e| i + e + 1).unwrap_or(b.len());
            } else if text[i..].starts_with("</") {
                let end = text[i..].find('>').map(|e| i + e).unwrap_or(b.len());
                if let Some(node) = stack.pop() { push_node(&mut stack, &mut root, node); }
                i = end + 1;
            } else {
                // open tag
                let end = find_tag_end(text, i)?;
                let inner = &text[i + 1..end];
                let self_close = inner.trim_end().ends_with('/');
                let inner = inner.trim_end().trim_end_matches('/');
                let mut parts = inner.splitn(2, |c: char| c.is_whitespace());
                let raw_name = parts.next().unwrap_or("");
                let name = raw_name.rsplit(':').next().unwrap_or(raw_name).to_string();
                let mut node = Xml { name, ..Default::default() };
                if let Some(attr_text) = parts.next() { parse_attrs(attr_text, &mut node.attrs); }
                if self_close { push_node(&mut stack, &mut root, node); }
                else { stack.push(node); }
                i = end + 1;
            }
        } else {
            let end = text[i..].find('<').map(|e| i + e).unwrap_or(b.len());
            if let Some(top) = stack.last_mut() {
                let t = unescape(&text[i..end]);
                top.text.push_str(&t);
            }
            i = end;
        }
    }
    while let Some(node) = stack.pop() { push_node(&mut stack, &mut root, node); }
    root
}

fn find_tag_end(text: &str, start: usize) -> Option<usize> {
    let b = text.as_bytes();
    let mut quote: Option<u8> = None;
    let mut i = start;
    while i < b.len() {
        match quote {
            Some(q) => if b[i] == q { quote = None; },
            None => {
                if b[i] == b'"' || b[i] == b'\'' { quote = Some(b[i]); }
                else if b[i] == b'>' { return Some(i); }
            }
        }
        i += 1;
    }
    None
}

fn parse_attrs(text: &str, out: &mut Vec<(String, String)>) {
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        while i < b.len() && (b[i] as char).is_whitespace() { i += 1; }
        if i >= b.len() { break; }
        let ks = i;
        while i < b.len() && b[i] != b'=' && !(b[i] as char).is_whitespace() { i += 1; }
        let key = text[ks..i].to_string();
        while i < b.len() && (b[i] as char).is_whitespace() { i += 1; }
        if i < b.len() && b[i] == b'=' {
            i += 1;
            while i < b.len() && (b[i] as char).is_whitespace() { i += 1; }
            if i < b.len() && (b[i] == b'"' || b[i] == b'\'') {
                let q = b[i]; i += 1;
                let vs = i;
                while i < b.len() && b[i] != q { i += 1; }
                out.push((key, unescape(&text[vs..i])));
                i += 1;
            }
        } else if !key.is_empty() {
            out.push((key, String::new()));
        }
    }
}

// ================================================================ Visio shapes

enum VisItem {
    Shape(Shape),
    Conn(Connector),
}

struct VisStats {
    approx: usize,
    arcs: usize,
}

fn visio_color(cell: Option<&str>, default: &str) -> String {
    match cell {
        Some(v) if v.starts_with('#') && v.len() == 7 => v.to_string(),
        _ => default.to_string(),
    }
}

/// Build one Visio `<Shape>` into our model. `page_h_in` is the page
/// height in inches (Visio's origin is bottom-left). `off` accumulates
/// group offsets when flattening grouped shapes.
fn build_visio_shape(node: &Xml, page_h_in: f32, masters: &HashMap<String, String>,
                     off: (f32, f32), stats: &mut VisStats) -> Vec<VisItem> {
    let mut out = Vec::new();
    let w_in = node.cell("Width").unwrap_or(1.0).max(0.05);
    let h_in = node.cell("Height").unwrap_or(0.5).max(0.05);
    let pinx = node.cell("PinX").unwrap_or(0.0) + off.0;
    let piny = node.cell("PinY").unwrap_or(0.0) + off.1;
    let text = node.child("Text").map(|t| t.text.trim().to_string()).unwrap_or_default();
    let master_name = node.attr("Master").and_then(|id| masters.get(id)).cloned()
        .unwrap_or_default();
    let name = node.attr("NameU").or_else(|| node.attr("Name"))
        .map(|s| s.to_string()).unwrap_or_else(|| master_name.clone());

    // Grouped shapes: flatten the children into this shape's frame.
    if let Some(shapes) = node.child("Shapes") {
        let kids: Vec<&Xml> = shapes.children_named("Shape");
        if !kids.is_empty() {
            let child_off = (pinx - w_in / 2.0, piny - h_in / 2.0);
            for k in kids {
                out.extend(build_visio_shape(k, page_h_in, masters, child_off, stats));
            }
            return out;
        }
    }

    let fill = visio_color(node.cell_str("FillForegnd"), "#dae8fc");
    let line = visio_color(node.cell_str("LineColor"), "#6c8ebf");
    let fill_none = node.cell("FillPattern").map(|v| v == 0.0).unwrap_or(false);
    let line_none = node.cell("LinePattern").map(|v| v == 0.0).unwrap_or(false);
    let lw_px = node.cell("LineWeight").unwrap_or(0.0104) * PX_PER_IN;

    // 1-D shape => connector.
    if node.cell("BeginX").is_some() && node.cell("EndX").is_some() {
        let bx = node.cell("BeginX").unwrap_or(0.0) * PX_PER_IN;
        let by = (page_h_in - node.cell("BeginY").unwrap_or(0.0)) * PX_PER_IN;
        let ex = node.cell("EndX").unwrap_or(0.0) * PX_PER_IN;
        let ey = (page_h_in - node.cell("EndY").unwrap_or(0.0)) * PX_PER_IN;
        let mut c = Connector::new(next_id("conn"), "", "");
        c.points = vec![[bx, by], [ex, ey]];
        c.label = text;
        c.stroke = line;
        c.arrow_end = node.cell("EndArrow").map(|v| v != 0.0).unwrap_or(true);
        c.arrow_start = node.cell("BeginArrow").map(|v| v != 0.0).unwrap_or(false);
        c.line_width = lw_px.max(0.75);
        out.push(VisItem::Conn(c));
        return out;
    }

    let (w_px, h_px) = (w_in * PX_PER_IN, h_in * PX_PER_IN);
    let d = geometry_path(node, w_in, h_in, stats);
    let svg = match d {
        Some(d) => format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w_px:.1} {h_px:.1}\">\
             <path d=\"{d}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"{lw_px:.1}\"/></svg>",
            if fill_none { "none" } else { &fill },
            if line_none { "none" } else { &line }),
        None => {
            stats.approx += 1;
            let hint = format!("{name} {master_name}").to_lowercase();
            if hint.contains("ellipse") || hint.contains("circle") || hint.contains("oval") {
                format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w_px:.1} {h_px:.1}\">\
                         <ellipse cx=\"{:.1}\" cy=\"{:.1}\" rx=\"{:.1}\" ry=\"{:.1}\" fill=\"{}\" \
                         stroke=\"{}\" stroke-width=\"{lw_px:.1}\"/></svg>",
                        w_px / 2.0, h_px / 2.0, w_px / 2.0, h_px / 2.0,
                        if fill_none { "none" } else { &fill },
                        if line_none { "none" } else { &line })
            } else if hint.contains("diamond") || hint.contains("decision") {
                format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w_px:.1} {h_px:.1}\">\
                         <polygon points=\"{:.1},0 {w_px:.1},{:.1} {:.1},{h_px:.1} 0,{:.1}\" \
                         fill=\"{}\" stroke=\"{}\" stroke-width=\"{lw_px:.1}\"/></svg>",
                        w_px / 2.0, h_px / 2.0, w_px / 2.0, h_px / 2.0,
                        if fill_none { "none" } else { &fill },
                        if line_none { "none" } else { &line })
            } else {
                format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w_px:.1} {h_px:.1}\">\
                         <rect x=\"0\" y=\"0\" width=\"{w_px:.1}\" height=\"{h_px:.1}\" \
                         fill=\"{}\" stroke=\"{}\" stroke-width=\"{lw_px:.1}\"/></svg>",
                        if fill_none { "none" } else { &fill },
                        if line_none { "none" } else { &line })
            }
        }
    };
    let mut s = svg_shape(svg, w_px, h_px, &name);
    s.x = (pinx - w_in / 2.0) * PX_PER_IN;
    s.y = (page_h_in - (piny + h_in / 2.0)) * PX_PER_IN;
    s.text = text;
    s.fill = if fill_none { "none".into() } else { fill };
    s.stroke = if line_none { "none".into() } else { line };
    s.line_width = lw_px.max(0.5);
    if let Some(a) = node.cell("Angle") {
        s.rotation = -a.to_degrees();
    }
    s.flip_h = node.cell("FlipX").map(|v| v != 0.0).unwrap_or(false);
    s.flip_v = node.cell("FlipY").map(|v| v != 0.0).unwrap_or(false);
    out.push(VisItem::Shape(s));
    out
}

/// Convert a shape's Geometry sections to one SVG path in local pixel
/// coordinates (origin top-left of the shape, y flipped).
fn geometry_path(node: &Xml, w_in: f32, h_in: f32, stats: &mut VisStats) -> Option<String> {
    let sections: Vec<&Xml> = node.children.iter()
        .filter(|c| c.name == "Section" && c.attr("N") == Some("Geometry")).collect();
    if sections.is_empty() { return None; }
    let mut d = String::new();
    let mut any = false;
    for sec in sections {
        let mut cur = (0.0f32, 0.0f32);
        let mut start: Option<(f32, f32)> = None;
        let mut last: Option<(f32, f32)> = None;
        for row in sec.children_named("Row") {
            let t = row.attr("T").unwrap_or("");
            let gx = row.cell("X");
            let gy = row.cell("Y");
            let conv = |x: f32, y: f32| (x * PX_PER_IN, (h_in - y) * PX_PER_IN);
            match t {
                "MoveTo" | "RelMoveTo" => {
                    let (x, y) = if t.starts_with("Rel") {
                        (gx.unwrap_or(0.0) * w_in, gy.unwrap_or(0.0) * h_in)
                    } else { (gx.unwrap_or(0.0), gy.unwrap_or(0.0)) };
                    let (sx, sy) = conv(x, y);
                    d.push_str(&format!("M{sx:.1} {sy:.1}"));
                    cur = (x, y); start = Some((sx, sy)); last = Some((sx, sy));
                    any = true;
                }
                "LineTo" | "RelLineTo" | "PolylineTo" => {
                    let (x, y) = if t.starts_with("Rel") {
                        (gx.unwrap_or(0.0) * w_in, gy.unwrap_or(0.0) * h_in)
                    } else { (gx.unwrap_or(0.0), gy.unwrap_or(0.0)) };
                    let (sx, sy) = conv(x, y);
                    d.push_str(&format!("L{sx:.1} {sy:.1}"));
                    cur = (x, y); last = Some((sx, sy));
                    any = true;
                }
                "CubicBezTo" | "RelCubBezTo" => {
                    let rel = t.starts_with("Rel");
                    let sc = |v: Option<f32>, dim: f32| if rel { v.unwrap_or(0.0) * dim } else { v.unwrap_or(0.0) };
                    let (x, y) = (sc(gx, w_in), sc(gy, h_in));
                    let (c1x, c1y) = (sc(row.cell("A"), w_in), sc(row.cell("B"), h_in));
                    let (c2x, c2y) = (sc(row.cell("C"), w_in), sc(row.cell("D"), h_in));
                    let (ex, ey) = conv(x, y);
                    let (a, b) = conv(c1x, c1y);
                    let (c, dd) = conv(c2x, c2y);
                    d.push_str(&format!("C{a:.1} {b:.1} {c:.1} {dd:.1} {ex:.1} {ey:.1}"));
                    cur = (x, y); last = Some((ex, ey));
                    any = true;
                }
                "EllipticalArcTo" | "ArcTo" => {
                    // Approximated by a straight segment to the end point.
                    let (x, y) = (gx.unwrap_or(cur.0), gy.unwrap_or(cur.1));
                    let (sx, sy) = conv(x, y);
                    d.push_str(&format!("L{sx:.1} {sy:.1}"));
                    cur = (x, y); last = Some((sx, sy));
                    stats.arcs += 1;
                    any = true;
                }
                _ => {}
            }
        }
        if start.is_some() && start == last && any {
            d.push('Z');
        }
    }
    if any { Some(d) } else { None }
}

// ================================================================ VSDX / stencils

fn zip_entries(bytes: &[u8]) -> Result<HashMap<String, Vec<u8>>, String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes.to_vec()))
        .map_err(|e| format!("not a valid Visio package ({e})"))?;
    let mut map = HashMap::new();
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(|e| e.to_string())?;
        if f.is_dir() { continue; }
        let name = f.name().replace('\\', "/");
        let mut data = Vec::new();
        f.read_to_end(&mut data).map_err(|e| e.to_string())?;
        map.insert(name, data);
    }
    Ok(map)
}

fn rels_map(entries: &HashMap<String, Vec<u8>>, path: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    if let Some(data) = entries.get(path) {
        if let Some(root) = parse_xml(&String::from_utf8_lossy(data)) {
            for r in root.children_named("Relationship") {
                if let (Some(id), Some(t)) = (r.attr("Id"), r.attr("Target")) {
                    out.insert(id.to_string(), t.to_string());
                }
            }
        }
    }
    out
}

fn master_names(entries: &HashMap<String, Vec<u8>>) -> HashMap<String, String> {
    let mut out = HashMap::new();
    if let Some(data) = entries.get("visio/masters/masters.xml") {
        if let Some(root) = parse_xml(&String::from_utf8_lossy(data)) {
            for m in root.children_named("Master") {
                if let Some(id) = m.attr("ID") {
                    let n = m.attr("NameU").or_else(|| m.attr("Name")).unwrap_or("");
                    out.insert(id.to_string(), n.to_string());
                }
            }
        }
    }
    out
}

pub fn import_vsdx(bytes: &[u8], file_name: &str) -> Result<ImportOutcome, String> {
    let entries = zip_entries(bytes)?;
    let masters = master_names(&entries);
    let mut page_files: Vec<(String, String)> = Vec::new(); // (display name, entry path)
    if let Some(data) = entries.get("visio/pages/pages.xml") {
        let rels = rels_map(&entries, "visio/pages/_rels/pages.xml.rels");
        if let Some(root) = parse_xml(&String::from_utf8_lossy(data)) {
            for p in root.children_named("Page") {
                let name = p.attr("Name").unwrap_or("Page").to_string();
                if let Some(rel) = p.child("Rel").and_then(|r| r.attr("r:id")) {
                    if let Some(target) = rels.get(rel) {
                        let path = if let Some(stripped) = target.strip_prefix('/') {
                            stripped.to_string()
                        } else {
                            format!("visio/pages/{target}")
                        };
                        page_files.push((name, path));
                    }
                }
            }
        }
    }
    if page_files.is_empty() {
        let mut keys: Vec<&String> = entries.keys()
            .filter(|k| k.starts_with("visio/pages/page") && k.ends_with(".xml"))
            .collect();
        keys.sort();
        for (i, k) in keys.iter().enumerate() {
            page_files.push((format!("Page {}", i + 1), (*k).clone()));
        }
    }
    if page_files.is_empty() {
        return Err("no drawing pages found in that VSDX file".into());
    }
    let mut pages = Vec::new();
    let mut stats = VisStats { approx: 0, arcs: 0 };
    let (mut n_shapes, mut n_conns) = (0usize, 0usize);
    for (name, path) in &page_files {
        let Some(data) = entries.get(path) else { continue };
        let Some(root) = parse_xml(&String::from_utf8_lossy(data)) else { continue };
        let sheet = root.child("PageSheet");
        let pw_in = sheet.and_then(|s| s.cell("PageWidth")).unwrap_or(11.69);
        let ph_in = sheet.and_then(|s| s.cell("PageHeight")).unwrap_or(8.27);
        let mut page = ImportedPage {
            name: name.clone(), width: pw_in * PX_PER_IN, height: ph_in * PX_PER_IN,
            shapes: Vec::new(), connectors: Vec::new(),
        };
        if let Some(shapes) = root.child("Shapes") {
            for node in shapes.children_named("Shape") {
                for item in build_visio_shape(node, ph_in, &masters, (0.0, 0.0), &mut stats) {
                    match item {
                        VisItem::Shape(s) => { n_shapes += 1; page.shapes.push(s); }
                        VisItem::Conn(c) => { n_conns += 1; page.connectors.push(c); }
                    }
                }
            }
        }
        pages.push(page);
    }
    let mut report = vec![format!(
        "VSDX \"{file_name}\" imported: {} page(s), {n_shapes} shape(s), {n_conns} connector(s). \
         Shapes keep their Visio text, fill and line colours and are fully editable.",
        pages.len())];
    if stats.approx > 0 {
        report.push(format!("{} shape(s) had no geometry of their own (it lives in their \
                             master) and were approximated by an outline.", stats.approx));
    }
    if stats.arcs > 0 {
        report.push(format!("{} arc segment(s) were approximated by straight lines.", stats.arcs));
    }
    if entries.contains_key("vbaProject.bin") {
        report.push("The file contains VBA macros. They were noted, never executed.".into());
    }
    Ok(ImportOutcome { mode: ImportMode::AppendPages, pages, report })
}

pub fn import_stencil(bytes: &[u8], file_name: &str) -> Result<ImportOutcome, String> {
    let entries = zip_entries(bytes)?;
    let data = entries.get("visio/masters/masters.xml")
        .ok_or("no masters found in that stencil file")?;
    let root = parse_xml(&String::from_utf8_lossy(data))
        .ok_or("could not read the stencil's master list")?;
    let rels = rels_map(&entries, "visio/masters/_rels/masters.xml.rels");
    let masters = master_names(&entries);
    let mut stats = VisStats { approx: 0, arcs: 0 };
    let mut shapes: Vec<Shape> = Vec::new();
    for m in root.children_named("Master") {
        let Some(rel) = m.child("Rel").and_then(|r| r.attr("r:id")) else { continue };
        let Some(target) = rels.get(rel) else { continue };
        let path = if let Some(stripped) = target.strip_prefix('/') {
            stripped.to_string()
        } else {
            format!("visio/masters/{target}")
        };
        let Some(mdata) = entries.get(&path) else { continue };
        let Some(mroot) = parse_xml(&String::from_utf8_lossy(mdata)) else { continue };
        let Some(shapes_node) = mroot.child("Shapes")
            .or_else(|| mroot.children.iter().find(|c| c.name == "Shapes")) else { continue };
        for node in shapes_node.children_named("Shape") {
            let h_in = node.cell("Height").unwrap_or(0.5);
            for item in build_visio_shape(node, h_in, &masters, (0.0, 0.0), &mut stats) {
                if let VisItem::Shape(s) = item { shapes.push(s); }
            }
        }
    }
    if shapes.is_empty() {
        return Err("no usable master shapes found in that stencil".into());
    }
    // Lay the masters out on a grid page.
    let cols = (shapes.len() as f32).sqrt().ceil().max(1.0) as usize;
    let (cell_w, cell_h) = (170.0f32, 130.0f32);
    for (i, s) in shapes.iter_mut().enumerate() {
        let (cx, cy) = ((i % cols) as f32 * cell_w + 20.0, (i / cols) as f32 * cell_h + 20.0);
        s.x = cx + (cell_w - 30.0 - s.width).max(0.0) / 2.0;
        s.y = cy + (cell_h - 40.0 - s.height).max(0.0) / 2.0;
        if s.text.is_empty() { s.text = s.name.clone(); }
    }
    let rows = (shapes.len() + cols - 1) / cols;
    let page = ImportedPage {
        name: format!("Stencil: {}", file_name.rsplit(['/', '\\']).next().unwrap_or(file_name)),
        width: cols as f32 * cell_w + 40.0, height: rows as f32 * cell_h + 40.0,
        shapes, connectors: Vec::new(),
    };
    let n = page.shapes.len();
    Ok(ImportOutcome {
        mode: ImportMode::AppendPages,
        pages: vec![page],
        report: vec![format!("Stencil imported: {n} master shape(s) laid out on a new page. \
                              Copy any of them into your diagrams.")],
    })
}

// ================================================================ PDF / EPS / AI vector files

fn rgb_hex(r: f32, g: f32, b: f32) -> String {
    let c = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", c(r), c(g), c(b))
}

fn cmyk_hex(c: f32, m: f32, y: f32, k: f32) -> String {
    rgb_hex(1.0 - (c + k).min(1.0), 1.0 - (m + k).min(1.0), 1.0 - (y + k).min(1.0))
}

/// Accumulates one path in source coordinates and flips y on output.
struct PathBuild {
    d: String,
    page_h: f32,
    y_off: f32,
    x_off: f32,
}

impl PathBuild {
    fn new(page_h: f32, x_off: f32, y_off: f32) -> Self {
        PathBuild { d: String::new(), page_h, x_off, y_off }
    }
    fn fy(&self, y: f32) -> f32 { self.page_h - (y - self.y_off) }
    fn fx(&self, x: f32) -> f32 { x - self.x_off }
    fn m(&mut self, x: f32, y: f32) {
        self.d.push_str(&format!("M{:.1} {:.1}", self.fx(x), self.fy(y)));
    }
    fn l(&mut self, x: f32, y: f32) {
        self.d.push_str(&format!("L{:.1} {:.1}", self.fx(x), self.fy(y)));
    }
    fn c(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.d.push_str(&format!("C{:.1} {:.1} {:.1} {:.1} {:.1} {:.1}",
            self.fx(x1), self.fy(y1), self.fx(x2), self.fy(y2), self.fx(x), self.fy(y)));
    }
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32) {
        // PDF rect: lower-left corner, counter-clockwise.
        self.m(x, y);
        self.l(x + w, y);
        self.l(x + w, y + h);
        self.l(x, y + h);
        self.d.push('Z');
    }
    fn close(&mut self) { self.d.push('Z'); }
    fn empty(&self) -> bool { self.d.is_empty() }
}

/// Tokenize a PDF/PostScript content stream into numbers and words.
fn content_tokens(text: &str) -> Vec<CTok> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let ch = b[i] as char;
        if ch == '%' {
            while i < b.len() && b[i] != b'\n' { i += 1; }
        } else if ch == '(' {
            // string literal: skip, honouring escapes and nesting
            let mut depth = 1;
            i += 1;
            while i < b.len() && depth > 0 {
                if b[i] == b'\\' { i += 1; }
                else if b[i] == b'(' { depth += 1; }
                else if b[i] == b')' { depth -= 1; }
                i += 1;
            }
        } else if ch == '<' && i + 1 < b.len() && b[i + 1] != b'<' {
            while i < b.len() && b[i] != b'>' { i += 1; }
            i += 1;
        } else if ch.is_whitespace() || ch == '[' || ch == ']' || ch == '{' || ch == '}' {
            i += 1;
        } else if ch == '/' {
            let s = i;
            while i < b.len() && !(b[i] as char).is_whitespace()
                && !matches!(b[i] as char, '[' | ']' | '(' | '<' | '>' | '/' | '%') { i += 1; }
            out.push(CTok::Word(text[s..i].to_string()));
        } else if ch.is_ascii_digit() || ch == '.' || ch == '-' || ch == '+' {
            let s = i;
            while i < b.len() && ((b[i] as char).is_ascii_digit()
                || matches!(b[i] as char, '.' | '-' | '+' | 'e' | 'E')) { i += 1; }
            if let Ok(v) = text[s..i].parse::<f32>() { out.push(CTok::Num(v)); }
        } else if ch.is_ascii_alphabetic() || ch == '*' || ch == '\'' || ch == '"' {
            let s = i;
            while i < b.len() && ((b[i] as char).is_ascii_alphabetic()
                || matches!(b[i] as char, '*' | '\'')) { i += 1; }
            out.push(CTok::Word(text[s..i].to_string()));
        } else {
            i += 1;
        }
    }
    out
}

enum CTok {
    Num(f32),
    Word(String),
}

/// Interpret PDF-style painting operators over a token stream.
/// `ps` selects the PostScript/EPS operator spellings as well.
fn paint_paths(tokens: &[CTok], page_h: f32, x_off: f32, y_off: f32, ps: bool) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut stack: Vec<f32> = Vec::new();
    let mut fill = "#000000".to_string();
    let mut stroke = "#000000".to_string();
    let mut lw = 1.0f32;
    let mut path = PathBuild::new(page_h, x_off, y_off);
    let mut cur = (0.0f32, 0.0f32);
    let take = |stack: &mut Vec<f32>, n: usize| -> Option<Vec<f32>> {
        if stack.len() >= n {
            Some(stack.split_off(stack.len() - n))
        } else { None }
    };
    let emit = |out: &mut Vec<String>, path: &PathBuild, mode: &str, fill: &str, stroke: &str, lw: f32| {
        if path.empty() { return; }
        let (f, s) = match mode {
            "fill" => (fill, "none"),
            "stroke" => ("none", stroke),
            _ => (fill, stroke),
        };
        out.push(format!("<path d=\"{}\" fill=\"{f}\" stroke=\"{s}\" stroke-width=\"{lw:.1}\"/>",
                         path.d));
    };
    for tok in tokens {
        match tok {
            CTok::Num(v) => stack.push(*v),
            CTok::Word(w) => {
                let op = w.as_str();
                match op {
                    "m" | "moveto" => if let Some(v) = take(&mut stack, 2) {
                        path.m(v[0], v[1]); cur = (v[0], v[1]);
                    },
                    "l" | "lineto" => if let Some(v) = take(&mut stack, 2) {
                        path.l(v[0], v[1]); cur = (v[0], v[1]);
                    },
                    "c" | "curveto" => if let Some(v) = take(&mut stack, 6) {
                        path.c(v[0], v[1], v[2], v[3], v[4], v[5]); cur = (v[4], v[5]);
                    },
                    "v" => if let Some(v) = take(&mut stack, 4) {
                        path.c(cur.0, cur.1, v[0], v[1], v[2], v[3]); cur = (v[2], v[3]);
                    },
                    "y" => if let Some(v) = take(&mut stack, 4) {
                        path.c(v[0], v[1], v[2], v[3], v[2], v[3]); cur = (v[2], v[3]);
                    },
                    "h" | "closepath" => path.close(),
                    "re" => if let Some(v) = take(&mut stack, 4) {
                        path.rect(v[0], v[1], v[2], v[3]); cur = (v[0], v[1]);
                    },
                    "f" | "F" | "f*" | "fill" => { emit(&mut out, &path, "fill", &fill, &stroke, lw); path = PathBuild::new(page_h, x_off, y_off); }
                    "S" | "stroke" => { emit(&mut out, &path, "stroke", &fill, &stroke, lw); path = PathBuild::new(page_h, x_off, y_off); }
                    "s" => { path.close(); emit(&mut out, &path, "stroke", &fill, &stroke, lw); path = PathBuild::new(page_h, x_off, y_off); }
                    "B" | "B*" | "b" | "b*" => {
                        if op.starts_with('b') { path.close(); }
                        emit(&mut out, &path, "both", &fill, &stroke, lw);
                        path = PathBuild::new(page_h, x_off, y_off);
                    }
                    "n" | "newpath" => { path = PathBuild::new(page_h, x_off, y_off); }
                    "rg" => if let Some(v) = take(&mut stack, 3) { fill = rgb_hex(v[0], v[1], v[2]); },
                    "RG" => if let Some(v) = take(&mut stack, 3) { stroke = rgb_hex(v[0], v[1], v[2]); },
                    "g" => if let Some(v) = take(&mut stack, 1) { fill = rgb_hex(v[0], v[0], v[0]); },
                    "G" => if let Some(v) = take(&mut stack, 1) { stroke = rgb_hex(v[0], v[0], v[0]); },
                    "k" => if let Some(v) = take(&mut stack, 4) { fill = cmyk_hex(v[0], v[1], v[2], v[3]); },
                    "K" => if let Some(v) = take(&mut stack, 4) { stroke = cmyk_hex(v[0], v[1], v[2], v[3]); },
                    "w" | "setlinewidth" => if let Some(v) = take(&mut stack, 1) { lw = v[0].max(0.25); },
                    "setrgbcolor" if ps => if let Some(v) = take(&mut stack, 3) {
                        fill = rgb_hex(v[0], v[1], v[2]); stroke = fill.clone();
                    },
                    "setgray" if ps => if let Some(v) = take(&mut stack, 1) {
                        fill = rgb_hex(v[0], v[0], v[0]); stroke = fill.clone();
                    },
                    _ => {}
                }
                stack.clear();
            }
        }
    }
    out
}

fn outcome_from_paths(paths: Vec<String>, w: f32, h: f32, name: &str, kind: &str)
        -> Result<ImportOutcome, String> {
    if paths.is_empty() {
        return Err(format!("no vector paths could be read from that {kind} file \
                            (text, images and gradients are not imported)"));
    }
    let svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w:.0} {h:.0}\">{}</svg>",
                      paths.concat());
    let (dw, dh) = fit_size(w, h, 640.0, 480.0);
    let n = paths.len();
    let shape = svg_shape(svg, dw, dh, name);
    Ok(ImportOutcome {
        mode: ImportMode::InsertShapes,
        pages: vec![ImportedPage { name: kind.into(), width: dw, height: dh,
                                   shapes: vec![shape], connectors: Vec::new() }],
        report: vec![format!("{kind} artwork imported as one scalable vector shape \
                              ({n} path(s)). Text, images and gradients in the file are not imported.")],
    })
}

fn pdf_content_streams(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i + 6 < bytes.len() {
        if &bytes[i..i + 6] == b"stream" && (i == 0 || &bytes[i.saturating_sub(3)..i] != b"end") {
            let mut start = i + 6;
            if start < bytes.len() && bytes[start] == b'\r' { start += 1; }
            if start < bytes.len() && bytes[start] == b'\n' { start += 1; }
            let end = find_subslice(&bytes[start..], b"endstream")
                .map(|e| start + e).unwrap_or(bytes.len());
            let raw = &bytes[start..end];
            let decoded = {
                use std::io::Read as _;
                let mut buf = Vec::new();
                let ok_z = flate2::read::ZlibDecoder::new(raw).read_to_end(&mut buf).is_ok();
                if ok_z && !buf.is_empty() { Some(buf) } else {
                    let mut buf2 = Vec::new();
                    let ok_d = flate2::read::DeflateDecoder::new(raw).read_to_end(&mut buf2).is_ok();
                    if ok_d && !buf2.is_empty() { Some(buf2) }
                    else if raw.iter().filter(|c| c.is_ascii_graphic() || c.is_ascii_whitespace()).count()
                            > raw.len() * 3 / 4 { Some(raw.to_vec()) }
                    else { None }
                }
            };
            if let Some(d) = decoded { out.extend_from_slice(&d); out.push(b'\n'); }
            i = end;
        } else {
            i += 1;
        }
    }
    out
}

fn find_subslice(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

pub fn import_vector_bytes(bytes: &[u8], name: &str) -> Result<ImportOutcome, String> {
    let is_pdf = bytes.starts_with(b"%PDF") || find_subslice(bytes, b"endstream").is_some();
    if is_pdf {
        let text = String::from_utf8_lossy(bytes).into_owned();
        let (mut w, mut h) = (612.0f32, 792.0f32);
        if let Some(i) = text.find("MediaBox") {
            let nums = numbers_in(&text[i..text.len().min(i + 60)]);
            if nums.len() >= 4 && nums[2] > nums[0] && nums[3] > nums[1] {
                w = nums[2] - nums[0];
                h = nums[3] - nums[1];
            }
        }
        let content = pdf_content_streams(bytes);
        if content.is_empty() {
            return Err("no readable content streams in that PDF/AI file".into());
        }
        let tokens = content_tokens(&String::from_utf8_lossy(&content));
        let paths = paint_paths(&tokens, h, 0.0, 0.0, false);
        outcome_from_paths(paths, w, h, name, "PDF/AI")
    } else {
        let text = String::from_utf8_lossy(bytes).into_owned();
        if !text.contains("%!PS") && !text.to_lowercase().contains("illustrator") {
            return Err("that file is neither a PDF nor a PostScript/EPS vector file".into());
        }
        let (mut llx, mut lly, mut urx, mut ury) = (0.0f32, 0.0f32, 612.0f32, 792.0f32);
        if let Some(i) = text.find("%%BoundingBox:") {
            let nums = numbers_in(&text[i + 14..text.len().min(i + 60)]);
            if nums.len() >= 4 { llx = nums[0]; lly = nums[1]; urx = nums[2]; ury = nums[3]; }
        }
        let tokens = content_tokens(&text);
        let paths = paint_paths(&tokens, ury, llx, lly, true);
        outcome_from_paths(paths, (urx - llx).max(1.0), (ury - lly).max(1.0), name, "EPS/AI")
    }
}

// ================================================================ tests

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    #[test]
    fn svg_dims_from_viewbox() {
        let (w, h) = svg_root_dims("<svg viewBox=\"0 0 200 100\"><rect x=\"0\" y=\"0\" width=\"5\" height=\"5\"/></svg>");
        assert_eq!((w, h), (200.0, 100.0));
        let out = import_svg("<svg viewBox=\"0 0 200 100\"><rect width=\"5\" height=\"5\"/></svg>", "x.svg").unwrap();
        assert_eq!(out.pages[0].shapes.len(), 1);
    }

    #[test]
    fn xml_parser_cells_and_text() {
        let root = parse_xml("<Page><Shapes><Shape ID=\"2\"><Cell N=\"PinX\" V=\"3.5\"/>\
                              <Text>Hello &amp; bye</Text></Shape></Shapes></Page>").unwrap();
        let shape = root.child("Shapes").unwrap().child("Shape").unwrap();
        assert_eq!(shape.cell("PinX"), Some(3.5));
        assert_eq!(shape.child("Text").unwrap().text, "Hello & bye");
    }

    fn make_vsdx() -> Vec<u8> {
        let mut buf = Vec::new();
        {
            let mut zip = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
            let opts = zip::write::SimpleFileOptions::default();
            zip.start_file("visio/pages/pages.xml", opts).unwrap();
            zip.write_all(b"<Pages><Page ID=\"0\" Name=\"Flow\"><Rel r:id=\"rId1\"/></Page></Pages>").unwrap();
            zip.start_file("visio/pages/_rels/pages.xml.rels", opts).unwrap();
            zip.write_all(b"<Relationships><Relationship Id=\"rId1\" Target=\"page1.xml\"/></Relationships>").unwrap();
            zip.start_file("visio/pages/page1.xml", opts).unwrap();
            zip.write_all(br##"<Page><PageSheet><Cell N="PageWidth" V="10"/><Cell N="PageHeight" V="8"/></PageSheet><Shapes><Shape ID="2" NameU="Box"><Cell N="PinX" V="5"/><Cell N="PinY" V="4"/><Cell N="Width" V="2"/><Cell N="Height" V="1"/><Cell N="FillForegnd" V="#ff0000"/><Section N="Geometry"><Row T="MoveTo"><Cell N="X" V="0"/><Cell N="Y" V="0"/></Row><Row T="LineTo"><Cell N="X" V="2"/><Cell N="Y" V="0"/></Row><Row T="LineTo"><Cell N="X" V="2"/><Cell N="Y" V="1"/></Row><Row T="LineTo"><Cell N="X" V="0"/><Cell N="Y" V="1"/></Row><Row T="LineTo"><Cell N="X" V="0"/><Cell N="Y" V="0"/></Row></Section><Text>Hi</Text></Shape><Shape ID="3" NameU="Link"><Cell N="BeginX" V="1"/><Cell N="BeginY" V="1"/><Cell N="EndX" V="4"/><Cell N="EndY" V="2"/></Shape></Shapes></Page>"##).unwrap();
            zip.finish().unwrap();
        }
        buf
    }

    #[test]
    fn vsdx_import_shapes_and_connector() {
        let out = import_vsdx(&make_vsdx(), "t.vsdx").unwrap();
        assert_eq!(out.pages.len(), 1);
        let p = &out.pages[0];
        assert_eq!(p.name, "Flow");
        assert_eq!(p.shapes.len(), 1);
        assert_eq!(p.connectors.len(), 1);
        assert_eq!(p.shapes[0].text, "Hi");
        assert_eq!(p.shapes[0].fill, "#ff0000");
        // Pin (5,4)in, size 2x1in on an 8in-high page -> x=384, y=336 px.
        assert!((p.shapes[0].x - 384.0).abs() < 0.5);
        assert!((p.shapes[0].y - 336.0).abs() < 0.5);
        assert_eq!(p.connectors[0].points, vec![[96.0, 672.0], [384.0, 576.0]]);
    }

    #[test]
    fn eps_paths_parse() {
        let eps = "%!PS-Adobe-3.0 EPSF-3.0\n%%BoundingBox: 0 0 100 100\n\
                   1 0 0 setrgbcolor\n10 10 m 90 10 l 90 90 l h f\n";
        let out = import_vector_bytes(eps.as_bytes(), "a.eps").unwrap();
        assert_eq!(out.pages[0].shapes.len(), 1);
        let svg = out.pages[0].shapes[0].extras["svg"].as_str().unwrap();
        assert!(svg.contains("#ff0000"), "{svg}");
        assert!(svg.contains("M10.0 90.0"), "{svg}");
    }

    #[test]
    fn pdf_paths_parse() {
        let content = "0 0 1 rg 10 10 50 40 re f";
        let mut comp = Vec::new();
        flate2::write::ZlibEncoder::new(&mut comp, flate2::Compression::fast())
            .write_all(content.as_bytes()).unwrap();
        let mut pdf = Vec::new();
        pdf.extend_from_slice(b"%PDF-1.4\n1 0 obj<</MediaBox[0 0 200 200]>>endobj\nstream\n");
        pdf.extend_from_slice(&comp);
        pdf.extend_from_slice(b"\nendstream\n%%EOF");
        let out = import_vector_bytes(&pdf, "a.pdf").unwrap();
        let svg = out.pages[0].shapes[0].extras["svg"].as_str().unwrap().to_string();
        assert!(svg.contains("#0000ff"), "{svg}");
        assert!(svg.contains("M10.0 190.0"), "{svg}");
    }
}
