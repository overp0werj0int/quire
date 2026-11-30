use super::*;

/// Quiet board progress summary (`done/total` + accent progress bar) in the right side of the
/// board header. Board view controls (`Hide done`, `Swimlanes`, `Tags`) live in the top bar's
/// mode-specific section (`ui::titlebar`).
pub(super) fn board_controls_el(rc: &RenderCtx, model: &board::Board) -> Option<El> {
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
            .child(text(format!("{done}/{total}")).font(styles::small().features(styles::INTER_FEATURES_TNUM)).color(c.faint))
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
pub(super) fn tags_dropdown_els(rc: &RenderCtx, model: &board::Board, ordered_tags: &[String], outer_pad: f32) -> (El, El) {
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

    let active_drag = s.board.tag_drag.as_ref().filter(|td| td.moved);
    let dragging_any = active_drag.is_some();

    let mut order_list = col()
        .key("board-tags-order")
        .w_full()
        .gap(space::GAP_MICRO)
        .motion(rc.glide_spring())
        .child_exit(Transition::none())
        .on_layout_tx(|s: &mut App, r, tx| s.board_tags_list_laid_out(r, tx));

    let tag_slot_space = |h: f32| {
        el().key("board-tag-slot-space")
            .w_full()
            .h(h.max(size::MENU_ROW))
            .on_layout_tx(|s: &mut App, r, tx| s.board_tag_slot_laid_out(r, tx))
            .inert()
    };

    let n_tags = ordered_tags.len();
    let mut slot_placed = false;
    let mut rest_k = 0usize;
    let mut held_overlay: Option<El> = None;

    for (idx, tag) in ordered_tags.iter().enumerate() {
        let checked = s.board_tag_is_visible(tag);
        let card_n = model.tag_card_count(rc.t, Some(tag), rc.filters.hide_done);
        let is_held = active_drag.is_some_and(|td| td.tag.eq_ignore_ascii_case(tag));
        let tg_drag = tag.clone();

        if is_held {
            let td = active_drag.expect("checked above");
            // Keep drag capture alive out of flow while the row lifts into the floating overlay.
            order_list = order_list.child(
                el().key(format!("board-tag-host:{tag}"))
                    .pin(Some(0.0), Some(0.0), None, None)
                    .size(0.0, 0.0)
                    .on_drag(move |s: &mut App, d: &mut Drag, tx: &mut Tx| s.board_tag_row_drag(&tg_drag, d, tx)),
            );

            let origin_y = s.board.layout.borrow().tag_list_origin[1];
            let base_y = td.start_y - td.grab_y - origin_y;
            let lifted = row()
                .key("board-tag-held")
                .pin(Some(0.0), Some(base_y), None, None)
                .w(td.row_w.max(120.0))
                .h(td.row_h.max(size::MENU_ROW))
                .px(space::PX_6)
                .gap(space::PX_6)
                .center_y()
                .radius(radius::CONTROL)
                .fill(p.bg)
                .border(1.5, c.accent)
                .border_layout()
                .live_offset(&s.board.tag_drag_offset)
                .paint_order(20)
                .inert()
                .child(icon(&icons::GRIP, 12.0).color(c.accent))
                .child(checkbox_box(p, checked))
                .child(tag_badge(p, tag.clone()))
                .child(el().grow(1.0))
                .child(text(card_n.to_string()).font(styles::small().features(styles::INTER_FEATURES_TNUM)).color(c.faint));
            held_overlay = Some(Elevation::Popup.apply(lifted, p, 1.0));
            continue;
        }

        if let Some(td) = active_drag
            && td.target_idx == rest_k
        {
            order_list = order_list.child(tag_slot_space(td.row_h));
            slot_placed = true;
        }
        rest_k += 1;

        let tg_toggle = tag.clone();
        let tg_layout = tag.clone();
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
            .child(checkbox_box(p, checked))
            .child(tag_badge(p, tag.clone()))
            .child(el().grow(1.0))
            .child(text(card_n.to_string()).font(styles::small().features(styles::INTER_FEATURES_TNUM)).color(c.faint));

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
            .on_layout_tx(move |s: &mut App, r, tx| s.board_tag_row_laid_out(&tg_layout, r, tx))
            .child(drag_area)
            .child(row().center_y().gap(space::GAP_MICRO).child(up_btn).child(dn_btn));

        if !dragging_any {
            row_el = row_el.hover(p.hover).hover_motion(hover_anim, hover_anim);
        }
        let host = el()
            .key(format!("board-tag-host:{tag}"))
            .w_full()
            .on_press_tx(move |s: &mut App, tx| s.board_toggle_tag_visible(&tg_toggle, tx))
            .on_drag(move |s: &mut App, d: &mut Drag, tx: &mut Tx| s.board_tag_row_drag(&tg_drag, d, tx))
            .child(row_el);
        order_list = order_list.child(host);
    }

    if let Some(td) = active_drag {
        if !slot_placed {
            order_list = order_list.child(tag_slot_space(td.row_h));
        }
        if let Some(sr) = s.board.layout.borrow().tag_slot_rel {
            order_list = order_list.child(
                el().key("board-tag-slot")
                    .pin(Some(sr[0]), Some(sr[1]), None, None)
                    .size(sr[2], sr[3].max(size::MENU_ROW))
                    .live_rect(s.board.tag_slot_live.smooth(rc.glide_spring()))
                    .radius(radius::CONTROL)
                    .fill(c.accent.alpha(0.10))
                    .border(1.5, c.accent.alpha(0.55))
                    .border_dash(6.0, 4.0)
                    .transition(rc.slot_transition())
                    .paint_order(6)
                    .inert(),
            );
        }
        if let Some(held) = held_overlay {
            order_list = order_list.child(held);
        }
    }

    let mut list = col()
        .key("board-tags-list")
        .w_full()
        .gap(space::GAP_MICRO)
        .child(order_list);

    if model.has_untagged(rc.t) {
        let untagged_checked = s.board_untagged_is_visible();
        let untagged_n = model.tag_card_count(rc.t, None, rc.filters.hide_done);
        let lane_font = styles::sans(styles::scale::SMALL, styles::weight::MEDIUM);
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
                            .child(text(untagged_n.to_string()).font(styles::small().features(styles::INTER_FEATURES_TNUM)).color(c.faint)),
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

