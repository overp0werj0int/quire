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

use rune::{El, Icon, col, el, icon, row, text};

use super::V;
use super::components::{kbd, label, popup_frame};
use super::icons;
use super::layer::Card;
use super::panel;
use super::styles::{self, CAPTION, keys, literal, nav};
use super::tokens::{Zone, radius, size, space, state};
use crate::app::App;
use crate::folders::MenuOn;
use crate::keymap;
use crate::layer::{Menu, MenuOf};
use crate::md;

type Run = Box<dyn Fn(&mut App, &mut rune::Tx)>;

/// Outer menu panel padding (4 pt grid).
const MENU_PAD: f32 = space::PX_4;
/// Leading icon size inside menu rows.
const MENU_ICON: f32 = 14.0;
/// Total height of a horizontal group divider (`PX_4` top + `PX_1` rule + `PX_4` bottom).
const MENU_SEP_H: f32 = space::PX_4 + space::PX_1 + space::PX_4;

/// A menu entry: an interactive row or a horizontal group divider.
enum Entry {
    Row(Item),
    Sep,
}

/// A row of a menu: its icon, name, optional shortcut badge, and what it does. `key` names the
/// row where a test or check reaches it; the others are `tm-<index>` (counting rows only, not
/// dividers).
struct Item {
    key: Option<&'static str>,
    dyn_key: Option<String>,
    icon: &'static Icon,
    dot: Option<rune::Color>,
    label: Cow<'static, str>,
    keys: Option<String>,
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
        enabled: true,
        destructive: false,
        run,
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

/// The open menu's card.
pub(super) fn menu(v: V, m: &Menu) -> Card {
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
        MenuOf::MoveNote(path) => move_note_menu(v, path, m.at),
        MenuOf::RecentVault(path) => list(v, "recent-menu", m.at, 196.0, None, 0.0, recent_vault(path)),
        MenuOf::Tab(t) => list(v, "tab-menu", m.at, 208.0, None, 0.0, tab_menu(v, t, m.at)),
    };
    Card { el, plane: None }
}

/// Clamps a menu's top-left corner inside the window with an 8 pt edge margin.
pub(crate) fn menu_pos(vw: f32, vh: f32, at: (f32, f32), w: f32, h: f32) -> (f32, f32) {
    let x = at.0.min(vw - w - space::PX_8).max(space::PX_8);
    let y = at.1.min(vh - h - space::PX_8).max(space::PX_8);
    (x, y)
}

/// Strips any trailing separator left behind by an empty optional group.
fn trim_entries(mut entries: Vec<Entry>) -> Vec<Entry> {
    while matches!(entries.last(), Some(Entry::Sep)) {
        entries.pop();
    }
    entries
}

/// A menu's panel at `at`, at least `min_w` wide, with `head` (of height `head_h`) over its entries.
fn list(v: V, key: &str, at: (f32, f32), min_w: f32, head: Option<El>, head_h: f32, entries: Vec<Entry>) -> El {
    let p = v.p;
    let entries = trim_entries(entries);
    let lbl_style = nav(styles::scale::CONTROL, false);
    let cap_style = keys(CAPTION).lh(14.0);
    let icon_rest = Zone::Chrome.icon_rest(p);
    let err_ink = styles::error_ink(p);

    // Measure each row accurately: panel pad (2*4) + row pad (2*8) + icon (14) + icon gap (8)
    // + measured label + optional (gap 16 + compact kbd badge width).
    let row_need = |it: &Item| -> f32 {
        let lbl_w = rune::text::measure(it.label.as_ref(), &[], lbl_style, None).0;
        let kbd_w = it
            .keys
            .as_deref()
            .map_or(0.0, |k| space::GAP_SECTION + rune::text::measure(k, &[], cap_style, None).0 + 2.0 * space::PX_4 + 2.0);
        2.0 * MENU_PAD + 2.0 * space::PX_8 + MENU_ICON + space::GAP_CONTROL + lbl_w + kbd_w + 4.0
    };
    let w = entries
        .iter()
        .filter_map(|e| match e {
            Entry::Row(it) => Some(row_need(it)),
            Entry::Sep => None,
        })
        .fold(min_w, f32::max)
        .ceil();

    let n_rows = entries.iter().filter(|e| matches!(e, Entry::Row(_))).count();
    let n_seps = entries.len() - n_rows;
    let gaps = entries.len().saturating_sub(1) as f32 * space::GAP_MICRO;
    let h = (2.0 * MENU_PAD + head_h + size::MENU_ROW * n_rows as f32 + MENU_SEP_H * n_seps as f32 + gaps).ceil();
    let (x, y) = menu_pos(v.vw, v.vh, at, w, h);

    let mut panel_el = popup_frame(col(), p)
        .key(key)
        .absolute(x, y)
        .w(w)
        .padding(MENU_PAD)
        .gap(space::GAP_MICRO)
        .radius(radius::FIELD)
        .role("menu")
        .focus_group()
        .children(head);

    type DigitRun = (char, std::rc::Rc<dyn Fn(&mut App, &mut rune::Tx)>);
    let mut item_idx = 0usize;
    let mut digit_runs: Vec<DigitRun> = Vec::new();
    for entry in entries {
        match entry {
            Entry::Sep => {
                panel_el = panel_el.child(
                    el().w_full()
                        .px(space::PX_6)
                        .py(space::PX_4)
                        .inert()
                        .child(el().w_full().h(space::PX_1).fill(p.line)),
                );
            }
            Entry::Row(it) => {
                let idx = item_idx;
                item_idx += 1;
                let text_ink = if it.destructive { err_ink } else { p.ink };
                let ic_ink = if it.destructive { err_ink } else { icon_rest };
                let row_key = it.dyn_key.or_else(|| it.key.map(str::to_string)).unwrap_or_else(|| format!("tm-{idx}"));
                let lead = if let Some(col) = it.dot {
                    row()
                        .size(MENU_ICON, MENU_ICON)
                        .center()
                        .child(el().size(3.0, 12.0).radius(1.5).fill(col))
                } else {
                    icon(it.icon, MENU_ICON).color(ic_ink)
                };
                let mut r = row()
                    .key(row_key)
                    .w_full()
                    .h(size::MENU_ROW)
                    .px(space::PX_8)
                    .gap(space::GAP_CONTROL)
                    .center_y()
                    .radius(radius::CONTROL)
                    .role("menuitem")
                    .label(it.label.as_ref())
                    .child(lead)
                    .child(label(it.label.as_ref(), lbl_style, text_ink).grow(1.0));
                let digit_key = it
                    .keys
                    .as_deref()
                    .and_then(|k| (k.len() == 1).then(|| k.chars().next()).flatten())
                    .filter(|ch| ch.is_ascii_digit() && *ch != '0');
                if let Some(k) = it.keys {
                    r = r.child(el().ml(space::GAP_CONTROL).child(kbd(p, k, true)));
                }
                if it.enabled {
                    let run = std::rc::Rc::new(it.run);
                    if let Some(ch) = digit_key {
                        digit_runs.push((ch, run.clone()));
                    }
                    let on_enter = run.clone();
                    r = super::components::Highlight::menu(p).apply(
                        r.cursor(rune::Cursor::Pointer)
                            .focusable(true)
                            .on_press_tx(move |s: &mut App, tx| s.pick(&*run, tx))
                            .on_key(move |s: &mut App, ev: &rune::KeyEvent, tx| {
                                if ev.key == rune::Key::Enter && ev.mods == rune::Mods::default() && tx.focus_visible() {
                                    s.pick(&*on_enter, tx);
                                    return true;
                                }
                                false
                            }),
                    );
                } else {
                    r = r.opacity(state::DISABLED_CONTENT).disabled(true);
                }
                panel_el = panel_el.child(r);
            }
        }
    }
    if !digit_runs.is_empty() {
        panel_el = panel_el.on_key(move |s: &mut App, ev: &rune::KeyEvent, tx| {
            if ev.mods == rune::Mods::default()
                && let rune::Key::Text(ch) = &ev.key
                && let Some(c) = ch.chars().next()
                && ch.len() == 1
                && let Some((_, run)) = digit_runs.iter().find(|(d, _)| *d == c)
            {
                s.pick(&**run, tx);
                return true;
            }
            false
        });
    }
    panel_el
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

/// An Open shelf tab's context menu: note actions, lock actions, then tab close actions.
fn tab_menu(v: V, t: &crate::app::Shelved, at: (f32, f32)) -> Vec<Entry> {
    let mut entries = Vec::new();
    if let crate::app::Shelved::Tab(p) = t {
        let (p1, p2) = (p.clone(), p.clone());
        entries.push(entry(Item {
            key: Some("menu-tab-rename"),
            ..item(&icons::PENCIL, "Rename", Box::new(move |s, tx| s.rename_note_path(&p1, tx)))
        }));
        entries.push(entry(Item {
            key: Some("menu-tab-move"),
            ..item(&icons::ARROW_RIGHT, "Move to folder…", Box::new(move |s, tx| s.open_move_note_menu(&p2, at, tx)))
        }));
    }
    let (t1, t2, t3) = (t.clone(), t.clone(), t.clone());
    entries.push(entry(Item {
        key: Some("menu-tab-copy-path"),
        ..item(&icons::COPY, "Copy path", Box::new(move |s, tx| s.copy_shelved_path(&t1, tx)))
    }));
    let lock_items = match t {
        crate::app::Shelved::Tab(p) => lock_menu_items(v, p),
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
            let (n1, n2, n3, n4) = (n.clone(), n.clone(), n.clone(), n.clone());
            let mut entries = vec![
                entry(item(&icons::FILE_PLUS, "New note here", Box::new(move |s, tx| s.new_note_in(Some(md::dir(&n1)), None, tx)))),
                Entry::Sep,
                entry(item(&icons::PENCIL, "Rename", Box::new(move |s, tx| {
                    s.open_file(&n2, None, tx);
                    s.start_rename(tx);
                }))),
                entry(Item {
                    key: Some("menu-move-folder"),
                    ..item(&icons::ARROW_RIGHT, "Move to folder…", Box::new(move |s, tx| s.open_move_note_menu(&n4, at, tx)))
                }),
            ];
            if !md::dir(&n).is_empty() {
                entries.push(entry(item(&icons::FOLDER, "Move to folder root", Box::new(move |s, tx| s.move_note(&n3, "", tx)))));
            }
            let lock_items = lock_menu_items(v, &n);
            if !lock_items.is_empty() {
                push_sep(&mut entries);
                entries.extend(lock_items.into_iter().map(entry));
            }
            push_sep(&mut entries);
            entries.push(entry(Item {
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
        Entry::Sep,
        entry(Item { keys: Some(keymap::cmd_label('z')), ..item(&icons::RESET, "Undo", send('z', false)) }),
        entry(Item { keys: Some(keymap::label_of("Ctrl+Shift+Z")), ..item(&icons::REDO, "Redo", send('z', true)) }),
        entry(Item { keys: Some(keymap::cmd_label('a')), ..item(&icons::SELECTION_ALL, "Select all", send('a', false)) }),
    ];
    let has_link = v.s.sheet().is_none()
        && v.s.mode == crate::app::Mode::Source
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
    }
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
    let head_h = (14.0 + space::PX_6 + space::PX_4 + MENU_SEP_H).ceil();
    let head = Some(
        col()
            .w_full()
            .child(styles::caption(title, true, p).pt(space::PX_6).px(space::PX_8).pb(space::PX_4))
            .child(el().w_full().px(space::PX_6).py(space::PX_4).inert().child(el().w_full().h(space::PX_1).fill(p.line))),
    );
    (head, head_h)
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

/// Quick-move folder picker popup for sidebar/tab notes: lists up to 9 destination folders with
/// `1`..`9` single-key shortcuts and falls back to the folder palette when more folders exist.
fn move_note_menu(v: V, note_path: &str, at: (f32, f32)) -> El {
    let p = v.p;
    let cur_dir = md::dir(note_path);
    let mut folders: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    folders.insert(String::new());
    if let Some(vault) = &v.s.vault {
        for f in &vault.folders {
            if !f.is_empty() {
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
    let mut entries = Vec::new();
    if dests.is_empty() {
        entries.push(entry(Item {
            enabled: false,
            ..item(&icons::FOLDER, "No other folders", Box::new(|_, _| {}))
        }));
    } else {
        for (idx, folder) in dests.iter().take(9).enumerate() {
            let from = note_path.to_string();
            let target = folder.clone();
            let display = if folder.is_empty() { "Folder root".to_string() } else { folder.clone() };
            entries.push(entry(Item {
                dyn_key: Some(format!("move-note-dir-{idx}")),
                keys: Some((idx + 1).to_string()),
                ..item(&icons::FOLDER, display, Box::new(move |s, tx| s.move_note(&from, &target, tx)))
            }));
        }
        if dests.len() > 9 {
            push_sep(&mut entries);
            let from = note_path.to_string();
            entries.push(entry(Item {
                key: Some("move-note-more"),
                ..item(&icons::SEARCH, "More folders…", Box::new(move |s, tx| s.open_move_picker(&from, tx)))
            }));
        }
    }
    let (head, head_h) = picker_head("Move to folder", p);
    list(v, "move-note-menu", at, 208.0, head, head_h, entries)
}

/// The tree menu's second step for a folder with notes: what moves to the trash, and two
/// buttons. Tab moves between them, Enter or Space presses the focused one, Esc cancels.
fn confirm_delete_folder(v: V, folder: &str, at: (f32, f32)) -> El {
    let p = v.p;
    let n = v.s.notes_in(folder).len();
    let name = folder.rsplit('/').next().unwrap_or(folder);
    let msg = format!("Move {name} and its {n} {} to the trash?", if n == 1 { "note" } else { "notes" });
    let w = 260.0;
    let h = 104.0;
    let (x, y) = menu_pos(v.vw, v.vh, at, w, h);
    let f = folder.to_string();
    popup_frame(col(), p)
        .key("tree-menu")
        .absolute(x, y)
        .w(w)
        .padding(space::PX_12)
        .gap(space::PX_10)
        .radius(radius::FIELD)
        .role("alertdialog")
        .label(msg.clone())
        .child(label(msg, nav(panel::BODY, false).lh(18.0), p.ink).wrap())
        .child(
            row()
                .gap(space::GAP_CONTROL)
                .child(el().grow(1.0))
                .child(super::components::Button::outline(p, "tm-cancel", "Cancel").sm().on_press(|s: &mut App, tx| s.close_layer(tx)))
                .child(super::components::Button::destructive(p, "tm-delete", "Delete").sm().on_press(move |s: &mut App, tx| {
                    s.close_layer(tx);
                    s.delete_folder(&f);
                    s.row_deleted(tx);
                })),
        )
}
