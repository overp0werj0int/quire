---
name: quire
description: Read, search, outline, edit, move, and link Markdown notes in a Quire vault via the thin `quire` CLI or Quire's MCP server using fingerprinted section refs (`#3.1~k7f2`), optimistic concurrency (`expect_rev`), and `dry_run` diffs.
---

# Quire Vault Workflow

Quire stores notes as plain `.md` files in a local folder with `[[wikilink]]`s and `#tags`. Prefer the `quire` CLI or Quire's MCP tools over raw shell edits so writes stay atomic, section-scoped, and link-safe.

## Core Loop

1. **Locate notes** without reading whole files:
   - CLI: `quire ls [--folder <vault>] [--json]` / `quire search "<query>" [--json]`
   - MCP: `list_notes`, `search_notes`
2. **Outline before reading** to avoid wasting tokens on full notes:
   - CLI: `quire outline <note> [--json]`
   - MCP: `outline_note { "path": "<note>" }`
   - Capture the 12-hex `rev` and the target section's fingerprinted ref (e.g. `#3.1~k7f2`).
3. **Read only the target section**:
   - CLI: `quire read <note> --section "#3.1~k7f2" [--json]`
   - MCP: `read_note { "path": "<note>", "section": "#3.1~k7f2" }`
   - Pass `--section` / `section` (or `ref`) with a fingerprinted ref (`#3.1~k7f2`), numeric id (`#3.1`), or heading title.
4. **Preview changes with dry run** before touching disk:
   - CLI: `quire edit <note> --section "#3.1~k7f2" --expect-rev <rev> --content "..." --dry-run`
   - MCP: `update_note { "path": "<note>", "section": "#3.1~k7f2", "content": "...", "expect_rev": "<rev>", "dry_run": true }`
   - Inspect the unified diff. No file on disk is modified during a dry run.
5. **Apply guarded edits**:
   - Repeat without `--dry-run` / `dry_run: true`, keeping both `--section "#3.1~k7f2"` and `--expect-rev <rev>`.
   - On `stale_rev` or `stale_section`, re-run `outline` / `read` to pick up concurrent edits and retry.
6. **Move or reorganize notes safely**:
   - CLI: `quire move <from> <to> [--expect-rev <rev>] [--dry-run] [--json]`
   - MCP: `move_note { "path": "<from>", "to": "<to>", "expect_rev": "<rev>", "dry_run": true }`
   - Always use `quire move` / `move_note` instead of `mv` so `[[wikilink]]`s (including `#Heading` and `|alias` links) are rewritten atomically across the vault.
7. **Open or cite a note for the user** with navigation-only deep links:
   - URI: `quire://open?doc=Drafts/Plan.md&heading=Goals`
   - CLI: `quire open "quire://open?doc=Drafts/Plan.md&heading=Goals"` (or `quire open Drafts/Plan.md --heading Goals`)
   - `quire://` links are strictly navigation-only (`open` with `doc` + optional `heading` and `vault`).

## Rules

- **Always pass `expect_rev` and fingerprinted section refs (`#id~xxxx`)** when editing or moving notes that may be open in the desktop app.
- **Never bypass password-locked notes.** Quire refuses read, outline, edit, rename, move, and delete on locked notes by design.
- **Never touch `.trash/` directly** or construct relative paths with `..` or hidden segments.
- **Pass `--folder <vault>`** when working outside the active vault recorded in `state.json` (or set `QUIRE_FOLDER`).
