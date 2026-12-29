---
status: accepted
date: 2026-12-29
superseded-by:
---

# ADR 0010: Automatic saving

## Context

Who forgets `Ctrl+S`, or whose computer shuts down, finds the old file. The kept tabs bring the text back, but only in LUCID-TEXT, and not with "Do not keep tabs".

## Decision

- One button in the bar of the tabs, off by default: a program that writes to files without being asked must have been asked once.
- A changed file is written one second after the last key, at the latest every ten seconds or so while typing, and also when the window loses the front, when the tab or the window closes, and when the system shuts down.
- It is the same safe saving as `Ctrl+S`. What needs a decision (another program changed the file, a character the encoding lacks, an error of the disk) writes nothing and opens no question while somebody types: the status bar says it, and `Ctrl+S` or closing asks.
- A text without a file gets none by itself. It stays with the kept tabs, or is lost with "Do not keep tabs": the hint of the button says which.

## Consequences

- A power cut loses the last seconds at most, once the file has a name.
- Programs that watch a file see it change more often.
- Undo still goes back past a save, while the tab is open.
