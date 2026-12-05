//! Unified desktop design tokens: spacing, corner radii, control heights, elevation shadows,
//! motion durations, interaction states, focus rings and surface roles.
//!
//! Every component under `ui/components/` reads its geometry and interaction style from here so
//! a change in one place updates every screen.

use rune::{Anim, Color, Curve, Edge, Effect, El, Shadow, Spring, SpringPair, Transition};

use crate::roles::Roles;
use crate::theme::{Pal, rgba};

/// Spacing and distancing scale: 4 pt grid with compact desktop half-steps (`6` and `10`) plus
/// `1` and `2` micro steps.
pub mod space {
    pub const PX_1: f32 = 1.0;
    pub const PX_2: f32 = 2.0;
    pub const PX_4: f32 = 4.0;
    pub const PX_6: f32 = 6.0;
    pub const PX_8: f32 = 8.0;
    pub const PX_10: f32 = 10.0;
    pub const PX_12: f32 = 12.0;
    pub const PX_16: f32 = 16.0;
    pub const PX_24: f32 = 24.0;
    pub const PX_32: f32 = 32.0;

    /// Between adjacent list rows or mini-bar icon buttons.
    pub const GAP_MICRO: f32 = PX_1;
    /// Between an icon and its count, or sibling controls in a tight bar.
    pub const GAP_TIGHT: f32 = PX_4;
    /// Between a field label and its input, or a dialog title and description.
    pub const GAP_FIELD: f32 = PX_6;
    /// Between adjacent buttons or inputs in a row.
    pub const GAP_CONTROL: f32 = PX_8;
    /// Between form groups or items in a header.
    pub const GAP_GROUP: f32 = PX_12;
    /// Between sections inside a dialog or settings page.
    pub const GAP_SECTION: f32 = PX_16;

    /// Track inset inside segmented controls, mini-bars and switches.
    pub const PAD_TRACK: f32 = PX_2;
    /// Horizontal padding inside single-line text inputs and menu rows.
    pub const PAD_INPUT_X: f32 = PX_10;
    /// Horizontal padding inside text buttons.
    pub const PAD_BUTTON_X: f32 = PX_12;
    /// Padding inside modal dialogs.
    pub const PAD_DIALOG: f32 = PX_24;
    /// Wide body padding in Settings.
    pub const PAD_DIALOG_WIDE: f32 = PX_32;

    /// Minimum clearance between a modal dialog and one window edge.
    pub const DIALOG_MARGIN: f32 = PX_24;
    /// Total horizontal or vertical window clearance (`2 * DIALOG_MARGIN`).
    pub const DIALOG_MARGIN_BOTH: f32 = DIALOG_MARGIN * 2.0;

    /// Edge fade height for scrolling side panels.
    pub const SCROLL_FADE_PANEL: f32 = 14.0;
    /// Edge fade height for scrolling modal sheets (Settings, Help).
    pub const SCROLL_FADE_DIALOG: f32 = 28.0;
}

/// Concentric corner radius scale: four steps plus pill (`outer = inner + container_pad`).
pub mod radius {
    /// Controls inside a `CONTROL`-radius bar, row or field, key caps, inline tags.
    pub const INNER: f32 = 4.0;
    /// Icon buttons, list rows, floating bars, segments, sidebar search.
    pub const CONTROL: f32 = 6.0;
    /// Text buttons (primary, outline, destructive), dialog inputs, segmented tracks, cards, menus.
    pub const FIELD: f32 = 8.0;
    /// Board columns (BRD-008).
    pub const COLUMN: f32 = 10.0;
    /// Modal dialogs (Settings, Lock, Trash, Palette, Help, Edit sheet).
    pub const DIALOG: f32 = 12.0;
    /// Fully rounded pills (toasts, notices, count pills).
    pub const PILL: f32 = 999.0;
}

/// Interactive control heights (4 pt steps, all `>= 24 pt` pointer targets) and shared layout
/// dimensions.
pub mod size {
    /// Compact buttons inside a bar (title bar, mini-bar, find bar, toast actions, mode pills).
    pub const CONTROL_BAR: f32 = 24.0;
    /// Standalone panel controls (panel icon buttons, row buttons, segments, switch, search box).
    pub const CONTROL_PANEL: f32 = 28.0;
    /// Dialog buttons and single-line dialog inputs.
    pub const CONTROL_DIALOG: f32 = 32.0;

    /// Menu and settings navigation row height.
    pub const MENU_ROW: f32 = 30.0;
    /// Command palette / quick switcher row height.
    /// Legacy command palette row height (palette now shares `MENU_ROW`).
    #[allow(dead_code)]
    pub const PALETTE_ROW: f32 = 36.0;
    /// Window title bar height.
    pub const TITLEBAR_H: f32 = 40.0;
    /// Top inset above the framed main surface when a docked sidebar is visible.
    pub const MAIN_TOP: f32 = super::space::PX_8;
    /// Shared left/right panel footer height (`CONTROL_PANEL` + 6 pt top/bottom pad + 1 pt border).
    pub const FOOTER_H: f32 = CONTROL_PANEL + 2.0 * super::space::PX_6 + 1.0;
    /// Docked outline panel width.
    pub const OUTLINE_W: f32 = crate::page::OUTLINE_W;

    /// Narrow modal dialog max width (Lock, Confirm).
    pub const DIALOG_W_SM: f32 = 400.0;
    /// Medium modal dialog max width (Trash).
    pub const DIALOG_W_MD: f32 = 460.0;
    /// Command palette / quick switcher max width.
    pub const DIALOG_W_PALETTE: f32 = 600.0;
    /// Settings dialog max width.
    pub const DIALOG_W_SETTINGS: f32 = 780.0;
    /// Note-area narrow breakpoint.
    pub const NARROW_NOTE_W: f32 = 720.0;

    /// Floating mini-bar geometry.
    pub const MINI_BTN: f32 = CONTROL_BAR;
    pub const MINI_ICON: f32 = 12.0;
    pub const MINI_BAR_PX: f32 = super::space::PAD_TRACK;
    pub const MINI_BAR_GAP: f32 = super::space::GAP_MICRO;
    pub const MINI_BAR_H: f32 = MINI_BTN + 2.0 * MINI_BAR_PX;

    /// Switch geometry.
    pub const SWITCH_W: f32 = 50.0;
    pub const SWITCH_H: f32 = CONTROL_PANEL;
    pub const KNOB_INSET: f32 = super::space::PAD_TRACK;
    pub const KNOB: f32 = SWITCH_H - 2.0 * KNOB_INSET;

    /// Zen-mode edge hover hot band width (`14 pt`, `P-ZEN-01`).
    pub const ZEN_EDGE_W: f32 = 14.0;
    /// Vertical clearance between the Zen title bar and the edge hot band (`8 pt`).
    pub const ZEN_EDGE_TOP_GAP: f32 = super::space::PX_8;
    /// Minimum vertical span of a Zen edge hot band (`140 pt`).
    pub const ZEN_EDGE_MIN_H: f32 = 140.0;
    /// Maximum vertical span of a Zen edge hot band (`360 pt`).
    pub const ZEN_EDGE_MAX_H: f32 = 360.0;
    /// Fraction of remaining viewport height covered by a Zen edge hot band (`45%`).
    pub const ZEN_EDGE_H_RATIO: f32 = 0.45;

    /// Vertical `(top, height)` span of Zen edge hot bands (`P-ZEN-01`), anchored at
    /// `TITLEBAR_H + 8` down to top `45%` of remaining window height (clamped `140..360 pt`)
    /// so hot bands never collide with the top-right `zen-actions` pill.
    pub fn zen_edge_band(vh: f32) -> (f32, f32) {
        let top = TITLEBAR_H + ZEN_EDGE_TOP_GAP;
        let h = ((vh - top) * ZEN_EDGE_H_RATIO).clamp(ZEN_EDGE_MIN_H, ZEN_EDGE_MAX_H);
        (top, h)
    }
}

/// Interaction state opacities: disabled is distinct from busy.
pub mod state {
    /// Disabled icons and plain text labels.
    pub const DISABLED_CONTENT: f32 = 0.38;
    /// Disabled bordered buttons.
    pub const DISABLED_BORDERED: f32 = 0.45;
    /// Active async busy buttons (`Unlocking…`, `Locking…`, `Working…`).
    pub const BUSY: f32 = 0.65;
}

/// Named motion durations and springs.
pub mod motion {
    use super::*;

    pub use crate::motion::InputSource;

    /// Hover colour fade duration in seconds (100 ms).
    pub const HOVER_FADE: f32 = 0.1;
    /// Hover-revealed block and map-card controls fade-in duration in seconds (120 ms).
    pub const HOVER_REVEAL: f32 = 0.12;
    /// Modal dialog and scrim fade spring.
    pub const MODAL_SPRING: f32 = 0.08;
    /// Held board card/column tilt spring (120 ms, BRD-015).
    pub const TILT_SPRING: f32 = 0.12;
    /// In-place swap transition spring (160 ms).
    pub const SWAP_SPRING: f32 = 0.16;
    /// Sidebar and outline drawer slide spring (160 ms).
    pub const DRAWER_SPRING: f32 = 0.16;
    /// Tab switch slide spring (180 ms).
    pub const TAB_SLIDE_SPRING: f32 = 0.18;
    /// Board card/column layout glide and settle duration (180 ms, BRD-016, BRD-019).
    pub const LAYOUT_GLIDE_SPRING: f32 = crate::motion::LAYOUT_GLIDE_SPRING_SECS;
    /// Zen bar and HUD reveal spring (250 ms).
    pub const ZEN_REVEAL_SPRING: f32 = 0.25;
    /// Zen edge hot-band hover dwell before opening a floating edge panel (120 ms, `P-ZEN-01`).
    pub const ZEN_EDGE_DWELL_SECS: f64 = 0.12;
    /// Zen edge leave grace before closing after leaving both hot band and panel (160 ms, `P-ZEN-01`).
    pub const ZEN_EDGE_LEAVE_GRACE_SECS: f64 = 0.16;
    /// Post-keystroke suppression window blocking Zen edge opens while typing (600 ms, `P-ZEN-01`).
    pub const ZEN_TYPING_LOCK_SECS: f64 = 0.60;
    /// Active typing duration before non-focused chrome fades to `0%` opacity (800 ms, `P-ZEN-04`).
    pub const QUIET_TYPING_DELAY_SECS: f64 = 0.80;
    /// Cumulative pointer travel in points required to wake receded chrome (`> 12 px`, `P-ZEN-04`).
    pub const QUIET_TYPING_WAKE_PX: f32 = 12.0;
    /// Hover dwell before a Preview footnote/wikilink bloom card opens (120 ms, `P-PRV-05`).
    #[allow(dead_code)]
    pub const BLOOM_DWELL_SECS: f64 = crate::reader::BLOOM_DWELL_SECS;
    /// Exit grace after leaving both marker and bloom card (160 ms, `P-PRV-05`).
    #[allow(dead_code)]
    pub const BLOOM_LEAVE_GRACE_SECS: f64 = crate::reader::BLOOM_LEAVE_GRACE_SECS;
    /// Draining hairline duration for inline no-hole `UndoRow` list deletions (4 s, `P-MOT-05`).
    pub const INLINE_UNDO_SECS: f64 = crate::motion::INLINE_UNDO_SECS;

    /// The hover colour fade, gated by [`hover`].
    pub fn hover_fade() -> Anim {
        hover(Curve::linear(HOVER_FADE))
    }

    /// The fade of controls a hover reveals (block actions, code and table bars, map cards),
    /// gated by [`hover`].
    pub fn hover_reveal() -> Anim {
        hover(Curve::linear(HOVER_REVEAL))
    }

    /// Curve for a hover group's `hover_motion` (`P-MOT-01`): `anim`, or `Anim::INSTANT` under
    /// reduced motion, so hover controls appear and leave at once. Rune shortens only long
    /// curves under reduced motion, so a short hover fade must be gated here.
    pub fn hover(anim: impl Into<Anim>) -> Anim {
        if crate::motion::reduced() { Anim::INSTANT } else { anim.into() }
    }

    pub fn modal_spring() -> Spring {
        Spring::new(MODAL_SPRING, 0.0)
    }

    pub fn tilt_spring() -> Spring {
        Spring::new(TILT_SPRING, 0.0)
    }

    pub fn swap_spring() -> Spring {
        Spring::new(SWAP_SPRING, 0.0)
    }

    pub fn drawer_spring() -> Spring {
        Spring::new(DRAWER_SPRING, 0.0)
    }

    pub fn tab_spring() -> Spring {
        Spring::new(TAB_SLIDE_SPRING, 0.0)
    }

    pub fn layout_glide_spring() -> Spring {
        Spring::new(LAYOUT_GLIDE_SPRING, 0.0)
    }

    pub fn zen_spring() -> Spring {
        Spring::new(ZEN_REVEAL_SPRING, 0.0)
    }

    /// Physical direction an element travels on screen during a sliding transition.
    ///
    /// Design-system rule (`design/system/DESIGN.md`, Motion -> Directional continuity):
    /// every sliding animation must move in the direction of the underlying state change.
    /// Naming the travel direction rather than a raw `Edge` prevents inverted slides (such as a
    /// card's subtask checklist entering from below instead of unfolding downward).
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Travel {
        Up,
        Down,
        Left,
        Right,
    }

    impl Travel {
        /// Edge the element starts outside when entering while moving in `self`.
        pub const fn enter_edge(self) -> Edge {
            match self {
                Travel::Up => Edge::Bottom,
                Travel::Down => Edge::Top,
                Travel::Left => Edge::Trailing,
                Travel::Right => Edge::Leading,
            }
        }

        /// Edge the element leaves through when exiting while moving in `self`.
        pub const fn exit_edge(self) -> Edge {
            match self {
                Travel::Up => Edge::Top,
                Travel::Down => Edge::Bottom,
                Travel::Left => Edge::Leading,
                Travel::Right => Edge::Trailing,
            }
        }
    }

    /// Reversible directional slide: enters moving in `enter_travel`, and exits moving back in
    /// `enter_travel.opposite()` (for drawers, disclosures, and items moving between two regions).
    pub fn slide_reversible(enter_travel: Travel, spring: Spring, fade: bool) -> Transition {
        if spring == Spring::NONE {
            return Transition::none();
        }
        let mut t = Transition::move_edge(enter_travel.enter_edge()).springs(SpringPair::new(spring, spring));
        if fade {
            t.insertion.opacity = 0.0;
            t.removal.opacity = 0.0;
        }
        t
    }

    /// Continuous directional swap pair: the incoming view enters moving in `travel` while the
    /// outgoing view exits in the same `travel` direction (for tabs, palette modes, and settings
    /// pages).
    pub fn slide_pair(travel: Travel, spring: Spring) -> (Transition, Transition) {
        if spring == Spring::NONE {
            return (Transition::none(), Transition::none());
        }
        let enter_edge = travel.enter_edge();
        let exit_edge = travel.exit_edge();
        let springs = SpringPair::new(spring, spring);
        let mut enter = Transition::move_edge(enter_edge).springs(springs);
        enter.removal = Effect { offset_fraction: exit_edge.direction(), ..Effect::IDENTITY };
        let exit = Transition::move_edge(exit_edge).springs(springs);
        (enter, exit)
    }

    /// Overlay opacity transition gated by input source and reduced motion (`P-MOT-01`).
    ///
    /// Keyboard-triggered opens and dismissals (`Ctrl+K`, quick-move pickers, `Shift+F10`, `Esc`)
    /// and reduced-motion frames resolve to `Transition::none()`. Pointer-triggered overlays fade
    /// with `spring` (for example `modal_spring()` or `drawer_spring()`).
    pub fn overlay_fade(spring: Spring, source: InputSource) -> Transition {
        if source.is_keyboard() || crate::motion::reduced() || spring == Spring::NONE {
            return Transition::none();
        }
        Transition::opacity().springs(SpringPair::new(spring, spring))
    }

    /// Modal dialog and popup fade gated by `source` (`modal_spring()` on pointer, instant on
    /// keyboard or reduced motion).
    pub fn modal_fade(source: InputSource) -> Transition {
        overlay_fade(modal_spring(), source)
    }

    /// Reversible directional overlay slide gated by `source` (`slide_reversible` on pointer,
    /// instant on keyboard or reduced motion), preserving directional continuity (`Travel`).
    pub fn overlay_slide(enter_travel: Travel, spring: Spring, fade: bool, source: InputSource) -> Transition {
        if source.is_keyboard() || crate::motion::reduced() {
            return Transition::none();
        }
        slide_reversible(enter_travel, spring, fade)
    }

    /// Continuous directional overlay swap pair gated by `source` (`slide_pair` on pointer,
    /// instant on keyboard or reduced motion), preserving directional continuity (`Travel`).
    pub fn overlay_slide_pair(travel: Travel, spring: Spring, source: InputSource) -> (Transition, Transition) {
        if source.is_keyboard() || crate::motion::reduced() {
            return (Transition::none(), Transition::none());
        }
        slide_pair(travel, spring)
    }

    /// Reversible slide transition for a Zen-mode floating edge panel (`P-ZEN-01`, `P-MOT-01`):
    /// `Travel::Right` on the left edge, `Travel::Left` on the right edge, using `drawer_spring()`.
    pub fn zen_edge_slide(edge: crate::app::ZenEdge, source: InputSource) -> Transition {
        let travel = match edge {
            crate::app::ZenEdge::Left => Travel::Right,
            crate::app::ZenEdge::Right => Travel::Left,
        };
        overlay_slide(travel, drawer_spring(), true, source)
    }

    /// Sliding indicator animation for segmented controls and mode switchers (`P-MOT-04`,
    /// `P-MOT-01`): pointer clicks glide on `tab_spring()` (`TAB_SLIDE_SPRING`), while keyboard
    /// switches and reduced motion snap immediately (`Anim::INSTANT`).
    pub fn segment_indicator_anim(source: InputSource) -> Anim {
        if source.is_keyboard() || crate::motion::reduced() {
            Anim::INSTANT
        } else {
            tab_spring().into()
        }
    }

    /// Opacity-only animation for chrome recession while typing (`P-ZEN-04`):
    /// smooth `zen_spring()` (250 ms) under normal motion, `Anim::INSTANT` under reduced motion
    /// or keyboard (`Esc`) wake (`P-MOT-01`).
    pub fn quiet_chrome_anim(instant: bool) -> Anim {
        if instant || crate::motion::reduced() {
            Anim::INSTANT
        } else {
            zen_spring().into()
        }
    }

    /// Anchored scale + fade transition for Preview footnote and wikilink bloom cards (`P-PRV-05`,
    /// `P-MOT-01`): keyboard (`Space`) opens and reduced-motion frames resolve to
    /// `Transition::none()`, while pointer hover blooms smoothly out of the anchored corner.
    pub fn bloom_transition(source: InputSource, flipped_left: bool, flipped_up: bool) -> Transition {
        if source.is_keyboard() || crate::motion::reduced() {
            return Transition::none();
        }
        let anchor = rune::Vec2::new(if flipped_left { 1.0 } else { 0.0 }, if flipped_up { 1.0 } else { 0.0 });
        Transition::scale_anchor(0.94, anchor).springs(SpringPair::new(tilt_spring(), modal_spring()))
    }
}

/// Theme-aware elevations. Light themes cast warm brown shadows; dark themes cast deep neutral
/// shadows so popups and dialogs separate cleanly on dark backgrounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Elevation {
    /// Floating mini-bars, formatting toolbar, toasts and canvas HUDs.
    Toolbar,
    /// Elevated inset panel cards (e.g. sidebar Open tabs card on flat sidebar bg).
    Card,
    /// Menus, find bar and lightweight popups.
    Popup,
    /// Modal dialogs: Settings, Lock, Trash, Palette, Help and Edit sheet.
    Dialog,
    /// Tactile triple-shadow bevel for outlined buttons, keycaps, and raised bar toggles.
    Control,
    /// Raised active segment inside a segmented track.
    Segment,
    /// Switch knob.
    Knob,
    /// Sliding selection glass lift shadow (`components::SelectionGlass`, `MAP-055`, `BRD-012`).
    SelectionGlass,
}

impl Elevation {
    pub fn shadows(self, p: &Pal, k: f32) -> Vec<Shadow> {
        let ring = if p.dark { Color::BLACK.alpha(0.32) } else { rgba("#1e1405", 0.10) };
        match self {
            Elevation::Toolbar => vec![Shadow {
                x: 0.0,
                y: 2.0 * k,
                blur: 10.0 * k,
                spread: -2.0 * k,
                color: Color::BLACK.alpha(if p.dark { 0.32 } else { 0.10 }),
                inset: false,
            }],
            Elevation::Card => vec![
                Shadow {
                    x: 0.0,
                    y: 3.0 * k,
                    blur: 10.0 * k,
                    spread: 0.0,
                    color: if p.dark { Color::BLACK.alpha(0.38) } else { rgba("#1e1405", 0.085) },
                    inset: false,
                },
                Shadow {
                    x: 0.0,
                    y: 1.0 * k,
                    blur: 2.0 * k,
                    spread: 0.0,
                    color: if p.dark { Color::BLACK.alpha(0.28) } else { rgba("#1e1405", 0.055) },
                    inset: false,
                },
            ],
            Elevation::Popup => vec![
                Shadow { x: 0.0, y: 0.0, blur: 0.0, spread: 1.0 * k, color: ring, inset: false },
                Shadow {
                    x: 0.0,
                    y: 14.0 * k,
                    blur: 34.0 * k,
                    spread: -10.0 * k,
                    color: if p.dark { Color::BLACK.alpha(0.55) } else { rgba("#281c0a", 0.30) },
                    inset: false,
                },
            ],
            Elevation::Dialog => vec![
                Shadow { x: 0.0, y: 0.0, blur: 0.0, spread: 1.0 * k, color: ring, inset: false },
                Shadow {
                    x: 0.0,
                    y: 24.0 * k,
                    blur: 60.0 * k,
                    spread: -16.0 * k,
                    color: if p.dark { Color::BLACK.alpha(0.65) } else { rgba("#281c0a", 0.38) },
                    inset: false,
                },
            ],
            Elevation::Control => {
                if p.dark {
                    vec![
                        // Soft grounding drop shadow painted first beneath the bevel lip.
                        Shadow {
                            x: 0.0,
                            y: 2.0 * k,
                            blur: 4.0 * k,
                            spread: -1.0 * k,
                            color: Color::BLACK.alpha(0.40),
                            inset: false,
                        },
                        // Crisp tactile bottom thickness lip peeking cleanly below the opaque face.
                        Shadow {
                            x: 0.0,
                            y: 1.5 * k,
                            blur: 0.0,
                            spread: 0.0,
                            color: Color::WHITE.alpha(0.14),
                            inset: false,
                        },
                        // Crisp top inner highlight along the top edge.
                        Shadow {
                            x: 0.0,
                            y: 1.0 * k,
                            blur: 0.0,
                            spread: 0.0,
                            color: Color::WHITE.alpha(0.08),
                            inset: true,
                        },
                    ]
                } else {
                    vec![
                        // Soft grounding drop shadow painted first beneath the bevel lip.
                        Shadow {
                            x: 0.0,
                            y: 2.5 * k,
                            blur: 4.0 * k,
                            spread: -1.0 * k,
                            color: rgba("#1e1405", 0.10),
                            inset: false,
                        },
                        // Crisp tactile bottom thickness lip peeking cleanly below the opaque face.
                        Shadow {
                            x: 0.0,
                            y: 1.5 * k,
                            blur: 0.0,
                            spread: 0.0,
                            color: rgba("#1e1405", 0.14),
                            inset: false,
                        },
                        // Crisp top inner highlight along the top edge.
                        Shadow {
                            x: 0.0,
                            y: 1.0 * k,
                            blur: 0.0,
                            spread: 0.0,
                            color: Color::WHITE.alpha(0.75),
                            inset: true,
                        },
                    ]
                }
            }
            Elevation::Segment => vec![
                Shadow {
                    x: 0.0,
                    y: 1.0 * k,
                    blur: 2.0 * k,
                    spread: 0.0,
                    color: if p.dark { Color::BLACK.alpha(0.35) } else { rgba("#281c0a", 0.14) },
                    inset: false,
                },
                Shadow {
                    x: 0.0,
                    y: 0.0,
                    blur: 0.0,
                    spread: 1.0 * k,
                    color: if p.dark { Color::BLACK.alpha(0.20) } else { rgba("#281c0a", 0.05) },
                    inset: false,
                },
            ],
            Elevation::Knob => vec![Shadow {
                x: 0.0,
                y: 1.0 * k,
                blur: 2.0 * k,
                spread: 0.0,
                color: Color::BLACK.alpha(0.25),
                inset: false,
            }],
            Elevation::SelectionGlass => vec![Shadow {
                x: 0.0,
                y: 2.0 * k,
                blur: 8.0 * k,
                spread: -k,
                color: Color::BLACK.alpha(if p.dark { 0.30 } else { 0.12 }),
                inset: false,
            }],
        }
    }

    pub fn apply(self, mut e: El, p: &Pal, k: f32) -> El {
        for sh in self.shadows(p, k) {
            e = e.box_shadow(sh);
        }
        e
    }
}

/// Side-drawer shadow matching `Elevation::Toolbar` along the horizontal axis.
pub fn drawer_shadow(p: &Pal, x: f32) -> Shadow {
    Shadow {
        x,
        y: 0.0,
        blur: 22.0,
        spread: -4.0,
        color: Color::BLACK.alpha(if p.dark { 0.5 } else { 0.12 }),
        inset: false,
    }
}

/// Subtle Fey-style diffused inner accent edge glow for unified selection frames.
pub fn selection_glow(stroke: Color, dark: bool, blur: f32, alpha_dark: f32, alpha_light: f32) -> Shadow {
    Shadow {
        x: 0.0,
        y: 0.0,
        blur,
        spread: 0.0,
        color: stroke.alpha(if dark { alpha_dark } else { alpha_light }),
        inset: true,
    }
}

/// Named keyboard focus rings (unified Fey/Linear crisp accent rings).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusRing {
    /// Standard crisp flush accent ring on controls Tab reaches (1.5 wide, flush inside, contrast-verified accent).
    Standard,
    /// Tight flush accent ring for closely spaced controls such as find-bar buttons and task boxes.
    Tight,
    /// Single-line text input focus-within accent ring (1.5 wide, flush inside, contrast-verified accent).
    Input,
    /// Control seated inside a bordered input box, such as search-clear (1.5 wide, flush inside, contrast-verified accent).
    Inset,
}

impl FocusRing {
    pub fn spec(self, p: &Pal) -> (f32, f32, Color) {
        let accent = Roles::readable_on(Roles::readable_on(p.acc, p.bg, 3.1), p.side, 3.1);
        let input_accent = Roles::readable_on(Roles::readable_on(p.acc, p.bg, 4.5), p.side, 4.5);
        match self {
            FocusRing::Standard => (1.5, -1.5, accent),
            FocusRing::Tight => (1.5, -1.5, accent),
            FocusRing::Input => (1.5, -1.5, input_accent),
            FocusRing::Inset => (1.5, -1.5, accent),
        }
    }

    pub fn apply(self, e: El, p: &Pal) -> El {
        let (w, gap, c) = self.spec(p);
        match self {
            FocusRing::Input => e.focus_within_ring(w, gap, c),
            _ => e.focus_ring(w, gap, c),
        }
    }

    pub fn apply_when(self, e: El, p: &Pal, active: bool) -> El {
        if active { self.apply(e, p) } else { e }
    }
}

/// Background zone that determines hover, selection and contrast-lifted icon inks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    /// Title bar, dialogs, floating bars and welcome screen (`p.bg`).
    Chrome,
    /// Sidebar and outline panels (`p.side`).
    Panel,
    /// Reader page and map canvas (`Roles::new(p).bg`).
    Page,
}

impl Zone {
    pub fn bg(self, p: &Pal) -> Color {
        match self {
            Zone::Chrome | Zone::Page => p.bg,
            Zone::Panel => p.side,
        }
    }

    pub fn hover(self, p: &Pal) -> Color {
        match self {
            Zone::Chrome => p.hover,
            Zone::Panel => Roles::panel(p).hover,
            Zone::Page => Roles::new(p).hover,
        }
    }

    pub fn selected(self, p: &Pal) -> Color {
        match self {
            Zone::Chrome => p.act,
            Zone::Panel => Roles::panel(p).selected,
            Zone::Page => Roles::new(p).selected,
        }
    }

    /// Rest ink for icon buttons on this zone, lifted to at least 3.2:1 graphic contrast on every
    /// theme.
    pub fn icon_rest(self, p: &Pal) -> Color {
        let base = match self {
            Zone::Chrome | Zone::Page => p.mute,
            Zone::Panel => Roles::panel(p).dim,
        };
        Roles::readable_on(base, self.bg(p), 3.2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{THEMES, contrast, omarchy_pal, theme_pal};

    fn all_palettes() -> Vec<(&'static str, Pal)> {
        let om = omarchy_pal("background = \"#282828\"\nforeground = \"#d4be98\"\naccent = \"#7daea3\"").unwrap();
        let mut out: Vec<(&'static str, Pal)> = THEMES.iter().map(|t| (t.id, *theme_pal(t.id, t.dark))).collect();
        out.push(("omarchy", om));
        out
    }

    #[test]
    fn icons_and_focus_rings_meet_contrast_on_every_theme() {
        for (id, p) in all_palettes() {
            for zone in [Zone::Chrome, Zone::Panel, Zone::Page] {
                let cr = contrast(zone.icon_rest(&p), zone.bg(&p));
                assert!(cr >= 3.2, "{id} {zone:?}: icon_rest {cr:.2}:1 (< 3.2)");
            }
            let (_, _, rc) = FocusRing::Standard.spec(&p);
            for fill in [p.bg, p.side] {
                assert!(contrast(rc, fill) >= 3.0, "{id}: focus ring contrast < 3.0");
            }
            let (_, _, ic) = FocusRing::Input.spec(&p);
            for fill in [p.bg, p.side] {
                assert!(contrast(ic, fill) >= 4.5, "{id}: input ring contrast < 4.5");
            }
            assert!(
                contrast(p.on_acc, p.button) >= 4.5,
                "{id}: primary button on_acc contrast {:.2}:1 (< 4.5)",
                contrast(p.on_acc, p.button)
            );
        }
    }

    #[test]
    fn dark_elevations_use_neutral_black_shadows() {
        let ink = theme_pal("ink", true);
        for elev in [
            Elevation::Toolbar,
            Elevation::Card,
            Elevation::Popup,
            Elevation::Dialog,
            Elevation::Segment,
            Elevation::Knob,
            Elevation::SelectionGlass,
        ] {
            for sh in elev.shadows(ink, 1.0) {
                assert_eq!((sh.color.r, sh.color.g, sh.color.b), (0.0, 0.0, 0.0), "{elev:?} dark shadow should be neutral black");
            }
        }
    }

    #[test]
    fn control_elevation_is_triple_bevel_and_achromatic_on_dark() {
        let ink = theme_pal("ink", true);
        let paper = theme_pal("paper", false);
        for (name, pal) in [("ink", ink), ("paper", paper)] {
            let sh1 = Elevation::Control.shadows(pal, 1.0);
            let sh2 = Elevation::Control.shadows(pal, 2.0);
            assert_eq!(sh1.len(), 3, "{name}: Elevation::Control must emit 3 bevel shadows");
            assert_eq!(sh1.iter().filter(|s| s.inset).count(), 1, "{name}: 1 inset top highlight");
            assert_eq!(sh1.iter().filter(|s| !s.inset).count(), 2, "{name}: 2 outset bottom bevel/grounding shadows");
            for (a, b) in sh1.iter().zip(sh2.iter()) {
                assert!((b.y - a.y * 2.0).abs() < 1e-4, "{name}: y scales linearly with k");
                assert!((b.blur - a.blur * 2.0).abs() < 1e-4, "{name}: blur scales linearly with k");
                assert!((b.spread - a.spread * 2.0).abs() < 1e-4, "{name}: spread scales linearly with k");
            }
        }
        for sh in Elevation::Control.shadows(ink, 1.0) {
            assert!(
                (sh.color.r - sh.color.g).abs() < 1e-6 && (sh.color.g - sh.color.b).abs() < 1e-6,
                "dark Elevation::Control shadows must be strictly achromatic, got {:?}",
                sh.color
            );
        }
    }

    #[test]
    fn control_heights_meet_minimum_pointer_target() {
        for h in [size::CONTROL_BAR, size::CONTROL_PANEL, size::CONTROL_DIALOG, size::MENU_ROW, size::MINI_BTN] {
            assert!(h >= 24.0, "control height {h} is below 24 pt pointer target");
        }
    }

    fn walk_rs(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let p = entry.unwrap().path();
            if p.is_dir() {
                walk_rs(&p, out);
            } else if p.extension().is_some_and(|e| e == "rs") {
                out.push(p);
            }
        }
    }

    /// Guardrail: every text field's placeholder goes through `components::Hint::hint`, which
    /// keeps its first letter clear of the caret.
    #[test]
    fn field_placeholders_clear_the_caret() {
        let ui_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui");
        let mut files = Vec::new();
        walk_rs(&ui_dir, &mut files);
        let mut hits = Vec::new();
        for path in files {
            let rel = path.strip_prefix(&ui_dir).unwrap().to_string_lossy().replace('\\', "/");
            if rel == "tokens.rs" {
                continue;
            }
            let src = std::fs::read_to_string(&path).unwrap();
            for (i, line) in src.lines().enumerate() {
                let code = line.split("//").next().unwrap_or("").trim();
                // `Hint` itself and the preview's and map's own `placeholder` builders call
                // through `self.` or `cx.`; a field's chain calls `.placeholder(` bare.
                let bare = code.replace("self.placeholder(", "").replace("cx.placeholder(", "");
                if bare.contains(".placeholder(") {
                    hits.push(format!("{rel}:{}: {code}", i + 1));
                }
            }
        }
        assert!(hits.is_empty(), "set a field's placeholder with components::Hint::hint:\n{}", hits.join("\n"));
    }

    /// Guardrail: no screen outside `tokens.rs` constructs raw outset drop shadows, calls
    /// `.shadow(`, or calls the retired `theme::*_shadows` helpers.
    #[test]
    fn no_raw_drop_shadows_outside_tokens() {
        let ui_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui");
        let mut files = Vec::new();
        walk_rs(&ui_dir, &mut files);
        let mut hits = Vec::new();
        for path in files {
            let rel = path.strip_prefix(&ui_dir).unwrap().to_string_lossy().replace('\\', "/");
            if rel == "tokens.rs" {
                continue;
            }
            let src = std::fs::read_to_string(&path).unwrap();
            for (i, line) in src.lines().enumerate() {
                let code = line.split("//").next().unwrap_or("").trim();
                if code.is_empty() {
                    continue;
                }
                if code.contains("_shadows(") {
                    hits.push(format!("{rel}:{}: retired shadow helper: {code}", i + 1));
                }
                if code.contains(".shadow(") {
                    hits.push(format!("{rel}:{}: raw .shadow() outside tokens.rs: {code}", i + 1));
                }
                if code.contains("Shadow {") && !code.contains("blur: 0.0") && !code.contains("inset: true") {
                    hits.push(format!("{rel}:{}: raw drop shadow outside tokens.rs: {code}", i + 1));
                }
            }
        }
        assert!(hits.is_empty(), "drop shadows must come from ui::tokens::Elevation:\n{}", hits.join("\n"));
    }

    /// Guardrail: `ui/widgets.rs` and `ui/chip.rs` stay deleted and no source file references them.
    #[test]
    fn no_legacy_widgets_or_chip_modules() {
        let src_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        assert!(!src_dir.join("ui/widgets.rs").exists(), "legacy ui/widgets.rs must stay deleted");
        assert!(!src_dir.join("ui/chip.rs").exists(), "legacy ui/chip.rs must stay deleted");
        let mut files = Vec::new();
        walk_rs(&src_dir, &mut files);
        let mut hits = Vec::new();
        for path in files {
            let rel = path.strip_prefix(&src_dir).unwrap().to_string_lossy().replace('\\', "/");
            if rel == "ui/tokens.rs" {
                continue;
            }
            let src = std::fs::read_to_string(&path).unwrap();
            for (i, line) in src.lines().enumerate() {
                if line.contains("ui::widgets")
                    || line.contains("super::widgets")
                    || line.contains("mod widgets;")
                    || line.contains("ui::chip::")
                    || line.contains("super::chip::")
                    || line.contains("mod chip;")
                {
                    hits.push(format!("{rel}:{}: {}", i + 1, line.trim()));
                }
            }
        }
        assert!(hits.is_empty(), "legacy widgets/chip references found:\n{}", hits.join("\n"));
    }

    /// Guardrail: every modal dialog builder uses the unified `dialog_frame`, `MiniCard`, or
    /// `PickerModal` (which both wrap `dialog_frame`).
    #[test]
    fn dialogs_use_shared_dialog_frame() {
        let ui_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui");
        for rel in ["lock.rs", "trash.rs", "settings.rs", "palette.rs", "tag_picker.rs", "reader.rs", "sheet.rs", "map/lightbox.rs"] {
            let src = std::fs::read_to_string(ui_dir.join(rel)).unwrap();
            assert!(
                src.contains("dialog_frame(") || src.contains("MiniCard::new(") || src.contains("PickerModal::new("),
                "{rel} must build its modal frame via components::dialog_frame, components::MiniCard, or components::PickerModal"
            );
        }
    }

    /// Guardrail: modal mini-cards (`sheet.rs`, `map/lightbox.rs`) use the shared `MiniCard`
    /// component with icon-only `mini_button`s (no text `Button::` or standalone `IconButton::close`).
    /// The one text `Button`s are the card window's header properties (BRD-027), not actions.
    #[test]
    fn mini_cards_use_shared_mini_card_component() {
        let ui_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui");
        let properties = ["\"card-sheet-column\"", "\"card-sheet-tags\""];
        for rel in ["sheet.rs", "map/lightbox.rs"] {
            let src = std::fs::read_to_string(ui_dir.join(rel)).unwrap();
            assert!(src.contains("MiniCard::new("), "{rel} must build mini-cards via components::MiniCard");
            for (n, line) in src.lines().enumerate().filter(|(_, l)| l.contains("Button::")) {
                assert!(
                    properties.iter().any(|k| line.contains(k)),
                    "{rel}:{}: must use icon-only mini_buttons, not text Button::",
                    n + 1
                );
            }
            assert!(!src.contains("IconButton::close("), "{rel} must put close × in MiniCard::close, not standalone IconButton::close");
        }
    }

    /// Guardrail: form dialogs (`lock.rs`, `welcome.rs`) use `components::input` rather than
    /// hand-rolling styled text input wrappers.
    #[test]
    fn form_dialogs_use_shared_input_component() {
        let ui_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui");
        let lock = std::fs::read_to_string(ui_dir.join("lock.rs")).unwrap();
        assert!(lock.contains("password_field("), "lock.rs must use components::password_field");
        assert!(!lock.contains("text_input("), "lock.rs must not hand-roll raw text_input");
        let welcome = std::fs::read_to_string(ui_dir.join("welcome.rs")).unwrap();
        assert!(welcome.contains("input_frame("), "welcome.rs must use components::input_frame");
    }

    /// Guardrail: menus, Settings, Command Palette, and Keyboard Help use flat unified
    /// `Highlight` (never `.glass(...)` or `SelectionGlass`).
    #[test]
    fn no_selection_glass_in_menus_settings_palette_or_help() {
        let ui_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui");
        for rel in ["settings.rs", "settings_sync.rs", "palette.rs", "reader.rs", "menu.rs"] {
            let src = std::fs::read_to_string(ui_dir.join(rel)).unwrap();
            assert!(!src.contains("SelectionGlass"), "{rel} must use unified Highlight, not retired SelectionGlass");
            assert!(!src.contains(".glass("), "{rel} must use flat Highlight, not glass");
        }
    }

    /// Guardrail: all UI chrome highlighting goes through `components::Highlight` (no raw
    /// `.focus_ring(` or `.focus_highlight(` calls outside `tokens.rs` and `components/highlight.rs`).
    #[test]
    fn chrome_highlights_use_unified_highlight_codepath() {
        let ui_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui");
        let mut files = Vec::new();
        walk_rs(&ui_dir, &mut files);
        let mut hits = Vec::new();
        for path in files {
            let rel = path.strip_prefix(&ui_dir).unwrap().to_string_lossy().replace('\\', "/");
            if matches!(rel.as_str(), "tokens.rs" | "components/highlight.rs" | "mod.rs") {
                continue;
            }
            let src = std::fs::read_to_string(&path).unwrap();
            for (i, line) in src.lines().enumerate() {
                let code = line.split("//").next().unwrap_or("").trim();
                for raw in [".focus_ring(", ".focus_highlight(", ".focus_fill(", ".focus_border("] {
                    if code.contains(raw) {
                        hits.push(format!("{rel}:{}: raw `{raw}` bypasses components::Highlight: {code}", i + 1));
                    }
                }
            }
        }
        assert!(
            hits.is_empty(),
            "all UI highlights must flow through components::Highlight:\n{}",
            hits.join("\n")
        );
    }

    /// Guardrail (`design/system/DESIGN.md`, Motion -> Directional continuity):
    /// every sliding animation outside `tokens.rs` must construct its transition through
    /// `tokens::motion::slide_reversible` or `tokens::motion::slide_pair` with an explicit
    /// `Travel` direction rather than raw `Transition::move_edge`/`push`/`roll`/`slide`.
    #[test]
    fn directional_transitions_use_motion_helpers() {
        let ui_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui");
        let mut files = Vec::new();
        walk_rs(&ui_dir, &mut files);
        let mut hits = Vec::new();
        for path in files {
            let rel = path.strip_prefix(&ui_dir).unwrap().to_string_lossy().replace('\\', "/");
            if rel == "tokens.rs" {
                continue;
            }
            let src = std::fs::read_to_string(&path).unwrap();
            for (i, line) in src.lines().enumerate() {
                let code = line.split("//").next().unwrap_or("").trim();
                for raw in ["Transition::move_edge(", "Transition::push(", "Transition::roll(", "Transition::slide("] {
                    if code.contains(raw) {
                        hits.push(format!("{rel}:{}: raw `{raw}` bypasses directional motion gate: {code}", i + 1));
                    }
                }
            }
        }
        assert!(
            hits.is_empty(),
            "directional transitions must use ui::tokens::motion::slide_reversible / slide_pair with motion::Travel:\n{}",
            hits.join("\n")
        );
    }

    /// P-MOT-01: Rune shortens only long curves under reduced motion, so a hover group's
    /// `hover_motion` must take its curves from `motion::hover` (or `hover_fade` / `hover_reveal`,
    /// or a local named `hover*`) for its controls to jump rather than fade.
    #[test]
    fn hover_motion_respects_reduced_motion() {
        let ui_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui");
        let mut files = Vec::new();
        walk_rs(&ui_dir, &mut files);
        let mut hits = Vec::new();
        for path in files {
            let rel = path.strip_prefix(&ui_dir).unwrap().to_string_lossy().replace('\\', "/");
            if rel == "tokens.rs" {
                continue;
            }
            let src = std::fs::read_to_string(&path).unwrap();
            for (i, line) in src.lines().enumerate() {
                let code = line.split("//").next().unwrap_or("");
                for (at, m) in code.match_indices(".hover_motion(") {
                    let args = &code[at + m.len()..];
                    if !args.contains("hover") && !args.contains("INSTANT") {
                        hits.push(format!("{rel}:{}: {}", i + 1, code.trim()));
                    }
                }
            }
        }
        assert!(hits.is_empty(), "hover_motion curves must go through ui::tokens::motion::hover:\n{}", hits.join("\n"));
    }

    /// Proves every `motion::Travel` direction produces the exact start/end offset vectors
    /// matching physical movement along that vector (e.g. `Travel::Down` enters from above `y < 0`
    /// and `Travel::Up` enters from below `y > 0`).
    #[test]
    fn directional_motion_vectors_match_travel_direction() {
        let s = motion::layout_glide_spring();
        let cases = [
            (motion::Travel::Down, (0.0, -1.0), (0.0, 1.0)),
            (motion::Travel::Up, (0.0, 1.0), (0.0, -1.0)),
            (motion::Travel::Right, (-1.0, 0.0), (1.0, 0.0)),
            (motion::Travel::Left, (1.0, 0.0), (-1.0, 0.0)),
        ];
        for (dir, want_enter, want_exit) in cases {
            let rev = motion::slide_reversible(dir, s, true);
            assert_eq!(
                (rev.insertion.offset_fraction.x, rev.insertion.offset_fraction.y),
                want_enter,
                "{dir:?} slide_reversible insertion should start opposite travel vector",
            );
            assert_eq!(
                (rev.removal.offset_fraction.x, rev.removal.offset_fraction.y),
                want_enter,
                "{dir:?} slide_reversible removal should return back to its origin edge",
            );
            let (enter, exit) = motion::slide_pair(dir, s);
            assert_eq!(
                (enter.insertion.offset_fraction.x, enter.insertion.offset_fraction.y),
                want_enter,
                "{dir:?} slide_pair incoming should enter from opposite travel vector",
            );
            assert_eq!(
                (exit.removal.offset_fraction.x, exit.removal.offset_fraction.y),
                want_exit,
                "{dir:?} slide_pair outgoing should exit along travel vector",
            );
        }
        assert_eq!(motion::slide_reversible(motion::Travel::Down, Spring::NONE, true), Transition::none());
        assert_eq!(motion::slide_pair(motion::Travel::Left, Spring::NONE), (Transition::none(), Transition::none()));
    }

    /// P-MOT-01: keyboard-triggered overlay helpers resolve to `Transition::none()`, while
    /// pointer-triggered helpers keep `modal_spring()` / `slide_reversible` / `slide_pair`
    /// directional transitions (unless reduced motion is active).
    #[test]
    fn keyboard_instant_overlay_motion_helpers() {
        let was_reduced = crate::motion::reduced();
        crate::motion::set(false);

        let modal_ptr = motion::modal_fade(motion::InputSource::Pointer);
        let s = motion::modal_spring();
        assert_eq!(modal_ptr, Transition::opacity().springs(SpringPair::new(s, s)));
        assert_eq!(motion::modal_fade(motion::InputSource::Keyboard), Transition::none());
        assert_eq!(motion::overlay_fade(motion::drawer_spring(), motion::InputSource::Keyboard), Transition::none());
        assert_eq!(motion::overlay_fade(Spring::NONE, motion::InputSource::Pointer), Transition::none());

        let ds = motion::drawer_spring();
        assert_eq!(
            motion::overlay_slide(motion::Travel::Right, ds, false, motion::InputSource::Pointer),
            motion::slide_reversible(motion::Travel::Right, ds, false),
        );
        assert_eq!(
            motion::overlay_slide(motion::Travel::Right, ds, false, motion::InputSource::Keyboard),
            Transition::none(),
        );

        let ts = motion::tab_spring();
        assert_eq!(
            motion::overlay_slide_pair(motion::Travel::Left, ts, motion::InputSource::Pointer),
            motion::slide_pair(motion::Travel::Left, ts),
        );
        assert_eq!(
            motion::overlay_slide_pair(motion::Travel::Left, ts, motion::InputSource::Keyboard),
            (Transition::none(), Transition::none()),
        );
        assert_eq!(motion::segment_indicator_anim(motion::InputSource::Pointer), Anim::from(ts));
        assert_eq!(motion::segment_indicator_anim(motion::InputSource::Keyboard), Anim::INSTANT);
        assert!((motion::QUIET_TYPING_DELAY_SECS - 0.80).abs() < 1e-6);
        assert!((motion::QUIET_TYPING_WAKE_PX - 12.0).abs() < 1e-6);
        assert_eq!(motion::quiet_chrome_anim(false), Anim::from(motion::zen_spring()));
        assert_eq!(motion::quiet_chrome_anim(true), Anim::INSTANT);
        assert_eq!(motion::bloom_transition(motion::InputSource::Keyboard, false, false), Transition::none());
        assert!((motion::BLOOM_DWELL_SECS - 0.12).abs() < 1e-6);
        assert!((motion::BLOOM_LEAVE_GRACE_SECS - 0.16).abs() < 1e-6);
        let bloom_ptr = motion::bloom_transition(motion::InputSource::Pointer, true, false);
        assert_eq!(bloom_ptr.insertion.anchor, rune::Vec2::new(1.0, 0.0));
        assert!((bloom_ptr.insertion.scale - 0.94).abs() < 1e-4);

        crate::motion::set(true);
        assert_eq!(motion::modal_fade(motion::InputSource::Pointer), Transition::none());
        assert_eq!(motion::overlay_slide(motion::Travel::Left, ds, false, motion::InputSource::Pointer), Transition::none());
        assert_eq!(motion::overlay_slide_pair(motion::Travel::Right, ts, motion::InputSource::Pointer), (Transition::none(), Transition::none()));
        assert_eq!(motion::segment_indicator_anim(motion::InputSource::Pointer), Anim::INSTANT);
        assert_eq!(motion::quiet_chrome_anim(false), Anim::INSTANT);
        assert_eq!(motion::bloom_transition(motion::InputSource::Pointer, false, false), Transition::none());
        assert_eq!(motion::hover_fade(), Anim::INSTANT);
        assert_eq!(motion::hover_reveal(), Anim::INSTANT);
        assert_eq!(motion::hover(motion::zen_spring()), Anim::INSTANT);
        crate::motion::set(false);
        assert_eq!(motion::hover_reveal(), Anim::from(Curve::linear(motion::HOVER_REVEAL)));
        assert_eq!(motion::hover(motion::zen_spring()), Anim::from(motion::zen_spring()));
        crate::motion::set(was_reduced);
    }

    /// P-ZEN-01: Zen edge hot bands anchor below `titlebar_h + 8`, clamp height to `140..360 pt`,
    /// and animate via `slide_reversible` (`Travel::Right` left, `Travel::Left` right, `drawer_spring()`).
    #[test]
    fn zen_edge_band_and_slide_tokens() {
        let (top_sm, h_sm) = size::zen_edge_band(300.0);
        assert_eq!(top_sm, size::TITLEBAR_H + 8.0);
        assert_eq!(h_sm, 140.0);

        let (top_md, h_md) = size::zen_edge_band(800.0);
        assert_eq!(top_md, 48.0);
        assert!((h_md - (800.0 - 48.0) * 0.45).abs() < 1e-4);
        assert!((140.0..=360.0).contains(&h_md));

        let (top_lg, h_lg) = size::zen_edge_band(1200.0);
        assert_eq!(top_lg, 48.0);
        assert_eq!(h_lg, 360.0);

        let was_reduced = crate::motion::reduced();
        crate::motion::set(false);
        let ds = motion::drawer_spring();
        assert_eq!(
            motion::zen_edge_slide(crate::app::ZenEdge::Left, motion::InputSource::Pointer),
            motion::slide_reversible(motion::Travel::Right, ds, true),
        );
        assert_eq!(
            motion::zen_edge_slide(crate::app::ZenEdge::Right, motion::InputSource::Pointer),
            motion::slide_reversible(motion::Travel::Left, ds, true),
        );
        assert_eq!(
            motion::zen_edge_slide(crate::app::ZenEdge::Left, motion::InputSource::Keyboard),
            Transition::none(),
        );
        crate::motion::set(true);
        assert_eq!(
            motion::zen_edge_slide(crate::app::ZenEdge::Right, motion::InputSource::Pointer),
            Transition::none(),
        );
        crate::motion::set(was_reduced);
    }

    /// Hard gate: every component size enum in `src/ui/components/` is locked to at most 2 sizes.
    #[test]
    fn components_lock_to_at_most_two_sizes() {
        let comp_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui/components");
        let mut files = Vec::new();
        walk_rs(&comp_dir, &mut files);
        let mut size_enums = Vec::new();
        let mut violations = Vec::new();
        for path in files {
            let rel = path.strip_prefix(&comp_dir).unwrap().to_string_lossy().replace('\\', "/");
            let src = std::fs::read_to_string(&path).unwrap();
            let lines: Vec<&str> = src.lines().collect();
            let mut idx = 0;
            while idx < lines.len() {
                let line = lines[idx].trim();
                if line == "#[cfg(test)]" {
                    break;
                }
                if let Some(rest) = line.strip_prefix("pub enum ") {
                    let name = rest.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').next().unwrap_or("");
                    if name.ends_with("Size") {
                        let mut variants = Vec::new();
                        let mut j = idx + 1;
                        while j < lines.len() {
                            let vline = lines[j].trim();
                            if vline.starts_with('}') {
                                break;
                            }
                            let code = vline.split("//").next().unwrap_or("").trim();
                            if !code.is_empty() && !code.starts_with('#') {
                                let vname = code.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').next().unwrap_or("");
                                if !vname.is_empty() {
                                    variants.push(vname.to_string());
                                }
                            }
                            j += 1;
                        }
                        size_enums.push(format!("{rel}:{name}({:?})", variants));
                        if variants.len() > 2 {
                            violations.push(format!("{rel}: `pub enum {name}` has {} sizes ({variants:?}); maximum is 2", variants.len()));
                        }
                        idx = j;
                    }
                }
                idx += 1;
            }
        }
        assert!(size_enums.len() >= 6, "expected at least 6 component *Size enums, found: {size_enums:?}");
        assert!(violations.is_empty(), "Every component is locked to at most 2 sizes:\n{}", violations.join("\n"));
    }

    /// Hard gate: screens outside `src/ui/components/` must never hand-roll canonical components
    /// (buttons, icon buttons, switches, menus, radio controls, keycaps, badges, checkboxes, or
    /// retired duplicate helpers). Always reuse an existing component from `ui/components/`.
    #[test]
    fn no_hand_rolled_components_outside_components_dir() {
        let ui_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui");
        let mut files = Vec::new();
        walk_rs(&ui_dir, &mut files);

        let retired = [
            "reader::cap",
            "reader::popup",
            "pill_group(",
            "PillItem",
            "ui_tag_chip(",
            "fn tag_chip(",
            "front::pill",
            "fn token_box(",
            "fn pill_button(",
            "IconButtonSize::Mini",
            "IconButtonSize::Bar",
            "IconButtonSize::Panel",
            "IconButtonSize::Toolbar",
            "styles::keys(",
            "KbdSize::",
        ];
        let forbidden_roles = [
            ".role(\"kbd\")",
            ".role(\"switch\")",
            ".role(\"menuitem\")",
            ".role(\"menuitemradio\")",
            ".role(\"radio\")",
        ];
        // Structural non-button interactive containers (rows, breadcrumbs, canvas figures, folded
        // columns, collapsible section headers, key-recorder boxes). Adding ANY new raw
        // `.role("button")` or `.role("checkbox")` outside `components/` fails this hard gate.
        let button_ceiling = |rel: &str| -> usize {
            match rel {
                "board/column.rs" => 2,
                "editor.rs" => 3,
                "map.rs" => 2,
                "outline.rs" => 2,
                "preview.rs" => 3,
                "settings.rs" => 2,
                "sidebar/results.rs" => 2,
                "sidebar/sections.rs" => 2,
                "welcome.rs" => 1,
                _ => 0,
            }
        };
        let checkbox_ceiling = |rel: &str| -> usize {
            match rel {
                "board/tags.rs" => 2,
                "map.rs" => 1,
                "preview/list.rs" => 1,
                "settings_mcp.rs" => 1,
                _ => 0,
            }
        };

        let mut hits = Vec::new();
        for path in files {
            let rel = path.strip_prefix(&ui_dir).unwrap().to_string_lossy().replace('\\', "/");
            if rel.starts_with("components/") || rel == "tokens.rs" {
                continue;
            }
            let src = std::fs::read_to_string(&path).unwrap();
            let mut btn_count = 0usize;
            let mut chk_count = 0usize;
            for (i, line) in src.lines().enumerate() {
                if line.trim() == "#[cfg(test)]" {
                    break;
                }
                let code = line.split("//").next().unwrap_or("").trim();
                if code.is_empty() {
                    continue;
                }
                for tok in retired {
                    if code.contains(tok) {
                        hits.push(format!("{rel}:{}: retired duplicate helper `{tok}`: {code}", i + 1));
                    }
                }
                for role in forbidden_roles {
                    if code.contains(role) {
                        hits.push(format!("{rel}:{}: hand-rolled widget `{role}` — reuse ui::components instead: {code}", i + 1));
                    }
                }
                if code.contains(".role(\"button\")") {
                    btn_count += 1;
                }
                if code.contains(".role(\"checkbox\")") {
                    chk_count += 1;
                }
            }
            let max_btn = button_ceiling(&rel);
            if btn_count > max_btn {
                hits.push(format!(
                    "{rel}: found {btn_count} raw `.role(\"button\")` calls (ceiling {max_btn}) — reuse components::Button / IconButton / ActionCard / TagBadge instead"
                ));
            }
            let max_chk = checkbox_ceiling(&rel);
            if chk_count > max_chk {
                hits.push(format!(
                    "{rel}: found {chk_count} raw `.role(\"checkbox\")` calls (ceiling {max_chk}) — reuse components::checkbox_box / checkbox_control / status_toggle instead"
                ));
            }
        }
        assert!(
            hits.is_empty(),
            "Hand-rolled components outside `src/ui/components/` are forbidden:\n{}",
            hits.join("\n")
        );
    }

    /// Hard gate: every component module under `src/ui/components/` must be declared in both
    /// `design/system/DESIGN.md` and `design/system/build.py` (and have a state-machine check in
    /// `desktop/tests/component_fsm.py`).
    #[test]
    fn every_component_registered_in_design_system_docs_and_fsm() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let comp_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui/components");
        let design_md = std::fs::read_to_string(root.join("design/system/DESIGN.md")).unwrap();
        let build_py = std::fs::read_to_string(root.join("design/system/build.py")).unwrap();
        let fsm_py = std::fs::read_to_string(root.join("desktop/tests/component_fsm.py")).unwrap_or_default();

        let mut missing = Vec::new();
        for entry in std::fs::read_dir(&comp_dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().and_then(|e| e.to_str()) != Some("rs") {
                continue;
            }
            let stem = path.file_stem().unwrap().to_string_lossy().to_string();
            if stem == "mod" {
                continue;
            }
            let module_ref = format!("components/{stem}.rs");
            if !design_md.contains(&module_ref) {
                missing.push(format!("design/system/DESIGN.md does not declare `{module_ref}`"));
            }
            if !build_py.contains(&module_ref) {
                missing.push(format!("design/system/build.py does not declare `{module_ref}`"));
            }
            if !fsm_py.contains(&module_ref) {
                missing.push(format!("desktop/tests/component_fsm.py does not verify `{module_ref}`"));
            }
        }
        assert!(
            missing.is_empty(),
            "Every component in src/ui/components/ must be declared in DESIGN.md, build.py, and verified in desktop/tests/component_fsm.py:\n{}",
            missing.join("\n")
        );
    }

    /// Hard gate (P-MOT-06): every `Elevation` variant in `src/ui/tokens.rs` must be documented
    /// in `design/system/DESIGN.md`'s `## Elevation` section and exported as a shadow token in
    /// `design/system/tokens.json` (regenerated from `scales.json` via `design/system/build.py`).
    #[test]
    fn every_elevation_documented_in_design_system() {
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let root = manifest.parent().unwrap();
        let tokens_rs = std::fs::read_to_string(manifest.join("src/ui/tokens.rs")).unwrap();
        let design_md = std::fs::read_to_string(root.join("design/system/DESIGN.md")).unwrap();
        let tokens_json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(root.join("design/system/tokens.json")).unwrap()).unwrap();

        let lines: Vec<&str> = tokens_rs.lines().collect();
        let mut variants = Vec::new();
        let mut idx = 0;
        while idx < lines.len() {
            let line = lines[idx].trim();
            if line == "#[cfg(test)]" {
                break;
            }
            if line.starts_with("pub enum Elevation ") || line == "pub enum Elevation {" {
                let mut j = idx + 1;
                while j < lines.len() {
                    let vline = lines[j].trim();
                    if vline.starts_with('}') {
                        break;
                    }
                    let code = vline.split("//").next().unwrap_or("").trim();
                    if !code.is_empty() && !code.starts_with('#') {
                        let vname = code.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').next().unwrap_or("");
                        if !vname.is_empty() {
                            variants.push(vname.to_string());
                        }
                    }
                    j += 1;
                }
                break;
            }
            idx += 1;
        }
        assert!(variants.len() >= 7, "expected at least 7 Elevation variants in tokens.rs, found: {variants:?}");

        let elev_section = design_md
            .split("## Elevation")
            .nth(1)
            .and_then(|s| s.split("\n## ").next())
            .expect("design/system/DESIGN.md must contain a `## Elevation` section");

        let shadows = tokens_json["shadow"].as_array().expect("design/system/tokens.json must contain a `shadow` array");
        let mut missing = Vec::new();
        for variant in &variants {
            let md_token = format!("`{variant}`");
            let md_qual = format!("Elevation::{variant}");
            if !elev_section.contains(&md_token) && !elev_section.contains(&md_qual) {
                missing.push(format!("design/system/DESIGN.md `## Elevation` does not document `Elevation::{variant}`"));
            }
            let in_json = shadows.iter().any(|entry| {
                entry["name"].as_str().is_some_and(|n| n.starts_with("--q-sh-"))
                    && entry["note"].as_str().is_some_and(|note| note.contains(&md_qual))
            });
            if !in_json {
                missing.push(format!(
                    "design/system/tokens.json `shadow` does not declare a `--q-sh-*` token referencing `{md_qual}`"
                ));
            }
        }
        assert!(
            missing.is_empty(),
            "Every Elevation variant in ui/tokens.rs must be synced across DESIGN.md and tokens.json (run `python3 design/system/build.py`):\n{}",
            missing.join("\n")
        );
    }
}
