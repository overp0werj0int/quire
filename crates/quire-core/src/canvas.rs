//! Canvas file format (`Canvases/<name>.canvas`): JSON with one object per line in a steady order,
//! preserving unknown keys and unknown node types across saves.
//!
//! Never writes the body text of a locked note into a canvas file.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Folder inside a vault where canvases live.
pub const CANVASES_DIR: &str = "Canvases";

/// Current canvas file format version.
pub const VERSION: u32 = 1;

/// Returns true when `path` ends with `.canvas` (case-insensitive).
pub fn is_canvas(path: &str) -> bool {
    path.len() >= 7 && path[path.len() - 7..].eq_ignore_ascii_case(".canvas")
}

/// Strips a trailing `.canvas` suffix (case-insensitive) if present.
pub fn strip_canvas(path: &str) -> &str {
    if is_canvas(path) { &path[..path.len() - 7] } else { path }
}

/// Display name of a canvas path: filename without its folder and without `.canvas`.
pub fn canvas_name(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    strip_canvas(name)
}

/// Parse error carrying the 1-based line and column that failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CanvasParseError {
    pub line: usize,
    pub column: usize,
    pub message: String,
}

impl fmt::Display for CanvasParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Line {}, column {}: {}", self.line, self.column, self.message)
    }
}

impl std::error::Error for CanvasParseError {}

/// Reference to a lifted or linked block inside a Markdown note, remembered by its heading and
/// content fingerprint with nothing written into the note itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockRef {
    pub under: String,
    pub kind: String,
    pub hash: String,
    pub nth: usize,
}

/// One node on a canvas. Plain fields are shared across node types; kind-specific data lives in
/// `props`; any unknown plain keys survive in `extra`.
#[derive(Clone, Debug, PartialEq)]
pub struct CanvasNode {
    pub id: String,
    pub kind: String,
    pub file: Option<String>,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub props: BTreeMap<String, Value>,
    pub extra: BTreeMap<String, Value>,
}

impl CanvasNode {
    /// Creates a new note (`type: "file"`) node with optional view and layout props.
    pub fn file(id: impl Into<String>, file: impl Into<String>, x: f64, y: f64, width: f64, height: f64, view: &str, layout: Option<&str>) -> Self {
        let mut props = BTreeMap::new();
        props.insert("view".into(), Value::String(view.into()));
        if let Some(l) = layout {
            props.insert("layout".into(), Value::String(l.into()));
        }
        Self {
            id: id.into(),
            kind: "file".into(),
            file: Some(file.into()),
            x,
            y,
            width,
            height,
            props,
            extra: BTreeMap::new(),
        }
    }

    /// Creates a new text card (`type: "text"`).
    pub fn text_card(id: impl Into<String>, text: impl Into<String>, x: f64, y: f64, width: f64, height: f64) -> Self {
        let mut props = BTreeMap::new();
        props.insert("text".into(), Value::String(text.into()));
        Self {
            id: id.into(),
            kind: "text".into(),
            file: None,
            x,
            y,
            width,
            height,
            props,
            extra: BTreeMap::new(),
        }
    }

    /// Returns a string property from `props`.
    pub fn prop_str(&self, key: &str) -> Option<&str> {
        self.props.get(key).and_then(Value::as_str)
    }

    /// Returns a boolean property from `props`.
    pub fn prop_bool(&self, key: &str) -> Option<bool> {
        self.props.get(key).and_then(Value::as_bool)
    }

    /// Returns a numeric property from `props` as `f64`.
    pub fn prop_f64(&self, key: &str) -> Option<f64> {
        self.props.get(key).and_then(Value::as_f64)
    }

    /// Returns the lifted block references in `props["blocks"]`, if any.
    pub fn blocks(&self) -> Option<Vec<BlockRef>> {
        let val = self.props.get("blocks")?;
        serde_json::from_value(val.clone()).ok()
    }

    /// Returns the group member ids in `props["members"]`, if any.
    pub fn members(&self) -> Vec<String> {
        self.props
            .get("members")
            .and_then(Value::as_array)
            .map(|arr| arr.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
            .unwrap_or_default()
    }
}

/// One directed line connecting two nodes (or blocks inside them).
#[derive(Clone, Debug, PartialEq)]
pub struct CanvasEdge {
    pub id: String,
    pub from: String,
    pub to: String,
    pub label: String,
    pub props: BTreeMap<String, Value>,
    pub extra: BTreeMap<String, Value>,
}

impl CanvasEdge {
    pub fn new(id: impl Into<String>, from: impl Into<String>, to: impl Into<String>, label: impl Into<String>, is_path: bool) -> Self {
        let mut props = BTreeMap::new();
        if is_path {
            props.insert("path".into(), Value::Bool(true));
        }
        Self {
            id: id.into(),
            from: from.into(),
            to: to.into(),
            label: label.into(),
            props,
            extra: BTreeMap::new(),
        }
    }

    pub fn is_path(&self) -> bool {
        self.props.get("path").and_then(Value::as_bool).unwrap_or(false)
    }

    pub fn from_block(&self) -> Option<BlockRef> {
        self.props.get("fromBlock").and_then(|v| serde_json::from_value(v.clone()).ok())
    }

    pub fn to_block(&self) -> Option<BlockRef> {
        self.props.get("toBlock").and_then(|v| serde_json::from_value(v.clone()).ok())
    }
}

/// Parsed representation of a `.canvas` file.
#[derive(Clone, Debug, PartialEq)]
pub struct CanvasDoc {
    pub version: u32,
    pub nodes: Vec<CanvasNode>,
    pub edges: Vec<CanvasEdge>,
    pub extra: BTreeMap<String, Value>,
}

impl Default for CanvasDoc {
    fn default() -> Self {
        Self::empty()
    }
}

impl CanvasDoc {
    pub fn empty() -> Self {
        Self {
            version: VERSION,
            nodes: Vec::new(),
            edges: Vec::new(),
            extra: BTreeMap::new(),
        }
    }

    /// Generates a short unique node id with prefix `p` (e.g. `"n"`, `"t"`, `"g"`, `"l"`).
    pub fn next_id(&self, prefix: &str) -> String {
        let mut n = 1usize;
        loop {
            let cand = format!("{prefix}{n}");
            let used = self.nodes.iter().any(|x| x.id == cand) || self.edges.iter().any(|e| e.id == cand);
            if !used {
                return cand;
            }
            n += 1;
        }
    }

    /// Updates file references across nodes when a note, attachment, canvas, or folder is renamed
    /// or moved. Returns true if anything changed.
    pub fn rewrite_file_refs(&mut self, old_path: &str, new_path: &str) -> bool {
        if old_path == new_path {
            return false;
        }
        let mut changed = false;
        for node in &mut self.nodes {
            if node.file.as_deref() == Some(old_path) {
                node.file = Some(new_path.to_string());
                changed = true;
            }
            if node.kind == "canvas"
                && node.prop_str("canvas") == Some(old_path)
            {
                node.props.insert("canvas".into(), Value::String(new_path.to_string()));
                changed = true;
            }
            if node.kind == "scene"
                && node.prop_str("image") == Some(old_path)
            {
                node.props.insert("image".into(), Value::String(new_path.to_string()));
                changed = true;
            }
        }
        changed
    }

    /// Updates folder references (such as `pile` nodes watching a folder) when a folder is renamed.
    pub fn rewrite_folder_refs(&mut self, old_folder: &str, new_folder: &str) -> bool {
        if old_folder == new_folder || old_folder.is_empty() {
            return false;
        }
        let pre = format!("{old_folder}/");
        let mut changed = false;
        for node in &mut self.nodes {
            if let Some(f) = node.file.clone()
                && let Some(rest) = f.strip_prefix(&pre)
            {
                node.file = Some(format!("{new_folder}/{rest}"));
                changed = true;
            }
            if node.kind == "pile"
                && let Some(folder) = node.prop_str("folder").map(str::to_string)
            {
                if folder == old_folder {
                    node.props.insert("folder".into(), Value::String(new_folder.to_string()));
                    changed = true;
                } else if let Some(rest) = folder.strip_prefix(&pre) {
                    node.props.insert("folder".into(), Value::String(format!("{new_folder}/{rest}")));
                    changed = true;
                }
            }
        }
        changed
    }

    /// Ensures no locked note's body text or lifted block snippets are stored inside the canvas
    /// file. Locked notes keep only their file path and view/layout geometry.
    pub fn strip_locked_note_text(&mut self, is_locked: impl Fn(&str) -> bool) -> bool {
        let mut changed = false;
        for node in &mut self.nodes {
            if node.kind == "file"
                && let Some(file) = node.file.as_deref()
                && is_locked(file)
            {
                for forbidden in ["text", "blocks", "snippet", "preview", "body", "excerpt"] {
                    if node.props.remove(forbidden).is_some() {
                        changed = true;
                    }
                    if node.extra.remove(forbidden).is_some() {
                        changed = true;
                    }
                }
            }
        }
        // Also strip block references on edges touching a locked note.
        let locked_ids: std::collections::HashSet<&str> = self
            .nodes
            .iter()
            .filter(|n| n.kind == "file" && n.file.as_deref().is_some_and(&is_locked))
            .map(|n| n.id.as_str())
            .collect();
        if !locked_ids.is_empty() {
            for edge in &mut self.edges {
                if locked_ids.contains(edge.from.as_str()) && edge.props.remove("fromBlock").is_some() {
                    changed = true;
                }
                if locked_ids.contains(edge.to.as_str()) && edge.props.remove("toBlock").is_some() {
                    changed = true;
                }
            }
        }
        changed
    }
}

#[derive(Deserialize)]
struct RawDoc {
    #[serde(default = "default_version")]
    version: u32,
    #[serde(default)]
    nodes: Vec<RawNode>,
    #[serde(default)]
    edges: Vec<RawEdge>,
    #[serde(flatten)]
    extra: BTreeMap<String, Value>,
}

fn default_version() -> u32 {
    VERSION
}

#[derive(Deserialize)]
struct RawNode {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    file: Option<String>,
    #[serde(default)]
    x: f64,
    #[serde(default)]
    y: f64,
    #[serde(default)]
    width: f64,
    #[serde(default)]
    height: f64,
    #[serde(default)]
    props: BTreeMap<String, Value>,
    #[serde(flatten)]
    extra: BTreeMap<String, Value>,
}

#[derive(Deserialize)]
struct RawEdge {
    id: String,
    from: String,
    to: String,
    #[serde(default)]
    label: String,
    #[serde(default)]
    props: BTreeMap<String, Value>,
    #[serde(flatten)]
    extra: BTreeMap<String, Value>,
}

/// Parses a `.canvas` JSON document. Returns a `CanvasParseError` with the 1-based failing line
/// and column whenever the input is not valid canvas JSON.
pub fn parse(raw: &str) -> Result<CanvasDoc, CanvasParseError> {
    let raw_doc: RawDoc = serde_json::from_str(raw).map_err(|e| CanvasParseError {
        line: e.line().max(1),
        column: e.column().max(1),
        message: e.to_string(),
    })?;
    Ok(CanvasDoc {
        version: raw_doc.version,
        nodes: raw_doc
            .nodes
            .into_iter()
            .map(|n| CanvasNode {
                id: n.id,
                kind: n.kind,
                file: n.file,
                x: sanitize_num(n.x),
                y: sanitize_num(n.y),
                width: sanitize_num(n.width),
                height: sanitize_num(n.height),
                props: n.props,
                extra: n.extra,
            })
            .collect(),
        edges: raw_doc
            .edges
            .into_iter()
            .map(|e| CanvasEdge {
                id: e.id,
                from: e.from,
                to: e.to,
                label: e.label,
                props: e.props,
                extra: e.extra,
            })
            .collect(),
        extra: raw_doc.extra,
    })
}

fn sanitize_num(v: f64) -> f64 {
    if v.is_finite() { v } else { 0.0 }
}

fn format_num(out: &mut String, v: f64) {
    let v = sanitize_num(v);
    let rounded = (v * 100.0).round() / 100.0;
    let rounded = if rounded == 0.0 { 0.0 } else { rounded };
    if rounded.fract() == 0.0 && rounded.abs() < (i64::MAX as f64) {
        use std::fmt::Write;
        let _ = write!(out, "{}", rounded as i64);
    } else {
        let s = serde_json::to_string(&rounded).unwrap_or_else(|_| "0".into());
        out.push_str(&s);
    }
}

fn write_json_str(out: &mut String, s: &str) {
    out.push_str(&serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into()));
}

fn write_value_compact(out: &mut String, v: &Value) {
    // serde_json::Map uses BTreeMap by default, so serializing a Value produces steady sorted keys.
    out.push_str(&serde_json::to_string(v).unwrap_or_else(|_| "null".into()));
}

fn write_props(out: &mut String, props: &BTreeMap<String, Value>) {
    let mut map = Map::new();
    for (k, v) in props {
        map.insert(k.clone(), v.clone());
    }
    write_value_compact(out, &Value::Object(map));
}

fn write_node_line(out: &mut String, n: &CanvasNode) {
    out.push('{');
    out.push_str("\"id\":");
    write_json_str(out, &n.id);
    out.push_str(",\"type\":");
    write_json_str(out, &n.kind);
    if let Some(file) = &n.file {
        out.push_str(",\"file\":");
        write_json_str(out, file);
    }
    out.push_str(",\"x\":");
    format_num(out, n.x);
    out.push_str(",\"y\":");
    format_num(out, n.y);
    out.push_str(",\"width\":");
    format_num(out, n.width);
    out.push_str(",\"height\":");
    format_num(out, n.height);
    if !n.props.is_empty() {
        out.push_str(",\"props\":");
        write_props(out, &n.props);
    }
    for (k, v) in &n.extra {
        out.push(',');
        write_json_str(out, k);
        out.push(':');
        write_value_compact(out, v);
    }
    out.push('}');
}

fn write_edge_line(out: &mut String, e: &CanvasEdge) {
    out.push('{');
    out.push_str("\"id\":");
    write_json_str(out, &e.id);
    out.push_str(",\"from\":");
    write_json_str(out, &e.from);
    out.push_str(",\"to\":");
    write_json_str(out, &e.to);
    out.push_str(",\"label\":");
    write_json_str(out, &e.label);
    if !e.props.is_empty() {
        out.push_str(",\"props\":");
        write_props(out, &e.props);
    }
    for (k, v) in &e.extra {
        out.push(',');
        write_json_str(out, k);
        out.push(':');
        write_value_compact(out, v);
    }
    out.push('}');
}

/// Serializes `doc` into steady one-object-per-line JSON so moving one card is a one-line diff.
pub fn serialize(doc: &CanvasDoc) -> String {
    let mut out = String::with_capacity(128 + doc.nodes.len() * 120 + doc.edges.len() * 80);
    out.push_str("{\n");
    out.push_str(&format!(" \"version\": {},\n", doc.version));
    if doc.nodes.is_empty() {
        out.push_str(" \"nodes\": [],\n");
    } else {
        out.push_str(" \"nodes\": [\n");
        for (i, n) in doc.nodes.iter().enumerate() {
            out.push_str("  ");
            write_node_line(&mut out, n);
            if i + 1 < doc.nodes.len() {
                out.push(',');
            }
            out.push('\n');
        }
        out.push_str(" ],\n");
    }
    let has_extra = !doc.extra.is_empty();
    if doc.edges.is_empty() {
        out.push_str(if has_extra { " \"edges\": [],\n" } else { " \"edges\": []\n" });
    } else {
        out.push_str(" \"edges\": [\n");
        for (i, e) in doc.edges.iter().enumerate() {
            out.push_str("  ");
            write_edge_line(&mut out, e);
            if i + 1 < doc.edges.len() {
                out.push(',');
            }
            out.push('\n');
        }
        out.push_str(if has_extra { " ],\n" } else { " ]\n" });
    }
    for (idx, (k, v)) in doc.extra.iter().enumerate() {
        out.push(' ');
        write_json_str(&mut out, k);
        out.push_str(": ");
        write_value_compact(&mut out, v);
        if idx + 1 < doc.extra.len() {
            out.push(',');
        }
        out.push('\n');
    }
    out.push_str("}\n");
    out
}

