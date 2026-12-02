//! Selectable choice cards, toggle/radio pills, and unified checkboxes composed from shared tokens.
//!
//! Used by Settings (theme cards, font cards, sync provider cards, accent theme pill, MCP tool
//! checkboxes and folder toggles), Map Layout Picker, Preview task lists, Board Tags dropdown,
//! Tag Picker, and Mind Map task nodes.

use rune::{Color, Cursor, El, Tx, col, icon, row};

use super::{Control, Highlight, OutlineConfig};
use crate::app::App;
use crate::theme::Pal;
use crate::ui::focus;
use crate::ui::icons::CHECK;
use crate::ui::tokens::{Zone, radius, size, space};

/// Checkbox size preset — locked to 2 sizes maximum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckboxSize {
    /// Inline prose / compact task checkbox (14 × 14 pt).
    Sm,
    /// Standard UI list / form checkbox (16 × 16 pt).
    Md,
}

impl CheckboxSize {
    pub const fn box_px(self) -> f32 {
        match self {
            CheckboxSize::Sm => 14.0,
            CheckboxSize::Md => space::PX_16,
        }
    }

    pub const fn check_px(self) -> f32 {
        match self {
            CheckboxSize::Sm => 10.0,
            CheckboxSize::Md => 11.0,
        }
    }
}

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
        .gap(space::PX_6)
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

/// Standard `16 × 16` checkbox visual box (`CheckboxSize::Md`, `radius::INNER`, accent fill +
/// `CHECK` glyph when checked).
pub fn checkbox_box(p: &Pal, checked: bool) -> El {
    checkbox_box_sized(p, checked, CheckboxSize::Md, 1.0)
}

/// Sized & optionally zoom-scaled checkbox visual box (`CheckboxSize::Sm` 14 pt or `Md` 16 pt).
pub fn checkbox_box_sized(p: &Pal, checked: bool, sz: CheckboxSize, scale: f32) -> El {
    let k = scale.max(0.25);
    let side = sz.box_px() * k;
    let check_sz = sz.check_px() * k;
    let rad = (radius::INNER * k).max(2.0);
    let bw = (1.5 * k).max(1.0);
    let mut bx = row()
        .key("box")
        .size(side, side)
        .center()
        .radius(rad)
        .border(bw, if checked { p.button } else { p.mark })
        .border_layout();
    if checked {
        bx = bx.fill(p.button).child(icon(&CHECK, check_sz).color(p.on_acc));
    } else {
        // Immediate accent hover edge (`BLK-30`) when inside a `.hover_group()` hit target.
        bx = bx.child(
            rune::el()
                .key("hot")
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .radius(rad)
                .border(bw, p.acc)
                .group_opacity(0.0, 1.0),
        );
    }
    bx
}

/// Standalone interactive checkbox control (`>= 24 × 24` pointer target, `role("checkbox")`,
/// `Highlight::chrome`, `focus::stop`, keyboard activation) wrapping [`checkbox_box_sized`].
#[allow(clippy::too_many_arguments)]
#[allow(dead_code)]
pub fn checkbox_control(
    p: &Pal,
    key: impl Into<String>,
    aria_label: impl Into<String>,
    checked: bool,
    sz: CheckboxSize,
    scale: f32,
    zone: Zone,
    run: impl Fn(&mut App, &mut Tx) + 'static,
) -> El {
    let k = scale.max(0.25);
    let target = (size::CONTROL_BAR * k).max(sz.box_px() * k);
    let key = key.into();
    let hit = focus::stop(row())
        .key(key.clone())
        .size(target, target)
        .center()
        .radius(radius::INNER * k)
        .cursor(Cursor::Pointer)
        .role("checkbox")
        .checked(checked)
        .label(aria_label.into())
        .child(checkbox_box_sized(p, checked, sz, k));
    Highlight::chrome(p, zone).key(key).apply(hit).control(run)
}
