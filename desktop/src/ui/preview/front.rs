//! Front matter in Preview (`P-PRV-01`, `BLK-85` to `BLK-99`): collapses by default into a single
//! borderless `24 pt` metadata line directly above the note title and unfolds smoothly downward
//! (`Travel::Down`) into the full tonal property grid on click or `Enter`.

use rune::{Color, El, Icon, Spring, TextCase, TextStyle, col, el, row, text};

use super::{Cx, Rich};
use crate::blocks::{Field, FieldKind, Link, Run, front_matter_summary, front_matter_tags, is_front_matter_date};
use crate::page::{line, r, step};
use crate::ui::components::{Button, TagBadge, TagTone};
use crate::ui::icons;
use crate::ui::styles;
use crate::ui::tokens::{Zone, motion, size, space};

/// The tone of a `status` or `state` value (BLK-94).
fn status_tone(cx: &Cx, key: &str, value: &str) -> Option<Color> {
    if !matches!(key.to_ascii_lowercase().as_str(), "status" | "state") {
        return None;
    }
    let v = value.to_lowercase();
    let any = |words: &[&str]| words.iter().any(|w| v.contains(w));
    let c = &cx.look.c;
    if any(&["accept", "approv", "done", "complete", "shipped", "merged", "final", "publish", "active", "ready", "resolved", "live"]) {
        Some(c.green)
    } else if any(&["draft", "propos", "wip", "progress", "pending", "review", "open", "todo", "planned", "exploring"]) {
        Some(c.yellow)
    } else if any(&["reject", "deprecat", "supersed", "block", "abandon", "closed", "cancel", "obsolete", "failed"]) {
        Some(c.red)
    } else {
        None
    }
}

/// Canonical tag/metadata chip in front matter, delegating to [`TagBadge`].
fn front_badge(cx: &Cx, label: &str, tone: Option<Color>, glyph: Option<&'static Icon>) -> El {
    let mut b = TagBadge::new(cx.v.p, label.to_string()).tone(match tone {
        None => TagTone::Neutral,
        Some(col) => TagTone::Tinted(col),
    });
    if let Some(g) = glyph {
        b = b.leading_icon(g);
    }
    b.el()
}

/// Top file front-matter section (`P-PRV-01`): a single borderless `24 pt` metadata line (tag
/// chips, optional status pill, mono date, and `· N more` button) that unfolds smoothly downward
/// (`Travel::Down`) into the tonal property grid.
pub(super) fn section(cx: &Cx, title: &str, fields: &[Field]) -> El {
    let summary = front_matter_summary(title, fields);
    let has_inline = !summary.tags.is_empty() || summary.status.is_some() || summary.date.is_some();
    if !has_inline && summary.more == 0 {
        return el();
    }

    let interactive = cx.selectable && cx.doc.is_some();
    let expanded = interactive && cx.v.s.front_matter_expanded();
    let clickable_tags = interactive && !cx.v.s.note_mode();

    let mut bar = row().w_full().min_h(size::CONTROL_BAR).flex_wrap().center_y().gap(space::PX_6);
    if interactive {
        bar = bar.key("fm-bar");
    }

    for tag in &summary.tags {
        let mut badge = TagBadge::new(cx.v.p, tag.clone())
            .aria_label(format!("Search #{tag}"))
            .help(format!("Search #{tag}"));
        if interactive {
            badge = badge.key(format!("fm-tag:{tag}"));
        }
        bar = bar.child(if clickable_tags {
            let click_tag = tag.clone();
            badge.on_press("button", move |s: &mut crate::app::App, tx| s.search_tag(&click_tag, tx))
        } else {
            badge.el()
        });
    }

    if let Some((ref key, ref val)) = summary.status {
        let mut badge = TagBadge::new(cx.v.p, val.clone()).tone(match status_tone(cx, key, val) {
            Some(col) => TagTone::Tinted(col),
            None => TagTone::Neutral,
        });
        if interactive {
            badge = badge.key("fm-status");
        }
        bar = bar.child(badge.el());
    }

    if let Some(ref date) = summary.date {
        let mut d = text(date.clone())
            .font(styles::literal(styles::scale::MONO_SM))
            .color(cx.look.c.readable_dim());
        if interactive {
            d = d.key("fm-date");
        }
        bar = bar.child(d);
    }

    if summary.more > 0 {
        let more_label = if expanded {
            if has_inline { "· Hide".to_string() } else { "Hide properties".to_string() }
        } else if has_inline {
            format!("· {} more", summary.more)
        } else {
            format!("Properties · {}", summary.more)
        };
        if interactive {
            let aria = if expanded {
                "Collapse front matter".to_string()
            } else {
                format!(
                    "Show {} more front matter {}",
                    summary.more,
                    if summary.more == 1 { "property" } else { "properties" }
                )
            };
            bar = bar.child(
                Button::ghost(cx.v.p, "fm-toggle", more_label)
                    .sm()
                    .zone(Zone::Page)
                    .focus_stop()
                    .expanded(expanded)
                    .aria_label(aria.clone())
                    .help(aria)
                    .on_press(|s: &mut crate::app::App, _tx| s.toggle_front_matter()),
            );
        } else {
            bar = bar.child(text(more_label).font(styles::control()).color(cx.look.c.readable_dim()));
        }
    }

    if !interactive || summary.more == 0 {
        return bar;
    }

    let glide = if crate::motion::reduced() { Spring::NONE } else { motion::layout_glide_spring() };
    let t = motion::slide_reversible(motion::Travel::Down, glide, true);
    let grid_wrap = expanded.then(|| {
        el().key("fm-card-wrap")
            .w_full()
            .pt(space::PX_8)
            .transition(t)
            .child(card(cx, title, fields).key("fm-card"))
    });
    let grid_clip = el()
        .key("fm-card-clip")
        .w_full()
        .clip_soft(0.0)
        .motion(glide)
        .child_exit(t)
        .children(grid_wrap);

    col().key("fm").w_full().child(bar).child(grid_clip)
}

pub(super) fn card(cx: &Cx, title: &str, fields: &[Field]) -> El {
    let look = cx.look;
    let c = &look.c;
    let b = look.b;
    let pad = r(b * 1.2);
    let ks = r(b * 0.74);
    let key_style = TextStyle::new(ks, 400.0).family(look.mono).lh(line(ks, 1.3)).tracking(0.8);
    let widest = fields.iter().map(|f| rune::text::advance(&f.key.to_uppercase(), key_style)).fold(0.0, f32::max);
    let key_w = widest.min(9.0 * b).ceil() + r(b * 1.2);
    let vs = r(b * 0.9);
    // The title, then the rows, a row gap apart (BLK-91).
    let gap = r(b * 0.55);
    let mut body = col().key("body").w_full().gap(gap);
    if !title.is_empty() {
        let ts = step(b, 1.5);
        body = body.child(cx.selectable_text(text(title.to_string()).key("title").font(TextStyle::new(ts, 700.0).family(look.family).lh(line(ts, 1.3))).color(c.strong).wrap()).w_full().pb(r(b * 0.6)));
    }
    // Rows sit at the top, each key centred in a box a row tall, as are one-line values; text
    // and lists start a little down so their first line meets the key (BLK-92 to BLK-98).
    let rh = r(b * 1.55);
    let one_line = |e: El| row().w_full().h(rh).center_y().child(e);
    let mut rows = col().key("rows").w_full().gap(gap);
    for (i, f) in fields.iter().enumerate() {
        let is_tags = matches!(f.key.to_ascii_lowercase().as_str(), "tags" | "tag") && cx.doc.is_some();
        let clickable_tags = is_tags && cx.selectable && !cx.v.s.note_mode();
        let make_tag = |j: usize, clean: String| {
            let badge = TagBadge::new(cx.v.p, clean.clone())
                .key(format!("fm-grid-tag:{i}-{j}"))
                .aria_label(format!("Search #{clean}"))
                .help(format!("Search #{clean}"));
            if clickable_tags {
                let click_tag = clean;
                badge.on_press("button", move |s: &mut crate::app::App, tx| s.search_tag(&click_tag, tx))
            } else {
                badge.el()
            }
        };
        let value: El = match f.kind {
            FieldKind::Pill if is_tags => {
                let parts = front_matter_tags(f);
                if parts.len() > 1 {
                    let mut r_ = row().w_full().flex_wrap().gap(r(b * 0.35)).pt(((b * 1.55 - 20.0) / 2.0).round().max(0.0));
                    for (j, clean) in parts.into_iter().enumerate() {
                        r_ = r_.child(make_tag(j, clean));
                    }
                    r_
                } else {
                    let clean = parts.into_iter().next().unwrap_or_else(|| f.value.trim().trim_start_matches('#').to_string());
                    one_line(make_tag(0, clean))
                }
            }
            FieldKind::Pill => {
                let glyph = is_front_matter_date(&f.value).then_some(&icons::CALENDAR);
                one_line(front_badge(cx, &f.value, status_tone(cx, &f.key, &f.value), glyph))
            }
            FieldKind::List => {
                let mut r_ = row().w_full().flex_wrap().gap(r(b * 0.35)).pt(((b * 1.55 - 20.0) / 2.0).round().max(0.0));
                if is_tags {
                    for (j, clean) in front_matter_tags(f).into_iter().enumerate() {
                        r_ = r_.child(make_tag(j, clean));
                    }
                } else {
                    for (j, it) in f.items.iter().enumerate() {
                        r_ = r_.child(front_badge(cx, it, None, None).key(format!("v-{j}")));
                    }
                }
                r_
            }
            FieldKind::Link => {
                let mut rich = Rich::default();
                let run = Run { t: f.value.clone(), link: Some(Link::Url(f.value.clone())), ..Run::default() };
                rich.runs(&[run], cx, super::Tone { color: c.link, size: vs, lead: 1.5, contained: true, quote_depth: 0 });
                // One line, cut in the middle when it is wider than the value column.
                one_line(rich.el(look.prose(vs, 1.5), c.link, cx.sel()).truncate_middle())
            }
            FieldKind::Empty => one_line(text("\u{2014}").font(look.prose(vs, 1.5)).color(c.ghost)),
            FieldKind::Text => cx.selectable_text(text(f.value.clone()).font(look.prose(vs, 1.5)).color(c.text).wrap()).w_full().pt(((b * 1.55 - vs * 1.5) / 2.0).round().max(0.0)),
        };
        let key = text(f.key.clone()).key("key").font(key_style).color(c.faint).text_case(TextCase::Uppercase).truncate().w(key_w - b);
        let key = el().w(key_w).h(rh).center_y().child(key);
        rows = rows.child(row().key(format!("f-{i}")).w_full().items_start().child(key).child(el().key("value").grow(1.0).min_w(0.0).child(value)));
    }
    body = body.child(rows);
    el().w_full().padding(pad).radius(6.0).fill(c.card).child(body)
}

#[cfg(test)]
mod tests {
    use crate::blocks::is_front_matter_date;

    #[test]
    fn blk_95_dates() {
        assert!(is_front_matter_date("2026-09-30") && is_front_matter_date("2026-09-30 12:00") && is_front_matter_date("2026-09-30T12:00"));
        assert!(!is_front_matter_date("2026-9-30") && !is_front_matter_date("Sep 30") && !is_front_matter_date("2026-09-301"));
    }
}
