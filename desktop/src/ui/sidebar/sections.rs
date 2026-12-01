//! The two lists: the elevated inset Open tabs card over the vault, each under its label, with
//! a quiet hover-revealed resize lip between them (SB-14, SB-33 to SB-48). The card shares the
//! sidebar's flat background and lifts via border + elevation shadow, auto-capping at 4 tabs
//! with smooth scrolling for additional tabs.

use rune::{El, Phase, ScrollSpec, col, el, icon, row, text};

use super::super::V;
use super::super::panel;
use super::super::styles::{INTER_FEATURES_COUNT, medium, nav};
use super::super::tokens::{Elevation, radius, space};
use super::super::icons::CHEVRON_DOWN;
use super::super::components::Control;
use super::parts::{COUNT_TEXT, GAP, LABEL_H, ROW_H, ROW_TEXT, label_row};
use super::{BAR_PAD, BUTTON, shelf, tree};
use crate::app::App;
use crate::roles::Roles;
use crate::sidebar::{Section, split};

/// Outer top margin above the elevated Open card directly beneath the 40 pt header.
const CARD_MT: f32 = 4.0;
/// Outer border thickness of the elevated Open card (top + bottom = 2 pt).
const CARD_BORDER: f32 = 1.0;
/// Header height inside the elevated Open card ("Open  4 open" + fold chevron).
const CARD_HEAD_H: f32 = 34.0;
/// Maximum tabs shown before the elevated Open card scrolls automatically.
pub(super) const MAX_AUTO_TABS: usize = 4;
/// The room above the vault's label under the resize lip.
const VAULT_TOP: f32 = 2.0;
/// Quiet hover-revealed resize lip under the elevated Open card (SB-33).
const HANDLE: f32 = 10.0;

/// The height the shelf card and the vault share: the window less its header, the bottom search
/// bar and the footer.
fn room(v: V) -> f32 {
    let search_bar = 4.0 + BUTTON + BAR_PAD;
    let foot_bar = BUTTON + 12.0 + 1.0;
    (v.vh - super::super::titlebar::BAR_H - search_bar - foot_bar - CARD_MT).max(0.0)
}

/// The elevated card's outer height for inner list content `rows` tall.
fn shelf_h(rows: f32) -> f32 {
    2.0 * CARD_BORDER + CARD_HEAD_H + rows
}

/// The vault's least height: its label and two rows (SB-36).
fn vault_min() -> f32 {
    VAULT_TOP + LABEL_H + panel::RING_ROOM + 2.0 * ROW_H + GAP
}

/// The elevated Open card over the vault. With no note open the vault takes the whole room and
/// its label does not fold (SB-125). In Note mode the card takes the room alone (SB-119).
pub(super) fn lists(v: V) -> El {
    let s = v.s;
    let n = shelf::count(v);
    let out = col().key("lists").w_full().grow(1.0).min_h(0.0);
    if s.note_mode() {
        return out.child(shelf_el(v, n, None, false).grow(1.0).mb(space::PX_8));
    }
    if n == 0 {
        return out.child(vault_el(v, false, false));
    }
    match s.persist.sidebar.folded {
        Some(Section::Vault) => out.child(shelf_el(v, n, None, true).grow(1.0).mb(space::PX_8)).child(vault_el(v, true, true)),
        Some(Section::Shelf) => out.child(shelf_el(v, n, None, true).mb(space::PX_8)).child(vault_el(v, true, false)),
        None => {
            let room = room(v) - HANDLE;
            let least = shelf_h(shelf::first_row_h(v));
            let auto_fit = shelf_h(shelf::fit_capped(v, MAX_AUTO_TABS));
            let h = split(s.persist.sidebar.shelf_h, room, auto_fit, least, vault_min());
            let (lo, hi) = (least, (room - vault_min()).max(least));
            out.child(shelf_el(v, n, Some(h), true)).child(handle(v, h, lo, hi)).child(vault_el(v, true, false))
        }
    }
}

/// Floating Open tabs card revealed on left-edge hover in Zen mode: reuses the exact elevated
/// Open tabs widget without the full sidebar, vault tree, search bar, or footer, capped at
/// `max_h` (up to one-third of the window height) with smooth scrolling for additional tabs.
pub(super) fn zen_shelf_card(v: V, max_h: f32) -> El {
    let p = v.p;
    let c = Roles::panel(p);
    let n = shelf::count(v);
    let head = card_header(v, n, None);
    let inner_r = (radius::DIALOG - CARD_BORDER).max(0.0);
    let rows_h = shelf::fit_capped(v, n.max(1));
    let natural_h = shelf_h(rows_h);
    let h = natural_h.min(max_h).max(shelf_h(shelf::first_row_h(v)).min(max_h));
    let rows = col()
        .key("zen-shelf-scroll")
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .scroll(ScrollSpec { stick_bottom: false })
        .scroll_fade(super::scroll_fade())
        .scroll_margin(panel::RING_ROOM)
        .child(shelf::rows(v, false));
    let body = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .clip_rounded(inner_r)
        .child(head)
        .child(rows);
    Elevation::Popup.apply(
        col()
            .key("zen-tabs-card")
            .w(super::W - 2.0 * space::PX_8)
            .h(h)
            .min_h(0.0)
            .fill(p.side)
            .radius(radius::DIALOG)
            .border(CARD_BORDER, c.hairline)
            .border_layout()
            .child(body),
        p,
        1.0,
    )
}

/// The elevated Open card: shares the flat sidebar background (`p.side`), inset `8 pt` on each
/// side with a `12 pt` radius, `1 pt` rim border, and `Elevation::Card` shadow.
fn shelf_el(v: V, n: usize, h: Option<f32>, folds: bool) -> El {
    let p = v.p;
    let c = Roles::panel(p);
    let folded = folds && v.s.persist.sidebar.folded == Some(Section::Shelf);
    let head = card_header(v, n, folds.then_some(folded));
    let out = Elevation::Card.apply(
        col()
            .key("shelf")
            .mx(space::PX_8)
            .mt(CARD_MT)
            .min_h(0.0)
            .fill(p.side)
            .radius(radius::DIALOG)
            .border(CARD_BORDER, c.hairline)
            .border_layout(),
        p,
        1.0,
    );
    let inner_r = (radius::DIALOG - CARD_BORDER).max(0.0);
    if folded {
        let cap_h = (room(v) * 0.5).min(room(v) - vault_min());
        let max_rows = (cap_h - CARD_HEAD_H - 2.0 * CARD_BORDER - space::PX_8)
            .max(shelf::first_row_h(v));
        let folded_rows = col()
            .key("shelf-scroll")
            .w_full()
            .max_h(max_rows)
            .min_h(0.0)
            .scroll(ScrollSpec { stick_bottom: false })
            .scroll_fade(super::scroll_fade())
            .scroll_margin(panel::RING_ROOM)
            .child(shelf::rows(v, true));
        let body = col()
            .w_full()
            .min_h(0.0)
            .clip_rounded(inner_r)
            .child(head)
            .child(folded_rows);
        return out.child(body);
    }
    let rows = col()
        .key("shelf-scroll")
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .scroll(ScrollSpec { stick_bottom: false })
        .scroll_fade(super::scroll_fade())
        .scroll_margin(panel::RING_ROOM)
        .child(shelf::rows(v, false));
    let body = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .clip_rounded(inner_r)
        .child(head)
        .child(rows);
    match h {
        Some(h) => out.h(h).child(body),
        None => out.child(body),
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
        .px(12.0)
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

/// The vault: its label, then its tree, or the label alone on one row above the footer when it
/// is folded (SB-42).
fn vault_el(v: V, folds: bool, folded: bool) -> El {
    let s = v.s;
    let name = s.vault.as_ref().map_or(String::new(), |v| v.name.clone());
    let n = s.files().len();
    let count = if folded { format!("{n} {}", if n == 1 { "note" } else { "notes" }) } else { n.to_string() };
    // A right-click, the Menu key or Shift+F10 on the label opens the vault's menu (SB-110).
    let mut head = label(v, Section::Vault, &name, count, folds.then_some(folded)).on_secondary_press(|s: &mut App, at, tx| s.open_menu(crate::layer::MenuOf::Folder, (at.x, at.y), tx));
    // A note dragged onto the label, or the tree's empty space, goes to the root, which the
    // label stands for: it wears the drop target's mark, as a folder's row does (SB-116).
    if s.dragging.as_ref().is_some_and(|d| d.active && d.target.as_deref() == Some("")) {
        head = head.fill(v.p.soft).border(1.0, v.p.acc.alpha(0.45));
    }
    let out = col().key("vault").w_full().pt(VAULT_TOP).child(head);
    if folded {
        return out.pb(VAULT_TOP).border_sides([1.0, 0.0, 0.0, 0.0], Roles::panel(v.p).hairline).border_layout();
    }
    out.grow(1.0).min_h(0.0).child(super::scroll("side-scroll", tree::tree(v)))
}

/// A section's label: a chevron, the name in small capitals and a count (SB-05). `folded` is
/// None for a label that does not fold: no chevron and no Tab stop.
fn label(v: V, of: Section, name: &str, count: String, folded: Option<bool>) -> El {
    let p = v.p;
    let c = Roles::panel(p);
    let key = match of {
        Section::Shelf => "label-shelf",
        Section::Vault => "label-vault",
    };
    let Some(folded) = folded else {
        return label_row(p, key, None, name, count);
    };
    let turn = if folded { -std::f32::consts::FRAC_PI_2 } else { 0.0 };
    let chevron = icon(&CHEVRON_DOWN, 10.0).color(c.faint).rotate(turn).rotate_motion(rune::Spring::new(0.12, 0.0));
    let mut hdr = super::super::components::Highlight::chrome(p, super::super::tokens::Zone::Panel)
        .key(key)
        .apply(
            super::super::focus::stop(label_row(p, key, Some(chevron), name, count))
                .role("button")
                .expanded(!folded)
                .label(name.to_string())
                .keeps_text_selection()
                .control(move |s: &mut App, _| {
                    s.persist.sidebar.toggle(of);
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
