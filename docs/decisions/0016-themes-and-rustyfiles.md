---
status: accepted
date: 2026-12-29
superseded-by:
---

# ADR 0016: Themes, and an add-on of rustyfiles

## Context

There was one dark theme. [rustyfiles](https://github.com/gelenmedya/rustyfiles) lists programs that it installs, updates and removes. Its [rules](https://github.com/gelenmedya/rustyfiles/blob/main/docs/addons.md) want a zip built by the CI, no update by the program itself, nothing left behind, and the look of rustyfiles, also while the program runs. Both need colours that change.

## Decision

- **View > Theme** has LUCID-TEXT, our own colours and the first one, then Light, Dark and Black. A theme is a few colours; `theme.rs` makes all others from them, and keeps letters readable on their ground.
- In a light theme, documents and diagrams open on white. Their dark colours stay the same in every theme.
- The same program is the add-on. It knows it from its place, `<add-ons>\lucid-text\<version>\lucid-text.exe` beside `installed.json`, and not from the variable `RUSTYFILES_LOOK` alone, which the programs started by an add-on inherit.
- The add-on has one more theme, "rustyfiles", which is the first one there: the colours, font, text size, material and language of `look.json`. The file is looked at once a second.
- A material of Windows shows behind the bars only. The text always has a solid ground. HyperGlass is a program of rustyfiles; acrylic takes its place, as its rules allow.
- The add-on looks for no update, cannot install itself and changes nothing in the registry. `--uninstall` closes its window as the user would, so that nothing unsaved is lost, and ends.

## Consequences

- Each release has two more files, `lucid-text-<version>-addon-x64.zip` and `-arm64.zip`. Everybody else takes the `.exe`.
- rustyfiles pins a version: each new one needs a pull request there.
- Settings, kept tabs and drafts are those of a LUCID-TEXT that is installed too. When that one runs already, "Open" in rustyfiles brings it to the front.
- The add-on is not in "Open with" of Windows.
