//! The left sidebar (`docs/reader-writer/behavior/sidebar.md`): the 40 pt header with the window
//! corner's room, vault switcher and "+", the elevated Open card over the vault (or search's
//! results, or the tags), the floating search bar directly above the footer, and the footer with
//! the tags, trash, sync and settings buttons. In Note mode the shelf and a footer with the
//! settings button alone (SB-119). One builder serves the docked sidebar and the drawer.

mod parts;
mod results;
mod sections;
mod shelf;
mod tree;

pub use tree::drag_ghost;

use rune::{El, ScrollSpec, col, el, icon, row, text, text_input};

use super::V;
use super::panel;
use super::styles::{medium, nav};
use super::icons::{CHEVRON_DOWN, CLOSE, GEAR, PLUS, SEARCH, TAG, TRASH};
use super::components::Control;
use crate::app::App;
use crate::roles::Roles;

/// The sidebar's width, docked or in its drawer.
pub(super) const W: f32 = crate::page::SIDEBAR_W;
/// What the docked sidebar takes from the page: its width and the line on its right edge.
pub(super) const DOCKED_W: f32 = crate::page::SIDEBAR_DOCKED_W;

/// A row's room after its 24 pt button so the 14 pt icon inside ends 8 pt from the row's end.
const BUTTON_END: f32 = 3.0;
/// The top bar's and the footer's buttons, and the search field's height.
const BUTTON: f32 = 28.0;
/// The top bar's and the footer's padding.
const BAR_PAD: f32 = 8.0;
/// The sidebar's icons (SB-07).
pub(super) const ICON: f32 = 14.0;

/// Zen-mode left-edge hover trigger and floating Open tabs widget (up to one-third of the window
/// height, anchored near the top-to-mid left edge without showing the full sidebar).
pub(crate) fn zen_open_tabs(v: V) -> Vec<El> {
    if !v.focus() || v.s.shelf().is_empty() || v.s.layer().is_some() {
        return Vec::new();
    }
    let top = super::titlebar::BAR_H + super::tokens::space::PX_8;
    let edge_h = ((v.vh - top) * 0.45).clamp(140.0, 360.0);
    let edge = el()
        .key("zen-tabs-edge")
        .pin(Some(0.0), Some(top), None, None)
        .w(14.0)
        .h(edge_h)
        .paint_order(34)
        .on_hover_change(|s: &mut App, inside, _| {
            s.zen_tabs_edge = inside;
        });
    let mut out = vec![edge];
    if v.s.zen_tabs_open() {
        let max_h = (v.vh / 3.0).clamp(120.0, (v.vh - top - super::tokens::space::PX_16).max(120.0));
        let slide = super::tokens::motion::drawer_spring();
        let wrap = el()
            .key("zen-tabs-wrap")
            .pin(Some(0.0), Some(top), None, None)
            .pl(super::tokens::space::PX_8)
            .pr(super::tokens::space::PX_8)
            .pb(super::tokens::space::PX_8)
            .paint_order(35)
            .transition(super::tokens::motion::slide_reversible(super::tokens::motion::Travel::Right, slide, true))
            .on_hover_change(|s: &mut App, inside, _| {
                s.zen_tabs_card = inside;
            })
            .child(sections::zen_shelf_card(v, max_h));
        out.push(wrap);
    }
    out
}

pub fn sidebar(v: V) -> El {
    let p = v.p;
    let c = Roles::panel(p);
    let s = v.s;
    // The sidebar runs the window's full height, its edge a visible panel-derived line from top to bottom.
    let side = super::focus::pane(col(), crate::focus::Pane::Sidebar)
        .key("sidebar")
        .w(W)
        .h_full()
        .min_h(0.0)
        .fill(p.side)
        .border_sides([0.0, 1.0, 0.0, 0.0], c.hairline)
        .border_layout()
        .child(header(v));
    if s.note_mode() {
        // Note mode has no folder: no search, "+", vault or tags.
        return side.child(sections::lists(v)).child(foot(v));
    }
    // While the field holds text other than spaces, the results take the room of both lists
    // (SB-57). The lists' folds, split, scroll and open folders wait as they were.
    let middle = match s.results() {
        Some(r) => scroll("results-scroll", results::results(v, &r)),
        None => sections::lists(v),
    };
    side.child(middle).child(search_bar(v)).child(foot(v))
}

/// The unified 40 pt sidebar header: reserves `corner-room` for the window corner's toggle,
/// shows a clickable Vault Switcher (`vault-switcher`) opening `MenuOf::Folder`, and hosts the
/// primary "+" (`new-note`) action at its trailing edge so the search bar spans full width below.
fn header(v: V) -> El {
    let p = v.p;
    let c = Roles::panel(p);
    let s = v.s;
    let mut head = row()
        .key("side-head")
        .w_full()
        .h(super::titlebar::BAR_H)
        .pr(BAR_PAD)
        .gap(6.0)
        .center_y()
        .child(super::titlebar::corner_room().w(super::titlebar::CORNER_W));
    if s.note_mode() {
        return head.child(
            text("Notes")
                .font(medium(parts::ROW_TEXT))
                .color(c.dim)
                .truncate()
                .grow(1.0)
                .shrink()
                .min_w(0.0),
        );
    }
    let vault_name = s.vault.as_ref().map_or_else(|| "Folder".to_string(), |x| x.name.clone());
    let menu_open = matches!(s.layer(), Some(crate::layer::Layer::Menu(m)) if matches!(m.of, crate::layer::MenuOf::Folder));
    let switcher = super::components::Highlight::chrome(p, super::tokens::Zone::Panel)
        .key("vault-switcher")
        .apply(
            super::focus::stop(row())
                .key("vault-switcher")
                .h(super::tokens::size::CONTROL_BAR)
                .px(6.0)
                .gap(4.0)
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .center_y()
                .radius(parts::RADIUS)
                .role("button")
                .expanded(menu_open)
                .label(format!("{vault_name} folder menu"))
                .help("Switch folder or create new folder")
                .keeps_text_selection()
                .control(|s: &mut App, tx| {
                    s.open_menu(crate::layer::MenuOf::Folder, (BAR_PAD, super::titlebar::BAR_H), tx);
                })
                .child(text(vault_name).font(medium(parts::ROW_TEXT)).color(c.text).truncate().shrink().min_w(0.0))
                .child(icon(&CHEVRON_DOWN, 10.0).color(c.faint)),
        );
    let new_note = super::components::IconButton::new(p, "new-note", &PLUS, s.keymap.tip("New note", "app.new-note"))
        .size(super::components::IconButtonSize::Bar)
        .zone(super::tokens::Zone::Panel)
        .aria_label("New note")
        .focus_stop()
        .keeps_text_selection()
        .on_press(|s: &mut App, tx| s.new_note(None, tx));
    head = head.child(switcher).child(new_note);
    head
}

/// Subtle scroll-edge fade shared by sidebar lists (`side-scroll`, `results-scroll`,
/// `shelf-scroll`) so short drawers soften cropped rows instead of hard-clipping (`SCROLLFADE`).
pub(super) fn scroll_fade() -> rune::ScrollFade {
    rune::ScrollFade::strength(super::tokens::space::SCROLL_FADE_PANEL).full_at(1.0).linear()
}

/// A list that scrolls in the room left to it. A focused row's ring reaches RING_ROOM past the
/// row: a row that takes focus scrolls in far enough to show it, and the list leaves that room
/// at its ends (RING).
pub(super) fn scroll(key: &str, body: El) -> El {
    col()
        .key(key)
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .scroll(ScrollSpec { stick_bottom: false })
        .scroll_fade(scroll_fade())
        .scroll_margin(panel::RING_ROOM)
        .child(col().w_full().pt(panel::RING_ROOM).pb(12.0).child(body))
}

/// The floating search bar anchored directly above the footer (SB-01, SB-09): spans full
/// sidebar width with clean breathing room above the footer hairline so the elevated Open card
/// sits directly beneath the 40 pt header. In browse mode it omits a top border so the vault
/// scroll fade meets it seamlessly; while search results replace the lists, a 1 pt top hairline
/// frames the bottom input bar cleanly.
fn search_bar(v: V) -> El {
    let mut bar = row()
        .key("side-top")
        .w_full()
        .px(BAR_PAD)
        .pt(4.0)
        .pb(BAR_PAD)
        .center_y()
        .child(search_field(v));
    if v.s.results().is_some() {
        let c = Roles::panel(v.p);
        bar = bar.pt(BAR_PAD).border_sides([1.0, 0.0, 0.0, 0.0], c.hairline).border_layout();
    }
    bar
}

/// The search field: a magnifier, the field, and a clear button while it holds text (SB-10).
fn search_field(v: V) -> El {
    let p = v.p;
    let c = Roles::panel(p);
    let s = v.s;
    let first = s.results().and_then(|r| r.first().map(|row| row.key()));
    let last = s.results().and_then(|r| r.rows().last().map(|row| row.key()));
    let field = super::focus::stop(text_input(&s.query, nav(parts::ROW_TEXT, false)))
        .key("search")
        .single_line()
        .py(1.0)
        .grow(1.0)
        .min_w(0.0)
        .color(c.text)
        .placeholder("Search notes", c.faint)
        .caret(p.ink, p.sel)
        .label("Search notes")
        .help(s.keymap.tip("Search notes", "app.search-notes"))
        .on_edit(|s: &mut App| &mut s.query)
        // Down or Up moves into the results above the search bar, and Enter chooses the filled
        // row, the first (SB-66); with no match Enter does nothing (SB-69). Esc goes by
        // `App::search_escape`, then gives the note the keys, which the field would otherwise
        // drop; in the drawer that Esc is the drawer's, as from a row (SB-92). Esc with Shift,
        // Ctrl or Alt goes round again as Esc (`keys::esc_again`).
        .on_input_key(move |s: &mut App, ev: &rune::KeyEvent, tx: &mut rune::Tx| {
            if crate::keys::esc_again(ev, tx) {
                return true;
            }
            if ev.mods != rune::Mods::default() {
                return false;
            }
            match (&ev.key, &first, &last) {
                (rune::Key::Escape, _, _) if s.search_escape(tx) => {}
                (rune::Key::Escape, _, _) if s.layer().is_none() => s.keys_to_note(tx),
                (rune::Key::Down, Some(k), _) => {
                    s.res_focus = Some(k.clone());
                    tx.focus(k.clone(), true);
                }
                (rune::Key::Up, _, Some(k)) => {
                    s.res_focus = Some(k.clone());
                    tx.focus(k.clone(), true);
                }
                (rune::Key::Enter, Some(k), _) => s.choose_result(k, tx),
                (rune::Key::Enter, None, _) => {}
                _ => return false,
            }
            true
        });
    let end = if !s.query.text.is_empty() {
        Some(
            super::components::IconButton::new(p, "search-clear", &CLOSE, "Clear search")
                .size(super::components::IconButtonSize::Mini)
                .zone(super::tokens::Zone::Panel)
                .tint(c.faint, c.text)
                .ring(super::tokens::FocusRing::Inset)
                .focus_stop()
                .on_press(|s: &mut App, tx| {
                    s.query = rune::TextEdit::new("");
                    s.query.focused = true;
                    tx.focus("search", false);
                }),
        )
    } else if !s.query.focused {
        let hint = s.keymap.label("app.search-notes");
        (!hint.is_empty()).then(|| kbd(v, hint))
    } else {
        None
    };
    super::components::input_frame(p, "search-box", super::components::InputSize::Panel, false, s.query.focused)
        .grow(1.0)
        .min_w(0.0)
        .pl(super::tokens::space::PX_8)
        .pr(super::tokens::space::PAD_TRACK)
        .gap(super::tokens::space::GAP_FIELD)
        .fill(c.shelf)
        .child(icon(&SEARCH, ICON).color(c.faint))
        .child(field)
        .children(end)
}

/// A key's name in a chip, as the field's hint (SB-10) and the filled result's (SB-65).
pub(super) fn kbd(v: V, k: String) -> El {
    super::components::kbd(v.p, k, true)
}

/// The footer: the tags button on the left, ambient sync status in the middle when configured,
/// and the settings button on the right (SB-78). Note mode has no tags or sync.
fn foot(v: V) -> El {
    let p = v.p;
    let s = v.s;
    let c = Roles::panel(p);
    // The tags show as the search for "#" (SB-74, SB-75).
    let tags = (!s.note_mode()).then(|| {
        let on = s.query.text.trim_start().starts_with('#');
        super::components::IconButton::new(p, "foot-tags", &TAG, "Tags")
            .size(super::components::IconButtonSize::Bar)
            .zone(super::tokens::Zone::Panel)
            .toggle(super::components::ToggleKind::Switch(on))
            .focus_stop()
            .keeps_text_selection()
            .on_press(|s: &mut App, tx| s.toggle_tags(tx))
    });
    let trash = (!s.note_mode()).then(|| {
        let count = s.trash_entries.len();
        let on = s.layer_is(crate::layer::Kind::Trash);
        let tip = if count > 0 { format!("Trash ({count})") } else { "Trash".to_string() };
        super::components::IconButton::new(p, "foot-trash", &TRASH, tip)
            .size(super::components::IconButtonSize::Bar)
            .zone(super::tokens::Zone::Panel)
            .toggle(super::components::ToggleKind::PanelActive(on))
            .aria_label("Trash")
            .focus_stop()
            .keeps_text_selection()
            .on_press(|s: &mut App, tx| s.open_trash(tx))
    });
    let middle = match s.sync_label() {
        Some((lbl, busy, failed)) => {
            let dot = if failed { p.err } else if busy { p.acc } else { p.mute };
            let tip = if failed {
                s.sync
                    .error
                    .as_deref()
                    .map_or_else(|| "Sync failed · Click to retry".to_string(), |e| format!("Sync failed: {e} · Click to retry"))
            } else {
                "Open sync settings".to_string()
            };
            let sync_text = if failed { "Retry sync".to_string() } else { lbl.clone() };
            let mut sync = super::focus::stop(row())
                .key("side-sync")
                .h(super::tokens::size::CONTROL_BAR)
                .px(8.0)
                .gap(6.0)
                .center_y()
                .shrink()
                .min_w(0.0)
                .radius(if failed { super::tokens::radius::PILL } else { 6.0 })
                .role("button")
                .label(sync_text.clone())
                .help(tip)
                .keeps_text_selection()
                .control(move |s: &mut App, tx| {
                    if failed {
                        s.sync_now();
                    } else {
                        s.open_settings(tx);
                        s.set_sec = crate::app::Sec::Sync;
                    }
                })
                .child(super::components::status_dot(dot))
                .child(text(sync_text).font(nav(panel::BODY_SMALL, failed)).color(if failed { super::styles::error_ink(p) } else { c.faint }).truncate().shrink().min_w(0.0));
            if failed {
                sync = sync.fill(p.err.alpha(if p.dark { 0.14 } else { 0.10 })).border(1.0, p.err.alpha(0.32)).border_layout();
            }
            let sync = super::components::Highlight::chrome(p, super::tokens::Zone::Panel)
                .key("side-sync")
                .fill(if failed { p.err.alpha(if p.dark { 0.22 } else { 0.16 }) } else { c.hover })
                .apply(sync);
            row().grow(1.0).shrink().min_w(0.0).justify_center().center_y().child(sync)
        }
        None => el().grow(1.0),
    };
    let settings_tip = s.keymap.tip("Settings", "app.settings");
    let settings = super::components::IconButton::new(p, "foot-settings", &GEAR, settings_tip)
        .size(super::components::IconButtonSize::Bar)
        .zone(super::tokens::Zone::Panel)
        .aria_label("Settings")
        .focus_stop()
        .keeps_text_selection()
        .on_press(|s: &mut App, tx| s.open_settings(tx));
    row()
        .key("side-foot")
        .w_full()
        .h(super::tokens::size::FOOTER_H)
        .px(BAR_PAD)
        .gap(4.0)
        .center_y()
        .border_sides([1.0, 0.0, 0.0, 0.0], c.hairline)
        .border_layout()
        .role("toolbar")
        .label("Sidebar footer")
        .focus_group()
        .children(tags)
        .children(trash)
        .child(middle)
        .child(settings)
}
