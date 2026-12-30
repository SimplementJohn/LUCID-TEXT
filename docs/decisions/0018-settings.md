---
status: accepted
date: 2026-12-30
superseded-by:
---

# ADR 0018: A page of settings, and how each kind of file opens

## Context

Choices were spread over the menus, the bar of the tabs and the status bar. The moon over a page changed the pages of all documents, so a PDF could not stay on white while a Word file was dark, and nothing said how a file opens.

## Decision

- The settings are a page of the window, in place of the text, opened with `Ctrl+,`, **Edit > Settings** or the gear in the status bar. A choice counts at once: there is no button to confirm. The menus keep their entries, for the same values.
- The search looks through the names, the explanations and the choices of all pages, without regard to accents. `Esc` empties it first, then closes the page.
- Six kinds have an `Opening` in the preferences: Markdown, JSON, SVG, draw.io, PDF and Word. It holds the view, the side of the preview, and light or dark pages. A value that is not there means "as the program does by itself".
- Any other extension can have a `Rule`: word wrap, and the language of the colours.
- The moon and `Ctrl+Shift+M` change the open file only. Dragging the preview to another side is kept for its kind.
- An opening counts for a file when it is opened. A tab that comes back is as it was left.
- The one choice of 0.15 for light pages is taken over: for PDF and Word, and apart from them for draw.io.

## Consequences

- A setting has one more place to be shown in. The page and the menu read the same preferences, and neither keeps a copy.
- Going back to 0.15 loses the choices for each kind, and nothing else.
