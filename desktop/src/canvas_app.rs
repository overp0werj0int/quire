//! Canvas controller and state on `App` (Stage 1: open, create, rename, trash, external reload,
//! note rename/move ref updates, read-only parse error handling).

use std::collections::BTreeMap;

use rune::Tx;

use crate::app::{App, Screen, TabKind};
use crate::canvas::{self, CANVASES_DIR, CanvasDoc, CanvasParseError};
use crate::md;
use crate::vault::Op;

/// Runtime state for canvas mode on `App`.
#[derive(Default)]
pub struct CanvasState {
    /// Vault-relative path of the canvas currently loaded in `doc` / `parse_error`.
    pub loaded_path: Option<String>,
    /// Raw text hash/snapshot last parsed so external edits re-parse cleanly.
    pub loaded_raw: String,
    /// Parsed document for the active canvas, or `None` if unparseable or none open.
    pub doc: Option<CanvasDoc>,
    /// Parse error for an unreadable `.canvas` file: opens read-only with the failing line named
    /// and is NEVER overwritten.
    pub parse_error: Option<CanvasParseError>,
    /// Whether the right panel (`Show` / `Nearby` / `Path reads as`) is open on a canvas tab.
    pub panel_open: bool,
}

impl CanvasState {
    pub fn clear(&mut self) {
        self.loaded_path = None;
        self.loaded_raw.clear();
        self.doc = None;
        self.parse_error = None;
    }
}

impl App {
    /// All `.canvas` files in the open vault (`path -> raw JSON`).
    pub fn canvases(&self) -> &BTreeMap<String, String> {
        static EMPTY: BTreeMap<String, String> = BTreeMap::new();
        self.vault.as_ref().map_or(&EMPTY, |v| v.canvases())
    }

    /// Sorted list of canvas paths for the sidebar `CANVASES` section.
    pub fn sorted_canvases(&self) -> Vec<String> {
        let mut paths: Vec<String> = self.canvases().keys().cloned().collect();
        paths.sort_by(|a, b| {
            let na = canvas::canvas_name(a);
            let nb = canvas::canvas_name(b);
            na.to_lowercase().cmp(&nb.to_lowercase()).then_with(|| a.cmp(b))
        });
        paths
    }

    /// True when the active workspace tab is a `.canvas` file.
    pub fn is_canvas_tab(&self) -> bool {
        matches!(self.active_tab_kind(), Some(TabKind::Canvas(_)))
    }

    /// Relative path of the active `.canvas` tab, if one is open.
    pub fn active_canvas(&self) -> Option<&str> {
        let a = self.active.as_deref()?;
        (canvas::is_canvas(a) && self.canvases().contains_key(a)).then_some(a)
    }

    /// Ensures `self.canvas.doc` / `self.canvas.parse_error` matches the active canvas's raw text.
    pub(crate) fn sync_active_canvas_parse(&mut self) {
        let Some(rel) = self.active_canvas().map(str::to_string) else {
            return;
        };
        let raw = self.canvases().get(&rel).cloned().unwrap_or_default();
        if self.canvas.loaded_path.as_deref() == Some(rel.as_str()) && self.canvas.loaded_raw == raw {
            return;
        }
        self.canvas.loaded_path = Some(rel);
        self.canvas.loaded_raw = raw.clone();
        match canvas::parse(&raw) {
            Ok(doc) => {
                self.canvas.doc = Some(doc);
                self.canvas.parse_error = None;
            }
            Err(err) => {
                self.canvas.doc = None;
                self.canvas.parse_error = Some(err);
            }
        }
    }

    /// Opens an existing `.canvas` file in a workspace tab.
    pub fn open_canvas(&mut self, rel: &str, tx: &mut Tx) {
        if self.refuse_in_note_mode() || !self.canvases().contains_key(rel) {
            return;
        }
        let prev = self.active.clone();
        self.screen = Screen::Vault;
        if !self.tabs.iter().any(|t| t == rel) {
            self.tabs.push(rel.to_string());
        }
        self.active = Some(rel.to_string());
        self.renaming = None;
        self.recent.retain(|r| r != rel);
        self.recent.insert(0, rel.to_string());
        if self.recent.len() > 24 {
            self.recent.truncate(24);
        }
        if prev.as_deref() != Some(rel) {
            self.tab_gen = self.tab_gen.wrapping_add(1);
            let old_idx = prev.as_deref().and_then(|p| self.tabs.iter().position(|t| t == p));
            let new_idx = self.tabs.iter().position(|t| t == rel);
            self.tab_slide = match (old_idx, new_idx) {
                (Some(o), Some(n)) if n > o => 1,
                (Some(o), Some(n)) if n < o => -1,
                _ => 0,
            };
        }
        self.sync_active_canvas_parse();
        self.close_drawer(tx);
        self.keys_to_note(tx);
        self.persist_later();
    }

    /// Picks a unique path inside `Canvases/` for a new canvas named `base`.
    fn unique_canvas_path(&self, base: &str) -> String {
        let mut p = format!("{CANVASES_DIR}/{base}.canvas");
        let mut n = 2usize;
        while self.canvases().contains_key(&p) || self.vault.as_ref().is_some_and(|v| v.path.join(&p).exists()) {
            p = format!("{CANVASES_DIR}/{base} {n}.canvas");
            n += 1;
        }
        p
    }

    /// Creates a new empty canvas in `Canvases/<name>.canvas`, writes it via `Writer`, opens it,
    /// and enters inline titlebar rename when `name` is `None`.
    pub fn new_canvas(&mut self, name: Option<&str>, tx: &mut Tx) {
        if self.refuse_in_note_mode() || self.vault.is_none() {
            return;
        }
        let bn = name
            .map(md::clean_name)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Untitled".to_string());
        let rel = self.unique_canvas_path(&bn);
        let raw = canvas::serialize(&CanvasDoc::empty());
        let root = {
            let Some(v) = &mut self.vault else { return };
            v.put_canvas(rel.clone(), raw.clone());
            let now = crate::app::now_ns();
            v.set_born(rel.clone(), now);
            v.set_modified(rel.clone(), now);
            if !v.folders.iter().any(|f| f == CANVASES_DIR) {
                v.folders.push(CANVASES_DIR.to_string());
                v.folders.sort();
            }
            v.path.clone()
        };
        self.writer.send(Op::Write {
            root,
            rel: rel.clone(),
            text: raw,
            expect_rev: None,
        });
        self.sync_after_save();
        self.open_canvas(&rel, tx);
        if name.is_none() {
            self.focus = false;
            self.start_rename(tx);
        }
    }

    /// Starts renaming `path` (a `.canvas` file) from the sidebar or menu.
    pub fn rename_canvas_path(&mut self, path: &str, tx: &mut Tx) {
        if self.refuse_in_note_mode() || !self.canvases().contains_key(path) {
            return;
        }
        if self.active.as_deref() != Some(path) {
            self.open_canvas(path, tx);
        }
        self.start_rename(tx);
    }

    /// Saves the active parsed canvas to disk via `Writer`. Never overwrites an unparseable file,
    /// and never writes locked note body text into the canvas file.
    #[allow(dead_code)]
    pub fn save_active_canvas(&mut self) {
        if self.canvas.parse_error.is_some() {
            return;
        }
        let Some(rel) = self.active_canvas().map(str::to_string) else { return };
        let Some(mut doc) = self.canvas.doc.clone() else { return };
        doc.strip_locked_note_text(|p| self.note_locked(p) || self.note_unlocked(p));
        let raw = canvas::serialize(&doc);
        self.canvas.doc = Some(doc);
        self.canvas.loaded_path = Some(rel.clone());
        self.canvas.loaded_raw = raw.clone();
        let Some(v) = &mut self.vault else { return };
        let root = v.path.clone();
        v.put_canvas(rel.clone(), raw.clone());
        v.set_modified(rel.clone(), crate::app::now_ns());
        self.writer.send(Op::Write {
            root,
            rel,
            text: raw,
            expect_rev: None,
        });
        self.sync_after_save();
    }

    /// Moves a canvas file to `.trash` with full 6 s Undo support.
    pub fn delete_canvas(&mut self, path: &str) {
        if self.refuse_in_note_mode() || !self.canvases().contains_key(path) {
            return;
        }
        self.deleted = Some(self.record_delete_canvas(path));
        let Some(v) = &mut self.vault else { return };
        let root = v.path.clone();
        v.take_canvas(path);
        v.remove_times(path);
        self.writer.send(Op::Delete { root, rel: path.to_string() });
        self.recent.retain(|x| x != path);
        self.close_tab(path);
        if self.canvas.loaded_path.as_deref() == Some(path) {
            self.canvas.clear();
        }
        self.focus = false;
        self.refresh_trash();
        self.sync_after_save();
    }

    /// Ingests an outside or synced `.canvas` update without losing focus or overwriting disk.
    pub(crate) fn ingest_external_canvas(&mut self, rel: &str, text: String, ensure_folders: bool) {
        let Some(v) = &mut self.vault else { return };
        if v.canvases().get(rel).is_some_and(|cur| cur == &text) {
            return;
        }
        let is_new = !v.canvases().contains_key(rel);
        v.put_canvas(rel.to_string(), text);
        let now = crate::app::now_ns();
        if is_new {
            v.set_born(rel.to_string(), now);
        }
        v.set_modified(rel.to_string(), now);
        if ensure_folders {
            let mut d = md::dir(rel).to_string();
            while !d.is_empty() {
                if !v.folders.contains(&d) {
                    v.folders.push(d.clone());
                }
                d = md::dir(&d).to_string();
            }
            v.folders.sort();
        }
        if self.active_canvas() == Some(rel) {
            self.sync_active_canvas_parse();
        }
    }

    /// Updates file references inside every valid `.canvas` file when a note, attachment, or
    /// canvas is renamed or moved. Unparseable canvases are skipped and never overwritten.
    pub(crate) fn update_canvas_refs_on_rename(&mut self, old_path: &str, new_path: &str) {
        if old_path == new_path {
            return;
        }
        let snapshot: Vec<(String, String)> = self.canvases().iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        let locked_paths: std::collections::HashSet<String> = self
            .files()
            .iter()
            .filter(|(p, t)| crate::lock::is_locked(t) || self.unlocked.contains_key(*p))
            .map(|(p, _)| p.clone())
            .collect();
        let mut updates = Vec::new();
        for (cpath, raw) in snapshot {
            let Ok(mut doc) = canvas::parse(&raw) else { continue };
            if doc.rewrite_file_refs(old_path, new_path) {
                doc.strip_locked_note_text(|p| locked_paths.contains(p));
                updates.push((cpath, canvas::serialize(&doc)));
            }
        }
        if updates.is_empty() {
            return;
        }
        let Some(v) = &mut self.vault else { return };
        let root = v.path.clone();
        for (cpath, next) in updates {
            v.put_canvas(cpath.clone(), next.clone());
            v.set_modified(cpath.clone(), crate::app::now_ns());
            self.writer.send(Op::Write {
                root: root.clone(),
                rel: cpath,
                text: next,
                expect_rev: None,
            });
        }
        self.sync_active_canvas_parse();
    }

    /// Updates folder/file references inside every valid `.canvas` file when a folder is renamed.
    pub(crate) fn update_canvas_refs_on_folder_rename(&mut self, old_folder: &str, new_folder: &str) {
        if old_folder == new_folder || old_folder.is_empty() {
            return;
        }
        let snapshot: Vec<(String, String)> = self.canvases().iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        let locked_paths: std::collections::HashSet<String> = self
            .files()
            .iter()
            .filter(|(p, t)| crate::lock::is_locked(t) || self.unlocked.contains_key(*p))
            .map(|(p, _)| p.clone())
            .collect();
        let mut updates = Vec::new();
        for (cpath, raw) in snapshot {
            let Ok(mut doc) = canvas::parse(&raw) else { continue };
            if doc.rewrite_folder_refs(old_folder, new_folder) {
                doc.strip_locked_note_text(|p| locked_paths.contains(p));
                updates.push((cpath, canvas::serialize(&doc)));
            }
        }
        if updates.is_empty() {
            return;
        }
        let Some(v) = &mut self.vault else { return };
        let root = v.path.clone();
        for (cpath, next) in updates {
            v.put_canvas(cpath.clone(), next.clone());
            v.set_modified(cpath.clone(), crate::app::now_ns());
            self.writer.send(Op::Write {
                root: root.clone(),
                rel: cpath,
                text: next,
                expect_rev: None,
            });
        }
        self.sync_active_canvas_parse();
    }
}
