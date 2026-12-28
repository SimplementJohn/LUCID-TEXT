---
status: accepted
date: 2026-12-28
---

# ADR 0006: Colours with syntect

## Context

Colours need a grammar for each language. Tree-sitter understands code best, but each grammar is C code to compile and adds weight to the program. syntect reads the grammars that many editors share, in Rust, and can stop and go on at any line.

## Decision

syntect finds the parts, with the grammars that `two-face` carries, chosen by the project bat. The regular expressions run in Rust, without a C library. The kinds of parts are reduced to a few of our own, and `ui-kit` gives them their colours.

The same grammars colour the code blocks of the preview.

## Consequences

- Many languages in one program, and nothing to download.
- It colours by rules and does not understand the code. Unusual code can have a wrong colour.
- A very long line has no colours: a pattern could take too long on it.
- Each grammar has its own license. `.github/licenses/grammars.txt` has their notices, and the CI checks that it belongs to the version in use.
