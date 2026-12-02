//! Diagram editor with a Visio-style chrome: ribbon (File / Home /
//! Insert / Design / View), left Shapes pane with search + categories,
//! rulers, page tabs and a status bar — the v2 default UI.

pub mod ai;
pub mod model;
pub mod svg;
pub mod textio;

use model::{color, next_id, Connector, DiagramDocument, Master, Shape};
use std::sync::mpsc;

#[derive(PartialEq, Clone, Copy)]
enum Tool {
    Pointer,
    Connector,
    Text,
}

#[derive(PartialEq, Clone, Copy)]
enum SelectMode {
    Rect,
    Lasso,
}

/// Style attributes carried by Copy Style / Format Painter and Quick Styles.
#[derive(Clone)]
pub struct StyleAttrs {
    fill: String,
    stroke: String,
    line_width: f32,
    font_size: f32,
    text_color: String,
    font_family: String,
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
}

fn ex_str<'a>(shape: &'a Shape, key: &str) -> Option<&'a str> {
    shape.extras.get(key).and_then(|v| v.as_str())
}

fn ex_bool(shape: &Shape, key: &str) -> bool {
    shape.extras.get(key).and_then(|v| v.as_bool()).unwrap_or(false)
}

fn ex_f32(shape: &Shape, key: &str, default: f32) -> f32 {
    shape.extras.get(key).and_then(|v| v.as_f64()).map(|v| v as f32).unwrap_or(default)
}

fn set_ex(shape: &mut Shape, key: &str, value: serde_json::Value) {
    if !shape.extras.is_object() {
        shape.extras = serde_json::json!({});
    }
    shape.extras[key] = value;
}

fn style_of(shape: &Shape) -> StyleAttrs {
    StyleAttrs {
        fill: shape.fill.clone(),
        stroke: shape.stroke.clone(),
        line_width: shape.line_width,
        font_size: shape.font_size,
        text_color: ex_str(shape, "text_color").unwrap_or("#000000").to_string(),
        font_family: ex_str(shape, "font_family").unwrap_or("proportional").to_string(),
        bold: ex_bool(shape, "bold"),
        italic: ex_bool(shape, "italic"),
        underline: ex_bool(shape, "underline"),
        strike: ex_bool(shape, "strike"),
    }
}

fn apply_style(shape: &mut Shape, style: &StyleAttrs) {
    shape.fill = style.fill.clone();
    shape.stroke = style.stroke.clone();
    shape.line_width = style.line_width;
    shape.font_size = style.font_size;
    set_ex(shape, "text_color", serde_json::json!(style.text_color));
    set_ex(shape, "font_family", serde_json::json!(style.font_family));
    set_ex(shape, "bold", serde_json::json!(style.bold));
    set_ex(shape, "italic", serde_json::json!(style.italic));
    set_ex(shape, "underline", serde_json::json!(style.underline));
    set_ex(shape, "strike", serde_json::json!(style.strike));
}

pub struct DiagramApp {
    pub doc: DiagramDocument,
    masters: Vec<Master>,
    selection: Vec<String>,
    tool: Tool,
    clipboard: Vec<Shape>,
    format_style: Option<StyleAttrs>,
    format_armed: bool,
    show_conn_points: bool,
    find_open: bool,
    find_text: String,
    replace_text: String,
    find_hits: Vec<String>,
    find_idx: usize,
    select_mode: SelectMode,
    marquee: Option<(egui::Pos2, egui::Pos2, bool)>,
    lasso: Option<(Vec<egui::Pos2>, bool)>,
    middle_pan_last: Option<egui::Pos2>,
    textures: std::collections::HashMap<String, egui::TextureHandle>,
    icons_open: bool,
    link_open: bool,
    link_url: String,
    tip_open: bool,
    tip_text: String,
    symbol_open: bool,
    pending_text_vertical: bool,
    insert_n: u32,
    connect_from: Option<String>,
    placing: Option<Master>,
    search: String,
    pan: egui::Vec2,
    zoom: f32,
    drag_map: Option<(egui::Pos2, Vec<(String, f32, f32)>)>,
    resizing: Option<String>,
    editing: Option<String>,
    ribbon_tab: String,
    show_grid: bool,
    show_rulers: bool,
    show_props: bool,
    default_fill: String,
    default_stroke: String,
    pub status: String,
    ai_open: bool,
    ai_modify: bool,
    ai_text: String,
    ai_key: String,
    ai_busy: bool,
    ai_rx: Option<mpsc::Receiver<Result<(DiagramDocument, Vec<String>), String>>>,
    import_open: bool,
    import_text: String,
    import_fmt: String,
    export_open: bool,
    export_text: String,
    report: Vec<String>,
    report_open: bool,
    pending_connector_style: String,
}

const MASTERS_JSON: &str = include_str!("../../assets/masters.json");

impl DiagramApp {
    pub fn new() -> Self {
        let masters: Vec<Master> = serde_json::from_str(MASTERS_JSON).unwrap_or_default();
        let mut doc = DiagramDocument::new();
        doc.masters = masters.clone();
        DiagramApp {
            doc, masters,
            selection: Vec::new(), tool: Tool::Pointer, connect_from: None, placing: None,
            clipboard: Vec::new(), format_style: None, format_armed: false,
            show_conn_points: false,
            find_open: false, find_text: String::new(), replace_text: String::new(),
            find_hits: Vec::new(), find_idx: 0,
            select_mode: SelectMode::Rect, marquee: None, lasso: None,
            middle_pan_last: None,
            textures: std::collections::HashMap::new(),
            icons_open: false, link_open: false, link_url: String::new(),
            tip_open: false, tip_text: String::new(), symbol_open: false,
            pending_text_vertical: false, insert_n: 0,
            search: String::new(), pan: egui::Vec2::ZERO, zoom: 1.0,
            drag_map: None, resizing: None,
            editing: None, ribbon_tab: "Home".into(),
            show_grid: true, show_rulers: true, show_props: true,
            default_fill: "#dae8fc".into(), default_stroke: "#6c8ebf".into(),
            status: "Ready.".into(),
            ai_open: false, ai_modify: false, ai_text: String::new(),
            ai_key: std::env::var("GEMINI_API_KEY").unwrap_or_default(),
            ai_busy: false, ai_rx: None,
            import_open: false, import_text: String::new(), import_fmt: "auto".into(),
            export_open: false, export_text: String::new(),
            report: Vec::new(), report_open: false,
            pending_connector_style: "right_angle".into(),
        }
    }

    fn categories(&self) -> Vec<String> {
        let mut cats: Vec<String> = Vec::new();
        for m in &self.masters {
            if !cats.contains(&m.category) { cats.push(m.category.clone()); }
        }
        cats
    }

    // ------------------------------------------------------------ file ops
    pub fn new_document(&mut self) {
        self.doc = DiagramDocument::new();
        self.doc.masters = self.masters.clone();
        self.selection.clear();
        self.status = "New diagram.".into();
    }

    pub fn save_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name("diagram.vdiag.json")
            .add_filter("vMAP Diagram", &["json"])
            .save_file()
        {
            match serde_json::to_string_pretty(&self.doc) {
                Ok(text) => match std::fs::write(&path, text) {
                    Ok(()) => self.status = format!("Saved {}", path.display()),
                    Err(e) => self.status = format!("Save failed: {e}"),
                },
                Err(e) => self.status = format!("Save failed: {e}"),
            }
        }
    }

    pub fn open_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("vMAP Diagram", &["json"])
            .pick_file()
        {
            match std::fs::read_to_string(&path) {
                Ok(text) => match serde_json::from_str::<DiagramDocument>(&text) {
                    Ok(mut doc) => {
                        for m in &self.masters {
                            if !doc.masters.iter().any(|x| x.id == m.id) {
                                doc.masters.push(m.clone());
                            }
                        }
                        self.doc = doc;
                        self.selection.clear();
                        self.status = format!("Opened {}", path.display());
                    }
                    Err(e) => self.status = format!("Open failed: {e}"),
                },
                Err(e) => self.status = format!("Open failed: {e}"),
            }
        }
    }

    pub fn export_svg_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name("page.svg")
            .add_filter("SVG", &["svg"])
            .save_file()
        {
            let text = export_svg(&self.doc);
            match std::fs::write(&path, text) {
                Ok(()) => self.status = format!("Exported {}", path.display()),
                Err(e) => self.status = format!("Export failed: {e}"),
            }
        }
    }

    // ------------------------------------------------------------ main ui
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        self.poll_ai();
        egui::TopBottomPanel::top("ribbon").show_inside(ui, |ui| self.ribbon(ui));
        egui::TopBottomPanel::bottom("pagebar").show_inside(ui, |ui| self.page_bar(ui));
        egui::SidePanel::left("shapes_pane").resizable(true).default_width(215.0)
            .show_inside(ui, |ui| self.shapes_pane(ui));
        if self.show_props && !self.selection.is_empty() {
            egui::SidePanel::right("props_pane").resizable(true).default_width(230.0)
                .show_inside(ui, |ui| self.props_pane(ui));
        }
        egui::CentralPanel::default().show_inside(ui, |ui| self.canvas(ui));
        self.dialogs(ui.ctx());
    }

    fn ribbon(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for tab in ["File", "Home", "Insert", "Design", "View"] {
                if ui.selectable_label(self.ribbon_tab == tab, tab).clicked() {
                    self.ribbon_tab = tab.to_string();
                }
            }
            ui.separator();
            ui.label(egui::RichText::new(&self.doc.title).strong());
        });
        ui.separator();
        egui::ScrollArea::horizontal().id_salt("ribbon_scroll").max_height(104.0)
            .show(ui, |ui| {
        ui.set_min_width(1980.0);
        ui.horizontal(|ui| {
            match self.ribbon_tab.as_str() {
                "File" => {
                    if ui.button("🗎\nNew").clicked() { self.new_document(); }
                    if ui.button("🗁\nOpen").clicked() { self.open_dialog(); }
                    if ui.button("🖫\nSave").clicked() { self.save_dialog(); }
                    if ui.button("🖼\nExport SVG").clicked() { self.export_svg_dialog(); }
                }
                "Insert" => {
                    ribbon_group(ui, "Pages", |ui| {
                        ui.menu_button("🗎\nNew Page ▾", |ui| {
                            if ui.button("New Page").clicked() {
                                self.new_page();
                                ui.close_menu();
                            }
                            if ui.button("Duplicate Page").clicked() {
                                self.duplicate_page();
                                ui.close_menu();
                            }
                        });
                    });
                    ribbon_group(ui, "Illustrations", |ui| {
                        if ui.button("🖼\nPictures").clicked() { self.insert_picture_dialog(); }
                        if ui.button("▦\nIcons").clicked() { self.icons_open = true; }
                        if ui.button("▥\nChart").clicked() { self.insert_chart(); }
                        if ui.button("⌖\nCAD Drawing").clicked() { self.insert_cad_dialog(); }
                    });
                    ribbon_group(ui, "Diagram Parts", |ui| {
                        ui.menu_button("▣\nContainer ▾", |ui| {
                            if ui.button("Container").clicked() {
                                self.insert_container(false);
                                ui.close_menu();
                            }
                            if ui.button("Container with Heading").clicked() {
                                self.insert_container(true);
                                ui.close_menu();
                            }
                        });
                        ui.menu_button("❑\nCallout ▾", |ui| {
                            for (label, kind) in [("Rectangular Callout", "rect"),
                                                  ("Rounded Callout", "round"),
                                                  ("Oval Callout", "oval")] {
                                if ui.button(label).clicked() {
                                    self.insert_callout(kind);
                                    ui.close_menu();
                                }
                            }
                        });
                        if ui.button("↗\nConnector").clicked() {
                            self.tool = Tool::Connector;
                            self.status = "Connector: click the first shape, then the target.".into();
                        }
                    });
                    ribbon_group(ui, "Links", |ui| {
                        let has_sel = !self.selection.is_empty();
                        if ui.add_enabled(has_sel, egui::Button::new("☍\nLink…")).clicked() {
                            self.link_url = self.selection.first()
                                .and_then(|id| self.doc.page().shapes.iter().find(|s| &s.id == id))
                                .and_then(|sh| ex_str(sh, "hyperlink").map(|v| v.to_string()))
                                .unwrap_or_default();
                            self.link_open = true;
                        }
                    });
                    ribbon_group(ui, "Text", |ui| {
                        ui.menu_button("A\nText Box ▾", |ui| {
                            if ui.button("Text Box").clicked() {
                                self.tool = Tool::Text;
                                self.pending_text_vertical = false;
                                ui.close_menu();
                            }
                            if ui.button("Vertical Text Box").clicked() {
                                self.tool = Tool::Text;
                                self.pending_text_vertical = true;
                                ui.close_menu();
                            }
                        });
                        let has_sel = !self.selection.is_empty();
                        if ui.add_enabled(has_sel, egui::Button::new("?\nScreenTip…")).clicked() {
                            self.tip_text = self.selection.first()
                                .and_then(|id| self.doc.page().shapes.iter().find(|s| &s.id == id))
                                .and_then(|sh| ex_str(sh, "screentip").map(|v| v.to_string()))
                                .unwrap_or_default();
                            self.tip_open = true;
                        }
                        if ui.button("❐\nObject").clicked() { self.insert_object_dialog(); }
                        ui.menu_button("☰\nField ▾", |ui| {
                            for (label, kind) in [("Page Number", "page_number"),
                                                  ("Page Name", "page_name"),
                                                  ("Date", "date"),
                                                  ("Time", "time"),
                                                  ("Document Title", "doc_title")] {
                                if ui.button(label).clicked() {
                                    self.insert_field(kind);
                                    ui.close_menu();
                                }
                            }
                        });
                        if ui.button("Ω\nSymbol…").clicked() { self.symbol_open = true; }
                    });
                    ribbon_group(ui, "AI + Data", |ui| {
                        if ui.button("✦\nAI Diagram…").clicked() {
                            self.ai_modify = false;
                            self.ai_open = true;
                        }
                        if ui.button("✦\nAI Modify…").clicked() {
                            self.ai_modify = true;
                            self.ai_open = true;
                        }
                        if ui.button("⇥\nImport Text…").clicked() { self.import_open = true; }
                        if ui.button("⇤\nExport Mermaid…").clicked() {
                            self.export_text = textio::export_mermaid(&self.doc);
                            self.export_open = true;
                        }
                    });
                }
                "Design" => {
                    ui.vertical(|ui| {
                        ui.label("Page size");
                        ui.horizontal(|ui| {
                            for (name, w, h) in [("A4", 1122.0, 794.0), ("Letter", 1056.0, 816.0),
                                                 ("A3", 1587.0, 1122.0), ("Square", 900.0, 900.0)] {
                                if ui.button(name).clicked() {
                                    self.doc.page_mut().width = w;
                                    self.doc.page_mut().height = h;
                                }
                            }
                        });
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        ui.label("Theme (new shapes)");
                        ui.horizontal(|ui| {
                            for (name, f, s) in [("Blue", "#dae8fc", "#6c8ebf"),
                                                 ("Green", "#d5e8d4", "#82b366"),
                                                 ("Orange", "#ffe6cc", "#d79b00"),
                                                 ("Grey", "#f5f5f5", "#666666")] {
                                if ui.button(name).clicked() {
                                    self.default_fill = f.into();
                                    self.default_stroke = s.into();
                                }
                            }
                        });
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        ui.label("Layers");
                        let layers = self.doc.page().layers.clone();
                        for mut layer in layers {
                            let mut visible = layer.visible;
                            if ui.checkbox(&mut visible, &layer.name).changed() {
                                layer.visible = visible;
                                if let Some(l) = self.doc.page_mut().layers.iter_mut()
                                    .find(|l| l.name == layer.name) {
                                    l.visible = visible;
                                }
                            }
                        }
                        if ui.button("+ Layer").clicked() {
                            let n = self.doc.page().layers.len() + 1;
                            self.doc.page_mut().layers.push(model::Layer {
                                name: format!("Layer {n}"), visible: true, locked: false });
                        }
                    });
                }
                "View" => {
                    ui.checkbox(&mut self.show_grid, "Grid");
                    ui.checkbox(&mut self.show_rulers, "Rulers");
                    ui.checkbox(&mut self.show_props, "Properties pane");
                    ui.separator();
                    if ui.button("Fit Page").clicked() { self.zoom = 0.0; } // 0 = fit sentinel
                    if ui.button("100%").clicked() { self.zoom = 1.0; self.pan = egui::Vec2::ZERO; }
                    ui.add(egui::Slider::new(&mut self.zoom, 0.25..=2.5).text("Zoom"));
                }
                _ => { self.home_ribbon(ui); }
            }
        });
            });
    }

    fn page_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let pages: Vec<String> = self.doc.pages.iter().map(|p| p.name.clone()).collect();
            for (i, name) in pages.iter().enumerate() {
                if ui.selectable_label(self.doc.current == i, name).clicked() {
                    self.doc.current = i;
                    self.selection.clear();
                }
            }
            if ui.button("+").clicked() {
                let n = self.doc.pages.len() + 1;
                self.doc.pages.push(model::Page::new(&format!("Page {n}")));
                self.doc.current = self.doc.pages.len() - 1;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(format!("{:.0}%", self.zoom * 100.0));
                ui.add(egui::Slider::new(&mut self.zoom, 0.25..=2.5).show_value(false));
                ui.separator();
                ui.label(&self.status);
            });
        });
    }

    fn shapes_pane(&mut self, ui: &mut egui::Ui) {
        ui.heading("Shapes");
        ui.text_edit_singleline(&mut self.search)
            .on_hover_text("Search shapes…");
        if let Some(master) = &self.placing {
            ui.colored_label(egui::Color32::from_rgb(0xB0, 0x60, 0x00),
                             format!("Placing: {} — click the canvas", master.name));
        } else {
            ui.label(egui::RichText::new(
                "Drag a shape onto the canvas, or click it, then click the canvas.")
                .small().weak());
        }
        ui.separator();
        egui::ScrollArea::vertical().show(ui, |ui| {
            for category in self.categories() {
                let items: Vec<Master> = self.masters.iter()
                    .filter(|m| m.category == category
                            && (self.search.is_empty()
                                || m.name.to_lowercase().contains(&self.search.to_lowercase())))
                    .cloned().collect();
                if items.is_empty() { continue; }
                egui::CollapsingHeader::new(&category)
                    .default_open(category == "Basic Shapes" || !self.search.is_empty())
                    .show(ui, |ui| {
                        for pair in items.chunks(2) {
                            ui.horizontal(|ui| {
                                for master in pair {
                                    if self.shape_button(ui, master) {
                                        self.placing = Some(master.clone());
                                    }
                                }
                            });
                        }
                    });
            }
        });
    }

    fn shape_button(&self, ui: &mut egui::Ui, master: &Master) -> bool {
        // Each stencil is a drag source: drag it onto the canvas to drop
        // the shape there, or click it and then click the canvas.
        let response = ui.dnd_drag_source(
            egui::Id::new(("master_drag", &master.id)),
            master.clone(),
            |ui| {
                let (rect, _) = ui.allocate_exact_size(
                    egui::vec2(88.0, 62.0), egui::Sense::hover());
                let painter = ui.painter();
                if ui.rect_contains_pointer(rect) {
                    painter.rect_filled(rect, 4.0, egui::Color32::from_rgb(0xDD, 0xE8, 0xF5));
                }
                let icon_rect = egui::Rect::from_center_size(
                    egui::pos2(rect.center().x, rect.min.y + 20.0), egui::vec2(46.0, 30.0));
                draw_master_icon(painter, master, icon_rect);
                painter.text(egui::pos2(rect.center().x, rect.max.y - 8.0),
                             egui::Align2::CENTER_CENTER, &master.name,
                             egui::FontId::proportional(9.5), ui.visuals().text_color());
            },
        );
        // dnd_drag_source only senses drags, so detect a click manually
        // from the pointer state: a qualified click released inside
        // this cell (egui clears press_origin on release, so use
        // button_clicked + the release position).
        let rect = response.response.rect;
        let manual_click = ui.input(|i| {
            let p = &i.pointer;
            p.button_clicked(egui::PointerButton::Primary)
                && p.latest_pos().map_or(false, |lp| rect.contains(lp))
        });
        response.response.clicked() || manual_click
    }

    fn props_pane(&mut self, ui: &mut egui::Ui) {
        let Some(sel) = self.selection.first().cloned() else { return };
        ui.heading("Properties");
        let page = self.doc.page_mut();
        let Some(shape) = page.shapes.iter_mut().find(|s| s.id == sel) else { return };
        ui.label("Name");
        ui.text_edit_singleline(&mut shape.name);
        ui.label("Text");
        ui.text_edit_multiline(&mut shape.text);
        if shape.extras.get("chart").is_some() {
            ui.label("Chart values (comma-separated, 0-100)");
            let mut vals = ex_str(shape, "chart_values").unwrap_or("").to_string();
            if ui.text_edit_singleline(&mut vals).changed() {
                let nums = parse_chart_values(&vals);
                set_ex(shape, "chart_values", serde_json::json!(vals));
                set_ex(shape, "svg", serde_json::json!(chart_svg(&nums)));
            }
        }
        let link = ex_str(shape, "hyperlink").map(|v| v.to_string());
        if let Some(url) = link {
            if !url.is_empty() {
                ui.hyperlink_to("Open hyperlink (or Ctrl+double-click the shape)", &url);
            }
        }
        ui.horizontal(|ui| {
            ui.label("Fill");
            let mut c = color(&shape.fill);
            if ui.color_edit_button_srgba(&mut c).changed() {
                shape.fill = hex(c);
            }
            ui.label("Line");
            let mut c = color(&shape.stroke);
            if ui.color_edit_button_srgba(&mut c).changed() {
                shape.stroke = hex(c);
            }
        });
        ui.add(egui::Slider::new(&mut shape.line_width, 0.5..=6.0).text("Line width"));
        ui.add(egui::Slider::new(&mut shape.font_size, 7.0..=32.0).text("Font size"));
        ui.horizontal(|ui| {
            ui.label("X");
            ui.add(egui::DragValue::new(&mut shape.x).speed(1.0));
            ui.label("Y");
            ui.add(egui::DragValue::new(&mut shape.y).speed(1.0));
        });
        ui.horizontal(|ui| {
            ui.label("W");
            ui.add(egui::DragValue::new(&mut shape.width).speed(1.0).range(10.0..=2000.0));
            ui.label("H");
            ui.add(egui::DragValue::new(&mut shape.height).speed(1.0).range(8.0..=2000.0));
        });
        ui.horizontal(|ui| {
            if ui.button("Flip ↔").clicked() { shape.flip_h = !shape.flip_h; }
            if ui.button("Flip ↕").clicked() { shape.flip_v = !shape.flip_v; }
            if ui.button("Rotate 90°").clicked() {
                shape.rotation = (shape.rotation + 90.0) % 360.0;
            }
        });
        if !shape.properties.is_empty() {
            ui.separator();
            ui.label("Shape data");
            let mut rows: Vec<(String, String)> = shape.properties.iter()
                .map(|(k, v)| (k.clone(), v.clone())).collect();
            rows.sort();
            for (k, v) in rows {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(&k).strong());
                    ui.label(&v);
                });
            }
        }
        if shape.data_link.is_object() {
            ui.separator();
            ui.label(format!("Data link: {}", shape.data_link));
        }
    }
}

// ================================================================ canvas
impl DiagramApp {
    fn canvas(&mut self, ui: &mut egui::Ui) {
        let (response, painter) = ui.allocate_painter(ui.available_size(), egui::Sense::click_and_drag());
        let area = response.rect;
        painter.rect_filled(area, 0.0, egui::Color32::from_rgb(0x9E, 0x9E, 0x9E));
        let ruler = if self.show_rulers { 18.0 } else { 0.0 };
        if self.zoom <= 0.0 {
            // Fit sentinel set from the ribbon.
            let pw = self.doc.page().width;
            let ph = self.doc.page().height;
            self.zoom = ((area.width() - ruler - 40.0) / pw)
                .min((area.height() - ruler - 40.0) / ph).clamp(0.1, 2.0);
            self.pan = egui::Vec2::ZERO;
        }
        let origin = egui::pos2(area.min.x + ruler + 16.0, area.min.y + ruler + 16.0) + self.pan;
        let page = self.doc.page().clone();
        let page_rect = egui::Rect::from_min_size(origin, egui::vec2(page.width, page.height) * self.zoom);
        // page shadow + body
        painter.rect_filled(page_rect.translate(egui::vec2(4.0, 4.0)), 0.0,
                            egui::Color32::from_black_alpha(70));
        painter.rect_filled(page_rect, 0.0, egui::Color32::WHITE);
        if self.show_grid {
            let step = 20.0 * self.zoom;
            let mut x = page_rect.min.x;
            while x < page_rect.max.x {
                painter.line_segment([egui::pos2(x, page_rect.min.y), egui::pos2(x, page_rect.max.y)],
                    egui::Stroke::new(0.5, egui::Color32::from_rgb(0xE8, 0xEC, 0xF2)));
                x += step;
            }
            let mut y = page_rect.min.y;
            while y < page_rect.max.y {
                painter.line_segment([egui::pos2(page_rect.min.x, y), egui::pos2(page_rect.max.x, y)],
                    egui::Stroke::new(0.5, egui::Color32::from_rgb(0xE8, 0xEC, 0xF2)));
                y += step;
            }
        }
        if self.show_rulers {
            draw_rulers(&painter, area, origin, self.zoom);
        }
        let to_screen = |p: egui::Pos2| origin + (p.to_vec2() * self.zoom);
        let hidden: Vec<String> = page.layers.iter().filter(|l| !l.visible).map(|l| l.name.clone()).collect();
        // Connectors first (under shapes)
        for conn in &page.connectors {
            draw_connector(&painter, &page, conn, to_screen);
        }
        // Shapes
        for shape in &page.shapes {
            if hidden.contains(&shape.layer) { continue; }
            let rect = shape_screen_rect(shape, origin, self.zoom);
            if shape.kind == "image" {
                self.ensure_texture(ui.ctx(), shape);
                match self.textures.get(&shape.id) {
                    Some(tex) => {
                        painter.image(tex.id(), rect,
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            egui::Color32::WHITE);
                    }
                    None => {
                        painter.rect_filled(rect, 0.0, egui::Color32::from_rgb(0xEE, 0xEE, 0xEE));
                        painter.text(rect.center(), egui::Align2::CENTER_CENTER, "Image",
                                     egui::FontId::proportional(11.0), egui::Color32::DARK_GRAY);
                    }
                }
                painter.rect_stroke(rect, 0.0,
                    egui::Stroke::new(1.0, egui::Color32::from_rgb(0x99, 0x99, 0x99)));
            } else if ex_str(shape, "field").is_some() {
                let mut s = shape.clone();
                s.text = self.field_value(ex_str(shape, "field").unwrap_or(""));
                draw_shape(&painter, &s, rect, &self.masters);
            } else {
                draw_shape(&painter, shape, rect, &self.masters);
            }
            if self.selection.contains(&shape.id) {
                painter.rect_stroke(rect.expand(2.0), 0.0,
                    egui::Stroke::new(1.5, egui::Color32::from_rgb(0x1F, 0x6F, 0xD2)));
                let handle = egui::Rect::from_center_size(rect.max, egui::vec2(9.0, 9.0));
                painter.rect_filled(handle, 1.0, egui::Color32::WHITE);
                painter.rect_stroke(handle, 1.0,
                    egui::Stroke::new(1.0, egui::Color32::from_rgb(0x1F, 0x6F, 0xD2)));
            }
        }
        if self.show_conn_points {
            let ink = egui::Color32::from_rgb(0xC0, 0x00, 0x00);
            for shape in &page.shapes {
                if hidden.contains(&shape.layer) { continue; }
                let rect = shape_screen_rect(shape, origin, self.zoom);
                for c in [rect.center_top(), rect.right_center(), rect.center_bottom(),
                          rect.left_center(), rect.center()] {
                    painter.line_segment([c + egui::vec2(-4.0, -4.0), c + egui::vec2(4.0, 4.0)],
                                         egui::Stroke::new(1.2, ink));
                    painter.line_segment([c + egui::vec2(-4.0, 4.0), c + egui::vec2(4.0, -4.0)],
                                         egui::Stroke::new(1.2, ink));
                }
            }
        }
        if let Some((start, current, _)) = self.marquee {
            let r = egui::Rect::from_two_pos(
                egui::pos2(origin.x + start.x * self.zoom, origin.y + start.y * self.zoom),
                egui::pos2(origin.x + current.x * self.zoom, origin.y + current.y * self.zoom));
            painter.rect_filled(r, 0.0,
                egui::Color32::from_rgba_unmultiplied(0x6C, 0x8E, 0xBF, 45));
            painter.rect_stroke(r, 0.0,
                egui::Stroke::new(1.0, egui::Color32::from_rgb(0x6C, 0x8E, 0xBF)));
        }
        if let Some((pts, _)) = &self.lasso {
            if pts.len() > 1 {
                let accent = egui::Color32::from_rgb(0x6C, 0x8E, 0xBF);
                let screen: Vec<egui::Pos2> = pts.iter()
                    .map(|p| egui::pos2(origin.x + p.x * self.zoom,
                                        origin.y + p.y * self.zoom))
                    .collect();
                painter.add(egui::Shape::line(screen.clone(), egui::Stroke::new(1.2, accent)));
                painter.line_segment([screen[screen.len() - 1], screen[0]],
                                      egui::Stroke::new(1.2, accent));
            }
        }
        if response.hovered() && self.drag_map.is_none() && self.marquee.is_none()
            && self.lasso.is_none() && self.editing.is_none() {
            if let Some(pos) = ui.ctx().input(|i| i.pointer.hover_pos()) {
                let doc_pos = egui::pos2((pos.x - origin.x) / self.zoom,
                                         (pos.y - origin.y) / self.zoom);
                if let Some(id) = self.hit_test(doc_pos) {
                    let tip = page.shapes.iter().find(|s| s.id == id)
                        .and_then(|s| ex_str(s, "screentip")).map(|v| v.to_string());
                    if let Some(tip) = tip {
                        if !tip.is_empty() {
                            egui::show_tooltip_at_pointer(ui.ctx(),
                                egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("screentip_layer")),
                                egui::Id::new("screentip"), |ui| { ui.label(&tip); });
                        }
                    }
                }
            }
        }
        // Text editing overlay
        if let Some(edit_id) = self.editing.clone() {
            if let Some(shape) = self.doc.page().shapes.iter().find(|s| s.id == edit_id).cloned() {
                let rect = shape_screen_rect(&shape, origin, self.zoom);
                let mut text = shape.text.clone();
                let resp = ui.put(rect, egui::TextEdit::multiline(&mut text)
                    .horizontal_align(egui::Align::Center)
                    .vertical_align(egui::Align::Center));
                resp.request_focus();
                if resp.changed() {
                    if let Some(s) = self.doc.page_mut().shapes.iter_mut().find(|s| s.id == edit_id) {
                        s.text = text;
                    }
                }
                if resp.lost_focus() { self.editing = None; }
            }
        }
        // Pointer handling
        let pointer = response.interact_pointer_pos();
        let to_doc = { let z = self.zoom; move |p: egui::Pos2| egui::pos2((p.x - origin.x) / z, (p.y - origin.y) / z) };
        // Drag-and-drop from the Shapes pane: ghost preview while a
        // stencil hovers over the canvas, place it where it is dropped.
        if let Some(payload) = egui::DragAndDrop::payload::<Master>(ui.ctx()) {
            if let Some(pos) = pointer {
                let ghost = egui::Rect::from_center_size(
                    pos, egui::vec2(payload.width, payload.height) * self.zoom);
                painter.rect_filled(ghost, 4.0,
                    egui::Color32::from_rgba_unmultiplied(0x6C, 0x8E, 0xBF, 70));
                painter.rect_stroke(ghost, 4.0,
                    egui::Stroke::new(1.0, egui::Color32::from_rgb(0x6C, 0x8E, 0xBF)));
            }
        }
        if let Some(master) = response.dnd_release_payload::<Master>() {
            if let Some(pos) = pointer
                .or_else(|| ui.ctx().input(|i| i.pointer.interact_pos())) {
                let doc_pos = to_doc(pos);
                self.place_master(&master, doc_pos);
            }
        }
        if response.double_clicked() {
            if let Some(pos) = pointer {
                let doc_pos = to_doc(pos);
                if let Some(id) = self.hit_test(doc_pos) {
                    self.selection = vec![id.clone()];
                    let shape = self.doc.page().shapes.iter().find(|s| s.id == id).cloned();
                    let mut handled = false;
                    if let Some(shape) = shape {
                        if let Some(path) = ex_str(&shape, "object_path").map(|v| v.to_string()) {
                            open_file_default(&path);
                            self.status = "Opened the embedded object file.".into();
                            handled = true;
                        } else if ui.ctx().input(|i| i.modifiers.ctrl || i.modifiers.command) {
                            if let Some(url) = ex_str(&shape, "hyperlink").map(|v| v.to_string()) {
                                if !url.is_empty() {
                                    ui.ctx().open_url(egui::OpenUrl::new_tab(&url));
                                    self.status = format!("Opened link {url}");
                                    handled = true;
                                }
                            }
                        }
                    }
                    if !handled {
                        self.editing = Some(id);
                    }
                }
            }
        } else if response.drag_started() {
            if let Some(pos) = pointer {
                let doc_pos = to_doc(pos);
                if self.selection.len() == 1 {
                    let sel = self.selection[0].clone();
                    if let Some(shape) = self.doc.page().shapes.iter().find(|s| s.id == sel) {
                        let handle = egui::Rect::from_center_size(
                            shape_screen_rect(shape, origin, self.zoom).max, egui::vec2(12.0, 12.0));
                        if handle.contains(pos) {
                            self.resizing = Some(sel);
                            return;
                        }
                    }
                }
                let mods = ui.ctx().input(|i| i.modifiers);
                if mods.ctrl || mods.command {
                    // Ctrl+click toggles selection on release; never drags.
                    return;
                }
                if let Some(id) = self.hit_test(doc_pos) {
                    let shift = mods.shift;
                    if !self.selection.contains(&id) && !shift {
                        self.selection = vec![id.clone()];
                    }
                    // Drag set: the selection plus any grouped shapes.
                    let page = self.doc.page();
                    let group_ids: Vec<String> = page.shapes.iter()
                        .filter(|s| {
                            let g = &s.group_id;
                            !g.is_empty() && page.shapes.iter().any(|t|
                                t.id == id && &t.group_id == g)
                        })
                        .map(|s| s.id.clone()).collect();
                    let mut ids = self.selection.clone();
                    for g in group_ids {
                        if !ids.contains(&g) { ids.push(g); }
                    }
                    let starts: Vec<(String, f32, f32)> = page.shapes.iter()
                        .filter(|s| ids.contains(&s.id))
                        .map(|s| (s.id.clone(), s.x, s.y)).collect();
                    self.drag_map = Some((doc_pos, starts));
                } else if self.tool == Tool::Pointer && self.placing.is_none()
                    && !self.format_armed && self.editing.is_none() {
                    // Drag on empty canvas: marquee or lasso selection.
                    let additive = mods.shift;
                    match self.select_mode {
                        SelectMode::Rect => {
                            self.marquee = Some((doc_pos, doc_pos, additive));
                        }
                        SelectMode::Lasso => {
                            self.lasso = Some((vec![doc_pos], additive));
                        }
                    }
                }
            }
        }
        if response.dragged() {
            let delta = response.drag_delta();
            if let Some(id) = self.resizing.clone() {
                if let Some(s) = self.doc.page_mut().shapes.iter_mut().find(|s| s.id == id) {
                    s.width = (s.width + delta.x / self.zoom).max(12.0);
                    s.height = (s.height + delta.y / self.zoom).max(9.0);
                }
            } else if let Some((start_pos, starts)) = self.drag_map.clone() {
                if let Some(pos) = pointer {
                    let doc_pos = to_doc(pos);
                    let delta = doc_pos - start_pos;
                    for (id, x, y) in &starts {
                        if let Some(s) = self.doc.page_mut().shapes.iter_mut().find(|s| &s.id == id) {
                            s.x = x + delta.x;
                            s.y = y + delta.y;
                        }
                    }
                }
            } else if let Some((start, _, additive)) = self.marquee {
                if let Some(pos) = pointer {
                    self.marquee = Some((start, to_doc(pos), additive));
                }
            } else if let Some((pts, _)) = &mut self.lasso {
                if let Some(pos) = pointer {
                    let doc_pos = to_doc(pos);
                    let far = pts.last()
                        .map(|l| l.distance(doc_pos) > 3.0).unwrap_or(true);
                    if far {
                        pts.push(doc_pos);
                    }
                }
            }
        }
        // Middle-mouse drag pans the page (left-drag selects now).
        {
            let (down, latest) = ui.ctx().input(|i| {
                (i.pointer.button_down(egui::PointerButton::Middle),
                 i.pointer.latest_pos())
            });
            if down {
                if let (Some(last), Some(now)) = (self.middle_pan_last, latest) {
                    self.pan += now - last;
                }
                self.middle_pan_last = latest;
            } else {
                self.middle_pan_last = None;
            }
        }
        if response.drag_stopped() {
            self.drag_map = None;
            self.resizing = None;
            if let Some((start, current, additive)) = self.marquee.take() {
                let r = egui::Rect::from_two_pos(start, current);
                if r.width() > 2.0 || r.height() > 2.0 {
                    let mut ids = self.shapes_in_rect(r, current.x >= start.x);
                    if additive {
                        for id in self.selection.clone() {
                            if !ids.contains(&id) { ids.push(id); }
                        }
                    }
                    self.selection = ids;
                    self.status = format!("{} shape(s) selected.", self.selection.len());
                }
            }
            if let Some((pts, additive)) = self.lasso.take() {
                if pts.len() > 2 {
                    let mut ids = self.shapes_in_polygon(&pts);
                    if additive {
                        for id in self.selection.clone() {
                            if !ids.contains(&id) { ids.push(id); }
                        }
                    }
                    self.selection = ids;
                    self.status = format!("{} shape(s) selected.", self.selection.len());
                }
            }
        }
        if response.clicked() {
            if let Some(pos) = pointer {
                let doc_pos = to_doc(pos);
                if let Some(master) = self.placing.clone() {
                    self.place_master(&master, doc_pos);
                    self.placing = None;
                } else if self.format_armed {
                    if let Some(id) = self.hit_test(doc_pos) {
                        if let Some(style) = self.format_style.clone() {
                            if let Some(s) = self.doc.page_mut().shapes.iter_mut().find(|s| s.id == id) {
                                apply_style(s, &style);
                            }
                            self.status = "Format applied.".into();
                        }
                    }
                    self.format_armed = false;
                } else if self.tool == Tool::Text {
                    let mut shape = Shape::new(next_id("shape"), "text",
                                               doc_pos.x - 70.0, doc_pos.y - 18.0, 140.0, 36.0);
                    shape.text = "Text".into();
                    shape.fill = "none".into();
                    shape.stroke = "none".into();
                    if self.pending_text_vertical {
                        set_ex(&mut shape, "vertical", serde_json::json!(true));
                        self.pending_text_vertical = false;
                    }
                    let id = shape.id.clone();
                    self.doc.page_mut().shapes.push(shape);
                    self.selection = vec![id.clone()];
                    self.editing = Some(id);
                    self.tool = Tool::Pointer;
                } else if self.tool == Tool::Connector {
                    if let Some(id) = self.hit_test(doc_pos) {
                        match &self.connect_from {
                            None => {
                                self.connect_from = Some(id);
                                self.status = "Connector: click the target shape.".into();
                            }
                            Some(from) => {
                                let from = from.clone();
                                if from != id {
                                    let mut conn = Connector::new(next_id("conn"), &from, &id);
                                    conn.style = self.pending_connector_style.clone();
                                    self.doc.page_mut().connectors.push(conn);
                                }
                                self.connect_from = None;
                                self.status = "Connector added.".into();
                            }
                        }
                    }
                } else {
                    let mods = ui.ctx().input(|i| i.modifiers);
                    let shift = mods.shift || mods.ctrl || mods.command;
                    match self.hit_test(doc_pos) {
                        Some(id) => {
                            if shift {
                                if self.selection.contains(&id) {
                                    self.selection.retain(|x| x != &id);
                                } else {
                                    self.selection.push(id);
                                }
                            } else {
                                self.selection = vec![id];
                            }
                        }
                        None => {
                            if !shift { self.selection.clear(); }
                        }
                    }
                }
            }
        }
        // Wheel zoom
        let zoom_delta = ui.ctx().input(|i| i.zoom_delta());
        if zoom_delta != 1.0 && response.hovered() {
            self.zoom = (self.zoom * zoom_delta).clamp(0.25, 2.5);
        }
        if ui.ctx().input(|i| i.key_pressed(egui::Key::Delete)) && self.editing.is_none() {
            self.delete_selected();
        }
        if self.editing.is_none() {
            let (copy, cut, paste, all) = ui.ctx().input(|i| {
                (i.modifiers.command && i.key_pressed(egui::Key::C),
                 i.modifiers.command && i.key_pressed(egui::Key::X),
                 i.modifiers.command && i.key_pressed(egui::Key::V),
                 i.modifiers.command && i.key_pressed(egui::Key::A))
            });
            if copy { self.copy_selection(false); }
            if cut { self.copy_selection(true); }
            if paste { self.paste_clipboard(); }
            if all {
                self.selection = self.doc.page().shapes.iter().map(|s| s.id.clone()).collect();
            }
        }
        if ui.ctx().input(|i| i.key_pressed(egui::Key::Escape)) {
            self.placing = None;
            self.connect_from = None;
            self.editing = None;
            self.marquee = None;
            self.lasso = None;
        }
    }

    fn hit_test(&self, doc_pos: egui::Pos2) -> Option<String> {
        let page = self.doc.page();
        let hidden: Vec<String> = page.layers.iter().filter(|l| !l.visible).map(|l| l.name.clone()).collect();
        page.shapes.iter().rev()
            .find(|s| !hidden.contains(&s.layer) && s.rect().contains(doc_pos))
            .map(|s| s.id.clone())
    }

    fn place_master(&mut self, master: &Master, at: egui::Pos2) {
        let mut shape = Shape::new(next_id("shape"), &master.kind,
                                   at.x - master.width / 2.0, at.y - master.height / 2.0,
                                   master.width, master.height);
        shape.name = master.name.clone();
        shape.text = master.name.clone();
        shape.fill = master.fill.clone();
        shape.stroke = master.stroke.clone();
        shape.master_id = master.id.clone();
        if !master.svg.is_empty() {
            shape.kind = "svg".into();
            shape.extras = serde_json::json!({ "svg": master.svg });
        }
        self.doc.page_mut().shapes.push(shape.clone());
        self.selection = vec![shape.id.clone()];
        self.status = format!("Placed {}.", master.name);
    }

    fn delete_selected(&mut self) {
        if self.selection.is_empty() { return; }
        let doomed = self.selection.clone();
        let page = self.doc.page_mut();
        page.shapes.retain(|s| !doomed.contains(&s.id));
        page.connectors.retain(|c| !doomed.contains(&c.source_id) && !doomed.contains(&c.target_id));
        self.selection.clear();
        self.status = "Deleted.".into();
    }

    fn copy_selection(&mut self, cut: bool) {
        let ids = self.selection.clone();
        self.clipboard = self.doc.page().shapes.iter()
            .filter(|s| ids.contains(&s.id)).cloned().collect();
        self.status = format!("{} {} shape(s).", if cut { "Cut" } else { "Copied" },
                              self.clipboard.len());
        if cut { self.delete_selected(); }
    }

    fn paste_clipboard(&mut self) {
        if self.clipboard.is_empty() { return; }
        let mut new_ids = Vec::new();
        let mut id_map: std::collections::HashMap<String, String> = std::collections::HashMap::new();
        for shape in self.clipboard.clone() {
            let orig_id = shape.id.clone();
            let mut copy = shape;
            copy.id = next_id("shape");
            copy.x += 24.0;
            copy.y += 24.0;
            id_map.insert(orig_id, copy.id.clone());
            new_ids.push(copy.id.clone());
            self.doc.page_mut().shapes.push(copy);
        }
        self.selection = new_ids;
        self.status = "Pasted.".into();
    }

    fn duplicate_selected(&mut self) {
        self.copy_selection(false);
        self.paste_clipboard();
    }

    fn reorder_selected(&mut self, to_front: bool) {
        self.reorder_step(to_front, false);
    }

    fn reorder_step(&mut self, to_front: bool, single_step: bool) {
        if self.selection.is_empty() { return; }
        let ids = self.selection.clone();
        let page = self.doc.page_mut();
        if single_step {
            let indices: Vec<usize> = page.shapes.iter().enumerate()
                .filter(|(_, s)| ids.contains(&s.id)).map(|(i, _)| i).collect();
            if to_front {
                for &i in indices.iter().rev() {
                    if i + 1 < page.shapes.len() && !ids.contains(&page.shapes[i + 1].id) {
                        page.shapes.swap(i, i + 1);
                    }
                }
            } else {
                for &i in indices.iter() {
                    if i > 0 && !ids.contains(&page.shapes[i - 1].id) {
                        page.shapes.swap(i, i - 1);
                    }
                }
            }
        } else {
            let (mut chosen, mut rest): (Vec<Shape>, Vec<Shape>) = (Vec::new(), Vec::new());
            for shape in page.shapes.drain(..) {
                if ids.contains(&shape.id) { chosen.push(shape); } else { rest.push(shape); }
            }
            if to_front {
                rest.extend(chosen);
                page.shapes = rest;
            } else {
                chosen.extend(rest);
                page.shapes = chosen;
            }
        }
    }

    // ------------------------------------------------------------ dialogs
    fn poll_ai(&mut self) {
        if let Some(rx) = &self.ai_rx {
            if let Ok(result) = rx.try_recv() {
                self.ai_busy = false;
                self.ai_rx = None;
                match result {
                    Ok((mut doc, report)) => {
                        for m in &self.masters {
                            if !doc.masters.iter().any(|x| x.id == m.id) {
                                doc.masters.push(m.clone());
                            }
                        }
                        self.doc = doc;
                        self.selection.clear();
                        self.report = report;
                        self.report_open = true;
                        self.ai_open = false;
                    }
                    Err(e) => {
                        self.report = vec![e];
                        self.report_open = true;
                    }
                }
            }
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        if self.ai_open {
            let mut open = self.ai_open;
            egui::Window::new(if self.ai_modify { "AI Modify Diagram (Gemini)" } else { "AI Diagram (Gemini)" })
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label(if self.ai_modify {
                        "What should change in the current diagram?"
                    } else {
                        "Describe the diagram to generate:"
                    });
                    ui.add(egui::TextEdit::multiline(&mut self.ai_text).desired_rows(4)
                        .hint_text("e.g. a user login flowchart with validation and a database"));
                    ui.label("Gemini API key (or set GEMINI_API_KEY):");
                    ui.add(egui::TextEdit::singleline(&mut self.ai_key).password(true));
                    ui.horizontal(|ui| {
                        let label = if self.ai_busy { "Working…" } else if self.ai_modify { "Apply Change" } else { "Generate" };
                        if ui.button(label).clicked() && !self.ai_busy && !self.ai_text.trim().is_empty() {
                            self.ai_busy = true;
                            let (tx, rx) = mpsc::channel();
                            self.ai_rx = Some(rx);
                            let text = self.ai_text.clone();
                            let key = self.ai_key.clone();
                            let modify = self.ai_modify;
                            let doc = self.doc.clone();
                            std::thread::spawn(move || {
                                let result = if modify {
                                    ai::modify_diagram(&doc, &text, &key, ai::DEFAULT_MODEL)
                                } else {
                                    ai::generate_diagram(&text, &key, ai::DEFAULT_MODEL)
                                };
                                let _ = tx.send(result);
                            });
                        }
                        if ui.button("Cancel").clicked() { self.ai_open = false; }
                    });
                });
            self.ai_open = open;
        }
        if self.icons_open {
            let mut open = self.icons_open;
            let mut picked: Option<Master> = None;
            egui::Window::new("Insert Icon").open(&mut open)
                .default_size(egui::vec2(430.0, 420.0)).show(ctx, |ui| {
                    ui.label("Pick a shape to insert at the centre of the page:");
                    let masters = self.masters.clone();
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        for m in &masters {
                            if ui.button(format!("{} — {}", m.category, m.name)).clicked() {
                                picked = Some(m.clone());
                            }
                        }
                    });
                });
            self.icons_open = open && self.icons_open;
            if let Some(m) = picked {
                let at = self.insert_spot();
                self.place_master(&m, at);
                self.icons_open = false;
            }
        }
        if self.link_open {
            let mut open = self.link_open;
            egui::Window::new("Insert Link").open(&mut open).show(ctx, |ui| {
                ui.label("Hyperlink for the selected shape.");
                ui.label("Open it later with Ctrl+double-click on the shape.");
                ui.text_edit_singleline(&mut self.link_url);
                ui.horizontal(|ui| {
                    if ui.button("Apply").clicked() {
                        if let Some(id) = self.selection.first().cloned() {
                            if let Some(sh) = self.doc.page_mut().shapes.iter_mut()
                                .find(|x| x.id == id) {
                                set_ex(sh, "hyperlink", serde_json::json!(self.link_url));
                            }
                            self.status = "Link set on the selected shape.".into();
                        }
                        self.link_open = false;
                    }
                    if ui.button("Cancel").clicked() { self.link_open = false; }
                });
            });
            self.link_open = open && self.link_open;
        }
        if self.tip_open {
            let mut open = self.tip_open;
            egui::Window::new("ScreenTip").open(&mut open).show(ctx, |ui| {
                ui.label("Text shown when the pointer hovers over the selected shape:");
                ui.text_edit_singleline(&mut self.tip_text);
                ui.horizontal(|ui| {
                    if ui.button("Apply").clicked() {
                        if let Some(id) = self.selection.first().cloned() {
                            if let Some(sh) = self.doc.page_mut().shapes.iter_mut()
                                .find(|x| x.id == id) {
                                set_ex(sh, "screentip", serde_json::json!(self.tip_text));
                            }
                            self.status = "ScreenTip set on the selected shape.".into();
                        }
                        self.tip_open = false;
                    }
                    if ui.button("Cancel").clicked() { self.tip_open = false; }
                });
            });
            self.tip_open = open && self.tip_open;
        }
        if self.symbol_open {
            let mut open = self.symbol_open;
            let mut picked: Option<String> = None;
            egui::Window::new("Insert Symbol").open(&mut open).show(ctx, |ui| {
                ui.label("Pick a symbol to insert as text:");
                let symbols = ["©","®","™","°","·","•","…","§","¶","†","‡","✓","✗",
                               "★","☆","♥","♠","♣","♦","●","■","▲","▼","▶","◀",
                               "←","→","↑","↓","↔","↕","∞","±","×","÷","≤","≥",
                               "≠","≈","√","π","Ω","α","β","γ","λ","Σ","Δ",
                               "€","£","¥","¢","¼","½","¾","«","»","‹","›"];
                ui.horizontal_wrapped(|ui| {
                    for sym in symbols {
                        if ui.button(egui::RichText::new(sym).size(18.0)).clicked() {
                            picked = Some(sym.to_string());
                        }
                    }
                });
            });
            self.symbol_open = open && self.symbol_open;
            if let Some(sym) = picked {
                self.insert_symbol(&sym);
                self.symbol_open = false;
            }
        }
        if self.import_open {
            let mut open = self.import_open;
            egui::Window::new("Import Text Diagram").open(&mut open).show(ctx, |ui| {
                egui::ComboBox::from_label("Format")
                    .selected_text(self.import_fmt.clone())
                    .show_ui(ui, |ui| {
                        for f in ["auto", "mermaid", "plantuml", "dot"] {
                            ui.selectable_value(&mut self.import_fmt, f.to_string(), f);
                        }
                    });
                ui.add(egui::TextEdit::multiline(&mut self.import_text).desired_rows(10)
                    .hint_text("Paste a Mermaid flowchart, PlantUML activity diagram or Graphviz DOT graph…"));
                if ui.button("Import").clicked() {
                    match textio::import_text(&self.import_text, &self.import_fmt) {
                        Ok((mut doc, report)) => {
                            for m in &self.masters {
                                if !doc.masters.iter().any(|x| x.id == m.id) {
                                    doc.masters.push(m.clone());
                                }
                            }
                            self.doc = doc;
                            self.selection.clear();
                            self.report = report;
                            self.report_open = true;
                            self.import_open = false;
                        }
                        Err(e) => {
                            self.report = vec![e];
                            self.report_open = true;
                        }
                    }
                }
            });
            self.import_open = open;
        }
        if self.export_open {
            let mut open = self.export_open;
            egui::Window::new("Export Mermaid").open(&mut open).show(ctx, |ui| {
                ui.add(egui::TextEdit::multiline(&mut self.export_text).desired_rows(12)
                    .desired_width(460.0));
                ui.label("Select all and copy, or save via File → Export SVG for graphics.");
            });
            self.export_open = open;
        }
        if self.find_open {
            let mut open = self.find_open;
            egui::Window::new("Find and Replace").open(&mut open).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Find:");
                    ui.text_edit_singleline(&mut self.find_text);
                });
                ui.horizontal(|ui| {
                    ui.label("Replace:");
                    ui.text_edit_singleline(&mut self.replace_text);
                });
                ui.horizontal(|ui| {
                    if ui.button("Find Next").clicked() { self.find_next(); }
                    if ui.button("Replace All").clicked() { self.replace_all(); }
                    if ui.button("Close").clicked() { self.find_open = false; }
                });
                ui.label(&self.status);
            });
            self.find_open = open;
        }
        if self.report_open {
            let mut open = self.report_open;
            egui::Window::new("Report").open(&mut open).show(ctx, |ui| {
                for line in &self.report {
                    ui.label(line);
                }
                if ui.button("OK").clicked() { self.report_open = false; }
            });
            self.report_open = open;
        }
    }
}

// ================================================================ drawing
fn hex(c: egui::Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

fn shape_screen_rect(shape: &Shape, origin: egui::Pos2, zoom: f32) -> egui::Rect {
    egui::Rect::from_min_size(
        origin + egui::vec2(shape.x, shape.y) * zoom,
        egui::vec2(shape.width, shape.height) * zoom)
}

fn draw_master_icon(painter: &egui::Painter, master: &Master, rect: egui::Rect) {
    if !master.svg.is_empty() {
        for s in svg::render_svg(&master.svg, rect) {
            painter.add(s);
        }
        return;
    }
    let mut shape = Shape::new("icon".into(), &master.kind, rect.min.x, rect.min.y,
                               rect.width(), rect.height());
    shape.fill = master.fill.clone();
    shape.stroke = master.stroke.clone();
    shape.line_width = 1.2;
    draw_shape_body(painter, &shape, rect);
}

fn draw_shape(painter: &egui::Painter, shape: &Shape, rect: egui::Rect, _masters: &[Master]) {
    if ex_bool(shape, "shadow") {
        painter.rect_filled(rect.translate(egui::vec2(4.0, 5.0)), 4.0,
                            egui::Color32::from_black_alpha(55));
    }
    if let Some(art) = shape.svg_art() {
        for s in svg::render_svg(&art, rect) {
            painter.add(s);
        }
    } else {
        draw_shape_body(painter, shape, rect);
    }
    let mut label = shape.text.clone();
    if let Some(callout) = shape.extras.get("callout").and_then(|v| v.as_str()) {
        if !callout.is_empty() {
            label = format!("{label}\n{callout}");
        }
    }
    if label.is_empty() {
        return;
    }
    if shape.kind == "svg" && !ex_bool(shape, "label_inside") {
        // SVG masters: label under the glyph, Visio-style.
        painter.text(egui::pos2(rect.center().x, rect.max.y + 8.0),
                     egui::Align2::CENTER_CENTER, &label,
                     egui::FontId::proportional(9.5), egui::Color32::BLACK);
    } else {
        draw_shape_text(painter, rect, shape, &label);
    }
}

fn draw_shape_text(painter: &egui::Painter, rect: egui::Rect, shape: &Shape, label: &str) {
    let size = shape.font_size;
    let font = if ex_str(shape, "font_family") == Some("monospace") {
        egui::FontId::monospace(size)
    } else {
        egui::FontId::proportional(size)
    };
    let text_color = color(ex_str(shape, "text_color").unwrap_or("#000000"));
    if ex_bool(shape, "vertical") {
        let galley = painter.layout_no_wrap(label.replace('\n', " "), font, text_color);
        // TextShape rotates around its pos (the galley's top-left corner):
        // for -90 degrees a galley point (x, y) lands at pos + (y, -x), so
        // offset pos to keep the rotated text centred on the shape.
        let gs = galley.size();
        let pos = egui::pos2(rect.center().x - gs.y / 2.0,
                             rect.center().y + gs.x / 2.0);
        let mut text_shape = egui::epaint::TextShape::new(pos, galley, text_color);
        text_shape.angle = -std::f32::consts::FRAC_PI_2;
        painter.add(egui::Shape::Text(text_shape));
        return;
    }
    let indent = ex_f32(shape, "indent", 0.0) * 14.0;
    let avail = (rect.width() - 10.0 - indent).max(10.0);
    let max_chars = ((avail / (size * 0.52)) as usize).max(1);
    let mut lines: Vec<String> = Vec::new();
    for raw in label.lines() {
        let mut line = String::new();
        for word in raw.split_whitespace() {
            if line.len() + word.len() + 1 > max_chars && !line.is_empty() {
                lines.push(std::mem::take(&mut line));
            }
            if !line.is_empty() { line.push(' '); }
            line.push_str(word);
        }
        lines.push(line);
    }
    if ex_bool(shape, "bullets") {
        lines = lines.iter().map(|l| format!("\u{2022} {l}")).collect();
    }
    if ex_bool(shape, "numbering") {
        lines = lines.iter().enumerate()
            .map(|(i, l)| format!("{}. {l}", i + 1)).collect();
    }
    let align = ex_str(shape, "align").unwrap_or("center");
    let line_h = size * 1.25;
    let mut y = rect.center().y - (lines.len() as f32 * line_h) / 2.0 + line_h / 2.0;
    for line in lines {
        let (pos, anchor) = match align {
            "left" | "justify" => (egui::pos2(rect.min.x + 6.0 + indent, y), egui::Align2::LEFT_CENTER),
            "right" => (egui::pos2(rect.max.x - 6.0, y), egui::Align2::RIGHT_CENTER),
            _ => (egui::pos2(rect.center().x + indent / 2.0, y), egui::Align2::CENTER_CENTER),
        };
        let drawn = painter.text(pos, anchor, &line, font.clone(), text_color);
        if ex_bool(shape, "bold") {
            painter.text(pos + egui::vec2(0.6, 0.0), anchor, &line, font.clone(), text_color);
        }
        if ex_bool(shape, "underline") {
            painter.line_segment(
                [egui::pos2(drawn.min.x, drawn.max.y - 1.0),
                 egui::pos2(drawn.max.x, drawn.max.y - 1.0)],
                egui::Stroke::new(1.0, text_color));
        }
        if ex_bool(shape, "strike") {
            painter.line_segment(
                [egui::pos2(drawn.min.x, drawn.center().y),
                 egui::pos2(drawn.max.x, drawn.center().y)],
                egui::Stroke::new(1.0, text_color));
        }
        y += line_h;
    }
}

fn draw_shape_body(painter: &egui::Painter, shape: &Shape, rect: egui::Rect) {
    let fill = color(&shape.fill);
    let stroke = if shape.stroke == "none" {
        egui::Stroke::NONE
    } else {
        egui::Stroke::new(shape.line_width, color(&shape.stroke))
    };
    if shape.kind == "line" {
        painter.line_segment([rect.left_center(), rect.right_center()], stroke);
        return;
    }
    let path = |points: Vec<egui::Pos2>| {
        let mut p = egui::epaint::PathShape::closed_line(points, stroke);
        p.fill = fill;
        painter.add(egui::Shape::Path(p));
    };
    match shape.kind.as_str() {
        "ellipse" => {
            let points: Vec<egui::Pos2> = (0..=32).map(|i| {
                let t = i as f32 / 32.0 * std::f32::consts::TAU;
                egui::pos2(rect.center().x + rect.width() / 2.0 * t.cos(),
                           rect.center().y + rect.height() / 2.0 * t.sin())
            }).collect();
            path(points);
        }
        "diamond" => path(vec![rect.center_top(), rect.right_center(),
                               rect.center_bottom(), rect.left_center()]),
        "triangle" => path(vec![rect.center_top(),
                                egui::pos2(rect.max.x, rect.max.y),
                                egui::pos2(rect.min.x, rect.max.y)]),
        "hexagon" => {
            let (w, h) = (rect.width(), rect.height());
            path(vec![
                egui::pos2(rect.min.x + w * 0.25, rect.min.y),
                egui::pos2(rect.min.x + w * 0.75, rect.min.y),
                egui::pos2(rect.max.x, rect.center().y),
                egui::pos2(rect.min.x + w * 0.75, rect.max.y),
                egui::pos2(rect.min.x + w * 0.25, rect.max.y),
                egui::pos2(rect.min.x, rect.center().y),
            ]);
        }
        "parallelogram" => {
            let skew = rect.width().min(18.0);
            path(vec![
                egui::pos2(rect.min.x + skew, rect.min.y),
                egui::pos2(rect.max.x, rect.min.y),
                egui::pos2(rect.max.x - skew, rect.max.y),
                egui::pos2(rect.min.x, rect.max.y),
            ]);
        }
        "terminator" => {
            painter.rect_filled(rect, rect.height() / 2.0, fill);
            painter.rect_stroke(rect, rect.height() / 2.0, stroke);
        }
        "database" => {
            painter.rect_filled(rect, 2.0, fill);
            painter.rect_stroke(rect, 2.0, stroke);
            let top = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), 14.0));
            let points: Vec<egui::Pos2> = (0..=24).map(|i| {
                let t = i as f32 / 24.0 * std::f32::consts::TAU;
                egui::pos2(top.center().x + top.width() / 2.0 * t.cos(),
                           top.center().y + 7.0 * t.sin())
            }).collect();
            let mut p = egui::epaint::PathShape::closed_line(points, stroke);
            p.fill = fill;
            painter.add(egui::Shape::Path(p));
        }
        "document" => {
            let mut points = vec![rect.left_top(), rect.right_top(), rect.right_bottom()];
            for i in (0..=10).rev() {
                let t = i as f32 / 10.0;
                points.push(egui::pos2(
                    rect.min.x + rect.width() * t,
                    rect.max.y - (t * std::f32::consts::TAU).sin() * 5.0));
            }
            path(points);
        }
        "rounded_rect" => {
            painter.rect_filled(rect, 10.0, fill);
            painter.rect_stroke(rect, 10.0, stroke);
        }
        "text" => {}
        _ => {
            painter.rect_filled(rect, 0.0, fill);
            painter.rect_stroke(rect, 0.0, stroke);
        }
    }
}

fn border_point(rect: egui::Rect, toward: egui::Pos2) -> egui::Pos2 {
    let c = rect.center();
    let d = toward - c;
    if d == egui::Vec2::ZERO { return c; }
    let sx = if d.x != 0.0 { (rect.width() / 2.0) / d.x.abs() } else { f32::INFINITY };
    let sy = if d.y != 0.0 { (rect.height() / 2.0) / d.y.abs() } else { f32::INFINITY };
    let s = sx.min(sy);
    c + d * s
}

fn arrow_head(painter: &egui::Painter, tip: egui::Pos2, dir: egui::Vec2, size: f32,
              color: egui::Color32) {
    if dir == egui::Vec2::ZERO { return; }
    let d = dir.normalized();
    let perp = egui::vec2(-d.y, d.x);
    let base = tip - d * size;
    painter.add(egui::Shape::convex_polygon(
        vec![tip, base + perp * size * 0.45, base - perp * size * 0.45],
        color, egui::Stroke::NONE));
}

fn draw_connector(painter: &egui::Painter, page: &model::Page, conn: &Connector,
                  to_screen: impl Fn(egui::Pos2) -> egui::Pos2) {
    let (Some(a), Some(b)) = (page.shape(&conn.source_id), page.shape(&conn.target_id)) else {
        return;
    };
    let ra = egui::Rect::from_min_size(egui::pos2(a.x, a.y), egui::vec2(a.width, a.height));
    let rb = egui::Rect::from_min_size(egui::pos2(b.x, b.y), egui::vec2(b.width, b.height));
    let start = border_point(ra, rb.center());
    let end = border_point(rb, ra.center());
    let stroke = egui::Stroke::new(conn.line_width, color(&conn.stroke));
    let points: Vec<egui::Pos2> = match conn.style.as_str() {
        "right_angle" => {
            let mid_x = (start.x + end.x) / 2.0;
            vec![start, egui::pos2(mid_x, start.y), egui::pos2(mid_x, end.y), end]
        }
        _ => vec![start, end],
    };
    let screen: Vec<egui::Pos2> = points.iter().map(|&p| to_screen(p)).collect();
    if conn.style == "curved" {
        let (s, e) = (screen[0], screen[screen.len() - 1]);
        let c1 = egui::pos2(s.x + (e.x - s.x) * 0.5, s.y);
        let c2 = egui::pos2(s.x + (e.x - s.x) * 0.5, e.y);
        painter.add(egui::Shape::CubicBezier(egui::epaint::CubicBezierShape::from_points_stroke(
            [s, c1, c2, e], false, egui::Color32::TRANSPARENT, stroke)));
    } else {
        painter.add(egui::Shape::line(screen.clone(), stroke));
    }
    let last_dir = screen[screen.len() - 1] - screen[screen.len() - 2];
    if conn.arrow_end {
        arrow_head(painter, screen[screen.len() - 1], last_dir, 11.0, color(&conn.stroke));
    }
    if conn.arrow_start {
        arrow_head(painter, screen[0], -last_dir, 11.0, color(&conn.stroke));
    }
    if !conn.label.is_empty() {
        let mid = screen[screen.len() / 2];
        painter.text(mid + egui::vec2(0.0, -6.0), egui::Align2::CENTER_CENTER,
                     &conn.label, egui::FontId::proportional(10.0), egui::Color32::BLACK);
    }
}

fn draw_rulers(painter: &egui::Painter, area: egui::Rect, origin: egui::Pos2, zoom: f32) {
    let ruler_bg = egui::Color32::from_rgb(0xF0, 0xF0, 0xF0);
    let top = egui::Rect::from_min_size(area.min, egui::vec2(area.width(), 18.0));
    let left = egui::Rect::from_min_size(area.min, egui::vec2(18.0, area.height()));
    painter.rect_filled(top, 0.0, ruler_bg);
    painter.rect_filled(left, 0.0, ruler_bg);
    let ink = egui::Color32::from_rgb(0x60, 0x60, 0x60);
    let mut dx = 0.0f32;
    while origin.x + dx * zoom < area.max.x {
        let x = origin.x + dx * zoom;
        if x > area.min.x + 18.0 {
            let long = (dx % 100.0).abs() < 0.01;
            painter.line_segment([egui::pos2(x, area.min.y + if long { 6.0 } else { 12.0 }),
                                  egui::pos2(x, area.min.y + 18.0)],
                                 egui::Stroke::new(0.7, ink));
            if long {
                painter.text(egui::pos2(x + 2.0, area.min.y + 5.0), egui::Align2::LEFT_TOP,
                             format!("{:.0}", dx / 100.0), egui::FontId::proportional(8.0), ink);
            }
        }
        dx += 20.0;
    }
    let mut dy = 0.0f32;
    while origin.y + dy * zoom < area.max.y {
        let y = origin.y + dy * zoom;
        if y > area.min.y + 18.0 {
            let long = (dy % 100.0).abs() < 0.01;
            painter.line_segment([egui::pos2(area.min.x + if long { 6.0 } else { 12.0 }, y),
                                  egui::pos2(area.min.x + 18.0, y)],
                                 egui::Stroke::new(0.7, ink));
            if long {
                painter.text(egui::pos2(area.min.x + 2.0, y + 2.0), egui::Align2::LEFT_TOP,
                             format!("{:.0}", dy / 100.0), egui::FontId::proportional(8.0), ink);
            }
        }
        dy += 20.0;
    }
}

// ================================================================ SVG out
pub fn export_svg(doc: &DiagramDocument) -> String {
    let page = doc.page();
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\">\n<rect width=\"100%\" height=\"100%\" fill=\"white\"/>\n",
        page.width, page.height, page.width, page.height);
    for conn in &page.connectors {
        let (Some(a), Some(b)) = (page.shape(&conn.source_id), page.shape(&conn.target_id)) else {
            continue;
        };
        out.push_str(&format!(
            "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"{}\" stroke-width=\"{}\"/>\n",
            a.center().x, a.center().y, b.center().x, b.center().y, conn.stroke, conn.line_width));
    }
    for s in &page.shapes {
        if let Some(art) = s.svg_art() {
            out.push_str(&format!(
                "<g transform=\"translate({} {}) scale({} {})\">\n{}</g>\n",
                s.x, s.y, s.width / 100.0, s.height / 80.0,
                art.lines().skip(1).collect::<Vec<_>>().join("\n")));
            continue;
        }
        let body = match s.kind.as_str() {
            "ellipse" => format!("<ellipse cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\" fill=\"{}\" stroke=\"{}\"/>",
                                 s.center().x, s.center().y, s.width / 2.0, s.height / 2.0, s.fill, s.stroke),
            "diamond" => format!("<polygon points=\"{},{} {},{} {},{} {},{}\" fill=\"{}\" stroke=\"{}\"/>",
                                 s.center().x, s.y, s.x + s.width, s.center().y, s.center().x,
                                 s.y + s.height, s.x, s.center().y, s.fill, s.stroke),
            _ => format!("<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\" stroke=\"{}\"/>",
                         s.x, s.y, s.width, s.height, s.fill, s.stroke),
        };
        out.push_str(&body);
        out.push('\n');
        if !s.text.is_empty() {
            let escaped = s.text.replace('&', "&amp;").replace('<', "&lt;");
            out.push_str(&format!(
                "<text x=\"{}\" y=\"{}\" font-size=\"{}\" text-anchor=\"middle\" fill=\"black\">{}</text>\n",
                s.center().x, s.center().y + 4.0, s.font_size, escaped));
        }
    }
    out.push_str("</svg>\n");
    out
}

// ================================================================ Home tab
const PALETTE: &[&str] = &[
    "#000000", "#404040", "#808080", "#bfbfbf", "#ffffff", "#c00000",
    "#ed7d31", "#ffc000", "#70ad47", "#2e75b6", "#6c8ebf", "#7030a0",
];
const FONT_STEPS: &[f32] = &[8.0, 9.0, 10.0, 11.0, 12.0, 14.0, 16.0, 18.0,
                            20.0, 24.0, 28.0, 32.0, 40.0, 48.0, 60.0, 72.0];
const BASIC_KINDS: &[&str] = &[
    "rect", "rounded_rect", "ellipse", "diamond", "triangle", "hexagon",
    "parallelogram", "terminator", "database", "document", "text", "line",
];

fn ribbon_group(ui: &mut egui::Ui, caption: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.vertical(|ui| {
        add(ui);
        ui.label(egui::RichText::new(caption).small().weak());
    });
    ui.separator();
}

fn color_grid(ui: &mut egui::Ui) -> Option<String> {
    let mut picked = None;
    ui.horizontal_wrapped(|ui| {
        ui.set_max_width(150.0);
        for hexv in PALETTE {
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::click());
            ui.painter().rect_filled(rect, 2.0, color(hexv));
            ui.painter().rect_stroke(rect, 2.0, egui::Stroke::new(0.7, egui::Color32::GRAY));
            if resp.clicked() {
                picked = Some(hexv.to_string());
            }
        }
    });
    picked
}

impl DiagramApp {
    fn first_selected(&self) -> Option<Shape> {
        let id = self.selection.first()?;
        self.doc.page().shapes.iter().find(|s| &s.id == id).cloned()
    }

    fn each_selected(&mut self, f: impl Fn(&mut Shape)) {
        let ids = self.selection.clone();
        for shape in self.doc.page_mut().shapes.iter_mut() {
            if ids.contains(&shape.id) {
                f(shape);
            }
        }
    }

    fn home_ribbon(&mut self, ui: &mut egui::Ui) {
        let first = self.first_selected();
        let first_style = first.as_ref().map(style_of);
        let has_sel = !self.selection.is_empty();

        // ------------------------------------------------ Clipboard
        ribbon_group(ui, "Clipboard", |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    if ui.button("📋\nPaste").clicked() { self.paste_clipboard(); }
                });
                ui.vertical(|ui| {
                    if ui.button("✂ Cut").clicked() { self.copy_selection(true); }
                    if ui.button("❐ Copy").clicked() { self.copy_selection(false); }
                    let armed = self.format_armed;
                    if ui.selectable_label(armed, "🖌 Format Painter").clicked() {
                        if armed {
                            self.format_armed = false;
                        } else if let Some(style) = &first_style {
                            self.format_style = Some(style.clone());
                            self.format_armed = true;
                            self.status = "Format Painter: click a shape to apply the style.".into();
                        }
                    }
                });
            });
        });

        // ------------------------------------------------ Font
        ribbon_group(ui, "Font", |ui| {
            ui.horizontal(|ui| {
                let family = first_style.as_ref().map(|s| s.font_family.clone())
                    .unwrap_or_else(|| "proportional".into());
                let mut fam = family.clone();
                egui::ComboBox::from_id_salt("font_family").width(105.0)
                    .selected_text(match fam.as_str() { "monospace" => "Monospace", _ => "Proportional" })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut fam, "proportional".to_string(), "Proportional");
                        ui.selectable_value(&mut fam, "monospace".to_string(), "Monospace");
                    });
                if fam != family {
                    self.each_selected(|s| set_ex(s, "font_family", serde_json::json!(fam)));
                }
                let size = first.as_ref().map(|s| s.font_size).unwrap_or(11.0);
                let mut size_text = format!("{size:.0}pt");
                egui::ComboBox::from_id_salt("font_size").width(58.0)
                    .selected_text(size_text.clone())
                    .show_ui(ui, |ui| {
                        for step in FONT_STEPS {
                            ui.selectable_value(&mut size_text, format!("{step:.0}pt"),
                                                format!("{step:.0}pt"));
                        }
                    });
                let parsed: f32 = size_text.trim_end_matches("pt").parse().unwrap_or(size);
                if (parsed - size).abs() > 0.01 && has_sel {
                    self.each_selected(|s| s.font_size = parsed);
                }
                if ui.button("A▲").on_hover_text("Increase Font Size").clicked() {
                    let next = FONT_STEPS.iter().copied().find(|v| *v > size).unwrap_or(72.0);
                    self.each_selected(|s| s.font_size = next);
                }
                if ui.button("A▼").on_hover_text("Decrease Font Size").clicked() {
                    let next = FONT_STEPS.iter().copied().rev().find(|v| *v < size).unwrap_or(8.0);
                    self.each_selected(|s| s.font_size = next);
                }
            });
            ui.horizontal(|ui| {
                let st = first_style.clone().unwrap_or(StyleAttrs {
                    fill: String::new(), stroke: String::new(), line_width: 1.5,
                    font_size: 11.0, text_color: "#000000".into(),
                    font_family: "proportional".into(), bold: false, italic: false,
                    underline: false, strike: false,
                });
                if ui.selectable_label(st.bold, egui::RichText::new("B").strong()).clicked() {
                    let v = !st.bold;
                    self.each_selected(|s| set_ex(s, "bold", serde_json::json!(v)));
                }
                if ui.selectable_label(st.italic, egui::RichText::new("I").italics()).clicked() {
                    let v = !st.italic;
                    self.each_selected(|s| set_ex(s, "italic", serde_json::json!(v)));
                }
                if ui.selectable_label(st.underline, egui::RichText::new("U").underline()).clicked() {
                    let v = !st.underline;
                    self.each_selected(|s| set_ex(s, "underline", serde_json::json!(v)));
                }
                if ui.selectable_label(st.strike, egui::RichText::new("ab").strikethrough()).clicked() {
                    let v = !st.strike;
                    self.each_selected(|s| set_ex(s, "strike", serde_json::json!(v)));
                }
                ui.menu_button("Aa ▾", |ui| {
                    for (label, mode) in [("UPPERCASE", "upper"), ("lowercase", "lower"),
                                          ("Capitalize Each Word", "title"),
                                          ("Sentence case", "sentence")] {
                        if ui.button(label).clicked() {
                            self.each_selected(|s| {
                                s.text = match mode {
                                    "upper" => s.text.to_uppercase(),
                                    "lower" => s.text.to_lowercase(),
                                    "title" => s.text.split_whitespace()
                                        .map(|w| {
                                            let mut chars = w.chars();
                                            match chars.next() {
                                                Some(c) => c.to_uppercase().collect::<String>()
                                                    + &chars.as_str().to_lowercase(),
                                                None => String::new(),
                                            }
                                        })
                                        .collect::<Vec<_>>().join(" "),
                                    _ => {
                                        let lower = s.text.to_lowercase();
                                        let mut chars = lower.chars();
                                        match chars.next() {
                                            Some(c) => c.to_uppercase().collect::<String>()
                                                + chars.as_str(),
                                            None => lower,
                                        }
                                    }
                                };
                            });
                            ui.close_menu();
                        }
                    }
                });
                let mut text_color = color(&st.text_color);
                if ui.color_edit_button_srgba(&mut text_color).changed() {
                    let value = hex(text_color);
                    self.each_selected(|s| set_ex(s, "text_color", serde_json::json!(value)));
                }
                ui.label("Font Color");
            });
        });

        // ------------------------------------------------ Paragraph
        ribbon_group(ui, "Paragraph", |ui| {
            let align = first.as_ref()
                .and_then(|s| ex_str(s, "align").map(|v| v.to_string()))
                .unwrap_or_else(|| "center".into());
            let bullets = first.as_ref().map(|s| ex_bool(s, "bullets")).unwrap_or(false);
            let numbering = first.as_ref().map(|s| ex_bool(s, "numbering")).unwrap_or(false);
            let vertical = first.as_ref().map(|s| ex_bool(s, "vertical")).unwrap_or(false);
            ui.horizontal(|ui| {
                for (icon, mode) in [("⇤", "left"), ("↔", "center"), ("⇥", "right"), ("☰", "justify")] {
                    if ui.selectable_label(align == mode, icon)
                        .on_hover_text(format!("Align {mode}")).clicked() {
                        self.each_selected(|s| set_ex(s, "align", serde_json::json!(mode)));
                    }
                }
                ui.separator();
                if ui.selectable_label(bullets, "•≣").on_hover_text("Bullets").clicked() {
                    let v = !bullets;
                    self.each_selected(|s| {
                        set_ex(s, "bullets", serde_json::json!(v));
                        if v { set_ex(s, "numbering", serde_json::json!(false)); }
                    });
                }
                if ui.selectable_label(numbering, "1.≣").on_hover_text("Numbering").clicked() {
                    let v = !numbering;
                    self.each_selected(|s| {
                        set_ex(s, "numbering", serde_json::json!(v));
                        if v { set_ex(s, "bullets", serde_json::json!(false)); }
                    });
                }
            });
            ui.horizontal(|ui| {
                if ui.button("→|").on_hover_text("Increase Indent").clicked() {
                    self.each_selected(|s| {
                        let v = (ex_f32(s, "indent", 0.0) + 1.0).min(5.0);
                        set_ex(s, "indent", serde_json::json!(v));
                    });
                }
                if ui.button("|←").on_hover_text("Decrease Indent").clicked() {
                    self.each_selected(|s| {
                        let v = (ex_f32(s, "indent", 0.0) - 1.0).max(0.0);
                        set_ex(s, "indent", serde_json::json!(v));
                    });
                }
                ui.separator();
                if ui.selectable_label(vertical, "↕ Text Direction")
                    .on_hover_text("Toggle vertical text").clicked() {
                    let v = !vertical;
                    self.each_selected(|s| set_ex(s, "vertical", serde_json::json!(v)));
                }
            });
        });

        // ------------------------------------------------ Tools
        ribbon_group(ui, "Tools", |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    if ui.selectable_label(self.tool == Tool::Pointer, "➤ Pointer Tool").clicked() {
                        self.tool = Tool::Pointer;
                        self.connect_from = None;
                    }
                    if ui.selectable_label(self.tool == Tool::Connector, "⌁ Connector").clicked() {
                        self.tool = Tool::Connector;
                    }
                    if ui.selectable_label(self.tool == Tool::Text, "A Text").clicked() {
                        self.tool = Tool::Text;
                    }
                });
                ui.vertical(|ui| {
                    ui.menu_button("▭ Shape ▾", |ui| {
                        for (name, kind, w, h) in [("Rectangle", "rect", 120.0, 60.0),
                                                   ("Ellipse", "ellipse", 110.0, 70.0),
                                                   ("Line", "line", 130.0, 24.0)] {
                            if ui.button(name).clicked() {
                                self.placing = Some(Master {
                                    id: format!("quick-{kind}"), name: name.into(),
                                    category: String::new(), kind: kind.into(),
                                    width: w, height: h,
                                    fill: if kind == "line" { "none".into() } else { self.default_fill.clone() },
                                    stroke: self.default_stroke.clone(), svg: String::new(),
                                });
                                ui.close_menu();
                            }
                        }
                    });
                    if ui.selectable_label(self.show_conn_points, "✕ Connection Points").clicked() {
                        self.show_conn_points = !self.show_conn_points;
                    }
                    let mut style = self.pending_connector_style.clone();
                    egui::ComboBox::from_id_salt("connstyle2").width(95.0)
                        .selected_text(style.clone())
                        .show_ui(ui, |ui| {
                            for s in ["straight", "right_angle", "curved"] {
                                ui.selectable_value(&mut style, s.to_string(), s);
                            }
                        });
                    self.pending_connector_style = style;
                });
            });
        });

        // ------------------------------------------------ Shape Styles
        ribbon_group(ui, "Shape Styles", |ui| {
            ui.horizontal(|ui| {
                ui.menu_button("🖌\nQuick Styles ▾", |ui| {
                    for (name, fill, stroke, lw, tc) in [
                        ("Blue", "#dae8fc", "#6c8ebf", 1.5, "#000000"),
                        ("Green", "#d5e8d4", "#82b366", 1.5, "#000000"),
                        ("Orange", "#ffe6cc", "#d79b00", 1.5, "#000000"),
                        ("Purple", "#e1d5e7", "#9673a6", 1.5, "#000000"),
                        ("Dark Blue", "#2b5797", "#1e3f6e", 1.5, "#ffffff"),
                        ("Black & White", "#ffffff", "#000000", 1.5, "#000000"),
                        ("Grey", "#f5f5f5", "#666666", 1.5, "#000000"),
                        ("No Fill", "none", "#666666", 1.5, "#000000"),
                    ] {
                        if ui.button(name).clicked() {
                            let style = StyleAttrs {
                                fill: fill.into(), stroke: stroke.into(), line_width: lw,
                                font_size: first.as_ref().map(|s| s.font_size).unwrap_or(11.0),
                                text_color: tc.into(),
                                font_family: "proportional".into(),
                                bold: false, italic: false, underline: false, strike: false,
                            };
                            self.each_selected(|s| apply_style(s, &style));
                            ui.close_menu();
                        }
                    }
                });
                ui.vertical(|ui| {
                    ui.menu_button("Fill ▾", |ui| {
                        if let Some(picked) = color_grid(ui) {
                            self.each_selected(|s| s.fill = picked.clone());
                            ui.close_menu();
                        }
                        if ui.button("No Fill").clicked() {
                            self.each_selected(|s| s.fill = "none".into());
                            ui.close_menu();
                        }
                    });
                    ui.menu_button("Line ▾", |ui| {
                        if let Some(picked) = color_grid(ui) {
                            self.each_selected(|s| s.stroke = picked.clone());
                            ui.close_menu();
                        }
                        ui.separator();
                        for w in [0.5, 1.0, 1.5, 2.5, 4.0] {
                            if ui.button(format!("{w} pt")).clicked() {
                                self.each_selected(|s| s.line_width = w);
                                ui.close_menu();
                            }
                        }
                        if ui.button("No Line").clicked() {
                            self.each_selected(|s| s.stroke = "none".into());
                            ui.close_menu();
                        }
                    });
                    ui.menu_button("Effects ▾", |ui| {
                        let shadow = first.as_ref().map(|s| ex_bool(s, "shadow")).unwrap_or(false);
                        let mut value = shadow;
                        if ui.checkbox(&mut value, "Shadow").changed() {
                            self.each_selected(|s| set_ex(s, "shadow", serde_json::json!(value)));
                        }
                        if ui.button("No Effects").clicked() {
                            self.each_selected(|s| set_ex(s, "shadow", serde_json::json!(false)));
                            ui.close_menu();
                        }
                    });
                });
            });
        });

        // ------------------------------------------------ Arrange
        ribbon_group(ui, "Arrange", |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.menu_button("Align ▾", |ui| {
                        for (label, mode) in [("Align Left", "left"), ("Align Center", "center"),
                                              ("Align Right", "right"), ("Align Top", "top"),
                                              ("Align Middle", "middle"), ("Align Bottom", "bottom")] {
                            if ui.button(label).clicked() {
                                self.align_selection(mode);
                                ui.close_menu();
                            }
                        }
                        ui.separator();
                        if ui.button("Distribute Horizontally").clicked() {
                            self.distribute(true);
                            ui.close_menu();
                        }
                        if ui.button("Distribute Vertically").clicked() {
                            self.distribute(false);
                            ui.close_menu();
                        }
                    });
                    ui.menu_button("Position ▾", |ui| {
                        if ui.button("Flip Horizontal").clicked() {
                            self.each_selected(|s| s.flip_h = !s.flip_h);
                            ui.close_menu();
                        }
                        if ui.button("Flip Vertical").clicked() {
                            self.each_selected(|s| s.flip_v = !s.flip_v);
                            ui.close_menu();
                        }
                        if ui.button("Rotate Right 90°").clicked() {
                            self.each_selected(|s| s.rotation = (s.rotation + 90.0) % 360.0);
                            ui.close_menu();
                        }
                        if ui.button("Rotate Left 90°").clicked() {
                            self.each_selected(|s| s.rotation = (s.rotation + 270.0) % 360.0);
                            ui.close_menu();
                        }
                    });
                });
                ui.vertical(|ui| {
                    ui.menu_button("Bring to Front ▾", |ui| {
                        if ui.button("Bring to Front").clicked() {
                            self.reorder_selected(true);
                            ui.close_menu();
                        }
                        if ui.button("Bring Forward").clicked() {
                            self.reorder_step(true, true);
                            ui.close_menu();
                        }
                    });
                    ui.menu_button("Send to Back ▾", |ui| {
                        if ui.button("Send to Back").clicked() {
                            self.reorder_selected(false);
                            ui.close_menu();
                        }
                        if ui.button("Send Backward").clicked() {
                            self.reorder_step(false, true);
                            ui.close_menu();
                        }
                    });
                    ui.menu_button("Group ▾", |ui| {
                        if ui.button("Group").clicked() {
                            self.group_selection(true);
                            ui.close_menu();
                        }
                        if ui.button("Ungroup").clicked() {
                            self.group_selection(false);
                            ui.close_menu();
                        }
                    });
                });
            });
        });

        // ------------------------------------------------ Editing
        ribbon_group(ui, "Editing", |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.menu_button("Change Shape ▾", |ui| {
                        for kind in BASIC_KINDS {
                            if ui.button(*kind).clicked() {
                                self.each_selected(|s| s.kind = kind.to_string());
                                ui.close_menu();
                            }
                        }
                    });
                    if ui.button("🔍 Find…").clicked() {
                        self.find_open = true;
                    }
                });
                ui.vertical(|ui| {
                    ui.menu_button("Layers ▾", |ui| {
                        let layers = self.doc.page().layers.clone();
                        for layer in &layers {
                            let mut visible = layer.visible;
                            if ui.checkbox(&mut visible, &layer.name).changed() {
                                if let Some(l) = self.doc.page_mut().layers.iter_mut()
                                    .find(|l| l.name == layer.name) {
                                    l.visible = visible;
                                }
                            }
                        }
                        ui.separator();
                        ui.menu_button("Move Selection to Layer", |ui| {
                            for layer in &layers {
                                if ui.button(&layer.name).clicked() {
                                    let name = layer.name.clone();
                                    self.each_selected(|s| s.layer = name.clone());
                                    ui.close_menu();
                                }
                            }
                        });
                        if ui.button("+ New Layer").clicked() {
                            let n = self.doc.page().layers.len() + 1;
                            self.doc.page_mut().layers.push(model::Layer {
                                name: format!("Layer {n}"), visible: true, locked: false });
                            ui.close_menu();
                        }
                    });
                    ui.menu_button("Select ▾", |ui| {
                        if ui.button("Select All").clicked() {
                            self.selection = self.doc.page().shapes.iter()
                                .map(|s| s.id.clone()).collect();
                            ui.close_menu();
                        }
                        if ui.button("Select None").clicked() {
                            self.selection.clear();
                            ui.close_menu();
                        }
                        if ui.button("Invert Selection").clicked() {
                            let current = self.selection.clone();
                            self.selection = self.doc.page().shapes.iter()
                                .filter(|s| !current.contains(&s.id))
                                .map(|s| s.id.clone()).collect();
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.selectable_label(self.select_mode == SelectMode::Rect,
                                               "▭ Rectangle Select").clicked() {
                            self.select_mode = SelectMode::Rect;
                            self.status = "Rectangle Select: drag a box on empty canvas. Left to right selects contained shapes; right to left selects touching shapes.".into();
                            ui.close_menu();
                        }
                        if ui.selectable_label(self.select_mode == SelectMode::Lasso,
                                               "Lasso Select").clicked() {
                            self.select_mode = SelectMode::Lasso;
                            self.status = "Lasso Select: drag a freehand loop around shapes.".into();
                            ui.close_menu();
                        }
                        ui.separator();
                        ui.menu_button("Select by Type", |ui| {
                            let mut kinds: Vec<String> = Vec::new();
                            for s in &self.doc.page().shapes {
                                if !kinds.contains(&s.kind) { kinds.push(s.kind.clone()); }
                            }
                            for kind in kinds {
                                if ui.button(&kind).clicked() {
                                    self.selection = self.doc.page().shapes.iter()
                                        .filter(|s| s.kind == kind)
                                        .map(|s| s.id.clone()).collect();
                                    ui.close_menu();
                                }
                            }
                        });
                    });
                });
            });
        });
    }

    // ------------------------------------------------ Home operations
    fn align_selection(&mut self, mode: &str) {
        if self.selection.len() < 2 { return; }
        let ids = self.selection.clone();
        let page = self.doc.page_mut();
        let chosen: Vec<&Shape> = page.shapes.iter().filter(|s| ids.contains(&s.id)).collect();
        let min_x = chosen.iter().map(|s| s.x).fold(f32::INFINITY, f32::min);
        let max_x = chosen.iter().map(|s| s.x + s.width).fold(f32::NEG_INFINITY, f32::max);
        let min_y = chosen.iter().map(|s| s.y).fold(f32::INFINITY, f32::min);
        let max_y = chosen.iter().map(|s| s.y + s.height).fold(f32::NEG_INFINITY, f32::max);
        for shape in page.shapes.iter_mut().filter(|s| ids.contains(&s.id)) {
            match mode {
                "left" => shape.x = min_x,
                "center" => shape.x = (min_x + max_x) / 2.0 - shape.width / 2.0,
                "right" => shape.x = max_x - shape.width,
                "top" => shape.y = min_y,
                "middle" => shape.y = (min_y + max_y) / 2.0 - shape.height / 2.0,
                "bottom" => shape.y = max_y - shape.height,
                _ => {}
            }
        }
        self.status = format!("Aligned ({mode}).");
    }

    fn distribute(&mut self, horizontal: bool) {
        if self.selection.len() < 3 { return; }
        let ids = self.selection.clone();
        let page = self.doc.page_mut();
        let mut chosen: Vec<&mut Shape> = page.shapes.iter_mut()
            .filter(|s| ids.contains(&s.id)).collect();
        chosen.sort_by(|a, b| {
            let (ka, kb) = if horizontal { (a.x, b.x) } else { (a.y, b.y) };
            ka.partial_cmp(&kb).unwrap_or(std::cmp::Ordering::Equal)
        });
        let n = chosen.len();
        let (start, end, sizes): (f32, f32, f32) = if horizontal {
            (chosen[0].x,
             chosen[n - 1].x + chosen[n - 1].width,
             chosen.iter().map(|s| s.width).sum())
        } else {
            (chosen[0].y,
             chosen[n - 1].y + chosen[n - 1].height,
             chosen.iter().map(|s| s.height).sum())
        };
        let gap = (end - start - sizes) / (n - 1) as f32;
        let mut cursor = start;
        for shape in chosen {
            if horizontal {
                shape.x = cursor;
                cursor += shape.width + gap;
            } else {
                shape.y = cursor;
                cursor += shape.height + gap;
            }
        }
        self.status = "Distributed.".into();
    }

    fn group_selection(&mut self, group: bool) {
        if group {
            if self.selection.len() < 2 {
                self.status = "Select at least two shapes to group.".into();
                return;
            }
            let gid = next_id("group");
            self.each_selected(|s| s.group_id = gid.clone());
            self.status = "Grouped.".into();
        } else {
            // Ungroup: clear the group of every selected shape and its mates.
            let ids = self.selection.clone();
            let groups: Vec<String> = self.doc.page().shapes.iter()
                .filter(|s| ids.contains(&s.id) && !s.group_id.is_empty())
                .map(|s| s.group_id.clone()).collect();
            for shape in self.doc.page_mut().shapes.iter_mut() {
                if groups.contains(&shape.group_id) {
                    shape.group_id = String::new();
                }
            }
            self.status = "Ungrouped.".into();
        }
    }

    fn find_next(&mut self) {
        let needle = self.find_text.to_lowercase();
        if needle.is_empty() { return; }
        self.find_hits = self.doc.page().shapes.iter()
            .filter(|s| s.text.to_lowercase().contains(&needle)
                    || s.name.to_lowercase().contains(&needle))
            .map(|s| s.id.clone()).collect();
        if self.find_hits.is_empty() {
            self.status = format!("No matches for '{}'.", self.find_text);
            return;
        }
        self.find_idx = (self.find_idx + 1) % self.find_hits.len();
        let id = self.find_hits[self.find_idx].clone();
        self.selection = vec![id];
        self.status = format!("Match {} of {} for '{}'.",
                              self.find_idx + 1, self.find_hits.len(), self.find_text);
    }

    fn replace_all(&mut self) {
        if self.find_text.is_empty() { return; }
        let needle = self.find_text.clone();
        let replacement = self.replace_text.clone();
        let mut count = 0;
        for shape in self.doc.page_mut().shapes.iter_mut() {
            if shape.text.contains(&needle) {
                shape.text = shape.text.replace(&needle, &replacement);
                count += 1;
            }
        }
        self.status = format!("Replaced in {count} shape(s).");
    }
}

// ==================================================== area selection
impl DiagramApp {
    fn shapes_in_rect(&self, r: egui::Rect, contain: bool) -> Vec<String> {
        let page = self.doc.page();
        let hidden: Vec<String> = page.layers.iter()
            .filter(|l| !l.visible).map(|l| l.name.clone()).collect();
        page.shapes.iter()
            .filter(|s| {
                if hidden.contains(&s.layer) {
                    return false;
                }
                let sr = s.rect();
                if contain { r.contains_rect(sr) } else { r.intersects(sr) }
            })
            .map(|s| s.id.clone())
            .collect()
    }

    fn shapes_in_polygon(&self, pts: &[egui::Pos2]) -> Vec<String> {
        let page = self.doc.page();
        let hidden: Vec<String> = page.layers.iter()
            .filter(|l| !l.visible).map(|l| l.name.clone()).collect();
        page.shapes.iter()
            .filter(|s| {
                if hidden.contains(&s.layer) {
                    return false;
                }
                let sr = s.rect();
                point_in_polygon(sr.center(), pts)
                    || [sr.left_top(), sr.right_top(), sr.right_bottom(), sr.left_bottom()]
                        .iter().any(|c| point_in_polygon(*c, pts))
            })
            .map(|s| s.id.clone())
            .collect()
    }
}

/// Ray-casting point-in-polygon test.
fn point_in_polygon(pt: egui::Pos2, poly: &[egui::Pos2]) -> bool {
    let mut inside = false;
    let mut j = poly.len().saturating_sub(1);
    for i in 0..poly.len() {
        let (xi, yi) = (poly[i].x, poly[i].y);
        let (xj, yj) = (poly[j].x, poly[j].y);
        if (yi > pt.y) != (yj > pt.y)
            && pt.x < (xj - xi) * (pt.y - yi) / (yj - yi) + xi
        {
            inside = !inside;
        }
        j = i;
    }
    inside
}

// ==================================================== Insert tools
impl DiagramApp {
    fn new_page(&mut self) {
        let n = self.doc.pages.len() + 1;
        self.doc.pages.push(model::Page::new(&format!("Page {n}")));
        self.doc.current = self.doc.pages.len() - 1;
        self.selection.clear();
        self.status = format!("New page added ({} pages).", self.doc.pages.len());
    }

    fn duplicate_page(&mut self) {
        let mut page = self.doc.page().clone();
        let mut remap: std::collections::HashMap<String, String> = Default::default();
        for s in &mut page.shapes {
            let new_id = next_id("shape");
            remap.insert(s.id.clone(), new_id.clone());
            s.id = new_id;
        }
        for c in &mut page.connectors {
            c.id = next_id("conn");
            if let Some(n) = remap.get(&c.source_id) { c.source_id = n.clone(); }
            if let Some(n) = remap.get(&c.target_id) { c.target_id = n.clone(); }
        }
        page.name = format!("Copy of {}", page.name);
        let at = self.doc.current + 1;
        self.doc.pages.insert(at, page);
        self.doc.current = at;
        self.selection.clear();
        self.status = "Page duplicated.".into();
    }

    /// Centre of the current page, staggered so repeated inserts don't
    /// stack exactly on top of each other.
    fn insert_spot(&mut self) -> egui::Pos2 {
        let off = (self.insert_n % 6) as f32 * 28.0;
        self.insert_n += 1;
        let page = self.doc.page();
        egui::pos2((page.width / 2.0 + off).min(page.width - 60.0),
                   (page.height / 2.0 + off).min(page.height - 40.0))
    }

    fn insert_svg_shape(&mut self, name: &str, svg: String, w: f32, h: f32,
                        label_inside: bool, text: &str) -> String {
        let spot = self.insert_spot();
        let mut shape = Shape::new(next_id("shape"), "svg",
                                   spot.x - w / 2.0, spot.y - h / 2.0, w, h);
        shape.name = name.into();
        shape.text = text.into();
        shape.fill = "none".into();
        shape.stroke = "none".into();
        let mut ex = serde_json::json!({ "svg": svg });
        if label_inside {
            ex["label_inside"] = serde_json::json!(true);
        }
        shape.extras = ex;
        let id = shape.id.clone();
        self.doc.page_mut().shapes.push(shape);
        self.selection = vec![id.clone()];
        id
    }

    fn insert_container(&mut self, heading: bool) {
        let band = if heading {
            "<rect x=\"1\" y=\"1\" width=\"398\" height=\"34\" fill=\"#dae8fc\" stroke=\"#6c8ebf\" stroke-width=\"2\"/>"
        } else { "" };
        let svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 400 260\">\
             <rect x=\"1\" y=\"1\" width=\"398\" height=\"258\" fill=\"none\" stroke=\"#6c8ebf\" stroke-width=\"2\"/>{band}</svg>");
        self.insert_svg_shape("Container", svg, 400.0, 260.0, true, "Container");
        self.status = "Container inserted. Drag shapes inside it; resize it to fit.".into();
    }

    fn insert_callout(&mut self, kind: &str) {
        let (body, name) = match kind {
            "round" => ("<rect x=\"30\" y=\"5\" width=\"180\" height=\"90\" rx=\"14\" fill=\"#fff2cc\" stroke=\"#d6b656\" stroke-width=\"1.5\"/>", "Rounded Callout"),
            "oval" => ("<ellipse cx=\"120\" cy=\"50\" rx=\"90\" ry=\"45\" fill=\"#fff2cc\" stroke=\"#d6b656\" stroke-width=\"1.5\"/>", "Oval Callout"),
            _ => ("<rect x=\"30\" y=\"5\" width=\"180\" height=\"90\" fill=\"#fff2cc\" stroke=\"#d6b656\" stroke-width=\"1.5\"/>", "Rectangular Callout"),
        };
        let svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 220 130\">{body}\
             <polygon points=\"60,95 95,95 45,125\" fill=\"#fff2cc\"/>\
             <path d=\"M60 95 L45 125 L95 95\" fill=\"none\" stroke=\"#d6b656\" stroke-width=\"1.5\"/></svg>");
        self.insert_svg_shape(name, svg, 220.0, 130.0, true, "Callout");
        self.status = format!("{name} inserted.");
    }

    fn insert_chart(&mut self) {
        let values = vec![42.0, 68.0, 35.0, 80.0, 55.0];
        let id = self.insert_svg_shape("Chart", chart_svg(&values), 300.0, 200.0, false, "Chart");
        if let Some(s) = self.doc.page_mut().shapes.iter_mut().find(|s| s.id == id) {
            set_ex(s, "chart", serde_json::json!(true));
            set_ex(s, "chart_values", serde_json::json!("42,68,35,80,55"));
        }
        self.status = "Chart inserted. Edit its values in the Properties pane.".into();
    }

    fn insert_picture_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Images", &["png", "jpg", "jpeg", "gif", "bmp", "ico"])
            .set_title("Insert Picture").pick_file() else { return };
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Picture".into());
        match std::fs::read(&path) {
            Ok(bytes) => match image::load_from_memory(&bytes) {
                Ok(img) => {
                    let (iw, ih) = (img.width() as f32, img.height() as f32);
                    let scale = (340.0 / iw).min(260.0 / ih).min(1.0);
                    let (w, h) = ((iw * scale).max(20.0), (ih * scale).max(20.0));
                    let spot = self.insert_spot();
                    let mut shape = Shape::new(next_id("shape"), "image",
                                               spot.x - w / 2.0, spot.y - h / 2.0, w, h);
                    shape.name = name;
                    shape.fill = "none".into();
                    shape.stroke = "none".into();
                    shape.extras = serde_json::json!({ "image_b64": b64_encode(&bytes) });
                    let id = shape.id.clone();
                    self.doc.page_mut().shapes.push(shape);
                    self.selection = vec![id];
                    self.status = "Picture inserted.".into();
                }
                Err(e) => { self.status = format!("Could not read that image: {e}"); }
            },
            Err(e) => { self.status = format!("Could not open the file: {e}"); }
        }
    }

    fn insert_object_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Insert Object").pick_file() else { return };
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Object".into());
        let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 100 120\">\
                   <rect x=\"15\" y=\"5\" width=\"70\" height=\"110\" fill=\"#ffffff\" stroke=\"#666666\" stroke-width=\"2\"/>\
                   <path d=\"M60 5 L85 30 L60 30 Z\" fill=\"#dddddd\" stroke=\"#666666\" stroke-width=\"1.5\"/>\
                   <line x1=\"28\" y1=\"55\" x2=\"72\" y2=\"55\" stroke=\"#999999\" stroke-width=\"3\"/>\
                   <line x1=\"28\" y1=\"72\" x2=\"72\" y2=\"72\" stroke=\"#999999\" stroke-width=\"3\"/>\
                   <line x1=\"28\" y1=\"89\" x2=\"60\" y2=\"89\" stroke=\"#999999\" stroke-width=\"3\"/></svg>"
            .to_string();
        let id = self.insert_svg_shape("Object", svg, 100.0, 120.0, false, &name);
        if let Some(s) = self.doc.page_mut().shapes.iter_mut().find(|s| s.id == id) {
            set_ex(s, "object_path",
                      serde_json::json!(path.to_string_lossy().into_owned()));
            set_ex(s, "object_name", serde_json::json!(name));
        }
        self.status = "Object inserted. Double-click it to open the file.".into();
    }

    fn insert_cad_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("CAD Drawing (DXF)", &["dxf"])
            .set_title("Insert CAD Drawing").pick_file() else { return };
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "CAD Drawing".into());
        match std::fs::read_to_string(&path) {
            Ok(text) => match dxf_to_svg(&text) {
                Some((svg, w, h, count)) => {
                    self.insert_svg_shape("CAD Drawing", svg, w, h, false, &name);
                    self.status = format!("CAD drawing inserted ({count} entities from DXF).");
                }
                None => {
                    self.status = "No LINE / LWPOLYLINE / CIRCLE entities found in that DXF.".into();
                }
            },
            Err(e) => { self.status = format!("Could not open the file: {e}"); }
        }
    }

    fn insert_field(&mut self, kind: &str) {
        let spot = self.insert_spot();
        let mut shape = Shape::new(next_id("shape"), "text",
                                   spot.x - 90.0, spot.y - 18.0, 180.0, 36.0);
        shape.name = format!("Field: {kind}");
        shape.fill = "none".into();
        shape.stroke = "none".into();
        shape.font_size = 13.0;
        set_ex(&mut shape, "field", serde_json::json!(kind));
        shape.text = self.field_value(kind);
        let id = shape.id.clone();
        self.doc.page_mut().shapes.push(shape);
        self.selection = vec![id];
        self.status = "Field inserted. Its value updates automatically.".into();
    }

    fn insert_symbol(&mut self, sym: &str) {
        let spot = self.insert_spot();
        let mut shape = Shape::new(next_id("shape"), "text",
                                   spot.x - 30.0, spot.y - 30.0, 60.0, 60.0);
        shape.name = format!("Symbol {sym}");
        shape.text = sym.into();
        shape.fill = "none".into();
        shape.stroke = "none".into();
        shape.font_size = 30.0;
        let id = shape.id.clone();
        self.doc.page_mut().shapes.push(shape);
        self.selection = vec![id];
        self.status = "Symbol inserted.".into();
    }

    fn field_value(&self, kind: &str) -> String {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs()).unwrap_or(0);
        match kind {
            "page_number" => format!("Page {}", self.doc.current + 1),
            "page_name" => self.doc.page().name.clone(),
            "doc_title" => self.doc.title.clone(),
            "date" => {
                let (y, m, d) = civil_from_days((now / 86400) as i64);
                format!("{y:04}-{m:02}-{d:02}")
            }
            "time" => {
                let t = now % 86400;
                format!("{:02}:{:02} UTC", t / 3600, (t % 3600) / 60)
            }
            _ => String::new(),
        }
    }

    fn ensure_texture(&mut self, ctx: &egui::Context, shape: &Shape) {
        if self.textures.contains_key(&shape.id) { return; }
        let Some(b64) = ex_str(shape, "image_b64") else { return };
        let Some(bytes) = b64_decode(b64) else { return };
        if let Ok(img) = image::load_from_memory(&bytes) {
            let rgba = img.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let ci = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
            let tex = ctx.load_texture(format!("img-{}", shape.id), ci,
                                       egui::TextureOptions::LINEAR);
            self.textures.insert(shape.id.clone(), tex);
        }
    }
}

fn parse_chart_values(text: &str) -> Vec<f32> {
    text.split(',').filter_map(|v| v.trim().parse::<f32>().ok())
        .map(|v| v.clamp(0.0, 100.0)).collect()
}

fn chart_svg(values: &[f32]) -> String {
    let colors = ["#6c8ebf", "#82b366", "#d79b00", "#b85450", "#9673a6", "#6a9fb5"];
    let mut bars = String::new();
    if !values.is_empty() {
        let slot = 255.0 / values.len() as f32;
        for (i, v) in values.iter().enumerate() {
            let h = v / 100.0 * 148.0;
            let x = 32.0 + i as f32 * slot + slot * 0.2;
            bars.push_str(&format!(
                "<rect x=\"{x:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{h:.1}\" fill=\"{}\"/>",
                168.0 - h, slot * 0.6, colors[i % colors.len()]));
        }
    }
    format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 300 200\">{bars}\
             <line x1=\"28\" y1=\"18\" x2=\"28\" y2=\"168\" stroke=\"#666666\" stroke-width=\"1.5\"/>\
             <line x1=\"28\" y1=\"168\" x2=\"288\" y2=\"168\" stroke=\"#666666\" stroke-width=\"1.5\"/></svg>")
}

enum Prim {
    Seg(f32, f32, f32, f32),
    Poly(Vec<(f32, f32)>, bool),
    Circle(f32, f32, f32),
}

/// Minimal ASCII DXF reader: LINE, LWPOLYLINE and CIRCLE entities become
/// one SVG shape, scaled to fit, with the Y axis flipped (DXF is Y-up).
fn dxf_to_svg(text: &str) -> Option<(String, f32, f32, usize)> {
    let lines: Vec<&str> = text.lines().collect();
    let mut entities: Vec<(String, Vec<(i32, String)>)> = Vec::new();
    let mut i = 0;
    while i + 1 < lines.len() {
        let code: i32 = lines[i].trim().parse().unwrap_or(-1);
        let val = lines[i + 1].trim().to_string();
        if code == 0 {
            entities.push((val, Vec::new()));
        } else if let Some(last) = entities.last_mut() {
            last.1.push((code, val));
        }
        i += 2;
    }
    let get = |pairs: &Vec<(i32, String)>, code: i32| -> Option<f32> {
        pairs.iter().find(|(c, _)| *c == code)
            .and_then(|(_, v)| v.parse::<f32>().ok())
    };
    let mut prims: Vec<Prim> = Vec::new();
    for (kind, pairs) in &entities {
        match kind.as_str() {
            "LINE" => {
                if let (Some(x1), Some(y1), Some(x2), Some(y2)) =
                    (get(pairs, 10), get(pairs, 20), get(pairs, 11), get(pairs, 21)) {
                    prims.push(Prim::Seg(x1, y1, x2, y2));
                }
            }
            "LWPOLYLINE" => {
                let mut pts: Vec<(f32, f32)> = Vec::new();
                let mut cur: Option<f32> = None;
                for (c, v) in pairs {
                    if *c == 10 { cur = v.parse::<f32>().ok(); }
                    if *c == 20 {
                        if let (Some(x), Ok(y)) = (cur, v.parse::<f32>()) {
                            pts.push((x, y));
                        }
                    }
                }
                let closed = get(pairs, 70).map(|f| f as i32 & 1 == 1).unwrap_or(false);
                if pts.len() > 1 { prims.push(Prim::Poly(pts, closed)); }
            }
            "CIRCLE" => {
                if let (Some(cx), Some(cy), Some(r)) =
                    (get(pairs, 10), get(pairs, 20), get(pairs, 40)) {
                    prims.push(Prim::Circle(cx, cy, r));
                }
            }
            _ => {}
        }
    }
    if prims.is_empty() { return None; }
    let (mut minx, mut miny) = (f32::MAX, f32::MAX);
    let (mut maxx, mut maxy) = (f32::MIN, f32::MIN);
    let mut grow = |x: f32, y: f32| {
        minx = minx.min(x); miny = miny.min(y);
        maxx = maxx.max(x); maxy = maxy.max(y);
    };
    for p in &prims {
        match p {
            Prim::Seg(x1, y1, x2, y2) => { grow(*x1, *y1); grow(*x2, *y2); }
            Prim::Poly(pts, _) => { for (x, y) in pts { grow(*x, *y); } }
            Prim::Circle(cx, cy, r) => { grow(cx - r, cy - r); grow(cx + r, cy + r); }
        }
    }
    let (bw, bh) = ((maxx - minx).max(1.0), (maxy - miny).max(1.0));
    let scale = (560.0 / bw).min(400.0 / bh);
    let (w, h) = (bw * scale, bh * scale);
    let tx = |x: f32| (x - minx) * scale;
    let ty = |y: f32| (maxy - y) * scale;
    let mut body = String::new();
    for p in &prims {
        match p {
            Prim::Seg(x1, y1, x2, y2) => body.push_str(&format!(
                "<path d=\"M {:.1} {:.1} L {:.1} {:.1}\" fill=\"none\" stroke=\"#333333\" stroke-width=\"1.5\"/>",
                tx(*x1), ty(*y1), tx(*x2), ty(*y2))),
            Prim::Poly(pts, closed) => {
                let points: Vec<String> = pts.iter()
                    .map(|(x, y)| format!("{:.1},{:.1}", tx(*x), ty(*y))).collect();
                let tag = if *closed { "polygon" } else { "polyline" };
                body.push_str(&format!(
                    "<{tag} points=\"{}\" fill=\"none\" stroke=\"#333333\" stroke-width=\"1.5\"/>",
                    points.join(" ")));
            }
            Prim::Circle(cx, cy, r) => body.push_str(&format!(
                "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"{:.1}\" fill=\"none\" stroke=\"#333333\" stroke-width=\"1.5\"/>",
                tx(*cx), ty(*cy), r * scale)),
        }
    }
    let count = prims.len();
    Some((format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w:.1} {h:.1}\">{body}</svg>"),
          w.max(40.0), h.max(40.0), count))
}

/// Days since 1970-01-01 -> (year, month, day), Howard Hinnant's algorithm.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

const B64_ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn b64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(B64_ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(B64_ALPHABET[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { B64_ALPHABET[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { B64_ALPHABET[n as usize & 63] as char } else { '=' });
    }
    out
}

fn b64_decode(text: &str) -> Option<Vec<u8>> {
    let mut vals: Vec<u8> = Vec::with_capacity(text.len());
    for c in text.bytes() {
        match c {
            b'A'..=b'Z' => vals.push(c - b'A'),
            b'a'..=b'z' => vals.push(c - b'a' + 26),
            b'0'..=b'9' => vals.push(c - b'0' + 52),
            b'+' => vals.push(62),
            b'/' => vals.push(63),
            b'=' => break,
            b'\n' | b'\r' | b' ' | b'\t' => {}
            _ => return None,
        }
    }
    let mut out = Vec::with_capacity(vals.len() * 3 / 4);
    for chunk in vals.chunks(4) {
        if chunk.len() < 2 { break; }
        let n = ((chunk[0] as u32) << 18) | ((chunk[1] as u32) << 12)
            | ((*chunk.get(2).unwrap_or(&0) as u32) << 6) | *chunk.get(3).unwrap_or(&0) as u32;
        out.push((n >> 16) as u8);
        if chunk.len() > 2 { out.push((n >> 8) as u8); }
        if chunk.len() > 3 { out.push(n as u8); }
    }
    Some(out)
}

fn open_file_default(path: &str) {
    #[cfg(target_os = "windows")]
    { let _ = std::process::Command::new("cmd").args(["/C", "start", "", path]).spawn(); }
    #[cfg(target_os = "macos")]
    { let _ = std::process::Command::new("open").arg(path).spawn(); }
    #[cfg(all(unix, not(target_os = "macos")))]
    { let _ = std::process::Command::new("xdg-open").arg(path).spawn(); }
}

#[cfg(test)]
mod insert_tests {
    use super::*;

    #[test]
    fn b64_roundtrip() {
        let data: Vec<u8> = (0u8..=255).collect();
        let enc = b64_encode(&data);
        assert_eq!(b64_decode(&enc).unwrap(), data);
        assert_eq!(b64_encode(b"hi"), "aGk=");
        assert_eq!(b64_decode("aGk=").unwrap(), b"hi".to_vec());
    }

    #[test]
    fn civil_dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(20089), (2025, 1, 1));
        assert_eq!(civil_from_days(20422), (2025, 11, 30));
    }

    #[test]
    fn chart_svg_has_bars_and_axes() {
        let svg = chart_svg(&[50.0, 100.0]);
        assert_eq!(svg.matches("<rect").count(), 2);
        assert!(svg.contains("<line"));
        assert!(parse_chart_values("10, 20.5, x, 300").len() == 3);
    }

    #[test]
    fn dxf_parses_line_circle_polyline() {
        let dxf = "0\nSECTION\n2\nENTITIES\n\
                   0\nLINE\n10\n0.0\n20\n0.0\n11\n100.0\n21\n50.0\n\
                   0\nCIRCLE\n10\n50.0\n20\n25.0\n40\n10.0\n\
                   0\nLWPOLYLINE\n70\n1\n10\n0.0\n20\n0.0\n10\n10.0\n20\n0.0\n10\n10.0\n20\n10.0\n\
                   0\nENDSEC\n0\nEOF\n";
        let (svg, w, h, count) = dxf_to_svg(dxf).expect("entities");
        assert_eq!(count, 3);
        assert!(svg.contains("<path"), "line -> path: {svg}");
        assert!(svg.contains("<circle"), "circle: {svg}");
        assert!(svg.contains("<polygon"), "closed polyline: {svg}");
        assert!(w > 0.0 && h > 0.0);
        assert!(dxf_to_svg("0\nEOF\n").is_none());
    }

    #[test]
    fn png_decodes_with_image_crate() {
        // 1x1 transparent PNG.
        let b64 = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
        let bytes = b64_decode(b64).unwrap();
        let img = image::load_from_memory(&bytes).expect("png decode");
        assert_eq!((img.width(), img.height()), (1, 1));
    }
}
