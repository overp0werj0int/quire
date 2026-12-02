//! The command palette and quick switcher: which items show, and what they do.

use rune::Tx;

use crate::app::{App, Mode, PalMode};
use crate::md;

pub type Run = fn(&mut App, &mut Tx);

/// Semantic icon tag for palette commands and items (mapped to Phosphor glyphs in `ui/palette.rs`,
/// matching regular menus 1:1 without coupling `commands` to `ui`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CmdIcon {
    FilePlus,
    FolderPlus,
    Calendar,
    FileText,
    Code,
    Eye,
    Map,
    Kanban,
    Search,
    Focus,
    SidebarLeft,
    SidebarRight,
    Theme,
    Pencil,
    FolderOpen,
    Folder,
    Trash,
    Close,
    Collapse,
    Reset,
    Back,
    Forward,
    Sync,
    Layout,
    Image,
    Lock,
    LockOpen,
    Key,
    Help,
    Settings,
    Tag,
    Heading,
    TaskOpen,
    TaskDone,
    Plus,
}

pub struct Cmd {
    pub label: String,
    /// The keymap action whose chord the palette shows, or "".
    pub action: &'static str,
    pub icon: CmdIcon,
    pub destructive: bool,
    pub run: Run,
}

fn cmd(label: impl Into<String>, action: &'static str, icon: CmdIcon, run: Run) -> Cmd {
    Cmd { label: label.into(), action, icon, destructive: false, run }
}

fn cmd_destructive(label: impl Into<String>, action: &'static str, icon: CmdIcon, run: Run) -> Cmd {
    Cmd { label: label.into(), action, icon, destructive: true, run }
}

/// The names a command goes by both in the palette and on its button's tooltip, each the
/// action a press performs in the state the app is in, so a user meets one vocabulary (TN).
pub fn show_name(m: Mode) -> &'static str {
    match m {
        Mode::Source => "Show source",
        Mode::Preview => "Show preview",
        Mode::Map => "Show map",
        Mode::Board => "Switch to Board",
    }
}

/// The action whose key switches to `m`: each mode has its own idempotent chord.
pub fn mode_action(m: Mode) -> &'static str {
    match m {
        Mode::Source => "app.mode-source",
        Mode::Preview => "app.mode-preview",
        Mode::Map => "app.mode-map",
        Mode::Board => "app.mode-board",
    }
}

pub fn show(m: Mode) -> Run {
    match m {
        Mode::Source => |s, tx| s.show_mode(Mode::Source, tx),
        Mode::Preview => |s, tx| s.show_mode(Mode::Preview, tx),
        Mode::Map => |s, tx| s.show_mode(Mode::Map, tx),
        Mode::Board => |s, tx| s.show_mode(Mode::Board, tx),
    }
}

pub fn zen_name(s: &App) -> &'static str {
    if s.focus { "Leave zen mode" } else { "Enter zen mode" }
}

pub fn sidebar_name(s: &App) -> &'static str {
    if s.sidebar_open() { "Hide sidebar" } else { "Show sidebar" }
}

pub fn outline_name(s: &App) -> &'static str {
    if s.outline_open() { "Hide outline" } else { "Show outline" }
}

pub const INSERT_IMAGE: &str = "Insert image…";

/// The lock's name for a note that is unlocked now (it locks again) or plain (it gets a
/// password).
pub fn lock_name(unlocked: bool) -> &'static str {
    if unlocked { "Lock note now" } else { "Lock note with a password…" }
}

pub fn commands(s: &App, dark: bool) -> Vec<Cmd> {
    let has = s.active.is_some();
    let mut v = vec![
        cmd("New note", "app.new-note", CmdIcon::FilePlus, |s, tx| s.new_note(None, tx)),
        cmd("New folder", "", CmdIcon::FolderPlus, |s, tx| s.start_new_folder("", tx)),
        cmd("Open today's journal entry", "", CmdIcon::Calendar, |s, tx| s.open_today(tx)),
        cmd("Open quick switcher", "app.quick-switcher", CmdIcon::FileText, |s, tx| s.quick_open(tx)),
    ];
    if has {
        for m in [Mode::Source, Mode::Preview, Mode::Map, Mode::Board] {
            if m == Mode::Board && !s.active_is_kanban() {
                continue;
            }
            if m != s.mode {
                let ic = match m {
                    Mode::Source => CmdIcon::Code,
                    Mode::Preview => CmdIcon::Eye,
                    Mode::Map => CmdIcon::Map,
                    Mode::Board => CmdIcon::Kanban,
                };
                v.push(cmd(show_name(m), mode_action(m), ic, show(m)));
            }
        }
    }
    v.push(cmd("Search all notes", "app.search-notes", CmdIcon::Search, |s, tx| s.open_search(tx)));
    if has && !s.active_locked() {
        let (find_action, find_run): (&'static str, Run) = match s.mode {
            Mode::Preview => ("reader.find", |s, tx| s.open_find(tx)),
            Mode::Map => ("map.find", |s, tx| s.open_find(tx)),
            Mode::Board => ("board.find", |s, tx| s.open_find(tx)),
            Mode::Source => ("writer.find", |s, tx| s.writer_find(tx)),
        };
        v.push(cmd("Find in note", find_action, CmdIcon::Search, find_run));
        if s.mode == Mode::Source {
            v.push(cmd("Find and replace", "writer.replace", CmdIcon::Search, |s, tx| s.writer_replace(tx)));
        }
    }
    if has {
        v.push(cmd(zen_name(s), "app.focus-mode", CmdIcon::Focus, |s, tx| s.toggle_focus(tx)));
    }
    v.push(cmd(sidebar_name(s), "app.toggle-sidebar", CmdIcon::SidebarLeft, |s, tx| s.toggle_left(tx)));
    v.push(cmd(outline_name(s), "app.toggle-outline", CmdIcon::SidebarRight, |s, tx| s.toggle_right(tx)));
    if dark {
        v.push(cmd("Use light theme", "", CmdIcon::Theme, |s, _| s.set_theme("light")));
    } else {
        v.push(cmd("Use dark theme", "", CmdIcon::Theme, |s, _| s.set_theme("dark")));
    }
    if has {
        v.push(cmd("Rename note", "", CmdIcon::Pencil, |s, tx| s.start_rename(tx)));
        v.push(cmd("Move to folder…", "", CmdIcon::FolderOpen, |s, tx| {
            if let Some(a) = s.active.clone() {
                s.open_move_picker(&a, tx);
            }
        }));
        v.push(cmd_destructive("Delete note", "", CmdIcon::Trash, |s, _| s.delete_note()));
        v.push(cmd("Close tab", "app.close-tab", CmdIcon::Close, |s, _| {
            if let Some(a) = s.active.clone() {
                s.close_tab(&a);
            }
        }));
    }
    if !s.shelf().is_empty() {
        v.push(cmd("Close all tabs", "", CmdIcon::Close, |s, tx| s.close_all_tabs(tx)));
    }
    if !s.note_mode() {
        v.push(cmd("Collapse all folders", "", CmdIcon::Collapse, |s, _| s.collapse_all_folders()));
    }
    if !s.closed_tabs.is_empty() || !s.note_mode() {
        v.push(cmd("Reopen closed tab", "app.reopen-tab", CmdIcon::Reset, |s, tx| s.reopen_tab(tx)));
    }
    if !s.nav_back.is_empty() {
        v.push(cmd("Go Back", "app.nav-back", CmdIcon::Back, |s, tx| s.nav_back(tx)));
    }
    if !s.nav_fwd.is_empty() {
        v.push(cmd("Go Forward", "app.nav-forward", CmdIcon::Forward, |s, tx| s.nav_forward(tx)));
    }
    if s.sync_ready() {
        v.push(cmd("Sync now", "", CmdIcon::Sync, |s, _| s.sync_now()));
    }
    if has && s.mode == Mode::Map && !s.active_locked() {
        v.push(cmd("Choose map layout…", "map.layout", CmdIcon::Layout, |s, tx| s.open_layouts(tx)));
    }
    if has && s.mode == Mode::Board && !s.active_locked() {
        v.push(cmd("Add board column", "", CmdIcon::Plus, |s, tx| s.board_start_add_column(tx)));
    }
    if s.active.is_some() {
        v.push(cmd(INSERT_IMAGE, "app.insert-image", CmdIcon::Image, |s, tx| s.pick_image(tx)));
    }
    if let Some(a) = s.active.as_deref() {
        if s.note_unlocked(a) {
            v.push(cmd(lock_name(true), "note.lock", CmdIcon::Lock, |s, tx| {
                s.relock();
                tx.focus(crate::focus::UNLOCK_PASS, false);
            }));
            v.push(cmd("Change password…", "", CmdIcon::Key, |s, tx| s.ask_change_password(tx)));
            v.push(cmd("Remove password", "", CmdIcon::LockOpen, |s, tx| s.ask_remove_password(tx)));
        } else if !s.note_locked(a) {
            v.push(cmd(lock_name(false), "note.lock", CmdIcon::Lock, |s, tx| s.ask_lock(tx)));
        }
    }
    if !s.unlocked.is_empty() || s.parked_has_unlocked() {
        v.push(cmd("Lock all notes", "note.lock-all", CmdIcon::Lock, |s, tx| {
            s.lock_all_notes(tx);
            s.toast("Locked all notes", tx);
        }));
    }
    let help_action = match s.mode {
        Mode::Preview => "reader.help",
        Mode::Map => "map.help",
        Mode::Board => "board.help",
        Mode::Source => "app.help",
    };
    v.push(cmd("Keyboard shortcuts", help_action, CmdIcon::Help, |s, tx| s.toggle_help(tx)));
    v.push(cmd("Open trash…", "", CmdIcon::Trash, |s, tx| s.open_trash(tx)));
    v.push(cmd("Open settings", "app.settings", CmdIcon::Settings, |s, tx| s.open_settings(tx)));
    if !cfg!(target_os = "macos") {
        v.push(cmd("Quit", "app.quit", CmdIcon::Close, |s, tx| s.quit(tx)));
    }
    v.push(cmd("Switch folder…", "", CmdIcon::FolderOpen, |s, tx| s.go_welcome(tx)));
    v.push(cmd("Restore sample notes", "", CmdIcon::Reset, |s, tx| s.reset_sample(tx)));
    if s.note_mode() {
        // Note mode has no folder of notes to add to, search, rename or delete in.
        const FOLDER_ONLY: [&str; 9] = ["New note", "New folder", "Open today's journal entry", "Search all notes", "Rename note", "Move to folder…", "Delete note", "Open trash…", "Collapse all folders"];
        v.retain(|c| !FOLDER_ONLY.contains(&c.label.as_str()));
        for c in &mut v {
            match c.label.as_str() {
                "Open quick switcher" => c.label = "Open a note…".into(),
                "Close tab" => c.label = "Close note".into(),
                _ => {}
            }
        }
    }
    v
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PalSection {
    Commands,
    Notes,
    Headings,
    Tasks,
    Tags,
    Folders,
}

impl PalSection {
    pub const fn title(self) -> &'static str {
        match self {
            PalSection::Commands => "Commands",
            PalSection::Notes => "Notes",
            PalSection::Headings => "Headings",
            PalSection::Tasks => "Tasks",
            PalSection::Tags => "Tags",
            PalSection::Folders => "Folders",
        }
    }

    pub const fn key(self) -> &'static str {
        match self {
            PalSection::Commands => "pal-sec-commands",
            PalSection::Notes => "pal-sec-notes",
            PalSection::Headings => "pal-sec-headings",
            PalSection::Tasks => "pal-sec-tasks",
            PalSection::Tags => "pal-sec-tags",
            PalSection::Folders => "pal-sec-folders",
        }
    }
}

#[derive(Clone)]
pub enum Action {
    Open(String),
    OpenAt { path: String, line: usize },
    FilterTag(String),
    Create(String),
    Cmd(Run),
    Move { note: String, folder: String },
}

pub struct Item {
    /// Section this item belongs to (used for uppercase section captions with tabular counts).
    pub section: PalSection,
    /// Optional dimmed directory prefix rendered before `segs` (e.g. `"docs/behavior/"`).
    pub prefix: String,
    /// Label pieces; true marks matched characters.
    pub segs: Vec<(String, bool)>,
    /// Optional dimmed directory prefix rendered before trailing `sub` on heading/task rows.
    pub sub_prefix: String,
    pub sub: String,
    pub icon: CmdIcon,
    pub destructive: bool,
    pub done: bool,
    pub action: Action,
    pub locked: bool,
    pub unlocked: bool,
    pub conflict: bool,
}

pub struct PalData {
    pub mode: PalMode,
    pub items: Vec<Item>,
    pub idx: usize,
    /// Full number of matched items before per-section/list capping.
    pub total: usize,
    /// Full match count for each section present in `items`.
    pub section_counts: Vec<(PalSection, usize)>,
}

impl PalData {
    pub fn section_count(&self, sec: PalSection) -> usize {
        self.section_counts.iter().find(|(s, _)| *s == sec).map_or(0, |(_, n)| *n)
    }
}

/// Splits `s` into runs of matched and unmatched characters.
pub fn segs(s: &str, idx: &[usize]) -> Vec<(String, bool)> {
    let mut out: Vec<(String, bool)> = Vec::new();
    for (i, c) in s.chars().enumerate() {
        let hit = idx.contains(&i);
        match out.last_mut() {
            Some((t, h)) if *h == hit => t.push(c),
            _ => out.push((c.to_string(), hit)),
        }
    }
    out
}

fn dir_prefix(path: &str) -> String {
    let d = md::dir(path);
    if d.is_empty() { String::new() } else { format!("{d}/") }
}

fn highlight_sub(text: &str, needle: &str) -> Vec<(String, bool)> {
    if needle.is_empty() {
        return vec![(text.to_string(), false)];
    }
    let low = text.to_lowercase();
    let Some(pos) = low.find(needle) else {
        return vec![(text.to_string(), false)];
    };
    let start = low[..pos].chars().count();
    let len = needle.chars().count();
    let idx: Vec<usize> = (start..start + len).collect();
    segs(text, &idx)
}

fn build_note_items(s: &App, q: &str, limit: usize, allow_create: bool) -> (Vec<Item>, usize, f32) {
    let files = s.files();
    let mut best = 0.0f32;
    let list: Vec<(String, Vec<usize>)> = if q.is_empty() {
        let rec: Vec<&String> = s.recent.iter().filter(|x| files.contains_key(*x)).collect();
        let mut rest: Vec<&String> = files.keys().filter(|x| !rec.contains(x)).collect();
        rest.sort();
        rec.into_iter().chain(rest).map(|x| (x.clone(), vec![])).collect()
    } else {
        let mut scored: Vec<(f32, String, Vec<usize>)> = files
            .keys()
            .filter_map(|x| {
                if let Some((sc, idx)) = md::fuzzy(q, md::base(x)) {
                    return Some((sc + 500.0, x.clone(), idx));
                }
                md::fuzzy(q, md::strip_md(x)).map(|(sc, _)| (sc, x.clone(), vec![]))
            })
            .collect();
        scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal).then_with(|| a.1.cmp(&b.1)));
        if let Some(first) = scored.first() {
            best = first.0;
        }
        scored.into_iter().map(|(_, x, i)| (x, i)).collect()
    };
    let total = list.len();
    let mut items = Vec::new();
    for (x, idx) in list.into_iter().take(limit) {
        let locked = s.note_locked(&x);
        let unlocked = s.note_unlocked(&x);
        let conflict = md::conflict_origin(&x).is_some();
        items.push(Item {
            section: PalSection::Notes,
            prefix: dir_prefix(&x),
            segs: segs(md::base(&x), &idx),
            sub_prefix: String::new(),
            sub: String::new(),
            icon: CmdIcon::FileText,
            destructive: false,
            done: false,
            action: Action::Open(x),
            locked,
            unlocked,
            conflict,
        });
    }
    if allow_create && !s.note_mode() && !q.is_empty() && !files.keys().any(|x| md::base(x).eq_ignore_ascii_case(q)) {
        items.push(Item {
            section: PalSection::Notes,
            prefix: String::new(),
            segs: vec![(format!("Create note “{q}”"), false)],
            sub_prefix: String::new(),
            sub: "new".into(),
            icon: CmdIcon::FilePlus,
            destructive: false,
            done: false,
            action: Action::Create(q.to_string()),
            locked: false,
            unlocked: false,
            conflict: false,
        });
    }
    (items, total, best)
}

fn build_command_items(s: &App, dark: bool, q: &str, limit: usize) -> (Vec<Item>, usize, f32) {
    let cmds = commands(s, dark);
    let mut best = 0.0f32;
    let mut list: Vec<(f32, Cmd, Vec<usize>)> = if q.is_empty() {
        cmds.into_iter().map(|c| (0.0, c, vec![])).collect()
    } else {
        cmds.into_iter()
            .filter_map(|c| md::fuzzy(q, &c.label).map(|(sc, idx)| (sc + 500.0, c, idx)))
            .collect()
    };
    if !q.is_empty() {
        list.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        if let Some(first) = list.first() {
            best = first.0;
        }
    }
    let total = list.len();
    let items = list
        .into_iter()
        .take(limit)
        .map(|(_, c, idx)| Item {
            section: PalSection::Commands,
            prefix: String::new(),
            segs: segs(&c.label, &idx),
            sub_prefix: String::new(),
            sub: s.keymap.label(c.action),
            icon: c.icon,
            destructive: c.destructive,
            done: false,
            action: Action::Cmd(c.run),
            locked: false,
            unlocked: false,
            conflict: false,
        })
        .collect();
    (items, total, best)
}

fn build_heading_items(s: &App, q: &str, limit: usize) -> (Vec<Item>, usize, f32) {
    let Some(v) = s.vault.as_ref() else { return (Vec::new(), 0, 0.0) };
    let (hits, total) = s.search.borrow_mut().palette_headings(v, &s.unlocked, q, s.active.as_deref(), limit);
    let best = hits.first().map_or(0.0, |h| h.score);
    let items = hits
        .into_iter()
        .map(|h| {
            let locked = s.note_locked(&h.path);
            let unlocked = s.note_unlocked(&h.path);
            let conflict = md::conflict_origin(&h.path).is_some();
            let sub_prefix = dir_prefix(&h.path);
            let sub = md::base(&h.path).to_string();
            Item {
                section: PalSection::Headings,
                prefix: String::new(),
                segs: segs(&h.text, &h.segs),
                sub_prefix,
                sub,
                icon: CmdIcon::Heading,
                destructive: false,
                done: false,
                action: Action::OpenAt { path: h.path, line: h.line },
                locked,
                unlocked,
                conflict,
            }
        })
        .collect();
    (items, total, best)
}

fn build_task_items(s: &App, q: &str, limit: usize) -> (Vec<Item>, usize, f32) {
    let Some(v) = s.vault.as_ref() else { return (Vec::new(), 0, 0.0) };
    let (hits, total) = s.search.borrow_mut().palette_tasks(v, &s.unlocked, q, s.active.as_deref(), limit);
    let best = hits.first().map_or(0.0, |h| h.score);
    let items = hits
        .into_iter()
        .map(|h| {
            let locked = s.note_locked(&h.path);
            let unlocked = s.note_unlocked(&h.path);
            let conflict = md::conflict_origin(&h.path).is_some();
            let sub_prefix = dir_prefix(&h.path);
            let sub = md::base(&h.path).to_string();
            Item {
                section: PalSection::Tasks,
                prefix: String::new(),
                segs: segs(&h.text, &h.segs),
                sub_prefix,
                sub,
                icon: if h.done { CmdIcon::TaskDone } else { CmdIcon::TaskOpen },
                destructive: false,
                done: h.done,
                action: Action::OpenAt { path: h.path, line: h.line },
                locked,
                unlocked,
                conflict,
            }
        })
        .collect();
    (items, total, best)
}

fn build_tag_items(s: &App, q: &str, tag_limit: usize, note_limit: usize) -> (Vec<Item>, Vec<Item>, usize, usize, f32) {
    let Some(v) = s.vault.as_ref() else { return (Vec::new(), Vec::new(), 0, 0, 0.0) };
    let ql = q.to_lowercase();
    let tag_only = ql.strip_prefix('#').map(|t| t.trim().to_string());
    let res = s.search.borrow_mut().palette_search(v, q);
    let term = tag_only.as_deref().unwrap_or(&ql);

    let mut best = 0.0f32;
    if !term.is_empty()
        && let Some((first_tag, _)) = res.tags.first()
    {
        best = if first_tag == term {
            620.0
        } else if first_tag.starts_with(term) {
            540.0
        } else {
            420.0
        };
    }

    let tag_total = res.tags.len();
    let tag_items: Vec<Item> = res
        .tags
        .iter()
        .take(tag_limit)
        .map(|(tag, cnt)| {
            let lbl = format!("#{tag}");
            let sub = format!("{cnt} {}", if *cnt == 1 { "note" } else { "notes" });
            Item {
                section: PalSection::Tags,
                prefix: String::new(),
                segs: highlight_sub(&lbl, term),
                sub_prefix: String::new(),
                sub,
                icon: CmdIcon::Tag,
                destructive: false,
                done: false,
                action: Action::FilterTag(tag.clone()),
                locked: false,
                unlocked: false,
                conflict: false,
            }
        })
        .collect();

    let note_total = res.tagged_notes.len();
    let note_items: Vec<Item> = res
        .tagged_notes
        .iter()
        .take(note_limit)
        .map(|(path, _)| Item {
            section: PalSection::Notes,
            prefix: dir_prefix(path),
            segs: vec![(md::base(path).to_string(), false)],
            sub_prefix: String::new(),
            sub: String::new(),
            icon: CmdIcon::FileText,
            destructive: false,
            done: false,
            action: Action::Open(path.clone()),
            locked: s.note_locked(path),
            unlocked: s.note_unlocked(path),
            conflict: md::conflict_origin(path).is_some(),
        })
        .collect();

    (tag_items, note_items, tag_total, note_total, best)
}

pub fn pal_data(s: &App, dark: bool) -> Option<PalData> {
    let p = s.pal()?;
    Some(pal_data_for(s, dark, p.mode, &p.q.text, p.idx, p.move_path.as_deref()))
}

/// Builds palette items for a given mode, query, and index (shared with idle pre-warming).
pub fn pal_data_for(s: &App, dark: bool, mode: PalMode, raw_q: &str, raw_idx: usize, move_path: Option<&str>) -> PalData {
    let q = raw_q.trim();
    let mut items = Vec::new();
    let mut section_counts: Vec<(PalSection, usize)> = Vec::new();
    let total;

    match mode {
        PalMode::MoveFolder => {
            let note = move_path.unwrap_or_default();
            let cur_dir = md::dir(note);
            let mut folders: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
            folders.insert(String::new());
            if let Some(v) = &s.vault {
                for f in &v.folders {
                    if !f.is_empty() {
                        folders.insert(f.clone());
                    }
                }
                for p in v.files().keys() {
                    let mut d = md::dir(p).to_string();
                    while !d.is_empty() {
                        folders.insert(d.clone());
                        d = md::dir(&d).to_string();
                    }
                }
            }
            let mut candidates: Vec<(String, String)> = folders
                .into_iter()
                .filter(|f| f.as_str() != cur_dir)
                .map(|f| {
                    let lbl = if f.is_empty() { "Vault root".to_string() } else { f.clone() };
                    (f, lbl)
                })
                .collect();
            candidates.sort_by(|a, b| a.0.is_empty().cmp(&b.0.is_empty()).reverse().then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase())));
            let mut list: Vec<(f32, String, String, Vec<usize>)> = if q.is_empty() {
                candidates.into_iter().map(|(f, l)| (0.0, f, l, vec![])).collect()
            } else {
                candidates
                    .into_iter()
                    .filter_map(|(f, l)| md::fuzzy(q, &l).map(|(sc, idx)| (sc, f, l, idx)))
                    .collect()
            };
            if !q.is_empty() {
                list.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
            }
            total = list.len();
            if total > 0 {
                section_counts.push((PalSection::Folders, total));
            }
            for (_, folder, lbl, idx) in list {
                let sub = if folder.is_empty() { "/".to_string() } else { String::new() };
                let icon = if folder.is_empty() { CmdIcon::FolderOpen } else { CmdIcon::Folder };
                items.push(Item {
                    section: PalSection::Folders,
                    prefix: String::new(),
                    segs: segs(&lbl, &idx),
                    sub_prefix: String::new(),
                    sub,
                    icon,
                    destructive: false,
                    done: false,
                    action: Action::Move { note: note.to_string(), folder },
                    locked: false,
                    unlocked: false,
                    conflict: false,
                });
            }
        }
        PalMode::Files => {
            let (note_items, note_total, _) = build_note_items(s, q, 50, true);
            total = note_total;
            if !note_items.is_empty() {
                section_counts.push((PalSection::Notes, note_total.max(note_items.len())));
            }
            items = note_items;
        }
        PalMode::Commands => {
            let (cmd_items, cmd_total, _) = build_command_items(s, dark, q, usize::MAX);
            total = cmd_total;
            if cmd_total > 0 {
                section_counts.push((PalSection::Commands, cmd_total));
            }
            items = cmd_items;
        }
        PalMode::Headings => {
            let (h_items, h_total, _) = build_heading_items(s, q, 60);
            total = h_total;
            if h_total > 0 {
                section_counts.push((PalSection::Headings, h_total));
            }
            items = h_items;
        }
        PalMode::Tasks => {
            let (t_items, t_total, _) = build_task_items(s, q, 60);
            total = t_total;
            if t_total > 0 {
                section_counts.push((PalSection::Tasks, t_total));
            }
            items = t_items;
        }
        PalMode::Tags => {
            let (tag_items, note_items, tag_total, note_total, _) = build_tag_items(s, q, 40, 40);
            let exact_drill = q.strip_prefix('#').map(|t| t.trim().to_lowercase()).filter(|t| !t.is_empty());
            if exact_drill.is_some() && !note_items.is_empty() {
                section_counts.push((PalSection::Notes, note_total));
                items.extend(note_items);
                // Keep partial/related tags accessible below when more than just the exact tag matched.
                let extra_tags: Vec<Item> = tag_items
                    .into_iter()
                    .filter(|it| !matches!(&it.action, Action::FilterTag(tg) if exact_drill.as_deref() == Some(tg.as_str())))
                    .collect();
                if !extra_tags.is_empty() {
                    section_counts.push((PalSection::Tags, extra_tags.len()));
                    items.extend(extra_tags);
                }
                total = note_total;
            } else {
                if tag_total > 0 {
                    section_counts.push((PalSection::Tags, tag_total));
                    items.extend(tag_items);
                }
                if note_total > 0 {
                    section_counts.push((PalSection::Notes, note_total));
                    items.extend(note_items);
                }
                total = tag_total + note_total;
            }
        }
        PalMode::All => {
            if q.starts_with('#') {
                let (tag_items, note_items, tag_total, note_total, _) = build_tag_items(s, q, 10, 10);
                let (task_items, task_total, _) = build_task_items(s, q, 6);
                if tag_total > 0 {
                    section_counts.push((PalSection::Tags, tag_total));
                    items.extend(tag_items);
                }
                if note_total > 0 {
                    section_counts.push((PalSection::Notes, note_total));
                    items.extend(note_items);
                }
                if task_total > 0 {
                    section_counts.push((PalSection::Tasks, task_total));
                    items.extend(task_items);
                }
                total = tag_total + note_total + task_total;
            } else if q.is_empty() {
                let (cmd_items, cmd_total, _) = build_command_items(s, dark, "", 5);
                let (note_items, note_total, _) = build_note_items(s, "", 5, false);
                let (h_items, h_total, _) = build_heading_items(s, "", 4);
                let (t_items, t_total, _) = build_task_items(s, "", 4);
                let (tag_items, _, tag_total, _, _) = build_tag_items(s, "", 4, 0);
                for (sec, group, cnt) in [
                    (PalSection::Commands, cmd_items, cmd_total),
                    (PalSection::Notes, note_items, note_total),
                    (PalSection::Headings, h_items, h_total),
                    (PalSection::Tasks, t_items, t_total),
                    (PalSection::Tags, tag_items, tag_total),
                ] {
                    if !group.is_empty() {
                        section_counts.push((sec, cnt));
                        items.extend(group);
                    }
                }
                total = cmd_total + note_total + h_total + t_total + tag_total;
            } else {
                let (cmd_items, cmd_total, cmd_best) = build_command_items(s, dark, q, 5);
                let (note_items, note_total, note_best) = build_note_items(s, q, 5, false);
                let (h_items, h_total, h_best) = build_heading_items(s, q, 5);
                let (t_items, t_total, t_best) = build_task_items(s, q, 5);
                let (tag_items, _, tag_total, _, tag_best) = build_tag_items(s, q, 5, 0);
                let mut groups = vec![
                    (cmd_best, 0usize, PalSection::Commands, cmd_items, cmd_total),
                    (note_best, 1usize, PalSection::Notes, note_items, note_total),
                    (h_best, 2usize, PalSection::Headings, h_items, h_total),
                    (t_best, 3usize, PalSection::Tasks, t_items, t_total),
                    (tag_best, 4usize, PalSection::Tags, tag_items, tag_total),
                ];
                groups.retain(|g| !g.3.is_empty());
                groups.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal).then_with(|| a.1.cmp(&b.1)));
                let mut sum = 0usize;
                for (_, _, sec, group, cnt) in groups {
                    section_counts.push((sec, cnt));
                    items.extend(group);
                    sum += cnt;
                }
                if items.is_empty() && !s.note_mode() {
                    items.push(Item {
                        section: PalSection::Notes,
                        prefix: String::new(),
                        segs: vec![(format!("Create note “{q}”"), false)],
                        sub_prefix: String::new(),
                        sub: "new".into(),
                        icon: CmdIcon::FilePlus,
                        destructive: false,
                        done: false,
                        action: Action::Create(q.to_string()),
                        locked: false,
                        unlocked: false,
                        conflict: false,
                    });
                    section_counts.push((PalSection::Notes, 1));
                    sum = 1;
                }
                total = sum;
            }
        }
    }

    let idx = raw_idx.min(items.len().saturating_sub(1));
    PalData { mode, items, idx, total, section_counts }
}

/// Runs a row: the palette closes first (except when drilling into a `#tag` inside the palette),
/// so a command that opens a layer opens it in the palette's place.
pub fn run(s: &mut App, action: Action, tx: &mut Tx) {
    if let Action::FilterTag(tag) = action {
        let already_filtered = s.pal().is_some_and(|p| p.mode == PalMode::Tags && p.q.text.trim().eq_ignore_ascii_case(&format!("#{tag}")));
        if already_filtered {
            s.close_layer(tx);
            s.search_tag(&tag, tx);
            return;
        }
        let source = crate::motion::InputSource::from_tx(tx);
        if let Some(p) = s.pal_mut() {
            if p.mode != PalMode::Tags {
                p.slide_dir = 1;
                p.slide_source = source;
                p.mode = PalMode::Tags;
                p.mode_gen = p.mode_gen.wrapping_add(1);
            }
            p.q = rune::TextEdit::new(format!("#{tag}"));
            let n = p.q.text.len();
            p.q.set_selection(n, n);
            p.idx = 0;
        }
        tx.focus("pal-input", false);
        return;
    }
    s.close_layer(tx);
    match action {
        Action::Open(p) => s.open_file(&p, None, tx),
        Action::OpenAt { path, line } => {
            s.open_file(&path, None, tx);
            s.jump(line, tx);
        }
        Action::FilterTag(_) => unreachable!(),
        Action::Create(q) => s.new_note(Some(&q), tx),
        Action::Cmd(f) => f(s, tx),
        Action::Move { note, folder } => s.move_note(&note, &folder, tx),
    }
}

/// Runs a row via `Ctrl+Enter` (`New tab`): closes the palette and opens notes/headings/tasks in a
/// tab (keeping existing open tabs intact) or opens sidebar tag search for tags.
pub fn run_new_tab(s: &mut App, action: Action, tx: &mut Tx) {
    s.close_layer(tx);
    match action {
        Action::Open(p) => s.open_file(&p, None, tx),
        Action::OpenAt { path, line } => {
            s.open_file(&path, None, tx);
            s.jump(line, tx);
        }
        Action::FilterTag(tag) => s.search_tag(&tag, tx),
        Action::Create(q) => s.new_note(Some(&q), tx),
        Action::Cmd(f) => f(s, tx),
        Action::Move { note, folder } => s.move_note(&note, &folder, tx),
    }
}
