//! Selectable choice cards, toggle/radio pills, and checkboxes composed from shared tokens.
//!
//! Used by Settings (theme cards, font cards, sync provider cards, choice pills, MCP tool
//! checkboxes and folder toggles).

use rune::{Color, El, Tx, col, icon, row};

use super::{Control, Highlight, OutlineConfig};
use crate::app::App;
use crate::theme::Pal;
use crate::ui::icons::CHECK;
use crate::ui::tokens::{Zone, radius, size, space};

/// Selectable bordered card (`radius::FIELD`, `role("radio")` inside a `radiogroup`
/// `focus_group`). Uses the unified [`Highlight`] codepath (`p.soft` fill + `1.5 pt` `p.acc`
/// border when selected; unified keyboard + mouse highlight with crisp flush border on focus).
pub fn choice_card(
    p: &Pal,
    key: impl Into<String>,
    aria_label: impl Into<String>,
    selected: bool,
    border_idle: Option<Color>,
    run: impl Fn(&mut App, &mut Tx) + 'static,
) -> El {
    let key = key.into();
    let card = col()
        .key(key.clone())
        .radius(radius::FIELD)
        .fill(if selected { p.soft } else { p.bg })
        .border(if selected { 1.5 } else { 1.0 }, if selected { p.acc } else { border_idle.unwrap_or(p.line) })
        .border_layout()
        .label(aria_label.into())
        .choice(selected, run);
    let mut hl = Highlight::chrome(p, Zone::Chrome)
        .key(key)
        .outline(OutlineConfig::flush(p.ink, 1.5));
    if selected {
        hl = hl.no_fill();
    }
    hl.apply(card)
}

/// Compact `28 pt` selectable pill (`radius::CONTROL`, `space::PAD_INPUT_X`), used for radio
/// option chips (`is_radio = true`) and multi-select toggle chips (`is_radio = false`). Active
/// pills carry `p.soft` fill + `p.acc` border, matching [`choice_card`].
pub fn choice_pill(
    p: &Pal,
    key: impl Into<String>,
    aria_label: impl Into<String>,
    selected: bool,
    is_radio: bool,
    run: impl Fn(&mut App, &mut Tx) + 'static,
) -> El {
    let key = key.into();
    let mut base = row()
        .key(key.clone())
        .h(size::CONTROL_PANEL)
        .px(space::PAD_INPUT_X)
        .center()
        .radius(radius::CONTROL)
        .border(1.0, if selected { p.acc } else { p.line })
        .border_layout()
        .label(aria_label.into());
    if selected {
        base = base.fill(p.soft);
    }
    let base = Highlight::chrome(p, Zone::Chrome)
        .key(key)
        .outline(OutlineConfig::flush(p.ink, 1.0))
        .apply(base);
    if is_radio {
        base.choice(selected, run)
    } else {
        base.role("checkbox").checked(selected).control(run)
    }
}

/// `16 × 16` checkbox box (`radius::INNER`, accent fill + `CHECK` glyph when checked).
pub fn checkbox_box(p: &Pal, checked: bool) -> El {
    let mut bx = row()
        .key("box")
        .size(space::PX_16, space::PX_16)
        .center()
        .radius(radius::INNER)
        .border(1.5, if checked { p.button } else { p.mark })
        .border_layout();
    if checked {
        bx = bx.fill(p.button).child(icon(&CHECK, 11.0).color(p.on_acc));
    }
    bx
}
