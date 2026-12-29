---
status: accepted
date: 2026-12-29
superseded-by:
---

# ADR 0012: The shapes of draw.io, inside the program

## Context

A network diagram without its devices tells little. Boxes and simple symbols stood for them, and the drawing did not look like the one in draw.io. draw.io itself is a web page of many megabytes: running it would need a browser in the program.

## Decision

- The stencils and pictures of draw.io are packed into two files by `scripts/pack-drawio.py`, and are inside the program. They are unpacked only when a diagram uses them.
- LUCID-TEXT draws them itself, as SVG texts, so they stay sharp and can take the dark colours.
- Nothing is loaded from the web, not even a shape that is missing.

## Consequences

- The program is about 6 MB larger.
- The icon sets have terms of their own: they must not be used in Atlassian products. `LICENSE-ICONS` is beside the packs and in the licenses of each release.
- New shapes of draw.io need the script to be run again.
