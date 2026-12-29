---
status: accepted
date: 2026-12-28
---

# ADR 0008: The program installs itself

## Context

The program is one `.exe` that works where it was downloaded. People still want it in the Start menu and in "Open with". An installer would be a second program to build, sign and explain. Windows lets only the user choose what opens a kind of file: a program that writes the choice itself is ignored or reset.

## Decision

- No separate installer to build: since 0.4.0 the same program is also published as `...-setup.exe`, and with that name it installs itself instead of opening its window. People look for such a file, and the updates never take it.
- **Install** in the Help menu copies the program to `%LOCALAPPDATA%\Programs\Lucid Text`, for the current user, and registers it. On Linux the AppImage goes to `~/.local/share/lucid-text`, with an entry in the menu.
- The window then closes, and the installed program goes on with the same tabs: the updates go to it.
- It is offered in "Open with" for Markdown, text and other common text files. It never becomes the default by itself: after the installation, and later in the Help menu, it says what to choose and opens the page of Windows. That page sometimes shows every program instead of this one, which the text says too.
- The list of installed apps has its version, publisher, size and addresses.
- "Uninstall" in the Windows settings runs `lucid-text.exe --uninstall`, which asks first and says how it went, in the same window as the setup. `--quiet` does neither, for scripts. On Linux the same option does it.

## Consequences

- No administrator rights. Everything written is under `HKEY_CURRENT_USER`: our own keys, one value in `OpenWithProgids` of each extension, and one in `RegisteredApplications`.
- Uninstalling removes exactly these, and leaves the texts and the settings.
- A running program cannot delete itself: it moves to the temporary folder, which Windows empties.
