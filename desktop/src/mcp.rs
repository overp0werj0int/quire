//! A Model Context Protocol server for one notes folder.
//!
//! `quire mcp --folder <path>` serves it over stdio, one JSON-RPC message per line. While the
//! app runs with the HTTP transport on, the same handler answers `POST /mcp` on 127.0.0.1.
//! Settings (tools, access, hidden folders) are read again for every call, so changes made in
//! the app apply at once.

use std::io::{BufRead, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

use crate::md;
use crate::store::{self, MCP_TOOLS, Mcp};

const PROTOCOL: &str = "2025-06-18";

pub struct Ctx {
    pub root: PathBuf,
    pub mcp: Mcp,
    pub update_links: bool,
}

fn tool_schema(id: &str) -> Value {
    let path = json!({ "type": "string", "description": "Note path relative to the folder, such as Drafts/Ideas.md" });
    let expect_rev = json!({
        "type": "string",
        "description": "Optional 12-hex content revision hash from read_note; rejects the call with stale_rev if the note changed on disk"
    });
    match id {
        "list_notes" => json!({ "type": "object", "properties": { "folder": { "type": "string", "description": "Only list notes in this folder" } } }),
        "read_note" | "get_backlinks" => json!({ "type": "object", "properties": { "path": path }, "required": ["path"] }),
        "delete_note" => json!({ "type": "object", "properties": { "path": path, "expect_rev": expect_rev }, "required": ["path"] }),
        "search_notes" => json!({ "type": "object", "properties": { "query": { "type": "string", "description": "Text to find, or #tag" } }, "required": ["query"] }),
        "create_note" => json!({ "type": "object", "properties": { "path": path, "content": { "type": "string" } }, "required": ["path"] }),
        "update_note" => json!({ "type": "object", "properties": { "path": path, "content": { "type": "string" }, "mode": { "type": "string", "enum": ["replace", "append"] }, "expect_rev": expect_rev }, "required": ["path", "content"] }),
        "rename_note" => json!({ "type": "object", "properties": { "path": path, "new_name": { "type": "string", "description": "The new file name, without a folder" }, "expect_rev": expect_rev }, "required": ["path", "new_name"] }),
        _ => json!({ "type": "object" }),
    }
}

fn visible(mcp: &Mcp, rel: &str) -> bool {
    let d = md::dir(rel);
    !mcp.hidden.iter().any(|h| if h.is_empty() { d.is_empty() } else { d == h || d.starts_with(&format!("{h}/")) })
}

/// A safe note path inside the folder: relative, no `..`, no dotfiles, no `node_modules`, ending in `.md`.
fn clean_path(p: &str) -> Result<String, String> {
    let p = p.trim().trim_start_matches("./").replace('\\', "/");
    if p.is_empty() || p.starts_with('/') || p.split('/').any(|c| c == ".." || c.is_empty() || c.starts_with('.') || c == "node_modules") {
        return Err(format!("Not a note path inside the folder: {p}"));
    }
    Ok(if p.to_lowercase().ends_with(".md") { p } else { format!("{p}.md") })
}

/// True if any path component from `root` through `rel` is a symlink (matches `vault::load`,
/// which skips symlinks via `DirEntry::file_type().is_file()`).
fn has_symlink_component(root: &Path, rel: &str) -> bool {
    let mut cur = root.to_path_buf();
    for part in rel.split('/') {
        cur.push(part);
        if std::fs::symlink_metadata(&cur).is_ok_and(|m| m.file_type().is_symlink()) {
            return true;
        }
    }
    false
}

fn text(t: impl Into<String>) -> Value {
    json!({ "content": [{ "type": "text", "text": t.into() }] })
}

fn text_structured(t: impl Into<String>, structured: Value) -> Value {
    json!({ "content": [{ "type": "text", "text": t.into() }], "structuredContent": structured })
}

fn fail(t: impl Into<String>) -> Value {
    json!({ "content": [{ "type": "text", "text": t.into() }], "isError": true })
}

fn stale_rev_error(path: &str, expected_rev: &str, current_rev: &str) -> Value {
    let payload = json!({
        "error": "stale_rev",
        "path": path,
        "expected_rev": expected_rev,
        "current_rev": current_rev,
        "message": format!("Note {path} changed on disk (expected rev {expected_rev}, current rev {current_rev}). Re-read the note and retry."),
    });
    json!({
        "content": [{ "type": "text", "text": payload.to_string() }],
        "structuredContent": payload,
        "isError": true,
    })
}

fn check_expect_rev(a: &Value, path: &str, content: &str) -> Result<String, Value> {
    let current_rev = crate::vault::content_rev(content);
    if let Some(v) = a.get("expect_rev")
        && !v.is_null()
    {
        let Some(expected) = v.as_str() else {
            return Err(fail("expect_rev must be a string"));
        };
        if expected != current_rev {
            return Err(stale_rev_error(path, expected, &current_rev));
        }
    }
    Ok(current_rev)
}

fn arg<'a>(a: &'a Value, k: &str) -> &'a str {
    a.get(k).and_then(Value::as_str).unwrap_or("")
}

fn read_single_note(ctx: &Ctx, raw_path: &str) -> Result<(String, String), Value> {
    let p = clean_path(raw_path).map_err(fail)?;
    if !visible(&ctx.mcp, &p) || has_symlink_component(&ctx.root, &p) {
        return Err(fail(format!("No note at {p}")));
    }
    let full = ctx.root.join(&p);
    let Ok(meta) = std::fs::symlink_metadata(&full) else {
        return Err(fail(format!("No note at {p}")));
    };
    if !meta.file_type().is_file() {
        return Err(fail(format!("No note at {p}")));
    }
    let text = std::fs::read_to_string(&full).map_err(|e| fail(format!("Cannot read {p}: {e}")))?;
    Ok((p, text.replace("\r\n", "\n")))
}

fn call(ctx: &Ctx, name: &str, a: &Value) -> Value {
    if !MCP_TOOLS.iter().any(|t| t.0 == name) || !ctx.mcp.allows(name) {
        return fail(format!("The tool {name} is turned off in Quire's settings."));
    }
    // Single-note tools read or write only the target path without scanning the entire vault.
    match name {
        "read_note" => {
            return match read_single_note(ctx, arg(a, "path")) {
                Ok((p, content)) => {
                    if crate::lock::is_locked(&content) {
                        return fail("Note is password-locked and cannot be read or modified via MCP");
                    }
                    let rev = crate::vault::content_rev(&content);
                    text_structured(content.clone(), json!({ "path": p, "content": content, "rev": rev }))
                }
                Err(e) => e,
            };
        }
        "create_note" => {
            let p = match clean_path(arg(a, "path")) {
                Ok(p) => p,
                Err(e) => return fail(e),
            };
            if !visible(&ctx.mcp, &p) {
                return fail(format!("Cannot create a note in a hidden folder: {p}"));
            }
            if has_symlink_component(&ctx.root, &p) {
                return fail(format!("Not a note path inside the folder: {p}"));
            }
            if std::fs::symlink_metadata(ctx.root.join(&p)).is_ok() {
                return fail(format!("A note already exists at {p}"));
            }
            let content = arg(a, "content").replace("\r\n", "\n");
            let rev = crate::vault::content_rev(&content);
            return crate::vault::write_note(&ctx.root, &p, &content).map_or_else(
                |e| fail(e.to_string()),
                |_| text_structured(format!("Created {p} (rev {rev})"), json!({ "path": p, "rev": rev })),
            );
        }
        "update_note" => {
            return match read_single_note(ctx, arg(a, "path")) {
                Ok((p, old)) => {
                    if crate::lock::is_locked(&old) {
                        return fail("Note is password-locked and cannot be read or modified via MCP");
                    }
                    if let Err(err) = check_expect_rev(a, &p, &old) {
                        return err;
                    }
                    let content = arg(a, "content").replace("\r\n", "\n");
                    let new = if arg(a, "mode") == "append" {
                        if old.is_empty() || old.ends_with('\n') { format!("{old}{content}") } else { format!("{old}\n{content}") }
                    } else {
                        content
                    };
                    let rev = crate::vault::content_rev(&new);
                    crate::vault::write_note(&ctx.root, &p, &new).map_or_else(
                        |e| fail(e.to_string()),
                        |_| text_structured(format!("Updated {p} (rev {rev})"), json!({ "path": p, "rev": rev })),
                    )
                }
                Err(e) => e,
            };
        }
        "delete_note" => {
            return match read_single_note(ctx, arg(a, "path")) {
                Ok((p, content)) => {
                    if crate::lock::is_locked(&content) {
                        return fail("Note is password-locked and cannot be deleted via MCP");
                    }
                    let rev = match check_expect_rev(a, &p, &content) {
                        Ok(r) => r,
                        Err(err) => return err,
                    };
                    crate::vault::trash_file(&ctx.root, &p).map_or_else(
                        |e| fail(e.to_string()),
                        |_| text_structured(format!("Moved {p} to the folder's .trash"), json!({ "path": p, "deleted": true, "rev": rev })),
                    )
                }
                Err(e) => e,
            };
        }
        _ => {}
    }
    let vault = match crate::vault::load(&ctx.root) {
        Ok(v) => v,
        Err(e) => return fail(format!("Cannot read the folder: {e}")),
    };
    let files: std::collections::BTreeMap<String, String> = vault.files().iter().filter(|(p, _)| visible(&ctx.mcp, p)).map(|(p, t)| (p.clone(), t.clone())).collect();
    let get = |p: &str| -> Result<String, Value> {
        let p = clean_path(p).map_err(fail)?;
        if files.contains_key(&p) { Ok(p) } else { Err(fail(format!("No note at {p}"))) }
    };
    match name {
        "list_notes" => {
            let f = arg(a, "folder").trim_matches('/');
            let list: Vec<&String> = files.keys().filter(|p| f.is_empty() || md::dir(p) == f || md::dir(p).starts_with(&format!("{f}/"))).collect();
            text(serde_json::to_string_pretty(&json!({ "notes": list, "folders": vault.folders.iter().filter(|d| visible(&ctx.mcp, &format!("{d}/x.md"))).collect::<Vec<_>>() })).unwrap_or_default())
        }
        "search_notes" => {
            let q = arg(a, "query").trim();
            if q.is_empty() {
                return fail("The query is empty.");
            }
            let mut out = String::new();
            for r in md::search(&files, q).iter().take(50) {
                out.push_str(&format!("{}\n", r.path));
                let lines: Vec<&str> = files[&r.path].split('\n').collect();
                for h in r.hits.iter().take(5) {
                    out.push_str(&format!("  {}: {}\n", h.line + 1, lines.get(h.line).unwrap_or(&"").trim()));
                }
            }
            text(if out.is_empty() { "No matches.".into() } else { out })
        }
        "get_backlinks" => match get(arg(a, "path")) {
            Ok(p) => {
                let b: Vec<String> = md::backlinks(&files, &p).into_iter().map(|(p, n)| format!("{p} ({n})")).collect();
                text(if b.is_empty() { "No notes link here.".into() } else { b.join("\n") })
            }
            Err(e) => e,
        },
        "rename_note" => match get(arg(a, "path")) {
            Ok(p) => {
                if has_symlink_component(&ctx.root, &p) {
                    return fail(format!("No note at {p}"));
                }
                if crate::lock::is_locked(&files[&p]) {
                    return fail("Note is password-locked and cannot be renamed via MCP");
                }
                if let Err(err) = check_expect_rev(a, &p, &files[&p]) {
                    return err;
                }
                let name = md::clean_name(md::strip_md(arg(a, "new_name")));
                if name.is_empty() {
                    return fail("The new name is empty.");
                }
                let np = md::join(md::dir(&p), &format!("{name}.md"));
                if !visible(&ctx.mcp, &np) || has_symlink_component(&ctx.root, &np) {
                    return fail(format!("Cannot rename a note into a hidden folder: {np}"));
                }
                if std::fs::symlink_metadata(ctx.root.join(&np)).is_ok() {
                    return fail(format!("A note already exists at {np}"));
                }
                if let Err(e) = std::fs::rename(ctx.root.join(&p), ctx.root.join(&np)) {
                    return fail(e.to_string());
                }
                let mut changed = 0;
                let mut final_text = files[&p].clone();
                if ctx.update_links {
                    for (q, t) in &files {
                        if crate::lock::is_locked(t) {
                            continue;
                        }
                        let nt = md::rewrite_links(t, md::base(&p), &name);
                        if nt != *t {
                            let target = if *q == p { np.clone() } else { q.clone() };
                            if crate::vault::write_note(&ctx.root, &target, &nt).is_ok() {
                                changed += 1;
                                if *q == p {
                                    final_text = nt;
                                }
                            }
                        }
                    }
                }
                let rev = crate::vault::content_rev(&final_text);
                text_structured(
                    format!("Renamed {p} to {np}. Updated links in {changed} notes. (rev {rev})"),
                    json!({ "path": np, "old_path": p, "updated_links": changed, "rev": rev }),
                )
            }
            Err(e) => e,
        },
        _ => fail("Unknown tool"),
    }
}

/// Answers one JSON-RPC message. Notifications get no answer.
pub fn handle(ctx: &Ctx, msg: &Value) -> Option<Value> {
    let id = msg.get("id").cloned();
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let id = id?;
    let result = match method {
        "initialize" => {
            let v = msg.pointer("/params/protocolVersion").and_then(Value::as_str).unwrap_or(PROTOCOL);
            json!({ "protocolVersion": v, "capabilities": { "tools": { "listChanged": false } }, "serverInfo": { "name": "quire", "version": env!("CARGO_PKG_VERSION") },
                "instructions": "Notes are Markdown files. Link notes with [[Note name]] and tag them with #tag. Pass the 12-hex rev returned by read_note as expect_rev when calling update_note, rename_note, or delete_note." })
        }
        "ping" => json!({}),
        "tools/list" => {
            let tools: Vec<Value> = MCP_TOOLS
                .iter()
                .filter(|t| ctx.mcp.allows(t.0))
                .map(|(id, desc, write)| json!({ "name": id, "description": desc, "inputSchema": tool_schema(id), "annotations": { "readOnlyHint": !write } }))
                .collect();
            json!({ "tools": tools })
        }
        "tools/call" => {
            let name = msg.pointer("/params/name").and_then(Value::as_str).unwrap_or("");
            let empty = json!({});
            let a = msg.pointer("/params/arguments").unwrap_or(&empty);
            call(ctx, name, a)
        }
        _ => return Some(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("Unknown method {method}") } })),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

fn ctx_for(root: &Path) -> Ctx {
    let p = store::load();
    Ctx { root: root.to_path_buf(), mcp: p.settings.mcp, update_links: p.settings.update_links }
}

/// `quire mcp --folder <path>`: serves the folder over stdio until stdin closes.
pub fn serve_stdio(root: PathBuf) -> std::io::Result<()> {
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let ctx = ctx_for(&root);
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(Value::Array(batch)) => {
                let r: Vec<Value> = batch.iter().filter_map(|m| handle(&ctx, m)).collect();
                (!r.is_empty()).then_some(Value::Array(r))
            }
            Ok(msg) => handle(&ctx, &msg),
            Err(e) => Some(json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": e.to_string() } })),
        };
        if let Some(r) = reply {
            writeln!(out, "{r}")?;
            out.flush()?;
        }
    }
    Ok(())
}

/// What the HTTP server needs, shared with the app so changes apply at once.
#[derive(Clone, Debug, PartialEq)]
pub struct HttpCfg {
    pub root: PathBuf,
    pub mcp: Mcp,
    pub update_links: bool,
}

/// Recent HTTP MCP tool-call activity shared with the UI thread.
#[derive(Default)]
pub struct Activity {
    pub calls: AtomicU64,
    pub last: Mutex<Option<(String, i64)>>,
    pub waker: Mutex<Option<rune::Waker>>,
}

impl Activity {
    fn record(&self, msg: &Value) {
        let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
        let label = if method == "tools/call" {
            msg.pointer("/params/name").and_then(Value::as_str).unwrap_or("tool").to_string()
        } else if method == "initialize" || method == "tools/list" {
            method.to_string()
        } else {
            return;
        };
        let now_ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
        if let Ok(mut g) = self.last.lock() {
            *g = Some((label, now_ms));
        }
        self.calls.fetch_add(1, Ordering::SeqCst);
        if let Ok(g) = self.waker.lock()
            && let Some(w) = g.as_ref()
        {
            w();
        }
    }
}

pub struct HttpServer {
    pub port: u16,
    pub cfg: Arc<Mutex<HttpCfg>>,
    pub activity: Arc<Activity>,
    stop: Arc<AtomicBool>,
}

impl Drop for HttpServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Unblock the listener's blocking `accept()` immediately.
        let _ = TcpStream::connect(("127.0.0.1", self.port));
    }
}

/// Serves `POST /mcp` on 127.0.0.1:`port` with the Streamable HTTP transport's JSON replies.
pub fn serve_http(port: u16, cfg: HttpCfg, waker: Option<rune::Waker>) -> std::io::Result<HttpServer> {
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    let port = listener.local_addr()?.port();
    let cfg = Arc::new(Mutex::new(cfg));
    let activity = Arc::new(Activity::default());
    if let Ok(mut g) = activity.waker.lock() {
        *g = waker;
    }
    let stop = Arc::new(AtomicBool::new(false));
    let (c2, a2, s2) = (cfg.clone(), activity.clone(), stop.clone());
    std::thread::Builder::new().name("quire-mcp-http".into()).spawn(move || {
        while !s2.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((stream, _)) => {
                    if s2.load(Ordering::SeqCst) {
                        break;
                    }
                    let c = c2.lock().map(|g| g.clone()).ok();
                    let a = a2.clone();
                    if let Some(c) = c {
                        std::thread::spawn(move || {
                            let _ = http_conn(stream, &c, &a);
                        });
                    }
                }
                Err(_) if s2.load(Ordering::SeqCst) => break,
                Err(_) => std::thread::sleep(Duration::from_millis(50)),
            }
        }
    })?;
    Ok(HttpServer { port, cfg, activity, stop })
}

fn http_conn(mut stream: TcpStream, cfg: &HttpCfg, activity: &Activity) -> std::io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    let mut buf = Vec::new();
    let mut tmp = [0u8; 8192];
    let header_end = loop {
        let n = stream.read(&mut tmp)?;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        if buf.len() > 64 * 1024 {
            return respond(&mut stream, 431, "", "");
        }
    };
    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = head.lines();
    let first = lines.next().unwrap_or("");
    let mut parts = first.split_whitespace();
    let (method, path) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let mut len = 0usize;
    let mut auth = String::new();
    let mut origin = String::new();
    for l in lines {
        let Some((k, v)) = l.split_once(':') else { continue };
        match k.trim().to_ascii_lowercase().as_str() {
            "content-length" => len = v.trim().parse().unwrap_or(0),
            "authorization" => auth = v.trim().to_string(),
            "origin" => origin = v.trim().to_string(),
            _ => {}
        }
    }
    if path.split('?').next() != Some("/mcp") {
        return respond(&mut stream, 404, "", "");
    }
    // Browsers may only reach the server from a local page.
    if !origin.is_empty() && !(origin.starts_with("http://127.0.0.1") || origin.starts_with("http://localhost")) {
        return respond(&mut stream, 403, "", "");
    }
    let token = auth.strip_prefix("Bearer ").unwrap_or("");
    if cfg.mcp.token.is_empty() || !constant_eq(token.as_bytes(), cfg.mcp.token.as_bytes()) {
        return respond(&mut stream, 401, "application/json", r#"{"error":"missing or wrong token"}"#);
    }
    if method != "POST" {
        return respond(&mut stream, 405, "", "");
    }
    if len > 8 * 1024 * 1024 {
        return respond(&mut stream, 413, "", "");
    }
    let mut body = buf[header_end..].to_vec();
    while body.len() < len {
        let n = stream.read(&mut tmp)?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&tmp[..n]);
    }
    let ctx = Ctx { root: cfg.root.clone(), mcp: cfg.mcp.clone(), update_links: cfg.update_links };
    let reply = match serde_json::from_slice::<Value>(&body) {
        Ok(Value::Array(batch)) => {
            for m in &batch {
                activity.record(m);
            }
            let r: Vec<Value> = batch.iter().filter_map(|m| handle(&ctx, m)).collect();
            (!r.is_empty()).then_some(Value::Array(r))
        }
        Ok(m) => {
            activity.record(&m);
            handle(&ctx, &m)
        }
        Err(e) => Some(json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": e.to_string() } })),
    };
    match reply {
        Some(r) => respond(&mut stream, 200, "application/json", &r.to_string()),
        None => respond(&mut stream, 202, "", ""),
    }
}

fn constant_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn respond(s: &mut TcpStream, code: u16, ctype: &str, body: &str) -> std::io::Result<()> {
    let reason = match code {
        200 => "OK",
        202 => "Accepted",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        _ => "Error",
    };
    let mut h = format!("HTTP/1.1 {code} {reason}\r\nContent-Length: {}\r\nConnection: close\r\n", body.len());
    if !ctype.is_empty() {
        h.push_str(&format!("Content-Type: {ctype}\r\n"));
    }
    h.push_str("\r\n");
    s.write_all(h.as_bytes())?;
    s.write_all(body.as_bytes())?;
    s.flush()?;
    let _ = s.shutdown(std::net::Shutdown::Write);
    // Drain unread request bytes until the peer closes (bounded) so rejecting early before reading
    // the body never triggers a Linux TCP RST (`ECONNRESET`) on the client.
    let _ = s.set_read_timeout(Some(Duration::from_millis(50)));
    let mut drain = [0u8; 1024];
    let mut drained = 0usize;
    while drained < 64 * 1024 {
        match s.read(&mut drain) {
            Ok(0) | Err(_) => break,
            Ok(n) => drained += n,
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(root: &Path) -> Ctx {
        let mut m = Mcp::default();
        m.access = "write".into();
        m.confirm = false;
        m.tools.insert("rename_note".into(), true);
        Ctx { root: root.to_path_buf(), mcp: m, update_links: true }
    }

    #[test]
    fn lists_reads_and_renames_with_link_updates() {
        let dir = std::env::temp_dir().join(format!("quire-mcp-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Docs")).unwrap();
        std::fs::write(dir.join("A.md"), "# A\n\nSee [[B]].").unwrap();
        std::fs::write(dir.join("Docs/B.md"), "# B").unwrap();
        let c = ctx(&dir);
        let init = handle(&c, &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}})).unwrap();
        assert_eq!(init["result"]["serverInfo"]["name"], "quire");
        let list = handle(&c, &json!({"jsonrpc":"2.0","id":2,"method":"tools/list"})).unwrap();
        assert!(list["result"]["tools"].as_array().unwrap().iter().any(|t| t["name"] == "read_note"));
        let r = handle(&c, &json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"read_note","arguments":{"path":"Docs/B"}}})).unwrap();
        assert_eq!(r["result"]["content"][0]["text"], "# B");
        let r = handle(&c, &json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"rename_note","arguments":{"path":"Docs/B.md","new_name":"C"}}})).unwrap();
        assert!(r["result"].get("isError").is_none(), "{r}");
        assert_eq!(std::fs::read_to_string(dir.join("A.md")).unwrap(), "# A\n\nSee [[C]].");
        let bad = handle(&c, &json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"read_note","arguments":{"path":"../etc/passwd"}}})).unwrap();
        assert_eq!(bad["result"]["isError"], true);
        assert!(handle(&c, &json!({"jsonrpc":"2.0","method":"notifications/initialized"})).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn http_needs_the_token_and_answers_json_rpc() {
        let dir = std::env::temp_dir().join(format!("quire-mcp-http-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("A.md"), "# A").unwrap();
        let mcp = Mcp::default();
        let token = mcp.token.clone();
        let srv = serve_http(0, HttpCfg { root: dir.clone(), mcp, update_links: true }, None).unwrap();
        let post = |auth: &str| {
            let body = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
            let mut s = TcpStream::connect(("127.0.0.1", srv.port)).unwrap();
            write!(s, "POST /mcp HTTP/1.1\r\nHost: x\r\nAuthorization: {auth}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
            let mut out = String::new();
            s.read_to_string(&mut out).unwrap();
            out
        };
        assert!(post("Bearer nope").starts_with("HTTP/1.1 401"));
        let ok = post(&format!("Bearer {token}"));
        assert!(ok.starts_with("HTTP/1.1 200"), "{ok}");
        assert!(ok.contains("read_note"));
        assert!(srv.activity.calls.load(Ordering::SeqCst) >= 1, "HTTP activity counter increments on valid calls");
        drop(srv);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn refuses_locked_notes_and_preserves_trash_metadata() {
        let dir = std::env::temp_dir().join(format!("quire-mcp-lock-trash-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Drafts")).unwrap();
        let key = crate::lock::new_key("secret-passphrase");
        let sealed = crate::lock::seal(&key, "# Private\nTop secret body.\n");
        std::fs::write(dir.join("Locked.md"), &sealed).unwrap();
        std::fs::write(dir.join("Drafts/2026 - Plan.md"), "# Plan\n").unwrap();
        let mut m = Mcp::default();
        m.access = "write".into();
        m.confirm = false;
        m.tools.insert("update_note".into(), true);
        m.tools.insert("rename_note".into(), true);
        m.tools.insert("delete_note".into(), true);
        let c = Ctx { root: dir.clone(), mcp: m, update_links: true };

        let r_read = handle(&c, &json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"read_note","arguments":{"path":"Locked.md"}}})).unwrap();
        assert_eq!(r_read["result"]["isError"], true, "{r_read}");
        assert!(r_read["result"]["content"][0]["text"].as_str().unwrap_or("").contains("password-locked"));

        let r_upd = handle(&c, &json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"update_note","arguments":{"path":"Locked.md","content":"overwrite","mode":"replace"}}})).unwrap();
        assert_eq!(r_upd["result"]["isError"], true, "{r_upd}");
        assert_eq!(std::fs::read_to_string(dir.join("Locked.md")).unwrap(), sealed, "ciphertext must remain untouched");

        let r_ren_lock = handle(&c, &json!({"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"rename_note","arguments":{"path":"Locked.md","new_name":"RenamedLocked"}}})).unwrap();
        assert_eq!(r_ren_lock["result"]["isError"], true, "{r_ren_lock}");
        assert!(r_ren_lock["result"]["content"][0]["text"].as_str().unwrap_or("").contains("password-locked"));
        assert!(dir.join("Locked.md").is_file());
        assert!(!dir.join("RenamedLocked.md").exists());

        let r_del_lock = handle(&c, &json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"delete_note","arguments":{"path":"Locked.md"}}})).unwrap();
        assert_eq!(r_del_lock["result"]["isError"], true, "{r_del_lock}");
        assert!(dir.join("Locked.md").is_file());

        // Deleting a nested note via MCP records `.trash/.meta.json` and deduplicates repeated deletes.
        let r_del1 = handle(&c, &json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"delete_note","arguments":{"path":"Drafts/2026 - Plan.md"}}})).unwrap();
        assert!(r_del1["result"].get("isError").is_none(), "{r_del1}");
        std::fs::write(dir.join("Drafts/2026 - Plan.md"), "# Plan v2\n").unwrap();
        let r_del2 = handle(&c, &json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"delete_note","arguments":{"path":"Drafts/2026 - Plan.md"}}})).unwrap();
        assert!(r_del2["result"].get("isError").is_none(), "{r_del2}");

        let entries = crate::vault::list_trash(&dir);
        assert_eq!(entries.len(), 2, "both deleted copies must survive deduplicated in .trash");
        assert!(entries.iter().all(|e| e.original_rel == "Drafts/2026 - Plan.md"), "original_rel preserved via .meta.json: {entries:?}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn create_note_respects_hidden_folders_and_default_write_settings() {
        let dir = std::env::temp_dir().join(format!("quire-mcp-hidden-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Secret")).unwrap();
        let mut m = Mcp::default();
        m.access = "write".into();
        m.hidden = vec!["Secret".into()];
        let c = Ctx { root: dir.clone(), mcp: m, update_links: true };

        let denied = handle(&c, &json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"create_note","arguments":{"path":"Secret/Private.md","content":"nope"}}})).unwrap();
        assert_eq!(denied["result"]["isError"], true, "{denied}");
        assert!(!dir.join("Secret/Private.md").exists());

        let nested = handle(&c, &json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"create_note","arguments":{"path":"Secret/Sub/Deep.md","content":"nope"}}})).unwrap();
        assert_eq!(nested["result"]["isError"], true, "{nested}");
        assert!(!dir.join("Secret/Sub/Deep.md").exists());

        let allowed = handle(&c, &json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"create_note","arguments":{"path":"Public.md","content":"# Public"}}})).unwrap();
        assert!(allowed["result"].get("isError").is_none(), "{allowed}");
        assert_eq!(std::fs::read_to_string(dir.join("Public.md")).unwrap(), "# Public");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn refuses_symlinks_and_node_modules() {
        let base = std::env::temp_dir().join(format!("quire-mcp-symlink-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let vault = base.join("vault");
        let outside = base.join("outside");
        std::fs::create_dir_all(vault.join("node_modules")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        let secret_file = outside.join("secret.md");
        std::fs::write(&secret_file, "TOP SECRET").unwrap();
        std::fs::write(vault.join("node_modules/pkg.md"), "PKG").unwrap();

        let mut m = Mcp::default();
        m.access = "write".into();
        m.confirm = false;
        m.tools.insert("update_note".into(), true);
        m.tools.insert("delete_note".into(), true);
        let c = Ctx { root: vault.clone(), mcp: m, update_links: true };

        // `node_modules` must be rejected across all single-note tools.
        for (id, tool, args) in [
            (1, "read_note", json!({"path": "node_modules/pkg.md"})),
            (2, "update_note", json!({"path": "node_modules/pkg.md", "content": "x"})),
            (3, "delete_note", json!({"path": "node_modules/pkg.md"})),
            (4, "create_note", json!({"path": "node_modules/new.md", "content": "x"})),
        ] {
            let r = handle(&c, &json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":tool,"arguments":args}})).unwrap();
            assert_eq!(r["result"]["isError"], true, "{tool} should refuse node_modules: {r}");
        }
        assert_eq!(std::fs::read_to_string(vault.join("node_modules/pkg.md")).unwrap(), "PKG");

        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            symlink(&secret_file, vault.join("Escape.md")).unwrap();
            symlink(&outside, vault.join("LinkedDir")).unwrap();

            for (id, tool, args) in [
                (10, "read_note", json!({"path": "Escape.md"})),
                (11, "update_note", json!({"path": "Escape.md", "content": "pwned"})),
                (12, "delete_note", json!({"path": "Escape.md"})),
                (13, "create_note", json!({"path": "Escape.md", "content": "pwned"})),
                (14, "read_note", json!({"path": "LinkedDir/secret.md"})),
                (15, "update_note", json!({"path": "LinkedDir/secret.md", "content": "pwned"})),
                (16, "delete_note", json!({"path": "LinkedDir/secret.md"})),
                (17, "create_note", json!({"path": "LinkedDir/new.md", "content": "pwned"})),
            ] {
                let r = handle(&c, &json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":tool,"arguments":args}})).unwrap();
                assert_eq!(r["result"]["isError"], true, "{tool} should refuse symlink: {r}");
            }
            assert_eq!(std::fs::read_to_string(&secret_file).unwrap(), "TOP SECRET");
            assert!(!outside.join("new.md").exists());
        }

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn rev_and_expect_rev_guard_updates_renames_and_deletes() {
        let dir = std::env::temp_dir().join(format!("quire-mcp-rev-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Ref.md"), "See [[Plan]].\n").unwrap();

        let mut m = Mcp::default();
        m.access = "write".into();
        m.confirm = false;
        m.tools.insert("update_note".into(), true);
        m.tools.insert("rename_note".into(), true);
        m.tools.insert("delete_note".into(), true);
        let c = Ctx { root: dir.clone(), mcp: m, update_links: true };

        // Tool schemas advertise optional expect_rev on update_note, rename_note, delete_note.
        let list = handle(&c, &json!({"jsonrpc":"2.0","id":1,"method":"tools/list"})).unwrap();
        let tools = list["result"]["tools"].as_array().unwrap();
        for name in ["update_note", "rename_note", "delete_note"] {
            let t = tools.iter().find(|t| t["name"] == name).expect(name);
            assert!(t["inputSchema"]["properties"]["expect_rev"].is_object(), "{name} schema must include expect_rev");
        }

        // create_note writes atomically and returns a 12-hex rev.
        let r_create = handle(&c, &json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"create_note","arguments":{"path":"Plan.md","content":"# Plan\nv1\n"}}})).unwrap();
        assert!(r_create["result"].get("isError").is_none(), "{r_create}");
        let rev1 = r_create["result"]["structuredContent"]["rev"].as_str().unwrap().to_string();
        assert_eq!(rev1.len(), 12);
        assert!(rev1.chars().all(|ch| ch.is_ascii_hexdigit() && !ch.is_ascii_uppercase()));
        assert_eq!(rev1, crate::vault::content_rev("# Plan\nv1\n"));

        // read_note returns raw markdown in content[0].text and the same 12-hex rev in structuredContent.
        let r_read = handle(&c, &json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"read_note","arguments":{"path":"Plan.md"}}})).unwrap();
        assert_eq!(r_read["result"]["content"][0]["text"], "# Plan\nv1\n");
        assert_eq!(r_read["result"]["structuredContent"]["rev"], rev1);

        // update_note succeeds with matching expect_rev and returns a new rev for chaining.
        let r_upd1 = handle(&c, &json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"update_note","arguments":{"path":"Plan.md","content":"v2\n","mode":"append","expect_rev":rev1}}})).unwrap();
        assert!(r_upd1["result"].get("isError").is_none(), "{r_upd1}");
        let rev2 = r_upd1["result"]["structuredContent"]["rev"].as_str().unwrap().to_string();
        assert_ne!(rev2, rev1);
        assert_eq!(std::fs::read_to_string(dir.join("Plan.md")).unwrap(), "# Plan\nv1\nv2\n");

        // Stale expect_rev on update_note returns structured stale_rev error and leaves disk untouched.
        let r_stale = handle(&c, &json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"update_note","arguments":{"path":"Plan.md","content":"clobber","mode":"replace","expect_rev":rev1}}})).unwrap();
        assert_eq!(r_stale["result"]["isError"], true, "{r_stale}");
        assert_eq!(r_stale["result"]["structuredContent"]["error"], "stale_rev");
        assert_eq!(r_stale["result"]["structuredContent"]["expected_rev"], rev1);
        assert_eq!(r_stale["result"]["structuredContent"]["current_rev"], rev2);
        let parsed_text: Value = serde_json::from_str(r_stale["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(parsed_text["error"], "stale_rev");
        assert_eq!(std::fs::read_to_string(dir.join("Plan.md")).unwrap(), "# Plan\nv1\nv2\n");

        // Stale expect_rev on rename_note fails without renaming or rewriting links.
        let r_ren_stale = handle(&c, &json!({"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"rename_note","arguments":{"path":"Plan.md","new_name":"Roadmap","expect_rev":rev1}}})).unwrap();
        assert_eq!(r_ren_stale["result"]["isError"], true);
        assert_eq!(r_ren_stale["result"]["structuredContent"]["error"], "stale_rev");
        assert!(dir.join("Plan.md").is_file());
        assert!(!dir.join("Roadmap.md").exists());
        assert_eq!(std::fs::read_to_string(dir.join("Ref.md")).unwrap(), "See [[Plan]].\n");

        // Matching expect_rev on rename_note succeeds, updates links atomically, and returns rev.
        let r_ren_ok = handle(&c, &json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"rename_note","arguments":{"path":"Plan.md","new_name":"Roadmap","expect_rev":rev2}}})).unwrap();
        assert!(r_ren_ok["result"].get("isError").is_none(), "{r_ren_ok}");
        assert_eq!(r_ren_ok["result"]["structuredContent"]["rev"], rev2);
        assert!(dir.join("Roadmap.md").is_file());
        assert_eq!(std::fs::read_to_string(dir.join("Ref.md")).unwrap(), "See [[Roadmap]].\n");

        // Stale expect_rev on delete_note fails without trashing the file.
        let r_del_stale = handle(&c, &json!({"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"delete_note","arguments":{"path":"Roadmap.md","expect_rev":rev1}}})).unwrap();
        assert_eq!(r_del_stale["result"]["isError"], true);
        assert_eq!(r_del_stale["result"]["structuredContent"]["error"], "stale_rev");
        assert!(dir.join("Roadmap.md").is_file());

        // Matching expect_rev on delete_note moves the file to .trash.
        let r_del_ok = handle(&c, &json!({"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"delete_note","arguments":{"path":"Roadmap.md","expect_rev":rev2}}})).unwrap();
        assert!(r_del_ok["result"].get("isError").is_none(), "{r_del_ok}");
        assert!(!dir.join("Roadmap.md").exists());

        // No temporary .quire-tmp files remain in the vault directory.
        let stray_tmp = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().contains("quire-tmp"));
        assert!(!stray_tmp, "no .quire-tmp leftovers should remain");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
