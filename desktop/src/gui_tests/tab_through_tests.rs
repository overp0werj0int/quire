//! Behavior tests for the composite Tab-through model, unified highlight handoff, and consistent
//! topbar/footer button geometry (`Things to fix`).

use rune::{Key, KeyEvent, Mods, Runtime};

use crate::app::{App, Mode};
use crate::bench::DT;
use crate::gui_tests::scroll_tests::{ENV, vault};

fn settle(rt: &mut Runtime<App>) {
    for _ in 0..10 {
        rt.frame(DT);
    }
}

fn send_key(rt: &mut Runtime<App>, key: Key, mods: Mods) {
    rt.key(KeyEvent { key, mods });
    settle(rt);
}

fn focused(rt: &Runtime<App>) -> Option<String> {
    rt.elements().into_iter().find(|e| e.focused).and_then(|e| e.key)
}

fn rect(rt: &Runtime<App>, key: &str) -> [f32; 4] {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
        .unwrap_or_else(|| panic!("element {key:?} not found"))
        .rect
}

/// Full Tab-through cycle in Preview mode with Outline open:
/// - Header has 3 distinct Tab stops (`toggle-left`, `vault-switcher`, `new-note`).
/// - Open tabs is 1 Tab stop (Up/Down navigate tabs).
/// - Vault tree is 1 Tab stop (Up/Down navigate files/folders).
/// - Search is 1 Tab stop (Down/Up navigate results when searching).
/// - Sidebar footer is 1 Tab stop (Left/Right navigate tags, trash, settings).
/// - Top bar file path (`crumb`) is 1 Tab stop (Left/Right move between copy and rename).
/// - Top bar actions (`right-zone`) is 1 Tab stop (Left/Right move across toolbar buttons).
/// - Preview tabs between sections (`preview-sec:*`), and Up/Down arrows scroll the page.
/// - Outline tabs between sections (`Contents` `ol-*`, `Linked from` `bl-*`), arrows inside each.
/// - Cycles cleanly back to `toggle-left`.
#[test]
fn tab_through_preview_full_cycle_and_arrows() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("quire-tab-preview-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let long_body = (0..35).map(|i| format!("Line {i} of prose to make the page comfortably scrollable.\n")).collect::<String>();
    let main_md = format!("# Intro\n\n{long_body}\n## Second Section\n\nMore prose here.\n\n## Third Section\n\nClosing notes.\n");
    let mut rt = vault(
        &dir,
        &[
            ("sub/main.md", main_md.as_str()),
            ("alpha.md", "# Alpha\n\nLinks back to [[main]].\n"),
            ("beta.md", "# Beta\n\nAlso links to [[main]].\n"),
        ],
        crate::watch::EVERY,
    );
    rt.update(|s, tx| {
        s.open_file("alpha.md", None, tx);
        s.open_file("sub/main.md", None, tx);
        crate::commands::show(Mode::Preview)(s, tx);
        s.persist.left_open = true;
        s.persist.right_open = true;
    });
    settle(&mut rt);

    // Start at the first header button (`toggle-left`) and walk the entire Tab cycle.
    rt.update(|_, tx| tx.focus("toggle-left", true));
    settle(&mut rt);
    assert_eq!(focused(&rt).as_deref(), Some("toggle-left"));

    // 1. Header: 3 distinct stops (`toggle-left` -> `vault-switcher` -> `new-note`).
    send_key(&mut rt, Key::Tab, Mods::default());
    assert_eq!(focused(&rt).as_deref(), Some("vault-switcher"), "Tab 1: header vault switcher");
    send_key(&mut rt, Key::Tab, Mods::default());
    assert_eq!(focused(&rt).as_deref(), Some("new-note"), "Tab 2: header + button");

    // 2. Open tabs (1 Tab stop; Down/Up navigate inside).
    send_key(&mut rt, Key::Tab, Mods::default());
    let shelf_first = focused(&rt).unwrap_or_default();
    assert!(shelf_first.starts_with("tab:"), "Tab 3: lands directly in Open tabs, got {shelf_first:?}");
    send_key(&mut rt, Key::Down, Mods::default());
    let shelf_moved = focused(&rt).unwrap_or_default();
    assert_ne!(shelf_moved, shelf_first, "Down arrow moves inside Open tabs group");

    // 3. Vault tree (1 Tab stop; Up/Down navigate inside).
    send_key(&mut rt, Key::Tab, Mods::default());
    let tree_first = focused(&rt).unwrap_or_default();
    assert!(
        tree_first.starts_with("file:") || tree_first.starts_with("dir:"),
        "Tab 4: lands directly in Vault tree, got {tree_first:?}"
    );
    send_key(&mut rt, Key::Down, Mods::default());
    let tree_moved = focused(&rt).unwrap_or_default();
    assert_ne!(tree_moved, tree_first, "Down arrow moves inside Vault tree group");

    // 4. Search bar: Down/Up in empty search stays in search (never jumps to tabs when no results panel shows).
    send_key(&mut rt, Key::Tab, Mods::default());
    assert_eq!(focused(&rt).as_deref(), Some("search"), "Tab 5: search field");
    send_key(&mut rt, Key::Down, Mods::default());
    assert_eq!(focused(&rt).as_deref(), Some("search"), "Down in empty search must stay in search");
    send_key(&mut rt, Key::Up, Mods::default());
    assert_eq!(focused(&rt).as_deref(), Some("search"), "Up in empty search must stay in search");

    // 5. Sidebar footer (1 Tab stop; Right arrow moves across Tags -> Trash -> Settings).
    send_key(&mut rt, Key::Tab, Mods::default());
    assert_eq!(focused(&rt).as_deref(), Some("foot-tags"), "Tab 6: sidebar footer");
    send_key(&mut rt, Key::Right, Mods::default());
    assert_eq!(focused(&rt).as_deref(), Some("foot-trash"), "Right arrow in footer reaches trash");
    send_key(&mut rt, Key::Right, Mods::default());
    assert_eq!(focused(&rt).as_deref(), Some("foot-settings"), "Right arrow in footer reaches settings");

    // 6. Top bar file path (`crumb` is 1 Tab stop; Right arrow moves between copy, folder, rename).
    send_key(&mut rt, Key::Tab, Mods::default());
    assert_eq!(focused(&rt).as_deref(), Some("copy-path"), "Tab 7: file path copy button");
    send_key(&mut rt, Key::Right, Mods::default());
    assert_eq!(focused(&rt).as_deref(), Some("crumb-folder"), "Right arrow moves to crumb folder");
    send_key(&mut rt, Key::Right, Mods::default());
    assert_eq!(focused(&rt).as_deref(), Some("crumb-file"), "Right arrow moves to crumb rename");

    // Opening inline rename on `crumb-file` and pressing Tab commits rename and moves directly
    // to topbar (`right-zone`), never leaving rename open or skipping to Preview.
    send_key(&mut rt, Key::Enter, Mods::default());
    assert_eq!(focused(&rt).as_deref(), Some("rename"), "Enter on crumb-file starts inline rename");
    send_key(&mut rt, Key::Tab, Mods::default());
    assert!(rt.state.renaming.is_none(), "Tab from rename closes rename cleanly");
    assert_eq!(focused(&rt).as_deref(), Some("copy-all"), "Tab from rename lands on topbar right-zone, not Preview");

    // Shift+Tab back to crumb, Right to crumb-file, Tab straight to topbar.
    send_key(&mut rt, Key::Tab, Mods { shift: true, ..Mods::default() });
    assert_eq!(focused(&rt).as_deref(), Some("copy-path"));
    send_key(&mut rt, Key::Right, Mods::default());
    send_key(&mut rt, Key::Right, Mods::default());
    assert_eq!(focused(&rt).as_deref(), Some("crumb-file"));

    // 7. Top bar right-zone (1 big composite Tab stop; Right/Left arrows move across ALL buttons
    // including mode switches without activating any mode — Enter is for activation).
    send_key(&mut rt, Key::Tab, Mods::default());
    let bar_first = focused(&rt).unwrap_or_default();
    assert_eq!(bar_first, "copy-all", "Tab 8: topbar actions starts at first visible button");
    for expected in ["wide", "mode-source", "mode-preview", "mode-map", "find", "help", "focus", "toggle-right"] {
        send_key(&mut rt, Key::Right, Mods::default());
        assert_eq!(focused(&rt).as_deref(), Some(expected), "Right arrow steps to {expected}");
        assert_eq!(rt.state.mode, Mode::Preview, "Arrow onto {expected} must never switch mode");
    }
    for expected in ["focus", "help", "find", "mode-map", "mode-preview", "mode-source"] {
        send_key(&mut rt, Key::Left, Mods::default());
        assert_eq!(focused(&rt).as_deref(), Some(expected), "Left arrow steps back to {expected}");
        assert_eq!(rt.state.mode, Mode::Preview, "Left arrow onto {expected} must never switch mode");
    }

    // 8. Preview: Tab steps between heading sections, Down arrow scrolls the page.
    send_key(&mut rt, Key::Tab, Mods::default());
    let sec0 = focused(&rt).unwrap_or_default();
    assert!(sec0.starts_with("preview-sec:"), "Tab 9: enters Preview at first section, got {sec0:?}");
    let scroll_y = |rt: &mut Runtime<App>| {
        let mut y = 0.0f32;
        rt.update_if(|s, _| {
            y = s.reader.scroll.get()[0];
            false
        });
        y
    };
    let scroll_before = scroll_y(&mut rt);
    send_key(&mut rt, Key::Down, Mods::default());
    let scroll_after = scroll_y(&mut rt);
    assert!(scroll_after > scroll_before, "Down arrow on Preview section scrolls page ({scroll_before} -> {scroll_after})");
    send_key(&mut rt, Key::Tab, Mods::default());
    let sec1 = focused(&rt).unwrap_or_default();
    assert!(sec1.starts_with("preview-sec:") && sec1 != sec0, "Tab advances to second Preview section: {sec0} -> {sec1}");
    send_key(&mut rt, Key::Tab, Mods::default());
    let sec2 = focused(&rt).unwrap_or_default();
    assert!(sec2.starts_with("preview-sec:") && sec2 != sec1, "Tab advances to third Preview section: {sec1} -> {sec2}");

    // 9. Outline: Tab enters Contents (arrows inside) -> Tab enters Linked from (arrows inside).
    send_key(&mut rt, Key::Tab, Mods::default());
    let ol0 = focused(&rt).unwrap_or_default();
    assert!(ol0.starts_with("ol-"), "Tab past last Preview section enters Outline Contents, got {ol0:?}");
    send_key(&mut rt, Key::Down, Mods::default());
    let ol1 = focused(&rt).unwrap_or_default();
    assert!(ol1.starts_with("ol-") && ol1 != ol0, "Down arrow steps inside Outline Contents: {ol0} -> {ol1}");

    send_key(&mut rt, Key::Tab, Mods::default());
    let bl0 = focused(&rt).unwrap_or_default();
    assert!(bl0.starts_with("bl-"), "Tab moves to Outline Linked from section, got {bl0:?}");
    send_key(&mut rt, Key::Down, Mods::default());
    let bl1 = focused(&rt).unwrap_or_default();
    assert!(bl1.starts_with("bl-") && bl1 != bl0, "Down arrow steps inside Linked from: {bl0} -> {bl1}");

    // 10. Cycle wraps cleanly back to `toggle-left`.
    send_key(&mut rt, Key::Tab, Mods::default());
    assert_eq!(focused(&rt).as_deref(), Some("toggle-left"), "Tab wraps cleanly back to sidebar toggle");

    // 11. Pressing Enter on `mode-source` in topbar DOES activate Source mode (whereas arrows did not).
    rt.update(|_, tx| tx.focus("mode-source", true));
    settle(&mut rt);
    send_key(&mut rt, Key::Enter, Mods::default());
    assert_eq!(rt.state.mode, Mode::Source, "Enter on mode-source switches to Source mode");

    let _ = std::fs::remove_dir_all(&dir);
}

/// Kanban composite Tab-through:
/// Top bar -> Kanban header (Right/Left unfold/fold preamble) -> Unfolded columns (arrows stay
/// strictly inside unfolded columns) -> Folded columns dock (Left/Right across folded tiles,
/// Enter unfolds) -> Outline -> cycles back to `toggle-left`.
#[test]
fn tab_through_kanban_header_columns_folded_and_outline() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("quire-tab-kanban-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let board_md = "\
---
kanban-plugin: board
---

# Sprint Board

Sprint scope notes that fold and unfold.

## Todo

- [ ] First task
- [ ] Second task

## Doing

- [ ] Active task

## Done

- [x] Finished task
";
    let mut rt = vault(&dir, &[("board.md", board_md)], crate::watch::EVERY);
    let done_id = {
        let mut id = 0u64;
        rt.update_if(|s, tx| {
            crate::commands::show(Mode::Board)(s, tx);
            s.persist.left_open = true;
            s.persist.right_open = true;
            let (t, model) = s.board_model();
            id = model.columns[2].key_id(&t);
            true
        });
        settle(&mut rt);
        id
    };
    // Fold the third column ("Done") into the bottom folded dock.
    rt.update(|s, tx| s.board_toggle_fold_column(done_id, tx));
    settle(&mut rt);

    // Focus the topbar actions group and Tab into Kanban.
    rt.update(|_, tx| tx.focus("toggle-right", true));
    settle(&mut rt);

    // 1. Kanban header stop (`board-title-fold`): Right unfolds, Left folds.
    send_key(&mut rt, Key::Tab, Mods::default());
    assert_eq!(focused(&rt).as_deref(), Some("board-title-fold"), "Tab enters Kanban header");
    send_key(&mut rt, Key::Right, Mods::default());
    let mut expanded = false;
    rt.update_if(|s, _| {
        expanded = s.board_header_expanded();
        false
    });
    assert!(expanded, "Right arrow on Kanban header unfolds preamble");
    send_key(&mut rt, Key::Left, Mods::default());
    rt.update_if(|s, _| {
        expanded = s.board_header_expanded();
        false
    });
    assert!(!expanded, "Left arrow on Kanban header folds preamble");

    // 2. Unfolded columns stop (`board-columns`): Down arrows stay strictly inside unfolded columns.
    send_key(&mut rt, Key::Tab, Mods::default());
    assert_eq!(focused(&rt).as_deref(), Some("board-columns"), "Tab enters unfolded Kanban columns");
    for _ in 0..5 {
        send_key(&mut rt, Key::Down, Mods::default());
    }
    let mut sel_is_folded = false;
    rt.update_if(|s, _| {
        sel_is_folded = s.board_selected().is_some_and(|id| s.board_is_col_folded(id));
        false
    });
    assert!(!sel_is_folded, "Down arrow inside board-columns stays in unfolded columns");

    // 3. Folded columns dock stop (`board-folded`): selects the folded column tile.
    send_key(&mut rt, Key::Tab, Mods::default());
    assert_eq!(focused(&rt).as_deref(), Some("board-folded"), "Tab enters folded columns dock");
    rt.update_if(|s, _| {
        sel_is_folded = s.board_selected() == Some(done_id);
        false
    });
    assert!(sel_is_folded, "board-folded selects the folded column tile");

    // 4. Outline Contents stop, then wrap to `toggle-left`.
    send_key(&mut rt, Key::Tab, Mods::default());
    assert!(focused(&rt).is_some_and(|k| k.starts_with("ol-")), "Tab moves from folded dock into Outline");
    send_key(&mut rt, Key::Tab, Mods::default());
    assert_eq!(focused(&rt).as_deref(), Some("toggle-left"), "Tab wraps back to sidebar toggle");

    let _ = std::fs::remove_dir_all(&dir);
}

/// Map and Source modes keep their special Tab behavior untouched.
#[test]
fn tab_in_map_and_source_stays_special() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("quire-tab-special-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut rt = vault(&dir, &[("source.md", "- item\n"), ("map.md", "# Root\n\n## Child\n")], crate::watch::EVERY);
    rt.on_key = Some(crate::keys::on_key);

    // Source mode: Tab indents/inserts inside editor rather than jumping focus away.
    rt.update(|s, tx| {
        s.open_file("source.md", None, tx);
        crate::commands::show(Mode::Source)(s, tx);
        s.cur_edit().set_selection(0, 0);
        s.focus_editor(tx);
    });
    settle(&mut rt);
    send_key(&mut rt, Key::Tab, Mods::default());
    assert_eq!(focused(&rt).as_deref(), Some("editor"), "Tab keeps focus in Source editor");

    // Map mode: Tab adds a child node and enters inline editing.
    rt.update(|s, tx| {
        s.open_file("map.md", None, tx);
        crate::commands::show(Mode::Map)(s, tx);
        s.keys_to_note(tx);
    });
    settle(&mut rt);
    let before_focus = focused(&rt);
    let (before_nodes, editable) = {
        let mut out = (0, false);
        rt.update_if(|s, _| {
            out = (s.map_tree().nodes.len(), s.map_editable());
            false
        });
        out
    };
    send_key(&mut rt, Key::Tab, Mods::default());
    let after_focus = focused(&rt);
    let editing = {
        let mut e = false;
        rt.update_if(|s, _| {
            e = s.map_editing().is_some();
            false
        });
        e
    };
    assert!(
        editing,
        "Tab in Map opens inline editor (before_focus={before_focus:?}, after_focus={after_focus:?}, editable={editable}, before_nodes={before_nodes})"
    );
    for ch in ["N", "e", "w"] {
        send_key(&mut rt, Key::Text(ch.into()), Mods::default());
    }
    send_key(&mut rt, Key::Enter, Mods::default());
    let after_nodes = {
        let mut n = 0;
        rt.update_if(|s, _| {
            n = s.map_tree().nodes.len();
            false
        });
        n
    };
    assert!(after_nodes > before_nodes, "Enter commits the new child node in Map ({before_nodes} -> {after_nodes})");

    let _ = std::fs::remove_dir_all(&dir);
}

/// Topbar `+`, sidebar toggle, and sidebar footer buttons share identical `IconButtonSize::Bar`
/// (`24 × 24`) geometry, and `foot-trash` omits any numeric count badge even when trash is non-empty.
#[test]
fn topbar_plus_and_footer_buttons_are_uniform_and_trash_has_no_count() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("quire-uniform-btns-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut rt = vault(&dir, &[("a.md", "# A\n"), ("b.md", "# B\n")], crate::watch::EVERY);
    // Delete a note so `.trash/` is non-empty.
    rt.update(|s, _| s.delete_path("b.md"));
    settle(&mut rt);

    let toggle = rect(&rt, "toggle-left");
    let plus = rect(&rt, "new-note");
    let tags = rect(&rt, "foot-tags");
    let trash = rect(&rt, "foot-trash");
    let settings = rect(&rt, "foot-settings");
    for (name, r) in [
        ("toggle-left", toggle),
        ("new-note", plus),
        ("foot-tags", tags),
        ("foot-trash", trash),
        ("foot-settings", settings),
    ] {
        assert_eq!((r[2], r[3]), (24.0, 24.0), "{name} should be 24×24 IconButtonSize::Bar, got {r:?}");
    }
    let trash_texts: Vec<String> = rt
        .elements()
        .into_iter()
        .filter(|e| e.path.contains("/foot-trash/") && !e.exiting)
        .filter_map(|e| e.text)
        .collect();
    assert!(trash_texts.is_empty(), "foot-trash must not render a count badge: {trash_texts:?}");

    let _ = std::fs::remove_dir_all(&dir);
}
