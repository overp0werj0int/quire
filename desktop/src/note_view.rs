//! Multi-instance live note views (`ViewId`, `ViewLayout`, `NoteViewSpec`, `NoteViewStore`).
//!
//! Decouples Quire's five real views (`Source`, `Edit`, `Preview`, `Map`, `Board`) from "the active
//! note in the main window" so a canvas can mount multiple live views (including two views of the
//! same note in different modes/layouts) with independent scroll, camera, folds, and non-clashing
//! element keys while keeping `ViewId::Primary` 100% identical to existing single-note behaviour.

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;

use rune::Live;

use crate::app::{App, Mode};
use crate::blocks::{self, Doc};
use crate::board;
use crate::board_app::BoardState;
use crate::front_matter::PreviewLayout;
use crate::map::{self, NodeId, Tree};
use crate::map_app::MapState;
use crate::map_fold::Folds;
use crate::map_layout::{self, Laid};
use crate::md;
use crate::reader::Reader;
use crate::writer_app::WriterState;
use crate::wysiwym::WysiwymState;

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

/// Cloneable execution scope captured by view event handlers so `App::in_view` runs the exact
/// existing controller method against the right note, layout, viewport size, and per-view state.
#[derive(Clone, Debug, PartialEq)]
pub enum ViewScope {
    Primary,
    Mounted {
        id: ViewId,
        note: String,
        mode: Mode,
        layout: Option<ViewLayout>,
        size: [f32; 2],
        zoom: f32,
    },
}

impl ViewScope {
    pub fn is_primary(&self) -> bool {
        matches!(self, ViewScope::Primary)
    }

    pub fn view_id(&self) -> &ViewId {
        match self {
            ViewScope::Primary => &ViewId::Primary,
            ViewScope::Mounted { id, .. } => id,
        }
    }

    pub fn key(&self, base: &str) -> String {
        self.view_id().key(base)
    }
}

/// Full independent per-instance state for any non-Primary live note view (canvas card, peek, or
/// open-beside), using the exact same state types as the main window.
#[derive(Default)]
pub struct ViewSlot {
    pub board: BoardState,
    pub map: MapState,
    pub wysiwym: WysiwymState,
    pub reader: Reader,
    pub wstate: WriterState,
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
    /// Effective scale factor of the ancestor canvas (1.0 when unscaled or Primary).
    pub zoom: f32,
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
            zoom: 1.0,
            interactive: false,
            max_level: None,
            only_lines: None,
            lifted_out: Vec::new(),
        }
    }

    pub fn scope(&self) -> ViewScope {
        match &self.id {
            ViewId::Primary => ViewScope::Primary,
            id => ViewScope::Mounted {
                id: id.clone(),
                note: self.note.clone(),
                mode: self.mode,
                layout: self.layout,
                size: self.size,
                zoom: self.zoom.max(0.05),
            },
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

/// Temporary per-instance cache for remaining unmigrated views (removed as Map/Preview/Edit/Source unify).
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
        }
    }
}

/// Shared immutable caches for non-Primary note views.
#[derive(Default)]
pub struct NoteViewStore {
    docs: RefCell<HashMap<String, (u64, Rc<Doc>)>>,
    trees: RefCell<HashMap<(String, Option<map::Layout>), (u64, Rc<Tree>)>>,
    laid: RefCell<HashMap<ViewId, (u64, Rc<Laid>)>>,
    pub instances: RefCell<HashMap<ViewId, CardViewState>>,
}

impl NoteViewStore {
    pub fn clear(&self) {
        self.docs.borrow_mut().clear();
        self.trees.borrow_mut().clear();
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
    /// Returns the `ViewScope` for whichever view is currently executing (`Primary` outside `in_view`).
    pub fn current_view_scope(&self) -> ViewScope {
        match &self.active_view {
            ViewId::Primary => ViewScope::Primary,
            id => ViewScope::Mounted {
                id: id.clone(),
                note: self.active.clone().unwrap_or_default(),
                mode: self.mode,
                layout: self.active_layout_override,
                size: [self.view_w.get(), self.view_h.get()],
                zoom: self.active_view_zoom,
            },
        }
    }

    /// Prefixes element key `base` for the currently executing view (`Primary` returns `base` verbatim).
    pub fn vk(&self, base: &str) -> String {
        self.active_view.key(base)
    }

    /// Returns `tx.focused()` with the currently executing view's prefix stripped (or `None` if focus
    /// belongs to a different view instance).
    pub fn tx_focused_base<'a>(&self, tx: &'a rune::Tx) -> Option<&'a str> {
        let f = tx.focused()?;
        match self.active_view.prefix() {
            None => Some(f),
            Some(ref pre) => f.strip_prefix(pre.as_str()),
        }
    }

    /// Resolves the `BoardState` for `view` (`None` = `Primary`).
    pub fn board_of(&self, view: Option<&NoteViewSpec>) -> &BoardState {
        match view {
            None | Some(NoteViewSpec { id: ViewId::Primary, .. }) => &self.board,
            Some(sp) => self.view_slots.get(&sp.id).map_or(&self.default_view_slot.board, |sl| &sl.board),
        }
    }

    /// Resolves the `MapState` for `view` (`None` = `Primary`).
    pub fn map_of(&self, view: Option<&NoteViewSpec>) -> &MapState {
        match view {
            None | Some(NoteViewSpec { id: ViewId::Primary, .. }) => &self.map,
            Some(sp) => self.view_slots.get(&sp.id).map_or(&self.default_view_slot.map, |sl| &sl.map),
        }
    }

    /// Resolves the `Reader` for `view` (`None` = `Primary`).
    pub fn reader_of(&self, view: Option<&NoteViewSpec>) -> &Reader {
        match view {
            None | Some(NoteViewSpec { id: ViewId::Primary, .. }) => &self.reader,
            Some(sp) => self.view_slots.get(&sp.id).map_or(&self.default_view_slot.reader, |sl| &sl.reader),
        }
    }

    /// Resolves the `WysiwymState` for `view` (`None` = `Primary`).
    pub fn wysiwym_of(&self, view: Option<&NoteViewSpec>) -> &WysiwymState {
        match view {
            None | Some(NoteViewSpec { id: ViewId::Primary, .. }) => &self.wysiwym,
            Some(sp) => self.view_slots.get(&sp.id).map_or(&self.default_view_slot.wysiwym, |sl| &sl.wysiwym),
        }
    }

    /// Resolves the `WriterState` for `view` (`None` = `Primary`).
    pub fn wstate_of(&self, view: Option<&NoteViewSpec>) -> &WriterState {
        match view {
            None | Some(NoteViewSpec { id: ViewId::Primary, .. }) => &self.wstate,
            Some(sp) => self.view_slots.get(&sp.id).map_or(&self.default_view_slot.wstate, |sl| &sl.wstate),
        }
    }

    /// Resolves the note path for `view` (`None` = `Primary` active note).
    pub fn note_of<'a>(&'a self, view: Option<&'a NoteViewSpec>) -> Option<&'a str> {
        match view {
            None | Some(NoteViewSpec { id: ViewId::Primary, .. }) => self.active.as_deref(),
            Some(sp) => Some(sp.note.as_str()),
        }
    }

    /// Resolves the readable plain text for `view` (`None` = `Primary` active text).
    pub fn text_of<'a>(&'a self, view: Option<&'a NoteViewSpec>) -> &'a str {
        match view {
            None | Some(NoteViewSpec { id: ViewId::Primary, .. }) => self.active_text(),
            Some(sp) => self.note_text_for(&sp.note),
        }
    }

    /// Resolves the parsed `blocks::Doc` for `view` (`None` = `Primary` active doc).
    pub fn doc_of(&self, view: Option<&NoteViewSpec>) -> Rc<Doc> {
        match view {
            None | Some(NoteViewSpec { id: ViewId::Primary, .. }) => self.doc(),
            Some(sp) => self.doc_for(&sp.note),
        }
    }

    /// Executes `f(self)` inside `scope`: for `Primary` runs directly; for a mounted view swaps
    /// its full `ViewSlot` (`BoardState`, `MapState`, `WysiwymState`, `Reader`, `WriterState`)
    /// and note/mode/layout/size context in, runs the existing `App` method unchanged, and swaps
    /// everything back.
    pub fn in_view<R>(&mut self, scope: &ViewScope, f: impl FnOnce(&mut Self) -> R) -> R {
        let ViewScope::Mounted { id, note, mode, layout, size, zoom } = scope else {
            return f(self);
        };
        let mut slot = self.view_slots.remove(id).unwrap_or_default();
        std::mem::swap(&mut self.board, &mut slot.board);
        std::mem::swap(&mut self.map, &mut slot.map);
        std::mem::swap(&mut self.wysiwym, &mut slot.wysiwym);
        std::mem::swap(&mut self.reader, &mut slot.reader);
        std::mem::swap(&mut self.wstate, &mut slot.wstate);

        let prev_active = std::mem::replace(&mut self.active, Some(note.clone()));
        let prev_mode = std::mem::replace(&mut self.mode, *mode);
        let prev_view = std::mem::replace(&mut self.active_view, id.clone());
        let prev_layout = std::mem::replace(&mut self.active_layout_override, *layout);
        let prev_zoom = std::mem::replace(&mut self.active_view_zoom, *zoom);
        let prev_vw = self.view_w.replace(size[0]);
        let prev_vh = self.view_h.replace(size[1]);

        let prev_layers_len = self.layers.len();

        let out = f(self);

        let navigated_to = match &self.active {
            Some(cur) if cur != note => Some(cur.clone()),
            _ => None,
        };

        self.view_w.set(prev_vw);
        self.view_h.set(prev_vh);
        self.active_view_zoom = prev_zoom;
        self.active_layout_override = prev_layout;
        self.active_view = prev_view;
        self.mode = prev_mode;
        self.active = prev_active;

        std::mem::swap(&mut self.board, &mut slot.board);
        std::mem::swap(&mut self.map, &mut slot.map);
        std::mem::swap(&mut self.wysiwym, &mut slot.wysiwym);
        std::mem::swap(&mut self.reader, &mut slot.reader);
        std::mem::swap(&mut self.wstate, &mut slot.wstate);
        self.view_slots.insert(id.clone(), slot);

        self.refresh_layers_context_from(prev_layers_len);

        if let Some(target) = navigated_to {
            self.pending_view_nav = Some(target);
        }
        out
    }

    /// Direct mutable access to the Board inline card composer `TextEdit` for `scope`.
    pub fn board_composer_edit_of(&mut self, scope: &ViewScope) -> &mut rune::TextEdit {
        let board = match scope {
            ViewScope::Primary => &mut self.board,
            ViewScope::Mounted { id, .. } => &mut self.view_slots.entry(id.clone()).or_default().board,
        };
        match &mut board.composer {
            Some(c) => &mut c.edit,
            None => &mut board.composer_spare,
        }
    }

    /// Direct mutable access to the Board inline new-column `TextEdit` for `scope`.
    pub fn board_new_column_edit_of(&mut self, scope: &ViewScope) -> &mut rune::TextEdit {
        let board = match scope {
            ViewScope::Primary => &mut self.board,
            ViewScope::Mounted { id, .. } => &mut self.view_slots.entry(id.clone()).or_default().board,
        };
        match &mut board.new_column {
            Some(nc) => &mut nc.edit,
            None => &mut board.new_column_spare,
        }
    }

    /// Ensures every note card on the active canvas has its own dedicated `ViewSlot` in `self.view_slots`.
    pub fn canvas_ensure_view_slots(&mut self) {
        let Some(doc) = self.active_canvas_doc() else { return };
        let ids: Vec<ViewId> = doc
            .nodes
            .iter()
            .filter(|n| n.kind == "file")
            .map(|n| ViewId::Card(n.id.clone()))
            .collect();
        for id in ids {
            self.view_slots.entry(id).or_default();
        }
    }

    /// Ticks active mounted note views on the current canvas (drag settle, glides, radial throw,
    /// inline undo expiry) and applies any deferred cross-note navigation from a clicked link.
    pub fn poll_canvas_views(&mut self, t: f64, tx: &mut rune::Tx) -> bool {
        let mut changed = false;
        if let Some(target) = self.pending_view_nav.take() {
            self.open_file(&target, None, tx);
            changed = true;
        }
        let scopes: Vec<ViewScope> = match self.active_canvas_doc() {
            Some(doc) => {
                let zoom = self.active_canvas_zoom();
                doc.nodes
                    .iter()
                    .filter(|n| n.kind == "file")
                    .filter_map(|n| {
                        let rel = n.file.as_deref()?;
                        if !crate::canvas_app::is_note_path(rel) {
                            return None;
                        }
                        let (mode, layout) = crate::canvas_app::node_view_and_layout(n);
                        Some(ViewScope::Mounted {
                            id: ViewId::Card(n.id.clone()),
                            note: rel.to_string(),
                            mode,
                            layout,
                            size: [n.width as f32, (n.height as f32 - 28.0).max(80.0)],
                            zoom,
                        })
                    })
                    .collect()
            }
            None => Vec::new(),
        };
        for sc in &scopes {
            if let ViewScope::Mounted { mode, .. } = sc {
                match mode {
                    Mode::Board => {
                        changed |= self.in_view(sc, |s| s.poll_board(t, tx));
                    }
                    Mode::Map => {
                        changed |= self.in_view(sc, |s| s.poll_map(t, tx));
                    }
                    _ => {}
                }
            }
        }
        changed
    }

    /// Returns the `ViewScope` for a canvas node id on the active canvas, if it is a live note card.
    pub fn canvas_node_view_scope(&self, node_id: &str) -> Option<ViewScope> {
        let doc = self.active_canvas_doc()?;
        let node = doc.nodes.iter().find(|n| n.id == node_id && n.kind == "file")?;
        let rel = node.file.as_deref()?;
        if !crate::canvas_app::is_note_path(rel) {
            return None;
        }
        let (mode, layout) = crate::canvas_app::node_view_and_layout(node);
        let zoom = self.active_canvas_zoom();
        Some(ViewScope::Mounted {
            id: ViewId::Card(node.id.clone()),
            note: rel.to_string(),
            mode,
            layout,
            size: [node.width as f32, (node.height as f32 - 28.0).max(80.0)],
            zoom,
        })
    }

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
                let pad = 24.0f32.min(size[0] * 0.10).min(size[1] * 0.10);
                let avail_w = (size[0] - 2.0 * pad).max(16.0);
                let avail_h = (size[1] - 2.0 * pad).max(16.0);
                let zoom = ((avail_w / bw).min(avail_h / bh) * 0.92).clamp(0.12, 1.0);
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

    /// Ensures a live `TextEdit` exists in `self.edits` for `rel` (never clobbering in-flight
    /// keystrokes before `on_input_change` commits them via `after_edit_for`).
    pub fn ensure_edit_for(&mut self, rel: &str) -> &mut rune::TextEdit {
        if !self.edits.contains_key(rel) {
            let cur_text = self.note_text_for(rel).to_string();
            self.edits.insert(rel.to_string(), rune::TextEdit::new(&cur_text));
        }
        self.edits.get_mut(rel).expect("inserted above")
    }

    /// Commits a live edit made in `self.edits[rel]` back to the vault (autosave, undo, sync).
    pub fn after_edit_for(&mut self, rel: &str) {
        let Some(text) = self.edits.get(rel).map(|e| e.text.clone()) else { return };
        self.set_text(rel, text);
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

    /// Focuses/selects a lifted target card on the active canvas.
    pub fn canvas_focus_card(&mut self, card_id: &str) {
        self.canvas_focus_card_impl(card_id);
    }
}
