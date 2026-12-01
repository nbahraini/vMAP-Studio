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
}

pub struct DiagramApp {
    pub doc: DiagramDocument,
    masters: Vec<Master>,
    selected: Option<String>,
    tool: Tool,
    connect_from: Option<String>,
    placing: Option<Master>,
    search: String,
    pan: egui::Vec2,
    zoom: f32,
    drag_shape: Option<String>,
    drag_offset: egui::Vec2,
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
            selected: None, tool: Tool::Pointer, connect_from: None, placing: None,
            search: String::new(), pan: egui::Vec2::ZERO, zoom: 1.0,
            drag_shape: None, drag_offset: egui::Vec2::ZERO, resizing: None,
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
        self.selected = None;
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
                        self.selected = None;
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
        if self.show_props && self.selected.is_some() {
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
        ui.horizontal(|ui| {
            match self.ribbon_tab.as_str() {
                "File" => {
                    if ui.button("🗎\nNew").clicked() { self.new_document(); }
                    if ui.button("🗁\nOpen").clicked() { self.open_dialog(); }
                    if ui.button("💾\nSave").clicked() { self.save_dialog(); }
                    if ui.button("🖼\nExport SVG").clicked() { self.export_svg_dialog(); }
                }
                "Insert" => {
                    if ui.button("🤖\nAI Diagram…").clicked() {
                        self.ai_modify = false;
                        self.ai_open = true;
                    }
                    if ui.button("✨\nAI Modify…").clicked() {
                        self.ai_modify = true;
                        self.ai_open = true;
                    }
                    if ui.button("⇥\nImport Text…").clicked() { self.import_open = true; }
                    if ui.button("⇤\nExport Mermaid…").clicked() {
                        self.export_text = textio::export_mermaid(&self.doc);
                        self.export_open = true;
                    }
                    ui.separator();
                    if ui.button("📄\nNew Page").clicked() {
                        let n = self.doc.pages.len() + 1;
                        self.doc.pages.push(model::Page::new(&format!("Page {n}")));
                        self.doc.current = self.doc.pages.len() - 1;
                    }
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
                        if ui.button("＋ Layer").clicked() {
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
                _ => {
                    // Home
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            if ui.selectable_label(self.tool == Tool::Pointer, "➤ Pointer").clicked() {
                                self.tool = Tool::Pointer;
                                self.connect_from = None;
                            }
                            if ui.selectable_label(self.tool == Tool::Connector, "↗ Connector").clicked() {
                                self.tool = Tool::Connector;
                            }
                        });
                        ui.label("Tools");
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            if ui.button("Duplicate").clicked() { self.duplicate_selected(); }
                            if ui.button("Delete").clicked() { self.delete_selected(); }
                        });
                        ui.label("Edit");
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            if ui.button("Bring to Front").clicked() { self.reorder_selected(true); }
                            if ui.button("Send to Back").clicked() { self.reorder_selected(false); }
                        });
                        ui.label("Arrange");
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label("Connector:");
                            let mut style = self.doc.page().connectors.last()
                                .map(|c| c.style.clone()).unwrap_or_else(|| "right_angle".into());
                            egui::ComboBox::from_id_salt("connstyle")
                                .selected_text(style.clone())
                                .show_ui(ui, |ui| {
                                    for s in ["straight", "right_angle", "curved"] {
                                        ui.selectable_value(&mut style, s.to_string(), s);
                                    }
                                });
                            self.pending_connector_style = style;
                        });
                        ui.label("Style for next connector");
                    });
                }
            }
        });
    }

    fn page_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let pages: Vec<String> = self.doc.pages.iter().map(|p| p.name.clone()).collect();
            for (i, name) in pages.iter().enumerate() {
                if ui.selectable_label(self.doc.current == i, name).clicked() {
                    self.doc.current = i;
                    self.selected = None;
                }
            }
            if ui.button("＋").clicked() {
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
        let (rect, response) = ui.allocate_exact_size(egui::vec2(88.0, 62.0), egui::Sense::click());
        let painter = ui.painter();
        if response.hovered() {
            painter.rect_filled(rect, 4.0, egui::Color32::from_rgb(0xDD, 0xE8, 0xF5));
        }
        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(rect.center().x, rect.min.y + 20.0), egui::vec2(46.0, 30.0));
        draw_master_icon(painter, master, icon_rect);
        painter.text(egui::pos2(rect.center().x, rect.max.y - 8.0),
                     egui::Align2::CENTER_CENTER, &master.name,
                     egui::FontId::proportional(9.5), ui.visuals().text_color());
        response.clicked()
    }

    fn props_pane(&mut self, ui: &mut egui::Ui) {
        let Some(sel) = self.selected.clone() else { return };
        ui.heading("Properties");
        let page = self.doc.page_mut();
        let Some(shape) = page.shapes.iter_mut().find(|s| s.id == sel) else { return };
        ui.label("Name");
        ui.text_edit_singleline(&mut shape.name);
        ui.label("Text");
        ui.text_edit_multiline(&mut shape.text);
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
        let page = self.doc.page();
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
            draw_connector(&painter, page, conn, to_screen);
        }
        // Shapes
        for shape in &page.shapes {
            if hidden.contains(&shape.layer) { continue; }
            let rect = shape_screen_rect(shape, origin, self.zoom);
            draw_shape(&painter, shape, rect, &self.masters);
            if self.selected.as_deref() == Some(shape.id.as_str()) {
                painter.rect_stroke(rect.expand(2.0), 0.0,
                    egui::Stroke::new(1.5, egui::Color32::from_rgb(0x1F, 0x6F, 0xD2)));
                let handle = egui::Rect::from_center_size(rect.max, egui::vec2(9.0, 9.0));
                painter.rect_filled(handle, 1.0, egui::Color32::WHITE);
                painter.rect_stroke(handle, 1.0,
                    egui::Stroke::new(1.0, egui::Color32::from_rgb(0x1F, 0x6F, 0xD2)));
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
        let to_doc = |p: egui::Pos2| egui::pos2((p.x - origin.x) / self.zoom, (p.y - origin.y) / self.zoom);
        if response.double_clicked() {
            if let Some(pos) = pointer {
                let doc_pos = to_doc(pos);
                if let Some(id) = self.hit_test(doc_pos) {
                    self.selected = Some(id.clone());
                    self.editing = Some(id);
                }
            }
        } else if response.drag_started() {
            if let Some(pos) = pointer {
                let doc_pos = to_doc(pos);
                if let Some(sel) = &self.selected {
                    if let Some(shape) = self.doc.page().shapes.iter().find(|s| &s.id == sel) {
                        let handle = egui::Rect::from_center_size(
                            shape_screen_rect(shape, origin, self.zoom).max, egui::vec2(12.0, 12.0));
                        if handle.contains(pos) {
                            self.resizing = Some(sel.clone());
                            return;
                        }
                    }
                }
                if let Some(id) = self.hit_test(doc_pos) {
                    self.selected = Some(id.clone());
                    if let Some(shape) = self.doc.page().shapes.iter().find(|s| s.id == id) {
                        self.drag_offset = doc_pos.to_vec2() - egui::vec2(shape.x, shape.y);
                    }
                    self.drag_shape = Some(id);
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
            } else if let Some(id) = self.drag_shape.clone() {
                if let Some(pos) = pointer {
                    let doc_pos = to_doc(pos);
                    if let Some(s) = self.doc.page_mut().shapes.iter_mut().find(|s| s.id == id) {
                        s.x = doc_pos.x - self.drag_offset.x;
                        s.y = doc_pos.y - self.drag_offset.y;
                    }
                }
            } else {
                self.pan += delta;
            }
        }
        if response.drag_stopped() {
            self.drag_shape = None;
            self.resizing = None;
        }
        if response.clicked() {
            if let Some(pos) = pointer {
                let doc_pos = to_doc(pos);
                if let Some(master) = self.placing.clone() {
                    self.place_master(&master, doc_pos);
                    self.placing = None;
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
                    self.selected = self.hit_test(doc_pos);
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
        if ui.ctx().input(|i| i.key_pressed(egui::Key::Escape)) {
            self.placing = None;
            self.connect_from = None;
            self.editing = None;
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
        self.selected = Some(shape.id);
        self.status = format!("Placed {}.", master.name);
    }

    fn delete_selected(&mut self) {
        let Some(sel) = self.selected.take() else { return };
        let page = self.doc.page_mut();
        page.shapes.retain(|s| s.id != sel);
        page.connectors.retain(|c| c.source_id != sel && c.target_id != sel);
        self.status = "Deleted.".into();
    }

    fn duplicate_selected(&mut self) {
        let Some(sel) = &self.selected else { return };
        if let Some(shape) = self.doc.page().shapes.iter().find(|s| &s.id == sel).cloned() {
            let mut copy = shape;
            copy.id = next_id("shape");
            copy.x += 24.0;
            copy.y += 24.0;
            self.doc.page_mut().shapes.push(copy.clone());
            self.selected = Some(copy.id);
        }
    }

    fn reorder_selected(&mut self, to_front: bool) {
        let Some(sel) = &self.selected else { return };
        let page = self.doc.page_mut();
        if let Some(i) = page.shapes.iter().position(|s| &s.id == sel) {
            let shape = page.shapes.remove(i);
            if to_front { page.shapes.push(shape); } else { page.shapes.insert(0, shape); }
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
                        self.selected = None;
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
                            self.selected = None;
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
    if let Some(art) = shape.svg_art() {
        for s in svg::render_svg(&art, rect) {
            painter.add(s);
        }
    } else {
        draw_shape_body(painter, shape, rect);
    }
    // Data-graphics callout (Phase 6 parity): extras["callout"]
    let mut label = shape.text.clone();
    if let Some(callout) = shape.extras.get("callout").and_then(|v| v.as_str()) {
        if !callout.is_empty() {
            label = format!("{label}\n{callout}");
        }
    }
    if !label.is_empty() && shape.kind != "svg" {
        draw_centered_text(painter, rect, &label, shape.font_size,
                           egui::Color32::BLACK);
    } else if !label.is_empty() {
        // SVG masters: label under the glyph, Visio-style.
        let under = egui::Rect::from_min_size(
            egui::pos2(rect.min.x - 12.0, rect.max.y + 1.0),
            egui::vec2(rect.width() + 24.0, 14.0));
        draw_centered_text(painter, under, &label, 9.5, egui::Color32::BLACK);
    }
}

fn draw_centered_text(painter: &egui::Painter, rect: egui::Rect, text: &str,
                      size: f32, color: egui::Color32) {
    let font = egui::FontId::proportional(size);
    let max_chars = ((rect.width() / (size * 0.52)) as usize).max(1);
    let mut lines: Vec<String> = Vec::new();
    for raw in text.lines() {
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
    let line_h = size * 1.25;
    let total = lines.len() as f32 * line_h;
    let mut y = rect.center().y - total / 2.0 + line_h / 2.0;
    for line in lines {
        painter.text(egui::pos2(rect.center().x, y), egui::Align2::CENTER_CENTER,
                     line, font.clone(), color);
        y += line_h;
    }
}

fn draw_shape_body(painter: &egui::Painter, shape: &Shape, rect: egui::Rect) {
    let fill = color(&shape.fill);
    let stroke = egui::Stroke::new(shape.line_width, color(&shape.stroke));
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
