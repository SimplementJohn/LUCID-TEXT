---
status: accepted
date: 2026-12-29
superseded-by:
---

# ADR 0015: Languages, found by the English text

## Context

The texts were in French and English, side by side in the code. More languages were wanted: those of Europe, and Korean.

## Decision

- French and English stay in the code, next to the widget. Every other language is a file of lines `English = Translation`, inside the program.
- The language of the system is used until another one is chosen with the globe of the status bar. The change shows at once, without a restart.
- A word behind a number has the forms its language asks for, separated by `|`. The rules are in `i18n.rs`.
- A missing line shows the English text. A test refuses missing and unused lines, so this happens in an unfinished branch only.

## Consequences

- A changed English text must be changed in each file.
- The translations are made by AI. Native speakers can correct them without knowing Rust.
- Languages written from right to left are not there: the views do not turn around.
- The preview keeps some words of a Word file, such as the name of an unknown part, in the language in which it was opened.
