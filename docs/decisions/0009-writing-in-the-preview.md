---
status: accepted
date: 2026-12-29
superseded-by:
---

# ADR 0009: Writing in the preview

## Context

The preview showed the text and nothing more. To correct a word seen in it, one had to find it again in the source.

## Decision

A click on a block of the preview puts a small editor in its place, with the Markdown source of that block only. It is the same `Editor` as the main one, without line numbers, bars and search.

- Each letter goes into the text at once, as one step of undo. Saving, tabs and recovery know nothing of the preview.
- The page is not read again while a block is open: its lines keep their numbers. When the text is changed from elsewhere, the block closes.
- The rest of the text is never written again: only the lines of the block are replaced.
- `preview` does not know `editor`. It says which lines were clicked, and `app` gives it a view to show there.

## Alternatives

| Option | Why not |
|---|---|
| Typing in the formatted text, as in a word processor | The Markdown would have to be written again from the page: marks, spaces and tables that the user arranged would change. |
| A click that moves the caret of the source only | It does nothing when the preview is alone. |

## Consequences

- The marks of a block are seen while it is written.
- A selection cannot go over several blocks: that is what the text is for.
