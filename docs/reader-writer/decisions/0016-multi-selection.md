# 0016 — Multi-selection in Board and Map modes

- **Status**: Accepted
- **Date**: 2026-12-01
- **Applies to**: `behavior/board.md`, `behavior/map.md`, `behavior/keymap.md`, `desktop/src/board.rs`, `desktop/src/board_app.rs`, `desktop/src/board_drag.rs`, `desktop/src/map.rs`, `desktop/src/map_app.rs`, `desktop/src/map_drag.rs`, `desktop/src/ui/board/`, `desktop/src/ui/map.rs`

## Context

Users frequently reorganize batches of Kanban cards across columns, fold/unfold or reorder multiple Kanban columns together, and move clusters of MindMap nodes into a new parent branch. Doing these one item at a time creates repetitive single-card moves and fragments undo history.

## Best-in-class benchmark (consistency and affordance)

| Product | Keyboard range & toggle | Mouse toggle & area select | Visual affordance | Drag-and-drop & batch behavior |
| --- | --- | --- | --- | --- |
| **Linear** | `Shift+↑/↓` extends range; `x` / `Ctrl+Shift` toggles; `Esc` clears | `Ctrl/Cmd+Click` toggles; `Shift+Click` range | Primary focus ring + accent wash on additional selected cards + floating bottom action bar with count | Dragging any selected card stacks selected cards with a count badge; drops together in one action |
| **FigJam / Miro** | `Shift+Arrows` / `Shift+Click` adds to set; `Esc` clears | Drag marquee on canvas (or `Shift+Drag` when bare drag pans) | Translucent accent marquee rectangle + crisp accent outline per selected node | Dragging any selected node moves all selected nodes together preserving relative order |
| **XMind** | `Shift+Arrows` extends sibling/branch set; `Ctrl+Click` toggles | `Ctrl/Cmd+Click` toggles; drag box selects intersecting nodes | Uniform accent outline on every selected topic; root excluded from batch move/delete | Dragging a selected topic moves all selected top-level roots into the drop target in one undo step |

## Design definition

### 1. Shared selection invariants

1. **Separated Keyboard Focus vs Explicit Selection Set (`ExtendedSelection` / W3C ARIA)**: `MapView::selected` (`NodeId`) tracks the single keyboard focus outline (`board-selection` / `map-selection`, preserving Board <-> Map sync). `BoardState::multi_sel` / `MapView::multi_sel` (`HashSet<NodeId>`, plus `multi_anchor: Option<NodeId>` on both) holds the complete explicit selection set, which may include or exclude the focused item. Operations act exclusively on `multi_sel` when non-empty, falling back to keyboard focus only when `multi_sel` is empty.
2. **Homogeneity in Board mode**: A Board selection holds either **task cards** or **columns** (open or folded), never both at once. Adding an item of the opposite kind replaces the set.
3. **Top-level root pruning in Map and Board mutations**: Before moving or deleting a multi-selected set, any node whose ancestor is also in the set is pruned so subtrees move intact and are never duplicated or double-deleted. The Map root (`ROOT`) and `Footnotes` group are never added to `multi_sel`.
4. **Atomic undo & single-item boundaries**: Every batch mutation (multi-card/column drop, `Alt+Arrows`, `M` move-to-column / move-to-heading, `t` tags, `x` toggle tasks, `Delete`/`Backspace`, `Ctrl+X`, and card right-click batch actions) applies as **one undo step** (`Splice` on the note's `TextEdit`), preserving untouched lines byte-for-byte (`C2`). Preview (`Space`) and Edit (`Enter`/`e`/`F2`/`E`) remain single-item only and refuse with a toast when 2+ items are selected.
5. **Esc precedence**: Pressing `Esc` clears `multi_sel` before closing Find, leaving Zen, or leaving the mode. Plain navigation (`Up`/`Down`/`Left`/`Right`/`Home`/`End`/root) clears `multi_sel` and `multi_anchor`.

### 2. Kanban Board multi-selection (cards and columns)

- **Keyboard**:
  - `Shift+Up` / `Shift+Down` (`board.select-up` / `board.select-down`): extends or contracts contiguous card selection within the active column from `multi_anchor`, marking BOTH outgoing/anchor and incoming cards in `multi_sel`.
  - `Shift+Left` / `Shift+Right` (`board.select-left` / `board.select-right`): on column headers (open or folded dock) extends contiguous column selection marking both outgoing and incoming columns; on cards adds both the outgoing card and the adjacent open column's height-matched card.
  - `Ctrl+Shift+Space` (`board.toggle-select`): toggles the focused card or column in/out of `multi_sel` without clearing the rest of the set (for non-contiguous keyboard multi-select).
  - `Alt+Up` / `Alt+Down` / `Alt+Left` / `Alt+Right`: moves all selected cards as a contiguous block (toasting if vertical reorder spans multiple columns), or rearranges all selected columns left/right together, including single items selected via `Ctrl+Click` away from focus.
  - `M` (`board.move-to-column`): opens the column picker targeting all selected cards (`"Move N cards to column"`), moving the entire selection atomically in one undo step.
  - `[` / `]` / `f`: folds, unfolds, or toggles all selected columns (or all selected cards' subtasks directly without hijacking keyboard focus).
  - `t`: opens `Layer::TagPicker` targeting all selected cards.
  - `x`: marks all selected cards done if any is incomplete, else marks all open, in one undo step.
  - `Delete` / `Backspace`: deletes all selected cards in one undo step (refused when columns are selected).
  - `Ctrl+C`: copies all selected cards' or columns' Markdown joined by newlines.
  - `Space` (Preview) and `Enter` / `e` / `F2` (Edit): single-item only (act on the 1 selected item when `multi_sel.len() == 1`, refuse with a toast when 2+ items are selected).
- **Mouse**:
  - `Ctrl+Click` on a card, open column header, or folded column toggles ONLY the clicked item in/out of `multi_sel` without moving keyboard focus (`selected`), without silently adding the focused item, and without opening the mini-preview.
  - `Shift+Click` replaces `multi_sel` with the contiguous range `anchor..=id` (marking both ends) and moves keyboard focus to `id`.
  - `Ctrl+Shift+Click` adds the range `anchor..=id` (marking both ends) to `multi_sel` without clearing existing same-kind items and without moving keyboard focus.
  - Right-clicking a card in `multi_sel` opens `MenuOf::BoardCard` where `Tags…`, `Copy`, `Move to <Col>`, `Fold/Unfold subtasks`, and `Delete` act on the whole selection without overwriting selection, while `Open` and `Edit` stay single-card on the right-clicked card.
  - Dragging any card or column in `multi_sel` lifts the whole selection (fanned stack + `board-drag-stack-badge` for cards) and drops all items in document order as one undo step; dragging an unselected item clears `multi_sel` and lifts just that item.
- **Affordances**:
  - Keyboard focus wears `Highlight::spatial` (`board-selection`).
  - Every explicitly selected card, open column header, or folded column — INCLUDING the focused item when selected — wears `board-multi-sel:{id}` (`8%` accent wash, `1.5 px` accent border when unfocused or `1 px` inner accent rim when focused).
  - Whenever `multi_sel` is non-empty (`>= 1` item), the floating bottom-center `toolbar_surface` action bar (`board-multi-bar`) displays `"1 card selected"` / `"N cards selected"` or `"1 column selected"` / `"N columns selected"` with quick buttons (`Tags`, `Done`, `Delete`, `Clear` for cards; `Fold` / `Unfold`, `Clear` for columns).

### 3. MindMap multi-selection and marquee area selection

- **Keyboard**:
  - `Shift+Left` / `Shift+Right` / `Shift+Up` / `Shift+Down` (`map.select-left` / `right` / `up` / `down`): moves keyboard focus along the tree while inserting BOTH outgoing and incoming non-root nodes into `multi_sel`.
  - `Ctrl+Shift+Space` (`map.toggle-select`): toggles the focused non-root node in/out of `multi_sel`.
  - `Alt+Up` / `Alt+Down` / `Alt+Left` / `Alt+Right`: moves all top-level selected nodes together as a group in one undo step (including a single `Ctrl+Click`ed node detached from focus).
  - `M` (`map.move-to-heading`): moves all selected top-level nodes under the chosen heading in one undo step (`"Move N nodes to heading"`).
  - `[` / `]` / `f` / `F`, `x`, `Delete`/`Backspace`, `Ctrl+C`/`Ctrl+Shift+C`, `Ctrl+X`: act atomically across all top-level selected nodes together.
  - `Space` (Preview) and `F2` / `e` / `E` (Edit): single-item only (refuse with a toast when 2+ nodes are selected).
- **Mouse and area selection**:
  - `Ctrl+Click` on a non-root node toggles it in/out of `multi_sel` without moving keyboard focus (`selected`).
  - `Shift+Click` replaces `multi_sel` with the sibling range `anchor..=id` (or `{anchor, id}` across parents) and moves keyboard focus to `id`.
  - `Ctrl+Shift+Click` adds the range `anchor..=id` to `multi_sel` without moving keyboard focus.
  - `Shift+Drag` (replace) or `Ctrl+Shift+Drag` (additive) on the canvas draws a translucent accent marquee rectangle (`map-marquee`) and places every intersecting visible non-root node into `multi_sel`.
  - Dragging any selected map node lifts the selected group (displaying `map-drag-stack-badge` beside the drag ghost) and drops all top-level selected nodes into the hovered `Before` / `After` / `Child` zone in document order as one undo step (`map::move_many_to`).
- **Affordances**:
  - Keyboard focus wears `map-glass` / `map-selection`; every explicitly selected node (including focused when selected) wears a matching `GLASS_PAD` / `GLASS_R` accent wash + border (`map-multi-sel:{id}`).
  - Floating bottom-center `toolbar_surface` pill (`map-multi-bar`) shows `"1 node selected"` / `"N nodes selected"` with `Delete` and `Clear` whenever `multi_sel` is non-empty.
