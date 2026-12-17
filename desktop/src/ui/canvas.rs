//! Canvas workspace view (Stage 1: breadcrumb, read-only parse error display, dotted table
//! surface with empty-canvas help line, and right panel shell).

use rune::{El, Key, KeyEvent, Mods, Shape, Tx, col, el, icon, row, text, text_input};

use super::V;
use super::components::{Button, Hint, IconButton, IconButtonSize, input_focus_ring_when, label};
use super::icons::{CANVAS, COPY};
use super::styles::{self, medium, mono, mono_line, sans, scale, weight};
use super::tokens::{Zone, radius, size, space};
use crate::app::App;
use crate::canvas;
use crate::roles::Roles;

/// Title bar breadcrumb for an open canvas (`Canvases / <name>`), reusing the shared inline
/// titlebar rename field (`"rename"`).
pub(super) fn crumb(v: V) -> El {
    let p = v.p;
    let s = v.s;
    let c = Roles::new(p);
    let Some(rel) = s.active_canvas() else {
        return el().key("crumb");
    };
    let name = canvas::canvas_name(rel).to_string();
    let copy_btn = IconButton::new(p, "copy-path", &COPY, "Copy path")
        .size(IconButtonSize::Sm)
        .focus_stop()
        .keeps_text_selection()
        .no_window_drag()
        .on_press(super::titlebar::act(|s, tx| s.copy_path(tx)));
    let folder = text("Canvases")
        .key("crumb-folder")
        .font(styles::control())
        .color(c.faint);
    let sep = text("/").font(styles::control()).color(c.faint);
    let title = if let Some(ed) = &s.renaming {
        let field = super::focus::stop(text_input(ed, styles::control()))
            .key("rename")
            .single_line()
            .w(200.0)
            .px(space::PX_6)
            .py(2.0)
            .color(p.ink)
            .hint("Canvas name", c.faint)
            .caret(p.ink, p.sel)
            .on_edit(|s: &mut App| s.renaming.as_mut().expect("renaming"))
            .on_input_key(|s: &mut App, ev: &KeyEvent, tx: &mut Tx| {
                if crate::keys::esc_again(ev, tx) {
                    return true;
                }
                if ev.mods != Mods::default() {
                    return false;
                }
                match ev.key {
                    Key::Enter => {
                        s.commit_rename(tx);
                        true
                    }
                    Key::Escape => {
                        s.cancel_rename(tx);
                        true
                    }
                    _ => false,
                }
            })
            .on_focus_change(|s: &mut App, focused, _| {
                if !focused {
                    s.commit_rename_inline();
                }
            });
        input_focus_ring_when(
            row()
                .key("rename-wrap")
                .h(size::CONTROL_BAR)
                .center_y()
                .radius(radius::CONTROL)
                .fill(p.bg)
                .border(1.0, p.line)
                .child(field),
            p,
            ed.focused,
        )
        .no_window_drag()
    } else {
        Button::ghost(p, "crumb-file", name)
            .sm()
            .zone(Zone::Chrome)
            .leading(icon(&CANVAS, 13.0).color(c.dim))
            .focus_stop()
            .keeps_text_selection()
            .on_press(|s: &mut App, tx| s.start_rename(tx))
            .no_window_drag()
    };
    row()
        .key("crumb")
        .gap(space::PX_4)
        .center_y()
        .role("toolbar")
        .label("Canvas path")
        .focus_group()
        .child(copy_btn)
        .child(folder)
        .child(sep)
        .child(title)
}

/// Top-bar tools for a canvas tab (placeholder expanded in Stages 3–8).
pub(super) fn layout_tools(_v: V, r: El) -> El {
    r
}

/// Builds a dotted background `Shape` covering `w × h` at spacing `step`.
pub(crate) fn dot_grid_shape(w: f32, h: f32, ox: f32, oy: f32, step: f32, r: f32, color: rune::Color) -> Shape {
    let step = step.max(8.0);
    let mut shape = Shape::new();
    let sx = ((ox % step) + step) % step;
    let sy = ((oy % step) + step) % step;
    let d = r * 2.0;
    let mut y = sy;
    while y < h {
        let mut x = sx;
        while x < w {
            shape = shape.rounded_rect([x - r, y - r, d, d], r, color);
            x += step;
        }
        y += step;
    }
    shape
}

/// Main canvas viewport. When the `.canvas` file cannot be parsed, renders a read-only text view
/// with the failing line named (and never overwrites disk). Otherwise renders the dotted canvas
/// surface with the empty-canvas help line when empty.
pub(super) fn view(v: V) -> El {
    let p = v.p;
    let s = v.s;
    let c = Roles::new(p);
    let Some(rel) = s.active_canvas() else {
        return el().key("canvas-empty").grow(1.0);
    };
    if let Some(err) = &s.canvas.parse_error {
        return parse_error_view(v, rel, err);
    }
    let node_count = s.canvas.doc.as_ref().map_or(0, |d| d.nodes.len());
    let bg = crate::roles::mix(p.bg, p.ink, if p.dark { 0.03 } else { 0.025 });
    let dot_col = p.line.alpha(if p.dark { 0.45 } else { 0.7 });
    let dw = v.vw.max(400.0);
    let dh = v.vh.max(300.0);
    let dots = rune::canvas(dot_grid_shape(dw, dh, 12.0, 12.0, 24.0, 1.1, dot_col))
        .key("canvas-dots")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .inert();

    let mut stage = col()
        .key("canvas-stage")
        .grow(1.0)
        .w_full()
        .h_full()
        .min_w(0.0)
        .min_h(0.0)
        .fill(bg)
        .clip_rounded(0.0)
        .child(dots);

    if node_count == 0 {
        let help = row()
            .key("canvas-empty-help")
            .grow(1.0)
            .w_full()
            .justify_center()
            .center_y()
            .child(
                text("Drop notes here, or press I to insert.")
                    .font(sans(scale::BODY, weight::REGULAR))
                    .color(c.faint),
            );
        stage = stage.child(help);
    } else {
        let summary = row()
            .key("canvas-summary")
            .grow(1.0)
            .w_full()
            .justify_center()
            .center_y()
            .child(
                text(format!(
                    "{} — {} {}",
                    canvas::canvas_name(rel),
                    node_count,
                    if node_count == 1 { "card" } else { "cards" }
                ))
                .font(medium(scale::BODY))
                .color(c.dim),
            );
        stage = stage.child(summary);
    }
    stage
}

/// Read-only view for an unparseable `.canvas` file: names the failing line and displays the raw
/// file text without allowing writes.
fn parse_error_view(v: V, rel: &str, err: &canvas::CanvasParseError) -> El {
    let p = v.p;
    let s = v.s;
    let c = Roles::new(p);
    let raw = s.canvases().get(rel).map(String::as_str).unwrap_or("");
    let err_ink = styles::error_ink(p);
    let banner = row()
        .key("canvas-parse-error")
        .w_full()
        .px(space::PX_16)
        .py(space::PX_10)
        .gap(space::PX_8)
        .center_y()
        .fill(p.err.alpha(if p.dark { 0.14 } else { 0.08 }))
        .border_sides([0.0, 0.0, 1.0, 0.0], p.err.alpha(0.35))
        .border_layout()
        .child(
            text(format!(
                "Could not read canvas (read-only) — line {}: {}",
                err.line, err.message
            ))
            .font(medium(scale::CONTROL))
            .color(err_ink),
        );
    let code_style = mono(scale::MONO_SM, mono_line(scale::MONO_SM));
    let mut lines_col = col()
        .key("canvas-raw-lines")
        .w_full()
        .px(space::PX_16)
        .py(space::PX_16)
        .gap(2.0);
    for (idx, line) in raw.lines().enumerate() {
        let ln = idx + 1;
        let is_bad = ln == err.line;
        let row_el = row()
            .key(format!("canvas-raw-line:{ln}"))
            .w_full()
            .px(space::PX_6)
            .py(1.0)
            .gap(space::PX_12)
            .radius(radius::INNER)
            .fill(if is_bad { p.err.alpha(0.16) } else { rune::Color::TRANSPARENT })
            .child(
                text(format!("{ln:>4}"))
                    .font(code_style)
                    .color(if is_bad { err_ink } else { c.faint }),
            )
            .child(
                text(line.to_string())
                    .font(code_style)
                    .color(if is_bad { err_ink } else { p.ink }),
            );
        lines_col = lines_col.child(row_el);
    }
    col()
        .key("canvas-readonly-stage")
        .grow(1.0)
        .w_full()
        .h_full()
        .min_w(0.0)
        .min_h(0.0)
        .fill(p.bg)
        .child(banner)
        .child(super::components::panel_scroll("canvas-raw-scroll", lines_col).grow(1.0))
}

/// Right panel content when a canvas tab is open (Stage 4 & Stage 8 populate Show, Nearby, Path).
pub(super) fn panel(v: V) -> El {
    let p = v.p;
    let c = Roles::panel(p);
    let body = col()
        .key("canvas-panel-body")
        .w_full()
        .px(space::PX_12)
        .py(space::PX_12)
        .gap(space::PX_8)
        .child(super::components::section_header(p, "Show", false))
        .child(label("Canvas controls", styles::control(), c.faint));
    super::outline::outline_shell(v, None, body, Vec::new())
}
