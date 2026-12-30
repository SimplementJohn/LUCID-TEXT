---
status: accepted
date: 2026-12-29
superseded-by:
---

# ADR 0013: Pictures, SVG and PDF, only to look at

## Context

A folder of texts also has logos, icons and PDF files. Opening them as bytes helps nobody, and another program for each is slow.

## Decision

- One view shows them all, `pages.rs`: a picture is one page, an icon one for each size, a PDF all of its pages. Nothing can be changed or saved.
- PDF files are drawn by `hayro`: Rust without `unsafe`, the same under Windows and Linux, no program or library to install. The engine of Windows would have needed a second one for Linux, and `pdfium` a large library in C++.
- Only the pages in view are drawn, in the background, as sharp as the screen shows them. At most about 256 MB of them are kept.
- A PDF is never a text for us, even when it holds only letters: its numbers are places in the file, and saving it as a text would break it.
- An SVG stays a text, with its drawing as a preview. One that names a file outside of itself is not drawn, because the library would open it.

## Consequences

- The text of a PDF cannot be selected or searched. A file with a password does not open.
- `hayro` does not draw some rare effects of transparency.
