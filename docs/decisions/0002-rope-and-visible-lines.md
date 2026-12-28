---
status: accepted
date: 2026-12-28
---

# ADR 0002: A rope, and work for the visible lines only

## Context

A log can have millions of lines, and a key must still take less than a frame. In one long string, a letter typed at the start moves everything behind it. A copy of the text for saving would double the memory and stop the interface.

## Decision

The text is a rope, `ropey`, in the version that GPUI Kit uses. Typing touches a small part of it, and a copy for the background costs almost nothing: saving, colouring and the preview each work on their own.

A frame shapes, colours and paints the visible lines only. Colouring goes on from the last line it knows, in the background, with a limit in time.

## Consequences

- The length of a file does not change what one frame costs.
- `ropey` 2 is a beta. It is pinned, and `crates/buffer` is the only crate that edits with it.
- With word wrap, the height of lines that were never shown is an estimate, which gets better as they are seen.
- Colours of a place far down a file can come a moment after its text.
