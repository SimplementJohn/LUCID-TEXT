---
status: accepted
date: 2026-12-28
---

# ADR 0005: Tabs that are kept, or not at all

## Context

A quick note should survive closing the window without a name and a folder. On a shared computer, or for a text nobody should find, the same thing is a problem. A program that always asks to save is slow, one that never does is dangerous.

## Decision

- By default the tabs come back at the next start, with the texts that were not saved. Closing asks nothing.
- One button in the bar of the tabs changes that: then nothing is remembered, neither the tabs nor the recent files, and what was kept is erased at once. Closing asks before the changes of a file are lost. A text that never had a file goes without a question: that is what the button is for, and its hint says so.
- What is kept is one file in the folder of the settings, written a moment after the last change. A second good copy stays beside it.

## Consequences

- Kept texts are not encrypted. `SECURITY.md` says so.
- Erasing deletes the files. It does not overwrite the disk, and backups made before still have them.
- The choice is for all tabs, not for one.
