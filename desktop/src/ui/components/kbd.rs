//! Unified `<kbd>` key cap (`SZ-07`, `LK-01`): 10 pt compact (menus, palette rows, sidebar search,
//! and footers; 14 pt line = 1.40×) or 12 pt full (`scale::MONO_SM`, 17 pt line = 1.42×; shortcut
//! tables and headers), in Linear's UI monospace (`Berkeley Mono` / bundled `JetBrains Mono`),
//! inner radius 4 pt, outline badge with Phosphor SVG icons sized to match the badge font, panel
//! `dim` ink (`>= 4.5:1`).

use rune::{Color, El, icon, row, text};

use super::label;
use crate::roles::Roles;
use crate::theme::Pal;
use crate::ui::icons::keycap_icon;
use crate::ui::styles::{self, CAPTION, keys};
use crate::ui::tokens::{radius, space};

/// Phosphor icon box sizes matched to the `<kbd>` font cap-height (Phosphor glyphs occupy ~70%
/// of their 256×256 viewBox, so 11 pt beside 10 pt text and 12 pt beside 12 pt mono text match).
pub const KBD_ICON_COMPACT: f32 = 11.0;
pub const KBD_ICON_FULL: f32 = 12.0;

fn kbd_metrics(compact: bool) -> (f32, f32, f32, f32, f32, f32) {
    if compact {
        (CAPTION, 14.0, space::PX_4, space::PX_2, KBD_ICON_COMPACT, 3.0)
    } else {
        (styles::scale::MONO_SM, 17.0, space::PX_6, space::PX_2, KBD_ICON_FULL, space::PX_4)
    }
}

pub fn kbd(p: &Pal, label_: impl Into<String>, compact: bool) -> El {
    let c = Roles::panel(p);
    let (sz, lh, px, py, icon_sz, gap) = kbd_metrics(compact);
    let raw = label_.into();
    let tokens: Vec<&str> = raw.split(' ').filter(|t| !t.is_empty()).collect();
    let mut badge = row()
        .px(px)
        .py(py)
        .gap(gap)
        .radius(radius::INNER)
        .fill(c.raised)
        .border(1.0, c.hairline)
        .border_layout()
        .center()
        .role("kbd")
        .label(raw.clone());
    if tokens.is_empty() {
        badge = badge.child(text(raw).font(keys(sz).lh(lh)).color(c.dim));
    } else {
        for tok in tokens {
            if let Some(ic) = keycap_icon(tok) {
                badge = badge.child(icon(ic, icon_sz).color(c.dim));
            } else {
                badge = badge.child(text(tok.to_string()).font(keys(sz).lh(lh)).color(c.dim));
            }
        }
    }
    badge
}

/// Compact key cap paired with a muted hint caption (used in palette footers and help search).
pub fn key_hint(p: &Pal, key_text: impl Into<String>, caption: impl Into<String>, caption_color: Color) -> El {
    row()
        .gap(space::PX_4)
        .center_y()
        .child(kbd(p, key_text, true).key("kbd"))
        .child(label(caption, styles::small(), caption_color))
}
