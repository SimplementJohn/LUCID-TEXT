---
status: accepted
date: 2026-12-28
---

# ADR 0004: Saving that never loses a text

## Context

Writing over a file has a moment when neither the old nor the new text is complete. A crash, a full disk or a lost network drive then costs both. A rename in one step avoids that, but on Windows it loses the permissions and the other streams of the file.

Another program, or a synchronised folder, may also have changed the file since it was read.

## Decision

- The new text goes to a temporary file in the same folder, through to the disk, and then takes the place of the old one: with `ReplaceFileW` on Windows, which keeps what belongs to the file, and with a rename elsewhere.
- Where that is not possible, the file is written in place, with a copy elsewhere until it is complete.
- Before that, the file is compared with what it was when it was last read or written. If it differs, the user decides.
- The encoding and the line endings are kept. A character the encoding does not have stops the save.

## Consequences

- A save needs room for a second copy, for a moment.
- Programs that watch a file see a new one instead of a change.
- `Ctrl+S` asks nothing in the usual case, and shows a short "Saved".
