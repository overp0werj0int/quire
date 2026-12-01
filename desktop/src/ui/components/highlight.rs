//! Unified highlighting for the entire app (`design/system/DESIGN.md`, `MAP-055`, `BRD-012`).
//!
//! One configurable codepath covers every interactive and selectable surface in Quire:
//! - **UI chrome** (`Highlight::chrome`, `Highlight::menu`, `Highlight::controlled`,
//!   `Highlight::input`): a single flat highlight that moves seamlessly with keyboard focus and
//!   pointer hover across menus, command palette, settings, buttons, icon buttons, sidebar lists,
//!   outline rows, tabs, segmented controls, choice cards/pills, switches, crumb, and toolbars.
//! - **Spatial views** (`Highlight::spatial`): optional colored outline (configurable color,
//!   stroke width, distance in px, line type solid/dashed/dotted, transparency) and optional
//!   top-lit sliding glass rim + backdrop (Map, Kanban Board, Map Layout Picker) through the
//!   exact same configuration type.

use rune::{Color, El, Shadow, Tx, el};

use crate::app::App;
use crate::roles::Roles;
use crate::theme::Pal;
use crate::ui::tokens::{Elevation, Zone};

/// Default corner radius of a spatial selection overlay (`MAP-055`).
pub const GLASS_R: f32 = 10.0;
/// Default stroke width for spatial accent outlines at `1×` zoom (multiplied by `rim_scale`).
#[allow(dead_code)]
pub const OUTLINE_W: f32 = 2.0;
/// Minimum graphic contrast of a spatial accent outline against `c.bg` (matching `ui::map::GRAPHIC`).
#[allow(dead_code)]
pub const OUTLINE_MIN_CONTRAST: f32 = 3.1;
/// Maximum scale factor of selected spatial content when glass zoom is enabled.
pub const GLASS_K: f32 = 1.035;
/// Maximum pixel expansion per side when scaling large items under glass.
pub const GLASS_GROW: f32 = 4.0;
/// Minimum `[x, y]` margin around a boxed spatial card/tile when glass is enabled.
pub const SPATIAL_MIN_PAD: [f32; 2] = [3.0, 2.0];
/// Mix weight of `c.text` over `c.bg` for `GlassBackdrop::OpaqueBase`.
pub const BASE_MIX: f32 = 0.035;
/// Top-edge glass highlight gradient opacity at full lighting (`lit = 1.0`).
pub const SHEEN_TOP_ALPHA: f32 = 0.07;
/// Top-edge glass rim border gradient opacity at full lighting (`lit = 1.0`).
pub const RIM_TOP_ALPHA: f32 = 0.55;
/// Bottom-edge glass rim border gradient opacity at full lighting (`lit = 1.0`).
pub const RIM_BOT_ALPHA: f32 = 0.12;
/// Inset glow blur radius on the top-lit rim.
pub const INNER_GLOW_BLUR: f32 = 10.0;
/// Inset glow opacity at full lighting (`lit = 1.0`).
pub const INNER_GLOW_ALPHA: f32 = 0.08;

/// Stroke pattern for a highlight outline.
#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(dead_code)]
pub enum LineType {
    /// Continuous solid stroke.
    Solid,
    /// Dashed stroke with explicit `(dash_px, gap_px)`.
    Dashed { dash: f32, gap: f32 },
    /// Fine dotted stroke (`2 pt` dash, `3 pt` gap).
    Dotted,
}

impl LineType {
    fn dash_pair(self, scale: f32) -> Option<(f32, f32)> {
        match self {
            LineType::Solid => None,
            LineType::Dashed { dash, gap } => Some((dash * scale, gap * scale)),
            LineType::Dotted => Some((2.0 * scale, 3.0 * scale)),
        }
    }
}

/// Optional outline configuration shared by UI chrome and spatial overlays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OutlineConfig {
    /// Stroke colour.
    pub color: Color,
    /// Stroke thickness in points at `1×` scale.
    pub width: f32,
    /// Outward offset from the item's edge in points (`0.0` = flush, positive = outward,
    /// negative = inset).
    pub distance: f32,
    /// Stroke line pattern (solid, dashed, or dotted).
    pub line: LineType,
    /// Alpha multiplier (`0.0..=1.0`).
    pub alpha: f32,
}

impl OutlineConfig {
    /// Flush `0 pt` distance solid outline in `color` at `width` pt.
    pub const fn flush(color: Color, width: f32) -> Self {
        Self { color, width, distance: 0.0, line: LineType::Solid, alpha: 1.0 }
    }

    /// Outset solid outline `distance` pt past the item's edge.
    pub const fn outset(color: Color, width: f32, distance: f32) -> Self {
        Self { color, width, distance, line: LineType::Solid, alpha: 1.0 }
    }

    /// Resolved stroke color with `alpha` applied.
    pub fn resolved_color(self) -> Color {
        if self.alpha >= 0.999 {
            self.color
        } else {
            self.color.alpha(self.color.a * self.alpha.clamp(0.0, 1.0))
        }
    }
}

/// Backdrop layer painted alongside an optional glass highlight rim.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlassBackdrop {
    /// Translucent-tinted opaque base fill + `Elevation::SelectionGlass` shadow, mounted *behind*
    /// unboxed canvas items painted directly over `c.bg` (Map nodes).
    OpaqueBase,
    /// Top-lit glass rim, sheen, and inset glow with no outset drop shadow above the content
    /// (Board cards/headers, Layout picker tiles).
    RimOnly,
}

/// Optional top-lit glass highlight configuration (disabled by default; opt-in per view).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassConfig {
    /// Lighting intensity (`1.0` active, `0.6` dimmed behind a layer).
    pub lit: f32,
    /// Backdrop treatment (`OpaqueBase` behind unboxed items, `RimOnly` over boxed cards).
    pub backdrop: GlassBackdrop,
    /// Rim stroke width multiplier (e.g. zoom-compensated on Map).
    pub rim_scale: f32,
    /// Subtle content zoom (`GLASS_K`) under the glass rim.
    pub zoom: bool,
}

impl Default for GlassConfig {
    fn default() -> Self {
        Self { lit: 1.0, backdrop: GlassBackdrop::RimOnly, rim_scale: 1.0, zoom: true }
    }
}

/// Interaction mode for in-place UI chrome highlights.
#[derive(Clone, Debug, PartialEq, Eq)]
enum PointerMode {
    /// Unified chrome fill/outline that responds to both keyboard focus and pointer hover,
    /// suppresses Rune's default focus ring, prevents double-alpha stacking via
    /// `focus_within_flat()`, and hands off keyboard focus on pointer hover whenever keyboard
    /// focus is active on another non-input control or inside a modal layer.
    Chrome { key: Option<String> },
    /// Native menu item highlight (`El::focus_highlight`): pointer hover unconditionally moves
    /// focus so keyboard and mouse share a single moving highlight.
    Menu,
    /// Externally-indexed highlight (Command Palette `Ctrl+K`, editor autocomplete) where
    /// `active` drives the fill while both arrow keys and `on_hover` move the active index.
    Controlled { active: bool },
    /// Text-input focus-within outline (`focus_within_ring`) with no glass or hover fill.
    Input { active: Option<bool> },
}

/// Unified configurable highlight builder for both in-place UI chrome controls and spatial
/// selection overlays (Map, Kanban Board, Map Layout Picker).
pub struct Highlight<'a> {
    p: &'a Pal,
    c: Option<&'a Roles>,
    mode: PointerMode,
    fill: Option<Color>,
    hover_fill: Option<Color>,
    transparency: f32,
    outline: Option<OutlineConfig>,
    glass: Option<GlassConfig>,
    radius: Option<f32>,
    // Spatial overlay fields (used by `Highlight::spatial`).
    rect: [f32; 4],
    base_key: String,
    rim_key: String,
    rim_scale: f32,
    lit: f32,
    base_order: Option<i16>,
    rim_order: Option<i16>,
}

impl<'a> Highlight<'a> {
    /// Standard UI chrome highlight for `zone`: one flat highlight fill shared by keyboard focus
    /// and mouse hover, with no floating glass focus ring.
    pub fn chrome(p: &'a Pal, zone: Zone) -> Self {
        let fill = zone.hover(p);
        Self {
            p,
            c: None,
            mode: PointerMode::Chrome { key: None },
            fill: Some(fill),
            hover_fill: Some(fill),
            transparency: 1.0,
            outline: None,
            glass: None,
            radius: None,
            rect: [0.0; 4],
            base_key: String::new(),
            rim_key: String::new(),
            rim_scale: 1.0,
            lit: 1.0,
            base_order: None,
            rim_order: None,
        }
    }

    /// Native menu item highlight (`menu.rs`): one unified highlight driven by Rune's
    /// `focus_highlight` so keyboard arrows and pointer hover move the exact same mark.
    pub fn menu(p: &'a Pal) -> Self {
        Self {
            p,
            c: None,
            mode: PointerMode::Menu,
            fill: Some(p.hover),
            hover_fill: None,
            transparency: 1.0,
            outline: None,
            glass: None,
            radius: None,
            rect: [0.0; 4],
            base_key: String::new(),
            rim_key: String::new(),
            rim_scale: 1.0,
            lit: 1.0,
            base_order: None,
            rim_order: None,
        }
    }

    /// Externally-indexed list row highlight (`Ctrl+K` palette, editor autocomplete): paints
    /// `p.act` when `active` is true and transparent otherwise.
    pub fn controlled(p: &'a Pal, active: bool) -> Self {
        Self {
            p,
            c: None,
            mode: PointerMode::Controlled { active },
            fill: Some(p.act),
            hover_fill: None,
            transparency: 1.0,
            outline: None,
            glass: None,
            radius: None,
            rect: [0.0; 4],
            base_key: String::new(),
            rim_key: String::new(),
            rim_scale: 1.0,
            lit: 1.0,
            base_order: None,
            rim_order: None,
        }
    }

    /// Single-line / compound text-input focus-within outline (`SB-95`, `KBDA11Y`).
    pub fn input(p: &'a Pal) -> Self {
        Self {
            p,
            c: None,
            mode: PointerMode::Input { active: None },
            fill: None,
            hover_fill: None,
            transparency: 1.0,
            outline: Some(OutlineConfig::outset(Roles::panel(p).faint, 1.5, -1.0)),
            glass: None,
            radius: None,
            rect: [0.0; 4],
            base_key: String::new(),
            rim_key: String::new(),
            rim_scale: 1.0,
            lit: 1.0,
            base_order: None,
            rim_order: None,
        }
    }

    /// Spatial sliding selection overlay for Map, Kanban Board, and Map Layout Picker.
    ///
    /// Defaults to top-lit sliding glass (`GlassConfig::default()`, `RimOnly`, subtle zoom) so
    /// spatial canvases keep their glass lift through the exact same `Highlight` codepath as UI
    /// chrome; callers can disable glass (`.no_glass()`) and/or configure a colored outline
    /// (`.outline(...)`, `.outline_color`, `.outline_width`, `.outline_distance`, `.line_type`,
    /// `.transparency`) through the same builder.
    pub fn spatial(prefix: &str, p: &'a Pal, c: &'a Roles, rect: [f32; 4]) -> Self {
        Self {
            p,
            c: Some(c),
            mode: PointerMode::Chrome { key: None },
            fill: None,
            hover_fill: None,
            transparency: 1.0,
            outline: None,
            glass: Some(GlassConfig::default()),
            radius: Some(GLASS_R.min(rect[3] * 0.5)),
            rect,
            base_key: format!("{prefix}-glass"),
            rim_key: format!("{prefix}-selection"),
            rim_scale: 1.0,
            lit: 1.0,
            base_order: None,
            rim_order: Some(25),
        }
    }

    /// Attaches the element's key in `Chrome` mode so pointer hover moves the active keyboard
    /// highlight onto this control when keyboard focus is active elsewhere or inside a modal.
    pub fn key(mut self, key: impl Into<String>) -> Self {
        if let PointerMode::Chrome { key: ref mut k } = self.mode {
            *k = Some(key.into());
        }
        self
    }

    /// Gates `Highlight::input` on an explicit boolean (`input_focus_ring_when`).
    pub fn when(mut self, active: bool) -> Self {
        if let PointerMode::Input { active: ref mut a } = self.mode {
            *a = Some(active);
        }
        self
    }

    /// Sets the unified highlight fill colour (both keyboard focus and pointer hover).
    pub fn fill(mut self, color: Color) -> Self {
        self.fill = Some(color);
        self.hover_fill = Some(color);
        self
    }

    /// Sets only the pointer hover fill when it differs from the keyboard focus fill.
    #[allow(dead_code)]
    pub fn hover_fill(mut self, color: Color) -> Self {
        self.hover_fill = Some(color);
        self
    }

    /// Disables the background fill (outline-only or glass-only highlight).
    pub fn no_fill(mut self) -> Self {
        self.fill = None;
        self.hover_fill = None;
        self
    }

    /// Multiplies the alpha of fill and outline highlights (`0.0..=1.0`).
    #[allow(dead_code)]
    pub fn transparency(mut self, alpha: f32) -> Self {
        self.transparency = alpha.clamp(0.0, 1.0);
        self
    }

    /// Configures an optional colored outline (color, stroke width, distance in px, line type, alpha).
    pub fn outline(mut self, outline: OutlineConfig) -> Self {
        self.outline = Some(outline);
        self
    }

    /// Sets or updates the outline color (enables a `1.5 pt` flush outline if none was set).
    #[allow(dead_code)]
    pub fn outline_color(mut self, color: Color) -> Self {
        match &mut self.outline {
            Some(o) => o.color = color,
            None => self.outline = Some(OutlineConfig::flush(color, 1.5)),
        }
        self
    }

    /// Sets the outline stroke thickness in points.
    #[allow(dead_code)]
    pub fn outline_width(mut self, width: f32) -> Self {
        if let Some(o) = &mut self.outline {
            o.width = width;
        }
        self
    }

    /// Sets the outline distance in pixels from the item's edge (`0.0` = flush, positive = outward,
    /// negative = inset).
    #[allow(dead_code)]
    pub fn outline_distance(mut self, px: f32) -> Self {
        if let Some(o) = &mut self.outline {
            o.distance = px;
        }
        self
    }

    /// Sets the outline line style (`Solid`, `Dashed`, or `Dotted`).
    #[allow(dead_code)]
    pub fn line_type(mut self, line: LineType) -> Self {
        if let Some(o) = &mut self.outline {
            o.line = line;
        }
        self
    }

    /// Enables optional top-lit glass highlight treatment through this same codepath.
    #[allow(dead_code)]
    pub fn glass(mut self, glass: GlassConfig) -> Self {
        self.glass = Some(glass);
        self
    }

    /// Disables glass treatment (default).
    #[allow(dead_code)]
    pub fn no_glass(mut self) -> Self {
        self.glass = None;
        self
    }

    /// Sets the glass backdrop layer (`OpaqueBase` or `RimOnly`; only painted when glass is active).
    pub fn backdrop(mut self, backdrop: GlassBackdrop) -> Self {
        if let Some(g) = &mut self.glass {
            g.backdrop = backdrop;
        }
        self
    }

    /// Overrides spatial element keys (e.g. `"map-glass"` / `"map-selection"`).
    pub fn keys(mut self, base: impl Into<String>, rim: impl Into<String>) -> Self {
        self.base_key = base.into();
        self.rim_key = rim.into();
        self
    }

    /// Overrides corner radius (clamped to half the spatial rect's height when spatial).
    pub fn radius(mut self, rad: f32) -> Self {
        let clamped = if self.rect[3] > 0.0 { rad.min(self.rect[3] * 0.5) } else { rad };
        self.radius = Some(clamped);
        self
    }

    /// Overrides the stroke/rim scale multiplier (e.g. zoom-compensated on Map).
    pub fn rim(mut self, rim: f32) -> Self {
        self.rim_scale = rim;
        if let Some(g) = &mut self.glass {
            g.rim_scale = rim;
        }
        self
    }

    /// Sets lighting / active alpha intensity (`1.0` focused/active, `0.6` dimmed behind a layer).
    pub fn lit(mut self, lit: f32) -> Self {
        self.lit = lit.clamp(0.0, 1.0);
        if let Some(g) = &mut self.glass {
            g.lit = self.lit;
        }
        self
    }

    /// Overrides spatial paint orders (`None` lets the caller place elements in tree order).
    pub fn orders(mut self, base: Option<i16>, rim: Option<i16>) -> Self {
        self.base_order = base;
        self.rim_order = rim;
        self
    }

    /// Moves focus on pointer hover when keyboard focus is active elsewhere or inside a modal
    /// layer, keeping a single unified highlight across mouse and keyboard without stealing focus
    /// from text inputs or idle document navigation (`note-keys`).
    ///
    /// Returns `true` when focus moved (requiring no extra `tx.live_only()`), and `false` when no
    /// focus change occurred so standalone hover handlers can skip a view rebuild via
    /// `tx.live_only()`. Callers that mutate app state in their own `on_hover_change` (such as
    /// `switch`) can ignore the return value without suppressing their rebuild.
    pub fn handoff_hover(s: &mut App, inside: bool, key: &str, tx: &mut Tx) -> bool {
        if !inside {
            return false;
        }
        if tx.focused().is_some_and(crate::focus::is_text_input)
            || (s.writing_note() && tx.focused() == Some(crate::focus::NOTE))
        {
            return false;
        }
        let kbd_on_chrome = tx.focus_visible()
            && tx.focused().is_some_and(|f| f != crate::focus::NOTE && f != "card-sheet-focus");
        if kbd_on_chrome && tx.focused() != Some(key) {
            tx.focus(key.to_string(), true);
            true
        } else {
            false
        }
    }

    fn scale_alpha(&self, c: Color) -> Color {
        let a = self.transparency * self.lit;
        if a >= 0.999 { c } else { c.alpha(c.a * a) }
    }

    /// Applies the configured highlight to an interactive chrome element `e`.
    pub fn apply(self, mut e: El) -> El {
        let fill = self.fill.map(|c| self.scale_alpha(c));
        let hover = self.hover_fill.map(|c| self.scale_alpha(c));
        let outline_color = self.outline.map(|o| self.scale_alpha(o.resolved_color()));
        let outline = self.outline;
        let radius = self.radius;

        match self.mode {
            PointerMode::Menu => {
                e = e.no_focus_ring();
                if let Some(c) = fill {
                    e = e.focus_highlight(c);
                }
                e
            }
            PointerMode::Controlled { active } => {
                e = e.no_focus_ring();
                let c = if active { fill.unwrap_or(Color::TRANSPARENT) } else { Color::TRANSPARENT };
                e = e.fill(c);
                if let (Some(o), Some(oc)) = (outline, outline_color) && active {
                    e = e.border(o.width, oc);
                    if let Some((d, g)) = o.line.dash_pair(1.0) {
                        e = e.border_dash(d, g);
                    }
                }
                e
            }
            PointerMode::Input { active } => {
                if active == Some(false) {
                    return e;
                }
                if let (Some(o), Some(oc)) = (outline, outline_color) {
                    e = e.focus_within_ring(o.width, o.distance, oc);
                    if let Some(r) = radius {
                        e = e.focus_ring_radius(r);
                    }
                }
                e
            }
            PointerMode::Chrome { key } => {
                e = e.no_focus_ring().focus_within_flat();
                if let Some(c) = fill {
                    e = e.focus_fill(c);
                }
                if let Some(c) = hover {
                    e = e.hover(c);
                }
                if let (Some(o), Some(oc)) = (outline, outline_color) {
                    if o.distance.abs() <= f32::EPSILON && matches!(o.line, LineType::Solid) {
                        e = e.focus_border(oc);
                    } else {
                        e = e.focus_ring(o.width, o.distance, oc);
                        if let Some(r) = radius {
                            e = e.focus_ring_radius(r);
                        }
                    }
                }
                if let Some(k) = key {
                    e = e.on_hover_change(move |s: &mut App, inside, tx| {
                        if !Self::handoff_hover(s, inside, &k, tx) {
                            tx.live_only();
                        }
                    });
                }
                e
            }
        }
    }

    // ---------- Spatial overlay helpers (Map, Kanban Board, Map Layout Picker) ----------

    /// Content zoom scale for an optional glass configuration (`1.0` when glass or zoom is off).
    pub fn scale_for_glass(w: f32, h: f32, no_zoom: bool, glass: Option<GlassConfig>) -> f32 {
        match glass {
            Some(g) if g.zoom && !no_zoom => GLASS_K.min(1.0 + 2.0 * GLASS_GROW / w.max(h).max(1.0)),
            _ => 1.0,
        }
    }

    /// Content zoom scale under default spatial configuration (glass zoom enabled).
    pub fn scale_for(w: f32, h: f32, no_zoom: bool) -> f32 {
        Self::scale_for_glass(w, h, no_zoom, Some(GlassConfig::default()))
    }

    /// Boxed spatial item rect expanded for glass when `glass.is_some()`, else exact `[x, y, w, h]`.
    pub fn expanded_rect_for([x, y, w, h]: [f32; 4], glass: Option<GlassConfig>) -> [f32; 4] {
        match glass {
            Some(g) => {
                let k = Self::scale_for_glass(w, h, false, Some(g));
                let dx = (w * (k - 1.0) * 0.5).max(SPATIAL_MIN_PAD[0]);
                let dy = (h * (k - 1.0) * 0.5).max(SPATIAL_MIN_PAD[1]);
                [x - dx, y - dy, w + 2.0 * dx, h + 2.0 * dy]
            }
            None => [x, y, w, h],
        }
    }

    /// Boxed spatial item rect under default spatial configuration (glass expansion enabled).
    pub fn expanded_rect(rect: [f32; 4]) -> [f32; 4] {
        Self::expanded_rect_for(rect, Some(GlassConfig::default()))
    }

    /// Exact scaled rect of a boxed spatial item under optional glass configuration.
    pub fn scaled_rect_for([x, y, w, h]: [f32; 4], no_zoom: bool, glass: Option<GlassConfig>) -> ([f32; 4], f32) {
        let k = Self::scale_for_glass(w, h, no_zoom, glass);
        let dx = w * (k - 1.0) * 0.5;
        let dy = h * (k - 1.0) * 0.5;
        ([x - dx, y - dy, w * k, h * k], k)
    }

    /// Exact scaled rect of a boxed spatial item under default spatial configuration (glass zoom enabled).
    pub fn scaled_rect(rect: [f32; 4], no_zoom: bool) -> ([f32; 4], f32) {
        Self::scaled_rect_for(rect, no_zoom, Some(GlassConfig::default()))
    }

    /// Exact container-local `[x, y, w, h]` of item `idx` inside a uniform `cols`-wide grid.
    pub fn grid_item_rect(idx: usize, cols: usize, cell_w: f32, cell_h: f32, gap_x: f32, gap_y: f32) -> [f32; 4] {
        let cols = cols.max(1);
        let col_i = idx % cols;
        let row_i = idx / cols;
        [
            col_i as f32 * (cell_w + gap_x),
            row_i as f32 * (cell_h + gap_y),
            cell_w,
            cell_h,
        ]
    }

    /// Applies the glass lift shadow when `glass.is_some()` and `selected`, else leaves `e` flat.
    pub fn lift_for(e: El, p: &Pal, selected: bool, glass: Option<GlassConfig>) -> El {
        if selected && glass.is_some() {
            Elevation::SelectionGlass.apply(e, p, 1.0)
        } else {
            e
        }
    }

    /// Applies selection lift treatment under default spatial configuration (glass lift enabled).
    pub fn lift(e: El, p: &Pal, selected: bool) -> El {
        Self::lift_for(e, p, selected, Some(GlassConfig::default()))
    }

    /// Builds the optional spatial glass backdrop element (only when glass is enabled with
    /// `GlassBackdrop::OpaqueBase`).
    pub fn base_el(&self) -> Option<El> {
        let g = self.glass?;
        let c = self.c?;
        if g.backdrop != GlassBackdrop::OpaqueBase {
            return None;
        }
        let [x, y, w, h] = self.rect;
        let rad = self.radius.unwrap_or_else(|| GLASS_R.min(h * 0.5));
        let mut e = el()
            .key(self.base_key.clone())
            .pin(Some(x), Some(y), None, None)
            .size(w, h)
            .radius(rad)
            .fill(crate::roles::mix(c.bg, c.text, BASE_MIX))
            .inert();
        e = Elevation::SelectionGlass.apply(e, self.p, 1.0);
        if let Some(ord) = self.base_order {
            e = e.paint_order(ord);
        }
        Some(e)
    }

    /// Builds the persistent spatial highlight overlay element (colored outline with configurable
    /// distance/width/line-type/transparency, optional fill, and/or optional top-lit glass rim).
    pub fn rim_el(&self) -> El {
        let [rx, ry, rw, rh] = self.rect;
        let rad_base = self.radius.unwrap_or_else(|| GLASS_R.min(rh * 0.5));

        if let Some(g) = self.glass {
            let c = self.c.expect("Highlight::spatial sets Roles");
            let lit = g.lit * self.transparency;
            let rim = g.rim_scale;
            let dist = self.outline.map_or(0.0, |o| o.distance) * rim;
            let x = rx - dist;
            let y = ry - dist;
            let w = (rw + 2.0 * dist).max(0.0);
            let h = (rh + 2.0 * dist).max(0.0);
            let rad = (rad_base + dist).max(0.0).min(h * 0.5);
            let mut e = el()
                .key(self.rim_key.clone())
                .pin(Some(x), Some(y), None, None)
                .size(w, h)
                .radius(rad)
                .gradient(c.text.alpha(SHEEN_TOP_ALPHA * lit), c.text.alpha(0.0))
                .box_shadow(Shadow { x: 0.0, y: 0.0, blur: INNER_GLOW_BLUR, spread: 0.0, color: c.text.alpha(INNER_GLOW_ALPHA * lit), inset: true })
                .inert();
            if let Some(o) = self.outline {
                let stroke = self.scale_alpha(o.resolved_color());
                e = e.border(o.width * rim, stroke);
                if let Some((dash, gap)) = o.line.dash_pair(rim) {
                    e = e.border_dash(dash, gap);
                }
            } else {
                e = e.border_gradient(rim, c.text.alpha(RIM_TOP_ALPHA * lit), c.text.alpha(RIM_BOT_ALPHA * lit));
            }
            if let Some(ord) = self.rim_order {
                e = e.paint_order(ord);
            }
            return e;
        }

        let dist = self.outline.map_or(0.0, |o| o.distance) * self.rim_scale;
        let x = rx - dist;
        let y = ry - dist;
        let w = (rw + 2.0 * dist).max(0.0);
        let h = (rh + 2.0 * dist).max(0.0);
        let rad = (rad_base + dist).max(0.0).min(h * 0.5);

        let mut e = el()
            .key(self.rim_key.clone())
            .pin(Some(x), Some(y), None, None)
            .size(w, h)
            .radius(rad)
            .inert();
        if let Some(fill) = self.fill {
            e = e.fill(self.scale_alpha(fill));
        }
        if let Some(o) = self.outline {
            let stroke = self.scale_alpha(o.resolved_color());
            e = e.border(o.width * self.rim_scale, stroke);
            if let Some((dash, gap)) = o.line.dash_pair(self.rim_scale) {
                e = e.border_dash(dash, gap);
            }
        }
        if let Some(ord) = self.rim_order {
            e = e.paint_order(ord);
        }
        e
    }

    /// Mounts optional `base_el()` (if glass + `OpaqueBase`) and `rim_el()` onto `container`.
    pub fn mount(&self, mut container: El) -> El {
        if let Some(base) = self.base_el() {
            container = container.child(base);
        }
        container.child(self.rim_el())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::theme_pal;

    #[test]
    fn highlight_supports_configurable_outline_distance_line_type_transparency_and_glass() {
        let p = theme_pal("ink", true);
        let c = Roles::new(p);
        let rect = [10.0, 20.0, 120.0, 40.0];

        // Default spatial highlight: top-lit glass (RimOnly, subtle zoom).
        let def = Highlight::spatial("test", p, &c, rect);
        assert!(def.base_el().is_none(), "RimOnly glass omits OpaqueBase backdrop");
        assert!(Highlight::scale_for(120.0, 40.0, false) > 1.0);
        let def_exp = Highlight::expanded_rect(rect);
        assert!(def_exp[2] > rect[2] && def_exp[3] > rect[3]);

        // Outline-only mode (no glass): configurable dashed/dotted line types, distance in px, transparency.
        let custom = Highlight::spatial("test", p, &c, rect)
            .no_glass()
            .outline_color(p.acc)
            .outline_width(1.5)
            .outline_distance(4.0)
            .line_type(LineType::Dashed { dash: 6.0, gap: 4.0 })
            .transparency(0.75);
        assert_eq!(Highlight::scale_for_glass(120.0, 40.0, false, None), 1.0);
        assert_eq!(Highlight::expanded_rect_for(rect, None), rect);
        assert_eq!(custom.outline.unwrap().distance, 4.0);
        assert_eq!(custom.outline.unwrap().line.dash_pair(1.0), Some((6.0, 4.0)));
        assert_eq!(LineType::Dotted.dash_pair(1.0), Some((2.0, 3.0)));
        assert!((custom.scale_alpha(p.acc).a - 0.75).abs() < 1e-4);
        let _rim = custom.rim_el();

        // Optional OpaqueBase glass + colored outline through the exact same codepath.
        let g = GlassConfig { lit: 0.8, backdrop: GlassBackdrop::OpaqueBase, rim_scale: 1.0, zoom: true };
        let glass_hl = Highlight::spatial("test", p, &c, rect).glass(g).outline_color(p.acc);
        assert!(glass_hl.base_el().is_some(), "glass with OpaqueBase mounts backdrop");
        assert!(Highlight::scale_for_glass(120.0, 40.0, false, Some(g)) > 1.0);
        let exp = Highlight::expanded_rect_for(rect, Some(g));
        assert!(exp[2] > rect[2] && exp[3] > rect[3]);
        let _glass_rim = glass_hl.rim_el();

        // Chrome flat highlight configuration.
        let _chrome = Highlight::chrome(p, Zone::Chrome)
            .key("sample-btn")
            .hover_fill(p.hover)
            .transparency(0.9)
            .apply(el().key("sample-btn"));
    }
}
