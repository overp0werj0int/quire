//! Vault attachments gallery model: scanning `attachments/`, indexing note backlinks,
//! filtering, sorting, middle-elision, and Gallery Tab state (`P-ATT-01`).
//!
//! Pure Layer 0 / state module with zero `crate::ui::` imports so `arch_tests` lower-triangular
//! boundaries stay intact and follow-up cards (`P-ATT-02` inspector backlinks/dimensions,
//! `P-ATT-03` unlinked badge/cleanup) can build directly on [`AttachmentItem`] and
//! [`AttachmentsInventory`].

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::rc::Rc;

use rune::{Key, KeyEvent, Mods, Tx};

use crate::app::{App, Screen, TabKind};
use crate::images::ATTACHMENTS;
use crate::md;
use crate::vault::Op;

/// Canonical tab identifier for the vault's Attachments Gallery Tab in `App::tabs` and `Session`.
pub const ATTACHMENTS_TAB: &str = "attachments/";

/// Active filter pill in the Gallery Tab top bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AttachmentFilter {
    #[default]
    All,
    Images,
    Files,
    Unlinked,
}

impl AttachmentFilter {
    pub const fn key(self) -> &'static str {
        match self {
            AttachmentFilter::All => "att-filter-all",
            AttachmentFilter::Images => "att-filter-images",
            AttachmentFilter::Files => "att-filter-files",
            AttachmentFilter::Unlinked => "att-filter-unlinked",
        }
    }
}

/// Active sort pill in the Gallery Tab top bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AttachmentSort {
    #[default]
    Name,
    Modified,
    Size,
}

impl AttachmentSort {
    pub const fn key(self) -> &'static str {
        match self {
            AttachmentSort::Name => "att-sort-name",
            AttachmentSort::Modified => "att-sort-modified",
            AttachmentSort::Size => "att-sort-size",
        }
    }
}

/// Raw on-disk metadata for one file under `attachments/`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScannedAttachment {
    /// Vault-relative path, `/`-separated (e.g. `"attachments/photo.png"`).
    pub rel: String,
    /// Path relative to `attachments/` (filename for top-level files).
    pub name: String,
    /// Lowercased file extension without leading dot, or empty string.
    pub ext: String,
    /// Whether `md::is_image(&rel)` holds.
    pub is_image: bool,
    /// Size in bytes.
    pub size: u64,
    /// Last modification timestamp in nanoseconds since UNIX_EPOCH.
    pub modified_ns: u128,
}

/// One attachment item enriched with its linking notes across the vault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttachmentItem {
    /// Vault-relative path, `/`-separated (e.g. `"attachments/photo.png"`).
    pub rel: String,
    /// Display name relative to `attachments/` (filename for top-level files).
    pub name: String,
    /// Lowercased extension without leading dot, or empty string.
    pub ext: String,
    /// Whether this file is a supported raster/vector image.
    pub is_image: bool,
    /// Size in bytes.
    pub size: u64,
    /// Last modification timestamp in nanoseconds since UNIX_EPOCH.
    pub modified_ns: u128,
    /// Vault-relative paths of unlocked notes linking to or embedding this file, sorted cleanly.
    pub linked_notes: Vec<String>,
}

impl AttachmentItem {
    pub fn from_scanned(s: &ScannedAttachment, linked_notes: Vec<String>) -> Self {
        Self {
            rel: s.rel.clone(),
            name: s.name.clone(),
            ext: s.ext.clone(),
            is_image: s.is_image,
            size: s.size,
            modified_ns: s.modified_ns,
            linked_notes,
        }
    }

    pub fn is_unlinked(&self) -> bool {
        self.linked_notes.is_empty()
    }
}

/// Complete cached attachment inventory for the open vault.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AttachmentsInventory {
    pub items: Vec<AttachmentItem>,
    pub unlinked_count: usize,
    pub total_bytes: u64,
}

impl AttachmentsInventory {
    pub fn from_items(items: Vec<AttachmentItem>) -> Self {
        let unlinked_count = items.iter().filter(|i| i.is_unlinked()).count();
        let total_bytes = items.iter().map(|i| i.size).sum();
        Self { items, unlinked_count, total_bytes }
    }
}

/// Persistent Gallery Tab UI and cache state stored on `App`.
pub struct AttachmentsState {
    pub filter: AttachmentFilter,
    pub sort: AttachmentSort,
    /// Selected attachment by vault-relative path (`"attachments/..."`).
    pub selected: Option<String>,
    /// Most recent responsive grid column count written by `ui::attachments::gallery`.
    pub grid_cols: Cell<usize>,
    /// Monotonic counter bumped whenever files inside `attachments/` change on disk or via UI.
    pub scan_gen: u64,
    /// Last pointer click `(rel, app_time)` for double-click activation.
    pub last_click: Option<(String, f64)>,
    /// Cached raw directory scan keyed by `(vault_id, scan_gen)`.
    raw_cache: RefCell<Option<(u64, u64, Vec<ScannedAttachment>)>>,
    /// Cached full inventory with backlinks keyed by `(vault_id, vault_writes, scan_gen)`.
    inv_cache: RefCell<Option<(u64, u64, u64, Rc<AttachmentsInventory>)>>,
}

impl Default for AttachmentsState {
    fn default() -> Self {
        Self {
            filter: AttachmentFilter::All,
            sort: AttachmentSort::Name,
            selected: None,
            grid_cols: Cell::new(1),
            scan_gen: 0,
            last_click: None,
            raw_cache: RefCell::new(None),
            inv_cache: RefCell::new(None),
        }
    }
}

impl AttachmentsState {
    /// Clears selection and caches when switching vaults.
    pub fn reset(&mut self) {
        self.filter = AttachmentFilter::All;
        self.sort = AttachmentSort::Name;
        self.selected = None;
        self.last_click = None;
        self.scan_gen = self.scan_gen.wrapping_add(1);
        *self.raw_cache.borrow_mut() = None;
        *self.inv_cache.borrow_mut() = None;
    }

    /// Marks the on-disk `attachments/` listing stale so the next access rescans it.
    pub fn invalidate(&mut self) {
        self.scan_gen = self.scan_gen.wrapping_add(1);
        *self.raw_cache.borrow_mut() = None;
        *self.inv_cache.borrow_mut() = None;
    }

    /// Optimistically removes `rel` from cached lists so UI updates immediately while `Writer`
    /// moves the file to `.trash/` off the UI thread.
    pub fn optimistic_remove(&mut self, vault_id: u64, rel: &str) {
        self.scan_gen = self.scan_gen.wrapping_add(1);
        if let Some((vid, rev, list)) = self.raw_cache.borrow_mut().as_mut()
            && *vid == vault_id
        {
            list.retain(|x| x.rel != rel);
            *rev = self.scan_gen;
        }
        *self.inv_cache.borrow_mut() = None;
    }

    /// Optimistically re-inserts a restored attachment while `Writer` executes `Op::Restore`.
    pub fn optimistic_restore(&mut self, vault_id: u64, item: &AttachmentItem) {
        self.scan_gen = self.scan_gen.wrapping_add(1);
        if let Some((vid, rev, list)) = self.raw_cache.borrow_mut().as_mut()
            && *vid == vault_id
        {
            if !list.iter().any(|x| x.rel == item.rel) {
                list.push(ScannedAttachment {
                    rel: item.rel.clone(),
                    name: item.name.clone(),
                    ext: item.ext.clone(),
                    is_image: item.is_image,
                    size: item.size,
                    modified_ns: item.modified_ns,
                });
            }
            *rev = self.scan_gen;
        }
        *self.inv_cache.borrow_mut() = None;
    }

    /// Returns the cached attachment inventory (scanning disk only when `vault_id` or `scan_gen`
    /// changes, and recomputing backlinks only when `vault_writes` changes).
    pub fn inventory(&self, vault: &crate::vault::Vault) -> Rc<AttachmentsInventory> {
        let vid = vault.id();
        let writes = vault.writes();
        let rev = self.scan_gen;
        if let Some((cv, cw, cg, ref inv)) = *self.inv_cache.borrow()
            && cv == vid
            && cw == writes
            && cg == rev
        {
            return inv.clone();
        }
        let scanned = {
            let mut raw = self.raw_cache.borrow_mut();
            let fresh = raw.as_ref().is_some_and(|(cv, cg, _)| *cv == vid && *cg == rev);
            if !fresh {
                let list = scan_attachments_dir(&vault.path);
                *raw = Some((vid, rev, list));
            }
            raw.as_ref().map(|(_, _, l)| l.clone()).unwrap_or_default()
        };
        let backlinks = compute_backlinks(&scanned, vault.files());
        let items: Vec<AttachmentItem> = scanned
            .iter()
            .map(|s| {
                let linked = backlinks.get(&s.rel).cloned().unwrap_or_default();
                AttachmentItem::from_scanned(s, linked)
            })
            .collect();
        let inv = Rc::new(AttachmentsInventory::from_items(items));
        *self.inv_cache.borrow_mut() = Some((vid, writes, rev, inv.clone()));
        inv
    }
}

/// Scans `<vault_root>/attachments/` recursively for non-hidden regular files.
pub fn scan_attachments_dir(root: &Path) -> Vec<ScannedAttachment> {
    let base = root.join(ATTACHMENTS);
    if !base.is_dir() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut stack = vec![(base, String::new())];
    while let Some((dir, sub)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for entry in rd.flatten() {
            let fname = entry.file_name().to_string_lossy().into_owned();
            if fname.starts_with('.') || fname == "node_modules" {
                continue;
            }
            let Ok(ft) = entry.file_type() else { continue };
            let name = if sub.is_empty() { fname.clone() } else { format!("{sub}/{fname}") };
            if ft.is_dir() {
                stack.push((entry.path(), name));
            } else if ft.is_file() {
                let rel = format!("{ATTACHMENTS}/{name}");
                let ext = fname
                    .rsplit_once('.')
                    .map(|(_, e)| e.to_ascii_lowercase())
                    .unwrap_or_default();
                let meta = entry.metadata().ok();
                let size = meta.as_ref().map_or(0, std::fs::Metadata::len);
                let modified_ns = meta
                    .as_ref()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_nanos());
                out.push(ScannedAttachment {
                    is_image: md::is_image(&rel),
                    rel,
                    name,
                    ext,
                    size,
                    modified_ns,
                });
            }
        }
    }
    out.sort_by(|a, b| a.rel.to_lowercase().cmp(&b.rel.to_lowercase()).then_with(|| a.rel.cmp(&b.rel)));
    out
}

/// Computes `attachment_rel -> sorted unique note paths` for all unlocked notes in `files`.
pub fn compute_backlinks(
    items: &[ScannedAttachment],
    files: &BTreeMap<String, String>,
) -> HashMap<String, Vec<String>> {
    if items.is_empty() || files.is_empty() {
        return HashMap::new();
    }
    // Lowercased exact vault-relative path -> canonical `rel`.
    let mut by_rel: HashMap<String, &str> = HashMap::with_capacity(items.len());
    // Lowercased basename -> canonical `rel` list (for `![[name.png]]` wiki embeds).
    let mut by_base: HashMap<String, Vec<&str>> = HashMap::with_capacity(items.len());
    for it in items {
        by_rel.insert(it.rel.to_lowercase(), it.rel.as_str());
        let base = it.rel.rsplit('/').next().unwrap_or(&it.rel).to_lowercase();
        by_base.entry(base).or_default().push(it.rel.as_str());
    }

    let mut sets: HashMap<&str, BTreeSet<&str>> = HashMap::new();
    for (note_path, text) in files {
        if crate::lock::is_locked(text) {
            continue;
        }
        let note_dir = md::dir(note_path);
        let mut fence = false;
        for line in text.split('\n') {
            if line.trim_start().starts_with("```") {
                fence = !fence;
                continue;
            }
            if fence {
                continue;
            }
            // 1. Wiki embeds & links: `![[target|alias]]` or `[[target|alias]]`
            for inner in md::wiki_links(line) {
                let (raw_target, _) = md::wiki_parts(inner);
                let target = raw_target.trim().replace('\\', "/");
                if target.is_empty() {
                    continue;
                }
                let low = target.to_lowercase();
                if let Some(&rel) = by_rel.get(&low) {
                    sets.entry(rel).or_default().insert(note_path.as_str());
                    continue;
                }
                if let Some(resolved) = md::resolve(note_dir, &target)
                    && let Some(&rel) = by_rel.get(&resolved.to_lowercase())
                {
                    sets.entry(rel).or_default().insert(note_path.as_str());
                    continue;
                }
                let base = low.rsplit('/').next().unwrap_or(&low);
                if let Some(rels) = by_base.get(base) {
                    for &rel in rels {
                        sets.entry(rel).or_default().insert(note_path.as_str());
                    }
                }
            }
            // 2. Markdown images & links: `![alt](target)` and `[label](target)`
            for raw in markdown_link_targets(line) {
                let decoded = md::image_src(&raw);
                let clean = decoded.split('#').next().unwrap_or(&decoded).split('?').next().unwrap_or(&decoded).trim();
                if clean.is_empty()
                    || clean.starts_with("http://")
                    || clean.starts_with("https://")
                    || clean.starts_with("mailto:")
                    || clean.starts_with("data:")
                {
                    continue;
                }
                let norm = clean.replace('\\', "/");
                let mut matched = false;
                for base_dir in [note_dir, ""] {
                    if let Some(resolved) = md::resolve(base_dir, &norm)
                        && let Some(&rel) = by_rel.get(&resolved.to_lowercase())
                    {
                        sets.entry(rel).or_default().insert(note_path.as_str());
                        matched = true;
                        break;
                    }
                }
                if !matched && let Some(&rel) = by_rel.get(&norm.to_lowercase()) {
                    sets.entry(rel).or_default().insert(note_path.as_str());
                }
            }
        }
    }

    sets.into_iter()
        .map(|(rel, notes)| {
            let mut list: Vec<String> = notes.into_iter().map(str::to_string).collect();
            list.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b)));
            (rel.to_string(), list)
        })
        .collect()
}

/// Extracts raw targets from `](...)` Markdown links/images in a single line, supporting
/// `<angle bracket>` destinations and balanced parentheses.
fn markdown_link_targets(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = line.as_bytes();
    let mut i = 0;
    while i + 2 < bytes.len() {
        if bytes[i] == b']' && bytes[i + 1] == b'(' {
            let start = i + 2;
            let mut j = start;
            if bytes.get(j) == Some(&b'<') {
                j += 1;
                while j < bytes.len() && bytes[j] != b'>' && bytes[j] != b'\n' {
                    j += 1;
                }
                if bytes.get(j) == Some(&b'>') {
                    let end_angle = j + 1;
                    while j < bytes.len() && bytes[j] != b')' {
                        j += 1;
                    }
                    if bytes.get(j) == Some(&b')') {
                        out.push(line[start..end_angle].to_string());
                        i = j + 1;
                        continue;
                    }
                }
            } else {
                let mut depth = 1usize;
                while j < bytes.len() && depth > 0 {
                    match bytes[j] {
                        b'(' => depth += 1,
                        b')' => depth -= 1,
                        b'\\' if j + 1 < bytes.len() => j += 1,
                        _ => {}
                    }
                    if depth > 0 {
                        j += 1;
                    }
                }
                if depth == 0 && j > start {
                    out.push(line[start..j].to_string());
                    i = j + 1;
                    continue;
                }
            }
        }
        i += 1;
    }
    out
}

/// Filters and sorts `items` according to the active Gallery Tab filter and sort order.
pub fn filter_and_sort(
    items: &[AttachmentItem],
    filter: AttachmentFilter,
    sort: AttachmentSort,
) -> Vec<AttachmentItem> {
    let mut out: Vec<AttachmentItem> = items
        .iter()
        .filter(|it| match filter {
            AttachmentFilter::All => true,
            AttachmentFilter::Images => it.is_image,
            AttachmentFilter::Files => !it.is_image,
            AttachmentFilter::Unlinked => it.is_unlinked(),
        })
        .cloned()
        .collect();
    let by_name = |a: &AttachmentItem, b: &AttachmentItem| {
        a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.rel.cmp(&b.rel))
    };
    match sort {
        AttachmentSort::Name => out.sort_by(by_name),
        AttachmentSort::Modified => out.sort_by(|a, b| b.modified_ns.cmp(&a.modified_ns).then_with(|| by_name(a, b))),
        AttachmentSort::Size => out.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| by_name(a, b))),
    }
    out
}

/// Human-readable file size (`512 B`, `1.2 KB`, `48 KB`, `1.2 MB`, `214 MB`, `1.5 GB`).
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if b < 10.0 * KB {
        format!("{:.1} KB", b / KB)
    } else if b < MB {
        format!("{:.0} KB", b / KB)
    } else if b < 10.0 * MB {
        format!("{:.1} MB", b / MB)
    } else if b < GB {
        format!("{:.0} MB", b / MB)
    } else {
        format!("{:.1} GB", b / GB)
    }
}

/// Right-aligned top-bar tabular summary (`128 items · 214 MB`).
pub fn format_summary(count: usize, total_bytes: u64) -> String {
    let noun = if count == 1 { "item" } else { "items" };
    format!("{count} {noun} · {}", format_bytes(total_bytes))
}

/// Per-tile metadata caption (`1.2 MB · 3 notes`, `420 KB · 1 note`, `12 KB · Unlinked`).
pub fn format_item_meta(item: &AttachmentItem) -> String {
    let size = format_bytes(item.size);
    match item.linked_notes.len() {
        0 => format!("{size} · Unlinked"),
        1 => format!("{size} · 1 note"),
        n => format!("{size} · {n} notes"),
    }
}

/// Relative Markdown link copied on `Ctrl+C` (`![alt](attachments/foo.png)` for images,
/// `[name](attachments/foo.pdf)` for non-image files).
pub fn markdown_link(item: &AttachmentItem) -> String {
    let file = item.rel.rsplit('/').next().unwrap_or(&item.rel);
    let path = md::link_path(&item.rel);
    if item.is_image {
        let alt = file.rsplit_once('.').map_or(file, |(b, _)| b);
        format!("![{}]({})", alt.replace(['[', ']'], ""), path)
    } else {
        format!("[{}]({})", file.replace(['[', ']'], ""), path)
    }
}

/// Middle-elides `name` to fit within `max_w`, preserving the file extension and a short stem tail
/// (e.g. `subscription-prorati…test.png`).
pub fn elide_middle(name: &str, max_w: f32, measure: impl Fn(&str) -> f32) -> String {
    if max_w <= 0.0 || measure(name) <= max_w {
        return name.to_string();
    }
    let display = name.rsplit('/').next().unwrap_or(name);
    if measure(display) <= max_w {
        return display.to_string();
    }

    // Split stem and `.ext` when there is a reasonable extension.
    let (stem, dot_ext) = match display.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() && !e.is_empty() && e.chars().count() <= 10 => (s, format!(".{e}")),
        _ => (display, String::new()),
    };
    let stem_chars: Vec<char> = stem.chars().collect();

    if !dot_ext.is_empty() {
        // Keep up to 4 trailing chars of the stem right before `.ext` (like `…test.png`) when room allows.
        let max_tail = if stem_chars.len() >= 6 { 4.min(stem_chars.len() / 3) } else { 0 };
        for tail_len in (0..=max_tail).rev() {
            let tail_stem: String = stem_chars[stem_chars.len() - tail_len..].iter().collect();
            let suffix = format!("{tail_stem}{dot_ext}");
            let avail_stem = stem_chars.len().saturating_sub(tail_len);
            if measure(&format!("…{suffix}")) > max_w {
                continue;
            }
            for pre_len in (1..=avail_stem).rev() {
                let pre: String = stem_chars[..pre_len].iter().collect();
                let cand = format!("{pre}…{suffix}");
                if measure(&cand) <= max_w {
                    return cand;
                }
            }
            return format!("…{suffix}");
        }
    }

    // Fallback (no extension or extension itself exceeds max_w): balanced middle cut.
    let all: Vec<char> = display.chars().collect();
    for keep in (2..all.len()).rev() {
        let right = (keep / 3).max(1);
        let left = keep - right;
        let pre: String = all[..left].iter().collect();
        let suf: String = all[all.len() - right..].iter().collect();
        let cand = format!("{pre}…{suf}");
        if measure(&cand) <= max_w {
            return cand;
        }
    }
    "…".to_string()
}

/// Computes the responsive gallery column count for available viewport width `avail_w`.
pub fn grid_cols(avail_w: f32, pad: f32, tile_w: f32, gap: f32) -> usize {
    let inner = (avail_w - 2.0 * pad).max(tile_w);
    ((inner + gap) / (tile_w + gap)).floor().max(1.0) as usize
}

/// Computes the next selected index for an arrow move inside a `cols`-column grid of `len` items.
pub fn grid_step(cur: Option<usize>, len: usize, cols: usize, dx: isize, dy: isize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let cols = cols.max(1);
    let Some(i) = cur.filter(|&i| i < len) else {
        return Some(0);
    };
    let next = if dx < 0 {
        i.saturating_sub((-dx) as usize)
    } else if dx > 0 {
        (i + dx as usize).min(len - 1)
    } else if dy < 0 {
        if i >= cols { i - cols } else { i }
    } else if dy > 0 {
        if i + cols < len {
            i + cols
        } else {
            let last_row_start = ((len - 1) / cols) * cols;
            if i < last_row_start { len - 1 } else { i }
        }
    } else {
        i
    };
    Some(next)
}

/// Stable element key for an attachment tile in the Gallery Tab grid.
pub fn tile_key(rel: &str) -> String {
    format!("att-tile:{}", rel.replace('/', "|"))
}

/// Stable element key for an attachment thumbnail frame in the Gallery Tab grid.
pub fn thumb_key(rel: &str) -> String {
    format!("att-thumb:{}", rel.replace('/', "|"))
}

/// Double-click threshold in seconds for gallery tile pointer activation.
const DOUBLE_CLICK_SECS: f64 = 0.38;

impl App {
    /// Returns the kind of the active workspace tab, if any.
    pub fn active_tab_kind(&self) -> Option<TabKind> {
        if self.screen != Screen::Vault {
            return None;
        }
        let a = self.active.as_deref()?;
        if a == ATTACHMENTS_TAB {
            Some(TabKind::Attachments)
        } else if self.files().contains_key(a) {
            Some(TabKind::Note(a.to_string()))
        } else {
            None
        }
    }

    /// True when the active tab is a Markdown note in the open vault.
    pub fn has_active_note(&self) -> bool {
        matches!(self.active_tab_kind(), Some(TabKind::Note(_)))
    }

    /// True when the live Attachments Gallery Tab (`TabKind::Attachments`) is active.
    pub fn is_attachments_tab(&self) -> bool {
        matches!(self.active_tab_kind(), Some(TabKind::Attachments))
    }

    /// True when the open Folder-mode vault has an `attachments/` folder.
    pub fn has_attachments_folder(&self) -> bool {
        let Some(v) = &self.vault else { return false };
        v.scope == crate::vault::Scope::Folder
            && (v.folders.iter().any(|f| f == ATTACHMENTS) || v.path.join(ATTACHMENTS).is_dir())
    }

    /// Ensures `"attachments"` is listed in `vault.folders` and invalidates the gallery cache
    /// after inserting or pasting an image into `attachments/`.
    pub(crate) fn ensure_attachments_folder_listed(&mut self) {
        if let Some(v) = &mut self.vault
            && v.scope == crate::vault::Scope::Folder
            && !v.folders.iter().any(|f| f == ATTACHMENTS)
        {
            v.folders.push(ATTACHMENTS.to_string());
            v.folders.sort();
        }
        self.invalidate_attachments();
    }

    /// Marks the cached `attachments/` listing stale so the next view rescans disk.
    pub fn invalidate_attachments(&mut self) {
        self.attachments.invalidate();
    }

    /// Returns the cached attachment inventory for the open vault.
    pub fn attachments_inventory(&self) -> Rc<AttachmentsInventory> {
        match &self.vault {
            Some(v) if v.scope == crate::vault::Scope::Folder => self.attachments.inventory(v),
            _ => Rc::new(AttachmentsInventory::default()),
        }
    }

    /// Returns the currently visible (filtered and sorted) attachments for the Gallery Tab.
    pub fn attachments_visible(&self) -> Vec<AttachmentItem> {
        let inv = self.attachments_inventory();
        filter_and_sort(&inv.items, self.attachments.filter, self.attachments.sort)
    }

    /// Ensures selection points to a valid visible item (falling back to the first visible item
    /// when non-empty).
    pub(crate) fn attachments_sync_selection(&mut self) {
        let vis = self.attachments_visible();
        let keep = self
            .attachments
            .selected
            .as_deref()
            .is_some_and(|sel| vis.iter().any(|i| i.rel == sel));
        if !keep {
            self.attachments.selected = vis.first().map(|i| i.rel.clone());
        }
    }

    /// Opens or focuses the live Attachments Gallery Tab (`TabKind::Attachments`).
    pub fn open_attachments(&mut self, tx: &mut Tx) {
        if self.refuse_in_note_mode() || self.vault.is_none() {
            return;
        }
        let old_idx = self.active.as_ref().and_then(|a| self.tabs.iter().position(|t| t == a));
        if !self.tabs.iter().any(|t| t == ATTACHMENTS_TAB) {
            self.tabs.push(ATTACHMENTS_TAB.to_string());
            self.reorder = None;
        }
        let new_idx = self.tabs.iter().position(|t| t == ATTACHMENTS_TAB);
        let changed = self.active.as_deref() != Some(ATTACHMENTS_TAB);
        self.active = Some(ATTACHMENTS_TAB.to_string());
        if changed {
            self.conflict_diff = None;
            self.cancel_unlock_job();
            self.hide_find(tx);
            self.focus = false;
            let dir = match (old_idx, new_idx) {
                (Some(a), Some(b)) if b < a => -1,
                (Some(_), _) => 1,
                (None, _) => 0,
            };
            self.bump_tab(dir);
        }
        self.renaming = None;
        self.invalidate_attachments();
        self.attachments_sync_selection();
        self.keys_to_note(tx);
        self.persist_later();
    }

    /// Switches the Gallery Tab's active filter (`All`, `Images`, `Files`, `Unlinked`).
    pub fn set_attachment_filter(&mut self, filter: AttachmentFilter) {
        if self.attachments.filter != filter {
            self.attachments.filter = filter;
            self.attachments_sync_selection();
        }
    }

    /// Switches the Gallery Tab's active sort order (`Name`, `Modified`, `Size`).
    pub fn set_attachment_sort(&mut self, sort: AttachmentSort) {
        if self.attachments.sort != sort {
            self.attachments.sort = sort;
            self.attachments_sync_selection();
        }
    }

    /// Selects a gallery tile by pointer click; a second click within `DOUBLE_CLICK_SECS` opens
    /// the shared Lightbox for images (or jumps to the primary linking note for files).
    pub fn attachments_select(&mut self, rel: &str, tx: &mut Tx) {
        let now = self.now.get();
        let dbl = self
            .attachments
            .last_click
            .as_ref()
            .is_some_and(|(prev, at)| prev == rel && now - *at <= DOUBLE_CLICK_SECS);
        self.attachments.selected = Some(rel.to_string());
        self.keys_to_note(tx);
        if dbl {
            self.attachments.last_click = None;
            let item = self.attachments_visible().into_iter().find(|i| i.rel == rel);
            if let Some(it) = item {
                if it.is_image {
                    self.attachments_open_lightbox(tx);
                } else {
                    self.attachments_jump_primary_note(tx);
                }
            }
        } else {
            self.attachments.last_click = Some((rel.to_string(), now));
        }
    }

    /// Returns the currently selected visible attachment (defaulting to the first visible item).
    fn selected_attachment(&self, vis: &[AttachmentItem]) -> Option<(usize, AttachmentItem)> {
        if vis.is_empty() {
            return None;
        }
        let idx = self
            .attachments
            .selected
            .as_deref()
            .and_then(|sel| vis.iter().position(|i| i.rel == sel))
            .unwrap_or(0);
        Some((idx, vis[idx].clone()))
    }

    /// Moves selection by `(dx, dy)` inside the responsive gallery grid and scrolls into view.
    pub fn attachments_step(&mut self, dx: isize, dy: isize, tx: &mut Tx) {
        let vis = self.attachments_visible();
        if vis.is_empty() {
            self.attachments.selected = None;
            return;
        }
        let cur = self
            .attachments
            .selected
            .as_deref()
            .and_then(|sel| vis.iter().position(|i| i.rel == sel));
        let cols = self.attachments.grid_cols.get().max(1);
        if let Some(next) = grid_step(cur, vis.len(), cols, dx, dy) {
            let rel = vis[next].rel.clone();
            self.attachments.selected = Some(rel.clone());
            tx.scroll_into_view_in("attachments-scroll", tile_key(&rel));
        }
    }

    /// Jumps selection to the first (`end = false`) or last (`end = true`) visible tile.
    pub fn attachments_home_end(&mut self, end: bool, tx: &mut Tx) {
        let vis = self.attachments_visible();
        let target = if end { vis.last() } else { vis.first() };
        if let Some(item) = target {
            let rel = item.rel.clone();
            self.attachments.selected = Some(rel.clone());
            tx.scroll_into_view_in("attachments-scroll", tile_key(&rel));
        }
    }

    /// `Space` in the Gallery Tab: opens the shared Lightbox (`MiniCard`) on the selected image,
    /// stepping across all visible images in the current gallery view.
    pub fn attachments_open_lightbox(&mut self, tx: &mut Tx) {
        let vis = self.attachments_visible();
        let Some((_, item)) = self.selected_attachment(&vis) else { return };
        if !item.is_image {
            self.toast("Lightbox preview is available for images", tx);
            return;
        }
        let images: Vec<md::Img> = vis
            .iter()
            .filter(|i| i.is_image)
            .map(|i| md::Img { alt: i.name.clone(), src: i.rel.clone(), embed: false })
            .collect();
        let idx = images.iter().position(|im| im.src == item.rel).unwrap_or(0);
        self.open_image_lightbox(images, idx, 0..0, tx);
    }

    /// `Enter` in the Gallery Tab: jumps to the primary linking note of the selected attachment.
    pub fn attachments_jump_primary_note(&mut self, tx: &mut Tx) {
        let vis = self.attachments_visible();
        let Some((_, item)) = self.selected_attachment(&vis) else { return };
        if let Some(note) = item.linked_notes.first() {
            self.open_file(note, None, tx);
            self.keys_to_note(tx);
        } else {
            self.toast("Not linked in any note", tx);
        }
    }

    /// `Ctrl+C` in the Gallery Tab: copies the relative Markdown link for the selected attachment.
    pub fn attachments_copy_link(&mut self, tx: &mut Tx) {
        let vis = self.attachments_visible();
        let Some((_, item)) = self.selected_attachment(&vis) else { return };
        let link = markdown_link(&item);
        tx.copy(link);
        self.toast("Copied Markdown link", tx);
    }

    /// `Delete` / `Backspace` in the Gallery Tab: moves the selected attachment to `.trash/` via
    /// the background `Writer` thread and records a 6-second Undo toast entry.
    pub fn attachments_delete_selected(&mut self, tx: &mut Tx) {
        if self.refuse_in_note_mode() {
            return;
        }
        let vis = self.attachments_visible();
        let Some((idx, item)) = self.selected_attachment(&vis) else { return };
        let Some((root, vid)) = self.vault.as_ref().map(|v| (v.path.clone(), v.id())) else { return };
        let next_rel = if idx + 1 < vis.len() {
            Some(vis[idx + 1].rel.clone())
        } else if idx > 0 {
            Some(vis[idx - 1].rel.clone())
        } else {
            None
        };
        let rel = item.rel.clone();
        self.writer.send(Op::Delete { root, rel: rel.clone() });
        self.attachments.optimistic_remove(vid, &rel);
        self.attachments.selected = next_rel;
        self.images.forget_index();
        self.deleted = Some(crate::folders::Deleted::for_attachment(item, self.now.get()));
        self.refresh_trash();
        self.sync_after_save();
        let _ = tx;
    }

    /// Keyboard handler for the live Attachments Gallery Tab when keyboard focus rests on the
    /// gallery (`focus::NOTE`).
    pub(crate) fn attachments_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let m = ev.mods;
        let plain = m == Mods::default();
        let cmd_only = (m.cmd || m.ctrl) && !m.alt && !m.shift && !m.logo;
        if cmd_only {
            let is_copy = matches!(&ev.key, Key::Command(c) if c.eq_ignore_ascii_case(&'c'))
                || matches!(&ev.key, Key::Text(t) if t.eq_ignore_ascii_case("c"));
            if is_copy {
                self.attachments_copy_link(tx);
                return true;
            }
            return false;
        }
        if !plain {
            return false;
        }
        match &ev.key {
            Key::Left => {
                self.attachments_step(-1, 0, tx);
                true
            }
            Key::Right => {
                self.attachments_step(1, 0, tx);
                true
            }
            Key::Up => {
                self.attachments_step(0, -1, tx);
                true
            }
            Key::Down => {
                self.attachments_step(0, 1, tx);
                true
            }
            Key::Home => {
                self.attachments_home_end(false, tx);
                true
            }
            Key::End => {
                self.attachments_home_end(true, tx);
                true
            }
            Key::Text(t) if t == " " => {
                self.attachments_open_lightbox(tx);
                true
            }
            Key::Enter => {
                self.attachments_jump_primary_note(tx);
                true
            }
            Key::Delete | Key::Backspace => {
                self.attachments_delete_selected(tx);
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(name: &str, is_image: bool, size: u64, modified_ns: u128, linked: &[&str]) -> AttachmentItem {
        let rel = format!("attachments/{name}");
        let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
        AttachmentItem {
            rel,
            name: name.to_string(),
            ext,
            is_image,
            size,
            modified_ns,
            linked_notes: linked.iter().map(|s| (*s).to_string()).collect(),
        }
    }

    #[test]
    fn elide_middle_preserves_extension_and_tail() {
        let mono = |s: &str| s.chars().count() as f32 * 7.0;
        assert_eq!(elide_middle("short.png", 160.0, mono), "short.png");
        let long = "subscription-proration-integration-test.png";
        let out = elide_middle(long, 160.0, mono);
        assert!(mono(&out) <= 160.0, "elided {out:?} exceeds 160 pt");
        assert!(out.starts_with("subscription-"), "keeps prefix: {out:?}");
        assert!(out.contains('…'), "has ellipsis: {out:?}");
        assert!(out.ends_with("test.png"), "preserves tail + extension: {out:?}");
    }

    #[test]
    fn format_bytes_and_summary_match_spec_examples() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_bytes(48 * 1024), "48 KB");
        assert_eq!(format_bytes((1.2 * 1024.0 * 1024.0) as u64), "1.2 MB");
        assert_eq!(format_bytes(214 * 1024 * 1024), "214 MB");
        assert_eq!(format_summary(128, 214 * 1024 * 1024), "128 items · 214 MB");
        assert_eq!(format_summary(1, 2048), "1 item · 2.0 KB");
    }

    #[test]
    fn filter_and_sort_orders_all_modes_deterministically() {
        let items = vec![
            mk("zeta.png", true, 500, 100, &["Note.md"]),
            mk("alpha.pdf", false, 5000, 300, &[]),
            mk("beta.jpg", true, 2000, 200, &["A.md", "B.md"]),
        ];

        let by_name = filter_and_sort(&items, AttachmentFilter::All, AttachmentSort::Name);
        assert_eq!(by_name.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), vec!["alpha.pdf", "beta.jpg", "zeta.png"]);

        let by_mod = filter_and_sort(&items, AttachmentFilter::All, AttachmentSort::Modified);
        assert_eq!(by_mod.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), vec!["alpha.pdf", "beta.jpg", "zeta.png"]);

        let by_size = filter_and_sort(&items, AttachmentFilter::All, AttachmentSort::Size);
        assert_eq!(by_size.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), vec!["alpha.pdf", "beta.jpg", "zeta.png"]);

        let imgs = filter_and_sort(&items, AttachmentFilter::Images, AttachmentSort::Size);
        assert_eq!(imgs.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), vec!["beta.jpg", "zeta.png"]);

        let files = filter_and_sort(&items, AttachmentFilter::Files, AttachmentSort::Name);
        assert_eq!(files.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), vec!["alpha.pdf"]);

        let unlinked = filter_and_sort(&items, AttachmentFilter::Unlinked, AttachmentSort::Name);
        assert_eq!(unlinked.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), vec!["alpha.pdf"]);
    }

    #[test]
    fn compute_backlinks_finds_markdown_relative_and_wiki_embeds_skipping_locked() {
        let scanned = vec![
            ScannedAttachment { rel: "attachments/hero.png".into(), name: "hero.png".into(), ext: "png".into(), is_image: true, size: 100, modified_ns: 1 },
            ScannedAttachment { rel: "attachments/My Doc.pdf".into(), name: "My Doc.pdf".into(), ext: "pdf".into(), is_image: false, size: 200, modified_ns: 2 },
            ScannedAttachment { rel: "attachments/orphan.png".into(), name: "orphan.png".into(), ext: "png".into(), is_image: true, size: 50, modified_ns: 3 },
        ];
        let mut files = BTreeMap::new();
        files.insert("Home.md".into(), "![Hero](attachments/hero.png)\n[Spec](attachments/My%20Doc.pdf)\n".into());
        files.insert("Docs/Sub.md".into(), "See ![](../attachments/hero.png) and ![[My Doc.pdf]].\n```\n![fake](attachments/orphan.png)\n```\n".into());
        files.insert("Secret.md".into(), format!("{}\n![x](attachments/orphan.png)\n", crate::lock::MAGIC));

        let links = compute_backlinks(&scanned, &files);
        assert_eq!(links.get("attachments/hero.png"), Some(&vec!["Docs/Sub.md".into(), "Home.md".into()]));
        assert_eq!(links.get("attachments/My Doc.pdf"), Some(&vec!["Docs/Sub.md".into(), "Home.md".into()]));
        assert!(!links.contains_key("attachments/orphan.png"));
    }

    #[test]
    fn markdown_link_encodes_spaces_and_distinguishes_images_from_files() {
        let img = mk("My Shot.png", true, 100, 1, &[]);
        assert_eq!(markdown_link(&img), "![My Shot](attachments/My%20Shot.png)");
        let pdf = mk("Q4 Report.pdf", false, 200, 1, &[]);
        assert_eq!(markdown_link(&pdf), "[Q4 Report.pdf](attachments/Q4%20Report.pdf)");
    }

    #[test]
    fn grid_step_navigates_rows_and_clamps_partial_last_row() {
        // 5 items in a 3-column grid:
        // [0, 1, 2]
        // [3, 4]
        assert_eq!(grid_step(None, 5, 3, 1, 0), Some(0));
        assert_eq!(grid_step(Some(0), 5, 3, 1, 0), Some(1));
        assert_eq!(grid_step(Some(2), 5, 3, 0, 1), Some(4)); // clamps to partial last row
        assert_eq!(grid_step(Some(4), 5, 3, 0, -1), Some(1));
        assert_eq!(grid_step(Some(1), 5, 3, 0, -1), Some(1)); // stays in top row
        assert_eq!(grid_step(Some(4), 5, 3, 0, 1), Some(4));  // stays in bottom row
    }

    #[test]
    fn gallery_tab_end_to_end_navigation_filters_sort_lightbox_jump_copy_and_trash_undo() {
        let _env = crate::scroll_tests::ENV.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("quire-att-e2e-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let vault = dir.join("vault");
        let att_dir = vault.join("attachments");
        std::fs::create_dir_all(&att_dir).unwrap();
        // SAFETY: caller holds `scroll_tests::ENV`.
        unsafe {
            std::env::set_var("HOME", &dir);
            std::env::set_var("XDG_CONFIG_HOME", dir.join("cfg"));
            std::env::set_var("XDG_DATA_HOME", dir.join("data"));
            std::env::set_var("XDG_STATE_HOME", dir.join("state"));
        }

        // Real 1x1 PNG bytes for async thumbnail decode & lightbox verification.
        let png: &[u8] = &[
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
            0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
            0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00,
            0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE,
            0x42, 0x60, 0x82,
        ];
        // Write 3 distinct attachments: a linked PNG, a large unlinked PDF, and a long-named linked PNG.
        let long_png = "subscription-proration-integration-test.png";
        std::fs::write(att_dir.join("alpha.png"), png).unwrap();
        std::fs::write(att_dir.join("spec.pdf"), vec![b'P'; 4096]).unwrap();
        std::fs::write(att_dir.join(long_png), [png, &[0u8; 512]].concat()).unwrap();
        std::fs::write(
            vault.join("Overview.md"),
            format!("# Overview\n\n![alpha](attachments/alpha.png)\n![long](attachments/{long_png})\n"),
        )
        .unwrap();

        let app = crate::app::init();
        let mut rt = rune::Runtime::new(app, crate::ui::view, (1280.0, 800.0), rune::Env { system_dark: false, scale: 1.0 });
        rt.on_key = Some(crate::keys::on_key);
        rt.poll = Some(|s: &mut App, t, tx| s.poll(t, tx));
        rt.update(|s, tx| {
            s.open_vault(vault.clone(), tx);
            s.open_file("Overview.md", None, tx);
        });
        for _ in 0..10 {
            rt.frame(1.0 / 60.0);
        }

        // 1. Clicking `dir:attachments` in the sidebar tree opens the Gallery Tab (`TabKind::Attachments`).
        let att_row = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("dir:attachments") && !e.exiting)
            .expect("dir:attachments in vault tree");
        let (ax, ay) = (att_row.rect[0] + att_row.rect[2] * 0.5, att_row.rect[1] + att_row.rect[3] * 0.5);
        rt.pointer_move(ax, ay);
        rt.pointer_down(ax, ay);
        rt.pointer_up(ax, ay);
        for _ in 0..10 {
            rt.frame(1.0 / 60.0);
        }
        assert_eq!(rt.state.active_tab_kind(), Some(TabKind::Attachments));
        let els = rt.elements();
        assert!(els.iter().any(|e| e.key.as_deref() == Some("tab:attachments") && !e.exiting));
        assert!(els.iter().any(|e| e.key.as_deref() == Some("att-gallery") && !e.exiting));
        let thumb0 = els
            .iter()
            .find(|e| e.key.as_deref() == Some("att-thumb:attachments|alpha.png") && !e.exiting)
            .expect("alpha.png thumbnail");
        assert!((thumb0.rect[2] - 160.0).abs() < 0.5 && (thumb0.rect[3] - 120.0).abs() < 0.5, "4:3 160x120 tile: {:?}", thumb0.rect);

        // Long filename is middle-elided while preserving extension.
        let long_name = els
            .iter()
            .find(|e| e.key.as_deref() == Some("att-name:2") && !e.exiting)
            .and_then(|e| e.text.clone())
            .expect("elided long filename");
        assert!(long_name.contains('…') && long_name.ends_with(".png"), "expected middle-elided .png, got {long_name:?}");

        // 2. Sort by Size puts `spec.pdf` (4096 B) first; Filter Images hides `spec.pdf`.
        let size_btn = els
            .iter()
            .find(|e| e.key.as_deref() == Some("att-sort-size") && !e.exiting)
            .expect("Size sort pill");
        rt.pointer_move(size_btn.rect[0] + 10.0, size_btn.rect[1] + 10.0);
        rt.pointer_down(size_btn.rect[0] + 10.0, size_btn.rect[1] + 10.0);
        rt.pointer_up(size_btn.rect[0] + 10.0, size_btn.rect[1] + 10.0);
        for _ in 0..6 {
            rt.frame(1.0 / 60.0);
        }
        let first_by_size = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("att-name:0") && !e.exiting)
            .and_then(|e| e.text);
        assert_eq!(first_by_size.as_deref(), Some("spec.pdf"));

        // Filter Unlinked shows only `spec.pdf` (`1 item · 4.0 KB`).
        rt.update(|s, _| s.set_attachment_filter(AttachmentFilter::Unlinked));
        for _ in 0..6 {
            rt.frame(1.0 / 60.0);
        }
        let unlinked_summary = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("att-summary") && !e.exiting)
            .and_then(|e| e.text);
        assert_eq!(unlinked_summary.as_deref(), Some("1 item · 4.0 KB"));

        // Switch back to All + Name sort, verify arrow-key navigation moves `Highlight::spatial`.
        rt.update(|s, tx| {
            s.set_attachment_filter(AttachmentFilter::All);
            s.set_attachment_sort(AttachmentSort::Name);
            s.attachments.selected = Some("attachments/alpha.png".into());
            s.keys_to_note(tx);
        });
        for _ in 0..10 {
            rt.frame(1.0 / 60.0);
        }
        let sel_before = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("att-selection") && !e.exiting)
            .expect("att-selection before")
            .rect;
        let foc = rt.elements().into_iter().find(|e| e.focused).and_then(|e| e.key);
        rt.key(KeyEvent { key: Key::Right, mods: Mods::default() });
        for _ in 0..20 {
            rt.frame(1.0 / 60.0);
        }
        assert_eq!(
            rt.state.attachments.selected.as_deref(),
            Some("attachments/spec.pdf"),
            "focused={foc:?} tab={:?} vis={:?}",
            rt.state.active_tab_kind(),
            rt.state.attachments_visible().iter().map(|i| i.rel.clone()).collect::<Vec<_>>()
        );
        let sel_after = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("att-selection") && !e.exiting)
            .expect("att-selection after")
            .rect;
        assert!(sel_after[0] > sel_before[0] + 150.0, "spatial highlight moved right: {sel_before:?} -> {sel_after:?}");

        // 3. Space on an image opens the shared Lightbox (`MiniCard`), Esc closes it.
        rt.key(KeyEvent { key: Key::Left, mods: Mods::default() });
        for _ in 0..6 {
            rt.frame(1.0 / 60.0);
        }
        assert_eq!(rt.state.attachments.selected.as_deref(), Some("attachments/alpha.png"));
        rt.key(KeyEvent { key: Key::Text(" ".into()), mods: Mods::default() });
        for _ in 0..10 {
            rt.frame(1.0 / 60.0);
        }
        assert!(rt.state.layer_is(crate::layer::Kind::Lightbox), "Space opens shared Lightbox");
        let lb_els = rt.elements();
        assert!(lb_els.iter().any(|e| e.key.as_deref() == Some("lightbox-card") && !e.exiting));
        assert!(!lb_els.iter().any(|e| e.key.as_deref() == Some("lightbox-edit") && !e.exiting), "Gallery lightbox hides Edit Markdown");
        rt.key(KeyEvent { key: Key::Escape, mods: Mods::default() });
        for _ in 0..10 {
            rt.frame(1.0 / 60.0);
        }
        assert!(rt.state.layer().is_none(), "Esc closes Lightbox");

        // 4. Ctrl+C copies the relative Markdown image link.
        rt.key(KeyEvent {
            key: Key::Command('c'),
            mods: Mods { cmd: true, ctrl: true, ..Mods::default() },
        });
        for _ in 0..6 {
            rt.frame(1.0 / 60.0);
        }
        assert_eq!(rt.state.reader.toast.as_ref().map(|(m, _)| m.as_str()), Some("Copied Markdown link"));

        // 5. Enter jumps to the primary linking note (`Overview.md`).
        rt.key(KeyEvent { key: Key::Enter, mods: Mods::default() });
        for _ in 0..10 {
            rt.frame(1.0 / 60.0);
        }
        assert_eq!(rt.state.active_tab_kind(), Some(TabKind::Note("Overview.md".into())));

        // 6. Reopen Gallery, Delete moves `spec.pdf` to `.trash/`, Undo restores it cleanly.
        rt.update(|s, tx| {
            s.open_attachments(tx);
            s.attachments.selected = Some("attachments/spec.pdf".into());
        });
        for _ in 0..6 {
            rt.frame(1.0 / 60.0);
        }
        rt.key(KeyEvent { key: Key::Delete, mods: Mods::default() });
        rt.state.writer.wait(std::time::Duration::from_secs(2));
        for _ in 0..6 {
            rt.frame(1.0 / 60.0);
        }
        assert!(!att_dir.join("spec.pdf").exists(), "Delete moved spec.pdf out of attachments/");
        assert!(vault.join(".trash/attachments - spec.pdf").is_file(), "spec.pdf landed in .trash/");
        assert!(rt.state.deleted.is_some(), "Undo toast armed");

        rt.update(|s, tx| s.undo_delete(tx));
        rt.state.writer.wait(std::time::Duration::from_secs(2));
        for _ in 0..6 {
            rt.frame(1.0 / 60.0);
        }
        assert!(att_dir.join("spec.pdf").is_file(), "Undo restored spec.pdf to attachments/");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
