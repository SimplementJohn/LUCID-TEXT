---
title: Everything a text can have
date: 2026-12-28
---

# Lucid Text, a very fast editor

A paragraph with **strong**, *emphasised*, ***both***, ~~struck~~ words, `inline code`, a [link](https://example.org/page "with a title"), a bare address https://example.org/a_(b), and a footnote[^one]. It is long enough to be broken over more than one line, because the height of a line decides whether a text is pleasant to read.
This line continues the paragraph.  
And this one comes after a hard break. Press <kbd>Ctrl</kbd> + <kbd>S</kbd> to save, and mind the types: Vec<T>.

## Lists

- First, with `code`
- Second, a longer item that has to go on in the next line of the page to show that the text stays aligned with itself and not with the marker
  - Inside
    - Deeper
      1. Deepest
  - Inside again
- Third

9. Nine
10. Ten
11. Eleven

Loose:

- An item with two paragraphs.

  The second one.

- Another item.

### Tasks

- [x] Open a file of 100 MB
- [ ] Write the preview
  - [x] Tables
  - [ ] Pictures

## Quotes

> The best editor is the one you do not notice.
>
> > Someone else said that before.
>
> - with a list
> - in it

> [!NOTE]
> Something worth to know, with a [link](#code).

> [!WARNING]
> Not saved yet.

> [!TIP]
> Try it.

## Code

```rust
/// Greets somebody.
fn main() -> Result<(), Error> {
    let name = std::env::args().nth(1).unwrap_or("world".into());
    println!("Hello {name}! {}", 42); // done
    Ok(())
}
```

```json
{ "name": "lucid", "fast": true, "size": 1.5 }
```

    indented code, without a language

## Tables

| Name | What it does | Lines |
|:-----|:-------------|------:|
| `buffer` | Text, selections, undo and search, in a rope that never copies the whole file | 1 200 |
| `files` | Encodings, **saving** and the [session](#lists) | 900 |
| `ui` | Everything else | 12 |

| a | b |
|---|:-:|
| 1 | 2 |

## Pictures

![The logo](picture.png)

[![build](https://img.example.org/build.svg)](https://ci.example.org) ![licence](https://img.example.org/mit.svg)

Text before ![small](missing.png) and after.

---

<p align="center">
  <b>In the middle</b><br>
  of the page
</p>

<details>
<summary>More</summary>

What was hidden.

</details>

#### Level four

##### Level five

###### Level six

Écrit en français : « Où est l’œuvre ? » — naïve, façade, 日本語, Ελληνικά, emoji 🦀 🚀 ✅.

[^one]: The note itself, with *some* style.
