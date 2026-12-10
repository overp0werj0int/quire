//! Unified `<kbd>` key cap (`Keycap`, `SZ-07`, `LK-01`) — single canonical `Ctrl+K` golden
//! standard across the entire application (`10 pt` Linear UI monospace `Berkeley Mono` / bundled
//! `JetBrains Mono`, `14 pt` line height, `4 × 2` padding, `3 pt` inner gap, `11 pt` Phosphor
//! Regular SVG keycap icons, `radius::INNER` `4 pt`, `panel.raised` fill, `1 pt panel.hairline`
//! border, `panel.dim` ink `>= 4.5:1`).
//!
//! Every keycap input is normalized through [`normalize_label`] (`keymap::label_of` + symbolic
//! aliases) inside this component so modifiers and special keys (`Tab`, `Space`, `Enter`, `Esc`,
//! `Ctrl+K`, arrows, `Backspace`, `Delete`, etc.) ALWAYS render as Phosphor SVG icons — never raw
//! English words.

use rune::{Color, El, icon, row, text};

use super::label;
use crate::roles::Roles;
use crate::theme::Pal;
use crate::ui::icons::keycap_icon;
use crate::ui::styles::{self, CAPTION, keys};
use crate::ui::tokens::{radius, space};

/// Canonical keycap metrics — single golden-standard size matching `Ctrl+K` everywhere.
pub const KBD_FONT: f32 = CAPTION;
pub const KBD_LH: f32 = 14.0;
pub const KBD_PX: f32 = space::PX_4;
pub const KBD_PY: f32 = space::PX_2;
/// Phosphor icon box size matched to the 10 pt `<kbd>` font cap-height (Phosphor glyphs occupy
/// ~70% of their 256×256 viewBox).
pub const KBD_ICON: f32 = 11.0;
pub const KBD_GAP: f32 = 3.0;

fn normalize_one(tok: &str) -> String {
    if tok == "↵" {
        return "\u{23CE}".to_string();
    }
    // Single uppercase ASCII letter arriving here is ALREADY formatted (for example from
    // `keymap::label_of("b") -> "B"` or `keymap::label_of("Ctrl+B") -> "⌃ B"`); keep it as-is
    // so normalization is idempotent and never double-prefixes `⇧`.
    if tok.len() == 1 {
        let b = tok.as_bytes()[0];
        if b.is_ascii_uppercase() {
            return tok.to_string();
        }
        if b.is_ascii_lowercase() {
            return (b.to_ascii_uppercase() as char).to_string();
        }
    }
    crate::keymap::label_of(tok)
}

/// Normalizes any key spec or pre-formatted shortcut label (`"Tab"`, `"Space"`, `"Enter"`,
/// `"Esc"`, `"Ctrl+Shift+K"`, `"↑ ↓"`, `"⌃ K"`, `"↵"`, `"Ctrl+P/Ctrl+N"`) into canonical
/// space-separated symbolic tokens (`"⇥"`, `"␣"`, `"⏎"`, `"⎋"`, `"⌃ ⇧ K"`, `"↑ ↓"`, ...).
pub fn normalize_label(raw: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    for tok in raw.split(' ').filter(|t| !t.is_empty()) {
        if tok.contains('/') && tok != "/" && !tok.ends_with("+/") {
            let parts: Vec<String> = tok
                .split('/')
                .filter(|s| !s.is_empty())
                .map(normalize_one)
                .collect();
            out.push(parts.join(" / "));
        } else {
            out.push(normalize_one(tok));
        }
    }
    out.join(" ")
}

/// Measures the rendered width of a canonical [`Keycap`] badge (including horizontal padding and
/// 1 pt border on each side) for layout sizing such as context menu auto-width.
pub fn kbd_measure_w(label_: &str) -> f32 {
    let norm = normalize_label(label_);
    let tokens: Vec<&str> = norm.split(' ').filter(|t| !t.is_empty()).collect();
    let style = keys(KBD_FONT).lh(KBD_LH);
    let inner = if tokens.is_empty() {
        rune::text::measure(&norm, &[], style, None).0
    } else {
        let mut w = 0.0f32;
        for (i, tok) in tokens.iter().enumerate() {
            if i > 0 {
                w += KBD_GAP;
            }
            if keycap_icon(tok).is_some() {
                w += KBD_ICON;
            } else {
                w += rune::text::measure(tok, &[], style, None).0;
            }
        }
        w
    };
    inner + 2.0 * KBD_PX + 2.0
}

/// Canonical `<kbd>` keycap builder matching the `Ctrl+K` golden standard across every screen
/// (Command Palette, Tag Picker, Keyboard Help, Settings → Shortcuts, menus, sidebar, sheets,
/// lightbox, layouts, editor autocomplete, formatting toolbar, and toasts).
pub struct Keycap<'a> {
    p: &'a Pal,
    raw: String,
    key: Option<String>,
}

impl<'a> Keycap<'a> {
    pub fn new(p: &'a Pal, label_: impl Into<String>) -> Self {
        Self { p, raw: label_.into(), key: None }
    }

    /// Builds a keycap directly from a raw keymap chord spec (e.g. `"B"` -> `⇧ B`, `"b"` -> `B`,
    /// `"Ctrl+Shift+K"` -> `⌃ ⇧ K`).
    #[allow(dead_code)]
    pub fn chord(p: &'a Pal, spec: &str) -> Self {
        Self { p, raw: crate::keymap::label_of(spec), key: None }
    }

    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    pub fn el(self) -> El {
        let c = Roles::panel(self.p);
        let norm = normalize_label(&self.raw);
        let tokens: Vec<&str> = norm.split(' ').filter(|t| !t.is_empty()).collect();
        let mut badge = row()
            .px(KBD_PX)
            .py(KBD_PY)
            .gap(KBD_GAP)
            .radius(radius::INNER)
            .fill(c.raised)
            .border(1.0, c.hairline)
            .border_layout()
            .center()
            .role("kbd")
            .label(norm.clone());
        if let Some(k) = self.key {
            badge = badge.key(k);
        }
        if tokens.is_empty() {
            badge = badge.child(text(norm).font(keys(KBD_FONT).lh(KBD_LH)).color(c.dim));
        } else {
            for tok in tokens {
                if let Some(ic) = keycap_icon(tok) {
                    badge = badge.child(icon(ic, KBD_ICON).color(c.dim));
                } else {
                    badge = badge.child(text(tok.to_string()).font(keys(KBD_FONT).lh(KBD_LH)).color(c.dim));
                }
            }
        }
        badge
    }
}

/// Renders a canonical `<kbd>` keycap matching the `Ctrl+K` golden standard.
pub fn kbd(p: &Pal, label_: impl Into<String>) -> El {
    Keycap::new(p, label_).el()
}

/// Invisible layout spacer with the exact footprint of `kbd(p, label_)` so rows align without
/// duplicating keycap metrics outside `components/kbd.rs`.
pub fn kbd_spacer(p: &Pal, label_: impl Into<String>) -> El {
    kbd(p, label_).opacity(0.0).role("none")
}

/// Capitalizes the first character of a keycap help caption so every UI hint follows consistent
/// sentence case (`"toggle"` -> `"Toggle"`, `"add and open"` -> `"Add and open"`).
pub fn capitalize_caption(raw: &str) -> String {
    let mut chars = raw.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let mut out = String::with_capacity(raw.len());
    out.extend(first.to_uppercase());
    out.push_str(chars.as_str());
    out
}

/// Canonical `<kbd>` key cap paired with a muted capitalized hint caption (used across ALL modal
/// footers, popovers, help search, lightbox, and sheet footers).
pub fn key_hint(p: &Pal, key_text: impl Into<String>, caption: impl Into<String>, caption_color: Color) -> El {
    let text = capitalize_caption(&caption.into());
    row()
        .gap(space::PX_4)
        .center_y()
        .child(Keycap::new(p, key_text).key("kbd").el())
        .child(label(text, styles::small(), caption_color))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_label_turns_key_names_into_golden_standard_icons() {
        assert_eq!(normalize_label("Tab"), "⇥");
        assert_eq!(normalize_label("Space"), "␣");
        assert_eq!(normalize_label("Enter"), "⏎");
        assert_eq!(normalize_label("↵"), "⏎");
        assert_eq!(normalize_label("Esc"), "⎋");
        assert_eq!(normalize_label("Up Down"), "↑ ↓");
        assert_eq!(normalize_label("← →"), "← →");
        assert_eq!(normalize_label("Tab Enter"), "⇥ ⏎");
        assert_eq!(normalize_label("Ctrl+/"), format!("{} /", crate::keymap::label_of("Ctrl")));
        assert_eq!(normalize_label("Ctrl++"), format!("{} +", crate::keymap::label_of("Ctrl")));
        assert_eq!(normalize_label("Right-click"), "Right-click");
        // All single-letter keycaps display uppercase; normalization is idempotent on `keymap::label_of`.
        assert_eq!(normalize_label("b"), "B");
        assert_eq!(normalize_label("e"), "E");
        assert_eq!(normalize_label("x"), "X");
        assert_eq!(normalize_label(&crate::keymap::label_of("b")), "B");
        assert_eq!(normalize_label(&crate::keymap::label_of("B")), "⇧ B");
        assert_eq!(normalize_label(&crate::keymap::label_of("Ctrl+B")), format!("{} B", crate::keymap::label_of("Ctrl")));
        assert_eq!(normalize_label(&crate::keymap::label_of("g g")), "G G");
        for sym in ["⇥", "␣", "⏎", "⎋", "↑", "↓", "←", "→", "⇧"] {
            assert!(keycap_icon(sym).is_some(), "missing Phosphor icon for {sym}");
        }
        assert_eq!(capitalize_caption("toggle"), "Toggle");
        assert_eq!(capitalize_caption("add and open"), "Add and open");
        assert_eq!(capitalize_caption("Navigate"), "Navigate");
        assert_eq!(capitalize_caption(""), "");
    }

    #[test]
    fn keycaps_match_ctrl_k_golden_standard_across_palette_tag_picker_help_and_settings() {
        let _env = crate::scroll_tests::ENV.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("quire-kbd-parity-{}", std::process::id()));
        let mut rt = crate::scroll_tests::vault(
            &dir,
            &[("Board.md", "---\nkanban-plugin: list\n---\n\n# Board\n\n## Todo\n\n- [ ] Ship unified keycaps #ui\n")],
            crate::watch::EVERY,
        );
        rt.on_key = Some(crate::keys::on_key);
        rt.update(|s, tx| s.open_palette(crate::app::PalMode::Commands, tx));
        for _ in 0..8 {
            rt.frame(1.0 / 60.0);
        }

        // Golden standard from Ctrl+K: icon-only keycap height & text keycap height.
        let pal_els = rt.elements();
        let pal_foot_kbds: Vec<_> = pal_els
            .iter()
            .filter(|e| !e.exiting && e.role == "kbd" && e.path.contains("/pal-foot/"))
            .collect();
        assert!(pal_foot_kbds.len() >= 4, "Ctrl+K footer renders >= 4 keycaps");
        let golden_icon_h = pal_foot_kbds[0].rect[3];
        let pal_row_kbds: Vec<_> = pal_els
            .iter()
            .filter(|e| !e.exiting && e.role == "kbd" && e.path.contains("/pal-items/"))
            .collect();
        assert!(!pal_row_kbds.is_empty(), "Ctrl+K command rows render keycaps");
        let golden_text_h = pal_row_kbds[0].rect[3];

        // 1. Tag Picker footer: MUST match Ctrl+K icon keycap height and render icons (never raw "Tab"/"Space"/"Enter"/"Esc" text).
        rt.update(|s, tx| {
            s.dismiss(tx);
            crate::commands::show(crate::app::Mode::Board)(s, tx);
        });
        for _ in 0..8 {
            rt.frame(1.0 / 60.0);
        }
        rt.update(|s, tx| s.board_open_tag_picker(tx));
        for _ in 0..8 {
            rt.frame(1.0 / 60.0);
        }
        assert!(rt.state.layer_is(crate::layer::Kind::TagPicker), "Tag Picker layer is open");
        let tp_els = rt.elements();
        let tp_kbds: Vec<_> = tp_els
            .iter()
            .filter(|e| !e.exiting && e.role == "kbd" && e.path.contains("/tag-picker-foot/"))
            .collect();
        assert_eq!(tp_kbds.len(), 4, "Tag Picker footer renders 4 canonical keycaps");
        for k in &tp_kbds {
            assert!(
                (k.rect[3] - golden_icon_h).abs() < 0.5,
                "Tag Picker keycap {:?} height {} must match Ctrl+K golden standard {}",
                k.label,
                k.rect[3],
                golden_icon_h
            );
        }
        let tp_labels: Vec<&str> = tp_kbds.iter().filter_map(|e| e.label.as_deref()).collect();
        assert_eq!(tp_labels, vec!["⇥", "␣", "⏎", "⎋"], "Tag Picker uses canonical keycap symbols");
        let raw_word_leak = tp_els.iter().any(|e| {
            !e.exiting
                && e.path.contains("/tag-picker-foot/")
                && e.path.contains("/kbd/")
                && matches!(e.text.as_deref(), Some("Tab" | "Space" | "Enter" | "Esc"))
        });
        assert!(!raw_word_leak, "Tag Picker keycaps must render Phosphor icons, never raw ASCII key names");

        // 2. Keyboard Help: every keycap must match Ctrl+K golden standard height (never oversized 21-23 pt).
        rt.update(|s, tx| {
            s.dismiss(tx);
            s.toggle_help(tx);
        });
        for _ in 0..8 {
            rt.frame(1.0 / 60.0);
        }
        let help_els = rt.elements();
        let help_kbds: Vec<_> = help_els
            .iter()
            .filter(|e| !e.exiting && e.role == "kbd" && e.path.contains("/help-body/"))
            .collect();
        assert!(help_kbds.len() >= 10, "Keyboard Help renders keycaps");
        for k in &help_kbds {
            assert!(
                (k.rect[3] - golden_text_h).abs() < 0.5 || (k.rect[3] - golden_icon_h).abs() < 0.5,
                "Help keycap {:?} height {} must match Ctrl+K golden standard ({} / {})",
                k.label,
                k.rect[3],
                golden_text_h,
                golden_icon_h
            );
            if let Some(lbl) = &k.label {
                for tok in lbl.split(' ') {
                    assert!(
                        !(tok.len() == 1 && tok.as_bytes()[0].is_ascii_lowercase()),
                        "Help keycap {lbl:?} must display uppercase letters, never lowercase {tok:?}"
                    );
                }
            }
        }
        // Shifted chords (e.g. Move card `M` / Previous match `N`) always display `⇧` explicitly.
        let help_labels: Vec<&str> = help_kbds.iter().filter_map(|e| e.label.as_deref()).collect();
        assert!(help_labels.contains(&"B"), "Sidebar displays B: {help_labels:?}");
        assert!(help_labels.contains(&"⇧ M"), "Move card to column displays ⇧ M: {help_labels:?}");
        assert!(help_labels.contains(&"⇧ N"), "Previous match displays ⇧ N: {help_labels:?}");

        // 3. Settings -> Shortcuts: every keycap must match Ctrl+K golden standard height.
        rt.update(|s, tx| {
            s.dismiss(tx);
            s.open_settings(tx);
            s.set_sec = crate::app::Sec::Keys;
        });
        for _ in 0..8 {
            rt.frame(1.0 / 60.0);
        }
        let set_els = rt.elements();
        let set_kbds: Vec<_> = set_els
            .iter()
            .filter(|e| !e.exiting && e.role == "kbd" && e.path.contains("/settings/"))
            .collect();
        assert!(set_kbds.len() >= 10, "Settings Shortcuts renders keycaps");
        for k in &set_kbds {
            assert!(
                (k.rect[3] - golden_text_h).abs() < 0.5 || (k.rect[3] - golden_icon_h).abs() < 0.5,
                "Settings keycap {:?} height {} must match Ctrl+K golden standard ({} / {})",
                k.label,
                k.rect[3],
                golden_text_h,
                golden_icon_h
            );
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}
