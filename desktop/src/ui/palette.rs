//! The quick switcher and command palette.

use crate::roles::Roles;
use rune::{Color, Key, KeyEvent, ScrollSpec, Span, Transition, Tx, col, el, icon, rich, row, text, text_input};

use super::V;
use super::components::{dialog_frame, faded_h, kbd, key_hint, label, popup_frame, tag_badge};
use super::icons::{self, CHECK, CHEVRON_DOWN, FILE_TEXT, KEY_CMD, LOCK, SEARCH, WARNING};
use super::layer::Card;
use super::tokens::{Zone, motion, radius, size, space};
use crate::app::{App, PalMode, Palette};
use crate::commands::{self, CmdIcon, pal_data};
use crate::keymap::Ctx;
use super::styles::{self, nav};

const HEAD_H: f32 = 46.0;
const FOOT_H: f32 = 34.0;
const LAYER_BOTTOM: f32 = 20.0;
/// Match regular in-app menus (`ui/menu.rs`): 30 pt row height, 4 pt list padding, 2 pt row gap,
/// 14 pt leading Phosphor icon, and `styles::nav(scale::CONTROL, false)` labels.
const ROW_H: f32 = size::MENU_ROW;
const ROW_GAP: f32 = space::GAP_MICRO;
const LIST_PAD: f32 = space::PX_4;
const MENU_ICON: f32 = 14.0;
/// Slim edge fade that stays below the 12.5 pt text (16 pt line box, 7 pt bottom room) inside
/// a 30 pt menu-matched palette row, so the last whole visible row keeps full contrast.
const PAL_FADE: f32 = 6.0;
/// The widest a row's folder or key runs: about two fifths of the row, so the name keeps the rest.
const SUB_W: f32 = 220.0;

fn cmd_icon(ic: CmdIcon) -> &'static rune::Icon {
    match ic {
        CmdIcon::FilePlus => &icons::FILE_PLUS,
        CmdIcon::FolderPlus => &icons::FOLDER_PLUS,
        CmdIcon::Calendar => &icons::CALENDAR,
        CmdIcon::FileText => &icons::FILE_TEXT,
        CmdIcon::Code => &icons::CODE,
        CmdIcon::Eye => &icons::EYE,
        CmdIcon::Map => &icons::MAP,
        CmdIcon::Kanban => &icons::KANBAN,
        CmdIcon::Search => &icons::SEARCH,
        CmdIcon::Focus => &icons::FOCUS,
        CmdIcon::SidebarLeft => &icons::SIDEBAR_LEFT,
        CmdIcon::SidebarRight => &icons::SIDEBAR_RIGHT,
        CmdIcon::Theme => &icons::LIGHT_BULB,
        CmdIcon::Pencil => &icons::PENCIL,
        CmdIcon::FolderOpen => &icons::FOLDER_OPEN,
        CmdIcon::Folder => &icons::FOLDER,
        CmdIcon::Trash => &icons::TRASH,
        CmdIcon::Close => &icons::CLOSE,
        CmdIcon::Collapse => &icons::CHEVRON_UP,
        CmdIcon::Reset => &icons::RESET,
        CmdIcon::Back => &icons::KEY_LEFT,
        CmdIcon::Forward => &icons::ARROW_RIGHT,
        CmdIcon::Sync => &icons::REDO,
        CmdIcon::Layout => &icons::LAYOUT_RIGHT,
        CmdIcon::Image => &icons::IMAGE,
        CmdIcon::Lock => &icons::LOCK,
        CmdIcon::LockOpen => &icons::LOCK_OPEN,
        CmdIcon::Key => &icons::KEY,
        CmdIcon::Help => &icons::HELP,
        CmdIcon::Settings => &icons::GEAR,
        CmdIcon::Tag => &icons::TAG,
    }
}

/// The quick switcher or the command palette, near the window's top (`super::layer`).
pub(super) fn palette(v: V, pal: &Palette) -> Option<Card> {
    let d = pal_data(v.s, v.dark)?;
    Some(palette_card(v, d, pal))
}

/// Offscreen command palette built inside `Tx::prepare_text` to warm Inter Variable font loading
/// and command-row text layouts at exact palette width before the first `Ctrl+Shift+K` (`COLDPACE`).
pub(super) fn prepare_commands(v: V) -> rune::El {
    let d = commands::pal_data_for(v.s, v.dark, PalMode::Commands, "", 0, None);
    let pal = Palette {
        mode: PalMode::Commands,
        q: rune::TextEdit::new(""),
        idx: 0,
        move_path: None,
        slide_dir: 0,
        mode_gen: 0,
        mode_picker_open: false,
    };
    let card = palette_card(v, d, &pal);
    col().w_full().items_center().px(20.0).child(card.el)
}

fn palette_card(v: V, d: commands::PalData, pal: &Palette) -> Card {
    let p = v.p;
    let q = &pal.q;
    let cmds = d.mode == PalMode::Commands;
    let searching = d.mode == PalMode::Search;
    let moving = d.mode == PalMode::MoveFolder;
    let reduced = crate::motion::reduced();
    let badge_lbl = match d.mode {
        PalMode::MoveFolder => "move",
        PalMode::Commands => "commands",
        PalMode::Search => "search",
        PalMode::Files => "notes",
    };
    let input_lbl = match d.mode {
        PalMode::MoveFolder => "Move to folder",
        PalMode::Commands => "Command palette",
        PalMode::Search => "Search tags and text",
        PalMode::Files => "Quick switcher",
    };
    let input_ph = match d.mode {
        PalMode::MoveFolder => "Choose destination folder…",
        PalMode::Commands => "Type a command…",
        PalMode::Search => "Search tags and text…",
        PalMode::Files => "Find a note by name…",
    };
    let list_lbl = match d.mode {
        PalMode::MoveFolder => "Folders",
        PalMode::Commands => "Commands",
        PalMode::Search => "Search results",
        PalMode::Files => "Notes",
    };

    let badge_el = if moving {
        tag_badge(p, badge_lbl)
    } else {
        let chev = icon(&CHEVRON_DOWN, 10.0)
            .color(p.acc)
            .rotate(if pal.mode_picker_open { std::f32::consts::PI } else { 0.0 })
            .rotate_motion(if reduced { rune::Spring::NONE } else { motion::layout_glide_spring() });
        let mut badge = row()
            .key("pal-mode-badge")
            .h(size::CONTROL_BAR)
            .px(space::PX_8)
            .gap(space::PX_4)
            .center_y()
            .radius(radius::INNER)
            .fill(p.soft)
            .hover(p.hover)
            .cursor(rune::Cursor::Pointer)
            .role("button")
            .expanded(pal.mode_picker_open)
            .label(format!("Mode: {badge_lbl}"))
            .on_press_tx(|s: &mut App, tx| {
                if let Some(pal) = s.pal_mut() {
                    pal.mode_picker_open = !pal.mode_picker_open;
                }
                tx.focus("pal-input", false);
            })
            .child(text(badge_lbl).font(styles::sans(styles::scale::SMALL, styles::weight::MEDIUM)).color(p.acc))
            .child(chev);
        if !pal.mode_picker_open {
            badge = badge.help("Switch palette mode");
        }
        badge
    };

    let head = row()
        .key("pal-head")
        .h(HEAD_H)
        .w_full()
        .gap(space::GAP_CONTROL)
        .px(space::PX_12)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], p.line)
        .border_layout()
        .child(badge_el)
        .child(
            text_input(q, nav(styles::scale::CONTROL, false))
                .key("pal-input")
                .single_line()
                .px(2.0)
                .py(1.0)
                .grow(1.0)
                .min_w(0.0)
                .color(p.ink)
                .label(input_lbl)
                .placeholder(input_ph, super::styles::placeholder_ink(p))
                .caret(p.ink, p.sel)
                .on_edit(pal_field)
                .on_input_change(|s: &mut App, _| {
                    if let Some(p) = s.pal_mut() {
                        p.idx = 0;
                        p.mode_picker_open = false;
                    }
                })
                .on_input_key(on_pal_key),
        );

    let mut list = col()
        .key("pal-items")
        .w_full()
        .padding(LIST_PAD)
        .gap(ROW_GAP)
        .role("listbox")
        .label(list_lbl);
    let roles = Roles::new(p);
    let lbl_style = nav(styles::scale::CONTROL, false);
    let icon_rest = Zone::Chrome.icon_rest(p);
    let err_ink = styles::error_ink(p);
    for (i, it) in d.items.iter().enumerate() {
        let on = i == d.idx;
        let mut t = String::new();
        let mut spans = Vec::new();
        for (seg, hit) in &it.segs {
            let a = t.len();
            t.push_str(seg);
            if *hit {
                spans.push(Span { color: Some(p.acc), weight: Some(styles::weight::SEMIBOLD), ..Span::new(a, t.len()) });
            }
        }
        let action = it.action.clone();
        let mut row_label = t.clone();
        if !it.sub.is_empty() {
            row_label.push_str(" — ");
            row_label.push_str(&it.sub);
        }
        if it.locked {
            row_label.push_str(" (locked)");
        } else if it.unlocked {
            row_label.push_str(" (unlocked)");
        }
        if it.conflict {
            row_label.push_str(" (sync conflict)");
        }
        let text_ink = if it.destructive { err_ink } else { p.ink };
        let ic_ink = if it.destructive { err_ink } else { icon_rest };
        let lead_icon = icon(cmd_icon(it.icon), MENU_ICON).color(ic_ink);
        let lock_badge = (it.locked || it.unlocked).then(|| {
            let (col, tip) = if it.locked { (p.mute, "Locked note") } else { (p.acc, "Unlocked in this session") };
            icon(&LOCK, 12.0).color(col).label(tip).help(tip)
        });
        let conflict_badge = it.conflict.then(|| {
            icon(&WARNING, 12.0).color(roles.readable_err()).label("Sync conflict copy").help("Sync conflict copy")
        });
        list = list.child(
            super::components::Highlight::controlled(p, on).apply(
                row()
                    .key(format!("pal-{i}"))
                    .h(ROW_H)
                    .w_full()
                    .gap(space::GAP_CONTROL)
                    .px(space::PX_8)
                    .center_y()
                    .radius(radius::CONTROL)
                    .role("option")
                    .checked(on)
                    .label(row_label),
            )
            .on_hover(move |s: &mut App| {
                    if let Some(p) = s.pal_mut()
                        && p.idx != i
                    {
                        p.idx = i;
                    }
                })
                .on_press_tx(move |s: &mut App, tx| commands::run(s, action.clone(), tx))
                .child(lead_icon)
                .child(rich(t.clone(), spans).font(lbl_style).color(text_ink).truncate().grow(1.0).shrink().min_w(0.0).help_when_truncated(t))
                .children(lock_badge)
                .children(conflict_badge)
                // The note's folder, or the command's key cap (`components::kbd`, `SCROLLFADE`).
                .children((!it.sub.is_empty()).then(|| {
                    if cmds {
                        kbd(p, it.sub.clone(), true).key("kbd")
                    } else {
                        text(it.sub.clone()).font(styles::literal(styles::scale::SMALL)).color(p.mute).truncate_head().shrink().min_w(0.0).max_w(SUB_W).help_when_truncated(it.sub.clone())
                    }
                })),
        );
    }
    if d.items.is_empty() {
        let empty_msg = if searching && q.text.trim().is_empty() {
            "Type to search notes and #tags."
        } else {
            "Nothing matches."
        };
        list = list.child(label(empty_msg, lbl_style, p.mute).py(12.0).px(space::PX_8));
    }
    // The list is at most 392 tall, and less in a short window, snapped to whole rows so no
    // command row is sliced in half across the bottom scrollport edge on open.
    let top = (v.vh * 0.11).round();
    let avail = (v.vh - top - LAYER_BOTTOM - HEAD_H - FOOT_H).clamp(0.0, 392.0);
    let stride = ROW_H + ROW_GAP;
    let visible_rows = ((avail - LIST_PAD + ROW_GAP) / stride).floor().max(0.0);
    let rows_h = if visible_rows > 0.0 { visible_rows * ROW_H + (visible_rows - 1.0) * ROW_GAP } else { 0.0 };
    let scroll_max_h = if d.items.is_empty() {
        avail
    } else if d.items.len() as f32 > visible_rows {
        (LIST_PAD + rows_h).min(avail)
    } else {
        (2.0 * LIST_PAD + rows_h).min(avail)
    };
    let (enter_t, exit_t) = if reduced {
        (Transition::none(), Transition::none())
    } else {
        super::tab_transition(pal.slide_dir)
    };
    let scroller = el()
        .key("pal-pane-clip")
        .w_full()
        .clip_soft(0.0)
        .child_exit(exit_t)
        .child(
            el()
                .key(format!("pal-pane-{}", pal.mode_gen))
                .w_full()
                .transition(enter_t)
                .child(
                    col()
                        .key("pal-scroll")
                        .w_full()
                        .max_h(scroll_max_h)
                        .min_h(0.0)
                        .scroll(ScrollSpec { stick_bottom: false })
                        .scroll_margin(PAL_FADE)
                        .child(faded_h("pal", p.bg, PAL_FADE, list)),
                ),
        );

    // A key cap in the shared `<kbd>` style, then what it does (C14, SCROLLFADE).
    let hint = |k: String, what: &str| key_hint(p, k, what, p.mute);
    let km = &v.s.keymap;
    let prev_k = km.label("palette.previous");
    let next_k = km.label("palette.next");
    let nav_k = match (prev_k.as_str(), next_k.as_str()) {
        ("", "") => String::new(),
        (a, "") => a.to_string(),
        ("", b) => b.to_string(),
        (a, b) if a.chars().count() == 1 && b.chars().count() == 1 => format!("{a} {b}"),
        (a, b) => format!("{a}/{b}"),
    };
    let run_k = km.label("palette.run");
    let close_k = km.label("palette.close");
    let foot = row()
        .key("pal-foot")
        .h(FOOT_H)
        .w_full()
        .gap(16.0)
        .px(18.0)
        .center_y()
        .border_sides([1.0, 0.0, 0.0, 0.0], p.line)
        .border_layout()
        .clip_rounded(0.0)
        .children((!nav_k.is_empty()).then(|| hint(nav_k, "select")))
        .children((!moving).then(|| hint("\u{2190} \u{2192}".into(), "mode")))
        .children((!run_k.is_empty()).then(|| hint(run_k, if moving { "move" } else if cmds { "run" } else { "open" })))
        .children((!close_k.is_empty()).then(|| hint(close_k, "close")))
        .child(el().grow(1.0))
        .child(if moving {
            el()
        } else if !cmds && !searching && d.total > 50 {
            label(format!("Showing 50 of {}", d.total), styles::small().features(styles::INTER_FEATURES_TNUM), p.mute)
        } else if searching && d.total > 0 {
            label(format!("{} {}", d.total, if d.total == 1 { "match" } else { "matches" }), styles::small().features(styles::INTER_FEATURES_TNUM), p.mute)
        } else {
            el()
        });

    let mode_picker = (!moving && pal.mode_picker_open).then(|| {
        let ic_ink = Zone::Chrome.icon_rest(p);
        let modes: [(PalMode, &str, &str, &rune::Icon); 3] = [
            (PalMode::Commands, "pal-mode-commands", "Commands", &KEY_CMD),
            (PalMode::Search, "pal-mode-search", "Search", &SEARCH),
            (PalMode::Files, "pal-mode-notes", "Notes", &FILE_TEXT),
        ];
        let mut menu = popup_frame(col(), p)
            .key("pal-mode-picker")
            .pin(Some(18.0), Some(HEAD_H - 4.0), None, None)
            .w(180.0)
            .padding(space::PX_4)
            .gap(space::GAP_MICRO)
            .radius(radius::FIELD)
            .paint_order(30)
            .role("menu");
        for (m, key, title, ic) in modes {
            let active = d.mode == m;
            let row_el = row()
                .key(key)
                .w_full()
                .h(size::MENU_ROW)
                .px(space::PX_8)
                .gap(space::GAP_CONTROL)
                .center_y()
                .radius(radius::CONTROL)
                .fill(if active { p.act } else { Color::TRANSPARENT })
                .hover(if active { p.act } else { p.hover })
                .cursor(rune::Cursor::Pointer)
                .role("menuitemradio")
                .checked(active)
                .label(title)
                .on_press_tx(move |s: &mut App, tx| {
                    if let Some(pal) = s.pal_mut() {
                        if pal.mode != m {
                            let old_i = pal.mode.cycle_index().unwrap_or(0);
                            let new_i = m.cycle_index().unwrap_or(0);
                            pal.slide_dir = if new_i >= old_i { 1 } else { -1 };
                            pal.mode = m;
                            pal.mode_gen = pal.mode_gen.wrapping_add(1);
                            pal.idx = 0;
                        }
                        pal.mode_picker_open = false;
                    }
                    tx.focus("pal-input", false);
                })
                .child(icon(ic, 14.0).color(if active { p.acc } else { ic_ink }))
                .child(label(title, nav(styles::scale::CONTROL, false), p.ink).grow(1.0))
                .children(active.then(|| icon(&CHECK, 12.0).color(p.acc)));
            menu = menu.child(row_el);
        }
        menu
    });

    let panel = dialog_frame(p, "palette-frame", Some(size::DIALOG_W_PALETTE))
        .child(
            col()
                .key("palette")
                .w_full()
                .radius(radius::DIALOG)
                .clip_rounded(radius::DIALOG)
                .role("dialog")
                .label(match d.mode {
                    PalMode::MoveFolder => "Move to folder",
                    PalMode::Commands => "Commands",
                    PalMode::Search => "Search",
                    PalMode::Files => "Quick switcher",
                })
                .child(head)
                .child(scroller)
                .child(foot),
        )
        .children(mode_picker);
    Card { el: panel, plane: Some(col().items_center().pt(top).px(space::DIALOG_MARGIN).pb(LAYER_BOTTOM)) }
}

/// The palette's field, for its edit hook, which can still run in the frame the palette
/// closes; that last edit lands in a scratch field.
fn pal_field(s: &mut App) -> &mut rune::TextEdit {
    if s.pal().is_some() {
        return &mut s.pal_mut().expect("checked above").q;
    }
    s.field("pal-closed", String::new)
}

fn on_pal_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let dark = s.sys_dark.get();
    let dark = s.is_dark(dark);
    let Some(d) = pal_data(s, dark) else { return false };
    let n = d.items.len().max(1);
    if matches!(ev.key, Key::Left | Key::Right) && ev.mods == rune::Mods::default() && d.mode != PalMode::MoveFolder {
        if let Some(p) = s.pal_mut() {
            let dir = if ev.key == Key::Right { 1 } else { -1 };
            p.mode = p.mode.cycle(dir);
            p.slide_dir = dir;
            p.mode_gen = p.mode_gen.wrapping_add(1);
            p.idx = 0;
            p.mode_picker_open = false;
        }
        return true;
    }
    for a in s.keymap.lookup(Ctx::Palette, ev) {
        match a.id {
            "palette.next" => {
                if let Some(p) = s.pal_mut() {
                    p.idx = (d.idx + 1) % n;
                    tx.scroll_into_view(format!("pal-{}", p.idx));
                }
                return true;
            }
            "palette.previous" => {
                if let Some(p) = s.pal_mut() {
                    p.idx = (d.idx + n - 1) % n;
                    tx.scroll_into_view(format!("pal-{}", p.idx));
                }
                return true;
            }
            "palette.run" => {
                if let Some(it) = d.items.into_iter().nth(d.idx) {
                    commands::run(s, it.action, tx);
                }
                return true;
            }
            "palette.close" => {
                if let Some(p) = s.pal_mut()
                    && p.mode_picker_open
                {
                    p.mode_picker_open = false;
                    return true;
                }
                // IX-03: Esc clears a non-empty filter first; the next Esc closes the palette.
                if let Some(p) = s.pal_mut()
                    && !p.q.text.is_empty()
                {
                    p.q = rune::TextEdit::new("");
                    p.idx = 0;
                    return true;
                }
                s.dismiss(tx);
                return true;
            }
            _ => {}
        }
    }
    // Esc with Shift/Ctrl/Alt still dismisses when palette.close is bound to Esc (MODESC2).
    if matches!(ev.key, Key::Escape) && !ev.mods.logo && s.keymap.chords("palette.close").contains(&"Esc") {
        if let Some(p) = s.pal_mut()
            && p.mode_picker_open
        {
            p.mode_picker_open = false;
            return true;
        }
        if let Some(p) = s.pal_mut()
            && !p.q.text.is_empty()
        {
            p.q = rune::TextEdit::new("");
            p.idx = 0;
            return true;
        }
        s.dismiss(tx);
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_dispatches_via_keymap_and_respects_modifiers() {
        let dir = std::env::temp_dir().join(format!("quire-pal-km-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Alpha.md"), "# Alpha\n").unwrap();
        std::fs::write(dir.join("Beta.md"), "# Beta\n").unwrap();

        let app = crate::app::init();
        let mut rt = rune::Runtime::new(app, crate::ui::view, (1280.0, 800.0), rune::Env { system_dark: false, scale: 1.0 });
        rt.update(|s, tx| {
            s.open_vault(dir.clone(), tx);
            s.keymap.set("palette.next", vec!["Ctrl+N".into()]);
            s.open_palette(PalMode::Files, tx);
        });
        assert_eq!(rt.state.pal().unwrap().idx, 0);

        // Shift+Down must NOT advance when palette.next is rebound to Ctrl+N (nor on default Down).
        rt.update(|s, tx| {
            let shift_down = KeyEvent { key: Key::Down, mods: rune::Mods { shift: true, ..rune::Mods::default() } };
            assert!(!on_pal_key(s, &shift_down, tx));
        });
        assert_eq!(rt.state.pal().unwrap().idx, 0);

        // Custom Ctrl+N binding advances selection!
        rt.update(|s, tx| {
            let ctrl_n = KeyEvent { key: Key::Command('n'), mods: rune::Mods { cmd: true, ctrl: !cfg!(target_os = "macos"), ..rune::Mods::default() } };
            assert!(on_pal_key(s, &ctrl_n, tx));
        });
        assert_eq!(rt.state.pal().unwrap().idx, 1);

        // IX-03: Esc clears a non-empty query first, then closes the palette on the next Esc.
        rt.update(|s, _| {
            if let Some(p) = s.pal_mut() {
                p.q = rune::TextEdit::new("al");
            }
        });
        let esc = KeyEvent { key: Key::Escape, mods: rune::Mods::default() };
        rt.update(|s, tx| assert!(on_pal_key(s, &esc, tx)));
        assert!(rt.state.pal().is_some(), "first Esc keeps palette open when clearing query");
        assert!(rt.state.pal().unwrap().q.text.is_empty(), "first Esc clears the query");
        assert_eq!(rt.state.pal().unwrap().idx, 0, "clearing query resets selection to 0");
        rt.update(|s, tx| assert!(on_pal_key(s, &esc, tx)));
        assert!(rt.state.pal().is_none(), "second Esc closes the palette");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn palette_has_no_footer_mode_shortcuts_or_legacy_mode_bindings() {
        let dir = std::env::temp_dir().join(format!("quire-pal-modes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Alpha.md"), "# Alpha\n").unwrap();

        let app = crate::app::init();
        let mut rt = rune::Runtime::new(app, crate::ui::view, (1280.0, 800.0), rune::Env { system_dark: false, scale: 1.0 });
        rt.on_key = Some(crate::keys::on_key);
        let d = dir.clone();
        rt.update(move |s, tx| {
            s.open_vault(d, tx);
            s.open_palette(PalMode::Commands, tx);
        });
        rt.frame(1.0 / 60.0);

        let foot_text = |rt: &rune::Runtime<App>| -> String {
            rt.elements()
                .into_iter()
                .filter(|e| e.path.contains("pal-foot") && !e.exiting)
                .filter_map(|e| e.text)
                .collect::<Vec<_>>()
                .join(" ")
        };

        // Commands mode footer has no "for notes" shortcut hint.
        let cmd_foot = foot_text(&rt);
        assert!(!cmd_foot.contains("for notes"), "commands footer must not advertise quick-switcher: {cmd_foot:?}");

        // Backspace on an empty Commands query must not switch to Notes.
        let bs = KeyEvent { key: Key::Backspace, mods: rune::Mods::default() };
        rt.update(|s, tx| {
            let _ = on_pal_key(s, &bs, tx);
        });
        assert_eq!(rt.state.pal().unwrap().mode, PalMode::Commands, "Backspace must not switch palette mode");

        // Ctrl+Shift+O inside the palette must not switch to Notes.
        let ctrl_shift_o = KeyEvent {
            key: Key::Command('o'),
            mods: rune::Mods { cmd: true, ctrl: !cfg!(target_os = "macos"), shift: true, ..rune::Mods::default() },
        };
        rt.update(|s, tx| {
            let _ = crate::keys::on_key(s, &ctrl_shift_o, tx);
        });
        assert_eq!(rt.state.pal().unwrap().mode, PalMode::Commands, "Ctrl+Shift+O inside palette must not switch mode");

        // Switch to Notes via Left arrow; footer has no "for commands" hint and typing '>' stays in Notes.
        let left = KeyEvent { key: Key::Left, mods: rune::Mods::default() };
        rt.update(|s, tx| assert!(on_pal_key(s, &left, tx)));
        assert_eq!(rt.state.pal().unwrap().mode, PalMode::Files);
        rt.frame(1.0 / 60.0);
        let notes_foot = foot_text(&rt);
        assert!(!notes_foot.contains("for commands"), "notes footer must not advertise '>' for commands: {notes_foot:?}");

        rt.update(|s, _| {
            if let Some(p) = s.pal_mut() {
                p.q = rune::TextEdit::new(">new");
            }
        });
        let data = pal_data(&rt.state, false).expect("palette data");
        assert_eq!(data.mode, PalMode::Files, "typing '>' in Notes mode must stay in Notes mode");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn palette_rows_match_menu_height_and_render_icons() {
        let _env = crate::scroll_tests::ENV.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("quire-pal-icons-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let vault = dir.join("vault");
        std::fs::create_dir_all(&vault).unwrap();
        std::fs::write(vault.join("Alpha.md"), "# Alpha\n").unwrap();
        unsafe {
            std::env::set_var("HOME", &dir);
            std::env::set_var("XDG_CONFIG_HOME", dir.join("cfg"));
            std::env::set_var("XDG_DATA_HOME", dir.join("data"));
            std::env::set_var("XDG_STATE_HOME", dir.join("state"));
        }

        let app = crate::app::init();
        let mut rt = rune::Runtime::new(app, crate::ui::view, (1280.0, 800.0), rune::Env { system_dark: false, scale: 1.0 });
        rt.update(|s, tx| {
            s.open_vault(vault.clone(), tx);
            s.open_palette(PalMode::Commands, tx);
        });
        for _ in 0..6 {
            rt.frame(1.0 / 60.0);
        }
        let els = rt.elements();
        let row0 = els.iter().find(|e| e.key.as_deref() == Some("pal-0") && !e.exiting).expect("pal-0");
        assert_eq!(row0.rect[3], size::MENU_ROW, "palette row matches regular menu height (30 pt)");
        let has_icon = els
            .iter()
            .any(|e| !e.exiting && e.role == "icon" && e.path.contains("/pal-0/") && (e.rect[2] - 14.0).abs() < 0.5);
        assert!(has_icon, "palette command row renders a 14 pt leading menu icon");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
