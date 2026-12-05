//! AI diagram generation via Gemini — same prompt contract, JSON spec
//! validation and topological layout as the Python module (Phase 8/10).

use super::model::{next_id, Connector, DiagramDocument, Page, Shape};
use serde_json::Value;

pub const DEFAULT_MODEL: &str = "gemini-flash-latest";
pub const KINDS: &[&str] = &[
    "rect", "rounded_rect", "diamond", "ellipse", "terminator", "database",
    "document", "parallelogram", "triangle", "hexagon", "text",
];

pub fn build_prompt(description: &str) -> String {
    format!(
        "You are a diagram generator for a Visio-like tool. Turn the description into ONE \
         JSON object (no markdown, no commentary) with this exact schema:\n\
         {{\"title\": \"short title\", \"shapes\": [{{\"name\": \"unique-id\", \"kind\": \"rect\", \
         \"text\": \"label\"}}], \"connectors\": [{{\"from\": \"id\", \"to\": \"id\", \"label\": \"\"}}]}}\n\
         Rules: kind must be one of: {}. Use 'diamond' for decisions, 'database' for data \
         stores, 'terminator' for start/end, 'document' for documents. At most 20 shapes. \
         Every connector's from/to must be a shape name. Keep labels short.\n\nDescription:\n{}",
        KINDS.join(", "),
        description
    )
}

pub fn extract_json(text: &str) -> Result<Value, String> {
    let t = text.trim();
    let t = t.strip_prefix("```json").or_else(|| t.strip_prefix("```")).unwrap_or(t);
    let t = t.strip_suffix("```").unwrap_or(t).trim();
    if let Ok(v) = serde_json::from_str::<Value>(t) {
        return Ok(v);
    }
    let start = t.find('{').ok_or("the model did not return JSON")?;
    let end = t.rfind('}').ok_or("the model did not return JSON")?;
    serde_json::from_str(&t[start..=end]).map_err(|e| format!("invalid JSON from model: {e}"))
}

fn kind_size(kind: &str) -> (f32, f32) {
    match kind {
        "diamond" => (130.0, 90.0),
        "ellipse" | "terminator" => (130.0, 60.0),
        "database" => (110.0, 80.0),
        "text" => (110.0, 36.0),
        _ => (150.0, 64.0),
    }
}

/// Validate a spec and lay it out with Kahn topological layering.
pub fn layout_document(spec: &Value) -> Result<(DiagramDocument, Vec<String>), String> {
    let mut notes = Vec::new();
    let empty = Vec::new();
    let raw_shapes = spec.get("shapes").and_then(|v| v.as_array()).unwrap_or(&empty);
    if raw_shapes.is_empty() {
        return Err("the spec contains no shapes".into());
    }
    let mut ids: Vec<String> = Vec::new();
    let mut kinds: Vec<String> = Vec::new();
    let mut texts: Vec<String> = Vec::new();
    for (i, item) in raw_shapes.iter().enumerate() {
        let mut name = item.get("name").and_then(|v| v.as_str())
            .unwrap_or("").trim().to_string();
        if name.is_empty() { name = format!("shape-{}", i + 1); }
        let mut candidate = name.clone();
        let mut n = 2;
        while ids.contains(&candidate) {
            candidate = format!("{name}-{n}");
            n += 1;
        }
        if candidate != name { notes.push(format!("renamed duplicate id '{name}'")); }
        ids.push(candidate);
        let mut kind = item.get("kind").and_then(|v| v.as_str()).unwrap_or("rect").to_string();
        if !KINDS.contains(&kind.as_str()) {
            notes.push(format!("unknown kind '{kind}' -> rect"));
            kind = "rect".into();
        }
        kinds.push(kind);
        texts.push(item.get("text").and_then(|v| v.as_str()).unwrap_or("").to_string());
    }
    let raw_conns = spec.get("connectors").and_then(|v| v.as_array()).unwrap_or(&empty);
    let mut edges: Vec<(usize, usize, String)> = Vec::new();
    for item in raw_conns {
        let from = item.get("from").and_then(|v| v.as_str()).unwrap_or("");
        let to = item.get("to").and_then(|v| v.as_str()).unwrap_or("");
        match (ids.iter().position(|x| x == from), ids.iter().position(|x| x == to)) {
            (Some(a), Some(b)) => edges.push((a, b,
                item.get("label").and_then(|v| v.as_str()).unwrap_or("").to_string())),
            _ => notes.push(format!("dropped connector {from} -> {to} (unknown endpoint)")),
        }
    }
    // Kahn layering on a DAG view (back-edges ignored for layering).
    let n = ids.len();
    let mut indeg = vec![0usize; n];
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (a, b, _) in &edges {
        if *a != *b {
            indeg[*b] += 1;
            adj[*a].push(*b);
        }
    }
    let mut level = vec![0usize; n];
    let mut queue: Vec<usize> = (0..n).filter(|&i| indeg[i] == 0).collect();
    let mut seen = vec![false; n];
    while let Some(u) = queue.pop() {
        seen[u] = true;
        for &v in &adj[u] {
            if level[v] < level[u] + 1 { level[v] = level[u] + 1; }
            indeg[v] -= 1;
            if indeg[v] == 0 { queue.push(v); }
        }
    }
    for i in 0..n {
        if !seen[i] { level[i] = level.iter().max().copied().unwrap_or(0); }
    }
    let max_level = level.iter().max().copied().unwrap_or(0);
    let mut page = Page::new("Page 1");
    let mut placed_ids: Vec<String> = Vec::new();
    for lvl in 0..=max_level {
        let row: Vec<usize> = (0..n).filter(|&i| level[i] == lvl).collect();
        let widths: f32 = row.iter().map(|&i| kind_size(&kinds[i]).0).sum::<f32>()
            + (row.len().saturating_sub(1)) as f32 * 40.0;
        let mut x = ((page.width - widths) / 2.0).max(30.0);
        for &i in &row {
            let (w, h) = kind_size(&kinds[i]);
            let id = next_id("shape");
            let mut shape = Shape::new(id.clone(), &kinds[i], x, 60.0 + lvl as f32 * 160.0, w, h);
            shape.name = ids[i].clone();
            shape.text = if texts[i].is_empty() { ids[i].clone() } else { texts[i].clone() };
            page.shapes.push(shape);
            placed_ids.push(id);
            x += w + 40.0;
        }
    }
    // map spec index -> placed id by matching order of creation per level:
    let mut index_to_id: Vec<String> = vec![String::new(); n];
    {
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by_key(|&i| level[i]);
        // creation order was level-major, stable within level by index
        let mut cursor = 0;
        for lvl in 0..=max_level {
            for &i in order.iter().filter(|&&i| level[i] == lvl) {
                index_to_id[i] = placed_ids[cursor].clone();
                cursor += 1;
            }
        }
    }
    for (a, b, label) in &edges {
        let mut conn = Connector::new(next_id("conn"), &index_to_id[*a], &index_to_id[*b]);
        conn.label = label.clone();
        conn.style = "right_angle".into();
        page.connectors.push(conn);
    }
    let mut doc = DiagramDocument::new();
    doc.title = spec.get("title").and_then(|v| v.as_str()).unwrap_or("AI Diagram").to_string();
    doc.pages = vec![page];
    notes.insert(0, format!("Generated '{}': {} shape(s), {} connector(s) in {} layer(s).",
                            doc.title, n, edges.len(), max_level + 1));
    Ok((doc, notes))
}

fn gemini_call(body: Value, api_key: &str, model: &str) -> Result<String, String> {
    if api_key.is_empty() {
        return Err("No Gemini API key — paste one in the dialog or set GEMINI_API_KEY.".into());
    }
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent");
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client.post(&url)
        .header("x-goog-api-key", api_key)
        .json(&body)
        .send()
        .map_err(|e| format!("Gemini request failed: {e}"))?;
    let status = resp.status();
    let value: Value = resp.json().map_err(|e| format!("Gemini response unreadable: {e}"))?;
    if !status.is_success() {
        let msg = value.get("error").and_then(|e| e.get("message"))
            .and_then(|m| m.as_str()).unwrap_or("unknown error");
        return Err(format!("Gemini error {status}: {msg}"));
    }
    value.get("candidates").and_then(|c| c.get(0))
        .and_then(|c| c.get("content")).and_then(|c| c.get("parts"))
        .and_then(|p| p.get(0)).and_then(|p| p.get("text"))
        .and_then(|t| t.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| "Gemini returned no text".into())
}

pub fn gemini_generate(prompt: &str, api_key: &str, model: &str) -> Result<String, String> {
    let body = serde_json::json!({
        "contents": [{"parts": [{"text": prompt}]}],
        "generationConfig": {"responseMimeType": "application/json"}
    });
    gemini_call(body, api_key, model)
}

pub fn translate_text(text: &str, target_lang: &str, api_key: &str,
                      model: &str) -> Result<String, String> {
    let body = serde_json::json!({
        "contents": [{"parts": [{"text": format!(
            "Translate the following text to {target_lang}. Return only the translation, with no quotes and no commentary.\n\n{text}")}]}]
    });
    gemini_call(body, api_key, model).map(|t| t.trim().to_string())
}

pub fn b64_encode(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

/// Handwriting recognition for the Draw tab's Ink to Text: sends a PNG
/// rendering of the selected ink strokes to Gemini vision.
pub fn recognize_ink(png_b64: &str, api_key: &str, model: &str) -> Result<String, String> {
    let body = serde_json::json!({
        "contents": [{"parts": [
            {"inline_data": {"mime_type": "image/png", "data": png_b64}},
            {"text": "Transcribe the handwriting in this image exactly as written. Return only the transcribed text - no quotes, no commentary, no markdown."}
        ]}]
    });
    gemini_call(body, api_key, model)
}

pub fn generate_diagram(description: &str, api_key: &str, model: &str)
    -> Result<(DiagramDocument, Vec<String>), String> {
    let answer = gemini_generate(&build_prompt(description), api_key, model)?;
    let spec = extract_json(&answer)?;
    layout_document(&spec)
}

pub fn document_to_spec(doc: &DiagramDocument) -> Value {
    let page = doc.page();
    let mut id_of = std::collections::HashMap::new();
    let mut shapes = Vec::new();
    for (i, s) in page.shapes.iter().enumerate() {
        let name = if s.name.is_empty() { format!("shape-{}", i + 1) } else { s.name.clone() };
        id_of.insert(s.id.clone(), name.clone());
        shapes.push(serde_json::json!({
            "name": name,
            "kind": if KINDS.contains(&s.kind.as_str()) { s.kind.clone() } else { "rect".into() },
            "text": if s.text.is_empty() { name } else { s.text.clone() },
        }));
    }
    let connectors: Vec<Value> = page.connectors.iter()
        .filter(|c| id_of.contains_key(&c.source_id) && id_of.contains_key(&c.target_id))
        .map(|c| serde_json::json!({
            "from": id_of[&c.source_id], "to": id_of[&c.target_id], "label": c.label }))
        .collect();
    serde_json::json!({ "title": doc.title, "shapes": shapes, "connectors": connectors })
}

pub fn modify_diagram(doc: &DiagramDocument, instruction: &str, api_key: &str, model: &str)
    -> Result<(DiagramDocument, Vec<String>), String> {
    let current = serde_json::to_string_pretty(&document_to_spec(doc)).unwrap_or_default();
    let prompt = format!(
        "You are a diagram editor for a Visio-like tool. Here is the current diagram as \
         JSON:\n\n{current}\n\nApply this change and output the COMPLETE revised diagram \
         as ONE JSON object in exactly the same schema — no markdown, no commentary. Keep \
         the ids of unchanged shapes identical.\n\nChange:\n{instruction}");
    let answer = gemini_generate(&prompt, api_key, model)?;
    let spec = extract_json(&answer)?;
    let (revised, mut notes) = layout_document(&spec)?;
    notes.push("Layout was regenerated for the revised diagram.".into());
    Ok((revised, notes))
}
