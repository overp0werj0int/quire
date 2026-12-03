//! Live Attachments Gallery Tab view (`TabKind::Attachments`, `P-ATT-01`):
//!
//! - Top bar mode tools: filter `segmented_sm` (`All`, `Images`, `Files`, `Unlinked · N`),
//!   sort `segmented_sm` (`Name`, `Modified`, `Size`), and right-aligned mono tabular summary
//!   (`128 items · 214 MB`).
//! - Responsive thumbnail grid: `160 pt` tiles, `4:3` aspect ratio (`160 × 120`), `radius::FIELD`
//!   (`8 pt`), `1 pt` `c.hairline`, `16 pt` gap. Thumbnails fit (never crop) over tonal `c.panel`.
//! - Under each tile: `12 pt` middle-elided filename preserving extension and `11 pt` `c.dim`
//!   metadata (`1.2 MB · 3 notes`).
//! - Selection uses `Highlight::spatial` gliding smoothly over the selected tile with arrow-key
//!   navigation, `Space` shared Lightbox, `Enter` jump to primary linking note, `Ctrl+C` Markdown
//!   link copy, and `Delete` to `.trash/`.

use rune::{Cursor, El, ScrollFade, ScrollSpec, Transition, col, el, icon, row, text};

use super::V;
use super::components::{
    Button, ButtonVariant, EmptyState, Highlight, IconButton, IconButtonSize, OutlineConfig, TagBadge, TagTone,
    ToggleKind, bar_sep, label, seg, segmented_sm,
};
use super::icons::{CIRCLE_DASHED, FILE_TEXT, IMAGE, SIDEBAR_RIGHT};
use super::styles::{INTER_FEATURES_TNUM, MONO_CODE_TNUM, control, control_medium, literal, sans, scale, small, weight};
use super::tokens::{motion, radius, space};
use crate::app::App;
use crate::attachments::{
    AttachmentFilter, AttachmentItem, AttachmentSort, elide_middle, filter_and_sort, format_bytes, format_item_meta,
    format_summary, grid_cols, thumb_key, tile_key, unlinked_badge_key,
};
use crate::roles::Roles;

/// Tile width in logical points (`160 pt`).
pub const TILE_W: f32 = 160.0;
/// Thumbnail frame height (`4:3` aspect ratio -> `120 pt`).
pub const THUMB_H: f32 = 120.0;
/// Gap between adjacent tiles horizontally and vertically (`16 pt`).
pub const GRID_GAP: f32 = space::PX_16;
/// Outer padding around the gallery grid (`24 pt`).
pub const GRID_PAD: f32 = space::PX_24;
/// Label height below each thumbnail: `6 pt` gap + `16 pt` filename + `2 pt` gap + `16 pt` meta.
const LABEL_GAP: f32 = space::PX_6;
const NAME_H: f32 = 16.0;
const META_GAP: f32 = space::PX_2;
const META_H: f32 = 16.0;
/// Total uniform cell height (`160 pt`).
pub const CELL_H: f32 = THUMB_H + LABEL_GAP + NAME_H + META_GAP + META_H;

/// Titlebar breadcrumb for the live Attachments Gallery Tab.
pub(super) fn crumb(v: V) -> El {
    let p = v.p;
    let c = Roles::new(p);
    row()
        .key("att-crumb")
        .gap(space::PX_6)
        .center_y()
        .shrink()
        .min_w(0.0)
        .child(icon(&IMAGE, 14.0).color(c.dim))
        .child(
            text("attachments/")
                .font(sans(scale::BODY, weight::MEDIUM))
                .color(p.ink)
                .truncate()
                .shrink()
                .min_w(0.0),
        )
}

/// Top bar mode tools: filter segmented group, sort segmented group, and right-aligned mono
/// tabular summary (`128 items · 214 MB`).
pub(super) fn bar_tools(v: V) -> El {
    let p = v.p;
    let s = v.s;
    let c = Roles::new(p);
    let inv = s.attachments_inventory();
    let vis = filter_and_sort(&inv.items, s.attachments.filter, s.attachments.sort);
    let vis_bytes: u64 = vis.iter().map(|i| i.size).sum();
    let summary = format_summary(vis.len(), vis_bytes);
    let unlinked_lbl = format!("Unlinked · {}", inv.unlinked_count);

    let filter_ctrl = super::focus::stop(segmented_sm(
        p,
        "att-filter",
        "Filter attachments",
        vec![
            seg("All", s.attachments.filter == AttachmentFilter::All, |s, tx| {
                s.set_attachment_filter(AttachmentFilter::All);
                if !tx.by_keys() {
                    s.keys_to_note(tx);
                }
            })
            .key(AttachmentFilter::All.key()),
            seg("Images", s.attachments.filter == AttachmentFilter::Images, |s, tx| {
                s.set_attachment_filter(AttachmentFilter::Images);
                if !tx.by_keys() {
                    s.keys_to_note(tx);
                }
            })
            .key(AttachmentFilter::Images.key()),
            seg("Files", s.attachments.filter == AttachmentFilter::Files, |s, tx| {
                s.set_attachment_filter(AttachmentFilter::Files);
                if !tx.by_keys() {
                    s.keys_to_note(tx);
                }
            })
            .key(AttachmentFilter::Files.key()),
            seg(unlinked_lbl, s.attachments.filter == AttachmentFilter::Unlinked, |s, tx| {
                s.set_attachment_filter(AttachmentFilter::Unlinked);
                if !tx.by_keys() {
                    s.keys_to_note(tx);
                }
            })
            .key(AttachmentFilter::Unlinked.key())
            .aria_label(format!("Unlinked attachments ({})", inv.unlinked_count)),
        ],
    ))
    .no_window_drag();

    let sort_ctrl = super::focus::stop(segmented_sm(
        p,
        "att-sort",
        "Sort attachments",
        vec![
            seg("Name", s.attachments.sort == AttachmentSort::Name, |s, tx| {
                s.set_attachment_sort(AttachmentSort::Name);
                if !tx.by_keys() {
                    s.keys_to_note(tx);
                }
            })
            .key(AttachmentSort::Name.key()),
            seg("Modified", s.attachments.sort == AttachmentSort::Modified, |s, tx| {
                s.set_attachment_sort(AttachmentSort::Modified);
                if !tx.by_keys() {
                    s.keys_to_note(tx);
                }
            })
            .key(AttachmentSort::Modified.key()),
            seg("Size", s.attachments.sort == AttachmentSort::Size, |s, tx| {
                s.set_attachment_sort(AttachmentSort::Size);
                if !tx.by_keys() {
                    s.keys_to_note(tx);
                }
            })
            .key(AttachmentSort::Size.key()),
        ],
    ))
    .no_window_drag();

    let mut r = row()
        .key("right-zone")
        .h(super::titlebar::BAR_H)
        .pl(space::PX_6)
        .pr(space::PX_8)
        .gap(space::PX_8)
        .center_y()
        .no_window_drag()
        .role("toolbar")
        .label("Attachments gallery controls")
        .child(filter_ctrl)
        .child(bar_sep(p, "att-bar-sep", 16.0))
        .child(sort_ctrl);

    if super::editor::doc_width(v) >= 620.0 {
        r = r.child(bar_sep(p, "att-bar-sep-summary", 16.0)).child(
            text(summary)
                .key("att-summary")
                .font(literal(scale::MONO_SM).features(MONO_CODE_TNUM))
                .color(c.dim)
                .shrink(),
        );
    }
    let insp_open = v.right_visible() || v.right_over();
    let insp_tip = if insp_open { "Hide inspector" } else { "Show inspector" };
    let toggle_right = IconButton::new(p, "toggle-right", &SIDEBAR_RIGHT, insp_tip)
        .size(IconButtonSize::Sm)
        .toggle(ToggleKind::Switch(insp_open))
        .focus_stop()
        .keeps_text_selection()
        .on_press(|s: &mut App, tx| s.toggle_right(tx));
    r.child(bar_sep(p, "att-bar-sep-insp", 16.0)).child(toggle_right)
}

/// Main Gallery Tab body: responsive scrollable thumbnail grid with `Highlight::spatial` selection.
pub(super) fn gallery(v: V) -> El {
    let p = v.p;
    let s = v.s;
    let c = Roles::new(p);
    let inv = s.attachments_inventory();
    let vis = filter_and_sort(&inv.items, s.attachments.filter, s.attachments.sort);
    let avail_w = super::editor::doc_width(v);
    let cols = grid_cols(avail_w, GRID_PAD, TILE_W, GRID_GAP);
    s.attachments.grid_cols.set(cols);

    if inv.items.is_empty() {
        let empty = EmptyState::new(p, "att-empty", "No attachments yet")
            .icon(&IMAGE)
            .subtitle("Paste, drop, or insert images into a note to collect them in attachments/.")
            .el();
        return col()
            .key("att-gallery")
            .grow(1.0)
            .min_w(0.0)
            .min_h(0.0)
            .w_full()
            .h_full()
            .center()
            .child(empty);
    }

    if vis.is_empty() {
        let (title, sub) = match s.attachments.filter {
            AttachmentFilter::Images => ("No images", "No image files are in attachments/."),
            AttachmentFilter::Files => ("No other files", "All attachments in this folder are images."),
            AttachmentFilter::Unlinked => ("No unlinked attachments", "Every attachment is referenced by a note or Trash."),
            AttachmentFilter::All => ("No attachments", "Add files to attachments/ to see them here."),
        };
        let reset = Button::outline(p, "att-show-all", "Show all")
            .sm()
            .focus_stop()
            .on_press(|s: &mut App, tx| {
                s.set_attachment_filter(AttachmentFilter::All);
                s.keys_to_note(tx);
            });
        let empty = EmptyState::new(p, "att-empty-filter", title)
            .icon(&IMAGE)
            .subtitle(sub)
            .action(reset)
            .el();
        return col()
            .key("att-gallery")
            .grow(1.0)
            .min_w(0.0)
            .min_h(0.0)
            .w_full()
            .h_full()
            .center()
            .child(empty);
    }

    let sel_idx = s
        .attachments
        .selected
        .as_deref()
        .and_then(|sel| vis.iter().position(|i| i.rel == sel))
        .unwrap_or(0);

    let mut rows_col = col().key("att-grid-rows").gap(GRID_GAP);
    for (row_i, chunk) in vis.chunks(cols).enumerate() {
        let mut line = row().key(format!("att-row:{row_i}")).gap(GRID_GAP);
        for (col_i, item) in chunk.iter().enumerate() {
            let idx = row_i * cols + col_i;
            line = line.child(tile(v, &c, item, idx, idx == sel_idx));
        }
        rows_col = rows_col.child(line);
    }

    let [sx, sy, _, _] = Highlight::grid_item_rect(sel_idx, cols, TILE_W, CELL_H, GRID_GAP, GRID_GAP);
    let sel_rect = [sx, sy, TILE_W, THUMB_H];
    let lit = if s.layer().is_none() { 1.0 } else { 0.6 };
    let glide = if crate::motion::reduced() {
        rune::Spring::NONE
    } else {
        motion::layout_glide_spring()
    };
    let sel_rim = Highlight::spatial("att", p, &c, sel_rect)
        .keys("att-glass", "att-selection")
        .radius(radius::FIELD)
        .outline(OutlineConfig::outset(p.acc, 2.0, 1.0))
        .lit(lit)
        .rim_el();
    let sel_layer = el()
        .key("att-selection-layer")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .motion(glide)
        .child_exit(Transition::none())
        .paint_order(25)
        .inert()
        .child(sel_rim);

    let grid_inner = el()
        .key("att-grid-inner")
        .child(rows_col)
        .child(sel_layer);

    let content = col()
        .key("att-gallery")
        .w_full()
        .padding(GRID_PAD)
        .pb(GRID_PAD + 48.0)
        .child(grid_inner);

    let scroll = el()
        .key("attachments-scroll")
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .min_h(0.0)
        .w_full()
        .scroll(ScrollSpec { stick_bottom: false })
        .scroll_fade(ScrollFade::strength(space::SCROLL_FADE_PANEL))
        .role("grid")
        .label("Attachments gallery")
        .child(content);

    if s.attachments.filter == AttachmentFilter::Unlinked && inv.unlinked_count > 0 {
        let n = inv.unlinked_count;
        let noun = if n == 1 { "attachment" } else { "attachments" };
        let summary_txt = format!(
            "{n} unused {noun} · {} not referenced by any note or Trash.",
            format_bytes(inv.unlinked_bytes),
        );
        let armed = s.attachments.clean_armed();
        let clean_btn = if armed {
            Button::new(p, "att-clean-unlinked", format!("Confirm clean ({n})?"))
                .variant(ButtonVariant::ArmedDestructive)
                .sm()
                .focus_stop()
                .aria_label(format!("Confirm move {n} unused {noun} to trash"))
                .help("Click again to move unreferenced attachments to .trash/")
                .on_press(|s: &mut App, tx| s.clean_unused_attachments_press(tx))
        } else {
            Button::destructive(p, "att-clean-unlinked", format!("Clean unused attachments ({n})"))
                .sm()
                .focus_stop()
                .help("Move unreferenced attachments into .trash/ for safe recovery")
                .on_press(|s: &mut App, tx| s.clean_unused_attachments_press(tx))
        };
        let bar = row()
            .key("att-unlinked-bar")
            .w_full()
            .px(GRID_PAD)
            .py(space::PX_10)
            .gap(space::PX_12)
            .center_y()
            .justify_between()
            .fill(c.wash)
            .border_sides([0.0, 0.0, 1.0, 0.0], c.hairline)
            .border_layout()
            .child(
                row()
                    .gap(space::PX_8)
                    .center_y()
                    .grow(1.0)
                    .shrink()
                    .min_w(0.0)
                    .child(icon(&CIRCLE_DASHED, 14.0).color(c.dim))
                    .child(
                        text(summary_txt)
                            .key("att-unlinked-summary")
                            .font(control().features(INTER_FEATURES_TNUM))
                            .color(c.dim)
                            .truncate()
                            .shrink()
                            .min_w(0.0),
                    ),
            )
            .child(clean_btn);
        col()
            .key("att-gallery-wrap")
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .min_h(0.0)
            .w_full()
            .h_full()
            .child(bar)
            .child(scroll)
    } else {
        scroll
    }
}

/// One `160 pt` gallery tile: `4:3` (`160 × 120`) fitted thumbnail over tonal `c.panel`, plus
/// `12 pt` middle-elided filename and `11 pt` `c.dim` metadata beneath.
fn tile(v: V, c: &Roles, item: &AttachmentItem, idx: usize, selected: bool) -> El {
    let p = v.p;
    let rel = item.rel.clone();
    let box_w = TILE_W - 2.0;
    let box_h = THUMB_H - 2.0;

    let thumb_body = if item.is_image {
        let abs = v.s.vault.as_ref().map(|vt| vt.path.join(&item.rel));
        let img = abs.as_deref().and_then(|path| v.s.images.thumb(path, item.modified_ns));
        match img.and_then(|im| im.size().filter(|[w, h]| *w > 0 && *h > 0).map(|sz| (im, sz))) {
            Some((im, [nw, nh])) => {
                // Fit (contain, never crop) inside the 4:3 frame over tonal `c.panel`.
                let k = (box_w / nw as f32).min(box_h / nh as f32);
                let w = (nw as f32 * k).round().clamp(1.0, box_w);
                let h = (nh as f32 * k).round().clamp(1.0, box_h);
                el().pixels(im.pixels())
                    .size(w, h)
                    .role("img")
                    .label(item.name.clone())
            }
            None => icon(&IMAGE, 24.0).color(c.faint),
        }
    } else {
        let ext_label = if item.ext.is_empty() { "FILE".to_string() } else { item.ext.to_ascii_uppercase() };
        col()
            .gap(space::PX_6)
            .items_center()
            .child(icon(&FILE_TEXT, 24.0).color(c.dim))
            .child(TagBadge::new(p, ext_label).tone(TagTone::Neutral).el())
    };

    let mut thumb = row()
        .key(thumb_key(&item.rel))
        .size(TILE_W, THUMB_H)
        .radius(radius::FIELD)
        .clip_rounded(radius::FIELD)
        .fill(c.panel)
        .border(1.0, c.hairline)
        .border_layout()
        .center()
        .child(thumb_body);
    if item.is_unlinked() {
        // Quiet neutral pill (`CIRCLE_DASHED` + `Unlinked`, never harsh red) over a subtle
        // surface backing so it stays calm and WCAG-readable over light or dark thumbnails.
        let badge = row()
            .pin(None, Some(space::PX_6), Some(space::PX_6), None)
            .radius(radius::INNER)
            .fill(p.bg.alpha(0.92))
            .border(1.0, c.hairline)
            .border_layout()
            .child(
                TagBadge::new(p, "Unlinked")
                    .key(unlinked_badge_key(&item.rel))
                    .tone(TagTone::Neutral)
                    .leading_icon(&CIRCLE_DASHED)
                    .help("Not referenced by any note or Trash")
                    .el(),
            );
        thumb = thumb.child(badge);
    }
    let thumb = Highlight::lift(thumb, p, selected);

    let name_style = if selected { control_medium() } else { control() };
    let elided = elide_middle(&item.name, TILE_W - 2.0, |t| rune::text::measure(t, &[], name_style, None).0);
    let name_row = row()
        .w_full()
        .h(NAME_H)
        .center_y()
        .child(
            text(elided)
                .key(format!("att-name:{idx}"))
                .font(name_style)
                .color(if selected { p.ink } else { c.text })
                .truncate()
                .shrink()
                .min_w(0.0),
        );

    let meta_str = format_item_meta(item);
    let meta_row = row()
        .w_full()
        .h(META_H)
        .center_y()
        .child(
            label(meta_str, small().features(INTER_FEATURES_TNUM), c.dim)
                .key(format!("att-meta:{idx}"))
                .truncate()
                .shrink()
                .min_w(0.0),
        );

    let tip = format!("{} · {}", item.rel, format_item_meta(item));
    col()
        .key(tile_key(&item.rel))
        .size(TILE_W, CELL_H)
        .cursor(Cursor::Pointer)
        .role("gridcell")
        .label(item.name.clone())
        .help(tip)
        .on_press_tx(move |s: &mut App, tx| s.attachments_select(&rel, tx))
        .child(thumb)
        .child(el().h(LABEL_GAP))
        .child(name_row)
        .child(el().h(META_GAP))
        .child(meta_row)
}
