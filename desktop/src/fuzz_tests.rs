//! Deterministic editing fuzzer over `writer.rs`, `format.rs`, `map.rs`, `map_fold.rs`, and
//! `board.rs` (P-ENG-04).
//!
//! Uses a zero-dependency `xorshift64*` PRNG across fixed seeds and rich Markdown/Kanban corpora
//! to assert UTF-8 char-boundary safety, span monotonicity, parse stability, `map::follow` /
//! `Folds::follow` / Kanban `NodeId` invariants, card preservation across moves, and byte-exact
//! `rune::TextEdit` undo/redo round-trips.

use std::collections::HashSet;

use rune::{Color, TextEdit};

use crate::blocks::{self, Doc};
use crate::board::{self, Board, BoardFilters, Slot, SlotParent};
use crate::format::{self, Edit, Fmt};
use crate::map::{self, Add, Layout, NewKind, NodeId, NodeKind, ROOT, Splice, Step, Tree};
use crate::map_fold::{self, Folds};
use crate::map_geom::Dir;
use crate::writer::{self, Ink, SlotTabMode, State};

// ---------- Zero-dependency deterministic xorshift64* PRNG ----------

#[derive(Clone, Debug)]
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(if seed == 0 { 0x9e37_79b9_7f4a_7c15 } else { seed })
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn usize(&mut self, bound: usize) -> usize {
        if bound <= 1 {
            return 0;
        }
        (self.next_u64() as usize) % bound
    }

    fn bool(&mut self) -> bool {
        self.next_u64() & 1 == 1
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.usize(items.len())]
    }
}

const SEEDS: [u64; 10] = [
    0x517c_c1b7_2722_0a95,
    0xdead_beef_cafe_babe,
    0x0123_4567_89ab_cdef,
    0xfeed_face_1234_5678,
    0x9e37_79b9_7f4a_7c15,
    0xa5a5_5a5a_f0f0_0f0f,
    0x1337_c0de_4242_9999,
    0x7654_3210_fedc_ba98,
    0x243f_6a88_85a3_08d3,
    0xb7e1_5162_8aed_2a6a,
];

// ---------- Rich Markdown & Kanban corpora ----------

const CORPUS_RICH: &str = "\
---
title: Field Notes 🚀
tags: [design, rust]
markmap:
  layout: both
  colorFreezeLevel: 2
---

# Architecture Overview — café

Intro paragraph with **bold**, *italic*, ~~strike~~, `code`, ==highlight==, [[Wiki Link#Heading]], [docs](https://example.com/a(b)), <https://rust-lang.org>, and #tag/sub[^1].

## Lists & Tasks 日本語

- [ ] Top task α
  - [x] Nested done β
    - Deep bullet γ
  - [ ] Sibling subtask δ
- Plain bullet with emoji ✨

1. First ordered item
2. Second ordered item
   1. Nested ordered one
   2. Nested ordered two
3. Third ordered item

### Tables & Alerts

| Feature | Status | Score |
| :--- | :---: | ---: |
| Parser | Done ✅ | 100 |
| `pipe\\|code` | WIP… | 42 |

> [!NOTE]
> Quoted alert with **emphasis** and `inline`.

#### Code & Details

```rust
fn main() {
    let s = \"hello **not bold**\";
    println!(\"{s}\");
}
```

~~~python
# tilde fence
x = [1, 2, 3]
~~~

<details>
<summary>More details</summary>

Hidden paragraph inside details.

</details>

##### Heading Five

###### Heading Six

<!-- multiline
comment -->

Setext Heading
--------------

[^1]: Footnote body with [link](https://example.org) and café.
";

const CORPUS_UTF8_TABLES: &str = "\
# Emoji & Tables 🧪

a…*b* — naïve “quotes” 😀🎉

| Col A | Col B |
| --- | --- |
| 日本語 | 🚀 |
| a\\|b | `x|y` |

> Level 1 quote
> > Level 2 quote with **bold**
>
> Back to level 1

- [ ] Check café
  Continuation line for task
- [x] Done with [[Ideas]] and #ui

[ref]: https://example.com
See [ref link][ref] and www.example.org/path.
";

const CORPUS_MINIMAL_AND_SETEXT: &str = "\
title: Bare Front Matter
author: Alice

Main Title
==========

Paragraph before section.

## Section A

- item one
- item two

## Section B

1. step one
2. step two
";

const CORPUS_INDENTED_AND_MIXED: &str = "\
    a
    b
    é
    🚀
\tα
\tβ
  - [ ] nested task one
    - [x] deep task two
      - deeper bullet
1. first
2. second
3. third";

const CORPUS_TINY_INDENTED: &str = "    a\n    b\n    é";

const MARKDOWN_CORPORA: [&str; 6] = [
    CORPUS_RICH,
    CORPUS_UTF8_TABLES,
    CORPUS_MINIMAL_AND_SETEXT,
    CORPUS_INDENTED_AND_MIXED,
    CORPUS_TINY_INDENTED,
    "",
];

const KANBAN_STANDARD: &str = "\
---
kanban-plugin: board
tags: [sprint, q4]
---

# Q4 Release Board 🚀

Sprint goals and context paragraph before columns.

## Backlog

- [ ] Audit parser edge cases #eng #testing
  Details under card with `code` and [[Spec]].
  - [ ] Write fuzzer #testing
    - [x] Seed xorshift64*
    - [ ] Check undo round-trip
  - [x] Review invariants
- [x] Ship café theme ✨ #ui

## In Progress

- [ ] Refactor layout engine #core
  ```rust
  let n = 42;
  ```
- [ ] Polish mobile spacing #ui #ux
  - [ ] Header padding
  - [ ] Card shadow

## Review

### Archive Subheading

- [x] Old archived task

## Done

- [x] Initial release 🎉 #release

[^1]: Board footnote reference.
";

const KANBAN_UTF8_BARE: &str = "\
kanban-plugin: basic
owner: 日本語チーム

## 予定 📋

- [ ] #ui デザイン確認 — café
  - [ ] カラー調整
  - [x] フォント検証
- [ ] #backend API #middle 設計 #v2

## 作業中 🔥

- [ ] テスト追加 🚀

## 完了 ✅

- [x] リリース準備";

const KANBAN_MINIMAL: &str = "\
---
kanban-plugin: board
---

## Todo

- [ ] First task #alpha
";

const KANBAN_CORPORA: [&str; 3] = [
    KANBAN_STANDARD,
    KANBAN_UTF8_BARE,
    KANBAN_MINIMAL,
];

// ---------- Shared helpers ----------

fn test_ink() -> Ink {
    let c = |r: u8| Color::BLACK.alpha(r as f32 / 16.0);
    Ink {
        text: c(1),
        strong: c(2),
        dim: c(3),
        faint: c(4),
        ghost: c(5),
        mark: c(6),
        link: c(7),
        code: c(8),
        code_bg: c(9),
        wash: c(10),
    }
}

/// Shared UTF-8-safe prefix/suffix byte range matching `map_app::shared`.
fn shared_bytes(old: &str, new: &str) -> (usize, usize) {
    let mut pre = old.bytes().zip(new.bytes()).take_while(|(a, b)| a == b).count();
    while !old.is_char_boundary(pre) || !new.is_char_boundary(pre) {
        pre -= 1;
    }
    let room = old.len().min(new.len()) - pre;
    let mut post = old
        .bytes()
        .rev()
        .zip(new.bytes().rev())
        .take(room)
        .take_while(|(a, b)| a == b)
        .count();
    while !old.is_char_boundary(old.len() - post) || !new.is_char_boundary(new.len() - post) {
        post -= 1;
    }
    (pre, post)
}

/// Applies `s` to `edit` identically to `App::splice_into` + `App::splice_note` and asserts
/// byte-exact equality with `s.apply(&old)`.
fn apply_splice_to_text_edit(edit: &mut TextEdit, s: &Splice, ctx: &str) -> String {
    let old = edit.text.clone();
    let old_lines: Vec<&str> = old.split('\n').collect();
    assert!(
        s.lines.start <= s.lines.end && s.lines.end <= old_lines.len(),
        "{ctx}: invalid Splice line range {:?} for {} lines",
        s.lines,
        old_lines.len()
    );
    let new = s.apply(&old);
    if new != old {
        let (pre, post) = shared_bytes(&old, &new);
        let r = pre..old.len() - post;
        let with = &new[pre..new.len() - post];
        assert!(old.is_char_boundary(r.start) && old.is_char_boundary(r.end), "{ctx}: non-char boundary splice");
        let (a, f) = (edit.anchor, edit.focus);
        let shift = |p: usize| {
            if p <= r.start {
                p
            } else if p >= r.end {
                p + with.len() - r.len()
            } else {
                r.start
            }
        };
        edit.undo_group(|e| {
            e.set_selection(r.start, r.end);
            e.insert(with);
        });
        edit.set_selection(shift(a), shift(f));
        assert_eq!(edit.text, new, "{ctx}: TextEdit text mismatch after splice");
        assert!(
            edit.text.is_char_boundary(edit.anchor) && edit.text.is_char_boundary(edit.focus),
            "{ctx}: TextEdit caret off char boundary after splice"
        );
    }
    new
}

/// Verifies byte-exact undo all the way back to `history[0]` and redo all the way forward to
/// `history.last()` on `edit`.
fn verify_undo_redo_roundtrip(edit: &mut TextEdit, history: &[String], ctx: &str) {
    assert!(!history.is_empty());
    assert_eq!(&edit.text, history.last().unwrap(), "{ctx}: final text mismatch before undo");

    for k in (0..history.len() - 1).rev() {
        edit.undo();
        assert_eq!(
            edit.text, history[k],
            "{ctx}: undo step to history[{k}] failed to round-trip byte-for-byte"
        );
        assert!(
            edit.anchor <= edit.text.len()
                && edit.focus <= edit.text.len()
                && edit.text.is_char_boundary(edit.anchor)
                && edit.text.is_char_boundary(edit.focus),
            "{ctx}: invalid caret after undo to history[{k}]"
        );
    }

    for (k, expected) in history.iter().enumerate().skip(1) {
        edit.redo();
        assert_eq!(
            &edit.text, expected,
            "{ctx}: redo step to history[{k}] failed to round-trip byte-for-byte"
        );
        assert!(
            edit.anchor <= edit.text.len()
                && edit.focus <= edit.text.len()
                && edit.text.is_char_boundary(edit.anchor)
                && edit.text.is_char_boundary(edit.focus),
            "{ctx}: invalid caret after redo to history[{k}]"
        );
    }
}

fn char_boundaries(s: &str) -> Vec<usize> {
    s.char_indices().map(|(i, _)| i).chain(std::iter::once(s.len())).collect()
}

fn pick_selection(rng: &mut Rng, text: &str) -> (usize, usize) {
    let bounds = char_boundaries(text);
    let a = *rng.pick(&bounds);
    match rng.usize(6) {
        // Collapsed caret
        0 | 1 => (a, a),
        // Same-line selection
        2 => {
            let ls = text[..a].rfind('\n').map_or(0, |i| i + 1);
            let le = text[a..].find('\n').map_or(text.len(), |i| a + i);
            let line_bounds: Vec<usize> = bounds.iter().copied().filter(|&b| b >= ls && b <= le).collect();
            let b = *rng.pick(&line_bounds);
            (a, b)
        }
        // Whole-line selection ending right after `\n` (common Shift+Down selection)
        3 => {
            let ls = text[..a].rfind('\n').map_or(0, |i| i + 1);
            let next_ls = text[a..].find('\n').map_or(text.len(), |i| a + i + 1);
            if rng.bool() { (ls, next_ls) } else { (next_ls, ls) }
        }
        // Arbitrary (possibly multi-line or reversed) selection
        _ => {
            let b = *rng.pick(&bounds);
            (a, b)
        }
    }
}

fn verify_writer_style(text: &str, ink: &Ink, ctx: &str) {
    let mut st = State::default();
    for (line_idx, ln) in text.split('\n').enumerate() {
        let (styled, next_st) = writer::line(ln, line_idx == 0, st, 14.0, ink, &|t| t == "Ideas" || t == "Spec");
        verify_styled_line(ln, &styled, ctx, line_idx, "line");
        let faded = writer::fade(&styled, ln.len(), ink.ghost);
        verify_styled_line(ln, &faded, ctx, line_idx, "fade");
        st = next_st;
    }
}

fn verify_styled_line(ln: &str, styled: &writer::Styled, ctx: &str, line_idx: usize, kind: &str) {
    let mut prev_end = 0usize;
    for sp in &styled.spans {
        let s = sp.start as usize;
        let e = sp.end as usize;
        assert!(
            s < e && e <= ln.len(),
            "{ctx}: {kind} line {line_idx} span {s}..{e} out of bounds for len {} ({ln:?})",
            ln.len()
        );
        assert!(
            s >= prev_end,
            "{ctx}: {kind} line {line_idx} spans not monotonic/disjoint: prev_end={prev_end} > start={s} ({ln:?})"
        );
        assert!(
            ln.is_char_boundary(s) && ln.is_char_boundary(e),
            "{ctx}: {kind} line {line_idx} span {s}..{e} splits UTF-8 char ({ln:?})"
        );
        prev_end = e;
    }
    for &(a, b, _) in &styled.strikes {
        assert!(
            a <= b && b <= ln.len() && ln.is_char_boundary(a) && ln.is_char_boundary(b),
            "{ctx}: {kind} line {line_idx} strike {a}..{b} invalid for {ln:?}"
        );
    }
    let (h0, h1) = styled.hang;
    assert!(
        h0 <= h1 && h1 <= ln.len() && ln.is_char_boundary(h0) && ln.is_char_boundary(h1),
        "{ctx}: {kind} line {line_idx} hang ({h0}, {h1}) invalid for {ln:?}"
    );
}

fn verify_doc_invariants(doc: &Doc, src: &str, ctx: &str) {
    let n_lines = src.split('\n').count();
    for (idx, bl) in doc.blocks.iter().enumerate() {
        assert!(
            bl.lines.start <= bl.lines.end && bl.lines.end <= n_lines + 1,
            "{ctx}: block[{idx}] invalid lines {:?} for {n_lines} lines",
            bl.lines
        );
    }
}

fn verify_tree_invariants(t: &Tree, src: &str, ctx: &str) {
    let n_lines = src.split('\n').count();
    assert!(!t.nodes.is_empty(), "{ctx}: empty tree");
    assert_eq!(t.nodes[ROOT].parent, None, "{ctx}: root has parent");
    assert_eq!(t.nodes[ROOT].depth, 0, "{ctx}: root depth != 0");
    assert_eq!(t.nodes[ROOT].end, t.nodes.len(), "{ctx}: root.end != nodes.len()");

    let mut ids = HashSet::with_capacity(t.nodes.len());
    for (i, node) in t.nodes.iter().enumerate() {
        assert!(
            ids.insert(node.id),
            "{ctx}: duplicate NodeId {} at node {i} ({:?})",
            node.id,
            node.label
        );
        assert!(
            node.end > i && node.end <= t.nodes.len(),
            "{ctx}: node {i} invalid end={} (len={})",
            node.end,
            t.nodes.len()
        );
        assert!(
            node.own.start <= node.own.end && node.own.end <= n_lines + 1,
            "{ctx}: node {i} invalid own {:?}",
            node.own
        );
        assert!(
            node.span.start <= node.span.end && node.span.end <= n_lines + 1,
            "{ctx}: node {i} invalid span {:?}",
            node.span
        );
        let mut prev_end = i + 1;
        for &c in &node.children {
            assert!(c >= prev_end && c < node.end, "{ctx}: child {c} out of preorder range {prev_end}..{}", node.end);
            assert_eq!(t.nodes[c].parent, Some(i), "{ctx}: child {c} parent mismatch");
            assert_eq!(t.nodes[c].depth, node.depth + 1, "{ctx}: child {c} depth mismatch");
            assert!(t.nodes[c].end <= node.end, "{ctx}: child {c} end exceeds parent {i} end");
            prev_end = t.nodes[c].end;
        }
        assert_eq!(t.find(node.id), Some(i), "{ctx}: Tree::find mismatch for node {i}");
    }

    for line in 0..=n_lines {
        let hit = t.at_line(line);
        assert!(hit < t.nodes.len(), "{ctx}: at_line({line}) = {hit} out of bounds");
    }
}

fn count_board_cards(board: &Board) -> usize {
    fn walk(card: &board::Card) -> usize {
        1 + card.subtasks.iter().map(walk).sum::<usize>()
    }
    board.columns.iter().flat_map(|c| c.cards.iter()).map(walk).sum()
}

fn verify_board_invariants(doc: &Doc, t: &Tree, board: &Board, expanded: &HashSet<NodeId>, ctx: &str) {
    if let Some(h) = board.header {
        assert_eq!(h, ROOT, "{ctx}: board header must be ROOT");
        assert!(matches!(t.nodes[h].kind, NodeKind::Heading { level: 1, .. }), "{ctx}: board header not H1");
        let _ = board::header_preamble(doc, t, board);
    }

    let mut seen_headings = HashSet::new();
    let mut seen_cards = HashSet::new();

    fn check_card(
        t: &Tree,
        board: &Board,
        expanded: &HashSet<NodeId>,
        col_idx: usize,
        expected_parent: SlotParent,
        idx_in_parent: usize,
        card: &board::Card,
        seen_cards: &mut HashSet<usize>,
        ctx: &str,
    ) {
        assert!(card.node < t.nodes.len(), "{ctx}: card node out of bounds");
        assert!(board::is_task(t, card.node), "{ctx}: card {} is not a task", card.node);
        assert!(seen_cards.insert(card.node), "{ctx}: duplicate card node {}", card.node);
        assert!(board.card(card.node).is_some(), "{ctx}: Board::card missing {}", card.node);
        assert_eq!(board.find_card_column(card.node), Some(col_idx), "{ctx}: find_card_column mismatch for {}", card.node);
        assert_eq!(
            board.find_card_slot(card.node),
            Some((expected_parent, idx_in_parent)),
            "{ctx}: find_card_slot mismatch for {}",
            card.node
        );
        assert_eq!(card.subtask_dots(t).len(), card.subtasks.len(), "{ctx}: subtask_dots len mismatch");
        let _ = board::ancestors_to_expand(t, board, card.node);
        let _ = board::is_card_visible(t, board, expanded, card.node);
        let _ = board::item_of(t, board, expanded, card.node);
        if let map::Body::Runs(runs) = &t.nodes[card.node].body {
            let _ = board::split_card_edge_tags(runs);
        }
        for (si, sub) in card.subtasks.iter().enumerate() {
            check_card(t, board, expanded, col_idx, SlotParent::Card(card.node), si, sub, seen_cards, ctx);
        }
    }

    for (ci, col) in board.columns.iter().enumerate() {
        assert!(col.heading < t.nodes.len(), "{ctx}: column heading out of bounds");
        assert!(board::is_heading(t, col.heading), "{ctx}: column heading {} is not a heading", col.heading);
        assert!(seen_headings.insert(col.heading), "{ctx}: duplicate column heading {}", col.heading);
        assert_eq!(board.find_column(col.heading), Some(ci), "{ctx}: find_column mismatch");
        let _ = col.visible_cards(t, expanded, None);
        let _ = col.all_cards();
        let (done, total) = col.stats(t);
        assert!(done <= total && total == col.cards.len(), "{ctx}: invalid column stats");
        for (ki, card) in col.cards.iter().enumerate() {
            check_card(t, board, expanded, ci, SlotParent::Column(ci), ki, card, &mut seen_cards, ctx);
        }
    }

    let lanes = board.swimlanes(t, BoardFilters::default(), &[]);
    for col in &board.columns {
        let _ = col.visible_cards_in_lanes(t, expanded, None, BoardFilters::default(), &lanes);
    }
    let _ = board.all_board_tags(t);
    let _ = board.primary_tags(t);
    let _ = board::default_selection(board);

    for &id in expanded {
        assert!(t.find(id).is_some(), "{ctx}: stale NodeId {id} left in board expanded set");
    }
}

// ---------- Suite 1: writer.rs + format.rs fuzzer ----------

const ALL_FMTS: [Fmt; 12] = [
    Fmt::Bold,
    Fmt::Italic,
    Fmt::Strike,
    Fmt::Code,
    Fmt::Link,
    Fmt::Wiki,
    Fmt::Heading,
    Fmt::Bullet,
    Fmt::Number,
    Fmt::Task,
    Fmt::Quote,
    Fmt::Table,
];

const PAIR_CHARS: [char; 11] = ['(', ')', '[', ']', '"', '`', '*', '_', 'a', 'é', '🚀'];

const SNIPPETS: [&str; 12] = [
    "café",
    "🚀",
    "日本語",
    " | ",
    "- [ ] ",
    "1. ",
    "> ",
    "## ",
    "**bold**",
    "`code`",
    "[[Note#Sec]]",
    "\n",
];

fn validate_and_apply_format_edit(edit: &mut TextEdit, ed: Edit, history: &mut Vec<String>, ctx: &str) {
    let text = &edit.text;
    assert!(
        ed.start <= ed.end && ed.end <= text.len(),
        "{ctx}: Edit range {}..{} out of bounds for len {}",
        ed.start,
        ed.end,
        text.len()
    );
    assert!(
        text.is_char_boundary(ed.start) && text.is_char_boundary(ed.end),
        "{ctx}: Edit range {}..{} splits UTF-8 char in {text:?}",
        ed.start,
        ed.end
    );
    let expected = format!("{}{}{}", &text[..ed.start], ed.insert, &text[ed.end..]);
    assert!(
        ed.sel.0 <= expected.len() && ed.sel.1 <= expected.len(),
        "{ctx}: Edit sel {:?} out of bounds for new len {} (ed={ed:?})",
        ed.sel,
        expected.len()
    );
    assert!(
        expected.is_char_boundary(ed.sel.0) && expected.is_char_boundary(ed.sel.1),
        "{ctx}: Edit sel {:?} splits UTF-8 char in {expected:?}",
        ed.sel
    );

    let unchanged = (ed.start == ed.end && ed.insert.is_empty())
        || text.get(ed.start..ed.end).is_some_and(|slice| slice == ed.insert);
    if unchanged {
        edit.set_selection(ed.sel.0, ed.sel.1);
    } else {
        edit.undo_group(|e| {
            e.set_selection(ed.start, ed.end);
            e.insert(&ed.insert);
            e.set_selection(ed.sel.0, ed.sel.1);
        });
        assert_eq!(edit.text, expected, "{ctx}: TextEdit mismatch after Edit");
        history.push(edit.text.clone());
    }
    assert!(
        edit.anchor <= edit.text.len()
            && edit.focus <= edit.text.len()
            && edit.text.is_char_boundary(edit.anchor)
            && edit.text.is_char_boundary(edit.focus),
        "{ctx}: TextEdit caret ({}, {}) invalid for len {}",
        edit.anchor,
        edit.focus,
        edit.text.len()
    );
}

#[test]
fn fuzz_writer_and_format() {
    let ink = test_ink();
    let steps_per_run = 100;

    for &seed in &SEEDS {
        for (ci, &corpus) in MARKDOWN_CORPORA.iter().enumerate() {
            let mut rng = Rng::new(seed ^ ((ci as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15)));
            let mut edit = TextEdit::new(corpus);
            edit.set_selection(0, 0);
            let mut history = vec![edit.text.clone()];

            verify_writer_style(&edit.text, &ink, &format!("writer init seed={seed:#x} corpus={ci}"));
            let doc0 = blocks::build(&edit.text);
            verify_doc_invariants(&doc0, &edit.text, &format!("writer init seed={seed:#x} corpus={ci}"));

            for step in 0..steps_per_run {
                let (a, b) = pick_selection(&mut rng, &edit.text);
                let text = edit.text.clone();
                let op = rng.usize(100);
                let (label, maybe_ed): (&str, Option<Edit>) = match op {
                    0..=11 => ("enter", writer::enter(&text, a, b)),
                    12..=23 => ("tab", writer::tab(&text, a, b)),
                    24..=35 => ("shift_tab", writer::shift_tab(&text, a, b)),
                    36..=44 => {
                        let lvl = rng.usize(7);
                        ("heading", Some(writer::heading(&text, a, lvl)))
                    }
                    45..=56 => {
                        let ch = *rng.pick(&PAIR_CHARS);
                        ("auto_pair", writer::auto_pair(&text, a, b, ch))
                    }
                    57..=64 => ("pair_backspace", writer::pair_backspace(&text, a, b)),
                    65..=70 => ("toggle_checkbox", writer::toggle_checkbox(&text, a, b)),
                    71..=76 => ("move_lines", writer::move_lines(&text, a, b, rng.bool())),
                    77..=92 => {
                        let fmt = *rng.pick(&ALL_FMTS);
                        // Avoid runaway table/line growth on huge buffers.
                        if fmt == Fmt::Table && text.len() > 6000 {
                            ("format::Bold", Some(format::apply(&text, a, b, Fmt::Bold)))
                        } else {
                            ("format::apply", Some(format::apply(&text, a, b, fmt)))
                        }
                    }
                    93..=96 => {
                        // Plain UTF-8 insertion (bounded).
                        if text.len() < 6000 {
                            let (lo, hi) = (a.min(b), a.max(b));
                            let ins = (*rng.pick(&SNIPPETS)).to_string();
                            let caret = lo + ins.len();
                            ("raw_insert", Some(Edit { start: lo, end: hi, insert: ins, sel: (caret, caret) }))
                        } else {
                            ("noop_cap", None)
                        }
                    }
                    _ => {
                        // Plain char-boundary deletion when non-empty.
                        let (lo, hi) = (a.min(b), a.max(b));
                        if lo < hi {
                            ("raw_delete", Some(Edit { start: lo, end: hi, insert: String::new(), sel: (lo, lo) }))
                        } else {
                            ("noop_empty_del", None)
                        }
                    }
                };

                let ctx = format!("writer seed={seed:#x} corpus={ci} step={step} op={label} sel=({a},{b})");
                if let Some(ed) = maybe_ed {
                    validate_and_apply_format_edit(&mut edit, ed, &mut history, &ctx);
                }

                // Exercise style, inspection, slot cycling, word count, and block parsing.
                let cur = &edit.text;
                let focus = edit.focus;
                verify_writer_style(cur, &ink, &ctx);
                let _ = writer::active_formats(cur, focus);
                let _ = writer::link_at_caret(cur, focus);
                if let Some(tr) = writer::ac_trigger(cur, focus) {
                    assert!(
                        tr.start <= tr.end && tr.end <= cur.len() && cur.is_char_boundary(tr.start) && cur.is_char_boundary(tr.end),
                        "{ctx}: invalid AcTrigger span {:?}",
                        tr
                    );
                    let _ = writer::omit_span(cur, tr.start..tr.end, tr.kind);
                }
                for slot in writer::completion_slots(cur) {
                    assert!(
                        slot.outer.start <= slot.inner.start
                            && slot.inner.start <= slot.inner.end
                            && slot.inner.end <= slot.outer.end
                            && slot.outer.end <= cur.len()
                            && cur.is_char_boundary(slot.inner.start)
                            && cur.is_char_boundary(slot.inner.end)
                            && cur.is_char_boundary(slot.outer.start)
                            && cur.is_char_boundary(slot.outer.end),
                        "{ctx}: invalid CompletionSlot {:?}",
                        slot
                    );
                }
                if let Some((sa, sb)) = writer::next_completion_slot(cur, edit.anchor, edit.focus, rng.bool(), if rng.bool() { SlotTabMode::Sheet } else { SlotTabMode::MapInline }) {
                    assert!(
                        sa <= sb && sb <= cur.len() && cur.is_char_boundary(sa) && cur.is_char_boundary(sb),
                        "{ctx}: invalid next_completion_slot ({sa}, {sb})"
                    );
                }
                let total = writer::count(cur);
                let all_words = writer::count_words_range(cur, 0, cur.len());
                assert_eq!(total.words, all_words, "{ctx}: count_words_range(0..len) != count.words");
                let _ = writer::count_words_range(cur, edit.anchor, edit.focus);
                let doc = blocks::build(cur);
                verify_doc_invariants(&doc, cur, &ctx);
            }

            verify_undo_redo_roundtrip(&mut edit, &history, &format!("writer seed={seed:#x} corpus={ci}"));
        }
    }
}

// ---------- Suite 2: map.rs + map_fold.rs fuzzer ----------

const MAP_LABELS: [&str; 10] = [
    "Renamed Node",
    "Café & 日本語 🚀",
    "Alpha [[Wiki]] #tag",
    "Line one\nLine two",
    "Item with **bold** and `code`",
    "Task with [link](https://example.com)",
    "Edge — punctuation…",
    "   Trimmed   ",
    "Sub-branch ✨",
    "123 numeric start",
];

const ALL_NEW_KINDS: [NewKind; 10] = [
    NewKind::Paragraph,
    NewKind::Heading(1),
    NewKind::Heading(2),
    NewKind::Heading(3),
    NewKind::Heading(4),
    NewKind::Heading(5),
    NewKind::Heading(6),
    NewKind::Bullet,
    NewKind::Number,
    NewKind::Task,
];

const ALL_STEPS: [Step; 4] = [Step::Up, Step::Down, Step::Out, Step::In];

#[test]
fn fuzz_map_and_fold() {
    let steps_per_run = 80;

    for &seed in &SEEDS {
        for (ci, &corpus) in MARKDOWN_CORPORA.iter().enumerate() {
            let mut rng = Rng::new(seed ^ ((ci as u64 + 17).wrapping_mul(0x517c_c1b7_2722_0a95)));
            let mut edit = TextEdit::new(corpus);
            edit.set_selection(0, 0);
            let mut history = vec![edit.text.clone()];

            let mut doc = blocks::build(&edit.text);
            let mut tree = map::build(&doc, &edit.text, "Fuzz.md");
            verify_tree_invariants(&tree, &edit.text, &format!("map init seed={seed:#x} corpus={ci}"));

            let mut folds: Folds = tree.initial_folds().into_iter().collect();
            let mut ever_folded: HashSet<NodeId> = tree.initial_folds().into_iter().collect();
            let mut selected: NodeId = tree.nodes[ROOT].id;

            for step in 0..steps_per_run {
                let src = edit.text.clone();
                let n_nodes = tree.nodes.len();
                let i = rng.usize(n_nodes);
                let op = rng.usize(100);
                let mut moved_id: Option<NodeId> = None;

                let (label, maybe_splice): (&str, Option<Splice>) = match op {
                    0..=11 => {
                        let _ = map::in_place(&src, &tree, i);
                        let text = *rng.pick(&MAP_LABELS);
                        ("rename", map::rename(&src, &tree, i, text))
                    }
                    12..=23 => {
                        if src.len() > 6000 {
                            ("add_child_cap", None)
                        } else {
                            let at = Add::Child(i);
                            let ks = map::kinds(&src, &tree, at);
                            let kind = if rng.bool() {
                                map::default_kind(&tree, at).ok()
                            } else {
                                let allowed: Vec<NewKind> = ALL_NEW_KINDS.iter().copied().filter(|&k| ks.has(k)).collect();
                                if allowed.is_empty() { None } else { Some(*rng.pick(&allowed)) }
                            };
                            let text = *rng.pick(&MAP_LABELS);
                            ("add_child", kind.and_then(|k| map::add(&src, &tree, at, k, text).ok()))
                        }
                    }
                    24..=34 => {
                        if src.len() > 6000 {
                            ("add_sibling_cap", None)
                        } else {
                            let at = if rng.bool() { Add::After(i) } else { Add::Before(i) };
                            let ks = map::kinds(&src, &tree, at);
                            let kind = if rng.bool() {
                                map::default_kind(&tree, at).ok()
                            } else {
                                let allowed: Vec<NewKind> = ALL_NEW_KINDS.iter().copied().filter(|&k| ks.has(k)).collect();
                                if allowed.is_empty() { None } else { Some(*rng.pick(&allowed)) }
                            };
                            let text = *rng.pick(&MAP_LABELS);
                            ("add_sibling", kind.and_then(|k| map::add(&src, &tree, at, k, text).ok()))
                        }
                    }
                    35..=42 => {
                        if n_nodes > 3 {
                            ("delete", map::delete(&src, &tree, i).ok().map(|(s, _)| s))
                        } else {
                            ("delete_skip_small", None)
                        }
                    }
                    43..=50 => ("toggle_task", map::toggle_task(&src, &tree, i)),
                    51..=58 => {
                        let to = *rng.pick(&ALL_NEW_KINDS);
                        ("convert_kind", map::convert_kind(&src, &tree, i, to).ok())
                    }
                    59..=71 => {
                        // Guided move_to via map::zone.
                        let target = rng.usize(n_nodes);
                        let at = match rng.usize(3) {
                            0 => Add::Child(target),
                            1 => Add::Before(target),
                            _ => Add::After(target),
                        };
                        if map::zone(&tree, i, at).is_ok() {
                            let res = map::move_to(&src, &tree, i, at).ok();
                            if res.is_some() {
                                moved_id = Some(tree.nodes[i].id);
                            }
                            ("move_to", res)
                        } else {
                            ("zone_refused", None)
                        }
                    }
                    72..=79 => {
                        let dir = *rng.pick(&ALL_STEPS);
                        let res = map::step(&tree, i, dir).and_then(|at| map::move_to(&src, &tree, i, at)).ok();
                        if res.is_some() {
                            moved_id = Some(tree.nodes[i].id);
                        }
                        ("step", res)
                    }
                    80..=85 => {
                        let lvl = 1 + rng.usize(6);
                        ("set_level", map::set_level(&src, &tree, i, lvl).ok())
                    }
                    86..=90 => {
                        let layout = *rng.pick(&Layout::ALL);
                        ("layout_splice", map::layout_splice(&src, layout).ok())
                    }
                    91..=93 => {
                        if src.len() < 5000 {
                            let from = rng.usize(n_nodes);
                            let clip = map::markdown(&src, &tree, from, rng.bool());
                            let at = match rng.usize(3) {
                                0 => Add::Child(i),
                                1 => Add::Before(i),
                                _ => Add::After(i),
                            };
                            ("paste", map::paste(&src, &tree, at, &clip).ok())
                        } else {
                            ("paste_cap", None)
                        }
                    }
                    94 => {
                        if src.len() < 5000 {
                            let at = if rng.bool() { Add::Child(i) } else { Add::After(i) };
                            ("add_block", map::add_block(&src, &tree, at, "![img](attachments/shot.png)").ok())
                        } else {
                            ("add_block_cap", None)
                        }
                    }
                    95 => {
                        if n_nodes > 5 {
                            let j = rng.usize(n_nodes);
                            let target = rng.usize(n_nodes);
                            let at = match rng.usize(3) {
                                0 => Add::Child(target),
                                1 => Add::Before(target),
                                _ => Add::After(target),
                            };
                            ("move_many_to", map::move_many_to(&src, &tree, &[i, j], at).ok())
                        } else {
                            ("move_many_skip", None)
                        }
                    }
                    96 => {
                        if n_nodes > 6 {
                            let j = rng.usize(n_nodes);
                            ("delete_many", map::delete_many(&src, &tree, &[i, j]).ok())
                        } else {
                            ("delete_many_skip", None)
                        }
                    }
                    97 => {
                        let j = rng.usize(n_nodes);
                        ("toggle_tasks_many", map::toggle_tasks_many(&src, &tree, &[i, j]))
                    }
                    _ => {
                        // Fold/unfold mutation on `Folds`.
                        let sides = map_fold::sides(&tree);
                        let dir = if i == ROOT && rng.bool() {
                            Some(if rng.bool() { Dir::Right } else { Dir::Left })
                        } else {
                            None
                        };
                        if rng.bool() && !tree.nodes[i].children.is_empty() {
                            folds.set(&tree, &sides, i, dir, rng.bool());
                            ever_folded.insert(tree.nodes[i].id);
                        } else {
                            folds.open_to(&tree, i);
                            // After open_to(i), no ancestor of i hides its child on the path to i.
                            let mut cur = i;
                            while cur != ROOT {
                                assert!(
                                    !folds.hides(&tree, &sides, cur),
                                    "map seed={seed:#x} corpus={ci} step={step}: open_to({i}) left ancestor hiding {cur}"
                                );
                                cur = tree.nodes[cur].parent.unwrap();
                            }
                        }
                        ("fold_op", None)
                    }
                };

                let ctx = format!("map seed={seed:#x} corpus={ci} step={step} op={label} node={i}");

                if let Some(s) = maybe_splice {
                    let next_src = apply_splice_to_text_edit(&mut edit, &s, &ctx);
                    if next_src != src {
                        history.push(next_src.clone());
                    }
                    let next_doc = blocks::build(&next_src);
                    verify_doc_invariants(&next_doc, &next_src, &ctx);
                    let next_tree = map::build(&next_doc, &next_src, "Fuzz.md");
                    verify_tree_invariants(&next_tree, &next_src, &ctx);

                    // Verify `map::follow` returns only valid NodeIds in `next_tree`.
                    for old_node in &tree.nodes {
                        if let Some(followed) = map::follow(&tree, &next_tree, &s, old_node.id) {
                            assert!(
                                next_tree.find(followed).is_some(),
                                "{ctx}: map::follow returned non-existent NodeId {followed} for old node {:?}",
                                old_node.label
                            );
                        }
                    }

                    // A moved node must survive `map::follow` into `next_tree`.
                    if let Some(mid) = moved_id {
                        let followed = map::follow(&tree, &next_tree, &s, mid);
                        assert!(
                            followed.and_then(|id| next_tree.find(id)).is_some(),
                            "{ctx}: moved node id={mid} lost by map::follow (splice={s:?})"
                        );
                    }

                    if let Some(fline) = s.focus {
                        assert!(next_tree.at_line(fline) < next_tree.nodes.len(), "{ctx}: focus line invalid");
                    }

                    // Update selection & folds via `follow` and verify invariants.
                    selected = map::follow(&tree, &next_tree, &s, selected)
                        .unwrap_or_else(|| next_tree.nodes[next_tree.at_line(s.lines.start)].id);
                    let sel_idx = next_tree
                        .find(selected)
                        .unwrap_or_else(|| panic!("{ctx}: followed selected NodeId missing from next_tree"));
                    folds.follow(&tree, &next_tree, sel_idx, |id| map::follow(&tree, &next_tree, &s, id));
                    for node in &next_tree.nodes {
                        if folds.whole(node.id) {
                            ever_folded.insert(node.id);
                        }
                    }
                    for &fid in &ever_folded {
                        if folds.whole(fid) {
                            let idx = next_tree.find(fid).unwrap_or_else(|| {
                                panic!("{ctx}: Folds::follow kept stale folded NodeId {fid}")
                            });
                            assert!(
                                !next_tree.nodes[idx].children.is_empty(),
                                "{ctx}: Folds::follow kept childless node {idx} folded"
                            );
                        }
                    }

                    doc = next_doc;
                    tree = next_tree;
                }
            }

            // Byte-exact undo/redo round-trip AND verify `map::diff` + `map::follow` at each undo/redo step.
            let roundtrip_ctx = format!("map undo/redo seed={seed:#x} corpus={ci}");
            assert_eq!(&edit.text, history.last().unwrap(), "{roundtrip_ctx}: tail mismatch");
            let mut cur_tree = tree;
            for k in (0..history.len() - 1).rev() {
                let before = edit.text.clone();
                edit.undo();
                assert_eq!(edit.text, history[k], "{roundtrip_ctx}: undo mismatch at {k}");
                let s = map::diff(&before, &edit.text);
                let next_doc = blocks::build(&edit.text);
                let next_tree = map::build(&next_doc, &edit.text, "Fuzz.md");
                verify_tree_invariants(&next_tree, &edit.text, &roundtrip_ctx);
                selected = map::follow(&cur_tree, &next_tree, &s, selected)
                    .unwrap_or_else(|| next_tree.nodes[next_tree.at_line(s.lines.start)].id);
                let sel_idx = next_tree.find(selected).expect("selected valid after undo");
                folds.follow(&cur_tree, &next_tree, sel_idx, |id| map::follow(&cur_tree, &next_tree, &s, id));
                cur_tree = next_tree;
            }
            for (k, expected) in history.iter().enumerate().skip(1) {
                let before = edit.text.clone();
                edit.redo();
                assert_eq!(&edit.text, expected, "{roundtrip_ctx}: redo mismatch at {k}");
                let s = map::diff(&before, &edit.text);
                let next_doc = blocks::build(&edit.text);
                let next_tree = map::build(&next_doc, &edit.text, "Fuzz.md");
                verify_tree_invariants(&next_tree, &edit.text, &roundtrip_ctx);
                selected = map::follow(&cur_tree, &next_tree, &s, selected)
                    .unwrap_or_else(|| next_tree.nodes[next_tree.at_line(s.lines.start)].id);
                let sel_idx = next_tree.find(selected).expect("selected valid after redo");
                folds.follow(&cur_tree, &next_tree, sel_idx, |id| map::follow(&cur_tree, &next_tree, &s, id));
                cur_tree = next_tree;
            }
            let _ = doc;
        }
    }
}

// ---------- Suite 3: board.rs fuzzer ----------

const BOARD_COL_TITLES: [&str; 6] = [
    "QA & Polish",
    "Shipped 🚀",
    "確認中",
    "Next Sprint",
    "Icebox — café",
    "Blocked",
];

const BOARD_TASKS: [&str; 6] = [
    "- [ ] New task #ui",
    "- [ ] Fix edge case 🚀 #bug",
    "- [x] Pre-checked task #done",
    "- [ ] Multi-line task #core\n  Card body note",
    "- [ ] 日本語タスク #i18n",
    "- [ ] Task with [[Link]] #docs",
];

const BOARD_TAGS: [&str; 5] = ["ui", "bug", "core", "eng", "release"];

#[test]
fn fuzz_board() {
    let steps_per_run = 80;

    for &seed in &SEEDS {
        for (ci, &corpus) in KANBAN_CORPORA.iter().enumerate() {
            let mut rng = Rng::new(seed ^ ((ci as u64 + 31).wrapping_mul(0xfeed_face_1234_5678)));
            let mut edit = TextEdit::new(corpus);
            edit.set_selection(0, 0);
            let mut history = vec![edit.text.clone()];

            let init_ctx = format!("board init seed={seed:#x} corpus={ci}");
            assert!(board::is_kanban_text(&edit.text), "{init_ctx}: corpus not kanban");
            let mut doc = blocks::build(&edit.text);
            assert!(board::is_kanban(&doc), "{init_ctx}: doc not kanban");
            let mut tree = map::build(&doc, &edit.text, "Board.md");
            let mut brd = board::build(&tree);
            let mut expanded: HashSet<NodeId> = HashSet::new();
            verify_board_invariants(&doc, &tree, &brd, &expanded, &init_ctx);

            for step in 0..steps_per_run {
                let src = edit.text.clone();
                let all_cards: Vec<usize> = brd.columns.iter().flat_map(|c| c.all_cards()).collect();
                let total_cards_before = count_board_cards(&brd);
                let total_cols_before = brd.columns.len();
                let op = rng.usize(100);

                #[derive(Clone, Copy)]
                enum Expect {
                    Any,
                    PreserveCardsAndCols(NodeId),
                    PreserveColsAndCardsOnColMove(NodeId),
                    PreserveCardsMulti,
                }

                let mut expect = Expect::Any;

                let (label, maybe_splice): (&str, Option<Splice>) = match op {
                    0..=10 => {
                        if brd.columns.len() < 7 {
                            let title = *rng.pick(&BOARD_COL_TITLES);
                            ("new_column_splice", board::new_column_splice(&src, &tree, title))
                        } else {
                            ("new_column_cap", None)
                        }
                    }
                    11..=22 => {
                        if !brd.columns.is_empty() && total_cards_before < 35 {
                            let col = rng.pick(&brd.columns);
                            let raw = *rng.pick(&BOARD_TASKS);
                            ("new_task_splice", board::new_task_splice(&src, &tree, col.heading, raw))
                        } else {
                            ("new_task_cap", None)
                        }
                    }
                    23..=44 => {
                        // Single card or subtask move via `board::slot_add` / `nearest_allowed` -> `map::move_to`.
                        if !all_cards.is_empty() && !brd.columns.is_empty() {
                            let held = *rng.pick(&all_cards);
                            let parent = if rng.bool() || all_cards.len() < 2 {
                                SlotParent::Column(rng.usize(brd.columns.len()))
                            } else {
                                SlotParent::Card(*rng.pick(&all_cards))
                            };
                            let rest_len = brd.rest(parent, Some(held)).len();
                            let raw_slot = Slot { parent, index: rng.usize(rest_len + 1) };
                            let _ = board::is_same_slot(&brd, held, raw_slot);
                            let slot = board::nearest_allowed(&brd, &tree, held, raw_slot);
                            if let Some(s_ok) = slot {
                                match board::slot_add(&brd, &tree, held, s_ok) {
                                    Ok(add) => match map::move_to(&src, &tree, held, add) {
                                        Ok(sp) => {
                                            expect = Expect::PreserveCardsAndCols(tree.nodes[held].id);
                                            ("card_move", Some(sp))
                                        }
                                        Err(_) => ("card_move_refused", None),
                                    },
                                    Err(why) => panic!(
                                        "board seed={seed:#x} corpus={ci} step={step}: nearest_allowed returned slot {s_ok:?} rejected by slot_add ({why:?})"
                                    ),
                                }
                            } else {
                                let _ = board::slot_refusal(&brd, &tree, held, raw_slot);
                                ("card_move_none_allowed", None)
                            }
                        } else {
                            ("card_move_empty", None)
                        }
                    }
                    45..=56 => {
                        // Column move via `board::column_add` -> `map::move_to`.
                        if brd.columns.len() >= 2 {
                            let col_idx = rng.usize(brd.columns.len());
                            let held_h = brd.columns[col_idx].heading;
                            let target_col = rng.usize(brd.columns.len());
                            let _ = board::is_same_column_slot(&brd, held_h, target_col);
                            match board::column_add(&brd, &tree, held_h, target_col) {
                                Ok(add) => match map::move_to(&src, &tree, held_h, add) {
                                    Ok(sp) => {
                                        expect = Expect::PreserveColsAndCardsOnColMove(tree.nodes[held_h].id);
                                        ("column_move", Some(sp))
                                    }
                                    Err(_) => ("column_move_refused", None),
                                },
                                Err(_) => ("column_add_refused", None),
                            }
                        } else {
                            ("column_move_single", None)
                        }
                    }
                    57..=63 => {
                        // Multi-card move via `board::move_cards_to_slot`.
                        if all_cards.len() >= 2 && !brd.columns.is_empty() {
                            let a = *rng.pick(&all_cards);
                            let b = *rng.pick(&all_cards);
                            let ci_t = rng.usize(brd.columns.len());
                            let slot = Slot {
                                parent: SlotParent::Column(ci_t),
                                index: rng.usize(brd.columns[ci_t].cards.len() + 1),
                            };
                            match board::move_cards_to_slot(&src, &tree, &brd, &[a, b], slot) {
                                Ok(sp) => {
                                    expect = Expect::PreserveCardsMulti;
                                    ("move_cards_many", Some(sp))
                                }
                                Err(_) => ("move_cards_many_refused", None),
                            }
                        } else {
                            ("move_cards_many_skip", None)
                        }
                    }
                    64..=69 => {
                        // Multi-column move via `board::move_columns_to_slot`.
                        if brd.columns.len() >= 3 {
                            let h0 = brd.columns[rng.usize(brd.columns.len())].heading;
                            let h1 = brd.columns[rng.usize(brd.columns.len())].heading;
                            let target = rng.usize(brd.columns.len());
                            match board::move_columns_to_slot(&src, &tree, &brd, &[h0, h1], target) {
                                Ok(sp) => {
                                    expect = Expect::PreserveCardsMulti;
                                    ("move_columns_many", Some(sp))
                                }
                                Err(_) => ("move_columns_many_refused", None),
                            }
                        } else {
                            ("move_columns_many_skip", None)
                        }
                    }
                    70..=77 => {
                        // Toggle task completion on a card.
                        if !all_cards.is_empty() {
                            let c = *rng.pick(&all_cards);
                            ("toggle_task", map::toggle_task(&src, &tree, c))
                        } else {
                            ("toggle_task_empty", None)
                        }
                    }
                    78..=83 => {
                        // Update tags via `set_cards_tags_splice`.
                        if !all_cards.is_empty() {
                            let c = *rng.pick(&all_cards);
                            let tag = (*rng.pick(&BOARD_TAGS)).to_string();
                            let sp = if rng.bool() {
                                board::set_cards_tags_splice(&src, &tree, &[c], &[tag], &[])
                            } else {
                                board::set_cards_tags_splice(&src, &tree, &[c], &[], &[tag])
                            };
                            ("set_cards_tags", sp)
                        } else {
                            ("set_cards_tags_empty", None)
                        }
                    }
                    84..=89 => {
                        // Rename a card or column heading.
                        if !all_cards.is_empty() && rng.bool() {
                            let c = *rng.pick(&all_cards);
                            let txt = *rng.pick(&MAP_LABELS);
                            ("rename_card", map::rename(&src, &tree, c, txt))
                        } else if !brd.columns.is_empty() {
                            let h = rng.pick(&brd.columns).heading;
                            let txt = *rng.pick(&BOARD_COL_TITLES);
                            ("rename_col", map::rename(&src, &tree, h, txt))
                        } else {
                            ("rename_empty", None)
                        }
                    }
                    90..=94 => {
                        // Delete a card/subtask when enough cards remain.
                        if all_cards.len() > 2 {
                            let c = *rng.pick(&all_cards);
                            ("delete_card", map::delete(&src, &tree, c).ok().map(|(s, _)| s))
                        } else {
                            ("delete_card_skip", None)
                        }
                    }
                    _ => {
                        // Expand/collapse a card with subtasks (or any card).
                        let with_subs: Vec<usize> = all_cards
                            .iter()
                            .copied()
                            .filter(|&c| brd.card(c).is_some_and(|card| !card.subtasks.is_empty()))
                            .collect();
                        if let Some(&c) = if !with_subs.is_empty() { Some(rng.pick(&with_subs)) } else { all_cards.first() } {
                            let id = tree.nodes[c].id;
                            if !expanded.remove(&id) {
                                expanded.insert(id);
                            }
                        }
                        ("toggle_expand", None)
                    }
                };

                let ctx = format!("board seed={seed:#x} corpus={ci} step={step} op={label}");

                if let Some(s) = maybe_splice {
                    let was_expanded = expanded.clone();
                    let next_src = apply_splice_to_text_edit(&mut edit, &s, &ctx);
                    if next_src != src {
                        history.push(next_src.clone());
                    }
                    assert!(
                        board::is_kanban_text(&next_src),
                        "{ctx}: kanban front matter lost! src:\n{next_src}"
                    );
                    let next_doc = blocks::build(&next_src);
                    assert!(board::is_kanban(&next_doc), "{ctx}: blocks::Doc lost kanban flag");
                    let next_tree = map::build(&next_doc, &next_src, "Board.md");
                    verify_tree_invariants(&next_tree, &next_src, &ctx);
                    let next_brd = board::build(&next_tree);

                    // Track expanded subtasks across edits identically to `board_follow_expanded`.
                    expanded = expanded
                        .iter()
                        .filter_map(|&id| map::follow(&tree, &next_tree, &s, id))
                        .collect();

                    verify_board_invariants(&next_doc, &next_tree, &next_brd, &expanded, &ctx);

                    match expect {
                        Expect::Any => {}
                        Expect::PreserveCardsAndCols(moved_id) => {
                            assert_eq!(
                                count_board_cards(&next_brd),
                                total_cards_before,
                                "{ctx}: card count changed across card move!\nbefore:\n{src}\nafter:\n{next_src}"
                            );
                            assert_eq!(
                                next_brd.columns.len(),
                                total_cols_before,
                                "{ctx}: column count changed across card move"
                            );
                            let followed = map::follow(&tree, &next_tree, &s, moved_id)
                                .unwrap_or_else(|| panic!("{ctx}: moved card NodeId {moved_id} lost by map::follow"));
                            let new_idx = next_tree.find(followed).expect("followed id in next_tree");
                            assert!(
                                next_brd.card(new_idx).is_some(),
                                "{ctx}: moved card landed on non-card node {new_idx}"
                            );
                            if was_expanded.contains(&moved_id) {
                                assert!(
                                    expanded.contains(&followed),
                                    "{ctx}: expanded state lost for moved card {moved_id} -> {followed}"
                                );
                            }
                        }
                        Expect::PreserveColsAndCardsOnColMove(moved_col_id) => {
                            assert_eq!(
                                next_brd.columns.len(),
                                total_cols_before,
                                "{ctx}: column count changed across column move"
                            );
                            assert_eq!(
                                count_board_cards(&next_brd),
                                total_cards_before,
                                "{ctx}: card count changed across column move"
                            );
                            let followed = map::follow(&tree, &next_tree, &s, moved_col_id)
                                .unwrap_or_else(|| panic!("{ctx}: moved column NodeId {moved_col_id} lost by map::follow"));
                            let new_idx = next_tree.find(followed).expect("followed col id in next_tree");
                            assert!(
                                next_brd.find_column(new_idx).is_some(),
                                "{ctx}: moved column landed on non-column node {new_idx}"
                            );
                        }
                        Expect::PreserveCardsMulti => {
                            assert_eq!(
                                count_board_cards(&next_brd),
                                total_cards_before,
                                "{ctx}: card count changed across multi-move!\nbefore:\n{src}\nafter:\n{next_src}"
                            );
                            assert_eq!(
                                next_brd.columns.len(),
                                total_cols_before,
                                "{ctx}: column count changed across multi-move"
                            );
                        }
                    }

                    doc = next_doc;
                    tree = next_tree;
                    brd = next_brd;
                }
            }

            // Byte-exact undo/redo round-trip AND board invariant + `map::diff` follow checks at every step.
            let roundtrip_ctx = format!("board undo/redo seed={seed:#x} corpus={ci}");
            assert_eq!(&edit.text, history.last().unwrap(), "{roundtrip_ctx}: tail mismatch");
            let mut cur_tree = tree;
            for k in (0..history.len() - 1).rev() {
                let before = edit.text.clone();
                edit.undo();
                assert_eq!(edit.text, history[k], "{roundtrip_ctx}: undo mismatch at {k}");
                assert!(board::is_kanban_text(&edit.text), "{roundtrip_ctx}: kanban lost on undo {k}");
                let s = map::diff(&before, &edit.text);
                let next_doc = blocks::build(&edit.text);
                let next_tree = map::build(&next_doc, &edit.text, "Board.md");
                let next_brd = board::build(&next_tree);
                expanded = expanded
                    .iter()
                    .filter_map(|&id| map::follow(&cur_tree, &next_tree, &s, id))
                    .collect();
                verify_board_invariants(&next_doc, &next_tree, &next_brd, &expanded, &roundtrip_ctx);
                cur_tree = next_tree;
            }
            for (k, expected) in history.iter().enumerate().skip(1) {
                let before = edit.text.clone();
                edit.redo();
                assert_eq!(&edit.text, expected, "{roundtrip_ctx}: redo mismatch at {k}");
                assert!(board::is_kanban_text(&edit.text), "{roundtrip_ctx}: kanban lost on redo {k}");
                let s = map::diff(&before, &edit.text);
                let next_doc = blocks::build(&edit.text);
                let next_tree = map::build(&next_doc, &edit.text, "Board.md");
                let next_brd = board::build(&next_tree);
                expanded = expanded
                    .iter()
                    .filter_map(|&id| map::follow(&cur_tree, &next_tree, &s, id))
                    .collect();
                verify_board_invariants(&next_doc, &next_tree, &next_brd, &expanded, &roundtrip_ctx);
                cur_tree = next_tree;
            }
            let _ = doc;
        }
    }
}

/// Targeted regressions for real bugs uncovered by the deterministic fuzzer.
#[test]
fn fuzz_discovered_regressions() {
    // 1. format::mark_at sliced `&text[at..at + m.len()]` inside multi-byte UTF-8 characters.
    let utf8 = "日本語 word 🚀";
    let start = "日本語 ".len();
    let end = start + "word".len();
    for fmt in [Fmt::Bold, Fmt::Italic, Fmt::Strike, Fmt::Code] {
        let ed = format::apply(utf8, start, end, fmt);
        assert!(utf8.is_char_boundary(ed.start) && utf8.is_char_boundary(ed.end));
        let next = format!("{}{}{}", &utf8[..ed.start], ed.insert, &utf8[ed.end..]);
        assert!(next.is_char_boundary(ed.sel.0) && next.is_char_boundary(ed.sel.1));
        // Also test cursor immediately after a multi-byte char (e.g. `本|` with `**`).
        let after_cjk = "日本".len();
        let ed2 = format::apply(utf8, after_cjk, after_cjk, fmt);
        let next2 = format!("{}{}{}", &utf8[..ed2.start], ed2.insert, &utf8[ed2.end..]);
        assert!(next2.is_char_boundary(ed2.sel.0) && next2.is_char_boundary(ed2.sel.1));
    }

    // 2. writer::move_lines(..., down = true) pushed selection past EOF when moving a whole-line
    //    selection (ending right after `\n`) onto the last line of the buffer.
    let lines = "alpha\nbeta\ngamma";
    let ed = writer::move_lines(lines, 11, 6, true).expect("move middle line down");
    let moved = format!("{}{}{}", &lines[..ed.start], ed.insert, &lines[ed.end..]);
    assert_eq!(moved, "alpha\ngamma\nbeta");
    assert!(ed.sel.0 <= moved.len() && ed.sel.1 <= moved.len());
    assert!(moved.is_char_boundary(ed.sel.0) && moved.is_char_boundary(ed.sel.1));

    // 3. writer::shift_tab (`writer::shift`) clamped shifted offsets against old-coordinate line
    //    starts, producing out-of-bounds or mid-UTF-8 selections across multi-line outdents.
    let indented = "    a\n    b\n    é";
    let ed = writer::shift_tab(indented, 4, 16).expect("outdent three lines");
    let outdented = format!("{}{}{}", &indented[..ed.start], ed.insert, &indented[ed.end..]);
    assert_eq!(outdented, "a\nb\né");
    assert_eq!(ed.sel, (0, 4));
    assert!(outdented.is_char_boundary(ed.sel.0) && outdented.is_char_boundary(ed.sel.1));
}
