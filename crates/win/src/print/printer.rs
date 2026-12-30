//! The question of Windows for a printer, and the way to it.

use windows::{
    Win32::{
        Foundation::{GlobalFree, HGLOBAL, HWND},
        Graphics::{
            Direct2D::{
                Common::D2D_SIZE_F, D2D1_COLOR_SPACE_SRGB, D2D1_PRINT_CONTROL_PROPERTIES,
                D2D1_PRINT_FONT_SUBSET_MODE_DEFAULT,
            },
            Gdi::{
                CreateICW, DEVMODEW, DM_ORIENTATION, DeleteDC, GetDeviceCaps, HORZRES, LOGPIXELSX, LOGPIXELSY,
                PHYSICALHEIGHT, PHYSICALOFFSETX, PHYSICALOFFSETY, PHYSICALWIDTH, VERTRES,
            },
            Imaging::{CLSID_WICImagingFactory, IWICImagingFactory},
            Printing::{
                ClosePrinter, DocumentPropertiesW, OpenPrinterW, PRINTER_HANDLE,
                PrintTicket::{
                    PTCloseProvider, PTConvertDevModeToPrintTicket, PTOpenProvider, kPTJobScope, kPTPageScope,
                },
            },
        },
        Storage::Xps::Printing::{IPrintDocumentPackageTargetFactory, PrintDocumentPackageTargetFactory},
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
                IStream, STREAM_SEEK_SET,
                StructuredStorage::{CreateStreamOnHGlobal, GetHGlobalFromStream},
            },
            Memory::{GlobalLock, GlobalSize, GlobalUnlock},
        },
        UI::Controls::Dialogs::{
            DEVNAMES, PD_ALLPAGES, PD_NOCURRENTPAGE, PD_NOSELECTION, PD_PAGENUMS, PD_RESULT_PRINT,
            PD_USEDEVMODECOPIESANDCOLLATE, PRINTDLGEXW, PRINTPAGERANGE, PrintDlgExW, START_PAGE_GENERAL,
        },
    },
    core::{Error, HSTRING, PCWSTR, Result},
};

use super::{Ending, Pages, Paper, Progress, direct2d::Pen};

/// Of what a printer cannot draw itself.
const DOTS: f32 = 300.;
/// Ranges like « 1-3, 7 » that can be asked for.
const MOST_RANGES: usize = 32;
/// Upright and on its side, in the settings of a printer.
const UPRIGHT: i16 = 1;
const LYING: i16 = 2;

/// The objects of COM on this thread, as long as this lives.
struct Com;

impl Com {
    fn new() -> Self {
        // SAFETY: paired with the call in `drop`, on the same thread: this is not sent anywhere.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
            .ok()
            .unwrap_or_else(|error| log::warn!("COM: {error}"));
        Self
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: see `new`.
        unsafe { CoUninitialize() };
    }
}

/// What the user chose.
struct Job {
    printer: HSTRING,
    /// The settings: a `DEVMODEW`, and what the driver adds behind it. In words of eight bytes, so that it is aligned.
    settings: Vec<u64>,
    /// From 0, with the end. Empty: all pages.
    ranges: Vec<(usize, usize)>,
}

impl Job {
    fn mode(&self) -> &DEVMODEW {
        // SAFETY: whoever makes a `Job` puts a whole DEVMODEW there.
        unsafe { &*self.settings.as_ptr().cast() }
    }

    fn bytes(&self) -> u32 {
        u32::from(self.mode().dmSize) + u32::from(self.mode().dmDriverExtra)
    }

    /// `turned`: on the other side than the user chose.
    fn ticket(&self, turned: bool) -> Result<IStream> {
        let mut settings = self.settings.clone();
        // SAFETY: the settings are a whole DEVMODEW and what belongs to it, as long as `bytes` says. Its older form has
        // the same place for everything that is told here. The provider is closed on the same thread.
        unsafe {
            if turned {
                let mode = &mut *settings.as_mut_ptr().cast::<DEVMODEW>();
                let own = &mut mode.Anonymous1.Anonymous1.dmOrientation;
                *own = if *own == LYING { UPRIGHT } else { LYING };
                mode.dmFields |= DM_ORIENTATION;
            }
            let stream = CreateStreamOnHGlobal(HGLOBAL::default(), true)?;
            let provider = PTOpenProvider(&self.printer, 1)?;
            let scope = if turned { kPTPageScope } else { kPTJobScope };
            let written =
                PTConvertDevModeToPrintTicket(provider, self.bytes(), settings.as_ptr().cast(), scope, &stream);
            _ = PTCloseProvider(provider);
            written?;
            stream.Seek(0, STREAM_SEEK_SET, None)?;
            Ok(stream)
        }
    }

    fn paper(&self) -> Result<Paper> {
        // SAFETY: the context only gives information, and is deleted here.
        unsafe {
            let printer = CreateICW(PCWSTR::null(), &self.printer, PCWSTR::null(), Some(self.mode()));
            if printer.is_invalid() {
                return Err(Error::from_thread());
            }
            let ask = |what| GetDeviceCaps(Some(printer), what) as f32;
            let (across, down) = (96. / ask(LOGPIXELSX).max(1.), 96. / ask(LOGPIXELSY).max(1.));
            let (width, height) = (ask(PHYSICALWIDTH), ask(PHYSICALHEIGHT));
            let (left, top) = (ask(PHYSICALOFFSETX), ask(PHYSICALOFFSETY));
            let edges = [
                left * across,
                (width - left - ask(HORZRES)) * across,
                top * down,
                (height - top - ask(VERTRES)) * down,
            ];
            _ = DeleteDC(printer);
            let paper = Paper {
                width: width * across,
                height: height * down,
                edge: edges.into_iter().fold(0., f32::max),
            };
            if paper.width < 1. || paper.height < 1. {
                return Err(Error::empty());
            }
            Ok(paper)
        }
    }
}

/// Memory that Windows gave. Freed with this.
struct Given(HGLOBAL);

impl Given {
    /// `None`: there is nothing.
    fn read(&self) -> Option<Vec<u64>> {
        // SAFETY: the memory belongs to us, is as long as it says, and is only read while it is locked.
        unsafe {
            let length = GlobalSize(self.0);
            let from = GlobalLock(self.0).cast::<u8>();
            if from.is_null() {
                return None;
            }
            let mut read = vec![0_u64; length.div_ceil(8)];
            std::ptr::copy_nonoverlapping(from, read.as_mut_ptr().cast(), length);
            _ = GlobalUnlock(self.0);
            Some(read)
        }
    }
}

impl Drop for Given {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: nobody else frees what the question gave us.
            _ = unsafe { GlobalFree(Some(self.0)) };
        }
    }
}

/// Whether so much memory has whole settings in it.
fn is_whole(settings: &[u64]) -> bool {
    if size_of_val(settings) < size_of::<DEVMODEW>() {
        return false;
    }
    // SAFETY: long enough, and any bytes are a DEVMODEW.
    let mode = unsafe { &*settings.as_ptr().cast::<DEVMODEW>() };
    usize::from(mode.dmSize) + usize::from(mode.dmDriverExtra) <= size_of_val(settings)
}

/// `None`: the user does not want to.
fn ask(owner: isize) -> Result<Option<Job>> {
    let mut ranges = [PRINTPAGERANGE::default(); MOST_RANGES];
    let mut question = PRINTDLGEXW {
        lStructSize: size_of::<PRINTDLGEXW>() as u32,
        hwndOwner: HWND(owner as *mut _),
        Flags: PD_ALLPAGES | PD_USEDEVMODECOPIESANDCOLLATE | PD_NOSELECTION | PD_NOCURRENTPAGE,
        nMaxPageRanges: MOST_RANGES as u32,
        lpPageRanges: ranges.as_mut_ptr(),
        nMinPage: 1,
        nMaxPage: 99_999,
        nCopies: 1,
        nStartPage: START_PAGE_GENERAL,
        ..Default::default()
    };
    // SAFETY: the question and its ranges live here until it returns.
    let asked = unsafe { PrintDlgExW(&mut question) };
    let (settings, names) = (Given(question.hDevMode), Given(question.hDevNames));
    asked?;
    if question.dwResultAction != PD_RESULT_PRINT {
        return Ok(None);
    }
    let settings = settings.read().filter(|settings| is_whole(settings));
    let (Some(settings), Some(names)) = (settings, names.read()) else {
        return Err(Error::empty());
    };
    // SAFETY: a DEVNAMES is made of four numbers, which any bytes are, and texts behind them that end inside.
    let printer = unsafe {
        let words = std::slice::from_raw_parts(names.as_ptr().cast::<u16>(), names.len() * 4);
        if words.len() * 2 < size_of::<DEVNAMES>() {
            return Err(Error::empty());
        }
        let from = usize::from((*names.as_ptr().cast::<DEVNAMES>()).wDeviceOffset);
        let name = words.get(from..).unwrap_or_default();
        let end = name.iter().position(|letter| *letter == 0).unwrap_or(name.len());
        HSTRING::from_wide(&name[..end])
    };
    let count = (question.nPageRanges as usize).min(MOST_RANGES);
    let chosen = ranges[..count].iter().map(|range| {
        let from = range.nFromPage.min(range.nToPage).max(1);
        (from as usize - 1, range.nFromPage.max(range.nToPage) as usize)
    });
    let ranges = if question.Flags.contains(PD_PAGENUMS) {
        chosen.collect()
    } else {
        Vec::new()
    };
    Ok(Some(Job {
        printer,
        settings,
        ranges,
    }))
}

pub fn ask_and_print(owner: isize, name: &str, pages: &mut dyn Pages, progress: &Progress) -> Result<Ending> {
    let _com = Com::new();
    match ask(owner)? {
        Some(job) => print(&job, name, pages, progress, None),
        None => Ok(Ending::Stopped),
    }
}

/// The printer with the settings that it has by itself.
fn printer(name: &str) -> Result<Job> {
    let printer = HSTRING::from(name);
    let mut handle = PRINTER_HANDLE::default();
    // SAFETY: the first call tells how much room the settings need, the second one fills it. The handle is closed.
    let settings = unsafe {
        OpenPrinterW(&printer, &mut handle, None)?;
        let ask = |to: Option<*mut DEVMODEW>, what| DocumentPropertiesW(None, handle, &printer, to, None, what);
        let length = ask(None, 0).max(0) as usize;
        let mut settings = vec![0_u64; length.div_ceil(8)];
        // DM_OUT_BUFFER
        let filled = ask(Some(settings.as_mut_ptr().cast()), 2);
        _ = ClosePrinter(handle);
        if filled < 0 { Vec::new() } else { settings }
    };
    if !is_whole(&settings) {
        return Err(Error::empty());
    }
    Ok(Job {
        printer,
        settings,
        ranges: Vec::new(),
    })
}

pub fn print_to_bytes(name: &str, title: &str, pages: &mut dyn Pages, progress: &Progress) -> Result<Vec<u8>> {
    let _com = Com::new();
    let job = printer(name)?;
    // SAFETY: a stream in memory of its own, read after the printer has written all of it.
    let memory = unsafe {
        let stream = CreateStreamOnHGlobal(HGLOBAL::default(), false)?;
        print(&job, title, pages, progress, Some(&stream))?;
        // The printer writes from another process, and only then its file has an end.
        let mut last = 0;
        for _ in 0..100 {
            std::thread::sleep(std::time::Duration::from_millis(200));
            let mut about = Default::default();
            stream.Stat(&mut about, windows::Win32::System::Com::STATFLAG_NONAME)?;
            if about.cbSize > 0 && about.cbSize == last {
                break;
            }
            last = about.cbSize;
        }
        (Given(GetHGlobalFromStream(&stream)?), last as usize)
    };
    let words = memory.0.read().unwrap_or_default();
    let bytes = words.iter().flat_map(|word| word.to_ne_bytes());
    Ok(bytes.take(memory.1).collect())
}

fn print(
    job: &Job,
    name: &str,
    pages: &mut dyn Pages,
    progress: &Progress,
    output: Option<&IStream>,
) -> Result<Ending> {
    use std::sync::atomic::Ordering::Relaxed;
    let paper = job.paper()?;
    let count = pages.count(paper, &|| progress.is_stopped());
    let wanted: Vec<usize> = if job.ranges.is_empty() {
        (0..count).collect()
    } else {
        let ranges = job.ranges.iter();
        ranges.flat_map(|(from, to)| *from..(*to).min(count)).collect()
    };
    if progress.is_stopped() {
        return Ok(Ending::Stopped);
    }
    if wanted.is_empty() {
        return Ok(Ending::Printed(0));
    }
    progress.all.store(wanted.len(), Relaxed);
    let mut pen = Pen::new()?;
    // SAFETY: plain calls with objects of this thread. The job is closed or cancelled before they go.
    unsafe {
        let pictures: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let targets: IPrintDocumentPackageTargetFactory =
            CoCreateInstance(&PrintDocumentPackageTargetFactory, None, CLSCTX_INPROC_SERVER)?;
        let ticket = job.ticket(false)?;
        let target =
            targets.CreateDocumentPackageTargetForPrintJob(&job.printer, &HSTRING::from(name), output, &ticket)?;
        let about = D2D1_PRINT_CONTROL_PROPERTIES {
            fontSubset: D2D1_PRINT_FONT_SUBSET_MODE_DEFAULT,
            rasterDPI: DOTS,
            colorSpace: D2D1_COLOR_SPACE_SRGB,
        };
        let control = pen.device.CreatePrintControl(&pictures, &target, Some(&about))?;
        let mut one = |index: usize| -> Result<()> {
            let Some(sheet) = pages.sheet(index) else {
                log::warn!("page {} cannot be drawn", index + 1);
                return Err(Error::empty());
            };
            let turned = (sheet.width > sheet.height) != (paper.width > paper.height) && sheet.width != sheet.height;
            let (width, height) = if turned {
                (paper.height, paper.width)
            } else {
                (paper.width, paper.height)
            };
            let fitting = (width / sheet.width).min(height / sheet.height);
            // A hair too large, as Letter in millimetres, is not worth another size of the letters.
            let scale = if fitting < 0.99 { fitting } else { 1. };
            let corner = ((width - sheet.width * scale) / 2., (height - sheet.height * scale) / 2.);
            let list = pen.draw(&sheet, scale, corner)?;
            let ticket = turned.then(|| job.ticket(true)).transpose()?;
            control.AddPage(&list, D2D_SIZE_F { width, height }, ticket.as_ref(), None, None)
        };
        for (done, index) in wanted.iter().enumerate() {
            if progress.is_stopped() {
                _ = target.Cancel();
                return Ok(Ending::Stopped);
            }
            if let Err(error) = one(*index) {
                _ = target.Cancel();
                return Err(error);
            }
            progress.done.store(done + 1, Relaxed);
        }
        control.Close()?;
    }
    Ok(Ending::Printed(wanted.len()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::print::{Face, Mark, Pixels, Sheet};

    struct Two;

    impl Pages for Two {
        fn count(&mut self, _: Paper, _: &dyn Fn() -> bool) -> usize {
            2
        }

        fn sheet(&mut self, index: usize) -> Option<Sheet> {
            let face = Face {
                family: "Segoe UI".into(),
                size: 20.,
                weight: 400,
                is_italic: false,
                spacing: 1.,
                is_loose: true,
            };
            let (width, height) = if index == 0 { (700., 900.) } else { (1200., 600.) };
            let square = vec![(100., 200.), (200., 200.), (200., 300.), (100., 300.)];
            Some(Sheet {
                width,
                height,
                marks: vec![
                    Mark::Text {
                        x: 100.,
                        base: 100.,
                        text: format!("Page {} é 日本", index + 1),
                        face: face.into(),
                        colour: 0x0000_00ff,
                    },
                    Mark::Fill {
                        points: square.clone(),
                        colour: 0xff00_0080,
                    },
                    Mark::Line {
                        points: square,
                        width: 2.,
                        colour: 0x0000_ffff,
                        dash: Some((6., 4.)),
                    },
                    Mark::Picture {
                        place: [300., 200., 400., 300.],
                        seen: [300., 200., 350., 300.],
                        width: 2,
                        height: 1,
                        pixels: Pixels(std::sync::Arc::new(vec![0, 0, 255, 255, 0, 255, 0, 128])),
                    },
                ],
            })
        }
    }

    #[test]
    fn each_mark_becomes_a_command() {
        let mut pen = Pen::new().unwrap();
        for index in 0..2 {
            pen.draw(&Two.sheet(index).unwrap(), 0.5, (10., 10.)).unwrap();
        }
    }

    #[test]
    #[ignore = "needs the printer of Windows that writes PDF files"]
    fn a_real_printer_takes_it() {
        let bytes = print_to_bytes("Microsoft Print to PDF", "test", &mut Two, &Progress::default()).unwrap();
        assert!(bytes.starts_with(b"%PDF"), "{} bytes", bytes.len());
    }
}
