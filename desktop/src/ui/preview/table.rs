//! Tables (BLK-59 to BLK-69, `P-PRV-04`): columns sized from their content, auto-numeric tabular
//! alignment, a raised mono header, a hairline frame and zebra rows; tall Preview tables cap height
//! with a sticky `thead`, wide tables scroll sideways with native right-edge `El::scroll_fade`,
//! and hovering or focusing reveals a top-right `mini_bar` with `Copy ⌄` (`Markdown`, `CSV`,
//! `TSV`) and `Expand` (full-width scrollable table inside `MiniCard`).

use rune::text::RichLayoutOptions;
use rune::{Align as RAlign, El, Live, ScrollFade, ScrollSpec, Shadow, TextCase, TextStyle, col, el, icon, row, text};

use super::code::copied;
use super::{Cx, Look, Rich, Tone};
use crate::app::App;
use crate::blocks::{Align, Table};
use crate::keymap;
use crate::layer::{ExpandedTable, MenuOf};
use crate::page::{self, line, r};
use crate::roles::Roles;
use crate::ui::V;
use crate::ui::components::{
    Button, Control, IconButton, IconButtonSize, MINI_BAR_H, MiniCard, key_hint, mini_bar, mini_button,
};
use crate::ui::icons;
use crate::ui::layer::Card;
use crate::ui::styles::{self, sans};
use crate::ui::tokens::{Zone, radius, space};

/// Maximum vertical height of an inline Preview table before it becomes internally scrollable with
/// a sticky `thead` (`P-PRV-04`). Short/medium tables (≤ ~10 body rows) keep natural height.
pub(super) fn inline_max_h(b: f32, vh: f32) -> f32 {
    let by_body = r(b * 28.0);
    let by_view = r(vh * 0.55);
    by_body.min(by_view).max(r(b * 14.0))
}

/// A table set for a column: its cells, styles and column widths.
pub(in crate::ui) struct Grid<'t> {
    t: &'t Table,
    tone: Tone,
    cell_style: TextStyle,
    head_style: TextStyle,
    px: f32,
    py: f32,
    /// The header's labels, upper case, as they measure.
    heads: Vec<String>,
    body: Vec<Vec<Rich>>,
    pub(in crate::ui) widths: Vec<f32>,
    /// The columns are wider than the room at their narrowest.
    pub(in crate::ui) scrolls: bool,
}

impl<'t> Grid<'t> {
    /// Table `t` in a column `avail` points wide.
    pub(in crate::ui) fn new(cx: &Cx, t: &'t Table, tone: Tone, avail: f32) -> Grid<'t> {
        let look = cx.look;
        let b = look.b;
        let cs = r(b * 0.94);
        let hs = r(b * 0.72);
        let cell_style = if look.typeset {
            look.prose(cs, 1.42).features("'lnum' 1, 'tnum' 1, 'kern' 1")
        } else {
            look.prose(cs, 1.45)
        };
        let mut head_style = if look.typeset {
            look.prose_weighted(cs, 700.0, 1.35).features("'lnum' 1, 'tnum' 1, 'kern' 1")
        } else {
            TextStyle::new(hs, 700.0).family(look.mono).lh(line(hs, 1.35)).tracking(0.8)
        };
        if !look.typeset && look.mono == crate::ui::styles::ui_mono_family() {
            head_style = head_style.features(crate::ui::styles::MONO_FEATURES);
        }
        let (px, py) = if look.typeset { (r(b * 0.85), r(b * 0.38)) } else { (r(b * 0.85), r(b * 0.55)) };
        let avg = page::avg_char(look.family) * cs;
        let n = t.header.len().max(t.aligns.len());
        let cell_tone = Tone { size: cs, lead: if look.typeset { 1.42 } else { 1.45 }, ..tone };
        let heads: Vec<String> = (0..n)
            .map(|i| {
                t.header.get(i).map_or(String::new(), |h| {
                    let p = crate::blocks::plain(h);
                    if look.typeset { crate::front_matter::typeset_prose(&p) } else { p.to_uppercase() }
                })
            })
            .collect();
        let body: Vec<Vec<Rich>> = t
            .rows
            .iter()
            .enumerate()
            .map(|(ri, rw)| (0..n).map(|i| rw.get(i).map_or_else(Rich::default, |runs| cx.rich_at(runs, cell_tone, t.row_pids.get(ri).and_then(|p| p.get(i)).copied()))).collect())
            .collect();
        let mut g = Grid { t, tone, cell_style, head_style, px, py, heads, body, widths: Vec::new(), scrolls: false };
        // Each column's natural width and minimum (BLK-63, BLK-64), padding included.
        let mut natural = vec![0f32; n];
        let mut min = vec![0f32; n];
        for i in 0..n {
            let head = rune::text::advance(&g.heads[i], head_style);
            let word = g.heads[i].split_whitespace().map(|w| rune::text::advance(w, head_style)).fold(0.0, f32::max);
            // omarky pads each cell's measure by 2 % and a point, and each column by 2 points.
            let widest = g.body.iter().map(|rw| rune::text::content_widths(&rw[i].text, &rw[i].spans, g.style_of(i)).1 * 1.02 + 1.0).fold(head, f32::max);
            natural[i] = (widest.min(r(34.0 * avg)) + 2.0 * px + 2.0).ceil();
            min[i] = natural[i].min((word + 2.0 * px + 2.0).max(10.0 * avg + 2.0 * px)).ceil();
        }
        (g.widths, g.scrolls) = page::table_widths(&natural, &min, avail, 24.0 * avg + 2.0 * px);
        g
    }

    fn numeric(&self, i: usize) -> bool {
        self.t.numeric.get(i).copied().unwrap_or(false) && matches!(self.t.aligns.get(i), None | Some(Align::None))
    }

    fn style_of(&self, i: usize) -> TextStyle {
        if self.numeric(i) { self.cell_style.features("'tnum' 1") } else { self.cell_style }
    }

    fn align(&self, i: usize) -> RAlign {
        match self.t.aligns.get(i) {
            Some(Align::Right) => RAlign::End,
            Some(Align::Center) => RAlign::Center,
            Some(Align::Left) => RAlign::Start,
            _ if self.numeric(i) => RAlign::End,
            _ => RAlign::Start,
        }
    }

    /// The header's height, then each body row's, as the frame lays them out.
    pub(in crate::ui) fn heights(&self) -> Vec<f32> {
        let anywhere = || RichLayoutOptions::new().wrap_anywhere();
        let cell_h = |text: &str, spans: &[rune::Span], style: TextStyle, w: f32| {
            let t = if text.is_empty() { " " } else { text };
            rune::text::measure_with(t, spans, style, Some((w - 2.0 * self.px).max(0.0)), anywhere()).1
        };
        let head = self.widths.iter().enumerate().map(|(i, &w)| cell_h(&self.heads[i], &[], self.head_style, w)).fold(0.0, f32::max);
        let rows = self.body.iter().map(|rw| rw.iter().enumerate().map(|(i, c)| cell_h(&c.text, &c.spans, self.style_of(i), self.widths[i])).fold(0.0, f32::max));
        std::iter::once(head).chain(rows).map(|h| h + 2.0 * self.py).collect()
    }

    /// The unframed table grid (header + first `rows` body rows), so map cards can place a
    /// `"+N more rows"` footer inside the same outer hairline frame.
    pub(in crate::ui) fn inner(self, cx: &Cx, rows: usize) -> El {
        self.inner_styled(cx, rows, "head".to_string(), false)
    }

    /// The unframed table grid with configurable header key and optional sticky `thead`.
    /// When `sticky_head` is true, composites `c.raised` and `c.hairline` onto `c.bg` so scrolling
    /// body rows stay cleanly occluded behind the stuck header band.
    fn inner_styled(self, cx: &Cx, rows: usize, head_key: String, sticky_head: bool) -> El {
        let look = cx.look;
        let c = &look.c;
        let booktabs = look.typeset;
        let head_bg = if booktabs {
            if sticky_head { c.bg } else { rune::Color::TRANSPARENT }
        } else if sticky_head {
            c.on_page(c.raised)
        } else {
            c.raised
        };
        let head_edge = if booktabs {
            c.strong.alpha(0.65)
        } else if sticky_head {
            c.on_page(c.hairline)
        } else {
            c.hairline
        };
        let midrule = if booktabs { 0.85 } else { 1.0 };
        let mut head = row().key(head_key).fill(head_bg).border_sides([0.0, 0.0, midrule, 0.0], head_edge);
        if sticky_head {
            head = head
                .sticky_top(0.0)
                .stuck_shadow(Shadow { x: 0.0, y: 1.0, blur: 0.0, spread: 0.0, color: c.hairline, inset: false });
        }
        let head_pt = if booktabs { r(look.b * 0.48) } else { self.py };
        let head_pb = if booktabs { r(look.b * 0.36) } else { self.py };
        for (i, w) in self.widths.iter().enumerate() {
            let label = self.t.header.get(i).map_or(String::new(), |h| {
                let p = crate::blocks::plain(h);
                if booktabs { crate::front_matter::typeset_prose(&p) } else { p }
            });
            let marks = cx.marks(self.t.header_pids.get(i).copied(), &label, 0).0;
            let mut h_el = text(label).font(self.head_style).color(if booktabs { c.strong } else { c.dim });
            if !booktabs {
                h_el = h_el.text_case(TextCase::Uppercase);
            }
            let cell = cx.selectable_text(h_el.wrap_anywhere().align(self.align(i)).w_full().text_highlights(marks));
            head = head.child(el().key(format!("c-{i}")).w(*w).px(self.px).pt(head_pt).pb(head_pb).child(cell));
        }
        let zebra = c.text.alpha(look.ld(0.022, 0.018));
        let mut body = col().key("grid").child(head);
        let styles: Vec<(TextStyle, RAlign)> = (0..self.widths.len()).map(|i| (self.style_of(i), self.align(i))).collect();
        let shown_rows = self.body.len().min(rows);
        for (ri, cells) in self.body.into_iter().take(rows).enumerate() {
            let mut rw = row().key(format!("r-{ri}"));
            if ri > 0 && !booktabs {
                rw = rw.border_sides([1.0, 0.0, 0.0, 0.0], c.hairline_soft);
            }
            if ri % 2 == 1 && !booktabs {
                rw = rw.fill(zebra);
            }
            let row_pt = if booktabs && ri == 0 { r(look.b * 0.42) } else { self.py };
            let row_pb = if booktabs && ri + 1 == shown_rows { r(look.b * 0.48) } else { self.py };
            for (i, cell) in cells.into_iter().enumerate() {
                // A word wider than its column (a URL, a long name) breaks inside, as Qt's wrap does
                // in omarky, instead of running into the next column.
                let e = cell.el(styles[i].0, self.tone.color, cx.sel()).wrap_anywhere().align(styles[i].1).w_full();
                rw = rw.child(el().key(format!("c-{i}")).w(self.widths[i]).px(self.px).pt(row_pt).pb(row_pb).child(e));
            }
            body = body.child(rw);
        }
        body
    }

    /// The framed table with its first `rows` body rows.
    #[allow(dead_code)]
    pub(in crate::ui) fn frame(self, cx: &Cx, rows: usize) -> El {
        let c = &cx.look.c;
        // The grid sits inside the 1 px frame, as in omarky, not under it (BLK-62).
        col().key("frame").border(1.0, c.hairline).padding(1.0).radius(4.0).clip_rounded(4.0).child(self.inner(cx, rows))
    }
}

/// Framed table with optional vertical scroll cap (activating sticky `thead`) and horizontal
/// scroll with native `El::scroll_fade` strictly when horizontal columns overflow.
struct FramedTable {
    el: El,
    width: f32,
    head_h: f32,
}

fn framed_grid(
    cx: &Cx,
    g: Grid<'_>,
    max_h: Option<f32>,
    frame_key: String,
    scroll_key: String,
    head_key: String,
) -> FramedTable {
    let b = cx.look.b;
    let c = &cx.look.c;
    let total_w: f32 = g.widths.iter().sum();
    let heights = g.heights();
    let head_h = heights.first().copied().unwrap_or(0.0);
    let content_h: f32 = heights.iter().sum();
    let scrolls_x = g.scrolls;
    let cap_h = max_h.filter(|&cap| content_h > cap + 1.0);
    let scrolls_y = cap_h.is_some();

    let grid = g.inner_styled(cx, usize::MAX, head_key, scrolls_y);
    let fade = |w: f32| ScrollFade::strength(w).full_at(1.0).linear();

    let inner = match (scrolls_x, cap_h) {
        (true, Some(cap)) => col()
            .key(scroll_key)
            .w_full()
            .min_h(0.0)
            .max_h(cap)
            .scroll_xy()
            .scroll_fade(fade(r(b * 2.2)).below_sticky().with_end(fade(r(b * 2.8))))
            .child(grid),
        (true, None) => el()
            .key(scroll_key)
            .w_full()
            .scroll_x()
            .scroll_fade(fade(r(b * 2.2)).with_end(fade(r(b * 2.8))))
            .child(grid),
        (false, Some(cap)) => col()
            .key(scroll_key)
            .min_h(0.0)
            .max_h(cap)
            .scroll(ScrollSpec { stick_bottom: false })
            .scroll_fade(fade(r(b * 1.4)).below_sticky().with_end(fade(r(b * 1.8))))
            .child(grid),
        (false, None) => grid,
    };

    // Booktabs tables in Typeset layout use crisp 1.5 pt top & bottom rules with no side borders
    // or outer card rounding; default layout keeps the 1 px hairline rounded frame (BLK-62).
    let mut frame = if cx.look.typeset {
        col()
            .key(frame_key)
            .border_sides([1.5, 0.0, 1.5, 0.0], c.strong)
            .child(inner)
    } else {
        col()
            .key(frame_key)
            .border(1.0, c.hairline)
            .padding(1.0)
            .radius(4.0)
            .clip_rounded(4.0)
            .child(inner)
    };
    let width = if scrolls_x {
        frame = frame.w_full();
        cx.look.width
    } else {
        (total_w + 2.0).min(cx.look.width)
    };
    FramedTable { el: frame, width, head_h }
}

/// Top-right floating `mini_bar` (`Elevation::Toolbar`) for an inline Preview table (`P-PRV-04`):
/// Edit (when unlocked), `Copy ⌄` (`Markdown`, `CSV`, `TSV`), and `Expand` (opens `MiniCard`).
fn action_bar(cx: &Cx, at: usize) -> El {
    let p = cx.v.p;
    let c = &cx.look.c;
    let is_copied = copied(cx, at);
    let menu_open = cx.v.s.menu().is_some_and(|m| matches!(m.of, MenuOf::TableCopy(l) if l == at));

    let (copy_glyph, copy_text, copy_ink) = if is_copied {
        (&icons::CHECK, "Copied", c.readable_green())
    } else {
        (&icons::COPY, "Copy", Zone::Page.icon_rest(p))
    };
    let chev_ink = Zone::Page.icon_rest(p);

    let copy_rect = Live::new([0.0; 4]);
    let anchor = copy_rect.clone();
    let copy_btn = Button::ghost(p, format!("table-copy:{at}"), copy_text)
        .sm()
        .zone(Zone::Page)
        .leading(icon(copy_glyph, 12.0).color(copy_ink))
        .trailing(icon(&icons::CHEVRON_DOWN, 10.0).color(chev_ink))
        .expanded(menu_open)
        .aria_label("Copy table")
        .help("Copy table as Markdown, CSV, or TSV")
        .focus_stop()
        .on_press(move |s: &mut App, tx| {
            let r = anchor.get();
            let pos = if r[2] > 0.0 && r[3] > 0.0 {
                (r[0], r[1] + r[3] + space::PX_4)
            } else {
                (s.view_w.get() * 0.5, s.view_h.get() * 0.3)
            };
            s.open_table_copy_menu(at, pos, tx);
        })
        .px(space::PX_6)
        .gap(space::GAP_TIGHT)
        .radius(radius::INNER)
        .drawn_rect_into(&copy_rect);

    let expand_btn = IconButton::new(p, format!("table-expand:{at}"), &icons::EXPAND, "Expand table")
        .size(IconButtonSize::Sm)
        .zone(Zone::Page)
        .inner_radius()
        .cursor_pointer(true)
        .focus_stop()
        .on_press(move |s: &mut App, tx| s.open_table_modal(at, tx));

    let mut bar = mini_bar(p, &format!("table-actions:{at}"));
    if !cx.v.s.active_locked() {
        let edit_tip = cx.v.s.keymap.tip("Edit block", "reader.edit-block");
        let edit_btn = IconButton::new(p, format!("block-edit:{at}"), &icons::PENCIL, edit_tip)
            .size(IconButtonSize::Sm)
            .zone(Zone::Page)
            .inner_radius()
            .cursor_pointer(true)
            .focus_stop()
            .on_press(move |s: &mut App, tx| s.open_sheet_at(Some(at), crate::sheet::Scope::Block, tx));
        bar = bar.child(edit_btn);
    }
    let pinned = is_copied || menu_open;
    bar.child(copy_btn)
        .child(expand_btn)
        .group_opacity(if pinned { 1.0 } else { 0.0 }, 1.0)
}

pub(super) fn table(cx: &Cx, t: &Table, tone: Tone, at: usize) -> El {
    let b = cx.look.b;
    let g = Grid::new(cx, t, tone, cx.look.width - 2.0);
    if !cx.page_chrome {
        // Non-page contexts (Edit Sheet neighbour context, Kanban/Map Card Mini Window): preserve
        // clean un-capped table layout with horizontal scroll fade only when columns overflow.
        let framed = framed_grid(cx, g, None, "frame".to_string(), "scroll".to_string(), "head".to_string());
        return row().w_full().child(framed.el);
    }

    let max_h = Some(inline_max_h(b, cx.v.vh));
    let framed = framed_grid(
        cx,
        g,
        max_h,
        format!("table-frame:{at}"),
        format!("table-scroll:{at}"),
        format!("table-head:{at}"),
    );

    let bar_top = ((framed.head_h - MINI_BAR_H) / 2.0).max(2.0);
    let min_wrap_w = 148.0f32.min(cx.look.width);
    let wrap_w = framed.width.max(min_wrap_w).min(cx.look.width);
    let hover = crate::ui::tokens::motion::hover_reveal();
    let bar = action_bar(cx, at)
        .pin(None, Some(bar_top), Some(space::PX_4), None)
        .paint_order(4);

    let wrap = el()
        .key(format!("table-wrap:{at}"))
        .w(wrap_w)
        .hover_group()
        .hover_motion(hover, hover)
        .child(framed.el)
        .child(bar);
    let mut r_out = row().w_full();
    if cx.look.typeset {
        r_out = r_out.justify_center();
    }
    r_out.child(wrap)
}

/// Full-width scrollable expanded table modal inside the shared `MiniCard` (`Layer::Table`, `P-PRV-04`).
pub(in crate::ui) fn expanded_card(v: V, et: &ExpandedTable) -> Card {
    const PAD_X: f32 = space::PAD_DIALOG;
    const HEADER_H: f32 = 48.0;
    const FOOTER_H: f32 = 44.0;

    let doc = v.s.doc();
    let Some((_, tbl, _)) = crate::blocks::find_table_at(&doc.blocks, et.line) else {
        return Card { el: el(), plane: None };
    };
    let line_at = et.line;
    let c = Roles::new(v.p);

    let max_card_w = MiniCard::max_width_in(v.vw);
    let inner_max = (max_card_w - 2.0 * PAD_X).max(160.0);
    let look = Look { width: inner_max, ..super::look(v) };
    let cx = Cx::modal(v, &look, &doc);
    let tone = Tone::top(look.c.text, look.b, 1.6);

    let g = Grid::new(&cx, tbl, tone, inner_max - 2.0);
    let natural_w = g.widths.iter().sum::<f32>() + 2.0;
    let card_w = (natural_w + 2.0 * PAD_X).max(480.0).min(max_card_w);
    let chrome = HEADER_H + FOOTER_H + space::PX_16;
    let body_max_h = (r(v.vh * 0.78) - chrome).max(160.0);

    let framed = framed_grid(
        &cx,
        g,
        Some(body_max_h),
        "table-modal-frame".to_string(),
        "table-modal-scroll".to_string(),
        "table-modal-head".to_string(),
    );

    let cols = tbl.col_count();
    let rows_n = tbl.rows.len();
    let dims = format!(
        "{cols} {} · {rows_n} {}",
        if cols == 1 { "column" } else { "columns" },
        if rows_n == 1 { "row" } else { "rows" },
    );

    let is_copied = copied(&cx, line_at);
    let menu_open = v.s.menu().is_some_and(|m| matches!(m.of, MenuOf::TableCopy(l) if l == line_at));
    let can_edit = !v.s.active_locked();
    let total_btns = if can_edit { 3 } else { 2 };

    let header = row()
        .key("table-modal-header")
        .w_full()
        .h(HEADER_H)
        .pl(PAD_X)
        .pr(PAD_X + MiniCard::actions_reserve(total_btns))
        .gap(space::PX_8)
        .center_y()
        .child(text("Table").font(sans(styles::scale::CONTROL, styles::weight::SEMIBOLD)).color(c.text))
        .child(
            text(dims)
                .key("table-modal-dims")
                .font(sans(styles::scale::SMALL, styles::weight::MEDIUM).features(styles::INTER_FEATURES_TNUM))
                .color(c.dim),
        );

    let body = el()
        .key("table-modal-body")
        .w_full()
        .px(PAD_X)
        .py(space::PX_8)
        .child(framed.el);

    let esc_lbl = keymap::label_of("Esc");
    let footer = row()
        .key("table-modal-footer")
        .w_full()
        .min_h(FOOTER_H)
        .px(PAD_X)
        .py(space::PX_12)
        .center_y()
        .child(key_hint(v.p, esc_lbl, "Closes", c.faint));

    let focus_anchor = el()
        .key("table-modal-focus")
        .pin(Some(0.0), Some(0.0), None, None)
        .size(1.0, 1.0)
        .focusable(true)
        .tab_index(-1)
        .no_focus_ring();

    let (copy_glyph, copy_tip, copy_tint) = if is_copied {
        (&icons::CHECK, "Copied", Some((c.readable_green(), c.readable_green())))
    } else {
        (&icons::COPY, "Copy table", None)
    };
    let copy_rect = Live::new([0.0; 4]);
    let anchor = copy_rect.clone();
    let copy_btn = mini_button(v.p, "table-modal-copy", copy_glyph, copy_tip, copy_tint)
        .expanded(menu_open)
        .control(move |s: &mut App, tx| {
            let r = anchor.get();
            let pos = if r[2] > 0.0 && r[3] > 0.0 {
                (r[0], r[1] + r[3] + space::PX_4)
            } else {
                (s.view_w.get() * 0.5, s.view_h.get() * 0.2)
            };
            s.open_table_copy_menu(line_at, pos, tx);
        })
        .drawn_rect_into(&copy_rect);

    let close_btn = mini_button(v.p, "table-modal-close", &icons::CLOSE, "Close", None)
        .control(|s: &mut App, tx| s.close_layer(tx));

    let mut card = MiniCard::new(v.p, "table-modal", "table-modal-chrome", "Expanded table")
        .card_key("table-modal-card")
        .actions_keys("table-modal-actions", "table-modal-actions-zone")
        .width(card_w)
        .pin_actions(menu_open || is_copied)
        .anchor(focus_anchor)
        .action(copy_btn);
    if can_edit {
        let edit_btn = mini_button(v.p, "table-modal-edit", &icons::PENCIL, "Edit block", None)
            .control(move |s: &mut App, tx| s.open_sheet_at(Some(line_at), crate::sheet::Scope::Block, tx));
        card = card.action(edit_btn);
    }
    let card = card.close(close_btn).build(header, body, footer);
    Card { el: card, plane: Some(col().center()) }
}

#[cfg(test)]
mod tests {
    use rune::{Key, KeyEvent, Mods};

    const DT: f64 = 1.0 / 60.0;

    fn sample_wide_tall_md() -> String {
        let mut md = String::from(
            "# Metrics Report\n\n\
| Service | Region | Requests | Latency | Error Rate | Owner | Notes |\n\
| :--- | :--- | ---: | ---: | ---: | :--- | :--- |\n",
        );
        for i in 1..=16 {
            let note = if i == 1 {
                "`Primary, \"hot\" path`"
            } else {
                "Steady throughput across cluster nodes"
            };
            md.push_str(&format!(
                "| api-gateway-{i:02} | us-east-1 | {} | {}ms | 0.{:02}% | team-core | {note} |\n",
                1000 * i,
                10 + i,
                i
            ));
        }
        md.push_str("\n## Compact Table\n\n| Key | Val |\n| --- | ---: |\n| A | 1 |\n| B | 2 |\n");
        md
    }

    #[test]
    fn preview_table_sticky_head_scroll_fade_hover_focus_copy_and_expand() {
        let _env = crate::scroll_tests::ENV.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("quire-prv-04-{}", std::process::id()));
        let md = sample_wide_tall_md();
        let (mut rt, _) = crate::bench::open(&dir, &md, crate::app::Mode::Preview);
        let clip = rune::clipboard::memory();
        rt.use_clipboard(&clip);
        rt.on_key = Some(crate::keys::on_key);
        rt.poll = Some(|s, t, tx| s.poll(t, tx));
        rt.set_viewport((1280.0, 800.0), 1.0);
        rt.set_full_keyboard_access(true);
        for _ in 0..12 {
            rt.frame(DT);
        }

        let els = rt.elements();
        let frame = els.iter().find(|e| e.key.as_deref() == Some("table-frame:2")).expect("wide tall table frame");
        let scroll = els.iter().find(|e| e.key.as_deref() == Some("table-scroll:2")).expect("wide tall table scroll viewport");
        let head0 = els.iter().find(|e| e.key.as_deref() == Some("table-head:2")).expect("table sticky head");
        let actions = els.iter().find(|e| e.key.as_deref() == Some("table-actions:2")).expect("table mini_bar");

        // 1. Tall table is vertically capped below its natural height (~590 pt -> ~392 pt) and
        //    its mini_bar starts hidden at rest (opacity == 0.0).
        assert!(frame.rect[3] <= 400.0, "tall table frame should cap height, got {:?}", frame.rect);
        assert!(actions.opacity < 0.05, "mini_bar must be hidden at rest, got opacity {}", actions.opacity);

        // 2. Compact table (line 23) has NO scroll container (no vertical cap and no horizontal scroll_fade).
        assert!(
            els.iter().any(|e| e.key.as_deref() == Some("table-frame:23")),
            "compact table renders its hairline frame"
        );
        assert!(
            els.iter().all(|e| e.key.as_deref() != Some("table-scroll:23")),
            "compact table with no overflow must not mount a scroll container or scroll_fade"
        );

        // 3. Scrolling inside the tall table keeps `table-head:2` stuck at the viewport's top edge
        //    while body rows scroll underneath it.
        let head_y_before = head0.rect[1];
        let scroll_r = scroll.rect;
        rt.wheel(scroll_r[0] + 40.0, scroll_r[1] + 80.0, -240.0);
        for _ in 0..16 {
            rt.frame(DT);
        }
        let els_scrolled = rt.elements();
        let head_after = els_scrolled.iter().find(|e| e.key.as_deref() == Some("table-head:2")).expect("sticky head after scroll");
        assert!(
            (head_after.rect[1] - head_y_before).abs() <= 1.0,
            "sticky thead must stay pinned at top ({head_y_before} vs {})",
            head_after.rect[1]
        );
        assert!(
            head_after.stuck > 10.0,
            "sticky thead should report positive stuck shift after vertical scroll, got {}",
            head_after.stuck
        );

        // 4. Hovering the table reveals `table-actions:2` mini_bar smoothly to full opacity.
        rt.pointer_move(frame.rect[0] + frame.rect[2] - 24.0, frame.rect[1] + 16.0);
        for _ in 0..16 {
            rt.frame(DT);
        }
        let hover_op = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("table-actions:2"))
            .unwrap()
            .opacity;
        assert!(hover_op > 0.99, "hovering table must reveal mini_bar, got opacity {hover_op}");

        // Leaving hover hides the mini_bar again.
        rt.pointer_move(8.0, 8.0);
        for _ in 0..16 {
            rt.frame(DT);
        }
        let rest_op = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("table-actions:2"))
            .unwrap()
            .opacity;
        assert!(rest_op < 0.05, "leaving table must hide mini_bar, got opacity {rest_op}");

        // 5. Keyboard focus on `table-copy:2` ALSO reveals the mini_bar without pointer hover!
        rt.update(|_, tx| tx.focus("table-copy:2", true));
        for _ in 0..16 {
            rt.frame(DT);
        }
        let focus_op = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("table-actions:2"))
            .unwrap()
            .opacity;
        assert!(focus_op > 0.99, "keyboard focus must reveal mini_bar, got opacity {focus_op}");

        // 6. Pressing Enter on `table-copy:2` opens `table-copy-menu` instantly (P-MOT-01) with
        //    Markdown, CSV, TSV options; ArrowDown -> Enter picks CSV and copies RFC-4180 CSV!
        rt.key(KeyEvent { key: Key::Enter, mods: Mods::default() });
        rt.frame(DT);
        let menu_el = rt
            .elements()
            .into_iter()
            .find(|e| !e.exiting && e.key.as_deref() == Some("table-copy-menu"))
            .expect("keyboard Enter opens table-copy-menu on frame 1");
        assert!((menu_el.opacity - 1.0).abs() < 0.01, "keyboard-opened copy menu must snap to opacity 1.0, got {}", menu_el.opacity);
        assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("menu-table-copy-md")));
        assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("menu-table-copy-csv")));
        assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("menu-table-copy-tsv")));

        // Move from Markdown (first item) to CSV (second item) and press Enter.
        rt.key(KeyEvent { key: Key::Down, mods: Mods::default() });
        rt.frame(DT);
        rt.key(KeyEvent { key: Key::Enter, mods: Mods::default() });
        for _ in 0..4 {
            rt.frame(DT);
        }
        let csv = clip.text().map(|z| z.to_string()).expect("CSV copied to clipboard");
        assert!(csv.starts_with("Service,Region,Requests,Latency,Error Rate,Owner,Notes\n"), "CSV header: {csv:?}");
        assert!(
            csv.contains("\"Primary, \"\"hot\"\" path\""),
            "CSV must RFC-4180 quote commas and internal quotes: {csv:?}"
        );
        let mut toast_msg = None;
        rt.update_if(|s, _| {
            toast_msg = s.reader.toast.as_ref().map(|(m, _)| m.clone());
            false
        });
        assert_eq!(toast_msg.as_deref(), Some("Copied table as CSV"));

        // 7. Re-open Copy menu and pick Markdown (first item) -> exact raw Markdown preserved.
        rt.update(|_, tx| tx.focus("table-copy:2", true));
        rt.frame(DT);
        rt.key(KeyEvent { key: Key::Enter, mods: Mods::default() });
        rt.frame(DT);
        rt.key(KeyEvent { key: Key::Enter, mods: Mods::default() });
        for _ in 0..4 {
            rt.frame(DT);
        }
        let raw_md = clip.text().map(|z| z.to_string()).expect("Markdown copied to clipboard");
        assert!(
            raw_md.starts_with("| Service | Region | Requests | Latency | Error Rate | Owner | Notes |\n| :--- | :--- | ---: | ---: | ---: | :--- | :--- |\n"),
            "raw Markdown alignment row preserved: {raw_md:?}"
        );

        // 8. Re-open Copy menu and pick TSV (third item) -> tab-delimited output.
        rt.update(|_, tx| tx.focus("table-copy:2", true));
        rt.frame(DT);
        rt.key(KeyEvent { key: Key::Enter, mods: Mods::default() });
        rt.frame(DT);
        rt.key(KeyEvent { key: Key::Down, mods: Mods::default() });
        rt.frame(DT);
        rt.key(KeyEvent { key: Key::Down, mods: Mods::default() });
        rt.frame(DT);
        rt.key(KeyEvent { key: Key::Enter, mods: Mods::default() });
        for _ in 0..4 {
            rt.frame(DT);
        }
        let tsv = clip.text().map(|z| z.to_string()).expect("TSV copied to clipboard");
        assert!(tsv.starts_with("Service\tRegion\tRequests\tLatency\tError Rate\tOwner\tNotes\n"), "TSV header: {tsv:?}");

        // 9. Keyboard Enter on `table-expand:2` opens full-width scrollable table inside MiniCard
        //    instantly (P-MOT-01), wider than the inline reading column, with sticky `table-modal-head`.
        rt.update(|_, tx| tx.focus("table-expand:2", true));
        rt.frame(DT);
        rt.key(KeyEvent { key: Key::Enter, mods: Mods::default() });
        rt.frame(DT);
        let els_modal = rt.elements();
        let scrim = els_modal
            .iter()
            .find(|e| !e.exiting && e.key.as_deref() == Some("table-scrim"))
            .expect("table-scrim mounted immediately");
        assert!((scrim.opacity - 1.0).abs() < 0.01, "keyboard-opened table MiniCard must snap to opacity 1.0, got {}", scrim.opacity);
        let modal_card = els_modal
            .iter()
            .find(|e| !e.exiting && e.key.as_deref() == Some("table-modal-card"))
            .expect("table-modal-card mounted");
        assert!(
            modal_card.rect[2] > frame.rect[2] + 100.0,
            "expanded MiniCard ({:.1}) must be wider than inline reading column table ({:.1})",
            modal_card.rect[2],
            frame.rect[2]
        );
        let modal_head0 = els_modal
            .iter()
            .find(|e| !e.exiting && e.key.as_deref() == Some("table-modal-head"))
            .expect("table-modal-head");
        let modal_scroll = els_modal
            .iter()
            .find(|e| !e.exiting && e.key.as_deref() == Some("table-modal-scroll"))
            .expect("table-modal-scroll");
        let mh_y0 = modal_head0.rect[1];
        rt.wheel(modal_scroll.rect[0] + 40.0, modal_scroll.rect[1] + 80.0, -240.0);
        for _ in 0..16 {
            rt.frame(DT);
        }
        let modal_head1 = rt
            .elements()
            .into_iter()
            .find(|e| !e.exiting && e.key.as_deref() == Some("table-modal-head"))
            .expect("table-modal-head after scroll");
        assert!(
            (modal_head1.rect[1] - mh_y0).abs() <= 1.0 && modal_head1.stuck > 10.0,
            "expanded modal sticky thead must stay pinned on scroll: y {mh_y0} -> {}, stuck {}",
            modal_head1.rect[1],
            modal_head1.stuck
        );

        // 10. Esc dismisses the expanded MiniCard instantly (P-MOT-01) and returns focus to `table-expand:2`.
        rt.key(KeyEvent { key: Key::Escape, mods: Mods::default() });
        rt.frame(DT);
        assert!(
            rt.elements().iter().all(|e| e.key.as_deref() != Some("table-scrim")),
            "Esc must dismiss expanded table MiniCard immediately without exiting fade"
        );
        let focused = rt.elements().into_iter().find(|e| e.focused).and_then(|e| e.key);
        assert_eq!(focused.as_deref(), Some("table-expand:2"), "Esc returns focus to table-expand:2");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
