//! Typora-style WYSIWYM live editor view (`Mode::Edit`).
//!
//! Renders non-active Markdown blocks through `ui::preview` (hiding `#`, `**`, `*`, `` ` ``,
//! `[text](url)`, fences, and drawing real tables, syntax-highlighted code blocks, clickable
//! task checkboxes, callouts, images, horizontal rules, and Mermaid diagrams) while rendering
//! the single active block in-place as a prose-styled live `text_input` ("editor") with
//! hanging syntax marks and Preview-matched heading scale.

use std::ops::Range;
use std::rc::Rc;

use rune::{Color, El, Key, KeyEvent, LineFill, ParagraphStyle, Span, TextEdit, TextHighlight, Tx, col, el, text_input};

use super::V;
use super::components::Hint;
use super::editor::{hang_gutter, with_edit_menu, writer_caret};
use super::preview::{self, Cx, Hl, Look, Tone};
use super::styles;
use crate::app::App;
use crate::keymap::Ctx;
use crate::page;
use crate::roles::Roles;
use crate::sheet::line_bytes;
use crate::writer::{self, Block as LineBlock, Ink, State as LineState};
use crate::wysiwym::{CaretPos, caret_on_first_line, caret_on_last_line};

/// Builds the full WYSIWYM live-editing page for `Mode::Edit`.
pub fn wysiwym(v: V) -> El {
    let s = v.s;
    let doc = s.doc();
    let look = Rc::new(preview::look(v));
    let col_geom = preview::column(v);
    let gaps = page::gaps(look.b, &doc.blocks);
    let find = match s.find_matcher() {
        Ok(Some(matcher)) => {
            let cur = s.find_matches().get(s.reader.find.cur).map(|m| (m.pid, m.k));
            Some(Hl::with_matcher(matcher, cur))
        }
        _ => None,
    };
    let active_lines = s.wysiwym_active_lines();
    let para_focus = s.settings().paragraph_focus;
    let pad_top = if s.settings().typewriter_scroll { v.vh * 0.5 } else { 0.0 };

    let mut page_col = col()
        .key("wysiwym")
        .w_full()
        .pt(pad_top);

    let cx = Cx::wysiwym(v, &look, &doc, find.as_ref());
    let tone = Tone::top(look.c.text, look.b, look.lead);

    if doc.blocks.is_empty() {
        let lines = active_lines.unwrap_or(0..1);
        page_col = page_col.child(active_block_row(v, &look, col_geom.width, col_geom.gutter, 0.0, lines));
        return page_col;
    }

    let mut active_rendered = false;
    for (i, bl) in doc.blocks.iter().enumerate() {
        let gap = gaps.get(i).copied().unwrap_or(0.0);

        // If an empty/newly-split active block sits in the blank gap *before* this block, mount
        // it right here in source-line order so typing after Enter never jumps to the bottom.
        if !active_rendered
            && let Some(ref al) = active_lines
            && al.end <= bl.lines.start
        {
            let split_gap = if i == 0 { 0.0 } else { page::r(look.b * 0.9) };
            page_col = page_col.child(active_block_row(v, &look, col_geom.width, col_geom.gutter, split_gap, al.clone()));
            active_rendered = true;
        }

        let overlaps_active = active_lines
            .as_ref()
            .is_some_and(|al| bl.lines.start < al.end && al.start < bl.lines.end);

        if overlaps_active {
            if !active_rendered {
                let al = active_lines.clone().unwrap_or_else(|| bl.lines.clone());
                page_col = page_col.child(active_block_row(v, &look, col_geom.width, col_geom.gutter, gap, al));
                active_rendered = true;
            }
            continue;
        }

        let line = bl.lines.start;
        let click_lines = bl.lines.clone();
        let row_key = s.row_key(&doc, i);
        let mut block_el = el()
            .key(format!("wysiwym-block:{line}"))
            .ml(col_geom.gutter)
            .w(col_geom.width)
            .cursor(rune::Cursor::Text)
            .on_press(move |s: &mut App, tx: &mut Tx| {
                s.touch_activity();
                s.wysiwym_activate_block(click_lines.clone(), CaretPos::EndOfFirstLine, tx);
            })
            .child(cx.top_block(bl, tone).w(col_geom.width));
        if para_focus && active_lines.is_some() {
            block_el = block_el.opacity(0.32);
        }
        page_col = page_col.child(
            el().key(format!("wysiwym-row:{row_key}"))
                .w_full()
                .pt(gap)
                .child(block_el)
                .on_layout_tx(move |s: &mut App, rect, tx| {
                    s.row_laid_out(&row_key, [rect[0] + col_geom.gutter, rect[1], col_geom.width, rect[3]], tx)
                })
                .on_secondary_press(move |s: &mut App, at, tx| {
                    s.open_menu(crate::layer::MenuOf::Block(line), (at.x, at.y), tx)
                }),
        );
    }

    // Trailing active block (e.g. brand-new empty paragraph after the last block).
    if !active_rendered
        && let Some(al) = active_lines
    {
        let split_gap = page::r(look.b * 0.9);
        page_col = page_col.child(active_block_row(v, &look, col_geom.width, col_geom.gutter, split_gap, al));
    }

    page_col
}

/// Computes WYSIWYM prose spans, strikes, line fills (quote bar / code bg), and paragraph styles
/// (hanging syntax marks + Preview-matched heading line heights) for the active block.
fn wysiwym_block_styling(
    text: &str,
    b: f32,
    ink: &Ink,
    c: &Roles,
    gutter: f32,
    resolves: &dyn Fn(&str) -> bool,
) -> (Vec<Span>, Vec<(usize, usize, Option<Color>)>, Vec<LineFill>, Vec<ParagraphStyle>) {
    let mut spans = Vec::new();
    let mut strikes = Vec::new();
    let mut line_fills = Vec::new();
    let mut para_styles = Vec::new();

    let mut st = LineState::default();
    let mut at = 0usize;
    for (i, ln) in text.split('\n').enumerate() {
        let line_end = at + ln.len();
        let in_fence_before = matches!(st.block, LineBlock::Fence(_, _));
        let (styled, next_st) = writer::line(ln, i == 0, st, b, ink, resolves);
        let is_fence_line = in_fence_before || matches!(next_st.block, LineBlock::Fence(_, _));
        let heading = writer::atx(ln);
        let is_quote = writer::quote(ln).is_some();

        // Upgrade ATX heading spans to Preview's exact prose heading sizes (1.93 / 1.57 / 1.29 / 1.14 × B)
        // so switching a heading between rendered and editing keeps identical scale and rhythm.
        let heading_override = heading.map(|(level, _, _)| {
            let (h_size, h_lead) = page::heading_type(b, level);
            (h_size, page::line(h_size, h_lead))
        });

        for mut sp in styled.spans {
            sp.start += at as u32;
            sp.end += at as u32;
            if let Some((h_size, _)) = heading_override {
                sp.size = Some(h_size);
            }
            spans.push(sp);
        }
        for (sa, sb, col) in styled.strikes {
            strikes.push((sa + at, sb + at, Some(col)));
        }

        if is_quote && line_end > at {
            line_fills.push(LineFill::new(at, line_end).left_bar(2.5, crate::roles::mix(c.accent, c.bg, 0.35)));
        } else if is_fence_line && line_end > at {
            line_fills.push(LineFill::new(at, line_end).bg(c.code_bg).radius(4.0));
        }

        let mut ps = writer::paragraph_style(styled.hang, gutter);
        if let Some((_, h_lh)) = heading_override {
            ps = ps.line_height(h_lh);
        }
        para_styles.push(ps);

        st = next_st;
        at = line_end + 1;
    }

    (spans, strikes, line_fills, para_styles)
}

/// Renders the active block's live prose `text_input` ("editor") in-place inside the reading column.
fn active_block_row(v: V, look: &Look, width: f32, room: f32, gap: f32, lines: Range<usize>) -> El {
    let s = v.s;
    let p = v.p;
    let c = &look.c;
    let ink = Ink::new(c);
    let doc_text = s.active_text();
    let fallback = TextEdit::new("");
    let edit = s.wysiwym_active_edit().unwrap_or(&fallback);
    let block_text = edit.text.as_str();
    let style = styles::note(look.family, look.b, page::line(look.b, look.lead));
    let gutter = if block_text.is_empty() { 0.0 } else { hang_gutter(look.b).min(room) };
    let resolves = |t: &str| s.names.resolve(t).is_some();
    let (spans, strikes, line_fills, para_styles) = wysiwym_block_styling(block_text, look.b, &ink, c, gutter, &resolves);

    let mut marks = Vec::new();
    let caret = edit.focus.min(block_text.len());
    let at = if caret < block_text.len() {
        Some(caret..caret + block_text[caret..].chars().next().map_or(1, char::len_utf8))
    } else {
        block_text[..caret].chars().next_back().map(|ch| caret - ch.len_utf8()..caret)
    };
    if let Some(r) = at {
        marks.push(TextHighlight::new(r, Color::TRANSPARENT).key(crate::writer_app::CARET));
    }

    // Highlight Find matches falling inside this active block so Find works identically across
    // rendered and live-edited blocks.
    if s.find_query().is_some() {
        let block_bytes = line_bytes(doc_text, &lines);
        let cur = s.reader.find.cur;
        for (k, r) in s.source_matches().into_iter().enumerate() {
            if r.start < block_bytes.start || r.end > block_bytes.end {
                continue;
            }
            let local = (r.start - block_bytes.start)..(r.end - block_bytes.start);
            if local.is_empty() || local.end > block_text.len() {
                continue;
            }
            if k == cur
                && let Some(n) = s.reader.reveal.place_n()
            {
                marks.push(TextHighlight::new(local.clone(), Color::TRANSPARENT).key(crate::reader::place_key(n)));
            }
            marks.push(if k == cur {
                TextHighlight::new(local, c.find_current).color(c.find_current_text).key(crate::reader::FIND_CUR)
            } else {
                TextHighlight::new(local, c.find)
            });
        }
    }

    let input = text_input(edit, style)
        .key("editor")
        .w_full()
        .color(ink.text);
    let input = writer_caret(input, c)
        .hint("Start writing…", c.ghost)
        .spellcheck(s.settings().spellcheck)
        .label("Note")
        .spans(spans)
        .strikes(strikes)
        .line_fills(line_fills)
        .text_highlights(marks)
        .on_edit(|s: &mut App| {
            s.editor_accessed = true;
            s.wysiwym_cur_edit()
        })
        .on_input_change(|s: &mut App, tx: &mut Tx| {
            s.wysiwym_sync_from_edit(tx);
        })
        .on_focus_change(|s: &mut App, focused, _| {
            if !focused {
                s.wake_quiet_typing(false);
            }
        })
        .on_window_focus(|s: &mut App, focused, _| {
            if !focused {
                s.wake_quiet_typing(false);
            }
        })
        .on_input_paste(|s: &mut App, content, tx| s.paste_content(content, tx))
        .on_input_key(on_wysiwym_key);
    let input = with_edit_menu(input, "editor")
        .paragraph_styles(para_styles)
        .on_layout_tx(|s: &mut App, r, tx| s.field_laid_out(r, tx));

    // Whisper-quiet 2 pt accent rail placed outside the full hanging gutter so it always sits
    // behind (left of) hanging heading marks, list dashes, checkboxes, and quote prefixes without
    // jumping horizontally between blocks.
    let rail_gutter = hang_gutter(look.b).min(room);
    let rail_x = (room - rail_gutter - 10.0).max(4.0);
    let rail = el()
        .key("wysiwym-active-rail")
        .pin(Some(rail_x), Some(gap + 2.0), None, Some(2.0))
        .w(2.0)
        .radius(1.0)
        .fill(p.acc.alpha(0.35))
        .inert();

    let host = el()
        .key("wysiwym-active")
        .ml(room - gutter)
        .w(width + gutter)
        .on_press(|_: &mut App| {})
        .child(super::focus::note_box(el().w_full()).child(input));

    el().key(format!("wysiwym-active-row:{}", lines.start))
        .w_full()
        .pt(gap)
        .child(rail)
        .child(host)
}

fn is_typing_key(ev: &KeyEvent) -> bool {
    if crate::focus::chord(ev) {
        return false;
    }
    matches!(ev.key, Key::Text(_) | Key::Enter | Key::Backspace | Key::Delete | Key::Tab)
}

fn is_motion_or_edit_key(ev: &KeyEvent) -> bool {
    let m = ev.mods;
    match ev.key {
        Key::Text(_) => !m.ctrl && !m.cmd && !m.alt && !m.logo,
        Key::Enter
        | Key::Backspace
        | Key::Delete
        | Key::Tab
        | Key::Left
        | Key::Right
        | Key::Up
        | Key::Down
        | Key::Home
        | Key::End
        | Key::PageUp
        | Key::PageDown => true,
        _ => false,
    }
}

/// Key handler for the live active block `text_input` ("editor") in `Mode::Edit`.
fn on_wysiwym_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    s.key_moved = true;
    s.wstate.follow = true;
    if !matches!(ev.key, Key::Escape) && !crate::focus::chord(ev) {
        s.zen_record_keystroke();
    }
    if is_typing_key(ev) {
        s.quiet_record_typing(tx);
    }
    if matches!(ev.key, Key::Escape) {
        if s.ac_dismiss() {
            return true;
        }
        return s.writer_escape(tx);
    }

    // Inline autocomplete popover navigation (`[[`, `#tag`, URLs).
    if s.ac_active() {
        if ev.mods == rune::Mods::default() {
            match ev.key {
                Key::Down => {
                    s.ac_step(true);
                    return true;
                }
                Key::Up => {
                    s.ac_step(false);
                    return true;
                }
                Key::Enter | Key::Tab => {
                    s.ac_accept(None, tx);
                    return true;
                }
                _ => {}
            }
        } else if ev.mods == (rune::Mods { shift: true, ..Default::default() }) && ev.key == Key::Tab {
            s.ac_step(false);
            return true;
        }
    }

    // Cross-block and cross-mode Undo / Redo (`Ctrl+Z`, `Ctrl+Shift+Z`, `Ctrl+Y`).
    let primary_mod = (ev.mods.cmd || ev.mods.ctrl) && !ev.mods.alt && !ev.mods.logo;
    if primary_mod {
        let is_z = matches!(&ev.key, Key::Command('z')) || matches!(&ev.key, Key::Text(t) if t.eq_ignore_ascii_case("z"));
        let is_y = matches!(&ev.key, Key::Command('y')) || matches!(&ev.key, Key::Text(t) if t.eq_ignore_ascii_case("y"));
        if is_z {
            return s.wysiwym_undo(ev.mods.shift, tx);
        }
        if is_y && !ev.mods.shift {
            return s.wysiwym_undo(true, tx);
        }
    }

    // Plain-text paste (`Ctrl+Shift+V`).
    if (ev.mods.cmd || ev.mods.ctrl)
        && ev.mods.shift
        && !ev.mods.alt
        && !ev.mods.logo
        && (matches!(&ev.key, Key::Command('v')) || matches!(&ev.key, Key::Text(t) if t.eq_ignore_ascii_case("v")))
    {
        s.paste_plain(tx);
        return true;
    }

    // Ctrl+Home / Ctrl+End jump to the first / last block of the note.
    if (ev.mods.cmd || ev.mods.ctrl) && !ev.mods.alt && !ev.mods.shift && !ev.mods.logo && matches!(ev.key, Key::Home | Key::End) {
        let end = matches!(ev.key, Key::End);
        let doc = s.doc();
        if let Some(bl) = if end { doc.blocks.last() } else { doc.blocks.first() } {
            let lines = bl.lines.clone();
            s.wysiwym_activate_block(lines, if end { CaretPos::End } else { CaretPos::Start }, tx);
            let to = if end { s.reader.scroll.get()[1] } else { 0.0 };
            s.travel_commit(to, tx);
        }
        return true;
    }

    // Seamless cross-block navigation on unmodified Up/Down/Left/Right and Backspace at byte 0.
    if ev.mods == rune::Mods::default() {
        match ev.key {
            Key::PageUp | Key::PageDown => {
                s.scroll_page(matches!(ev.key, Key::PageDown), tx);
                return true;
            }
            Key::Up => {
                if let Some(ed) = s.wysiwym_active_edit()
                    && ed.anchor == ed.focus
                    && caret_on_first_line(&ed.text, ed.focus)
                    && s.wysiwym_step_block(false, tx)
                {
                    return true;
                }
            }
            Key::Down => {
                if let Some(ed) = s.wysiwym_active_edit()
                    && ed.anchor == ed.focus
                    && caret_on_last_line(&ed.text, ed.focus)
                    && s.wysiwym_step_block(true, tx)
                {
                    return true;
                }
            }
            Key::Left => {
                if let Some(ed) = s.wysiwym_active_edit()
                    && ed.anchor == 0
                    && ed.focus == 0
                    && s.wysiwym_step_block(false, tx)
                {
                    return true;
                }
            }
            Key::Right => {
                if let Some(ed) = s.wysiwym_active_edit()
                    && ed.anchor == ed.text.len()
                    && ed.focus == ed.text.len()
                    && s.wysiwym_step_block(true, tx)
                {
                    return true;
                }
            }
            Key::Backspace => {
                if let Some(ed) = s.wysiwym_active_edit()
                    && ed.anchor == 0
                    && ed.focus == 0
                    && s.wysiwym_backspace_at_start(tx)
                {
                    return true;
                }
            }
            Key::Enter => {
                if s.wysiwym_enter(tx) {
                    return true;
                }
            }
            _ => {}
        }
    }

    if is_motion_or_edit_key(ev) {
        s.note_editor_key(tx);
    }
    if s.writer_auto_pair_key(ev, tx) {
        return true;
    }

    // Standard writer formatting shortcuts (`Ctrl+B`, `Ctrl+I`, `Ctrl+L`, `Ctrl+Alt+1..6`, etc.).
    match s.keymap.lookup(Ctx::Writer, ev).iter().find_map(|a| crate::keys::handler(a.id)) {
        Some(run) => {
            run(s, tx);
            true
        }
        None => false,
    }
}
