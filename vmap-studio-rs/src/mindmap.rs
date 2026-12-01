//! Mind-map editor: topic tree, balanced layout, canvas rendering.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Topic {
    pub id: u64,
    pub text: String,
    #[serde(default)]
    pub children: Vec<Topic>,
    #[serde(default)]
    pub dx: f32,
    #[serde(default)]
    pub dy: f32,
}

impl Topic {
    pub fn new(id: u64, text: &str) -> Self {
        Topic { id, text: text.into(), children: Vec::new(), dx: 0.0, dy: 0.0 }
    }
    pub fn find_mut(&mut self, id: u64) -> Option<&mut Topic> {
        if self.id == id { return Some(self); }
        for c in &mut self.children {
            if let Some(t) = c.find_mut(id) { return Some(t); }
        }
        None
    }
    pub fn find(&self, id: u64) -> Option<&Topic> {
        if self.id == id { return Some(self); }
        self.children.iter().find_map(|c| c.find(id))
    }
    pub fn remove(&mut self, id: u64) -> bool {
        if let Some(i) = self.children.iter().position(|c| c.id == id) {
            self.children.remove(i);
            return true;
        }
        self.children.iter_mut().any(|c| c.remove(id))
    }
    pub fn parent_of(&self, id: u64) -> Option<u64> {
        if self.children.iter().any(|c| c.id == id) { return Some(self.id); }
        self.children.iter().find_map(|c| c.parent_of(id))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Sheet {
    pub title: String,
    pub root: Topic,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MindDoc {
    pub title: String,
    pub sheets: Vec<Sheet>,
}

impl MindDoc {
    pub fn new() -> Self {
        MindDoc {
            title: "Untitled Map".into(),
            sheets: vec![Sheet { title: "Sheet 1".into(), root: Topic::new(1, "Central Topic") }],
        }
    }
}

pub struct MindmapApp {
    pub doc: MindDoc,
    pub sheet: usize,
    pub selected: Option<u64>,
    editing: Option<u64>,
    next_id: u64,
    pan: egui::Vec2,
    zoom: f32,
    drag_topic: Option<u64>,
    pub status: String,
}

const ROOT_FILL: egui::Color32 = egui::Color32::from_rgb(0x2B, 0x57, 0x97);
const NODE_FILL: egui::Color32 = egui::Color32::from_rgb(0xDA, 0xE8, 0xFC);
const NODE_STROKE: egui::Color32 = egui::Color32::from_rgb(0x6C, 0x8E, 0xBF);

fn text_size(text: &str, root: bool) -> egui::Vec2 {
    let per = if root { 10.5 } else { 7.6 };
    let w = (text.chars().count() as f32 * per + 30.0).max(90.0);
    egui::vec2(w, if root { 44.0 } else { 30.0 })
}

struct Placed {
    id: u64,
    rect: egui::Rect,
    parent: Option<egui::Pos2>,
    side: i32, // -1 left, +1 right, 0 root
}

impl MindmapApp {
    pub fn new() -> Self {
        MindmapApp {
            doc: MindDoc::new(), sheet: 0, selected: Some(1), editing: None,
            next_id: 2, pan: egui::Vec2::ZERO, zoom: 1.0, drag_topic: None,
            status: "Mind map ready.".into(),
        }
    }

    fn root(&mut self) -> &mut Topic {
        &mut self.doc.sheets[self.sheet].root
    }

    fn layout(&self, area_center: egui::Pos2) -> Vec<Placed> {
        let root = &self.doc.sheets[self.sheet].root;
        let mut out = Vec::new();
        let rs = text_size(&root.text, true);
        let root_rect = egui::Rect::from_center_size(
            area_center + egui::vec2(root.dx, root.dy), rs);
        out.push(Placed { id: root.id, rect: root_rect, parent: None, side: 0 });
        let (mut right, mut left): (Vec<&Topic>, Vec<&Topic>) = (Vec::new(), Vec::new());
        for (i, c) in root.children.iter().enumerate() {
            if i % 2 == 0 { right.push(c) } else { left.push(c) }
        }
        self.layout_side(&right, root_rect, 1, &mut out);
        self.layout_side(&left, root_rect, -1, &mut out);
        out
    }

    fn subtree_height(topic: &Topic) -> f32 {
        if topic.children.is_empty() { return 40.0; }
        topic.children.iter().map(Self::subtree_height).sum::<f32>().max(40.0)
    }

    fn layout_side(&self, topics: &[&Topic], parent: egui::Rect, side: i32, out: &mut Vec<Placed>) {
        let total: f32 = topics.iter().map(|t| Self::subtree_height(t)).sum();
        let mut y = parent.center().y - total / 2.0;
        for topic in topics {
            let h = Self::subtree_height(topic);
            let size = text_size(&topic.text, false);
            let x = if side > 0 {
                parent.max.x + 70.0 + topic.dx
            } else {
                parent.min.x - 70.0 - size.x + topic.dx
            };
            let rect = egui::Rect::from_min_size(
                egui::pos2(x, y + h / 2.0 - size.y / 2.0 + topic.dy), size);
            out.push(Placed { id: topic.id, rect, parent: Some(parent.center()), side });
            let kids: Vec<&Topic> = topic.children.iter().collect();
            self.layout_side(&kids, rect, side, out);
            y += h;
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        // Toolbar row
        ui.horizontal(|ui| {
            if ui.button("➕ Subtopic (Tab)").clicked() { self.add_child(); }
            if ui.button("➕ Sibling (Enter)").clicked() { self.add_sibling(); }
            if ui.button("🗑 Delete (Del)").clicked() { self.delete_selected(); }
            ui.separator();
            ui.label("Zoom");
            ui.add(egui::Slider::new(&mut self.zoom, 0.4..=2.0).show_value(false));
            if ui.button("Fit").clicked() { self.zoom = 1.0; self.pan = egui::Vec2::ZERO; }
            ui.separator();
            ui.label(&self.status);
        });
        ui.separator();

        let (response, painter) = ui.allocate_painter(ui.available_size(), egui::Sense::click_and_drag());
        let area = response.rect;
        let center = area.center() + self.pan;
        let raw = self.layout(center);
        // Apply zoom around the canvas centre.
        let placed: Vec<Placed> = raw.iter().map(|p| Placed {
            id: p.id,
            rect: egui::Rect::from_center_size(
                center + (p.rect.center() - center) * self.zoom, p.rect.size() * self.zoom),
            parent: p.parent.map(|c| center + (c - center) * self.zoom),
            side: p.side,
        }).collect();
        let dark = ui.visuals().dark_mode;
        let text_color = if dark { egui::Color32::WHITE } else { egui::Color32::BLACK };

        // Branches
        for p in &placed {
            if let Some(parent_center) = p.parent {
                let to = if p.side > 0 { p.rect.left_center() } else { p.rect.right_center() };
                let mut start = parent_center;
                for q in &placed {
                    if (q.rect.center() - parent_center).length() < 0.6 {
                        start = if p.side > 0 { q.rect.right_center() } else { q.rect.left_center() };
                    }
                }
                let mid1 = egui::pos2(start.x + (to.x - start.x) * 0.5, start.y);
                let mid2 = egui::pos2(start.x + (to.x - start.x) * 0.5, to.y);
                painter.add(egui::Shape::CubicBezier(egui::epaint::CubicBezierShape::from_points_stroke(
                    [start, mid1, mid2, to], false, egui::Color32::TRANSPARENT,
                    egui::Stroke::new(2.0, NODE_STROKE),
                )));
            }
        }
        // Topics
        for p in &placed {
            let is_root = p.parent.is_none();
            let topic = self.doc.sheets[self.sheet].root.find(p.id).unwrap();
            let fill = if is_root { ROOT_FILL } else { NODE_FILL };
            let rect = p.rect;
            painter.rect_filled(rect, 8.0, fill);
            let stroke = if self.selected == Some(p.id) {
                egui::Stroke::new(2.5, egui::Color32::from_rgb(0xE6, 0x9C, 0x00))
            } else {
                egui::Stroke::new(1.5, NODE_STROKE)
            };
            painter.rect_stroke(rect, 8.0, stroke);
            if self.editing != Some(p.id) {
                painter.text(rect.center(), egui::Align2::CENTER_CENTER, &topic.text,
                             egui::FontId::proportional(if is_root { 17.0 } else { 13.0 }),
                             if is_root { egui::Color32::WHITE } else { text_color });
            }
        }
        // Inline editing overlay
        if let Some(edit_id) = self.editing {
            if let Some(p) = placed.iter().find(|p| p.id == edit_id) {
                let mut text = self.root().find(edit_id).map(|t| t.text.clone()).unwrap_or_default();
                let edit = egui::TextEdit::singleline(&mut text)
                    .desired_width(p.rect.width())
                    .horizontal_align(egui::Align::Center);
                let resp = ui.put(p.rect, edit);
                resp.request_focus();
                if resp.changed() {
                    if let Some(t) = self.root().find_mut(edit_id) { t.text = text; }
                }
                if resp.lost_focus() { self.editing = None; }
            }
        }
        // Pointer interactions
        let pointer = ui.ctx().pointer_interact_pos();
        if response.double_clicked() {
            if let Some(pos) = pointer {
                if let Some(p) = placed.iter().rev().find(|p| p.rect.contains(pos)) {
                    self.selected = Some(p.id);
                    self.editing = Some(p.id);
                }
            }
        } else if response.drag_started() {
            if let Some(pos) = pointer {
                if let Some(p) = placed.iter().rev().find(|p| p.rect.contains(pos)) {
                    self.selected = Some(p.id);
                    self.drag_topic = Some(p.id);
                }
            }
        }
        if response.dragged() {
            if let Some(id) = self.drag_topic {
                let delta = response.drag_delta() / self.zoom;
                if let Some(t) = self.root().find_mut(id) { t.dx += delta.x; t.dy += delta.y; }
            } else {
                self.pan += response.drag_delta();
            }
        }
        if response.drag_stopped() { self.drag_topic = None; }
        if response.clicked() {
            if let Some(pos) = pointer {
                match placed.iter().rev().find(|p| p.rect.contains(pos)) {
                    Some(p) => self.selected = Some(p.id),
                    None => self.selected = None,
                }
            }
        }
        // Keys
        if ui.ctx().input(|i| i.key_pressed(egui::Key::Tab)) && self.editing.is_none() { self.add_child(); }
        if ui.ctx().input(|i| i.key_pressed(egui::Key::Enter)) && self.editing.is_none() { self.add_sibling(); }
        if ui.ctx().input(|i| i.key_pressed(egui::Key::Delete)) && self.editing.is_none() { self.delete_selected(); }
    }

    fn add_child(&mut self) {
        let Some(sel) = self.selected else { return };
        let id = self.next_id;
        self.next_id += 1;
        if let Some(t) = self.root().find_mut(sel) {
            t.children.push(Topic::new(id, "New Topic"));
            self.selected = Some(id);
            self.editing = Some(id);
        }
    }

    fn add_sibling(&mut self) {
        let Some(sel) = self.selected else { return };
        if sel == self.root().id { self.add_child(); return; }
        let parent_id = self.root().parent_of(sel);
        if let Some(pid) = parent_id {
            let id = self.next_id;
            self.next_id += 1;
            if let Some(p) = self.root().find_mut(pid) {
                p.children.push(Topic::new(id, "New Topic"));
                self.selected = Some(id);
                self.editing = Some(id);
            }
        }
    }

    fn delete_selected(&mut self) {
        let Some(sel) = self.selected else { return };
        if sel == self.root().id { return; }
        self.root().remove(sel);
        self.selected = Some(self.root().id);
    }
}
