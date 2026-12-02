//! Unified floating toolbar background and mini-bar buttons (`SP-02`, `LK-10`, `LK-13`).
//!
//! Shared by preview block actions, map cards, the edit sheet, the map zoom HUD, and the map
//! add-toolbar. `mini_button` / `mini_button_at` delegate directly to [`IconButton`] so every
//! 24 × 24 icon button shares one implementation.

use rune::{Color, El, Icon, row};

use super::icon_button::{IconButton, IconButtonSize};
use crate::theme::Pal;
use crate::ui::tokens::{Elevation, Zone, radius, size, state};

pub const MINI_BTN: f32 = size::MINI_BTN;
#[allow(dead_code)]
pub const MINI_ICON: f32 = size::MINI_ICON;
pub const MINI_BAR_H: f32 = size::MINI_BAR_H;
pub const MINI_BAR_PX: f32 = size::MINI_BAR_PX;
pub const MINI_BAR_GAP: f32 = size::MINI_BAR_GAP;
pub const MINI_BAR_RADIUS: f32 = radius::CONTROL;
pub const MINI_BTN_RADIUS: f32 = radius::INNER;

/// Width of a floating action mini-bar holding `n` uniform icon buttons.
pub fn mini_bar_w(n: usize) -> f32 {
    2.0 * MINI_BAR_PX + n as f32 * MINI_BTN + n.saturating_sub(1) as f32 * MINI_BAR_GAP
}

/// Shared floating toolbar backing (mini-bars, formatting toolbar, toasts, notices and canvas
/// HUD): 94% opaque page background, 1 pt border, and `Elevation::Toolbar` scaled by `k`.
/// Intentionally omits `backdrop_blur` to keep partial-damage redraws and Vulkan stability.
pub fn toolbar_surface(e: El, p: &Pal, k: f32) -> El {
    Elevation::Toolbar.apply(e.fill(p.bg.alpha(0.94)).border(k, p.line), p, k)
}

/// Shared floating mini-toolbar container (preview blocks, map cards, edit sheet, HUD), scaled by `k`.
/// Uses `role("toolbar").focus_group()` so any tabbable mini-bar acts as one composite Tab stop
/// with Left/Right arrow navigation between its buttons, matching the top bar (`right-zone`).
pub fn mini_bar_at(p: &Pal, key: &str, k: f32) -> El {
    toolbar_surface(
        row()
            .key(key)
            .h(MINI_BAR_H * k)
            .px(MINI_BAR_PX * k)
            .gap(MINI_BAR_GAP * k)
            .center_y()
            .radius(MINI_BAR_RADIUS * k)
            .role("toolbar")
            .focus_group(),
        p,
        k,
    )
}

/// Shared floating mini-toolbar container at 1× scale.
pub fn mini_bar(p: &Pal, key: &str) -> El {
    mini_bar_at(p, key, 1.0)
}

/// Uniform icon-only button for a floating mini-bar at scale `k`, delegating directly to
/// [`IconButton`] (`IconButtonSize::Sm`, `Zone::Page`, concentric `inner_radius`).
pub fn mini_button_at(p: &Pal, key: &str, glyph: &'static Icon, help: &str, tint: Option<(Color, Color)>, k: f32) -> El {
    let mut b = IconButton::new(p, key, glyph, help)
        .size(IconButtonSize::Sm)
        .zone(Zone::Page)
        .inner_radius()
        .scale(k)
        .cursor_pointer(true);
    if let Some((rest, hot)) = tint {
        b = b.tint(rest, hot);
    }
    b.el()
}

/// Uniform `24 × 24` icon-only button for a floating mini-bar, with tooltip.
pub fn mini_button(p: &Pal, key: &str, glyph: &'static Icon, help: &str, tint: Option<(Color, Color)>) -> El {
    mini_button_at(p, key, glyph, help, tint, 1.0)
}

/// Disabled opacity for mini-bar buttons (matches `state::DISABLED_CONTENT`, 38%).
#[allow(dead_code)]
pub const MINI_DISABLED_ALPHA: f32 = state::DISABLED_CONTENT;
