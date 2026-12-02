//! Dedicated task status toggle pill (`progress_dot` + `"Open"`/`"Done"` label).
//!
//! Distinct from square checkboxes (`components::checkbox_box`): renders a compact 24 pt
//! rounded-full status indicator pill with `Highlight::chrome`, `focus::stop`, and `Control`
//! keyboard activation (used in the Card Mini-Window header).

use rune::{Color, Cursor, El, Tx, row};

use super::{Control, Highlight, label, progress_dot};
use crate::app::App;
use crate::theme::Pal;
use crate::ui::focus;
use crate::ui::styles;
use crate::ui::tokens::{Zone, motion, radius, size, space, state};

/// Interactive task status toggle pill (`role="checkbox"`): filled dot + `"Done"` when complete,
/// outlined dot + `"Open"` (or custom label like `"New task"`) when incomplete.
#[allow(clippy::too_many_arguments)]
pub fn status_toggle(
    p: &Pal,
    key: impl Into<String>,
    done: bool,
    text_override: Option<&str>,
    disabled: bool,
    dot_color: Color,
    text_color: Color,
    run: impl Fn(&mut App, &mut Tx) + 'static,
) -> El {
    let key = key.into();
    let label_text = text_override.unwrap_or(if done { "Done" } else { "Open" });
    let aria = if done { "Done, toggle task" } else { "Open, toggle task" };
    let pill = row()
        .key(key.clone())
        .h(size::CONTROL_BAR)
        .px(space::PX_6)
        .gap(space::PX_6)
        .center_y()
        .radius(radius::CONTROL)
        .role("checkbox")
        .checked(done)
        .label(aria)
        .child(progress_dot(dot_color, done))
        .child(label(label_text, styles::small(), text_color));
    if disabled {
        pill.disabled(true).opacity(state::DISABLED_CONTENT)
    } else {
        let hover_anim = if crate::motion::reduced() { rune::Anim::INSTANT } else { motion::hover_fade() };
        Highlight::chrome(p, Zone::Page).key(key).apply(
            focus::stop(pill)
                .cursor(Cursor::Pointer)
                .hover_motion(hover_anim, hover_anim)
                .help("Toggle task")
                .control(run),
        )
    }
}
