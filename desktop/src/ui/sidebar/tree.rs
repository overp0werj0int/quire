//! The vault's tree of folders and notes, with the new folder row and
//! a note being dragged. The rows come from `App::vault_tree`.

use rune::{El, col, el, icon, row, text, text_input};

use super::super::V;
use super::super::lists::{self, Branch};
use super::super::panel;
use super::super::styles::{medium, nav};
use super::super::icons::{FILE_TEXT, FOLDER, FOLDER_OPEN, LOCK, PLUS, WARNING};
use super::super::components::{Button, input_focus_ring, label, name_tip, popup_frame};
use super::parts::{COUNT_TEXT, GAP, INNER_RADIUS, INSET, RADIUS, ROW_H, ROW_PX, ROW_TEXT, TEXT_X};
use super::{BUTTON_END, ICON};
use crate::app::App;
use crate::folders::{Folder, MenuOn, row_key};
use crate::layer::MenuOf;
use crate::md;
use crate::roles::Roles;

/// The size of a folder's "+": the smallest pointer target. The drawn icon stays 14 pt.
const TARGET: f32 = 24.0;
/// From a count's last digit to the end of the "+"'s 24 pt target, where the 14 pt "+" ends.
const COUNT_END: f32 = 5.0;

/// The tree: every folder and note, one Tab stop. Memoized while idle so typing, saving, mode
/// switches, and palette opens skip rebuilding the vault tree (`LIVEPACE`).
pub(super) fn tree(v: V) -> El {
    let s = v.s;
    let live_edit = s.new_folder.is_some() || s.renaming_folder.is_some() || s.dragging.as_ref().is_some_and(|d| d.active);
    if live_edit {
        return build_tree(v, true);
    }
    let Some(vault) = &s.vault else { return col() };
    let version = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (
            vault.id(),
            vault.paths(),
            &vault.folders,
            &s.expanded,
            s.active.as_deref(),
            v.p as *const crate::theme::Pal as usize,
            &s.settings().panel_font,
        )
            .hash(&mut h);
        for (p, t) in vault.files() {
            if crate::lock::is_locked(t) {
                p.hash(&mut h);
            }
        }
        for k in s.unlocked.keys() {
            k.hash(&mut h);
        }
        h.finish()
    };
    rune::memo("tree", version, || build_tree(v, false))
}

fn build_tree(v: V, keyed: bool) -> El {
    let p = v.p;
    let c_roles = Roles::panel(p);
    let s = v.s;
    let Some(root) = s.vault_tree() else { return col() };
    let mut rows = Vec::new();
    let mut ancestors = Vec::new();
    walk(v, &root, 0, &mut ancestors, &mut rows);
    let rows = guides(v, rows);
    let base = if keyed { col().key("tree") } else { col() };
    let mut c = lists::list(base.w_full().gap(GAP), "tree")
        .on_secondary_press(|s: &mut App, at, tx| s.open_menu(MenuOf::Tree(MenuOn::Root), (at.x, at.y), tx));
    if root.count == 0 && root.folders.is_empty() && s.new_folder.is_none() {
        let new_btn = Button::outline(p, "empty-new-note", "New note")
            .sm()
            .focus_stop()
            .on_press(|s: &mut App, tx| s.new_note(None, tx))
            .border(1.0, c_roles.hairline)
            .border_layout();
        let empty = col()
            .key("side-empty-vault")
            .w_full()
            .px(16.0)
            .py(28.0)
            .gap(8.0)
            .center()
            .child(row().size(32.0, 32.0).center().radius(8.0).fill(c_roles.hover).child(icon(&FILE_TEXT, 16.0).color(c_roles.faint)))
            .child(text("No notes yet").font(medium(ROW_TEXT)).color(c_roles.text))
            .child(text("Create a note to start writing.").font(nav(panel::BODY_SMALL, false)).color(c_roles.faint))
            .child(el().pt(4.0).child(new_btn));
        c = c.child(empty);
    }
    c.children(rows)
}

/// The key of a folder's first row inside it, where Right moves to.
fn first_row(f: &Folder) -> Option<String> {
    match f.folders.first() {
        Some(sub) => Some(row_key("dir", &sub.path)),
        None => f.notes.first().map(|n| row_key("file", n)),
    }
}

/// The rows of `n`'s folders and notes, each with its depth, ancestor paths, active flag, and
/// row element, the open folders' rows under them.
fn walk(v: V, n: &Folder, depth: usize, ancestors: &mut Vec<String>, rows: &mut Vec<(usize, Vec<String>, bool, El)>) {
    let s = v.s;
    if let Some(nf) = &s.new_folder
        && nf.parent == n.path
    {
        rows.push((depth, ancestors.clone(), false, new_folder_row(v, depth, &nf.edit)));
    }
    let parent = (!n.path.is_empty()).then(|| row_key("dir", &n.path));
    for f in &n.folders {
        let open = s.expanded.contains(&f.path);
        if let Some(rf) = s.renaming_folder.as_ref().filter(|rf| rf.path == f.path) {
            rows.push((depth, ancestors.clone(), false, rename_folder_row(v, depth, open, &rf.edit)));
        } else {
            let path = f.path.clone();
            let menu_path = f.path.clone();
            let branch = Branch::Folder { path: f.path.clone(), open, first: first_row(f) };
            let r = lists::item(folder_row(v, f, depth, open), v.p, false, move |s: &mut App, _| s.toggle_folder(&path));
            rows.push((
                depth,
                ancestors.clone(),
                false,
                lists::tree_arrows(r, branch, parent.clone())
                    .on_secondary_press(move |s: &mut App, at, tx| s.open_menu(MenuOf::Tree(MenuOn::Folder(menu_path.clone())), (at.x, at.y), tx)),
            ));
        }
        if open {
            ancestors.push(f.path.clone());
            walk(v, f, depth + 1, ancestors, rows);
            ancestors.pop();
        }
    }
    for f in &n.notes {
        let on = s.active.as_deref() == Some(f.as_str());
        let path = f.clone();
        let drag_path = f.clone();
        let menu_path = f.clone();
        let rename_path = f.clone();
        let r = lists::opener(note_row(v, f, depth, on), v.p, on, move |s: &mut App, tx| s.open_file(&path, None, tx));
        rows.push((
            depth,
            ancestors.clone(),
            on,
            lists::tree_arrows(r, Branch::Note { path: rename_path }, parent.clone())
                .on_drag(move |s: &mut App, d: &mut rune::Drag, tx| s.drag_note(&drag_path, d, tx))
                .on_secondary_press(move |s: &mut App, at, tx| s.open_menu(MenuOf::Tree(MenuOn::Note(menu_path.clone())), (at.x, at.y), tx)),
        ));
    }
}

/// The room a cut folder keeps: "…" and its last part, up to 72 pt, so a long folder shows
/// where the note is rather than a bare "…".
pub(super) fn last_part(dir: &str, style: rune::TextStyle) -> f32 {
    match dir.rsplit_once('/') {
        Some((_, last)) => rune::text::measure(&format!("…/{last}"), &[], style, None).0.min(72.0),
        None => rune::text::measure(dir, &[], style, None).0.min(72.0),
    }
}

/// One level's indent: tighter 16 pt step so deep hierarchies keep readable room (SB-50).
const STEP: f32 = 16.0;
/// Deepest indented level: past depth 5 (96 pt left edge in the 248 pt sidebar), deeper rows
/// stay at this indent so folder and note names always keep readable room (SB-129).
const MAX_DEPTH: usize = 5;
/// Room between a folder's 14 pt icon and its name.
const ICON_GAP: f32 = 6.0;

/// The left edge of a row's first icon or name at `depth`: the rows' text edge at the root,
/// one step in for each level up to `MAX_DEPTH` (SB-50, SB-129).
fn lead(depth: usize) -> f32 {
    TEXT_X + depth.min(MAX_DEPTH) as f32 * STEP
}

/// A tree row keyed `key`: the hover fill under the pointer, cut names offering their whole
/// path, and the drag's marks.
fn shade(v: V, key: &str) -> El {
    let c = Roles::panel(v.p);
    row().key(key.to_string()).h(ROW_H).mx(INSET).pr(ROW_PX).center_y().radius(RADIUS).hover(c.hover)
}

/// Each row's guide lines: one for each folder above it, at the centre of that folder's icon,
/// 1 pt wide over the row's height and the gap under it, drawn in panel-derived `c.guide`
/// (or `c.guide_active` on the exact branch down to the active note, SB-50, SB-129).
fn guides(v: V, rows: Vec<(usize, Vec<String>, bool, El)>) -> Vec<El> {
    let c = Roles::panel(v.p);
    let depths: Vec<usize> = rows.iter().map(|(d, _, _, _)| *d).collect();
    let active_idx = rows.iter().position(|(_, _, on, _)| *on);
    let active_ancestors: Vec<String> = active_idx.map(|i| rows[i].1.clone()).unwrap_or_default();
    rows.into_iter()
        .enumerate()
        .map(|(i, (depth, anc, _, r))| {
            let next = depths.get(i + 1).copied().unwrap_or(0);
            r.children((0..depth.min(MAX_DEPTH)).map(|k| {
                // At the parent folder icon's horizontal centre.
                let x = lead(k) + ICON / 2.0 - 1.0 - INSET;
                let on_active = active_idx.is_some_and(|ai| i <= ai)
                    && anc.get(k).is_some()
                    && anc.get(k) == active_ancestors.get(k);
                let stroke = if on_active { c.guide_active } else { c.guide };
                el().key(format!("guide-{k}")).pin(Some(x), Some(0.0), None, Some(if next > k { -GAP } else { 0.0 })).w(1.0).fill(stroke).inert()
            }))
        })
        .collect()
}

/// A folder's row: a neutral folder icon (reserving accent strictly for "you are here"), open or
/// closed, and its name in strong at medium weight 510 (SB-49, SB-55). The indented icon and name
/// live in a clipped flex box so deep levels cut cleanly and never overlap the count (SB-129).
fn folder_row(v: V, f: &Folder, depth: usize, open: bool) -> El {
    let p = v.p;
    let c = Roles::panel(p);
    let key = row_key("dir", &f.path);
    let target = v.s.dragging.as_ref().is_some_and(|d| d.active && d.target.as_deref() == Some(f.path.as_str()));
    let holds_active = !open
        && v.s
            .active
            .as_deref()
            .is_some_and(|a| a.starts_with(&format!("{}/", f.path)));
    let mut r = shade(v, &key).pr(BUTTON_END).gap(4.0).hover_group().role("treeitem").label(f.name().to_string()).expanded(open);
    if target {
        r = r.fill(p.soft).border(1.0, p.acc.alpha(0.45));
    }
    if holds_active {
        r = r.child(
            el()
                .key("folder-active-tick")
                .pin(Some(0.0), Some(8.0), None, Some(8.0))
                .w(2.0)
                .radius(1.0)
                .fill(p.acc.alpha(0.65))
                .inert(),
        );
    }
    let (glyph, icon_key) = if open { (&FOLDER_OPEN, "folder-open") } else { (&FOLDER, "folder-shut") };
    let head = row()
        .key("head")
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .h_full()
        .center_y()
        .clip_rounded(0.0)
        .child(el().w(lead(depth) - INSET))
        .child(icon(glyph, ICON).key(icon_key).color(if open { c.dim } else { c.faint }))
        .child(name(f.name(), &f.path, medium(ROW_TEXT), c.text).ml(ICON_GAP));
    r.child(head).child(count_or_add(v, f))
}

/// A folder's count, at the row's right in faint (hidden when zero to keep empty folders quiet),
/// and the "+" that takes its place while the pointer is over the row: a 24 pt target that makes
/// a note in the folder and leaves the folder as it was (SB-51, SB-53, SB-08).
fn count_or_add(v: V, f: &Folder) -> El {
    let c = Roles::panel(v.p);
    let path = f.path.clone();
    let add = row()
        .key("add")
        // Phosphor's PLUS glyph ends 1.75 pt inside its 14 pt box (224/256), so nudging the
        // 24 pt target 1.5 pt right aligns the drawn '+' right edge with the count it replaces.
        .pin(None, Some(0.0), Some(-1.5), None)
        .size(TARGET, TARGET)
        .center()
        .radius(INNER_RADIUS)
        .hover(c.hover)
        .label("New note in this folder")
        .help("New note in this folder")
        .group_opacity(0.0, 1.0)
        .on_press_tx(move |s: &mut App, tx| s.new_note_in(Some(&path), None, tx))
        .child(icon(&PLUS, ICON).color(c.dim));
    let count_lbl = if f.count > 0 { f.count.to_string() } else { String::new() };
    let count = text(count_lbl).key("count").font(nav(COUNT_TEXT, false).features(super::super::styles::INTER_FEATURES_TNUM)).color(c.faint).group_opacity(1.0, 0.0);
    row().min_w(TARGET).h(TARGET).center_y().justify_end().pr(COUNT_END).child(count).child(add)
}

/// A note's row: its name, where a folder's icon starts at its level, in Text. The active
/// tab's note is semibold in strong with a 2 pt left accent tick and no background fill: the
/// tab remains the one filled row (SB-03, SB-55).
fn note_row(v: V, path: &str, depth: usize, on: bool) -> El {
    let c = Roles::panel(v.p);
    let key = row_key("file", path);
    let mut r = shade(v, &key).role("treeitem").label(md::base(path).to_string());
    if on {
        r = r.child(
            el()
                .key("active-tree-bar")
                .pin(Some(0.0), Some(6.0), None, Some(6.0))
                .w(2.0)
                .radius(1.0)
                .fill(v.p.acc)
                .inert(),
        );
    }
    if v.s.dragging.as_ref().is_some_and(|d| d.active && d.path == path) {
        r = r.opacity(0.5);
    }
    let locked = v.s.is_locked(path);
    let unlocked = v.s.note_unlocked(path);
    let conflict = md::conflict_origin(path).is_some();
    let head = row()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .h_full()
        .center_y()
        .clip_rounded(0.0)
        .child(el().w(lead(depth) - INSET))
        .child(name(md::base(path), path, nav(ROW_TEXT, on), if on { c.text } else { c.dim }));
    if locked || conflict {
        let mut r = r.gap(6.0).child(head);
        if conflict {
            r = r.child(
                icon(&WARNING, 12.0)
                    .key(format!("conflict-tree:{path}"))
                    .color(v.p.err)
                    .label("Sync conflict copy")
                    .help("Sync conflict copy"),
            );
        }
        if locked {
            let tip = if unlocked { "Unlocked in this session" } else { "Locked note" };
            r = r.child(
                icon(&LOCK, 12.0)
                    .key(format!("lock-tree:{path}"))
                    .color(if unlocked { v.p.acc } else { v.p.mute })
                    .label(tip)
                    .help(tip),
            );
        }
        r
    } else {
        r.child(head)
    }
}

/// A row's name, cut at its end. One that shows in full needs no tooltip; one cut short offers
/// it whole, with its folder (C7, SB-117).
fn name(name: &str, whole: &str, font: rune::TextStyle, color: rune::Color) -> El {
    text(name).font(font).color(color).truncate().shrink().min_w(0.0).help_when_truncated(name_tip(whole))
}

/// The room inside the new folder's field before its text.
const FIELD_PAD: f32 = 4.0;

/// The row where a new folder gets its name.
fn new_folder_row(v: V, depth: usize, edit: &rune::TextEdit) -> El {
    let p = v.p;
    let c = Roles::panel(p);
    // The field's text starts where a folder's name starts, after a closed folder's icon.
    shade(v, "new-folder-row")
        .pl(lead(depth) - INSET)
        .gap(ICON_GAP - FIELD_PAD)
        .child(icon(&FOLDER, ICON).color(c.dim))
        .child(
            input_focus_ring(
                el().key("new-folder-box").grow(1.0).min_w(0.0).px(FIELD_PAD).py(1.0).radius(INNER_RADIUS).fill(c.hover),
                p,
            )
            .child(
                super::super::focus::stop(text_input(edit, medium(ROW_TEXT)))
                    .key("new-folder")
                    .single_line()
                    .w_full()
                    .color(p.ink)
                    .placeholder("Folder name", c.faint)
                    .caret(p.ink, p.sel)
                    .label("New folder name")
                    .on_edit(|s: &mut App| &mut s.new_folder.get_or_insert_with(|| crate::folders::NewFolder { parent: String::new(), edit: rune::TextEdit::new("") }).edit)
                    .on_input_key(|s: &mut App, ev: &rune::KeyEvent, tx| {
                        for a in s.keymap.lookup(crate::keymap::Ctx::Field, ev) {
                            match a.id {
                                "field.submit" => {
                                    s.end_new_folder(true, tx);
                                    return true;
                                }
                                "field.cancel" => {
                                    if !s.esc_takes_notice() {
                                        s.end_new_folder(false, tx);
                                    }
                                    return true;
                                }
                                _ => {}
                            }
                        }
                        if ev.key == rune::Key::Escape && !ev.mods.logo && s.keymap.chords("field.cancel").contains(&"Esc") {
                            if !s.esc_takes_notice() {
                                s.end_new_folder(false, tx);
                            }
                            return true;
                        }
                        false
                    }),
            ),
        )
}

/// The inline input row for renaming an existing folder in the tree (`F2` or folder menu).
fn rename_folder_row(v: V, depth: usize, open: bool, edit: &rune::TextEdit) -> El {
    let p = v.p;
    let c = Roles::panel(p);
    let glyph = if open { &FOLDER_OPEN } else { &FOLDER };
    shade(v, "rename-folder-row")
        .pl(lead(depth) - INSET)
        .gap(ICON_GAP - FIELD_PAD)
        .child(icon(glyph, ICON).color(c.dim))
        .child(
            input_focus_ring(
                el().key("rename-folder-box").grow(1.0).min_w(0.0).px(FIELD_PAD).py(1.0).radius(INNER_RADIUS).fill(c.hover),
                p,
            )
            .child(
                super::super::focus::stop(text_input(edit, medium(ROW_TEXT)))
                    .key("rename-folder")
                    .single_line()
                    .w_full()
                    .color(p.ink)
                    .placeholder("Folder name", c.faint)
                    .caret(p.ink, p.sel)
                    .label("Rename folder")
                    .on_edit(|s: &mut App| &mut s.renaming_folder.get_or_insert_with(|| crate::folders::RenameFolder { path: String::new(), edit: rune::TextEdit::new("") }).edit)
                    .on_input_key(|s: &mut App, ev: &rune::KeyEvent, tx| {
                        for a in s.keymap.lookup(crate::keymap::Ctx::Field, ev) {
                            match a.id {
                                "field.submit" => {
                                    s.end_rename_folder(true, tx);
                                    return true;
                                }
                                "field.cancel" => {
                                    if !s.esc_takes_notice() {
                                        s.end_rename_folder(false, tx);
                                    }
                                    return true;
                                }
                                _ => {}
                            }
                        }
                        if ev.key == rune::Key::Escape && !ev.mods.logo && s.keymap.chords("field.cancel").contains(&"Esc") {
                            if !s.esc_takes_notice() {
                                s.end_rename_folder(false, tx);
                            }
                            return true;
                        }
                        false
                    }),
            ),
        )
}

/// The note under the pointer while it is dragged to a folder.
pub fn drag_ghost(v: V) -> El {
    let p = v.p;
    let Some(d) = v.s.dragging.as_ref().filter(|d| d.active) else { return el() };
    let hint = match &d.target {
        Some(t) if t.is_empty() => "to the folder root".to_string(),
        Some(t) => format!("to {t}/"),
        None => String::new(),
    };
    let mut r = popup_frame(row(), p)
        .key("drag-ghost")
        .absolute(d.x + 14.0, d.y + 10.0)
        .gap(8.0)
        .px(10.0)
        .h(28.0)
        .center_y()
        .radius(RADIUS)
        .paint_order(70)
        .inert()
        .child(label(md::base(&d.path), nav(panel::BODY, true), p.ink));
    if !hint.is_empty() {
        r = r.child(label(hint, nav(panel::BODY_SMALL, false), p.acc));
    }
    r
}
