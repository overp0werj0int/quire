//! Multi-instance live note views (`ViewId`, `ViewLayout`, `NoteViewSpec`, `NoteViewStore`).
//!
//! Decouples Quire's five real views (`Source`, `Edit`, `Preview`, `Map`, `Board`) from "the active
//! note in the main window" so a canvas can mount multiple live views (including two views of the
//! same note in different modes/layouts) with independent scroll, camera, folds, and non-clashing
//! element keys while keeping `ViewId::Primary` 100% identical to existing single-note behaviour.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;

use rune::Live;

use crate::app::{App, Mode};
use crate::blocks::{self, Doc};
use crate::board::{self, Board};
use crate::board_app::RadialCamera;
use crate::front_matter::PreviewLayout;
use crate::map::{self, NodeId, Tree};
use crate::map_fold::Folds;
use crate::map_layout::{self, Laid};
use crate::md;

/// Identity of one live note-view instance on screen.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ViewId {
    /// The normal note window: uses legacy element keys verbatim (`"preview"`, `"map-world"`, etc.).
    Primary,
    /// One card on a canvas, keyed by canvas node id (e.g. `"n1"`).
    Card(String),
    /// Modal peek view (`Space` on a canvas card, Stage 5).
    Peek,
    /// Open-beside side pane (`Ctrl+Enter` on a canvas card, Stage 5).
    Beside,
}

impl ViewId {
    /// Returns a non-clashing element key for `base` scoped to this view instance.
    pub fn key(&self, base: &str) -> String {
        match self {
            ViewId::Primary => base.to_string(),
            ViewId::Card(id) => format!("cv:{id}:{base}"),
            ViewId::Peek => format!("peek:{base}"),
            ViewId::Beside => format!("beside:{base}"),
        }
    }

    pub fn prefix(&self) -> Option<String> {
        match self {
            ViewId::Primary => None,
            ViewId::Card(id) => Some(format!("cv:{id}:")),
            ViewId::Peek => Some("peek:".into()),
            ViewId::Beside => Some("beside:".into()),
        }
    }
}

/// Optional layout override for a note-view instance (saved in `.canvas`, never touching note front matter).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ViewLayout {
    Preview(PreviewLayout),
    Map(map::Layout),
    Board(board::Layout),
}

impl ViewLayout {
    pub fn from_mode_str(mode: Mode, layout: Option<&str>) -> Option<Self> {
        let s = layout?;
        match mode {
            Mode::Preview => Some(ViewLayout::Preview(match s {
                "typeset" => PreviewLayout::Typeset,
                _ => PreviewLayout::Default,
            })),
            Mode::Map => Some(ViewLayout::Map(match s {
                "right" => map::Layout::Right,
                "left" => map::Layout::Left,
                "down" => map::Layout::Down,
                "up" => map::Layout::Up,
                _ => map::Layout::Both,
            })),
            Mode::Board => Some(ViewLayout::Board(match s {
                "dither" => board::Layout::Dither,
                "amoeba" => board::Layout::Amoeba,
                _ => board::Layout::Columns,
            })),
            Mode::Source | Mode::Edit => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            ViewLayout::Preview(PreviewLayout::Default) => "default",
            ViewLayout::Preview(PreviewLayout::Typeset) => "typeset",
            ViewLayout::Map(l) => l.name(),
            ViewLayout::Board(l) => l.name(),
        }
    }
}

/// Specification telling any of Quire's five real views what note, mode, layout, and viewport size
/// to render.
#[derive(Clone, Debug)]
pub struct NoteViewSpec {
    pub id: ViewId,
    pub note: String,
    pub mode: Mode,
    pub layout: Option<ViewLayout>,
    pub size: [f32; 2],
    /// True when the user has stepped into this view (scroll wheel, clicks, editing enabled).
    pub interactive: bool,
    /// Optional maximum heading depth shown on a canvas card (`None` = all levels).
    pub max_level: Option<usize>,
    /// Optional subset of source line ranges (Stage 6 lifted blocks/sections).
    pub only_lines: Option<Vec<Range<usize>>>,
    /// Source line ranges currently lifted out of this note onto the canvas:
    /// `(source_lines, preview_excerpt, target_card_id)`.
    pub lifted_out: Vec<(Range<usize>, String, String)>,
}

impl NoteViewSpec {
    pub fn card(card_id: impl Into<String>, note: impl Into<String>, mode: Mode, layout: Option<ViewLayout>, size: [f32; 2]) -> Self {
        Self {
            id: ViewId::Card(card_id.into()),
            note: note.into(),
            mode,
            layout,
            size,
            interactive: false,
            max_level: None,
            only_lines: None,
            lifted_out: Vec::new(),
        }
    }

    pub fn preview_layout(&self, text: &str) -> PreviewLayout {
        match self.layout {
            Some(ViewLayout::Preview(l)) => l,
            _ => crate::front_matter::preview_layout_of(text),
        }
    }

    pub fn map_layout_override(&self) -> Option<map::Layout> {
        match self.layout {
            Some(ViewLayout::Map(l)) => Some(l),
            _ => None,
        }
    }

    pub fn board_layout(&self, text: &str) -> board::Layout {
        match self.layout {
            Some(ViewLayout::Board(l)) => l,
            _ => board::layout_of(text),
        }
    }
}

/// Independent per-instance view state for a non-Primary view (canvas card, peek, or beside).
pub struct CardViewState {
    pub scroll: Live<[f32; 4]>,
    pub map_pan: [f32; 2],
    pub map_zoom: f32,
    pub map_live_pan: Live<[f32; 2]>,
    pub map_live_zoom: Live<f32>,
    pub map_folds: Folds,
    pub map_fold_ver: u64,
    pub map_selected: Option<NodeId>,
    pub map_fitted: Option<(u64, [u32; 2])>,
    pub map_drag_last: Option<[f32; 2]>,
    pub board_expanded: HashSet<NodeId>,
    pub board_folded_cols: HashSet<NodeId>,
    pub board_radial_cam: RadialCamera,
}

impl Default for CardViewState {
    fn default() -> Self {
        Self {
            scroll: Live::new([0.0; 4]),
            map_pan: [0.0, 0.0],
            map_zoom: 1.0,
            map_live_pan: Live::new([0.0, 0.0]),
            map_live_zoom: Live::new(1.0),
            map_folds: Folds::default(),
            map_fold_ver: 0,
            map_selected: None,
            map_fitted: None,
            map_drag_last: None,
            board_expanded: HashSet::new(),
            board_folded_cols: HashSet::new(),
            board_radial_cam: RadialCamera::default(),
        }
    }
}

/// Shared immutable caches and per-instance mutable state for all non-Primary note views.
#[derive(Default)]
pub struct NoteViewStore {
    docs: RefCell<HashMap<String, (u64, Rc<Doc>)>>,
    trees: RefCell<HashMap<(String, Option<map::Layout>), (u64, Rc<Tree>)>>,
    boards: RefCell<HashMap<String, (u64, Rc<Tree>, Rc<Board>)>>,
    laid: RefCell<HashMap<ViewId, (u64, Rc<Laid>)>>,
    pub instances: RefCell<HashMap<ViewId, CardViewState>>,
}

impl NoteViewStore {
    pub fn clear(&self) {
        self.docs.borrow_mut().clear();
        self.trees.borrow_mut().clear();
        self.boards.borrow_mut().clear();
        self.laid.borrow_mut().clear();
        self.instances.borrow_mut().clear();
    }

    pub fn remove_instance(&self, id: &ViewId) {
        self.laid.borrow_mut().remove(id);
        self.instances.borrow_mut().remove(id);
    }

    pub fn with_instance<R>(&self, id: &ViewId, f: impl FnOnce(&CardViewState) -> R) -> R {
        let mut map = self.instances.borrow_mut();
        let inst = map.entry(id.clone()).or_default();
        f(inst)
    }

    pub fn with_instance_mut<R>(&self, id: &ViewId, f: impl FnOnce(&mut CardViewState) -> R) -> R {
        let mut map = self.instances.borrow_mut();
        let inst = map.entry(id.clone()).or_default();
        f(inst)
    }
}

pub fn text_hash(text: &str) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}

impl App {
    /// Returns the readable text of `rel` (unlocked plaintext if unlocked, empty string if locked,
    /// else vault file text). Never returns ciphertext for a locked note.
    pub fn note_text_for<'a>(&'a self, rel: &str) -> &'a str {
        if let Some(u) = self.unlocked.get(rel) {
            return &u.text;
        }
        let Some(raw) = self.files().get(rel) else {
            return "";
        };
        if crate::lock::is_locked(raw) { "" } else { raw.as_str() }
    }

    /// Cached parsed `blocks::Doc` for any note `rel` in the open vault.
    pub fn doc_for(&self, rel: &str) -> Rc<Doc> {
        let text = self.note_text_for(rel);
        let h = text_hash(text);
        if let Some((old_h, doc)) = self.note_views.docs.borrow().get(rel)
            && *old_h == h
        {
            return doc.clone();
        }
        let doc = Rc::new(blocks::build(text));
        self.note_views.docs.borrow_mut().insert(rel.to_string(), (h, doc.clone()));
        doc
    }

    /// Cached parsed `map::Tree` for any note `rel`, optionally overriding its `map::Layout`
    /// without touching front matter.
    pub fn map_tree_for(&self, rel: &str, layout_override: Option<map::Layout>) -> Rc<Tree> {
        let text = self.note_text_for(rel);
        let h = text_hash(text);
        let key = (rel.to_string(), layout_override);
        if let Some((old_h, tree)) = self.note_views.trees.borrow().get(&key)
            && *old_h == h
        {
            return tree.clone();
        }
        let doc = self.doc_for(rel);
        let mut tree = map::build(&doc, text, md::base(rel));
        if let Some(l) = layout_override {
            tree.opts.layout = l;
        }
        let tree = Rc::new(tree);
        self.note_views.trees.borrow_mut().insert(key, (h, tree.clone()));
        tree
    }

    /// Cached `(Tree, Board)` model for any note `rel`.
    pub fn board_model_for(&self, rel: &str) -> (Rc<Tree>, Rc<Board>) {
        let text = self.note_text_for(rel);
        let h = text_hash(text);
        if let Some((old_h, t, b)) = self.note_views.boards.borrow().get(rel)
            && *old_h == h
        {
            return (t.clone(), b.clone());
        }
        let t = self.map_tree_for(rel, None);
        let b = Rc::new(board::build(&t));
        self.note_views.boards.borrow_mut().insert(rel.to_string(), (h, t.clone(), b.clone()));
        (t, b)
    }

    /// Cached `map_layout::Laid` for a non-Primary map view instance `id`, sized using the real
    /// `MapSizer`.
    pub fn map_laid_for(
        &self,
        id: &ViewId,
        rel: &str,
        layout_override: Option<map::Layout>,
        pill_font: rune::TextStyle,
        sizer: impl Fn(&Tree, usize, f32) -> [f32; 2],
    ) -> (Rc<Tree>, Rc<Laid>) {
        let t = self.map_tree_for(rel, layout_override);
        let text = self.note_text_for(rel);
        let set = self.settings();
        let (fold_ver, folds) = self.note_views.with_instance(id, |st| (st.map_fold_ver, st.map_folds.clone()));
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (
            rel,
            text_hash(text),
            layout_override,
            fold_ver,
            set.size,
            &set.preview_font,
            &set.code_font,
            self.images.epoch.get(),
            self.sys_fonts_ready,
        )
            .hash(&mut h);
        let key = h.finish();
        if let Some((old_key, laid)) = self.note_views.laid.borrow().get(id)
            && *old_key == key
        {
            return (t, laid.clone());
        }
        let b = set.size as f32;
        let metrics = map_layout::Metrics::new(b, &t.opts);
        let laid = Rc::new(map_layout::layout(
            &t,
            &folds,
            metrics,
            |i| {
                let wrap = metrics.wrap_w(&t.nodes[i].kind);
                sizer(&t, i, wrap)
            },
            |hidden| crate::map_app::pill_size(hidden, pill_font).1,
        ));
        self.note_views.laid.borrow_mut().insert(id.clone(), (key, laid.clone()));
        (t, laid)
    }

    /// Fits a non-Primary map view instance's camera into `size` when first mounted or resized.
    pub fn map_fit_instance(&self, id: &ViewId, laid: &Laid, size: [f32; 2], tree_hash: u64) -> ([f32; 2], f32) {
        let size_key = [size[0].round() as u32, size[1].round() as u32];
        self.note_views.with_instance_mut(id, |st| {
            let needs_fit = st.map_fitted != Some((tree_hash, size_key));
            if needs_fit && size[0] > 8.0 && size[1] > 8.0 {
                let [x0, y0, x1, y1] = laid.bounds;
                let bw = (x1 - x0).max(1.0);
                let bh = (y1 - y0).max(1.0);
                let pad = 20.0f32.min(size[0] * 0.12).min(size[1] * 0.12);
                let avail_w = (size[0] - 2.0 * pad).max(16.0);
                let avail_h = (size[1] - 2.0 * pad).max(16.0);
                let zoom = (avail_w / bw).min(avail_h / bh).clamp(0.12, 1.0);
                let cx = (x0 + x1) * 0.5;
                let cy = (y0 + y1) * 0.5;
                let pan = [size[0] * 0.5 - cx * zoom, size[1] * 0.5 - cy * zoom];
                st.map_pan = pan;
                st.map_zoom = zoom;
                st.map_live_pan.set(pan);
                st.map_live_zoom.set(zoom);
                st.map_fitted = Some((tree_hash, size_key));
            }
            (st.map_pan, st.map_zoom)
        })
    }

    /// Toggles a task checkbox on 0-based `line` in note `rel` as one undo step.
    /// Updates the real Markdown note so every view of `rel` refreshes immediately.
    pub fn toggle_task_in(&mut self, rel: &str, line: usize, done: bool) {
        if self.note_locked(rel) {
            return;
        }
        let text = self.note_text_for(rel).to_string();
        if let Some((r, with)) = blocks::toggle_task_splice(&text, line, done) {
            let is_active_preview = self.active.as_deref() == Some(rel) && self.mode == Mode::Preview;
            let old_len = is_active_preview.then(|| self.doc().blocks.len());
            self.splice_note(rel, r, with);
            if let Some(n) = old_len {
                self.carry_preview_row_keys(n);
            }
        }
    }

    /// Toggles a fold inside a non-Primary map view instance `id`.
    pub fn map_toggle_fold_in(&mut self, id: &ViewId, rel: &str, layout: Option<map::Layout>, node_idx: usize, dir: crate::map_geom::Dir) {
        let t = self.map_tree_for(rel, layout);
        let sides = crate::map_fold::sides(&t);
        if node_idx >= t.nodes.len() {
            return;
        }
        let nid = t.nodes[node_idx].id;
        self.note_views.with_instance_mut(id, |st| {
            let currently_folded = st.map_folds.whole(nid)
                || (node_idx == crate::map::ROOT && st.map_folds.side(&sides) == Some(dir));
            st.map_folds.set(&t, &sides, node_idx, Some(dir), !currently_folded);
            st.map_fold_ver += 1;
            st.map_fitted = None;
        });
    }

    /// Handles drag-panning inside a non-Primary map view instance `id`.
    pub fn map_pan_drag_in(&mut self, id: &ViewId, d: &rune::Drag) {
        self.note_views.with_instance_mut(id, |st| match d.phase {
            rune::Phase::Down => {
                st.map_drag_last = Some([d.x, d.y]);
            }
            rune::Phase::Move => {
                if let Some(prev) = st.map_drag_last {
                    st.map_pan[0] += d.x - prev[0];
                    st.map_pan[1] += d.y - prev[1];
                    st.map_live_pan.set(st.map_pan);
                }
                st.map_drag_last = Some([d.x, d.y]);
            }
            rune::Phase::Up => {
                st.map_drag_last = None;
            }
        });
    }

    /// Pans a non-Primary map view instance `id` by screen delta `[dx, dy]`.
    pub fn map_pan_in(&mut self, id: &ViewId, dx: f32, dy: f32) {
        self.note_views.with_instance_mut(id, |st| {
            st.map_pan[0] += dx;
            st.map_pan[1] += dy;
            st.map_live_pan.set(st.map_pan);
        });
    }

    /// Zooms a non-Primary map view instance `id` around local point `[mx, my]`.
    pub fn map_zoom_in(&mut self, id: &ViewId, factor: f32, mx: f32, my: f32) {
        self.note_views.with_instance_mut(id, |st| {
            let old_z = st.map_zoom;
            let new_z = (old_z * factor).clamp(0.12, 3.0);
            let k = new_z / old_z;
            st.map_pan[0] = mx - (mx - st.map_pan[0]) * k;
            st.map_pan[1] = my - (my - st.map_pan[1]) * k;
            st.map_zoom = new_z;
            st.map_live_pan.set(st.map_pan);
            st.map_live_zoom.set(new_z);
        });
    }

    /// Ensures a live `TextEdit` exists in `self.edits` for `rel`, synced with the vault's text.
    pub fn ensure_edit_for(&mut self, rel: &str) -> &mut rune::TextEdit {
        let cur_text = self.note_text_for(rel).to_string();
        let entry = self.edits.entry(rel.to_string()).or_insert_with(|| rune::TextEdit::new(&cur_text));
        if entry.text != cur_text {
            let a = entry.anchor.min(cur_text.len());
            let f = entry.focus.min(cur_text.len());
            entry.replace_text(cur_text);
            entry.set_selection(a, f);
        }
        entry
    }

    /// Commits a live edit made in `self.edits[rel]` back to the vault (autosave, undo, sync).
    pub fn after_edit_for(&mut self, rel: &str) {
        let Some(text) = self.edits.get(rel).map(|e| e.text.clone()) else { return };
        self.set_text(rel, text);
    }

    /// Toggles subtask expansion inside a non-Primary board view instance `id`.
    pub fn board_toggle_expand_in(&mut self, id: &ViewId, nid: NodeId) {
        self.note_views.with_instance_mut(id, |st| {
            if !st.board_expanded.remove(&nid) {
                st.board_expanded.insert(nid);
            }
        });
    }

    /// Toggles column folding inside a non-Primary board view instance `id`.
    pub fn board_toggle_col_fold_in(&mut self, id: &ViewId, nid: NodeId) {
        self.note_views.with_instance_mut(id, |st| {
            if !st.board_folded_cols.remove(&nid) {
                st.board_folded_cols.insert(nid);
            }
        });
    }

    /// Activates inline WYSIWYM block editing on a non-Primary note view instance.
    pub fn canvas_wysiwym_activate(
        &mut self,
        id: &ViewId,
        rel: &str,
        lines: Range<usize>,
        focus_key: &str,
        tx: &mut rune::Tx,
    ) {
        if self.is_locked(rel) {
            return;
        }
        let full = self.note_text_for(rel);
        let bytes = crate::sheet::line_bytes(full, &lines);
        let slice = full.get(bytes.clone()).unwrap_or("");
        let slice_trimmed = slice.strip_suffix('\n').unwrap_or(slice);
        let mut ed = rune::TextEdit::new(slice_trimmed);
        ed.set_selection(slice_trimmed.len(), slice_trimmed.len());
        self.card_wysiwym_edit = Some((id.clone(), rel.to_string(), lines, ed));
        tx.focus(focus_key.to_string(), false);
    }

    /// Returns the mutable `TextEdit` for the active non-Primary WYSIWYM block.
    pub fn canvas_wysiwym_edit_mut(&mut self, id: &ViewId) -> &mut rune::TextEdit {
        if let Some((ref cur_id, _, _, _)) = self.card_wysiwym_edit
            && cur_id == id
        {
            return &mut self.card_wysiwym_edit.as_mut().unwrap().3;
        }
        self.card_wysiwym_edit = Some((id.clone(), String::new(), 0..0, rune::TextEdit::new("")));
        &mut self.card_wysiwym_edit.as_mut().unwrap().3
    }

    /// Writes edits from the active non-Primary WYSIWYM block back into the real note file.
    pub fn canvas_wysiwym_sync_block(&mut self, id: &ViewId, rel: &str) {
        let Some((cur_id, cur_rel, lines, ed_text)) = self
            .card_wysiwym_edit
            .as_ref()
            .filter(|(cid, _, _, _)| cid == id)
            .map(|(cid, r, l, e)| (cid.clone(), r.clone(), l.clone(), e.text.clone()))
        else {
            return;
        };
        if cur_rel != rel || self.is_locked(rel) {
            return;
        }
        let full = self.note_text_for(rel).to_string();
        let bytes = crate::sheet::line_bytes(&full, &lines);
        let had_nl = full.get(bytes.clone()).is_some_and(|s| s.ends_with('\n'));
        let replacement = if had_nl { format!("{ed_text}\n") } else { ed_text.clone() };
        let new_line_count = ed_text.split('\n').count();
        let new_end = lines.start + new_line_count;
        self.splice_note(rel, bytes, &replacement);
        if let Some((ref cid, _, ref mut cur_lines, _)) = self.card_wysiwym_edit
            && *cid == cur_id
        {
            *cur_lines = lines.start..new_end;
        }
    }

    /// Focuses/selects a lifted target card on the active canvas (wired in Stage 3 & Stage 6).
    pub fn canvas_focus_card(&mut self, _card_id: &str) {}
}
