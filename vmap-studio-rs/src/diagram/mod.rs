//! Diagram editor with a Visio-style chrome: ribbon (File / Home /
//! Insert / Design / View), left Shapes pane with search + categories,
//! rulers, page tabs and a status bar — the v2 default UI.

pub mod ai;
pub mod import;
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
    Draw,
    Erase,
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

pub struct CustomImport {
    path: String,
    name: String,
    columns: Vec<String>,
    rows: Vec<Vec<String>>,
    key_idx: usize,
}

pub struct DgConfig {
    shape_ids: Vec<String>,
    kind: String,
    field: String,
    icon: String,
}

pub struct Issue {
    pub page: usize,
    pub shape_id: String,
    pub rule: String,
    pub message: String,
}

impl Issue {
    fn key(&self) -> String {
        format!("{}|{}|{}|{}", self.rule, self.page, self.shape_id, self.message)
    }
}

#[derive(Clone)]
pub struct SpellIssue {
    pub word: String,
    pub page: usize,
    pub shape_id: String,
    pub suggestions: Vec<String>,
}

impl SpellIssue {
    fn cloned_issue(&self) -> Option<SpellIssue> {
        Some(self.clone())
    }
}

pub struct LookupState {
    pub kind: String,
    pub query: String,
    pub shape_id: Option<String>,
    pub word: String,
    pub busy: bool,
    pub lines: Vec<String>,
    pub choices: Vec<String>,
}

pub struct CommentEdit {
    pub shape_id: String,
    pub author: String,
    pub text: String,
}

pub fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.is_empty() { return b.len(); }
    if b.is_empty() { return a.len(); }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur: Vec<usize> = vec![0; b.len() + 1];
    for i in 1..=a.len() {
        cur[0] = i;
        for j in 1..=b.len() {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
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
    chart_editor: Option<ChartEditor>,
    backstage: Option<BackstageTab>,
    recents: Vec<RecentDoc>,
    current_path: Option<String>,
    template_search: String,
    template_cat: String,
    pinned_view: bool,
    feedback_text: String,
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
    ink_current: Option<Vec<egui::Pos2>>,
    pen_color: String,
    pen_width: f32,
    pen_highlighter: bool,
    ink_rx: Option<mpsc::Receiver<Result<String, String>>>,
    ink_busy: bool,
    ink_targets: Vec<String>,
    theme_idx: usize,
    theme_variant: usize,
    show_shape_data: bool,
    show_ext_data: bool,
    show_dg: bool,
    dg_position: String,
    active_source: Option<String>,
    custom_import: Option<CustomImport>,
    dg_config: Option<DgConfig>,
    sd_new_key: String,
    sd_new_val: String,
    show_issues: bool,
    issues: Vec<Issue>,
    val_text: bool,
    val_conn: bool,
    val_dup: bool,
    val_overlap: bool,
    dict: Option<std::collections::HashSet<String>>,
    fa_dict: Option<std::collections::HashSet<String>>,
    spell_issues: Vec<SpellIssue>,
    show_spelling: bool,
    spell_ignore: std::collections::HashSet<String>,
    lookup: Option<LookupState>,
    lookup_rx: Option<std::sync::mpsc::Receiver<(String, Result<Vec<String>, String>)>>,
    comment_edit: Option<CommentEdit>,
    show_comments: bool,
    show_report: bool,
    proof_lang: String,
    trans_queue: std::collections::VecDeque<String>,
    trans_lang: String,
    trans_rx: Option<std::sync::mpsc::Receiver<(String, Result<String, String>)>>,
    trans_busy: bool,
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
            pending_text_vertical: false, insert_n: 0, chart_editor: None,
            backstage: None, recents: load_recents(), current_path: None,
            template_search: String::new(), template_cat: "All".into(),
            pinned_view: false, feedback_text: String::new(),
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
            ink_current: None,
            pen_color: "#000000".into(),
            pen_width: 2.2,
            pen_highlighter: false,
            ink_rx: None, ink_busy: false, ink_targets: Vec::new(),
            theme_idx: 0, theme_variant: 0,
            show_shape_data: false, show_ext_data: false, show_dg: true,
            dg_position: "bottom".into(), active_source: None,
            custom_import: None, dg_config: None,
            sd_new_key: String::new(), sd_new_val: String::new(),
            show_issues: false, issues: Vec::new(),
            val_text: true, val_conn: true, val_dup: true, val_overlap: true,
            dict: None, fa_dict: None,
            spell_issues: Vec::new(), show_spelling: false,
            spell_ignore: Default::default(),
            lookup: None, lookup_rx: None,
            comment_edit: None, show_comments: false, show_report: false,
            proof_lang: "English (US)".into(),
            trans_queue: Default::default(), trans_lang: String::new(),
            trans_rx: None, trans_busy: false,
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
                    Ok(()) => {
                        self.status = format!("Saved {}", path.display());
                        self.current_path = Some(path.to_string_lossy().into_owned());
                        self.note_recent(&path);
                    }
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
            self.open_path(&path);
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

    // ------------------------------------------------------------ external import
    /// File-picker for one import kind, then imports the chosen file.
    pub fn import_dialog(&mut self, kind: &str) {
        let (title, filter_name, exts): (&str, &str, &[&str]) = match kind {
            "svg" => ("Import SVG", "SVG Vector", &["svg"]),
            "vsdx" => ("Import Visio Drawing", "Visio Drawing", &["vsdx"]),
            "stencil" => ("Import Visio Stencil / Shapes", "Visio Stencil", &["vssx", "vssm"]),
            "vsd" => ("Import Legacy Visio Drawing / Stencil", "Visio 2003-2010 (VSD, VSS, VST)", &["vsd", "vss", "vst"]),
            "vector" => ("Import AI / EPS / PDF Vector", "Vector (AI, EPS, PDF)", &["ai", "eps", "pdf"]),
            "dxf" => ("Import CAD Drawing", "CAD Drawing (DXF)", &["dxf"]),
            _ => ("Import File", "All Importable Files",
                  &["svg", "vsdx", "vssx", "vssm", "vsd", "vss", "vst", "ai", "eps", "pdf", "dxf"]),
        };
        if let Some(path) = rfd::FileDialog::new()
            .add_filter(filter_name, exts)
            .set_title(title)
            .pick_file()
        {
            self.apply_import(&path);
        }
    }

    /// Import any supported external file, dispatching on its extension.
    pub fn apply_import(&mut self, path: &std::path::Path) {
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "import".into());
        let result: Result<import::ImportOutcome, String> = match ext.as_str() {
            "dxf" => {
                match std::fs::read_to_string(path) {
                    Ok(text) => match dxf_to_svg(&text) {
                        Some((svg, w, h, count)) => {
                            self.backstage = None;
                            self.insert_svg_shape("CAD Drawing", svg, w, h, false, &name);
                            self.zoom = 0.0;
                            self.pan = egui::Vec2::ZERO;
                            self.status = format!("CAD drawing imported ({count} entities from DXF).");
                            return;
                        }
                        None => Err("no LINE / LWPOLYLINE / CIRCLE entities found in that DXF".into()),
                    },
                    Err(e) => Err(format!("could not open the file: {e}")),
                }
            }
            "vsd" | "vss" | "vst" => {
                match self.convert_vsd_via_libreoffice(path) {
                    Ok(svg_text) => {
                        let mut out = import::import_svg(&svg_text, &name);
                        if ext == "vss" {
                            if let Ok(o) = &mut out {
                                o.report.insert(0, "Legacy stencil (.vss) converted through \
                                    LibreOffice: its master shapes arrive as one vector sheet, \
                                    not as separate stencil masters. For separate masters, open \
                                    it in Visio and save as .vssx, then import that.".into());
                            }
                        }
                        out
                    }
                    Err(e) => Err(e),
                }
            }
            "svg" => {
                match std::fs::read_to_string(path) {
                    Ok(text) => import::import_svg(&text, &name),
                    Err(e) => Err(format!("could not open the file: {e}")),
                }
            }
            "vsdx" => {
                match std::fs::read(path) {
                    Ok(bytes) => import::import_vsdx(&bytes, &name),
                    Err(e) => Err(format!("could not open the file: {e}")),
                }
            }
            "vssx" | "vssm" => {
                match std::fs::read(path) {
                    Ok(bytes) => import::import_stencil(&bytes, &name),
                    Err(e) => Err(format!("could not open the file: {e}")),
                }
            }
            "ai" | "eps" | "pdf" => {
                match std::fs::read(path) {
                    Ok(bytes) => import::import_vector_bytes(&bytes, &name),
                    Err(e) => Err(format!("could not open the file: {e}")),
                }
            }
            _ => Err(format!("unsupported file type '.{ext}' — importable:                               SVG, VSDX, VSSX/VSSM, VSD/VSS/VST, AI, EPS, PDF, DXF")),
        };
        match result {
            Ok(outcome) => {
                self.backstage = None;
                let mut first_new_page: Option<usize> = None;
                let mut inserted_ids: Vec<String> = Vec::new();
                match outcome.mode {
                    import::ImportMode::AppendPages => {
                        for ip in outcome.pages {
                            let mut page = model::Page::new(&ip.name);
                            page.width = ip.width;
                            page.height = ip.height;
                            page.shapes = ip.shapes;
                            page.connectors = ip.connectors;
                            if first_new_page.is_none() {
                                first_new_page = Some(self.doc.pages.len());
                            }
                            self.doc.pages.push(page);
                        }
                        if let Some(i) = first_new_page { self.doc.current = i; }
                    }
                    import::ImportMode::InsertShapes => {
                        for ip in outcome.pages {
                            let spot = self.insert_spot();
                            for mut sh in ip.shapes {
                                sh.x += spot.x - ip.width / 2.0;
                                sh.y += spot.y - ip.height / 2.0;
                                inserted_ids.push(sh.id.clone());
                                self.doc.page_mut().shapes.push(sh);
                            }
                            for c in ip.connectors {
                                self.doc.page_mut().connectors.push(c);
                            }
                        }
                    }
                }
                if !inserted_ids.is_empty() { self.selection = inserted_ids; }
                // Imported pages: select everything on the page we land on.
                if self.selection.is_empty() {
                    self.selection = self.doc.page().shapes.iter()
                        .map(|s| s.id.clone()).collect();
                }
                // Show the imported content: fit the whole page to the
                // canvas (zoom <= 0 is the fit sentinel) and reset pan.
                self.zoom = 0.0;
                self.pan = egui::Vec2::ZERO;
                self.report = outcome.report;
                self.report_open = !self.report.is_empty();
                self.status = self.report.first().cloned()
                    .unwrap_or_else(|| "Import complete.".into());
            }
            Err(e) => {
                // Never fail silently in the status bar: close the
                // backstage and show the error in the report window.
                self.backstage = None;
                self.report = vec![format!("Import failed: {e}")];
                self.report_open = true;
                self.status = format!("Import failed: {e}");
            }
        }
    }

    /// Legacy binary .vsd has no native parser: convert it to SVG with
    /// a locally installed LibreOffice, then import the SVG.
    fn convert_vsd_via_libreoffice(&self, path: &std::path::Path)
            -> Result<String, String> {
        // Find LibreOffice: PATH first, then the standard install
        // locations. The Windows installer does NOT add soffice to PATH,
        // and it may live in Program Files (x86), a per-user install, or
        // under ProgramW6432 — check them all, preferring soffice.com
        // (the console build, which waits for the conversion to finish;
        // soffice.exe detaches and returns before the file exists).
        let mut candidates: Vec<String> = vec!["soffice".to_string()];
        if cfg!(windows) {
            for var in ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"] {
                if let Ok(base) = std::env::var(var) {
                    for exe in ["soffice.com", "soffice.exe"] {
                        candidates.push(format!(
                            "{base}\\LibreOffice\\program\\{exe}"));
                    }
                }
            }
            if let Ok(local) = std::env::var("LOCALAPPDATA") {
                for exe in ["soffice.com", "soffice.exe"] {
                    candidates.push(format!(
                        "{local}\\Programs\\LibreOffice\\program\\{exe}"));
                }
            }
        } else {
            candidates.push("/usr/bin/soffice".to_string());
            candidates.push("/opt/libreoffice/program/soffice".to_string());
            candidates.push("/snap/bin/libreoffice".to_string());
            candidates.push("libreoffice".to_string());
        }
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        let outdir = std::env::temp_dir().join(format!("vmap-vsd-{stamp}"));
        std::fs::create_dir_all(&outdir).map_err(|e| e.to_string())?;
        let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let svg_path = outdir.join(format!("{stem}.svg"));
        let mut last_err = String::new();
        let mut spawned_any = false;
        for cand in &candidates {
            if (cand.contains('\\') || cand.contains('/'))
                && !std::path::Path::new(cand).exists() { continue; }
            match std::process::Command::new(cand)
                .args(["--headless", "--convert-to", "svg", "--outdir"])
                .arg(&outdir).arg(path)
                .output()
            {
                Ok(out) => {
                    spawned_any = true;
                    // soffice.exe may return before writing; poll briefly.
                    for _ in 0..60 {
                        if svg_path.exists() { break; }
                        std::thread::sleep(std::time::Duration::from_millis(250));
                    }
                    if svg_path.exists() {
                        return std::fs::read_to_string(&svg_path)
                            .map_err(|e| e.to_string());
                    }
                    last_err = String::from_utf8_lossy(&out.stderr).into_owned();
                }
                Err(e) => { last_err = e.to_string(); }
            }
        }
        let ext = path.extension().map(|e| e.to_string_lossy().into_owned())
            .unwrap_or_else(|| "vsd".to_string());
        if !spawned_any {
            Err(format!("legacy .{ext} files are converted through LibreOffice, \
                         but LibreOffice was not found on this computer. \
                         Install it free from libreoffice.org and try again — \
                         or open the file in Visio and save it as .vsdx / .vssx, \
                         which vMAP-Studio imports natively."))
        } else {
            Err(format!("LibreOffice was found but the .{ext} conversion \
                          failed: {last_err}"))
        }
    }

    // ------------------------------------------------------------ main ui
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        self.poll_ai();
        self.poll_ink();
        self.poll_lookup();
        self.poll_trans();
        if self.backstage.is_some() {
            egui::CentralPanel::default().show_inside(ui, |ui| self.backstage_ui(ui));
            self.dialogs(ui.ctx());
            return;
        }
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
            for tab in ["File", "Home", "Insert", "Draw", "Design", "Data", "Process", "Review", "View"] {
                if ui.selectable_label(self.ribbon_tab == tab, tab).clicked() {
                    if tab == "File" {
                        self.backstage = Some(BackstageTab::Home);
                    } else {
                        self.ribbon_tab = tab.to_string();
                    }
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
                        ui.menu_button("▥\nChart \u{25be}", |ui| {
                            if ui.button("Column Chart").clicked() { self.insert_chart("column"); ui.close_menu(); }
                            if ui.button("Bar Chart").clicked() { self.insert_chart("bar"); ui.close_menu(); }
                            if ui.button("Line Chart").clicked() { self.insert_chart("line"); ui.close_menu(); }
                            if ui.button("Pie Chart").clicked() { self.insert_chart("pie"); ui.close_menu(); }
                            ui.separator();
                            if ui.button("From Spreadsheet...").clicked() { self.insert_chart_dialog(); ui.close_menu(); }
                            let chart_sel = self.selection.first()
                                .and_then(|id| self.doc.page().shapes.iter().find(|s| &s.id == id))
                                .map(|s| s.extras.get("chart").is_some()).unwrap_or(false);
                            if ui.add_enabled(chart_sel, egui::Button::new("Edit Chart Data...")).clicked() {
                                if let Some(id) = self.selection.first().cloned() { self.open_chart_editor(&id); }
                                ui.close_menu();
                            }
                        });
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
                    ribbon_group(ui, "Import", |ui| {
                        ui.menu_button("\u{21e9}\nImport \u{25be}", |ui| {
                            if ui.button("SVG Vector...").clicked() { self.import_dialog("svg"); ui.close_menu(); }
                            if ui.button("Visio Drawing (VSDX)...").clicked() { self.import_dialog("vsdx"); ui.close_menu(); }
                            if ui.button("Visio Shapes / Stencil (VSSX, VSSM)...").clicked() { self.import_dialog("stencil"); ui.close_menu(); }
                            if ui.button("Legacy Visio (VSD, VSS, VST)...").clicked() { self.import_dialog("vsd"); ui.close_menu(); }
                            if ui.button("AI / EPS / PDF Vector...").clicked() { self.import_dialog("vector"); ui.close_menu(); }
                            if ui.button("CAD Drawing (DXF)...").clicked() { self.import_dialog("dxf"); ui.close_menu(); }
                            ui.separator();
                            if ui.button("Any Importable File...").clicked() { self.import_dialog("any"); ui.close_menu(); }
                        });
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
                "Draw" => {
                    ribbon_group(ui, "Tools", |ui| {
                        ui.horizontal(|ui| {
                            if ui.add(egui::Button::new("\u{27a4}\nSelect")
                                .selected(self.tool == Tool::Pointer)).clicked() {
                                self.tool = Tool::Pointer;
                            }
                            if ui.add(egui::Button::new("\u{270e}\nDraw with Touch")
                                .selected(self.tool == Tool::Draw)).clicked() {
                                self.tool = Tool::Draw;
                            }
                            if ui.add(egui::Button::new("\u{232b}\nStroke Eraser")
                                .selected(self.tool == Tool::Erase)).clicked() {
                                self.tool = Tool::Erase;
                            }
                            if ui.add(egui::Button::new("\u{25cc}\nLasso Select")
                                .selected(self.tool == Tool::Pointer
                                          && self.select_mode == SelectMode::Lasso)).clicked() {
                                self.tool = Tool::Pointer;
                                self.select_mode = SelectMode::Lasso;
                            }
                        });
                    });
                    ribbon_group(ui, "Pens", |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                let rows: [[(&str, f32, bool); 7]; 2] = [
                                    [("#000000", 2.2, false), ("#e81123", 2.2, false),
                                     ("#2e75b6", 2.2, false), ("#548235", 2.2, false),
                                     ("#808080", 1.2, false), ("#ffff00", 10.0, true),
                                     ("#00ffff", 10.0, true)],
                                    [("#000000", 3.5, false), ("#e81123", 3.5, false),
                                     ("#2e75b6", 3.5, false), ("#548235", 3.5, false),
                                     ("#404040", 2.2, false), ("#00ff00", 10.0, true),
                                     ("#ff00ff", 10.0, true)],
                                ];
                                for row in rows {
                                    ui.horizontal(|ui| {
                                        for (hexv, w, hl) in row {
                                            let selected = self.pen_color == hexv
                                                && (self.pen_width - w).abs() < 0.01
                                                && self.pen_highlighter == hl;
                                            if pen_swatch(ui, hexv, w, hl, selected) {
                                                self.pen_color = hexv.to_string();
                                                self.pen_width = w;
                                                self.pen_highlighter = hl;
                                                self.tool = Tool::Draw;
                                            }
                                        }
                                    });
                                }
                            });
                            ui.vertical(|ui| {
                                ui.menu_button("\u{1f58c} Color \u{25be}", |ui| {
                                    if let Some(c) = color_grid(ui) {
                                        self.pen_color = c;
                                        self.tool = Tool::Draw;
                                        ui.close_menu();
                                    }
                                });
                                ui.menu_button("\u{2263} Thickness \u{25be}", |ui| {
                                    for (label, w, hl) in [
                                        ("Fine \u{2014} 1 pt", 1.0, false),
                                        ("Medium \u{2014} 2 pt", 2.2, false),
                                        ("Bold \u{2014} 3.5 pt", 3.5, false),
                                        ("Extra bold \u{2014} 5 pt", 5.0, false),
                                        ("Highlighter \u{2014} 10 pt", 10.0, true),
                                        ("Wide highlighter \u{2014} 14 pt", 14.0, true),
                                    ] {
                                        let sel = (self.pen_width - w).abs() < 0.01
                                            && self.pen_highlighter == hl;
                                        if ui.selectable_label(sel, label).clicked() {
                                            self.pen_width = w;
                                            self.pen_highlighter = hl;
                                            self.tool = Tool::Draw;
                                            ui.close_menu();
                                        }
                                    }
                                });
                            });
                        });
                    });
                    ribbon_group(ui, "Convert", |ui| {
                        let any_ink = self.doc.page().shapes.iter().any(|sh|
                            sh.kind == "ink" && self.selection.contains(&sh.id));
                        let label = if self.ink_busy { "Reading\u{2026}" } else { "Ink to Text" };
                        if ui.add_enabled(any_ink && !self.ink_busy,
                                          egui::Button::new(format!("\u{1f58a}\n{label}"))).clicked() {
                            self.ink_to_text();
                        }
                        if !any_ink {
                            ui.label(egui::RichText::new("select a stroke first").small().weak());
                        }
                    });
                }
                "Design" => {
                    ribbon_group(ui, "Page Setup", |ui| {
                        ui.horizontal(|ui| {
                            ui.menu_button("\u{1f5ce}\nOrientation \u{25be}", |ui| {
                                let (w, h) = (self.doc.page().width, self.doc.page().height);
                                if ui.selectable_label(h >= w, "Portrait").clicked() {
                                    if w > h {
                                        let pg = self.doc.page_mut();
                                        std::mem::swap(&mut pg.width, &mut pg.height);
                                    }
                                    ui.close_menu();
                                }
                                if ui.selectable_label(w >= h, "Landscape").clicked() {
                                    if h > w {
                                        let pg = self.doc.page_mut();
                                        std::mem::swap(&mut pg.width, &mut pg.height);
                                    }
                                    ui.close_menu();
                                }
                            });
                            ui.menu_button("\u{1f5ce}\nSize \u{25be}", |ui| {
                                let cur = (self.doc.page().width, self.doc.page().height);
                                for (name, w, h) in [
                                    ("A4 \u{2014} 1122 \u{00d7} 794", 1122.0, 794.0),
                                    ("A3 \u{2014} 1587 \u{00d7} 1122", 1587.0, 1122.0),
                                    ("A5 \u{2014} 794 \u{00d7} 559", 794.0, 559.0),
                                    ("Letter \u{2014} 1056 \u{00d7} 816", 1056.0, 816.0),
                                    ("Legal \u{2014} 1344 \u{00d7} 816", 1344.0, 816.0),
                                    ("Tabloid \u{2014} 1632 \u{00d7} 1056", 1632.0, 1056.0),
                                    ("Slide 16:9 \u{2014} 1280 \u{00d7} 720", 1280.0, 720.0),
                                    ("Square \u{2014} 900 \u{00d7} 900", 900.0, 900.0),
                                ] {
                                    let sel = (cur.0 - w).abs() < 1.0 && (cur.1 - h).abs() < 1.0;
                                    if ui.selectable_label(sel, name).clicked() {
                                        let pg = self.doc.page_mut();
                                        pg.width = w;
                                        pg.height = h;
                                        ui.close_menu();
                                    }
                                }
                            });
                            if ui.button("\u{1f5ce}\nAuto Size").clicked() {
                                self.auto_size_page();
                            }
                        });
                    });
                    ribbon_group(ui, "Themes", |ui| {
                        ui.horizontal(|ui| {
                            for (i, t) in THEMES.iter().enumerate() {
                                ui.vertical(|ui| {
                                    if theme_tile(ui, t, self.theme_idx == i) {
                                        self.apply_theme(i, 0);
                                    }
                                    ui.label(egui::RichText::new(t.name).small());
                                });
                            }
                        });
                    });
                    ribbon_group(ui, "Variants", |ui| {
                        ui.horizontal(|ui| {
                            for v in 0..4 {
                                ui.vertical(|ui| {
                                    if variant_tile(ui, &THEMES[self.theme_idx], v,
                                                    self.theme_variant == v) {
                                        self.apply_theme(self.theme_idx, v);
                                    }
                                    ui.label(egui::RichText::new(
                                        format!("Variant {}", v + 1)).small());
                                });
                            }
                        });
                    });
                    ribbon_group(ui, "Backgrounds", |ui| {
                        ui.horizontal(|ui| {
                            ui.menu_button("\u{1f5ce}\nBackgrounds \u{25be}", |ui| {
                                for (name, bg) in [
                                    ("None (white)", "#ffffff"),
                                    ("Light gray", "#f2f2f2"),
                                    ("Blue tint", "#eaf1fa"),
                                    ("Sand", "#fdf6e3"),
                                    ("Mint", "#eef7ee"),
                                    ("Dark", "#2b2b2b"),
                                ] {
                                    if ui.selectable_label(self.doc.page().bg == bg, name).clicked() {
                                        self.doc.page_mut().bg = bg.into();
                                        ui.close_menu();
                                    }
                                }
                                ui.separator();
                                ui.label("Custom:");
                                if let Some(c) = color_grid(ui) {
                                    self.doc.page_mut().bg = c;
                                    ui.close_menu();
                                }
                            });
                            ui.menu_button("\u{1f5ce}\nBorders & Titles \u{25be}", |ui| {
                                if ui.selectable_label(self.doc.page().border == 1, "Simple border").clicked() {
                                    self.doc.page_mut().border = 1;
                                    ui.close_menu();
                                }
                                if ui.selectable_label(self.doc.page().border == 2, "Double border").clicked() {
                                    self.doc.page_mut().border = 2;
                                    ui.close_menu();
                                }
                                if ui.selectable_label(self.doc.page().border == 0, "No border").clicked() {
                                    self.doc.page_mut().border = 0;
                                    ui.close_menu();
                                }
                                ui.separator();
                                if ui.selectable_label(self.doc.page().title_block == 1, "Title block \u{2014} bottom").clicked() {
                                    self.doc.page_mut().title_block = 1;
                                    ui.close_menu();
                                }
                                if ui.selectable_label(self.doc.page().title_block == 2, "Title block \u{2014} top").clicked() {
                                    self.doc.page_mut().title_block = 2;
                                    ui.close_menu();
                                }
                                if ui.selectable_label(self.doc.page().title_block == 0, "No title block").clicked() {
                                    self.doc.page_mut().title_block = 0;
                                    ui.close_menu();
                                }
                            });
                        });
                    });
                    ribbon_group(ui, "Layout", |ui| {
                        ui.horizontal(|ui| {
                            ui.menu_button("\u{1f5ce}\nRe-Layout Page \u{25be}", |ui| {
                                if ui.button("Hierarchical \u{2014} top to bottom").clicked() {
                                    self.relayout("hier_down");
                                    ui.close_menu();
                                }
                                if ui.button("Hierarchical \u{2014} left to right").clicked() {
                                    self.relayout("hier_right");
                                    ui.close_menu();
                                }
                                if ui.button("Circular").clicked() {
                                    self.relayout("circle");
                                    ui.close_menu();
                                }
                                if ui.button("Grid").clicked() {
                                    self.relayout("grid");
                                    ui.close_menu();
                                }
                            });
                            ui.menu_button("\u{1f5ce}\nConnectors \u{25be}", |ui| {
                                for (name, style) in [
                                    ("Right-angle", "right_angle"),
                                    ("Straight", "straight"),
                                    ("Curved", "curved"),
                                ] {
                                    if ui.selectable_label(
                                        self.pending_connector_style == style, name).clicked() {
                                        self.pending_connector_style = style.into();
                                        for c in &mut self.doc.page_mut().connectors {
                                            c.style = style.into();
                                        }
                                        self.status = format!("Connector style: {name}.");
                                        ui.close_menu();
                                    }
                                }
                            });
                        });
                    });
                    ribbon_group(ui, "Layers", |ui| {
                        ui.vertical(|ui| {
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
                    });
                }
                "Data" => {
                    ribbon_group(ui, "External Data", |ui| {
                        ui.horizontal(|ui| {
                            if ui.button("\u{1f5ce}\nQuick Import").clicked() {
                                self.quick_import_data();
                            }
                            if ui.button("\u{1f5ce}\nCustom Import").clicked() {
                                self.custom_import_start();
                            }
                            ui.menu_button("\u{1f5ce}\nRefresh All \u{25be}", |ui| {
                                if ui.button("Refresh All").clicked() {
                                    self.refresh_all_data();
                                    ui.close_menu();
                                }
                                if ui.button("Remove all data sources").clicked() {
                                    self.set_data_sources(Vec::new());
                                    self.active_source = None;
                                    self.status = "Data sources removed (shape data kept).".into();
                                    ui.close_menu();
                                }
                            });
                        });
                    });
                    ribbon_group(ui, "Data Graphics", |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    for (kind, label) in [
                                        ("none", "None"), ("databar", "Data Bar"),
                                        ("callout", "Callout"), ("colorby", "Color By"),
                                        ("phone", "Phone"), ("mail", "Mail"),
                                    ] {
                                        ui.vertical(|ui| {
                                            if dg_tile(ui, kind) {
                                                self.dg_gallery_clicked(kind);
                                            }
                                            ui.label(egui::RichText::new(label).small());
                                        });
                                    }
                                });
                            });
                            ui.vertical(|ui| {
                                ui.menu_button("Position \u{25be}", |ui| {
                                    for pos in ["top", "bottom", "left", "right"] {
                                        if ui.selectable_label(
                                            self.dg_position == pos, pos).clicked() {
                                            self.dg_position = pos.into();
                                            ui.close_menu();
                                        }
                                    }
                                });
                                if ui.button("Configure").clicked() {
                                    self.dg_configure_clicked();
                                }
                                if ui.button("Auto Space").clicked() {
                                    self.auto_space_selected();
                                }
                            });
                        });
                    });
                    ribbon_group(ui, "Display Data", |ui| {
                        ui.menu_button("\u{1f5ce}\nInsert Legend \u{25be}", |ui| {
                            if ui.button("Color-by legend").clicked() {
                                self.insert_legend("colorby");
                                ui.close_menu();
                            }
                            if ui.button("Data summary").clicked() {
                                self.insert_legend("summary");
                                ui.close_menu();
                            }
                        });
                    });
                    ribbon_group(ui, "Show/Hide", |ui| {
                        ui.vertical(|ui| {
                            ui.checkbox(&mut self.show_shape_data, "Shape Data Window");
                            ui.checkbox(&mut self.show_ext_data, "External Data Window");
                            ui.checkbox(&mut self.show_dg, "Data Graphic Fields");
                        });
                    });
                    ribbon_group(ui, "Advanced Data Linking", |ui| {
                        ui.horizontal(|ui| {
                            let has_src = !self.data_sources().is_empty();
                            if ui.add_enabled(has_src,
                                              egui::Button::new("\u{1f5ce}\nLink Data")).clicked() {
                                self.link_data_clicked();
                            }
                            ui.menu_button("\u{1f5ce}\nAdvanced Data Graphics \u{25be}", |ui| {
                                if ui.button("Data bars \u{2014} all linked shapes").clicked() {
                                    self.dg_apply_all("databar");
                                    ui.close_menu();
                                }
                                if ui.button("Color by key \u{2014} all linked shapes").clicked() {
                                    self.dg_apply_all("colorby");
                                    ui.close_menu();
                                }
                                if ui.button("Callouts \u{2014} all linked shapes").clicked() {
                                    self.dg_apply_all("callout");
                                    ui.close_menu();
                                }
                                ui.separator();
                                if ui.button("Remove all data graphics").clicked() {
                                    self.dg_remove_all();
                                    ui.close_menu();
                                }
                            });
                        });
                    });
                }
                "Process" => {
                    ribbon_group(ui, "Subprocess", |ui| {
                        ui.horizontal(|ui| {
                            if ui.button("\u{1f5ce}\nCreate New").clicked() {
                                self.subprocess_create_new();
                            }
                            ui.menu_button("\u{1f5ce}\nLink to Existing \u{25be}", |ui| {
                                let cur = self.doc.current;
                                let others: Vec<(usize, String)> = self.doc.pages
                                    .iter().enumerate()
                                    .filter(|(i, _)| *i != cur)
                                    .map(|(i, p)| (i, p.name.clone())).collect();
                                if others.is_empty() {
                                    ui.label("No other pages yet.");
                                }
                                for (idx, name) in others {
                                    if ui.button(&name).clicked() {
                                        let at = self.insert_spot();
                                        self.insert_subprocess_shape(idx, at, 170.0, 70.0);
                                        self.status = format!(
                                            "Subprocess shape linked to '{name}'. Double-click it to open the page.");
                                        ui.close_menu();
                                    }
                                }
                            });
                            if ui.button("\u{1f5ce}\nCreate from Selection").clicked() {
                                self.subprocess_create_from_selection();
                            }
                        });
                    });
                    ribbon_group(ui, "Diagram Validation", |ui| {
                        ui.horizontal(|ui| {
                            ui.menu_button("\u{2713}\nCheck Diagram \u{25be}", |ui| {
                                if ui.button("Check Diagram").clicked() {
                                    self.check_diagram();
                                    ui.close_menu();
                                }
                                ui.separator();
                                ui.label("Rules:");
                                ui.checkbox(&mut self.val_text, "Shapes without text");
                                ui.checkbox(&mut self.val_conn, "Unconnected shapes");
                                ui.checkbox(&mut self.val_dup, "Duplicate text");
                                ui.checkbox(&mut self.val_overlap, "Overlapping shapes");
                            });
                            ui.menu_button("Ignore This Issue \u{25be}", |ui| {
                                if self.issues.is_empty() {
                                    ui.label("No issues — run Check Diagram first.");
                                }
                                let keys: Vec<(String, String)> = self.issues.iter()
                                    .take(12)
                                    .map(|i| (i.key(), i.message.clone())).collect();
                                for (key, msg) in keys {
                                    if ui.button(&msg).clicked() {
                                        self.ignore_issue(&key);
                                        ui.close_menu();
                                    }
                                }
                            });
                            ui.checkbox(&mut self.show_issues, "Issues Window");
                        });
                    });
                    ribbon_group(ui, "SharePoint Workflow", |ui| {
                        ui.horizontal(|ui| {
                            if ui.button("\u{1f5ce}\nImport").clicked() {
                                self.workflow_import();
                            }
                            if ui.button("\u{1f5ce}\nExport").clicked() {
                                self.workflow_export();
                            }
                            if ui.button("\u{1f5ce}\nStage Outline").clicked() {
                                self.stage_outline();
                            }
                            if ui.button("\u{1f5ce}\nCreate Workflow").clicked() {
                                self.workflow_create();
                            }
                        });
                    });
                }
                "Review" => {
                    ribbon_group(ui, "Proofing", |ui| {
                        ui.horizontal(|ui| {
                            if ui.button("abc\nSpelling").clicked() {
                                self.spell_check();
                            }
                            if ui.button("\u{1f5ce}\nThesaurus").clicked() {
                                self.start_lookup("thesaurus");
                            }
                        });
                    });
                    ribbon_group(ui, "Insights", |ui| {
                        if ui.button("\u{1f5ce}\nSmart Lookup").clicked() {
                            self.start_lookup("smart");
                        }
                    });
                    ribbon_group(ui, "Accessibility", |ui| {
                        if ui.button("\u{1f5ce}\nCheck Accessibility").clicked() {
                            self.check_accessibility();
                        }
                    });
                    ribbon_group(ui, "Language", |ui| {
                        ui.menu_button("\u{1f5ce}\nLanguage \u{25be}", |ui| {
                            ui.label("Proofing language:");
                            for lang in ["English (US)", "Deutsch", "Fran\u{e7}ais",
                                         "\u{641}\u{627}\u{631}\u{633}\u{6cc}"] {
                                if ui.selectable_label(self.proof_lang == lang, lang)
                                    .clicked() {
                                    self.proof_lang = lang.into();
                                    ui.close_menu();
                                }
                            }
                            ui.separator();
                            ui.label("Translate selection to:");
                            for lang in ["English", "Persian", "German", "French",
                                         "Arabic"] {
                                if ui.button(lang).clicked() {
                                    self.translate_selection(lang);
                                    ui.close_menu();
                                }
                            }
                        });
                    });
                    ribbon_group(ui, "Comments", |ui| {
                        ui.horizontal(|ui| {
                            if ui.button("\u{1f5ce}\nNew Comment").clicked() {
                                if let Some(id) = self.selection.first().cloned() {
                                    self.comment_edit = Some(CommentEdit {
                                        shape_id: id, author: "Hassan".into(),
                                        text: String::new(),
                                    });
                                } else {
                                    self.status = "Select a shape to comment on.".into();
                                }
                            }
                            ui.menu_button("Comments Pane \u{25be}", |ui| {
                                if ui.button(if self.show_comments {
                                    "Hide Comments Pane"
                                } else {
                                    "Show Comments Pane"
                                }).clicked() {
                                    self.show_comments = !self.show_comments;
                                    ui.close_menu();
                                }
                                if ui.button("Delete all comments").clicked() {
                                    for page in &mut self.doc.pages {
                                        for sh in &mut page.shapes {
                                            sh.extras.as_object_mut()
                                                .map(|o| o.remove("comments"));
                                        }
                                    }
                                    self.status = "All comments deleted.".into();
                                    ui.close_menu();
                                }
                            });
                        });
                    });
                    ribbon_group(ui, "Reports", |ui| {
                        if ui.button("\u{1f5ce}\nShape Reports").clicked() {
                            self.show_report = !self.show_report;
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
        let mut open_chart_editor = false;
        ui.label("Name");
        ui.text_edit_singleline(&mut shape.name);
        ui.label("Text");
        ui.text_edit_multiline(&mut shape.text);
        if shape.extras.get("chart").is_some() {
            let kind = ex_str(shape, "chart_type").unwrap_or("column").to_string();
            let (nc, ns) = chart_data_of(shape)
                .map(|d| (d.categories.len(), d.series.len())).unwrap_or((0, 0));
            ui.label(format!("Chart ({kind}): {nc} categories, {ns} series. The data is embedded in the shape."));
            if ui.button("Edit Chart Data...").clicked() {
                open_chart_editor = true;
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
        if open_chart_editor {
            self.open_chart_editor(&sel);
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
        painter.rect_filled(page_rect, 0.0, color(&page.bg));
        if page.border > 0 || page.title_block > 0 {
            let inset = 22.0 * self.zoom;
            let inner = page_rect.shrink(inset);
            let frame_col = egui::Color32::from_rgb(0x59, 0x59, 0x59);
            if page.border >= 1 {
                painter.rect_stroke(inner, 0.0, egui::Stroke::new(1.4, frame_col));
            }
            if page.border >= 2 {
                painter.rect_stroke(inner.shrink(7.0 * self.zoom), 0.0,
                                    egui::Stroke::new(0.8, frame_col));
            }
            if page.title_block > 0 {
                let band_h = 46.0 * self.zoom;
                let band = if page.title_block == 1 {
                    egui::Rect::from_min_max(
                        egui::pos2(inner.min.x, inner.max.y - band_h), inner.max)
                } else {
                    egui::Rect::from_min_max(
                        inner.min, egui::pos2(inner.max.x, inner.min.y + band_h))
                };
                painter.rect_filled(band, 0.0,
                    egui::Color32::from_rgb(0xF2, 0xF2, 0xF2));
                painter.rect_stroke(band, 0.0, egui::Stroke::new(1.0, frame_col));
                let fs = (12.0 * self.zoom).clamp(8.0, 22.0);
                painter.text(egui::pos2(band.min.x + 10.0, band.center().y),
                             egui::Align2::LEFT_CENTER, &self.doc.title,
                             egui::FontId::proportional(fs),
                             egui::Color32::from_rgb(0x33, 0x33, 0x33));
                painter.text(egui::pos2(band.max.x - 10.0, band.center().y),
                             egui::Align2::RIGHT_CENTER, &page.name,
                             egui::FontId::proportional(fs),
                             egui::Color32::from_rgb(0x33, 0x33, 0x33));
            }
        }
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
            } else if shape.kind == "ink" {
                draw_ink_shape(&painter, shape, origin, self.zoom);
            } else if ex_str(shape, "field").is_some() {
                let mut s = shape.clone();
                s.text = self.field_value(ex_str(shape, "field").unwrap_or(""));
                draw_shape(&painter, &s, rect, &self.masters);
            } else {
                draw_shape(&painter, shape, rect, &self.masters);
                if shape.extras.get("chart").is_some() {
                    if let Some(d) = chart_data_of(shape) {
                        draw_chart_labels(&painter, rect, &d,
                                          ex_str(shape, "chart_type").unwrap_or("column"));
                    }
                }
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
        for sh in &page.shapes {
            if sh.extras.get("subprocess_page").is_some()
                && !hidden.contains(&sh.layer) {
                let rect = shape_screen_rect(sh, origin, self.zoom);
                let bar = egui::Color32::from_rgb(0xBF, 0x8F, 0x00);
                for bx in [rect.min.x + 9.0 * self.zoom, rect.max.x - 9.0 * self.zoom] {
                    painter.line_segment(
                        [egui::pos2(bx, rect.min.y + 3.0),
                         egui::pos2(bx, rect.max.y - 3.0)],
                        egui::Stroke::new(1.4, bar));
                }
            }
        }
        for sh in &page.shapes {
            let comments = Self::shape_comments(sh);
            if !comments.is_empty() && !hidden.contains(&sh.layer) {
                let rect = shape_screen_rect(sh, origin, self.zoom);
                let badge = egui::Rect::from_min_size(
                    egui::pos2(rect.min.x + 2.0, rect.min.y + 2.0),
                    egui::vec2(20.0, 15.0));
                painter.rect_filled(badge, 3.0,
                    egui::Color32::from_rgb(0xFF, 0xD9, 0x66));
                painter.rect_stroke(badge, 3.0, egui::Stroke::new(
                    0.8, egui::Color32::from_rgb(0xB7, 0x95, 0x0B)));
                painter.text(badge.center(), egui::Align2::CENTER_CENTER,
                             format!("{}", comments.len()),
                             egui::FontId::proportional(9.0),
                             egui::Color32::from_rgb(0x33, 0x33, 0x33));
            }
        }
        if self.show_dg {
            let mut maxima: std::collections::HashMap<String, f32> =
                std::collections::HashMap::new();
            for sh in &page.shapes {
                if let Some(dg) = sh.extras.get("dg") {
                    if dg.get("type").and_then(|v| v.as_str()) == Some("databar") {
                        let f = dg.get("field").and_then(|v| v.as_str())
                            .unwrap_or("").to_string();
                        let v = Self::shape_data_map(sh).get(&f)
                            .and_then(|x| x.parse::<f32>().ok()).unwrap_or(0.0);
                        let e = maxima.entry(f).or_insert(0.0);
                        if v > *e { *e = v; }
                    }
                }
            }
            for sh in &page.shapes {
                let Some(dg) = sh.extras.get("dg") else { continue };
                if hidden.contains(&sh.layer) { continue; }
                let dtype = dg.get("type").and_then(|v| v.as_str())
                    .unwrap_or("").to_string();
                let dfield = dg.get("field").and_then(|v| v.as_str())
                    .unwrap_or("").to_string();
                let data = Self::shape_data_map(sh);
                let value = data.get(&dfield).cloned().unwrap_or_default();
                let rect = shape_screen_rect(sh, origin, self.zoom);
                match dtype.as_str() {
                    "databar" => {
                        let max = maxima.get(&dfield).copied().unwrap_or(0.0);
                        let v = value.parse::<f32>().unwrap_or(0.0);
                        let frac = if max > 0.0 { (v / max).clamp(0.0, 1.0) } else { 0.0 };
                        let track = egui::Rect::from_min_size(
                            egui::pos2(rect.min.x, rect.max.y + 3.0 * self.zoom),
                            egui::vec2(rect.width(), 7.0 * self.zoom));
                        painter.rect_filled(track, 2.0,
                            egui::Color32::from_rgb(0xDD, 0xDD, 0xDD));
                        let fillr = egui::Rect::from_min_size(
                            track.min, egui::vec2(track.width() * frac, track.height()));
                        painter.rect_filled(fillr, 2.0,
                            egui::Color32::from_rgb(0x2E, 0x75, 0xB6));
                        painter.text(
                            egui::pos2(rect.min.x, track.max.y + 2.0),
                            egui::Align2::LEFT_TOP,
                            format!("{dfield}: {value}"),
                            egui::FontId::proportional(9.5),
                            egui::Color32::from_rgb(0x33, 0x33, 0x33));
                    }
                    "colorby" => {
                        if !value.is_empty() {
                            let col = color(category_color(&value));
                            let fill = egui::Color32::from_rgba_unmultiplied(
                                col.r(), col.g(), col.b(), 70);
                            painter.rect_filled(rect, 0.0, fill);
                            painter.rect_stroke(rect, 0.0,
                                egui::Stroke::new(1.8, col));
                        }
                    }
                    "callout" => {
                        if !dfield.is_empty() {
                            let text = format!("{dfield}: {value}");
                            let w = (text.len() as f32 * 5.6 + 12.0)
                                .min(240.0);
                            let h = 17.0;
                            let c = match self.dg_position.as_str() {
                                "top" => egui::pos2(rect.center().x - w / 2.0,
                                                    rect.min.y - h - 4.0),
                                "left" => egui::pos2(rect.min.x - w - 4.0,
                                                     rect.center().y - h / 2.0),
                                "right" => egui::pos2(rect.max.x + 4.0,
                                                      rect.center().y - h / 2.0),
                                _ => egui::pos2(rect.center().x - w / 2.0,
                                                rect.max.y + 4.0),
                            };
                            let boxr = egui::Rect::from_min_size(c, egui::vec2(w, h));
                            painter.rect_filled(boxr, 3.0, egui::Color32::WHITE);
                            painter.rect_stroke(boxr, 3.0, egui::Stroke::new(
                                0.9, egui::Color32::from_rgb(0x80, 0x80, 0x80)));
                            painter.text(boxr.center(), egui::Align2::CENTER_CENTER,
                                         &text, egui::FontId::proportional(9.5),
                                         egui::Color32::from_rgb(0x33, 0x33, 0x33));
                        }
                    }
                    "icon" => {
                        let icon = dg.get("icon").and_then(|v| v.as_str())
                            .unwrap_or("phone");
                        let glyph = if icon == "mail" { "\u{2709}" } else { "\u{260e}" };
                        let center = egui::pos2(rect.max.x - 2.0, rect.min.y + 2.0);
                        painter.circle_filled(center, 10.0,
                            egui::Color32::from_rgb(0x2E, 0x75, 0xB6));
                        painter.text(center, egui::Align2::CENTER_CENTER, glyph,
                                     egui::FontId::proportional(11.0),
                                     egui::Color32::WHITE);
                    }
                    _ => {}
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
        if let Some(pts) = &self.ink_current {
            if pts.len() > 1 {
                let mut col = color(&self.pen_color);
                if self.pen_highlighter {
                    col = egui::Color32::from_rgba_unmultiplied(
                        col.r(), col.g(), col.b(), 110);
                }
                let screen: Vec<egui::Pos2> = pts.iter()
                    .map(|p| origin + p.to_vec2() * self.zoom).collect();
                painter.add(egui::Shape::line(screen,
                    egui::Stroke::new((self.pen_width * self.zoom).max(1.0), col)));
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
                        if shape.extras.get("subprocess_page").is_some() {
                            self.goto_subprocess(&shape);
                            handled = true;
                        } else if shape.extras.get("chart").is_some() {
                            self.open_chart_editor(&id);
                            handled = true;
                        } else if let Some(path) = ex_str(&shape, "object_path").map(|v| v.to_string()) {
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
                if self.tool == Tool::Draw {
                    self.ink_current = Some(vec![doc_pos]);
                    return;
                }
                if self.tool == Tool::Erase {
                    self.erase_ink_at(doc_pos);
                    return;
                }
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
            if self.tool == Tool::Draw {
                if let Some(pos) = pointer {
                    let dp = to_doc(pos);
                    if let Some(pts) = &mut self.ink_current {
                        if pts.last().map(|l| l.distance(dp) > 1.5).unwrap_or(true) {
                            pts.push(dp);
                        }
                    }
                }
            } else if self.tool == Tool::Erase {
                if let Some(pos) = pointer {
                    self.erase_ink_at(to_doc(pos));
                }
            } else if let Some(id) = self.resizing.clone() {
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
            if self.tool == Tool::Draw {
                if let Some(pts) = self.ink_current.take() {
                    self.finish_ink(pts);
                }
            }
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
                if self.tool == Tool::Erase {
                    self.erase_ink_at(doc_pos);
                } else if let Some(master) = self.placing.clone() {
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

    // ------------------------------------------------------------ ink
    fn finish_ink(&mut self, pts: Vec<egui::Pos2>) {
        if pts.is_empty() { return; }
        let (mut minx, mut miny, mut maxx, mut maxy) =
            (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for pt in &pts {
            minx = minx.min(pt.x); miny = miny.min(pt.y);
            maxx = maxx.max(pt.x); maxy = maxy.max(pt.y);
        }
        let pad = self.pen_width / 2.0 + 1.0;
        minx -= pad; miny -= pad; maxx += pad; maxy += pad;
        let mut shape = Shape::new(next_id("ink"), "ink", minx, miny,
                                   (maxx - minx).max(2.0), (maxy - miny).max(2.0));
        shape.fill = "none".into();
        shape.stroke = "none".into();
        let rel: Vec<serde_json::Value> = pts.iter()
            .map(|pt| serde_json::json!([(pt.x - minx) as f64, (pt.y - miny) as f64]))
            .collect();
        set_ex(&mut shape, "points", serde_json::Value::Array(rel));
        set_ex(&mut shape, "ink_color", serde_json::json!(self.pen_color));
        set_ex(&mut shape, "ink_width", serde_json::json!(self.pen_width));
        set_ex(&mut shape, "highlighter", serde_json::json!(self.pen_highlighter));
        let id = shape.id.clone();
        self.doc.page_mut().shapes.push(shape);
        self.selection = vec![id];
        self.status = "Ink stroke added.".into();
    }

    fn erase_ink_at(&mut self, doc_pos: egui::Pos2) {
        let page = self.doc.page();
        let mut doomed: Vec<String> = Vec::new();
        for sh in &page.shapes {
            if sh.kind != "ink" { continue; }
            let rel = ink_rel_points(sh);
            let tol = ink_width_of(sh) / 2.0 + 5.0;
            let origin = egui::pos2(sh.x, sh.y);
            let hit = rel.windows(2).any(|w| seg_dist(doc_pos,
                        origin + w[0].to_vec2(), origin + w[1].to_vec2()) <= tol)
                || (rel.len() == 1
                    && doc_pos.distance(origin + rel[0].to_vec2()) <= tol);
            if hit { doomed.push(sh.id.clone()); }
        }
        if !doomed.is_empty() {
            let n = doomed.len();
            self.doc.page_mut().shapes.retain(|sh| !doomed.contains(&sh.id));
            self.selection.retain(|id| !doomed.contains(id));
            self.status = format!("Erased {n} ink stroke(s).");
        }
    }

    fn ink_to_text(&mut self) {
        let targets: Vec<Shape> = self.doc.page().shapes.iter()
            .filter(|sh| sh.kind == "ink" && self.selection.contains(&sh.id))
            .cloned().collect();
        if targets.is_empty() {
            self.report = vec!["Select an ink stroke first (click it with the Select tool), then use Ink to Text.".into()];
            self.report_open = true;
            return;
        }
        if self.ai_key.trim().is_empty() {
            self.report = vec!["Ink to Text reads handwriting with Gemini, and no Gemini API key is set. Open Insert \u{2192} AI Diagram once and paste your key there (or set GEMINI_API_KEY), then try again.".into()];
            self.report_open = true;
            return;
        }
        let (mut minx, mut miny, mut maxx, mut maxy) =
            (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for sh in &targets {
            minx = minx.min(sh.x); miny = miny.min(sh.y);
            maxx = maxx.max(sh.x + sh.width); maxy = maxy.max(sh.y + sh.height);
        }
        let pad = 14.0f32;
        let wdoc = (maxx - minx) + pad * 2.0;
        let hdoc = (maxy - miny) + pad * 2.0;
        let scale = (420.0 / hdoc).clamp(1.0, 6.0).min(1100.0 / wdoc.max(1.0));
        let iw = (wdoc * scale).ceil().max(8.0) as u32;
        let ih = (hdoc * scale).ceil().max(8.0) as u32;
        let mut img = image::RgbImage::from_pixel(iw, ih, image::Rgb([255, 255, 255]));
        for sh in &targets {
            let rel = ink_rel_points(sh);
            let r = ((ink_width_of(sh) * scale) / 2.0).max(1.4);
            let abs: Vec<(f32, f32)> = rel.iter()
                .map(|pt| ((sh.x + pt.x - minx + pad) * scale,
                           (sh.y + pt.y - miny + pad) * scale))
                .collect();
            for w in abs.windows(2) {
                stamp_segment(&mut img, w[0], w[1], r);
            }
            if abs.len() == 1 {
                stamp_circle(&mut img, abs[0].0, abs[0].1, r);
            }
        }
        let mut png: Vec<u8> = Vec::new();
        let rendered = image::DynamicImage::ImageRgb8(img)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png);
        if rendered.is_err() {
            self.report = vec!["Could not render the ink for recognition.".into()];
            self.report_open = true;
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.ink_rx = Some(rx);
        self.ink_busy = true;
        self.ink_targets = targets.iter().map(|sh| sh.id.clone()).collect();
        let key = self.ai_key.clone();
        std::thread::spawn(move || {
            let _ = tx.send(ai::recognize_ink(&ai::b64_encode(&png), &key,
                                              ai::DEFAULT_MODEL));
        });
        self.status = "Reading handwriting with Gemini\u{2026}".into();
    }

    fn poll_ink(&mut self) {
        let result = match &self.ink_rx {
            Some(rx) => rx.try_recv().ok(),
            None => None,
        };
        let result = match result {
            Some(r) => r,
            None => return,
        };
        self.ink_busy = false;
        self.ink_rx = None;
        match result {
            Ok(text) => {
                let text = text.trim().to_string();
                if text.is_empty() {
                    self.report = vec!["Gemini could not read any text in that ink.".into()];
                    self.report_open = true;
                    return;
                }
                let (mut minx, mut miny, mut maxx, mut maxy) =
                    (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
                let mut found = false;
                for sh in &self.doc.page().shapes {
                    if self.ink_targets.contains(&sh.id) {
                        found = true;
                        minx = minx.min(sh.x); miny = miny.min(sh.y);
                        maxx = maxx.max(sh.x + sh.width);
                        maxy = maxy.max(sh.y + sh.height);
                    }
                }
                if !found { return; }
                let doomed = self.ink_targets.clone();
                self.doc.page_mut().shapes.retain(|sh| !doomed.contains(&sh.id));
                let mut shape = Shape::new(next_id("shape"), "text", minx, miny,
                                           (maxx - minx).max(30.0), (maxy - miny).max(14.0));
                shape.text = text.clone();
                shape.fill = "none".into();
                shape.stroke = "none".into();
                shape.font_size = ((maxy - miny) * 0.6).clamp(10.0, 64.0);
                let id = shape.id.clone();
                self.doc.page_mut().shapes.push(shape);
                self.selection = vec![id];
                self.status = format!("Ink to text: {text}");
            }
            Err(e) => {
                self.report = vec![e];
                self.report_open = true;
            }
        }
    }

    // ------------------------------------------------------------ design
    fn apply_theme(&mut self, idx: usize, variant: usize) {
        let theme = &THEMES[idx];
        self.theme_idx = idx;
        self.theme_variant = variant;
        let acc: Vec<String> = (0..4)
            .map(|k| theme.accents[(k + variant) % 4].to_string()).collect();
        self.default_fill = theme.fill.into();
        self.default_stroke = acc[0].clone();
        let mut slot_counter = 0usize;
        for page in &mut self.doc.pages {
            page.bg = theme.bg.into();
            for sh in &mut page.shapes {
                if matches!(sh.kind.as_str(), "image" | "svg" | "ink" | "text") {
                    continue;
                }
                if sh.extras.get("chart").is_some() { continue; }
                let slot = match sh.extras.get("theme_slot")
                    .and_then(|v| v.as_u64()) {
                    Some(v) => (v as usize) % 4,
                    None => {
                        if sh.fill == "none" || sh.fill.is_empty() { continue; }
                        let v = slot_counter % 4;
                        slot_counter += 1;
                        set_ex(sh, "theme_slot", serde_json::json!(v));
                        v
                    }
                };
                sh.fill = acc[slot].clone();
                sh.stroke = theme.stroke.into();
            }
        }
        self.status = format!("Theme '{}' variant {} applied.",
                              theme.name, variant + 1);
    }

    fn auto_size_page(&mut self) {
        if self.doc.page().shapes.is_empty() {
            self.status = "Auto Size: the page is empty.".into();
            return;
        }
        let (mut minx, mut miny, mut maxx, mut maxy) =
            (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for sh in &self.doc.page().shapes {
            minx = minx.min(sh.x); miny = miny.min(sh.y);
            maxx = maxx.max(sh.x + sh.width); maxy = maxy.max(sh.y + sh.height);
        }
        let margin = 40.0f32;
        let (dx, dy) = (margin - minx, margin - miny);
        let page = self.doc.page_mut();
        for sh in &mut page.shapes {
            sh.x += dx;
            sh.y += dy;
        }
        page.width = (maxx - minx + margin * 2.0).max(200.0);
        page.height = (maxy - miny + margin * 2.0).max(200.0);
        self.zoom = 0.0;
        self.pan = egui::Vec2::ZERO;
        self.status = "Page auto-sized to fit its shapes.".into();
    }

    fn relayout(&mut self, mode: &str) {
        let page = self.doc.page().clone();
        if page.shapes.is_empty() {
            self.status = "Re-Layout: the page is empty.".into();
            return;
        }
        let mut pos: std::collections::HashMap<String, (f32, f32)> =
            std::collections::HashMap::new();
        match mode {
            "grid" => {
                let n = page.shapes.len();
                let cols = ((n as f32).sqrt().ceil() as usize).max(1);
                let cw = page.shapes.iter().map(|sh| sh.width)
                    .fold(0.0f32, f32::max) + 50.0;
                let ch = page.shapes.iter().map(|sh| sh.height)
                    .fold(0.0f32, f32::max) + 50.0;
                for (i, sh) in page.shapes.iter().enumerate() {
                    pos.insert(sh.id.clone(),
                               (50.0 + (i % cols) as f32 * cw,
                                50.0 + (i / cols) as f32 * ch));
                }
            }
            "circle" => {
                let cx = page.width / 2.0;
                let cy = page.height / 2.0;
                let r = ((page.width.min(page.height) / 2.0) - 130.0).max(140.0);
                let n = page.shapes.len();
                for (i, sh) in page.shapes.iter().enumerate() {
                    let a = (i as f32 / n as f32) * std::f32::consts::TAU
                        - std::f32::consts::FRAC_PI_2;
                    pos.insert(sh.id.clone(),
                               (cx + r * a.cos() - sh.width / 2.0,
                                cy + r * a.sin() - sh.height / 2.0));
                }
            }
            _ => {
                // Hierarchical: level = longest connector path from a root.
                let mut level: std::collections::HashMap<String, usize> =
                    page.shapes.iter().map(|sh| (sh.id.clone(), 0usize)).collect();
                for _ in 0..page.shapes.len() {
                    for c in &page.connectors {
                        let lt = level.get(&c.source_id).copied().unwrap_or(0) + 1;
                        let cur = level.get(&c.target_id).copied().unwrap_or(0);
                        if lt > cur {
                            level.insert(c.target_id.clone(), lt);
                        }
                    }
                }
                let max_level = level.values().copied().max().unwrap_or(0);
                if mode == "hier_right" {
                    let mut x = 60.0f32;
                    for lv in 0..=max_level {
                        let group: Vec<&Shape> = page.shapes.iter()
                            .filter(|sh| level.get(&sh.id).copied().unwrap_or(0) == lv)
                            .collect();
                        if group.is_empty() { continue; }
                        let colw = group.iter().map(|sh| sh.width)
                            .fold(0.0f32, f32::max);
                        let total_h: f32 = group.iter().map(|sh| sh.height).sum::<f32>()
                            + (group.len().saturating_sub(1) as f32) * 50.0;
                        let mut y = ((page.height - total_h) / 2.0).max(40.0);
                        for sh in &group {
                            pos.insert(sh.id.clone(),
                                       (x + (colw - sh.width) / 2.0, y));
                            y += sh.height + 50.0;
                        }
                        x += colw + 90.0;
                    }
                } else {
                    let mut y = 60.0f32;
                    for lv in 0..=max_level {
                        let group: Vec<&Shape> = page.shapes.iter()
                            .filter(|sh| level.get(&sh.id).copied().unwrap_or(0) == lv)
                            .collect();
                        if group.is_empty() { continue; }
                        let rowh = group.iter().map(|sh| sh.height)
                            .fold(0.0f32, f32::max);
                        let total_w: f32 = group.iter().map(|sh| sh.width).sum::<f32>()
                            + (group.len().saturating_sub(1) as f32) * 50.0;
                        let mut x = ((page.width - total_w) / 2.0).max(40.0);
                        for sh in &group {
                            pos.insert(sh.id.clone(),
                                       (x, y + (rowh - sh.height) / 2.0));
                            x += sh.width + 50.0;
                        }
                        y += rowh + 80.0;
                    }
                }
            }
        }
        let page = self.doc.page_mut();
        for sh in &mut page.shapes {
            if let Some((x, y)) = pos.get(&sh.id) {
                sh.x = *x;
                sh.y = *y;
            }
        }
        self.selection = self.doc.page().shapes.iter()
            .map(|sh| sh.id.clone()).collect();
        self.zoom = 0.0;
        self.pan = egui::Vec2::ZERO;
        self.status = "Page re-laid out.".into();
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

    // ------------------------------------------------------------ data linking
    fn data_sources(&self) -> Vec<DataSource> {
        self.doc.datasets.get("sources")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default()
    }

    fn set_data_sources(&mut self, sources: Vec<DataSource>) {
        let mut root = if self.doc.datasets.is_object() {
            self.doc.datasets.clone()
        } else {
            serde_json::json!({})
        };
        root["sources"] = serde_json::to_value(&sources).unwrap_or_default();
        self.doc.datasets = root;
    }

    fn active_source(&self) -> Option<DataSource> {
        let sources = self.data_sources();
        if let Some(id) = &self.active_source {
            if let Some(src) = sources.iter().find(|x| &x.id == id) {
                return Some(src.clone());
            }
        }
        sources.into_iter().next()
    }

    fn add_data_source(&mut self, path: &std::path::Path, key_idx: usize,
                       name: String) -> Result<usize, String> {
        let (headers, rows, _sheet) = read_table(path)?;
        if key_idx >= headers.len() {
            return Err("Key column is out of range.".into());
        }
        let key = headers[key_idx].clone();
        let maps: Vec<std::collections::BTreeMap<String, String>> = rows.iter()
            .map(|r| headers.iter().enumerate()
                .map(|(i, h)| (h.clone(), r.get(i).cloned().unwrap_or_default()))
                .collect())
            .collect();
        let n = maps.len();
        let src = DataSource {
            id: next_id("ds"), name, path: path.to_string_lossy().into_owned(),
            key, columns: headers, rows: maps,
        };
        self.active_source = Some(src.id.clone());
        let mut sources = self.data_sources();
        sources.push(src);
        self.set_data_sources(sources);
        Ok(n)
    }

    fn quick_import_data(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Data files", &["xlsx", "xlsm", "ods", "csv", "tsv"])
            .set_title("Quick Import Data").pick_file() else { return };
        let name = path.file_stem().map(|x| x.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Data".into());
        match self.add_data_source(&path, 0, name) {
            Ok(n) => {
                let linked = self.link_shapes_to_active(true);
                self.show_ext_data = true;
                self.status = format!(
                    "Imported {n} data row(s); auto-linked {linked} shape(s) by the key column.");
            }
            Err(e) => {
                self.report = vec![format!("Data import failed: {e}")];
                self.report_open = true;
            }
        }
    }

    fn custom_import_start(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Data files", &["xlsx", "xlsm", "ods", "csv", "tsv"])
            .set_title("Custom Import Data").pick_file() else { return };
        match read_table(&path) {
            Ok((headers, rows, _)) => {
                let name = path.file_stem()
                    .map(|x| x.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "Data".into());
                self.custom_import = Some(CustomImport {
                    path: path.to_string_lossy().into_owned(),
                    name, columns: headers, rows, key_idx: 0,
                });
            }
            Err(e) => {
                self.report = vec![format!("Data import failed: {e}")];
                self.report_open = true;
            }
        }
    }

    /// Link shapes to rows of the active source by matching shape text
    /// (or an existing data field) against the key column. With
    /// `all` = false only the current selection is considered.
    fn link_shapes_to_active(&mut self, all: bool) -> usize {
        let Some(src) = self.active_source() else { return 0 };
        let by_key: std::collections::HashMap<String, usize> = src.rows.iter()
            .enumerate()
            .filter_map(|(i, r)| r.get(&src.key).map(|k| (k.trim().to_lowercase(), i)))
            .collect();
        let ids: Vec<String> = if all {
            self.doc.page().shapes.iter().map(|sh| sh.id.clone()).collect()
        } else {
            self.selection.clone()
        };
        let mut linked = 0;
        for id in ids {
            let Some(sh) = self.doc.page_mut().shapes.iter_mut().find(|x| x.id == id)
                else { continue };
            let probe = if sh.text.trim().is_empty() {
                ex_str(sh, "data_key").unwrap_or("").to_string()
            } else {
                sh.text.trim().to_string()
            };
            if let Some(&ri) = by_key.get(&probe.to_lowercase()) {
                let row = src.rows[ri].clone();
                set_ex(sh, "data", serde_json::to_value(&row).unwrap_or_default());
                set_ex(sh, "data_key",
                       serde_json::json!(row.get(&src.key).cloned().unwrap_or_default()));
                set_ex(sh, "data_source", serde_json::json!(src.id));
                linked += 1;
            }
        }
        linked
    }

    fn link_data_clicked(&mut self) {
        if self.data_sources().is_empty() {
            self.report = vec!["No data source yet — use Quick Import or Custom Import first.".into()];
            self.report_open = true;
            return;
        }
        let all = self.selection.is_empty();
        let n = self.link_shapes_to_active(all);
        self.status = if n > 0 {
            format!("Linked {n} shape(s) to data rows.")
        } else {
            "No shapes matched the key column — shape text must equal a key value.".into()
        };
    }

    fn refresh_all_data(&mut self) {
        let sources = self.data_sources();
        if sources.is_empty() {
            self.report = vec!["No data sources to refresh.".into()];
            self.report_open = true;
            return;
        }
        let mut report: Vec<String> = Vec::new();
        let mut fresh: Vec<DataSource> = Vec::new();
        for mut src in sources {
            if src.path.is_empty() {
                report.push(format!("{}: no file path stored, skipped.", src.name));
                fresh.push(src);
                continue;
            }
            match read_table(std::path::Path::new(&src.path)) {
                Ok((headers, rows, _)) => {
                    src.columns = headers.clone();
                    src.rows = rows.iter().map(|r| headers.iter().enumerate()
                        .map(|(i, h)| (h.clone(), r.get(i).cloned().unwrap_or_default()))
                        .collect()).collect();
                    report.push(format!("{}: re-read {} row(s).", src.name, src.rows.len()));
                }
                Err(e) => report.push(format!("{}: refresh failed — {e}", src.name)),
            }
            fresh.push(src);
        }
        self.set_data_sources(fresh);
        // push refreshed rows into linked shapes
        let mut updated = 0;
        let sources = self.data_sources();
        for page in &mut self.doc.pages {
            for sh in &mut page.shapes {
                let (Some(key), Some(sid)) = (
                    ex_str(sh, "data_key").map(|v| v.to_string()),
                    ex_str(sh, "data_source").map(|v| v.to_string()),
                ) else { continue };
                if let Some(src) = sources.iter().find(|x| x.id == sid) {
                    if let Some(row) = src.rows.iter()
                        .find(|r| r.get(&src.key).map(|k| k == &key).unwrap_or(false)) {
                        set_ex(sh, "data",
                               serde_json::to_value(row).unwrap_or_default());
                        updated += 1;
                    }
                }
            }
        }
        report.push(format!("Updated data on {updated} linked shape(s)."));
        self.report = report;
        self.report_open = true;
    }

    fn auto_space_selected(&mut self) {
        let mut ids: Vec<String> = if self.selection.is_empty() {
            self.doc.page().shapes.iter().map(|sh| sh.id.clone()).collect()
        } else {
            self.selection.clone()
        };
        if ids.len() < 2 {
            self.status = "Auto Space needs at least two shapes.".into();
            return;
        }
        let page = self.doc.page_mut();
        ids.sort_by(|a, b| {
            let ya = page.shapes.iter().find(|x| &x.id == a).map(|x| x.y).unwrap_or(0.0);
            let yb = page.shapes.iter().find(|x| &x.id == b).map(|x| x.y).unwrap_or(0.0);
            ya.partial_cmp(&yb).unwrap_or(std::cmp::Ordering::Equal)
        });
        let mut floor = f32::MIN;
        for id in &ids {
            if let Some(sh) = page.shapes.iter_mut().find(|x| &x.id == id) {
                if sh.y < floor {
                    sh.y = floor;
                }
                floor = sh.y + sh.height + 24.0;
            }
        }
        self.status = "Auto Space: shapes spread with a 24 pt gap.".into();
    }

    fn shape_data_map(shape: &Shape) -> std::collections::BTreeMap<String, String> {
        shape.extras.get("data")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default()
    }

    fn apply_dg(&mut self, cfg: &DgConfig) {
        for id in &cfg.shape_ids {
            if let Some(sh) = self.doc.page_mut().shapes.iter_mut()
                .find(|x| &x.id == id) {
                if cfg.kind == "none" {
                    sh.extras.as_object_mut().map(|o| o.remove("dg"));
                } else {
                    set_ex(sh, "dg", serde_json::json!({
                        "type": cfg.kind, "field": cfg.field, "icon": cfg.icon,
                    }));
                }
            }
        }
        self.status = "Data graphic applied.".into();
    }

    fn insert_legend(&mut self, kind: &str) {
        let at = self.insert_spot();
        if kind == "summary" {
            let sources = self.data_sources();
            if sources.is_empty() {
                self.report = vec!["No data sources to summarize — import data first.".into()];
                self.report_open = true;
                return;
            }
            let mut text = String::from("Data summary\n");
            for src in &sources {
                text.push_str(&format!("\n{} — {} rows, key: {}",
                                       src.name, src.rows.len(), src.key));
            }
            let mut sh = Shape::new(next_id("shape"), "text",
                                    at.x - 130.0, at.y - 60.0, 260.0, 120.0);
            sh.text = text;
            sh.fill = "#f2f2f2".into();
            sh.stroke = "#808080".into();
            let id = sh.id.clone();
            self.doc.page_mut().shapes.push(sh);
            self.selection = vec![id];
            self.status = "Data summary legend inserted.".into();
            return;
        }
        // color-by legend: categories of the first colorby field in use
        let mut field: Option<String> = None;
        let mut cats: Vec<String> = Vec::new();
        for page in &self.doc.pages {
            for sh in &page.shapes {
                if let Some(dg) = sh.extras.get("dg") {
                    if dg.get("type").and_then(|v| v.as_str()) == Some("colorby") {
                        let f = dg.get("field").and_then(|v| v.as_str())
                            .unwrap_or("").to_string();
                        if field.is_none() { field = Some(f.clone()); }
                        if field.as_deref() == Some(f.as_str()) {
                            let val = Self::shape_data_map(sh)
                                .get(&f).cloned().unwrap_or_default();
                            if !val.is_empty() && !cats.contains(&val) {
                                cats.push(val);
                            }
                        }
                    }
                }
            }
        }
        let Some(field) = field else {
            self.report = vec!["No color-by data graphic in this document yet — apply one from the Data tab gallery first.".into()];
            self.report_open = true;
            return;
        };
        if cats.is_empty() {
            self.report = vec!["The color-by shapes carry no data values yet.".into()];
            self.report_open = true;
            return;
        }
        cats.sort();
        let gid = next_id("legend");
        let mut made: Vec<String> = Vec::new();
        let mut title = Shape::new(next_id("shape"), "text",
                                   at.x - 110.0, at.y - 20.0, 220.0, 24.0);
        title.text = format!("Legend — {field}");
        title.fill = "none".into();
        title.stroke = "none".into();
        title.group_id = gid.clone();
        made.push(title.id.clone());
        self.doc.page_mut().shapes.push(title);
        for (i, cat) in cats.iter().enumerate() {
            let y = at.y + 12.0 + i as f32 * 30.0;
            let mut chip = Shape::new(next_id("shape"), "rect",
                                      at.x - 110.0, y, 26.0, 20.0);
            chip.fill = category_color(cat).to_string();
            chip.stroke = "#666666".into();
            chip.group_id = gid.clone();
            made.push(chip.id.clone());
            self.doc.page_mut().shapes.push(chip);
            let mut label = Shape::new(next_id("shape"), "text",
                                       at.x - 76.0, y, 180.0, 20.0);
            label.text = cat.clone();
            label.fill = "none".into();
            label.stroke = "none".into();
            label.group_id = gid.clone();
            made.push(label.id.clone());
            self.doc.page_mut().shapes.push(label);
        }
        self.selection = made;
        self.status = "Legend inserted.".into();
    }

    fn dg_fields_available(&self, ids: &[String]) -> Vec<String> {
        let mut fields: Vec<String> = Vec::new();
        for page in &self.doc.pages {
            for sh in &page.shapes {
                if ids.contains(&sh.id) {
                    for k in Self::shape_data_map(sh).keys() {
                        if !fields.contains(k) { fields.push(k.clone()); }
                    }
                }
            }
        }
        if fields.is_empty() {
            if let Some(src) = self.active_source() {
                fields = src.columns.clone();
            }
        }
        fields
    }

    fn dg_gallery_clicked(&mut self, kind: &str) {
        if self.selection.is_empty() {
            self.status = "Select shape(s) first, then pick a data graphic.".into();
            return;
        }
        if kind == "none" {
            let cfg = DgConfig { shape_ids: self.selection.clone(),
                                 kind: "none".into(), field: String::new(),
                                 icon: String::new() };
            self.apply_dg(&cfg);
            return;
        }
        if kind == "phone" || kind == "mail" {
            let fields = self.dg_fields_available(&self.selection.clone());
            let cfg = DgConfig {
                shape_ids: self.selection.clone(), kind: "icon".into(),
                field: fields.into_iter().next().unwrap_or_default(),
                icon: kind.into(),
            };
            self.apply_dg(&cfg);
            return;
        }
        let fields = self.dg_fields_available(&self.selection.clone());
        self.dg_config = Some(DgConfig {
            shape_ids: self.selection.clone(), kind: kind.into(),
            field: fields.into_iter().next().unwrap_or_default(),
            icon: String::new(),
        });
    }

    fn dg_configure_clicked(&mut self) {
        if self.selection.is_empty() {
            self.status = "Select a shape to configure its data graphic.".into();
            return;
        }
        let mut cfg = DgConfig { shape_ids: self.selection.clone(),
                                 kind: "callout".into(), field: String::new(),
                                 icon: String::new() };
        if let Some(sh) = self.doc.page().shapes.iter()
            .find(|x| self.selection.contains(&x.id)) {
            if let Some(dg) = sh.extras.get("dg") {
                cfg.kind = dg.get("type").and_then(|v| v.as_str())
                    .unwrap_or("callout").to_string();
                cfg.field = dg.get("field").and_then(|v| v.as_str())
                    .unwrap_or("").to_string();
                cfg.icon = dg.get("icon").and_then(|v| v.as_str())
                    .unwrap_or("").to_string();
            }
        }
        if cfg.field.is_empty() {
            let fields = self.dg_fields_available(&self.selection.clone());
            cfg.field = fields.into_iter().next().unwrap_or_default();
        }
        self.dg_config = Some(cfg);
    }

    fn dg_apply_all(&mut self, kind: &str) {
        let Some(src) = self.active_source() else {
            self.report = vec!["No data source yet — import data first.".into()];
            self.report_open = true;
            return;
        };
        let field = if kind == "databar" {
            // first numeric column of the source
            let mut found = src.key.clone();
            for col in &src.columns {
                if src.rows.iter().filter_map(|r| r.get(col))
                    .filter(|v| !v.is_empty())
                    .all(|v| v.parse::<f64>().is_ok())
                    && src.rows.iter().any(|r| r.get(col).map(|v| !v.is_empty()).unwrap_or(false)) {
                    found = col.clone();
                    break;
                }
            }
            found
        } else {
            src.key.clone()
        };
        let ids: Vec<String> = self.doc.page().shapes.iter()
            .filter(|sh| sh.extras.get("data").is_some())
            .map(|sh| sh.id.clone()).collect();
        if ids.is_empty() {
            self.status = "No linked shapes on this page yet — use Link Data first.".into();
            return;
        }
        let cfg = DgConfig { shape_ids: ids, kind: kind.into(), field,
                             icon: String::new() };
        self.apply_dg(&cfg);
    }

    fn dg_remove_all(&mut self) {
        for page in &mut self.doc.pages {
            for sh in &mut page.shapes {
                sh.extras.as_object_mut().map(|o| o.remove("dg"));
            }
        }
        self.status = "All data graphics removed.".into();
    }

    // ------------------------------------------------------------ process tab
    fn unique_page_name(&self, base: &str) -> String {
        if !self.doc.pages.iter().any(|p| p.name == base) {
            return base.to_string();
        }
        let mut n = 2;
        loop {
            let cand = format!("{base} {n}");
            if !self.doc.pages.iter().any(|p| p.name == cand) { return cand; }
            n += 1;
        }
    }

    fn insert_subprocess_shape(&mut self, page_idx: usize, at: egui::Pos2,
                               w: f32, h: f32) {
        let name = self.doc.pages[page_idx].name.clone();
        let mut sh = Shape::new(next_id("shape"), "rect",
                                at.x - w / 2.0, at.y - h / 2.0, w, h);
        sh.text = name.clone();
        sh.fill = "#FFF2CC".into();
        sh.stroke = "#BF8F00".into();
        set_ex(&mut sh, "subprocess_page",
               serde_json::json!({"page": page_idx, "name": name}));
        let id = sh.id.clone();
        self.doc.page_mut().shapes.push(sh);
        self.selection = vec![id];
    }

    fn subprocess_create_new(&mut self) {
        let name = self.unique_page_name("Subprocess");
        self.doc.pages.push(model::Page::new(&name));
        let idx = self.doc.pages.len() - 1;
        let at = self.insert_spot();
        self.insert_subprocess_shape(idx, at, 170.0, 70.0);
        self.status = format!(
            "New page '{name}' created. Double-click the subprocess shape to open it.");
    }

    fn subprocess_create_from_selection(&mut self) {
        let sel: Vec<String> = self.selection.iter()
            .filter(|id| self.doc.page().shapes.iter()
                .any(|sh| &sh.id == *id && sh.kind != "connector"))
            .cloned().collect();
        if sel.is_empty() {
            self.status = "Select shape(s) first to create a subprocess from them.".into();
            return;
        }
        let page = self.doc.page();
        let mut minx = f32::MAX; let mut miny = f32::MAX;
        let mut maxx = f32::MIN; let mut maxy = f32::MIN;
        for sh in page.shapes.iter().filter(|sh| sel.contains(&sh.id)) {
            minx = minx.min(sh.x); miny = miny.min(sh.y);
            maxx = maxx.max(sh.x + sh.width); maxy = maxy.max(sh.y + sh.height);
        }
        let name = self.unique_page_name("Subprocess");
        let mut new_page = model::Page::new(&name);
        let cur = self.doc.current;
        let old = &mut self.doc.pages[cur];
        let mut kept_shapes = Vec::new();
        for sh in old.shapes.drain(..) {
            if sel.contains(&sh.id) { new_page.shapes.push(sh); }
            else { kept_shapes.push(sh); }
        }
        old.shapes = kept_shapes;
        let mut kept_conns = Vec::new();
        for c in old.connectors.drain(..) {
            if sel.contains(&c.source_id) && sel.contains(&c.target_id) {
                new_page.connectors.push(c);
            } else {
                kept_conns.push(c);
            }
        }
        old.connectors = kept_conns;
        self.doc.pages.push(new_page);
        let idx = self.doc.pages.len() - 1;
        let center = egui::pos2((minx + maxx) / 2.0, (miny + maxy) / 2.0);
        let w = (maxx - minx).max(120.0);
        let h = (maxy - miny).max(60.0);
        self.insert_subprocess_shape(idx, center, w, h);
        self.status = format!(
            "Moved {} shape(s) to page '{name}'. Double-click the subprocess shape to open it.",
            sel.len());
    }

    fn goto_subprocess(&mut self, shape: &Shape) {
        let Some(info) = shape.extras.get("subprocess_page") else { return };
        let name = info.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let idx = info.get("page").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
        let target = if idx < self.doc.pages.len()
            && self.doc.pages[idx].name == name {
            Some(idx)
        } else {
            self.doc.pages.iter().position(|p| p.name == name)
        };
        if let Some(t) = target {
            self.doc.current = t;
            self.selection.clear();
            self.zoom = 0.0;
            self.status = format!("Opened subprocess page '{name}'.");
        } else {
            self.status = format!("Subprocess page '{name}' no longer exists.");
        }
    }

    fn ignored_issue_keys(&self) -> std::collections::HashSet<String> {
        self.doc.data_graphics.get("ignored_issues")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string()))
                .collect())
            .unwrap_or_default()
    }

    fn ignore_issue(&mut self, key: &str) {
        let mut root = if self.doc.data_graphics.is_object() {
            self.doc.data_graphics.clone()
        } else {
            serde_json::json!({})
        };
        let mut arr: Vec<String> = root.get("ignored_issues")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string()))
                .collect())
            .unwrap_or_default();
        if !arr.iter().any(|k| k == key) {
            arr.push(key.to_string());
        }
        root["ignored_issues"] = serde_json::json!(arr);
        self.doc.data_graphics = root;
        self.issues.retain(|i| i.key() != key);
        self.status = "Issue ignored.".into();
    }

    fn check_diagram(&mut self) {
        let ignored = self.ignored_issue_keys();
        let mut issues: Vec<Issue> = Vec::new();
        for (pi, page) in self.doc.pages.iter().enumerate() {
            if page.shapes.is_empty() {
                issues.push(Issue { page: pi, shape_id: String::new(),
                    rule: "empty-page".into(),
                    message: format!("Page '{}' is empty", page.name) });
                continue;
            }
            let connected: std::collections::HashSet<&str> = page.connectors.iter()
                .flat_map(|c| [c.source_id.as_str(), c.target_id.as_str()])
                .collect();
            let mut seen_text: std::collections::HashMap<String, String> =
                std::collections::HashMap::new();
            for sh in &page.shapes {
                let text = sh.text.trim();
                if self.val_text && !matches!(sh.kind.as_str(),
                                             "text" | "ink" | "image" | "connector")
                    && text.is_empty() {
                    issues.push(Issue { page: pi, shape_id: sh.id.clone(),
                        rule: "no-text".into(),
                        message: format!("{} shape has no text",
                                         if sh.name.is_empty() { sh.kind.clone() } else { sh.name.clone() }) });
                }
                if self.val_conn && !page.connectors.is_empty()
                    && !matches!(sh.kind.as_str(), "text" | "ink" | "image" | "connector")
                    && !connected.contains(sh.id.as_str()) {
                    issues.push(Issue { page: pi, shape_id: sh.id.clone(),
                        rule: "unconnected".into(),
                        message: format!("'{}' is not connected to anything",
                                         if text.is_empty() { "Shape" } else { text }) });
                }
                if self.val_dup && !text.is_empty() {
                    if seen_text.contains_key(text) {
                        issues.push(Issue { page: pi, shape_id: sh.id.clone(),
                            rule: "duplicate-text".into(),
                            message: format!("Duplicate text '{text}'") });
                    } else {
                        seen_text.insert(text.to_string(), sh.id.clone());
                    }
                }
            }
            if self.val_overlap {
                let shapes: Vec<&Shape> = page.shapes.iter()
                    .filter(|sh| sh.kind != "connector" && sh.kind != "ink")
                    .collect();
                for i in 0..shapes.len() {
                    for j in (i + 1)..shapes.len() {
                        let (a, b) = (shapes[i], shapes[j]);
                        let ox = (a.x + a.width).min(b.x + b.width) - a.x.max(b.x);
                        let oy = (a.y + a.height).min(b.y + b.height) - a.y.max(b.y);
                        if ox > 0.0 && oy > 0.0 {
                            let area = ox * oy;
                            let min_area = (a.width * a.height).min(b.width * b.height);
                            if min_area > 0.0 && area > 0.25 * min_area {
                                issues.push(Issue { page: pi,
                                    shape_id: b.id.clone(), rule: "overlap".into(),
                                    message: format!("'{}' overlaps '{}'",
                                        if b.text.trim().is_empty() { "Shape" } else { b.text.trim() },
                                        if a.text.trim().is_empty() { "Shape" } else { a.text.trim() }) });
                            }
                        }
                    }
                }
            }
        }
        issues.retain(|i| !ignored.contains(&i.key()));
        let n = issues.len();
        self.issues = issues;
        self.show_issues = true;
        self.status = if n == 0 {
            "Diagram check complete: no issues found.".into()
        } else {
            format!("Diagram check complete: {n} issue(s) found.")
        };
    }

    fn workflow_import(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Workflow JSON", &["json"])
            .set_title("Import Workflow").pick_file() else { return };
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                self.report = vec![format!("Cannot read file: {e}")];
                self.report_open = true;
                return;
            }
        };
        let parsed: Result<serde_json::Value, _> = serde_json::from_str(&text);
        let Ok(root) = parsed else {
            self.report = vec!["That file is not valid JSON.".into()];
            self.report_open = true;
            return;
        };
        let title = root.get("title").and_then(|v| v.as_str())
            .unwrap_or("Workflow").to_string();
        let steps = root.get("steps").cloned()
            .or_else(|| if root.is_array() { Some(root.clone()) } else { None });
        let Some(steps) = steps.and_then(|v| v.as_array().cloned()) else {
            self.report = vec!["No 'steps' array found in that workflow file.".into()];
            self.report_open = true;
            return;
        };
        let name = self.unique_page_name(&title);
        let mut page = model::Page::new(&name);
        let mut prev: Option<String> = None;
        let mut y = 70.0f32;
        for step in &steps {
            let sname = step.get("name").and_then(|v| v.as_str())
                .unwrap_or("Step").to_string();
            let stype = step.get("type").and_then(|v| v.as_str())
                .unwrap_or("action").to_lowercase();
            let (kind, w, h, fill): (&str, f32, f32, &str) = match stype.as_str() {
                "start" => ("ellipse", 110.0, 52.0, "#E2EFDA"),
                "end" => ("ellipse", 110.0, 52.0, "#FCE4E4"),
                "decision" => ("diamond", 140.0, 84.0, "#FFF2CC"),
                "stage" => ("rect", 240.0, 54.0, "#DDEBF7"),
                _ => ("rect", 160.0, 60.0, "#FFFFFF"),
            };
            let mut sh = Shape::new(next_id("shape"), kind,
                                    400.0 - w / 2.0, y, w, h);
            sh.text = sname;
            sh.fill = fill.into();
            if let Some(p) = &prev {
                page.connectors.push(model::Connector::new(
                    next_id("conn"), p, &sh.id));
            }
            prev = Some(sh.id.clone());
            page.shapes.push(sh);
            y += h + 46.0;
        }
        let n = page.shapes.len();
        self.doc.pages.push(page);
        self.doc.current = self.doc.pages.len() - 1;
        self.selection.clear();
        self.zoom = 0.0;
        self.status = format!("Workflow '{name}' imported with {n} step(s).");
    }

    fn workflow_export(&mut self) {
        let mut shapes: Vec<&Shape> = self.doc.page().shapes.iter()
            .filter(|sh| sh.kind != "connector" && sh.kind != "ink")
            .collect();
        shapes.sort_by(|a, b| a.y.partial_cmp(&b.y).unwrap_or(std::cmp::Ordering::Equal)
            .then(a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal)));
        let steps: Vec<serde_json::Value> = shapes.iter().map(|sh| {
            let ty = match sh.kind.as_str() {
                "ellipse" => "start/end",
                "diamond" => "decision",
                other => other,
            };
            serde_json::json!({
                "name": if sh.text.trim().is_empty() { sh.name.clone() } else { sh.text.clone() },
                "type": ty,
            })
        }).collect();
        let out = serde_json::json!({
            "title": self.doc.title,
            "page": self.doc.page().name,
            "steps": steps,
        });
        self.export_text = serde_json::to_string_pretty(&out)
            .unwrap_or_else(|_| "{}".into());
        self.export_open = true;
        self.status = "Workflow exported as JSON (reading order, top to bottom).".into();
    }

    fn stage_outline(&mut self) {
        let at = self.insert_spot();
        let gid = next_id("stage");
        let mut made: Vec<String> = Vec::new();
        let mut header = Shape::new(next_id("shape"), "rect",
                                    at.x - 140.0, at.y - 90.0, 280.0, 46.0);
        header.text = "Stage".into();
        header.fill = "#DDEBF7".into();
        header.group_id = gid.clone();
        made.push(header.id.clone());
        self.doc.page_mut().shapes.push(header);
        for i in 0..3 {
            let mut step = Shape::new(next_id("shape"), "rect",
                at.x - 110.0, at.y - 30.0 + i as f32 * 64.0, 220.0, 50.0);
            step.text = format!("Step {}", i + 1);
            step.group_id = gid.clone();
            made.push(step.id.clone());
            self.doc.page_mut().shapes.push(step);
        }
        self.selection = made;
        self.status = "Stage outline inserted (grouped).".into();
    }

    fn workflow_create(&mut self) {
        let name = self.unique_page_name("Workflow");
        let mut page = model::Page::new(&name);
        let parts: [(&str, &str, f32, f32, f32, f32, &str); 5] = [
            ("ellipse", "Start", 400.0, 60.0, 110.0, 52.0, "#E2EFDA"),
            ("rect", "Stage 1", 400.0, 158.0, 240.0, 54.0, "#DDEBF7"),
            ("rect", "Action", 400.0, 258.0, 160.0, 60.0, "#FFFFFF"),
            ("diamond", "Approved?", 400.0, 364.0, 140.0, 84.0, "#FFF2CC"),
            ("ellipse", "End", 400.0, 494.0, 110.0, 52.0, "#FCE4E4"),
        ];
        let mut prev: Option<String> = None;
        for (kind, text, cx, cy, w, h, fill) in parts {
            let mut sh = Shape::new(next_id("shape"), kind,
                                    cx - w / 2.0, cy - h / 2.0, w, h);
            sh.text = text.into();
            sh.fill = fill.into();
            if let Some(p) = &prev {
                page.connectors.push(model::Connector::new(
                    next_id("conn"), p, &sh.id));
            }
            prev = Some(sh.id.clone());
            page.shapes.push(sh);
        }
        self.doc.pages.push(page);
        self.doc.current = self.doc.pages.len() - 1;
        self.selection.clear();
        self.zoom = 0.0;
        self.status = format!("Workflow page '{name}' created.");
    }

    // ------------------------------------------------------------ review tab
    fn fa_normalize(text: &str) -> String {
        text.replace('\u{64a}', "\u{6cc}").replace('\u{643}', "\u{6a9}")
    }

    fn ensure_dict(&mut self, fa: bool) {
        if fa {
            if self.fa_dict.is_none() {
                const WORDS: &str = include_str!("../../assets/fa_words.txt");
                self.fa_dict = Some(WORDS.lines()
                    .map(|w| Self::fa_normalize(w.trim()))
                    .filter(|w| !w.is_empty()).collect());
            }
        } else if self.dict.is_none() {
            const WORDS: &str = include_str!("../../assets/words.txt");
            self.dict = Some(WORDS.lines().map(|w| w.trim().to_lowercase())
                .filter(|w| !w.is_empty()).collect());
        }
    }

    fn spell_suggest(&self, word: &str, fa: bool) -> Vec<String> {
        let dict = if fa { &self.fa_dict } else { &self.dict };
        let Some(dict) = dict else { return Vec::new() };
        let alphabet: Vec<char> = if fa {
            "\u{622}\u{627}\u{628}\u{67e}\u{62a}\u{62b}\u{62c}\u{686}\u{62d}\u{62e}\u{62f}\u{630}\u{631}\u{632}\u{698}\u{633}\u{634}\u{635}\u{636}\u{637}\u{638}\u{639}\u{63a}\u{641}\u{642}\u{6a9}\u{6af}\u{644}\u{645}\u{646}\u{648}\u{647}\u{6cc}"
                .chars().collect()
        } else {
            ('a'..='z').collect()
        };
        let w = if fa {
            Self::fa_normalize(word)
        } else {
            word.to_lowercase()
        };
        let chars: Vec<char> = w.chars().collect();
        let mut found: std::collections::HashMap<String, usize> =
            std::collections::HashMap::new();
        let mut edits1: Vec<String> = Vec::new();
        for i in 0..chars.len() {
            let mut del = chars.clone();
            del.remove(i);
            edits1.push(del.into_iter().collect());
            let mut rep: Vec<char> = chars.clone();
            for c in &alphabet {
                rep[i] = *c;
                edits1.push(rep.iter().collect());
            }
            if i + 1 < chars.len() {
                let mut sw = chars.clone();
                sw.swap(i, i + 1);
                edits1.push(sw.into_iter().collect());
            }
        }
        for i in 0..=chars.len() {
            for c in &alphabet {
                let mut ins = chars.clone();
                ins.insert(i, *c);
                edits1.push(ins.into_iter().collect());
            }
        }
        for cand in &edits1 {
            if dict.contains(cand) {
                found.insert(cand.clone(), 1);
            }
        }
        if found.len() < 3 {
            for cand in &edits1 {
                let cc: Vec<char> = cand.chars().collect();
                for i in 0..cc.len() {
                    let mut del = cc.clone();
                    del.remove(i);
                    let d: String = del.into_iter().collect();
                    if dict.contains(&d) {
                        found.entry(d).or_insert(2);
                    }
                }
            }
        }
        let mut out: Vec<(usize, String)> = found.into_iter()
            .map(|(cand, _)| (levenshtein(&w, &cand), cand)).collect();
        out.sort();
        out.into_iter().take(5).map(|(_, cand)| cand).collect()
    }

    fn spell_check(&mut self) {
        let fa = self.proof_lang == "\u{641}\u{627}\u{631}\u{633}\u{6cc}";
        if !fa && !self.proof_lang.starts_with("English") {
            self.report = vec![format!(
                "Proofing language is {} \u{2014} only the English and Persian dictionaries are installed.",
                self.proof_lang)];
            self.report_open = true;
            return;
        }
        self.ensure_dict(fa);
        let dict = if fa {
            self.fa_dict.clone()
        } else {
            self.dict.clone()
        }.unwrap_or_default();
        let mut issues: Vec<SpellIssue> = Vec::new();
        for (pi, page) in self.doc.pages.iter().enumerate() {
            for sh in &page.shapes {
                let mut seen: std::collections::HashSet<String> =
                    std::collections::HashSet::new();
                for token in sh.text.split(|c: char| {
                    !(c.is_alphabetic() || c == '\'' || c == '\u{200c}')
                }) {
                    let word = token.trim_matches('\'');
                    if word.chars().count() < 2
                        || !word.chars().all(|c| c.is_alphabetic()
                                             || c == '\'' || c == '\u{200c}') {
                        continue;
                    }
                    let key = if fa {
                        Self::fa_normalize(word)
                    } else {
                        word.to_lowercase()
                    };
                    if seen.contains(&key) { continue; }
                    seen.insert(key.clone());
                    if dict.contains(&key)
                        || self.spell_ignore.contains(&key)
                        || self.spell_ignore.contains(&word.to_lowercase()) {
                        continue;
                    }
                    let stem_ok = if fa {
                        ["\u{200c}\u{647}\u{627}", "\u{647}\u{627}",
                         "\u{200c}\u{647}\u{627}\u{6cc}", "\u{647}\u{627}\u{6cc}",
                         "\u{200c}\u{627}\u{645}", "\u{200c}\u{627}\u{62a}",
                         "\u{200c}\u{627}\u{634}"]
                            .iter().any(|suf| {
                                key.strip_suffix(suf)
                                    .map(|stem| dict.contains(stem))
                                    .unwrap_or(false)
                            })
                    } else {
                        let stem = key.strip_suffix("'s")
                            .or_else(|| key.strip_suffix('s'))
                            .unwrap_or(&key);
                        dict.contains(stem)
                    };
                    if stem_ok { continue; }
                    issues.push(SpellIssue {
                        word: word.to_string(), page: pi,
                        shape_id: sh.id.clone(), suggestions: Vec::new(),
                    });
                }
            }
        }
        for issue in &mut issues {
            issue.suggestions = self.spell_suggest(&issue.word, fa);
        }
        let n = issues.len();
        self.spell_issues = issues;
        self.show_spelling = true;
        self.status = if n == 0 {
            "Spelling check complete: no errors found.".into()
        } else {
            format!("Spelling check complete: {n} possible error(s).")
        };
    }

    fn check_accessibility(&mut self) {
        let mut issues: Vec<Issue> = Vec::new();
        if self.doc.title == "Untitled Diagram" {
            issues.push(Issue { page: 0, shape_id: String::new(),
                rule: "accessibility".into(),
                message: "Document has no title (still 'Untitled Diagram')".into() });
        }
        for (pi, page) in self.doc.pages.iter().enumerate() {
            for sh in &page.shapes {
                if matches!(sh.kind.as_str(), "connector" | "ink") { continue; }
                let tip = ex_str(sh, "screentip").unwrap_or("");
                if sh.text.trim().is_empty() && tip.is_empty() {
                    issues.push(Issue { page: pi, shape_id: sh.id.clone(),
                        rule: "accessibility".into(),
                        message: format!("{} shape has no text and no ScreenTip (alt text)",
                            if sh.name.is_empty() { sh.kind.clone() } else { sh.name.clone() }) });
                }
                if sh.font_size < 8.0 && !sh.text.trim().is_empty() {
                    issues.push(Issue { page: pi, shape_id: sh.id.clone(),
                        rule: "accessibility".into(),
                        message: format!("Text in '{}' is {} pt — very small",
                            sh.text.trim(), sh.font_size) });
                }
                if sh.kind != "text" && !sh.fill.is_empty() && sh.fill != "none" {
                    let c = color(&sh.fill);
                    let lum = 0.2126 * c.r() as f32 + 0.7152 * c.g() as f32
                        + 0.0722 * c.b() as f32;
                    if lum < 70.0 {
                        issues.push(Issue { page: pi, shape_id: sh.id.clone(),
                            rule: "accessibility".into(),
                            message: format!("'{}' has a dark fill — shape text is drawn dark and may be hard to read",
                                if sh.text.trim().is_empty() { "Shape" } else { sh.text.trim() }) });
                    }
                }
            }
        }
        let n = issues.len();
        self.issues = issues;
        self.show_issues = true;
        self.status = if n == 0 {
            "Accessibility check complete: no issues found.".into()
        } else {
            format!("Accessibility check complete: {n} issue(s) found.")
        };
    }

    fn url_encode(text: &str) -> String {
        let mut out = String::new();
        for b in text.bytes() {
            match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' => {
                    out.push(b as char)
                }
                _ => out.push_str(&format!("%{b:02X}")),
            }
        }
        out
    }

    fn start_lookup(&mut self, kind: &str) {
        let (query, shape_id, word) = match self.doc.page().shapes.iter()
            .find(|sh| self.selection.contains(&sh.id) && !sh.text.trim().is_empty()) {
            Some(sh) => {
                let w = sh.text.split_whitespace().next().unwrap_or("").to_string();
                (w.clone(), Some(sh.id.clone()), w)
            }
            None => (String::new(), None, String::new()),
        };
        self.lookup = Some(LookupState {
            kind: kind.into(), query: query.clone(), shape_id, word,
            busy: false, lines: Vec::new(), choices: Vec::new(),
        });
        if !query.is_empty() {
            self.run_lookup();
        }
    }

    fn run_lookup(&mut self) {
        let Some(state) = &self.lookup else { return };
        let kind = state.kind.clone();
        let query = state.query.trim().to_string();
        if query.is_empty() { return; }
        let (tx, rx) = std::sync::mpsc::channel();
        self.lookup_rx = Some(rx);
        if let Some(st) = &mut self.lookup {
            st.busy = true;
            st.lines = vec!["Looking up…".into()];
            st.choices = Vec::new();
        }
        std::thread::spawn(move || {
            let enc = Self::url_encode(&query);
            let fetch = |url: String| -> Result<serde_json::Value, String> {
                let client = reqwest::blocking::Client::builder()
                    .timeout(std::time::Duration::from_secs(20))
                    .build().map_err(|e| e.to_string())?;
                let text = client.get(&url).send().map_err(|e| e.to_string())?
                    .text().map_err(|e| e.to_string())?;
                serde_json::from_str(&text).map_err(|e| e.to_string())
            };
            let result: Result<Vec<String>, String> = (|| {
                if kind == "thesaurus" {
                    let v = fetch(format!(
                        "https://api.datamuse.com/words?rel_syn={enc}&max=24"))?;
                    let words: Vec<String> = v.as_array().map(|a| a.iter()
                        .filter_map(|x| x.get("word").and_then(|w| w.as_str())
                            .map(|w| w.to_string()))
                        .collect()).unwrap_or_default();
                    Ok(words)
                } else {
                    let mut lines: Vec<String> = Vec::new();
                    let defs = fetch(format!(
                        "https://api.datamuse.com/words?sp={enc}&md=d&max=1"))?;
                    if let Some(first) = defs.as_array().and_then(|a| a.first()) {
                        if let Some(ds) = first.get("defs").and_then(|d| d.as_array()) {
                            for d in ds.iter().take(4) {
                                if let Some(t) = d.as_str() {
                                    lines.push(t.replace('\t', ". "));
                                }
                            }
                        }
                    }
                    if lines.is_empty() {
                        lines.push("No definition found.".into());
                    }
                    let rel = fetch(format!(
                        "https://api.datamuse.com/words?ml={enc}&max=18"))?;
                    let words: Vec<String> = rel.as_array().map(|a| a.iter()
                        .filter_map(|x| x.get("word").and_then(|w| w.as_str())
                            .map(|w| w.to_string()))
                        .collect()).unwrap_or_default();
                    lines.push("\u{1}".to_string()); // separator marker
                    lines.extend(words);
                    Ok(lines)
                }
            })();
            let _ = tx.send((kind, result));
        });
    }

    fn poll_lookup(&mut self) {
        let Some(rx) = &self.lookup_rx else { return };
        let Ok((kind, result)) = rx.try_recv() else { return };
        self.lookup_rx = None;
        let Some(state) = &mut self.lookup else { return };
        if state.kind != kind { return; }
        state.busy = false;
        match result {
            Ok(mut items) => {
                if kind == "thesaurus" {
                    if items.is_empty() {
                        state.lines = vec!["No synonyms found.".into()];
                    } else {
                        state.lines = vec!["Synonyms — click one to replace the word in the shape:".into()];
                    }
                    state.choices = items;
                } else {
                    let pos = items.iter().position(|l| l == "\u{1}");
                    if let Some(pos) = pos {
                        state.choices = items.split_off(pos + 1);
                        items.truncate(pos);
                    }
                    state.lines = items;
                }
            }
            Err(e) => {
                state.lines = vec![format!("Lookup failed (needs internet): {e}")];
            }
        }
    }

    fn translate_selection(&mut self, lang: &str) {
        if self.ai_key.is_empty() {
            self.report = vec![
                "Translation uses the Gemini key from the AI Diagram feature.".into(),
                "Add your key there first (Home tab → AI Diagram).".into()];
            self.report_open = true;
            return;
        }
        let ids: Vec<String> = self.selection.iter().filter(|id| {
            self.doc.pages.iter().any(|p| p.shapes.iter()
                .any(|sh| &sh.id == *id && !sh.text.trim().is_empty()))
        }).cloned().collect();
        if ids.is_empty() {
            self.status = "Select shape(s) with text to translate.".into();
            return;
        }
        self.trans_queue = ids.into();
        self.trans_lang = lang.to_string();
        self.status = format!("Translating selection to {lang}…");
    }

    fn poll_trans(&mut self) {
        if let Some(rx) = &self.trans_rx {
            match rx.try_recv() {
                Ok((id, Ok(text))) => {
                    self.trans_rx = None;
                    self.trans_busy = false;
                    for page in &mut self.doc.pages {
                        if let Some(sh) = page.shapes.iter_mut()
                            .find(|x| x.id == id) {
                            sh.text = text.clone();
                        }
                    }
                }
                Ok((_, Err(e))) => {
                    self.trans_rx = None;
                    self.trans_busy = false;
                    self.status = format!("Translation failed: {e}");
                    self.trans_queue.clear();
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(_) => {
                    self.trans_rx = None;
                    self.trans_busy = false;
                }
            }
        }
        if !self.trans_busy {
            if let Some(id) = self.trans_queue.pop_front() {
                let text = self.doc.pages.iter()
                    .find_map(|p| p.shapes.iter().find(|sh| sh.id == id))
                    .map(|sh| sh.text.clone()).unwrap_or_default();
                if text.trim().is_empty() { return; }
                let (tx, rx) = std::sync::mpsc::channel();
                self.trans_rx = Some(rx);
                self.trans_busy = true;
                let key = self.ai_key.clone();
                let lang = self.trans_lang.clone();
                let id2 = id.clone();
                std::thread::spawn(move || {
                    let _ = tx.send((id2, ai::translate_text(
                        &text, &lang, &key, ai::DEFAULT_MODEL)));
                });
            } else if self.trans_rx.is_none() && self.trans_lang.is_empty() == false
                && self.status.contains("Translating") {
                self.status = "Translation complete.".into();
                self.trans_lang = String::new();
            }
        }
    }

    fn shape_comments(shape: &Shape) -> Vec<(String, String)> {
        shape.extras.get("comments").and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|c| {
                Some((c.get("author").and_then(|v| v.as_str())?.to_string(),
                      c.get("text").and_then(|v| v.as_str())?.to_string()))
            }).collect())
            .unwrap_or_default()
    }

    fn add_comment(&mut self, shape_id: &str, author: &str, text: &str) {
        for page in &mut self.doc.pages {
            if let Some(sh) = page.shapes.iter_mut().find(|x| x.id == shape_id) {
                let mut comments = Self::shape_comments(sh);
                comments.push((author.to_string(), text.to_string()));
                let arr: Vec<serde_json::Value> = comments.iter()
                    .map(|(a, t)| serde_json::json!({"author": a, "text": t}))
                    .collect();
                set_ex(sh, "comments", serde_json::json!(arr));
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

    fn data_windows(&mut self, ctx: &egui::Context) {
        // ---------- Custom Import ----------
        if let Some(mut ci) = self.custom_import.take() {
            let mut open = true;
            let mut done = false;
            let mut cancel = false;
            egui::Window::new("Custom Import").open(&mut open)
                .resizable(true).default_size([430.0, 300.0]).show(ctx, |ui| {
                ui.label(format!("File: {}", ci.path));
                ui.label(format!("{} column(s), {} row(s). First row is the header.",
                                 ci.columns.len(), ci.rows.len()));
                ui.horizontal(|ui| {
                    ui.label("Source name:");
                    ui.text_edit_singleline(&mut ci.name);
                });
                ui.label("Key column (shapes link by matching this value):");
                for (i, col) in ci.columns.iter().enumerate() {
                    if ui.selectable_label(ci.key_idx == i, col).clicked() {
                        ci.key_idx = i;
                    }
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Import").clicked() { done = true; }
                    if ui.button("Cancel").clicked() { cancel = true; }
                });
            });
            if done {
                let path = std::path::PathBuf::from(&ci.path);
                match self.add_data_source(&path, ci.key_idx, ci.name.clone()) {
                    Ok(n) => {
                        let linked = self.link_shapes_to_active(true);
                        self.show_ext_data = true;
                        self.status = format!(
                            "Imported {n} data row(s); auto-linked {linked} shape(s).");
                    }
                    Err(e) => {
                        self.report = vec![format!("Data import failed: {e}")];
                        self.report_open = true;
                    }
                }
            } else if !cancel && open {
                self.custom_import = Some(ci);
            }
        }
        // ---------- Data Graphics Configure ----------
        if let Some(mut cfg) = self.dg_config.take() {
            let mut open = true;
            let mut apply = false;
            let mut cancel = false;
            let fields = self.dg_fields_available(&cfg.shape_ids.clone());
            egui::Window::new("Configure Data Graphic").open(&mut open)
                .resizable(true).default_size([380.0, 300.0]).show(ctx, |ui| {
                ui.label(format!("Graphic: {}", cfg.kind));
                ui.label(format!("Applies to {} shape(s).", cfg.shape_ids.len()));
                ui.separator();
                ui.label("Data field:");
                if fields.is_empty() {
                    ui.label("No data fields — link the shapes to data first.");
                }
                for f in &fields {
                    if ui.selectable_label(cfg.field == *f, f).clicked() {
                        cfg.field = f.clone();
                    }
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Apply").clicked() { apply = true; }
                    if ui.button("Cancel").clicked() { cancel = true; }
                });
            });
            if apply {
                self.apply_dg(&cfg);
            } else if !cancel && open {
                self.dg_config = Some(cfg);
            }
        }
        // ---------- Shape Data ----------
        if self.show_shape_data {
            let mut open = true;
            egui::Window::new("Shape Data").open(&mut open)
                .resizable(true).default_size([380.0, 340.0]).show(ctx, |ui| {
                let Some(id) = self.selection.first().cloned() else {
                    ui.label("Select a shape to see and edit its data.");
                    return;
                };
                let Some(shape) = self.doc.page().shapes.iter()
                    .find(|x| x.id == id).cloned() else {
                    ui.label("Select a shape to see and edit its data.");
                    return;
                };
                ui.label(egui::RichText::new(
                    if shape.text.is_empty() { "(no text)".into() } else { shape.text.clone() })
                    .strong());
                if let Some(key) = ex_str(&shape, "data_key").map(|v| v.to_string()) {
                    ui.label(format!("Linked key: {key}"));
                    if ui.button("Unlink").clicked() {
                        if let Some(sh) = self.doc.page_mut().shapes.iter_mut()
                            .find(|x| x.id == id) {
                            if let Some(o) = sh.extras.as_object_mut() {
                                o.remove("data_key");
                                o.remove("data_source");
                            }
                        }
                    }
                }
                ui.separator();
                let mut data = Self::shape_data_map(&shape);
                let mut changed = false;
                let mut remove_key: Option<String> = None;
                egui::Grid::new("shape-data-grid").striped(true).show(ui, |ui| {
                    for (k, v) in data.iter_mut() {
                        ui.label(k);
                        if ui.text_edit_singleline(v).changed() { changed = true; }
                        if ui.button("\u{2715}").clicked() {
                            remove_key = Some(k.clone());
                        }
                        ui.end_row();
                    }
                });
                if let Some(k) = remove_key {
                    data.remove(&k);
                    changed = true;
                }
                if changed {
                    if let Some(sh) = self.doc.page_mut().shapes.iter_mut()
                        .find(|x| x.id == id) {
                        set_ex(sh, "data",
                               serde_json::to_value(&data).unwrap_or_default());
                    }
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.text_edit_singleline(&mut self.sd_new_key);
                    ui.text_edit_singleline(&mut self.sd_new_val);
                    if ui.button("Add field").clicked()
                        && !self.sd_new_key.trim().is_empty() {
                        let mut data = Self::shape_data_map(&shape);
                        data.insert(self.sd_new_key.trim().to_string(),
                                    self.sd_new_val.clone());
                        if let Some(sh) = self.doc.page_mut().shapes.iter_mut()
                            .find(|x| x.id == id) {
                            set_ex(sh, "data",
                                   serde_json::to_value(&data).unwrap_or_default());
                        }
                        self.sd_new_key.clear();
                        self.sd_new_val.clear();
                    }
                });
            });
            self.show_shape_data = open;
        }
        // ---------- External Data ----------
        if self.show_ext_data {
            let mut open = true;
            let mut new_active: Option<String> = None;
            let mut delete_src: Option<String> = None;
            let mut link_row: Option<std::collections::BTreeMap<String, String>> = None;
            egui::Window::new("External Data").open(&mut open)
                .resizable(true).default_size([560.0, 380.0]).show(ctx, |ui| {
                let sources = self.data_sources();
                if sources.is_empty() {
                    ui.label("No data sources — use Quick Import or Custom Import on the Data tab.");
                    return;
                }
                for src in &sources {
                    let is_active = self.active_source().map(|a| a.id == src.id)
                        .unwrap_or(false);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(&src.name).strong());
                        ui.label(format!("{} rows · key: {}", src.rows.len(), src.key));
                        if !is_active && ui.button("Make active").clicked() {
                            new_active = Some(src.id.clone());
                        }
                        if ui.button("Remove").clicked() {
                            delete_src = Some(src.id.clone());
                        }
                    });
                    egui::ScrollArea::vertical().id_salt(&src.id)
                        .max_height(150.0).show(ui, |ui| {
                        egui::Grid::new(format!("ext-{}", src.id)).striped(true)
                            .show(ui, |ui| {
                            for c in &src.columns {
                                ui.label(egui::RichText::new(c).strong());
                            }
                            ui.label("");
                            ui.end_row();
                            for row in src.rows.iter().take(100) {
                                for c in &src.columns {
                                    ui.label(row.get(c).cloned().unwrap_or_default());
                                }
                                if ui.button("Link \u{2192} selection").clicked() {
                                    link_row = Some(row.clone());
                                }
                                ui.end_row();
                            }
                        });
                    });
                    ui.separator();
                }
            });
            self.show_ext_data = open;
            if let Some(id) = new_active {
                self.active_source = Some(id);
            }
            if let Some(id) = delete_src {
                let mut sources = self.data_sources();
                sources.retain(|x| x.id != id);
                self.set_data_sources(sources);
                if self.active_source.as_deref() == Some(id.as_str()) {
                    self.active_source = None;
                }
            }
            if let Some(row) = link_row {
                let src = self.active_source();
                let mut n = 0;
                for id in self.selection.clone() {
                    if let Some(sh) = self.doc.page_mut().shapes.iter_mut()
                        .find(|x| x.id == id) {
                        set_ex(sh, "data",
                               serde_json::to_value(&row).unwrap_or_default());
                        if let Some(src) = &src {
                            set_ex(sh, "data_key", serde_json::json!(
                                row.get(&src.key).cloned().unwrap_or_default()));
                            set_ex(sh, "data_source", serde_json::json!(src.id));
                        }
                        n += 1;
                    }
                }
                self.status = format!("Linked {n} shape(s) to the chosen row.");
            }
        }
    }

    fn process_windows(&mut self, ctx: &egui::Context) {
        if !self.show_issues {
            return;
        }
        let mut open = true;
        let mut goto: Option<(usize, String)> = None;
        let mut ignore: Option<String> = None;
        egui::Window::new("Issues").open(&mut open)
            .resizable(true).default_size([460.0, 300.0]).show(ctx, |ui| {
            if self.issues.is_empty() {
                ui.label("No issues. Run Check Diagram from the Process tab.");
            }
            egui::ScrollArea::vertical().show(ui, |ui| {
                for issue in &self.issues {
                    ui.horizontal(|ui| {
                        let page_name = self.doc.pages.get(issue.page)
                            .map(|p| p.name.clone()).unwrap_or_default();
                        if ui.button(format!("[{}] {} — {}", issue.rule,
                                             page_name, issue.message)).clicked() {
                            goto = Some((issue.page, issue.shape_id.clone()));
                        }
                        if ui.button("Ignore").clicked() {
                            ignore = Some(issue.key());
                        }
                    });
                }
            });
            if !self.issues.is_empty() {
                ui.separator();
                if ui.button("Clear ignored issues").clicked() {
                    let mut root = if self.doc.data_graphics.is_object() {
                        self.doc.data_graphics.clone()
                    } else {
                        serde_json::json!({})
                    };
                    root["ignored_issues"] = serde_json::json!([]);
                    self.doc.data_graphics = root;
                    self.status = "Ignored issues cleared — run Check Diagram again.".into();
                }
            }
        });
        self.show_issues = open;
        if let Some((page, shape_id)) = goto {
            if page < self.doc.pages.len() {
                self.doc.current = page;
                self.selection = if shape_id.is_empty() {
                    Vec::new()
                } else {
                    vec![shape_id]
                };
                self.zoom = 0.0;
            }
        }
        if let Some(key) = ignore {
            self.ignore_issue(&key);
        }
    }

    fn review_windows(&mut self, ctx: &egui::Context) {
        // ---------- Spelling ----------
        if self.show_spelling {
            let mut open = true;
            let mut replace: Option<(usize, String)> = None;
            let mut ignore: Option<String> = None;
            let mut goto: Option<(usize, String)> = None;
            egui::Window::new("Spelling").open(&mut open)
                .resizable(true).default_size([480.0, 340.0]).show(ctx, |ui| {
                if self.spell_issues.is_empty() {
                    ui.label("No spelling errors. \u{2713}");
                }
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for (i, issue) in self.spell_issues.iter().enumerate() {
                        ui.horizontal(|ui| {
                            if ui.button(egui::RichText::new(&issue.word).strong())
                                .clicked() {
                                goto = Some((issue.page, issue.shape_id.clone()));
                            }
                            for sug in &issue.suggestions {
                                if ui.button(sug).clicked() {
                                    replace = Some((i, sug.clone()));
                                }
                            }
                            if ui.button("Ignore").clicked() {
                                ignore = Some(issue.word.clone());
                            }
                        });
                    }
                });
                ui.separator();
                ui.label("Click a word to jump to its shape; click a suggestion to replace it.");
            });
            self.show_spelling = open;
            if let Some((page, id)) = goto {
                if page < self.doc.pages.len() {
                    self.doc.current = page;
                    self.selection = vec![id];
                    self.zoom = 0.0;
                }
            }
            if let Some(word) = ignore {
                self.spell_ignore.insert(word.to_lowercase());
                self.spell_ignore.insert(Self::fa_normalize(&word));
                self.spell_issues.retain(|i| i.word != word);
            }
            if let Some((idx, sug)) = replace {
                if let Some(issue) = self.spell_issues.get(idx).cloned() {
                    for page in &mut self.doc.pages {
                        if let Some(sh) = page.shapes.iter_mut()
                            .find(|x| x.id == issue.shape_id) {
                            if let Some(pos) = sh.text.find(&issue.word) {
                                sh.text.replace_range(
                                    pos..pos + issue.word.len(), &sug);
                            }
                        }
                    }
                    self.spell_issues.remove(idx);
                }
            }
        }
        // ---------- Lookup (Thesaurus / Smart Lookup) ----------
        if let Some(mut state) = self.lookup.take() {
            let mut open = true;
            let mut run = false;
            let mut replace_with: Option<String> = None;
            let mut new_query: Option<String> = None;
            let title = if state.kind == "thesaurus" {
                "Thesaurus"
            } else {
                "Smart Lookup"
            };
            egui::Window::new(title).open(&mut open)
                .resizable(true).default_size([400.0, 340.0]).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Word:");
                    let resp = ui.text_edit_singleline(&mut state.query);
                    if (resp.lost_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                        || ui.button("Look up").clicked() {
                        run = true;
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for line in &state.lines {
                        ui.label(line);
                    }
                    if state.kind == "smart" && !state.choices.is_empty() {
                        ui.label(egui::RichText::new("Related:").strong());
                    }
                    ui.horizontal_wrapped(|ui| {
                        for choice in &state.choices {
                            if ui.button(choice).clicked() {
                                if state.kind == "thesaurus" {
                                    replace_with = Some(choice.clone());
                                } else {
                                    new_query = Some(choice.clone());
                                }
                            }
                        }
                    });
                });
            });
            if run {
                state.word = state.query.clone();
                self.lookup = Some(state);
                self.run_lookup();
            } else if open {
                if let Some(syn) = replace_with {
                    if let (Some(id), word) = (&state.shape_id, state.word.clone()) {
                        for page in &mut self.doc.pages {
                            if let Some(sh) = page.shapes.iter_mut()
                                .find(|x| &x.id == id) {
                                if let Some(pos) = sh.text.find(&word) {
                                    sh.text.replace_range(pos..pos + word.len(), &syn);
                                }
                            }
                        }
                        self.status = format!("Replaced '{word}' with '{syn}'.");
                    }
                }
                if let Some(q) = new_query {
                    state.query = q;
                    state.word = state.query.clone();
                    self.lookup = Some(state);
                    self.run_lookup();
                } else {
                    self.lookup = Some(state);
                }
            }
        }
        // ---------- Comment editor ----------
        if let Some(mut ce) = self.comment_edit.take() {
            let mut open = true;
            let mut save = false;
            let mut cancel = false;
            egui::Window::new("New Comment").open(&mut open)
                .resizable(true).default_size([380.0, 260.0]).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Author:");
                    ui.text_edit_singleline(&mut ce.author);
                });
                ui.label("Comment:");
                ui.add(egui::TextEdit::multiline(&mut ce.text)
                    .desired_rows(5).desired_width(f32::INFINITY));
                ui.horizontal(|ui| {
                    if ui.button("Save comment").clicked() { save = true; }
                    if ui.button("Cancel").clicked() { cancel = true; }
                });
            });
            if save && !ce.text.trim().is_empty() {
                self.add_comment(&ce.shape_id.clone(), &ce.author.clone(),
                                 &ce.text.clone());
                self.status = "Comment added.".into();
            } else if !cancel && open {
                self.comment_edit = Some(ce);
            }
        }
        // ---------- Comments pane ----------
        if self.show_comments {
            let mut open = true;
            let mut goto: Option<(usize, String)> = None;
            let mut delete: Option<(String, usize)> = None;
            egui::Window::new("Comments").open(&mut open)
                .resizable(true).default_size([440.0, 340.0]).show(ctx, |ui| {
                let mut any = false;
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for (pi, page) in self.doc.pages.iter().enumerate() {
                        for sh in &page.shapes {
                            let comments = Self::shape_comments(sh);
                            if comments.is_empty() { continue; }
                            any = true;
                            let snippet: String = sh.text.chars().take(28).collect();
                            if ui.button(format!("{} — {}",
                                                 page.name,
                                                 if snippet.is_empty() {
                                                     "(no text)".into()
                                                 } else { snippet })).clicked() {
                                goto = Some((pi, sh.id.clone()));
                            }
                            for (ci, (author, text)) in comments.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    ui.label(format!("{author}: {text}"));
                                    if ui.button("\u{2715}").clicked() {
                                        delete = Some((sh.id.clone(), ci));
                                    }
                                });
                            }
                            ui.separator();
                        }
                    }
                });
                if !any {
                    ui.label("No comments yet. Select a shape and use New Comment.");
                }
            });
            self.show_comments = open;
            if let Some((page, id)) = goto {
                if page < self.doc.pages.len() {
                    self.doc.current = page;
                    self.selection = vec![id];
                    self.zoom = 0.0;
                }
            }
            if let Some((shape_id, idx)) = delete {
                for page in &mut self.doc.pages {
                    if let Some(sh) = page.shapes.iter_mut()
                        .find(|x| x.id == shape_id) {
                        let mut comments = Self::shape_comments(sh);
                        if idx < comments.len() {
                            comments.remove(idx);
                        }
                        let arr: Vec<serde_json::Value> = comments.iter()
                            .map(|(a, t)| serde_json::json!({"author": a, "text": t}))
                            .collect();
                        set_ex(sh, "comments", serde_json::json!(arr));
                    }
                }
            }
        }
        // ---------- Shape Reports ----------
        if self.show_report {
            let mut open = true;
            egui::Window::new("Shape Reports").open(&mut open)
                .resizable(true).default_size([640.0, 400.0]).show(ctx, |ui| {
                let total_shapes: usize = self.doc.pages.iter()
                    .map(|p| p.shapes.len()).sum();
                let total_conns: usize = self.doc.pages.iter()
                    .map(|p| p.connectors.len()).sum();
                ui.label(format!("{} page(s) · {} shape(s) · {} connector(s)",
                                 self.doc.pages.len(), total_shapes, total_conns));
                ui.separator();
                egui::ScrollArea::both().show(ui, |ui| {
                    egui::Grid::new("shape-report").striped(true).show(ui, |ui| {
                        for h in ["Page", "Shape", "Text", "X", "Y", "W", "H"] {
                            ui.label(egui::RichText::new(h).strong());
                        }
                        ui.end_row();
                        let mut count = 0;
                        for page in &self.doc.pages {
                            for sh in &page.shapes {
                                if count >= 300 { break; }
                                count += 1;
                                ui.label(&page.name);
                                ui.label(if sh.name.is_empty() {
                                    sh.kind.clone()
                                } else {
                                    sh.name.clone()
                                });
                                let t: String = sh.text.chars().take(30).collect();
                                ui.label(t);
                                ui.label(format!("{:.0}", sh.x));
                                ui.label(format!("{:.0}", sh.y));
                                ui.label(format!("{:.0}", sh.width));
                                ui.label(format!("{:.0}", sh.height));
                                ui.end_row();
                            }
                        }
                    });
                });
                ui.separator();
                if ui.button("Export as CSV").clicked() {
                    let mut csv = String::from("Page,Shape,Text,X,Y,W,H\n");
                    for page in &self.doc.pages {
                        for sh in &page.shapes {
                            let esc = |v: &str| format!("\"{}\"",
                                v.replace('"', "\"\""));
                            csv.push_str(&format!("{},{},{},{:.0},{:.0},{:.0},{:.0}\n",
                                esc(&page.name),
                                esc(if sh.name.is_empty() { &sh.kind } else { &sh.name }),
                                esc(&sh.text), sh.x, sh.y, sh.width, sh.height));
                        }
                    }
                    self.export_text = csv;
                    self.export_open = true;
                }
            });
            self.show_report = open;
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
        self.chart_editor_window(ctx);
        self.data_windows(ctx);
        self.process_windows(ctx);
        self.review_windows(ctx);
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
    // Unglued connectors (e.g. imported from a VSDX file) draw from
    // their stored points.
    if page.shape(&conn.source_id).is_none() && page.shape(&conn.target_id).is_none()
        && conn.points.len() >= 2 {
        let stroke = egui::Stroke::new(conn.line_width, color(&conn.stroke));
        let screen: Vec<egui::Pos2> = conn.points.iter()
            .map(|p| to_screen(egui::pos2(p[0], p[1]))).collect();
        painter.add(egui::Shape::line(screen.clone(), stroke));
        let n = screen.len();
        let last_dir = screen[n - 1] - screen[n - 2];
        if conn.arrow_end {
            arrow_head(painter, screen[n - 1], last_dir, 11.0, color(&conn.stroke));
        }
        if conn.arrow_start {
            arrow_head(painter, screen[0], -last_dir, 11.0, color(&conn.stroke));
        }
        if !conn.label.is_empty() {
            let mid = screen[n / 2];
            painter.text(mid + egui::vec2(0.0, -6.0), egui::Align2::CENTER_CENTER,
                         &conn.label, egui::FontId::proportional(10.0), egui::Color32::BLACK);
        }
        return;
    }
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
// ------------------------------------------------------------ ink (Draw tab)
fn ink_rel_points(shape: &Shape) -> Vec<egui::Pos2> {
    let mut out = Vec::new();
    if let Some(arr) = shape.extras.get("points").and_then(|v| v.as_array()) {
        for pt in arr {
            if let (Some(x), Some(y)) = (
                pt.get(0).and_then(|v| v.as_f64()),
                pt.get(1).and_then(|v| v.as_f64()),
            ) {
                out.push(egui::pos2(x as f32, y as f32));
            }
        }
    }
    out
}

fn ink_width_of(shape: &Shape) -> f32 {
    shape.extras.get("ink_width").and_then(|v| v.as_f64())
        .unwrap_or(2.2) as f32
}

fn seg_dist(p: egui::Pos2, a: egui::Pos2, b: egui::Pos2) -> f32 {
    let ab = b - a;
    let len2 = ab.x * ab.x + ab.y * ab.y;
    if len2 <= f32::EPSILON {
        return p.distance(a);
    }
    let t = (((p - a).dot(ab)) / len2).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

fn draw_ink_shape(painter: &egui::Painter, shape: &Shape,
                  origin: egui::Pos2, zoom: f32) {
    let rel = ink_rel_points(shape);
    if rel.is_empty() { return; }
    let mut col = color(ex_str(shape, "ink_color").unwrap_or("#000000"));
    if ex_bool(shape, "highlighter") {
        col = egui::Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 110);
    }
    let w = (ink_width_of(shape) * zoom).max(1.0);
    let pts: Vec<egui::Pos2> = rel.iter()
        .map(|pt| origin + egui::vec2((shape.x + pt.x) * zoom, (shape.y + pt.y) * zoom))
        .collect();
    if pts.len() == 1 {
        painter.circle_filled(pts[0], w / 2.0, col);
    } else {
        painter.add(egui::Shape::line(pts, egui::Stroke::new(w, col)));
    }
}

fn ink_svg_body(s: &Shape) -> String {
    let rel = ink_rel_points(s);
    if rel.is_empty() { return String::new(); }
    let mut d = String::new();
    for (i, pt) in rel.iter().enumerate() {
        d.push_str(&format!("{}{:.1} {:.1} ", if i == 0 { "M" } else { "L" },
                            s.x + pt.x, s.y + pt.y));
    }
    let col = ex_str(s, "ink_color").unwrap_or("#000000");
    let op = if ex_bool(s, "highlighter") { " opacity=\"0.45\"" } else { "" };
    format!("<path d=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{:.1}\" \
             stroke-linecap=\"round\" stroke-linejoin=\"round\"{}/>",
            d.trim_end(), col, ink_width_of(s), op)
}

fn stamp_circle(img: &mut image::RgbImage, cx: f32, cy: f32, r: f32) {
    let (w, h) = (img.width() as i32, img.height() as i32);
    let r2 = r * r;
    for y in (cy - r).floor() as i32..=(cy + r).ceil() as i32 {
        for x in (cx - r).floor() as i32..=(cx + r).ceil() as i32 {
            if x < 0 || y < 0 || x >= w || y >= h { continue; }
            let d2 = (x as f32 - cx).powi(2) + (y as f32 - cy).powi(2);
            if d2 <= r2 {
                img.put_pixel(x as u32, y as u32, image::Rgb([20, 20, 20]));
            }
        }
    }
}

fn stamp_segment(img: &mut image::RgbImage, a: (f32, f32), b: (f32, f32), r: f32) {
    let len = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
    let steps = ((len / (r * 0.5).max(1.0)).ceil() as i32).max(1);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        stamp_circle(img, a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, r);
    }
}

pub fn export_svg(doc: &DiagramDocument) -> String {
    let page = doc.page();
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\">\n<rect width=\"100%\" height=\"100%\" fill=\"{}\"/>\n",
        page.width, page.height, page.width, page.height, page.bg);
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
            "ink" => ink_svg_body(s),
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
    if page.border > 0 || page.title_block > 0 {
        let i = 22.0f32;
        let (x1, y1) = (page.width - i, page.height - i);
        if page.border >= 1 {
            out.push_str(&format!(
                "<rect x=\"{i}\" y=\"{i}\" width=\"{}\" height=\"{}\" fill=\"none\" stroke=\"#595959\" stroke-width=\"1.4\"/>\n",
                x1 - i, y1 - i));
        }
        if page.border >= 2 {
            let j = i + 7.0;
            out.push_str(&format!(
                "<rect x=\"{j}\" y=\"{j}\" width=\"{}\" height=\"{}\" fill=\"none\" stroke=\"#595959\" stroke-width=\"0.8\"/>\n",
                page.width - 2.0 * j, page.height - 2.0 * j));
        }
        if page.title_block > 0 {
            let bh = 46.0f32;
            let by = if page.title_block == 1 { y1 - bh } else { i };
            out.push_str(&format!(
                "<rect x=\"{i}\" y=\"{by}\" width=\"{}\" height=\"{bh}\" fill=\"#f2f2f2\" stroke=\"#595959\"/>\n",
                x1 - i));
            let title = doc.title.replace('&', "&amp;").replace('<', "&lt;");
            out.push_str(&format!(
                "<text x=\"{}\" y=\"{}\" font-size=\"13\" fill=\"#333333\">{}</text>\n",
                i + 10.0, by + bh / 2.0 + 4.0, title));
        }
    }
    out.push_str("</svg>\n");
    out
}

// ================================================================ themes (Design tab)
pub struct ThemeDef {
    pub name: &'static str,
    pub bg: &'static str,
    pub fill: &'static str,
    pub stroke: &'static str,
    pub accents: [&'static str; 4],
}

pub const THEMES: &[ThemeDef] = &[
    ThemeDef { name: "Office", bg: "#ffffff", fill: "#dae8fc", stroke: "#6c8ebf",
               accents: ["#2e75b6", "#5b9bd5", "#a6a6a6", "#ffc000"] },
    ThemeDef { name: "Plain", bg: "#ffffff", fill: "#ffffff", stroke: "#808080",
               accents: ["#f2f2f2", "#d9d9d9", "#bfbfbf", "#808080"] },
    ThemeDef { name: "Warm", bg: "#fff9f2", fill: "#fbe4d5", stroke: "#c55a11",
               accents: ["#ed7d31", "#c55a11", "#f4b183", "#a6a6a6"] },
    ThemeDef { name: "Green", bg: "#f8fbf5", fill: "#e2efda", stroke: "#548235",
               accents: ["#70ad47", "#548235", "#a9d08e", "#385723"] },
    ThemeDef { name: "Twilight", bg: "#f5f6fa", fill: "#ddebf7", stroke: "#2f5597",
               accents: ["#2f5597", "#7030a0", "#5b9bd5", "#bf8f00"] },
    ThemeDef { name: "Ion", bg: "#f2f9fd", fill: "#dbe9f6", stroke: "#6c8ebf",
               accents: ["#6c8ebf", "#a9c4e4", "#8eaadb", "#2e75b6"] },
];

// ------------------------------------------------------------ data linking (Data tab)
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct DataSource {
    pub id: String,
    pub name: String,
    pub path: String,
    pub key: String,
    pub columns: Vec<String>,
    pub rows: Vec<std::collections::BTreeMap<String, String>>,
}

fn theme_tile(ui: &mut egui::Ui, t: &ThemeDef, selected: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(84.0, 50.0),
                                              egui::Sense::click());
    let painter = ui.painter();
    painter.rect_filled(rect, 3.0, color(t.bg));
    let border = if selected {
        egui::Color32::from_rgb(0x1F, 0x6F, 0xD2)
    } else {
        egui::Color32::from_rgb(0xB0, 0xB0, 0xB0)
    };
    painter.rect_stroke(rect, 3.0,
        egui::Stroke::new(if selected { 1.8 } else { 0.8 }, border));
    let s2 = egui::Rect::from_min_size(
        egui::pos2(rect.max.x - 30.0, rect.min.y + 13.0), egui::vec2(24.0, 24.0));
    let s1 = egui::Rect::from_min_size(
        egui::pos2(rect.max.x - 42.0, rect.min.y + 5.0), egui::vec2(24.0, 24.0));
    painter.rect_filled(s2, 2.0, color(t.accents[1]));
    painter.rect_stroke(s2, 2.0, egui::Stroke::new(0.7, egui::Color32::GRAY));
    painter.rect_filled(s1, 2.0, color(t.accents[0]));
    painter.rect_stroke(s1, 2.0, egui::Stroke::new(0.7, egui::Color32::GRAY));
    painter.text(egui::pos2(rect.min.x + 7.0, rect.max.y - 13.0),
                 egui::Align2::LEFT_CENTER, "Aa",
                 egui::FontId::proportional(17.0), color(t.accents[0]));
    resp.clicked()
}

fn variant_tile(ui: &mut egui::Ui, t: &ThemeDef, variant: usize,
                selected: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(62.0, 50.0),
                                              egui::Sense::click());
    let painter = ui.painter();
    painter.rect_filled(rect, 3.0, color(t.bg));
    let border = if selected {
        egui::Color32::from_rgb(0x1F, 0x6F, 0xD2)
    } else {
        egui::Color32::from_rgb(0xB0, 0xB0, 0xB0)
    };
    painter.rect_stroke(rect, 3.0,
        egui::Stroke::new(if selected { 1.8 } else { 0.8 }, border));
    let acc: Vec<egui::Color32> = (0..4)
        .map(|k| color(t.accents[(k + variant) % 4])).collect();
    let big = egui::Rect::from_min_size(
        egui::pos2(rect.min.x + 8.0, rect.min.y + 6.0), egui::vec2(26.0, 22.0));
    painter.rect_filled(big, 2.0, acc[0]);
    painter.rect_stroke(big, 2.0, egui::Stroke::new(0.7, egui::Color32::GRAY));
    for k in 0..4 {
        let cell = egui::Rect::from_min_size(
            egui::pos2(rect.min.x + 8.0 + k as f32 * 12.0, rect.max.y - 14.0),
            egui::vec2(10.0, 8.0));
        painter.rect_filled(cell, 1.0, acc[k]);
    }
    resp.clicked()
}

pub fn category_color(cat: &str) -> &'static str {
    const CATS: &[&str] = &["#2e75b6", "#70ad47", "#ffc000", "#ed7d31",
                            "#7030a0", "#c00000", "#00838f", "#8d6e63"];
    let mut h: u32 = 0;
    for b in cat.bytes() {
        h = h.wrapping_mul(31).wrapping_add(b as u32);
    }
    CATS[(h as usize) % CATS.len()]
}

fn dg_tile(ui: &mut egui::Ui, kind: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(58.0, 40.0),
                                              egui::Sense::click());
    let painter = ui.painter();
    painter.rect_filled(rect, 3.0, egui::Color32::from_rgb(0xF7, 0xF7, 0xF7));
    painter.rect_stroke(rect, 3.0,
        egui::Stroke::new(0.8, egui::Color32::from_rgb(0xB0, 0xB0, 0xB0)));
    let inner = rect.shrink(7.0);
    let blue = egui::Color32::from_rgb(0x2E, 0x75, 0xB6);
    let gray = egui::Color32::from_rgb(0x59, 0x59, 0x59);
    match kind {
        "databar" => {
            for i in 0..3 {
                let w = inner.width() * (0.4 + 0.25 * i as f32);
                let r = egui::Rect::from_min_size(
                    egui::pos2(inner.min.x, inner.min.y + 2.0 + i as f32 * 9.0),
                    egui::vec2(w, 5.0));
                painter.rect_filled(r, 1.0, blue);
            }
        }
        "callout" => {
            painter.rect_stroke(inner, 2.0, egui::Stroke::new(1.0, gray));
            for i in 0..2 {
                let y = inner.min.y + 6.0 + i as f32 * 8.0;
                painter.line_segment(
                    [egui::pos2(inner.min.x + 4.0, y),
                     egui::pos2(inner.max.x - 4.0, y)],
                    egui::Stroke::new(1.6, gray));
            }
        }
        "colorby" => {
            let cols = ["#2e75b6", "#70ad47", "#ffc000", "#ed7d31"];
            for i in 0..4 {
                let r = egui::Rect::from_min_size(
                    egui::pos2(inner.min.x + (i % 2) as f32 * 14.0,
                               inner.min.y + (i / 2) as f32 * 13.0),
                    egui::vec2(12.0, 11.0));
                painter.rect_filled(r, 1.0, color(cols[i]));
            }
        }
        "phone" => {
            painter.text(rect.center(), egui::Align2::CENTER_CENTER, "\u{260e}",
                         egui::FontId::proportional(20.0), blue);
        }
        "mail" => {
            painter.rect_stroke(inner, 1.0, egui::Stroke::new(1.4, blue));
            painter.line_segment([inner.min, egui::pos2(inner.center().x, inner.center().y)],
                                 egui::Stroke::new(1.2, blue));
            painter.line_segment([egui::pos2(inner.center().x, inner.center().y), inner.max],
                                 egui::Stroke::new(1.2, blue));
        }
        _ => {}
    }
    resp.clicked()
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

fn pen_swatch(ui: &mut egui::Ui, hexv: &str, width: f32, highlighter: bool,
              selected: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(52.0, 22.0),
                                              egui::Sense::click());
    let painter = ui.painter();
    let col = color(hexv);
    painter.rect_filled(rect, 3.0, egui::Color32::from_rgb(0xF7, 0xF7, 0xF7));
    let border = if selected {
        egui::Color32::from_rgb(0x1F, 0x6F, 0xD2)
    } else {
        egui::Color32::from_rgb(0xB0, 0xB0, 0xB0)
    };
    painter.rect_stroke(rect, 3.0,
        egui::Stroke::new(if selected { 1.8 } else { 0.8 }, border));
    let mid = rect.center().y;
    let mut pts = Vec::new();
    for i in 0..=14 {
        let t = i as f32 / 14.0;
        let x = rect.min.x + 4.0 + t * (rect.width() - 16.0);
        let y = mid + (t * 6.2831 * 1.5).sin() * 3.0;
        pts.push(egui::pos2(x, y));
    }
    if highlighter {
        let band = egui::Color32::from_rgba_unmultiplied(
            col.r(), col.g(), col.b(), 120);
        painter.add(egui::Shape::line(pts.clone(), egui::Stroke::new(9.0, band)));
    }
    let wpx = (width * 1.1).clamp(1.0, 4.0);
    painter.add(egui::Shape::line(pts, egui::Stroke::new(wpx, col)));
    let tip = vec![
        egui::pos2(rect.max.x - 2.0, rect.min.y + 3.0),
        egui::pos2(rect.max.x - 10.0, rect.min.y + 10.0),
        egui::pos2(rect.max.x - 3.0, rect.max.y - 3.0),
    ];
    painter.add(egui::Shape::convex_polygon(
        tip, egui::Color32::from_rgb(0x8A, 0x8A, 0x8A), egui::Stroke::NONE));
    resp.clicked()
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

    fn insert_chart(&mut self, kind: &str) {
        let data = sample_chart_data();
        let id = self.insert_svg_shape("Chart", chart_svg(&data, kind), 300.0, 200.0, false, "Chart");
        if let Some(s) = self.doc.page_mut().shapes.iter_mut().find(|s| s.id == id) {
            write_chart_data(s, &data, kind);
            s.text = String::new();
        }
        self.status = "Chart inserted with sample data. Double-click it to edit the embedded data, or import a spreadsheet via Insert > Chart > From Spreadsheet.".into();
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

const CHART_COLORS: [&str; 6] = ["#6c8ebf", "#82b366", "#d79b00", "#b85450", "#9673a6", "#6a9fb5"];
const PLOT_X0: f32 = 36.0;
const PLOT_X1: f32 = 292.0;
const PLOT_Y0: f32 = 22.0;
const PLOT_Y1: f32 = 166.0;

fn fmt_num(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 { format!("{}", n as i64) } else { format!("{n:.2}") }
}

fn nice_ceiling(max: f64) -> f64 {
    if !(max > 0.0) { return 1.0; }
    let p = 10f64.powf(max.log10().floor());
    let m = max / p;
    let s = if m <= 1.0 { 1.0 } else if m <= 2.0 { 2.0 } else if m <= 5.0 { 5.0 } else { 10.0 };
    s * p
}

/// Geometry-only chart drawing in a 300x200 viewBox; the text labels
/// (axes, categories, legend) are drawn by `draw_chart_labels` so the
/// mini SVG engine never has to render text.
fn chart_svg(data: &ChartData, kind: &str) -> String {
    let mut out = String::from("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 300 200\">");
    out.push_str("<rect x=\"0\" y=\"0\" width=\"300\" height=\"200\" fill=\"#ffffff\"/>");
    let maxv = data.series.iter().flat_map(|(_, v)| v.iter().cloned()).fold(0.0f64, f64::max);
    let ceil = nice_ceiling(maxv);
    let pw = PLOT_X1 - PLOT_X0;
    let ph = PLOT_Y1 - PLOT_Y0;
    let val = |vals: &Vec<f64>, i: usize| vals.get(i).cloned().unwrap_or(0.0).max(0.0);
    match kind {
        "bar" => {
            for f in 0..=4 {
                let x = PLOT_X0 + pw * f as f32 / 4.0;
                out.push_str(&format!("<line x1=\"{x:.1}\" y1=\"{PLOT_Y0}\" x2=\"{x:.1}\" y2=\"{PLOT_Y1}\" stroke=\"#e0e0e0\" stroke-width=\"1\"/>"));
            }
            let n = data.categories.len().max(1);
            let slot = ph / n as f32;
            let ns = data.series.len().max(1);
            for ci in 0..data.categories.len() {
                for (si, (_, vals)) in data.series.iter().enumerate() {
                    let bh = slot * 0.7 / ns as f32;
                    let y = PLOT_Y0 + ci as f32 * slot + slot * 0.15 + si as f32 * bh;
                    let w = (val(vals, ci) / ceil) as f32 * pw;
                    out.push_str(&format!("<rect x=\"{PLOT_X0}\" y=\"{y:.1}\" width=\"{w:.1}\" height=\"{bh:.1}\" fill=\"{}\"/>", CHART_COLORS[si % 6]));
                }
            }
        }
        "line" => {
            for f in 0..=4 {
                let y = PLOT_Y1 - ph * f as f32 / 4.0;
                out.push_str(&format!("<line x1=\"{PLOT_X0}\" y1=\"{y:.1}\" x2=\"{PLOT_X1}\" y2=\"{y:.1}\" stroke=\"#e0e0e0\" stroke-width=\"1\"/>"));
            }
            let n = data.categories.len().max(1);
            let slot = pw / n as f32;
            for (si, (_, vals)) in data.series.iter().enumerate() {
                let pts: Vec<String> = (0..data.categories.len()).map(|ci| {
                    format!("{:.1},{:.1}", PLOT_X0 + slot * (ci as f32 + 0.5),
                            PLOT_Y1 - (val(vals, ci) / ceil) as f32 * ph)
                }).collect();
                out.push_str(&format!("<polyline points=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"2\"/>", pts.join(" "), CHART_COLORS[si % 6]));
                for p in &pts {
                    let mut it = p.split(',');
                    let (x, y) = (it.next().unwrap_or("0"), it.next().unwrap_or("0"));
                    out.push_str(&format!("<circle cx=\"{x}\" cy=\"{y}\" r=\"2.6\" fill=\"{}\"/>", CHART_COLORS[si % 6]));
                }
            }
        }
        "pie" => {
            let vals: Vec<f64> = data.series.first().map(|(_, v)| v.clone()).unwrap_or_default();
            let total: f64 = vals.iter().sum();
            if total > 0.0 {
                let (cx, cy, r) = (102.0f32, 96.0f32, 66.0f32);
                let mut ang = -std::f32::consts::FRAC_PI_2;
                for (i, v) in vals.iter().enumerate() {
                    let frac = (v / total) as f32;
                    let sweep = frac * std::f32::consts::TAU;
                    let steps = ((frac * 28.0).ceil() as usize).max(1);
                    let mut pts = vec![format!("{cx},{cy}")];
                    for s in 0..=steps {
                        let a = ang + sweep * s as f32 / steps as f32;
                        pts.push(format!("{:.1},{:.1}", cx + r * a.cos(), cy + r * a.sin()));
                    }
                    out.push_str(&format!("<polygon points=\"{}\" fill=\"{}\" stroke=\"#ffffff\" stroke-width=\"1.5\"/>", pts.join(" "), CHART_COLORS[i % 6]));
                    ang += sweep;
                }
            }
        }
        _ => {
            for f in 0..=4 {
                let y = PLOT_Y1 - ph * f as f32 / 4.0;
                out.push_str(&format!("<line x1=\"{PLOT_X0}\" y1=\"{y:.1}\" x2=\"{PLOT_X1}\" y2=\"{y:.1}\" stroke=\"#e0e0e0\" stroke-width=\"1\"/>"));
            }
            let n = data.categories.len().max(1);
            let slot = pw / n as f32;
            let ns = data.series.len().max(1);
            let bw = slot * 0.7 / ns as f32;
            for ci in 0..data.categories.len() {
                for (si, (_, vals)) in data.series.iter().enumerate() {
                    let h = (val(vals, ci) / ceil) as f32 * ph;
                    let x = PLOT_X0 + ci as f32 * slot + slot * 0.15 + si as f32 * bw;
                    out.push_str(&format!("<rect x=\"{x:.1}\" y=\"{:.1}\" width=\"{bw:.1}\" height=\"{h:.1}\" fill=\"{}\"/>", PLOT_Y1 - h, CHART_COLORS[si % 6]));
                }
            }
        }
    }
    if kind != "pie" {
        out.push_str(&format!("<line x1=\"{PLOT_X0}\" y1=\"{PLOT_Y0}\" x2=\"{PLOT_X0}\" y2=\"{PLOT_Y1}\" stroke=\"#666666\" stroke-width=\"1.5\"/>"));
        out.push_str(&format!("<line x1=\"{PLOT_X0}\" y1=\"{PLOT_Y1}\" x2=\"{PLOT_X1}\" y2=\"{PLOT_Y1}\" stroke=\"#666666\" stroke-width=\"1.5\"/>"));
    }
    out.push_str("</svg>");
    out
}

fn truncate_label(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.to_string() }
    else { format!("{}...", s.chars().take(n).collect::<String>()) }
}

/// Axis tick labels, category labels and the legend for a chart shape,
/// drawn with egui text in the same 300x200 coordinate space the SVG
/// geometry uses.
fn draw_chart_labels(painter: &egui::Painter, rect: egui::Rect, data: &ChartData, kind: &str) {
    let sx = rect.width() / 300.0;
    let sy = rect.height() / 200.0;
    let k = sx.min(sy).max(0.4);
    let at = |x: f32, y: f32| egui::pos2(rect.left() + x * sx, rect.top() + y * sy);
    let font = egui::FontId::proportional(9.5 * k);
    let dark = egui::Color32::from_rgb(50, 50, 50);
    let ceil = nice_ceiling(data.series.iter().flat_map(|(_, v)| v.iter().cloned()).fold(0.0f64, f64::max));
    let pw = PLOT_X1 - PLOT_X0;
    let ph = PLOT_Y1 - PLOT_Y0;
    if kind == "pie" {
        let vals: Vec<f64> = data.series.first().map(|(_, v)| v.clone()).unwrap_or_default();
        let total: f64 = vals.iter().sum::<f64>();
        for (i, cat) in data.categories.iter().enumerate() {
            let y = 42.0 + i as f32 * 15.0;
            painter.rect_filled(egui::Rect::from_min_size(at(192.0, y - 4.0), egui::vec2(8.0 * k, 8.0 * k)), 1.0, color(CHART_COLORS[i % 6]));
            let pct = if total > 0.0 { vals.get(i).cloned().unwrap_or(0.0) / total * 100.0 } else { 0.0 };
            painter.text(at(204.0, y), egui::Align2::LEFT_CENTER,
                         format!("{} - {:.0}%", truncate_label(cat, 10), pct), font.clone(), dark);
        }
        return;
    }
    if data.series.len() > 1 {
        let mut x = PLOT_X0;
        for (si, (name, _)) in data.series.iter().enumerate() {
            painter.rect_filled(egui::Rect::from_min_size(at(x, 6.0), egui::vec2(8.0 * k, 8.0 * k)), 1.0, color(CHART_COLORS[si % 6]));
            painter.text(at(x + 12.0, 10.0), egui::Align2::LEFT_CENTER, name, font.clone(), dark);
            x += 22.0 + name.chars().count() as f32 * 5.4;
        }
    }
    if kind == "bar" {
        for f in 0..=4 {
            let x = PLOT_X0 + pw * f as f32 / 4.0;
            painter.text(at(x, PLOT_Y1 + 11.0), egui::Align2::CENTER_CENTER, fmt_num(ceil * f as f64 / 4.0), font.clone(), dark);
        }
        let n = data.categories.len().max(1);
        let slot = ph / n as f32;
        for (i, cat) in data.categories.iter().enumerate() {
            painter.text(at(PLOT_X0 - 4.0, PLOT_Y0 + slot * (i as f32 + 0.5)), egui::Align2::RIGHT_CENTER, truncate_label(cat, 5), font.clone(), dark);
        }
    } else {
        for f in 0..=4 {
            let y = PLOT_Y1 - ph * f as f32 / 4.0;
            painter.text(at(PLOT_X0 - 4.0, y), egui::Align2::RIGHT_CENTER, fmt_num(ceil * f as f64 / 4.0), font.clone(), dark);
        }
        let n = data.categories.len().max(1);
        let slot = pw / n as f32;
        for (i, cat) in data.categories.iter().enumerate() {
            painter.text(at(PLOT_X0 + slot * (i as f32 + 0.5), PLOT_Y1 + 11.0), egui::Align2::CENTER_CENTER, truncate_label(cat, 8), font.clone(), dark);
        }
    }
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

    fn t_shape(app: &mut DiagramApp, kind: &str, x: f32, y: f32) -> String {
        let id = next_id("shape");
        let mut sh = Shape::new(id.clone(), kind, x, y, 120.0, 60.0);
        sh.fill = "#dae8fc".into();
        sh.stroke = "#6c8ebf".into();
        app.doc.page_mut().shapes.push(sh);
        id
    }

    #[test]
    fn theme_apply_and_remap() {
        let mut app = DiagramApp::new();
        let a = t_shape(&mut app, "rect", 50.0, 50.0);
        let b = t_shape(&mut app, "ellipse", 300.0, 50.0);
        app.apply_theme(2, 0); // Warm
        {
            let page = app.doc.page();
            assert_eq!(page.bg, "#fff9f2");
            let sa = page.shape(&a).unwrap();
            let sb = page.shape(&b).unwrap();
            assert_eq!(sa.fill, "#ed7d31"); // accent slot 0
            assert_eq!(sb.fill, "#c55a11"); // accent slot 1
            assert_eq!(sa.stroke, "#c55a11");
        }
        app.apply_theme(3, 0); // Green: same slots remapped
        let page = app.doc.page();
        assert_eq!(page.shape(&a).unwrap().fill, "#70ad47");
        assert_eq!(page.shape(&b).unwrap().fill, "#548235");
        assert_eq!(page.bg, "#f8fbf5");
        // variant rotates accents
        app.apply_theme(3, 1);
        assert_eq!(app.doc.page().shape(&a).unwrap().fill, "#548235");
    }

    #[test]
    fn auto_size_and_relayout() {
        let mut app = DiagramApp::new();
        t_shape(&mut app, "rect", 500.0, 400.0);
        t_shape(&mut app, "rect", 700.0, 500.0);
        app.auto_size_page();
        {
            let page = app.doc.page();
            let minx = page.shapes.iter().map(|sh| sh.x).fold(f32::MAX, f32::min);
            assert!((minx - 40.0).abs() < 0.01, "min x should be the margin, got {minx}");
            assert!(page.width < 1122.0, "page should shrink, got {}", page.width);
        }
        app.relayout("grid");
        let page = app.doc.page();
        let p0 = (page.shapes[0].x, page.shapes[0].y);
        let p1 = (page.shapes[1].x, page.shapes[1].y);
        assert!(p0 != p1, "grid must separate shapes");
        // hierarchical with a connector: target goes below source
        let mut app2 = DiagramApp::new();
        let a = t_shape(&mut app2, "rect", 400.0, 300.0);
        let b = t_shape(&mut app2, "rect", 420.0, 320.0);
        app2.doc.page_mut().connectors.push(Connector::new(next_id("conn"), &a, &b));
        app2.relayout("hier_down");
        let page = app2.doc.page();
        assert!(page.shape(&b).unwrap().y > page.shape(&a).unwrap().y,
                "connected target must be placed below its source");
    }

    #[test]
    fn data_read_table_csv() {
        let path = std::env::temp_dir().join("vmap-test-table.csv");
        std::fs::write(&path, "Name,Status,Load\nPump A,OK,40\nPump B,Fault,85\n").unwrap();
        let (headers, rows, _) = read_table(&path).unwrap();
        assert_eq!(headers, vec!["Name", "Status", "Load"]);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1][1], "Fault");
        assert_eq!(rows[0][2], "40");
    }

    #[test]
    fn data_link_graphics_and_legend() {
        let mut app = DiagramApp::new();
        let a = t_shape(&mut app, "rect", 50.0, 50.0);
        let b = t_shape(&mut app, "rect", 300.0, 50.0);
        app.doc.page_mut().shapes.iter_mut().find(|x| x.id == a).unwrap().text = "Pump A".into();
        app.doc.page_mut().shapes.iter_mut().find(|x| x.id == b).unwrap().text = "Pump B".into();
        let src = DataSource {
            id: "ds1".into(), name: "pumps".into(), path: String::new(),
            key: "Name".into(),
            columns: vec!["Name".into(), "Status".into(), "Load".into()],
            rows: vec![
                [("Name".into(), "Pump A".into()), ("Status".into(), "OK".into()),
                 ("Load".into(), "40".into())].into_iter().collect(),
                [("Name".into(), "Pump B".into()), ("Status".into(), "Fault".into()),
                 ("Load".into(), "85".into())].into_iter().collect(),
            ],
        };
        app.set_data_sources(vec![src]);
        app.active_source = Some("ds1".into());
        let linked = app.link_shapes_to_active(true);
        assert_eq!(linked, 2);
        let sa = app.doc.page().shape(&a).unwrap().clone();
        assert_eq!(DiagramApp::shape_data_map(&sa).get("Status").map(|v| v.as_str()),
                   Some("OK"));
        assert_eq!(ex_str(&sa, "data_key"), Some("Pump A"));
        // data graphics: color-by Status + legend
        let cfg = DgConfig { shape_ids: vec![a.clone(), b.clone()],
                             kind: "colorby".into(), field: "Status".into(),
                             icon: String::new() };
        app.apply_dg(&cfg);
        assert_ne!(category_color("OK"), category_color("Fault"));
        let before = app.doc.page().shapes.len();
        app.insert_legend("colorby");
        // title + 2 chips + 2 labels
        assert_eq!(app.doc.page().shapes.len(), before + 5);
        // databar field choice picks the numeric column
        app.dg_apply_all("databar");
        let sa = app.doc.page().shape(&a).unwrap();
        let dg = sa.extras.get("dg").unwrap();
        assert_eq!(dg.get("type").and_then(|v| v.as_str()), Some("databar"));
        assert_eq!(dg.get("field").and_then(|v| v.as_str()), Some("Load"));
        // datasets survive a document JSON round-trip
        let json = serde_json::to_string(&app.doc).unwrap();
        let back: DiagramDocument = serde_json::from_str(&json).unwrap();
        assert!(back.datasets.get("sources").is_some());
    }

    #[test]
    fn process_subprocess_and_validation() {
        let mut app = DiagramApp::new();
        let a = t_shape(&mut app, "rect", 50.0, 50.0);
        let b = t_shape(&mut app, "rect", 300.0, 50.0);
        app.selection = vec![a.clone(), b.clone()];
        app.subprocess_create_from_selection();
        // shapes moved to the new page; one subprocess shape remains here
        assert_eq!(app.doc.pages.len(), 2);
        assert_eq!(app.doc.pages[0].shapes.len(), 1);
        assert_eq!(app.doc.pages[1].shapes.len(), 2);
        let sub = app.doc.pages[0].shapes[0].clone();
        assert!(sub.extras.get("subprocess_page").is_some());
        app.goto_subprocess(&sub);
        assert_eq!(app.doc.current, 1);
        // validation: two text-less shapes, unconnected (no connectors -> skipped),
        // plus duplicates after setting the same text
        app.doc.pages[1].shapes[0].text = "Same".into();
        app.doc.pages[1].shapes[1].text = "Same".into();
        app.check_diagram();
        let rules: Vec<&str> = app.issues.iter().map(|i| i.rule.as_str()).collect();
        assert!(rules.contains(&"duplicate-text"), "issues: {rules:?}");
        // ignoring removes it persistently
        let key = app.issues.iter().find(|i| i.rule == "duplicate-text")
            .unwrap().key();
        app.ignore_issue(&key);
        assert!(app.issues.iter().all(|i| i.key() != key));
        // workflow creation builds a chained 5-step page
        app.workflow_create();
        let wf = app.doc.pages.last().unwrap();
        assert_eq!(wf.shapes.len(), 5);
        assert_eq!(wf.connectors.len(), 4);
    }

    #[test]
    fn process_workflow_export() {
        let mut app = DiagramApp::new();
        let a = t_shape(&mut app, "rect", 50.0, 50.0);
        app.doc.page_mut().shapes.iter_mut().find(|x| x.id == a)
            .unwrap().text = "Approve".into();
        app.workflow_export();
        assert!(app.export_text.contains("Approve"));
        assert!(app.export_text.contains("\"steps\""));
    }

    #[test]
    fn review_spelling_comments_accessibility() {
        let mut app = DiagramApp::new();
        let a = t_shape(&mut app, "rect", 50.0, 50.0);
        app.doc.page_mut().shapes.iter_mut().find(|x| x.id == a)
            .unwrap().text = "The pump is runing fast".into();
        app.spell_check();
        let issue = app.spell_issues.iter().find(|i| i.word == "runing")
            .expect("runing should be flagged");
        assert!(issue.suggestions.contains(&"running".to_string()),
                "suggestions: {:?}", issue.suggestions);
        assert!(app.spell_issues.iter().all(|i| i.word != "pump"));
        // comments
        app.add_comment(&a, "Hassan", "Check this pump");
        app.add_comment(&a, "Hassan", "Second note");
        let sh = app.doc.page().shape(&a).unwrap();
        assert_eq!(DiagramApp::shape_comments(sh).len(), 2);
        // accessibility: dark fill + missing text/tip on a fresh shape
        let b = t_shape(&mut app, "rect", 300.0, 50.0);
        app.doc.page_mut().shapes.iter_mut().find(|x| x.id == b)
            .unwrap().fill = "#101010".into();
        app.check_accessibility();
        let msgs: Vec<&str> = app.issues.iter().map(|i| i.message.as_str()).collect();
        assert!(msgs.iter().any(|m| m.contains("dark fill")), "{msgs:?}");
        assert!(msgs.iter().any(|m| m.contains("no text and no ScreenTip")),
                "{msgs:?}");
    }

    #[test]
    fn review_spelling_persian() {
        let mut app = DiagramApp::new();
        app.proof_lang = "\u{641}\u{627}\u{631}\u{633}\u{6cc}".into();
        let a = t_shape(&mut app, "rect", 50.0, 50.0);
        // correct words incl. a ZWNJ form and Arabic-letter typing of کتاب,
        // plus one typo (کتات for کتاب)
        app.doc.page_mut().shapes.iter_mut().find(|x| x.id == a)
            .unwrap().text = "\u{6a9}\u{62a}\u{627}\u{628} \u{62e}\u{648}\u{628} \u{627}\u{633}\u{62a} \u{648} \u{645}\u{6cc}\u{200c}\u{634}\u{648}\u{62f} \u{648} \u{643}\u{62a}\u{627}\u{628} \u{6a9}\u{62a}\u{627}\u{62a}".into();
        app.spell_check();
        let words: Vec<&str> = app.spell_issues.iter().map(|i| i.word.as_str()).collect();
        assert_eq!(words, vec!["\u{6a9}\u{62a}\u{627}\u{62a}"],
                   "only the typo should be flagged, got: {words:?}");
        let issue = &app.spell_issues[0];
        assert!(issue.suggestions.contains(
            &"\u{6a9}\u{62a}\u{627}\u{628}".to_string()),
            "suggestions: {:?}", issue.suggestions);
    }

    #[test]
    fn design_page_fields_roundtrip() {
        let mut app = DiagramApp::new();
        app.doc.page_mut().bg = "#eaf1fa".into();
        app.doc.page_mut().border = 2;
        app.doc.page_mut().title_block = 1;
        let svg = export_svg(&app.doc);
        assert!(svg.contains("fill=\"#eaf1fa\""), "bg must reach export: {svg}");
        assert!(svg.contains("#595959"), "border must reach export");
        let json = serde_json::to_string(&app.doc).unwrap();
        let back: DiagramDocument = serde_json::from_str(&json).unwrap();
        assert_eq!(back.page().bg, "#eaf1fa");
        assert_eq!(back.page().border, 2);
        assert_eq!(back.page().title_block, 1);
        // old documents without the new fields still load
        let old: DiagramDocument = serde_json::from_str(
            "{\"title\":\"T\",\"pages\":[{\"name\":\"P\",\"shapes\":[],\"connectors\":[]}],\"current\":0,\"masters\":[]}")
            .unwrap_or_else(|_| DiagramDocument::new());
        assert_eq!(old.page().bg, "#ffffff");
    }

    #[test]
    fn seg_dist_basics() {
        let a = egui::pos2(0.0, 0.0);
        let b = egui::pos2(10.0, 0.0);
        assert!((seg_dist(egui::pos2(5.0, 3.0), a, b) - 3.0).abs() < 0.01);
        assert!((seg_dist(egui::pos2(-4.0, 0.0), a, b) - 4.0).abs() < 0.01);
        assert!((seg_dist(egui::pos2(13.0, 4.0), a, b) - 5.0).abs() < 0.01);
    }

    #[test]
    fn ink_finish_and_erase() {
        let mut app = DiagramApp::new();
        app.pen_color = "#e81123".into();
        app.pen_width = 3.5;
        let pts = vec![egui::pos2(100.0, 100.0), egui::pos2(160.0, 120.0),
                       egui::pos2(220.0, 100.0)];
        app.finish_ink(pts);
        {
            let page = app.doc.page();
            assert_eq!(page.shapes.len(), 1);
            let sh = &page.shapes[0];
            assert_eq!(sh.kind, "ink");
            assert_eq!(ex_str(sh, "ink_color"), Some("#e81123"));
            assert_eq!(ink_rel_points(sh).len(), 3);
            assert!(sh.x <= 100.0 && sh.y <= 100.0);
            assert!(sh.x + sh.width >= 220.0 && sh.y + sh.height >= 120.0);
        }
        let svg = export_svg(&app.doc);
        assert!(svg.contains("<path"), "ink must export as a path: {svg}");
        assert!(svg.contains("#e81123"));
        app.erase_ink_at(egui::pos2(160.0, 400.0));
        assert_eq!(app.doc.page().shapes.len(), 1);
        app.erase_ink_at(egui::pos2(130.0, 110.0));
        assert_eq!(app.doc.page().shapes.len(), 0);
    }

    #[test]
    fn ai_b64_vectors() {
        assert_eq!(ai::b64_encode(b""), "");
        assert_eq!(ai::b64_encode(b"f"), "Zg==");
        assert_eq!(ai::b64_encode(b"fo"), "Zm8=");
        assert_eq!(ai::b64_encode(b"foo"), "Zm9v");
        assert_eq!(ai::b64_encode(b"hello world"), "aGVsbG8gd29ybGQ=");
    }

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
    fn legacy_chart_values_still_parse() {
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

// ================================================================ charts: data + spreadsheets
#[derive(Clone, Debug)]
pub struct ChartData {
    pub categories: Vec<String>,
    pub series: Vec<(String, Vec<f64>)>,
}

#[derive(Clone, Debug, PartialEq)]
enum CellVal {
    Empty,
    Num(f64),
    Text(String),
}

struct ChartEditor {
    id: String,
    grid: Vec<Vec<String>>,
    kind: String,
    source: Option<String>,
}

fn sample_chart_data() -> ChartData {
    ChartData {
        categories: vec!["Q1".into(), "Q2".into(), "Q3".into(), "Q4".into()],
        series: vec![
            ("2024".into(), vec![42.0, 68.0, 35.0, 80.0]),
            ("2025".into(), vec![55.0, 49.0, 62.0, 71.0]),
        ],
    }
}

fn write_chart_data(shape: &mut Shape, data: &ChartData, kind: &str) {
    set_ex(shape, "chart", serde_json::json!(true));
    set_ex(shape, "chart_type", serde_json::json!(kind));
    let series: Vec<serde_json::Value> = data.series.iter()
        .map(|(n, v)| serde_json::json!([n, v])).collect();
    set_ex(shape, "chart_data", serde_json::json!({
        "categories": data.categories, "series": series }));
    set_ex(shape, "svg", serde_json::json!(chart_svg(data, kind)));
}

fn chart_data_of(shape: &Shape) -> Option<ChartData> {
    if let Some(cd) = shape.extras.get("chart_data") {
        let categories: Vec<String> = cd.get("categories")?.as_array()?
            .iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect();
        let mut series = Vec::new();
        for s in cd.get("series")?.as_array()? {
            let name = s.get(0)?.as_str()?.to_string();
            let vals: Vec<f64> = s.get(1)?.as_array()?.iter()
                .filter_map(|v| v.as_f64()).collect();
            series.push((name, vals));
        }
        return Some(ChartData { categories, series });
    }
    // Legacy 2.3 charts: a single unnamed series from chart_values.
    let vals = ex_str(shape, "chart_values")?;
    let nums = parse_chart_values(vals);
    if nums.is_empty() { return None; }
    Some(ChartData {
        categories: (1..=nums.len()).map(|i| i.to_string()).collect(),
        series: vec![("Values".into(), nums.iter().map(|v| *v as f64).collect())],
    })
}

/// Spreadsheet grid -> chart data. Convention (same as Excel charts):
/// an optional header row of series names, an optional first column of
/// category labels, numbers everywhere else.
fn chart_data_from_cells(cells: &[Vec<CellVal>]) -> ChartData {
    let empty = ChartData { categories: vec![], series: vec![] };
    let mut rows: Vec<Vec<CellVal>> = cells.to_vec();
    while rows.last().map(|r| r.iter().all(|c| *c == CellVal::Empty)).unwrap_or(false) { rows.pop(); }
    let mut width = rows.iter().map(|r| r.len()).max().unwrap_or(0);
    while width > 0 && rows.iter().all(|r| r.get(width - 1).cloned().unwrap_or(CellVal::Empty) == CellVal::Empty) {
        width -= 1;
    }
    if rows.is_empty() || width == 0 { return empty; }
    let get = |r: usize, c: usize| rows[r].get(c).cloned().unwrap_or(CellVal::Empty);
    let num_of = |c: &CellVal| match c {
        CellVal::Num(n) => *n,
        CellVal::Text(t) => t.trim().parse().unwrap_or(0.0),
        CellVal::Empty => 0.0,
    };
    let text_of = |c: &CellVal| match c {
        CellVal::Text(t) => t.clone(),
        CellVal::Num(n) => fmt_num(*n),
        CellVal::Empty => String::new(),
    };
    let header = rows.len() >= 2 && width >= 2
        && (1..width).any(|c| matches!(get(0, c), CellVal::Text(_)))
        && (1..width).any(|c| matches!(get(1, c), CellVal::Num(_)));
    if header {
        let categories: Vec<String> = (1..rows.len()).map(|r| {
            let t = text_of(&get(r, 0));
            if t.is_empty() { format!("Item {r}") } else { t }
        }).collect();
        let series = (1..width).map(|c| {
            let name = {
                let t = text_of(&get(0, c));
                if t.is_empty() { format!("Series {c}") } else { t }
            };
            (name, (1..rows.len()).map(|r| num_of(&get(r, c))).collect::<Vec<f64>>())
        }).collect();
        return ChartData { categories, series };
    }
    let cat_col = width >= 2
        && rows.iter().filter(|r| matches!(r.first(), Some(CellVal::Text(_)))).count() * 2 >= rows.len();
    if cat_col {
        let categories: Vec<String> = (0..rows.len()).map(|r| {
            let t = text_of(&get(r, 0));
            if t.is_empty() { format!("Item {}", r + 1) } else { t }
        }).collect();
        let series = (1..width).map(|c| {
            (format!("Series {c}"), (0..rows.len()).map(|r| num_of(&get(r, c))).collect::<Vec<f64>>())
        }).collect();
        return ChartData { categories, series };
    }
    let categories: Vec<String> = (1..=rows.len()).map(|i| i.to_string()).collect();
    let series = (0..width).map(|c| {
        (format!("Series {}", c + 1), (0..rows.len()).map(|r| num_of(&get(r, c))).collect::<Vec<f64>>())
    }).collect();
    ChartData { categories, series }
}

fn grid_of_data(data: &ChartData) -> Vec<Vec<String>> {
    let mut grid = Vec::new();
    let mut head = vec![String::new()];
    for (name, _) in &data.series { head.push(name.clone()); }
    grid.push(head);
    for (i, cat) in data.categories.iter().enumerate() {
        let mut row = vec![cat.clone()];
        for (_, vals) in &data.series {
            row.push(vals.get(i).map(|v| fmt_num(*v)).unwrap_or_default());
        }
        grid.push(row);
    }
    grid
}

fn chart_data_from_grid(grid: &[Vec<String>]) -> ChartData {
    let empty = ChartData { categories: vec![], series: vec![] };
    if grid.len() < 2 || grid[0].len() < 2 { return empty; }
    let w = grid[0].len();
    let series = (1..w).map(|c| {
        let name = {
            let t = grid[0][c].trim().to_string();
            if t.is_empty() { format!("Series {c}") } else { t }
        };
        (name, (1..grid.len()).map(|r| {
            grid[r].get(c).and_then(|s| s.trim().parse::<f64>().ok()).unwrap_or(0.0)
        }).collect::<Vec<f64>>())
    }).collect();
    let categories = (1..grid.len()).map(|r| {
        let t = grid[r].first().cloned().unwrap_or_default().trim().to_string();
        if t.is_empty() { format!("Item {r}") } else { t }
    }).collect();
    ChartData { categories, series }
}

fn csv_cell(s: &str) -> CellVal {
    let t = s.trim();
    if t.is_empty() { CellVal::Empty }
    else if let Ok(n) = t.parse::<f64>() { CellVal::Num(n) }
    else { CellVal::Text(t.to_string()) }
}

fn parse_csv(text: &str, sep: char) -> Vec<Vec<CellVal>> {
    let mut rows = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() { continue; }
        let mut fields = Vec::new();
        let mut cur = String::new();
        let mut chars = line.chars().peekable();
        let mut quoted = false;
        while let Some(ch) = chars.next() {
            if quoted {
                if ch == '"' {
                    if chars.peek() == Some(&'"') { cur.push('"'); chars.next(); }
                    else { quoted = false; }
                } else { cur.push(ch); }
            } else if ch == '"' && cur.is_empty() {
                quoted = true;
            } else if ch == sep {
                fields.push(std::mem::take(&mut cur));
            } else { cur.push(ch); }
        }
        fields.push(cur);
        rows.push(fields.iter().map(|f| csv_cell(f)).collect());
    }
    rows
}

fn cellval_of(dt: &calamine::Data) -> CellVal {
    use calamine::DataType as _;
    if let Some(s) = dt.get_string() { return CellVal::Text(s.to_string()); }
    if let Some(f) = dt.as_f64() { return CellVal::Num(f); }
    if let Some(b) = dt.get_bool() { return CellVal::Text(b.to_string()); }
    CellVal::Empty
}

macro_rules! first_sheet_cells {
    ($wb:expr) => {{
        let wb = &mut $wb;
        let name = wb.sheet_names().first().cloned()
            .ok_or_else(|| "The workbook has no sheets.".to_string())?;
        let range = wb.worksheet_range(&name).map_err(|e| e.to_string())?;
        let cells: Vec<Vec<CellVal>> = range.rows()
            .map(|row| row.iter().map(cellval_of).collect()).collect();
        (cells, name)
    }};
}

fn cellval_string(v: &CellVal) -> String {
    match v {
        CellVal::Text(t) => t.clone(),
        CellVal::Num(n) => {
            if n.fract() == 0.0 && n.abs() < 1e15 {
                format!("{}", *n as i64)
            } else {
                format!("{n}")
            }
        }
        CellVal::Empty => String::new(),
    }
}

/// Read a raw table (headers + string rows) from .xlsx/.xlsm/.ods/.csv/.tsv.
pub fn read_table(path: &std::path::Path)
        -> Result<(Vec<String>, Vec<Vec<String>>, String), String> {
    use calamine::Reader as _;
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let (cells, sheet): (Vec<Vec<CellVal>>, String) = if ext == "csv" || ext == "tsv" {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("Cannot read file: {e}"))?;
        let sep = if ext == "tsv" { '\t' }
            else if text.lines().next()
                .map(|l| l.matches(';').count() > l.matches(',').count())
                .unwrap_or(false) { ';' } else { ',' };
        (parse_csv(&text, sep), "CSV".into())
    } else if ext == "ods" {
        let mut wb: calamine::Ods<_> = calamine::open_workbook(path)
            .map_err(|e: calamine::OdsError| e.to_string())?;
        first_sheet_cells!(wb)
    } else if ext == "xlsx" || ext == "xlsm" {
        let mut wb: calamine::Xlsx<_> = calamine::open_workbook(path)
            .map_err(|e: calamine::XlsxError| e.to_string())?;
        first_sheet_cells!(wb)
    } else {
        return Err(format!("Unsupported data file: .{ext} (use .xlsx, .ods or .csv)"));
    };
    let mut iter = cells.into_iter();
    let headers: Vec<String> = iter.next().unwrap_or_default().iter()
        .map(cellval_string).collect();
    if headers.is_empty() || headers.iter().all(|h| h.is_empty()) {
        return Err("The file has no header row.".into());
    }
    let rows: Vec<Vec<String>> = iter
        .filter(|r| r.iter().any(|c| !cellval_string(c).is_empty()))
        .map(|r| r.iter().map(cellval_string).collect())
        .collect();
    Ok((headers, rows, sheet))
}

/// Read chart data from a spreadsheet file: .xlsx/.xlsm (Excel),
/// .ods (LibreOffice) or .csv/.tsv. Returns the data and the sheet
/// name that was used. Public so the binary's --import-test mode and
/// the chart editor share exactly one code path.
pub fn read_spreadsheet(path: &std::path::Path) -> Result<(ChartData, String), String> {
    use calamine::Reader as _;
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if ext == "csv" || ext == "tsv" {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("Cannot read file: {e}"))?;
        let sep = if ext == "tsv" { '\t' }
            else if text.lines().next().map(|l| l.matches(';').count() > l.matches(',').count()).unwrap_or(false) { ';' }
            else { ',' };
        return Ok((chart_data_from_cells(&parse_csv(&text, sep)), "CSV".into()));
    }
    let (cells, sheet) = if ext == "ods" {
        let mut wb: calamine::Ods<_> = calamine::open_workbook(path)
            .map_err(|e: calamine::OdsError| e.to_string())?;
        first_sheet_cells!(wb)
    } else if ext == "xlsx" || ext == "xlsm" {
        let mut wb: calamine::Xlsx<_> = calamine::open_workbook(path)
            .map_err(|e: calamine::XlsxError| e.to_string())?;
        first_sheet_cells!(wb)
    } else {
        return Err(format!("Unsupported spreadsheet type: .{ext} (use .xlsx, .ods or .csv)"));
    };
    Ok((chart_data_from_cells(&cells), sheet))
}

impl DiagramApp {
    fn insert_chart_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Spreadsheets", &["xlsx", "xlsm", "ods", "csv", "tsv"])
            .set_title("Chart from Spreadsheet").pick_file() else { return };
        match read_spreadsheet(&path) {
            Ok((data, sheet)) => {
                if data.categories.is_empty() || data.series.is_empty() {
                    self.status = "No numeric data found in that spreadsheet.".into();
                    return;
                }
                let (nc, ns) = (data.categories.len(), data.series.len());
                let id = self.insert_svg_shape("Chart", chart_svg(&data, "column"), 300.0, 200.0, false, "Chart");
                if let Some(s) = self.doc.page_mut().shapes.iter_mut().find(|s| s.id == id) {
                    write_chart_data(s, &data, "column");
                    set_ex(s, "chart_source", serde_json::json!(path.to_string_lossy().into_owned()));
                    s.text = String::new();
                }
                self.status = format!("Chart data imported from sheet \"{sheet}\" ({nc} categories, {ns} series) and embedded in the chart. Double-click it to edit the data.");
            }
            Err(e) => { self.status = format!("Import failed: {e}"); }
        }
    }

    fn open_chart_editor(&mut self, id: &str) {
        let Some(shape) = self.doc.page().shapes.iter().find(|s| s.id == id) else { return };
        let Some(data) = chart_data_of(shape) else { return };
        self.chart_editor = Some(ChartEditor {
            id: id.to_string(),
            grid: grid_of_data(&data),
            kind: ex_str(shape, "chart_type").unwrap_or("column").to_string(),
            source: ex_str(shape, "chart_source").map(|v| v.to_string()),
        });
        self.selection = vec![id.to_string()];
        self.status = "Editing chart data - the chart updates as you type.".into();
    }

    fn chart_editor_window(&mut self, ctx: &egui::Context) {
        let Some(mut ed) = self.chart_editor.take() else { return };
        let mut open = true;
        let mut dirty = false;
        let mut close_clicked = false;
        egui::Window::new("Chart Data").open(&mut open).resizable(true)
            .default_size([540.0, 360.0]).show(ctx, |ui| {
            ui.label("This data is embedded in the chart shape and saved with the document.");
            ui.horizontal(|ui| {
                ui.label("Type:");
                for (k, label) in [("column", "Column"), ("bar", "Bar"), ("line", "Line"), ("pie", "Pie")] {
                    if ui.selectable_label(ed.kind == k, label).clicked() {
                        ed.kind = k.into();
                        dirty = true;
                    }
                }
            });
            ui.separator();
            let cols = ed.grid.first().map(|r| r.len()).unwrap_or(0);
            egui::ScrollArea::both().max_height(180.0).show(ui, |ui| {
                egui::Grid::new("chart-grid").striped(true).show(ui, |ui| {
                    for (r, row) in ed.grid.iter_mut().enumerate() {
                        for c in 0..cols {
                            let w = if c == 0 { 110.0 } else { 64.0 };
                            let hint = if r == 0 && c == 0 { "Series ->" } else { "" };
                            let edit = egui::TextEdit::singleline(&mut row[c])
                                .desired_width(w).hint_text(hint);
                            if ui.add(edit).changed() { dirty = true; }
                        }
                        ui.end_row();
                    }
                });
            });
            ui.horizontal(|ui| {
                if ui.button("Add Row").clicked() {
                    let w = ed.grid.first().map(|r| r.len()).unwrap_or(2);
                    ed.grid.push(vec![String::new(); w]);
                    dirty = true;
                }
                if ui.button("Add Series").clicked() {
                    for row in ed.grid.iter_mut() { row.push(String::new()); }
                    dirty = true;
                }
                if ui.button("Delete Last Row").clicked() && ed.grid.len() > 2 {
                    ed.grid.pop();
                    dirty = true;
                }
                if ui.button("Delete Last Series").clicked()
                    && ed.grid.first().map(|r| r.len()).unwrap_or(0) > 2 {
                    for row in ed.grid.iter_mut() { row.pop(); }
                    dirty = true;
                }
            });
            ui.horizontal(|ui| {
                if ui.button("Import Spreadsheet...").clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Spreadsheets", &["xlsx", "xlsm", "ods", "csv", "tsv"])
                        .set_title("Import Chart Data").pick_file() {
                        match read_spreadsheet(&path) {
                            Ok((data, _sheet)) => {
                                ed.grid = grid_of_data(&data);
                                ed.source = Some(path.to_string_lossy().into_owned());
                                dirty = true;
                            }
                            Err(e) => { self.status = format!("Import failed: {e}"); }
                        }
                    }
                }
                if let Some(src) = ed.source.clone() {
                    if ui.button("Re-import from File").clicked() {
                        match read_spreadsheet(std::path::Path::new(&src)) {
                            Ok((data, _)) => { ed.grid = grid_of_data(&data); dirty = true; }
                            Err(e) => { self.status = format!("Re-import failed: {e}"); }
                        }
                    }
                }
                if ui.button("Close").clicked() { close_clicked = true; }
            });
            if let Some(src) = &ed.source {
                ui.label(format!("Source: {src}"));
            }
        });
        if close_clicked { open = false; }
        if dirty {
            let data = chart_data_from_grid(&ed.grid);
            let src = ed.source.clone();
            if let Some(s) = self.doc.page_mut().shapes.iter_mut().find(|s| s.id == ed.id) {
                write_chart_data(s, &data, &ed.kind);
                if let Some(src) = &src {
                    set_ex(s, "chart_source", serde_json::json!(src));
                }
            }
        }
        if open { self.chart_editor = Some(ed); }
    }
}

#[cfg(test)]
mod chart_tests {
    use super::*;

    #[test]
    fn cells_with_header_and_categories() {
        let t = |s: &str| CellVal::Text(s.into());
        let n = |v: f64| CellVal::Num(v);
        let cells = vec![
            vec![CellVal::Empty, t("2024"), t("2025")],
            vec![t("Q1"), n(10.0), n(15.0)],
            vec![t("Q2"), n(20.0), n(25.0)],
        ];
        let d = chart_data_from_cells(&cells);
        assert_eq!(d.categories, vec!["Q1", "Q2"]);
        assert_eq!(d.series.len(), 2);
        assert_eq!(d.series[0], ("2024".to_string(), vec![10.0, 20.0]));
        assert_eq!(d.series[1], ("2025".to_string(), vec![15.0, 25.0]));
    }

    #[test]
    fn cells_all_numeric() {
        let n = |v: f64| CellVal::Num(v);
        let cells = vec![vec![n(1.0), n(2.0)], vec![n(3.0), n(4.0)]];
        let d = chart_data_from_cells(&cells);
        assert_eq!(d.categories, vec!["1", "2"]);
        assert_eq!(d.series.len(), 2);
        assert_eq!(d.series[0].1, vec![1.0, 3.0]);
    }

    #[test]
    fn csv_and_grid_roundtrip() {
        let cells = parse_csv(",North,South\nSpring,12,8\nSummer,19,14\n", ',');
        let d = chart_data_from_cells(&cells);
        assert_eq!(d.categories, vec!["Spring", "Summer"]);
        assert_eq!(d.series[0], ("North".to_string(), vec![12.0, 19.0]));
        let grid = grid_of_data(&d);
        let d2 = chart_data_from_grid(&grid);
        assert_eq!(d2.categories, d.categories);
        assert_eq!(d2.series, d.series);
    }

    #[test]
    fn chart_types_render() {
        let d = sample_chart_data();
        let col = chart_svg(&d, "column");
        assert_eq!(col.matches("<rect").count(), 1 + 8);
        assert!(chart_svg(&d, "line").contains("<polyline"));
        assert!(chart_svg(&d, "pie").contains("<polygon"));
        assert!(chart_svg(&d, "bar").contains("<rect"));
        assert_eq!(nice_ceiling(83.0), 100.0);
        assert_eq!(nice_ceiling(4.0), 5.0);
    }
}

// ================================================================ File backstage (Visio-style) + recent documents
#[derive(Clone, Copy, PartialEq)]
enum BackstageTab {
    Home,
    New,
    Open,
    Import,
    Info,
    Print,
    Share,
    Export,
    Account,
    Feedback,
    Options,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct RecentDoc {
    name: String,
    path: String,
    #[serde(default)]
    pinned: bool,
    #[serde(default)]
    modified: String,
}

fn recents_path() -> std::path::PathBuf {
    let home = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_else(|_| ".".into());
    std::path::PathBuf::from(home).join(".vmap-studio-recents.json")
}

fn load_recents() -> Vec<RecentDoc> {
    std::fs::read_to_string(recents_path()).ok()
        .and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn save_recents(list: &[RecentDoc]) {
    if let Ok(t) = serde_json::to_string_pretty(list) {
        let _ = std::fs::write(recents_path(), t);
    }
}

fn modified_label(path: &std::path::Path) -> String {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| {
            let (y, mo, da) = civil_from_days((d.as_secs() / 86400) as i64);
            format!("{y}-{mo:02}-{da:02}")
        })
        .unwrap_or_default()
}

fn urlencode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn bs_item(ui: &mut egui::Ui, label: &str, selected: bool) -> bool {
    let fill = if selected { egui::Color32::from_rgb(43, 87, 154) }
        else { egui::Color32::TRANSPARENT };
    let b = egui::Button::new(egui::RichText::new(label)
        .color(egui::Color32::from_rgb(240, 240, 240)).size(14.0))
        .fill(fill).stroke(egui::Stroke::NONE);
    ui.add_sized([184.0, 30.0], b).clicked()
}

fn bs_heading(ui: &mut egui::Ui, text: &str) {
    ui.label(egui::RichText::new(text).size(22.0).strong());
    ui.add_space(6.0);
}

impl DiagramApp {
    pub fn open_path(&mut self, path: &std::path::Path) {
        match std::fs::read_to_string(path) {
            Ok(text) => match serde_json::from_str::<DiagramDocument>(&text) {
                Ok(mut doc) => {
                    for m in &self.masters {
                        if !doc.masters.iter().any(|x| x.id == m.id) {
                            doc.masters.push(m.clone());
                        }
                    }
                    self.doc = doc;
                    self.selection.clear();
                    self.current_path = Some(path.to_string_lossy().into_owned());
                    self.status = format!("Opened {}", path.display());
                    self.note_recent(path);
                }
                Err(e) => self.status = format!("Open failed: {e}"),
            },
            Err(e) => self.status = format!("Open failed: {e}"),
        }
    }

    fn note_recent(&mut self, path: &std::path::Path) {
        let p = path.to_string_lossy().into_owned();
        let pinned = self.recents.iter().find(|r| r.path == p)
            .map(|r| r.pinned).unwrap_or(false);
        self.recents.retain(|r| r.path != p);
        self.recents.insert(0, RecentDoc {
            name: path.file_name().map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| p.clone()),
            path: p,
            pinned,
            modified: modified_label(path),
        });
        self.recents.truncate(12);
        save_recents(&self.recents);
    }

    fn save_to_current(&mut self) {
        let Some(p) = self.current_path.clone() else {
            self.save_dialog();
            return;
        };
        match serde_json::to_string_pretty(&self.doc) {
            Ok(text) => match std::fs::write(&p, text) {
                Ok(()) => {
                    self.status = format!("Saved {p}");
                    self.note_recent(std::path::Path::new(&p));
                }
                Err(e) => self.status = format!("Save failed: {e}"),
            },
            Err(e) => self.status = format!("Save failed: {e}"),
        }
    }

    fn backstage_ui(&mut self, ui: &mut egui::Ui) {
        let tab = self.backstage.unwrap_or(BackstageTab::Home);
        let mut new_tab: Option<BackstageTab> = None;
        let mut close = false;
        let mut act_save = false;
        let mut act_save_as = false;
        let mut act_close_doc = false;
        let full_h = ui.available_height();
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(200.0, full_h), egui::Sense::hover());
            ui.painter().rect_filled(rect, 0.0, egui::Color32::from_rgb(37, 37, 37));
            let mut sui = ui.new_child(egui::UiBuilder::new()
                .max_rect(rect.shrink(8.0))
                .layout(egui::Layout::top_down(egui::Align::LEFT)));
            if bs_item(&mut sui, "<-  Back", false) { close = true; }
            sui.add_space(10.0);
            if bs_item(&mut sui, "Home", tab == BackstageTab::Home) { new_tab = Some(BackstageTab::Home); }
            if bs_item(&mut sui, "New", tab == BackstageTab::New) { new_tab = Some(BackstageTab::New); }
            if bs_item(&mut sui, "Open", tab == BackstageTab::Open) { new_tab = Some(BackstageTab::Open); }
            if bs_item(&mut sui, "Import", tab == BackstageTab::Import) { new_tab = Some(BackstageTab::Import); }
            sui.separator();
            if bs_item(&mut sui, "Info", tab == BackstageTab::Info) { new_tab = Some(BackstageTab::Info); }
            if bs_item(&mut sui, "Save", false) { act_save = true; }
            if bs_item(&mut sui, "Save As", false) { act_save_as = true; }
            if bs_item(&mut sui, "Print", tab == BackstageTab::Print) { new_tab = Some(BackstageTab::Print); }
            if bs_item(&mut sui, "Share", tab == BackstageTab::Share) { new_tab = Some(BackstageTab::Share); }
            if bs_item(&mut sui, "Export", tab == BackstageTab::Export) { new_tab = Some(BackstageTab::Export); }
            if bs_item(&mut sui, "Close", false) { act_close_doc = true; }
            sui.separator();
            if bs_item(&mut sui, "Account", tab == BackstageTab::Account) { new_tab = Some(BackstageTab::Account); }
            if bs_item(&mut sui, "Feedback", tab == BackstageTab::Feedback) { new_tab = Some(BackstageTab::Feedback); }
            if bs_item(&mut sui, "Options", tab == BackstageTab::Options) { new_tab = Some(BackstageTab::Options); }

            egui::ScrollArea::vertical().id_salt("backstage_content").show(ui, |ui| {
                ui.vertical(|ui| {
                ui.add_space(6.0);
                match tab {
                    BackstageTab::Home => self.bs_home(ui),
                    BackstageTab::New => self.bs_new(ui),
                    BackstageTab::Open => self.bs_open(ui),
                    BackstageTab::Import => self.bs_import(ui),
                    BackstageTab::Info => self.bs_info(ui),
                    BackstageTab::Print => self.bs_print(ui),
                    BackstageTab::Share => self.bs_share(ui),
                    BackstageTab::Export => self.bs_export(ui),
                    BackstageTab::Account => self.bs_account(ui),
                    BackstageTab::Feedback => self.bs_feedback(ui),
                    BackstageTab::Options => self.bs_options(ui),
                }
                });
            });
        });
        if act_save { self.save_to_current(); close = true; }
        if act_save_as { self.save_dialog(); close = true; }
        if act_close_doc { self.new_document(); close = true; }
        if close {
            self.backstage = None;
        } else if let Some(t) = new_tab {
            self.backstage = Some(t);
        }
        if ui.ctx().input(|i| i.key_pressed(egui::Key::Escape)) {
            self.backstage = None;
        }
    }

    fn recents_list(&mut self, ui: &mut egui::Ui, pinned_only: bool) {
        let items: Vec<RecentDoc> = self.recents.iter()
            .filter(|r| !pinned_only || r.pinned).cloned().collect();
        if items.is_empty() {
            ui.label(if pinned_only { "No pinned documents yet." } else { "No recent documents yet." });
            return;
        }
        let mut open: Option<String> = None;
        let mut toggle_pin: Option<String> = None;
        for r in &items {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("").size(14.0));
                ui.vertical(|ui| {
                    if ui.link(egui::RichText::new(&r.name).strong().size(14.0)).clicked() {
                        open = Some(r.path.clone());
                    }
                    ui.label(egui::RichText::new(&r.path).small()
                        .color(ui.visuals().weak_text_color()));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button(if r.pinned { "Unpin" } else { "Pin" }).clicked() {
                        toggle_pin = Some(r.path.clone());
                    }
                    ui.label(&r.modified);
                });
            });
            ui.separator();
        }
        if let Some(p) = toggle_pin {
            if let Some(r) = self.recents.iter_mut().find(|r| r.path == p) {
                r.pinned = !r.pinned;
            }
            save_recents(&self.recents);
        }
        if let Some(p) = open {
            self.open_path(std::path::Path::new(&p));
            self.backstage = None;
        }
    }

    fn bs_open(&mut self, ui: &mut egui::Ui) {
        bs_heading(ui, "Open");
        if ui.button("Browse for a diagram (.vdiag.json)...").clicked() {
            self.open_dialog();
            if self.current_path.is_some() { self.backstage = None; }
        }
        ui.add_space(10.0);
        ui.label(egui::RichText::new("Recent").strong().size(15.0));
        ui.add_space(4.0);
        self.recents_list(ui, false);
    }

    fn bs_import(&mut self, ui: &mut egui::Ui) {
        bs_heading(ui, "Import");
        ui.label("Bring external drawings and vector artwork into this document.");
        ui.add_space(8.0);
        let mut kind: Option<&str> = None;
        let entries: [(&str, &str, &str); 7] = [
            ("svg", "SVG Vector (.svg)", "Imported as one scalable vector shape on the current page."),
            ("vsdx", "Visio Drawing (.vsdx)", "Every page becomes a diagram page with editable shapes and connectors."),
            ("stencil", "Visio Shapes / Stencil (.vssx, .vssm)", "All master shapes are laid out on a new page, ready to copy."),
            ("vsd", "Legacy Visio (.vsd, .vss, .vst)", "Converted through a locally installed LibreOffice, then imported as vector artwork. A .vss stencil arrives as one vector sheet."),
            ("vector", "Illustrator / EPS / PDF (.ai, .eps, .pdf)", "Vector paths imported as one scalable shape (no text or images)."),
            ("dxf", "CAD Drawing (.dxf)", "LINE, LWPOLYLINE and CIRCLE entities imported as vector artwork."),
            ("any", "Any importable file...", "Pick any of the supported file types."),
        ];
        for (k, title, desc) in entries {
            ui.horizontal(|ui| {
                if ui.add_sized([210.0, 30.0], egui::Button::new(title)).clicked() {
                    kind = Some(k);
                }
                ui.label(desc);
            });
            ui.add_space(4.0);
        }
        ui.add_space(6.0);
        ui.label("Tip: the same import options also live on the Insert ribbon, in the Import group.");
        if let Some(k) = kind {
            self.import_dialog(k);
        }
    }

    fn bs_info(&mut self, ui: &mut egui::Ui) {
        bs_heading(ui, "Info");
        let page = self.doc.page();
        let rows: Vec<(&str, String)> = vec![
            ("Document", self.doc.title.clone()),
            ("File", self.current_path.clone().unwrap_or_else(|| "Not saved yet".into())),
            ("Pages", self.doc.pages.len().to_string()),
            ("Current page", page.name.clone()),
            ("Shapes on this page", page.shapes.len().to_string()),
            ("Connectors on this page", page.connectors.len().to_string()),
            ("Format", ".vdiag.json (vMAP-Studio document, JSON)".into()),
            ("App version", env!("CARGO_PKG_VERSION").to_string()),
        ];
        egui::Grid::new("info_grid").num_columns(2).spacing([18.0, 6.0]).show(ui, |ui| {
            for (k, v) in rows {
                ui.label(egui::RichText::new(k).strong());
                ui.label(v);
                ui.end_row();
            }
        });
    }

    fn bs_print(&mut self, ui: &mut egui::Ui) {
        bs_heading(ui, "Print");
        ui.label("Preview of the current page:");
        ui.add_space(4.0);
        let page = self.doc.page().clone();
        let avail_w = (ui.available_width() - 24.0).clamp(200.0, 620.0);
        let scale = avail_w / page.width;
        let size = egui::vec2(page.width * scale, page.height * scale);
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, egui::Color32::WHITE);
        let to_screen = |p: egui::Pos2| rect.min + egui::vec2(p.x * scale, p.y * scale);
        for conn in &page.connectors {
            draw_connector(&painter, &page, conn, to_screen);
        }
        for shape in &page.shapes {
            let r = egui::Rect::from_min_size(
                to_screen(egui::pos2(shape.x, shape.y)),
                egui::vec2(shape.width * scale, shape.height * scale));
            if shape.kind == "image" {
                painter.rect_filled(r, 2.0, egui::Color32::from_rgb(220, 220, 220));
            } else {
                draw_shape(&painter, shape, r, &self.masters);
                if shape.extras.get("chart").is_some() {
                    if let Some(d) = chart_data_of(shape) {
                        draw_chart_labels(&painter, r, &d,
                                          ex_str(shape, "chart_type").unwrap_or("column"));
                    }
                }
            }
        }
        painter.rect_stroke(rect, 0.0, egui::Stroke::new(1.0, egui::Color32::from_rgb(150, 150, 150)));
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if ui.button("Open in Browser to Print").clicked() {
                let tmp = std::env::temp_dir().join("vmap-print.svg");
                match std::fs::write(&tmp, export_svg(&self.doc)) {
                    Ok(()) => {
                        open_file_default(&tmp.to_string_lossy());
                        self.status = "Page opened in your browser - print from there (Ctrl+P).".into();
                    }
                    Err(e) => self.status = format!("Print failed: {e}"),
                }
                self.backstage = None;
            }
            if ui.button("Export as SVG...").clicked() {
                self.export_svg_dialog();
            }
        });
        ui.label("Tip: the SVG opens in any browser and prints at full quality.");
    }

    fn bs_share(&mut self, ui: &mut egui::Ui) {
        bs_heading(ui, "Share");
        match &self.current_path {
            Some(p) => {
                ui.label(format!("Current file: {p}"));
                if ui.button("Copy File Path").clicked() {
                    ui.ctx().copy_text(p.clone());
                    self.status = "File path copied.".into();
                }
            }
            None => {
                ui.label("Save the document first to share its file path.");
                if ui.button("Save As...").clicked() { self.save_dialog(); }
            }
        }
        ui.add_space(6.0);
        if ui.button("Copy Page as SVG Text").clicked() {
            ui.ctx().copy_text(export_svg(&self.doc));
            self.status = "Page SVG copied to the clipboard.".into();
        }
        if ui.button("Send by Email...").clicked() {
            let subject = urlencode(&format!("Diagram: {}", self.doc.title));
            ui.ctx().open_url(egui::OpenUrl {
                url: format!("mailto:?subject={subject}"),
                new_tab: false,
            });
        }
        ui.label("Email opens in your mail app; attach the saved .vdiag.json file to share the editable document.");
    }

    fn bs_export(&mut self, ui: &mut egui::Ui) {
        bs_heading(ui, "Export");
        if ui.button("Export Current Page as SVG...").clicked() {
            self.export_svg_dialog();
        }
        if ui.button("Save a Copy (.vdiag.json)...").clicked() {
            self.save_dialog();
        }
        ui.add_space(6.0);
        ui.label("SVG is a vector image that opens in browsers, Word and PowerPoint.");
        ui.label("The .vdiag.json copy stays fully editable in vMAP-Studio.");
    }

    fn bs_account(&mut self, ui: &mut egui::Ui) {
        bs_heading(ui, "Account");
        let user = std::env::var("USER").or_else(|_| std::env::var("USERNAME"))
            .unwrap_or_else(|_| "local user".into());
        egui::Grid::new("account_grid").num_columns(2).spacing([18.0, 6.0]).show(ui, |ui| {
            ui.label(egui::RichText::new("User").strong());
            ui.label(user);
            ui.end_row();
            ui.label(egui::RichText::new("Product").strong());
            ui.label(format!("vMAP-Studio {}", env!("CARGO_PKG_VERSION")));
            ui.end_row();
            ui.label(egui::RichText::new("Interface").strong());
            ui.label("Visio Professional style ribbon (File / Home / Insert / Design / View)");
            ui.end_row();
            ui.label(egui::RichText::new("Source").strong());
            ui.hyperlink_to("github.com/nbahraini/vMAP-Studio",
                            "https://github.com/nbahraini/vMAP-Studio");
            ui.end_row();
        });
    }

    fn bs_feedback(&mut self, ui: &mut egui::Ui) {
        bs_heading(ui, "Feedback");
        ui.label("Tell me what worked, what did not, and what you want next:");
        ui.add(egui::TextEdit::multiline(&mut self.feedback_text)
            .desired_rows(6).desired_width(420.0)
            .hint_text("Your feedback..."));
        ui.add_space(6.0);
        if ui.button("Send by Email").clicked() {
            let url = format!("mailto:?subject={}&body={}",
                              urlencode("vMAP-Studio feedback"),
                              urlencode(&self.feedback_text));
            ui.ctx().open_url(egui::OpenUrl { url, new_tab: false });
            self.status = "Feedback opened in your mail app.".into();
        }
    }

    fn bs_options(&mut self, ui: &mut egui::Ui) {
        bs_heading(ui, "Options");
        ui.checkbox(&mut self.show_grid, "Show grid on the canvas");
        ui.checkbox(&mut self.show_rulers, "Show rulers");
        ui.checkbox(&mut self.show_props, "Show the Properties pane");
        ui.add_space(8.0);
        ui.label("These take effect immediately and stay set while the app runs.");
    }
}

// ================================================================ templates (EdrawMax-style gallery)
#[derive(Clone, Copy, PartialEq)]
enum Thumb {
    Blank, Generic, Tour, Flow, Data, Org, Network, Uml, Bpmn, Erd, Floor,
    Rack, Timeline, Steps, Pyramid, Cycle, Funnel, Venn, Compare, Grid4,
    Gantt, Kanban, Mind, Fish,
}

struct Template {
    id: &'static str,
    name: &'static str,
    cat: &'static str,
    thumb: Thumb,
}

const TEMPLATES: &[Template] = &[
    Template { id: "basic", name: "Basic Diagram", cat: "Visio", thumb: Thumb::Generic },
    Template { id: "blank", name: "Blank Drawing", cat: "Visio", thumb: Thumb::Blank },
    Template { id: "welcome", name: "Welcome to vMAP-Studio", cat: "Visio", thumb: Thumb::Tour },
    Template { id: "flowchart", name: "Basic Flowchart", cat: "Visio", thumb: Thumb::Flow },
    Template { id: "dataviz", name: "Basic Flowchart - Data Visualizer", cat: "Visio", thumb: Thumb::Data },
    Template { id: "org", name: "Organization Chart", cat: "Visio", thumb: Thumb::Org },
    Template { id: "network", name: "Network Diagram", cat: "Visio", thumb: Thumb::Network },
    Template { id: "uml", name: "UML Class Diagram", cat: "Visio", thumb: Thumb::Uml },
    Template { id: "bpmn", name: "BPMN Process", cat: "Visio", thumb: Thumb::Bpmn },
    Template { id: "erd", name: "ER Diagram", cat: "Visio", thumb: Thumb::Erd },
    Template { id: "floorplan", name: "Floor Plan", cat: "Visio", thumb: Thumb::Floor },
    Template { id: "rack", name: "Rack Diagram", cat: "Visio", thumb: Thumb::Rack },
    Template { id: "timeline", name: "Timeline", cat: "Infographic", thumb: Thumb::Timeline },
    Template { id: "steps", name: "Process Steps", cat: "Infographic", thumb: Thumb::Steps },
    Template { id: "pyramid", name: "Pyramid", cat: "Infographic", thumb: Thumb::Pyramid },
    Template { id: "cycle", name: "Cycle Diagram", cat: "Infographic", thumb: Thumb::Cycle },
    Template { id: "funnel", name: "Sales Funnel", cat: "Infographic", thumb: Thumb::Funnel },
    Template { id: "venn", name: "Venn Diagram", cat: "Infographic", thumb: Thumb::Venn },
    Template { id: "compare", name: "Pros and Cons", cat: "Infographic", thumb: Thumb::Compare },
    Template { id: "swot", name: "SWOT Analysis", cat: "Business", thumb: Thumb::Grid4 },
    Template { id: "gantt", name: "Project Gantt", cat: "Business", thumb: Thumb::Gantt },
    Template { id: "kanban", name: "Kanban Board", cat: "Business", thumb: Thumb::Kanban },
    Template { id: "mind", name: "Mind Map", cat: "Business", thumb: Thumb::Mind },
    Template { id: "fish6", name: "Fishbone Diagram (6M)", cat: "Fishbone", thumb: Thumb::Fish },
    Template { id: "fish4", name: "Fishbone Diagram (Simple)", cat: "Fishbone", thumb: Thumb::Fish },
    Template { id: "fish4s", name: "Fishbone Diagram (4S)", cat: "Fishbone", thumb: Thumb::Fish },
    Template { id: "fishlab", name: "Fishbone Diagram (Lab)", cat: "Fishbone", thumb: Thumb::Fish },
];

fn draw_thumb(painter: &egui::Painter, rect: egui::Rect, thumb: Thumb) {
    let accent = egui::Color32::from_rgb(43, 87, 154);
    let teal = egui::Color32::from_rgb(58, 167, 156);
    let orange = egui::Color32::from_rgb(232, 135, 58);
    let red = egui::Color32::from_rgb(184, 84, 80);
    let gray = egui::Color32::from_rgb(150, 150, 150);
    let ink = egui::Color32::from_rgb(80, 80, 80);
    let light = egui::Color32::from_rgb(218, 232, 252);
    let u = |fx: f32, fy: f32| egui::pos2(rect.left() + rect.width() * fx, rect.top() + rect.height() * fy);
    let bx = |fx: f32, fy: f32, fw: f32, fh: f32, fill: egui::Color32| {
        painter.rect_filled(egui::Rect::from_min_size(u(fx, fy),
            egui::vec2(rect.width() * fw, rect.height() * fh)), 2.0, fill);
    };
    let ln = |a: (f32, f32), b: (f32, f32), c: egui::Color32| {
        painter.line_segment([u(a.0, a.1), u(b.0, b.1)], egui::Stroke::new(1.5, c));
    };
    let dot = |fx: f32, fy: f32, r: f32, fill: egui::Color32| {
        painter.circle_filled(u(fx, fy), r, fill);
    };
    match thumb {
        Thumb::Blank => {
            painter.rect_stroke(rect.shrink(6.0), 2.0, egui::Stroke::new(1.5, gray));
        }
        Thumb::Generic => {
            painter.add(egui::Shape::convex_polygon(
                vec![u(0.30, 0.18), u(0.16, 0.62), u(0.44, 0.62)], egui::Color32::TRANSPARENT,
                egui::Stroke::new(2.0, accent)));
            dot(0.68, 0.45, rect.width() * 0.13, accent);
            bx(0.24, 0.62, 0.16, 0.22, accent);
        }
        Thumb::Tour => {
            dot(0.24, 0.42, rect.width() * 0.11, orange);
            for i in 0..3 { bx(0.44, 0.24 + i as f32 * 0.18, 0.42, 0.08, gray); }
        }
        Thumb::Flow | Thumb::Data => {
            for i in 0..3 {
                bx(0.16, 0.12 + i as f32 * 0.30, 0.30, 0.20, if i == 1 { teal } else { light });
                if i < 2 { ln((0.31, 0.32 + i as f32 * 0.30), (0.31, 0.42 + i as f32 * 0.30), ink); }
            }
            if thumb == Thumb::Data {
                for r in 0..3 { for c in 0..3 {
                    bx(0.56 + c as f32 * 0.14, 0.14 + r as f32 * 0.24, 0.12, 0.18,
                       if r == 0 { accent } else { light });
                } }
            }
        }
        Thumb::Org => {
            bx(0.38, 0.10, 0.24, 0.18, light);
            ln((0.50, 0.28), (0.50, 0.44), ink);
            ln((0.20, 0.44), (0.80, 0.44), ink);
            for i in 0..3 {
                let x = 0.08 + i as f32 * 0.30;
                ln((x + 0.12, 0.44), (x + 0.12, 0.56), ink);
                bx(x, 0.56, 0.24, 0.18, light);
            }
        }
        Thumb::Network => {
            dot(0.50, 0.48, rect.width() * 0.07, accent);
            for (x, y) in [(0.18, 0.18), (0.82, 0.18), (0.18, 0.80), (0.82, 0.80)] {
                ln((0.50, 0.48), (x, y), gray);
                dot(x, y, rect.width() * 0.05, teal);
            }
        }
        Thumb::Uml => {
            for i in 0..3 {
                let x = 0.06 + i as f32 * 0.32;
                bx(x, 0.22, 0.26, 0.52, light);
                ln((x, 0.42), (x + 0.26, 0.42), ink);
            }
        }
        Thumb::Bpmn => {
            dot(0.12, 0.48, rect.width() * 0.06, teal);
            bx(0.26, 0.34, 0.20, 0.28, light);
            painter.add(egui::Shape::convex_polygon(
                vec![u(0.60, 0.30), u(0.70, 0.48), u(0.60, 0.66), u(0.50, 0.48)],
                light, egui::Stroke::new(1.5, ink)));
            dot(0.86, 0.48, rect.width() * 0.06, red);
            ln((0.18, 0.48), (0.26, 0.48), ink);
            ln((0.46, 0.48), (0.50, 0.48), ink);
            ln((0.70, 0.48), (0.80, 0.48), ink);
        }
        Thumb::Erd => {
            bx(0.06, 0.36, 0.24, 0.26, light);
            painter.add(egui::Shape::convex_polygon(
                vec![u(0.50, 0.32), u(0.62, 0.49), u(0.50, 0.66), u(0.38, 0.49)],
                egui::Color32::from_rgb(255, 242, 204), egui::Stroke::new(1.5, ink)));
            bx(0.70, 0.36, 0.24, 0.26, light);
            ln((0.30, 0.49), (0.38, 0.49), ink);
            ln((0.62, 0.49), (0.70, 0.49), ink);
        }
        Thumb::Floor => {
            painter.rect_stroke(egui::Rect::from_min_max(u(0.10, 0.14), u(0.90, 0.86)), 0.0,
                                egui::Stroke::new(2.5, ink));
            ln((0.62, 0.14), (0.62, 0.58), ink);
            ln((0.10, 0.58), (0.40, 0.58), ink);
        }
        Thumb::Rack => {
            bx(0.36, 0.08, 0.28, 0.84, egui::Color32::from_rgb(230, 230, 230));
            for i in 0..5 { ln((0.36, 0.22 + i as f32 * 0.15), (0.64, 0.22 + i as f32 * 0.15), ink); }
        }
        Thumb::Timeline => {
            ln((0.06, 0.52), (0.94, 0.52), ink);
            for i in 0..4 {
                let x = 0.16 + i as f32 * 0.23;
                dot(x, 0.52, rect.width() * 0.045, [accent, teal, orange, red][i]);
                ln((x, 0.52), (x, if i % 2 == 0 { 0.30 } else { 0.74 }), gray);
            }
        }
        Thumb::Steps => {
            for i in 0..4 {
                bx(0.05 + i as f32 * 0.24, 0.62 - i as f32 * 0.15, 0.20, 0.24,
                   [accent, teal, orange, red][i]);
            }
        }
        Thumb::Pyramid => {
            painter.add(egui::Shape::convex_polygon(
                vec![u(0.50, 0.10), u(0.16, 0.88), u(0.84, 0.88)],
                egui::Color32::TRANSPARENT, egui::Stroke::new(2.0, accent)));
            ln((0.38, 0.36), (0.62, 0.36), accent);
            ln((0.27, 0.62), (0.73, 0.62), accent);
        }
        Thumb::Cycle => {
            for (x, y, c) in [(0.50, 0.18, accent), (0.82, 0.50, teal), (0.50, 0.82, orange), (0.18, 0.50, red)] {
                dot(x, y, rect.width() * 0.075, c);
            }
            ln((0.58, 0.24), (0.76, 0.42), gray);
            ln((0.76, 0.58), (0.58, 0.76), gray);
            ln((0.42, 0.76), (0.24, 0.58), gray);
            ln((0.24, 0.42), (0.42, 0.24), gray);
        }
        Thumb::Funnel => {
            let cols = [accent, teal, orange];
            for i in 0..3 {
                let w0 = 0.40 - i as f32 * 0.09;
                let w1 = 0.40 - (i + 1) as f32 * 0.09;
                let y0 = 0.14 + i as f32 * 0.26;
                painter.add(egui::Shape::convex_polygon(vec![
                    u(0.50 - w0, y0), u(0.50 + w0, y0), u(0.50 + w1, y0 + 0.22), u(0.50 - w1, y0 + 0.22)],
                    cols[i], egui::Stroke::NONE));
            }
        }
        Thumb::Venn => {
            let a = egui::Color32::from_rgba_unmultiplied(43, 87, 154, 110);
            let b = egui::Color32::from_rgba_unmultiplied(58, 167, 156, 110);
            let c = egui::Color32::from_rgba_unmultiplied(232, 135, 58, 110);
            dot(0.38, 0.38, rect.width() * 0.20, a);
            dot(0.62, 0.38, rect.width() * 0.20, b);
            dot(0.50, 0.62, rect.width() * 0.20, c);
        }
        Thumb::Compare => {
            bx(0.08, 0.14, 0.38, 0.72, egui::Color32::from_rgb(223, 245, 225));
            bx(0.54, 0.14, 0.38, 0.72, egui::Color32::from_rgb(253, 227, 227));
            bx(0.08, 0.14, 0.38, 0.16, teal);
            bx(0.54, 0.14, 0.38, 0.16, red);
        }
        Thumb::Grid4 => {
            bx(0.08, 0.10, 0.40, 0.36, egui::Color32::from_rgb(223, 245, 225));
            bx(0.52, 0.10, 0.40, 0.36, egui::Color32::from_rgb(219, 234, 254));
            bx(0.08, 0.52, 0.40, 0.36, egui::Color32::from_rgb(254, 243, 199));
            bx(0.52, 0.52, 0.40, 0.36, egui::Color32::from_rgb(254, 226, 226));
        }
        Thumb::Gantt => {
            for i in 0..3 {
                bx(0.06, 0.16 + i as f32 * 0.26, 0.16, 0.14, gray);
                bx(0.26 + i as f32 * 0.10, 0.16 + i as f32 * 0.26, 0.34, 0.14,
                   [accent, teal, orange][i]);
            }
        }
        Thumb::Kanban => {
            for i in 0..3 {
                let x = 0.06 + i as f32 * 0.32;
                bx(x, 0.10, 0.28, 0.80, egui::Color32::from_rgb(238, 238, 238));
                bx(x + 0.03, 0.24, 0.22, 0.16, egui::Color32::WHITE);
                bx(x + 0.03, 0.46, 0.22, 0.16, egui::Color32::WHITE);
            }
        }
        Thumb::Mind => {
            dot(0.50, 0.50, rect.width() * 0.08, accent);
            for (x, y) in [(0.16, 0.18), (0.84, 0.18), (0.16, 0.82), (0.84, 0.82)] {
                ln((0.50, 0.50), (x, y), gray);
                dot(x, y, rect.width() * 0.055, teal);
            }
        }
        Thumb::Fish => {
            ln((0.06, 0.52), (0.80, 0.52), ink);
            painter.add(egui::Shape::convex_polygon(
                vec![u(0.80, 0.38), u(0.94, 0.52), u(0.80, 0.66)],
                ink, egui::Stroke::NONE));
            for i in 0..3 {
                let x = 0.22 + i as f32 * 0.20;
                ln((x, 0.52), (x - 0.07, 0.16), ink);
                ln((x, 0.52), (x - 0.07, 0.88), ink);
            }
        }
    }
}

impl DiagramApp {
    fn template_tile(&mut self, ui: &mut egui::Ui, tpl: &Template) -> bool {
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(158.0, 124.0), egui::Sense::click());
        let painter = ui.painter();
        let bg = if resp.hovered() { egui::Color32::from_rgb(227, 238, 252) }
            else { ui.visuals().extreme_bg_color };
        painter.rect_filled(rect, 4.0, bg);
        painter.rect_stroke(rect, 4.0, egui::Stroke::new(1.0,
            if resp.hovered() { egui::Color32::from_rgb(43, 87, 154) }
            else { ui.visuals().widgets.noninteractive.bg_stroke.color }));
        let thumb_rect = egui::Rect::from_min_size(rect.min + egui::vec2(10.0, 8.0),
                                                   egui::vec2(rect.width() - 20.0, 78.0));
        draw_thumb(painter, thumb_rect, tpl.thumb);
        painter.text(rect.center() + egui::vec2(0.0, 46.0), egui::Align2::CENTER_CENTER,
                     truncate_label(tpl.name, 24), egui::FontId::proportional(10.5),
                     ui.visuals().text_color());
        resp.clicked()
    }

    fn bs_home(&mut self, ui: &mut egui::Ui) {
        let hour = (std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() / 3600 % 24).unwrap_or(12)) as u32;
        let greeting = if hour < 12 { "Good morning" } else if hour < 18 { "Good afternoon" } else { "Good evening" };
        bs_heading(ui, greeting);
        ui.label(egui::RichText::new("New").strong().size(15.0));
        ui.add_space(4.0);
        let mut chosen: Option<&'static str> = None;
        ui.horizontal(|ui| {
            for id in ["basic", "blank", "welcome", "flowchart", "dataviz"] {
                if let Some(tpl) = TEMPLATES.iter().find(|t| t.id == id) {
                    if self.template_tile(ui, tpl) { chosen = Some(tpl.id); }
                }
            }
        });
        if let Some(id) = chosen { self.apply_template(id); return; }
        ui.add_space(2.0);
        if ui.link("More templates ->").clicked() {
            self.backstage = Some(BackstageTab::New);
        }
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            if ui.selectable_label(!self.pinned_view, "Recent").clicked() { self.pinned_view = false; }
            if ui.selectable_label(self.pinned_view, "Pinned").clicked() { self.pinned_view = true; }
        });
        ui.add_space(4.0);
        let pinned = self.pinned_view;
        self.recents_list(ui, pinned);
    }

    fn bs_new(&mut self, ui: &mut egui::Ui) {
        bs_heading(ui, "New");
        ui.horizontal(|ui| {
            ui.label("Search templates:");
            ui.add(egui::TextEdit::singleline(&mut self.template_search)
                .desired_width(280.0).hint_text("e.g. fishbone diagram"));
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            for cat in ["All", "Visio", "Infographic", "Business", "Fishbone"] {
                if ui.selectable_label(self.template_cat == cat, cat).clicked() {
                    self.template_cat = cat.to_string();
                }
            }
        });
        ui.add_space(8.0);
        let q = self.template_search.to_lowercase();
        let cat = self.template_cat.clone();
        let matches: Vec<&Template> = TEMPLATES.iter()
            .filter(|t| (cat == "All" || t.cat == cat)
                        && (q.is_empty() || t.name.to_lowercase().contains(&q)))
            .collect();
        if matches.is_empty() {
            ui.label("No templates match your search.");
            return;
        }
        let mut chosen: Option<&'static str> = None;
        ui.horizontal_wrapped(|ui| {
            for tpl in matches {
                if self.template_tile(ui, tpl) { chosen = Some(tpl.id); }
            }
        });
        if let Some(id) = chosen { self.apply_template(id); }
    }

    // ------------------------------------------------------------ template builders
    fn t_shape(&mut self, kind: &str, x: f32, y: f32, w: f32, h: f32,
               text: &str, fill: &str, stroke: &str) -> String {
        let mut s = Shape::new(next_id("shape"), kind, x, y, w, h);
        s.name = if text.is_empty() { kind.into() } else { text.into() };
        s.text = text.into();
        s.fill = fill.into();
        s.stroke = stroke.into();
        let id = s.id.clone();
        self.doc.page_mut().shapes.push(s);
        id
    }

    fn t_text(&mut self, x: f32, y: f32, w: f32, h: f32, text: &str, size: f32) -> String {
        let mut s = Shape::new(next_id("shape"), "text", x, y, w, h);
        s.name = "Text".into();
        s.text = text.into();
        s.fill = "none".into();
        s.stroke = "none".into();
        s.font_size = size;
        let id = s.id.clone();
        self.doc.page_mut().shapes.push(s);
        id
    }

    fn t_svg(&mut self, name: &str, svg: String, x: f32, y: f32, w: f32, h: f32) -> String {
        let mut s = Shape::new(next_id("shape"), "svg", x, y, w, h);
        s.name = name.into();
        s.fill = "none".into();
        s.stroke = "none".into();
        s.extras = serde_json::json!({ "svg": svg });
        let id = s.id.clone();
        self.doc.page_mut().shapes.push(s);
        id
    }

    fn t_master(&mut self, cat: &str, name: &str, cx: f32, cy: f32, text: Option<&str>) -> Option<String> {
        self.t_master_rot(cat, name, cx, cy, 0.0, text)
    }

    fn t_master_rot(&mut self, cat: &str, name: &str, cx: f32, cy: f32,
                    rotation: f32, text: Option<&str>) -> Option<String> {
        let m = self.masters.iter()
            .find(|m| m.category == cat && m.name == name)?.clone();
        let mut s = Shape::new(next_id("shape"), &m.kind,
                               cx - m.width / 2.0, cy - m.height / 2.0, m.width, m.height);
        s.name = m.name.clone();
        s.text = text.unwrap_or(&m.name).into();
        s.fill = m.fill.clone();
        s.stroke = m.stroke.clone();
        s.master_id = m.id.clone();
        s.rotation = rotation;
        if !m.svg.is_empty() {
            s.kind = "svg".into();
            s.extras = serde_json::json!({ "svg": m.svg });
        }
        let id = s.id.clone();
        self.doc.page_mut().shapes.push(s);
        Some(id)
    }

    fn t_connect(&mut self, a: &str, b: &str, label: &str, style: &str) {
        let mut c = Connector::new(next_id("conn"), a, b);
        c.label = label.into();
        c.style = style.into();
        self.doc.page_mut().connectors.push(c);
    }

    fn t_title(&mut self, text: &str) {
        self.t_text(60.0, 22.0, 1000.0, 42.0, text, 20.0);
    }

    fn apply_template(&mut self, id: &str) {
        let name = TEMPLATES.iter().find(|t| t.id == id)
            .map(|t| t.name).unwrap_or("Template");
        self.new_document();
        match id {
            "blank" => {}
            "basic" => self.tpl_basic(),
            "welcome" => self.tpl_welcome(),
            "flowchart" => self.tpl_flowchart(),
            "dataviz" => self.tpl_dataviz(),
            "org" => self.tpl_org(),
            "network" => self.tpl_network(),
            "uml" => self.tpl_uml(),
            "bpmn" => self.tpl_bpmn(),
            "erd" => self.tpl_erd(),
            "floorplan" => self.tpl_floorplan(),
            "rack" => self.tpl_rack(),
            "timeline" => self.tpl_timeline(),
            "steps" => self.tpl_steps(),
            "pyramid" => self.tpl_pyramid(),
            "cycle" => self.tpl_cycle(),
            "funnel" => self.tpl_funnel(),
            "venn" => self.tpl_venn(),
            "compare" => self.tpl_compare(),
            "swot" => self.tpl_swot(),
            "gantt" => self.tpl_gantt(),
            "kanban" => self.tpl_kanban(),
            "mind" => self.tpl_mind(),
            "fish6" => self.tpl_fishbone("Fishbone Diagram (6M)",
                &["Manpower", "Machine", "Method"],
                &["Material", "Measurement", "Environment"]),
            "fish4" => self.tpl_fishbone("Fishbone Diagram",
                &["People", "Process"], &["Tools", "Environment"]),
            "fish4s" => self.tpl_fishbone("Fishbone Diagram (4S Model)",
                &["Surroundings", "Suppliers"], &["Systems", "Skills"]),
            "fishlab" => self.tpl_fishbone("Fishbone Diagram (Lab)",
                &["Patient", "Procedure"], &["Equipment", "Personnel"]),
            _ => {}
        }
        self.doc.title = name.into();
        self.backstage = None;
        self.status = format!("Template \"{name}\" created - every shape is editable.");
    }

    fn tpl_basic(&mut self) {
        self.t_title("Basic Diagram");
        let a = self.t_shape("ellipse", 80.0, 220.0, 170.0, 100.0, "Idea", "#dae8fc", "#6c8ebf");
        let b = self.t_shape("rect", 330.0, 220.0, 180.0, 100.0, "Plan", "#dae8fc", "#6c8ebf");
        let c = self.t_shape("diamond", 590.0, 210.0, 160.0, 120.0, "Feasible?", "#fff2cc", "#d6b656");
        let d = self.t_shape("triangle", 830.0, 220.0, 150.0, 100.0, "Launch", "#d5e8d4", "#82b366");
        self.t_connect(&a, &b, "", "straight");
        self.t_connect(&b, &c, "", "straight");
        self.t_connect(&c, &d, "Yes", "straight");
        self.t_shape("rounded_rect", 330.0, 430.0, 360.0, 70.0,
                     "Double-click any shape to edit its text.", "#f5f5f5", "#999999");
    }

    fn tpl_welcome(&mut self) {
        self.t_text(60.0, 50.0, 1000.0, 54.0, "Welcome to vMAP-Studio", 26.0);
        self.t_text(60.0, 112.0, 1000.0, 30.0,
                    "Draw diagrams the Visio way - shapes, connectors, charts and templates.", 13.0);
        self.t_master("Flowchart", "Process", 250.0, 300.0, None);
        self.t_master("Flowchart", "Database", 480.0, 300.0, None);
        self.t_master("Network", "Server", 700.0, 300.0, None);
        self.t_master("Network", "Cloud", 920.0, 300.0, None);
        self.t_text(160.0, 430.0, 820.0, 140.0,
            "Start from File > New to open the template gallery.\n\
             Drag shapes from the Shapes pane, or click a shape, then click the canvas.\n\
             Use Insert > Chart > From Spreadsheet to build a chart from Excel or LibreOffice data.\n\
             Double-click any chart to edit the data embedded in it.", 13.0);
    }

    fn tpl_flowchart(&mut self) {
        self.t_title("Basic Flowchart");
        let s = self.t_master("Flowchart", "Terminator", 480.0, 130.0, Some("Start")).unwrap();
        let p1 = self.t_master("Flowchart", "Process", 480.0, 250.0, Some("Gather requirements")).unwrap();
        let d = self.t_master("Flowchart", "Decision", 480.0, 390.0, Some("Approved?")).unwrap();
        let p2 = self.t_master("Flowchart", "Process", 480.0, 530.0, Some("Build the solution")).unwrap();
        let e = self.t_master("Flowchart", "Terminator", 480.0, 650.0, Some("End")).unwrap();
        let fix = self.t_master("Flowchart", "Process", 800.0, 390.0, Some("Revise")).unwrap();
        self.t_connect(&s, &p1, "", "straight");
        self.t_connect(&p1, &d, "", "straight");
        self.t_connect(&d, &p2, "Yes", "straight");
        self.t_connect(&p2, &e, "", "straight");
        self.t_connect(&d, &fix, "No", "straight");
        self.t_connect(&fix, &p1, "", "curved");
    }

    fn tpl_dataviz(&mut self) {
        self.t_title("Basic Flowchart - Data Visualizer");
        let s = self.t_master("Flowchart", "Terminator", 190.0, 170.0, Some("Start")).unwrap();
        let p1 = self.t_master("Flowchart", "Process", 190.0, 300.0, Some("Import rows")).unwrap();
        let d = self.t_master("Flowchart", "Decision", 190.0, 440.0, Some("Valid?")).unwrap();
        let p2 = self.t_master("Flowchart", "Process", 190.0, 580.0, Some("Draw shapes")).unwrap();
        self.t_connect(&s, &p1, "", "straight");
        self.t_connect(&p1, &d, "", "straight");
        self.t_connect(&d, &p2, "Yes", "straight");
        self.t_shape("rect", 400.0, 130.0, 640.0, 300.0, "", "#f7f7f7", "#cccccc");
        self.t_text(420.0, 142.0, 600.0, 30.0, "Source data (Excel / LibreOffice)", 14.0);
        let cols = ["Step", "Shape", "Label", "Owner"];
        for (i, c) in cols.iter().enumerate() {
            self.t_shape("rect", 420.0 + i as f32 * 152.0, 182.0, 142.0, 34.0, c, "#dae8fc", "#6c8ebf");
        }
        let rows = [["1", "Process", "Import", "IT"], ["2", "Decision", "Valid?", "QA"], ["3", "Process", "Draw", "IT"]];
        for (r, row) in rows.iter().enumerate() {
            for (i, v) in row.iter().enumerate() {
                self.t_shape("rect", 420.0 + i as f32 * 152.0, 222.0 + r as f32 * 40.0,
                             142.0, 34.0, v, "#ffffff", "#cccccc");
            }
        }
        self.t_text(420.0, 460.0, 620.0, 60.0,
            "In Visio, this kind of flowchart is generated from a spreadsheet table.\n\
             Here the table is drawn for reference - edit the shapes directly, or use\n\
             Insert > Chart > From Spreadsheet for data-driven charts.", 12.0);
    }

    fn tpl_org(&mut self) {
        self.t_title("Organization Chart");
        let ceo = self.t_shape("rounded_rect", 476.0, 90.0, 170.0, 60.0, "CEO", "#dae8fc", "#6c8ebf");
        let mut mgrs = Vec::new();
        for (i, n) in ["Operations Manager", "Sales Manager", "IT Manager"].iter().enumerate() {
            let x = 116.0 + i as f32 * 330.0;
            let m = self.t_shape("rounded_rect", x, 240.0, 170.0, 60.0, n, "#d5e8d4", "#82b366");
            self.t_connect(&ceo, &m, "", "right_angle");
            mgrs.push(m);
        }
        for (i, m) in mgrs.iter().enumerate() {
            for j in 0..2 {
                let x = 66.0 + i as f32 * 330.0 + j as f32 * 190.0;
                let r = self.t_shape("rounded_rect", x, 390.0, 150.0, 54.0, "Team Member", "#ffffff", "#999999");
                self.t_connect(m, &r, "", "right_angle");
            }
        }
    }

    fn tpl_network(&mut self) {
        self.t_title("Network Diagram");
        let cloud = self.t_master("Network", "Cloud", 561.0, 110.0, Some("Internet")).unwrap();
        let fw = self.t_master("Network", "Firewall", 561.0, 235.0, None).unwrap();
        let rt = self.t_master("Network", "Router", 561.0, 360.0, None).unwrap();
        let sw = self.t_master("Network", "Switch", 561.0, 485.0, Some("Core Switch")).unwrap();
        self.t_connect(&cloud, &fw, "", "straight");
        self.t_connect(&fw, &rt, "", "straight");
        self.t_connect(&rt, &sw, "", "straight");
        for (i, (name, label)) in [("Server", "Web Server"), ("Server", "App Server"),
                                   ("Database", "DB Server"), ("Workstation", "Workstation")]
            .iter().enumerate() {
            let x = 190.0 + i as f32 * 245.0;
            let n = self.t_master("Network", name, x, 650.0, Some(label)).unwrap();
            self.t_connect(&sw, &n, "", "straight");
        }
    }

    fn tpl_uml(&mut self) {
        self.t_title("UML Class Diagram");
        let a = self.t_master("UML", "Class", 250.0, 240.0, Some("Customer")).unwrap();
        let b = self.t_master("UML", "Class", 560.0, 240.0, Some("Order")).unwrap();
        let c = self.t_master("UML", "Class", 870.0, 240.0, Some("Product")).unwrap();
        self.t_connect(&a, &b, "places", "straight");
        self.t_connect(&b, &c, "contains", "straight");
        self.t_master("UML", "Note", 870.0, 470.0,
                      Some("Rename classes and add\nfields in the Properties pane."));
        let act = self.t_master("UML", "Actor", 180.0, 480.0, Some("User")).unwrap();
        let uc = self.t_master("UML", "Use Case", 430.0, 480.0, Some("Place order")).unwrap();
        self.t_connect(&act, &uc, "", "straight");
    }

    fn tpl_bpmn(&mut self) {
        self.t_title("BPMN Process");
        let s = self.t_master("BPMN", "Start Event", 150.0, 300.0, Some("")).unwrap();
        let t1 = self.t_master("BPMN", "Task", 320.0, 300.0, Some("Receive Order")).unwrap();
        let t2 = self.t_master("BPMN", "Task", 510.0, 300.0, Some("Check Stock")).unwrap();
        let g = self.t_master("BPMN", "Gateway", 680.0, 300.0, Some("")).unwrap();
        let t3 = self.t_master("BPMN", "Task", 850.0, 300.0, Some("Ship Order")).unwrap();
        let e = self.t_master("BPMN", "End Event", 1000.0, 300.0, Some("")).unwrap();
        let t4 = self.t_master("BPMN", "Task", 850.0, 500.0, Some("Backorder")).unwrap();
        self.t_connect(&s, &t1, "", "straight");
        self.t_connect(&t1, &t2, "", "straight");
        self.t_connect(&t2, &g, "", "straight");
        self.t_connect(&g, &t3, "In stock", "straight");
        self.t_connect(&t3, &e, "", "straight");
        self.t_connect(&g, &t4, "Out of stock", "straight");
        self.t_connect(&t4, &t3, "", "curved");
    }

    fn tpl_erd(&mut self) {
        self.t_title("ER Diagram");
        let cust = self.t_master("ERD", "Entity", 240.0, 320.0, Some("Customer")).unwrap();
        let rel = self.t_master("ERD", "Relationship", 480.0, 320.0, Some("places")).unwrap();
        let ord = self.t_master("ERD", "Entity", 720.0, 320.0, Some("Order")).unwrap();
        self.t_connect(&cust, &rel, "1", "straight");
        self.t_connect(&rel, &ord, "N", "straight");
        let a1 = self.t_master("ERD", "Attribute", 240.0, 160.0, Some("cust_id")).unwrap();
        let a2 = self.t_master("ERD", "Attribute", 240.0, 490.0, Some("name")).unwrap();
        let a3 = self.t_master("ERD", "Attribute", 720.0, 160.0, Some("order_id")).unwrap();
        let a4 = self.t_master("ERD", "Attribute", 720.0, 490.0, Some("total")).unwrap();
        self.t_connect(&a1, &cust, "", "straight");
        self.t_connect(&a2, &cust, "", "straight");
        self.t_connect(&a3, &ord, "", "straight");
        self.t_connect(&a4, &ord, "", "straight");
    }

    fn tpl_floorplan(&mut self) {
        self.t_title("Floor Plan");
        for i in 0..5 {
            let cx = 180.0 + i as f32 * 160.0;
            self.t_master("Floor Plan", "Wall", cx, 140.0, Some(""));
            if i != 2 { self.t_master("Floor Plan", "Wall", cx, 620.0, Some("")); }
        }
        self.t_master("Floor Plan", "Door", 500.0, 620.0, Some(""));
        for cy in [220.0, 380.0, 540.0] {
            self.t_master_rot("Floor Plan", "Wall", 100.0, cy, 90.0, Some(""));
            self.t_master_rot("Floor Plan", "Wall", 900.0, cy, 90.0, Some(""));
        }
        for cy in [220.0, 380.0] {
            self.t_master_rot("Floor Plan", "Wall", 640.0, cy, 90.0, Some(""));
        }
        self.t_master("Floor Plan", "Bed", 210.0, 250.0, Some(""));
        self.t_master("Floor Plan", "Table", 430.0, 300.0, Some(""));
        self.t_master("Floor Plan", "Sofa", 300.0, 520.0, Some(""));
        self.t_master("Floor Plan", "Toilet", 790.0, 240.0, Some(""));
        self.t_master("Floor Plan", "Sink", 790.0, 370.0, Some(""));
        self.t_master("Floor Plan", "Bathtub", 770.0, 540.0, Some(""));
        self.t_text(150.0, 155.0, 160.0, 28.0, "Bedroom", 13.0);
        self.t_text(690.0, 155.0, 160.0, 28.0, "Bathroom", 13.0);
        self.t_text(280.0, 575.0, 200.0, 28.0, "Living Room", 13.0);
    }

    fn tpl_rack(&mut self) {
        self.t_title("Rack Diagram");
        self.t_text(130.0, 84.0, 220.0, 28.0, "Rack A", 14.0);
        self.t_shape("rect", 130.0, 120.0, 220.0, 600.0, "", "#f7f7f7", "#666666");
        self.t_master("Rack", "Patch Panel", 240.0, 160.0, Some("Patch Panel")).unwrap();
        for (i, n) in ["Web Server", "App Server", "DB Server"].iter().enumerate() {
            self.t_master("Rack", "Rack Server", 240.0, 225.0 + i as f32 * 55.0, Some(n));
        }
        self.t_master("Rack", "Blank Panel", 240.0, 390.0, Some(""));
        self.t_master("Rack", "UPS", 240.0, 660.0, Some("UPS"));
        self.t_text(480.0, 84.0, 220.0, 28.0, "Rack B", 14.0);
        self.t_shape("rect", 480.0, 120.0, 220.0, 600.0, "", "#f7f7f7", "#666666");
        self.t_master("Rack", "Rack Cabinet", 590.0, 300.0, Some(""));
        self.t_text(760.0, 200.0, 300.0, 90.0,
                    "Drag more units from the\nShapes pane (Rack category)\ninto each rack.", 12.0);
    }

    fn tpl_timeline(&mut self) {
        self.t_title("Timeline");
        let mut svg = String::from("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 1000 120\">");
        svg.push_str("<line x1=\"20\" y1=\"60\" x2=\"980\" y2=\"60\" stroke=\"#404040\" stroke-width=\"3\"/>");
        let cols = ["#2b579a", "#3aa79c", "#e8873a", "#b85450", "#9673a6"];
        for (i, cx) in [120.0, 320.0, 520.0, 720.0, 920.0].iter().enumerate() {
            svg.push_str(&format!("<circle cx=\"{cx}\" cy=\"60\" r=\"15\" fill=\"{}\"/>", cols[i]));
        }
        svg.push_str("</svg>");
        self.t_svg("Timeline", svg, 60.0, 340.0, 1000.0, 120.0);
        let events = ["2021\nKickoff", "2022\nDesign", "2023\nBuild", "2024\nLaunch", "2025\nGrowth"];
        for (i, ev) in events.iter().enumerate() {
            let cx = 60.0 + (120.0 + i as f32 * 200.0);
            if i % 2 == 0 {
                self.t_text(cx - 80.0, 250.0, 160.0, 56.0, ev, 13.0);
            } else {
                self.t_text(cx - 80.0, 480.0, 160.0, 56.0, ev, 13.0);
            }
        }
    }

    fn tpl_steps(&mut self) {
        self.t_title("Process Steps");
        let cols = ["#2b579a", "#3aa79c", "#e8873a", "#b85450", "#9673a6"];
        let names = ["1. Plan", "2. Design", "3. Build", "4. Test", "5. Launch"];
        let mut prev: Option<String> = None;
        for i in 0..5 {
            let id = self.t_shape("rounded_rect", 60.0 + i as f32 * 205.0, 400.0 - i as f32 * 55.0,
                                  180.0, 64.0, names[i], cols[i], cols[i]);
            if let Some(p) = &prev { self.t_connect(p, &id, "", "straight"); }
            prev = Some(id);
        }
    }

    fn tpl_pyramid(&mut self) {
        self.t_title("Pyramid");
        let cols = ["#2b579a", "#3aa79c", "#e8873a", "#b85450"];
        let mut svg = String::from("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 500 330\">");
        for i in 0..4 {
            let tw = 90.0 + i as f32 * 110.0;
            let bw = 90.0 + (i + 1) as f32 * 110.0;
            let y = 8.0 + i as f32 * 79.0;
            svg.push_str(&format!(
                "<polygon points=\"{:.0},{y} {:.0},{y} {:.0},{:.0} {:.0},{:.0}\" fill=\"{}\"/>",
                250.0 - tw / 2.0, 250.0 + tw / 2.0, 250.0 + bw / 2.0, y + 72.0, 250.0 - bw / 2.0, y + 72.0, cols[i]));
            svg.push_str(&format!("<line x1=\"{:.0}\" y1=\"{:.0}\" x2=\"492\" y2=\"{:.0}\" stroke=\"#999999\" stroke-width=\"1.5\"/>",
                                   250.0 + bw / 2.0, y + 36.0, y + 36.0));
        }
        svg.push_str("</svg>");
        self.t_svg("Pyramid", svg, 140.0, 150.0, 500.0, 330.0);
        for (i, n) in ["Vision", "Strategy", "Tactics", "Operations"].iter().enumerate() {
            self.t_text(665.0, 150.0 + 8.0 + i as f32 * 76.0, 240.0, 40.0, n, 15.0);
        }
    }

    fn tpl_cycle(&mut self) {
        self.t_title("Cycle Diagram (PDCA)");
        let spots = [(561.0, 190.0, "Plan", "#dae8fc"), (890.0, 410.0, "Do", "#d5e8d4"),
                     (561.0, 630.0, "Check", "#fff2cc"), (232.0, 410.0, "Act", "#f8cecc")];
        let mut ids = Vec::new();
        for (cx, cy, n, f) in spots {
            ids.push(self.t_shape("ellipse", cx - 90.0, cy - 42.0, 180.0, 84.0, n, f, "#666666"));
        }
        for i in 0..4 {
            self.t_connect(&ids[i], &ids[(i + 1) % 4], "", "curved");
        }
    }

    fn tpl_funnel(&mut self) {
        self.t_title("Sales Funnel");
        let cols = ["#2b579a", "#3aa79c", "#e8873a", "#b85450"];
        let mut svg = String::from("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 460 340\">");
        for i in 0..4 {
            let tw = 440.0 - i as f32 * 90.0;
            let bw = 440.0 - (i + 1) as f32 * 90.0;
            let y = 4.0 + i as f32 * 82.0;
            svg.push_str(&format!(
                "<polygon points=\"{:.0},{y} {:.0},{y} {:.0},{:.0} {:.0},{:.0}\" fill=\"{}\"/>",
                230.0 - tw / 2.0, 230.0 + tw / 2.0, 230.0 + bw / 2.0, y + 74.0, 230.0 - bw / 2.0, y + 74.0, cols[i]));
        }
        svg.push_str("</svg>");
        self.t_svg("Funnel", svg, 170.0, 160.0, 460.0, 340.0);
        let labels = ["Visitors - 10,000", "Leads - 4,200", "Opportunities - 1,150", "Customers - 320"];
        for (i, n) in labels.iter().enumerate() {
            self.t_text(290.0, 160.0 + 4.0 + i as f32 * 82.0 + 22.0, 220.0, 34.0, n, 13.0);
        }
    }

    fn tpl_venn(&mut self) {
        self.t_title("Venn Diagram");
        let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 460 420\">\
                   <circle cx=\"170\" cy=\"150\" r=\"120\" fill=\"#2b579a\" fill-opacity=\"0.45\"/>\
                   <circle cx=\"290\" cy=\"150\" r=\"120\" fill=\"#3aa79c\" fill-opacity=\"0.45\"/>\
                   <circle cx=\"230\" cy=\"255\" r=\"120\" fill=\"#e8873a\" fill-opacity=\"0.45\"/></svg>";
        self.t_svg("Venn", svg.into(), 300.0, 160.0, 460.0, 420.0);
        self.t_text(330.0, 230.0, 120.0, 30.0, "Quality", 14.0);
        self.t_text(610.0, 230.0, 120.0, 30.0, "Speed", 14.0);
        self.t_text(470.0, 480.0, 120.0, 30.0, "Cost", 14.0);
        self.t_text(470.0, 350.0, 120.0, 30.0, "Balance", 14.0);
    }

    fn tpl_compare(&mut self) {
        self.t_title("Pros and Cons");
        self.t_shape("rounded_rect", 80.0, 140.0, 460.0, 420.0,
                     "PROS\n\n+ Lower cost\n+ Faster setup\n+ Easy to maintain\n+ Scales quickly",
                     "#dff5e1", "#3aa79c");
        self.t_shape("rounded_rect", 580.0, 140.0, 460.0, 420.0,
                     "CONS\n\n- Less control\n- Monthly fee\n- Vendor lock-in\n- Needs internet",
                     "#fde3e3", "#b85450");
    }

    fn tpl_swot(&mut self) {
        self.t_title("SWOT Analysis");
        self.t_shape("rounded_rect", 70.0, 120.0, 480.0, 250.0,
                     "STRENGTHS\n\n- Strong brand\n- Loyal customers\n- Skilled team", "#dff5e1", "#3aa79c");
        self.t_shape("rounded_rect", 570.0, 120.0, 480.0, 250.0,
                     "WEAKNESSES\n\n- Small budget\n- Old tooling\n- Few staff", "#dbeafe", "#2b579a");
        self.t_shape("rounded_rect", 70.0, 400.0, 480.0, 250.0,
                     "OPPORTUNITIES\n\n- New markets\n- Partnerships\n- Automation", "#fef3c7", "#d79b00");
        self.t_shape("rounded_rect", 570.0, 400.0, 480.0, 250.0,
                     "THREATS\n\n- Competitors\n- Price pressure\n- Regulation", "#fee2e2", "#b85450");
    }

    fn tpl_gantt(&mut self) {
        self.t_title("Project Gantt");
        for w in 0..6 {
            self.t_text(250.0 + w as f32 * 135.0, 116.0, 120.0, 28.0,
                        &format!("Week {}", w + 1), 12.0);
        }
        let tasks = [("Planning", 0.0, 2.0, "#2b579a"), ("Design", 1.0, 2.0, "#3aa79c"),
                     ("Build", 2.0, 3.0, "#e8873a"), ("Test", 4.0, 1.0, "#b85450"),
                     ("Launch", 5.0, 1.0, "#9673a6")];
        for (i, (n, start, len, col)) in tasks.iter().enumerate() {
            let y = 165.0 + i as f32 * 64.0;
            self.t_text(50.0, y, 180.0, 34.0, n, 13.0);
            self.t_shape("rounded_rect", 250.0 + start * 135.0, y, len * 135.0 - 12.0, 34.0, "", col, col);
        }
    }

    fn tpl_kanban(&mut self) {
        self.t_title("Kanban Board");
        let cols: [(&str, &[&str]); 3] = [("To Do", &["Research", "Draft spec", "Book review"]),
                    ("In Progress", &["Prototype", "User testing"]),
                    ("Done", &["Kickoff", "Budget approved"])];
        for (i, (name, cards)) in cols.iter().enumerate() {
            let x = 60.0 + i as f32 * 340.0;
            self.t_shape("rect", x, 120.0, 320.0, 580.0, "", "#f2f2f2", "#cccccc");
            self.t_text(x + 10.0, 132.0, 300.0, 34.0, name, 15.0);
            for (j, card) in cards.iter().enumerate() {
                self.t_shape("rounded_rect", x + 16.0, 190.0 + j as f32 * 92.0, 288.0, 76.0,
                             card, "#ffffff", "#999999");
            }
        }
    }

    fn tpl_mind(&mut self) {
        let center = self.t_shape("ellipse", 476.0, 337.0, 170.0, 90.0, "Central Idea", "#dae8fc", "#6c8ebf");
        let branches = [(140.0, 140.0, "Branch 1"), (140.0, 580.0, "Branch 2"),
                        (880.0, 140.0, "Branch 3"), (880.0, 580.0, "Branch 4"),
                        (480.0, 110.0, "Branch 5"), (480.0, 610.0, "Branch 6")];
        for (cx, cy, n) in branches {
            let b = self.t_shape("ellipse", cx - 75.0, cy - 35.0, 150.0, 70.0, n, "#fff2cc", "#d6b656");
            self.t_connect(&center, &b, "", "curved");
        }
        self.t_text(60.0, 22.0, 1000.0, 42.0, "Mind Map", 20.0);
    }

    fn tpl_fishbone(&mut self, title: &str, top: &[&str], bot: &[&str]) {
        self.t_title(title);
        let n = top.len().max(bot.len());
        let xs: Vec<f32> = if n == 2 { vec![280.0, 560.0] } else { vec![170.0, 400.0, 620.0] };
        let mut svg = String::from("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 900 460\">");
        svg.push_str("<line x1=\"20\" y1=\"230\" x2=\"800\" y2=\"230\" stroke=\"#404040\" stroke-width=\"4\"/>");
        svg.push_str("<polygon points=\"800,200 872,230 800,260\" fill=\"#404040\"/>");
        for (i, x) in xs.iter().enumerate() {
            if i < top.len() {
                svg.push_str(&format!("<line x1=\"{x}\" y1=\"230\" x2=\"{:.0}\" y2=\"52\" stroke=\"#404040\" stroke-width=\"3\"/>", x - 70.0));
                for s in 0..2 {
                    let yy = 150.0 - s as f32 * 45.0;
                    let xx = x - 25.0 - s as f32 * 18.0;
                    svg.push_str(&format!("<line x1=\"{xx}\" y1=\"{yy}\" x2=\"{:.0}\" y2=\"{yy}\" stroke=\"#808080\" stroke-width=\"2\"/>", xx + 52.0));
                }
            }
            if i < bot.len() {
                svg.push_str(&format!("<line x1=\"{x}\" y1=\"230\" x2=\"{:.0}\" y2=\"408\" stroke=\"#404040\" stroke-width=\"3\"/>", x - 70.0));
                for s in 0..2 {
                    let yy = 310.0 + s as f32 * 45.0;
                    let xx = x - 25.0 - s as f32 * 18.0;
                    svg.push_str(&format!("<line x1=\"{xx}\" y1=\"{yy}\" x2=\"{:.0}\" y2=\"{yy}\" stroke=\"#808080\" stroke-width=\"2\"/>", xx + 52.0));
                }
            }
        }
        svg.push_str("</svg>");
        self.t_svg("Fishbone", svg, 80.0, 180.0, 900.0, 430.0);
        self.t_shape("rounded_rect", 905.0, 355.0, 150.0, 80.0, "Problem", "#f8cecc", "#b85450");
        for (i, x) in xs.iter().enumerate() {
            if i < top.len() {
                self.t_text(x - 60.0, 192.0, 170.0, 30.0, top[i], 14.0);
            }
            if i < bot.len() {
                self.t_text(x - 60.0, 570.0, 170.0, 30.0, bot[i], 14.0);
            }
        }
    }
}
