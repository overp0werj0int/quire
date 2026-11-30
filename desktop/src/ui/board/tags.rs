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

