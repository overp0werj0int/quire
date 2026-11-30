use crate::app::Mode;
use rune::{Env, Key, KeyEvent, Mods, Runtime};

const DT: f64 = 1.0 / 60.0;

/// WR-77: Esc in the editor closes what is open first, one thing per press, then exits
/// Source mode to Preview while keeping zen mode active; a subsequent Esc in Preview leaves
/// zen mode, and Esc in Preview outside zen stays in Preview (one-way Esc).
#[test]
fn wr_77_esc_in_the_editor_goes_to_the_preview() {
    let _env = crate::scroll_tests::ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("quire-escape-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    // SAFETY: the ENV lock keeps other tests that read these variables out.
    unsafe {
        std::env::set_var("HOME", &dir);
        std::env::set_var("XDG_CONFIG_HOME", dir.join("cfg"));
        std::env::set_var("XDG_DATA_HOME", dir.join("data"));
    }
    let mut rt = Runtime::new(crate::app::init(), crate::ui::view, (1280.0, 800.0), Env { system_dark: false, scale: 1.0 });
    rt.on_key = Some(crate::keys::on_key);
    rt.frame(DT);
    rt.update(|s, tx| {
        s.mode = Mode::Source;
        s.focus = true;
        s.focus_editor(tx);
    });
    let esc = |rt: &mut Runtime<crate::app::App>| {
        rt.key(KeyEvent { key: Key::Escape, mods: Mods::default() });
        for _ in 0..3 {
            rt.frame(DT);
        }
        let mut seen = (Mode::Source, false, false);
        rt.update_if(|s, _| {
            seen = (s.mode, s.focus, s.menu().is_some_and(|m| matches!(m.of, crate::layer::MenuOf::Edit(_))));
            false
        });
        seen
    };
    for _ in 0..3 {
        rt.frame(DT);
    }
    let ([x, y, _, _], _) = rt.presented("editor").expect("the editor");
    rt.secondary_down(x + 2.0, y + 8.0);
    rt.secondary_up(x + 2.0, y + 8.0);
    for _ in 0..3 {
        rt.frame(DT);
    }
    let mut open = false;
    rt.update_if(|s, _| {
        open = s.menu().is_some_and(|m| matches!(m.of, crate::layer::MenuOf::Edit(_)));
        false
    });
    assert!(open, "the right-click opened the editor's menu");
    assert_eq!(esc(&mut rt), (Mode::Source, true, false), "Esc closes the editor's menu and stays in Source + zen");
    assert_eq!(esc(&mut rt), (Mode::Preview, true, false), "next Esc exits Source mode into Preview, keeping zen mode");
    assert_eq!(esc(&mut rt), (Mode::Preview, false, false), "next Esc in Preview leaves zen mode");
    assert_eq!(esc(&mut rt), (Mode::Preview, false, false), "and Esc in Preview outside zen stays in Preview");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Floating icon mini-bars on Preview and Edit Sheet, heading `#` size and clickable folding
/// without left-gutter circles, and equidistant edit-sheet corner paddings.
#[test]
fn batch_floating_bars_heading_fold_and_sheet_padding() {
    let _env = crate::scroll_tests::ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("quire-batch-ui-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    // SAFETY: the ENV lock keeps other tests that read these variables out.
    unsafe {
        std::env::set_var("HOME", &dir);
        std::env::set_var("XDG_CONFIG_HOME", dir.join("cfg"));
        std::env::set_var("XDG_DATA_HOME", dir.join("data"));
    }
    let md = "# Top Heading\n\nIntro paragraph.\n\n## Sub Heading\n\n```rust\nfn hi() {}\n```\n\n### Leaf Heading\n";
    let mut rt = Runtime::new(crate::app::init(), crate::ui::view, (1280.0, 800.0), Env { system_dark: false, scale: 1.0 });
    rt.on_key = Some(crate::keys::on_key);
    rt.frame(DT);
    rt.update(|s, _| {
        s.mode = Mode::Preview;
        let a = s.active.clone().unwrap();
        s.set_text(&a, md.into());
    });
    for _ in 0..20 {
        rt.frame(DT);
    }
    let all = rt.elements();
    // No left-gutter fold circle exists while headings are unfolded.
    assert!(all.iter().all(|e| !e.key.as_deref().is_some_and(|k| k.starts_with("page-fold:"))), "no fold circles while unfolded");
    // Heading `#` indicators scale with their heading level (H1 > H2 > H3).
    let mut anchors: Vec<[f32; 4]> = all.iter().filter(|e| e.key.as_deref() == Some("anchor")).map(|e| e.rect).collect();
    anchors.sort_by(|a, b| a[1].total_cmp(&b[1]));
    assert_eq!(anchors.len(), 3, "three heading anchors: {anchors:?}");
    assert!(anchors[0][3] > anchors[1][3] && anchors[1][3] > anchors[2][3], "H1 > H2 > H3 anchor height: {anchors:?}");
    // Preview code block groups Edit and Copy into one 28 pt floating mini-bar (same scale as map-zoom-hud).
    let code_bar = all.iter().find(|e| e.key.as_deref() == Some("code-actions")).expect("code-actions mini-bar");
    assert!((code_bar.rect[3] - 28.0).abs() < 0.5 && (code_bar.rect[3] - crate::ui::components::MINI_BAR_H).abs() < 0.5, "code mini-bar height: {:?}", code_bar.rect);
    let copy_btn = all.iter().find(|e| e.key.as_deref() == Some("copy")).expect("copy button");
    let code_edit = all.iter().find(|e| e.key.as_deref() == Some("block-edit:6")).expect("code edit button");
    assert!((copy_btn.rect[2] - 24.0).abs() < 0.5 && (copy_btn.rect[3] - 24.0).abs() < 0.5, "copy icon button 24x24: {:?}", copy_btn.rect);
    assert!((code_edit.rect[2] - 24.0).abs() < 0.5 && (code_edit.rect[3] - 24.0).abs() < 0.5, "edit icon button 24x24: {:?}", code_edit.rect);
    assert!(code_edit.rect[0] >= code_bar.rect[0] - 0.5 && copy_btn.rect[0] + copy_btn.rect[2] <= code_bar.rect[0] + code_bar.rect[2] + 0.5, "Edit and Copy share code-actions pill");
    // Moving onto `#` keeps `#` fully opaque (> 400 ms after hover) and clicking folds the section.
    let h2_a = anchors[1];
    let h2_edit = all.iter().find(|e| e.key.as_deref() == Some("block-actions:4")).expect("H2 right edit mini-bar").rect;
    rt.pointer_move(h2_edit[0] + h2_edit[2] / 2.0, h2_edit[1] + h2_edit[3] / 2.0);
    for _ in 0..25 {
        rt.frame(DT);
    }
    let edit_op = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("block-actions:4")).unwrap().opacity;
    assert!(edit_op > 0.99, "right-margin edit pill stays visible while hovered: {edit_op}");
    rt.pointer_move(h2_a[0] + 4.0, h2_a[1] + h2_a[3] / 2.0);
    for _ in 0..25 {
        rt.frame(DT);
    }
    let anchor_op = rt.elements().into_iter().filter(|e| e.key.as_deref() == Some("anchor")).find(|e| (e.rect[1] - h2_a[1]).abs() < 1.0).unwrap().opacity;
    assert!(anchor_op > 0.99, "heading # stays visible while pointer is in clicking zone: {anchor_op}");
    rt.pointer_down(h2_a[0] + 4.0, h2_a[1] + h2_a[3] / 2.0);
    rt.pointer_up(h2_a[0] + 4.0, h2_a[1] + h2_a[3] / 2.0);
    for _ in 0..5 {
        rt.frame(DT);
    }
    let folded_all = rt.elements();
    let pill = folded_all.iter().find(|e| !e.exiting && e.key.as_deref().is_some_and(|k| k.starts_with("page-fold:"))).expect("+N fold badge after clicking #");
    assert!(pill.opacity > 0.99, "+N badge visible at rest: {}", pill.opacity);
    let live_copy: Vec<_> = folded_all.iter().filter(|e| !e.exiting && e.key.as_deref() == Some("copy")).map(|e| (e.rect, e.opacity)).collect();
    assert!(live_copy.is_empty(), "folded code block is hidden, got: {live_copy:?}");
    // Clicking `+N` unfolds the section again.
    let (px, py) = (pill.rect[0] + pill.rect[2] / 2.0, pill.rect[1] + pill.rect[3] / 2.0);
    rt.pointer_down(px, py);
    rt.pointer_up(px, py);
    for _ in 0..5 {
        rt.frame(DT);
    }
    assert!(rt.elements().iter().any(|e| !e.exiting && e.key.as_deref() == Some("copy")), "code block restored on unfold");
    // Open Edit Sheet: verify dedicated header/body/footer, generous body vertical padding,
    // and top-right corner hover zone (body hover keeps sheet-actions hidden).
    rt.update(|s, tx| s.open_sheet_at(Some(0), crate::sheet::Scope::Block, tx));
    for _ in 0..10 {
        rt.frame(DT);
    }
    let sh_els = rt.elements();
    let pop = sh_els.iter().find(|e| e.key.as_deref() == Some("sheet-pop")).expect("sheet-pop").rect;
    let header = sh_els.iter().find(|e| e.key.as_deref() == Some("sheet-header")).expect("sheet-header").rect;
    let body = sh_els.iter().find(|e| e.key.as_deref() == Some("sheet-body")).expect("sheet-body").rect;
    let editor = sh_els.iter().find(|e| e.key.as_deref() == Some("sheet-scroll")).expect("sheet-scroll").rect;
    let footer = sh_els.iter().find(|e| e.key.as_deref() == Some("sheet-footer")).expect("sheet-footer").rect;
    assert!((header[3] - 48.0).abs() < 1.0, "sheet-header is 48 pt: {header:?}");
    assert!(body[1] >= header[1] + header[3] - 0.5 && footer[1] >= body[1] + body[3] - 0.5, "header -> body -> footer stack cleanly");
    assert!(editor[1] - body[1] >= 23.5, "sheet-body has generous 24 pt top padding: body={body:?}, editor={editor:?}");
    assert!((footer[3] - 44.0).abs() < 1.0, "sheet-footer is 44 pt: {footer:?}");
    let sh_bar = sh_els.iter().find(|e| e.key.as_deref() == Some("sheet-actions")).expect("sheet-actions mini-bar");
    assert!((sh_bar.rect[3] - 28.0).abs() < 0.5, "sheet-actions matches 28 pt zoom HUD scale: {:?}", sh_bar.rect);
    assert!(sh_bar.opacity < 0.05, "sheet-actions hidden until hover: {}", sh_bar.opacity);
    assert!(sh_bar.rect[1] < pop[1] + 48.0 && sh_bar.rect[0] > pop[0] + pop[2] / 2.0, "sheet-actions sits top-right in header: {:?} in {pop:?}", sh_bar.rect);
    // Hovering the body/card away from header/footer must keep sheet-actions hidden.
    rt.pointer_move(body[0] + 40.0, body[1] + 40.0);
    for _ in 0..20 {
        rt.frame(DT);
    }
    let sh_bar_body = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("sheet-actions")).expect("sheet-actions on body hover");
    assert!(sh_bar_body.opacity < 0.05, "sheet-actions stays hidden on body hover: {}", sh_bar_body.opacity);
    // Hovering anywhere in the header (even far left) reveals sheet-actions, with × rightmost.
    rt.pointer_move(header[0] + 24.0, header[1] + header[3] / 2.0);
    for _ in 0..25 {
        rt.frame(DT);
    }
    let els_h = rt.elements();
    let sh_bar_head = els_h.iter().find(|e| e.key.as_deref() == Some("sheet-actions")).expect("sheet-actions on header hover");
    assert!(sh_bar_head.opacity > 0.99, "sheet-actions shows on header hover: {}", sh_bar_head.opacity);
    let save_r = els_h.iter().find(|e| e.key.as_deref() == Some("sheet-btn-save")).expect("sheet-btn-save").rect;
    let cancel_r = els_h.iter().find(|e| e.key.as_deref() == Some("sheet-btn-cancel")).expect("sheet-btn-cancel").rect;
    assert!(save_r[0] < cancel_r[0], "Save ✓ sits left of Close/Cancel ×: save={save_r:?}, cancel={cancel_r:?}");
    // Moving back to body hides it again; hovering anywhere in the footer reveals it again.
    rt.pointer_move(body[0] + 40.0, body[1] + 40.0);
    for _ in 0..25 {
        rt.frame(DT);
    }
    assert!(
        rt.elements().into_iter().find(|e| e.key.as_deref() == Some("sheet-actions")).unwrap().opacity < 0.05,
        "sheet-actions hides again on body hover"
    );
    rt.pointer_move(footer[0] + 24.0, footer[1] + footer[3] / 2.0);
    for _ in 0..25 {
        rt.frame(DT);
    }
    let sh_bar_foot = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("sheet-actions")).expect("sheet-actions on footer hover");
    assert!(sh_bar_foot.opacity > 0.99, "sheet-actions shows on footer hover: {}", sh_bar_foot.opacity);
    let _ = std::fs::remove_dir_all(&dir);
}

/// MiniCard consistency across Kanban card preview/edit and Map lightbox, Esc return-to-origin
/// flow (`Enter`->Preview->`Esc`->Board; `Enter`->Preview->`e`->Edit->`Esc`->Preview;
/// Board->`e`->Edit->`Esc`->Board), hidden focus anchor with no corner ring, and
/// `PageUp`/`PageDown`/`Home`/`End` inside mini-edit mode.
#[test]
fn minicard_board_lightbox_keys_and_esc_flow() {
    use crate::bench::DT;
    let _env = crate::scroll_tests::ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("quire-minicard-{}", std::process::id()));
    let mut long_body = String::new();
    for i in 1..=45 {
        long_body.push_str(&format!("  Line {i} of card details with enough words to overflow the mini editor.\n"));
    }
    let md = format!("---\nkanban-plugin: board\n---\n\n# Sprint\n\n## Todo\n\n- [ ] Alpha task\n\n{long_body}");
    let (mut rt, _) = crate::bench::open(&dir, &md, crate::app::Mode::Preview);
    rt.on_key = Some(crate::keys::on_key);
    rt.update(|s, tx| s.enter_board(tx));
    for _ in 0..10 {
        rt.frame(DT);
    }

    // Select the card (Down from header), then press Enter -> opens Preview with icon mini-bar.
    rt.key(rune::KeyEvent { key: rune::Key::Down, mods: rune::Mods::default() });
    rt.key(rune::KeyEvent { key: rune::Key::Enter, mods: rune::Mods::default() });
    for _ in 0..15 {
        rt.frame(DT);
    }
    let els = rt.elements();
    assert!(els.iter().any(|e| e.key.as_deref() == Some("card-sheet-preview")), "Enter opens card preview");
    // Hidden focus anchor must not draw a corner focus ring artefact.
    let anchor = els.iter().find(|e| e.key.as_deref() == Some("card-sheet-focus")).expect("card-sheet-focus");
    assert!(!anchor.focus_visible, "card-sheet-focus must never paint a visible corner ring");
    // Mini-bar starts hidden, stays hidden on body hover, and reveals on header or footer hover with × rightmost.
    let head = els.iter().find(|e| e.key.as_deref() == Some("card-sheet-header")).expect("card-sheet-header").rect;
    let body = els.iter().find(|e| e.key.as_deref() == Some("card-sheet-preview")).expect("card-sheet-preview").rect;
    let foot = els.iter().find(|e| e.key.as_deref() == Some("sheet-footer")).expect("sheet-footer").rect;
    rt.pointer_move(body[0] + 40.0, body[1] + 40.0);
    for _ in 0..20 {
        rt.frame(DT);
    }
    assert!(rt.elements().into_iter().find(|e| e.key.as_deref() == Some("sheet-actions")).unwrap().opacity < 0.05);
    rt.pointer_move(head[0] + 24.0, head[1] + 16.0);
    for _ in 0..25 {
        rt.frame(DT);
    }
    let els_h = rt.elements();
    assert!(els_h.iter().find(|e| e.key.as_deref() == Some("sheet-actions")).unwrap().opacity > 0.99);
    let edit_r = els_h.iter().find(|e| e.key.as_deref() == Some("card-sheet-edit")).unwrap().rect;
    let close_r = els_h.iter().find(|e| e.key.as_deref() == Some("sheet-btn-cancel")).unwrap().rect;
    assert!(edit_r[0] < close_r[0], "Edit icon sits left of Close ×: edit={edit_r:?}, close={close_r:?}");
    rt.pointer_move(body[0] + 40.0, body[1] + 40.0);
    for _ in 0..25 {
        rt.frame(DT);
    }
    rt.pointer_move(foot[0] + 24.0, foot[1] + foot[3] / 2.0);
    for _ in 0..25 {
        rt.frame(DT);
    }
    assert!(rt.elements().into_iter().find(|e| e.key.as_deref() == Some("sheet-actions")).unwrap().opacity > 0.99);

    // Up/Down arrow keys smoothly scroll the card Preview miniwindow.
    let prev_scroll = |rt: &mut Runtime<crate::app::App>| {
        let mut y = 0.0;
        rt.update_if(|s, _| {
            y = s.sheet().map_or(0.0, |sh| sh.scroll.get().pos[0]);
            false
        });
        y
    };
    let py0 = prev_scroll(&mut rt);
    rt.key(rune::KeyEvent { key: rune::Key::Down, mods: rune::Mods::default() });
    for _ in 0..25 {
        rt.frame(DT);
    }
    let py_dn = prev_scroll(&mut rt);
    assert!(py_dn > py0 + 20.0, "Down arrow scrolls card preview miniwindow: {py0} -> {py_dn}");
    rt.key(rune::KeyEvent { key: rune::Key::Up, mods: rune::Mods::default() });
    for _ in 0..25 {
        rt.frame(DT);
    }
    let py_up = prev_scroll(&mut rt);
    assert!(py_up < py_dn - 20.0, "Up arrow scrolls card preview miniwindow back up: {py_dn} -> {py_up}");

    // From Preview: pressing `e` enters Edit; pressing Esc returns to Preview; second Esc exits to Board.
    rt.key(rune::KeyEvent { key: rune::Key::Text("e".into()), mods: rune::Mods::default() });
    for _ in 0..15 {
        rt.frame(DT);
    }
    assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("card-sheet-editor")), "e switches Preview -> Edit");

    // Initial caret lands at the end of the card; Home, End, Ctrl+Home, PageDown, PageUp work.
    let caret = |rt: &mut Runtime<crate::app::App>| {
        let mut f = 0;
        rt.update_if(|s, _| {
            f = s.sheet().map_or(0, |sh| sh.edit.focus);
            false
        });
        f
    };
    let text_len = {
        let mut n = 0;
        rt.update_if(|s, _| {
            n = s.sheet().map_or(0, |sh| sh.edit.text.len());
            false
        });
        n
    };
    let pad_y = |rt: &Runtime<crate::app::App>| rt.elements().into_iter().find(|e| e.key.as_deref() == Some("sheet-pad")).unwrap().rect[1];
    assert_eq!(caret(&mut rt), text_len, "entering mini-edit puts caret at end of card");
    rt.key(rune::KeyEvent { key: rune::Key::Home, mods: rune::Mods::default() });
    rt.frame(DT);
    assert!(caret(&mut rt) < text_len, "Home moves caret to line start in mini-edit");
    rt.key(rune::KeyEvent { key: rune::Key::End, mods: rune::Mods::default() });
    rt.frame(DT);
    assert_eq!(caret(&mut rt), text_len, "End moves caret back to line end in mini-edit");
    rt.key(rune::KeyEvent { key: rune::Key::Home, mods: rune::Mods { ctrl: true, ..Default::default() } });
    for _ in 0..25 {
        rt.frame(DT);
    }
    assert_eq!(caret(&mut rt), 0, "Ctrl+Home moves caret to start of card in mini-edit");
    let y0 = pad_y(&rt);
    rt.key(rune::KeyEvent { key: rune::Key::PageDown, mods: rune::Mods::default() });
    for _ in 0..25 {
        rt.frame(DT);
    }
    let y_dn = pad_y(&rt);
    assert!(y_dn < y0 - 40.0, "PageDown scrolls sheet-scroll in mini-edit: {y0} -> {y_dn}");
    rt.key(rune::KeyEvent { key: rune::Key::PageUp, mods: rune::Mods::default() });
    for _ in 0..25 {
        rt.frame(DT);
    }
    let y_up = pad_y(&rt);
    assert!(y_up > y_dn + 40.0, "PageUp scrolls sheet-scroll back up in mini-edit: {y_dn} -> {y_up}");

    // Esc from Preview->Edit returns to Preview; second Esc exits back to Board.
    rt.key(rune::KeyEvent { key: rune::Key::Escape, mods: rune::Mods::default() });
    for _ in 0..10 {
        rt.frame(DT);
    }
    assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("card-sheet-preview")), "Esc returns to Preview when entered from Preview");
    rt.key(rune::KeyEvent { key: rune::Key::Escape, mods: rune::Mods::default() });
    for _ in 0..10 {
        rt.frame(DT);
    }
    assert!(!rt.elements().iter().any(|e| e.key.as_deref() == Some("sheet-pop")), "Esc closes Preview back to Board");

    // Opening directly into Edit via `e` from Board: Esc must exit straight back to Board (NOT Preview).
    rt.key(rune::KeyEvent { key: rune::Key::Text("e".into()), mods: rune::Mods::default() });
    for _ in 0..10 {
        rt.frame(DT);
    }
    assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("card-sheet-editor")), "e from Board opens directly in Edit");
    rt.key(rune::KeyEvent { key: rune::Key::Escape, mods: rune::Mods::default() });
    for _ in 0..10 {
        rt.frame(DT);
    }
    assert!(
        !rt.elements().iter().any(|e| e.key.as_deref() == Some("sheet-pop")),
        "Esc from direct-Edit exits straight back to Board instead of opening Preview"
    );

    // Lightbox uses the same MiniCard hover contract (header & footer reveal top-right icon
    // mini-bar, body hover hides it, and Close × is rightmost).
    rt.update(|s, tx| {
        let img = crate::md::Img { alt: "Caption".into(), src: "missing.png".into(), embed: false };
        s.open_image_lightbox(vec![img], 0, 0..1, tx);
    });
    for _ in 0..15 {
        rt.frame(DT);
    }
    let lb_els = rt.elements();
    let lb_head = lb_els.iter().find(|e| e.key.as_deref() == Some("lightbox-header")).expect("lightbox-header").rect;
    let lb_body = lb_els.iter().find(|e| e.key.as_deref() == Some("lightbox-body")).expect("lightbox-body").rect;
    let lb_foot = lb_els.iter().find(|e| e.key.as_deref() == Some("lightbox-bar")).expect("lightbox-bar").rect;
    rt.pointer_move(lb_body[0] + 40.0, lb_body[1] + 20.0);
    for _ in 0..25 {
        rt.frame(DT);
    }
    assert!(rt.elements().into_iter().find(|e| e.key.as_deref() == Some("lightbox-actions")).unwrap().opacity < 0.05);
    rt.pointer_move(lb_head[0] + 20.0, lb_head[1] + lb_head[3] / 2.0);
    for _ in 0..25 {
        rt.frame(DT);
    }
    let lb_h = rt.elements();
    assert!(lb_h.iter().find(|e| e.key.as_deref() == Some("lightbox-actions")).unwrap().opacity > 0.99);
    let lb_open = lb_h.iter().find(|e| e.key.as_deref() == Some("lightbox-open")).expect("lightbox-open").rect;
    let lb_edit = lb_h.iter().find(|e| e.key.as_deref() == Some("lightbox-edit")).expect("lightbox-edit").rect;
    let lb_close = lb_h.iter().find(|e| e.key.as_deref() == Some("lightbox-close")).expect("lightbox-close").rect;
    assert!(lb_open[0] < lb_edit[0] && lb_edit[0] < lb_close[0], "Lightbox bar order: open < edit < close ×");
    rt.pointer_move(lb_body[0] + 40.0, lb_body[1] + 20.0);
    for _ in 0..25 {
        rt.frame(DT);
    }
    rt.pointer_move(lb_foot[0] + 20.0, lb_foot[1] + lb_foot[3] / 2.0);
    for _ in 0..25 {
        rt.frame(DT);
    }
    assert!(rt.elements().into_iter().find(|e| e.key.as_deref() == Some("lightbox-actions")).unwrap().opacity > 0.99);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Search field omits keycap hint; clicking a front-matter tag in Preview focuses search so
/// Esc clears it; Preview section and code edit buttons are keyboard-tabbable and reveal on
/// focus; Map mode has no toast-band smudge or map-edit-hint; zen mode hovers map-zoom-hud.
#[test]
fn batch_search_tag_focus_tabbable_edit_and_zen_map_chrome() {
    let _env = crate::scroll_tests::ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("quire-batch-ui-fixes-{}", std::process::id()));
    let md = "---\ntags:\n  - alpha\n  - beta\n---\n\n# Heading\n\nParagraph text.\n\n```rs\nlet x = 1;\n```\n";
    let (mut rt, _) = crate::bench::open(&dir, md, crate::app::Mode::Preview);
    rt.on_key = Some(crate::keys::on_key);
    rt.set_viewport((1280.0, 800.0), 1.0);
    rt.set_full_keyboard_access(true);
    rt.update(|s, _| s.persist.left_open = true);
    for _ in 0..10 {
        rt.frame(DT);
    }
    // 1. Search field has no keycap hint when empty.
    assert!(rt.elements().iter().all(|e| e.key.as_deref() != Some("search-hint")), "search field must not render a keycap hint");

    // 2. Clicking a front-matter tag focuses search, and Esc clears search back to regular sidebar.
    let tag_r = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("fm-tag:alpha")).expect("front-matter alpha tag").rect;
    rt.pointer_move(tag_r[0] + tag_r[2] / 2.0, tag_r[1] + tag_r[3] / 2.0);
    rt.pointer_down(tag_r[0] + tag_r[2] / 2.0, tag_r[1] + tag_r[3] / 2.0);
    rt.pointer_up(tag_r[0] + tag_r[2] / 2.0, tag_r[1] + tag_r[3] / 2.0);
    for _ in 0..6 {
        rt.frame(DT);
    }
    let search_el = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("search")).expect("search input");
    assert!(search_el.focused, "clicking front-matter tag focuses the search field");
    let mut q_after_click = String::new();
    rt.update_if(|s, _| {
        q_after_click = s.query.text.clone();
        false
    });
    assert_eq!(q_after_click, "#alpha", "tag click populates #alpha");
    rt.key(rune::KeyEvent { key: rune::Key::Escape, mods: rune::Mods::default() });
    for _ in 0..6 {
        rt.frame(DT);
    }
    let mut q_after_esc = String::new();
    rt.update_if(|s, _| {
        q_after_esc = s.query.text.clone();
        false
    });
    assert!(q_after_esc.is_empty(), "Esc clears search after tag click: got {q_after_esc:?}");

    // 3. Preview section & code edit buttons are keyboard-tabbable and reveal on focus.
    rt.update(|s, tx| s.keys_to_note(tx));
    for _ in 0..4 {
        rt.frame(DT);
    }
    let mut hit_block_edit = false;
    let mut hit_code_edit = false;
    for _ in 0..24 {
        rt.key(rune::KeyEvent { key: rune::Key::Tab, mods: rune::Mods::default() });
        rt.frame(DT);
        rt.frame(DT);
        let els = rt.elements();
        if let Some(f) = els.iter().find(|e| e.focused) {
            if f.key.as_deref() == Some("block-edit:6") {
                hit_block_edit = true;
                assert!(f.opacity > 0.99, "focused section edit button must be visible: {}", f.opacity);
            }
            if f.key.as_deref() == Some("block-edit:10") {
                hit_code_edit = true;
                assert!(f.opacity > 0.99, "focused code edit button must be visible: {}", f.opacity);
            }
        }
    }
    assert!(hit_block_edit, "Tab must reach regular section block-edit button");
    assert!(hit_code_edit, "Tab must reach code block-edit button");

    // 4. Map mode: no toast-band halo around Saved toast, no map-edit-hint while inline editing.
    rt.update(|s, tx| {
        s.enter_map(tx);
        s.toast("Saved", tx);
    });
    for _ in 0..12 {
        rt.frame(DT);
    }
    let map_els = rt.elements();
    assert!(map_els.iter().any(|e| !e.exiting && e.key.as_deref() == Some("toast")), "Saved toast renders in Map mode");
    assert!(map_els.iter().all(|e| e.exiting || e.key.as_deref() != Some("toast-band")), "Map mode omits toast-band smudge halo");
    rt.update(|s, tx| s.map_edit(tx));
    for _ in 0..6 {
        rt.frame(DT);
    }
    assert!(rt.elements().iter().all(|e| e.key.as_deref() != Some("map-edit-hint")), "Map inline edit shows no keyboard help toast");

    // 5. Zen mode in Map: map-zoom-hud is hidden at rest and appears on bottom-right hover.
    rt.update(|s, tx| {
        s.map_cancel(tx);
        s.toggle_focus(tx);
    });
    rt.pointer_move(200.0, 200.0);
    for _ in 0..25 {
        rt.frame(DT);
    }
    let hud_rest = rt.elements().into_iter().find(|e| !e.exiting && e.key.as_deref() == Some("map-zoom-hud")).expect("map-zoom-hud in zen");
    assert!(hud_rest.opacity < 0.05, "map-zoom-hud hidden at rest in zen mode: {}", hud_rest.opacity);
    rt.pointer_move(hud_rest.rect[0] + hud_rest.rect[2] / 2.0, hud_rest.rect[1] + hud_rest.rect[3] / 2.0);
    for _ in 0..25 {
        rt.frame(DT);
    }
    let hud_hover = rt.elements().into_iter().find(|e| !e.exiting && e.key.as_deref() == Some("map-zoom-hud")).expect("map-zoom-hud hovered in zen");
    assert!(hud_hover.opacity > 0.99, "map-zoom-hud reveals on hover in zen mode: {}", hud_hover.opacity);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Help modal uses a fixed two-column size across Source / Preview / Map, styles its mode
/// radiogroup with a neutral outer border and single selected item outline, and opens with
/// no pre-selected row.
#[test]
fn help_modal_fixed_size_neutral_tabs_and_no_default_selection() {
    let _env = crate::scroll_tests::ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("quire-help-fixed-{}", std::process::id()));
    let (mut rt, _) = crate::bench::open(&dir, "# Hello\n\nBody.\n", crate::app::Mode::Source);
    rt.on_key = Some(crate::keys::on_key);
    rt.set_viewport((1280.0, 800.0), 1.0);
    for _ in 0..8 {
        rt.frame(DT);
    }
    rt.update(|s, tx| s.toggle_help(tx));
    for _ in 0..10 {
        rt.frame(DT);
    }
    let mut idx = Some(99);
    rt.update_if(|s, _| {
        idx = s.help_search().and_then(|h| h.idx);
        false
    });
    assert_eq!(idx, None, "help opens with no row pre-selected");
    let card_rect = |rt: &Runtime<crate::app::App>| {
        rt.elements().into_iter().find(|e| !e.exiting && e.key.as_deref() == Some("help-card")).expect("help-card").rect
    };
    let r_source = card_rect(&rt);
    assert!(rt.elements().iter().any(|e| !e.exiting && e.key.as_deref() == Some("help-col-1")), "Source uses 2 columns");
    // Switch to Preview and Map: card width and height stay identical.
    for (btn_key, name) in [("help-mode-preview", "Preview"), ("help-mode-map", "Map")] {
        let (x, y) = rt.find(btn_key).unwrap_or_else(|| panic!("{btn_key} present"));
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        for _ in 0..10 {
            rt.frame(DT);
        }
        let r = card_rect(&rt);
        assert!(
            (r[2] - r_source[2]).abs() < 0.5 && (r[3] - r_source[3]).abs() < 0.5,
            "{name} help-card size {r:?} must match Source {r_source:?}"
        );
        assert!(rt.elements().iter().any(|e| !e.exiting && e.key.as_deref() == Some("help-col-1")), "{name} uses 2 columns");
    }
    // Pressing Down selects the first runnable row; Up returns to None.
    rt.key(KeyEvent { key: Key::Down, mods: Mods::default() });
    for _ in 0..4 {
        rt.frame(DT);
    }
    rt.update_if(|s, _| {
        idx = s.help_search().and_then(|h| h.idx);
        false
    });
    assert_eq!(idx, Some(0), "Down selects first row");
    rt.key(KeyEvent { key: Key::Up, mods: Mods::default() });
    for _ in 0..4 {
        rt.frame(DT);
    }
    rt.update_if(|s, _| {
        idx = s.help_search().and_then(|h| h.idx);
        false
    });
    assert_eq!(idx, None, "Up from row 0 clears selection");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Help mode pills stay focused on Left/Right arrows, drop focus to `help-search` on Enter,
/// and slide horizontally; Settings tabs slide vertically; Map zoom HUD supports inline
/// percentage editing and a dedicated 100% reset button.
#[test]
fn help_enter_modal_slides_and_minizoom_edit() {
    let _env = crate::scroll_tests::ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("quire-ui-polish-{}", std::process::id()));
    let (mut rt, _) = crate::bench::open(&dir, "# Root\n\n## Alpha\n\n## Beta\n", crate::app::Mode::Source);
    rt.on_key = Some(crate::keys::on_key);
    rt.set_viewport((1280.0, 800.0), 1.0);
    for _ in 0..8 {
        rt.frame(DT);
    }

    let focused_key = |rt: &mut Runtime<crate::app::App>| -> Option<String> {
        let mut out = None;
        rt.update_if(|_, tx| {
            out = tx.focused().map(str::to_string);
            false
        });
        out
    };

    // 1. Help mode pills: arrows switch with horizontal slide_dir and keep focus in help-modes;
    // Enter drops focus into help-search.
    rt.update(|s, tx| s.toggle_help(tx));
    for _ in 0..10 {
        rt.frame(DT);
    }
    rt.update(|_, tx| tx.focus("help-mode-source", true));
    for _ in 0..4 {
        rt.frame(DT);
    }
    rt.key(KeyEvent { key: Key::Right, mods: Mods::default() });
    for _ in 0..6 {
        rt.frame(DT);
    }
    let mut h_state = (Mode::Source, 0u64, 0i8);
    rt.update_if(|s, _| {
        if let Some(h) = s.help_search() {
            h_state = (h.mode, h.slide_gen, h.slide_dir);
        }
        false
    });
    assert_eq!(h_state, (Mode::Preview, 1, 1), "Right arrow slides Help forward to Preview");
    assert_eq!(focused_key(&mut rt).as_deref(), Some("help-mode-preview"), "Right arrow keeps focus on mode pill");
    rt.key(KeyEvent { key: Key::Left, mods: Mods::default() });
    for _ in 0..6 {
        rt.frame(DT);
    }
    rt.update_if(|s, _| {
        if let Some(h) = s.help_search() {
            h_state = (h.mode, h.slide_gen, h.slide_dir);
        }
        false
    });
    assert_eq!(h_state, (Mode::Source, 2, -1), "Left arrow slides Help backward to Source");
    assert_eq!(focused_key(&mut rt).as_deref(), Some("help-mode-source"), "Left arrow keeps focus on mode pill");
    rt.key(KeyEvent { key: Key::Enter, mods: Mods::default() });
    for _ in 0..6 {
        rt.frame(DT);
    }
    assert_eq!(focused_key(&mut rt).as_deref(), Some(crate::reader::HELP_SEARCH), "Enter on Help mode pill drops focus to help-search");

    // 2. Settings vertical tabs: moving down slides +1, moving up slides -1, and set-scroll stays present.
    rt.update(|s, tx| {
        s.close_layer(tx);
        s.open_settings(tx);
    });
    for _ in 0..10 {
        rt.frame(DT);
    }
    let mut set_state = (crate::app::Sec::Appearance, 0u64, 0i8);
    rt.update_if(|s, _| {
        set_state = (s.set_sec, s.set_gen, s.set_slide);
        false
    });
    assert_eq!(set_state.2, 0, "Settings opens without sliding");
    let (x, y) = rt.find("nav-Editor").expect("nav-Editor tab");
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    for _ in 0..10 {
        rt.frame(DT);
    }
    rt.update_if(|s, _| {
        set_state = (s.set_sec, s.set_gen, s.set_slide);
        false
    });
    assert_eq!(set_state, (crate::app::Sec::Editor, 1, 1), "switching down slides +1");
    assert!(rt.find("set-scroll").is_some(), "set-scroll remains present inside set-stage");
    let (x, y) = rt.find("nav-Appearance").expect("nav-Appearance tab");
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    for _ in 0..10 {
        rt.frame(DT);
    }
    rt.update_if(|s, _| {
        set_state = (s.set_sec, s.set_gen, s.set_slide);
        false
    });
    assert_eq!(set_state, (crate::app::Sec::Appearance, 2, -1), "switching up slides -1");

    // 3. Map minizoom inline percentage edit + dedicated 100% reset button.
    rt.update(|s, tx| {
        s.close_layer(tx);
        s.show_mode(Mode::Map, tx);
    });
    for _ in 0..12 {
        rt.frame(DT);
    }
    assert!(rt.find("zoom-pct").is_some(), "zoom-pct button present in map-zoom-hud");
    assert!(rt.find("zoom-reset").is_some(), "dedicated zoom-reset button present in map-zoom-hud");
    let (zx, zy) = rt.find("zoom-pct").unwrap();
    rt.pointer_move(zx, zy);
    rt.pointer_down(zx, zy);
    rt.pointer_up(zx, zy);
    for _ in 0..6 {
        rt.frame(DT);
    }
    assert_eq!(focused_key(&mut rt).as_deref(), Some(crate::map_app::ZOOM_FIELD), "clicking zoom-pct focuses inline input");
    rt.key(KeyEvent { key: Key::Text("150".into()), mods: Mods::default() });
    rt.key(KeyEvent { key: Key::Enter, mods: Mods::default() });
    for _ in 0..20 {
        rt.frame(DT);
    }
    let mut z_now = 0.0f32;
    rt.update_if(|s, _| {
        z_now = s.map_target_zoom();
        false
    });
    assert!((z_now - 1.5).abs() < 0.01, "typing 150 + Enter sets zoom to 150%, got {z_now}");
    assert_eq!(focused_key(&mut rt).as_deref(), Some(crate::focus::NOTE), "Enter returns focus to map");

    // Typing out-of-range value clamps to 400%.
    rt.update(|s, tx| s.map_zoom_edit_start(tx));
    for _ in 0..4 {
        rt.frame(DT);
    }
    rt.key(KeyEvent { key: Key::Text("999".into()), mods: Mods::default() });
    rt.key(KeyEvent { key: Key::Enter, mods: Mods::default() });
    for _ in 0..20 {
        rt.frame(DT);
    }
    rt.update_if(|s, _| {
        z_now = s.map_target_zoom();
        false
    });
    assert!((z_now - crate::map_app::ZOOM_MAX).abs() < 0.01, "999 clamps to 400%, got {z_now}");

    // Esc cancels without changing zoom.
    rt.update(|s, tx| s.map_zoom_edit_start(tx));
    for _ in 0..4 {
        rt.frame(DT);
    }
    rt.key(KeyEvent { key: Key::Text("50".into()), mods: Mods::default() });
    rt.key(KeyEvent { key: Key::Escape, mods: Mods::default() });
    for _ in 0..10 {
        rt.frame(DT);
    }
    rt.update_if(|s, _| {
        z_now = s.map_target_zoom();
        false
    });
    assert!((z_now - crate::map_app::ZOOM_MAX).abs() < 0.01, "Esc cancels without changing zoom, got {z_now}");
    assert_eq!(focused_key(&mut rt).as_deref(), Some(crate::focus::NOTE), "Esc returns focus to map");

    // Clicking dedicated zoom-reset resets to 100%.
    let (rx, ry) = rt.find("zoom-reset").expect("zoom-reset button");
    rt.pointer_move(rx, ry);
    rt.pointer_down(rx, ry);
    rt.pointer_up(rx, ry);
    for _ in 0..20 {
        rt.frame(DT);
    }
    rt.update_if(|s, _| {
        z_now = s.map_target_zoom();
        false
    });
    assert!((z_now - 1.0).abs() < 0.01, "zoom-reset restores 100%, got {z_now}");
    let _ = std::fs::remove_dir_all(&dir);
}
