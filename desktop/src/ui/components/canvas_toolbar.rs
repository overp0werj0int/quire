//! Floating Canvas Tool Bar (`CanvasToolbar`) — one of the three canonical Canvas Mode
//! components (`SPEC.md`).
//!
//! Renders a bottom-centered floating pill of tool buttons with leading icons and subtle keycap
//! letter hints, highlighting the active tool through `Highlight::chrome`. Locked to two sizes:
//! `CanvasToolbarSize::Sm` (compact 28 pt buttons) and `CanvasToolbarSize::Md` (standard 32 pt
//! buttons).

use rune::{El, Icon, Tx, el, icon, row, text};

use super::{Highlight, popup_frame};
use crate::app::App;
use crate::roles::Roles;
use crate::theme::Pal;
use crate::ui::styles::{self, sans, weight};
use crate::ui::tokens::{Zone, radius, space};

/// Size preset for [`CanvasToolbar`] — locked to 2 sizes maximum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CanvasToolbarSize {
    /// Compact 28 × 28 pt tool buttons.
    Sm,
    /// Standard 32 × 32 pt tool buttons (default canvas bar).
    Md,
}

impl CanvasToolbarSize {
    const fn btn_size(self) -> f32 {
        match self {
            CanvasToolbarSize::Sm => 28.0,
            CanvasToolbarSize::Md => 32.0,
        }
    }

    const fn icon_size(self) -> f32 {
        match self {
            CanvasToolbarSize::Sm => 14.0,
            CanvasToolbarSize::Md => 15.0,
        }
    }
}

/// One tool action inside [`CanvasToolbar`].
pub struct CanvasToolItem {
    pub key: String,
    pub glyph: &'static Icon,
    pub label: String,
    pub shortcut: &'static str,
    pub active: bool,
    pub on_press: Box<dyn Fn(&mut App, &mut Tx)>,
}

/// Builder for the floating Canvas Tool Bar pill.
pub struct CanvasToolbar<'a> {
    p: &'a Pal,
    key: String,
    size: CanvasToolbarSize,
    items: Vec<CanvasToolItem>,
}

impl<'a> CanvasToolbar<'a> {
    pub fn new(p: &'a Pal, key: impl Into<String>, items: Vec<CanvasToolItem>) -> Self {
        Self {
            p,
            key: key.into(),
            size: CanvasToolbarSize::Md,
            items,
        }
    }

    pub fn size(mut self, size: CanvasToolbarSize) -> Self {
        self.size = size;
        self
    }

    pub fn el(self) -> El {
        let p = self.p;
        let c = Roles::new(p);
        let bsz = self.size.btn_size();
        let isz = self.size.icon_size();

        let mut bar = row()
            .gap(space::PX_4)
            .px(space::PX_6)
            .py(space::PX_4)
            .center_y();

        for item in self.items {
            let ink = if item.active { c.accent } else { Zone::Chrome.icon_rest(p) };
            let key_ink = if item.active { c.accent } else { c.faint };
            let active_bg = if item.active {
                c.accent.alpha(if p.dark { 0.16 } else { 0.10 })
            } else {
                rune::Color::TRANSPARENT
            };
            let on_press = item.on_press;
            let btn = Highlight::chrome(p, Zone::Chrome)
                .apply(
                    el().key(item.key)
                        .size(bsz, bsz)
                        .radius(radius::CONTROL)
                        .fill(active_bg)
                        .focusable(true)
                        .role("button")
                        .label(item.label.clone())
                        .cursor(rune::Cursor::Pointer)
                        .help(item.label.clone())
                        .on_press(move |s: &mut App, tx: &mut Tx| (on_press)(s, tx))
                        .child(
                            el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                                .center()
                                .pb(2.0)
                                .pr(3.0)
                                .child(icon(item.glyph, isz).color(ink)),
                        )
                        .child(
                            el().pin(None, None, Some(3.0), Some(1.0))
                                .inert()
                                .child(
                                    text(item.shortcut)
                                        .font(sans(styles::scale::CAPTION, weight::MEDIUM))
                                        .color(key_ink),
                                ),
                        ),
                );
            bar = bar.child(btn);
        }

        popup_frame(el(), p)
            .key(self.key)
            .radius(radius::DIALOG)
            .role("toolbar")
            .label("Canvas tools")
            .child(bar)
    }
}
