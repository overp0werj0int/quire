//! The command palette and quick switcher: which items show, and what they do.

use rune::Tx;

use crate::app::{App, Mode, PalMode};
use crate::md;

pub type Run = fn(&mut App, &mut Tx);

pub struct Cmd {
    pub label: String,
    /// The keymap action whose chord the palette shows, or "".
    pub action: &'static str,
    pub run: Run,
}

fn cmd(label: impl Into<String>, action: &'static str, run: Run) -> Cmd {
    Cmd { label: label.into(), action, run }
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
        cmd("New note", "app.new-note", |s, tx| s.new_note(None, tx)),
        cmd("New folder", "", |s, tx| s.start_new_folder("", tx)),
        cmd("Open today's journal entry", "", |s, tx| s.open_today(tx)),
        cmd("Open quick switcher", "app.quick-switcher", |s, tx| s.quick_open(tx)),
    ];
    if has {
        for m in [Mode::Source, Mode::Preview, Mode::Map, Mode::Board] {
            if m == Mode::Board && !s.active_is_kanban() {
                continue;
            }
            if m != s.mode {
                v.push(cmd(show_name(m), mode_action(m), show(m)));
            }
        }
    }
    v.push(cmd("Search all notes", "app.search-notes", |s, tx| s.open_search(tx)));
    if has && !s.active_locked() {
        let (find_action, find_run): (&'static str, Run) = match s.mode {
            Mode::Preview => ("reader.find", |s, tx| s.open_find(tx)),
            Mode::Map => ("map.find", |s, tx| s.open_find(tx)),
            Mode::Board => ("board.find", |s, tx| s.open_find(tx)),
            Mode::Source => ("writer.find", |s, tx| s.writer_find(tx)),
        };
        v.push(cmd("Find in note", find_action, find_run));
        if s.mode == Mode::Source {
            v.push(cmd("Find and replace", "writer.replace", |s, tx| s.writer_replace(tx)));
        }
    }
    if has {
        v.push(cmd(zen_name(s), "app.focus-mode", |s, tx| s.toggle_focus(tx)));
    }
    v.push(cmd(sidebar_name(s), "app.toggle-sidebar", |s, tx| s.toggle_left(tx)));
    v.push(cmd(outline_name(s), "app.toggle-outline", |s, tx| s.toggle_right(tx)));
    if dark {
        v.push(cmd("Use light theme", "", |s, _| s.set_theme("light")));
    } else {
        v.push(cmd("Use dark theme", "", |s, _| s.set_theme("dark")));
    }
    if has {
        v.push(cmd("Rename note", "", |s, tx| s.start_rename(tx)));
        v.push(cmd("Move to folder…", "", |s, tx| {
            if let Some(a) = s.active.clone() {
                s.open_move_picker(&a, tx);
            }
        }));
        v.push(cmd("Delete note", "", |s, _| s.delete_note()));
        v.push(cmd("Close tab", "app.close-tab", |s, _| {
            if let Some(a) = s.active.clone() {
                s.close_tab(&a);
            }
        }));
    }
    if !s.shelf().is_empty() {
        v.push(cmd("Close all tabs", "", |s, tx| s.close_all_tabs(tx)));
    }
    if !s.note_mode() {
        v.push(cmd("Collapse all folders", "", |s, _| s.collapse_all_folders()));
    }
    if !s.closed_tabs.is_empty() || !s.note_mode() {
        v.push(cmd("Reopen closed tab", "app.reopen-tab", |s, tx| s.reopen_tab(tx)));
    }
    if !s.nav_back.is_empty() {
        v.push(cmd("Go Back", "app.nav-back", |s, tx| s.nav_back(tx)));
    }
    if !s.nav_fwd.is_empty() {
        v.push(cmd("Go Forward", "app.nav-forward", |s, tx| s.nav_forward(tx)));
    }
    if s.sync_ready() {
        v.push(cmd("Sync now", "", |s, _| s.sync_now()));
    }
    if has && s.mode == Mode::Map && !s.active_locked() {
        v.push(cmd("Choose map layout…", "map.layout", |s, tx| s.open_layouts(tx)));
    }
    if s.active.is_some() {
        v.push(cmd(INSERT_IMAGE, "app.insert-image", |s, tx| s.pick_image(tx)));
    }
    if let Some(a) = s.active.as_deref() {
        if s.note_unlocked(a) {
            v.push(cmd(lock_name(true), "note.lock", |s, tx| {
                s.relock();
                tx.focus(crate::ui::lock::PASS, false);
            }));
            v.push(cmd("Change password…", "", |s, tx| s.ask_change_password(tx)));
            v.push(cmd("Remove password", "", |s, tx| s.ask_remove_password(tx)));
        } else if !s.note_locked(a) {
            v.push(cmd(lock_name(false), "note.lock", |s, tx| s.ask_lock(tx)));
        }
    }
    if !s.unlocked.is_empty() || s.parked_has_unlocked() {
        v.push(cmd("Lock all notes", "note.lock-all", |s, tx| {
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
    v.push(cmd("Keyboard shortcuts", help_action, |s, tx| s.toggle_help(tx)));
    v.push(cmd("Open trash…", "", |s, tx| s.open_trash(tx)));
    v.push(cmd("Open settings", "app.settings", |s, tx| s.open_settings(tx)));
    if !cfg!(target_os = "macos") {
        v.push(cmd("Quit", "app.quit", |s, tx| s.quit(tx)));
    }
    v.push(cmd("Switch folder…", "", |s, tx| s.go_welcome(tx)));
    v.push(cmd("Restore sample notes", "", |s, tx| s.reset_sample(tx)));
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
    /// Label pieces; true marks matched characters.
    pub segs: Vec<(String, bool)>,
    pub sub: String,
    pub action: Action,
    pub locked: bool,
    pub unlocked: bool,
    pub conflict: bool,
}

pub struct PalData {
    pub mode: PalMode,
    pub items: Vec<Item>,
    pub idx: usize,
    /// Full number of matched notes before capping at 50 (Quick Switcher).
    pub total: usize,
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

pub fn pal_data(s: &App, dark: bool) -> Option<PalData> {
    let p = s.pal()?;
    Some(pal_data_for(s, dark, p.mode, &p.q.text, p.idx, p.move_path.as_deref()))
}

/// Builds palette items for a given mode, query, and index (shared with idle pre-warming).
pub fn pal_data_for(s: &App, dark: bool, mut mode: PalMode, raw_q: &str, raw_idx: usize, move_path: Option<&str>) -> PalData {
    let mut q = raw_q;
    if mode == PalMode::Files && q.starts_with('>') {
        mode = PalMode::Commands;
        q = &q[1..];
    }
    let q = q.trim();
    let mut items = Vec::new();
    let total;
    if mode == PalMode::MoveFolder {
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
        for (_, folder, lbl, idx) in list {
            let sub = if folder.is_empty() { "/".to_string() } else { String::new() };
            items.push(Item {
                segs: segs(&lbl, &idx),
                sub,
                action: Action::Move { note: note.to_string(), folder },
                locked: false,
                unlocked: false,
                conflict: false,
            });
        }
    } else if mode == PalMode::Files {
        let files = s.files();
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
            scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
            scored.into_iter().map(|(_, x, i)| (x, i)).collect()
        };
        total = list.len();
        for (x, idx) in list.into_iter().take(50) {
            let locked = s.note_locked(&x);
            let unlocked = s.note_unlocked(&x);
            let conflict = md::conflict_origin(&x).is_some();
            items.push(Item {
                segs: segs(md::base(&x), &idx),
                sub: md::dir(&x).to_string(),
                action: Action::Open(x),
                locked,
                unlocked,
                conflict,
            });
        }
        if !q.is_empty() && !files.keys().any(|x| md::base(x).to_lowercase() == q.to_lowercase()) {
            items.push(Item {
                segs: vec![(format!("Create note “{q}”"), false)],
                sub: "new".into(),
                action: Action::Create(q.to_string()),
                locked: false,
                unlocked: false,
                conflict: false,
            });
        }
    } else if mode == PalMode::Search {
        let files = s.files();
        let ql = q.to_lowercase();
        let tag_only = ql.strip_prefix('#').map(|t| t.trim().to_string());
        let mut tag_counts: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
        let mut tagged_notes: Vec<(String, String)> = Vec::new();
        let mut text_hits: Vec<(usize, String, usize, String)> = Vec::new();

        for (path, body) in files {
            if crate::lock::is_locked(body) {
                continue;
            }
            let tags = md::all_tags(body);
            for t in &tags {
                *tag_counts.entry(t.clone()).or_default() += 1;
            }
            if let Some(ref want) = tag_only {
                if !want.is_empty() && tags.iter().any(|t| t == want || t.contains(want.as_str())) {
                    tagged_notes.push((path.clone(), md::dir(path).to_string()));
                }
            } else if !ql.is_empty() {
                let mut count = 0usize;
                let mut first_line = None;
                let mut first_snip = String::new();
                for (li, ln) in body.lines().enumerate() {
                    let low = ln.to_lowercase();
                    let n = low.matches(&ql).count();
                    if n > 0 {
                        count += n;
                        if first_line.is_none() {
                            first_line = Some(li);
                            let trimmed = ln.trim();
                            first_snip = if trimmed.chars().count() > 64 {
                                format!("{}…", trimmed.chars().take(64).collect::<String>())
                            } else {
                                trimmed.to_string()
                            };
                        }
                    }
                }
                if let Some(line) = first_line {
                    text_hits.push((count, path.clone(), line, first_snip));
                }
            }
        }

        let mut tags: Vec<(String, usize)> = tag_counts
            .into_iter()
            .filter(|(t, _)| match &tag_only {
                Some(want) => want.is_empty() || t.contains(want.as_str()),
                None => ql.is_empty() || t.contains(&ql),
            })
            .collect();
        tags.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

        tagged_notes.sort_by(|a, b| a.0.cmp(&b.0));
        text_hits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

        let tag_term = tag_only.as_deref().unwrap_or(&ql);
        let highlight_sub = |text: &str, needle: &str| -> Vec<(String, bool)> {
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
        };

        for (tag, cnt) in tags.iter().take(20) {
            let lbl = format!("#{tag}");
            let sub = format!("{cnt} {}", if *cnt == 1 { "note" } else { "notes" });
            items.push(Item {
                segs: highlight_sub(&lbl, tag_term),
                sub,
                action: Action::FilterTag(tag.clone()),
                locked: false,
                unlocked: false,
                conflict: false,
            });
        }
        if tag_only.is_some() {
            for (path, dir) in tagged_notes.iter().take(40) {
                items.push(Item {
                    segs: vec![(md::base(path).to_string(), false)],
                    sub: dir.clone(),
                    action: Action::Open(path.clone()),
                    locked: s.note_locked(path),
                    unlocked: s.note_unlocked(path),
                    conflict: md::conflict_origin(path).is_some(),
                });
            }
        } else {
            for (cnt, path, line, snip) in text_hits.iter().take(40) {
                let sub = if *cnt > 1 { format!("{cnt} · {snip}") } else { snip.clone() };
                items.push(Item {
                    segs: highlight_sub(md::base(path), &ql),
                    sub,
                    action: Action::OpenAt { path: path.clone(), line: *line },
                    locked: s.note_locked(path),
                    unlocked: s.note_unlocked(path),
                    conflict: md::conflict_origin(path).is_some(),
                });
            }
        }
        total = tags.len() + tagged_notes.len() + text_hits.len();
    } else {
        let cmds = commands(s, dark);
        let mut list: Vec<(f32, Cmd, Vec<usize>)> = if q.is_empty() {
            cmds.into_iter().map(|c| (0.0, c, vec![])).collect()
        } else {
            cmds.into_iter().filter_map(|c| md::fuzzy(q, &c.label).map(|(sc, idx)| (sc, c, idx))).collect()
        };
        if !q.is_empty() {
            list.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        }
        total = list.len();
        for (_, c, idx) in list {
            let sub = s.keymap.label(c.action);
            items.push(Item {
                segs: segs(&c.label, &idx),
                sub,
                action: Action::Cmd(c.run),
                locked: false,
                unlocked: false,
                conflict: false,
            });
        }
    }
    let idx = raw_idx.min(items.len().saturating_sub(1));
    PalData { mode, items, idx, total }
}

/// Runs a row: the palette closes first (except when drilling into a `#tag` inside Search mode),
/// so a command that opens a layer opens it in the palette's place.
pub fn run(s: &mut App, action: Action, tx: &mut Tx) {
    if let Action::FilterTag(tag) = action {
        if let Some(p) = s.pal_mut() {
            p.mode = PalMode::Search;
            p.q = rune::TextEdit::new(format!("#{tag}"));
            p.idx = 0;
            p.mode_picker_open = false;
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
