//! vMAP-Studio 2.14 — Rust port.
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
            if ui.button("🖫 Save Map…").clicked() {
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
                ui.label(egui::RichText::new("vMAP-Studio 2.14").strong().size(15.0));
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
    // Headless check: `vmap-studio-rs --import-test <spreadsheet>` reads
    // chart data from an .xlsx/.ods/.csv file and prints it.
    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 3 && args[1] == "--import-test" {
        match diagram::read_spreadsheet(std::path::Path::new(&args[2])) {
            Ok((data, sheet)) => println!(
                "sheet={sheet} categories={:?} series={:?}", data.categories, data.series),
            Err(e) => {
                println!("ERROR: {e}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    // Headless check: `vmap-studio-rs --import-file-test <file>` imports
    // an SVG / VSDX / VSSX / AI / EPS / PDF file and prints the result.
    if args.len() >= 3 && args[1] == "--import-file-test" {
        let path = std::path::Path::new(&args[2]);
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let result = match ext.as_str() {
            "svg" => std::fs::read_to_string(path).map_err(|e| e.to_string())
                .and_then(|t| diagram::import::import_svg(&t, &name)),
            "vsdx" => std::fs::read(path).map_err(|e| e.to_string())
                .and_then(|b| diagram::import::import_vsdx(&b, &name)),
            "vssx" | "vssm" => std::fs::read(path).map_err(|e| e.to_string())
                .and_then(|b| diagram::import::import_stencil(&b, &name)),
            "ai" | "eps" | "pdf" => std::fs::read(path).map_err(|e| e.to_string())
                .and_then(|b| diagram::import::import_vector_bytes(&b, &name)),
            _ => Err(format!("unsupported ext .{ext}")),
        };
        match result {
            Ok(out) => {
                for p in &out.pages {
                    println!("page={:?} {}x{} shapes={} connectors={}",
                             p.name, p.width, p.height, p.shapes.len(), p.connectors.len());
                    for sh in &p.shapes {
                        println!("  shape {:?} kind={} at {:.0},{:.0} {}x{} text={:?}",
                                 sh.name, sh.kind, sh.x, sh.y, sh.width, sh.height, sh.text);
                    }
                }
                for r in &out.report { println!("report: {r}"); }
            }
            Err(e) => { println!("ERROR: {e}"); std::process::exit(1); }
        }
        return Ok(());
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_title("Drawing1 — vMAP-Studio 2.14"),
        ..Default::default()
    };
    eframe::run_native("vMAP-Studio 2.14", options, Box::new(|cc| {
        cc.egui_ctx.set_fonts(icon_fonts());
        Ok(Box::new(VmapApp::new()))
    }))
}

/// egui's bundled fonts lack most symbol/emoji glyphs, which made the
/// ribbon icons render as empty boxes. DejaVu Sans and Noto Sans
/// Symbols 2 are registered as fallback families so every icon glyph
/// resolves. The fonts travel with the repo base64-encoded (the GitHub
/// snapshot push is text-only) and are decoded once at startup.
fn icon_fonts() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    for (name, encoded) in [
        ("dejavu", include_str!("../assets/DejaVuSans.ttf.b64")),
        ("symbols2", include_str!("../assets/NotoSansSymbols2-Regular.ttf.b64")),
    ] {
        fonts.font_data.insert(
            name.to_owned(),
            egui::FontData::from_owned(base64_decode(encoded)),
        );
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            if let Some(entries) = fonts.families.get_mut(&family) {
                entries.push(name.to_owned());
            }
        }
    }
    fonts
}

fn base64_decode(text: &str) -> Vec<u8> {
    let mut table = [255u8; 256];
    for (i, c) in b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
        .iter().enumerate()
    {
        table[*c as usize] = i as u8;
    }
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u32;
    for byte in text.bytes() {
        let value = table[byte as usize];
        if value == 255 {
            continue;
        }
        buf = (buf << 6) | value as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    out
}
