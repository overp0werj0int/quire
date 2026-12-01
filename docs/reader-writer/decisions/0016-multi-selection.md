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

1. **Primary anchor + secondary set**: `MapView::selected` (`NodeId`) remains the single primary focus anchor (preserving Board <-> Map selection sync). Multi-selection adds an ephemeral set (`BoardState::multi_sel` / `MapView::multi_sel`, plus `multi_anchor: Option<NodeId>` for range extension).
2. **Homogeneity in Board mode**: A Board selection holds either **task cards** or **columns** (open or folded), never both at once. Adding an item of the opposite kind replaces the set.
3. **Top-level root pruning in Map and Board mutations**: Before moving or deleting a multi-selected set, any node whose ancestor is also in the set is pruned so subtrees move intact and are never duplicated or double-deleted. The Map root (`ROOT`) and `Footnotes` group are never added to `multi_sel`.
4. **Atomic undo**: Every batch mutation (multi-card drop, multi-card/column keyboard move, multi-card tag apply, multi-card tick, multi-node map move, batch delete) applies as **one undo step** (`Splice` on the note's `TextEdit`), preserving untouched lines byte-for-byte (`C2`).
5. **Esc precedence**: Pressing `Esc` clears `multi_sel` before closing Find, leaving Zen, or leaving the mode. Plain navigation (`Up`/`Down`/`Left`/`Right`) clears `multi_sel`.

### 2. Kanban Board multi-selection (cards and columns)

- **Keyboard**:
  - `Shift+Up` / `Shift+Down` (`board.select-up` / `board.select-down`): extends or contracts contiguous card selection within the active column from `multi_anchor`.
  - `Shift+Left` / `Shift+Right` (`board.select-left` / `board.select-right`): on column headers (open or folded dock) extends contiguous column selection; on cards adds the adjacent column's height-matched card.
  - `Ctrl+Shift+Space` (`board.toggle-select`): toggles the focused card or column in/out of `multi_sel` without clearing the rest of the set (for non-contiguous keyboard multi-select).
  - `Alt+Up` / `Alt+Down` / `Alt+Left` / `Alt+Right`: moves all selected cards as a contiguous block, or rearranges all selected open columns left/right together.
  - `[` / `]` / `f`: folds, unfolds, or toggles all selected columns (or all selected cards' subtasks) together.
  - `t`: opens `Layer::TagPicker` targeting all selected cards.
  - `x`: marks all selected cards done if any is incomplete, else marks all open, in one undo step.
  - `Delete` / `Backspace`: deletes all selected cards in one undo step (refused when columns are selected).
  - `Ctrl+C`: copies all selected cards' Markdown joined by newlines.
- **Mouse**:
  - `Ctrl+Click` or `Ctrl+Shift+Click` on a card, open column header, or folded column toggles it in/out of `multi_sel` without opening the mini-preview.
  - `Shift+Click` selects the contiguous range from the anchor to the clicked card (within the same column) or column.
  - Dragging any card in a multi-card selection lifts the whole stack: non-lead selected cards collapse out of their columns, the drag overlay fans up to two tilted backing cards behind the lead card on a fast `120 ms` spring (`motion::tilt_spring`) with a top-right accent count badge (`board-drag-stack-badge`), and releasing on a valid slot moves the entire stack in original note order as one undo step.
- **Affordances**:
  - Primary item wears `Highlight::spatial` (`board-selection`).
  - Every other selected card or column wears a `1.5 px` accent border (`c.accent.alpha(0.75)`) and subtle `6%` accent wash (`board-multi-sel:{id}`).
  - When 2+ items are selected, a floating bottom-center `toolbar_surface` action bar (`board-multi-bar`) displays `"N cards selected"` / `"N columns selected"` with quick buttons (`Tags`, `Done`, `Delete`, `Clear` for cards; `Fold` / `Unfold`, `Clear` for columns).

### 3. MindMap multi-selection and marquee area selection

- **Keyboard**:
  - `Shift+Left` / `Shift+Right` / `Shift+Up` / `Shift+Down` (`map.select-left` / `right` / `up` / `down`): moves primary selection along the tree while adding the previous and new non-root nodes into `multi_sel`.
  - `Ctrl+Shift+Space` (`map.toggle-select`): toggles the focused non-root node in/out of `multi_sel`.
  - `Alt+Up` / `Alt+Down` / `Alt+Left` / `Alt+Right`: moves all top-level selected nodes together as a group in one undo step.
  - `[` / `]` / `f`, `x`, `Delete`/`Backspace`, `Ctrl+C`: act across all top-level selected nodes together.
- **Mouse and area selection**:
  - `Ctrl+Click` or `Ctrl+Shift+Click` on a non-root node toggles it in/out of `multi_sel`.
  - `Shift+Drag` (replace) or `Ctrl+Shift+Drag` (additive) on the canvas draws a translucent accent marquee rectangle (`map-marquee`) and live-selects every visible non-root node whose layout rect intersects the marquee.
  - Dragging any selected map node lifts the selected group (displaying a compact count badge `map-drag-stack-badge` beside the drag ghost) and drops all top-level selected nodes into the hovered `Before` / `After` / `Child` zone in document order as one undo step (`map::move_many_to`).
- **Affordances**:
  - Primary node wears `map-glass` / `map-selection`; additional selected nodes wear a matching `GLASS_PAD` / `GLASS_R` accent outline + wash (`map-multi-sel:{tail}`).
  - Floating bottom-center `toolbar_surface` pill (`map-multi-bar`) shows `"N nodes selected"` with `Clear` (and `Delete`).
