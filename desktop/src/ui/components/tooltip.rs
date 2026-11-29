//! Unified tooltip surface (`HelpLook`): matches Quire's floating pill surface (`p.bg` at 94%,
//! 1 pt `p.line` border, `Elevation::Toolbar`), `radius::CONTROL` (6 pt), `8 × 4` padding,
//! `styles::tooltip()` (11.5 pt panel family) in `p.ink`. Tooltips show plain action/label text
//! with no keycaps; shortcuts live in menus, Keyboard Help, Settings → Shortcuts, and Palette.

use crate::theme::Pal;
use crate::ui::styles;
use crate::ui::tokens::{Elevation, radius, space};

/// Builds Quire's `HelpLook` for the active palette `p`.
pub fn tooltip_look(p: &Pal) -> rune::HelpLook {
    rune::HelpLook::system(p.dark)
        .fill(p.bg.alpha(0.94))
        .ink(p.ink)
        .ring(1.0, p.line)
        .radius(radius::CONTROL)
        .padding(space::PX_8, space::PX_4)
        .font(styles::tooltip())
        .max_width(Some(super::chrome::TIP_WRAP))
        .shadows(Elevation::Toolbar.shadows(p, 1.0))
}
