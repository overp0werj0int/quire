//! Kanban card input-multiselect Tag Picker (`Layer::TagPicker`, `t`): a `Ctrl+K`-style modal
//! with removable selected-tag pills, live search/create input, Tab tag completion, Space/click
//! multi-toggling in one pass, and results split into `Board` and `All notes` sections.

use rune::{El, Key, KeyEvent, ScrollSpec, Tx, col, el, icon, row, text, text_input};

use super::V;
use super::components::{Button, Highlight, checkbox_box, dialog_frame, key_hint, tag_badge};
use super::icons::{CLOSE, PLUS};
use super::layer::Card;
use super::styles::{self, nav};
use super::tokens::{radius, size, space};
use crate::app::App;
use crate::board_app::{TagPickerRow, TagRowKind, sanitize_tag_input, tag_picker_rows};
use crate::layer::TagPicker;
use crate::roles::Roles;

const ROW_H: f32 = size::MENU_ROW;
const ROW_GAP: f32 = space::GAP_MICRO;
const LIST_PAD: f32 = space::PX_4;
const FOOT_H: f32 = 36.0;
const LAYER_BOTTOM: f32 = 20.0;

pub(super) fn tag_picker(v: V, tp: &TagPicker) -> Card {
    let p = v.p;
    let c = Roles::new(p);
    let rows = tag_picker_rows(tp);
    let idx = tp.idx.min(rows.len().saturating_sub(1));

    // Header: [tags] badge + selected pills (wrap cleanly) + search input.
    let mut input_row = row()
        .key("tag-picker-head")
        .w_full()
        .px(space::PX_12)
        .py(space::PX_10)
        .gap(space::PX_6)
        .flex_wrap()
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], p.line)
        .border_layout()
        .child(tag_badge(p, if tp.targets.len() > 1 { format!("tags · {}", tp.targets.len()) } else { "tags".into() }));

    for (pi, tg) in tp.selected.iter().enumerate() {
        let tg_rm = tg.clone();
        let pill = row()
            .key(format!("tag-picker-pill:{pi}"))
            .h(size::CONTROL_BAR)
            .pl(space::PX_6)
            .pr(space::PX_4)
            .gap(space::PX_2)
            .center_y()
            .radius(radius::INNER)
            .fill(p.soft)
            .border(1.0, p.acc.alpha(0.35))
            .border_layout()
            .child(text(format!("#{tg}")).font(styles::sans(styles::scale::SMALL, styles::weight::MEDIUM)).color(p.acc))
            .child(
                row()
                    .key(format!("tag-picker-pill-rm:{pi}"))
                    .size(16.0, 16.0)
                    .center()
                    .radius(radius::INNER)
                    .hover(p.hover)
                    .cursor(rune::Cursor::Pointer)
                    .role("button")
                    .label(format!("Remove #{tg}"))
                    .on_press_tx(move |s: &mut App, tx| {
                        s.tag_picker_toggle(&tg_rm, false);
                        tx.focus("tag-picker-input", false);
                    })
                    .child(icon(&CLOSE, 10.0).color(p.acc)),
            );
        input_row = input_row.child(pill);
    }

    input_row = input_row.child(
        text_input(&tp.q, nav(styles::scale::CONTROL, false))
            .key("tag-picker-input")
            .single_line()
            .px(2.0)
            .py(1.0)
            .grow(1.0)
            .min_w(140.0)
            .color(p.ink)
            .label("Filter or add tags")
            .placeholder("Filter or add tags…", super::styles::placeholder_ink(p))
            .caret(p.ink, p.sel)
            .on_edit(tag_field)
            .on_input_change(|s: &mut App, _| {
                if let Some(tp) = s.tag_picker_mut() {
                    tp.idx = 0;
                }
            })
            .on_input_key(on_tag_key),
    );

    // Split results list: BOARD section, ALL NOTES section, and optional Create row.
    let mut list = col()
        .key("tag-picker-items")
        .w_full()
        .padding(LIST_PAD)
        .gap(ROW_GAP)
        .role("listbox")
        .label("Tags");

    let mut shown_board_hdr = false;
    let mut shown_all_hdr = false;
    for (i, item) in rows.iter().enumerate() {
        if item.kind == TagRowKind::Board && !shown_board_hdr {
            shown_board_hdr = true;
            list = list.child(section_hdr(p, "tag-sec-board", "Board"));
        } else if item.kind == TagRowKind::All && !shown_all_hdr {
            shown_all_hdr = true;
            list = list.child(section_hdr(p, "tag-sec-all", "All notes"));
        }
        let checked = tp.selected.iter().any(|t| t.eq_ignore_ascii_case(&item.tag));
        let active = i == idx;
        list = list.child(tag_row(p, &c, i, item, checked, active));
    }

    if rows.is_empty() {
        list = list.child(
            row()
                .w_full()
                .h(48.0)
                .center()
                .child(text("Type a tag name and press Enter to add").font(styles::small()).color(p.mute)),
        );
    }

    let list_max_h = (v.vh - (v.vh * 0.14).round() - 90.0 - FOOT_H - LAYER_BOTTOM).clamp(160.0, 360.0);
    let scroll = col()
        .key("tag-picker-scroll")
        .w_full()
        .max_h(list_max_h)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .scroll_fade(rune::ScrollFade::strength(6.0).full_at(0.5).linear())
        .child(list);

    let foot = row()
        .key("tag-picker-foot")
        .w_full()
        .h(FOOT_H)
        .px(space::PX_12)
        .gap(space::GAP_CONTROL)
        .center_y()
        .border_sides([1.0, 0.0, 0.0, 0.0], p.line)
        .border_layout()
        .child(key_hint(p, "Tab", "complete", p.mute))
        .child(key_hint(p, "Space", "toggle", p.mute))
        .child(key_hint(p, "Enter", "add / apply", p.mute))
        .child(key_hint(p, "Esc", "cancel", p.mute))
        .child(el().grow(1.0))
        .child(
            Button::primary(p, "tag-picker-apply", "Apply")
                .sm()
                .on_press(|s: &mut App, tx| s.tag_picker_apply(tx)),
        );

    let top = (v.vh * 0.14).round();
    let card = dialog_frame(p, "tag-picker-card", Some(size::DIALOG_W_PALETTE)).child(
        col()
            .key("tag-picker")
            .w_full()
            .radius(radius::DIALOG)
            .clip_rounded(radius::DIALOG)
            .role("dialog")
            .label("Edit card tags")
            .child(input_row)
            .child(scroll)
            .child(foot),
    );

    let plane = col().items_center().pt(top).px(space::DIALOG_MARGIN).pb(LAYER_BOTTOM);

    Card { el: card, plane: Some(plane) }
}

fn section_hdr(p: &crate::theme::Pal, key: &'static str, title: &'static str) -> El {
    row()
        .key(key)
        .w_full()
        .h(22.0)
        .px(space::PX_8)
        .center_y()
        .child(styles::caption(title, true, p))
}

fn tag_row(
    p: &crate::theme::Pal,
    c: &Roles,
    i: usize,
    item: &TagPickerRow,
    checked: bool,
    active: bool,
) -> El {
    let tg = item.tag.clone();
    let mut inner = row()
        .key(format!("tag-picker-row:{i}"))
        .w_full()
        .h(ROW_H)
        .px(space::PX_8)
        .gap(space::GAP_CONTROL)
        .center_y()
        .radius(radius::CONTROL)
        .cursor(rune::Cursor::Pointer)
        .role("option")
        .focus_selected(checked)
        .label(format!("#{}", item.tag));

    if item.kind == TagRowKind::Create {
        inner = inner
            .child(icon(&PLUS, 13.0).color(p.acc))
            .child(text(format!("Create #{}", item.tag)).font(nav(styles::scale::CONTROL, true)).color(p.acc))
            .child(el().grow(1.0));
    } else {
        inner = inner
            .child(checkbox_box(p, checked))
            .child(tag_badge(p, format!("#{}", item.tag)))
            .child(el().grow(1.0));
        if let Some(n) = item.count {
            inner = inner.child(
                text(n.to_string())
                    .font(styles::small().features(styles::INTER_FEATURES_TNUM))
                    .color(c.faint),
            );
        }
    }

    let tg_click = tg;
    Highlight::controlled(p, active)
        .apply(
            inner
                .on_hover(move |s: &mut App| {
                    if let Some(tp) = s.tag_picker_mut() {
                        tp.idx = i;
                    }
                })
                .on_press_tx(move |s: &mut App, tx| {
                    s.tag_picker_toggle(&tg_click, true);
                    tx.focus("tag-picker-input", false);
                }),
        )
}

fn tag_field(s: &mut App) -> &mut rune::TextEdit {
    if s.tag_picker().is_some() {
        return &mut s.tag_picker_mut().expect("checked above").q;
    }
    s.field("tag-picker-closed", String::new)
}

fn on_tag_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let m = ev.mods;
    if m.logo {
        return false;
    }
    // Esc clears non-empty search query first, then closes without writing.
    if ev.key == Key::Escape {
        if let Some(tp) = s.tag_picker_mut()
            && !tp.q.text.is_empty()
        {
            tp.q = rune::TextEdit::new("");
            tp.idx = 0;
            return true;
        }
        s.dismiss(tx);
        return true;
    }
    // Ctrl+Enter applies immediately and closes.
    if ev.key == Key::Enter && m.cmd && !m.alt && !m.shift {
        let pending = s.tag_picker().map(|tp| sanitize_tag_input(&tp.q.text)).unwrap_or_default();
        if !pending.is_empty() {
            let rows = s.tag_picker().map(tag_picker_rows).unwrap_or_default();
            let pick = s
                .tag_picker()
                .and_then(|tp| rows.get(tp.idx.min(rows.len().saturating_sub(1))).map(|r| r.tag.clone()))
                .unwrap_or(pending);
            let already = s.tag_picker().is_some_and(|tp| tp.selected.iter().any(|t| t.eq_ignore_ascii_case(&pick)));
            if !already {
                s.tag_picker_toggle(&pick, true);
            }
        }
        s.tag_picker_apply(tx);
        return true;
    }
    if m.cmd || m.alt {
        return false;
    }
    let rows = s.tag_picker().map(tag_picker_rows).unwrap_or_default();
    match &ev.key {
        Key::Down => {
            if let Some(tp) = s.tag_picker_mut()
                && !rows.is_empty()
            {
                tp.idx = (tp.idx + 1) % rows.len();
                tx.scroll_into_view(format!("tag-picker-row:{}", tp.idx));
            }
            true
        }
        Key::Up => {
            if let Some(tp) = s.tag_picker_mut()
                && !rows.is_empty()
            {
                tp.idx = if tp.idx == 0 { rows.len() - 1 } else { tp.idx - 1 };
                tx.scroll_into_view(format!("tag-picker-row:{}", tp.idx));
            }
            true
        }
        Key::Tab => {
            s.tag_picker_tab();
            true
        }
        Key::Text(t) if t == " " => {
            if let Some(tp) = s.tag_picker()
                && let Some(row) = rows.get(tp.idx.min(rows.len().saturating_sub(1)))
            {
                let tg = row.tag.clone();
                s.tag_picker_toggle(&tg, true);
            }
            true
        }
        Key::Enter => {
            let q_empty = s.tag_picker().is_none_or(|tp| tp.q.text.trim().is_empty());
            if q_empty {
                s.tag_picker_apply(tx);
            } else if let Some(tp) = s.tag_picker()
                && let Some(row) = rows.get(tp.idx.min(rows.len().saturating_sub(1)))
            {
                let tg = row.tag.clone();
                s.tag_picker_toggle(&tg, true);
            }
            true
        }
        Key::Backspace => {
            let empty = s.tag_picker().is_some_and(|tp| tp.q.text.is_empty());
            if empty {
                if let Some(tp) = s.tag_picker_mut() {
                    tp.selected.pop();
                }
                true
            } else {
                false
            }
        }
        _ => false,
    }
}
