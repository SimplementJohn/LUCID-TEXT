# Decisions

Short notes for choices that are easy to argue about again. `ROADMAP.md` says what we build. `GUARDRAILS.md` says what must never happen to a text. A decision record says why we took one reasonable path over another.

Write one when a future contributor would otherwise have to guess. Skip it for a bug fix, a refactoring, or anything `GUARDRAILS.md` already settles.

## How to add one

1. Copy `0000-template.md` to `NNNN-short-title.md`, with the next free number.
2. Fill in `status` and `date`. The status starts as `proposed` and becomes `accepted` when the pull request is merged.
3. If a later decision replaces it, set the old one to `superseded` and fill in `superseded-by`. Do not rewrite it.

## Records

| | Decision |
|---|---|
| [0001](0001-gpui-and-own-text-view.md) | GPUI, with a text view of our own |
| [0002](0002-rope-and-visible-lines.md) | A rope, and work for the visible lines only |
| [0003](0003-typing-effect.md) | The typing effect |
| [0004](0004-safe-saving.md) | Saving that never loses a text |
| [0005](0005-tabs-kept-or-not.md) | Tabs that are kept, or not at all |
| [0006](0006-syntect.md) | Colours with syntect |
| [0007](0007-updates-from-github.md) | Updates from GitHub |
| [0008](0008-installs-itself.md) | The program installs itself |
| [0009](0009-writing-in-the-preview.md) | Writing in the preview |
| [0010](0010-automatic-saving.md) | Automatic saving |
| [0011](0011-drafts.md) | Drafts, and both buttons on at first |
| [0012](0012-shapes-of-draw-io.md) | The shapes of draw.io, inside the program |
| [0013](0013-pictures-and-pdf.md) | Pictures, SVG and PDF, only to look at |
| [0014](0014-word-files.md) | Word files, laid out by us |
| [0015](0015-languages.md) | Languages, found by the English text |
| [0016](0016-themes-and-rustyfiles.md) | Themes, and an add-on of rustyfiles |
| [0017](0017-materials-and-hyperglass.md) | Materials, and HyperGlass for everybody |
| [0018](0018-settings.md) | A page of settings, and how each kind of file opens |
| [0019](0019-search-and-paper.md) | One search for all views, and pages for a printer |
