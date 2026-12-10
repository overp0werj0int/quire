//! Cards on the map (MAP-049 to MAP-052): a block drawn by the reader's builders in a box whose
//! size is known before Rune lays it out, so the map's layout can place it. A card is as wide
//! as its content up to `cardMaxWidth` and as tall up to a cap; what runs past the right or the
//! bottom edge clips cleanly with a triple-dots overflow badge, and there is no scrolling inside
//! a card (MAP-085).

use rune::{El, el, row, text};

use crate::app::App;
use crate::blocks::{Block, DiffKind, DiffLine, GalleryItem, Kind, Table};
use crate::md::Img;
use crate::page::{self, line, r};
use crate::roles::{Roles, mix};
use crate::ui::icons;
use crate::ui::preview::code as pcode;
use crate::ui::preview::mermaid;
use crate::ui::preview::table::Grid;
use crate::ui::preview::{Cx, LOADING, Pic, Tone};
use crate::ui::styles;
use crate::ui::tokens::motion;
use crate::ui::components::{
    MINI_BAR_H, MINI_BTN, mini_bar_at, mini_bar_w, mini_button_at, mini_toggle_at, overflow_dots_badge,
};

/// A card's stand-in below `map_app::LITE_ZOOM` (MAP-045): its box, `w` × `h`, with a crisp
/// outline and a centred kind label so zoomed-out cards remain scannable.
pub(super) fn lite(cx: &Cx, bl: &Block, w: f32, h: f32, tail: &str) -> El {
    let c = &cx.look.c;
    let kind_label = match &bl.kind {
        Kind::Code { lang, .. } if mermaid::is_mermaid(lang) => "DIAGRAM",
        Kind::Code { .. } => "CODE",
        Kind::Diff { .. } => "DIFF",
        Kind::Table(_) => "TABLE",
        Kind::Quote { .. } => "QUOTE",
        Kind::Alert { .. } => "ALERT",
        Kind::Details { .. } => "DETAILS",
        Kind::Html { .. } => "HTML",
        Kind::Image { .. } => "IMAGE",
        Kind::Gallery { .. } => "GALLERY",
        _ => "CARD",
    };
    let max_h_sz = (h - 4.0).max(11.0);
    let base = (h * 0.48).clamp(14.0, 32.0).min(max_h_sz);
    let mut sz = base;
    let mut st = styles::ui(sz, styles::weight::SEMIBOLD, line(sz, 1.2)).tracking(1.0);
    let avail = (w - 8.0).max(8.0);
    let adv = rune::text::advance(kind_label, st);
    if adv > avail && adv > 0.0 {
        sz = (sz * (avail / adv)).clamp(10.0, base);
        st = styles::ui(sz, styles::weight::SEMIBOLD, line(sz, 1.2)).tracking(0.5);
    }
    let edge = Roles::readable_on(c.on_page(c.hairline), c.bg, 3.0);
    let ink = Roles::readable_on(c.dim, c.on_page(c.panel), 4.8);
    el().key(format!("map-lite:{tail}"))
        .size(w, h)
        .radius(4.0)
        .fill(c.panel)
        .border(1.5, edge)
        .center()
        .clip_rounded(4.0)
        .child(text(kind_label).font(st).color(ink))
}

/// Block `bl` of node `i` as a card, and its size, or None for a block that is not one yet.
/// `tail` names the node in the card's keys. When `chip_compact` is `Some(side)`, hover chips
/// render as compact square icon-only buttons of that world-point side (clamped inside the
/// card/header) so they keep a readable screen target at Fit zoom without bloating at 0.8×.
pub(super) fn card(cx: &Cx, bl: &Block, i: usize, tail: &str, chip_compact: Option<f32>) -> Option<(El, [f32; 2])> {
    let at = bl.lines.start;
    let tone = Tone::top(cx.look.c.text, cx.look.b, 1.6);
    let max = cx.look.width;
    let cap_h = crate::map_layout::card_max_h(cx.look.b);
    let (e, size) = match &bl.kind {
        Kind::Code { lang, text } => match mermaid::is_mermaid(lang).then(|| diagram(cx, text, at, i, tail, chip_compact)).flatten() {
            Some(drawn) => drawn,
            None => code(cx, lang, text, bl.pid, at, i, tail, chip_compact),
        },
        Kind::Diff { lang, text, lines, added, removed } => diff(cx, lang, text, lines, (*added, *removed), bl.pid, at, i, tail, chip_compact),
        Kind::Table(t) => table(cx, t, tone, i, tail, chip_compact),
        Kind::Quote { blocks } => {
            let [w, h] = cx.quote_size(blocks, tone, max);
            capped(cx, cx.quote(blocks, tone), [w, h], cap_h, i, tail, chip_compact)
        }
        Kind::Alert { kind, blocks } => alert(cx, *kind, blocks, tone, i, tail, chip_compact),
        Kind::Details { summary, blocks, .. } => {
            let [w, h] = cx.details_size(summary, blocks, tone, max);
            capped(cx, cx.details_static(summary, blocks, tone), [w, h], cap_h, i, tail, chip_compact)
        }
        Kind::Html { text } => {
            let [w, h] = cx.html_size(text, max);
            capped(cx, cx.html(text), [w, h], cap_h, i, tail, chip_compact)
        }
        Kind::Image { img, .. } => image(cx, img, i, tail, chip_compact),
        Kind::Gallery { items } => gallery(cx, items, i, tail),
        _ => return None,
    };
    Some((e.key(format!("map-card:{tail}")), size))
}

/// A card drawn by a reader builder (Quote or HTML): `inner` at its natural size `[w, h]`, capped
/// to `cap` (`card_max_h`) with a triple-dots overflow badge when taller.
#[allow(clippy::too_many_arguments)]
fn capped(cx: &Cx, inner: El, [w, h]: [f32; 2], cap: f32, i: usize, tail: &str, chip_compact: Option<f32>) -> (El, [f32; 2]) {
    let c = &cx.look.c;
    let shown = h.min(cap).ceil();
    let overflows = h > cap + 1.0;
    let k = bar_scale(chip_compact, 1, w, shown);
    let body = if overflows {
        el().pin(Some(0.0), Some(0.0), None, None)
            .size(w, shown)
            .clip_rounded(0.0)
            .child(inner.pin(Some(0.0), Some(0.0), None, None).w(w))
    } else {
        inner.pin(Some(0.0), Some(0.0), None, None).w(w)
    };
    let mut out = el()
        .size(w, shown)
        .hover_group()
        .hover_motion(motion::hover_reveal(), motion::hover_reveal())
        .child(body);
    if overflows {
        out = out.child(
            overflow_dots_badge(format!("map-card-more:{tail}"), c.on_page(c.panel), c.hairline, c.dim)
                .pin(None, None, Some(6.0), Some(6.0)),
        );
    }
    out = out.child(edit_bar(cx, i, tail, k).pin(None, Some(6.0), Some(6.0), None).group_opacity(0.0, 1.0));
    (out, [w, shown])
}

/// MAP-052: an alert card capped to `card_max_h` with a triple-dots overflow badge when its body overflows.
fn alert(cx: &Cx, kind: crate::blocks::Alert, blocks: &[Block], tone: Tone, i: usize, tail: &str, chip_compact: Option<f32>) -> (El, [f32; 2]) {
    let b = cx.look.b;
    let max = cx.look.width;
    let max_h = crate::map_layout::card_max_h(b);
    let [w, full_h] = cx.alert_size(kind, blocks, tone, max);
    let (title, pad, gap, title_h, fill, border, surf, inner_tone) = cx.alert_chrome(kind, tone);
    if full_h <= max_h + 1.0 {
        let h = full_h.ceil();
        let k = bar_scale(chip_compact, 1, w, h);
        let out = el()
            .size(w, h)
            .hover_group()
            .hover_motion(motion::hover_reveal(), motion::hover_reveal())
            .child(cx.alert(kind, blocks, tone).pin(Some(0.0), Some(0.0), None, None).w(w))
            .child(edit_bar(cx, i, tail, k).pin(None, Some(6.0), Some(6.0), None).group_opacity(0.0, 1.0));
        return (out, [w, h]);
    }
    let body_top = pad + title_h + gap;
    let shown_body_h = (max_h - body_top - pad * 0.5).max(line(b, 1.4)).ceil();
    let total_h = max_h.ceil();
    let inner_w = (w - 2.0 * pad).max(1.0);
    let k = bar_scale(chip_compact, 1, w, total_h);
    let body = el()
        .pin(Some(pad), Some(body_top), None, None)
        .size(inner_w, shown_body_h)
        .clip_rounded(0.0)
        .child(cx.stack(blocks, inner_tone, false).key("body").pin(Some(0.0), Some(0.0), None, None).w(inner_w));
    let out = el()
        .size(w, total_h)
        .radius(4.0)
        .clip_rounded(4.0)
        .fill(fill)
        .border(1.0, border)
        .hover_group()
        .hover_motion(motion::hover_reveal(), motion::hover_reveal())
        .child(title.pin(Some(pad), Some(pad), None, None).w(inner_w))
        .child(body)
        .child(
            overflow_dots_badge(format!("map-card-more:{tail}"), surf, border, cx.look.c.dim)
                .pin(None, None, Some(6.0), Some(6.0)),
        )
        .child(edit_bar(cx, i, tail, k).pin(None, Some(6.0), Some(6.0), None).group_opacity(0.0, 1.0));
    (out, [w, total_h])
}

/// Scale factor for a card's floating mini-bar holding `n` buttons inside `[w, max_h]`.
/// Uses 1× at normal zoom (`chip_compact` is None) and scales smoothly below `0.65×` zoom so
/// icon buttons stay clickable without overflowing narrow cards.
fn bar_scale(chip_compact: Option<f32>, n: usize, w: f32, max_h: f32) -> f32 {
    let raw = chip_compact.map_or(1.0, |side| (side / MINI_BTN).clamp(0.75, 2.0));
    let max_k_w = ((w - 12.0).max(20.0)) / mini_bar_w(n);
    let max_k_h = ((max_h - 8.0).max(20.0)) / MINI_BAR_H;
    raw.min(max_k_w).min(max_k_h).max(0.6)
}

/// Floating mini-bar holding the single Edit icon button for a map card (MAP-049).
fn edit_bar(cx: &Cx, i: usize, tail: &str, k: f32) -> El {
    let edit_btn = mini_button_at(cx.v.p, &format!("map-edit:{tail}"), &icons::PENCIL, "Edit block", None, k)
        .label("Edit the Markdown")
        .on_press(move |s: &mut App, tx: &mut rune::Tx| s.map_click(i, true, tx));
    mini_bar_at(cx.v.p, &format!("map-actions:{tail}"), k).child(edit_btn)
}

/// Floating mini-bar holding Edit, optional Wrap toggle (for code cards), and Copy icon buttons
/// for code/diff map cards, shown under the pointer and while Copy says Copied.
#[allow(clippy::too_many_arguments)]
fn chips(cx: &Cx, code: &str, at: usize, i: usize, tail: &str, wrap: Option<bool>, k: f32) -> El {
    let c = &cx.look.c;
    let copied = pcode::copied(cx, at);
    let (glyph, tip, tint) = if copied {
        (&icons::CHECK, "Copied", Some((c.readable_green(), c.readable_green())))
    } else {
        (&icons::COPY, "Copy code", None)
    };
    let edit_btn = mini_button_at(cx.v.p, &format!("map-edit:{tail}"), &icons::PENCIL, "Edit block", None, k)
        .label("Edit the Markdown")
        .on_press(move |s: &mut App, tx: &mut rune::Tx| s.map_click(i, true, tx));
    let copy_str = code.to_string();
    let copy_btn = mini_button_at(cx.v.p, &format!("map-copy:{tail}"), glyph, tip, tint, k)
        .on_press(move |s: &mut App, tx: &mut rune::Tx| s.copy_code(&copy_str, at, tx));
    let mut bar = mini_bar_at(cx.v.p, &format!("map-actions:{tail}"), k).child(edit_btn);
    if let Some(wrapped) = wrap {
        let wrap_tip = if wrapped { "Unwrap lines" } else { "Wrap lines" };
        let wrap_btn = mini_toggle_at(cx.v.p, format!("map-wrap:{tail}"), &icons::WRAP, wrap_tip, wrapped, k)
            .on_press_pointer(move |s: &mut App, _| s.toggle_code_wrap(at));
        bar = bar.child(wrap_btn);
    }
    bar.child(copy_btn)
        .group_opacity(if copied { 1.0 } else { 0.0 }, 1.0)
}

/// Width of the 2-button floating mini-bar at 1× scale.
fn chips_w(_cx: &Cx) -> f32 {
    mini_bar_w(2)
}

/// MAP-049: the reader's code block, capped to the golden-ratio card bounds with soft overflow fades.
#[allow(clippy::too_many_arguments)]
fn code(cx: &Cx, lang: &str, src: &str, pid: Option<usize>, at: usize, i: usize, tail: &str, chip_compact: Option<f32>) -> (El, [f32; 2]) {
    let look = cx.look;
    let c = &look.c;
    let b = look.b;
    let max_h = crate::map_layout::card_max_h(b);
    let size = page::code_size(b);
    let style = look.mono_at(size, 1.5);
    let lh = style.line_height;
    let all = pcode::expand_tabs(src);
    let n = all.split('\n').count();
    let pad_x = r(b * 1.1);
    let (top, pad_top) = pcode::top_clearance(b);
    let pad_b = r(b * 0.85);
    let max_lines = (((max_h - pad_top - pad_b) / lh).floor().max(1.0)) as usize;
    let shown = n.min(max_lines);
    let rest = n - shown;
    let body = all.split('\n').take(shown).collect::<Vec<_>>().join("\n");
    let spans = pcode::highlight(cx, lang, &body);
    let body = if body.is_empty() { " ".to_string() } else { body };
    let gap = r(size * 1.4);
    let nums_w = (n > 8).then(|| rune::text::advance(&shown.to_string(), style).ceil());
    let natural = (nums_w.map_or(0.0, |w| w + gap) + rune::text::measure(&body, &spans, style, None).0 + 2.0 * pad_x).ceil();
    let pad_r = r(pad_x * 0.4) + r(pad_x * 0.5);
    let w = natural.max(pad_x + chips_w(cx) + pad_r - 6.0).min(look.width);
    let h = (pad_top + shown as f32 * lh + pad_b).min(max_h).ceil();
    let wrapped = cx.v.s.code_is_wrapped(at);
    let clip_w = (w - 2.0 * pad_x).max(1.0);
    let clip_h = (h - pad_top - pad_b).max(lh);
    let (lines, overflows) = if wrapped {
        let code_w = (clip_w - nums_w.map_or(0.0, |nw| nw + gap)).max(1.0);
        let anywhere = rune::text::RichLayoutOptions::new().wrap_anywhere();
        let (wrapped_el, wrapped_h) = if let Some(nw) = nums_w {
            let num_ink = Roles::readable_on(c.dim, c.on_page(c.panel), 4.8);
            let num_style = style.features(styles::MONO_CODE_TNUM);
            let mut line_ranges = Vec::with_capacity(shown);
            let mut off = 0usize;
            for line_s in body.split('\n') {
                let hi = off + line_s.len();
                line_ranges.push((off, hi));
                off = hi + 1;
            }
            let per_line_marks = cx.marks_for_lines(pid, &body, &line_ranges);
            let mut col_rows = rune::col().w(clip_w).pin(Some(0.0), Some(0.0), None, None);
            let mut total_h = 0.0f32;
            for ((idx, &(lo, hi)), line_marks) in line_ranges.iter().enumerate().zip(per_line_marks) {
                let line_s = &body[lo..hi];
                let line_spans = pcode::slice_spans(&spans, lo, hi);
                let display = if line_s.is_empty() { " ".to_string() } else { line_s.to_string() };
                total_h += rune::text::measure_with(&display, &line_spans, style, Some(code_w), anywhere).1;
                let rw = row()
                    .key(format!("l-{idx}"))
                    .w(clip_w)
                    .items_start()
                    .child(text((idx + 1).to_string()).font(num_style).color(num_ink).align(rune::Align::End).w(nw).mr(gap))
                    .child(text(display).spans(line_spans).font(style).color(c.text).wrap_anywhere().w(code_w).text_highlights(line_marks));
                col_rows = col_rows.child(rw);
            }
            (col_rows.key("code"), total_h)
        } else {
            let marks = cx.marks(pid, &body, 0).0;
            let total_h = rune::text::measure_with(&body, &spans, style, Some(code_w), anywhere).1;
            let el_code = text(body)
                .spans(spans)
                .key("code")
                .font(style)
                .color(c.text)
                .wrap_anywhere()
                .w(code_w)
                .text_highlights(marks)
                .pin(Some(0.0), Some(0.0), None, None);
            (el_code, total_h)
        };
        (wrapped_el, rest > 0 || wrapped_h > clip_h + 1.0)
    } else {
        let mut lines = row().items_start().pin(Some(0.0), Some(0.0), None, None);
        if let Some(nw) = nums_w {
            let nums = (1..=shown).map(|k| k.to_string()).collect::<Vec<_>>().join("\n");
            let num_ink = Roles::readable_on(c.dim, c.on_page(c.panel), 4.8);
            lines = lines.child(text(nums).font(style.features(styles::MONO_CODE_TNUM)).color(num_ink).align(rune::Align::End).w(nw).mr(gap));
        }
        let marks = cx.marks(pid, &body, 0).0;
        lines = lines.child(text(body).spans(spans).key("code").font(style).color(c.text).text_highlights(marks));
        (lines, natural > w || rest > 0)
    };
    let clip = el().pin(Some(pad_x), Some(pad_top), None, None).size(clip_w, clip_h).clip_rounded(0.0).child(lines);
    let copied = pcode::copied(cx, at);
    let mut out = el()
        .size(w, h)
        .radius(4.0)
        .fill(c.panel)
        .hover_group()
        .hover_motion(motion::hover_reveal(), motion::hover_reveal())
        .child(clip);
    if overflows {
        out = out.child(
            overflow_dots_badge(format!("map-card-more:{tail}"), c.on_page(c.panel), c.hairline, c.dim)
                .pin(None, None, Some(6.0), Some(6.0)),
        );
    }
    if !lang.is_empty() {
        out = out.child(pcode::badge(cx, lang).group_opacity(if copied { 0.0 } else { 1.0 }, 0.0).pin(None, Some(top), Some(pad_r), None));
    }
    let k = bar_scale(chip_compact, 3, w, h);
    out = out.child(chips(cx, src, at, i, tail, Some(wrapped), k).pin(None, Some(top), Some(pad_r - 6.0), None));
    (out, [w, h])
}

/// MAP-049: a Mermaid block as the preview draws its diagram (`P-MD-06`), the whole drawing
/// fitted inside the card bounds on its panel as a picture is (MAP-046), with Edit and Copy in
/// the mini-bar under the pointer. Its size is the drawing's, known before anything is laid
/// out, and rune-mermaid keeps the laid-out diagram, so building it again lays nothing out.
/// None when the source is not a diagram Quire can draw: the card then shows it as code.
fn diagram(cx: &Cx, src: &str, at: usize, i: usize, tail: &str, chip_compact: Option<f32>) -> Option<(El, [f32; 2])> {
    let look = cx.look;
    let c = &look.c;
    let pad = r(look.b * 0.6);
    let [room_w, room_h] = [look.width - 2.0 * pad - 2.0, crate::map_layout::card_max_h(look.b) - 2.0 * pad - 2.0];
    // Laid out for a page twice the card's width, as a preview column would draw it: narrower,
    // rune-mermaid turns a wide flowchart on its side, which then fits the card far smaller.
    let style = mermaid::diagram_style(look, 2.0 * room_w);
    let drawing = rune_mermaid::try_render_drawing(src, &style, rune_mermaid::Hover::Edges, c.accent).ok()?;
    let [dw, dh] = drawing.size;
    let k = 1f32.min(room_w / dw.max(1.0)).min(room_h / dh.max(1.0));
    let [pw, ph] = [(dw * k).ceil(), (dh * k).ceil()];
    let [w, h] = [pw + 2.0 * pad + 2.0, ph + 2.0 * pad + 2.0];
    let pic = el()
        .key(format!("map-diagram:{tail}"))
        .pin(Some(pad + 1.0), Some(pad + 1.0), None, None)
        .size(pw, ph)
        .child(drawing.el.scale(k).origin(0.0, 0.0));
    let k_bar = bar_scale(chip_compact, 2, w, h);
    let out = el()
        .size(w, h)
        .radius(4.0)
        .fill(c.panel)
        .border(1.0, c.on_page(c.hairline))
        .hover_group()
        .hover_motion(motion::hover_reveal(), motion::hover_reveal())
        .child(pic)
        .child(chips(cx, src, at, i, tail, None, k_bar).pin(None, Some(6.0), Some(6.0), None));
    Some((out, [w, h]))
}

/// MAP-050: the reader's diff block capped to the golden-ratio card bounds with Copy and Edit in its header.
#[allow(clippy::too_many_arguments)]
fn diff(cx: &Cx, lang: &str, src: &str, lines: &[DiffLine], (added, removed): (usize, usize), pid: Option<usize>, at: usize, i: usize, tail: &str, chip_compact: Option<f32>) -> (El, [f32; 2]) {
    let look = cx.look;
    let c = &look.c;
    let b = look.b;
    let max_h = crate::map_layout::card_max_h(b);
    let size = page::code_size(b);
    let style = look.mono_at(size, 1.5);
    let lh = style.line_height;
    let pad_x = r(b * 1.1);
    let count = pcode::count_style(cx);
    let head_h = r(b * 2.1).max(MINI_BAR_H + 8.0);
    let gap = r(b * 0.6);
    let py = r(b * 0.7);
    let sign_w = r(size * 1.6);
    let max_lines = (((max_h - head_h - 2.0 * py) / lh).floor().max(1.0)) as usize;
    let shown = lines.len().min(max_lines);
    let rest = lines.len() - shown;
    let texts: Vec<String> = lines[..shown].iter().map(|l| pcode::expand_tabs(&l.text)).collect();
    let widest = texts.iter().map(|t| rune::text::advance(t, style)).fold(0.0, f32::max);
    let natural = (sign_w + widest + 2.0 * pad_x).ceil();
    let (plus, minus) = (format!("+{added}"), format!("\u{2212}{removed}"));
    let counts = rune::text::advance(&plus, count) + gap + rune::text::advance(&minus, count);
    let w = natural.max((2.0 * pad_x + counts + gap + chips_w(cx)).ceil()).min(look.width);
    let body_h = (2.0 * py + shown as f32 * lh).min((max_h - head_h).max(lh));
    let h = (head_h + body_h).min(max_h).ceil();
    let copied = pcode::copied(cx, at);
    let head = row()
        .key("head")
        .size(w, head_h)
        .px(pad_x)
        .gap(gap)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], c.hairline_soft)
        .child(text(plus).key("added").font(count).color(c.readable_green()))
        .child(text(minus).key("removed").font(count).color(c.readable_red()))
        .child(el().key("space").grow(1.0))
        .child(if lang.is_empty() { el() } else { pcode::badge(cx, lang).group_opacity(if copied { 0.0 } else { 1.0 }, 0.0) });
    let mut rows = rune::col().pin(Some(0.0), Some(py), None, None).min_w(w);
    let mut found = 0;
    let card = c.on_page(c.panel);
    for (k, (l, t)) in lines.iter().zip(texts).enumerate() {
        let (marks, n) = cx.marks(pid, &t, found);
        found += n;
        let (band, ink) = match l.kind {
            DiffKind::Add => (Some(c.green.alpha(0.14)), mix(c.text, c.green, 0.3)),
            DiffKind::Del => (Some(c.red.alpha(0.14)), mix(c.text, c.red, 0.3)),
            DiffKind::Hunk => (Some(c.blue.alpha(0.07)), c.blue),
            DiffKind::Meta => (None, c.dim),
            DiffKind::Ctx => (None, c.text),
        };
        // Preview's inks fall just short on some bands; the map lifts them to 4.5:1 (MAP-074).
        let ink = Roles::readable_on(ink, band.map_or(card, |f| mix(card, f.alpha(1.0), f.a)), 4.8);
        let mut rw = row()
            .key(format!("l-{k}"))
            .px(pad_x)
            .child(text(l.sign).key("sign").font(style).color(ink).w(sign_w))
            .child(text(if t.is_empty() { " ".to_string() } else { t }).key("text").font(style).color(ink).text_highlights(marks));
        if let Some(f) = band {
            rw = rw.fill(f);
        }
        rows = rows.child(rw);
    }
    let overflows = natural > w || rest > 0;
    let body = el().pin(Some(0.0), Some(head_h), None, None).size(w, body_h).clip_rounded(0.0).child(rows);
    let pad_r = r(pad_x * 0.4) + r(pad_x * 0.5);
    let k = bar_scale(chip_compact, 2, w, h);
    let bar_h = MINI_BAR_H * k;
    let chip_top = if chip_compact.is_some() { 4.0 } else { ((head_h - bar_h) / 2.0).max(2.0) };
    let mut inner = el()
        .pin(Some(0.0), Some(0.0), None, None)
        .size(w, h)
        .radius(4.0)
        .clip_rounded(4.0)
        .fill(c.panel)
        .child(head.pin(Some(0.0), Some(0.0), None, None))
        .child(body);
    if overflows {
        inner = inner.child(
            overflow_dots_badge(format!("map-card-more:{tail}"), c.on_page(c.panel), c.hairline, c.dim)
                .pin(None, None, Some(6.0), Some(6.0)),
        );
    }
    let out = el()
        .size(w, h)
        .hover_group()
        .hover_motion(motion::hover_reveal(), motion::hover_reveal())
        .child(inner)
        .child(chips(cx, src, at, i, tail, None, k).pin(None, Some(chip_top), Some(pad_r - 6.0), None));
    (out, [w, h])
}

/// MAP-051: the reader's table capped strictly to the golden-ratio card bounds (`card_max_w ×
/// card_max_h`) with soft right and bottom alpha fades when rows or columns overflow; `Space`
/// opens the full scrollable table in the mini-preview window.
fn table(cx: &Cx, t: &Table, tone: Tone, i: usize, tail: &str, chip_compact: Option<f32>) -> (El, [f32; 2]) {
    let look = cx.look;
    let c = &look.c;
    let b = look.b;
    let max_h = crate::map_layout::card_max_h(b);
    let g = Grid::new(cx, t, tone, look.width - 2.0);
    let natural = g.widths.iter().sum::<f32>() + 2.0;
    let w = natural.min(look.width);
    let heights = g.heights();
    let full_inner_h: f32 = heights.iter().sum();
    // Only build enough body rows to fill `max_h` cleanly.
    let mut shown = 0usize;
    let mut acc = heights.first().copied().unwrap_or(0.0);
    for &rh in heights.iter().skip(1) {
        shown += 1;
        acc += rh;
        if acc >= max_h {
            break;
        }
    }
    let overflows_h = full_inner_h + 2.0 > max_h + 1.0;
    let overflows_w = natural > w + 0.5;
    let overflows = overflows_w || overflows_h;
    let total_h = (full_inner_h + 2.0).min(max_h).ceil();
    let inner_h = (total_h - 2.0).max(1.0);
    let k = bar_scale(chip_compact, 1, w, total_h);
    let grid = el()
        .pin(Some(1.0), Some(1.0), None, None)
        .size((w - 2.0).max(1.0), inner_h)
        .clip_rounded(0.0)
        .child(g.inner(cx, shown).pin(Some(0.0), Some(0.0), None, None));
    let mut out = el()
        .size(w, total_h)
        .radius(4.0)
        .clip_rounded(4.0)
        .border(1.0, c.hairline)
        .hover_group()
        .hover_motion(motion::hover_reveal(), motion::hover_reveal())
        .child(grid);
    if overflows {
        out = out.child(
            overflow_dots_badge(format!("map-card-more:{tail}"), c.on_page(c.panel), c.hairline, c.dim)
                .pin(None, None, Some(6.0), Some(6.0)),
        );
    }
    out = out.child(edit_bar(cx, i, tail, k).pin(None, Some(6.0), Some(6.0), None).group_opacity(0.0, 1.0));
    (out, [w, total_h])
}

/// MAP-046: the picture at its natural size, never larger, fitted inside the golden-ratio card
/// bounds (`card_max_w × card_max_h`) without an alt/name caption underneath (the image name and
/// caption remain in the lightbox, MAP-047); the placeholder while it loads or when it is
/// missing. MAP-047: the Expand button in a floating mini-bar at top-right under the pointer.
fn image(cx: &Cx, img: &Img, i: usize, tail: &str, chip_compact: Option<f32>) -> (El, [f32; 2]) {
    let max_w = cx.look.width;
    let max_h = crate::map_layout::card_max_h(cx.look.b);
    let (pic, [pw, ph]) = thumb(cx, img, [max_w, max_h]);
    let k = bar_scale(chip_compact, 1, pw, ph);
    let pic = pic.key(format!("map-pic:{tail}")).child(expand_bar(cx, i, tail, k).pin(None, Some(6.0), Some(6.0), None).group_opacity(0.0, 1.0));
    let out = el()
        .size(pw, ph)
        .hover_group()
        .hover_motion(motion::hover_reveal(), motion::hover_reveal())
        .child(pic);
    (out, [pw, ph])
}

/// Image `img` fitted inside `max` without growing, its corners rounded under a hairline, or
/// the placeholder at its own width up to `max`'s. A local file still decoding already has
/// its size from its header, so it takes its final room on the first frame.
fn thumb(cx: &Cx, img: &Img, [max_w, max_h]: [f32; 2]) -> (El, [f32; 2]) {
    let c = &cx.look.c;
    let ready = match cx.pic(img) {
        Pic::Ready(im) => cx.v.s.images.size(&im).map(|[w, h]| (im, [w as f32, h as f32])).ok_or_else(|| LOADING.to_string()),
        Pic::Loading => Err(LOADING.to_string()),
        Pic::Missing(msg) => Err(msg),
    };
    match ready {
        Ok((im, [nw, nh])) => {
            let k = 1f32.min(max_w / nw).min(max_h / nh);
            let [w, h] = [(nw * k).round().max(1.0), (nh * k).round().max(1.0)];
            let alt = if img.alt.is_empty() { "Image".to_string() } else { img.alt.clone() };
            let edge = el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).radius(4.0).border(1.0, c.hairline);
            (el().size(w, h).radius(4.0).clip_rounded(4.0).role("img").label(alt).child(el().pixels(im.pixels()).size(w, h)).child(edge), [w, h])
        }
        Err(msg) => {
            let w = cx.placeholder_w(&msg).min(max_w);
            let h = r(cx.look.b * 3.4).min(max_h);
            (cx.placeholder(msg, None).size(w, h), [w, h])
        }
    }
}

/// Floating mini-bar holding the Expand icon button on an image card (MAP-047).
fn expand_bar(cx: &Cx, i: usize, tail: &str, k: f32) -> El {
    let btn = mini_button_at(cx.v.p, &format!("map-expand:{tail}"), &icons::EXPAND, "Expand image", None, k)
        .label("Expand the image")
        .on_press(move |s: &mut App, tx: &mut rune::Tx| s.map_lightbox(i, 0, tx));
    mini_bar_at(cx.v.p, &format!("map-actions:{tail}"), k).child(btn)
}

/// MAP-047: a gallery's images as thumbnails at most `B × 8` tall, in rows that wrap at the
/// card's widest, each opening the lightbox on itself. Each sits in a tile as tall as its row,
/// so a small one beside a tall one leaves no hole in the grid.
fn gallery(cx: &Cx, items: &[GalleryItem], i: usize, tail: &str) -> (El, [f32; 2]) {
    let look = cx.look;
    let c = &look.c;
    let b = look.b;
    let pad = r(b * 0.5);
    let gap = r(b * 0.5);
    let room = look.width - 2.0 * pad;
    let mut rows: Vec<Vec<(usize, El, [f32; 2])>> = Vec::new();
    let mut line = Vec::new();
    let mut lw = 0f32;
    for (k, it) in items.iter().enumerate() {
        let (t, [tw, th]) = thumb(cx, &it.img, [room, r(b * 8.0)]);
        if lw > 0.0 && lw + gap + tw > room {
            rows.push(std::mem::take(&mut line));
            lw = 0.0;
        }
        lw += if lw > 0.0 { gap } else { 0.0 } + tw;
        line.push((k, t, [tw, th]));
    }
    if !line.is_empty() {
        rows.push(line);
    }
    let size = |line: &[(usize, El, [f32; 2])]| {
        let w = line.iter().map(|(_, _, [w, _])| *w).sum::<f32>() + gap * line.len().saturating_sub(1) as f32;
        [w, line.iter().map(|(_, _, [_, h])| *h).fold(0.0, f32::max)]
    };
    let w = rows.iter().map(|l| size(l)[0]).fold(0.0, f32::max) + 2.0 * pad;
    let full_h = rows.iter().map(|l| size(l)[1]).sum::<f32>() + gap * rows.len().saturating_sub(1) as f32 + 2.0 * pad;
    let max_h = crate::map_layout::card_max_h(b);
    let h = full_h.min(max_h).ceil();
    let overflows = full_h > max_h + 1.0;
    let mut out = rune::col().key(format!("map-gallery:{tail}")).size(w, h).padding(pad).gap(gap).radius(4.0).fill(c.panel);
    if overflows {
        out = out.clip_rounded(4.0);
    }
    for (n, line) in rows.into_iter().enumerate() {
        let lh = size(&line)[1];
        let mut rw = row().key(format!("row-{n}")).gap(gap);
        for (k, t, [tw, _]) in line {
            let it = &items[k];
            let tip = if it.title.is_empty() { &it.img.alt } else { &it.title };
            let mut tile = el()
                .key(format!("map-thumb:{tail}:{k}"))
                .size(tw, lh)
                .radius(4.0)
                .fill(c.raised)
                .center()
                .child(t)
                .cursor(rune::Cursor::Pointer)
                .on_press(move |s: &mut App, tx: &mut rune::Tx| s.map_lightbox(i, k, tx));
            if !tip.is_empty() {
                tile = tile.help(tip.clone());
            }
            rw = rw.child(tile);
        }
        out = out.child(rw);
    }
    if overflows {
        out = out.child(
            overflow_dots_badge(format!("map-card-more:{tail}"), c.on_page(c.panel), c.hairline, c.dim)
                .pin(None, None, Some(6.0), Some(6.0)),
        );
    }
    (out, [w, h])
}
