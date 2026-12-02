//! Unified popup menu (`menu_list`), menu items (standard `menuitem` and checked
//! `menuitemradio`), picker headers, and inline confirmation popovers.
//!
//! Promoted from `ui/menu.rs` into `components/` so every context menu, quick-move picker, and
//! dropdown selector (including Command Palette's mode picker) shares one implementation with
//! `popup_frame`, `Highlight::menu`, `30 pt` `MENU_ROW` height, and `1..9` digit shortcuts.

use std::borrow::Cow;

use rune::{Color, Cursor, El, Icon, Key, KeyEvent, Mods, Tx, col, el, icon, row};

use super::{Button, Highlight, kbd, label, popup_frame};
use crate::app::App;
use crate::theme::Pal;
use crate::ui::V;
use crate::ui::icons::CHECK;
use crate::ui::panel;
use crate::ui::styles::{self, CAPTION, keys, nav};
use crate::ui::tokens::{Zone, radius, size, space, state};

/// Menu panel inner padding (`4 pt`).
pub const MENU_PAD: f32 = space::PX_4;
/// Menu leading icon box (`14 pt`).
pub const MENU_ICON: f32 = 14.0;
/// Menu horizontal divider height (`9 pt`: `4 pt` top + `1 pt` rule + `4 pt` bottom).
pub const MENU_SEP_H: f32 = space::PX_4 + space::PX_1 + space::PX_4;

/// Menu entry: either an action/radio row or a horizontal hairline separator.
pub enum MenuEntry {
    Row(MenuItem),
    Sep,
}

/// One row of a popup menu (`role="menuitem"` or `role="menuitemradio"` when `checked.is_some()`).
/// Callback invoked when a menu item is chosen.
pub type MenuAction = Box<dyn Fn(&mut App, &mut Tx)>;

pub struct MenuItem {
    pub key: Option<&'static str>,
    pub dyn_key: Option<String>,
    pub icon: &'static Icon,
    /// Optional 3 × 12 branch-colour bar rendered in place of `icon`.
    pub dot: Option<Color>,
    pub label: Cow<'static, str>,
    /// Optional compact `<kbd>` shortcut badge (single digits `1..9` also bind keyboard selection).
    pub keys: Option<String>,
    /// When `Some(on)`, renders as `role="menuitemradio"` with `checked(on)`, trailing `CHECK`,
    /// and accent icon tint when `on` is true.
    pub checked: Option<bool>,
    pub enabled: bool,
    pub destructive: bool,
    /// When true, clicking invokes `run` directly instead of wrapping in `App::pick` (for nested
    /// dropdowns inside a parent modal such as Palette mode picker).
    pub direct: bool,
    pub run: MenuAction,
}

pub fn menu_item(
    icon: &'static Icon,
    label: impl Into<Cow<'static, str>>,
    run: MenuAction,
) -> MenuItem {
    MenuItem {
        key: None,
        dyn_key: None,
        icon,
        dot: None,
        label: label.into(),
        keys: None,
        checked: None,
        enabled: true,
        destructive: false,
        direct: false,
        run,
    }
}

pub fn menu_row(it: MenuItem) -> MenuEntry {
    MenuEntry::Row(it)
}

/// Appends a separator only after a row, so hidden optional sections never leave double hairlines.
#[allow(dead_code)]
pub fn push_menu_sep(entries: &mut Vec<MenuEntry>) {
    if matches!(entries.last(), Some(MenuEntry::Row(_))) {
        entries.push(MenuEntry::Sep);
    }
}

/// Horizontal 1 pt hairline menu separator.
pub fn menu_sep(p: &Pal) -> El {
    el().w_full()
        .px(space::PX_6)
        .py(space::PX_4)
        .inert()
        .child(el().w_full().h(space::PX_1).fill(p.line))
}

/// Shared uppercase caption header + hairline divider for lightweight quick-picker popups.
pub fn picker_head(title: &str, p: &Pal) -> (Option<El>, f32) {
    let head_h = (14.0 + space::PX_6 + space::PX_4 + MENU_SEP_H).ceil();
    let head = Some(
        col()
            .w_full()
            .child(styles::caption(title, true, p).pt(space::PX_6).px(space::PX_8).pb(space::PX_4))
            .child(menu_sep(p)),
    );
    (head, head_h)
}

/// Clamps a menu's top-left corner inside the window with an 8 pt edge margin.
pub fn menu_pos(vw: f32, vh: f32, at: (f32, f32), w: f32, h: f32) -> (f32, f32) {
    let x = at.0.min(vw - w - space::PX_8).max(space::PX_8);
    let y = at.1.min(vh - h - space::PX_8).max(space::PX_8);
    (x, y)
}

fn trim_entries(mut entries: Vec<MenuEntry>) -> Vec<MenuEntry> {
    while matches!(entries.last(), Some(MenuEntry::Sep)) {
        entries.pop();
    }
    entries
}

/// Renders the unified popup menu surface (`popup_frame`, `role("menu").focus_group()`,
/// `Highlight::menu`, `MENU_ROW` rows, optional `menuitemradio` checkmarks, and `1..9` shortcuts).
/// When `at` is `Some((x, y))`, positions absolutely clamped inside `(v.vw, v.vh)`; when `None`,
/// returns an unpositioned popup for the caller to pin (such as Palette's mode picker).
#[allow(clippy::too_many_arguments)]
pub fn menu_list(
    v: V,
    key: &str,
    at: Option<(f32, f32)>,
    min_w: f32,
    head: Option<El>,
    head_h: f32,
    entries: Vec<MenuEntry>,
) -> El {
    let p = v.p;
    let entries = trim_entries(entries);
    let lbl_style = nav(styles::scale::CONTROL, false);
    let cap_style = keys(CAPTION).lh(14.0);
    let icon_rest = Zone::Chrome.icon_rest(p);
    let err_ink = styles::error_ink(p);

    let row_need = |it: &MenuItem| -> f32 {
        let lbl_w = rune::text::measure(it.label.as_ref(), &[], lbl_style, None).0;
        let kbd_w = it.keys.as_deref().map_or(0.0, |k| {
            space::GAP_SECTION + rune::text::measure(k, &[], cap_style, None).0 + 2.0 * space::PX_4 + 2.0
        });
        let check_w = if it.checked.is_some() { space::GAP_CONTROL + 13.0 } else { 0.0 };
        2.0 * MENU_PAD + 2.0 * space::PX_8 + MENU_ICON + space::GAP_CONTROL + lbl_w + kbd_w + check_w + 4.0
    };
    let w = entries
        .iter()
        .filter_map(|e| match e {
            MenuEntry::Row(it) => Some(row_need(it)),
            MenuEntry::Sep => None,
        })
        .fold(min_w, f32::max)
        .ceil();

    let n_rows = entries.iter().filter(|e| matches!(e, MenuEntry::Row(_))).count();
    let n_seps = entries.len() - n_rows;
    let gaps = entries.len().saturating_sub(1) as f32 * space::GAP_MICRO;
    let h = (2.0 * MENU_PAD + head_h + size::MENU_ROW * n_rows as f32 + MENU_SEP_H * n_seps as f32 + gaps).ceil();

    let mut panel_el = popup_frame(col(), p)
        .key(key)
        .w(w)
        .padding(MENU_PAD)
        .gap(space::GAP_MICRO)
        .radius(radius::FIELD)
        .role("menu")
        .focus_group()
        .children(head);

    if let Some(pos) = at {
        let (x, y) = menu_pos(v.vw, v.vh, pos, w, h);
        panel_el = panel_el.absolute(x, y);
    }

    type DigitRun = (char, bool, std::rc::Rc<dyn Fn(&mut App, &mut Tx)>);
    let mut item_idx = 0usize;
    let mut digit_runs: Vec<DigitRun> = Vec::new();
    for entry in entries {
        match entry {
            MenuEntry::Sep => {
                panel_el = panel_el.child(menu_sep(p));
            }
            MenuEntry::Row(it) => {
                let idx = item_idx;
                item_idx += 1;
                let is_checked = it.checked == Some(true);
                let text_ink = if it.destructive { err_ink } else { p.ink };
                let ic_ink = if it.destructive {
                    err_ink
                } else if is_checked {
                    p.acc
                } else {
                    icon_rest
                };
                let row_key = it.dyn_key.or_else(|| it.key.map(str::to_string)).unwrap_or_else(|| format!("tm-{idx}"));
                let lead = if let Some(col) = it.dot {
                    row()
                        .size(MENU_ICON, MENU_ICON)
                        .center()
                        .child(el().size(3.0, 12.0).radius(1.5).fill(col))
                } else {
                    icon(it.icon, MENU_ICON).color(ic_ink)
                };
                let mut r = row()
                    .key(row_key)
                    .w_full()
                    .h(size::MENU_ROW)
                    .px(space::PX_8)
                    .gap(space::GAP_CONTROL)
                    .center_y()
                    .radius(radius::CONTROL)
                    .label(it.label.as_ref())
                    .child(lead)
                    .child(label(it.label.as_ref(), lbl_style, text_ink).grow(1.0));
                if let Some(on) = it.checked {
                    r = r.role("menuitemradio").checked(on);
                    if on {
                        r = r.fill(p.act).child(icon(&CHECK, 13.0).color(p.acc));
                    }
                } else {
                    r = r.role("menuitem");
                }
                let digit_key = it
                    .keys
                    .as_deref()
                    .and_then(|k| (k.len() == 1).then(|| k.chars().next()).flatten())
                    .filter(|ch| ch.is_ascii_digit() && *ch != '0');
                if let Some(k) = it.keys {
                    r = r.child(el().ml(space::GAP_CONTROL).child(kbd(p, k, true)));
                }
                if it.enabled {
                    let direct = it.direct;
                    let run = std::rc::Rc::new(it.run);
                    if let Some(ch) = digit_key {
                        digit_runs.push((ch, direct, run.clone()));
                    }
                    let on_enter = run.clone();
                    r = Highlight::menu(p).apply(
                        r.cursor(Cursor::Pointer)
                            .focusable(true)
                            .on_press_tx(move |s: &mut App, tx| {
                                if direct {
                                    run(s, tx);
                                } else {
                                    s.pick(&*run, tx);
                                }
                            })
                            .on_key(move |s: &mut App, ev: &KeyEvent, tx| {
                                if ev.key == Key::Enter && ev.mods == Mods::default() && tx.focus_visible() {
                                    if direct {
                                        on_enter(s, tx);
                                    } else {
                                        s.pick(&*on_enter, tx);
                                    }
                                    return true;
                                }
                                false
                            }),
                    );
                } else {
                    r = r.opacity(state::DISABLED_CONTENT).disabled(true);
                }
                panel_el = panel_el.child(r);
            }
        }
    }
    if !digit_runs.is_empty() {
        panel_el = panel_el.on_key(move |s: &mut App, ev: &KeyEvent, tx| {
            if ev.mods == Mods::default()
                && let Key::Text(ch) = &ev.key
                && let Some(c) = ch.chars().next()
                && ch.len() == 1
                && let Some((_, direct, run)) = digit_runs.iter().find(|(d, _, _)| *d == c)
            {
                if *direct {
                    run(s, tx);
                } else {
                    s.pick(&**run, tx);
                }
                return true;
            }
            false
        });
    }
    panel_el
}

/// Inline confirmation alertdialog popover (`popup_frame`, `role("alertdialog")`) with Cancel and
/// Destructive actions.
#[allow(clippy::too_many_arguments)]
pub fn confirm_popover(
    v: V,
    key: &str,
    at: (f32, f32),
    msg: String,
    cancel_key: &'static str,
    confirm_key: &'static str,
    confirm_label: &'static str,
    on_confirm: impl Fn(&mut App, &mut Tx) + 'static,
) -> El {
    let p = v.p;
    let w = 260.0;
    let h = 104.0;
    let (x, y) = menu_pos(v.vw, v.vh, at, w, h);
    popup_frame(col(), p)
        .key(key)
        .absolute(x, y)
        .w(w)
        .padding(space::PX_12)
        .gap(space::PX_10)
        .radius(radius::FIELD)
        .role("alertdialog")
        .label(msg.clone())
        .child(label(msg, nav(panel::BODY, false).lh(18.0), p.ink).wrap())
        .child(
            row()
                .gap(space::GAP_CONTROL)
                .child(el().grow(1.0))
                .child(Button::outline(p, cancel_key, "Cancel").sm().on_press(|s: &mut App, tx| s.close_layer(tx)))
                .child(Button::destructive(p, confirm_key, confirm_label).sm().on_press(on_confirm)),
        )
}
