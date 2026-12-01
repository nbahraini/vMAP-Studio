//! vMAP-Studio 2.0 — Rust port.
//!
//! Default UI mirrors Microsoft Visio (see the diagram editor): ribbon,
//! Shapes pane, rulers, page tabs, status bar. The mind-map editor is
//! the second mode.

mod diagram;
mod mindmap;

use diagram::DiagramApp;
use mindmap::MindmapApp;

#[derive(PartialEq)]
enum Mode {
    Diagram,
    MindMap,
}

struct VmapApp {
    mode: Mode,
    diagram: DiagramApp,
    mindmap: MindmapApp,
}

impl VmapApp {
    fn new() -> Self {
        VmapApp { mode: Mode::Diagram, diagram: DiagramApp::new(), mindmap: MindmapApp::new() }
    }

    fn mindmap_file_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button("🗎 New Map").clicked() {
                self.mindmap.doc = mindmap::MindDoc::new();
                self.mindmap.selected = Some(1);
                self.mindmap.status = "New mind map.".into();
            }
            if ui.button("🗁 Open Map…").clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("vMAP Mind Map", &["json"]).pick_file() {
                    match std::fs::read_to_string(&path)
                        .map_err(|e| e.to_string())
                        .and_then(|t| serde_json::from_str::<mindmap::MindDoc>(&t).map_err(|e| e.to_string())) {
                        Ok(doc) => {
                            self.mindmap.doc = doc;
                            self.mindmap.status = format!("Opened {}", path.display());
                        }
                        Err(e) => self.mindmap.status = format!("Open failed: {e}"),
                    }
                }
            }
            if ui.button("💾 Save Map…").clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .set_file_name("map.vmap.json")
                    .add_filter("vMAP Mind Map", &["json"]).save_file() {
                    match serde_json::to_string_pretty(&self.mindmap.doc) {
                        Ok(text) => match std::fs::write(&path, text) {
                            Ok(()) => self.mindmap.status = format!("Saved {}", path.display()),
                            Err(e) => self.mindmap.status = format!("Save failed: {e}"),
                        },
                        Err(e) => self.mindmap.status = format!("Save failed: {e}"),
                    }
                }
            }
        });
    }
}

impl eframe::App for VmapApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.set_visuals(egui::Visuals::light());
        egui::TopBottomPanel::top("appbar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("vMAP-Studio 2.0").strong().size(15.0));
                ui.separator();
                if ui.selectable_label(self.mode == Mode::Diagram, "▦ Diagram").clicked() {
                    self.mode = Mode::Diagram;
                }
                if ui.selectable_label(self.mode == Mode::MindMap, "✿ Mind Map").clicked() {
                    self.mode = Mode::MindMap;
                }
                if self.mode == Mode::MindMap {
                    ui.separator();
                    self.mindmap_file_bar(ui);
                }
            });
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            match self.mode {
                Mode::Diagram => self.diagram.ui(ui),
                Mode::MindMap => self.mindmap.ui(ui),
            }
        });
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_title("Drawing1 — vMAP-Studio 2.0"),
        ..Default::default()
    };
    eframe::run_native("vMAP-Studio 2.0", options, Box::new(|_cc| Ok(Box::new(VmapApp::new()))))
}
