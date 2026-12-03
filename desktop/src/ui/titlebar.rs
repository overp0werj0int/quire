//! The vault window's top band: window dots, sidebar toggle, the note's name and view toggles.
//! The open notes are listed on the sidebar's Open shelf (`sidebar::shelf`).

use rune::{El, Tx, el, row};

use super::V;
use super::components::{IconButton, IconButtonSize, ToggleKind, seg_icon, segmented_toolbar};
use super::icons::{
    CIRCLE_DASHED, CODE, COPY, EYE, FIT, FOCUS, FONT, HELP, KANBAN, LAYOUT_RIGHT, MAP, NARROW, PARAGRAPH, PLUS, ROWS,
    SEARCH, SIDEBAR_LEFT, SIDEBAR_RIGHT, TAG, TYPEWRITER, WIDEN, icon_of,
};
use super::components::{DOTS_W, dots, label};
use crate::app::{App, Mode};
use crate::layer::Kind;
use super::styles::sans;

/// The title bar's height: omarky's header, 40 points.
pub const BAR_H: f32 = super::tokens::size::TITLEBAR_H;
const BUTTON: f32 = super::tokens::size::CONTROL_BAR;

/// An icon button sized for the bar, keyboard-focusable with a focus ring while preserving
/// editor/preview focus on pointer clicks via the bar's `preserve_focus_on_press(true)` (`KBDA11Y`).
fn bar_button(p: &crate::theme::Pal, key: &str, glyph: &'static rune::Icon, help: &str, run: impl Fn(&mut App, &mut Tx) + 'static) -> El {
    IconButton::new(p, key, glyph, help)
        .size(IconButtonSize::Sm)
        .focus_stop()
        .keeps_text_selection()
        .on_press(run)
}

fn bar_toggle(p: &crate::theme::Pal, key: &str, glyph: &'static rune::Icon, help: &str, on: bool, run: impl Fn(&mut App, &mut Tx) + 'static) -> El {
    IconButton::new(p, key, glyph, help)
        .size(IconButtonSize::Sm)
        .toggle(ToggleKind::Switch(on))
        .focus_stop()
        .keeps_text_selection()
        .on_press(run)
}

fn bar_button_disabled(p: &crate::theme::Pal, key: &str, glyph: &'static rune::Icon, help: &str) -> El {
    IconButton::new(p, key, glyph, help)
        .size(IconButtonSize::Sm)
        .disabled(true)
        .el()
}

/// A title bar button's press, which stays live over a drawer: the drawer closes, then the
/// button acts, as a window shortcut does over it (`keys::on_key`). The sidebar and outline
/// toggles answer a drawer through `App::toggle_drawer`.
pub(super) fn act(f: fn(&mut App, &mut Tx)) -> impl Fn(&mut App, &mut Tx) + 'static {
    move |s, tx| {
        s.close_layers(tx);
        s.board.tags_menu_open = false;
        s.board_clear_tag_drag();
        f(s, tx);
    }
}

/// The corner's leading padding, gap after the window dots (when shown), and total width.
const CORNER_PL: f32 = if DOTS_W > 0.0 { 14.0 } else { 8.0 };
const CORNER_GAP: f32 = if DOTS_W > 0.0 { 10.0 } else { 0.0 };
pub(super) const CORNER_W: f32 = CORNER_PL + DOTS_W + CORNER_GAP + BUTTON + 8.0;

/// The window's top-left corner: the window dots and the sidebar toggle. It lies over the
/// window, outside the sidebar, which leaves room for it at its top, as the title bar does when
/// the sidebar is closed. So there is one toggle, and it stays under the pointer while the
/// sidebar comes and goes. Its icons centre on the bar's middle.
pub fn corner(v: V) -> El {
    let p = v.p;
    let sidebar_action = match v.s.mode {
        Mode::Map => "map.toggle-sidebar",
        Mode::Preview => "reader.toggle-sidebar",
        Mode::Source | Mode::Board => "app.toggle-sidebar",
    };
    let sidebar_tip = v.s.keymap.tip(crate::commands::sidebar_name(v.s), sidebar_action);
    super::quiet_chrome(
        row()
            .key("left-zone")
            .pin(Some(0.0), Some(0.0), None, None)
            .w(CORNER_W)
            .paint_order(37)
            .h(BAR_H)
            .pl(CORNER_PL)
            .pr(8.0)
            .gap(CORNER_GAP)
            .center_y()
            .window_drag()
            .preserve_focus_on_press(true)
            .children((DOTS_W > 0.0).then(|| dots(p)))
            .child(bar_toggle(p, "toggle-left", &SIDEBAR_LEFT, &sidebar_tip, v.left_visible() || v.left_over(), |s: &mut App, tx| s.toggle_left(tx)).no_window_drag()),
        v,
    )
}

/// The room under the corner, at the sidebar's top or the title bar's start.
pub fn corner_room() -> El {
    el().key("corner-room").h(BAR_H)
}

/// The title bar, or zen mode's bar. Entering or leaving zen mode, the old bar goes at once and
/// the new one fades in where it stays.
pub fn titlebar(v: V) -> El {
    if v.focus() { focus_bar(v) } else { bar(v) }.transition(super::swap())
}

fn bar(v: V) -> El {
    let left_visible = v.left_visible();
    // The note's folder and name start where the page does: after the sidebar, or after the
    // window corner's buttons when it is closed.
    let mut title = row().key("title").grow(1.0).min_w(0.0).h(BAR_H).pl(if left_visible { 20.0 } else { 6.0 }).pr(8.0).center_y().clip_rounded(0.0);
    // Hide the crumb while the narrow overlay sidebar drawer covers the left half of the bar
    // (`FINDMODEL`), so the drawer edge never slices the note path mid-character.
    if v.has_doc() && !v.left_over() {
        title = title.child(super::editor::crumb(v));
    } else if v.is_attachments() && !v.left_over() {
        title = title.child(super::attachments::crumb(v));
    }

    let right = if v.is_attachments() {
        super::attachments::bar_tools(v)
    } else {
        actions(
            v,
            row()
                .key("right-zone")
                .h(BAR_H)
                .pl(6.0)
                .pr(8.0)
                .gap(4.0)
                .center_y()
                .role("toolbar")
                .label("View controls")
                .focus_group(),
        )
    };
    let slide = super::tokens::motion::drawer_spring();

    // A press on the bar's buttons, or a drag of the window by it, leaves the keyboard where
    // it was: the caret stays in the note. The rename field still takes focus.
    super::quiet_chrome(
        row()
            .key("titlebar")
            .h(BAR_H)
            .w_full()
            .window_drag()
            .preserve_focus_on_press(true)
            .paint_order(3)
            .child(corner_room().w(if left_visible { 0.0 } else { CORNER_W }).motion(slide))
            .child(title)
            .child(right)
            .child(el().w(v.trailing)),
        v,
    )
}

/// The bar's buttons for the shown note, split into three sections separated by hairlines:
/// `[mode-specific tools] | [mode switches] | [global all-mode actions (Find, Help, Zen, Outline)]`.
/// Keeping mode switches and global actions on the right means none of them moves when the mode
/// changes. In zen mode (the floating pill) the outline toggle is left out and the zen button
/// shows as on.
fn actions(v: V, mut r: El) -> El {
    let p = v.p;
    let s = v.s;
    let zen = v.focus();
    let tip = |name: &str, id: &str| s.keymap.tip(name, id);
    if !v.has_doc() {
        return r;
    }

    // 1. Mode-specific buttons (left section).
    let mut has_mode_tools = false;
    match s.mode {
        Mode::Preview => {
            if s.active_locked() {
                r = r.child(bar_button_disabled(p, "copy-all", &COPY, "Unlock note to copy"));
            } else {
                let all = tip("Copy the whole note", "reader.copy-all");
                r = r.child(bar_button(p, "copy-all", &COPY, &all, act(|s, tx| s.copy_all(tx))));
            }
            let wide = s.wide();
            let (glyph, name) = if wide { (&NARROW, "Use readable width") } else { (&WIDEN, "Use full width") };
            let help = tip(name, "reader.toggle-wide");
            r = r.child(bar_toggle(p, "wide", glyph, &help, wide, act(|s, _| s.toggle_wide())));
            has_mode_tools = true;
        }
        Mode::Map => {
            if s.active_locked() {
                r = r.child(bar_button_disabled(p, "map-layout", &LAYOUT_RIGHT, "Unlock the note to change its layout"));
            } else {
                let lay = s.map_tree().opts.layout;
                let help = tip("Layout", "map.layout");
                let layout = bar_toggle(p, "map-layout", icon_of(lay), &help, s.layer_is(Kind::Layouts), act(|s, tx| s.open_layouts(tx)));
                r = r.child(layout.on_layout_tx(|s: &mut App, [x, _, w, _], _| s.map.layout_button_right = x + w));
                let help = tip("Fit the map", "map.fit");
                r = r.child(bar_button(p, "map-fit", &FIT, &help, act(|s, tx| s.map_fit(tx))));
            }
            has_mode_tools = true;
        }
        Mode::Board => {
            if !s.active_locked() {
                r = r.child(bar_button(
                    p,
                    "board-add-column",
                    &PLUS,
                    "Add column",
                    act(|s, tx| s.board_start_add_column(tx)),
                ));
                has_mode_tools = true;
                let (t, model) = s.board_model();
                let (_, total) = model.stats(&t);
                if total > 0 {
                    let filters = s.board_filters();
                    let hide_tip = if filters.hide_done { "Show done tasks" } else { "Hide done tasks" };
                    r = r.child(bar_toggle(
                        p,
                        "board-filter-done",
                        &CIRCLE_DASHED,
                        hide_tip,
                        filters.hide_done,
                        act(|s, tx| s.board_toggle_hide_done(tx)),
                    ));
                    if !model.primary_tags(&t).is_empty() {
                        r = r.child(bar_toggle(
                            p,
                            "board-swimlanes",
                            &ROWS,
                            "Swimlanes by tag",
                            s.board_swimlanes(),
                            act(|s, tx| s.board_toggle_swimlanes(tx)),
                        ));
                        let tags_active = s.board.tags_menu_open || filters.has_tag_filtering();
                        let tags_btn = bar_toggle(
                            p,
                            "board-tags-btn",
                            &TAG,
                            "Filter and order tags",
                            tags_active,
                            |s, tx| {
                                s.close_layers(tx);
                                s.board_toggle_tags_menu(tx);
                            },
                        )
                        .on_layout_tx(|s: &mut App, rect, tx| s.board_tags_btn_laid_out(rect, tx));
                        r = r.child(tags_btn);
                    }
                }
            }
        }
        Mode::Source => {
            let set = s.settings();
            let name = if set.paragraph_focus { "Turn off paragraph focus" } else { "Turn on paragraph focus" };
            let help = tip(name, "writer.paragraph-focus");
            r = r.child(bar_toggle(p, "paragraph-focus", &PARAGRAPH, &help, set.paragraph_focus, act(|s, tx| s.toggle_paragraph_focus(tx))));
            let name = if set.typewriter_scroll { "Turn off typewriter scrolling" } else { "Turn on typewriter scrolling" };
            let help = tip(name, "writer.typewriter");
            r = r.child(bar_toggle(p, "typewriter", &TYPEWRITER, &help, set.typewriter_scroll, act(|s, tx| s.toggle_typewriter(tx))));
            let help = tip("Use next font", "writer.next-font");
            r = r.child(bar_button(p, "next-font", &FONT, &help, act(|s, tx| s.next_font(tx))));
            has_mode_tools = true;
        }
    }

    if has_mode_tools {
        r = r.child(super::components::bar_sep(p, "bar-sep", 16.0));
    }

    // 2. Mode switches (middle section: Source, Preview, Map, and Board on kanban notes).
    // Uses `segmented_toolbar` (`role("group")` + `role("switch")`, not `radiogroup` / `radio`)
    // so Left/Right arrow navigation inside `right-zone` moves the highlight without auto-switching
    // modes; sits flush as outlined bar toggle buttons (no sunken track) matching sibling bar
    // toggles, gliding the outlined indicator + clipped active-ink sweep on `TAB_SLIDE_SPRING` for
    // pointer clicks, snapping instantaneously on keyboard switches (`P-MOT-04`, `P-MOT-01`), and
    // disabling inactive modes on locked notes with an explanatory `disabled_reason` tooltip.
    let locked = s.active_locked();
    let is_kanban = s.active_is_kanban();
    let mut mode_segs = Vec::with_capacity(4);
    for (m, key, glyph, name) in [
        (Mode::Source, "mode-source", &CODE, "Source"),
        (Mode::Preview, "mode-preview", &EYE, "Preview"),
        (Mode::Map, "mode-map", &MAP, "Map"),
        (Mode::Board, "mode-board", &KANBAN, "Board"),
    ] {
        if m == Mode::Board && !is_kanban {
            continue;
        }
        let on = s.mode == m;
        let help = if on { name.to_string() } else { tip(crate::commands::show_name(m), crate::commands::mode_action(m)) };
        let disabled_reason = (locked && !on).then_some("Unlock note to switch mode");
        mode_segs.push(
            seg_icon(glyph, on, act(crate::commands::show(m)))
                .key(key)
                .help(help)
                .disabled_reason(disabled_reason),
        );
    }
    r = r.child(segmented_toolbar(p, "modes", "Mode", mode_segs, s.mode_source));
    r = r.child(super::components::bar_sep(p, "bar-sep-global", 16.0));

    // 3. Global all-mode actions (right section: Find, Help, Zen, Outline).
    if s.active_locked() {
        r = r.child(bar_button_disabled(p, "find", &SEARCH, "Unlock note to find"));
    } else {
        let find_action = match s.mode {
            Mode::Preview => "reader.find",
            Mode::Map => "map.find",
            Mode::Board => "board.find",
            Mode::Source => "writer.find",
        };
        let find = tip("Find in note", find_action);
        r = r.child(bar_toggle(p, "find", &SEARCH, &find, s.reader.find.open, act(|s, tx| s.toggle_find(tx))));
    }
    let help_action = match s.mode {
        Mode::Preview => "reader.help",
        Mode::Map => "map.help",
        Mode::Board => "board.help",
        Mode::Source => "app.help",
    };
    let help = tip("Show shortcuts", help_action);
    r = r.child(bar_button(p, "help", &HELP, &help, act(|s, tx| s.toggle_help(tx))));
    let help = tip(crate::commands::zen_name(s), if zen { "app.escape" } else { "app.focus-mode" });
    r = r.child(bar_toggle(p, "focus", &FOCUS, &help, zen, act(|s, tx| s.toggle_focus(tx))));
    if !zen {
        let outline_action = match s.mode {
            Mode::Map => "map.toggle-outline",
            Mode::Preview => "reader.toggle-outline",
            Mode::Source | Mode::Board => "app.toggle-outline",
        };
        let outline = tip(crate::commands::outline_name(s), outline_action);
        r = r.child(bar_toggle(p, "toggle-right", &SIDEBAR_RIGHT, &outline, v.right_visible() || v.right_over(), |s: &mut App, tx| s.toggle_right(tx)));
    }
    r
}

/// The width of zen mode's pill in the widest mode (Board on a tagged kanban note): eleven buttons
/// (`actions`), two hairline dividers, their gaps and its padding.
const PILL_ROOM: f32 = 11.0 * (BUTTON + 4.0) + 2.0 * (1.0 + 4.0) + 8.0;

/// Zen mode's bar: the word count and how to leave, centred in the band above the text, so
/// nothing covers it; the window dots and a button to leave show under the pointer.
fn focus_bar(v: V) -> El {
    let p = v.p;
    let show_words = !matches!(v.s.mode, crate::app::Mode::Map | crate::app::Mode::Board);
    let wc = v.s.word_count().words;
    let count = format!("{} {}", super::editor::group(wc), if wc == 1 { "word" } else { "words" });
    // The hint stays 16 pt clear of the pill and the dots, which show under the pointer. It is
    // centred on the window when that leaves the pill its room, else centred in the room left
    // of the pill. A window too narrow even for that shows only the word count (or hides the hint
    // in Map/Board where word count is omitted). The room is the wider pill's, the preview's, in
    // both modes, so the hint does not move when the mode does.
    // The pill's right margin and the gap before the window's trailing room are 10 and 8.
    let right = PILL_ROOM + 10.0 + 8.0 + v.trailing + 16.0;
    let left = 14.0 + super::components::DOTS_W + 16.0;
    let full = if show_words {
        format!("{count} · Esc to leave zen mode")
    } else {
        "Esc to leave zen mode".to_string()
    };
    let fallback = if show_words { count } else { String::new() };
    let w = rune::text::measure(&full, &[], sans(12.0, 400.0), None).0;
    let (words, left) = if w <= v.vw - 2.0 * right {
        (full, right)
    } else {
        (if w <= v.vw - left - right { full } else { fallback }, left)
    };
    let hint = super::quiet_chrome(
        row()
            .key("focus-hint")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .pl(left)
            .pr(right)
            .justify_center()
            .center_y()
            .inert()
            .child(label(words, sans(12.0, 400.0), p.mute)),
        v,
    );
    let pill_shown = if v.s.chrome_receded() || v.s.zen_edge_open().is_some() { 0.0 } else { 1.0 };
    let inner = row()
        .key("focus-inner")
        .h(BAR_H)
        .w_full()
        .pl(14.0)
        .gap(8.0)
        .center_y()
        .child(dots(p).group_opacity(0.0, pill_shown))
        .child(el().grow(1.0))
        .child(
            // The title bar's buttons on a floating pill in the top-right corner. Apply
            // `group_opacity` directly on the pill rather than on `focus-inner` (`h = 40`) so
            // its shadow is never clipped to a rectangular band during opacity transitions.
            // Mutually exclusive with Zen floating edge panels (`P-ZEN-01`).
            actions(
                v,
                super::components::toolbar_surface(
                    row()
                        .key("zen-actions")
                        .h(super::tokens::size::CONTROL_DIALOG)
                        .px(4.0)
                        .gap(4.0)
                        .center_y()
                        .radius(super::tokens::radius::FIELD)
                        .role("toolbar")
                        .label("View controls")
                        .focus_group(),
                    p,
                    1.0,
                )
                .group_opacity(0.0, pill_shown)
                .group_focus_within("titlebar")
                .mr(8.0)
                .no_window_drag(),
            ),
        )
        .child(el().w(v.trailing));
    let zen = super::tokens::motion::zen_spring();
    el().key("titlebar")
        .h(BAR_H)
        .w_full()
        .window_drag()
        .preserve_focus_on_press(true)
        .hover_group()
        .hover_motion(zen, zen)
        .on_hover_change(|s: &mut App, inside, tx| s.zen_actions_hover(inside, tx))
        .on_focus_within_change(|s: &mut App, focused, tx| s.zen_actions_focus(focused, tx))
        .child(hint)
        .child(inner)
}
