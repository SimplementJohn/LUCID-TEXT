---
status: accepted
date: 2026-12-28
---

# ADR 0008: The program installs itself

## Context

The program is one `.exe` that works where it was downloaded. People still want it in the Start menu and in "Open with". An installer would be a second program to build, sign and explain. Windows lets only the user choose what opens a kind of file: a program that writes the choice itself is ignored or reset.

## Decision

- No separate installer. **Install** in the Help menu copies the program to `%LOCALAPPDATA%\Programs\Lucid Text`, for the current user, and registers it. On Linux the AppImage goes to `~/.local/share/lucid-text`, with an entry in the menu.
- It is offered in "Open with" for Markdown, text and other common text files. It never becomes the default by itself.
- "Uninstall" in the Windows settings runs `lucid-text.exe --uninstall`. On Linux the same option does it.

## Consequences

- No administrator rights. Everything written is under `HKEY_CURRENT_USER`: our own keys, one value in `OpenWithProgids` of each extension, and one in `RegisteredApplications`.
- Uninstalling removes exactly these, and leaves the texts and the settings.
- A running program cannot delete itself: it moves to the temporary folder, which Windows empties.
