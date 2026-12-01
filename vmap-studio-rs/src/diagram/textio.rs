//! Text diagram interchange — Mermaid / PlantUML / Graphviz DOT import
//! (common subsets) and Mermaid export. Port of the Python Phase 9 module.

use super::ai::layout_document;
use super::model::DiagramDocument;
use regex::Regex;
use serde_json::{json, Value};
use std::collections::HashMap;

fn clean_label(raw: &str) -> String {
    raw.trim().trim_matches('"').replace("<br/>", " ").replace("<br>", " ")
}

pub fn import_mermaid(text: &str) -> Result<(DiagramDocument, Vec<String>), String> {
    let edge_re = Regex::new(
        r"(--\s*(?P<l1>[^-]+?)\s*-->|-\.\s*(?P<l2>[^.]+?)\s*\.->|-->\s*\|(?P<l3>[^|]*)\||<-->|-->|---|-\.->|==>|--)")
        .unwrap();
    let node_re = Regex::new(
        r"^([\w-]+)\s*(?:\[\[(?P<sub>.*)\]\]|\[\((?P<db>.*)\)\]|\(\((?P<ell>.*)\)\)|\((?P<rnd>[^)]*)\)|\[(?P<rect>[^\]]*)\]|\{(?P<dia>[^}]*)\}|>(?P<doc>[^\]]*)\])?$")
        .unwrap();
    let mut notes = Vec::new();
    let mut order: Vec<String> = Vec::new();
    let mut kinds: HashMap<String, String> = HashMap::new();
    let mut texts: HashMap<String, String> = HashMap::new();
    let mut edges: Vec<(String, String, String)> = Vec::new();

    let mut declare = |id: &str, kind: &str, label: &str,
                       order: &mut Vec<String>, kinds: &mut HashMap<String, String>,
                       texts: &mut HashMap<String, String>| {
        if !order.contains(&id.to_string()) {
            order.push(id.to_string());
            kinds.insert(id.to_string(), kind.to_string());
            texts.insert(id.to_string(), if label.is_empty() { id.to_string() } else { label.to_string() });
        } else if !label.is_empty() {
            texts.insert(id.to_string(), label.to_string());
            kinds.insert(id.to_string(), kind.to_string());
        }
    };

    for raw_line in text.replace(';', "\n").lines() {
        let mut line = raw_line.trim().to_string();
        if let Some(i) = line.find("%%") { line.truncate(i); }
        let line = line.trim();
        if line.is_empty() { continue; }
        let lower = line.to_lowercase();
        if lower.starts_with("flowchart") || lower.starts_with("graph ") || lower == "graph" {
            continue;
        }
        if lower.starts_with("subgraph") {
            notes.push("subgraphs are imported flat (no containers yet)".into());
            continue;
        }
        if ["end", "classdef", "class ", "style ", "click ", "linkstyle"]
            .iter().any(|p| lower.starts_with(p)) {
            continue;
        }
        // Split the statement into node tokens around edge operators.
        let mut tokens: Vec<String> = Vec::new();
        let mut labels: Vec<String> = Vec::new();
        let mut last = 0;
        for m in edge_re.find_iter(line) {
            tokens.push(line[last..m.start()].trim().to_string());
            let caps = edge_re.captures_at(line, m.start()).unwrap();
            labels.push(clean_label(
                caps.name("l1").or_else(|| caps.name("l2")).or_else(|| caps.name("l3"))
                    .map(|c| c.as_str()).unwrap_or("")));
            last = m.end();
        }
        tokens.push(line[last..].trim().to_string());
        let mut prev: Option<String> = None;
        for (ti, token) in tokens.iter().enumerate() {
            if token.is_empty() { continue; }
            let Some(caps) = node_re.captures(token) else {
                notes.push(format!("skipped unparsable token '{token}'"));
                continue;
            };
            let id = caps.get(1).unwrap().as_str().to_string();
            let (kind, label) = if let Some(v) = caps.name("db") { ("database", v.as_str()) }
                else if let Some(v) = caps.name("ell") { ("ellipse", v.as_str()) }
                else if let Some(v) = caps.name("dia") { ("diamond", v.as_str()) }
                else if let Some(v) = caps.name("rnd") { ("rounded_rect", v.as_str()) }
                else if let Some(v) = caps.name("doc") { ("document", v.as_str()) }
                else if let Some(v) = caps.name("sub") { ("rect", v.as_str()) }
                else if let Some(v) = caps.name("rect") { ("rect", v.as_str()) }
                else { ("rect", "") };
            declare(&id, kind, &clean_label(label), &mut order, &mut kinds, &mut texts);
            if let Some(p) = &prev {
                let label = labels.get(ti - 1).cloned().unwrap_or_default();
                edges.push((p.clone(), id.clone(), label));
            }
            prev = Some(id);
        }
    }
    if order.is_empty() {
        return Err("No Mermaid nodes found — expected a flowchart.".into());
    }
    let spec = json!({
        "title": "Mermaid Import",
        "shapes": order.iter().map(|id| json!({
            "name": id, "kind": kinds[id], "text": texts[id] })).collect::<Vec<_>>(),
        "connectors": edges.iter().map(|(a, b, l)| json!({
            "from": a, "to": b, "label": l })).collect::<Vec<_>>(),
    });
    let (doc, mut report) = layout_document(&spec)?;
    report.extend(notes);
    Ok((doc, report))
}

pub fn import_plantuml(text: &str) -> Result<(DiagramDocument, Vec<String>), String> {
    let mut notes = Vec::new();
    let mut shapes: Vec<Value> = Vec::new();
    let mut edges: Vec<Value> = Vec::new();
    let mut tails: Vec<String> = Vec::new();
    let mut pending: HashMap<String, String> = HashMap::new();
    let mut if_stack: Vec<(String, Vec<String>)> = Vec::new();
    let mut loop_start: Vec<String> = Vec::new();
    let mut awaiting_body = false;
    let mut counter = 0;

    fn connect(tails: &mut Vec<String>, pending: &mut HashMap<String, String>,
               edges: &mut Vec<Value>, new: &str) {
        for tail in tails.iter() {
            edges.push(json!({"from": tail, "to": new,
                              "label": pending.remove(tail).unwrap_or_default()}));
        }
    }

    for raw in text.lines() {
        let line = raw.trim().trim_end_matches(';').trim();
        if line.is_empty() || line.starts_with('\'') || line == "@startuml" || line == "@enduml" {
            continue;
        }
        let lower = line.to_lowercase();
        counter += 1;
        let id = format!("n{counter}");
        if lower == "start" {
            shapes.push(json!({"name": id, "kind": "terminator", "text": "Start"}));
            connect(&mut tails, &mut pending, &mut edges, &id);
            if awaiting_body { loop_start.push(id.clone()); awaiting_body = false; }
            tails = vec![id];
        } else if lower == "stop" || lower == "end" {
            shapes.push(json!({"name": id, "kind": "terminator", "text": "End"}));
            connect(&mut tails, &mut pending, &mut edges, &id);
            tails = vec![];
        } else if line.starts_with(':') {
            let label = line.trim_start_matches(':').trim_end_matches(';').trim();
            shapes.push(json!({"name": id, "kind": "rect", "text": label}));
            connect(&mut tails, &mut pending, &mut edges, &id);
            if awaiting_body { loop_start.push(id.clone()); awaiting_body = false; }
            tails = vec![id];
        } else if lower.starts_with("if ") || lower.starts_with("if(") {
            let cond = line[line.find('(').unwrap_or(0)..line.rfind(')').unwrap_or(line.len()) + 1]
                .trim_matches(|c| c == '(' || c == ')').to_string();
            shapes.push(json!({"name": id, "kind": "diamond", "text": cond}));
            connect(&mut tails, &mut pending, &mut edges, &id);
            if_stack.push((id.clone(), Vec::new()));
            if let Some(t) = line.rfind("then") {
                let label = line[t + 4..].trim().trim_matches(|c| c == '(' || c == ')').to_string();
                if !label.is_empty() { pending.insert(id.clone(), label); }
            }
            tails = vec![id];
        } else if lower.starts_with("else") {
            if let Some(top) = if_stack.last() {
                let diamond = top.0.clone();
                let then_tails = std::mem::replace(&mut tails, vec![diamond.clone()]);
                if_stack.last_mut().unwrap().1 = then_tails;
                let label = line[4..].trim().trim_matches(|c| c == '(' || c == ')').to_string();
                if !label.is_empty() { pending.insert(diamond, label); }
            }
        } else if lower.starts_with("endif") {
            if let Some((_, then_tails)) = if_stack.pop() {
                tails.extend(then_tails);
            }
        } else if lower == "repeat" {
            awaiting_body = true;
        } else if lower.starts_with("repeat while") {
            let cond = line[line.find('(').unwrap_or(0)..line.rfind(')').unwrap_or(line.len()) + 1]
                .trim_matches(|c| c == '(' || c == ')').to_string();
            shapes.push(json!({"name": id, "kind": "diamond", "text": cond}));
            connect(&mut tails, &mut pending, &mut edges, &id);
            if let Some(target) = loop_start.pop() {
                edges.push(json!({"from": id, "to": target, "label": "yes"}));
            }
            pending.insert(id.clone(), "no".into());
            tails = vec![id];
        } else if line.starts_with('|') {
            notes.push("swimlanes are imported flat (no containers yet)".into());
        } else {
            notes.push(format!("skipped line '{line}'"));
        }
    }
    if shapes.is_empty() {
        return Err("No PlantUML activity elements found.".into());
    }
    let spec = json!({"title": "PlantUML Import", "shapes": shapes, "connectors": edges});
    let (doc, mut report) = layout_document(&spec)?;
    report.extend(notes);
    Ok((doc, report))
}

pub fn import_dot(text: &str) -> Result<(DiagramDocument, Vec<String>), String> {
    let mut notes = Vec::new();
    let mut order: Vec<String> = Vec::new();
    let mut kinds: HashMap<String, String> = HashMap::new();
    let mut texts: HashMap<String, String> = HashMap::new();
    let mut edges: Vec<Value> = Vec::new();
    let shape_map = |s: &str| -> &str {
        match s {
            "diamond" => "diamond",
            "ellipse" | "circle" | "oval" => "ellipse",
            "cylinder" => "database",
            "parallelogram" => "parallelogram",
            "note" | "folder" => "document",
            _ => "rect",
        }
    };
    let body = text[text.find('{').unwrap_or(0) + 1..text.rfind('}').unwrap_or(text.len())].to_string();
    for stmt in body.split(';') {
        let stmt = stmt.trim();
        if stmt.is_empty() { continue; }
        let lower = stmt.to_lowercase();
        if lower.starts_with("graph") || lower.starts_with("node") || lower.starts_with("edge")
            || lower.starts_with("rankdir") || lower.starts_with("bgcolor") {
            continue;
        }
        let (main, attrs) = match stmt.find('[') {
            Some(i) => (&stmt[..i], &stmt[i..]),
            None => (stmt, ""),
        };
        let label_of = |attrs: &str| -> String {
            if let Some(i) = attrs.find("label") {
                let rest = &attrs[i..];
                if let Some(q) = rest.find('"') {
                    if let Some(e) = rest[q + 1..].find('"') {
                        return rest[q + 1..q + 1 + e].to_string();
                    }
                }
            }
            String::new()
        };
        if main.contains("->") {
            let chain: Vec<String> = main.split("->").map(|s| s.trim().trim_matches('"').to_string()).collect();
            let label = label_of(attrs);
            for pair in chain.windows(2) {
                for id in pair {
                    if !order.contains(id) {
                        order.push(id.clone());
                        kinds.insert(id.clone(), "rect".into());
                        texts.insert(id.clone(), id.clone());
                    }
                }
                edges.push(json!({"from": pair[0], "to": pair[1], "label": label}));
            }
        } else {
            let id = main.trim().trim_matches('"').to_string();
            if id.is_empty() { continue; }
            let shape = if let Some(i) = attrs.find("shape") {
                let rest = &attrs[i + 5..];
                let word: String = rest.chars().skip_while(|c| !c.is_alphanumeric())
                    .take_while(|c| c.is_alphanumeric()).collect();
                shape_map(&word).to_string()
            } else { "rect".into() };
            let label = label_of(attrs);
            if !order.contains(&id) { order.push(id.clone()); }
            kinds.insert(id.clone(), shape);
            texts.insert(id.clone(), if label.is_empty() { id.clone() } else { label });
        }
    }
    if order.is_empty() {
        return Err("No DOT nodes found — expected a digraph.".into());
    }
    notes.push("imported Graphviz DOT (common subset)".into());
    let spec = json!({
        "title": "DOT Import",
        "shapes": order.iter().map(|id| json!({
            "name": id, "kind": kinds[id], "text": texts[id] })).collect::<Vec<_>>(),
        "connectors": edges,
    });
    let (doc, mut report) = layout_document(&spec)?;
    report.extend(notes);
    Ok((doc, report))
}

pub fn detect_format(text: &str) -> &'static str {
    if text.contains("@startuml") {
        "plantuml"
    } else if text.contains("digraph") || (text.contains("->") && text.contains('{')
               && !text.to_lowercase().contains("flowchart")) {
        "dot"
    } else {
        "mermaid"
    }
}

pub fn import_text(text: &str, fmt: &str) -> Result<(DiagramDocument, Vec<String>), String> {
    let f = if fmt == "auto" { detect_format(text) } else { fmt };
    match f {
        "plantuml" => import_plantuml(text),
        "dot" => import_dot(text),
        _ => import_mermaid(text),
    }
}

pub fn export_mermaid(doc: &DiagramDocument) -> String {
    let page = doc.page();
    let mut ids: HashMap<String, String> = HashMap::new();
    let mut used: Vec<String> = Vec::new();
    for (i, s) in page.shapes.iter().enumerate() {
        let mut base: String = s.name.chars()
            .map(|c| if c.is_alphanumeric() || c == '_' { c } else { '_' }).collect();
        if base.is_empty() { base = format!("n{}", i + 1); }
        let mut candidate = base.clone();
        let mut n = 2;
        while used.contains(&candidate) {
            candidate = format!("{base}_{n}");
            n += 1;
        }
        used.push(candidate.clone());
        ids.insert(s.id.clone(), candidate);
    }
    let bracket = |kind: &str, text: &str| -> String {
        match kind {
            "diamond" => format!("{{{text}}}"),
            "database" => format!("[({text})]"),
            "terminator" => format!("[({text})]"),
            "ellipse" => format!("(({text}))"),
            "document" => format!(">{text}]"),
            "parallelogram" => format!("[/{text}/]"),
            "rounded_rect" => format!("({text})"),
            _ => format!("[{text}]"),
        }
    };
    let mut out = String::from("flowchart TD\n");
    for s in &page.shapes {
        let label = if s.text.is_empty() { &s.name } else { &s.text };
        out.push_str(&format!("    {}{}\n", ids[&s.id], bracket(&s.kind, label)));
    }
    for c in &page.connectors {
        if let (Some(a), Some(b)) = (ids.get(&c.source_id), ids.get(&c.target_id)) {
            if c.label.is_empty() {
                out.push_str(&format!("    {a} --> {b}\n"));
            } else {
                out.push_str(&format!("    {a} -->|{}| {b}\n", c.label));
            }
        }
    }
    out
}
