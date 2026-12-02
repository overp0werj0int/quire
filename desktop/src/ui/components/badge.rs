//! Unified badges, tags, count pills, status/progress dots, and error lines (`SZ-09`, `LK-09`).
//!
//! `TagBadge` is the single canonical tag/chip component across the entire application (Board
//! cards, swimlanes, Board Tags dropdown, Tag Picker removable chips, Palette mode chip, Preview
//! tag lines and YAML frontmatter, and Settings capability/custom badges).

use rune::{Color, Cursor, El, Icon, Tx, el, icon, row, text};

use super::{Control, Highlight, label, padded};
use crate::app::App;
use crate::roles::Roles;
use crate::theme::Pal;
use crate::ui::icons::{CHEVRON_DOWN, CLOSE, LOCK, WARNING};
use crate::ui::styles::{self, error_ink, nav};
use crate::ui::tokens::{Zone, motion, radius, space};

/// Unified numeric count pill (11 pt panel font, `SZ-09`).
pub fn count_pill(p: &Pal, key: impl Into<String>, count: usize) -> El {
    count_pill_on(p, key, count, false)
}

/// Numeric count pill aware of whether it sits on a selected row (`selected = true`), lifting its
/// ink to maintain `>= 4.8:1` WCAG AA contrast on dark and light selected rows alike.
pub fn count_pill_on(p: &Pal, key: impl Into<String>, count: usize, selected: bool) -> El {
    let c = Roles::panel(p);
    let over = |under: Color, fg: Color| crate::roles::mix(under, Color { a: 1.0, ..fg }, fg.a);
    let base = if selected { over(p.side, c.selected) } else { p.side };
    let fill = if selected { p.ink.alpha(if p.dark { 0.14 } else { 0.10 }) } else { c.hover };
    let pill_bg = over(base, fill);
    let ink = if selected { Roles::readable_on(c.dim, pill_bg, 5.0) } else { Roles::readable_on(c.faint, pill_bg, 4.8) };
    row()
        .key(key.into())
        .h(16.0)
        .px(space::PX_6)
        .center()
        .radius(radius::PILL)
        .fill(fill)
        .child(text(count.to_string()).font(nav(styles::scale::SMALL, false).features(styles::INTER_FEATURES_TNUM)).color(ink))
}

/// High-contrast accent count badge pinned to dragged multi-selection stacks (Board & Map).
pub fn drag_stack_badge(p: &Pal, key: impl Into<String>, count: usize) -> El {
    row()
        .key(key.into())
        .pin(None, Some(-8.0), Some(-8.0), None)
        .h(20.0)
        .min_w(20.0)
        .px(space::PX_6)
        .center()
        .radius(radius::PILL)
        .fill(p.acc)
        .child(text(count.to_string()).font(styles::small().features(styles::INTER_FEATURES_TNUM)).color(p.bg))
}

/// Semantic tone of a canonical [`TagBadge`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TagTone {
    /// Accent soft wash (`p.soft`) with `p.acc` ink (default tags, mode badges, capability chips).
    Accent,
    /// Neutral subtle wash (`c.hover`) with readable panel ink (e.g. "Untagged", neutral metadata).
    Neutral,
    /// Custom semantic tint (e.g. frontmatter status `active` / `done` / `blocked`).
    Tinted(Color),
}

/// Builder for Quire's single canonical tag/chip badge (`radius::INNER`, soft borderless fill,
/// 11 pt medium Inter Variable). Supports tones, optional `#` prefix, leading icon, clickable
/// link/button actions, dropdown chevron, and inline `×` remove action.
pub struct TagBadge<'a> {
    p: &'a Pal,
    label: String,
    key: Option<String>,
    tone: TagTone,
    hash_prefix: bool,
    leading: Option<&'static Icon>,
    dropdown_open: Option<bool>,
    scale: f32,
    aria_label: Option<String>,
    help: Option<String>,
}

impl<'a> TagBadge<'a> {
    pub fn new(p: &'a Pal, label: impl Into<String>) -> Self {
        Self {
            p,
            label: label.into(),
            key: None,
            tone: TagTone::Accent,
            hash_prefix: false,
            leading: None,
            dropdown_open: None,
            scale: 1.0,
            aria_label: None,
            help: None,
        }
    }

    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    pub fn tone(mut self, tone: TagTone) -> Self {
        self.tone = tone;
        self
    }

    /// Prepends `#` to the displayed tag name when not already present.
    pub fn hash(mut self) -> Self {
        self.hash_prefix = true;
        self
    }

    pub fn leading_icon(mut self, ic: &'static Icon) -> Self {
        self.leading = Some(ic);
        self
    }

    /// Renders a rotating disclosure chevron for dropdown trigger chips.
    #[allow(dead_code)]
    pub fn dropdown(mut self, open: bool) -> Self {
        self.dropdown_open = Some(open);
        self
    }

    /// Zoom scale multiplier for canvas-embedded tags (defaults to `1.0`).
    #[allow(dead_code)]
    pub fn scale(mut self, k: f32) -> Self {
        self.scale = k;
        self
    }

    pub fn aria_label(mut self, lbl: impl Into<String>) -> Self {
        self.aria_label = Some(lbl.into());
        self
    }

    pub fn help(mut self, tip: impl Into<String>) -> Self {
        self.help = Some(tip.into());
        self
    }

    fn colors(&self) -> (Color, Color) {
        let p = self.p;
        match self.tone {
            TagTone::Accent => (p.soft, p.acc),
            TagTone::Neutral => {
                let c = Roles::panel(p);
                (c.hover, c.dim)
            }
            TagTone::Tinted(col) => {
                let fill = crate::roles::mix(p.bg, col, if p.dark { 0.20 } else { 0.12 });
                let ink = Roles::readable_on(col, fill, 4.5);
                (fill, ink)
            }
        }
    }

    fn display_text(&self) -> String {
        if self.hash_prefix && !self.label.starts_with('#') {
            format!("#{}", self.label)
        } else {
            self.label.clone()
        }
    }

    /// Builds a static (non-interactive) tag badge.
    pub fn el(self) -> El {
        let (fill, ink) = self.colors();
        let k = self.scale;
        let text_str = self.display_text();
        let style = styles::sans(styles::scale::SMALL * k, styles::weight::MEDIUM);
        let mut chip = if self.leading.is_none() && self.dropdown_open.is_none() {
            padded(text_str, style, ink, space::PX_6 * k, space::PX_2 * k, 0.0)
                .radius(radius::INNER * k)
                .fill(fill)
        } else {
            let mut r = row()
                .px(space::PX_6 * k)
                .py(space::PX_2 * k)
                .gap(space::PX_4 * k)
                .center_y()
                .radius(radius::INNER * k)
                .fill(fill);
            if let Some(ic) = self.leading {
                r = r.child(icon(ic, 10.0 * k).color(ink));
            }
            r = r.child(label(text_str, style, ink));
            r
        };
        if let Some(k_id) = self.key {
            chip = chip.key(k_id);
        }
        if let Some(lbl) = self.aria_label {
            chip = chip.label(lbl);
        }
        if let Some(tip) = self.help {
            chip = chip.help(tip);
        }
        chip
    }

    /// Builds a clickable tag chip (for example `#tag` links in Board/Preview/Frontmatter, or
    /// the Palette mode dropdown chip).
    pub fn on_press(self, role: &'static str, run: impl Fn(&mut App, &mut Tx) + 'static) -> El {
        let p = self.p;
        let (fill, ink) = self.colors();
        let k = self.scale;
        let text_str = self.display_text();
        let a11y = self.aria_label.unwrap_or_else(|| text_str.clone());
        let style = styles::sans(styles::scale::SMALL * k, styles::weight::MEDIUM);
        let key = self.key.clone().unwrap_or_else(|| format!("tag-badge:{text_str}"));
        let mut r = row()
            .key(key.clone())
            .px(space::PX_6 * k)
            .py(space::PX_2 * k)
            .gap(space::PX_4 * k)
            .center_y()
            .radius(radius::INNER * k)
            .fill(fill)
            .cursor(Cursor::Pointer)
            .role(role)
            .label(a11y);
        if let Some(open) = self.dropdown_open {
            r = r.expanded(open);
        }
        if let Some(tip) = self.help {
            r = r.help(tip);
        }
        if let Some(ic) = self.leading {
            r = r.child(icon(ic, 10.0 * k).color(ink));
        }
        r = r.child(label(text_str, style, ink));
        if let Some(open) = self.dropdown_open {
            let angle = if open { std::f32::consts::PI } else { 0.0 };
            let chev = if crate::motion::reduced() {
                icon(&CHEVRON_DOWN, 10.0 * k).color(ink).rotate(angle)
            } else {
                icon(&CHEVRON_DOWN, 10.0 * k).color(ink).rotate(angle).rotate_motion(motion::drawer_spring())
            };
            r = r.child(chev);
        }
        let hl = Highlight::chrome(p, Zone::Chrome).key(key).apply(r);
        hl.control(run)
    }

    /// Builds a removable tag chip with an inline `×` dismiss control (Tag Picker header).
    pub fn removable(
        self,
        rm_key: impl Into<String>,
        rm_aria: impl Into<String>,
        on_remove: impl Fn(&mut App, &mut Tx) + 'static,
    ) -> El {
        let p = self.p;
        let (fill, ink) = self.colors();
        let k = self.scale;
        let text_str = self.display_text();
        let style = styles::sans(styles::scale::SMALL * k, styles::weight::MEDIUM);
        let rm_k = rm_key.into();
        let rm_btn = Highlight::chrome(p, Zone::Chrome)
            .key(rm_k.clone())
            .apply(
                row()
                    .key(rm_k)
                    .size(16.0 * k, 16.0 * k)
                    .center()
                    .radius(radius::INNER * k)
                    .cursor(Cursor::Pointer)
                    .role("button")
                    .label(rm_aria.into())
                    .child(icon(&CLOSE, 10.0 * k).color(ink)),
            )
            .on_press_tx(on_remove);
        let mut r = row()
            .pl(space::PX_6 * k)
            .pr(space::PX_2 * k)
            .py(space::PX_2 * k)
            .gap(space::PX_2 * k)
            .center_y()
            .radius(radius::INNER * k)
            .fill(fill)
            .child(label(text_str, style, ink))
            .child(rm_btn);
        if let Some(k_id) = self.key {
            r = r.key(k_id);
        }
        r
    }
}

/// Measures the rendered width of a plain [`TagBadge`] (`11 pt` medium Inter Variable + `6 pt`
/// horizontal padding on each side) for single-line overflow fitting (for example Kanban card tag
/// rows collapsing overflow into a `+N` badge).
pub fn tag_badge_measure_w(label_text: &str) -> f32 {
    let style = styles::sans(styles::scale::SMALL, styles::weight::MEDIUM);
    rune::text::measure(label_text, &[], style, None).0.ceil() + 2.0 * space::PX_6
}

/// Canonical accent-tinted tag badge (`radius::INNER`, `p.soft` fill, `p.acc` 11 pt medium ink).
pub fn tag_badge(p: &Pal, label_: impl Into<String>) -> El {
    TagBadge::new(p, label_).el()
}

/// Small 6 pt circular status indicator dot.
pub fn status_dot(color: Color) -> El {
    el().size(space::PX_6, space::PX_6).radius(radius::PILL).fill(color)
}

/// Maximum individual subtask dots before collapsing to a single status dot + `done/total`.
pub const MAX_SUBTASK_DOTS: usize = 5;

/// Subtask progress indicator dot (6 pt circle): solid fill when `done`, 1.5 pt outlined circle
/// when incomplete.
pub fn progress_dot(color: Color, done: bool) -> El {
    let dot = el().size(space::PX_6, space::PX_6).radius(radius::PILL);
    if done {
        dot.fill(color)
    } else {
        dot.border(1.5, color).border_layout()
    }
}

/// Shared subtask progress summary (Board cards and Card Mini Window header): renders individual
/// [`progress_dot`] circles up to [`MAX_SUBTASK_DOTS`] (5), then collapses to one dot plus a
/// compact `done/total` readout in `styles::small()`.
pub fn subtask_progress(dots: &[bool], color: Color, faint: Color, key: impl Into<String>) -> El {
    let done_n = dots.iter().filter(|&&d| d).count();
    let total_n = dots.len();
    let mut wrap = row()
        .key(key.into())
        .flex_wrap()
        .gap(space::GAP_TIGHT)
        .center_y()
        .label(format!("{done_n} of {total_n} subtasks done"));
    if total_n <= MAX_SUBTASK_DOTS {
        for &done in dots {
            wrap = wrap.child(progress_dot(color, done));
        }
    } else {
        wrap = wrap
            .child(progress_dot(color, done_n == total_n))
            .child(text(format!("{done_n}/{total_n}")).font(styles::small().features(styles::INTER_FEATURES_TNUM)).color(faint));
    }
    wrap
}

/// Shared sync-conflict and lock status icons appended to sidebar tab and tree rows.
///
/// `lock_state`: `None` = unlocked/normal note, `Some(false)` = locked, `Some(true)` = unlocked in
/// this session.
pub fn note_status_icons(p: &Pal, kind: &str, path: &str, conflict: bool, lock_state: Option<bool>) -> Vec<El> {
    let c = Roles::panel(p);
    let mut out = Vec::new();
    if conflict {
        out.push(
            icon(&WARNING, 12.0)
                .key(format!("conflict-{kind}:{path}"))
                .color(p.err)
                .label("Sync conflict copy")
                .help("Sync conflict copy"),
        );
    }
    if let Some(unlocked) = lock_state {
        let tip = if unlocked { "Unlocked in this session" } else { "Locked note" };
        out.push(
            icon(&LOCK, 12.0)
                .key(format!("lock-{kind}:{path}"))
                .color(if unlocked { p.acc } else { c.faint })
                .label(tip)
                .help(tip),
        );
    }
    out
}

/// Unified readable error line (`LK-09`): `styles::control()` (12 pt) in `error_ink(p)`
/// (`>= 5.0:1` across all 15 themes), wrapped.
pub fn error_line(p: &Pal, msg: impl Into<String>) -> El {
    text(msg.into())
        .font(styles::control())
        .color(error_ink(p))
        .wrap()
        .shrink()
        .min_w(0.0)
}
