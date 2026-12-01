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

/// Double-clicking an open Kanban column header opens the whole column's preview miniwindow
/// (`card-sheet-preview`, `is_col = true`, `!editing`, `pick.lines == col.span`), matching
/// double-clicking a folded column, in both normal and swimlane layouts.
#[test]
fn board_column_header_double_click_opens_whole_column_preview_miniwindow() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("quire-col-dblclick-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let board_md = "\
---
kanban-plugin: board
---

# Sprint

## Todo

- [ ] First task #ui
- [ ] Second task #ux

## Done

- [x] Shipped #ui
";
    let mut rt = vault(&dir, &[("board.md", board_md)], crate::watch::EVERY);
    rt.on_key = Some(crate::keys::on_key);
    let (todo_id, todo_span) = {
        let mut out = (0u64, 0..0);
        rt.update_if(|s, tx| {
            crate::commands::show(Mode::Board)(s, tx);
            s.persist.left_open = false;
            s.persist.right_open = false;
            let (t, model) = s.board_model();
            let h = model.columns[0].heading;
            out = (t.nodes[h].id, t.nodes[h].span.clone());
            true
        });
        settle(&mut rt);
        out
    };

    for swimlanes in [false, true] {
        rt.update(|s, tx| {
            if s.board_swimlanes() != swimlanes {
                s.board_toggle_swimlanes(tx);
            }
        });
        settle(&mut rt);

        let head_key = format!("board-head:{todo_id}");
        let r = rect(&rt, &head_key);
        let (x, y) = (r[0] + r[2] * 0.3, r[1] + r[3] * 0.5);
        // Double-click the open column header.
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(DT);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        settle(&mut rt);

        assert!(
            rt.state.layer_is(crate::layer::Kind::Sheet),
            "double-clicking open column header (swimlanes={swimlanes}) must open mini window"
        );
        let (editing, lines, orig) = {
            let mut info = (true, 0..0, String::new());
            rt.update_if(|s, _| {
                if let Some(sh) = s.sheet() {
                    info = (sh.card.map_or(true, |c| c.editing), sh.pick.lines.clone(), sh.orig.clone());
                }
                false
            });
            info
        };
        assert!(!editing, "column header double-click opens Preview mode, not Edit (swimlanes={swimlanes})");
        assert_eq!(lines, todo_span, "column preview covers the entire column span (swimlanes={swimlanes})");
        assert!(orig.contains("First task") && orig.contains("Second task"), "column preview includes all column cards: {orig:?}");
        assert!(
            rt.elements().iter().any(|e| !e.exiting && e.key.as_deref() == Some("card-sheet-preview")),
            "card-sheet-preview is rendered (swimlanes={swimlanes})"
        );
        assert!(
            rt.elements().iter().any(|e| !e.exiting && e.text.as_deref().is_some_and(|t| t.contains("First task"))),
            "column preview renders card content (swimlanes={swimlanes})"
        );

        // Esc closes the preview cleanly.
        send_key(&mut rt, Key::Escape, Mods::default());
        assert!(!rt.state.layer_is(crate::layer::Kind::Sheet), "Esc closes column preview");
    }

    let _ = std::fs::remove_dir_all(&dir);
}

/// Tabbable minibars (`sheet-actions`, `lightbox-actions`, `map-zoom-hud`, `zen-actions`) share
/// the big top bar's composite toolbar spec: one Tab stop for the bar, Left/Right arrows move
/// across buttons without activating them, and Enter activates the focused button.
#[test]
fn minibars_support_arrow_navigation_matching_topbar_when_tabbed_into() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("quire-minibar-arrows-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let board_md = "\
---
kanban-plugin: board
---

# Board

## Todo

- [ ] Card with details

  Notes inside card.
";
    let map_md = "# Map\n\n![one](attachments/a.png) ![two](attachments/b.png)\n";
    let mut rt = vault(&dir, &[("board.md", board_md), ("map.md", map_md)], crate::watch::EVERY);
    rt.on_key = Some(crate::keys::on_key);

    // 1. Kanban column/card Preview MiniCard (`sheet-actions`: card-sheet-edit <-> sheet-btn-cancel).
    let todo_id = {
        let mut id = 0u64;
        rt.update_if(|s, tx| {
            crate::commands::show(Mode::Board)(s, tx);
            let (t, model) = s.board_model();
            id = model.columns[0].key_id(&t);
            s.board_open_column(id, false, tx);
            true
        });
        settle(&mut rt);
        id
    };
    let _ = todo_id;
    // In column preview, Tab visits the task checkbox (`marker`) in the preview body, then enters `sheet-actions`.
    send_key(&mut rt, Key::Tab, Mods::default());
    if focused(&rt).as_deref() == Some("marker") {
        send_key(&mut rt, Key::Tab, Mods::default());
    }
    assert_eq!(focused(&rt).as_deref(), Some("card-sheet-edit"), "Tab in column preview enters sheet-actions minibar");
    let bar_op = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("sheet-actions")).unwrap().opacity;
    assert!(bar_op > 0.99, "sheet-actions reveals when focused via Tab (opacity={bar_op})");
    send_key(&mut rt, Key::Right, Mods::default());
    assert_eq!(focused(&rt).as_deref(), Some("sheet-btn-cancel"), "Right arrow moves inside sheet-actions");
    assert!(rt.state.layer_is(crate::layer::Kind::Sheet), "Right arrow onto Close must not close the mini window");
    send_key(&mut rt, Key::Left, Mods::default());
    assert_eq!(focused(&rt).as_deref(), Some("card-sheet-edit"), "Left arrow moves back inside sheet-actions");
    // Enter on card-sheet-edit activates Edit mode.
    send_key(&mut rt, Key::Enter, Mods::default());
    assert!(
        rt.elements().iter().any(|e| !e.exiting && e.key.as_deref() == Some("card-sheet-editor")),
        "Enter on focused card-sheet-edit enters Edit mode"
    );
    send_key(&mut rt, Key::Escape, Mods::default());
    send_key(&mut rt, Key::Escape, Mods::default());
    assert!(!rt.state.layer_is(crate::layer::Kind::Sheet));

    // 2. Keyboard Help MiniCard (`sheet-actions`: help-customize <-> help-close).
    rt.update(|s, tx| s.toggle_help(tx));
    settle(&mut rt);
    rt.update(|_, tx| tx.focus("help-customize", true));
    settle(&mut rt);
    assert_eq!(focused(&rt).as_deref(), Some("help-customize"));
    send_key(&mut rt, Key::Right, Mods::default());
    assert_eq!(focused(&rt).as_deref(), Some("help-close"), "Right arrow moves inside Help minibar");
    send_key(&mut rt, Key::Left, Mods::default());
    assert_eq!(focused(&rt).as_deref(), Some("help-customize"), "Left arrow moves back inside Help minibar");
    send_key(&mut rt, Key::Right, Mods::default());
    send_key(&mut rt, Key::Enter, Mods::default());
    assert!(!rt.state.layer_is(crate::layer::Kind::Help), "Enter on help-close closes Help");

    // 3. Map Lightbox MiniCard (`lightbox-actions`: prev -> next -> open -> edit -> close).
    rt.update(|s, tx| {
        s.open_file("map.md", None, tx);
        crate::commands::show(Mode::Map)(s, tx);
        let t = s.map_tree();
        let gallery = t.nodes.iter().position(|n| matches!(n.kind, crate::map::NodeKind::Block(_))).expect("gallery node");
        assert!(s.open_lightbox(gallery, 0, tx), "open lightbox on gallery node");
    });
    settle(&mut rt);
    // Focus lightbox-prev via Tab (first stop in lightbox).
    send_key(&mut rt, Key::Tab, Mods::default());
    assert_eq!(focused(&rt).as_deref(), Some("lightbox-prev"), "Tab enters lightbox-actions minibar");
    for expected in ["lightbox-next", "lightbox-open", "lightbox-edit", "lightbox-close"] {
        send_key(&mut rt, Key::Right, Mods::default());
        assert_eq!(focused(&rt).as_deref(), Some(expected), "Right arrow moves to {expected} in lightbox-actions");
    }
    // Verify stepping arrows inside the minibar did NOT advance the image index.
    let lb_idx = {
        let mut idx = 99usize;
        rt.update_if(|s, _| {
            if let Some(crate::layer::Layer::Lightbox(lb)) = s.layer() {
                idx = lb.index;
            }
            false
        });
        idx
    };
    assert_eq!(lb_idx, 0, "arrow navigation inside lightbox-actions must not step images");
    send_key(&mut rt, Key::Left, Mods::default());
    assert_eq!(focused(&rt).as_deref(), Some("lightbox-edit"), "Left arrow moves back in lightbox-actions");
    send_key(&mut rt, Key::Escape, Mods::default());

    // 4. Map Zoom HUD (`map-zoom-hud`: zoom-out -> zoom-pct -> zoom-in -> zoom-reset -> zoom-fit).
    rt.update(|_, tx| tx.focus("zoom-out", true));
    settle(&mut rt);
    assert_eq!(focused(&rt).as_deref(), Some("zoom-out"));
    let zoom_before = rt.state.map_target_zoom();
    for expected in ["zoom-pct", "zoom-in", "zoom-reset", "zoom-fit"] {
        send_key(&mut rt, Key::Right, Mods::default());
        assert_eq!(focused(&rt).as_deref(), Some(expected), "Right arrow moves to {expected} in map-zoom-hud");
        assert!((rt.state.map_target_zoom() - zoom_before).abs() < 1e-4, "arrow in zoom HUD must not zoom");
    }
    send_key(&mut rt, Key::Left, Mods::default());
    assert_eq!(focused(&rt).as_deref(), Some("zoom-reset"), "Left arrow moves back in map-zoom-hud");
    // Tab leaves the entire map-zoom-hud in ONE step (does not visit zoom-fit).
    send_key(&mut rt, Key::Tab, Mods::default());
    assert_ne!(focused(&rt).as_deref(), Some("zoom-fit"), "Tab leaves map-zoom-hud as a single composite stop");

    // 5. Zen mode floating bar (`zen-actions`): Left/Right navigate without switching mode.
    rt.update(|s, tx| {
        crate::commands::show(Mode::Preview)(s, tx);
        s.toggle_focus(tx);
    });
    settle(&mut rt);
    rt.update(|_, tx| tx.focus("copy-all", true));
    settle(&mut rt);
    assert_eq!(focused(&rt).as_deref(), Some("copy-all"));
    for expected in ["wide", "mode-source", "mode-preview", "mode-map"] {
        send_key(&mut rt, Key::Right, Mods::default());
        assert_eq!(focused(&rt).as_deref(), Some(expected), "Right arrow steps inside zen-actions to {expected}");
        assert_eq!(rt.state.mode, Mode::Preview, "arrow in zen-actions must not switch mode");
    }

    let _ = std::fs::remove_dir_all(&dir);
}

/// Pasting an image works in the Kanban card mini editor (pasting inside the card, not at byte 0),
/// in the new-task mini editor, in card preview & directly on the board, in Preview & Map edit
/// sheets, in Preview mode with YAML front matter, and is refused on locked notes.
#[test]
fn image_pasting_works_in_kanban_mini_editor_and_all_other_modes() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("quire-img-paste-all-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let png = include_bytes!("../../tests/cases/map/fixtures/small.png");

    let board_md = "\
---
kanban-plugin: board
---

# Sprint

## Todo

- [ ] First task
- [ ] Second task

## Done

- [x] Done task
";
    let preview_md = "\
---
title: Notes
---

# Heading

First paragraph.

Second paragraph.
";
    let map_md = "# Root\n\n## Branch\n\n- Leaf item\n";
    let source_md = "- [ ] Indented task\n  ";
    let mut rt = vault(
        &dir,
        &[
            ("board.md", board_md),
            ("preview.md", preview_md),
            ("map.md", map_md),
            ("source.md", source_md),
        ],
        crate::watch::EVERY,
    );
    rt.on_key = Some(crate::keys::on_key);

    // 1. Kanban Card Mini Edit Window: paste PNG inserts indented inside sheet-editor, NOT at top of file.
    let (card_id, col_id) = {
        let mut out = (0u64, 0u64);
        rt.update_if(|s, tx| {
            s.open_file("board.md", None, tx);
            crate::commands::show(Mode::Board)(s, tx);
            let (t, model) = s.board_model();
            out = (t.nodes[model.columns[0].cards[0].node].id, model.columns[0].key_id(&t));
            s.board_open_card(out.0, true, tx);
            true
        });
        settle(&mut rt);
        out
    };
    let mut pasted = false;
    rt.update(|s, tx| {
        pasted = s.paste_image(png, tx);
    });
    settle(&mut rt);
    assert!(pasted, "paste_image succeeds in Kanban card mini edit window");
    // Underlying note must NOT have been mutated before Save (so Save won't conflict!).
    assert_eq!(rt.state.active_text(), board_md, "underlying note untouched until mini-editor saves");
    let sheet_txt = rt.state.sheet().map(|sh| sh.edit.text.clone()).unwrap_or_default();
    assert!(
        sheet_txt.starts_with("- [ ] First task\n\n  ![Pasted image "),
        "image pasted indented inside card body in sheet editor, got: {sheet_txt:?}"
    );
    // Saving must succeed with zero conflict, keep YAML frontmatter intact at top, and render image inside card body.
    rt.update(|s, tx| s.sheet_save(tx));
    settle(&mut rt);
    assert!(!rt.state.layer_is(crate::layer::Kind::Sheet), "sheet_save closes direct edit sheet without conflict");
    assert_eq!(rt.state.mode, Mode::Board, "YAML frontmatter stayed intact so note remains in Board mode");
    let after_card_save = rt.state.active_text().to_string();
    assert!(after_card_save.starts_with("---\nkanban-plugin: board\n---"), "frontmatter untouched at top: {after_card_save:?}");
    assert!(
        after_card_save.contains("- [ ] First task\n\n  ![Pasted image "),
        "saved note has image inside First task card: {after_card_save:?}"
    );
    let has_body_img = {
        let doc = rt.state.doc();
        let t = rt.state.map_tree();
        let ni = t.nodes.iter().position(|n| n.label == "First task").unwrap();
        let body = crate::blocks::item_content_blocks(&doc.blocks, t.nodes[ni].own.start).unwrap_or(&[]);
        !body.is_empty()
    };
    assert!(has_body_img, "First task card's item_content_blocks includes the pasted image");

    // 2. Kanban New Task Mini Edit Window: paste PNG goes into the new task editor.
    rt.update(|s, tx| s.board_new_card(col_id, tx));
    settle(&mut rt);
    rt.update(|s, tx| {
        s.target_edit().paste("New task with image");
        assert!(s.paste_image(png, tx));
        s.sheet_save(tx);
    });
    settle(&mut rt);
    assert!(
        rt.state.active_text().contains("- [ ] New task with image\n\n  ![Pasted image "),
        "new task saved with pasted image inside it: {:?}",
        rt.state.active_text()
    );

    // 3. Kanban Card Preview Mini Window (`card.editing == false`): paste PNG attaches directly to that card and refreshes preview.
    rt.update(|s, tx| {
        let (t, model) = s.board_model();
        let second_id = t.nodes[model.columns[0].cards[1].node].id;
        s.board_open_card(second_id, false, tx);
    });
    settle(&mut rt);
    rt.update(|s, tx| {
        assert!(s.paste_image(png, tx));
    });
    settle(&mut rt);
    assert!(
        rt.state.active_text().contains("- [ ] Second task\n\n  ![Pasted image "),
        "pasting in card preview attaches image inside Second task: {:?}",
        rt.state.active_text()
    );
    assert!(
        rt.state.sheet().is_some_and(|sh| sh.orig.contains("![Pasted image ")),
        "open card preview sheet refreshes to include pasted image"
    );
    rt.update(|s, tx| s.close_layer(tx));
    settle(&mut rt);
    let _ = card_id;

    // 4. Preview Edit Sheet: paste PNG goes into the edited block, not byte 0.
    rt.update(|s, tx| {
        s.open_file("preview.md", None, tx);
        crate::commands::show(Mode::Preview)(s, tx);
        let doc = s.doc();
        let second_para = doc.blocks.iter().find(|b| b.lines.start >= 7).unwrap().lines.start;
        s.open_sheet_at(Some(second_para), crate::sheet::Scope::Block, tx);
    });
    settle(&mut rt);
    rt.update(|s, tx| {
        let len = s.target_edit().text.len();
        s.target_edit().set_selection(len, len);
        assert!(s.paste_image(png, tx));
    });
    settle(&mut rt);
    assert_eq!(rt.state.active_text(), preview_md, "preview note untouched before edit sheet saves");
    rt.update(|s, tx| s.sheet_save(tx));
    settle(&mut rt);
    let after_prev_sheet = rt.state.active_text().to_string();
    assert!(after_prev_sheet.starts_with("---\ntitle: Notes\n---"), "preview frontmatter intact: {after_prev_sheet:?}");
    assert!(
        after_prev_sheet.contains("Second paragraph.\n![Pasted image "),
        "image pasted inside Second paragraph block: {after_prev_sheet:?}"
    );

    // 5. Preview mode directly (no sheet) with YAML front matter and caret at 0: never corrupts frontmatter.
    rt.update(|s, tx| {
        s.cur_edit().set_selection(0, 0);
        assert!(s.paste_image(png, tx));
    });
    settle(&mut rt);
    assert!(
        rt.state.active_text().starts_with("---\ntitle: Notes\n---\n"),
        "Preview image insert skips past YAML frontmatter: {:?}",
        rt.state.active_text()
    );

    // 6. Map Edit Sheet: paste PNG goes into sheet-editor, NOT behind the sheet into map_insert_images.
    rt.update(|s, tx| {
        s.open_file("map.md", None, tx);
        crate::commands::show(Mode::Map)(s, tx);
        s.open_sheet_lines(4..5, crate::sheet::Scope::Block, tx);
    });
    settle(&mut rt);
    rt.update(|s, tx| {
        let len = s.target_edit().text.len();
        s.target_edit().set_selection(len, len);
        assert!(s.paste_image(png, tx));
    });
    settle(&mut rt);
    assert_eq!(rt.state.active_text(), map_md, "map note untouched until Map edit sheet saves");
    rt.update(|s, tx| s.sheet_save(tx));
    settle(&mut rt);
    assert!(
        !rt.state.layer_is(crate::layer::Kind::Sheet),
        "Map edit sheet saves cleanly with no conflict"
    );
    assert!(
        rt.state.active_text().contains("- Leaf item\n![Pasted image "),
        "Map edit sheet saved pasted image into Leaf item: {:?}",
        rt.state.active_text()
    );

    // 7. Source mode on an indented line keeps indentation.
    rt.update(|s, tx| {
        s.open_file("source.md", None, tx);
        crate::commands::show(Mode::Source)(s, tx);
        let len = s.cur_edit().text.len();
        s.cur_edit().set_selection(len, len);
        assert!(s.paste_image(png, tx));
    });
    settle(&mut rt);
    assert!(
        rt.state.active_text().starts_with("- [ ] Indented task\n  ![Pasted image "),
        "Source mode preserves indentation on blank indented line: {:?}",
        rt.state.active_text()
    );

    let _ = std::fs::remove_dir_all(&dir);
}
