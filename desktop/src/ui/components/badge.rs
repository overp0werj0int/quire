//! Unified count pills and readable error/status lines (`SZ-09`, `LK-09`).

use rune::{Color, El, el, row, text};

use super::padded;
use crate::roles::Roles;
use crate::theme::Pal;
use crate::ui::styles::{self, error_ink, nav};
use crate::ui::tokens::{radius, space};

/// Unified numeric count pill (11 pt panel font, `SZ-09`).
pub fn count_pill(p: &Pal, key: impl Into<String>, count: usize) -> El {
    let c = Roles::panel(p);
    row()
        .key(key.into())
        .h(16.0)
        .px(space::PX_6)
        .center()
        .radius(radius::PILL)
        .fill(c.hover)
        .child(text(count.to_string()).font(nav(styles::scale::SMALL, false).features(styles::INTER_FEATURES_TNUM)).color(c.faint))
}

/// Accent-tinted tag badge (`radius::INNER`, `p.soft` fill, `p.acc` medium ink), used for palette
/// mode badges (`open`, `run`, `move`) and MCP capability tags (`writes`).
pub fn tag_badge(p: &Pal, label_: impl Into<String>) -> El {
    padded(label_, styles::sans(styles::scale::SMALL, styles::weight::MEDIUM), p.acc, space::PX_6, space::PX_2, 0.0)
        .radius(radius::INNER)
        .fill(p.soft)
}

/// Small 6 pt circular status indicator dot.
pub fn status_dot(color: Color) -> El {
    el().size(space::PX_6, space::PX_6).radius(radius::PILL).fill(color)
}

/// Maximum individual subtask dots before collapsing to a single status dot + `done/total`.
pub const MAX_SUBTASK_DOTS: usize = 5;

/// Subtask progress indicator dot (6 pt circle): solid fill when `done`, 1.5 pt outlined circle
/// when incomplete.
pub fn progress_dot(color: Color, done: bool) -> El {
    let dot = el().size(space::PX_6, space::PX_6).radius(radius::PILL);
    if done {
        dot.fill(color)
    } else {
        dot.border(1.5, color).border_layout()
    }
}

/// Shared subtask progress summary (Board cards and Card Mini Window header): renders individual
/// [`progress_dot`] circles up to [`MAX_SUBTASK_DOTS`] (5), then collapses to one dot plus a
/// compact `done/total` readout in `styles::small()`.
pub fn subtask_progress(dots: &[bool], color: Color, faint: Color, key: impl Into<String>) -> El {
    let done_n = dots.iter().filter(|&&d| d).count();
    let total_n = dots.len();
    let mut wrap = row()
        .key(key.into())
        .flex_wrap()
        .gap(space::GAP_TIGHT)
        .center_y()
        .label(format!("{done_n} of {total_n} subtasks done"));
    if total_n <= MAX_SUBTASK_DOTS {
        for &done in dots {
            wrap = wrap.child(progress_dot(color, done));
        }
    } else {
        wrap = wrap
            .child(progress_dot(color, done_n == total_n))
            .child(text(format!("{done_n}/{total_n}")).font(styles::small().features(styles::INTER_FEATURES_TNUM)).color(faint));
    }
    wrap
}

/// Unified readable error line (`LK-09`): `styles::control()` (12 pt) in `error_ink(p)`
/// (`>= 5.0:1` across all 15 themes), wrapped.
pub fn error_line(p: &Pal, msg: impl Into<String>) -> El {
    text(msg.into())
        .font(styles::control())
        .color(error_ink(p))
        .wrap()
        .shrink()
        .min_w(0.0)
}
