---
status: accepted
date: 2026-12-28
---

# ADR 0003: The typing effect

## Context

The terminal of RUSTY-RDC lets typed letters appear softly, erased ones leave the same way, and the caret glides. It feels calm, and the maintainer wants the same here. Effects of this kind often make an editor feel slow.

## Decision

The same effect, adapted from RUSTY-RDC, in `crates/ui/editor/src/ink.rs`. It is only a drawing: the letter is in the text as soon as the key is pressed, and the next key never waits.

It is there for what is typed and erased by hand, near the caret. A file that opens, a large paste and a replacement are shown at once. It follows the animation setting of the system, and the View menu turns it off.

## Consequences

- The program draws frames for a fraction of a second after a key, and none while nothing happens.
- Screenshots and tests must wait for the end of the effect.
