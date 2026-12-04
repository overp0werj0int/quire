//! Quire's in-app menus (WR-193), one layer each (`crate::layer::Menu`): the folder's menu
//! under its name, the tree's, the editor's (WR-135, SHEET-032), the page's block menu (RD-68),
//! the map node menu (MAP-062), and the board card menu (BRD-028).
//!
//! Every menu composes from the desktop design system (`design/system/DESIGN.md`): `popup_frame`
//! (`radius::FIELD`, `Elevation::Popup`, `space::PX_4` outer padding), `size::MENU_ROW` (30 pt)
//! rows with a 14 pt Phosphor icon, `styles::nav(panel::BODY, false)` label, compact `<kbd>`
//! keycap badges (`components::kbd`), 1 px hairline group dividers, destructive error ink, and
//! `tokens::state::DISABLED_CONTENT` opacity when disabled.
//!
//! A menu works from the keyboard as a native one does (Rune's `menu` focus group): Up and
//! Down move through its items and wrap, a letter jumps to the next item it starts, Enter or
//! Space picks, Esc closes. Opened from the keyboard (Enter on the folder's name, the Menu key
//! or Shift+F10), its first item shows marked; the pointer and the keys share one highlight.

use std::borrow::Cow;

use rune::{El, Icon, col, el, text};

use super::V;
use super::icons;
use super::layer::Card;
use super::panel;
use super::styles::literal;
use super::tokens::{motion, space};
use crate::app::App;
use crate::folders::MenuOn;
use crate::keymap;
use crate::layer::{Menu, MenuOf};
use crate::md;

type Run = Box<dyn Fn(&mut App, &mut rune::Tx)>;

/// Total height of a horizontal group divider (`PX_4` top + `PX_1` rule + `PX_4` bottom).
const MENU_SEP_H: f32 = space::PX_4 + space::PX_1 + space::PX_4;

/// A menu entry: an interactive row or a horizontal group divider.
enum Entry {
    Row(Item),
    Sep,
}

/// Child submenu attached to a menu row (`Export ›`, `Move to ›`, `P-MOT-02`).
struct Submenu {
    key: &'static str,
    min_w: f32,
    entries: Vec<Entry>,
}

/// A row of a menu: its icon, name, optional shortcut badge, optional radio/checkbox indicator,
/// optional trigger-aligned submenu, and what it does. `key` names the row where a test or check
/// reaches it; the others are `tm-<index>` (counting rows only, not dividers).
struct Item {
    key: Option<&'static str>,
    dyn_key: Option<String>,
    icon: &'static Icon,
    dot: Option<rune::Color>,
    label: Cow<'static, str>,
    keys: Option<String>,
    check: Option<super::components::MenuCheck>,
    submenu: Option<Submenu>,
    enabled: bool,
    destructive: bool,
    run: Run,
}

fn item(ic: &'static Icon, label: impl Into<Cow<'static, str>>, run: Run) -> Item {
    Item {
        key: None,
        dyn_key: None,
        icon: ic,
        dot: None,
        label: label.into(),
        keys: None,
        check: None,
        submenu: None,
        enabled: true,
        destructive: false,
        run,
    }
}

fn submenu_item(key: &'static str, ic: &'static Icon, label: impl Into<Cow<'static, str>>, sub_key: &'static str, min_w: f32, entries: Vec<Entry>) -> Item {
    Item {
        key: Some(key),
        submenu: Some(Submenu { key: sub_key, min_w, entries }),
        ..item(ic, label, Box::new(|_, _| {}))
    }
}

fn entry(it: Item) -> Entry {
    Entry::Row(it)
}

/// Pushes a group divider only when the previous entry is a row (prevents leading or double dividers).
fn push_sep(entries: &mut Vec<Entry>) {
    if matches!(entries.last(), Some(Entry::Row(_))) {
        entries.push(Entry::Sep);
    }
}

/// The open menu's card, gated by `source`: keyboard opens (`Shift+F10`, `M`, Menu key) appear
/// instantly (`Transition::none()`); pointer clicks keep `modal_spring()` feedback (`P-MOT-01`).
pub(super) fn menu(v: V, m: &Menu, source: motion::InputSource) -> Card {
    let el = match &m.of {
        MenuOf::Folder => folder(v, m.at),
        MenuOf::Tree(on) => list(v, "tree-menu", m.at, 208.0, None, 0.0, tree(v, on, m.at)),
        MenuOf::DeleteFolder(f) => confirm_delete_folder(v, f, m.at),
        MenuOf::Edit(_) => list(v, "edit-menu", m.at, 208.0, None, 0.0, edit(v)),
        MenuOf::Block(line) => list(v, "block-menu", m.at, 208.0, None, 0.0, block(v, *line)),
        MenuOf::Node(id) => list(v, "node-menu", m.at, 224.0, None, 0.0, node(v, *id)),
        MenuOf::MapMove(id) => map_move(v, *id, m.at),
        MenuOf::BoardCard(id) => list(v, "board-card-menu", m.at, 216.0, None, 0.0, board_card(v, *id)),
        MenuOf::BoardMove(id) => board_move(v, *id, m.at),
        MenuOf::BoardTags => super::board::tags_menu(v, m.at),
        MenuOf::RecentVault(path) => list(v, "recent-menu", m.at, 196.0, None, 0.0, recent_vault(path)),
        MenuOf::Tab(t) => list(v, "tab-menu", m.at, 208.0, None, 0.0, tab_menu(v, t, m.at)),
        MenuOf::TableCopy(line) => list(v, "table-copy-menu", m.at, 168.0, None, 0.0, table_copy(*line)),
        MenuOf::NoteSort => list(v, "sort-menu", m.at, 160.0, None, 0.0, note_sort_menu(v)),
        MenuOf::AttachmentFilter => list(v, "att-filter-menu", m.at, 188.0, None, 0.0, attachment_filter_menu(v)),
        MenuOf::AttachmentSort => list(v, "att-sort-menu", m.at, 160.0, None, 0.0, attachment_sort_menu(v)),
        MenuOf::Attachment(rel) => list(v, "att-menu", m.at, 212.0, None, 0.0, attachment_tile_menu(v, rel)),
    };
    Card { el: el.transition(motion::modal_fade(source)), plane: None }
}

fn into_component_entries(entries: Vec<Entry>) -> Vec<super::components::MenuEntry> {
    entries
        .into_iter()
        .map(|e| match e {
            Entry::Sep => super::components::MenuEntry::Sep,
            Entry::Row(it) => super::components::MenuEntry::Row(super::components::MenuItem {
                key: it.key,
                dyn_key: it.dyn_key,
                icon: it.icon,
                dot: it.dot,
                label: it.label,
                keys: it.keys,
                check: it.check,
                submenu: it.submenu.map(|sub| super::components::MenuSubmenu {
                    key: sub.key.to_string(),
                    min_w: sub.min_w,
                    entries: into_component_entries(sub.entries),
                }),
                enabled: it.enabled,
                destructive: it.destructive,
                direct: false,
                run: it.run,
            }),
        })
        .collect()
}

/// Delegates to canonical [`super::components::menu_list`].
fn list(v: V, key: &str, at: (f32, f32), min_w: f32, head: Option<El>, head_h: f32, entries: Vec<Entry>) -> El {
    super::components::menu_list(v, key, Some(at), min_w, head, head_h, into_component_entries(entries))
}

/// The vault label's menu, where it was opened: the folder's path, then Switch folder and New
/// folder, which names a folder at the root and unfolds a folded vault first (SB-110, SB-111).
fn folder(v: V, at: (f32, f32)) -> El {
    let p = v.p;
    let path = v.s.vault.as_ref().map_or(String::new(), |x| crate::store::tilde(&x.path));
    let min_w: f32 = 228.0;
    let head_style = literal(panel::BODY_SMALL).lh(16.0);
    // Keep the path header to a single head-truncated line so long/deep paths never push
    // Switch folder / New folder below a short viewport (F4).
    let head_h = if path.is_empty() { 0.0 } else { (16.0 + space::PX_6 + space::PX_4 + MENU_SEP_H).ceil() };
    let head = (!path.is_empty()).then(|| {
        col()
            .w_full()
            .child(
                text(path.clone())
                    .font(head_style)
                    .color(p.mute)
                    .truncate_head()
                    .w_full()
                    .help_when_truncated(path)
                    .pt(space::PX_6)
                    .px(space::PX_8)
                    .pb(space::PX_4),
            )
            .child(el().w_full().px(space::PX_6).py(space::PX_4).inert().child(el().w_full().h(space::PX_1).fill(p.line)))
    });
    let entries = vec![
        entry(Item { key: Some("menu-switch"), ..item(&icons::FOLDER_OPEN, "Switch folder…", Box::new(|s, tx| s.go_welcome(tx))) }),
        entry(Item {
            key: Some("menu-new-folder"),
            ..item(
                &icons::FOLDER_PLUS,
                "New folder",
                Box::new(|s, tx| {
                    s.persist.sidebar.unfold(crate::sidebar::Section::Vault);
                    s.start_new_folder("", tx);
                }),
            )
        }),
    ];
    list(v, "vault-menu", at, min_w, head, head_h, entries)
}

/// A recent folder row's context menu on the welcome screen.
fn recent_vault(path: &std::path::Path) -> Vec<Entry> {
    let p = path.to_path_buf();
    vec![entry(Item {
        key: Some("menu-forget"),
        destructive: true,
        ..item(&icons::CLOSE, "Remove from recent", Box::new(move |s, tx| s.forget_vault(&p, tx)))
    })]
}

/// Shared lock actions for a note path in the file tree or Open shelf tab menu.
fn lock_menu_items(v: V, path: &str) -> Vec<Item> {
    let mut items = Vec::new();
    let lock_key = Some(v.s.keymap.label("note.lock")).filter(|k| !k.is_empty());
    if v.s.note_unlocked(path) {
        let (p1, p2, p3) = (path.to_string(), path.to_string(), path.to_string());
        items.push(Item {
            key: Some("menu-lock-now"),
            keys: lock_key,
            ..item(&icons::LOCK, "Lock now", Box::new(move |s, tx| s.relock_path(&p1, tx)))
        });
        items.push(Item {
            key: Some("menu-change-pass"),
            ..item(&icons::KEY, "Change password…", Box::new(move |s, tx| {
                if s.active.as_deref() != Some(p2.as_str()) {
                    s.open_file(&p2, None, tx);
                }
                s.ask_change_password(tx);
            }))
        });
        items.push(Item {
            key: Some("menu-remove-pass"),
            ..item(&icons::LOCK_OPEN, "Remove password", Box::new(move |s, tx| {
                if s.active.as_deref() != Some(p3.as_str()) {
                    s.open_file(&p3, None, tx);
                }
                s.ask_remove_password(tx);
            }))
        });
    } else if !v.s.note_locked(path) {
        let p1 = path.to_string();
        items.push(Item {
            key: Some("menu-lock"),
            keys: lock_key,
            ..item(&icons::LOCK, "Lock with password…", Box::new(move |s, tx| {
                if s.active.as_deref() != Some(p1.as_str()) {
                    s.open_file(&p1, None, tx);
                }
                s.ask_lock(tx);
            }))
        });
    }
    items
}

/// Shared `Move to ›` destination folder rows (`1..9` shortcuts on the first 9, full list scrolls
/// cleanly under `vh - 32` via native `El::scroll_fade`).
fn move_to_entries(v: V, note_path: &str, key_prefix: &str) -> Vec<Entry> {
    let cur_dir = md::dir(note_path);
    let mut folders: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    folders.insert(String::new());
    if let Some(vault) = &v.s.vault {
        for f in &vault.folders {
            if !f.is_empty() && f != crate::images::ATTACHMENTS && !f.starts_with(&format!("{}/", crate::images::ATTACHMENTS)) {
                folders.insert(f.clone());
            }
        }
        for path in vault.files().keys() {
            let mut d = md::dir(path).to_string();
            while !d.is_empty() {
                folders.insert(d.clone());
                d = md::dir(&d).to_string();
            }
        }
    }
    let dests: Vec<String> = folders.into_iter().filter(|f| f.as_str() != cur_dir).collect();
    if dests.is_empty() {
        return vec![entry(Item {
            enabled: false,
            ..item(&icons::FOLDER, "No other folders", Box::new(|_, _| {}))
        })];
    }
    dests
        .into_iter()
        .enumerate()
        .map(|(idx, folder)| {
            let from = note_path.to_string();
            let target = folder.clone();
            let display = if folder.is_empty() { "Folder root".to_string() } else { folder };
            entry(Item {
                dyn_key: Some(format!("{key_prefix}-{idx}")),
                keys: (idx < 9).then(|| (idx + 1).to_string()),
                ..item(&icons::FOLDER, display, Box::new(move |s, tx| s.move_note(&from, &target, tx)))
            })
        })
        .collect()
}

/// Shared `Export ›` submenu rows (`Markdown` / `HTML`).
fn export_entries(note_path: &str, key_prefix: &str) -> Vec<Entry> {
    let p_md = note_path.to_string();
    let p_html = note_path.to_string();
    vec![
        entry(Item {
            dyn_key: Some(format!("{key_prefix}-markdown")),
            ..item(&icons::FILE_TEXT, "Markdown", Box::new(move |s, tx| s.export_note_markdown(&p_md, tx)))
        }),
        entry(Item {
            dyn_key: Some(format!("{key_prefix}-html")),
            ..item(&icons::CODE, "HTML", Box::new(move |s, tx| s.export_note_html(&p_html, tx)))
        }),
    ]
}

/// An Open shelf tab's context menu: note actions, `Move to ›` & `Export ›` submenus, lock actions,
/// then tab close actions.
fn tab_menu(v: V, t: &crate::app::Shelved, _at: (f32, f32)) -> Vec<Entry> {
    let mut entries = Vec::new();
    if let crate::app::Shelved::Tab(p) = t {
        let p1 = p.clone();
        entries.push(entry(Item {
            key: Some("menu-tab-rename"),
            ..item(&icons::PENCIL, "Rename", Box::new(move |s, tx| s.rename_note_path(&p1, tx)))
        }));
        entries.push(entry(submenu_item(
            "menu-tab-move",
            &icons::ARROW_RIGHT,
            "Move to",
            "menu-tab-move-sub",
            184.0,
            move_to_entries(v, p, "menu-tab-move-dir"),
        )));
        entries.push(entry(Item {
            enabled: !v.s.note_locked(p),
            ..submenu_item(
                "menu-tab-export",
                &icons::EXTERNAL,
                "Export",
                "menu-tab-export-sub",
                168.0,
                export_entries(p, "menu-tab-export"),
            )
        }));
    } else if let crate::app::Shelved::File(f) = t
        && v.s.note_path().as_deref() == Some(f.as_path())
        && let Some(a) = v.s.active.as_deref()
    {
        entries.push(entry(Item {
            enabled: !v.s.note_locked(a),
            ..submenu_item(
                "menu-tab-export",
                &icons::EXTERNAL,
                "Export",
                "menu-tab-export-sub",
                168.0,
                export_entries(a, "menu-tab-export"),
            )
        }));
    }
    let (t1, t2, t3) = (t.clone(), t.clone(), t.clone());
    entries.push(entry(Item {
        key: Some("menu-tab-copy-path"),
        ..item(&icons::COPY, "Copy path", Box::new(move |s, tx| s.copy_shelved_path(&t1, tx)))
    }));
    if let crate::app::Shelved::Tab(p) = t {
        let pinned = v.s.is_pinned(p);
        let pin_path = p.clone();
        entries.push(entry(Item {
            key: Some("menu-tab-pin"),
            ..item(
                &icons::PIN,
                if pinned { "Unpin note" } else { "Pin note" },
                Box::new(move |s, _| s.toggle_pin(&pin_path)),
            )
        }));
    }
    let lock_items = match t {
        crate::app::Shelved::Tab(p) => lock_menu_items(v, p),
        crate::app::Shelved::Attachments => Vec::new(),
        crate::app::Shelved::File(f) => {
            if v.s.note_path().as_deref() == Some(f.as_path())
                && let Some(a) = v.s.active.as_deref()
            {
                lock_menu_items(v, a)
            } else {
                Vec::new()
            }
        }
    };
    if !lock_items.is_empty() {
        push_sep(&mut entries);
        entries.extend(lock_items.into_iter().map(entry));
    }
    push_sep(&mut entries);
    let close_key = Some(v.s.keymap.label("app.close-tab")).filter(|k| !k.is_empty());
    entries.push(entry(Item {
        key: Some("menu-tab-close"),
        keys: close_key,
        ..item(&icons::CLOSE, "Close", Box::new(move |s, tx| {
            s.close_shelved(&t2);
            s.keys_to_note(tx);
        }))
    }));
    entries.push(entry(Item {
        key: Some("menu-tab-close-others"),
        enabled: v.s.shelf().len() > 1,
        ..item(&icons::CLOSE, "Close others", Box::new(move |s, tx| s.close_other_shelved(&t3, tx)))
    }));
    entries.push(entry(Item {
        key: Some("menu-tab-close-all"),
        enabled: !v.s.shelf().is_empty(),
        ..item(&icons::CLOSE, "Close all tabs", Box::new(|s, tx| s.close_all_tabs(tx)))
    }));
    entries
}

/// The tree's menu: grouped into create, organise/lock, and destructive actions.
fn tree(v: V, on: &MenuOn, at: (f32, f32)) -> Vec<Entry> {
    match on.clone() {
        MenuOn::Folder(f) if f == crate::images::ATTACHMENTS => vec![
            entry(Item {
                key: Some("menu-open-gallery"),
                ..item(&icons::IMAGE, "Open gallery", Box::new(|s, tx| s.open_attachments(tx)))
            }),
            entry(Item {
                key: Some("menu-copy-attachments-path"),
                ..item(
                    &icons::COPY,
                    "Copy path",
                    Box::new(|s, tx| s.copy_shelved_path(&crate::app::Shelved::Attachments, tx)),
                )
            }),
        ],
        MenuOn::Folder(f) => {
            let (f2, f3, f4) = (f.clone(), f.clone(), f.clone());
            vec![
                entry(item(&icons::FILE_PLUS, "New note here", Box::new(move |s, tx| s.new_note_in(Some(&f), None, tx)))),
                entry(item(&icons::FOLDER_PLUS, "New folder here", Box::new(move |s, tx| s.start_new_folder(&f2, tx)))),
                Entry::Sep,
                entry(Item {
                    key: Some("menu-rename-folder"),
                    ..item(&icons::PENCIL, "Rename folder", Box::new(move |s, tx| s.start_rename_folder(&f3, tx)))
                }),
                Entry::Sep,
                entry(Item {
                    destructive: true,
                    ..item(&icons::TRASH, "Delete folder", Box::new(move |s, tx| s.ask_delete_folder(&f4, at, tx)))
                }),
            ]
        }
        MenuOn::Note(n) => {
            let (n1, n2) = (n.clone(), n.clone());
            let mut entries = vec![
                entry(item(&icons::FILE_PLUS, "New note here", Box::new(move |s, tx| s.new_note_in(Some(md::dir(&n1)), None, tx)))),
                Entry::Sep,
                entry(item(&icons::PENCIL, "Rename", Box::new(move |s, tx| {
                    s.open_file(&n2, None, tx);
                    s.start_rename(tx);
                }))),
                entry(submenu_item(
                    "menu-move-folder",
                    &icons::ARROW_RIGHT,
                    "Move to",
                    "menu-move-folder-sub",
                    184.0,
                    move_to_entries(v, &n, "menu-move-dir"),
                )),
                entry(Item {
                    enabled: !v.s.note_locked(&n),
                    ..submenu_item(
                        "menu-export",
                        &icons::EXTERNAL,
                        "Export",
                        "menu-export-sub",
                        168.0,
                        export_entries(&n, "menu-export"),
                    )
                }),
                {
                    let pinned = v.s.is_pinned(&n);
                    let pin_path = n.clone();
                    entry(Item {
                        key: Some("menu-pin-note"),
                        ..item(
                            &icons::PIN,
                            if pinned { "Unpin note" } else { "Pin note" },
                            Box::new(move |s, _| s.toggle_pin(&pin_path)),
                        )
                    })
                },
            ];
            let lock_items = lock_menu_items(v, &n);
            if !lock_items.is_empty() {
                push_sep(&mut entries);
                entries.extend(lock_items.into_iter().map(entry));
            }
            push_sep(&mut entries);
            entries.push(entry(Item {
                key: Some("menu-delete-note"),
                destructive: true,
                ..item(&icons::TRASH, "Delete note", Box::new(move |s, tx| {
                    s.delete_path(&n);
                    s.row_deleted(tx);
                }))
            }));
            entries
        }
        MenuOn::Root => vec![
            entry(item(&icons::FILE_PLUS, "New note", Box::new(|s, tx| s.new_note_in(Some(""), None, tx)))),
            entry(item(&icons::FOLDER_PLUS, "New folder", Box::new(|s, tx| s.start_new_folder("", tx)))),
        ],
    }
}

/// The editor's menu (WR-135, SHEET-032): Clipboard (Cut, Copy, Paste), History & selection
/// (Undo, Redo, Select all), and Follow link when over a link in Source. Cut/Copy/Paste stay
/// first so Paste remains `tm-2`.
fn edit(v: V) -> Vec<Entry> {
    let selected = v.s.edit_menu_selected();
    let send = |c: char, shift: bool| -> Run {
        // As Rune's own field menu sends them.
        let mods = rune::Mods { cmd: true, ctrl: !cfg!(target_os = "macos"), shift, ..rune::Mods::default() };
        Box::new(move |_, tx| tx.send_key(rune::KeyEvent { key: rune::Key::Command(c), mods }))
    };
    let mut entries = vec![
        entry(Item { keys: Some(keymap::cmd_label('x')), enabled: selected, ..item(&icons::SCISSORS, "Cut", send('x', false)) }),
        entry(Item { keys: Some(keymap::cmd_label('c')), enabled: selected, ..item(&icons::COPY, "Copy", send('c', false)) }),
        entry(Item { keys: Some(keymap::cmd_label('v')), ..item(&icons::CLIPBOARD, "Paste", send('v', false)) }),
    ];
    if v.s.writing() {
        entries.push(entry(Item {
            key: Some("menu-copy-html"),
            ..item(&icons::CODE, "Copy as rich text / HTML", Box::new(App::copy_selection_or_note_rich_html))
        }));
    }
    entries.extend([
        Entry::Sep,
        entry(Item { keys: Some(keymap::cmd_label('z')), ..item(&icons::RESET, "Undo", send('z', false)) }),
        entry(Item { keys: Some(keymap::label_of("Ctrl+Shift+Z")), ..item(&icons::REDO, "Redo", send('z', true)) }),
        entry(Item { keys: Some(keymap::cmd_label('a')), ..item(&icons::SELECTION_ALL, "Select all", send('a', false)) }),
    ]);
    let in_source_editor = v.s.sheet().is_none() && v.s.mode == crate::app::Mode::Source;
    if in_source_editor {
        let key_of = |id: &str| Some(v.s.keymap.label(id)).filter(|k| !k.is_empty());
        let st = v.s.settings();
        entries.push(Entry::Sep);
        entries.push(entry(Item {
            key: Some("menu-paragraph-focus"),
            keys: key_of("writer.paragraph-focus"),
            check: Some(super::components::MenuCheck::Checkbox(st.paragraph_focus)),
            ..item(&icons::FOCUS, "Paragraph focus", Box::new(App::toggle_paragraph_focus))
        }));
        entries.push(entry(Item {
            key: Some("menu-typewriter"),
            keys: key_of("writer.typewriter"),
            check: Some(super::components::MenuCheck::Checkbox(st.typewriter_scroll)),
            ..item(&icons::TYPEWRITER, "Typewriter scrolling", Box::new(App::toggle_typewriter))
        }));
    }
    let has_link = in_source_editor
        && v.s.active.as_deref().and_then(|a| v.s.edits.get(a)).is_some_and(|e| {
            crate::writer::link_at_caret(&e.text, e.focus.min(e.text.len())).is_some()
        });
    if has_link {
        let follow_key = Some(v.s.keymap.label("writer.follow-link")).filter(|k| !k.is_empty());
        entries.push(Entry::Sep);
        entries.push(entry(Item {
            key: Some("menu-follow-link"),
            keys: follow_key,
            ..item(&icons::EXTERNAL, "Follow link", Box::new(App::follow_link_at_caret))
        }));
    }
    entries
}

/// The block menu (RD-68): Copy group, then Edit group when unlocked. Each row names its key
/// from the active keymap where it has one.
fn block(v: V, line: usize) -> Vec<Entry> {
    use crate::sheet::Scope;
    let keys = |id: &str| Some(v.s.keymap.label(id)).filter(|k| !k.is_empty());
    let with = |ic: &'static Icon, label: &'static str, keys: Option<String>, run: Run| entry(Item { keys, ..item(ic, label, run) });
    let mut entries = vec![
        with(&icons::COPY, "Copy Markdown", keys("reader.copy-block-under-pointer"), Box::new(move |s, tx| s.copy_block(line, tx))),
        with(&icons::FILE_TEXT, "Copy text", None, Box::new(move |s, tx| s.copy_block_text(line, tx))),
    ];
    let doc = v.s.doc();
    if let Some(crate::blocks::Kind::Heading { slug, .. }) = doc.blocks.iter().find(|b| b.lines.start == line).map(|b| &b.kind) {
        let slug = slug.clone();
        entries.push(with(&icons::LINK, "Copy link", None, Box::new(move |s, tx| s.copy_heading_link(&slug, tx))));
    }
    if v.s.active.as_deref().is_some_and(|a| !v.s.note_locked(a)) {
        push_sep(&mut entries);
        entries.push(with(&icons::PENCIL, "Edit block", keys("reader.edit-block"), Box::new(move |s, tx| s.edit_block_at(line, Scope::Block, tx))));
        entries.push(with(&icons::EXPAND, "Edit section", keys("reader.edit-section"), Box::new(move |s, tx| s.edit_block_at(line, Scope::Section, tx))));
        push_sep(&mut entries);
        entries.push(entry(Item {
            key: Some("menu-copy-block-html"),
            ..item(&icons::CODE, "Copy as rich text / HTML", Box::new(move |s, tx| s.copy_block_html(line, tx)))
        }));
    }
    entries
}

/// The Preview table `Copy ⌄` menu (`P-PRV-04`): Markdown, CSV, and TSV.
fn table_copy(line: usize) -> Vec<Entry> {
    use crate::blocks::TableFormat;
    vec![
        entry(Item {
            key: Some("menu-table-copy-md"),
            ..item(&icons::FILE_TEXT, "Markdown", Box::new(move |s, tx| s.copy_table(line, TableFormat::Markdown, tx)))
        }),
        entry(Item {
            key: Some("menu-table-copy-csv"),
            ..item(&icons::ROWS, "CSV", Box::new(move |s, tx| s.copy_table(line, TableFormat::Csv, tx)))
        }),
        entry(Item {
            key: Some("menu-table-copy-tsv"),
            ..item(&icons::ROWS, "TSV", Box::new(move |s, tx| s.copy_table(line, TableFormat::Tsv, tx)))
        }),
    ]
}

/// The sidebar note tree sort menu (`P-SIDE-03`): A–Z, Modified, and Created with radio indicators.
fn note_sort_menu(v: V) -> Vec<Entry> {
    use super::components::MenuCheck;
    use crate::sidebar::NoteSort;
    let cur = v.s.note_sort;
    vec![
        entry(Item {
            key: Some("menu-sort-name"),
            check: Some(MenuCheck::Radio(cur == NoteSort::Name)),
            ..item(&icons::SORT, NoteSort::Name.label(), Box::new(|s, _| s.set_note_sort(NoteSort::Name)))
        }),
        entry(Item {
            key: Some("menu-sort-modified"),
            check: Some(MenuCheck::Radio(cur == NoteSort::Modified)),
            ..item(&icons::CLOCK, NoteSort::Modified.label(), Box::new(|s, _| s.set_note_sort(NoteSort::Modified)))
        }),
        entry(Item {
            key: Some("menu-sort-created"),
            check: Some(MenuCheck::Radio(cur == NoteSort::Created)),
            ..item(&icons::CALENDAR, NoteSort::Created.label(), Box::new(|s, _| s.set_note_sort(NoteSort::Created)))
        }),
    ]
}

fn attachment_filter_menu(v: V) -> Vec<Entry> {
    use super::components::MenuCheck;
    use crate::attachments::AttachmentFilter;
    let cur = v.s.attachments.filter;
    let inv = v.s.attachments_inventory();
    let unlinked_lbl = format!("Unlinked · {}", inv.unlinked_count);
    vec![
        entry(Item {
            key: Some(AttachmentFilter::All.key()),
            check: Some(MenuCheck::Radio(cur == AttachmentFilter::All)),
            ..item(&icons::FUNNEL, "All", Box::new(|s, tx| {
                s.set_attachment_filter(AttachmentFilter::All);
                s.keys_to_note(tx);
            }))
        }),
        entry(Item {
            key: Some(AttachmentFilter::Images.key()),
            check: Some(MenuCheck::Radio(cur == AttachmentFilter::Images)),
            ..item(&icons::IMAGE, "Images", Box::new(|s, tx| {
                s.set_attachment_filter(AttachmentFilter::Images);
                s.keys_to_note(tx);
            }))
        }),
        entry(Item {
            key: Some(AttachmentFilter::Files.key()),
            check: Some(MenuCheck::Radio(cur == AttachmentFilter::Files)),
            ..item(&icons::FILE_TEXT, "Files", Box::new(|s, tx| {
                s.set_attachment_filter(AttachmentFilter::Files);
                s.keys_to_note(tx);
            }))
        }),
        entry(Item {
            key: Some(AttachmentFilter::Unlinked.key()),
            check: Some(MenuCheck::Radio(cur == AttachmentFilter::Unlinked)),
            ..item(&icons::CIRCLE_DASHED, unlinked_lbl, Box::new(|s, tx| {
                s.set_attachment_filter(AttachmentFilter::Unlinked);
                s.keys_to_note(tx);
            }))
        }),
    ]
}

fn attachment_sort_menu(v: V) -> Vec<Entry> {
    use super::components::MenuCheck;
    use crate::attachments::AttachmentSort;
    let cur = v.s.attachments.sort;
    vec![
        entry(Item {
            key: Some(AttachmentSort::Name.key()),
            check: Some(MenuCheck::Radio(cur == AttachmentSort::Name)),
            ..item(&icons::SORT, AttachmentSort::Name.label(), Box::new(|s, tx| {
                s.set_attachment_sort(AttachmentSort::Name);
                s.keys_to_note(tx);
            }))
        }),
        entry(Item {
            key: Some(AttachmentSort::Modified.key()),
            check: Some(MenuCheck::Radio(cur == AttachmentSort::Modified)),
            ..item(&icons::CLOCK, AttachmentSort::Modified.label(), Box::new(|s, tx| {
                s.set_attachment_sort(AttachmentSort::Modified);
                s.keys_to_note(tx);
            }))
        }),
        entry(Item {
            key: Some(AttachmentSort::Size.key()),
            check: Some(MenuCheck::Radio(cur == AttachmentSort::Size)),
            ..item(&icons::FILE_TEXT, AttachmentSort::Size.label(), Box::new(|s, tx| {
                s.set_attachment_sort(AttachmentSort::Size);
                s.keys_to_note(tx);
            }))
        }),
    ]
}

fn attachment_tile_menu(v: V, rel: &str) -> Vec<Entry> {
    let item_opt = v
        .s
        .attachments_inventory()
        .items
        .iter()
        .find(|i| i.rel == rel)
        .cloned();
    let Some(att) = item_opt else {
        return Vec::new();
    };
    let rel_open = att.rel.clone();
    let rel_jump = att.rel.clone();
    let rel_copy = att.rel.clone();
    let rel_reveal = att.rel.clone();
    let rel_del = att.rel.clone();
    let mut entries = Vec::new();
    if att.is_image {
        entries.push(entry(Item {
            key: Some("menu-att-open"),
            keys: Some("Space".into()),
            ..item(&icons::EYE, "Preview", Box::new(move |s, tx| {
                s.attachments.selected = Some(rel_open.clone());
                s.attachments_open_lightbox(tx);
            }))
        }));
    }
    if !att.backlinks.is_empty() {
        entries.push(entry(Item {
            key: Some("menu-att-jump"),
            keys: Some("↵".into()),
            ..item(&icons::ARROW_RIGHT, "Open linking note", Box::new(move |s, tx| {
                s.attachments.selected = Some(rel_jump.clone());
                s.attachments_jump_primary_note(tx);
            }))
        }));
    }
    push_sep(&mut entries);
    entries.push(entry(Item {
        key: Some("menu-att-copy"),
        keys: Some(keymap::label_of("Ctrl+C")),
        ..item(&icons::COPY, "Copy link", Box::new(move |s, tx| {
            s.attachments.selected = Some(rel_copy.clone());
            s.attachments_copy_link(tx);
        }))
    }));
    entries.push(entry(Item {
        key: Some("menu-att-reveal"),
        ..item(&icons::EXTERNAL, "Show in folder", Box::new(move |s, tx| {
            s.attachments.selected = Some(rel_reveal.clone());
            s.attachments_reveal_in_folder(tx);
        }))
    }));
    push_sep(&mut entries);
    entries.push(entry(Item {
        key: Some("menu-att-delete"),
        keys: Some(keymap::label_of("Delete")),
        destructive: true,
        ..item(&icons::TRASH, "Move to trash", Box::new(move |s, tx| {
            s.attachments.selected = Some(rel_del.clone());
            s.attachments_delete_selected(tx);
        }))
    }));
    entries
}

/// A map node's menu (MAP-062): grouped into Structure & Edit, Convert, Clipboard, and Delete.
/// The footnotes group folds and copies; a footnote edits and copies.
fn node(v: V, id: crate::map::NodeId) -> Vec<Entry> {
    use crate::map::NodeKind;
    use crate::map_app::Place;
    let t = v.s.map_tree();
    let Some(i) = t.find(id) else { return Vec::new() };
    let n = &t.nodes[i];
    let on = |key: &'static str, ic: &'static Icon, label: &'static str, keymap_id: &str, enabled: bool, destructive: bool, run: fn(&mut App, usize, &mut rune::Tx)| Item {
        key: Some(key),
        keys: Some(v.s.keymap.label(keymap_id)).filter(|k| !k.is_empty()),
        enabled,
        destructive,
        ..item(ic, label, Box::new(move |s, tx| if let Some(i) = s.map_pick(id, tx) { run(s, i, tx) }))
    };
    let in_multi = v.s.map_view().is_some_and(|m| m.multi_sel.contains(&id));
    let folded = v.s.map_view().is_some_and(|m| m.folds.whole(id));
    let fold_icon = if folded { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT };
    let fold = (!n.children.is_empty()).then(|| {
        if in_multi {
            on("menu-fold", fold_icon, if folded { "Unfold" } else { "Fold" }, "map.toggle-fold", true, false, |s, _, tx| s.map_toggle_selected(false, tx))
        } else {
            on("menu-fold", fold_icon, if folded { "Unfold" } else { "Fold" }, "map.toggle-fold", true, false, |s, i, tx| s.map_toggle(i, None, false, tx))
        }
    });
    let copy = on("menu-copy", &icons::COPY, "Copy Markdown", "map.copy-node", true, false, |s, _, tx| s.map_copy(false, tx));
    let is_media = matches!(&n.body, crate::map::Body::Card(bl) if matches!(bl.kind, crate::blocks::Kind::Image { .. } | crate::blocks::Kind::Gallery { .. }));
    let preview = on("menu-preview", &icons::EYE, "Preview", "map.preview", true, false, |s, i, tx| s.map_preview_node(i, tx));
    let edit = if is_media {
        on("menu-edit", &icons::PENCIL, "Edit", "map.edit", true, false, |s, _, tx| s.map_edit_sheet(tx))
    } else {
        on("menu-edit", &icons::PENCIL, "Edit", "map.edit", true, false, |s, i, tx| s.map_edit_node(i, tx))
    };
    match n.kind {
        NodeKind::Footnotes => fold.into_iter().chain([preview, copy]).map(entry).collect(),
        NodeKind::Footnote { .. } => vec![entry(preview), entry(edit), entry(copy)],
        _ => {
            let root = i == crate::map::ROOT;
            let virtual_root = n.kind == NodeKind::Root;
            let mut entries = vec![entry(on("menu-add-child", &icons::PLUS, "Add child", "map.add-child", crate::map::takes_children(&t, i), false, |s, _, tx| s.map_add(Place::Child, tx)))];
            if !root {
                entries.push(entry(on("menu-add-sibling", &icons::PLUS, "Add sibling", "map.add-sibling", true, false, |s, _, tx| s.map_add(Place::After, tx))));
            }
            entries.push(entry(preview));
            entries.push(entry(edit));
            if !virtual_root {
                entries.push(entry(on("menu-edit-branch", &icons::MAP, "Edit branch in sheet", "map.edit-subtree", true, false, |s, i, tx| s.map_edit_branch_node(i, tx))));
            }
            if root && t.props > 0 {
                entries.push(entry(Item {
                    key: Some("menu-properties"),
                    ..item(&icons::GEAR, "Edit properties", Box::new(|s, tx| s.map_props(tx)))
                }));
            }
            if let Some(f) = fold {
                entries.push(entry(f));
            }
            if !root && !v.s.active_locked() && crate::map::can_convert(&t, i) {
                use crate::blocks::Task;
                use crate::map::{BlockKind, NewKind};
                let mut conv = Vec::new();
                if !matches!(n.kind, NodeKind::Block(BlockKind::Paragraph)) {
                    conv.push(on("menu-convert-para", &icons::PARAGRAPH, "Convert to paragraph", "map.paragraph", true, false, |s, _, tx| s.map_convert(NewKind::Paragraph, tx)));
                }
                if !matches!(n.kind, NodeKind::Heading { .. }) {
                    conv.push(on("menu-convert-heading", &icons::HEADING, "Convert to heading", "map.heading-2", true, false, |s, _, tx| s.map_convert(NewKind::Heading(2), tx)));
                }
                if !matches!(n.kind, NodeKind::Item { ordered: false, task, .. } if task != Task::None) {
                    conv.push(on("menu-convert-task", &icons::TASK, "Convert to task", "map.task", true, false, |s, _, tx| s.map_convert(NewKind::Task, tx)));
                }
                if !matches!(n.kind, NodeKind::Item { ordered: false, task: Task::None, .. }) {
                    conv.push(on("menu-convert-bullet", &icons::BULLETS, "Convert to bulleted list", "map.bulleted", true, false, |s, _, tx| s.map_convert(NewKind::Bullet, tx)));
                }
                if !matches!(n.kind, NodeKind::Item { ordered: true, .. }) {
                    conv.push(on("menu-convert-number", &icons::NUMBERS, "Convert to numbered list", "map.numbered", true, false, |s, _, tx| s.map_convert(NewKind::Number, tx)));
                }
                if !conv.is_empty() {
                    push_sep(&mut entries);
                    entries.extend(conv.into_iter().map(entry));
                }
            }
            push_sep(&mut entries);
            if !root && !v.s.active_locked() {
                entries.push(entry(on("menu-cut", &icons::SCISSORS, "Cut", "map.cut", true, false, |s, _, tx| s.map_cut(tx))));
            }
            entries.push(entry(copy));
            entries.push(entry(on("menu-copy-branch", &icons::MAP, "Copy branch", "map.copy-subtree", true, false, |s, _, tx| s.map_copy(true, tx))));
            if !v.s.active_locked() {
                entries.push(entry(on("menu-paste", &icons::CLIPBOARD, "Paste", "map.paste", true, false, |s, _, tx| s.map_paste_menu(tx))));
            }
            if !root {
                push_sep(&mut entries);
                entries.push(entry(on("menu-delete", &icons::TRASH, "Delete", "map.delete", true, true, |s, _, tx| s.map_delete(tx))));
            }
            entries
        }
    }
}

/// A board card's menu (BRD-028, decision 0016): View & Edit (single-card on `id`), Tags, Copy,
/// Move to <Column>, and Delete (batch-aware when `id` is in `multi_sel`).
fn board_card(v: V, id: crate::map::NodeId) -> Vec<Entry> {
    let (t, model) = v.s.board_model();
    let Some(i) = t.find(id) else { return Vec::new() };
    let Some(card) = model.card(i) else { return Vec::new() };
    let in_multi = v.s.board.multi_sel.contains(&id);
    let targets: Vec<usize> = if in_multi {
        let sel = v.s.board_selected_cards(&t, &model);
        if sel.is_empty() { vec![i] } else { sel }
    } else {
        vec![i]
    };
    let key_of = |act: &str| Some(v.s.keymap.label(act)).filter(|k| !k.is_empty());

    let mut entries = vec![
        entry(Item {
            key: Some("menu-board-open"),
            keys: key_of("board.open"),
            ..item(&icons::EYE, "Open", Box::new(move |s, tx| s.board_open_card(id, false, tx)))
        }),
        entry(Item {
            key: Some("menu-board-edit"),
            keys: key_of("board.edit"),
            ..item(&icons::PENCIL, "Edit", Box::new(move |s, tx| s.board_open_card(id, true, tx)))
        }),
        entry(Item {
            key: Some("menu-board-tags"),
            keys: key_of("board.tags"),
            ..item(&icons::TAG, "Tags…", Box::new(move |s, tx| {
                if in_multi {
                    s.board_open_tag_picker(tx);
                } else {
                    s.board_clear_multi();
                    s.board_select(id);
                    s.board_open_tag_picker_for(vec![id], tx);
                }
            }))
        }),
    ];
    if !card.subtasks.is_empty() {
        let expanded = v.s.board_is_expanded(id);
        let ic = if expanded { &icons::CHEVRON_RIGHT } else { &icons::CHEVRON_DOWN };
        entries.push(entry(Item {
            key: Some("menu-board-fold"),
            keys: key_of("board.toggle-fold"),
            ..item(
                ic,
                if expanded { "Fold subtasks" } else { "Unfold subtasks" },
                Box::new(move |s, tx| {
                    if in_multi {
                        s.board_toggle_selected_fold(tx);
                    } else {
                        s.board_toggle_fold(id, tx);
                    }
                }),
            )
        }));
    }
    push_sep(&mut entries);
    entries.push(entry(Item {
        key: Some("menu-board-copy"),
        keys: key_of("board.copy"),
        ..item(&icons::COPY, "Copy", Box::new(move |s, tx| {
            if !in_multi {
                s.board_clear_multi();
                s.board_select(id);
            }
            s.board_copy(tx);
        }))
    }));

    let mut moves = Vec::new();
    for (ci, col) in model.columns.iter().enumerate() {
        let any_movable = targets.iter().any(|&ti| {
            !(model.find_card_column(ti) == Some(ci)
                && model.find_card_slot(ti).is_some_and(|(p, _)| p == crate::board::SlotParent::Column(ci)))
        });
        if !any_movable {
            continue;
        }
        let target_slot = crate::board::Slot { parent: crate::board::SlotParent::Column(ci), index: col.cards.len() };
        let allowed = targets
            .iter()
            .any(|&ti| crate::board::nearest_allowed(&model, &t, ti, target_slot).is_some());
        let target_key = col.key_id(&t);
        let col_name = t.nodes[col.heading].label.clone();
        moves.push(Item {
            dyn_key: Some(format!("menu-board-move-{target_key}")),
            enabled: allowed,
            ..item(
                &icons::ARROW_RIGHT,
                format!("Move to {col_name}"),
                Box::new(move |s, tx| s.board_move_card_to_column(id, target_key, tx)),
            )
        });
    }
    if !moves.is_empty() {
        push_sep(&mut entries);
        entries.extend(moves.into_iter().map(entry));
    }

    push_sep(&mut entries);
    entries.push(entry(Item {
        key: Some("menu-board-delete"),
        keys: key_of("board.delete"),
        destructive: true,
        ..item(&icons::TRASH, "Delete", Box::new(move |s, tx| {
            if !in_multi {
                s.board_clear_multi();
                s.board_select(id);
            }
            s.board_delete(tx);
        }))
    }));
    entries
}

/// Shared uppercase caption header + hairline divider for lightweight quick-picker popups.
fn picker_head(title: &str, p: &crate::theme::Pal) -> (Option<El>, f32) {
    super::components::picker_head(title, p)
}

/// Quick-move column picker popup (`M` in Board mode): lists destination columns with each
/// column's branch-colour bar and `1`..`9` single-key shortcuts.
fn board_move(v: V, id: crate::map::NodeId, at: (f32, f32)) -> El {
    let p = v.p;
    let c = crate::roles::Roles::new(p);
    let (t, model) = v.s.board_model();
    let targets: Vec<usize> = if !v.s.board.multi_sel.is_empty() && v.s.board.multi_sel.contains(&id) {
        v.s.board_selected_cards(&t, &model)
    } else {
        t.find(id).filter(|&i| model.card(i).is_some()).into_iter().collect()
    };
    let mut entries = Vec::new();
    if !targets.is_empty() {
        let mut slot_num = 1usize;
        for (ci, col_data) in model.columns.iter().enumerate() {
            let any_movable = targets.iter().any(|&ti| {
                !(model.find_card_column(ti) == Some(ci)
                    && model.find_card_slot(ti).is_some_and(|(p, _)| p == crate::board::SlotParent::Column(ci)))
            });
            if !any_movable {
                continue;
            }
            let target_slot = crate::board::Slot {
                parent: crate::board::SlotParent::Column(ci),
                index: col_data.cards.len(),
            };
            let allowed = targets
                .iter()
                .any(|&ti| crate::board::nearest_allowed(&model, &t, ti, target_slot).is_some());
            let target_key = col_data.key_id(&t);
            let col_name = t.nodes[col_data.heading].label.clone();
            let branch = t.nodes[col_data.heading].branch;
            let bar_col = crate::roles::Roles::readable_on(super::map::branch_color(&c, branch), c.bg, 3.1);
            let shortcut = (slot_num <= 9).then(|| slot_num.to_string());
            slot_num += 1;
            entries.push(entry(Item {
                dyn_key: Some(format!("board-move-col-{target_key}")),
                dot: Some(bar_col),
                keys: shortcut,
                enabled: allowed,
                ..item(
                    &icons::ARROW_RIGHT,
                    col_name,
                    Box::new(move |s, tx| s.board_move_card_to_column(id, target_key, tx)),
                )
            }));
        }
    }
    let title = if targets.len() > 1 {
        format!("Move {} cards to column", targets.len())
    } else {
        "Move to column".to_string()
    };
    let (head, head_h) = picker_head(&title, p);
    list(v, "board-move-menu", at, 208.0, head, head_h, entries)
}

/// Quick-move heading picker popup (`M` in Map mode): lists valid destination headings with each
/// branch's `3 × 12` colour bar and `1`..`9` single-key shortcuts.
fn map_move(v: V, id: crate::map::NodeId, at: (f32, f32)) -> El {
    let p = v.p;
    let c = crate::roles::Roles::new(p);
    let t = v.s.map_tree();
    let targets: Vec<usize> = if v.s.map_view().is_some_and(|mv| !mv.multi_sel.is_empty() && mv.multi_sel.contains(&id)) {
        v.s.map_selected_group(&t)
    } else {
        t.find(id).into_iter().collect()
    };
    let mut entries = Vec::new();
    if !targets.is_empty() {
        let mut slot_num = 1usize;
        for (h, n) in t.nodes.iter().enumerate() {
            if !matches!(n.kind, crate::map::NodeKind::Heading { .. })
                || targets.iter().any(|&g| h >= g && h < t.nodes[g].end)
                || !targets.iter().any(|&g| t.nodes[g].parent != Some(h))
                || !targets.iter().all(|&g| crate::map::zone(&t, g, crate::map::Add::Child(h)).is_ok())
            {
                continue;
            }
            let target_id = n.id;
            let bar_col = crate::roles::Roles::readable_on(super::map::branch_color(&c, n.branch), c.bg, 3.1);
            let shortcut = (slot_num <= 9).then(|| slot_num.to_string());
            slot_num += 1;
            let name = if n.label.is_empty() { "Untitled".to_string() } else { n.label.clone() };
            entries.push(entry(Item {
                dyn_key: Some(format!("map-move-head-{target_id}")),
                dot: Some(bar_col),
                keys: shortcut,
                ..item(
                    &icons::ARROW_RIGHT,
                    name,
                    Box::new(move |s, tx| s.map_move_node_to_heading(id, target_id, tx)),
                )
            }));
        }
    }
    let title = if targets.len() > 1 {
        format!("Move {} nodes to heading", targets.len())
    } else {
        "Move to heading".to_string()
    };
    let (head, head_h) = picker_head(&title, p);
    list(v, "map-move-menu", at, 208.0, head, head_h, entries)
}

/// The tree menu's second step for a folder with notes: what moves to the trash, and two
/// buttons. Tab moves between them, Enter or Space presses the focused one, Esc cancels.
fn confirm_delete_folder(v: V, folder: &str, at: (f32, f32)) -> El {
    let n = v.s.notes_in(folder).len();
    let name = folder.rsplit('/').next().unwrap_or(folder);
    let msg = format!("Move {name} and its {n} {} to the trash?", if n == 1 { "note" } else { "notes" });
    let f = folder.to_string();
    super::components::confirm_popover(v, "tree-menu", at, msg, "tm-cancel", "tm-delete", "Delete", move |s: &mut App, tx| {
        s.close_layer(tx);
        s.delete_folder(&f);
        s.row_deleted(tx);
    })
}

#[cfg(test)]
mod tests {
    use rune::{Env, Key, KeyEvent, Mods, Runtime};

    use crate::app::{App, Mode};
    use crate::layer::point_in_safe_triangle;
    use crate::ui::components::{MENU_PAD, MENU_SUB_GAP, MENU_TRAILING_SLOT, popup_max_h, submenu_pos};

    const DT: f64 = 1.0 / 60.0;

    fn rect_of(rt: &Runtime<App>, key: &str) -> Option<[f32; 4]> {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
            .map(|e| e.rect)
    }

    fn opacity_of(rt: &Runtime<App>, key: &str) -> Option<(f32, bool)> {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .map(|e| (e.opacity, e.exiting))
    }

    fn focused(rt: &Runtime<App>) -> Option<(String, bool)> {
        rt.elements()
            .into_iter()
            .find(|e| e.focused)
            .and_then(|e| e.key.map(|k| (k, e.focus_visible)))
    }

    fn setup_runtime(dir: &std::path::Path, size: (f32, f32), folders: usize) -> Runtime<App> {
        let _ = std::fs::remove_dir_all(dir);
        let vault = dir.join("vault");
        std::fs::create_dir_all(&vault).unwrap();
        std::fs::write(vault.join("Alpha.md"), "# Alpha\n\nSome **bold** text.\n").unwrap();
        for i in 1..=folders {
            let sub = vault.join(format!("Folder-{i:02}"));
            std::fs::create_dir_all(&sub).unwrap();
            std::fs::write(sub.join("item.md"), "# Item\n").unwrap();
        }
        // SAFETY: callers hold `crate::scroll_tests::ENV`.
        unsafe {
            std::env::set_var("HOME", dir);
            std::env::set_var("XDG_CONFIG_HOME", dir.join("cfg"));
            std::env::set_var("XDG_DATA_HOME", dir.join("data"));
            std::env::set_var("XDG_STATE_HOME", dir.join("state"));
        }
        let mut rt = Runtime::new(crate::app::init(), crate::ui::view, size, Env { system_dark: false, scale: 1.0 });
        rt.on_key = Some(crate::keys::on_key);
        rt.poll = Some(|s: &mut App, t, tx| s.poll(t, tx));
        rt.frame(DT);
        let v = vault.clone();
        rt.update(move |s, tx| {
            s.open_vault(v, tx);
            s.open_file("Alpha.md", None, tx);
            s.mode = Mode::Source;
        });
        for _ in 0..4 {
            rt.frame(DT);
        }
        rt
    }

    #[test]
    fn submenu_pos_aligns_first_item_and_flips_near_edge() {
        let parent = [100.0, 80.0, 208.0, 220.0];
        let trigger = [104.0, 146.0, 200.0, 30.0];
        let (sx, sy) = submenu_pos(1280.0, 800.0, parent, trigger, 168.0, 70.0);
        assert_eq!(sx, 100.0 + 208.0 + MENU_SUB_GAP);
        assert_eq!(sy, trigger[1] - MENU_PAD, "submenu top must satisfy y_sub = y_trigger - pad");
        assert_eq!(sy + MENU_PAD, trigger[1], "first submenu item must align horizontally with parent trigger");

        // Near right edge: flips cleanly to left side of parent.
        let near_right = [1040.0, 80.0, 208.0, 220.0];
        let (lx, ly) = submenu_pos(1280.0, 800.0, near_right, trigger, 168.0, 70.0);
        assert_eq!(lx, 1040.0 - MENU_SUB_GAP - 168.0);
        assert_eq!(ly, trigger[1] - MENU_PAD);

        // Tall submenu capped at vh - 32 sits cleanly at y = 16.
        let cap = popup_max_h(320.0);
        assert_eq!(cap, 288.0);
        let (_, ty) = submenu_pos(640.0, 320.0, parent, trigger, 184.0, cap);
        assert_eq!(ty, 16.0);
    }

    #[test]
    fn safe_triangle_hover_intent_geometry() {
        let sub_right = [310.0, 142.0, 184.0, 200.0];
        let origin = (220.0, 160.0);
        assert!(point_in_safe_triangle((265.0, 195.0), origin, sub_right, true), "diagonal toward lower submenu stays in corridor");
        assert!(point_in_safe_triangle((265.0, 155.0), origin, sub_right, true), "straight right stays in corridor");
        assert!(!point_in_safe_triangle((210.0, 200.0), origin, sub_right, true), "moving back left exits corridor");
        assert!(!point_in_safe_triangle((240.0, 380.0), origin, sub_right, true), "steep vertical move below submenu exits corridor");

        let sub_left = [60.0, 142.0, 184.0, 200.0];
        let origin_l = (300.0, 160.0);
        assert!(point_in_safe_triangle((265.0, 195.0), origin_l, sub_left, false), "left-flipped diagonal stays in corridor");
        assert!(!point_in_safe_triangle((315.0, 195.0), origin_l, sub_left, false), "moving right away from left submenu exits corridor");
    }

    #[test]
    fn export_html_converts_markdown_cleanly() {
        let doc = crate::blocks::build("---\ntitle: T\n---\n# Title\n\nHello **world** & `code` <x>.\n");
        let opts = crate::export_html::ExportOpts {
            title: "T",
            pal: crate::theme::theme_pal("paper", false),
            prose_font: "iA Writer Quattro S",
            code_font: "iA Writer Mono S",
            font_size: 16,
            vault_root: None,
            note_dir: "",
            embed_images: false,
        };
        let html = crate::export_html::render_document(&doc, &opts);
        assert!(html.contains("<h1 id=\"title\">Title</h1>"), "got: {html}");
        assert!(html.contains("<strong>world</strong>"), "got: {html}");
        assert!(html.contains("<code>code</code>"), "got: {html}");
        assert!(html.contains("&amp;"), "got: {html}");
    }

    /// P-MOT-02 (1): checkable/radio menu rows reserve a fixed `16 pt` trailing indicator slot so
    /// toggling never shifts labels or menu width horizontally.
    #[test]
    fn reserved_trailing_check_slot_never_shifts_labels_on_toggle() {
        let _env = crate::scroll_tests::ENV.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("quire-pmot02-slot-{}", std::process::id()));
        let mut rt = setup_runtime(&dir, (1280.0, 800.0), 1);

        rt.update(|s, tx| s.focus_editor(tx));
        rt.frame(DT);
        rt.key(KeyEvent { key: Key::Function(10), mods: Mods { shift: true, ..Mods::default() } });
        rt.frame(DT);

        let menu_before = rect_of(&rt, "edit-menu").expect("edit-menu mounted");
        let slot_before = rect_of(&rt, "slot:menu-paragraph-focus").expect("16 pt trailing slot");
        let lbl_before = rect_of(&rt, "lbl:menu-paragraph-focus").expect("label rect");
        let cut_before = rect_of(&rt, "lbl:tm-0").expect("Cut label rect");
        assert!((slot_before[2] - MENU_TRAILING_SLOT).abs() < 0.01, "slot must be 16 pt wide, got {slot_before:?}");

        // Toggle Paragraph focus ON by clicking it.
        let pf = rect_of(&rt, "menu-paragraph-focus").expect("menu-paragraph-focus");
        let (px, py) = (pf[0] + pf[2] / 2.0, pf[1] + pf[3] / 2.0);
        rt.pointer_move(px, py);
        rt.frame(DT);
        rt.pointer_down(px, py);
        rt.pointer_up(px, py);
        rt.frame(DT);
        assert!(rt.state.settings().paragraph_focus, "clicking checkbox menu row toggles setting on");

        // Re-open edit-menu and verify zero horizontal shift on menu width, label, and slot.
        rt.key(KeyEvent { key: Key::Function(10), mods: Mods { shift: true, ..Mods::default() } });
        rt.frame(DT);
        let menu_after = rect_of(&rt, "edit-menu").expect("edit-menu re-opened");
        let slot_after = rect_of(&rt, "slot:menu-paragraph-focus").expect("16 pt trailing slot checked");
        let lbl_after = rect_of(&rt, "lbl:menu-paragraph-focus").expect("label rect checked");
        let cut_after = rect_of(&rt, "lbl:tm-0").expect("Cut label rect after");
        assert!((menu_after[2] - menu_before[2]).abs() < 0.01, "menu width must not shift: {menu_before:?} vs {menu_after:?}");
        assert!((slot_after[2] - MENU_TRAILING_SLOT).abs() < 0.01, "checked slot must stay 16 pt: {slot_after:?}");
        assert!((lbl_after[0] - lbl_before[0]).abs() < 0.01 && (lbl_after[2] - lbl_before[2]).abs() < 0.01, "checkbox label must not shift horizontally: {lbl_before:?} vs {lbl_after:?}");
        assert!((cut_after[0] - cut_before[0]).abs() < 0.01 && (cut_after[2] - cut_before[2]).abs() < 0.01, "sibling action row label must not shift: {cut_before:?} vs {cut_after:?}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// P-MOT-02 (2): trigger-aligned submenus (`Export › Markdown / HTML`, `Move to ›`) align
    /// `y_sub = y_trigger - pad`, support `ArrowRight`/`ArrowLeft` with keyboard-instant motion
    /// (`P-MOT-01`), and preserve hover-intent safe-triangle grace across sibling rows.
    #[test]
    fn trigger_aligned_submenus_arrows_and_hover_intent_grace() {
        let _env = crate::scroll_tests::ENV.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("quire-pmot02-sub-{}", std::process::id()));
        let mut rt = setup_runtime(&dir, (1280.0, 800.0), 3);

        // Open tree-menu on Alpha.md via keyboard Shift+F10.
        rt.update(|_, tx| tx.focus("file:Alpha.md", true));
        rt.frame(DT);
        rt.key(KeyEvent { key: Key::Function(10), mods: Mods { shift: true, ..Mods::default() } });
        rt.frame(DT);
        assert!(rect_of(&rt, "tree-menu").is_some(), "tree-menu must open");

        // Move focus to Export and open submenu with ArrowRight (instant, opacity 1.0 on frame 1).
        rt.update(|_, tx| tx.focus("menu-export", true));
        rt.frame(DT);
        rt.key(KeyEvent { key: Key::Right, mods: Mods::default() });
        rt.frame(DT);

        assert_eq!(opacity_of(&rt, "menu-export-sub"), Some((1.0, false)), "ArrowRight submenu opens at opacity 1.0 on frame 1");
        let trig = rect_of(&rt, "menu-export").expect("menu-export trigger");
        let sub = rect_of(&rt, "menu-export-sub").expect("menu-export-sub panel");
        let first = rect_of(&rt, "menu-export-markdown").expect("first submenu row");
        assert!((sub[1] - (trig[1] - MENU_PAD)).abs() < 0.5, "y_sub must equal y_trigger - pad: sub={sub:?} trig={trig:?}");
        assert!((first[1] - trig[1]).abs() < 0.5, "first submenu item must align horizontally with trigger row: first={first:?} trig={trig:?}");
        assert_eq!(focused(&rt), Some(("menu-export-markdown".into(), true)), "ArrowRight focuses first submenu item");

        // ArrowDown steps to HTML; ArrowLeft closes submenu instantly and refocuses trigger row.
        rt.key(KeyEvent { key: Key::Down, mods: Mods::default() });
        rt.frame(DT);
        assert_eq!(focused(&rt), Some(("menu-export-html".into(), true)));
        rt.key(KeyEvent { key: Key::Left, mods: Mods::default() });
        rt.frame(DT);
        assert_eq!(opacity_of(&rt, "menu-export-sub"), None, "ArrowLeft closes submenu immediately");
        assert_eq!(focused(&rt), Some(("menu-export".into(), true)), "ArrowLeft returns focus to trigger row");

        // Re-open Export › and pick HTML via keyboard Enter -> save dialog writes standalone HTML
        // and toast confirms HTML export.
        rt.key(KeyEvent { key: Key::Right, mods: Mods::default() });
        rt.frame(DT);
        rt.key(KeyEvent { key: Key::Down, mods: Mods::default() });
        rt.frame(DT);
        rt.key(KeyEvent { key: Key::Enter, mods: Mods::default() });
        rt.frame(DT);
        assert!(rt.file_dialog().is_some(), "Export › HTML opens save dialog");
        let out_html = dir.join("Alpha.html");
        rt.resolve_file_dialog(Some(out_html.clone())).unwrap();
        rt.frame(DT);
        assert_eq!(rt.state.reader.toast.as_ref().map(|t| t.0.as_str()), Some("Exported HTML"));
        let exported = std::fs::read_to_string(&out_html).expect("exported HTML file written");
        assert!(exported.starts_with("<!DOCTYPE html>"), "standalone HTML exported");

        // Pointer hover + hover-intent safe-triangle grace: hover Move to ›, then move diagonally
        // across Export › inside the triangle -> Move to › stays open while crossing!
        let row_r = rect_of(&rt, "file:Alpha.md").expect("file:Alpha.md");
        let (rx, ry) = (row_r[0] + row_r[2] / 2.0, row_r[1] + row_r[3] / 2.0);
        rt.secondary_down(rx, ry);
        rt.secondary_up(rx, ry);
        for _ in 0..4 {
            rt.frame(DT);
        }
        let mv = rect_of(&rt, "menu-move-folder").expect("menu-move-folder");
        rt.pointer_move(mv[0] + mv[2] * 0.4, mv[1] + mv[3] * 0.5);
        for _ in 0..10 {
            rt.frame(DT);
        }
        let mv_sub = rect_of(&rt, "menu-move-folder-sub").expect("Move to submenu opens on hover");
        let exp = rect_of(&rt, "menu-export").expect("Export sibling row");
        // Move diagonally down-right across Export row (inside safe triangle toward bottom of mv_sub).
        rt.pointer_move(exp[0] + exp[2] * 0.85, exp[1] + exp[3] * 0.5);
        rt.frame(DT);
        assert!(rect_of(&rt, "menu-move-folder-sub").is_some(), "diagonal hover inside safe triangle must keep Move to submenu open");
        assert!(rect_of(&rt, "menu-export-sub").is_none(), "sibling submenu must not preempt while inside safe triangle");

        // Continuing into Move to submenu clears grace and keeps it open past 0.4 s.
        rt.pointer_move(mv_sub[0] + 24.0, mv_sub[1] + mv_sub[3] * 0.6);
        for _ in 0..30 {
            rt.frame(DT);
        }
        assert!(rect_of(&rt, "menu-move-folder-sub").is_some(), "entering submenu locks it open");

        // Moving left back onto Export and resting past SUBMENU_INTENT_GRACE_SECS switches cleanly.
        rt.pointer_move(exp[0] + 20.0, exp[1] + exp[3] * 0.5);
        for _ in 0..30 {
            rt.frame(DT);
        }
        assert!(rect_of(&rt, "menu-export-sub").is_some(), "resting on Export row switches to Export submenu");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// P-MOT-02 (3): tall menus and tall submenus cap height at `vh - 32` with native
    /// `El::scroll_fade` vertical scrolling.
    #[test]
    fn tall_menus_cap_at_vh_minus_32_and_scroll() {
        let _env = crate::scroll_tests::ENV.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("quire-pmot02-scroll-{}", std::process::id()));
        let mut rt = setup_runtime(&dir, (640.0, 320.0), 16);

        // Open tree-menu on Alpha.md and open Move to › (16 folder rows > 480 pt tall on 320 pt viewport).
        rt.update(|s, tx| {
            s.open_menu(
                crate::layer::MenuOf::Tree(crate::folders::MenuOn::Note("Alpha.md".into())),
                (40.0, 60.0),
                tx,
            );
            tx.focus("menu-move-folder", true);
        });
        rt.frame(DT);
        rt.key(KeyEvent { key: Key::Right, mods: Mods::default() });
        rt.frame(DT);

        let sub = rect_of(&rt, "menu-move-folder-sub").expect("Move to submenu mounted");
        let cap = 320.0 - 32.0;
        assert!(sub[3] <= cap + 0.5, "tall submenu must cap at vh - 32 ({cap}), got {sub:?}");
        let scroll_r = rect_of(&rt, "menu-move-folder-sub-scroll").expect("tall submenu mounts scroll viewport");
        let first_before = rect_of(&rt, "menu-move-dir-0").expect("first folder row");
        rt.wheel(scroll_r[0] + scroll_r[2] / 2.0, scroll_r[1] + scroll_r[3] / 2.0, -160.0);
        for _ in 0..8 {
            rt.frame(DT);
        }
        let first_after = rect_of(&rt, "menu-move-dir-0").expect("first folder row after scroll");
        assert!(first_after[1] < first_before[1] - 20.0, "tall submenu must scroll vertically: before={first_before:?} after={first_after:?}");

        // Tall parent menu (edit-menu on very short 640x220 viewport -> cap = 188 pt).
        let dir2 = std::env::temp_dir().join(format!("quire-pmot02-scroll-parent-{}", std::process::id()));
        let mut short_rt = setup_runtime(&dir2, (640.0, 220.0), 1);
        short_rt.update(|s, tx| s.focus_editor(tx));
        short_rt.frame(DT);
        short_rt.key(KeyEvent { key: Key::Function(10), mods: Mods { shift: true, ..Mods::default() } });
        short_rt.frame(DT);
        let edit_r = rect_of(&short_rt, "edit-menu").expect("edit-menu mounted on short window");
        assert!(edit_r[3] <= (220.0 - 32.0) + 0.5, "tall parent menu must cap at vh - 32 (188), got {edit_r:?}");
        assert!(rect_of(&short_rt, "edit-menu-scroll").is_some(), "tall parent menu mounts scroll viewport");

        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&dir2);
    }
}
