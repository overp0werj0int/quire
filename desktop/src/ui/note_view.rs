//! Unified renderer for any live note view (`NoteViewSpec`), used by canvas cards, Peek, and
//! Open-beside. Dispatches directly to Quire's five real views (`Source`, `Edit`, `Preview`,
//! `Map`, `Board`) and renders a locked-note placeholder when the note is encrypted and locked.

use rune::{El, col, el, icon, text};

use super::components::{Button, EmptyState};
use super::tokens::space;
use super::{V, board, editor, icons, map, preview, styles, wysiwym};
use crate::app::{App, Mode};
use crate::note_view::NoteViewSpec;
use crate::roles::Roles;

/// Renders the live view described by `spec` inside a box of `spec.size`.
/// Never reveals locked note content: if the note is locked, shows a locked card with an Unlock
/// action.
pub(crate) fn render(v: V, spec: &NoteViewSpec) -> El {
    let s = v.s;
    let c = Roles::new(v.p);

    if s.note_locked(&spec.note) {
        let title = crate::md::base(&spec.note).to_string();
        let rel = spec.note.clone();
        return col()
            .key(spec.id.key("locked-card"))
            .w_full()
            .h_full()
            .fill(c.bg)
            .center()
            .gap(space::PX_8)
            .px(space::PX_16)
            .child(icon(&icons::LOCK, 20.0).color(c.faint))
            .child(
                text(title)
                    .font(styles::ui(13.5, styles::weight::SEMIBOLD, 18.0))
                    .color(c.strong)
                    .truncate(),
            )
            .child(
                text("Locked note")
                    .font(styles::ui(12.0, styles::weight::REGULAR, 16.0))
                    .color(c.dim),
            )
            .children(spec.interactive.then(|| {
                Button::outline(v.p, spec.id.key("unlock-btn"), "Unlock")
                    .on_press(move |s: &mut App, tx: &mut rune::Tx| s.open_unlock_dialog(&rel, tx))
            }));
    }

    if !s.files().contains_key(&spec.note) {
        let title = crate::md::base(&spec.note).to_string();
        return el()
            .key(spec.id.key("missing-card"))
            .w_full()
            .h_full()
            .fill(c.bg)
            .center()
            .child(
                EmptyState::new(v.p, spec.id.key("missing-empty"), format!("{title} not found"))
                    .subtitle("This note was moved or deleted.")
                    .el(),
            );
    }

    let cv = v.with_view(spec);
    let body = match spec.mode {
        Mode::Source => {
            let pad_x = (spec.size[0] * 0.06).clamp(12.0, 28.0);
            let width = (spec.size[0] - 2.0 * pad_x).max(80.0);
            editor::source(cv, width, pad_x)
        }
        Mode::Edit => wysiwym::wysiwym(cv),
        Mode::Preview => preview::preview(cv),
        Mode::Map => map::canvas(cv),
        Mode::Board => board::board(cv),
    };

    // Real per-view keyboard anchor (`cv:<id>:note-keys`, `peek:note-keys`, `beside:note-keys`),
    // mirroring the primary window's `ui::focus::note_anchor()`. Putting `.on_key` on the anchor
    // ensures keys like `Tab` in Map run `map.add-child` BEFORE Rune's focus traversal, and
    // `Delete` / `F2` / `Alt+arrows` / `Space` / `L` route cleanly through `App::in_view`.
    let anchor_key = spec.id.key(crate::focus::NOTE);
    let sc_key = spec.scope();
    let vid_key = spec.id.clone();
    let anchor = el()
        .key(anchor_key.clone())
        .absolute(0.0, 0.0)
        .size(1.0, 1.0)
        .focusable(true)
        .tab_index(-1)
        .no_focus_ring()
        .focus_return(anchor_key)
        .label("Note")
        .on_key(move |s: &mut App, ev: &rune::KeyEvent, tx: &mut rune::Tx| {
            // In Peek, Space closes Peek unless inside a text field or Map/Board handles it?
            // Wait: in Map, Space folds a node; in Preview, Space peeks/scrolls; Peek Esc closes Peek.
            let is_esc = matches!(ev.key, rune::Key::Escape) && ev.mods == rune::Mods::default();
            if matches!(vid_key, crate::note_view::ViewId::Peek)
                && matches!(&ev.key, rune::Key::Text(t) if t == " ")
                && ev.mods == rune::Mods::default()
                && !matches!(sc_key, crate::note_view::ViewScope::Mounted { mode: Mode::Map | Mode::Board, .. })
            {
                s.canvas_close_peek(tx);
                return true;
            }
            let consumed = s.in_view(&sc_key, |s| crate::keys::on_key(s, ev, tx));
            s.flush_pending_view_nav(tx);
            if consumed {
                return true;
            }
            if is_esc {
                match &vid_key {
                    crate::note_view::ViewId::Peek => {
                        s.canvas_close_peek(tx);
                        return true;
                    }
                    crate::note_view::ViewId::Beside => {
                        s.canvas_close_beside(tx);
                        return true;
                    }
                    crate::note_view::ViewId::Card(_) => {
                        if s.canvas_esc(tx) {
                            return true;
                        }
                    }
                    crate::note_view::ViewId::Primary => {}
                }
            }
            false
        });

    el().key(spec.id.key("view-root"))
        .w_full()
        .h_full()
        .min_w(0.0)
        .min_h(0.0)
        .clip_rounded(0.0)
        .child(anchor)
        .child(body)
}
