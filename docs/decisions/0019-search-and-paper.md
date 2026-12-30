---
status: accepted
date: 2026-12-30
superseded-by:
---

# ADR 0019: One search for all views, and pages for a printer

## Context

`Ctrl+F` searched the text and PDF files only, each with a bar of its own. Nothing could be printed.

## Decision

- The search is one card of `ui-kit` over the corner of what is seen, so that nothing moves when it opens. A preview says what its words are and where they are, with the trait `Finds`; the rest is shared. The editor keeps its own search in the rope, and draws it in the same card.
- Pictures and bytes have no search.
- A page for a printer is a list of marks in `win::print`: letters, areas, lines and pictures, in 1/96 of an inch. Every kind of file makes its own marks. The screen and the paper share what was read and laid out, and draw it separately: GPUI gives nothing that a printer could take.
- Direct2D sends these marks to the printer of Windows. Letters stay letters, and what is clear stays clear. It draws with the processor: no driver of a graphics card has a say.
- The question for the printer and the whole printing run on a thread of their own. One page is in memory at a time. Closing the window waits, unseen, until the printer has all pages.
- Paper is white, whatever the theme is. The colours of code get as dark as it takes to read them.
- The pages of a PDF are printed as pictures with 300 dots to an inch: the library that draws them has no other form. A PDF whose author forbids printing is not printed.

## Consequences

- A new mark in a document has to be drawn twice, for the screen and for paper.
- Printing is not there on Linux: its menu entry is left out.
