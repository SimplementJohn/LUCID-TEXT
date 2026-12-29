---
status: accepted
date: 2026-12-29
superseded-by:
---

# ADR 0011: Drafts, and both buttons on at first

Changes two points of ADR 0005 and ADR 0010: what a new user finds, and what happens to a text without a file.

## Context

Automatic saving did nothing for a text that never had a file, and that is the one most easily lost. Old tabs that pile up at each start are not wanted either.

## Decision

- With automatic saving, a text without a place is a file in the folder `drafts` of the settings, named after its first line. The name follows that line. No draft is written over another one, or over what another program changed.
- It is in File > Open Recent, also when the tabs are not kept. `Ctrl+S` asks for a real place, and the draft moves there.
- Nothing deletes a draft but the user: by saving it elsewhere, by closing it empty, or in the folder, which the menu opens.
- For a new user, automatic saving and "Do not keep tabs" are both on: a clean start each time, and no text lost. What a user chose before stays. Kept tabs are not erased when the preferences cannot be read.

## Consequences

- "Do not keep tabs" alone no longer means that no text stays. To leave nothing, turn the disk off and the ghost on. The hints of the buttons say so.
- Drafts are not encrypted, and the folder grows until somebody empties it.
- Who updates from a version without automatic saving finds it on.
