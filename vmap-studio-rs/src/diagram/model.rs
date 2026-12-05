//! Diagram data model — field-compatible with the Python module's
//! `.vdiag.json` format so files interchange between v1 (Python) and
//! v2 (Rust).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub type Props = HashMap<String, String>;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Master {
    pub id: String,
    pub name: String,
    pub category: String,
    pub kind: String,
    #[serde(rename = "w")]
    pub width: f32,
    #[serde(rename = "h")]
    pub height: f32,
    pub fill: String,
    pub stroke: String,
    #[serde(default)]
    pub svg: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Shape {
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub kind: String,
    pub x: f32,
    pub y: f32,
    #[serde(rename = "w", default = "d_w")]
    pub width: f32,
    #[serde(rename = "h", default = "d_h")]
    pub height: f32,
    #[serde(default)]
    pub text: String,
    #[serde(default = "d_fill")]
    pub fill: String,
    #[serde(default = "d_stroke")]
    pub stroke: String,
    #[serde(default = "d_lw")]
    pub line_width: f32,
    #[serde(default = "d_fs")]
    pub font_size: f32,
    #[serde(default)]
    pub rotation: f32,
    #[serde(default)]
    pub flip_h: bool,
    #[serde(default)]
    pub flip_v: bool,
    #[serde(default = "d_layer")]
    pub layer: String,
    #[serde(default)]
    pub group_id: String,
    #[serde(default)]
    pub properties: Props,
    #[serde(default)]
    pub extras: serde_json::Value,
    #[serde(default)]
    pub data_link: serde_json::Value,
    #[serde(default)]
    pub master_id: String,
}

fn d_w() -> f32 { 120.0 }
fn d_h() -> f32 { 60.0 }
fn d_fill() -> String { "#dae8fc".into() }
fn d_stroke() -> String { "#6c8ebf".into() }
fn d_lw() -> f32 { 1.5 }
fn d_fs() -> f32 { 11.0 }
fn d_layer() -> String { "Layer 1".into() }

impl Shape {
    pub fn new(id: String, kind: &str, x: f32, y: f32, w: f32, h: f32) -> Self {
        Shape {
            id, name: String::new(), kind: kind.into(), x, y, width: w, height: h,
            text: String::new(), fill: d_fill(), stroke: d_stroke(), line_width: d_lw(),
            font_size: d_fs(), rotation: 0.0, flip_h: false, flip_v: false,
            layer: d_layer(), group_id: String::new(), properties: Props::new(),
            extras: serde_json::Value::Null, data_link: serde_json::Value::Null,
            master_id: String::new(),
        }
    }
    pub fn rect(&self) -> egui::Rect {
        egui::Rect::from_min_size(egui::pos2(self.x, self.y), egui::vec2(self.width, self.height))
    }
    pub fn center(&self) -> egui::Pos2 {
        egui::pos2(self.x + self.width / 2.0, self.y + self.height / 2.0)
    }
    /// SVG artwork attached to this shape, if any (extras["svg"] or master art).
    pub fn svg_art(&self) -> Option<String> {
        if self.kind == "svg" {
            if let Some(s) = self.extras.get("svg").and_then(|v| v.as_str()) {
                return Some(s.to_string());
            }
        }
        None
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Connector {
    pub id: String,
    #[serde(default)]
    pub source_id: String,
    #[serde(default)]
    pub target_id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default = "d_style")]
    pub style: String,
    #[serde(default)]
    pub arrow_start: bool,
    #[serde(default = "d_true")]
    pub arrow_end: bool,
    #[serde(default = "d_stroke")]
    pub stroke: String,
    #[serde(default = "d_lw")]
    pub line_width: f32,
    #[serde(default)]
    pub points: Vec<[f32; 2]>,
}

fn d_style() -> String { "straight".into() }
fn d_true() -> bool { true }

impl Connector {
    pub fn new(id: String, source: &str, target: &str) -> Self {
        Connector {
            id, source_id: source.into(), target_id: target.into(), label: String::new(),
            style: d_style(), arrow_start: false, arrow_end: true, stroke: d_stroke(),
            line_width: d_lw(), points: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Layer {
    pub name: String,
    #[serde(default = "d_true")]
    pub visible: bool,
    #[serde(default)]
    pub locked: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Page {
    pub name: String,
    #[serde(default = "d_pw")]
    pub width: f32,
    #[serde(default = "d_ph")]
    pub height: f32,
    #[serde(default)]
    pub shapes: Vec<Shape>,
    #[serde(default)]
    pub connectors: Vec<Connector>,
    #[serde(default)]
    pub layers: Vec<Layer>,
    #[serde(default = "d_bg")]
    pub bg: String,
    #[serde(default)]
    pub border: u8,
    #[serde(default)]
    pub title_block: u8,
}

fn d_pw() -> f32 { 1122.0 }
fn d_ph() -> f32 { 794.0 }
fn d_bg() -> String { "#ffffff".to_string() }

impl Page {
    pub fn new(name: &str) -> Self {
        Page {
            name: name.into(), width: d_pw(), height: d_ph(),
            shapes: Vec::new(), connectors: Vec::new(),
            layers: vec![Layer { name: "Layer 1".into(), visible: true, locked: false }],
            bg: d_bg(), border: 0, title_block: 0,
        }
    }
    pub fn shape(&self, id: &str) -> Option<&Shape> {
        self.shapes.iter().find(|s| s.id == id)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DiagramDocument {
    #[serde(default = "d_title")]
    pub title: String,
    #[serde(default)]
    pub masters: Vec<Master>,
    pub pages: Vec<Page>,
    #[serde(default)]
    pub datasets: serde_json::Value,
    #[serde(default)]
    pub data_graphics: serde_json::Value,
    #[serde(skip)]
    pub current: usize,
}

fn d_title() -> String { "Untitled Diagram".into() }

impl DiagramDocument {
    pub fn new() -> Self {
        DiagramDocument {
            title: d_title(), masters: Vec::new(), pages: vec![Page::new("Page 1")],
            datasets: serde_json::Value::Null, data_graphics: serde_json::Value::Null,
            current: 0,
        }
    }
    pub fn page(&self) -> &Page {
        &self.pages[self.current.min(self.pages.len().saturating_sub(1))]
    }
    pub fn page_mut(&mut self) -> &mut Page {
        let i = self.current.min(self.pages.len().saturating_sub(1));
        &mut self.pages[i]
    }
}

/// Parse a "#rrggbb" colour (falls back to grey). "none" is transparent.
pub fn color(hex: &str) -> egui::Color32 {
    if hex.eq_ignore_ascii_case("none") {
        return egui::Color32::TRANSPARENT;
    }
    let h = hex.trim_start_matches('#');
    if h.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&h[0..2], 16),
            u8::from_str_radix(&h[2..4], 16),
            u8::from_str_radix(&h[4..6], 16),
        ) {
            return egui::Color32::from_rgb(r, g, b);
        }
    }
    egui::Color32::GRAY
}

static mut COUNTER: u64 = 0;

pub fn next_id(prefix: &str) -> String {
    let n = unsafe {
        COUNTER += 1;
        COUNTER
    };
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    format!("{prefix}-{:x}{:x}", t % 0xFFFFFF, n)
}
