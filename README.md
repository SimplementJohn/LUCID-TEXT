<div align="center">

<img src="crates/app/assets/icon/lucid-text-256.png" alt="LUCID-TEXT logo" width="120">

# LUCID-TEXT

**Open anything. Read it as it was meant to be. Write without waiting.**

[![Test](https://github.com/SimplementJohn/LUCID-TEXT/actions/workflows/test.yml/badge.svg)](https://github.com/SimplementJohn/LUCID-TEXT/actions/workflows/test.yml)
[![Release](https://img.shields.io/github/v/release/SimplementJohn/LUCID-TEXT?color=f9ae58)](https://github.com/SimplementJohn/LUCID-TEXT/releases/latest)
[![Rust](https://img.shields.io/badge/Rust-2024-dea584?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![GPUI](https://img.shields.io/badge/UI-GPUI-c4642d)](https://www.gpui.rs/)
[![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20Linux-3b3b3b)](#install)
[![License: MIT](https://img.shields.io/badge/license-MIT-2ea043)](LICENSE)

[![Download for Windows](https://img.shields.io/badge/Download%20for%20Windows-f97316?style=for-the-badge)](https://github.com/SimplementJohn/LUCID-TEXT/releases/latest)
[![Download for Linux](https://img.shields.io/badge/Download%20for%20Linux-3b3b3b?style=for-the-badge&logo=linux&logoColor=white)](https://github.com/SimplementJohn/LUCID-TEXT/releases/latest)

[Install](#install) · [Features](#features) · [Shortcuts](#shortcuts) · [How it works](#how-it-works) · [Updates](#updates) · [Limitations](#limitations) · [Build](#build-from-source) · [Roadmap](ROADMAP.md) · [Français](README.fr.md)

<a href="https://github.com/SimplementJohn/LUCID-TEXT/releases/latest"><img src="docs/images/hero.webp" alt="Three windows of LUCID-TEXT: a Markdown file with its preview, a JSON table and a draw.io diagram" width="100%"></a>

</div>

A notepad as light as a sheet of paper, and a reader for nearly everything on your desk. Text, code, Markdown, Word, PDF, draw.io, JSON, SVG, pictures, GIF: **one small window, four menus, no account.**

## One window, every file

Double-click. It is there, as what it is, in the colours you chose.

<p align="center">
  <img src="docs/images/show.webp" alt="The same window with Markdown, Word, PDF, draw.io, JSON and SVG files, one after the other" width="900">
</p>

<table>
<tr>
<td width="25%" align="center"><h3>0.4 s</h3><sub>to the first picture</sub></td>
<td width="25%" align="center"><h3>0.13 s</h3><sub>to read a file of 100 MB</sub></td>
<td width="25%" align="center"><h3>0.3 ms</h3><sub>to type a letter in it</sub></td>
<td width="25%" align="center"><h3>0</h3><sub>accounts, trackers, plugins</sub></td>
</tr>
</table>

<sub>Measured on the Windows 11 computer of the maintainer, with the release build. Most of the start is the graphics driver.</sub>

> [!NOTE]
> LUCID-TEXT is an independent project, not affiliated with Sublime HQ. It contains no file, icon or code of the program Sublime Text. Every picture here shows made-up texts.

> [!WARNING]
> **Status: early.** This is a first version. Keep a backup of what matters, and [say what goes wrong](https://github.com/SimplementJohn/LUCID-TEXT/issues).

## Install

Everything is in the [latest release](https://github.com/SimplementJohn/LUCID-TEXT/releases/latest):

| System | File |
|---|---|
| Windows 10 and 11 | **`windows-x64-setup.exe`** (`windows-arm64-setup.exe` for an ARM PC) |
| Windows, without installing | `windows-x64.exe`, or `windows-arm64.exe` |
| Ubuntu 22.04, Debian 12 and newer | `linux-x64.deb` |
| Other Linux systems | `linux-x64.AppImage` |

<p align="center">
  <img src="docs/images/setup.webp" alt="The setup window, on its first page" width="600">
</p>

**Windows.** Start the `setup.exe` and follow the window. It needs no administrator rights. LUCID-TEXT is then in the Start menu, in "Open with" for Markdown, text and other common text files, and in the installed apps of Windows and the Control Panel, where you can uninstall it. It keeps itself up to date. For scripts: `--quiet`.

The `.exe` without `setup` runs as it is, without installing anything. **Install on This Computer...** in its Help menu does the same as the setup, and keeps your tabs.

To open your files with it by a double-click, choose **Default App...** in the Help menu. Windows lets only you decide that: the menu says what to choose, and opens the page.

The program has no Authenticode signature: Windows may show "Windows protected your PC" at the first start. [Verify the download](#verify-a-download) first.

**Ubuntu and Debian.** `sudo apt install ./lucid-text-*-linux-x64.deb`

**AppImage.** Allow the file to run, start it, and choose **Install on This Computer...** in the Help menu to have it in the menu of your applications. `~/.local/share/lucid-text/LUCID-TEXT.AppImage --uninstall` removes it.

## Features

### Markdown beside the text

**Write on the left. See it on the right. Or write in the preview itself.**

`Ctrl+Shift+M`, and the page appears beside your words. Tables, tasks, code in colours: all of it live.

<p align="center">
  <img src="docs/images/markdown.webp" alt="A Markdown text and its preview side by side" width="100%">
</p>

<p align="center">
  <img src="docs/images/write.webp" alt="A Markdown text with its preview below, and a block being written in the preview" width="100%">
</p>

<details>
<summary>All the details</summary>

`Ctrl+Shift+M` goes from the text to both side by side, to the preview alone, and back. The two sides scroll together. Tables, task lists and code blocks with their colours are shown, and pictures that are on your computer. A picture on the web is not loaded: it would tell its server that you opened the text.

Click a block of the preview to **write in it**: its Markdown stands there while you type, and goes into the text at once. `Esc` ends it, the arrows go to the next block, and a click behind the text adds a block. The box of a task can be ticked.

Drag the handle at the top of the preview to put it **right, below, left or above**: the place it will take is shown. A click on the handle goes from right to below.

</details>

### Word and PDF files

**Dark for the evening, white like paper: one click on the moon.**

Real pages, a table of contents to click, links, copy. No office suite to wait for.

<p align="center">
  <img src="docs/images/docx.webp" alt="A Word document, half in the dark theme and half on white, with its table of contents at the side" width="100%">
</p>

<p align="center">
  <img src="docs/images/pdf.webp" alt="A PDF, half in the dark theme and half on white" width="100%">
</p>

<details>
<summary>All the details</summary>

A `.docx` or a `.pdf` file opens with its pages one below the other, to be read. The headings are at the side: click one to go there. Links work too, also those of a table of contents on the page.

The pages have the dark colours of the program, and the moon at the top turns them into white sheets of paper, as the file has them. The wheel scrolls, `Ctrl` and the wheel zooms, `Home` and `End` go to the first and the last page. Select a text with the mouse and copy it with `Ctrl+C`. `Ctrl+F` searches. In a PDF, `Alt+Left` goes back after a link, and a password is asked for when the file needs one.

</details>

### A draw.io file as its drawing

**Your network maps, without a browser.**

The true shapes and pictures of draw.io, all pages, a zoom that stays sharp. And it wears your theme.

<p align="center">
  <img src="docs/images/drawio.webp" alt="A draw.io network diagram, half in the colours of the program and half in those of the file" width="100%">
</p>

<details>
<summary>All the details</summary>

A `.drawio` file opens as its drawing, with all its pages, and with the shapes and pictures of draw.io itself: network devices, clouds, racks. Drag to move, also with the wheel held down, `Ctrl` and the wheel to zoom, a double click to see all of it. It has the dark colours of the program; the moon at the top gives the colours of the file, on white. `Ctrl+Shift+M` goes to its XML and back. The drawing is only read: to change it, use draw.io.

</details>

### A JSON file as a table

**Brackets become columns.**

A colour for each column. Click a value, and you are at its place in the text.

<p align="center">
  <img src="docs/images/json.webp" alt="A JSON file with its table below, one colour for each column" width="100%">
</p>

<details>
<summary>All the details</summary>

`Ctrl+Shift+M` on a JSON file shows a table: a row for each element, a column for each name. Click a value to go to it in the text, or a value that has others inside to open its own table. The way back is at the top, or `Backspace`. Comments, commas too many and one value in each line (`.jsonl`) are read too.

</details>

### Pictures, SVG and GIF

**An SVG that is drawn again while you write it.**

PNG, JPEG, WebP, BMP, icons with all their sizes, and GIFs that move.

<p align="center">
  <img src="docs/images/svg.webp" alt="An SVG text and its drawing side by side, on a light checkerboard" width="100%">
</p>

<details>
<summary>All the details</summary>

PNG, JPEG, GIF, BMP, WebP and ICO files open as pictures, an icon with each of its sizes. What is clear in a picture shows a light checkerboard. The wheel zooms, a drag moves, a double click shows all of it.

`Ctrl+Shift+M` on an SVG file shows its drawing beside the text, drawn again while you write, and sharp however near you look.

A GIF that moves plays, as often as its file says. `Space` or the button at the top stops it and lets it go on.

A picture is only read, and `Ctrl+Shift+M` shows its bytes.

</details>

### Search

**`Ctrl+F`, wherever there are words.**

Code, Markdown, Word, PDF, a JSON table, every page of a draw.io file: the same small card, and nothing moves under it.

<p align="center">
  <img src="docs/images/search.webp" alt="The search card over a Word file, with the matches lit" width="100%">
</p>

<details>
<summary>All the details</summary>

The selected word is already in the field. `Enter` and `Shift+Enter`, or `F3` and `Shift+F3`, go to the next and the previous match, and `Esc` closes. Three buttons: match case, whole word, regular expression. In a text, `Ctrl+H` adds the replacing.

Pictures and files shown as bytes have no search.

</details>

### Printing

**`Ctrl+P`, always on white.**

Dark on the screen, ink on the paper. Code keeps its colours, Markdown its layout, a diagram its sharp lines.

<p align="center">
  <img src="docs/images/print.webp" alt="Printed pages: a Word file, code, Markdown and a diagram" width="100%">
</p>

<details>
<summary>All the details</summary>

`Ctrl+P` or **File > Print** opens the window of Windows, with the printer, the pages and the copies. "Microsoft Print to PDF" makes a PDF file. The pages are sent in the background: go on writing, or stop it in the status bar.

- **Text and code**: long lines are broken, with the name of the file and the page number below.
- **Markdown**: the preview when you see it, else the text.
- **Word and PDF**: their own pages. Those of a PDF are printed as pictures with 300 dots to an inch. A PDF whose author forbids printing is not printed.
- **draw.io, SVG and pictures**: one page each, on a sheet that lies when that fits better. Of a GIF, the picture you see.
- **JSON**: its text, not its table. Files shown as bytes are not printed.

Windows only for now.

</details>

### Settings

**Every kind of file opens your way.**

PDF always on white? Markdown always side by side? Choose once. `Ctrl+,`, and it counts at once.

<p align="center">
  <img src="docs/images/settings.webp" alt="The page of the settings, with how each kind of file opens" width="100%">
</p>

<details>
<summary>All the details</summary>

`Ctrl+,` or the gear in the status bar opens them. A choice counts at once. The search at the top, or `Ctrl+F`, finds a setting by its name, its explanation or one of its choices, with or without accents, on all pages at once. `Esc` empties the search, then closes.

**File types** says how each kind opens: Markdown, JSON, SVG and draw.io as text, side by side or as the preview only, and on which side the preview stands. The pages of PDF, Word and draw.io files follow the program, or are always light or always dark. For any other extension, such as `.log`, choose the word wrap and the language of the colours. In an open file, the moon and `Ctrl+Shift+M` change only that one, and a tab that comes back is as you left it.

</details>

### Themes

**Four moods, and real glass.**

LUCID-TEXT, Light, Dark, Black. On Windows 11, add Mica, Acrylic or HyperGlass, which bends what is behind the window.

<p align="center">
  <img src="docs/images/themes.webp" alt="The same window in the themes LUCID-TEXT, Light, Dark and Black" width="100%">
</p>

<p align="center">
  <img src="docs/images/glass.webp" alt="LUCID-TEXT with HyperGlass, half in the theme LUCID-TEXT and half in Light, over a striped picture" width="100%">
</p>

<details>
<summary>All the details</summary>

**View > Theme** changes the colours at once. LUCID-TEXT is the first one. In Light, documents and diagrams open on white.

On Windows 11, a material can show behind the bars of each theme: Mica, Acrylic, or HyperGlass, the glass of [rustyfiles](https://github.com/gelenmedya/rustyfiles), which bends and blurs what is behind the window. The text always has a solid ground.

</details>

### The typing effect

**Letters that land softly.**

What you type fades in, and the caret glides. It never slows you down: it is only a drawing.

<p align="center">
  <img src="docs/images/typing.webp" alt="Letters that appear while they are typed" width="592">
</p>

<details>
<summary>All the details</summary>

What you type fades in, what you erase fades out, and the caret glides between them. It is only a drawing: a letter is in the text as soon as you press the key. The effect comes from the SSH terminal of [RUSTY-RDC](https://github.com/SimplementJohn/RUSTY-RDC). It stops when animations are off in your system, and the View menu turns it off.

</details>

### Saving

**Close without a second thought. Nothing is lost.**

Texts save themselves, also those you never named. A file is never left half written.

<p align="center">
  <img src="docs/images/tabs.webp" alt="The bar of the tabs with its two buttons" width="100%">
</p>

<details>
<summary>All the details</summary>

The new text is written beside the old file and takes its place only once it is complete. If another program changed the file meanwhile, LUCID-TEXT asks instead of overwriting it. If the encoding of the file lacks one of your characters, it says which one, and proposes UTF-8.

Your texts **save themselves**, as long as the disk in the bar of the tabs is on: a second after you stop typing, when you go to another program, when you close, and when Windows shuts down. It never overwrites what another program changed: the status bar tells you, and `Ctrl+S` lets you choose. A text that never had a place is kept as a draft, named after its first line: find it in **File > Open Recent**, and press `Ctrl+S` to put it where you want.

Two buttons at the right of the bar, both on at first. With the ghost, **Do not keep tabs**, each start is a clean one. Turn it off, and your tabs come back as you left them. With the disk, [**Automatic saving**](#saving), no text is lost either way. For a shared computer, turn the disk off and leave the ghost on: then nothing is remembered, neither texts nor names of files, and a text that never had a file is gone when you close. Two limits: Windows has its own list of recent files, which LUCID-TEXT does not touch, and it asks nothing when it shuts down.

</details>

### Four menus, no more

**Nothing to learn. 35 languages.**

LUCID-TEXT speaks yours from the first start.

<p align="center">
  <img src="docs/images/menu.webp" alt="The File menu" width="100%">
</p>

<details>
<summary>All the details</summary>

The rest is in the status bar: click the encoding, the line endings or the language of the file to change them. The globe changes the language of LUCID-TEXT.

It starts in the language of your computer, or in English when it does not know that one. The globe, or **View > Language**, has 35: the 24 languages of the European Union, Albanian, Belarusian, Catalan, Icelandic, Korean, Macedonian, Norwegian, Russian, Serbian, Turkish and Ukrainian. English and French are written by hand; the others are translated by AI and not yet read by native speakers. A correction is one line in [`crates/win/languages`](crates/win/languages).

</details>

### In rustyfiles

**At home in your file manager.**

As an add-on, it takes the look of rustyfiles, live.

<p align="center">
  <img src="docs/images/rustyfiles.webp" alt="LUCID-TEXT as an add-on, half in a dark and half in a light look of rustyfiles" width="100%">
</p>

<details>
<summary>All the details</summary>

LUCID-TEXT can also be an add-on of the file manager [rustyfiles](https://github.com/gelenmedya/rustyfiles), once it is in its add-on store. It then takes the colours, accent, font, text size, window material and language of rustyfiles and follows them while it runs. rustyfiles installs it, updates it and removes it: LUCID-TEXT looks for no update there and opens no connection. Another theme is still yours to choose. The files `addon-x64.zip` and `addon-arm64.zip` of a release are for this store.

</details>

### For your code

| | |
|---|---|
| **Fast** | A frame costs the same for ten lines or a million: only what you see is drawn. Files are read in the background |
| **Any text** | UTF-8, UTF-16 and Windows-1252, with LF or CRLF. Each file keeps what it has. A file that is not text is shown as bytes |
| **Code** | Colours for many languages, several carets, search and replace with regular expressions |
| **Quiet** | No account, no telemetry, no plugin. The only connection is the check for updates |

## Shortcuts
| `Ctrl+,` | Settings |
| `Space` | Stop a moving GIF, or let it go on |

| File and tabs | |
|---|---|
| `Ctrl+N` | New tab |
| Middle click | Close the tab; beside the tabs, open a new one |
| `Ctrl+O` | Open |
| `Ctrl+S`, `Ctrl+Shift+S` | Save, save as |
| `Ctrl+P` | Print |
| `Ctrl+W` | Close the tab |
| `Ctrl+Shift+T` | Open the closed tab again |
| `Ctrl+Tab`, `Ctrl+Shift+Tab` | Next tab, previous tab |

| View | |
|---|---|
| `Ctrl+Shift+M` | Text, side by side, preview (a table for JSON, a drawing for draw.io and SVG) |
| `Alt+Z` | Word wrap |
| `Ctrl++`, `Ctrl+-`, `Ctrl+0` | Larger, smaller, normal size |

| Text | |
|---|---|
| `Ctrl+F`, `F3`, `Shift+F3` | Find, next, previous |
| `Ctrl+H` | Replace, in a text |
| `Ctrl+G` | Go to a line |
| `Ctrl+D` | Select the word, then the next same one, with a caret in each |
| `Ctrl`+click | One more caret |
| `Ctrl+Shift+↑`, `Ctrl+Shift+↓` | Select to the start of the line, of the next line |
| `Ctrl+L` | Select the line |
| `Alt+↑`, `Alt+↓` | Move the line |
| `Ctrl+Shift+D` | Duplicate the line |
| `Ctrl+Shift+K` | Delete the line |

## Command line

```text
lucid-text [options] [file...]
```

| Option | Effect |
|---|---|
| `--demo` | Made-up texts. Nothing of yours is read or kept |
| `--lang=en`, `--lang=ko`… | The language of the interface for this start, by its code |
| `--theme=light` | The theme: `lucid-text`, `light`, `dark` or `black` |
| `--material=glass` | What shows behind the bars: `mica`, `acrylic` or `glass` |
| `--uninstall` | Asks, then removes the program of this user. Texts and settings stay |
| `--uninstall --quiet` | The same, without a question |
| `--version` | Prints the version |

If LUCID-TEXT runs already, its window takes the files.

## How it works

```mermaid
flowchart TD
    app["app: window, menus, saving, --demo"]
    subgraph ui["crates/ui"]
        editor["editor: the text, the typing effect"]
        tabs["tabs"]
        preview["preview: Markdown, bytes"]
        uikit["ui-kit: colours, fonts"]
    end
    buffer["buffer: rope, carets, undo, search"]
    files["files: encodings, saving, session"]
    syntax["syntax: languages"]
    updater["updater"]
    win["win: Windows and Linux"]
    app --> ui
    app --> files
    app --> updater
    editor --> buffer
    editor --> syntax
    preview --> syntax
    editor --> uikit
    tabs --> uikit
    preview --> uikit
    uikit --> win
```

The text is a rope: a letter typed at the start of a large file moves nothing behind it, and a copy for the background is almost free. Reading, saving, colouring and the preview each work on such a copy, so the window never waits for them. [GPUI](https://www.gpui.rs/) draws on the graphics card.

The reasons behind the main choices are in [docs/decisions](docs/decisions/README.md), and what must never happen to your texts is in [GUARDRAILS.md](GUARDRAILS.md).

## Updates

LUCID-TEXT looks for a new version on GitHub, shortly after the start and then every few hours. The button with the arrow, at the right of the tabs, looks at once, or turns this on and off, as the Help menu does. It becomes an orange "i" when there is a new version, and then offers to restart. The version you have is at the right of the status bar. A strip under the tabs tells about it and shows the download. An update that is signed by this project is put in place, and runs from the next start on, or at once with **Restart**: your tabs come back. The program never restarts by itself: you may be writing.

![The strip that tells about a new version](docs/images/update.webp)

A `.deb` belongs to the system: the program tells you about a new version, and you download it from the [releases](https://github.com/SimplementJohn/LUCID-TEXT/releases).

### Verify a download

Every file is built by GitHub from the tagged source, with an attestation:

```sh
gh attestation verify lucid-text-<version>-windows-x64.exe --repo SimplementJohn/LUCID-TEXT
```

Or compare its checksum with the line in `SHA256SUMS`: `Get-FileHash <file>` on Windows, `sha256sum <file>` on Linux. More in [SECURITY.md](SECURITY.md).

## Your data

Settings, recent files and kept tabs are in `%APPDATA%\Lucid Text`, on Linux in `~/.config/lucid-text`. Kept texts are there **as they are, not encrypted**. "Do not keep tabs" erases them.

The only connection is the check for updates, to GitHub. No telemetry.

## Limitations

- No macOS.
- Mica, Acrylic and HyperGlass need Windows 11 22H2, and the title bar stays opaque over HyperGlass. On some computers, a window with HyperGlass is missing from screenshots and shared screens.
- As an add-on of rustyfiles, there is no entry in "Open with".
- A text of more than 1 GB does not open.
- No plugins, no language server, no tree of folders: see [out of scope](ROADMAP.md#out-of-scope).
- A line of more than 4,096 bytes has no colours. PowerShell has none yet either.
- Text sits on a grid of equal cells: Arabic and other joined scripts do not look right.
- The preview stops at 16 MB of Markdown, and its text is selected one block at a time, while you write in it.
- A draw.io file is drawn by LUCID-TEXT itself, with the libraries of draw.io. A rare shape can be missing and is then a box, and a picture on the web is not loaded.
- Word and PDF files are only read. A `.docx` is laid out by LUCID-TEXT itself, so a line or a page can end elsewhere than in Word. Pictures in EMF or WMF are a frame with their name, equations are plain text, and an old `.doc` does not open.
- The JSON table stops at 64 MB and at 500 columns, and is only read: the text is changed in the text.
- Colours follow patterns and do not understand the code: unusual code can be coloured wrongly.
- The encoding of a file without a mark is a guess. If it is wrong, click it in the status bar and read the file again with another one.
- Under Linux, "Uninstall" is a command, not a button.
- Not tried yet: Windows 10, an ARM64 computer, and daily use on a Linux desktop.

## Build from source

On Windows 10 or 11 you need:

- [rustup](https://rustup.rs/). It installs the Rust version pinned in [rust-toolchain.toml](rust-toolchain.toml) by itself
- [Build Tools for Visual Studio](https://visualstudio.microsoft.com/downloads/) with "Desktop development with C++", which includes the Windows SDK

```sh
git clone https://github.com/SimplementJohn/LUCID-TEXT
cd LUCID-TEXT
cargo run -p app              # the program
cargo run -p app -- --demo    # with made-up texts, for screenshots
cargo build -p app --release  # target/release/lucid-text.exe
```

On Ubuntu or Debian you need rustup and `xargs sudo apt install -y < packaging/linux/build-packages.txt`. `packaging/linux/package.sh` makes the `.deb` and the AppImage.

NASM is not needed on Windows x64. Building **on an ARM64 computer** may also need CMake and clang (LLVM). If the repository is on a network drive, point `CARGO_TARGET_DIR` at a local folder: the build is very slow otherwise.

## Contributing

Issues and pull requests are welcome, in English or in French. Start with [CONTRIBUTING.md](CONTRIBUTING.md), then [GUARDRAILS.md](GUARDRAILS.md).

## License

[MIT](LICENSE). The updater, the installation and the typing effect come from [RUSTY-RDC](https://github.com/SimplementJohn/RUSTY-RDC), the project workflow from [rusty-teams](https://github.com/danieldaeschle/rusty-teams) by Daniel Däschle, the grammars from the projects that [two-face](https://github.com/CosmicHorrorDev/two-face) and bat bring together. See [NOTICE](NOTICE).
