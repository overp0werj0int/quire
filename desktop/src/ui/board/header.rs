use super::*;

/// Collapsible H1 board title displayed at the top of the Kanban canvas, paired with the quiet
/// progress summary on the right. For boards without an H1 heading, displays the quiet summary
/// alone when the board has tasks.
pub(super) fn board_header_el(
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
        let fold_btn = Highlight::chrome(rc.v.p, crate::ui::tokens::Zone::Page)
            .key("board-title-fold")
            .apply(
                super::super::focus::stop(row())
                    .key("board-title-fold")
                    .size(size::CONTROL_BAR, size::CONTROL_BAR)
                    .radius(radius::INNER)
                    .center()
                    .cursor(rune::Cursor::Pointer)
                    .hover_motion(hover_anim, hover_anim)
                    .role("button")
                    .expanded(is_expanded)
                    .label(if is_expanded { "Fold board notes" } else { "Unfold board notes" })
                    .help(if is_expanded { "Fold board notes" } else { "Unfold board notes" })
                    .control(|s: &mut App, tx| s.board_toggle_header_fold(tx))
                    .on_key(|s: &mut App, ev: &rune::KeyEvent, tx: &mut Tx| {
                        let plain = ev.mods == rune::Mods::default();
                        let shift_only = ev.mods == (rune::Mods { shift: true, ..Default::default() });
                        if plain || shift_only {
                            match &ev.key {
                                rune::Key::Text(t) if t == "}" => {
                                    s.board_set_header_expanded(true);
                                    return true;
                                }
                                rune::Key::Text(t) if t == "{" => {
                                    s.board_set_header_expanded(false);
                                    return true;
                                }
                                _ => {}
                            }
                        }
                        if !plain {
                            return false;
                        }
                        match &ev.key {
                            rune::Key::Right => {
                                s.board_set_header_expanded(true);
                                true
                            }
                            rune::Key::Left => {
                                s.board_set_header_expanded(false);
                                true
                            }
                            rune::Key::Up | rune::Key::Down | rune::Key::Enter => {
                                s.board_toggle_header_fold(tx);
                                true
                            }
                            _ => false,
                        }
                    })
                    .child(chev),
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
        let rendered = super::super::preview::render_blocks_ui(rc.v, doc, &preamble, body_inner_w);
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

