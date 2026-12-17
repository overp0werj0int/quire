//! Board mode view (`docs/reader-writer/behavior/board.md`, decision 0015):
//! heading columns of task cards with recursive subtask folding, colored subtask progress dots,
//! tilted drag/settle overlays, and Map-grade polish and animations, composed strictly from
//! `ui/tokens.rs`, `ui/styles.rs`, `ui/components/`, and the reader's inline runs.

use std::collections::HashSet;

use rune::{Anim, Drag, El, ScrollSpec, Spring, SpringPair, TextHighlight, Transition, Tx, col, el, icon, row, text};

mod column;
mod drag;
mod header;
mod radial;
mod swimlanes;
mod tags;

use column::{column_el, new_column_el, rail_el};
use drag::{col_slot_el, col_slot_space_el, hold_overlay, slot_el};
use header::board_header_el;
use swimlanes::{SwimlaneDrag, SwimlaneMetrics, swimlanes_board_row};
use tags::board_controls_el;
pub(super) use tags::tags_menu;

use super::components::{
    BarAction, Button, EmptyState, Highlight, ProgressRailSize, checkbox_box, popup_frame,
    TagBadge, progress_summary, subtask_progress, tag_badge,
};
use super::icons;
use super::map as ui_map;
use super::preview::{Cx, Look, look_ui_at};
use super::tokens::{Elevation, motion, radius, size, space};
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
pub(super) const COL_PAD: f32 = crate::page::BOARD_COL_PAD;
/// Gap between cards inside a column (BRD-010).
pub(super) const CARD_GAP: f32 = space::GAP_CONTROL;
/// Card padding: 10 px top/bottom, 12 px left/right (BRD-010).
pub(super) const CARD_PY: f32 = space::PX_10;
pub(super) const CARD_PX: f32 = space::PX_12;
/// Maximum visible lines on a board card before clipping with triple dots (scrollable on Find).
pub(super) const CARD_MAX_LINES: f32 = 3.0;
/// Branch bar in column header: 3 × 14 px (BRD-009).
pub(super) const BAR_W: f32 = 3.0;
pub(super) const BAR_H: f32 = 14.0;
/// Scroll-edge fade height inside columns (matching Edit Sheet / panels).
pub(super) const COL_FADE: f32 = space::SCROLL_FADE_PANEL;
/// Subtle scale boost on a lifted card, matching Map mode's glass lift.
pub(super) const LIFT_SCALE: f32 = 1.02;

/// Card label style: Inter Variable scaled with `B` at `round(B × 0.94)` with tight
/// `1.35` leading, Linear tracking, and OpenType features.
pub(super) fn card_text_style(b: f32, _prose: rune::Family) -> rune::TextStyle {
    let sz = page::r(b * 0.94);
    styles::ui(sz, styles::weight::REGULAR, page::line(sz, 1.35))
}

/// A card's title on the board: regular weight (`400`) matching the label style so dense boards
/// stay calm; bodies separate via `c.dim` and Card Mini Windows keep their own bold heading.
pub(super) fn card_title_style(b: f32) -> rune::TextStyle {
    let sz = page::r(b * 0.94);
    styles::ui(sz, styles::weight::REGULAR, page::line(sz, 1.35))
}

/// Lines a card's body shows before clipping with triple dots.
pub(super) const CARD_BODY_LINES: f32 = 2.0;

/// Board's UI look at `width` (Inter Variable), with `dim` and `faint` lifted to readable contrast
/// as Map does.
fn board_look(v: V, width: f32) -> Look {
    let mut look = look_ui_at(v, width);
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

/// Active Board Find query, compiled matcher, and current match, for painting match highlights (BRD-030).
#[derive(Clone, Copy)]
pub(super) struct BoardFind<'a> {
    q: &'a str,
    matcher: &'a std::rc::Rc<crate::md::FindMatcher>,
    cur: Option<crate::map_find::Hit>,
}

pub(super) fn find_marks(c: &Roles, text: &str, f: BoardFind, node: usize) -> Vec<TextHighlight> {
    find_marks_from(c, text, f, node, 0)
}

/// `find_marks` for a later piece of a node's text whose first match is the node's `k0`th.
pub(super) fn find_marks_from(c: &Roles, text: &str, f: BoardFind, node: usize, k0: usize) -> Vec<TextHighlight> {
    let cur_k = f.cur.filter(|h| h.node == node && h.pid.is_none()).map(|h| h.k);
    f.matcher
        .find_ranges(text)
        .into_iter()
        .enumerate()
        .filter(|(_, r)| !r.is_empty())
        .map(|(k, r)| {
            if Some(k0 + k) == cur_k {
                TextHighlight::new(r, c.find_current).color(c.find_current_text).key(crate::reader::FIND_CUR)
            } else {
                TextHighlight::new(r, c.find)
            }
        })
        .collect()
}

/// The spring rows and slots glide on, none under reduced motion.
fn glide_spring(reduced: bool) -> Spring {
    if reduced { Spring::NONE } else { motion::layout_glide_spring() }
}

/// A drop slot's fade in and out, none under reduced motion.
fn slot_transition(reduced: bool) -> Transition {
    if reduced {
        Transition::none()
    } else {
        let s = motion::modal_spring();
        Transition::opacity().springs(SpringPair::new(s, s))
    }
}

/// Shared rendering parameters threaded down column and recursive card builders.
pub(super) struct RenderCtx<'a> {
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
        motion::hover_fade()
    }

    fn glide_spring(&self) -> Spring {
        glide_spring(self.reduced)
    }

    fn slot_transition(&self) -> Transition {
        slot_transition(self.reduced)
    }

    fn sub_transition(&self) -> Transition {
        motion::slide_reversible(motion::Travel::Down, self.glide_spring(), true)
    }

    /// Whether column `id`'s host is gliding between rail and open column, when it clips to its
    /// gliding frame (`BoardState::fold_glide`).
    fn fold_gliding(&self, id: NodeId) -> bool {
        self.v.s.board.fold_glide.as_ref().is_some_and(|(ids, _)| ids.contains(&id))
    }
}

/// Builds a live Board view for any note inside an explicit viewport `spec.size` with
/// non-clashing element keys (`spec.id`). Supports all three real Board layouts (`Columns`,
/// `Dither`, `Amoeba`) using the exact same `board::Board`, `board_look`, `Cx::map`, card face,
/// task checkboxes, subtask progress, and radial geometry as the primary Board view.
pub(super) fn board_in(v: V, spec: &crate::note_view::NoteViewSpec) -> El {
    let s = v.s;
    let note_src = s.note_text_for(&spec.note);
    let layout = spec.board_layout(note_src);
    let b = s.settings().size as f32;
    let col_w = page::r(b * 18.0).min((spec.size[0] - 24.0).max(160.0));
    let col_gap = page::r(b * 10.0 / 14.0);
    let outer_pad = page::r(b * 12.0 / 14.0);
    let card_inner_w = (col_w - 2.0 * COL_PAD - 2.0 * CARD_PX - 2.0).max(60.0);
    let look = board_look(v, card_inner_w);
    let cx = Cx::map(v, &look, None).with_note(&spec.note);
    let c = &look.c;
    let (t, model) = s.board_model_for(&spec.note);

    if model.has_headings()
        && let Some(kind) = crate::board_radial::RadialKind::from_layout(layout)
    {
        return radial::radial_board_in(v, spec, &look, &t, &model, kind);
    }

    let (expanded, folded_cols) = s.note_views.with_instance(&spec.id, |st| {
        (st.board_expanded.clone(), st.board_folded_cols.clone())
    });

    if !model.has_headings() {
        return el()
            .key(spec.id.key("board-canvas"))
            .w_full()
            .h_full()
            .fill(c.bg)
            .center()
            .child(
                EmptyState::new(v.p, spec.id.key("board-empty"), "No columns yet")
                    .subtitle("Add ## headings to create columns.")
                    .el(),
            );
    }

    let header_el = model.header.map(|h_idx| {
        let title = t.nodes[h_idx].label.trim();
        let h_st = styles::ui(page::r(b * 1.15), styles::weight::SEMIBOLD, page::line(page::r(b * 1.15), 1.3));
        let (done, total) = model.stats(&t);
        row()
            .key(spec.id.key("board-header"))
            .w_full()
            .px(outer_pad)
            .pt(outer_pad)
            .pb(space::PX_4)
            .items_center()
            .gap(space::GAP_CONTROL)
            .child(text(title.to_string()).font(h_st).color(c.strong).truncate().shrink().min_w(0.0))
            .children((total > 0).then(|| {
                progress_summary(
                    v.p,
                    spec.id.key("board-progress"),
                    done,
                    total,
                    c.dim,
                    ProgressRailSize::Md,
                    format!("{done} of {total} done"),
                )
            }))
    });

    let mut cols_row = row()
        .key(spec.id.key("board-row"))
        .items_start()
        .gap(col_gap)
        .pt(if header_el.is_some() { space::PX_8 } else { outer_pad })
        .pb(outer_pad)
        .px(outer_pad)
        .h_full();

    for col_data in &model.columns {
        let key_id = col_data.key_id(&t);
        let col_branch = t.nodes[col_data.heading].branch;
        let col_accent = ui_map::branch_color(c, col_branch);
        let col_title = t.nodes[col_data.heading].label.trim();
        let is_folded = folded_cols.contains(&key_id);
        let vid_fold = spec.id.clone();

        if is_folded {
            let mut rail = col()
                .key(spec.id.key(&format!("board-rail:{key_id}")))
                .w(36.0)
                .h_full()
                .py(COL_PAD)
                .items_center()
                .gap(space::PX_6)
                .radius(radius::COLUMN)
                .fill(c.on_page(c.panel))
                .border(1.0, c.hairline)
                .child(super::components::branch_bar(col_accent, BAR_H))
                .child(
                    text(format!("{}", col_data.cards.len()))
                        .font(styles::ui(11.0, styles::weight::MEDIUM, 14.0))
                        .color(c.dim),
                );
            if spec.interactive {
                rail = rail
                    .cursor(rune::Cursor::Pointer)
                    .on_press(move |s: &mut App| s.board_toggle_col_fold_in(&vid_fold, key_id));
            }
            cols_row = cols_row.child(rail);
            continue;
        }

        let mut head = row()
            .key(spec.id.key(&format!("board-head:{key_id}")))
            .w_full()
            .px(space::PX_4)
            .py(space::PX_4)
            .items_center()
            .gap(space::PX_6)
            .child(super::components::branch_bar(col_accent, BAR_H))
            .child(
                text(col_title.to_string())
                    .font(styles::ui(page::r(b * 0.92), styles::weight::SEMIBOLD, page::line(page::r(b * 0.92), 1.3)))
                    .color(c.strong)
                    .truncate()
                    .grow(1.0)
                    .shrink()
                    .min_w(0.0),
            )
            .child(
                text(format!("{}", col_data.cards.len()))
                    .font(styles::ui(11.0, styles::weight::MEDIUM, 14.0))
                    .color(c.faint),
            );
        if spec.interactive {
            head = head
                .cursor(rune::Cursor::Pointer)
                .on_double_press(move |s: &mut App| s.board_toggle_col_fold_in(&vid_fold, key_id));
        }

        let mut cards_stack = col()
            .key(spec.id.key(&format!("board-cards:{key_id}")))
            .w_full()
            .px(space::PX_4)
            .gap(CARD_GAP)
            .pt(space::PX_6)
            .pb(space::PX_8);

        for card_data in &col_data.cards {
            cards_stack = cards_stack.child(board_in_card(
                v,
                spec,
                &cx,
                &t,
                card_data,
                col_accent,
                &expanded,
                card_inner_w,
            ));
        }

        let body_scroll = if spec.interactive {
            el().key(spec.id.key(&format!("board-col-scroll:{key_id}")))
                .w_full()
                .grow(1.0)
                .shrink()
                .min_h(0.0)
                .scroll(ScrollSpec { stick_bottom: false })
                .child(cards_stack)
        } else {
            el().key(spec.id.key(&format!("board-col-clip:{key_id}")))
                .w_full()
                .grow(1.0)
                .shrink()
                .min_h(0.0)
                .clip_rounded(0.0)
                .child(cards_stack)
        };

        let col_box = col()
            .key(spec.id.key(&format!("board-col:{key_id}")))
            .w(col_w)
            .h_full()
            .px(COL_PAD)
            .py(COL_PAD)
            .radius(radius::COLUMN)
            .fill(c.on_page(c.panel))
            .border(1.0, c.hairline)
            .child(head)
            .child(body_scroll);

        cols_row = cols_row.child(col_box);
    }

    let scroll = if spec.interactive {
        el().key(spec.id.key("board-scroll"))
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .min_h(0.0)
            .w_full()
            .h_full()
            .scroll_x()
            .child(cols_row)
    } else {
        el().key(spec.id.key("board-clip"))
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .min_h(0.0)
            .w_full()
            .h_full()
            .clip_rounded(0.0)
            .child(cols_row)
    };

    col()
        .key(spec.id.key("board-canvas"))
        .w_full()
        .h_full()
        .min_w(0.0)
        .min_h(0.0)
        .fill(c.bg)
        .clip_rounded(0.0)
        .children(header_el)
        .child(scroll)
}

#[allow(clippy::too_many_arguments)]
fn board_in_card(
    v: V,
    spec: &crate::note_view::NoteViewSpec,
    cx: &Cx,
    t: &Tree,
    card_data: &Card,
    col_accent: rune::Color,
    expanded: &HashSet<NodeId>,
    card_inner_w: f32,
) -> El {
    let c = &cx.look.c;
    let b = cx.look.b;
    let node = &t.nodes[card_data.node];
    let cid = node.id;
    let face = board::card_face(t, card_data);
    let title_st = card_title_style(b);
    let task = board::task_state(t, card_data.node);
    let done = task == Some(Task::Done);
    let title_color = if done { c.dim } else { c.strong };
    let title_plain: String = face.title.iter().map(|r| r.t.as_str()).collect();
    let title_str = if title_plain.trim().is_empty() {
        node.label.trim().to_string()
    } else {
        title_plain
    };
    let title_len = title_str.len();

    let mut top = row().w_full().items_start().gap(space::PX_6);
    if task.is_some() {
        let chk = checkbox_box(v.p, done);
        if spec.interactive && !node.own.is_empty() {
            let note_rel = spec.note.clone();
            let ln = node.own.start;
            top = top.child(
                el().key(spec.id.key(&format!("board-chk:{cid}")))
                    .pt(2.0)
                    .cursor(rune::Cursor::Pointer)
                    .on_press(move |s: &mut App| s.toggle_task_in(&note_rel, ln, !done))
                    .child(chk),
            );
        } else {
            top = top.child(el().pt(2.0).child(chk));
        }
    }
    let mut title_el = text(title_str)
        .font(title_st)
        .color(title_color)
        .wrap()
        .grow(1.0)
        .shrink()
        .min_w(0.0);
    if done && title_len > 0 {
        title_el = title_el.strike(0, title_len, Some(title_color));
    }
    top = top.child(title_el);

    let mut card_col = col()
        .key(spec.id.key(&format!("board-card:{cid}")))
        .w_full()
        .px(CARD_PX)
        .py(CARD_PY)
        .gap(space::PX_6)
        .radius(radius::CONTROL)
        .fill(c.on_page(c.card))
        .border(1.0, c.hairline)
        .child(top);

    if !face.tags.is_empty() {
        let mut tag_row = row().w_full().flex_wrap().gap(space::PX_4);
        for tg in &face.tags {
            tag_row = tag_row.child(tag_badge(v.p, tg));
        }
        card_col = card_col.child(tag_row);
    }

    if !card_data.subtasks.is_empty() {
        let dots = card_data.subtask_dots(t);
        let is_exp = expanded.contains(&cid);
        let vid_exp = spec.id.clone();
        let mut sub_row = row()
            .w_full()
            .items_center()
            .gap(space::PX_6)
            .child(subtask_progress(
                v.p,
                &dots,
                col_accent,
                c.faint,
                spec.id.key(&format!("board-sub-prog:{cid}")),
            ));
        if spec.interactive {
            sub_row = sub_row
                .cursor(rune::Cursor::Pointer)
                .on_press(move |s: &mut App| s.board_toggle_expand_in(&vid_exp, cid));
        }
        card_col = card_col.child(sub_row);
        if is_exp {
            let mut sub_col = col().w_full().pl(space::PX_12).gap(space::PX_4);
            for st_card in &card_data.subtasks {
                sub_col = sub_col.child(board_in_card(
                    v,
                    spec,
                    cx,
                    t,
                    st_card,
                    col_accent,
                    expanded,
                    (card_inner_w - 16.0).max(48.0),
                ));
            }
            card_col = card_col.child(sub_col);
        }
    }

    card_col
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
    // While a draft field (a new column or card) has the keyboard nothing shows as selected:
    // no glass, and no selected card without its border.
    let drafting = s.board.new_column.is_some() || s.board_composer_col().is_some();
    let sel = s.board_selected().filter(|_| !drafting);
    let filters = s.board_filters();
    let ordered_tags = s.board_ordered_tags(&t, &model);
    let swimlanes_on = s.board_swimlanes();
    let matcher = s.find_matcher().ok().flatten();
    let find = s.find_query().zip(matcher.as_ref()).map(|(q, m)| BoardFind {
        q,
        matcher: m,
        cur: s.board_hits().get(s.reader.find.cur).copied(),
    });
    let hold = &s.board.hold;
    let holding = hold.active();
    let held_card = hold.held_card();
    let settling_card = hold.settling_card();
    let held_col = hold.held_column();
    let settling_col = hold.settling_column();
    let slot = hold.slot();
    let target_lane = hold.target_lane().cloned();
    let col_drag_slot = hold.col_slot();
    // The held item's size: a card slot is as tall as the card, a column slot as wide and tall
    // as the column or rail.
    let [slot_w, slot_h] = match hold {
        Hold::Held { size, .. } => *size,
        _ => [col_w, 40.0],
    };
    let reduced = crate::motion::reduced();
    let rc = RenderCtx {
        v,
        cx: &cx,
        t: &t,
        expanded,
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

    if model.has_headings()
        && let Some(kind) = crate::board_radial::RadialKind::from_layout(s.board_layout())
    {
        return radial::radial_board(&rc, &doc, &model, kind);
    }

    let header_el = board_header_el(&rc, &doc, &model, col_w, col_gap, outer_pad);
    let top_pad = if header_el.is_some() { space::PX_8 } else { outer_pad };
    let lanes = swimlanes_on
        .then(|| model.swimlanes(&t, filters, &ordered_tags))
        .filter(|l| !l.is_empty());

    let cols_row = if let Some(ref lanes) = lanes {
        let folded_lanes = s.board_folded_lanes_ref();
        swimlanes_board_row(
            &rc,
            &model,
            lanes,
            folded_cols,
            folded_lanes,
            SwimlaneDrag { held_col, settling_col, col_drag_slot, slot_w },
            SwimlaneMetrics { col_w, col_gap, outer_pad, top_pad },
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

        // Every column keeps its place in the row: a folded one as its rail (BRD-033).
        let mut col_slot_placed = false;
        let mut heading_k = 0usize;
        for (ci, col_data) in model.columns.iter().enumerate() {
            let hid = col_data.key_id(&t);
            if held_col == Some(hid) {
                cols_row = cols_row.child(held_col_host(hid));
                continue;
            }
            if s.board.hold.stacked_column(hid) {
                continue;
            }
            if col_drag_slot == Some(heading_k) {
                cols_row = cols_row.child(col_slot_space_el(slot_w, slot_h));
                col_slot_placed = true;
            }
            heading_k += 1;
            let col_settling = settling_col == Some(hid);
            cols_row = cols_row.child(if folded_cols.contains(&hid) {
                rail_el(&rc, ci, col_data, col_settling, None)
            } else {
                column_el(&rc, ci, col_data, col_w, top_pad, col_settling)
            });
        }
        if col_drag_slot.is_some() && !col_slot_placed {
            cols_row = cols_row.child(col_slot_space_el(slot_w, slot_h));
        }

        if let Some(nc) = &s.board.new_column {
            cols_row = cols_row.child(new_column_el(&rc, model.columns.len(), col_w, &nc.edit));
        } else if !model.has_headings() {
            cols_row = cols_row.child(empty_board(v));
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
    let cols_row = match s.board.row_hold {
        Some(h) => cols_row.min_w(h.w),
        None => cols_row,
    };

    // Single persistent sliding glass selection outline (`components::SelectionGlass`), mounted
    // once on `board-canvas` so it glides smoothly in both directions across cards, headers and
    // rails without ever remounting or sliding from origin. Horizontal board scroll and vertical
    // column scroll update `sel_scroll_offset` live on the GPU with zero view commits.
    let sel_rim = if !holding
        && let Some(sid) = sel
        && settling_card != Some(sid)
        && settling_col != Some(sid)
        && let Some((glass_r, glass_rad, anchor, alpha)) = selection_glass_rect(s, sid, folded_cols, reduced)
    {
        s.board.sel_col_anchor.set(anchor);
        s.board.sel_scroll_opacity.set(alpha);
        let lit = if s.layer().is_none() { 1.0 } else { 0.6 };
        Some(
            Highlight::spatial("board", v.p, c, glass_r)
                .keys("board-glass", "board-selection")
                .radius(glass_rad)
                .lit(lit)
                .rim_el()
                .live_offset(&s.board.sel_scroll_offset)
                .live_opacity(&s.board.sel_scroll_opacity),
        )
    } else {
        s.board.sel_scroll_offset.set([0.0, 0.0]);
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
    // Wrapped as one composite Tab stop (`board-columns`): Tab enters the columns, arrows walk
    // columns, rails and cards, and Tab leaves for the outline.
    let scroll = super::focus::stop(el())
        .key("board-columns")
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .min_h(0.0)
        .w_full()
        .focusable(true)
        .no_focus_ring()
        .role("group")
        .label("Kanban columns")
        .on_focus_change(|s: &mut App, focused, tx| {
            if focused {
                s.board_focus_columns(tx);
            } else {
                tx.live_only();
            }
        })
        .on_key(|s: &mut App, ev: &rune::KeyEvent, tx| s.board_columns_key(ev, tx))
        .child(
            el().key("board-scroll")
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .min_h(0.0)
                .w_full()
                .h_full()
                .scroll_x()
                .scroll_margin(outer_pad + COL_PAD)
                .on_layout_tx(|s: &mut App, r, tx| s.board_scroll_view_laid_out(r, tx))
                .on_scroll_offset({
                    let sx = s.board.scroll_x.clone();
                    let col_map = s.board.col_scroll.clone();
                    let anchor = s.board.sel_col_anchor.clone();
                    let sel_off = s.board.sel_scroll_offset.clone();
                    let sel_vis = s.board.sel_scroll_opacity.clone();
                    move |at| {
                        let off_x = at.offset[0];
                        sx.set(off_x);
                        if let Some(a) = anchor.get() {
                            let dx = a.base_offset_x - (off_x - a.base_scroll_x);
                            let dy = a.col_id.map_or(0.0, |cid| {
                                let cur_y = col_map.borrow().get(&cid).copied().unwrap_or(a.base_scroll);
                                -(cur_y - a.base_scroll)
                            });
                            sel_off.set([dx, a.base_offset_y + dy]);
                            if a.col_id.is_some() {
                                sel_vis.set(sel_card_alpha(a.vis_top + dy, a.card_h, a.col_h));
                            }
                        }
                    }
                })
                .child(cols_row),
        );

    let overlay = hold_overlay(&rc, &model, hold);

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
        .role("region")
        .label("Board")
        .on_layout_tx(|s: &mut App, r, tx| s.board_view_laid_out(r, tx))
        .on_drag(|s: &mut App, d: &mut Drag, tx: &mut Tx| s.board_pan_drag(d, tx))
        .children(header_el)
        .child(scroll)
        .child(sel_layer);
    if let Some(bar) = board_multi_bar(&rc, &model) {
        canvas = canvas.child(bar);
    }
    canvas
        .children(overlay)
        .children(super::editor::ac_popover_for(v, crate::writer::AcTarget::BoardComposer, None))
}

/// Floating bottom-center batch selection pill (`board-multi-bar`, decision 0016) shown whenever
/// 1+ cards or columns are explicitly selected (`!multi_sel.is_empty()`).
fn board_multi_bar(rc: &RenderCtx, model: &board::Board) -> Option<El> {
    if rc.holding || rc.v.s.board.multi_sel.is_empty() {
        return None;
    }
    let s = rc.v.s;
    let p = rc.v.p;
    let cards = s.board_selected_cards(rc.t, model);
    let cols = s.board_selected_columns(rc.t, model);
    let (is_cards, count) = if !cards.is_empty() {
        (true, cards.len())
    } else if !cols.is_empty() {
        (false, cols.len())
    } else {
        return None;
    };
    let summary = if is_cards {
        if count == 1 {
            "1 card selected".to_string()
        } else {
            format!("{count} cards selected")
        }
    } else if count == 1 {
        "1 column selected".to_string()
    } else {
        format!("{count} columns selected")
    };
    let keys = |id: &str| s.keymap.label(id);
    let (labelled, quiet) = if is_cards {
        (
            vec![
                BarAction::new("board-multi-move", &icons::ARROW_RIGHT, "Move", keys("board.move-to-column"), |s, tx| {
                    s.board_move_menu(tx)
                }),
                BarAction::new("board-multi-tags", &icons::TAG, "Tags", keys("board.tags"), |s, tx| {
                    s.board_open_tag_picker(tx)
                }),
                BarAction::new("board-multi-done", &icons::CHECK, "Done", keys("board.toggle-task"), |s, tx| {
                    s.board_toggle_selected_task(tx)
                }),
            ],
            vec![BarAction::quiet("board-multi-del", &icons::TRASH, "Delete cards", |s, tx| s.board_delete(tx))],
        )
    } else {
        (
            vec![
                BarAction::new("board-multi-fold", &icons::CHEVRON_DOWN, "Fold", keys("board.fold"), |s, tx| {
                    s.board_set_selected_fold(true, tx)
                }),
                BarAction::new("board-multi-unfold", &icons::CHEVRON_UP, "Unfold", keys("board.unfold"), |s, tx| {
                    s.board_set_selected_fold(false, tx)
                }),
            ],
            Vec::new(),
        )
    };
    Some(super::components::selection_bar(
        p,
        "board-multi-bar",
        summary,
        labelled,
        quiet,
        "board-multi-clear",
        |s: &mut App, _| {
            s.board_clear_multi();
        },
    ))
}

/// Opacity of a card's selection glass relative to its column's scroll viewport so it fades out
/// strictly inside `[0.0, col_h]` and stays at `1.0` on the first and last cards.
pub(super) fn sel_card_alpha(vis_top: f32, card_h: f32, col_h: f32) -> f32 {
    const EDGE_FADE: f32 = 6.0;
    let top_a = (vis_top / EDGE_FADE).clamp(0.0, 1.0);
    let bot_a = ((col_h - (vis_top + card_h)) / EDGE_FADE).clamp(0.0, 1.0);
    top_a.min(bot_a)
}

/// Computes the `board-canvas`-local rect, corner radius, scroll anchor, and current opacity for
/// the single persistent sliding selection glass around the selected card, header or rail `sid`.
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
    let [off_x, off_y] = s.board.sel_scroll_offset.get();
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
        let mut col_id = None;
        let mut base_scroll = 0.0;
        let mut col_view = None;
        if let Some(&(cid, laid_scroll)) = layout.card_scroll.get(&sid) {
            let cur_scroll = s.board.col_scroll.borrow().get(&cid).copied().unwrap_or(0.0);
            y_win -= cur_scroll - laid_scroll;
            if let Some(&cv) = layout.col_views.get(&cid) {
                col_id = Some(cid);
                base_scroll = cur_scroll;
                col_view = Some(cv);
            }
        }
        let (mut rect, k) = Highlight::scaled_rect([x, y_win - view[1], r[2], r[3]], reduced);
        let (vis_top, col_h, alpha) = if let Some(cv) = col_view {
            let vt = (rect[1] + view[1]) - cv[1];
            (vt, cv[3], sel_card_alpha(vt, rect[3], cv[3]))
        } else {
            (0.0, 0.0, 1.0)
        };
        let sel_h = rect[3];
        let rad = (radius::FIELD * k).min(sel_h * 0.5);
        rect[0] -= off_x;
        rect[1] -= off_y;
        let anchor = crate::board_app::SelColAnchor {
            base_offset_x: off_x,
            base_offset_y: off_y,
            base_scroll_x: cur_sx,
            col_id,
            base_scroll,
            vis_top,
            card_h: sel_h,
            col_h,
        };
        return Some((rect, rad, Some(anchor), alpha));
    }
    if let Some(&rel) = layout.head_rel.get(&sid) {
        let x = (sv_x - view[0]) + rel[0] - cur_sx;
        let y = (layout.row_origin[1] - view[1]) + rel[1];
        let (mut rect, k) = Highlight::scaled_rect([x, y, rel[2], rel[3]], reduced);
        // A rail is its whole column, so the outline takes the column's corners.
        let corner = if folded_cols.contains(&sid) { radius::COLUMN } else { radius::FIELD };
        let rad = (corner * k).min(rect[3] * 0.5).min(rect[2] * 0.5);
        rect[0] -= off_x;
        rect[1] -= off_y;
        let anchor = crate::board_app::SelColAnchor {
            base_offset_x: off_x,
            base_offset_y: off_y,
            base_scroll_x: cur_sx,
            col_id: None,
            base_scroll: 0.0,
            vis_top: 0.0,
            card_h: 0.0,
            col_h: 0.0,
        };
        return Some((rect, rad, Some(anchor), 1.0));
    }
    None
}

/// The board of a kanban note with no columns yet (BRD-006): an `EmptyState` whose one action
/// starts the first column, after which the new-card composer takes over (BRD-032).
fn empty_board(v: V) -> El {
    let p = v.p;
    let mut empty = EmptyState::new(p, "board-empty", "No columns yet")
        .icon(&icons::KANBAN)
        .subtitle("Each heading is a column. Each task under it is a card.");
    if v.s.board_editable() {
        empty = empty.action(
            Button::primary(p, "board-empty-add", "Add a column")
                .leading(icon(&icons::PLUS, 13.0).color(p.on_acc))
                .focus_stop()
                .on_press(|s: &mut App, tx| s.board_start_add_column(tx)),
        );
    }
    col().grow(1.0).h_full().center().child(empty.el().max_w(380.0))
}


/// Keeps a held column header's drag host alive out of flow so Rune retains drag capture while
/// the column's original slot collapses.
pub(super) fn held_col_host(hid: NodeId) -> El {
    el().key(format!("board-col-host:{hid}"))
        .pin(Some(0.0), Some(0.0), None, None)
        .size(0.0, 0.0)
        .child(
            el().key(format!("board-head-host:{hid}"))
                .size(0.0, 0.0)
                .on_drag(move |s: &mut App, d: &mut Drag, tx: &mut Tx| s.board_col_drag(hid, d, tx)),
        )
}

/// Attaches the vertical scroll offset listener that keeps `board-selection` synced to its
/// column or swimlanes container with zero view commits.
pub(super) fn bind_col_scroll(e: El, rc: &RenderCtx, scroll_id: u64) -> El {
    let map = rc.v.s.board.col_scroll.clone();
    let sx = rc.v.s.board.scroll_x.clone();
    let anchor = rc.v.s.board.sel_col_anchor.clone();
    let sel_off = rc.v.s.board.sel_scroll_offset.clone();
    let sel_vis = rc.v.s.board.sel_scroll_opacity.clone();
    e.on_scroll_offset(move |at| {
        let off = at.offset[1];
        map.borrow_mut().insert(scroll_id, off);
        if let Some(a) = anchor.get()
            && a.col_id == Some(scroll_id)
        {
            let dx = a.base_offset_x - (sx.get() - a.base_scroll_x);
            let dy = -(off - a.base_scroll);
            sel_off.set([dx, a.base_offset_y + dy]);
            sel_vis.set(sel_card_alpha(a.vis_top + dy, a.card_h, a.col_h));
        }
    })
}

pub(in crate::ui) fn layout_schematic(p: &'static crate::theme::Pal, l: board::Layout) -> El {
    let key = (l, std::ptr::from_ref(p) as usize);
    rune::memo(format!("board-layout-thumb:{}", l.word()), key, move || {
        use rune::{LineCap, Shape};
        let c = Roles::new(p);
        let [pw, ph] = super::layouts::THUMB;
        let accent = Roles::readable_on(c.accent, c.sunken, 3.1);
        let ink = c.strong;
        let muted = c.dim;
        let panel = c.on_page(c.panel);
        let mut shape = Shape::new();
        match l {
            board::Layout::Columns => {
                let col_w = 24.0;
                let gap = 6.0;
                let x0 = (pw - (3.0 * col_w + 2.0 * gap)) * 0.5;
                let heights = [48.0, 36.0, 44.0];
                let card_counts = [3usize, 2, 2];
                for i in 0..3 {
                    let cx = x0 + i as f32 * (col_w + gap);
                    let cy = 9.0;
                    shape = shape.rounded_rect([cx, cy, col_w, heights[i]], 4.0, panel);
                    shape = shape.rounded_rect([cx + 4.0, cy + 4.0, 12.0, 3.0], 1.5, ink);
                    for j in 0..card_counts[i] {
                        let card_y = cy + 11.0 + j as f32 * 11.0;
                        let fill = if i == 1 && j == 0 { accent } else { muted.alpha(0.55) };
                        shape = shape.rounded_rect([cx + 3.0, card_y, col_w - 6.0, 8.0], 2.0, fill);
                    }
                }
            }
            board::Layout::Dither => {
                let spec = crate::board_radial::RadialSpec::new(crate::board_radial::RadialKind::Dither, 4, 5);
                let scale = (ph - 12.0) / (spec.rings[0] * 2.0);
                let map_pt = |[x, y]: [f32; 2]| [pw * 0.5 + (x - spec.cx) * scale, ph * 0.5 + (y - spec.cy) * scale];
                for (r_idx, &r) in spec.rings.iter().take(4).enumerate() {
                    let rv = r * scale;
                    let segs = (24 - r_idx * 4).max(10);
                    let col_ink = if r_idx == 0 { ink.alpha(0.75) } else { muted.alpha(0.65) };
                    for k in 0..segs {
                        let a0 = (k as f32 / segs as f32) * std::f32::consts::TAU;
                        let a1 = ((k as f32 + 0.45) / segs as f32) * std::f32::consts::TAU;
                        shape = shape.line(
                            [pw * 0.5 + rv * a0.cos(), ph * 0.5 + rv * a0.sin()],
                            [pw * 0.5 + rv * a1.cos(), ph * 0.5 + rv * a1.sin()],
                            1.1,
                            LineCap::Butt,
                            col_ink,
                        );
                    }
                }
                for (a, b) in spec.spokes() {
                    shape = shape.line(map_pt(a), map_pt(b), 0.9, LineCap::Butt, muted.alpha(0.5));
                }
                let core: Vec<[f32; 2]> = spec.ring_contour(4, 24).into_iter().map(map_pt).collect();
                shape = shape.fill(core, ink);
                for (idx, (ring, sec)) in [(0, 0), (0, 2), (1, 1), (1, 4), (2, 3)].into_iter().enumerate() {
                    let pt = map_pt(spec.slot_pos(ring, sec, 0, 1));
                    let fill = if idx == 2 { accent } else { ink };
                    shape = shape.rect([pt[0] - 4.0, pt[1] - 2.0, 8.0, 4.0], fill);
                }
            }
            board::Layout::Amoeba => {
                let spec = crate::board_radial::RadialSpec::new(crate::board_radial::RadialKind::Amoeba, 4, 5);
                let scale = (ph - 12.0) / (spec.rings[0] * 2.25);
                let map_pt = |[x, y]: [f32; 2]| [pw * 0.5 + (x - spec.cx) * scale, ph * 0.5 + (y - spec.cy) * scale];
                for r_idx in 0..4 {
                    let contour: Vec<[f32; 2]> = spec.ring_contour(r_idx, 32).into_iter().map(map_pt).collect();
                    let dot_ink = if r_idx == 0 { ink.alpha(0.8) } else { muted.alpha(0.7) };
                    for pt in contour {
                        shape = shape.line(pt, [pt[0] + 0.01, pt[1]], 1.4, LineCap::Round, dot_ink);
                    }
                }
                for (a, b) in spec.spokes() {
                    shape = shape.line(map_pt(a), map_pt(b), 0.8, LineCap::Round, muted.alpha(0.45));
                }
                let core: Vec<[f32; 2]> = spec.ring_contour(4, 28).into_iter().map(map_pt).collect();
                shape = shape.fill(core, accent);
                for (ring, sec) in [(0, 0), (0, 3), (1, 1), (2, 2)] {
                    let pt = map_pt(spec.slot_pos(ring, sec, 0, 1));
                    shape = shape.rounded_rect([pt[0] - 4.5, pt[1] - 2.2, 9.0, 4.4], 2.2, ink);
                }
            }
        }
        rune::canvas(shape).size(pw, ph).inert()
    })
}
