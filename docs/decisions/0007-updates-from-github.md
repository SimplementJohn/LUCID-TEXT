---
status: accepted
date: 2026-12-28
---

# ADR 0007: Updates from GitHub

## Context

An editor that stays open for days gets old. Windows has no package manager that everybody uses. RUSTY-RDC already updates itself from its GitHub releases.

## Decision

- The same updater. It asks GitHub for the newest release a few seconds after the start and then every few hours. The Help menu turns that off.
- A new version is installed only with a valid Ed25519 signature that names the version, the architecture and the hash of the program. LUCID TEXT has a key of its own. There is none yet: `PUBLIC_KEY` is empty, and the program then reports new versions and installs none.
- The new program takes the place of the old one while that still runs. A strip under the tabs shows the download, then offers to restart: the tabs come back. **Later** sends it away until the next version, and the status bar keeps a word. The program never restarts by itself: somebody may be writing.
- A `.deb` is left to the system.

## Consequences

- A stolen GitHub account is not enough to install something on the computers of the users: the key is in an environment for version tags only, and the public half is in the source.
- A lost key means that everybody installs the next version by hand.
- GitHub sees the address of the computer that asks, as for any download.
