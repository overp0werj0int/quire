//! Unified raised segmented control (`SZ-06`, `LK-01`, `LK-14`).
//!
//! Locked to 2 sizes maximum (`SegmentedSize::Sm` 24 pt for compact headers/toolbars such as
//! Help mode tabs, `SegmentedSize::Md` 28 pt for Settings). All callers share the raised active
//! pill (`p.bg` + `Elevation::Segment`) on a tinted track (`p.side`).

use rune::{Color, El, Key, KeyEvent, Mods, TextStyle, Tx, row};

use super::{Control, Highlight, label};
use crate::app::App;
use crate::theme::Pal;
use crate::ui::V;
use crate::ui::styles::{self, literal};
use crate::ui::tokens::{Elevation, Zone, radius, size, space};

/// Callback invoked when a segmented control item is activated.
pub type SegAction = Box<dyn Fn(&mut App, &mut Tx)>;

/// Height preset of a segmented control — locked to 2 sizes maximum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SegmentedSize {
    /// Compact header/bar segmented control (24 pt pill inside 28 pt track).
    Sm,
    /// Settings segmented control (28 pt pill inside 32 pt track).
    Md,
}

impl SegmentedSize {
    pub const fn height(self) -> f32 {
        match self {
            SegmentedSize::Sm => size::CONTROL_BAR,
            SegmentedSize::Md => size::CONTROL_PANEL,
        }
    }

    pub const fn default_pad_x(self) -> f32 {
        match self {
            SegmentedSize::Sm => space::PX_8,
            SegmentedSize::Md => space::PX_12,
        }
    }
}

/// One button of a segmented control.
pub struct Seg {
    pub key: Option<&'static str>,
    pub label: String,
    pub aria_label: Option<String>,
    pub on: bool,
    pub run: SegAction,
    /// Optional follow-up action run after `run` when the user presses Enter on the segment
    /// (for example, dropping focus from the Help mode selector into the search field).
    pub on_enter: Option<SegAction>,
}

impl Seg {
    pub fn key(mut self, key: &'static str) -> Self {
        self.key = Some(key);
        self
    }

    pub fn aria_label(mut self, aria: impl Into<String>) -> Self {
        self.aria_label = Some(aria.into());
        self
    }

    pub fn on_enter(mut self, f: impl Fn(&mut App, &mut Tx) + 'static) -> Self {
        self.on_enter = Some(Box::new(f));
        self
    }
}

pub fn seg(label: impl Into<String>, on: bool, run: impl Fn(&mut App, &mut Tx) + 'static) -> Seg {
    Seg {
        key: None,
        label: label.into(),
        aria_label: None,
        on,
        run: Box::new(run),
        on_enter: None,
    }
}

/// Raised segmented control on a tinted track (`role="radiogroup"`), locked to [`SegmentedSize`].
#[allow(clippy::too_many_arguments)]
pub fn segmented(
    p: &Pal,
    key: &str,
    aria_label: Option<&str>,
    segs: Vec<Seg>,
    sz: SegmentedSize,
    pad_x: f32,
    style: TextStyle,
    track: Color,
) -> El {
    let h = sz.height();
    let mut r = row()
        .key(key)
        .gap(space::PAD_TRACK)
        .padding(space::PAD_TRACK)
        .radius(radius::FIELD)
        .fill(track)
        .role("radiogroup")
        .focus_group();
    if let Some(lbl) = aria_label {
        r = r.label(lbl);
    }
    for (i, sg) in segs.into_iter().enumerate() {
        let on = sg.on;
        let seg_key = sg.key.map(String::from).unwrap_or_else(|| format!("{key}-{i}"));
        let a11y = sg.aria_label.unwrap_or_else(|| sg.label.clone());
        let mut b = row()
            .key(seg_key.clone())
            .h(h)
            .px(pad_x)
            .center()
            .shrink()
            .radius(radius::CONTROL)
            .fill(if on { p.bg } else { Color::TRANSPARENT })
            .label(a11y)
            .child(label(sg.label, style, if on { p.ink } else { p.mute }).truncate());
        if on {
            b = Elevation::Segment.apply(b, p, 1.0);
        }
        let hl = Highlight::chrome(p, Zone::Chrome)
            .key(seg_key)
            .fill(if on { p.bg } else { p.hover });
        b = hl.apply(b);
        let item = if let Some(on_enter) = sg.on_enter {
            let run = std::rc::Rc::new(sg.run);
            let run_enter = run.clone();
            b.role("radio")
                .checked(on)
                .focusable(true)
                .focus_selected(on)
                .on_press_tx(move |s: &mut App, tx| {
                    s.touch_activity();
                    run(s, tx);
                })
                .on_key(move |s: &mut App, ev: &KeyEvent, tx| {
                    let enter = ev.key == Key::Enter && ev.mods == Mods::default();
                    if enter {
                        s.touch_activity();
                        run_enter(s, tx);
                        on_enter(s, tx);
                    }
                    enter
                })
        } else {
            let run = sg.run;
            b.choice(on, move |s, tx| run(s, tx))
        };
        r = r.child(item);
    }
    r
}

/// Compact raised segmented control (24 pt, `SegmentedSize::Sm`) for headers and bars (Help modes).
pub fn segmented_sm(p: &Pal, key: &str, aria_label: &str, segs: Vec<Seg>) -> El {
    segmented(
        p,
        key,
        Some(aria_label),
        segs,
        SegmentedSize::Sm,
        SegmentedSize::Sm.default_pad_x(),
        styles::small(),
        p.side,
    )
}

/// Settings segmented control (28 pt tall, `SegmentedSize::Md`, 12 pt Inter Variable).
pub fn settings_seg(v: V, key: &str, segs: Vec<Seg>) -> El {
    segmented(v.p, key, None, segs, SegmentedSize::Md, settings_seg_pad(v), styles::control(), v.p.side)
}

/// Settings segmented control for literal names (such as MCP transport).
pub fn settings_seg_literal(v: V, key: &str, segs: Vec<Seg>) -> El {
    segmented(
        v.p,
        key,
        None,
        segs,
        SegmentedSize::Md,
        settings_seg_pad(v),
        literal(styles::scale::MONO_SM),
        v.p.side,
    )
}

fn settings_seg_pad(v: V) -> f32 {
    if crate::ui::settings::stacked(v) { space::PX_8 } else { SegmentedSize::Md.default_pad_x() }
}
