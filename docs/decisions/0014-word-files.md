---
status: accepted
date: 2026-12-29
superseded-by:
---

# ADR 0014: Word files, laid out by us

Changes one point of ADR 0013: the text of a PDF can now be selected and searched, and a password is asked for.

## Context

Reading a `.docx` needs Word, LibreOffice or a web page. Each is slow to start, and none has the theme of the program.

## Decision

- LUCID-TEXT reads the file and lays out its pages itself, in `crates/ui/preview/src/docx/`. The text is painted as text, so it is sharp at every zoom. Nothing can be changed or saved.
- Word and PDF share the panel of the headings and one choice of colours: dark as the program, or white paper. Dark is what a new user finds.
- For a PDF the finished pixels are turned, except for pictures: the drawing part of `hayro` cannot be replaced from outside. For Word the colours are turned before drawing.

## Consequences

- The end of a line or a page can differ from Word: the layout rules of Word are not published in full, and a font can be missing.
- EMF and WMF pictures, equations as Word draws them, and the old `.doc` are left out.
