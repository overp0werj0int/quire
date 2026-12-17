//! Unified modal dialog frames, popup cards, floating bar edges and scroll-edge fades
//! (`LK-03`, `LK-14`, `SP-03`, `SP-08`, `SZ-08`).
//!
//! Every modal dialog (Settings, Lock, Trash, Palette, Help, Edit sheet, Lightbox) takes
//! `radius::DIALOG` (12 pt), `Elevation::Dialog` (theme-aware light/dark shadows) and a readable
//! border edge on dark scrims. Every lightweight popup (menus, find bar, layout picker) takes
//! `Elevation::Popup`.

use rune::{Color, El, ScrollFade, ScrollSpec, col, el};

use crate::roles::{Roles, mix};
use crate::theme::Pal;
use crate::ui::tokens::{Elevation, radius, size, space};

/// Edge fade height for scrolling modal sheets (`Settings`, `Help`).
pub const SCROLL_FADE: f32 = space::SCROLL_FADE_DIALOG;
/// Total vertical viewport clearance (`16 pt` top + `16 pt` bottom = `32 pt`) for capped popups
/// and menus (`vh - 32`, `P-MOT-02`).
pub const POPUP_VIEWPORT_MARGIN: f32 = space::PX_32;
/// Native `El::scroll_fade` edge strength for tall scrolling popups and menus (`P-MOT-02`).
pub const POPUP_SCROLL_FADE: f32 = space::SCROLL_FADE_PANEL;
/// Maximum width of an in-place citation/wikilink bloom card (`360 pt`, `P-PRV-05`).
pub const BLOOM_MAX_W: f32 = 360.0;
/// Internal padding of a bloom card (`12 pt`, `P-PRV-05`).
pub const BLOOM_PAD: f32 = space::PX_12;
/// Minimum viewport clearance kept around a bloom card (`12 pt`).
pub const BLOOM_MARGIN: f32 = space::PX_12;

/// Window placement and flip flags for an anchored bloom card (`P-PRV-05`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BloomPlacement {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub flipped_left: bool,
    pub flipped_up: bool,
}

/// Computes window coordinates for a `popup_frame` bloom card of size `(card_w, card_h)` blooming
/// out of `marker` (`[x, y, w, h]` in window points) inside a `(vw, vh)` viewport (`P-PRV-05`).
///
/// When `overlap_marker` is `true` (footnote citations `[^1]`), the top-left padded content starts
/// directly at the marker box so the footnote badge stays anchored at top-left. When `false`
/// (wikilinks `[[Note]]`), the card opens directly below the marker with a `4 pt` gap. Near the
/// right viewport edge, the card flips leftward so its trailing edge anchors to the marker; near
/// the bottom viewport edge, it flips upward.
pub fn bloom_pos(
    marker: [f32; 4],
    card_w: f32,
    card_h: f32,
    vw: f32,
    vh: f32,
    overlap_marker: bool,
) -> BloomPlacement {
    let [mx, my, mw, mh] = marker;
    let w = card_w.min(BLOOM_MAX_W).min((vw - 2.0 * BLOOM_MARGIN).max(120.0));
    let max_x = (vw - BLOOM_MARGIN - w).max(BLOOM_MARGIN);
    let right_x = if overlap_marker { mx - BLOOM_PAD } else { mx };
    let (x, flipped_left) = if right_x + w <= vw - BLOOM_MARGIN {
        (right_x.clamp(BLOOM_MARGIN, max_x), false)
    } else {
        let left_x = if overlap_marker { mx + mw + BLOOM_PAD - w } else { mx + mw - w };
        (left_x.clamp(BLOOM_MARGIN, max_x), true)
    };

    let gap = space::PX_4;
    let max_y = (vh - BLOOM_MARGIN - card_h).max(BLOOM_MARGIN);
    let below_y = if overlap_marker { my - BLOOM_PAD } else { my + mh + gap };
    let (y, flipped_up) = if below_y + card_h <= vh - BLOOM_MARGIN {
        (below_y.clamp(BLOOM_MARGIN, max_y), false)
    } else {
        let above_y = if overlap_marker { my + mh + BLOOM_PAD - card_h } else { my - gap - card_h };
        (above_y.clamp(BLOOM_MARGIN, max_y), true)
    };

    BloomPlacement { x, y, w, flipped_left, flipped_up }
}

/// Maximum height of a floating popup or menu inside a viewport of height `vh` (`vh - 32`).
pub fn popup_max_h(vh: f32) -> f32 {
    (vh - POPUP_VIEWPORT_MARGIN).max(size::MENU_ROW + 2.0 * space::PX_4)
}

/// Vertically scrollable popup body capped at `max_h` with native `El::scroll_fade` (`P-MOT-02`).
pub fn popup_scroll(scroll_key: impl Into<String>, max_h: f32, content: El) -> El {
    col()
        .key(scroll_key.into())
        .w_full()
        .min_h(0.0)
        .max_h(max_h)
        .scroll(ScrollSpec { stick_bottom: false })
        .scroll_fade(ScrollFade::strength(POPUP_SCROLL_FADE).full_at(1.0).linear())
        .scroll_margin(space::PX_8)
        .child(content)
}

/// Outer modal dialog frame: `radius::DIALOG` (12 pt), page background, 0.5 px hairline border
/// lifted on dark themes so the card edge separates cleanly from the scrim, and `Elevation::Dialog`.
pub fn dialog_frame(p: &Pal, key: impl Into<String>, max_w: Option<f32>) -> El {
    let c = Roles::new(p);
    let edge = if p.dark { mix(c.bg, c.text, 0.20) } else { c.hairline };
    let mut e = el()
        .key(key.into())
        .radius(radius::DIALOG)
        .fill(p.bg)
        .border(0.5, edge);
    if let Some(mw) = max_w {
        e = e.w_full().max_w(mw);
    }
    Elevation::Dialog.apply(e, p, 1.0)
}

/// Centered modal plane with uniform `space::DIALOG_MARGIN` (24 pt) horizontal clearance.
pub fn dialog_plane() -> El {
    col().center().px(space::DIALOG_MARGIN)
}

/// Lightweight popup backing (menus, find bar, layout picker): page background, 0.5 px hairline
/// border, and theme-aware `Elevation::Popup`.
pub fn popup_frame(e: El, p: &Pal) -> El {
    let c = Roles::new(p);
    Elevation::Popup.apply(e.fill(c.bg).border(0.5, c.hairline), p, 1.0)
}

/// Floating bar corner radius and 0.5 px hairline (formatting toolbar and find bar).
pub fn bar_edge(e: El, c: &Roles) -> El {
    e.radius(radius::CONTROL).border(0.5, c.hairline)
}

/// Scrolling sheet page with top and bottom edge fades (`Settings`, `Help`).
pub fn faded(name: &str, bg: Color, page: El) -> El {
    faded_h(name, bg, SCROLL_FADE, page)
}

/// Like [`faded`], with a custom edge-fade height `height`.
pub fn faded_h(name: &str, bg: Color, height: f32, page: El) -> El {
    let fade = |key: String, top: bool| {
        let stops = if top { [(0.0, bg), (1.0, bg.alpha(0.0))] } else { [(0.0, bg.alpha(0.0)), (1.0, bg)] };
        el().key(key)
            .pin(Some(0.0), Some(if top { 0.0 } else { -height }), Some(0.0), None)
            .h(height)
            .linear_gradient(std::f32::consts::PI, stops)
            .inert()
            .stuck_reveal(12.0)
    };
    let top = el()
        .key(format!("{name}-fade-top-hold"))
        .w_full()
        .h(0.0)
        .sticky_top(0.0)
        .paint_order(1)
        .child(fade(format!("{name}-fade-top"), true));
    let bottom = el()
        .key(format!("{name}-fade-hold"))
        .w_full()
        .h(0.0)
        .sticky_bottom(0.0)
        .child(fade(format!("{name}-fade"), false));
    col().key(format!("{name}-page")).w_full().child(top).child(page).child(bottom)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{THEMES, contrast, theme_pal};

    /// D4: popup and dialog borders show clearly against every theme background.
    #[test]
    fn floating_edge_shows_on_every_theme() {
        for t in THEMES {
            let p = theme_pal(t.id, t.dark);
            let c = Roles::new(p);
            let edge = c.bg.mix(c.hairline.alpha(1.0), c.hairline.a);
            assert!(contrast(edge, c.bg) >= 1.1, "{}: popup edge {:.2}:1", t.id, contrast(edge, c.bg));
            let ring = Elevation::Popup.shadows(p, 1.0)[0].color;
            let old = c.bg.mix(ring.alpha(1.0), ring.a);
            assert!(contrast(edge, c.bg) >= contrast(old, c.bg) * 0.9, "{}: edge visibility regressed", t.id);
        }
    }

    #[test]
    fn bloom_pos_anchors_top_left_and_flips_near_viewport_edges() {
        // Footnote in middle of viewport: badge inside 12 pt padding stays anchored at marker (mx, my).
        let fn_mid = bloom_pos([420.0, 200.0, 8.0, 14.0], 340.0, 100.0, 1280.0, 800.0, true);
        assert!(!fn_mid.flipped_left && !fn_mid.flipped_up);
        assert_eq!((fn_mid.x, fn_mid.y, fn_mid.w), (420.0 - BLOOM_PAD, 200.0 - BLOOM_PAD, 340.0));

        // Footnote near right edge flips leftward and stays within viewport margin.
        let fn_right = bloom_pos([1120.0, 200.0, 8.0, 14.0], 420.0, 100.0, 1280.0, 800.0, true);
        assert!(fn_right.flipped_left && !fn_right.flipped_up);
        assert_eq!(fn_right.w, BLOOM_MAX_W, "clamped to max_w = 360 pt");
        assert!(fn_right.x + fn_right.w <= 1280.0 - BLOOM_MARGIN + 0.01);
        assert!(fn_right.x < 1120.0);

        // Wikilink below marker normally, flipping upward near bottom edge.
        let wiki_mid = bloom_pos([300.0, 200.0, 60.0, 20.0], 320.0, 110.0, 1280.0, 800.0, false);
        assert!(!wiki_mid.flipped_left && !wiki_mid.flipped_up);
        assert_eq!((wiki_mid.x, wiki_mid.y), (300.0, 224.0));

        let wiki_bot = bloom_pos([300.0, 740.0, 60.0, 20.0], 320.0, 110.0, 1280.0, 800.0, false);
        assert!(wiki_bot.flipped_up);
        assert!(wiki_bot.y + 110.0 <= 740.0);
    }
}
