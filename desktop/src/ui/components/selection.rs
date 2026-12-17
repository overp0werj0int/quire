//! Unified Board & Map selection chrome:
//! - [`selection_bar`]: bottom-center floating batch-selection pill (`board-multi-bar` & `map-multi-bar`).
//! - [`selection_overlay`]: accent multi-selection border/fill overlay (`board-multi-sel:*` & `map-multi-sel:*`).
//! - [`drop_zone`]: dashed accent drop-target ring/slot (Board cards, columns, tags, folded columns, swimlanes).
//! - [`fold_pill`]: clickable `+N` folded-branch/section count pill (Preview & Map).
//! - [`task_hover_bar`]: shared 2-button (`Toggle done` + `Edit`) task hover mini-bar (Board & Map).
//! - [`overflow_dots_row`] / [`overflow_dots_badge`]: crisp triple-dots overflow indicators for
//!   click-to-reveal Board cards and Map nodes/cards (replacing blur/alpha fades).

use rune::{Color, Cursor, El, Icon, Tx, el, icon, row, text};

use super::{Button, Control, Highlight, bar_sep, kbd, mini_bar_at, mini_button, mini_button_at, toolbar_surface};
use crate::app::App;
use crate::roles::Roles;
use crate::theme::Pal;
use crate::ui::focus;
use crate::ui::icons::{CHECK, CLOSE, DOTS_THREE, PENCIL, RESET};
use crate::ui::styles;
use crate::ui::tokens::{Zone, radius, size, space};

/// One action on a [`selection_bar`]: its element key, glyph, name and shortcut.
pub struct BarAction {
    key: String,
    glyph: &'static Icon,
    name: &'static str,
    /// The shortcut as `Keymap::label` gives it; empty when the action has none.
    keys: String,
    run: super::menu::MenuAction,
}

impl BarAction {
    pub fn new(
        key: impl Into<String>,
        glyph: &'static Icon,
        name: &'static str,
        keys: String,
        run: impl Fn(&mut App, &mut Tx) + 'static,
    ) -> Self {
        Self { key: key.into(), glyph, name, keys, run: Box::new(run) }
    }

    /// An action shown only as its glyph, after the bar's divider (Delete).
    pub fn quiet(key: impl Into<String>, glyph: &'static Icon, name: &'static str, run: impl Fn(&mut App, &mut Tx) + 'static) -> Self {
        Self::new(key, glyph, name, String::new(), run)
    }

    /// A ghost `Button`: glyph, name, then the shortcut's keycap.
    fn labelled(self, p: &Pal) -> El {
        let mut b = Button::ghost(p, self.key, self.name)
            .sm()
            .zone(Zone::Page)
            .leading(icon(self.glyph, size::MINI_ICON).color(Zone::Page.icon_rest(p)));
        if !self.keys.is_empty() {
            b = b.aria_label(format!("{} ({})", self.name, self.keys)).trailing(kbd(p, self.keys));
        }
        let run = self.run;
        b.on_press(move |s, tx| run(s, tx))
    }

    /// An icon-only `mini_button` with the name as its tooltip.
    fn icon_only(self, p: &Pal) -> El {
        let run = self.run;
        mini_button(p, &self.key, self.glyph, self.name, None).on_press(move |s: &mut App, tx: &mut Tx| run(s, tx))
    }
}

/// Bottom-center floating batch-selection pill (`toolbar_surface`, `h(CONTROL_DIALOG)`,
/// `radius::FIELD`): the tabular summary, then each of `labelled` as glyph, name and keycap,
/// then after a `bar_sep` each of `quiet` as an icon-only `mini_button` (Delete), and last the
/// `CLOSE` button that clears the selection.
pub fn selection_bar(
    p: &Pal,
    key: impl Into<String>,
    summary: String,
    labelled: Vec<BarAction>,
    quiet: Vec<BarAction>,
    clear_key: impl Into<String>,
    on_clear: impl Fn(&mut App, &mut Tx) + 'static,
) -> El {
    let key = key.into();
    let clear_k = clear_key.into();
    let has_labelled = !labelled.is_empty();
    let mut bar = row()
        .key(key)
        .h(size::CONTROL_DIALOG)
        .pl(space::PX_12)
        .pr(space::PX_4)
        .gap(space::PX_6)
        .center_y()
        .radius(radius::FIELD)
        .role("toolbar")
        .focus_group()
        .child(
            text(summary)
                .font(styles::sans(styles::scale::CONTROL, styles::weight::MEDIUM).features(styles::INTER_FEATURES_TNUM))
                .color(p.ink),
        )
        .child(bar_sep(p, "multi-bar-sep", 14.0));
    for act in labelled {
        bar = bar.child(act.labelled(p));
    }
    if has_labelled {
        bar = bar.child(bar_sep(p, "multi-bar-sep-2", 14.0));
    }
    for act in quiet {
        bar = bar.child(act.icon_only(p));
    }
    bar = bar.child(
        mini_button(p, &clear_k, &CLOSE, "Clear selection (Esc)", None).control(on_clear),
    );
    row()
        .pin(Some(0.0), None, Some(0.0), Some(space::PX_16))
        .justify_center()
        .paint_order(30)
        .child(toolbar_surface(bar, p, 1.0))
}

/// Accent multi-selection border pinned across a card, column, or map node. It has no fill, so
/// what it selects keeps its own colour.
pub fn selection_overlay(p: &Pal, key: impl Into<String>, rad: f32, border_w: f32, border_alpha: f32) -> El {
    let c = Roles::new(p);
    el().key(key.into())
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .radius(rad)
        .border(border_w, c.accent.alpha(border_alpha))
        .border_layout()
        .inert()
}

/// Dashed accent drop-target slot/ring overlay shared across Board card, column, tag, folded
/// column, and swimlane drops.
pub fn drop_zone(p: &Pal, key: impl Into<String>, rad: f32, fill_alpha: f32, border_alpha: f32) -> El {
    let c = Roles::new(p);
    el().key(key.into())
        .radius(rad)
        .fill(c.accent.alpha(fill_alpha))
        .border(1.5, c.accent.alpha(border_alpha))
        .border_dash(6.0, 4.0)
        .inert()
}

/// Clickable `+N` folded-branch / folded-section pill button (`Highlight::chrome` + `Control`),
/// shared by Preview (`page-fold:*`) and Map (`map-pill:*`).
#[allow(clippy::too_many_arguments)]
pub fn fold_pill(
    p: &Pal,
    key: impl Into<String>,
    count: usize,
    aria_label: String,
    h: f32,
    px: f32,
    border_w: f32,
    border_col: Color,
    fill: Color,
    ink: Color,
    font: rune::TextStyle,
    run: impl Fn(&mut App, &mut Tx) + 'static,
) -> El {
    let key = key.into();
    let pill = focus::stop(row())
        .key(key.clone())
        .h(h)
        .min_w(h)
        .px(px)
        .center()
        .radius(h / 2.0)
        .fill(fill)
        .border(border_w, border_col)
        .border_layout()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(aria_label)
        .child(text(format!("+{count}")).font(font).color(ink));
    Highlight::chrome(p, Zone::Page).key(key).apply(pill).control(run)
}

/// Shared 2-button hover quick-actions mini-bar (`Toggle done` + `Edit`) for task cards on Board
/// and task nodes on Map. With `surface`, the colour of the card under the bar, a `space::PX_24`
/// fade into that colour leads the bar, so text running under it dissolves instead of being cut.
#[allow(dead_code, clippy::too_many_arguments)]
pub fn task_hover_bar(
    p: &Pal,
    bar_key: &str,
    toggle_key: &str,
    edit_key: &str,
    done: bool,
    scale: f32,
    surface: Option<Color>,
    toggle_help: &str,
    edit_help: &str,
    on_toggle: impl Fn(&mut App, &mut Tx) + 'static,
    on_edit: impl Fn(&mut App, &mut Tx) + 'static,
) -> El {
    let toggle_icon = if done { &RESET } else { &CHECK };
    let bar = mini_bar_at(p, bar_key, scale)
        .child(mini_button_at(p, toggle_key, toggle_icon, toggle_help, None, scale).on_press(on_toggle))
        .child(mini_button_at(p, edit_key, &PENCIL, edit_help, None, scale).on_press(on_edit));
    let Some(bg) = surface else { return bar };
    let fade = el()
        .key(format!("{bar_key}-fade"))
        .w(space::PX_24 * scale)
        .h(size::MINI_BAR_H * scale)
        .linear_gradient(std::f32::consts::FRAC_PI_2, [(0.0, bg.alpha(0.0)), (1.0, bg)])
        .inert();
    row().child(fade).child(bar)
}

/// Height reserved for an inline triple-dots overflow row beneath clipped card/node text.
pub const OVERFLOW_DOTS_H: f32 = 14.0;

/// Inline triple-dots overflow indicator placed cleanly beneath clipped click-to-reveal text
/// (Board card titles/bodies and Mindmap text nodes) so no line is blurred or occluded.
pub fn overflow_dots_row(key: impl Into<String>, ink: Color) -> El {
    row()
        .key(key.into())
        .h(OVERFLOW_DOTS_H)
        .center_y()
        .inert()
        .child(icon(&DOTS_THREE, 16.0).color(ink))
}

/// Compact bottom-right triple-dots overflow badge for fixed-size click-to-reveal cards
/// (Mindmap Quote, Alert, Code, Diff, Table, and Gallery cards) replacing soft edge fades.
pub fn overflow_dots_badge(key: impl Into<String>, fill: Color, border: Color, ink: Color) -> El {
    row()
        .key(key.into())
        .size(24.0, 16.0)
        .center()
        .radius(radius::INNER)
        .fill(fill)
        .border(1.0, border)
        .border_layout()
        .inert()
        .child(icon(&DOTS_THREE, 15.0).color(ink))
}
