//! Board mode view (`docs/reader-writer/behavior/board.md`, decision 0015):
//! heading columns of task cards with recursive subtask folding, colored subtask progress dots,
//! tilted drag/settle overlays, and Map-grade polish and animations, composed strictly from
//! `ui/tokens.rs`, `ui/styles.rs`, `ui/components/`, and the reader's inline runs.

use std::collections::HashSet;

use rune::{Anim, Drag, El, ScrollSpec, Spring, SpringPair, TextHighlight, Transition, Tx, col, el, icon, row, text};

use super::components::{
    Control, MINI_DISABLED_ALPHA, SelectionGlass, checkbox_box, faded_h, mini_bar, mini_button, padded, popup_frame,
    subtask_progress, tag_badge,
};
use super::icons;
use super::map as ui_map;
use super::preview::{Cx, Look, look_at, tag_chip};
use super::tokens::{Elevation, FocusRing, motion, radius, size, space};
use super::{V, styles};
use crate::app::App;
use crate::blocks::Task;
use crate::board::{self, Card, Column, Slot, SlotParent, Swimlane};
use crate::board_app::{LANES_SCROLL_ID, card_key, col_key, head_key};
use crate::board_drag::{Held, Hold, SETTLE_SECS, ease_out};
use crate::map::{NodeId, Tree};
use crate::map_app::{self, Tier};
use crate::page;
use crate::roles::Roles;

/// Column inner padding (BRD-008).
const COL_PAD: f32 = space::PX_8;
/// Gap between cards inside a column (BRD-010).
const CARD_GAP: f32 = space::GAP_CONTROL;
/// Card padding: 10 px top/bottom, 12 px left/right (BRD-010).
const CARD_PY: f32 = space::PX_10;
const CARD_PX: f32 = space::PX_12;
/// Maximum visible lines on a board card before soft bottom fade (with temporary scroll on Find).
const CARD_MAX_LINES: f32 = 3.0;
/// Branch bar in column header: 3 × 14 px (BRD-009).
const BAR_W: f32 = 3.0;
const BAR_H: f32 = 14.0;
/// Scroll-edge fade height inside columns (matching Edit Sheet / panels).
const COL_FADE: f32 = space::SCROLL_FADE_PANEL;
/// Subtle scale boost on a lifted card, matching Map mode's glass lift.
const LIFT_SCALE: f32 = 1.02;

/// Card label style: user's chosen note font scaled with `B` at `round(B × 0.94)` with tight
/// `1.35` leading so cards scan cleanly while staying true to the note's typography.
fn card_text_style(b: f32, prose: rune::Family) -> rune::TextStyle {
    let sz = page::r(b * 0.94);
    styles::note(prose, sz, page::line(sz, 1.35))
}

/// Board's page look at `width`, with `dim` and `faint` lifted to readable contrast as Map does.
fn board_look(v: V, width: f32) -> Look {
    let mut look = look_at(v, width);
    look.c.dim = look.c.readable_dim();
    let bg_card = look.c.on_page(look.c.card);
    let panel = look.c.on_page(look.c.panel);
    let mut faint = look.c.faint;
    for surf in [look.c.bg, bg_card, panel] {
        faint = Roles::readable_on(faint, surf, 4.8);
    }
    look.c.faint = faint;
    look
}

/// Active Board Find query and current match, for painting match highlights (BRD-030).
#[derive(Clone, Copy)]
struct BoardFind<'a> {
    q: &'a str,
    cur: Option<crate::map_find::Hit>,
}

fn find_marks(c: &Roles, text: &str, f: BoardFind, node: usize) -> Vec<TextHighlight> {
    let cur_k = f.cur.filter(|h| h.node == node && h.pid.is_none()).map(|h| h.k);
    crate::writer_app::find_in(text, f.q)
        .into_iter()
        .enumerate()
        .map(|(k, r)| {
            if Some(k) == cur_k {
                TextHighlight::new(r, c.find_current).color(c.find_current_text).key(crate::reader::FIND_CUR)
            } else {
                TextHighlight::new(r, c.find)
            }
        })
        .collect()
}

/// Shared rendering parameters threaded down column and recursive card builders.
struct RenderCtx<'a> {
    v: V<'a>,
    cx: &'a Cx<'a>,
    t: &'a Tree,
    expanded: &'a HashSet<NodeId>,
    sel: Option<NodeId>,
    holding: bool,
    held_card: Option<NodeId>,
    settling_card: Option<NodeId>,
    slot: Option<Slot>,
    slot_h: f32,
    find: Option<BoardFind<'a>>,
    reduced: bool,
    card_inner_w: f32,
    filters: board::BoardFilters<'a>,
    target_lane: Option<Option<String>>,
}

impl RenderCtx<'_> {
    fn hover_anim(&self) -> Anim {
        if self.reduced { Anim::INSTANT } else { motion::hover_fade() }
    }

    fn glide_spring(&self) -> Spring {
        if self.reduced { Spring::NONE } else { motion::layout_glide_spring() }
    }

    fn slot_transition(&self) -> Transition {
        if self.reduced {
            Transition::none()
        } else {
            let s = motion::modal_spring();
            Transition::opacity().springs(SpringPair::new(s, s))
        }
    }

    fn sub_transition(&self) -> Transition {
        if self.reduced {
            Transition::none()
        } else {
            let s = motion::layout_glide_spring();
            let mut t = Transition::move_edge(rune::Edge::Top).springs(SpringPair::new(s, s));
            t.insertion.opacity = 0.0;
            t.removal.opacity = 0.0;
            t
        }
    }
}

/// Builds the full Board viewport filling the note area (BRD-007 to BRD-023).
pub(super) fn board(v: V) -> El {
    let s = v.s;
    let b = s.settings().size as f32;
    let col_w = page::r(b * 20.0);
    let col_gap = page::r(b * 12.0 / 14.0);
    let outer_pad = page::r(b * 16.0 / 14.0);
    let card_inner_w = (col_w - 2.0 * COL_PAD - 2.0 * CARD_PX - 2.0).max(60.0);
    let look = board_look(v, card_inner_w);
    let cx = Cx::map(v, &look, None);
    let c = &look.c;
    let doc = s.doc();
    let (t, model) = s.board_model();
    let expanded = s.board_expanded_ref();
    let folded_cols = s.board_folded_cols_ref();
    let sel = s.board_selected();
    let filters = s.board_filters();
    let ordered_tags = s.board_ordered_tags(&t, &model);
    let swimlanes_on = s.board_swimlanes();
    let find = s.find_query().map(|q| BoardFind { q, cur: s.board_hits().get(s.reader.find.cur).copied() });
    let hold = &s.board.hold;
    let holding = hold.active();
    let held_card = hold.held_card();
    let settling_card = hold.settling_card();
    let held_col = hold.held_column();
    let settling_col = hold.settling_column();
    let slot = hold.slot();
    let target_lane = hold.target_lane().cloned();
    let col_drag_slot = hold.col_slot();
    let slot_h = match hold {
        Hold::Held { size, .. } => size[1],
        _ => 40.0,
    };
    let reduced = crate::motion::reduced();
    let rc = RenderCtx {
        v,
        cx: &cx,
        t: &t,
        expanded: &expanded,
        sel,
        holding,
        held_card,
        settling_card,
        slot,
        slot_h,
        find,
        reduced,
        card_inner_w,
        filters,
        target_lane,
    };

    let header_el = board_header_el(&rc, &doc, &model, col_w, col_gap, outer_pad);
    let top_pad = if header_el.is_some() { space::PX_8 } else { outer_pad };
    let lanes = swimlanes_on
        .then(|| model.swimlanes(&t, filters, &ordered_tags))
        .filter(|l| !l.is_empty());

    let mut folded_els: Vec<El> = Vec::new();
    for (ci, col_data) in model.columns.iter().enumerate() {
        let hid = col_data.key_id(&t);
        if folded_cols.contains(&hid) {
            folded_els.push(folded_column_el(&rc, ci, col_data, col_w));
        }
    }

    let cols_row = if let Some(ref lanes) = lanes {
        swimlanes_board_row(
            &rc,
            &model,
            lanes,
            &folded_cols,
            held_col,
            settling_col,
            col_drag_slot,
            col_w,
            col_gap,
            outer_pad,
            top_pad,
        )
    } else {
        let mut cols_row = row()
            .key("board-row")
            .items_start()
            .gap(col_gap)
            .pt(top_pad)
            .pb(outer_pad)
            .px(outer_pad)
            .h_full()
            .motion(rc.glide_spring())
            .child_exit(Transition::none())
            .on_layout_tx(|s: &mut App, r, tx| s.board_row_laid_out(r, tx));

        let mut col_slot_placed = false;
        let mut heading_k = 0usize;
        for (ci, col_data) in model.columns.iter().enumerate() {
            let hid = col_data.key_id(&t);
            if folded_cols.contains(&hid) {
                heading_k += 1;
                continue;
            }
            if held_col == Some(hid) {
                // Keep the column header's drag host alive at the exact same tree path while pinned
                // out of flow so Rune keeps the drag capture and the column's old place closes.
                cols_row = cols_row.child(
                    el().key(format!("board-col-host:{hid}"))
                        .pin(Some(0.0), Some(0.0), None, None)
                        .size(0.0, 0.0)
                        .child(
                            el().key(format!("board-head-host:{hid}"))
                                .size(0.0, 0.0)
                                .on_drag(move |s: &mut App, d: &mut Drag, tx: &mut Tx| s.board_col_drag(hid, d, tx)),
                        ),
                );
                continue;
            }
            if col_drag_slot == Some(heading_k) {
                cols_row = cols_row.child(col_slot_space_el(col_w, slot_h));
                col_slot_placed = true;
            }
            heading_k += 1;
            let col_settling = settling_col == Some(hid);
            cols_row = cols_row.child(column_el(&rc, ci, col_data, col_w, top_pad, col_settling));
        }
        if col_drag_slot.is_some() && !col_slot_placed {
            cols_row = cols_row.child(col_slot_space_el(col_w, slot_h));
        }

        if !model.has_headings() {
            cols_row = cols_row.child(empty_hint(v, outer_pad));
        }

        // Single persistent dashed dropzone overlays pinned inside `board-row` (which has
        // `.motion(rc.glide_spring())`), so both card dropzones (within and across columns) and
        // column dropzones slide smoothly on the exact same spring as cards.
        let slot_in_folded = slot.is_some_and(|sl| match sl.parent {
            SlotParent::Column(ci) => model.columns.get(ci).is_some_and(|col| folded_cols.contains(&col.key_id(&t))),
            SlotParent::Card(_) => false,
        });
        if slot.is_some()
            && !slot_in_folded
            && let Some(sr) = s.board.layout.borrow().card_slot_rel
        {
            cols_row = cols_row.child(slot_el(&rc, sr));
        }
        if col_drag_slot.is_some()
            && let Some(sr) = s.board.layout.borrow().col_slot_rel
        {
            cols_row = cols_row.child(col_slot_el(&rc, sr));
        }
        cols_row
    };

    // Single persistent sliding glass selection outline (`components::SelectionGlass`), mounted
    // once on `board-canvas` so it glides smoothly in both directions across open cards, open
    // headers, and bottom-docked folded columns without ever remounting or sliding from origin.
    // Horizontal board/dock scroll and vertical column scroll update `sel_scroll_offset` live on
    // the GPU with zero view commits.
    s.board.sel_scroll_offset.set([0.0, 0.0]);
    let sel_rim = if !holding
        && let Some(sid) = sel
        && settling_card != Some(sid)
        && settling_col != Some(sid)
        && let Some((glass_r, glass_rad, anchor, alpha)) = selection_glass_rect(s, sid, &folded_cols, reduced)
    {
        s.board.sel_col_anchor.set(anchor);
        s.board.sel_scroll_opacity.set(alpha);
        let lit = if s.layer().is_none() { 1.0 } else { 0.6 };
        Some(
            SelectionGlass::spatial("board", v.p, c, glass_r)
                .keys("board-glass", "board-selection")
                .radius(glass_rad)
                .lit(lit)
                .rim_el()
                .live_offset(&s.board.sel_scroll_offset)
                .live_opacity(&s.board.sel_scroll_opacity),
        )
    } else {
        s.board.sel_col_anchor.set(None);
        s.board.sel_scroll_opacity.set(1.0);
        None
    };
    let sel_layer = el()
        .key("board-selection-layer")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .motion(rc.glide_spring())
        .child_exit(Transition::none())
        .paint_order(25)
        .inert()
        .children(sel_rim);

    // Native Rune horizontal scroll viewport: touchpad swipes, inertial throw, fling boost,
    // touchpad hold stop, and Shift+wheel all flow through Rune's single built-in scroll/throw
    // engine — identical to Preview, Source, wide code blocks, and tables (decision 0012).
    let scroll = el()
        .key("board-scroll")
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .min_h(0.0)
        .w_full()
        .scroll_x()
        .scroll_margin(outer_pad + COL_PAD)
        .on_layout_tx(|s: &mut App, r, tx| s.board_scroll_view_laid_out(r, tx))
        .on_scroll_offset({
            let sx = s.board.scroll_x.clone();
            let col_map = s.board.col_scroll.clone();
            let anchor = s.board.sel_col_anchor.clone();
            let sel_off = s.board.sel_scroll_offset.clone();
            move |at| {
                let off_x = at.offset[0];
                sx.set(off_x);
                if let Some(a) = anchor.get()
                    && !a.in_folded_dock
                {
                    let dx = -(off_x - a.base_scroll_x);
                    let dy = a.col_id.map_or(0.0, |cid| {
                        let cur_y = col_map.borrow().get(&cid).copied().unwrap_or(a.base_scroll);
                        -(cur_y - a.base_scroll)
                    });
                    sel_off.set([dx, dy]);
                }
            }
        })
        .child(cols_row);

    let folded_dock = (!folded_els.is_empty()).then(|| {
        let dock_t = if rc.reduced {
            Transition::none()
        } else {
            let s = motion::layout_glide_spring();
            let mut tr = Transition::move_edge(rune::Edge::Bottom).springs(SpringPair::new(s, s));
            tr.insertion.opacity = 0.0;
            tr.removal.opacity = 0.0;
            tr
        };
        let mut dock_row = row()
            .key("board-folded-row")
            .px(outer_pad)
            .pt(space::PX_8)
            .pb(outer_pad)
            .gap(col_gap)
            .items_end()
            .motion(rc.glide_spring())
            .child_exit(dock_t)
            .on_layout_tx(|s: &mut App, r, tx| s.board_folded_row_laid_out(r, tx));
        for f_el in folded_els {
            dock_row = dock_row.child(f_el);
        }
        el().key("board-folded-dock")
            .w_full()
            .scroll_x()
            .scroll_margin(outer_pad)
            .transition(dock_t)
            .on_layout_tx(|s: &mut App, r, tx| s.board_folded_dock_laid_out(r, tx))
            .on_scroll_offset({
                let dsx = s.board.dock_scroll_x.clone();
                let anchor = s.board.sel_col_anchor.clone();
                let sel_off = s.board.sel_scroll_offset.clone();
                move |at| {
                    let off_x = at.offset[0];
                    dsx.set(off_x);
                    if let Some(a) = anchor.get()
                        && a.in_folded_dock
                    {
                        sel_off.set([-(off_x - a.base_scroll_x), 0.0]);
                    }
                }
            })
            .child(dock_row)
    });

    let overlay = hold_overlay(&rc, &model, hold);
    let tags_popup = (s.board.tags_menu_open && !ordered_tags.is_empty())
        .then(|| tags_dropdown_els(&rc, &model, &ordered_tags, outer_pad));

    let mut canvas = col()
        .key("board-canvas")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .w_full()
        .h_full()
        .fill(c.bg)
        .clip_soft(0.0)
        .transition(if s.mode_swapped { super::swap() } else { Transition::none() })
        .child_exit(Transition::none())
        .role("region")
        .label("Board")
        .on_layout_tx(|s: &mut App, r, tx| s.board_view_laid_out(r, tx))
        .on_drag(|s: &mut App, d: &mut Drag, tx: &mut Tx| s.board_pan_drag(d, tx))
        .children(header_el)
        .child(scroll)
        .children(folded_dock)
        .child(sel_layer);
    if let Some((scrim, menu)) = tags_popup {
        canvas = canvas.child(scrim).child(menu);
    }
    canvas.children(overlay)
}

/// Quiet board progress summary (`done/total` + accent progress bar) in the right side of the
/// board header. Board view controls (`Hide done`, `Swimlanes`, `Tags`) live in the top bar's
/// mode-specific section (`ui::titlebar`).
fn board_controls_el(rc: &RenderCtx, model: &board::Board) -> Option<El> {
    let (done, total) = model.stats(rc.t);
    if total == 0 {
        return None;
    }
    let c = &rc.cx.look.c;
    let frac = (done as f32 / total as f32).clamp(0.0, 1.0);
    let track_w: f32 = 48.0;
    Some(
        row()
            .key("board-progress")
            .center_y()
            .gap(space::PX_8)
            .label(format!("{done} of {total} tasks done"))
            .child(text(format!("{done}/{total}")).font(styles::small()).color(c.faint))
            .child(
                el().size(track_w, 3.0)
                    .radius(radius::PILL)
                    .fill(c.hairline)
                    .child(el().size((track_w * frac).round(), 3.0).radius(radius::PILL).fill(c.accent)),
            ),
    )
}

/// 1-column Tags dropdown anchored below the top bar's `board-tags-btn` on `board-canvas`: lets
/// the user toggle tag visibility (controlling displayed cards and swimlanes) and rearrange tags
/// (via drag or up/down buttons) to set swimlane order.
fn tags_dropdown_els(rc: &RenderCtx, model: &board::Board, ordered_tags: &[String], outer_pad: f32) -> (El, El) {
    let p = rc.v.p;
    let c = &rc.cx.look.c;
    let s = rc.v.s;
    let hover_anim = rc.hover_anim();
    let menu_w: f32 = 252.0;

    let (left, top, max_h) = {
        let l = s.board.layout.borrow();
        let view = l.view;
        let vw = if view[2] > 0.0 { view[2] } else { rc.v.vw };
        let vh = if view[3] > 0.0 { view[3] } else { rc.v.vh };
        if l.tags_btn[2] > 0.0 && view[2] > 0.0 {
            let right_x = l.tags_btn[0] + l.tags_btn[2] - view[0];
            let x = (right_x - menu_w).clamp(outer_pad, (vw - menu_w - outer_pad).max(outer_pad));
            let y = ((l.tags_btn[1] + l.tags_btn[3] + space::PX_8) - view[1]).max(space::PX_4);
            (x, y, (vh - y - outer_pad).max(140.0))
        } else {
            let x = (vw - menu_w - outer_pad).max(outer_pad);
            let y = space::PX_4;
            (x, y, (vh - y - outer_pad).max(140.0))
        }
    };

    let scrim = el()
        .key("board-tags-scrim")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .paint_order(28)
        .on_press_tx(|s: &mut App, tx| s.board_close_tags_menu(tx));

    let mut head_row = row()
        .w_full()
        .px(space::PX_8)
        .py(space::PX_4)
        .center_y()
        .child(text("Tags").font(styles::small()).color(c.readable_dim()))
        .child(el().grow(1.0));
    if rc.filters.has_tag_filtering() {
        head_row = head_row.child(
            row()
                .key("board-tags-reset")
                .px(space::PX_6)
                .py(space::PX_2)
                .radius(radius::INNER)
                .hover(p.hover)
                .hover_motion(hover_anim, hover_anim)
                .cursor(rune::Cursor::Pointer)
                .role("button")
                .label("Show all tags")
                .on_press_tx(|s: &mut App, tx| s.board_reset_tag_filters(tx))
                .child(text("Show all").font(styles::small()).color(p.acc)),
        );
    }

    let mut list = col()
        .key("board-tags-list")
        .w_full()
        .gap(space::GAP_MICRO);

    let n_tags = ordered_tags.len();
    for (idx, tag) in ordered_tags.iter().enumerate() {
        let checked = s.board_tag_is_visible(tag);
        let card_n = model.tag_card_count(rc.t, Some(tag), rc.filters.hide_done);
        let dragging = s.board.tag_drag.as_ref().is_some_and(|td| td.moved && td.tag.eq_ignore_ascii_case(tag));
        let tg_toggle = tag.clone();
        let tg_layout = tag.clone();
        let tg_drag = tag.clone();
        let tg_up = tag.clone();
        let tg_dn = tag.clone();

        let toggle_area = row()
            .key(format!("board-tag-toggle:{tag}"))
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .h_full()
            .center_y()
            .gap(space::PX_8)
            .cursor(rune::Cursor::Pointer)
            .role("checkbox")
            .checked(checked)
            .label(format!("Toggle {tag} tag"))
            .on_press_tx(move |s: &mut App, tx| s.board_toggle_tag_visible(&tg_toggle, tx))
            .child(checkbox_box(p, checked))
            .child(tag_badge(p, tag.clone()))
            .child(el().grow(1.0))
            .child(text(card_n.to_string()).font(styles::small()).color(c.faint));

        let mut up_btn = mini_button(p, &format!("board-tag-up:{tag}"), &icons::CHEVRON_UP, "Move tag up", None)
            .disabled(idx == 0)
            .on_press_tx(move |s: &mut App, tx| s.board_move_tag_order(&tg_up, -1, tx));
        if idx == 0 {
            up_btn = up_btn.opacity(MINI_DISABLED_ALPHA);
        }
        let mut dn_btn = mini_button(p, &format!("board-tag-down:{tag}"), &icons::CHEVRON_DOWN, "Move tag down", None)
            .disabled(idx + 1 >= n_tags)
            .on_press_tx(move |s: &mut App, tx| s.board_move_tag_order(&tg_dn, 1, tx));
        if idx + 1 >= n_tags {
            dn_btn = dn_btn.opacity(MINI_DISABLED_ALPHA);
        }

        let drag_area = row()
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .h_full()
            .center_y()
            .gap(space::PX_6)
            .on_drag(move |s: &mut App, d: &mut Drag, tx: &mut Tx| s.board_tag_row_drag(&tg_drag, d, tx))
            .child(
                el().key(format!("board-tag-grip:{tag}"))
                    .cursor(rune::Cursor::Grab)
                    .child(icon(&icons::GRIP, 12.0).color(c.faint)),
            )
            .child(toggle_area);

        let mut row_el = row()
            .key(format!("board-tag-row:{tag}"))
            .w_full()
            .h(size::MENU_ROW)
            .px(space::PX_6)
            .gap(space::PX_6)
            .center_y()
            .radius(radius::CONTROL)
            .hover(p.hover)
            .hover_motion(hover_anim, hover_anim)
            .on_layout_tx(move |s: &mut App, r, tx| s.board_tag_row_laid_out(&tg_layout, r, tx))
            .child(drag_area)
            .child(row().center_y().gap(space::GAP_MICRO).child(up_btn).child(dn_btn));

        if dragging {
            row_el = row_el.fill(p.soft);
        }
        list = list.child(row_el);
    }

    if model.has_untagged(rc.t) {
        let untagged_checked = s.board_untagged_is_visible();
        let untagged_n = model.tag_card_count(rc.t, None, rc.filters.hide_done);
        let lane_font = styles::sans(styles::scale::SMALL, 500.0);
        let untagged_badge = padded("Untagged", lane_font, c.readable_dim(), space::PX_6, space::PX_2, 0.0)
            .radius(radius::INNER)
            .fill(c.hover);
        list = list
            .child(el().w_full().h(1.0).my(space::PX_4).fill(c.hairline))
            .child(
                row()
                    .key("board-tag-toggle:untagged")
                    .w_full()
                    .h(size::MENU_ROW)
                    .px(space::PX_6)
                    .gap(space::PX_6)
                    .center_y()
                    .radius(radius::CONTROL)
                    .hover(p.hover)
                    .hover_motion(hover_anim, hover_anim)
                    .cursor(rune::Cursor::Pointer)
                    .role("checkbox")
                    .checked(untagged_checked)
                    .label("Toggle untagged cards")
                    .on_press_tx(|s: &mut App, tx| s.board_toggle_untagged_visible(tx))
                    .child(el().w(12.0))
                    .child(
                        row()
                            .grow(1.0)
                            .min_w(0.0)
                            .center_y()
                            .gap(space::PX_8)
                            .child(checkbox_box(p, untagged_checked))
                            .child(untagged_badge)
                            .child(el().grow(1.0))
                            .child(text(untagged_n.to_string()).font(styles::small()).color(c.faint)),
                    ),
            );
    }

    let list_scroll = col()
        .w_full()
        .max_h((max_h - 40.0).max(80.0))
        .scroll(ScrollSpec { stick_bottom: false })
        .child(list);

    let card = popup_frame(
        col()
            .key("board-tags-menu")
            .w(menu_w)
            .padding(space::PX_4)
            .radius(radius::FIELD)
            .role("menu")
            .label("Board tags")
            .child(head_row)
            .child(el().w_full().h(1.0).mb(space::PX_4).fill(c.hairline))
            .child(list_scroll),
        p,
    )
    .pin(Some(left), Some(top), None, None)
    .paint_order(30);

    (scrim, card)
}

/// Collapsible H1 board title displayed at the top of the Kanban canvas, paired with the quiet
/// progress summary on the right. For boards without an H1 heading, displays the quiet summary
/// alone when the board has tasks.
fn board_header_el(
    rc: &RenderCtx,
    doc: &crate::blocks::Doc,
    model: &board::Board,
    col_w: f32,
    col_gap: f32,
    outer_pad: f32,
) -> Option<El> {
    let controls = board_controls_el(rc, model);
    let Some(h_node) = model.header else {
        return controls.map(|ctrl| {
            row()
                .key("board-header")
                .w_full()
                .pt(outer_pad)
                .px(outer_pad)
                .pb(space::PX_4)
                .center_y()
                .child(el().grow(1.0))
                .child(ctrl)
        });
    };
    let (_, preamble) = board::header_preamble(doc, rc.t, model)?;
    let c = &rc.cx.look.c;
    let b = rc.cx.look.b;
    let n = &rc.t.nodes[h_node];
    let has_preamble = !preamble.is_empty();
    let is_expanded = has_preamble && rc.v.s.board_header_expanded();
    let max_body_w = 3.0 * col_w + 2.0 * col_gap;
    let view = rc.v.s.board.layout.borrow().view;
    let avail_w = if view[2] > 0.0 {
        (view[2] - 2.0 * outer_pad).max(160.0)
    } else {
        (rc.v.vw - 2.0 * outer_pad).max(160.0)
    };
    let body_w = avail_w.min(max_body_w);
    let hover_anim = rc.hover_anim();

    let title_st = map_app::style(Tier::Root, b, rc.cx.look.family, rc.cx.look.mono);
    let mut rich = ui_map::label(rc.cx, n, title_st, c.strong);
    if let Some(f) = rc.find {
        rich.marks = find_marks(c, &rich.text, f, h_node);
    }
    let title_el = rich
        .el(title_st, c.strong, None)
        .key("board-title")
        .focusable(false)
        .wrap_anywhere()
        .shrink()
        .min_w(0.0);

    let mut title_row = row()
        .key("board-title-row")
        .self_start()
        .max_w(max_body_w)
        .gap(space::PX_6)
        .center_y()
        .radius(radius::CONTROL);

    if has_preamble {
        let chev = icon(&icons::CHEVRON_RIGHT, 12.0)
            .color(c.readable_dim())
            .rotate(if is_expanded { std::f32::consts::FRAC_PI_2 } else { 0.0 })
            .rotate_motion(rc.glide_spring());
        let fold_btn = FocusRing::Tight.apply(
            super::focus::stop(row())
                .key("board-title-fold")
                .size(size::CONTROL_BAR, size::CONTROL_BAR)
                .radius(radius::INNER)
                .center()
                .cursor(rune::Cursor::Pointer)
                .hover(c.hover)
                .hover_motion(hover_anim, hover_anim)
                .role("button")
                .expanded(is_expanded)
                .label(if is_expanded { "Fold board notes" } else { "Unfold board notes" })
                .help(if is_expanded { "Fold board notes" } else { "Unfold board notes" })
                .control(|s: &mut App, tx| s.board_toggle_header_fold(tx))
                .child(chev),
            rc.v.p,
        );
        title_row = title_row
            .pr(space::PX_8)
            .cursor(rune::Cursor::Pointer)
            .hover(c.hover)
            .hover_motion(hover_anim, hover_anim)
            .on_press_tx(|s: &mut App, tx| s.board_toggle_header_fold(tx))
            .child(fold_btn)
            .child(title_el);
    } else {
        title_row = title_row.child(title_el);
    }

    let mut head_line = row()
        .w_full()
        .center_y()
        .flex_wrap()
        .gap(space::PX_12)
        .child(title_row);
    if let Some(ctrl) = controls {
        head_line = head_line.child(el().grow(1.0)).child(ctrl);
    }

    let sub_t = rc.sub_transition();
    let indent_x = size::CONTROL_BAR + space::PX_6;
    let body_inner_w = (body_w - indent_x).max(120.0);
    let max_body_h = if view[3] > 0.0 {
        (view[3] * 0.45).max(140.0)
    } else {
        (rc.v.vh * 0.40).max(140.0)
    };
    let body_wrap = is_expanded.then(|| {
        let rendered = super::preview::render_blocks(rc.v, doc, &preamble, body_inner_w);
        col()
            .key("board-title-body")
            .w(body_w)
            .max_w(max_body_w)
            .pl(indent_x)
            .pt(space::PX_8)
            .pb(space::PX_4)
            .max_h(max_body_h)
            .scroll(ScrollSpec { stick_bottom: false })
            .scroll_fade(rune::ScrollFade::strength(COL_FADE).full_at(0.5).linear())
            .scroll_margin(COL_FADE)
            .transition(sub_t)
            .child(rendered)
    });

    let body_clip = el()
        .key("board-title-clip")
        .w_full()
        .clip_soft(0.0)
        .motion(rc.glide_spring())
        .child_exit(sub_t)
        .children(body_wrap);

    Some(
        col()
            .key("board-header")
            .w_full()
            .pt(outer_pad)
            .px(outer_pad)
            .pb(space::PX_4)
            .motion(rc.glide_spring())
            .child_exit(Transition::none())
            .child(head_line)
            .child(body_clip),
    )
}

/// Opacity of a card's selection glass relative to its column's scroll viewport so it fades out
/// cleanly inside the column's scroll-edge fade and never bleeds over the column header.
fn sel_card_alpha(vis_top: f32, card_h: f32, col_h: f32) -> f32 {
    let top_a = ((vis_top + 2.0) / COL_FADE).clamp(0.0, 1.0);
    let bot_a = ((col_h - (vis_top + card_h) + 2.0) / COL_FADE).clamp(0.0, 1.0);
    top_a.min(bot_a)
}

/// Computes the `board-canvas`-local rect, corner radius, scroll anchor, and current opacity for
/// the single persistent sliding selection glass around selected open card, open header, or
/// folded column `sid`.
fn selection_glass_rect(
    s: &App,
    sid: NodeId,
    folded_cols: &std::collections::HashSet<NodeId>,
    reduced: bool,
) -> Option<([f32; 4], f32, Option<crate::board_app::SelColAnchor>, f32)> {
    let layout = s.board.layout.borrow();
    let view = layout.view;
    if view[2] <= 0.0 {
        return None;
    }
    if folded_cols.contains(&sid) {
        if layout.folded_row_w <= 0.0 {
            return None;
        }
        let &rel = layout.folded_col_rel.get(&sid)?;
        let cur_dx = s.board.dock_scroll_x.get();
        let dock_x = if layout.folded_dock_view[2] > 0.0 {
            layout.folded_dock_view[0]
        } else {
            view[0]
        };
        let x = (dock_x - view[0]) + rel[0] - cur_dx;
        let y = (layout.folded_row_origin[1] - view[1]) + rel[1];
        let (rect, k) = SelectionGlass::scaled_rect([x, y, rel[2], rel[3]], reduced);
        let anchor = crate::board_app::SelColAnchor {
            in_folded_dock: true,
            base_scroll_x: cur_dx,
            col_id: None,
            base_scroll: 0.0,
            vis_top: 0.0,
            card_h: 0.0,
            col_h: 0.0,
        };
        return Some((rect, (radius::COLUMN * k).min(rect[3] * 0.5), Some(anchor), 1.0));
    }
    if layout.row_w <= 0.0 {
        return None;
    }
    let cur_sx = s.board.scroll_x.get();
    let sv_x = if layout.scroll_view[2] > 0.0 { layout.scroll_view[0] } else { view[0] };
    if let Some(&r) = layout.cards.get(&sid)
        && let Some(&rel) = layout.card_rel.get(&sid)
    {
        let x = (sv_x - view[0]) + rel[0] - cur_sx;
        let mut y_win = r[1];
        let mut alpha = 1.0;
        let mut col_id = None;
        let mut base_scroll = 0.0;
        let mut vis_top = 0.0;
        let mut col_h = 0.0;
        if let Some(&(cid, laid_scroll)) = layout.card_scroll.get(&sid) {
            let cur_scroll = s.board.col_scroll.borrow().get(&cid).copied().unwrap_or(0.0);
            y_win -= cur_scroll - laid_scroll;
            if let Some(&cv) = layout.col_views.get(&cid) {
                vis_top = y_win - cv[1];
                alpha = sel_card_alpha(vis_top, r[3], cv[3]);
                col_id = Some(cid);
                base_scroll = cur_scroll;
                col_h = cv[3];
            }
        }
        let (rect, k) = SelectionGlass::scaled_rect([x, y_win - view[1], r[2], r[3]], reduced);
        let anchor = crate::board_app::SelColAnchor {
            in_folded_dock: false,
            base_scroll_x: cur_sx,
            col_id,
            base_scroll,
            vis_top,
            card_h: r[3],
            col_h,
        };
        return Some((rect, (radius::FIELD * k).min(rect[3] * 0.5), Some(anchor), alpha));
    }
    if let Some(&rel) = layout.head_rel.get(&sid) {
        let x = (sv_x - view[0]) + rel[0] - cur_sx;
        let y = (layout.row_origin[1] - view[1]) + rel[1];
        let (rect, k) = SelectionGlass::scaled_rect([x, y, rel[2], rel[3]], reduced);
        let anchor = crate::board_app::SelColAnchor {
            in_folded_dock: false,
            base_scroll_x: cur_sx,
            col_id: None,
            base_scroll: 0.0,
            vis_top: 0.0,
            card_h: 0.0,
            col_h: 0.0,
        };
        return Some((rect, (radius::CONTROL * k).min(rect[3] * 0.5), Some(anchor), 1.0));
    }
    None
}

/// Cross-board horizontal swimlanes layout: sticky top column headers aligned above a vertically
/// scrollable stack of H2-headed horizontal tag swimlanes splitting every open column.
#[allow(clippy::too_many_arguments)]
fn swimlanes_board_row(
    rc: &RenderCtx,
    model: &board::Board,
    lanes: &[Swimlane],
    folded_cols: &HashSet<NodeId>,
    held_col: Option<NodeId>,
    settling_col: Option<NodeId>,
    col_drag_slot: Option<usize>,
    col_w: f32,
    col_gap: f32,
    outer_pad: f32,
    top_pad: f32,
) -> El {
    let c = &rc.cx.look.c;
    let t = rc.t;
    let panel_surf = c.on_page(c.panel);

    let open_cols: Vec<(usize, &Column)> = model
        .columns
        .iter()
        .enumerate()
        .filter(|(_, col_data)| !folded_cols.contains(&col_data.key_id(t)))
        .collect();
    let open_n = open_cols.len();
    let row_inner_w = if open_n > 0 {
        open_n as f32 * col_w + (open_n - 1) as f32 * col_gap
    } else {
        col_w
    };

    // 1. Sticky top column headers row matching the exact open-column header grammar.
    let mut headers_row = row()
        .key("board-lane-headers")
        .w(row_inner_w)
        .gap(col_gap)
        .pb(space::PX_8)
        .motion(rc.glide_spring())
        .child_exit(Transition::none());
    let mut col_slot_placed = false;
    let mut heading_k = 0usize;
    for (ci, col_data) in model.columns.iter().enumerate() {
        let hid = col_data.key_id(t);
        if folded_cols.contains(&hid) {
            heading_k += 1;
            continue;
        }
        if held_col == Some(hid) {
            headers_row = headers_row.child(
                el().key(format!("board-col-host:{hid}"))
                    .pin(Some(0.0), Some(0.0), None, None)
                    .size(0.0, 0.0)
                    .child(
                        el().key(format!("board-head-host:{hid}"))
                            .size(0.0, 0.0)
                            .on_drag(move |s: &mut App, d: &mut Drag, tx: &mut Tx| s.board_col_drag(hid, d, tx)),
                    ),
            );
            continue;
        }
        if col_drag_slot == Some(heading_k) {
            headers_row = headers_row.child(col_slot_space_el(col_w, 48.0));
            col_slot_placed = true;
        }
        heading_k += 1;
        let col_settling = settling_col == Some(hid);
        let h_key = head_key(hid);
        let head_selected = rc.sel == Some(hid) && !col_settling;
        let visible_cards = col_data.filtered_cards(t, rc.filters);
        let header = column_header(rc, col_data, &h_key, head_selected, hid, visible_cards.len());
        let bounds_marker = el()
            .key(if col_settling { format!("board-col-seat:{hid}") } else { col_key(hid) })
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .inert()
            .on_layout_tx(move |s: &mut App, r, tx| s.board_col_laid_out(hid, r, tx));
        let mut head_box = col()
            .key(if col_settling { format!("board-col-seat-host:{hid}") } else { format!("board-col-host:{hid}") })
            .w(col_w)
            .py(COL_PAD)
            .radius(radius::COLUMN)
            .fill(panel_surf)
            .child(bounds_marker)
            .child(el().w_full().px(space::PX_4).child(header));
        if col_settling {
            head_box = head_box.opacity(0.0);
        }
        headers_row = headers_row.child(head_box);
        let _ = ci;
    }
    if col_drag_slot.is_some() && !col_slot_placed {
        headers_row = headers_row.child(col_slot_space_el(col_w, 48.0));
    }

    // 2. Vertically scrollable cross-board swimlanes stack with left-sticky standard tag chips.
    let chip_size = page::r(rc.cx.look.b * 0.86);
    let chip_h = page::r(chip_size * 1.5);
    let lane_font = rc.cx.look.mono_at(chip_size, 1.3);

    let mut lanes_stack = col()
        .key("board-lanes-stack")
        .w(row_inner_w)
        .gap(space::PX_16)
        .pt(space::PX_6)
        .pb(outer_pad)
        .motion(rc.glide_spring())
        .child_exit(Transition::none())
        .on_layout_tx(|s: &mut App, r, tx| s.board_col_content_laid_out(LANES_SCROLL_ID, r[3], tx));

    for lane in lanes {
        let lane_key = lane.key();
        let lane_title = lane.title();
        let lane_total: usize = open_cols
            .iter()
            .map(|(_, col_data)| {
                col_data
                    .cards
                    .iter()
                    .filter(|card| lane.matches_card(t, card) && card.matches_filters(t, rc.filters))
                    .count()
            })
            .sum();

        let lane_badge = tag_chip(
            rc.cx.look,
            lane_title,
            if lane.tag.is_some() { c.accent } else { c.readable_dim() },
            None,
        )
        .key(format!("board-lane-title:{lane_key}"));

        // Full-width horizontal hairline with the standard tag chip + `·` + count pinned on the
        // left edge and held in view with `sticky_left(0.0)` during horizontal scrolling (`pl`
        // masks the outer-pad margin on the left so no hairline stub peeks past the chip).
        let lane_head = el()
            .key(format!("board-lane-head:{lane_key}"))
            .w_full()
            .pb(space::PX_8)
            .child(
                row()
                    .w_full()
                    .h(chip_h)
                    .center_y()
                    .child(el().w_full().h(1.0).fill(c.hairline)),
            )
            .child(
                row()
                    .key(format!("board-lane-label:{lane_key}"))
                    .pin(Some(-outer_pad), Some(0.0), None, None)
                    .h(chip_h)
                    .pl(outer_pad)
                    .pr(space::PX_10)
                    .gap(space::PX_6)
                    .center_y()
                    .fill(c.bg)
                    .sticky_left(0.0)
                    .paint_order(2)
                    .child(lane_badge)
                    .child(text("·").font(lane_font).color(c.faint))
                    .child(
                        text(lane_total.to_string())
                            .key(format!("board-lane-count:{lane_key}"))
                            .font(lane_font)
                            .color(c.faint),
                    ),
            );

        let mut lane_row = row()
            .key(format!("board-lane-row:{lane_key}"))
            .w_full()
            .gap(col_gap)
            .items_stretch();

        for &(ci, col_data) in &open_cols {
            let hid = col_data.key_id(t);
            if held_col == Some(hid) {
                continue;
            }
            let col_branch = t.nodes[col_data.heading].branch;
            let is_drop = rc.slot.is_some_and(|sl| sl.parent == SlotParent::Column(ci))
                && rc.target_lane.as_ref().is_some_and(|tl| tl == &lane.tag);

            let mut cell = col()
                .key(format!("board-lane-cell:{hid}:{lane_key}"))
                .w(col_w)
                .min_h(56.0)
                .py(COL_PAD)
                .px(space::PX_4)
                .gap(CARD_GAP)
                .radius(radius::COLUMN)
                .fill(panel_surf)
                .motion(rc.glide_spring())
                .child_exit(Transition::none())
                .on_layout_tx({
                    let lt = lane.tag.clone();
                    move |s: &mut App, r, tx| s.board_lane_cell_laid_out(ci, lt.clone(), r, tx)
                });

            for card in &col_data.cards {
                if !lane.matches_card(t, card) {
                    continue;
                }
                let cid = t.nodes[card.node].id;
                if rc.held_card == Some(cid) {
                    cell = cell.child(held_card_host(cid));
                    continue;
                }
                if card.matches_filters(t, rc.filters) {
                    cell = cell.child(card_tree_el(rc, card, LANES_SCROLL_ID, col_branch, 0));
                }
            }

            if is_drop {
                cell = cell.child(
                    el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                        .radius(radius::COLUMN)
                        .fill(c.accent.alpha(0.06))
                        .border(1.5, c.accent.alpha(0.75))
                        .border_dash(6.0, 4.0)
                        .inert(),
                );
            }

            lane_row = lane_row.child(cell);
        }

        let lane_section = col()
            .key(format!("board-lane:{lane_key}"))
            .w_full()
            .child(lane_head)
            .child(lane_row);
        lanes_stack = lanes_stack.child(lane_section);
    }

    // Cap swimlane viewport height to `board-scroll` (above `board-folded-dock`), matching
    // `column_el`, so swimlanes scroll vertically without ever covering folded columns.
    let view_h = {
        let l = rc.v.s.board.layout.borrow();
        if l.scroll_view[3] > 0.0 {
            l.scroll_view[3]
        } else if l.view[3] > 0.0 {
            l.view[3]
        } else {
            rc.v.vh
        }
    };
    let row_h = view_h.max(160.0);
    let head_row_h = 32.0 + 2.0 * COL_PAD + space::PX_8;
    let lanes_max_h = (row_h - top_pad - head_row_h).max(100.0);

    let faded_lanes = faded_h("board-lanes", c.bg, COL_FADE, lanes_stack);
    let lanes_scroll = col()
        .key("board-lanes-scroll")
        .w(row_inner_w)
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .max_h(lanes_max_h)
        .scroll(ScrollSpec::default())
        .scroll_margin(COL_FADE)
        .on_scroll_offset({
            let map = rc.v.s.board.col_scroll.clone();
            let sx = rc.v.s.board.scroll_x.clone();
            let anchor = rc.v.s.board.sel_col_anchor.clone();
            let sel_off = rc.v.s.board.sel_scroll_offset.clone();
            let sel_vis = rc.v.s.board.sel_scroll_opacity.clone();
            move |at| {
                let off = at.offset[1];
                map.borrow_mut().insert(LANES_SCROLL_ID, off);
                if let Some(a) = anchor.get()
                    && a.col_id == Some(LANES_SCROLL_ID)
                {
                    let dx = -(sx.get() - a.base_scroll_x);
                    let dy = -(off - a.base_scroll);
                    sel_off.set([dx, dy]);
                    sel_vis.set(sel_card_alpha(a.vis_top + dy, a.card_h, a.col_h));
                }
            }
        })
        .on_layout_tx(|s: &mut App, r, tx| s.board_col_view_laid_out(LANES_SCROLL_ID, r, tx))
        .child(faded_lanes);

    col()
        .key("board-row")
        .items_start()
        .pt(top_pad)
        .px(outer_pad)
        .h(row_h)
        .max_h(row_h)
        .clip_soft(0.0)
        .motion(rc.glide_spring())
        .child_exit(Transition::none())
        .on_layout_tx(|s: &mut App, r, tx| s.board_row_laid_out(r, tx))
        .child(headers_row)
        .child(lanes_scroll)
}

/// Quiet empty-board hint when a kanban note has no column headings yet (BRD-006).
fn empty_hint(v: V, pad: f32) -> El {
    el().key("board-empty-hint")
        .pt(pad * 0.5)
        .px(space::PX_8)
        .child(
            text("Headings become columns and tasks become cards. Add one in Source to start a board.")
                .font(styles::desc())
                .color(styles::caption_ink(v.p)),
        )
}

/// One heading column: header row + scrollable task card stack capped to the board height.
fn column_el(rc: &RenderCtx, ci: usize, col_data: &Column, col_w: f32, top_pad: f32, col_settling: bool) -> El {
    let c = &rc.cx.look.c;
    let b = rc.cx.look.b;
    let t = rc.t;
    let key_id = col_data.key_id(t);
    let col_branch = t.nodes[col_data.heading].branch;
    let c_key = if col_settling { format!("board-col-seat:{key_id}") } else { col_key(key_id) };
    let h_key = head_key(key_id);
    let head_selected = rc.sel == Some(key_id) && !col_settling;

    let visible_cards = col_data.filtered_cards(t, rc.filters);
    let header = column_header(rc, col_data, &h_key, head_selected, key_id, visible_cards.len());

    let mut cards_stack = col()
        .key(format!("board-cards:{key_id}"))
        .w_full()
        .gap(CARD_GAP)
        .pt(space::PX_6)
        .pb(space::PX_4)
        .motion(rc.glide_spring())
        .child_exit(Transition::none())
        .on_layout_tx(move |s: &mut App, r, tx| s.board_col_content_laid_out(key_id, r[3], tx));

    let col_slot = rc.slot.filter(|sl| sl.parent == SlotParent::Column(ci)).map(|sl| sl.index);
    let mut slot_placed = false;
    let mut rest_k = 0usize;
    let mut rendered_cards = 0usize;
    for card in &col_data.cards {
        let cid = t.nodes[card.node].id;
        if rc.held_card == Some(cid) {
            cards_stack = cards_stack.child(held_card_host(cid));
            continue;
        }
        if col_slot == Some(rest_k) {
            cards_stack = cards_stack.child(slot_space_el(rc, true));
            slot_placed = true;
        }
        if card.matches_filters(t, rc.filters) {
            cards_stack = cards_stack.child(card_tree_el(rc, card, key_id, col_branch, 0));
            rendered_cards += 1;
        }
        rest_k += 1;
    }
    if col_slot.is_some() && !slot_placed {
        cards_stack = cards_stack.child(slot_space_el(rc, true));
    }
    if rendered_cards == 0 && col_slot.is_none() {
        let empty_msg = if col_data.cards.is_empty() {
            "No tasks"
        } else if rc.filters.hide_done && !rc.filters.has_tag_filtering() {
            "All done"
        } else {
            "No matching tasks"
        };
        cards_stack = cards_stack.child(
            el().key(format!("board-col-empty:{key_id}"))
                .w_full()
                .px(space::PX_4)
                .inert()
                .child(
                    row()
                        .w_full()
                        .h(52.0)
                        .center()
                        .radius(radius::FIELD)
                        .border(1.0, c.hairline.alpha(0.65))
                        .border_dash(4.0, 4.0)
                        .child(text(empty_msg).font(styles::small()).color(c.faint)),
                ),
        );
    }

    let faded_cards = faded_h(&format!("board-col-{key_id}"), c.on_page(c.panel), COL_FADE, cards_stack);
    let cards_scroll = col()
        .key(format!("board-col-scroll:{key_id}"))
        .w_full()
        .shrink()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .scroll_margin(COL_FADE)
        .on_scroll_offset({
            let map = rc.v.s.board.col_scroll.clone();
            let sx = rc.v.s.board.scroll_x.clone();
            let anchor = rc.v.s.board.sel_col_anchor.clone();
            let sel_off = rc.v.s.board.sel_scroll_offset.clone();
            let sel_vis = rc.v.s.board.sel_scroll_opacity.clone();
            move |at| {
                let off = at.offset[1];
                map.borrow_mut().insert(key_id, off);
                if let Some(a) = anchor.get()
                    && a.col_id == Some(key_id)
                {
                    let dx = -(sx.get() - a.base_scroll_x);
                    let dy = -(off - a.base_scroll);
                    sel_off.set([dx, dy]);
                    sel_vis.set(sel_card_alpha(a.vis_top + dy, a.card_h, a.col_h));
                }
            }
        })
        .on_layout_tx(move |s: &mut App, r, tx| s.board_col_view_laid_out(key_id, r, tx))
        .child(faded_cards);

    // Column is as tall as its cards and never taller than the scroll viewport area (BRD-008).
    let outer_pad = page::r(b * 16.0 / 14.0);
    let view_h = {
        let l = rc.v.s.board.layout.borrow();
        if l.scroll_view[3] > 0.0 { l.scroll_view[3] } else { l.view[3] }
    };
    let avail_h = (view_h - top_pad - outer_pad).max(160.0);

    let bounds_marker = el()
        .key(c_key)
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .inert()
        .on_layout_tx(move |s: &mut App, r, tx| s.board_col_laid_out(key_id, r, tx));

    let host_key = if col_settling {
        format!("board-col-seat-host:{key_id}")
    } else {
        format!("board-col-host:{key_id}")
    };
    let mut column = col()
        .key(host_key)
        .w(col_w)
        .max_h(avail_h)
        .py(COL_PAD)
        .px(space::PX_4)
        .radius(radius::COLUMN)
        .fill(c.panel)
        .child(bounds_marker)
        .child(el().w_full().px(space::PX_4).child(header))
        .child(cards_scroll);

    if col_settling {
        column = column.opacity(0.0);
    }
    column
}

/// Compact folded column docked below the open columns: follows the exact same borderless tonal
/// surface, width, radius, padding, 32 pt header, and hover `mini_bar` conventions as unfolded
/// columns, with plain centered hidden-card count text directly over the column background.
fn folded_column_el(rc: &RenderCtx, ci: usize, col_data: &Column, col_w: f32) -> El {
    let c = &rc.cx.look.c;
    let b = rc.cx.look.b;
    let t = rc.t;
    let n = &t.nodes[col_data.heading];
    let id = n.id;
    let hover_anim = rc.hover_anim();
    let selected = rc.sel == Some(id);
    let st = map_app::style(Tier::Head, b, rc.cx.look.family, rc.cx.look.mono);
    let panel_surf = c.on_page(c.panel);
    let bar_col = Roles::readable_on(ui_map::branch_color(c, n.branch), panel_surf, 4.5);
    let is_drop = rc.slot.is_some_and(|sl| sl.parent == SlotParent::Column(ci));
    let visible_n = col_data.filtered_cards(t, rc.filters).len();
    let hidden_n = col_data.cards.len();
    let count_text = if visible_n == hidden_n {
        hidden_n.to_string()
    } else {
        format!("{visible_n}/{hidden_n}")
    };

    let count_el = text(count_text)
        .key(format!("board-folded-count:{id}"))
        .font(st)
        .color(bar_col);
    let bar = el().key(format!("board-folded-bar:{id}")).size(BAR_W, BAR_H).radius(1.5).fill(bar_col);
    let mut rich = ui_map::label(rc.cx, n, st, c.strong);
    if let Some(f) = rc.find {
        rich.marks = find_marks(c, &rich.text, f, col_data.heading);
    }
    let title = rich.el(st, c.strong, None).focusable(false).truncate().grow(1.0).shrink().min_w(0.0);

    let can_add = rc.v.s.board_editable() && !rc.holding;
    let edit_btn = mini_button(rc.v.p, &format!("board-col-edit:{id}"), &icons::PENCIL, "Edit column", None)
        .disabled(!can_add)
        .on_press_tx(move |s: &mut App, tx| s.board_open_column(id, true, tx));
    let unfold_btn = mini_button(rc.v.p, &format!("board-unfold-col:{id}"), &icons::CHEVRON_UP, "Unfold column", None)
        .disabled(rc.holding)
        .on_press_tx(move |s: &mut App, tx| s.board_toggle_fold_column(id, tx));
    let add_btn = mini_button(rc.v.p, &format!("board-add:{id}"), &icons::PLUS, "New task", None)
        .disabled(!can_add)
        .on_press_tx(move |s: &mut App, tx| s.board_new_card(id, tx));
    let actions = mini_bar(rc.v.p, &format!("board-col-actions:{id}"))
        .child(edit_btn)
        .child(unfold_btn)
        .child(add_btn);
    let actions_wrap = el()
        .key(format!("board-add-wrap:{id}"))
        .pin(None, Some(space::PX_2), Some(space::PX_2), None)
        .child(el().group_opacity(0.0, 1.0).child(actions));

    let mut head = row()
        .key(format!("board-folded-head:{id}"))
        .w_full()
        .h(32.0)
        .px(space::PX_4)
        .gap(space::PX_8)
        .center_y()
        .radius(radius::CONTROL)
        .child(count_el)
        .child(bar)
        .child(title)
        .child(actions_wrap);
    if !rc.holding {
        head = head.hover_group().hover_motion(hover_anim, hover_anim);
    }

    let cards_label = if hidden_n == 1 {
        "1 card".to_string()
    } else {
        format!("{hidden_n} cards")
    };
    let center_msg = if is_drop {
        "Drop to add".to_string()
    } else {
        cards_label.clone()
    };
    let center_box = row()
        .key(format!("board-folded-summary:{id}"))
        .w_full()
        .h(28.0)
        .center()
        .child(
            text(center_msg)
                .font(styles::small())
                .color(if is_drop { c.accent } else { c.readable_dim() }),
        );

    let drop_ring = is_drop.then(|| {
        el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .radius(radius::COLUMN)
            .fill(c.accent.alpha(0.06))
            .border(1.5, c.accent.alpha(0.75))
            .border_dash(6.0, 4.0)
            .inert()
    });

    let mut tile = col()
        .key(format!("board-folded-col:{id}"))
        .w(col_w)
        .py(COL_PAD)
        .gap(space::PX_6)
        .radius(radius::COLUMN)
        .fill(panel_surf)
        .hover_motion(hover_anim, hover_anim)
        .cursor(rune::Cursor::Pointer)
        .focus_selected(selected)
        .role("button")
        .label(format!("{}, {}", n.label, cards_label))
        .on_layout_tx(move |s: &mut App, r, tx| s.board_folded_col_laid_out(id, r, tx))
        .on_press_tx(move |s: &mut App, tx| s.board_click_folded(id, false, tx))
        .on_double_press_tx(move |s: &mut App, tx| s.board_click_folded(id, true, tx))
        .child(el().w_full().px(space::PX_4).child(head))
        .child(el().w_full().px(space::PX_4).child(center_box))
        .children(drop_ring);

    if !rc.holding && !selected && !is_drop {
        tile = tile.hover(c.hover);
    }
    if selected && !rc.holding {
        let sz = rc.v.s.board.layout.borrow().folded_cols.get(&id).map(|r| [r[2], r[3]]);
        let grow = sz.map_or(if rc.reduced { 1.0 } else { 1.025 }, |[w, h]| SelectionGlass::scale_for(w, h, rc.reduced));
        tile = SelectionGlass::lift(tile.scale(grow).paint_order(10), rc.v.p, true);
    }
    tile
}

/// Out-of-flow drag host keeping Rune's drag capture alive while a card is lifted.
fn held_card_host(cid: NodeId) -> El {
    el().key(format!("board-card-host:{cid}"))
        .pin(Some(0.0), Some(0.0), None, None)
        .size(0.0, 0.0)
        .on_drag(move |s: &mut App, d: &mut Drag, tx: &mut Tx| s.board_card_drag(cid, d, tx))
}

/// Renders a task card and, when it has subtasks, a persistent disclosure container underneath it
/// so toggling fold/unfold never remounts (flickers) the parent card and sub-cards smoothly slide
/// out from under the parent card's bottom edge.
fn card_tree_el(rc: &RenderCtx, card: &Card, col_id: u64, col_branch: usize, depth: usize) -> El {
    let t = rc.t;
    let id = t.nodes[card.node].id;
    let selected = rc.sel == Some(id);
    let settling = rc.settling_card == Some(id);
    let has_subs = !card.subtasks.is_empty();
    let is_expanded = has_subs && rc.expanded.contains(&id);
    let card_ui = card_el(rc, card, col_id, col_branch, selected, settling, is_expanded, depth);

    if !has_subs {
        return card_ui;
    }

    let sub_t = rc.sub_transition();
    let sub_wrap = (is_expanded && !settling).then(|| {
        let c = &rc.cx.look.c;
        let rail_col = Roles::readable_on(ui_map::branch_color(c, col_branch), c.on_page(c.panel), 3.1);
        let sub_slot = rc.slot.filter(|sl| sl.parent == SlotParent::Card(card.node)).map(|sl| sl.index);
        let mut sub_stack = col()
            .key(format!("board-subs-stack:{id}"))
            .w_full()
            .gap(CARD_GAP)
            .motion(rc.glide_spring())
            .child_exit(Transition::none());

        let mut slot_placed = false;
        let mut rest_k = 0usize;
        for sub in &card.subtasks {
            let sid = t.nodes[sub.node].id;
            if rc.held_card == Some(sid) {
                sub_stack = sub_stack.child(held_card_host(sid));
                continue;
            }
            if sub_slot == Some(rest_k) {
                sub_stack = sub_stack.child(slot_space_el(rc, false));
                slot_placed = true;
            }
            sub_stack = sub_stack.child(card_tree_el(rc, sub, col_id, col_branch, depth + 1));
            rest_k += 1;
        }
        if sub_slot.is_some() && !slot_placed {
            sub_stack = sub_stack.child(slot_space_el(rc, false));
        }

        let rail_x = if depth == 0 { space::PX_4 + space::PX_4 } else { space::PX_4 };
        let rail = el()
            .pin(Some(rail_x), Some(space::PX_6), None, Some(space::PX_4))
            .w(space::PX_2)
            .radius(1.0)
            .fill(rail_col.alpha(0.45))
            .inert();

        let pl = if depth == 0 { space::PX_12 + space::PX_4 } else { space::PX_12 };
        let pr = if depth == 0 { space::PX_4 } else { 0.0 };
        el().key(format!("board-subs:{id}"))
            .w_full()
            .pl(pl)
            .pr(pr)
            .pt(space::PX_6)
            .transition(sub_t)
            .on_layout_tx(move |s: &mut App, r, tx| s.board_sub_list_laid_out(id, r, tx))
            .child(rail)
            .child(sub_stack)
    });

    let clip_box = el()
        .key(format!("board-subs-clip:{id}"))
        .w_full()
        .clip_soft(0.0)
        .motion(rc.glide_spring())
        .child_exit(sub_t)
        .children(sub_wrap);

    col()
        .key(format!("board-card-group:{id}"))
        .w_full()
        .motion(rc.glide_spring())
        .child_exit(Transition::none())
        .child(card_ui.paint_order(if selected { 10 } else { 5 }))
        .child(clip_box)
}

/// Transparent in-flow spacer opening room in the target column/subtask list and reporting its
/// laid-out rect so the visible `board-slot` overlay slides smoothly into place.
fn slot_space_el(rc: &RenderCtx, top_level: bool) -> El {
    let inner = el()
        .w_full()
        .h(rc.slot_h.max(size::CONTROL_BAR))
        .on_layout_tx(|s: &mut App, r, tx| s.board_card_slot_laid_out(r, tx))
        .inert();
    if top_level {
        el().key("board-slot-space").w_full().px(space::PX_4).inert().child(inner)
    } else {
        inner.key("board-slot-space")
    }
}

/// Transparent in-flow spacer opening room between columns during a column drag and reporting its
/// laid-out rect so the visible `board-col-slot` overlay slides smoothly into place.
fn col_slot_space_el(w: f32, h: f32) -> El {
    el().key("board-col-slot-space")
        .size(w, h.max(80.0))
        .on_layout_tx(|s: &mut App, r, tx| s.board_col_slot_laid_out(r, tx))
        .inert()
}

/// The dashed accent drop slot pinned inside `board-row` with a smoothed `Live` rect so it
/// glides smoothly across rows and columns on `layout_glide_spring` (BRD-016).
fn slot_el(rc: &RenderCtx, sr: [f32; 4]) -> El {
    let c = &rc.cx.look.c;
    el().key("board-slot")
        .pin(Some(sr[0]), Some(sr[1]), None, None)
        .size(sr[2], sr[3].max(size::CONTROL_BAR))
        .live_rect(rc.v.s.board.card_slot_live.smooth(rc.glide_spring()))
        .radius(radius::FIELD)
        .fill(c.accent.alpha(0.10))
        .border(1.5, c.accent.alpha(0.55))
        .border_dash(6.0, 4.0)
        .transition(rc.slot_transition())
        .paint_order(6)
        .inert()
}

/// The dashed accent column-wide slot pinned inside `board-row` with a smoothed `Live` rect so it
/// glides smoothly between column positions on `layout_glide_spring` (BRD-021).
fn col_slot_el(rc: &RenderCtx, sr: [f32; 4]) -> El {
    let c = &rc.cx.look.c;
    el().key("board-col-slot")
        .pin(Some(sr[0]), Some(sr[1]), None, None)
        .size(sr[2], sr[3].max(80.0))
        .live_rect(rc.v.s.board.col_slot_live.smooth(rc.glide_spring()))
        .radius(radius::COLUMN)
        .fill(c.accent.alpha(0.10))
        .border(1.5, c.accent.alpha(0.55))
        .border_dash(6.0, 4.0)
        .transition(rc.slot_transition())
        .paint_order(6)
        .inert()
}

/// Overlay for the lifted/settling card or column (BRD-014, BRD-015, BRD-017, BRD-019, BRD-021, BRD-022).
fn hold_overlay(rc: &RenderCtx, model: &board::Board, hold: &Hold) -> Option<El> {
    let c = &rc.cx.look.c;
    let t = rc.t;
    let v = rc.v;
    match hold {
        &Hold::Held { what: Held::Card(id), grab, at, size: sz, refused, lean, .. } => {
            let i = t.find(id)?;
            let card_data = model.card(i)?;
            let col_branch = model.find_card_column(i).map_or(0, |ci| t.nodes[model.columns[ci].heading].branch);
            let pos = [at[0] - grab[0], at[1] - grab[1]];
            let ox = (grab[0] / sz[0].max(1.0)).clamp(0.0, 1.0);
            let oy = (grab[1] / sz[1].max(1.0)).clamp(0.0, 1.0);
            let body = card_body(rc, card_data, col_branch, false, false, 0);
            let mut card = el()
                .key(card_key(id))
                .size(sz[0], sz[1])
                .py(CARD_PY)
                .px(CARD_PX)
                .radius(radius::FIELD)
                .fill(c.on_page(c.card))
                .border(1.5, c.accent)
                .border_layout()
                .origin(ox, oy)
                .scale(if rc.reduced { 1.0 } else { LIFT_SCALE })
                .rotate(lean)
                .rotate_motion(if rc.reduced { Spring::NONE } else { motion::tilt_spring() })
                .role("listitem")
                .label(t.nodes[i].label.clone())
                .focus_selected(true)
                .child(body);
            card = Elevation::Dialog.apply(card, v.p, 1.0);
            if let Some(reason) = refused {
                let wash = el()
                    .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                    .radius(radius::FIELD)
                    .fill(c.dim.alpha(0.22))
                    .inert();
                card = card.child(wash);
                let cue = text(reason)
                    .key("board-refusal")
                    .font(styles::small())
                    .color(styles::caption_ink(v.p))
                    .mt(space::PX_4);
                return Some(
                    col()
                        .key("board-held-wrap")
                        .pin(Some(pos[0]), Some(pos[1]), None, None)
                        .paint_order(40)
                        .inert()
                        .child(card)
                        .child(cue),
                );
            }
            Some(card.pin(Some(pos[0]), Some(pos[1]), None, None).paint_order(40).inert())
        }
        &Hold::Settling { what: Held::Card(id), from, to, size: sz, grab, from_lean, start, awaiting_target, from_drag, .. } => {
            let i = t.find(id)?;
            let card_data = model.card(i)?;
            let col_branch = model.find_card_column(i).map_or(0, |ci| t.nodes[model.columns[ci].heading].branch);
            let frac = if awaiting_target {
                0.0
            } else {
                ((v.s.now.get() - start) / SETTLE_SECS).clamp(0.0, 1.0) as f32
            };
            let k = ease_out(frac);
            let pos = [from[0] + (to[0] - from[0]) * k, from[1] + (to[1] - from[1]) * k];
            let lean = from_lean * (1.0 - k);
            let scale = if rc.reduced || !from_drag { 1.0 } else { 1.0 + (LIFT_SCALE - 1.0) * (1.0 - k) };
            let ox = (grab[0] / sz[0].max(1.0)).clamp(0.0, 1.0);
            let oy = (grab[1] / sz[1].max(1.0)).clamp(0.0, 1.0);
            let body = card_body(rc, card_data, col_branch, false, false, 0);
            let mut card = el()
                .key(card_key(id))
                .pin(Some(pos[0]), Some(pos[1]), None, None)
                .size(sz[0], sz[1])
                .py(CARD_PY)
                .px(CARD_PX)
                .radius(radius::FIELD)
                .fill(c.on_page(c.card))
                .border(1.0, c.hairline)
                .border_layout()
                .origin(ox, oy)
                .scale(scale)
                .rotate(lean)
                .rotate_motion(Spring::NONE)
                .role("listitem")
                .label(t.nodes[i].label.clone())
                .focus_selected(true)
                .paint_order(40)
                .inert()
                .child(body);
            card = if from_drag {
                Elevation::Dialog.apply(card, v.p, 1.0 - k)
            } else {
                Elevation::Toolbar.apply(card, v.p, 1.0 - k)
            };
            Some(card)
        }
        &Hold::Held { what: Held::Column(id), grab, at, size: sz, refused, lean, .. } => {
            let h = t.find(id)?;
            let ci = model.find_column(h)?;
            let col_data = &model.columns[ci];
            let bw = 1.5;
            let pos = [at[0] - grab[0] - bw, at[1] - grab[1] - bw];
            let ox = ((grab[0] + bw) / (sz[0] + 2.0 * bw).max(1.0)).clamp(0.0, 1.0);
            let oy = ((grab[1] + bw) / (sz[1] + 2.0 * bw).max(1.0)).clamp(0.0, 1.0);
            let mut lifted = lifted_column_el(rc, col_data, sz, true)
                .origin(ox, oy)
                .rotate(lean)
                .rotate_motion(if rc.reduced { Spring::NONE } else { motion::tilt_spring() });
            lifted = Elevation::Dialog.apply(lifted, v.p, 1.0);
            if let Some(reason) = refused {
                let wash = el()
                    .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                    .radius(radius::COLUMN)
                    .fill(c.dim.alpha(0.22))
                    .inert();
                lifted = lifted.child(wash);
                let cue = text(reason)
                    .key("board-refusal")
                    .font(styles::small())
                    .color(styles::caption_ink(v.p))
                    .mt(space::PX_4);
                return Some(
                    col()
                        .key("board-held-wrap")
                        .pin(Some(pos[0]), Some(pos[1]), None, None)
                        .paint_order(40)
                        .inert()
                        .child(lifted)
                        .child(cue),
                );
            }
            Some(lifted.pin(Some(pos[0]), Some(pos[1]), None, None).paint_order(40).inert())
        }
        &Hold::Settling { what: Held::Column(id), from, to, size: sz, grab, from_lean, start, .. } => {
            let h = t.find(id)?;
            let ci = model.find_column(h)?;
            let col_data = &model.columns[ci];
            let bw = 0.0;
            let frac = ((v.s.now.get() - start) / SETTLE_SECS).clamp(0.0, 1.0) as f32;
            let k = ease_out(frac);
            let pos = [from[0] + (to[0] - from[0]) * k - bw, from[1] + (to[1] - from[1]) * k - bw];
            let lean = from_lean * (1.0 - k);
            let ox = ((grab[0] + bw) / (sz[0] + 2.0 * bw).max(1.0)).clamp(0.0, 1.0);
            let oy = ((grab[1] + bw) / (sz[1] + 2.0 * bw).max(1.0)).clamp(0.0, 1.0);
            let mut lifted = lifted_column_el(rc, col_data, sz, false)
                .pin(Some(pos[0]), Some(pos[1]), None, None)
                .origin(ox, oy)
                .rotate(lean)
                .rotate_motion(Spring::NONE)
                .paint_order(40)
                .inert();
            lifted = Elevation::Dialog.apply(lifted, v.p, 1.0 - k);
            Some(lifted)
        }
        _ => None,
    }
}

/// Visual representation of a lifted or settling column in the drag overlay (BRD-021).
fn lifted_column_el(rc: &RenderCtx, col_data: &Column, sz: [f32; 2], accent_border: bool) -> El {
    let c = &rc.cx.look.c;
    let b = rc.cx.look.b;
    let t = rc.t;
    let n = &t.nodes[col_data.heading];
    let id = n.id;
    let col_branch = n.branch;
    let st = map_app::style(Tier::Head, b, rc.cx.look.family, rc.cx.look.mono);
    let bar_col = Roles::readable_on(ui_map::branch_color(c, col_branch), c.on_page(c.panel), 4.5);
    let count_el = text(col_data.cards.len().to_string())
        .key(format!("board-lifted-count:{id}"))
        .font(st)
        .color(bar_col);
    let bar = el().size(BAR_W, BAR_H).radius(1.5).fill(bar_col);
    let rich = ui_map::label(rc.cx, n, st, c.strong);
    let title = rich.el(st, c.strong, None).truncate().grow(1.0).shrink().min_w(0.0);
    let header = row()
        .w_full()
        .h(32.0)
        .px(space::PX_4)
        .gap(space::PX_8)
        .center_y()
        .radius(radius::CONTROL)
        .child(count_el)
        .child(bar)
        .child(title);

    let mut stack = col().w_full().gap(CARD_GAP).pt(space::PX_6);
    for card_data in &col_data.cards {
        if !card_data.matches_filters(t, rc.filters) {
            continue;
        }
        let body = card_body(rc, card_data, col_branch, false, false, 0);
        let card = el()
            .w_full()
            .py(CARD_PY)
            .px(CARD_PX)
            .radius(radius::FIELD)
            .fill(c.on_page(c.card))
            .border(1.0, c.hairline)
            .border_layout()
            .child(body);
        stack = stack.child(card);
    }

    let bw = if accent_border { 1.5 } else { 0.0 };
    let scroll_y = rc.v.s.board.col_scroll.borrow().get(&id).copied().unwrap_or(0.0);
    let mut frame = col()
        .key(col_key(id))
        .size(sz[0] + 2.0 * bw, sz[1] + 2.0 * bw)
        .padding(COL_PAD)
        .radius(radius::COLUMN)
        .fill(c.on_page(c.panel))
        .clip_soft(0.0)
        .role("region")
        .label(n.label.clone())
        .focus_selected(true)
        .child(header)
        .child(el().w_full().grow(1.0).min_h(0.0).clip_soft(0.0).child(stack.pin(Some(0.0), Some(-scroll_y), Some(0.0), None)));

    if accent_border {
        frame = frame.border(bw, c.accent).border_layout();
    }
    frame
}

/// Column header row (BRD-009, BRD-021): bold card count in the column bar's colour, 3 × 14 px
/// branch colour bar, bold `B` title truncated with ellipsis, and hover-revealed right-corner `+`
/// add button at full `Zone::Page` rest contrast.
fn column_header(rc: &RenderCtx, col_data: &Column, h_key: &str, selected: bool, key_id: u64, visible_count: usize) -> El {
    let c = &rc.cx.look.c;
    let b = rc.cx.look.b;
    let t = rc.t;
    let n = &t.nodes[col_data.heading];
    let id = n.id;
    let st = map_app::style(Tier::Head, b, rc.cx.look.family, rc.cx.look.mono);
    let bar_col = Roles::readable_on(ui_map::branch_color(c, n.branch), c.on_page(c.panel), 4.5);
    let count_text = if visible_count == col_data.cards.len() {
        visible_count.to_string()
    } else {
        format!("{visible_count}/{}", col_data.cards.len())
    };
    let count_el = text(count_text)
        .key(format!("board-count:{id}"))
        .font(st)
        .color(bar_col);
    let bar = el().key(format!("board-bar:{id}")).size(BAR_W, BAR_H).radius(1.5).fill(bar_col);
    let mut rich = ui_map::label(rc.cx, n, st, c.strong);
    if let Some(f) = rc.find {
        rich.marks = find_marks(c, &rich.text, f, col_data.heading);
    }
    let title = rich.el(st, c.strong, None).focusable(false).truncate().grow(1.0).shrink().min_w(0.0);
    let hover_anim = rc.hover_anim();
    let can_add = rc.v.s.board_editable() && !rc.holding;
    let edit_btn = mini_button(rc.v.p, &format!("board-col-edit:{id}"), &icons::PENCIL, "Edit column", None)
        .disabled(!can_add)
        .on_press_tx(move |s: &mut App, tx| s.board_open_column(id, true, tx));
    let fold_btn = mini_button(rc.v.p, &format!("board-fold-col:{id}"), &icons::CHEVRON_DOWN, "Fold column", None)
        .disabled(rc.holding)
        .on_press_tx(move |s: &mut App, tx| s.board_toggle_fold_column(id, tx));
    let add_btn = mini_button(rc.v.p, &format!("board-add:{id}"), &icons::PLUS, "New task", None)
        .disabled(!can_add)
        .on_press_tx(move |s: &mut App, tx| s.board_new_card(id, tx));
    let actions = mini_bar(rc.v.p, &format!("board-col-actions:{id}"))
        .child(edit_btn)
        .child(fold_btn)
        .child(add_btn);
    let add_wrap = el()
        .key(format!("board-add-wrap:{id}"))
        .pin(None, Some(space::PX_2), Some(space::PX_2), None)
        .child(el().group_opacity(0.0, 1.0).child(actions));

    let mut head_row = row()
        .key(h_key)
        .w_full()
        .h(32.0)
        .px(space::PX_4)
        .gap(space::PX_8)
        .center_y()
        .radius(radius::CONTROL)
        .focus_selected(selected)
        .role("button")
        .label(n.label.clone())
        .on_layout_tx(move |s: &mut App, r, tx| s.board_head_laid_out(key_id, r, tx))
        .child(count_el)
        .child(bar)
        .child(title)
        .child(add_wrap);

    if !rc.holding {
        head_row = head_row.hover_group().hover_motion(hover_anim, hover_anim);
        if !selected {
            head_row = head_row.hover(c.hover);
        }
    }
    if selected && !rc.holding {
        let sz = rc.v.s.board.layout.borrow().heads.get(&key_id).map(|r| [r[2], r[3]]);
        let grow = sz.map_or(if rc.reduced { 1.0 } else { 1.025 }, |[w, h]| SelectionGlass::scale_for(w, h, rc.reduced));
        head_row = SelectionGlass::lift(
            head_row.fill(c.on_page(c.panel)).scale(grow).paint_order(10),
            rc.v.p,
            true,
        );
    }
    el().key(format!("board-head-host:{id}"))
        .w_full()
        .cursor(rune::Cursor::Pointer)
        .on_press_tx(move |s: &mut App, tx| s.board_click(id, true, false, tx))
        .on_double_press_tx(move |s: &mut App, tx| s.board_click(id, true, true, tx))
        .on_drag(move |s: &mut App, d: &mut Drag, tx: &mut Tx| s.board_col_drag(id, d, tx))
        .child(head_row)
}

/// One task card on the board (top-level or nested sub-card). Keyed by `NodeId`.
fn card_el(rc: &RenderCtx, card_data: &Card, col_id: u64, col_branch: usize, selected: bool, settling: bool, is_expanded: bool, depth: usize) -> El {
    let c = &rc.cx.look.c;
    let n = &rc.t.nodes[card_data.node];
    let id = n.id;
    let key = if settling { format!("board-card-seat:{id}") } else { card_key(id) };
    let hover_anim = rc.hover_anim();
    let checked = board::task_state(rc.t, card_data.node) == Some(Task::Done);
    let top_level = depth == 0;

    let body = card_body(rc, card_data, col_branch, is_expanded, true, depth);
    let glass_selected = selected && !rc.holding && !settling;
    let mut card = el()
        .key(key)
        .w_full()
        .py(CARD_PY)
        .px(CARD_PX)
        .radius(radius::FIELD)
        .fill(c.on_page(c.card))
        .border(1.0, if glass_selected { rune::Color::TRANSPARENT } else { c.hairline })
        .border_layout()
        .role("listitem")
        .label(n.label.clone())
        .focus_selected(selected && !settling)
        .on_layout_tx(move |s: &mut App, r, tx| s.board_card_laid_out(id, col_id, r, tx))
        .child(body);

    if settling {
        card = card.opacity(0.0);
    } else {
        if !rc.holding {
            card = card.hover_group().hover_motion(hover_anim, hover_anim);
            if !selected {
                card = card.hover(c.hover);
            }
            if rc.v.s.board_editable() {
                let toggle_tip = if checked { "Mark not done" } else { "Mark done" };
                let toggle_ic = if checked { &icons::RESET } else { &icons::CHECK };
                let actions = mini_bar(rc.v.p, &format!("board-card-actions:{id}"))
                    .child(
                        mini_button(rc.v.p, &format!("board-card-toggle:{id}"), toggle_ic, toggle_tip, None)
                            .on_press_tx(move |s: &mut App, tx| s.board_toggle_task(id, tx)),
                    )
                    .child(
                        mini_button(rc.v.p, &format!("board-card-edit:{id}"), &icons::PENCIL, "Edit card", None)
                            .on_press_tx(move |s: &mut App, tx| s.board_open_card(id, true, tx)),
                    );
                card = card.child(
                    el().pin(None, Some(space::PX_4), Some(space::PX_4), None)
                        .group_opacity(0.0, 1.0)
                        .paint_order(12)
                        .child(actions),
                );
            }
        }
        if selected && !rc.holding {
            let sz = rc.v.s.board.layout.borrow().cards.get(&id).map(|r| [r[2], r[3]]);
            let grow = sz.map_or(if rc.reduced { 1.0 } else { 1.025 }, |[w, h]| SelectionGlass::scale_for(w, h, rc.reduced));
            card = SelectionGlass::lift(
                card.scale(grow).paint_order(10),
                rc.v.p,
                true,
            );
        }
    }

    let host_key = if settling {
        format!("board-card-seat-host:{id}")
    } else {
        format!("board-card-host:{id}")
    };
    let mut host = el()
        .key(host_key)
        .w_full()
        .cursor(rune::Cursor::Pointer)
        .on_press_tx(move |s: &mut App, tx| s.board_click(id, false, false, tx))
        .on_double_press_tx(move |s: &mut App, tx| s.board_click(id, false, true, tx))
        .on_secondary_press(move |s: &mut App, at, tx| s.board_card_menu(id, Some((at.x, at.y)), tx))
        .on_drag(move |s: &mut App, d: &mut Drag, tx: &mut Tx| s.board_card_drag(id, d, tx))
        .child(card);
    if top_level {
        host = host.px(space::PX_4);
    }
    host
}

/// Renders a task card's inner content: inline-run label in the note's chosen font at
/// `round(B × 0.94)` (dimmed with strikethrough when done; capped to 3 lines with a soft bottom
/// fade, switching to a temporary in-card scroll viewport when Find matches text in an overflowing
/// card), plus the folding handle, colored subtask progress dots (or `done/total` past 5), and
/// subtle details mark.
fn card_body(rc: &RenderCtx, card_data: &Card, col_branch: usize, is_expanded: bool, interactive: bool, depth: usize) -> El {
    let c = &rc.cx.look.c;
    let b = rc.cx.look.b;
    let t = rc.t;
    let i = card_data.node;
    let n = &t.nodes[i];
    let id = n.id;
    let hover_anim = rc.hover_anim();
    let card_surf = c.on_page(c.card);

    let st = card_text_style(b, rc.cx.look.family);
    let checked = board::task_state(t, i) == Some(Task::Done);
    let ink = if checked { c.dim } else { c.text };
    let mut rich = ui_map::label(rc.cx, n, st, ink);
    if let Some(f) = rc.find {
        rich.marks = find_marks(c, &rich.text, f, i);
    }
    let text_len = rich.text.len();
    let inner_w = (rc.card_inner_w - depth as f32 * space::PX_12).max(60.0);
    let anywhere = rune::text::RichLayoutOptions::new().wrap_anywhere();
    let full_h = if rich.text.is_empty() {
        st.line_height
    } else {
        rune::text::measure_with(&rich.text, &rich.spans, st, Some(inner_w), anywhere).1.max(st.line_height)
    };
    let max_label_h = (st.line_height * CARD_MAX_LINES).ceil();
    let overflows = full_h > max_label_h + 1.0;
    let has_find_hit = !rich.marks.is_empty();

    // When this overflowing card holds the current Find match, precompute the exact y-offset so
    // the temporary 3-line search viewport scrolls right to the matched line.
    let cur_scroll_target = if overflows && has_find_hit && interactive
        && let Some(f) = rc.find
        && let Some(cur) = f.cur.filter(|h| h.node == i && h.pid.is_none())
        && let Some(r) = crate::writer_app::find_in(&rich.text, f.q).get(cur.k)
    {
        let end = r.end.min(rich.text.len());
        let pre_spans: Vec<rune::Span> = rich
            .spans
            .iter()
            .filter_map(|sp| {
                let s = sp.start as usize;
                let e = (sp.end as usize).min(end);
                (s < e).then(|| rune::Span { start: s as u32, end: e as u32, ..*sp })
            })
            .collect();
        let pre_h = if end == 0 {
            st.line_height
        } else {
            rune::text::measure_with(&rich.text[..end], &pre_spans, st, Some(inner_w), anywhere).1.max(st.line_height)
        };
        let target_y = (pre_h - st.line_height * 2.0).clamp(0.0, (full_h - max_label_h).max(0.0));
        Some((cur.k, f.q.to_string(), target_y))
    } else {
        None
    };

    let mut label_el = rich.el(st, ink, None).focusable(false).wrap_anywhere().w_full().min_w(0.0);
    if checked && text_len > 0 {
        label_el = label_el.strike(0, text_len, Some(c.dim));
    }

    let label_box = if !overflows {
        label_el
    } else if has_find_hit && interactive {
        let mut sc = col()
            .key(format!("board-card-scroll:{id}"))
            .w_full()
            .h(max_label_h)
            .scroll(ScrollSpec { stick_bottom: false })
            .scroll_fade(rune::ScrollFade::strength(st.line_height * 0.9).full_at(0.15).linear())
            .child(label_el);
        if let Some((mk, mq, ty)) = cur_scroll_target {
            sc = sc.on_layout_tx(move |s: &mut App, _, tx| s.board_card_find_scroll_laid_out(id, mk, &mq, ty, tx));
        }
        sc
    } else {
        let fade = el()
            .key(format!("board-card-fade:{id}"))
            .pin(Some(0.0), None, Some(0.0), Some(0.0))
            .h((st.line_height * 1.05).ceil())
            .linear_gradient(std::f32::consts::PI, [(0.0, card_surf.alpha(0.0)), (1.0, card_surf)])
            .inert();
        el().key(format!("board-card-clip:{id}"))
            .w_full()
            .h(max_label_h)
            .clip_soft(0.0)
            .child(label_el)
            .child(fade)
    };

    let has_subs = !card_data.subtasks.is_empty();
    if !has_subs && !card_data.has_body {
        return label_box;
    }

    let dot_col = Roles::readable_on(ui_map::branch_color(c, col_branch), card_surf, 3.1);
    let mut meta_row = row().key(format!("board-meta:{id}")).w_full().gap(space::PX_6).center_y();

    if has_subs {
        let fold_tip = if is_expanded { "Fold subtasks" } else { "Unfold subtasks" };
        let chev = icon(&icons::CHEVRON_RIGHT, 10.0)
            .color(dot_col)
            .rotate(if is_expanded { std::f32::consts::FRAC_PI_2 } else { 0.0 })
            .rotate_motion(rc.glide_spring());
        let mut handle = row()
            .key(format!("board-fold:{id}"))
            .size(size::CONTROL_BAR, size::CONTROL_BAR)
            .ml(-space::PX_6)
            .radius(radius::INNER)
            .center()
            .role("button")
            .label(if is_expanded { "Fold subtasks" } else { "Unfold subtasks" })
            .help(fold_tip)
            .child(chev);
        if interactive {
            handle = FocusRing::Tight.apply(
                handle
                    .cursor(rune::Cursor::Pointer)
                    .hover(dot_col.alpha(0.16))
                    .hover_motion(hover_anim, hover_anim)
                    .on_press_tx(move |s: &mut App, tx| s.board_toggle_fold(id, tx)),
                rc.v.p,
            );
        }
        meta_row = meta_row.child(handle);

        let dots_states = card_data.subtask_dots(t);
        let dots_wrap = subtask_progress(&dots_states, dot_col, c.faint, format!("board-dots:{id}"))
            .grow(1.0)
            .min_w(0.0);
        meta_row = meta_row.child(dots_wrap);
    } else {
        meta_row = meta_row.child(el().grow(1.0));
    }

    if card_data.has_body {
        meta_row = meta_row.child(
            el().key(format!("board-body-mark:{id}"))
                .help("Has details · click card to preview")
                .child(icon(&icons::FILE_TEXT, 11.0).color(c.dim)),
        );
    }

    col()
        .w_full()
        .gap(space::PX_4)
        .child(label_box)
        .child(meta_row)
}
