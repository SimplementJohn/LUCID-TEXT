---
status: accepted
date: 2026-12-28
---

# ADR 0001: GPUI, with a text view of our own

## Context

The window must open at once, scroll without a hitch and draw letters that fade in one by one. A web view starts slowly and weighs a lot. The edit controls of Windows are fast, but cannot draw the effect and exist on Windows only. GPUI draws on the graphics card, on Windows and on Linux, and RUSTY-RDC already uses it.

GPUI Kit has a text input with code features. It decides itself how letters are drawn and what a key does.

## Decision

The interface is made with GPUI, pinned to one version. The text is drawn by a view of our own, `crates/ui/editor`: it asks GPUI to shape and paint lines, and does the rest itself: carets, selections, wrapping, mouse, search, effect.

## Consequences

- Several carets, the typing effect and long lines are ours to do well.
- We maintain what a ready control would give for free: input methods, word selection, scrolling. A difference from what people expect is our bug.
- An update of GPUI needs a look at the whole interface.
