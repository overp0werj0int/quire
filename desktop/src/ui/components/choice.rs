//! Selectable choice cards, toggle/radio pills, and checkboxes composed from shared tokens.
//!
//! Used by Settings (theme cards, font cards, sync provider cards, choice pills, MCP tool
//! checkboxes and folder toggles).

use rune::{Color, El, Tx, col, icon, row, text};

use super::Control;
use crate::app::App;
use crate::theme::Pal;
use crate::ui::icons::CHECK;
use crate::ui::styles;
use crate::ui::tokens::{radius, size, space};

/// Selectable bordered card (`radius::FIELD`, `role("radio")` inside a `radiogroup`
/// `focus_group`). Uses regular flat highlight (`p.soft` fill + `1.5 pt` `p.acc` border when
/// selected; `p.hover` on hover; `p.ink` border on keyboard focus — never `SelectionGlass`).
pub fn choice_card(
    p: &Pal,
    key: impl Into<String>,
    aria_label: impl Into<String>,
    selected: bool,
    border_idle: Option<Color>,
    run: impl Fn(&mut App, &mut Tx) + 'static,
) -> El {
    let mut card = col()
        .key(key.into())
        .radius(radius::FIELD)
        .fill(if selected { p.soft } else { p.bg })
        .border(if selected { 1.5 } else { 1.0 }, if selected { p.acc } else { border_idle.unwrap_or(p.line) })
        .border_layout()
        .no_focus_ring()
        .focus_border(p.ink)
        .label(aria_label.into())
        .choice(selected, run);
    if !selected {
        card = card.hover(p.hover);
    }
    card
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
    let mut base = row()
        .key(key.into())
        .h(size::CONTROL_PANEL)
        .px(space::PAD_INPUT_X)
        .center()
        .radius(radius::CONTROL)
        .border(1.0, if selected { p.acc } else { p.line })
        .border_layout()
        .hover(p.hover)
        .no_focus_ring()
        .focus_border(p.ink)
        .label(aria_label.into());
    if selected {
        base = base.fill(p.soft);
    }
    if is_radio {
        base.choice(selected, run)
    } else {
        base.role("checkbox").checked(selected).control(run)
    }
}

/// Compact `24 pt` (`size::CONTROL_BAR`) ephemeral toggle/filter chip built on [`choice_pill`],
/// used in Board headers (`Hide done`, `#tag` filters) and inline filter strips. Active chips
/// render in `p.acc` on `p.soft`; idle chips render in `styles::caption_ink(p)` (`>= 4.5:1`).
pub fn filter_pill(
    p: &Pal,
    key: impl Into<String>,
    label_text: impl Into<String>,
    aria_label: impl Into<String>,
    selected: bool,
    run: impl Fn(&mut App, &mut Tx) + 'static,
) -> El {
    let ink = if selected { p.acc } else { styles::caption_ink(p) };
    choice_pill(p, key, aria_label, selected, false, run)
        .h(size::CONTROL_BAR)
        .px(space::PX_8)
        .child(text(label_text.into()).font(styles::small()).color(ink))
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
