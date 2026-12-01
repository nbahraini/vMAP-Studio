//! Minimal SVG renderer for the built-in stencil artwork.
//!
//! Covers the subset the vMAP libraries use: rect, circle, ellipse, line,
//! polyline, polygon and path (M/L/H/V/C/S/Q/Z, absolute + relative),
//! with inherited fill/stroke from the root element.

use egui::{Color32, Pos2, Rect, Shape, Stroke};
use egui::epaint::PathShape;

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    // find name="value" or name='value'
    let pat = format!("{name}=");
    let mut rest = tag;
    while let Some(i) = rest.find(&pat) {
        let before_ok = i == 0 || !rest.as_bytes()[i - 1].is_ascii_alphanumeric()
            && rest.as_bytes()[i - 1] != b'-' && rest.as_bytes()[i - 1] != b'_';
        let after = &rest[i + pat.len()..];
        if before_ok && (after.starts_with('"') || after.starts_with('\'')) {
            let q = after.as_bytes()[0];
            if let Some(end) = after[1..].find(q as char) {
                return Some(&after[1..1 + end]);
            }
        }
        rest = &rest[i + pat.len()..];
    }
    None
}

fn num(tag: &str, name: &str, default: f32) -> f32 {
    attr(tag, name).and_then(|v| v.parse().ok()).unwrap_or(default)
}

fn parse_numbers(text: &str) -> Vec<f32> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        if ch.is_ascii_digit() || ch == '.' || ch == '-' || ch == '+' {
            if (ch == '-' || ch == '+') && !cur.is_empty() && !cur.ends_with('e') {
                if let Ok(v) = cur.parse() { out.push(v); }
                cur = String::new();
            }
            cur.push(ch);
        } else {
            if let Ok(v) = cur.parse() { out.push(v); }
            cur = String::new();
        }
    }
    if let Ok(v) = cur.parse() { out.push(v); }
    out
}

struct Ctx {
    ox: f32, oy: f32, sx: f32, sy: f32,
    fill: Option<Color32>, stroke: Option<Color32>, sw: f32,
}

impl Ctx {
    fn p(&self, x: f32, y: f32) -> Pos2 {
        Pos2::new(self.ox + x * self.sx, self.oy + y * self.sy)
    }
    fn stroke(&self) -> Stroke {
        Stroke::new(self.sw.max(0.6), self.stroke.unwrap_or(Color32::BLACK))
    }
    fn paint(&self, points: Vec<Pos2>, closed: bool) -> Shape {
        let mut shape = if closed {
            PathShape::closed_line(points, self.stroke())
        } else {
            PathShape::line(points, self.stroke())
        };
        if closed {
            if let Some(f) = self.fill {
                shape.fill = f;
            }
        }
        Shape::Path(shape)
    }
}

fn parse_color(value: &str, fallback: Option<Color32>) -> Option<Color32> {
    let v = value.trim();
    if v == "none" {
        None
    } else if v.starts_with('#') {
        Some(super::model::color(v))
    } else {
        fallback
    }
}

fn element_ctx(base: &Ctx, tag: &str) -> Ctx {
    let mut ctx = Ctx { ox: base.ox, oy: base.oy, sx: base.sx, sy: base.sy,
                        fill: base.fill, stroke: base.stroke, sw: base.sw };
    if let Some(v) = attr(tag, "fill") { ctx.fill = parse_color(v, ctx.fill); }
    if let Some(v) = attr(tag, "stroke") { ctx.stroke = parse_color(v, ctx.stroke); }
    if let Some(v) = attr(tag, "stroke-width") {
        if let Ok(w) = v.parse::<f32>() { ctx.sw = w * base.sx; }
    }
    ctx
}

fn path_points(d: &str) -> Vec<(Vec<Pos2>, bool)> {
    // Returns subpaths (points, closed).
    let mut subpaths: Vec<(Vec<Pos2>, bool)> = Vec::new();
    let mut tokens: Vec<(char, f32)> = Vec::new(); // ('#', value) for numbers
    let mut i = 0;
    let bytes = d.as_bytes();
    let mut cur_num = String::new();
    let flush = |cur_num: &mut String, tokens: &mut Vec<(char, f32)>| {
        if let Ok(v) = cur_num.parse::<f32>() { tokens.push(('#', v)); }
        cur_num.clear();
    };
    while i < bytes.len() {
        let ch = bytes[i] as char;
        if ch.is_ascii_alphabetic() {
            flush(&mut cur_num, &mut tokens);
            tokens.push((ch, 0.0));
        } else if ch.is_ascii_digit() || ch == '.' || ch == '-' || ch == '+' {
            if (ch == '-' || ch == '+') && !cur_num.is_empty() {
                flush(&mut cur_num, &mut tokens);
            }
            cur_num.push(ch);
        } else {
            flush(&mut cur_num, &mut tokens);
        }
        i += 1;
    }
    flush(&mut cur_num, &mut tokens);

    let mut pos = Pos2::ZERO;
    let mut start = Pos2::ZERO;
    let mut current: Vec<Pos2> = Vec::new();
    let mut cmd = ' ';
    let mut prev_ctrl: Option<Pos2> = None;
    let mut idx = 0;
    let nums = |tokens: &Vec<(char, f32)>, idx: &mut usize, n: usize| -> Option<Vec<f32>> {
        let mut out = Vec::new();
        let mut j = *idx;
        while out.len() < n && j < tokens.len() && tokens[j].0 == '#' {
            out.push(tokens[j].1);
            j += 1;
        }
        if out.len() == n { *idx = j; Some(out) } else { None }
    };
    while idx < tokens.len() {
        if tokens[idx].0 != '#' {
            cmd = tokens[idx].0;
            idx += 1;
            if cmd == 'Z' || cmd == 'z' {
                if !current.is_empty() {
                    subpaths.push((std::mem::take(&mut current), true));
                }
                pos = start;
                continue;
            }
        }
        let rel = cmd.is_lowercase();
        let abs = |v: f32, base: f32| if rel { base + v } else { v };
        match cmd.to_ascii_uppercase() {
            'M' => {
                if let Some(v) = nums(&tokens, &mut idx, 2) {
                    if !current.is_empty() { subpaths.push((std::mem::take(&mut current), false)); }
                    pos = Pos2::new(abs(v[0], pos.x), abs(v[1], pos.y));
                    start = pos;
                    current.push(pos);
                    cmd = if rel { 'l' } else { 'L' };
                } else { break; }
            }
            'L' => {
                if let Some(v) = nums(&tokens, &mut idx, 2) {
                    pos = Pos2::new(abs(v[0], pos.x), abs(v[1], pos.y));
                    current.push(pos);
                    prev_ctrl = None;
                } else { break; }
            }
            'H' => {
                if let Some(v) = nums(&tokens, &mut idx, 1) {
                    pos.x = abs(v[0], pos.x);
                    current.push(pos);
                    prev_ctrl = None;
                } else { break; }
            }
            'V' => {
                if let Some(v) = nums(&tokens, &mut idx, 1) {
                    pos.y = abs(v[0], pos.y);
                    current.push(pos);
                    prev_ctrl = None;
                } else { break; }
            }
            'C' => {
                if let Some(v) = nums(&tokens, &mut idx, 6) {
                    let c1 = Pos2::new(abs(v[0], pos.x), abs(v[1], pos.y));
                    let c2 = Pos2::new(abs(v[2], pos.x), abs(v[3], pos.y));
                    let end = Pos2::new(abs(v[4], pos.x), abs(v[5], pos.y));
                    for s in 1..=12 {
                        let t = s as f32 / 12.0;
                        let mt = 1.0 - t;
                        let p = Pos2::new(
                            mt * mt * mt * pos.x + 3.0 * mt * mt * t * c1.x + 3.0 * mt * t * t * c2.x + t * t * t * end.x,
                            mt * mt * mt * pos.y + 3.0 * mt * mt * t * c1.y + 3.0 * mt * t * t * c2.y + t * t * t * end.y,
                        );
                        current.push(p);
                    }
                    pos = end;
                    prev_ctrl = Some(c2);
                } else { break; }
            }
            'S' => {
                if let Some(v) = nums(&tokens, &mut idx, 4) {
                    let c1 = prev_ctrl.map(|c| Pos2::new(2.0 * pos.x - c.x, 2.0 * pos.y - c.y)).unwrap_or(pos);
                    let c2 = Pos2::new(abs(v[0], pos.x), abs(v[1], pos.y));
                    let end = Pos2::new(abs(v[2], pos.x), abs(v[3], pos.y));
                    for s in 1..=12 {
                        let t = s as f32 / 12.0;
                        let mt = 1.0 - t;
                        let p = Pos2::new(
                            mt * mt * mt * pos.x + 3.0 * mt * mt * t * c1.x + 3.0 * mt * t * t * c2.x + t * t * t * end.x,
                            mt * mt * mt * pos.y + 3.0 * mt * mt * t * c1.y + 3.0 * mt * t * t * c2.y + t * t * t * end.y,
                        );
                        current.push(p);
                    }
                    pos = end;
                    prev_ctrl = Some(c2);
                } else { break; }
            }
            'Q' => {
                if let Some(v) = nums(&tokens, &mut idx, 4) {
                    let c = Pos2::new(abs(v[0], pos.x), abs(v[1], pos.y));
                    let end = Pos2::new(abs(v[2], pos.x), abs(v[3], pos.y));
                    for s in 1..=10 {
                        let t = s as f32 / 10.0;
                        let mt = 1.0 - t;
                        let p = Pos2::new(
                            mt * mt * pos.x + 2.0 * mt * t * c.x + t * t * end.x,
                            mt * mt * pos.y + 2.0 * mt * t * c.y + t * t * end.y,
                        );
                        current.push(p);
                    }
                    pos = end;
                    prev_ctrl = None;
                } else { break; }
            }
            _ => { idx += 1; }
        }
    }
    if !current.is_empty() {
        subpaths.push((current, false));
    }
    subpaths
}

/// Render an SVG document into egui shapes inside `target`.
pub fn render_svg(svg: &str, target: Rect) -> Vec<Shape> {
    let mut out = Vec::new();
    // viewBox
    let (mut vb) = (0.0f32, 0.0f32, 100.0f32, 80.0f32);
    if let Some(i) = svg.find("viewBox") {
        let nums = parse_numbers(&svg[i..svg.len().min(i + 60)]);
        if nums.len() >= 4 { vb = (nums[0], nums[1], nums[2], nums[3]); }
    }
    let root_tag_end = svg.find('>').unwrap_or(svg.len());
    let root_tag = &svg[..root_tag_end];
    let base = Ctx {
        ox: target.min.x - vb.0 * (target.width() / vb.2.max(1.0)),
        oy: target.min.y - vb.1 * (target.height() / vb.3.max(1.0)),
        sx: target.width() / vb.2.max(1.0),
        sy: target.height() / vb.3.max(1.0),
        fill: attr(root_tag, "fill").and_then(|v| parse_color(v, None)),
        stroke: attr(root_tag, "stroke").and_then(|v| parse_color(v, None)),
        sw: attr(root_tag, "stroke-width").and_then(|v| v.parse().ok()).unwrap_or(2.0)
            * (target.width() / vb.2.max(1.0)),
    };
    // Walk element tags.
    let bytes = svg.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'<' && i + 1 < bytes.len() && (bytes[i + 1] as char).is_ascii_alphabetic() {
            let end = svg[i..].find('>').map(|e| i + e).unwrap_or(svg.len());
            let tag = &svg[i + 1..end];
            let name_end = tag.find(|c: char| c.is_whitespace() || c == '/').unwrap_or(tag.len());
            let name = &tag[..name_end];
            let ctx = element_ctx(&base, tag);
            match name {
                "rect" => {
                    let r = Rect::from_min_size(
                        ctx.p(num(tag, "x", 0.0), num(tag, "y", 0.0)),
                        egui::vec2(num(tag, "width", 0.0) * ctx.sx, num(tag, "height", 0.0) * ctx.sy),
                    );
                    let rx = num(tag, "rx", 0.0) * ctx.sx;
                    out.push(Shape::rect_filled(r, rx, ctx.fill.unwrap_or(Color32::TRANSPARENT)));
                    out.push(Shape::rect_stroke(r, rx, ctx.stroke()));
                }
                "circle" => {
                    let c = ctx.p(num(tag, "cx", 0.0), num(tag, "cy", 0.0));
                    let r = num(tag, "r", 0.0) * ctx.sx;
                    out.push(Shape::circle_filled(c, r, ctx.fill.unwrap_or(Color32::TRANSPARENT)));
                    out.push(Shape::circle_stroke(c, r, ctx.stroke()));
                }
                "ellipse" => {
                    let c = ctx.p(num(tag, "cx", 0.0), num(tag, "cy", 0.0));
                    let points: Vec<Pos2> = (0..=28)
                        .map(|s| {
                            let t = s as f32 / 28.0 * std::f32::consts::TAU;
                            Pos2::new(c.x + num(tag, "rx", 0.0) * ctx.sx * t.cos(),
                                      c.y + num(tag, "ry", 0.0) * ctx.sy * t.sin())
                        })
                        .collect();
                    out.push(ctx.paint(points, true));
                }
                "line" => {
                    out.push(Shape::line_segment(
                        [ctx.p(num(tag, "x1", 0.0), num(tag, "y1", 0.0)),
                         ctx.p(num(tag, "x2", 0.0), num(tag, "y2", 0.0))],
                        ctx.stroke(),
                    ));
                }
                "polyline" | "polygon" => {
                    if let Some(points_attr) = attr(tag, "points") {
                        let nums = parse_numbers(points_attr);
                        let points: Vec<Pos2> = nums.chunks(2)
                            .filter(|c| c.len() == 2)
                            .map(|c| ctx.p(c[0], c[1]))
                            .collect();
                        if points.len() >= 2 {
                            out.push(ctx.paint(points, name == "polygon"));
                        }
                    }
                }
                "path" => {
                    if let Some(d) = attr(tag, "d") {
                        for (points, closed) in path_points(d) {
                            let mapped: Vec<Pos2> = points.iter().map(|p| ctx.p(p.x, p.y)).collect();
                            if mapped.len() >= 2 {
                                out.push(ctx.paint(mapped, closed));
                            }
                        }
                    }
                }
                _ => {}
            }
            i = end + 1;
        } else {
            i += 1;
        }
    }
    out
}
