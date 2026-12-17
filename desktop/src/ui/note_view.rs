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

    if s.is_locked(&spec.note) {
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
                    .on_press(move |s: &mut App, tx: &mut rune::Tx| s.open_file(&rel, None, tx))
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

    el().key(spec.id.key("view-root"))
        .w_full()
        .h_full()
        .min_w(0.0)
        .min_h(0.0)
        .clip_rounded(0.0)
        .child(body)
}
