//! Unified `<kbd>` key cap (`SZ-07`, `LK-01`) — locked to 2 sizes (`KbdSize::Sm` 10 pt compact,
//! `KbdSize::Md` 12 pt full), in Linear's UI monospace (`Berkeley Mono` / bundled `JetBrains Mono`),
//! inner radius 4 pt, outline badge with Phosphor SVG icons sized to match the badge font, panel
//! `dim` ink (`>= 4.5:1`).

use rune::{Color, El, icon, row, text};

use super::label;
use crate::roles::Roles;
use crate::theme::Pal;
use crate::ui::icons::keycap_icon;
use crate::ui::styles::{self, CAPTION, keys};
use crate::ui::tokens::{radius, space};

/// Size preset for `<kbd>` key caps — locked to 2 sizes maximum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KbdSize {
    /// Compact 10 pt badge (menus, palette rows, sidebar search, layout digits, modal footers).
    Sm,
    /// Full 12 pt badge (Keyboard Help table, Settings → Shortcuts).
    Md,
}

/// Phosphor icon box sizes matched to the `<kbd>` font cap-height (Phosphor glyphs occupy ~70%
/// of their 256×256 viewBox, so 11 pt beside 10 pt text and 12 pt beside 12 pt mono text match).
pub const KBD_ICON_COMPACT: f32 = 11.0;
pub const KBD_ICON_FULL: f32 = 12.0;

fn kbd_metrics(sz: KbdSize) -> (f32, f32, f32, f32, f32, f32) {
    match sz {
        KbdSize::Sm => (CAPTION, 14.0, space::PX_4, space::PX_2, KBD_ICON_COMPACT, 3.0),
        KbdSize::Md => (styles::scale::MONO_SM, 17.0, space::PX_6, space::PX_2, KBD_ICON_FULL, space::PX_4),
    }
}

pub fn kbd_sized(p: &Pal, label_: impl Into<String>, sz: KbdSize) -> El {
    let c = Roles::panel(p);
    let (font_sz, lh, px, py, icon_sz, gap) = kbd_metrics(sz);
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
        badge = badge.child(text(raw).font(keys(font_sz).lh(lh)).color(c.dim));
    } else {
        for tok in tokens {
            if let Some(ic) = keycap_icon(tok) {
                badge = badge.child(icon(ic, icon_sz).color(c.dim));
            } else {
                badge = badge.child(text(tok.to_string()).font(keys(font_sz).lh(lh)).color(c.dim));
            }
        }
    }
    badge
}

pub fn kbd(p: &Pal, label_: impl Into<String>, compact: bool) -> El {
    kbd_sized(p, label_, if compact { KbdSize::Sm } else { KbdSize::Md })
}

/// Invisible layout spacer with the exact footprint of `kbd(p, label_, compact)` so rows align
/// without duplicating `kbd_metrics` outside `components/kbd.rs`.
pub fn kbd_spacer(p: &Pal, label_: impl Into<String>, compact: bool) -> El {
    kbd(p, label_, compact).opacity(0.0).role("none")
}

/// Compact key cap paired with a muted hint caption (used across ALL modal footers, popovers,
/// help search, and empty-tab hints).
pub fn key_hint(p: &Pal, key_text: impl Into<String>, caption: impl Into<String>, caption_color: Color) -> El {
    row()
        .gap(space::PX_4)
        .center_y()
        .child(kbd_sized(p, key_text, KbdSize::Sm).key("kbd"))
        .child(label(caption, styles::small(), caption_color))
}
