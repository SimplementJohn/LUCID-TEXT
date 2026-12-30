# AGENTS.md

LUCID-TEXT: a very fast text editor in Rust with GPUI, with a Markdown preview beside the text when wanted. For Windows, and for Linux.

## Read first

- `GUARDRAILS.md`: what must never happen to the text of a user. It wins over everything else.
- `CONTRIBUTING.md`: scope and pull request rules.

## Commands

| Task | Command |
|---|---|
| Run with made-up data | `cargo run -p app -- --demo` |
| Format | `cargo fmt` |
| Lint, as in CI | `cargo clippy --workspace --all-targets -- -D warnings` |
| Test one crate | `cargo test -p <crate> <filter>` |
| Test everything | `cargo t` |
| Dependencies | `cargo deny --locked check licenses sources advisories` |
| Make the `.deb` and the AppImage, on Linux | `packaging/linux/package.sh target/release/lucid-text <version> <folder>` |
| CI scripts | `cd .github/scripts && python -m unittest` |
| Shapes of draw.io, from a checkout of its repository | `python scripts/pack-drawio.py <checkout>` |
| Print into a PDF file without a question, on Windows | `lucid-text --demo --print-to=out.pdf [file]`, with `--demo=side` for the preview of the file |
| Icons, after a change of the logo | `python scripts/make-icons.py` |
| Pictures of the README, from pictures of the window | `python scripts/readme-pictures.py <folder>` |
| Picture of a window | `powershell -ExecutionPolicy Bypass -File scripts/window-shot.ps1 -Exe <lucid-text.exe> -Out <shot.png> -Arguments "--demo" -WaitSeconds 2` |

If the repository is on a network drive, set `CARGO_TARGET_DIR` to a local folder.

## Rules

- Comments and code in English. Comments say why, not what.
- Every text the user sees goes through `ui_kit::tr(french, english)`, or `tr_count` behind a number. A new or changed text also changes one line in each file of `crates/win/languages`: a test of `app` names the missing ones.
- Colours are named in `crates/ui/ui-kit/src/theme.rs` only.
- `unsafe` lives in `crates/win`, always with a `SAFETY` comment.
- Nothing slow on the interface thread: reading, saving, colouring and Markdown run in the background.
- Work of one frame depends on the visible lines, never on the length of the file.
- No text of the user in a log or an error.
- Tests write in temporary folders only, never in the folder of the user's own settings.
- No placeholder: a feature that is not there is not shown.

## Where a change lives

| Change | Place |
|---|---|
| Command line, start, window, menus, shortcuts, dialogs, status bar, `--demo` | `crates/app` |
| The page of the settings, how each kind of file and each extension opens | `crates/app/src/settings.rs`, how it is drawn and searched in `settings/`; the kinds in `document.rs`; what is kept in `crates/files/src/store.rs` |
| Text, selections, undo, search | `crates/buffer` |
| Encodings, reading, saving, the session, preferences, recent files | `crates/files` |
| Languages and their colours | `crates/syntax` |
| Drawing a text, keys, mouse, its search | `crates/ui/editor`; the typing effect in `ink.rs` |
| The search card that all views share | `find.rs` in `crates/ui/ui-kit`; what each preview looks through in `find.rs` and `impl Finds` of `crates/ui/preview` |
| Printing | the pages of each kind of file in `print/` of `crates/ui/preview`; the way to the printer in `crates/win/src/print.rs`; the command in `crates/app/src/printing.rs` |
| The bar of the tabs | `crates/ui/tabs` |
| Markdown preview, JSON table, draw.io diagram, pictures, SVG, PDF, Word files (`docx`), hexadecimal view | `crates/ui/preview` |
| Pages of a PDF: drawing, dark colours, links, search | `pdf/` in `crates/ui/preview` |
| Playing a GIF | `film.rs` in `crates/ui/preview` |
| Moving and zooming in a diagram, a picture or pages | `stage.rs` in `crates/ui/preview` |
| Colours, fonts | `crates/ui/ui-kit` |
| Finding, checking and installing updates | `crates/updater` |
| Installing the program, one instance, icons, registry | `crates/win` |
| Menu entry and packages of Linux | `packaging/linux` |
| HyperGlass | `crates/win/src/glass.rs`; when it shows in `host.rs` of `ui-kit` |
| Changed copies of libraries | `vendor`, each with a `CHANGES-LUCID-TEXT.md` |
| Themes, the look of rustyfiles | `crates/ui/ui-kit/src/theme.rs`, `host.rs`; reading `look.json` and what the add-on leaves out in `crates/app/src/add_on.rs` |
| Languages of the program: the list, the one of the system, forms of a number | `crates/win/src/i18n.rs`; the texts in `crates/win/languages` |
| Workflows, release, PR gate | `.github` |

## Crate layers

| Layer | Crates | May use |
|---|---|---|
| Program | `app` | everything below |
| Views | `editor`, `tabs`, `preview` | `ui-kit` and the base |
| Widgets | `ui-kit` | `win` |
| Base | `buffer`, `files`, `syntax`, `updater`, `win` | none of ours |

- The views do not use each other. `app` connects them with events.
- GPUI is used only in `app` and `crates/ui`.
- `crates/app/tests/layers.rs` checks this table, and where colours are named.

## Before you open the PR

1. Run the format, lint and test commands above.
2. Read the diff again as a reviewer would, best with a fresh agent session. Fix what is real.
3. Title: `type(scope): message`, from the user's view.
4. Fill in the Summary and Tests sections of the template. Never write that something works if you did not run it.
5. A change under `crates/ui/` in a `src/` folder needs a screenshot taken with `--demo`. No visible change: tick `- [x] No visible change` and say why.
6. Look at the `Ready for review` check, or run `python .github/scripts/pr_gate.py --dry-run <PR number>`. The labels `gate: no visual` and `gate: skip` are for maintainers only.
