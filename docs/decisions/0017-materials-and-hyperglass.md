---
status: accepted
date: 2026-12-29
superseded-by:
---

# ADR 0017: Materials, and HyperGlass for everybody

## Context

ADR 0016 let a material of Windows show behind the bars in the add-on only, and drew acrylic in place of HyperGlass, the glass of [rustyfiles](https://github.com/gelenmedya/rustyfiles). Who uses rustyfiles with its glass saw another one here, and who does not use it had no choice.

## Decision

- **View > Theme** has the materials below the themes: Solid, the first one, then Mica, Acrylic and HyperGlass. Each goes with each theme. In the theme "rustyfiles" they are not shown: rustyfiles tells its own, with the five values of its glass.
- The menu has them only where Windows has materials, from Windows 11 22H2 on.
- A material shows behind the bars. The text keeps a solid ground, as in ADR 0016.
- HyperGlass is the crate `rf-glass` of rustyfiles, at a pinned commit. It is the only dependency that does not come from crates.io. It starts when it is chosen, not before.
- Acrylic is there until the glass has its first picture, and takes its place where it does not work or stops. The glass is then tried again after 5 s, 30 s and 2 min.
- HyperGlass draws below the picture of a window, a place that GPUI takes for itself. `vendor/gpui_renderer_d3d11` is GPUI's renderer with that one line changed.

## Consequences

- `rf-glass` reads the picture of the screen, on the graphics card, to draw what is behind the window. It leaves the computer in no way and is not kept.
- Where Windows does not let `rf-glass` leave a window out of its own capture only, the window is left out of every capture: it is missing from screenshots and shared screens while it has the glass.
- An update of GPUI has to bring the change of the renderer along.
- Windows draws the title bar: it stays opaque over the glass.
- Linux has no materials.
