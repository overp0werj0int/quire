//! Structural Axiomatic Design guardrails (`docs/axiomatic-design.md`).
//!
//! These tests enforce the lower-triangular module boundaries established in the desktop app so
//! cyclic imports, controller-to-UI inversions, upward Mindmap-to-Board coupling, and scattered
//! mode-toggle omissions fail CI immediately.

use std::path::{Path, PathBuf};

fn src_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

/// Returns the production (non-`#[cfg(test)]`) portion of a Rust source file.
fn prod_source(path: &Path) -> String {
    let raw = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let mut out = String::with_capacity(raw.len());
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed == "#[cfg(test)]" {
            break;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

fn assert_no_tokens(rel: &str, forbidden: &[&str]) {
    let path = src_dir().join(rel);
    let body = prod_source(&path);
    for (idx, line) in body.lines().enumerate() {
        let code = line.split("//").next().unwrap_or("");
        for tok in forbidden {
            assert!(
                !code.contains(tok),
                "{rel}:{} violates lower-triangular boundary by referencing `{tok}`:\n  {line}",
                idx + 1,
            );
        }
    }
}

#[test]
fn layer0_pure_models_are_acyclic_and_ui_free() {
    assert_no_tokens("front_matter.rs", &["crate::"]);
    assert_no_tokens("md.rs", &["crate::blocks", "crate::ui::"]);
    assert_no_tokens("map_fold.rs", &["crate::map_layout", "crate::ui::"]);

    for rel in [
        "front_matter.rs",
        "md.rs",
        "blocks.rs",
        "export_html.rs",
        "map.rs",
        "map_fold.rs",
        "map_layout.rs",
        "map_geom.rs",
        "board.rs",
        "writer.rs",
        "format.rs",
        "page.rs",
        "search.rs",
        "keymap.rs",
        "reveal.rs",
        "lock.rs",
        "vault.rs",
        "store.rs",
        "crash.rs",
        "mcp.rs",
    ] {
        assert_no_tokens(rel, &["crate::ui::"]);
    }
}

#[test]
fn core_controllers_and_sync_have_no_ui_inversions() {
    for rel in [
        "sync/mod.rs",
        "sync/store.rs",
        "sync/sign.rs",
        "sync/crypto.rs",
        "sync/app.rs",
        "lock_app.rs",
        "layer.rs",
        "keys.rs",
        "commands.rs",
        "focus.rs",
        "writer_app.rs",
        "reader.rs",
        "board_app.rs",
        "board_drag.rs",
        "attachments.rs",
    ] {
        assert_no_tokens(rel, &["crate::ui::"]);
    }
}

#[test]
fn mindmap_has_no_upward_board_dependency() {
    for rel in [
        "map.rs",
        "map_fold.rs",
        "map_layout.rs",
        "map_geom.rs",
        "map_app.rs",
        "map_drag.rs",
        "map_find.rs",
        "map_motion.rs",
        "map_throw.rs",
    ] {
        assert_no_tokens(rel, &["crate::board", "self.board", "Mode::Board"]);
    }
}

#[test]
fn spatial_views_do_not_depend_on_writer_app() {
    for rel in [
        "map_find.rs",
        "board_app.rs",
        "ui/map.rs",
        "ui/board/mod.rs",
        "ui/board/column.rs",
        "ui/board/drag.rs",
        "ui/board/header.rs",
        "ui/board/swimlanes.rs",
        "ui/board/tags.rs",
    ] {
        assert_no_tokens(rel, &["crate::writer_app"]);
    }
}

#[test]
fn layer_toggles_cover_every_mode_panel_and_modal_action() {
    for a in crate::keymap::TABLE {
        if a.id.ends_with(".settings") {
            assert_eq!(crate::layer::toggles(a.id), Some(crate::layer::Kind::Settings), "missing layer::toggles for {}", a.id);
        } else if a.id.ends_with(".help") {
            assert_eq!(crate::layer::toggles(a.id), Some(crate::layer::Kind::Help), "missing layer::toggles for {}", a.id);
        } else if a.id.ends_with(".toggle-sidebar") {
            assert_eq!(
                crate::layer::toggles(a.id),
                Some(crate::layer::Kind::Drawer(crate::app::Drawer::Sidebar)),
                "missing layer::toggles for {}",
                a.id,
            );
        } else if a.id.ends_with(".toggle-outline") {
            assert_eq!(
                crate::layer::toggles(a.id),
                Some(crate::layer::Kind::Drawer(crate::app::Drawer::Outline)),
                "missing layer::toggles for {}",
                a.id,
            );
        }
    }
}
