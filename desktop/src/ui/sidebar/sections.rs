//! The two lists: the elevated inset Open tabs card over the vault, each under its label, with
//! a quiet hover-revealed resize lip between them (SB-14, SB-33 to SB-48). The card shares the
//! sidebar's flat background and lifts via border + elevation shadow, auto-capping at 4 tabs
//! with smooth scrolling for additional tabs.

use rune::{El, Live, Phase, col, el, icon, row, text};

use super::super::V;
use super::super::panel;
use super::super::styles::{INTER_FEATURES_COUNT, medium, nav};
use super::super::tokens::{Elevation, Zone, space};
use super::super::icons::{CHEVRON_DOWN, SORT};
use super::super::components::{Button, CARD_BORDER, Control, panel_card, panel_scroll, section_header};
use super::parts::{COUNT_TEXT, END_TEXT, GAP, INSET, LABEL_H, RADIUS, ROW_H, ROW_PX, ROW_TEXT, TEXT_X, label_row};
use super::{BAR_PAD, BUTTON, shelf, tree};
use crate::app::App;
use crate::roles::Roles;
use crate::sidebar::{Section, split};

/// Outer top margin above the elevated Open card directly beneath the 40 pt header.
const CARD_MT: f32 = 4.0;
/// The card's padding on each side: its text starts at the rows' text edge and its fold chevron
/// ends where the rows' counts do.
pub(super) const CARD_PX: f32 = TEXT_X - INSET - CARD_BORDER;
/// Header height inside the elevated Open card ("Open  4 open" + fold chevron).
const CARD_HEAD_H: f32 = 34.0;
/// Maximum tabs shown before the elevated Open card scrolls automatically.
pub(super) const MAX_AUTO_TABS: usize = 4;
/// Maximum pinned note rows shown before the `PINNED` section scrolls (`P-SIDE-03`).
const MAX_AUTO_PINNED: usize = 5;
/// The room above the vault's label under the resize lip.
const VAULT_TOP: f32 = 2.0;
/// Quiet hover-revealed resize lip under the elevated Open card (SB-33).
const HANDLE: f32 = 10.0;

/// The height the shelf card and the vault share: the window less its header, the collapsible
/// search bar (when active) and the footer.
fn room(v: V) -> f32 {
    let search_bar = if v.s.search_active() { 2.0 + BUTTON + BAR_PAD } else { 0.0 };
    let foot_bar = BUTTON + 12.0 + 1.0;
    let top_edge = if v.left_over() { 0.0 } else { v.shell_frame().bar_top() };
    (v.vh - top_edge - super::super::titlebar::BAR_H - search_bar - foot_bar - CARD_MT).max(0.0)
}

/// The elevated card's outer height for inner list content `rows` tall.
fn shelf_h(rows: f32) -> f32 {
    2.0 * CARD_BORDER + CARD_HEAD_H + rows
}

/// The vault's least height: its label and two rows (SB-36).
fn vault_min() -> f32 {
    VAULT_TOP + LABEL_H + panel::RING_ROOM + 2.0 * ROW_H + GAP
}

/// The folded vault's one row: its label between `VAULT_TOP` above and below, under a 1 pt line
/// (SB-42).
fn vault_folded_h() -> f32 {
    2.0 * VAULT_TOP + LABEL_H + 1.0
}

/// Height reserved by the `PINNED · N` section between Open and Notes (0 when nothing is pinned).
fn pinned_height(count: usize) -> f32 {
    if count == 0 {
        return 0.0;
    }
    let visible = count.min(MAX_AUTO_PINNED);
    let rows_h = visible as f32 * ROW_H + visible.saturating_sub(1) as f32 * GAP;
    let extra = if count > MAX_AUTO_PINNED { panel::RING_ROOM } else { 0.0 };
    LABEL_H + rows_h + extra + space::PX_6
}

/// The `PINNED · N` section rendered cleanly between the elevated Open shelf and the Notes tree
/// when at least one valid pinned note exists (`P-SIDE-03`).
fn pinned_el(v: V) -> Option<El> {
    let pinned = v.s.pinned_notes();
    if pinned.is_empty() {
        return None;
    }
    let head = row()
        .key("label-pinned")
        .h(LABEL_H)
        .mx(INSET)
        .px(ROW_PX)
        .center_y()
        .child(section_header(v.p, &format!("Pinned · {}", pinned.len()), false));
    let list = tree::pinned_list(v, &pinned);
    let body = if pinned.len() > MAX_AUTO_PINNED {
        let cap = MAX_AUTO_PINNED as f32 * ROW_H + (MAX_AUTO_PINNED - 1) as f32 * GAP + panel::RING_ROOM;
        panel_scroll("pinned-scroll", list).max_h(cap)
    } else {
        list
    };
    Some(col().key("pinned-section").w_full().pb(space::PX_6).child(head).child(body))
}

/// The elevated Open card over the optional `PINNED · N` section and the vault. Until two notes
/// are open the shelf is gone, and the vault takes the remaining room with a label that does not
/// fold (SB-125). In Note mode the card takes the room alone (SB-119).
pub(super) fn lists(v: V) -> El {
    let s = v.s;
    let n = shelf::count(v);
    let out = col().key("lists").w_full().grow(1.0).min_h(0.0);
    if s.note_mode() {
        return out.child(shelf_el(v, n, None, false, 0.0).grow(1.0).mb(space::PX_8));
    }
    let pinned = pinned_el(v);
    let pinned_h = pinned_height(s.pinned_notes().len());
    if !s.shelf_shows() {
        return out.children(pinned).child(vault_el(v, false, false));
    }
    match s.side_folded() {
        // The shelf stays as tall as its tabs, up to the room the folded vault leaves, and the
        // folded vault keeps its place above the search bar (SB-42).
        Some(Section::Vault) => {
            let room = (room(v) - space::PX_8 - vault_folded_h()).max(0.0);
            let h = shelf_h(shelf::fit_capped(v, n)).min(room);
            out.child(shelf_el(v, n, Some(h), true, 0.0))
                .child(el().grow(1.0))
                .child(vault_el(v, true, true))
        }
        Some(Section::Shelf) => out
            .child(shelf_el(v, n, None, true, pinned_h).mb(space::PX_8))
            .children(pinned)
            .child(vault_el(v, true, false)),
        None => {
            let room = (room(v) - HANDLE - pinned_h).max(0.0);
            let least = shelf_h(shelf::first_row_h(v));
            let auto_fit = shelf_h(shelf::fit_capped(v, MAX_AUTO_TABS));
            let h = split(s.persist.sidebar.shelf_h, room, auto_fit, least, vault_min());
            let (lo, hi) = (least, (room - vault_min()).max(least));
            out.child(shelf_el(v, n, Some(h), true, pinned_h))
                .child(handle(v, h, lo, hi))
                .children(pinned)
                .child(vault_el(v, true, false))
        }
    }
}

/// Floating Open tabs card revealed on left-edge hover in Zen mode: reuses the exact elevated
/// Open tabs widget without the full sidebar, vault tree, search bar, or footer, capped at
/// `max_h` (up to one-third of the window height) with smooth scrolling for additional tabs.
pub(super) fn zen_shelf_card(v: V, max_h: f32) -> El {
    let p = v.p;
    let n = shelf::count(v);
    let head = card_header(v, n, None);
    let rows_h = shelf::fit_capped(v, n.max(1));
    let natural_h = shelf_h(rows_h);
    let h = natural_h.min(max_h).max(shelf_h(shelf::first_row_h(v)).min(max_h));
    let body = col()
        .grow(1.0)
        .child(head)
        .child(panel_scroll("zen-shelf-scroll", shelf::rows(v, false)).grow(1.0));
    panel_card(p, "zen-tabs-card", Elevation::Popup, body)
        .w(super::W - 2.0 * space::PX_8)
        .h(h)
        .on_background_press_tx(|s: &mut App, tx| s.zen_panel_focus(crate::app::ZenEdge::Left, tx))
}

/// The elevated Open card: shares the flat sidebar background (`p.side`), inset `8 pt` on each
/// side with a `12 pt` radius, `1 pt` rim border, and `Elevation::Card` shadow.
fn shelf_el(v: V, n: usize, h: Option<f32>, folds: bool, pinned_h: f32) -> El {
    let p = v.p;
    let folded = folds && v.s.side_folded() == Some(Section::Shelf);
    let head = card_header(v, n, folds.then_some(folded));
    if folded {
        let avail = (room(v) - pinned_h).max(0.0);
        let cap_h = (avail * 0.5).min(avail - vault_min());
        let max_rows = (cap_h - CARD_HEAD_H - 2.0 * CARD_BORDER - space::PX_8)
            .max(shelf::first_row_h(v));
        let folded_rows = panel_scroll("shelf-scroll", shelf::rows(v, true))
            .max_h(max_rows);
        let body = col().child(head).child(folded_rows);
        return panel_card(p, "shelf", Elevation::Card, body)
            .mx(space::PX_8)
            .mt(CARD_MT);
    }
    let body = col()
        .grow(1.0)
        .child(head)
        .child(panel_scroll("shelf-scroll", shelf::rows(v, false)).grow(1.0));
    let out = panel_card(p, "shelf", Elevation::Card, body)
        .mx(space::PX_8)
        .mt(CARD_MT);
    match h {
        Some(h) => out.h(h),
        None => out,
    }
}

/// The card's internal header: sentence-case "Open" + inline quiet count ("4 open" / "4 tabs")
/// on the left, spring-rotated fold chevron on the right, separated by a 1 pt internal hairline.
fn card_header(v: V, n: usize, folded: Option<bool>) -> El {
    let p = v.p;
    let c = Roles::panel(p);
    let count_text = match folded {
        Some(true) => format!("{n} {}", if n == 1 { "tab" } else { "tabs" }),
        _ => format!("{n} open"),
    };
    let mut head = row()
        .key("label-shelf")
        .w_full()
        .h(CARD_HEAD_H)
        .pl(CARD_PX)
        .pr(END_TEXT - CARD_BORDER)
        .gap(6.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], c.hairline)
        .border_layout()
        .child(text("Open").font(medium(ROW_TEXT)).color(c.text))
        .child(text(count_text).font(nav(COUNT_TEXT, false).features(INTER_FEATURES_COUNT)).color(c.faint))
        .child(el().grow(1.0));
    let Some(folded) = folded else {
        return head;
    };
    let turn = if folded { -std::f32::consts::FRAC_PI_2 } else { 0.0 };
    let chevron = icon(&CHEVRON_DOWN, 10.0)
        .color(c.faint)
        .rotate(turn)
        .rotate_motion(rune::Spring::new(0.12, 0.0));
    head = head.child(chevron);
    let mut hdr = super::super::components::Highlight::chrome(p, super::super::tokens::Zone::Panel)
        .key("label-shelf")
        .apply(
            super::super::focus::stop(head)
                .role("button")
                .expanded(!folded)
                .label("Open".to_string())
                .keeps_text_selection()
                .control(|s: &mut App, _| {
                    s.persist.sidebar.toggle(Section::Shelf);
                    s.persist_later();
                }),
        );
    if !folded {
        hdr = hdr.tab_index(-1);
    }
    hdr
}

/// Compact right-aligned sort trigger (`A–Z`, `Modified`, `Created`) on the vault caption row
/// (`P-SIDE-03`). Uses canonical `Button::ghost` and opens `MenuOf::NoteSort` anchored below it.
fn sort_button(v: V) -> El {
    let p = v.p;
    let c = Roles::panel(p);
    let sort = v.s.note_sort;
    let menu_open = v.s.menu().is_some_and(|m| matches!(m.of, crate::layer::MenuOf::NoteSort));
    let sort_rect = Live::new([0.0; 4]);
    let anchor = sort_rect.clone();
    Button::ghost(p, "notes-sort", sort.label())
        .sm()
        .zone(Zone::Panel)
        .leading(icon(&SORT, 11.0).color(c.faint))
        .expanded(menu_open)
        .aria_label(format!("Sort notes: {}", sort.label()))
        .help(format!("Sort notes: {} (click to change)", sort.label()))
        .focus_stop()
        .keeps_text_selection()
        .on_press(move |s: &mut App, tx| {
            let r = anchor.get();
            let pos = if r[2] > 0.0 && r[3] > 0.0 {
                (r[0], r[1] + r[3] + space::PX_4)
            } else {
                (INSET, 140.0)
            };
            s.toggle_note_sort_menu(pos, tx);
        })
        .px(END_TEXT)
        .gap(space::GAP_TIGHT)
        .radius(RADIUS)
        .tab_index(-1)
        .drawn_rect_into(&sort_rect)
}

/// The vault: its caption row (label + right-aligned sort control), then its tree, or the label
/// alone on one row above the footer when it is folded (SB-42).
fn vault_el(v: V, folds: bool, folded: bool) -> El {
    let s = v.s;
    // The header's switcher names the folder, so the label names what the tree lists (SB-48).
    let count = s.files().len().to_string();
    // A right-click, the Menu key or Shift+F10 on the label opens the vault's menu (SB-110).
    let mut head = vault_label(v, count, folds.then_some(folded)).on_secondary_press(|s: &mut App, at, tx| s.open_menu(crate::layer::MenuOf::Folder, (at.x, at.y), tx));
    // A note dragged onto the label, or the tree's empty space, goes to the root, which the
    // label stands for: it wears the drop target's mark, as a folder's row does (SB-116).
    if s.dragging.as_ref().is_some_and(|d| d.active && d.target.as_deref() == Some("")) {
        head = head.fill(v.p.soft).border(1.0, v.p.acc.alpha(0.45));
    }
    let sort_btn = (!folded).then(|| sort_button(v));
    let head_row = row()
        .key("vault-head")
        .w_full()
        .px(INSET)
        .gap(space::GAP_TIGHT)
        .center_y()
        .child(head.grow(1.0).shrink().min_w(0.0))
        .children(sort_btn);
    let out = col().key("vault").w_full().pt(VAULT_TOP).child(head_row);
    if folded {
        return out.pb(VAULT_TOP).border_sides([1.0, 0.0, 0.0, 0.0], Roles::panel(v.p).hairline).border_layout();
    }
    out.grow(1.0).min_h(0.0).child(super::scroll("side-scroll", tree::tree(v)))
}

/// The vault section's label: a chevron, "Notes" in small capitals and a count (SB-05). `folded`
/// is None when the label does not fold: no chevron and no Tab stop.
fn vault_label(v: V, count: String, folded: Option<bool>) -> El {
    let p = v.p;
    let c = Roles::panel(p);
    let key = "label-vault";
    let Some(folded) = folded else {
        return label_row(p, key, None, "Notes", count, false);
    };
    let turn = if folded { -std::f32::consts::FRAC_PI_2 } else { 0.0 };
    let chevron = icon(&CHEVRON_DOWN, 10.0).color(c.faint).rotate(turn).rotate_motion(rune::Spring::new(0.12, 0.0));
    let mut hdr = super::super::components::Highlight::chrome(p, super::super::tokens::Zone::Panel)
        .key(key)
        .apply(
            super::super::focus::stop(label_row(p, key, Some(chevron), "Notes", count, false))
                .role("button")
                .expanded(!folded)
                .label("Notes")
                .keeps_text_selection()
                .control(|s: &mut App, _| {
                    s.persist.sidebar.toggle(Section::Vault);
                    s.persist_later();
                }),
        );
    if !folded {
        hdr = hdr.tab_index(-1);
    }
    hdr
}

/// Quiet resize lip directly under the elevated Open card: invisible at rest so the card floats
/// cleanly over the flat sidebar, revealing a subtle 22×2 grip pill and row-resize cursor on
/// hover so power users can still adjust the split height (SB-33, SB-34, SB-36).
fn handle(v: V, h: f32, lo: f32, hi: f32) -> El {
    let c = Roles::panel(v.p);
    el().key("handle")
        .w_full()
        .h(HANDLE)
        .center()
        .hover_group()
        .cursor(rune::Cursor::ResizeRow)
        .on_drag(move |s: &mut App, d: &mut rune::Drag, _| {
            if d.cancelled() {
                if let Some(was) = s.handle.take() {
                    s.persist.sidebar.shelf_h = was;
                }
                return;
            }
            match d.phase {
                Phase::Down => {
                    d.data = h;
                    s.handle = Some(s.persist.sidebar.shelf_h);
                }
                Phase::Move => s.persist.sidebar.shelf_h = Some((d.data + d.dy).clamp(lo, hi)),
                Phase::Up => {
                    s.handle = None;
                    s.persist_later();
                }
            }
        })
        .child(el().key("grip").size(22.0, 2.0).radius(1.0).fill(c.faint).group_opacity(0.0, 1.0))
}
