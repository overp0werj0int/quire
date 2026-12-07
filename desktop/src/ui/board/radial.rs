//! Radial Kanban views for Board mode (`board::Layout::Dither` and `board::Layout::Amoeba`).

use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::OnceLock;

use rune::{
    Anim, Color, Drag, El, ImageFilter, LineCap, MagnifyEvent, Pixels, PixelsWrap, PointerButton,
    ScrollSpec, Shape, Spring, Transition, Tx, WheelEvent, col, el, icon, row, text,
};

use super::column::{board_undo_row_el, composer_el, held_card_host, new_column_el};
use super::{RenderCtx, board_multi_bar, find_marks};
use crate::app::App;
use crate::blocks::{Block, Doc, Kind, Run, Task};
use crate::board::{self, Card, Swimlane};
use crate::board_app::{card_key, head_key};
use crate::board_drag::{Held, Hold, SETTLE_SECS, ease_out};
use crate::board_radial::{
    RadialKind, RadialSpec, dither_pattern_index, ref_to_view,
};
use crate::map::NodeId;
use crate::roles::Roles;
use crate::ui::components::{
    Button, Highlight, IconButton, IconButtonSize, ProgressRailSize, TagBadge, mini_bar,
    progress_summary,
};
use crate::ui::icons;
use crate::ui::styles;
use crate::ui::titlebar::BAR_H;
use crate::ui::tokens::{Zone, motion, radius, space};

const WORLD_HALF: f32 = 4096.0;

fn dither_patterns() -> &'static [Pixels; 4] {
    static PATS: OnceLock<[Pixels; 4]> = OnceLock::new();
    PATS.get_or_init(|| {
        let make = |w: u32, h: u32, blocks: &[(u32, u32)]| -> Pixels {
            let mut rgba = vec![0u8; (w * h * 4) as usize];
            for &(bx, by) in blocks {
                for dy in 0..2 {
                    for dx in 0..2 {
                        let x = (bx + dx) % w;
                        let y = (by + dy) % h;
                        let idx = ((y * w + x) * 4) as usize;
                        rgba[idx] = 255;
                        rgba[idx + 1] = 255;
                        rgba[idx + 2] = 255;
                        rgba[idx + 3] = 255;
                    }
                }
            }
            let p = Pixels::new();
            p.set(w, h, rgba);
            p
        };
        [
            make(8, 8, &[(0, 0)]),
            make(8, 8, &[(0, 0), (4, 4)]),
            make(4, 4, &[(0, 0)]),
            make(4, 4, &[(0, 0), (2, 2)]),
        ]
    })
}

#[derive(Clone, Copy)]
struct RadialPalette {
    ground: Color,
    ink: Color,
    accent: Color,
    muted: Color,
}

impl RadialPalette {
    fn from_roles(c: &Roles) -> Self {
        Self {
            ground: c.bg,
            ink: c.strong,
            accent: Roles::readable_on(c.accent, c.bg, 3.1),
            muted: c.readable_dim(),
        }
    }
}

pub(super) fn radial_board(rc: &RenderCtx, doc: &Doc, model: &board::Board, kind: RadialKind) -> El {
    let s = rc.v.s;
    let c = &rc.cx.look.c;
    let pal = RadialPalette::from_roles(c);
    let t = rc.t;
    let ordered_tags = s.board_ordered_tags(t, model);

    let mut sectors = model.swimlanes(t, rc.filters, &ordered_tags);
    if sectors.is_empty() {
        sectors.push(Swimlane { tag: None });
    }
    let num_rings = model.columns.len().max(1);
    let num_sectors = sectors.len().max(1);
    let spec = RadialSpec::new(kind, num_rings, num_sectors);

    let (view_w, view_h, view_origin) = {
        let l = s.board.layout.borrow();
        if l.view[2] > 1.0 && l.view[3] > 1.0 {
            (l.view[2], l.view[3], [l.view[0], l.view[1]])
        } else {
            (rc.v.vw.max(320.0), (rc.v.vh - BAR_H).max(240.0), [0.0, BAR_H])
        }
    };
    let (base_origin, base_scale) = spec.default_transform(view_w, view_h, 260.0, 220.0);
    let base_center = ref_to_view([spec.cx, spec.cy], base_origin, base_scale);
    let cam = s.board_radial_camera();
    s.board.radial_live_pan.set(cam.pan);
    s.board.radial_live_zoom.set(cam.zoom);
    let scale = base_scale;
    let world_origin = [WORLD_HALF + base_origin[0], WORLD_HALF + base_origin[1]];
    let win_origin = [
        view_origin[0] + cam.pan[0] + base_origin[0] * cam.zoom,
        view_origin[1] + cam.pan[1] + base_origin[1] * cam.zoom,
    ];

    {
        let mut l = s.board.layout.borrow_mut();
        l.radial_origin = win_origin;
        l.radial_scale = base_scale * cam.zoom;
        l.radial_base_origin = base_origin;
        l.radial_base_center = base_center;
        l.radial_base_scale = base_scale;
        l.radial_sectors = sectors.iter().map(|lane| lane.tag.clone()).collect();
    }

    let k_card = base_scale.clamp(0.75, 1.15);
    let to_world = |pt: [f32; 2]| ref_to_view(pt, world_origin, scale);

    let bg_layer = match kind {
        RadialKind::Dither => dither_backdrop(rc, &spec, pal, world_origin, scale),
        RadialKind::Amoeba => amoeba_backdrop(rc, &spec, pal, world_origin, scale),
    };

    let drag_target_layer = drag_wedge_overlay(rc, &spec, pal, world_origin, scale);

    let show_sector_labels = sectors.len() >= 2 || sectors[0].tag.is_some();
    let mut sector_els: Vec<El> = Vec::new();
    if show_sector_labels {
        let center_world = to_world([spec.cx, spec.cy]);
        for (sec_idx, lane) in sectors.iter().enumerate() {
            let base_pos = to_world(spec.sector_label_pos(sec_idx));
            let active_solo = lane.tag.as_deref().is_some_and(|tg| {
                rc.filters.tag_filter.is_some_and(|f| f.eq_ignore_ascii_case(tg))
            });
            let raw_name = match &lane.tag {
                Some(tg) => tg.clone(),
                None => "Untagged".to_string(),
            };
            let (label_text, style) = match kind {
                RadialKind::Dither => (
                    raw_name.to_uppercase(),
                    styles::radial_mono(12.0, 600.0, 13.0).tracking(1.68),
                ),
                RadialKind::Amoeba => (
                    raw_name,
                    styles::radial_display(14.0, 500.0, 15.0).tracking(0.28),
                ),
            };
            let tw = rune::text::measure(&label_text, &[], style, None).0;
            let th = style.line_height.max(14.0);
            let pad_x = 6.0;
            let pad_y = 3.0;
            let w = tw + pad_x * 2.0;
            let h = th + pad_y * 2.0;
            let [cx, cy] = sector_label_center(base_pos, center_world, [w, h]);
            let ink = if active_solo { pal.accent } else { pal.ink };
            let mut lbl = el()
                .key(format!("board-radial-sec:{sec_idx}"))
                .pin(Some(cx - w * 0.5), Some(cy - h * 0.5), None, None)
                .size(w, h)
                .px(pad_x)
                .py(pad_y)
                .center()
                .paint_order(8)
                .child(text(label_text).font(style).color(ink));
            if let Some(tag_name) = lane.tag.clone() {
                lbl = lbl
                    .cursor(rune::Cursor::Pointer)
                    .on_press_tx(move |s: &mut App, tx| s.board_toggle_tag_filter(&tag_name, tx));
            } else {
                lbl = lbl.inert();
            }
            sector_els.push(lbl);
        }
    }

    let mut world_sel_rects: HashMap<NodeId, ([f32; 4], f32)> = HashMap::new();
    let mut level_els: Vec<El> = Vec::new();
    for (ring_idx, col_data) in model.columns.iter().enumerate() {
        let hid = col_data.key_id(t);
        let col_title = t.nodes[col_data.heading].label.trim();
        let badge_text = format!("{:02} {}", ring_idx + 1, col_title.to_uppercase());
        let style = match kind {
            RadialKind::Dither => styles::radial_mono(11.0, 600.0, 12.0).tracking(0.88),
            RadialKind::Amoeba => styles::radial_mono(11.0, 600.0, 12.0).tracking(0.66),
        };
        let (px_pad, py_pad, corner, bg, fg): (f32, f32, f32, Color, Color) = match kind {
            RadialKind::Dither => (7.0, 4.0, 0.0, pal.ink, pal.ground),
            RadialKind::Amoeba => (7.0, 3.0, 10.0, pal.ground, pal.ink),
        };
        let tw = rune::text::measure(&badge_text, &[], style, None).0;
        let w = tw + px_pad * 2.0;
        let h = style.line_height + py_pad * 2.0;
        let pos = to_world(spec.level_label_pos(ring_idx));
        let rect = [pos[0] - w * 0.5, pos[1] - h * 0.5, w, h];
        world_sel_rects.insert(hid, (rect, corner.min(h * 0.5)));
        let badge = el()
            .key(head_key(hid))
            .pin(Some(rect[0]), Some(rect[1]), None, None)
            .px(px_pad)
            .py(py_pad)
            .radius(corner)
            .fill(bg)
            .paint_order(10)
            .cursor(rune::Cursor::Pointer)
            .on_layout_tx(move |s: &mut App, r, tx| s.board_head_laid_out(hid, r, tx))
            .on_press_tx(move |s: &mut App, tx| s.board_click(hid, true, false, tx))
            .on_double_press_tx(move |s: &mut App, tx| s.board_click(hid, true, true, tx))
            .child(text(badge_text).font(style).color(fg));
        level_els.push(badge);
    }

    let mut cell_groups: HashMap<(usize, usize), Vec<(&Card, NodeId)>> = HashMap::new();
    let mut card_order: Vec<(usize, usize, &Card, NodeId)> = Vec::new();
    for (ring_idx, col_data) in model.columns.iter().enumerate() {
        let col_id = col_data.key_id(t);
        for card_data in col_data.filtered_cards(t, rc.filters) {
            let sec_idx = sectors
                .iter()
                .position(|lane| lane.matches_card(t, card_data))
                .unwrap_or(0);
            cell_groups.entry((ring_idx, sec_idx)).or_default().push((card_data, col_id));
            card_order.push((ring_idx, sec_idx, card_data, col_id));
        }
    }

    let hovered_id = if rc.holding || s.layer().is_some() {
        None
    } else {
        s.board.hovered_radial_card
    };
    let mut card_els: Vec<El> = Vec::new();
    for (global_idx, (ring_idx, sec_idx, card_data, col_id)) in card_order.into_iter().enumerate() {
        let cid = t.nodes[card_data.node].id;
        if rc.held_card == Some(cid) {
            card_els.push(held_card_host(cid));
            continue;
        }
        if s.board.hold.stacked_card(cid) {
            continue;
        }
        let settling = rc.settling_card == Some(cid);
        let group = &cell_groups[&(ring_idx, sec_idx)];
        let idx_in_cell = group
            .iter()
            .position(|(c_item, _)| c_item.node == card_data.node)
            .unwrap_or(0);
        let (arc_ref, band_ref) = spec.cell_arc_metrics(ring_idx, sec_idx);
        let slot_arc_px = (arc_ref * scale) / (group.len().min(3) as f32);
        let min_w = (56.0 * k_card).min(80.0);
        let max_w = (156.0 * k_card).max(min_w);
        let zone_max_w = (slot_arc_px - 16.0).clamp(min_w, max_w);
        let max_h = (34.0 * k_card).max(22.0);
        let zone_max_h = (band_ref * scale - 16.0).clamp(22.0, max_h);
        let center_world = to_world(spec.slot_pos(ring_idx, sec_idx, idx_in_cell, group.len()));
        let is_hovered = !settling && hovered_id == Some(cid);
        let (card_el, sel_rect, sel_rad) = radial_card_el(
            rc,
            card_data,
            RadialCardView {
                kind,
                pal,
                col_id,
                global_idx,
                center: center_world,
                k_card,
                zone_max_w,
                zone_max_h,
                hovered: is_hovered,
                selected: rc.sel == Some(cid),
                multi_selected: !settling && s.board.multi_sel.contains(&cid),
                settling,
            },
        );
        world_sel_rects.insert(cid, (sel_rect, sel_rad));
        card_els.push(card_el);
    }

    s.board.sel_scroll_offset.set([0.0, 0.0]);
    s.board.sel_col_anchor.set(None);
    s.board.sel_scroll_opacity.set(1.0);
    let sel_rim = if !rc.holding
        && let Some(sid) = rc.sel
        && rc.settling_card != Some(sid)
        && let Some(&(glass_r, glass_rad)) = world_sel_rects.get(&sid)
    {
        let lit = if s.layer().is_none() { 1.0 } else { 0.6 };
        Some(
            Highlight::spatial("board", rc.v.p, c, glass_r)
                .keys("board-glass", "board-selection")
                .radius(glass_rad)
                .lit(lit)
                .rim_el()
                .live_opacity(&s.board.sel_scroll_opacity),
        )
    } else {
        None
    };
    let sel_layer = el()
        .key("board-selection-layer")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .motion(rc.glide_spring())
        .child_exit(Transition::none())
        .paint_order(26)
        .inert()
        .children(sel_rim);

    let tl_chrome = corner_top_left(rc, doc, model, pal, view_h);
    let tr_chrome = corner_top_right(rc, model, pal);
    let bl_chrome = corner_bottom_left(rc, model, pal);
    let br_chrome = corner_bottom_right(rc, pal, cam);
    let multi_bar = board_multi_bar(rc, model);
    let overlay = radial_hold_overlay(rc, model, kind, pal, k_card, &s.board.hold);

    let plane = el()
        .key("board-radial-plane")
        .pin(Some(-WORLD_HALF), Some(-WORLD_HALF), None, None)
        .size(WORLD_HALF * 2.0, WORLD_HALF * 2.0)
        .live_offset(&s.board.radial_live_pan)
        .live_scale(&s.board.radial_live_zoom)
        .child_exit(Transition::none())
        .child(bg_layer)
        .children(drag_target_layer)
        .children(sector_els)
        .children(level_els)
        .child(
            el().key("board-radial-cards")
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .motion(rc.glide_spring())
                .child_exit(Transition::none())
                .paint_order(14)
                .children(card_els),
        )
        .child(sel_layer);

    let world = el()
        .key("board-radial-world")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .clip_soft(0.0)
        .paint_order(1)
        .on_wheel(|s: &mut App, e: WheelEvent, tx: &mut Tx| {
            s.touch_activity();
            s.board_radial_wheel(&e, tx);
            true
        })
        .on_magnify(|s: &mut App, e: MagnifyEvent, tx: &mut Tx| {
            s.touch_activity();
            s.board_radial_magnify(&e, tx);
            true
        })
        .pointer_buttons([PointerButton::Middle])
        .on_drag(|s: &mut App, d: &mut Drag, tx: &mut Tx| {
            if matches!(d.phase, rune::Phase::Down | rune::Phase::Up) {
                s.touch_activity();
            }
            s.board_radial_pan_drag(d, tx);
        })
        .on_double_press_tx(|s: &mut App, tx| s.board_radial_double_click(tx))
        .child(plane);

    let stage = super::super::focus::stop(el())
        .key("board-columns")
        .grow(1.0)
        .w_full()
        .h_full()
        .focusable(true)
        .no_focus_ring()
        .role("group")
        .label("Kanban radial board")
        .on_focus_change(|s: &mut App, focused, tx| {
            if focused {
                s.board_focus_columns(tx);
            } else {
                tx.live_only();
            }
        })
        .on_key(|s: &mut App, ev: &rune::KeyEvent, tx| s.board_columns_key(ev, tx))
        .child(world)
        .child(tl_chrome)
        .child(tr_chrome)
        .children(bl_chrome)
        .child(br_chrome);

    let mut canvas = col()
        .key("board-canvas")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .w_full()
        .h_full()
        .fill(pal.ground)
        .clip_soft(0.0)
        .transition(if s.mode_swapped { super::super::swap() } else { Transition::none() })
        .role("region")
        .label("Board")
        .on_layout_tx(|s: &mut App, r, tx| s.board_view_laid_out(r, tx))
        .child(stage);
    if let Some(bar) = multi_bar {
        canvas = canvas.child(bar);
    }
    canvas
        .children(overlay)
        .children(super::super::editor::ac_popover_for(rc.v, crate::writer::AcTarget::BoardComposer, None))
}

fn dither_backdrop(
    rc: &RenderCtx,
    spec: &RadialSpec,
    pal: RadialPalette,
    origin: [f32; 2],
    scale: f32,
) -> El {
    let s = rc.v.s;
    let pats = dither_patterns();
    let num_rings = spec.num_rings();
    let center = ref_to_view([spec.cx, spec.cy], origin, scale);
    let r_out = spec.rings[0] * scale;

    let mut ring_els: Vec<El> = Vec::with_capacity(num_rings + 1);
    for (ring, &ring_r) in spec.rings.iter().take(num_rings).enumerate() {
        let rv = ring_r * scale;
        let pat_idx = dither_pattern_index(ring, num_rings);
        let tile_side = if pat_idx < 2 {
            (8.0 * scale).round().max(4.0)
        } else {
            (4.0 * scale).round().max(2.0)
        };
        let x0 = center[0] - rv;
        let y0 = center[1] - rv;
        ring_els.push(
            el().key(format!("dither-ring:{ring}"))
                .pin(Some(x0), Some(y0), None, None)
                .size(rv * 2.0, rv * 2.0)
                .radius(rv)
                .clip_rounded(rv)
                .fill(pal.ground)
                .pixels_wrap(&pats[pat_idx], [-x0, -y0, tile_side, tile_side], PixelsWrap::Repeat)
                .pixels_tint(pal.ink)
                .image_filter(ImageFilter::Nearest)
                .inert(),
        );
    }

    let r_core = spec.rings[num_rings] * scale;
    ring_els.push(
        el().key("dither-core")
            .pin(Some(center[0] - r_core), Some(center[1] - r_core), None, None)
            .size(r_core * 2.0, r_core * 2.0)
            .radius(r_core)
            .fill(pal.ink)
            .inert(),
    );

    let box_side = r_out * 2.0 + 16.0;
    let half = box_side * 0.5;
    let dash_w = (2.0 * scale).max(1.25);
    let dash_len = (2.0 * scale).max(1.5);
    let gap_len = (6.0 * scale).max(3.5);
    let period = dash_len + gap_len;
    let mut march_shape = Shape::new();
    for &ring_r in spec.rings.iter().take(num_rings) {
        let rv = ring_r * scale;
        let circ = TAU * rv;
        let segs = (circ / period).round().max(12.0) as usize;
        let frac = dash_len / period;
        for k in 0..segs {
            let a0 = (k as f32 / segs as f32) * TAU;
            let a1 = ((k as f32 + frac) / segs as f32) * TAU;
            march_shape = march_shape.line(
                [half + rv * a0.cos(), half + rv * a0.sin()],
                [half + rv * a1.cos(), half + rv * a1.sin()],
                dash_w,
                LineCap::Butt,
                pal.ink,
            );
        }
    }
    let march_el = rune::canvas(march_shape)
        .key("dither-march")
        .pin(Some(center[0] - half), Some(center[1] - half), None, None)
        .size(box_side, box_side)
        .origin(0.5, 0.5)
        .live_rotation(&s.board.radial_march_rot)
        .inert();

    let mut spokes_shape = Shape::new();
    let halo_w = (6.0 * scale).max(3.0);
    let to_box = |pt: [f32; 2]| {
        let v = ref_to_view(pt, origin, scale);
        [v[0] - center[0] + half, v[1] - center[1] + half]
    };
    let spokes: Vec<([f32; 2], [f32; 2])> = spec
        .spokes()
        .into_iter()
        .map(|(a, b)| (to_box(a), to_box(b)))
        .collect();
    for &(a, b) in &spokes {
        spokes_shape = spokes_shape.line(a, b, halo_w, LineCap::Butt, pal.ground);
    }
    for &(a, b) in &spokes {
        spokes_shape = dashed_line(spokes_shape, a, b, dash_len, gap_len, dash_w, pal.ink);
    }
    let spokes_el = rune::canvas(spokes_shape)
        .key("dither-spokes")
        .pin(Some(center[0] - half), Some(center[1] - half), None, None)
        .size(box_side, box_side)
        .inert();

    let scan_shape = Shape::new().line(
        [half, half],
        [half, half - r_out],
        (2.0 * scale).max(1.5),
        LineCap::Butt,
        pal.ground,
    );
    let scan_el = rune::canvas(scan_shape)
        .key("dither-scan")
        .pin(Some(center[0] - half), Some(center[1] - half), None, None)
        .size(box_side, box_side)
        .origin(0.5, 0.5)
        .live_rotation(&s.board.radial_scan_rot)
        .inert();

    el().key("dither-backdrop")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .paint_order(1)
        .inert()
        .children(ring_els)
        .child(march_el)
        .child(spokes_el)
        .child(scan_el)
}

fn amoeba_backdrop(
    rc: &RenderCtx,
    spec: &RadialSpec,
    pal: RadialPalette,
    origin: [f32; 2],
    scale: f32,
) -> El {
    let s = rc.v.s;
    let num_rings = spec.num_rings();
    let phase = if rc.reduced { 0.0 } else { s.board.radial_amoeba_phase };
    let dot_step = (9.0 * scale).max(4.5);
    let spoke_step = (6.0 * scale).max(3.5);
    let center = ref_to_view([spec.cx, spec.cy], origin, scale);
    let box_half = (spec.rings[0] * 1.25 + 24.0) * scale;
    let box_side = box_half * 2.0;
    let to_box = |pt: [f32; 2]| {
        let v = ref_to_view(pt, origin, scale);
        [v[0] - center[0] + box_half, v[1] - center[1] + box_half]
    };

    let mut strokes = Shape::new();
    for ring in 0..num_rings {
        let contour: Vec<[f32; 2]> = spec.ring_contour(ring, 120).into_iter().map(to_box).collect();
        let width = (if ring == 0 { 3.0 } else { 2.5 } * scale).max(1.5);
        let offset_px = if ring % 2 == 0 {
            (phase / 9.0) * 81.0 * scale
        } else {
            -(phase / 14.0) * 81.0 * scale
        };
        strokes = dotted_closed_polyline(strokes, &contour, dot_step, offset_px, width, pal.ink);
    }

    let spoke_w = (1.5 * scale).max(1.0);
    let spoke_col = pal.ink.alpha(0.55);
    for (a_ref, b_ref) in spec.spokes() {
        strokes = dotted_segment(strokes, to_box(a_ref), to_box(b_ref), spoke_step, spoke_w, spoke_col);
    }

    let lines_el = rune::canvas(strokes)
        .key("amoeba-contours")
        .pin(Some(center[0] - box_half), Some(center[1] - box_half), None, None)
        .size(box_side, box_side)
        .inert();

    let core_half = (spec.rings[num_rings] * 1.35 * scale).max(20.0);
    let core_pts: Vec<[f32; 2]> = spec
        .ring_contour(num_rings, 120)
        .into_iter()
        .map(|pt| {
            let v = ref_to_view(pt, origin, scale);
            [v[0] - center[0] + core_half, v[1] - center[1] + core_half]
        })
        .collect();
    let core_el = rune::canvas(Shape::new().fill(core_pts, pal.accent))
        .key("amoeba-core")
        .pin(Some(center[0] - core_half), Some(center[1] - core_half), None, None)
        .size(core_half * 2.0, core_half * 2.0)
        .origin(0.5, 0.5)
        .live_scale(&s.board.radial_breathe_scale)
        .live_rotation(&s.board.radial_breathe_rot)
        .inert();

    el().key("amoeba-backdrop")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .paint_order(1)
        .inert()
        .child(lines_el)
        .child(core_el)
}

fn drag_wedge_overlay(
    rc: &RenderCtx,
    spec: &RadialSpec,
    pal: RadialPalette,
    origin: [f32; 2],
    scale: f32,
) -> Option<El> {
    let (tr, ts) = rc.v.s.board.hold.radial_cell()?;
    let center = ref_to_view([spec.cx, spec.cy], origin, scale);
    let box_half = (spec.rings[0] * 1.25 + 24.0) * scale;
    let box_side = box_half * 2.0;
    let to_box = |pt: [f32; 2]| {
        let v = ref_to_view(pt, origin, scale);
        [v[0] - center[0] + box_half, v[1] - center[1] + box_half]
    };
    let mut shape = Shape::new();
    if spec.num_sectors() >= 2 {
        let poly: Vec<[f32; 2]> = spec.wedge_polygon(tr, ts, 24).into_iter().map(to_box).collect();
        shape = shape
            .fill(poly.clone(), pal.accent.alpha(0.10))
            .stroke_with(poly, true, 1.5, LineCap::Round, pal.accent.alpha(0.55));
    } else {
        let outer: Vec<[f32; 2]> = spec.ring_contour(tr, 96).into_iter().map(to_box).collect();
        let inner: Vec<[f32; 2]> = spec.ring_contour(tr + 1, 96).into_iter().map(to_box).collect();
        shape = shape
            .stroke_with(outer, true, 2.0, LineCap::Round, pal.accent.alpha(0.60))
            .stroke_with(inner, true, 2.0, LineCap::Round, pal.accent.alpha(0.60));
    }
    Some(
        rune::canvas(shape)
            .key("board-radial-drop-target")
            .pin(Some(center[0] - box_half), Some(center[1] - box_half), None, None)
            .size(box_side, box_side)
            .paint_order(5)
            .inert(),
    )
}

struct RadialCardView {
    kind: RadialKind,
    pal: RadialPalette,
    col_id: NodeId,
    global_idx: usize,
    center: [f32; 2],
    k_card: f32,
    zone_max_w: f32,
    zone_max_h: f32,
    hovered: bool,
    selected: bool,
    multi_selected: bool,
    settling: bool,
}

fn radial_card_el(rc: &RenderCtx, card_data: &Card, view: RadialCardView) -> (El, [f32; 4], f32) {
    let RadialCardView {
        kind,
        pal,
        col_id,
        global_idx,
        center,
        k_card,
        zone_max_w,
        zone_max_h,
        hovered,
        selected,
        multi_selected,
        settling,
    } = view;
    let t = rc.t;
    let i = card_data.node;
    let cid = t.nodes[i].id;
    let done = board::task_state(t, i) == Some(Task::Done);
    let raw_title = chip_title(t, card_data);

    let (display_title, st, pad_x, min_h, max_w) =
        chip_metrics(kind, &raw_title, k_card, hovered, Some((zone_max_w, zone_max_h)));
    let tick_w = if done { 15.0 } else { 0.0 };
    let text_w = rune::text::measure(&display_title, &[], st, None).0;
    let chip_w = (text_w + tick_w + pad_x * 2.0 + 4.0).clamp(44.0, max_w.max(44.0));
    let chip_h = min_h;

    let (bg, fg, border_col) = if hovered {
        (pal.ink, pal.ground, pal.ink)
    } else if multi_selected {
        (pal.ground, if done { pal.muted } else { pal.ink }, pal.accent)
    } else {
        (pal.ground, if done { pal.muted } else { pal.ink }, pal.ink)
    };

    let marks = rc
        .find
        .map(|f| find_marks(&rc.cx.look.c, &display_title, f, i))
        .unwrap_or_default();

    let mut content = row()
        .w_full()
        .h_full()
        .center()
        .gap(4.0)
        .px(pad_x)
        .clip_rounded(0.0);
    if done {
        content = content.child(icon(&icons::CHECK, 10.0).color(fg));
    }
    content = content.child(
        text(display_title)
            .font(st)
            .color(fg)
            .text_highlights(marks)
            .truncate()
            .shrink()
            .min_w(0.0),
    );

    let chip_key = if settling { format!("board-card-seat:{cid}") } else { card_key(cid) };
    let mut chip = el()
        .key(chip_key)
        .size(chip_w, chip_h)
        .fill(bg)
        .role("listitem")
        .label(t.nodes[i].label.clone())
        .focus_selected(selected && !settling)
        .on_layout_tx(move |s: &mut App, r, tx| s.board_card_laid_out(cid, col_id, r, tx));

    match kind {
        RadialKind::Dither => {
            chip = chip.radius(0.0).border(2.0, border_col).border_layout().child(content);
        }
        RadialKind::Amoeba => {
            let corners = if hovered {
                [20.0; 4]
            } else if global_idx % 2 == 1 {
                [22.0, 14.0, 24.0, 16.0]
            } else {
                [16.0, 22.0, 14.0, 24.0]
            };
            chip = chip.corners(corners).border(1.5, border_col).border_layout();
            if !hovered && !multi_selected {
                chip = chip.border_dash(1.5, 3.0);
            }
            chip = chip.child(content);
        }
    }

    let mut card_wrap = el().size(chip_w, chip_h);
    if kind == RadialKind::Dither {
        if hovered {
            card_wrap = card_wrap
                .child(
                    el().pin(Some(5.0), Some(5.0), Some(-5.0), Some(-5.0))
                        .fill(pal.ink)
                        .inert(),
                )
                .child(
                    el().pin(Some(3.0), Some(3.0), Some(-3.0), Some(-3.0))
                        .fill(pal.ground)
                        .inert(),
                );
        } else {
            card_wrap = card_wrap.child(
                el().pin(Some(3.0), Some(3.0), Some(-3.0), Some(-3.0))
                    .fill(pal.ink)
                    .inert(),
            );
        }
    }
    card_wrap = card_wrap.child(chip.pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)));

    let hover_scale = if hovered && !rc.reduced { 1.5 } else { 1.0 };
    let paint = if hovered {
        25
    } else if selected {
        20
    } else {
        14
    };
    let scale_anim = if rc.reduced { Anim::INSTANT } else { motion::hover_fade() };

    let host = el()
        .key(format!("board-card-host:{cid}"))
        .pin(Some(center[0] - chip_w * 0.5), Some(center[1] - chip_h * 0.5), None, None)
        .size(chip_w, chip_h)
        .origin(0.5, 0.5)
        .scale(hover_scale)
        .scale_motion(scale_anim)
        .paint_order(paint)
        .child(card_wrap);
    let sel_w = chip_w * hover_scale;
    let sel_h = chip_h * hover_scale;
    let sel_rect = [center[0] - sel_w * 0.5, center[1] - sel_h * 0.5, sel_w, sel_h];
    let sel_rad = match kind {
        RadialKind::Dither => 0.0,
        RadialKind::Amoeba => ((if hovered { 20.0 } else { 18.0 }) * hover_scale).min(sel_h * 0.5),
    };
    let card_el = if settling {
        host.opacity(0.0).inert()
    } else {
        host.cursor(rune::Cursor::Pointer)
            .on_hover_change(move |s: &mut App, inside, _| s.board_hover_radial_card(cid, inside))
            .on_press_tx(move |s: &mut App, tx| s.board_click(cid, false, false, tx))
            .on_double_press_tx(move |s: &mut App, tx| s.board_click(cid, false, true, tx))
            .on_secondary_press(move |s: &mut App, at, tx| s.board_card_menu(cid, Some((at.x, at.y)), tx))
            .on_drag(move |s: &mut App, d: &mut Drag, tx: &mut Tx| s.board_card_drag(cid, d, tx))
    };
    (card_el, sel_rect, sel_rad)
}

fn radial_hold_overlay(
    rc: &RenderCtx,
    model: &board::Board,
    kind: RadialKind,
    pal: RadialPalette,
    k_card: f32,
    hold: &Hold,
) -> Option<El> {
    let t = rc.t;
    match *hold {
        Hold::Held { what: Held::Card(id), grab, at, size: sz, lean, .. } => {
            let i = t.find(id)?;
            let card_data = model.card(i)?;
            let pos = [at[0] - grab[0], at[1] - grab[1]];
            let chip = lifted_radial_chip(rc, kind, pal, card_data, sz, k_card, true);
            let scale = if rc.reduced { 1.0 } else { 1.25 };
            let stack_n = hold.stack_len();
            let mut lifted = chip
                .key(card_key(id))
                .pin(Some(pos[0]), Some(pos[1]), None, None)
                .origin(0.5, 0.5)
                .scale(scale)
                .rotate(lean)
                .rotate_motion(if rc.reduced { Spring::NONE } else { motion::tilt_spring() })
                .paint_order(40)
                .inert();
            if stack_n > 1 {
                lifted = lifted.child(super::super::components::drag_stack_badge(
                    rc.v.p,
                    "board-drag-stack-badge",
                    stack_n,
                ));
            }
            Some(lifted)
        }
        Hold::Settling { what: Held::Card(id), from, to, size: sz, from_lean, start, awaiting_target, from_drag, .. } => {
            let i = t.find(id)?;
            let card_data = model.card(i)?;
            let frac = if awaiting_target {
                0.0
            } else {
                ((rc.v.s.now.get() - start) / SETTLE_SECS).clamp(0.0, 1.0) as f32
            };
            let k = ease_out(frac);
            let pos = [from[0] + (to[0] - from[0]) * k, from[1] + (to[1] - from[1]) * k];
            let lean = from_lean * (1.0 - k);
            let scale = if rc.reduced || !from_drag { 1.0 } else { 1.0 + 0.25 * (1.0 - k) };
            let chip = lifted_radial_chip(rc, kind, pal, card_data, sz, k_card, false);
            Some(
                chip.key(card_key(id))
                    .pin(Some(pos[0]), Some(pos[1]), None, None)
                    .origin(0.5, 0.5)
                    .scale(scale)
                    .rotate(lean)
                    .rotate_motion(Spring::NONE)
                    .paint_order(40)
                    .inert(),
            )
        }
        _ => None,
    }
}

fn lifted_radial_chip(
    rc: &RenderCtx,
    kind: RadialKind,
    pal: RadialPalette,
    card_data: &Card,
    sz: [f32; 2],
    k_card: f32,
    active_drag: bool,
) -> El {
    let t = rc.t;
    let i = card_data.node;
    let raw_title = chip_title(t, card_data);
    let (display_title, st, pad_x, min_h, _) = chip_metrics(kind, &raw_title, k_card, false, None);
    let w = sz[0].max(64.0);
    let h = sz[1].max(min_h);
    let inner = row()
        .w_full()
        .h_full()
        .center()
        .px(pad_x)
        .clip_rounded(0.0)
        .child(text(display_title).font(st).color(pal.ink).truncate().shrink().min_w(0.0));
    match kind {
        RadialKind::Dither => el()
            .size(w, h)
            .role("listitem")
            .label(t.nodes[i].label.clone())
            .child(
                el().pin(Some(3.0), Some(3.0), Some(-3.0), Some(-3.0))
                    .fill(pal.ink)
                    .inert(),
            )
            .child(
                el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                    .fill(pal.ground)
                    .border(2.0, pal.ink)
                    .border_layout()
                    .child(inner),
            ),
        RadialKind::Amoeba => el()
            .size(w, h)
            .role("listitem")
            .label(t.nodes[i].label.clone())
            .corners([16.0, 22.0, 14.0, 24.0])
            .fill(pal.ground)
            .border(1.5, if active_drag { pal.accent } else { pal.ink })
            .border_layout()
            .child(inner),
    }
}

fn chip_title(t: &crate::map::Tree, card_data: &Card) -> String {
    let face = board::card_face(t, card_data);
    let joined: String = face.title.iter().map(|r| r.t.as_str()).collect();
    let trimmed = joined.trim();
    if trimmed.is_empty() {
        t.nodes[card_data.node].label.trim().to_string()
    } else {
        trimmed.to_string()
    }
}

fn chip_metrics(
    kind: RadialKind,
    raw_title: &str,
    k_card: f32,
    hovered: bool,
    zone_cap: Option<(f32, f32)>,
) -> (String, rune::TextStyle, f32, f32, f32) {
    let base_max_w = if hovered {
        260.0
    } else if let Some((zw, _)) = zone_cap {
        zw
    } else {
        (98.0 * k_card).max(74.0)
    };
    let base_h = (27.0 * k_card).clamp(22.0, 32.0);
    let min_h = if hovered {
        base_h
    } else if let Some((_, zh)) = zone_cap {
        base_h.min(zh)
    } else {
        base_h
    };
    match kind {
        RadialKind::Dither => (
            raw_title.to_uppercase(),
            styles::radial_mono(11.5, 600.0, 13.0).tracking(0.24),
            8.0,
            min_h,
            base_max_w,
        ),
        RadialKind::Amoeba => (
            raw_title.to_string(),
            styles::radial_mono(12.0, 500.0, 14.0),
            10.0,
            min_h,
            base_max_w,
        ),
    }
}

fn html_header_style() -> rune::TextStyle {
    styles::radial_display(26.0, 700.0, 28.0).tracking(-0.26)
}

fn legend_row_style() -> rune::TextStyle {
    styles::radial_mono(12.0, 500.0, 14.0).tracking(0.72)
}

fn html_subtext_style() -> rune::TextStyle {
    styles::radial_mono(12.0, 400.0, 16.8)
}

fn runs_plain(runs: &[Run]) -> String {
    runs.iter().map(|r| r.t.as_str()).collect()
}

fn render_preamble_mono(blocks: &[Block], pal: RadialPalette, inner_w: f32) -> El {
    let body_st = html_subtext_style();
    let head_st = styles::radial_mono(12.0, 600.0, 16.8);
    let mut out = col().w(inner_w).gap(space::PX_8);
    for bl in blocks {
        match &bl.kind {
            Kind::Paragraph { runs } => {
                let s = runs_plain(runs);
                if !s.trim().is_empty() {
                    out = out.child(text(s).font(body_st).color(pal.muted).w(inner_w).wrap());
                }
            }
            Kind::Heading { text: h, .. } => {
                if !h.trim().is_empty() {
                    out = out.child(text(h.clone()).font(head_st).color(pal.ink).w(inner_w).wrap());
                }
            }
            Kind::List(list) => {
                let mut list_col = col().w(inner_w).gap(space::PX_4);
                for (idx, item) in list.items.iter().enumerate() {
                    let prefix = match item.task {
                        Task::Done => "[x] ".to_string(),
                        Task::Todo => "[ ] ".to_string(),
                        Task::None if list.ordered => format!("{}. ", list.start + idx as u64),
                        Task::None => "- ".to_string(),
                    };
                    let mut parts = Vec::new();
                    for sub in &item.blocks {
                        if let Kind::Paragraph { runs } = &sub.kind {
                            let s = runs_plain(runs);
                            if !s.trim().is_empty() {
                                parts.push(s);
                            }
                        }
                    }
                    let line = format!("{prefix}{}", parts.join(" "));
                    list_col = list_col.child(text(line).font(body_st).color(pal.muted).w(inner_w).wrap());
                }
                out = out.child(list_col);
            }
            Kind::Quote { blocks: inner } | Kind::Alert { blocks: inner, .. } => {
                out = out.child(
                    row()
                        .w(inner_w)
                        .gap(space::PX_8)
                        .child(el().w(2.0).fill(pal.muted.alpha(0.45)))
                        .child(render_preamble_mono(inner, pal, (inner_w - 10.0).max(80.0))),
                );
            }
            Kind::Code { text: code, .. } if !code.trim().is_empty() => {
                out = out.child(text(code.trim().to_string()).font(body_st).color(pal.ink).w(inner_w).wrap());
            }
            _ => {}
        }
    }
    out
}

fn corner_top_left(rc: &RenderCtx, doc: &Doc, model: &board::Board, pal: RadialPalette, view_h: f32) -> El {
    let s = rc.v.s;
    let c = &rc.cx.look.c;
    let title_text = model
        .header
        .map(|h| rc.t.nodes[h].label.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            s.active
                .as_deref()
                .and_then(|rel| std::path::Path::new(rel).file_stem().and_then(|n| n.to_str()))
                .unwrap_or("Board")
                .to_string()
        });
    let preamble = board::header_preamble(doc, rc.t, model).map(|(_, p)| p).unwrap_or_default();
    let has_preamble = !preamble.is_empty();
    let is_expanded = has_preamble && s.board_header_expanded();

    let mut head_row = row()
        .gap(space::PX_6)
        .center_y()
        .px(space::PX_8)
        .py(space::PX_4)
        .radius(radius::FIELD)
        .fill(pal.ground);
    if has_preamble {
        let fold_lbl = if is_expanded { "Fold board notes" } else { "Unfold board notes" };
        head_row = head_row.child(
            IconButton::disclosure(rc.v.p, "board-title-fold", is_expanded, fold_lbl)
                .zone(Zone::Page)
                .tint(pal.muted, pal.ink)
                .cursor_pointer(true)
                .focus_stop()
                .on_press(|s: &mut App, tx| s.board_toggle_header_fold(tx)),
        );
    }
    head_row = head_row.child(
        text(title_text)
            .key("board-title")
            .font(html_header_style())
            .color(pal.ink)
            .max_w(260.0)
            .truncate(),
    );

    let mut stack = col()
        .key("board-radial-tl")
        .pin(Some(20.0), Some(20.0), None, None)
        .gap(space::PX_8)
        .max_w(300.0)
        .paint_order(32)
        .on_drag(|_: &mut App, _: &mut Drag, _: &mut Tx| {})
        .child(head_row);

    if let Some(tag) = rc.filters.tag_filter {
        let tag_owned = tag.to_string();
        stack = stack.child(
            TagBadge::new(rc.v.p, tag_owned.clone())
                .hash()
                .key("board-solo-tag")
                .removable("board-solo-clear", format!("Show all tags, not only #{tag_owned}"), move |s: &mut App, tx| {
                    s.board_toggle_tag_filter(&tag_owned, tx)
                }),
        );
    }
    if is_expanded {
        let box_w = 284.0;
        let inner_w = box_w - space::PX_10 * 2.0 - 4.0;
        let max_body_h = (view_h * 0.42).clamp(140.0, 280.0);
        let rendered = render_preamble_mono(&preamble, pal, inner_w);
        stack = stack.child(
            col()
                .key("board-title-body")
                .w(box_w)
                .max_h(max_body_h)
                .padding(space::PX_10)
                .radius(radius::FIELD)
                .clip_rounded(radius::FIELD)
                .fill(c.on_page(c.panel))
                .border(1.0, c.hairline)
                .scroll(ScrollSpec { stick_bottom: false })
                .child(rendered),
        );
    }
    stack
}

fn corner_top_right(rc: &RenderCtx, model: &board::Board, pal: RadialPalette) -> El {
    let t = rc.t;
    let st = legend_row_style();
    let mut list = col()
        .key("board-radial-tr")
        .pin(None, Some(20.0), Some(20.0), None)
        .items_end()
        .gap(6.0)
        .px(space::PX_10)
        .py(space::PX_8)
        .radius(radius::FIELD)
        .fill(pal.ground)
        .paint_order(32)
        .on_drag(|_: &mut App, _: &mut Drag, _: &mut Tx| {});
    for (ring_idx, col_data) in model.columns.iter().enumerate() {
        let hid = col_data.key_id(t);
        let col_name = t.nodes[col_data.heading].label.trim().to_uppercase();
        let count = col_data.filtered_cards(t, rc.filters).len();
        let line = format!("{:02} {col_name} · {count}", ring_idx + 1);
        let fg = if rc.sel == Some(hid) { pal.accent } else { pal.ink };
        list = list.child(
            el().key(format!("board-radial-count:{hid}"))
                .cursor(rune::Cursor::Pointer)
                .on_press_tx(move |s: &mut App, tx| s.board_click(hid, true, false, tx))
                .on_double_press_tx(move |s: &mut App, tx| s.board_click(hid, true, true, tx))
                .child(text(line).font(st).color(fg)),
        );
    }
    let (done, total) = model.stats(t);
    if total > 0 {
        list = list.child(el().mt(4.0).child(progress_summary(
            rc.v.p,
            "board-progress",
            done,
            total,
            pal.muted,
            ProgressRailSize::Md,
            format!("{done} of {total} tasks done"),
        )));
    }
    list
}

fn corner_bottom_left(rc: &RenderCtx, model: &board::Board, pal: RadialPalette) -> Option<El> {
    let s = rc.v.s;
    let c = &rc.cx.look.c;
    if let Some(comp) = &s.board.composer {
        let col_label = model
            .columns
            .iter()
            .enumerate()
            .find(|(_, c)| c.key_id(rc.t) == comp.col)
            .map(|(idx, c)| format!("{:02} {}", idx + 1, rc.t.nodes[c.heading].label.trim().to_uppercase()));
        let ctx_line = match (col_label, comp.lane.as_ref().and_then(|l| l.as_deref())) {
            (Some(col_s), Some(tag)) => Some(format!("{col_s} · #{tag}")),
            (Some(col_s), None) => Some(col_s),
            _ => None,
        };
        let mut box_col = col()
            .key("board-radial-bl")
            .pin(Some(24.0), None, None, Some(20.0))
            .w(280.0)
            .gap(space::PX_4)
            .paint_order(32)
            .on_drag(|_: &mut App, _: &mut Drag, _: &mut Tx| {});
        if let Some(lbl) = ctx_line {
            box_col = box_col.child(
                el().px(space::PX_6)
                    .py(2.0)
                    .radius(radius::CONTROL)
                    .fill(pal.ground)
                    .child(text(lbl).font(styles::radial_mono(11.0, 600.0, 14.0).tracking(0.66)).color(pal.muted)),
            );
        }
        return Some(box_col.child(composer_el(rc, &comp.edit)));
    }
    if let Some(nc) = &s.board.new_column {
        return Some(
            el().key("board-radial-bl")
                .pin(Some(24.0), None, None, Some(20.0))
                .w(260.0)
                .paint_order(32)
                .on_drag(|_: &mut App, _: &mut Drag, _: &mut Tx| {})
                .child(new_column_el(rc, model.columns.len(), 260.0, &nc.edit)),
        );
    }
    if s.board_editable() && !model.columns.is_empty() {
        let target_col_id = rc
            .sel
            .and_then(|sid| rc.t.find(sid))
            .and_then(|idx| {
                model
                    .find_column(idx)
                    .or_else(|| model.find_card_column(idx))
                    .map(|ci| model.columns[ci].key_id(rc.t))
            })
            .unwrap_or_else(|| model.columns[0].key_id(rc.t));
        return Some(
            el().key("board-radial-bl")
                .pin(Some(24.0), None, None, Some(20.0))
                .radius(radius::CONTROL)
                .fill(pal.ground)
                .paint_order(32)
                .on_drag(|_: &mut App, _: &mut Drag, _: &mut Tx| {})
                .child(
                    Button::outline(rc.v.p, "board-radial-add", "New task")
                        .leading(icon(&icons::PLUS, 13.0).color(c.text))
                        .focus_stop()
                        .on_press(move |s: &mut App, tx| s.board_new_card(target_col_id, tx)),
                ),
        );
    }
    None
}

fn corner_bottom_right(rc: &RenderCtx, pal: RadialPalette, cam: crate::board_app::RadialCamera) -> El {
    let s = rc.v.s;
    if let Some(undo) = &s.board.inline_undo {
        return el()
            .key("board-radial-br")
            .pin(None, None, Some(24.0), Some(20.0))
            .w(280.0)
            .paint_order(32)
            .child(board_undo_row_el(rc, undo, false));
    }
    let pct = (cam.zoom * 100.0).round() as i32;
    let moved = (cam.zoom - 1.0).abs() > 0.01 || cam.pan[0].abs() > 1.0 || cam.pan[1].abs() > 1.0;
    let zoom_bar = mini_bar(rc.v.p, "board-radial-zoom")
        .child(
            IconButton::new(rc.v.p, "board-radial-zoom-out", &icons::MINUS, "Zoom out")
                .size(IconButtonSize::Sm)
                .zone(Zone::Chrome)
                .inner_radius()
                .tint(pal.muted, pal.ink)
                .cursor_pointer(true)
                .on_press(|s: &mut App, tx| s.board_radial_zoom_step(0.8, tx)),
        )
        .child(
            IconButton::text(
                rc.v.p,
                "board-radial-zoom-reset",
                format!("{pct}%"),
                if moved { "Reset view (Ctrl+0)" } else { "Default view" },
            )
            .size(IconButtonSize::Sm)
            .zone(Zone::Chrome)
            .inner_radius()
            .tint(pal.muted, pal.ink)
            .cursor_pointer(true)
            .on_press(|s: &mut App, tx| s.board_radial_zoom_reset(tx))
            .w(44.0)
            .px(4.0),
        )
        .child(
            IconButton::new(rc.v.p, "board-radial-zoom-in", &icons::PLUS, "Zoom in")
                .size(IconButtonSize::Sm)
                .zone(Zone::Chrome)
                .inner_radius()
                .tint(pal.muted, pal.ink)
                .cursor_pointer(true)
                .on_press(|s: &mut App, tx| s.board_radial_zoom_step(1.25, tx)),
        );
    el().key("board-radial-br")
        .pin(None, None, Some(20.0), Some(20.0))
        .radius(radius::CONTROL)
        .fill(pal.ground)
        .paint_order(32)
        .on_drag(|_: &mut App, _: &mut Drag, _: &mut Tx| {})
        .child(zoom_bar)
}

fn sector_label_center(base: [f32; 2], center: [f32; 2], size: [f32; 2]) -> [f32; 2] {
    let dx = base[0] - center[0];
    let dy = base[1] - center[1];
    let dist = dx.hypot(dy).max(1.0);
    let ux = dx / dist;
    let uy = dy / dist;
    let extra_x = ux * (size[0] * 0.5 * ux.abs() + 4.0);
    let extra_y = uy * (size[1] * 0.5 * uy.abs() + 2.0);
    [base[0] + extra_x, base[1] + extra_y]
}

fn dashed_line(mut shape: Shape, a: [f32; 2], b: [f32; 2], dash: f32, gap: f32, width: f32, color: Color) -> Shape {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let len = dx.hypot(dy);
    if len <= 1e-3 {
        return shape;
    }
    let ux = dx / len;
    let uy = dy / len;
    let step = (dash + gap).max(1.0);
    let mut d = 0.0;
    while d < len {
        let d1 = (d + dash).min(len);
        shape = shape.line(
            [a[0] + ux * d, a[1] + uy * d],
            [a[0] + ux * d1, a[1] + uy * d1],
            width,
            LineCap::Butt,
            color,
        );
        d += step;
    }
    shape
}

fn dot_point(shape: Shape, p: [f32; 2], width: f32, color: Color) -> Shape {
    shape.line(p, [p[0] + 0.01, p[1]], width, LineCap::Round, color)
}

fn dotted_closed_polyline(
    mut shape: Shape,
    pts: &[[f32; 2]],
    step: f32,
    offset_px: f32,
    width: f32,
    color: Color,
) -> Shape {
    let n = pts.len();
    if n < 2 || step <= 0.5 {
        return shape;
    }
    let mut seg_lens = Vec::with_capacity(n);
    let mut total = 0.0f32;
    for i in 0..n {
        let p0 = pts[i];
        let p1 = pts[(i + 1) % n];
        let l = (p1[0] - p0[0]).hypot(p1[1] - p0[1]);
        seg_lens.push(l);
        total += l;
    }
    if total <= 1e-3 {
        return shape;
    }
    let mut cur = offset_px.rem_euclid(step);
    let mut seg_i = 0usize;
    let mut seg_start = 0.0f32;
    while cur < total {
        while seg_i + 1 < n && seg_start + seg_lens[seg_i] < cur {
            seg_start += seg_lens[seg_i];
            seg_i += 1;
        }
        let sl = seg_lens[seg_i].max(1e-5);
        let t = ((cur - seg_start) / sl).clamp(0.0, 1.0);
        let p0 = pts[seg_i];
        let p1 = pts[(seg_i + 1) % n];
        let p = [p0[0] + (p1[0] - p0[0]) * t, p0[1] + (p1[1] - p0[1]) * t];
        shape = dot_point(shape, p, width, color);
        cur += step;
    }
    shape
}

fn dotted_segment(mut shape: Shape, a: [f32; 2], b: [f32; 2], step: f32, width: f32, color: Color) -> Shape {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let len = dx.hypot(dy);
    if len <= 1e-3 || step <= 0.5 {
        return shape;
    }
    let ux = dx / len;
    let uy = dy / len;
    let mut d = 0.0;
    while d <= len {
        let p = [a[0] + ux * d, a[1] + uy * d];
        shape = dot_point(shape, p, width, color);
        d += step;
    }
    shape
}
