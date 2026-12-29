<div align="center">

<img src="crates/app/assets/icon/lucid-text-256.png" alt="LUCID-TEXT logo" width="120">

# LUCID-TEXT

**A very fast text editor in Rust. It also shows your Markdown, Word, PDF, draw.io, JSON and pictures.**

[![Test](https://github.com/SimplementJohn/LUCID-TEXT/actions/workflows/test.yml/badge.svg)](https://github.com/SimplementJohn/LUCID-TEXT/actions/workflows/test.yml)
[![Release](https://img.shields.io/github/v/release/SimplementJohn/LUCID-TEXT?color=f9ae58)](https://github.com/SimplementJohn/LUCID-TEXT/releases/latest)
[![Rust](https://img.shields.io/badge/Rust-2024-dea584?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![GPUI](https://img.shields.io/badge/UI-GPUI-c4642d)](https://www.gpui.rs/)
[![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20Linux-3b3b3b)](#install)
[![License: MIT](https://img.shields.io/badge/license-MIT-2ea043)](LICENSE)

[![Download for Windows](https://img.shields.io/badge/Download%20for%20Windows-f97316?style=for-the-badge)](https://github.com/SimplementJohn/LUCID-TEXT/releases/latest)
[![Download for Linux](https://img.shields.io/badge/Download%20for%20Linux-3b3b3b?style=for-the-badge&logo=linux&logoColor=white)](https://github.com/SimplementJohn/LUCID-TEXT/releases/latest)

[Install](#install) · [Features](#features) · [Shortcuts](#shortcuts) · [How it works](#how-it-works) · [Updates](#updates) · [Limitations](#limitations) · [Build](#build-from-source) · [Roadmap](ROADMAP.md) · [Français](README.fr.md)

<a href="https://github.com/SimplementJohn/LUCID-TEXT/releases/latest"><img src="docs/images/hero.webp" alt="Three windows of LUCID-TEXT: a Markdown file with its preview, a JSON table and a draw.io diagram" width="100%"></a><br>
<sub>A Markdown file and its preview. Behind: a JSON file as a table, and a draw.io diagram.</sub>

</div>

Sometimes you need a quick notepad, sometimes you read a long `.md`. LUCID-TEXT does both in one small window, and has four menus: File, Edit, View, Help.

## At a glance

Open a file, and see what it is. One orange line shows the two looks of a page: dark like the program, or white like paper. **The moon** changes it.

<table>
<tr>
<td width="50%" align="center"><a href="#word-and-pdf-files"><img src="docs/images/docx.webp" alt="Word: Pages, tables, charts, a table of contents to click"></a><br><b>Word</b><br><sub>Pages, tables, charts, a table of contents to click</sub></td>
<td width="50%" align="center"><a href="#word-and-pdf-files"><img src="docs/images/pdf.webp" alt="PDF: Search, copy, links, and a table of contents"></a><br><b>PDF</b><br><sub>Search, copy, links, and a table of contents</sub></td>
</tr>
<tr>
<td width="50%" align="center"><a href="#a-drawio-file-as-its-drawing"><img src="docs/images/drawio.webp" alt="draw.io: The real shapes, all the pages"></a><br><b>draw.io</b><br><sub>The real shapes, all the pages</sub></td>
<td width="50%" align="center"><a href="#a-json-file-as-a-table"><img src="docs/images/json.webp" alt="JSON: A table, with a colour for each column"></a><br><b>JSON</b><br><sub>A table, with a colour for each column</sub></td>
</tr>
<tr>
<td width="50%" align="center"><a href="#pictures-and-svg"><img src="docs/images/svg.webp" alt="SVG and pictures: Drawn again while you write"></a><br><b>SVG and pictures</b><br><sub>Drawn again while you write</sub></td>
<td width="50%" align="center"><a href="#markdown-beside-the-text"><img src="docs/images/write.webp" alt="Markdown: Write in the text, or in the preview itself"></a><br><b>Markdown</b><br><sub>Write in the text, or in the preview itself</sub></td>
</tr>
</table>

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

| | |
|---|---|
| **Fast** | A frame costs the same for ten lines or a million: only what you see is drawn. Files are read in the background |
| **Any text** | UTF-8, UTF-16 and Windows-1252, with LF or CRLF. Each file keeps what it has. A file that is not text is shown as bytes |
| **Pictures** | [PNG, JPEG, ICO, SVG](#pictures-and-svg) and [draw.io](#a-drawio-file-as-its-drawing) files are shown as what they are |
| **Documents** | [Word and PDF](#word-and-pdf-files) files with their pages and a table of contents, dark or on white |
| **Markdown** | [Preview](#markdown-beside-the-text) beside the text, alone, or not at all |
| **Tabs** | They [come back](#tabs-that-come-back-or-not), with the texts you never saved. Or each start is a clean one: one button |
| **Saving** | `Ctrl+S`, at once and without a question, [and never half a file](#saving) |
| **Typing** | Letters [appear softly](#the-typing-effect), and the caret glides |
| **Code** | Colours for many languages, several carets, search and replace with regular expressions |
| **Themes** | [Four of them](#themes), from white to black |
| **Quiet** | No account, no telemetry, no plugin. 35 languages, as your system |

Measured on the Windows 11 computer of the maintainer, with the release build:

| | |
|---|---|
| Start until the first picture | about 0.4 s, most of it to open the graphics driver |
| Read a text file of 100 MB | 0.13 s |
| Type a letter in it, change and drawing | 0.3 ms |
| Save it | 0.16 s |

### Markdown beside the text

<p align="center">
  <img src="docs/images/markdown.webp" alt="A Markdown text and its preview side by side"><br>
  <sub>The text on the left, its preview on the right.</sub>
</p>

`Ctrl+Shift+M` goes from the text to both side by side, to the preview alone, and back. The two sides scroll together. Tables, task lists and code blocks with their colours are shown, and pictures that are on your computer. A picture on the web is not loaded: it would tell its server that you opened the text.

Click a block of the preview to **write in it**: its Markdown stands there while you type, and goes into the text at once. `Esc` ends it, the arrows go to the next block, and a click behind the text adds a block. The box of a task can be ticked.

Drag the handle at the top of the preview to put it **right, below, left or above**: the place it will take is shown. A click on the handle goes from right to below.

<p align="center">
  <img src="docs/images/write.webp" alt="A Markdown text with its preview below, and a block being written in the preview"><br>
  <sub>The preview below the text, and a block being written in it.</sub>
</p>

### A draw.io file as its drawing

<p align="center">
  <img src="docs/images/drawio.webp" alt="A draw.io network diagram shown in the editor"><br>
  <sub>A <code>.drawio</code> file. Left of the line: the colours of the program. Right: those of the file.</sub>
</p>

A `.drawio` file opens as its drawing, with all its pages, and with the shapes and pictures of draw.io itself: network devices, clouds, racks. Drag to move, also with the wheel held down, `Ctrl` and the wheel to zoom, a double click to see all of it. It has the dark colours of the program; the moon at the top gives the colours of the file, on white. `Ctrl+Shift+M` goes to its XML and back. The drawing is only read: to change it, use draw.io.

### Pictures and SVG

<p align="center">
  <img src="docs/images/svg.webp" alt="An SVG text and its drawing side by side, on a light checkerboard"><br>
  <sub>An SVG text, and what it draws.</sub>
</p>

PNG, JPEG, GIF, BMP, WebP and ICO files open as pictures, an icon with each of its sizes. What is clear in a picture shows a light checkerboard. The wheel zooms, a drag moves, a double click shows all of it.

`Ctrl+Shift+M` on an SVG file shows its drawing beside the text, drawn again while you write, and sharp however near you look.

A picture is only read, and `Ctrl+Shift+M` shows its bytes.

### Word and PDF files

<p align="center">
  <img src="docs/images/docx.webp" alt="A Word document, half in the dark theme and half on white, with its table of contents at the side"><br>
  <sub>A <code>.docx</code> file, with its table of contents. Left of the line: dark. Right: as on paper.</sub>
</p>

A `.docx` or a `.pdf` file opens with its pages one below the other, to be read. The headings are at the side: click one to go there. Links work too, also those of a table of contents on the page.

The pages have the dark colours of the program, and the moon at the top turns them into white sheets of paper, as the file has them. The wheel scrolls, `Ctrl` and the wheel zooms, `Home` and `End` go to the first and the last page. Select a text with the mouse and copy it with `Ctrl+C`. In a PDF, `Ctrl+F` searches, `Alt+Left` goes back after a link, and a password is asked for when the file needs one.

### A JSON file as a table

<p align="center">
  <img src="docs/images/json.webp" alt="A JSON file with its table below, one colour for each column"><br>
  <sub>A JSON file, and its table with a colour for each column.</sub>
</p>

`Ctrl+Shift+M` on a JSON file shows a table: a row for each element, a column for each name. Click a value to go to it in the text, or a value that has others inside to open its own table. The way back is at the top, or `Backspace`. Comments, commas too many and one value in each line (`.jsonl`) are read too.

### The typing effect

<p align="center">
  <img src="docs/images/typing.webp" width="592" alt="Letters that appear while they are typed"><br>
  <sub>Recorded in the program.</sub>
</p>

What you type fades in, what you erase fades out, and the caret glides between them. It is only a drawing: a letter is in the text as soon as you press the key. The effect comes from the SSH terminal of [RUSTY-RDC](https://github.com/SimplementJohn/RUSTY-RDC). It stops when animations are off in your system, and the View menu turns it off.

### Tabs that come back, or not

<p align="center">
  <img src="docs/images/tabs.webp" alt="The bar of the tabs with its button"><br>
  <sub>The bar of the tabs. The button decides whether they are kept.</sub>
</p>

Two buttons at the right of the bar, both on at first. With the ghost, **Do not keep tabs**, each start is a clean one. Turn it off, and your tabs come back as you left them. With the disk, [**Automatic saving**](#saving), no text is lost either way. For a shared computer, turn the disk off and leave the ghost on: then nothing is remembered, neither texts nor names of files, and a text that never had a file is gone when you close. Two limits: Windows has its own list of recent files, which LUCID-TEXT does not touch, and it asks nothing when it shuts down.

### Saving

The new text is written beside the old file and takes its place only once it is complete. If another program changed the file meanwhile, LUCID-TEXT asks instead of overwriting it. If the encoding of the file lacks one of your characters, it says which one, and proposes UTF-8.

Your texts **save themselves**, as long as the disk in the bar of the tabs is on: a second after you stop typing, when you go to another program, when you close, and when Windows shuts down. It never overwrites what another program changed: the status bar tells you, and `Ctrl+S` lets you choose. A text that never had a place is kept as a draft, named after its first line: find it in **File > Open Recent**, and press `Ctrl+S` to put it where you want.

### Four menus, no more

<p align="center">
  <img src="docs/images/menu.webp" alt="The File menu"><br>
  <sub>The File menu.</sub>
</p>

The rest is in the status bar: click the encoding, the line endings or the language of the file to change them. The globe changes the language of LUCID-TEXT.

It starts in the language of your computer, or in English when it does not know that one. The globe, or **View > Language**, has 35: the 24 languages of the European Union, Albanian, Belarusian, Catalan, Icelandic, Korean, Macedonian, Norwegian, Russian, Serbian, Turkish and Ukrainian. English and French are written by hand; the others are translated by AI and not yet read by native speakers. A correction is one line in [`crates/win/languages`](crates/win/languages).

### Themes

<p align="center">
  <img src="docs/images/themes.webp" alt="The same window in the themes LUCID-TEXT, Light, Dark and Black"><br>
  <sub>LUCID-TEXT, Light, Dark and Black.</sub>
</p>

**View > Theme** changes the colours at once. LUCID-TEXT is the first one. In Light, documents and diagrams open on white.

On Windows 11, a material can show behind the bars of each theme: Mica, Acrylic, or HyperGlass, the glass of [rustyfiles](https://github.com/gelenmedya/rustyfiles), which bends and blurs what is behind the window. The text always has a solid ground.

<p align="center">
  <img src="docs/images/glass.webp" alt="LUCID-TEXT with HyperGlass, half in the theme LUCID-TEXT and half in Light, over a striped picture"><br>
  <sub>HyperGlass behind the bars.</sub>
</p>

### In rustyfiles

LUCID-TEXT can also be an add-on of the file manager [rustyfiles](https://github.com/gelenmedya/rustyfiles), once it is in its add-on store. It then takes the colours, accent, font, text size, window material and language of rustyfiles and follows them while it runs. rustyfiles installs it, updates it and removes it: LUCID-TEXT looks for no update there and opens no connection. Another theme is still yours to choose. The files `addon-x64.zip` and `addon-arm64.zip` of a release are for this store.

<p align="center">
  <img src="docs/images/rustyfiles.webp" alt="LUCID-TEXT as an add-on, half in a dark and half in a light look of rustyfiles"><br>
  <sub>The look of rustyfiles, changed while LUCID-TEXT runs.</sub>
</p>

## Shortcuts

| File and tabs | |
|---|---|
| `Ctrl+N` | New tab |
| `Ctrl+O` | Open |
| `Ctrl+S`, `Ctrl+Shift+S` | Save, save as |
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
| `Ctrl+H` | Replace |
| `Ctrl+G` | Go to a line |
| `Ctrl+D` | Select the word, then the next same one, with a caret in each |
| `Ctrl`+click | One more caret |
| `Ctrl+L` | Select the line |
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
- A moving GIF shows its first picture.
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
