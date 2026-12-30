//! Printing what is seen, in the background.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use gpui_kit::*;
use preview::Printable;
use ui_kit::tr;
use win::print::{self, Ending};

use crate::{
    command::Command,
    document::{Kind, View},
    workspace::Workspace,
};

/// Between two looks at how far it is.
const LOOK: Duration = Duration::from_millis(100);

#[cfg(windows)]
fn into_file(name: &str, mut pages: Box<dyn print::Pages>, path: &Path) {
    let started = std::time::Instant::now();
    let bytes = print::to_bytes("Microsoft Print to PDF", name, pages.as_mut());
    let bytes = bytes.unwrap_or_default();
    eprintln!("{} bytes in {:.1} s", bytes.len(), started.elapsed().as_secs_f32());
    if let Err(error) = std::fs::write(path, bytes) {
        eprintln!("{error}");
    }
}

#[cfg(not(windows))]
fn into_file(_: &str, _: Box<dyn print::Pages>, _: &Path) {
    eprintln!("printing needs Windows");
}

impl Workspace {
    /// Bytes and tables have no form on paper. The text of a table has one.
    pub fn can_print(&self) -> bool {
        let is_shown = self.active().is_some_and(|document| {
            let has_pages = document.docx.is_some() || document.pages.is_some();
            document.editor().is_some() || document.view != View::Text && has_pages
        });
        print::can_print() && self.printing.is_none() && is_shown
    }

    /// The pages of what is seen: of the preview when it is there, else of the text.
    pub fn printable(&self, cx: &App) -> Option<(String, Printable)> {
        let document = self.active()?;
        let name = document.title(cx).to_string();
        let has_preview = document.view != View::Text;
        let seen = match document.kind(cx).filter(|_| has_preview) {
            Some(Kind::Word) => document.docx.as_ref().map(|docx| docx.read(cx).print(cx)),
            Some(Kind::Diagram) => document.diagram.as_ref().map(|diagram| diagram.read(cx).print(cx)),
            Some(Kind::Markdown) => {
                let preview = document.preview.as_ref();
                preview.map(|preview| preview.read(cx).print(name.clone(), cx))
            }
            // Tables have no form on paper, but their text has.
            Some(Kind::Json) => None,
            Some(Kind::Pdf | Kind::Svg) | None => {
                let pages = document.pages.as_ref().filter(|_| has_preview);
                pages.map(|pages| pages.read(cx).print(cx))
            }
        };
        let pages = seen.or_else(|| {
            let editor = document.editor()?.read(cx);
            Some(Ok(preview::print_text(
                editor.text(),
                editor.language(),
                name.clone(),
                cx,
            )))
        })?;
        Some((name, pages))
    }

    pub fn print(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_print() {
            return;
        }
        // What is written in the preview belongs to the text first.
        self.end_part(cx);
        let (name, pages) = match self.printable(cx) {
            Some((name, Ok(pages))) => (name, pages),
            Some((_, Err(why))) => return self.say(why, false, cx),
            None => return,
        };
        let owner = win::window::hwnd(window);
        if owner == 0 {
            return;
        }
        let progress = print::start(owner, name, pages);
        let looked = progress.clone();
        let look = cx.spawn(async move |this, cx| {
            let ending = loop {
                cx.background_executor().timer(LOOK).await;
                if let Some(ending) = looked.ending() {
                    break ending;
                }
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    return;
                }
            };
            this.update(cx, |this, cx| {
                this.printing = None;
                match ending {
                    Ending::Printed(0) => this.say(
                        tr("Aucune de ces pages n’existe", "None of these pages exist"),
                        false,
                        cx,
                    ),
                    Ending::Printed(count) => {
                        let sent = tr("Envoyé à l’imprimante, pages :", "Sent to the printer, pages:");
                        this.say(format!("{sent} {count}"), true, cx);
                    }
                    Ending::Stopped => cx.notify(),
                    Ending::Failed => this.say(tr("L’impression a échoué", "Printing failed"), false, cx),
                }
            })
            .ok();
        });
        self.printing = Some((progress, look));
        cx.notify();
    }

    /// For who tries what printing gives. The printer is the one of Windows that writes files.
    /// `beside`: with its preview.
    pub fn print_into(&self, path: PathBuf, beside: bool, window: &Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            if beside {
                cx.background_executor().timer(Duration::from_secs(2)).await;
                let show = |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                    this.run(Command::NextPreview, window, cx);
                };
                this.update_in(cx, show).ok();
            }
            // Pictures and long documents come after the window.
            cx.background_executor().timer(Duration::from_secs(4)).await;
            let pages = this.read_with(cx, |this, cx| this.printable(cx)).ok().flatten();
            match pages {
                Some((name, Ok(pages))) => {
                    let work = async move { into_file(&name, pages, &path) };
                    cx.background_executor().spawn(work).await;
                }
                Some((_, Err(why))) => eprintln!("{why}"),
                None => eprintln!("nothing to print"),
            }
            cx.update(|_, cx| cx.quit()).ok();
        })
        .detach();
    }

    /// For the status bar. `None`: nothing is printed, or the user still chooses a printer.
    pub fn printing_text(&self) -> Option<String> {
        let (progress, _) = self.printing.as_ref()?;
        let (done, all) = progress.pages()?;
        Some(format!("{} {done} / {all}", tr("Impression", "Printing")))
    }
}
