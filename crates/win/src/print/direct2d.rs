//! Draws a sheet as commands, which the printer gets as they are: letters stay letters.

use std::collections::HashMap;
use std::sync::Arc;

use windows::{
    Win32::{
        Foundation::HMODULE,
        Graphics::{
            Direct2D::{
                Common::{
                    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
                    D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_PIXEL_FORMAT,
                },
                D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_PROPERTIES1, D2D1_CAP_STYLE_FLAT,
                D2D1_DASH_STYLE_CUSTOM, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_LINE_JOIN_MITER,
                D2D1_STROKE_STYLE_PROPERTIES, D2D1CreateFactory, ID2D1CommandList, ID2D1Device, ID2D1DeviceContext,
                ID2D1Factory1, ID2D1PathGeometry1, ID2D1SolidColorBrush, ID2D1StrokeStyle,
            },
            Direct3D::D3D_DRIVER_TYPE_WARP,
            Direct3D11::{D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device},
            DirectWrite::{
                DWRITE_FACTORY_TYPE_ISOLATED, DWRITE_FONT_FEATURE, DWRITE_FONT_FEATURE_TAG,
                DWRITE_FONT_FEATURE_TAG_CONTEXTUAL_ALTERNATES, DWRITE_FONT_FEATURE_TAG_KERNING,
                DWRITE_FONT_FEATURE_TAG_STANDARD_LIGATURES, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_ITALIC,
                DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT, DWRITE_LINE_METRICS, DWRITE_TEXT_RANGE,
                DWRITE_WORD_WRAPPING_NO_WRAP, DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat,
                IDWriteTextLayout, IDWriteTextLayout1, IDWriteTypography,
            },
            Dxgi::{Common::DXGI_FORMAT_B8G8R8A8_UNORM, IDXGIDevice},
        },
    },
    core::{HSTRING, Interface as _, Result, w},
};
use windows_numerics::{Matrix3x2, Vector2};

use super::{Colour, Face, Mark, Sheet};

/// Room for a line of text, more than any paper has.
const ENDLESS: f32 = 1e6;

pub struct Pen {
    factory: ID2D1Factory1,
    pub device: ID2D1Device,
    context: ID2D1DeviceContext,
    letters: IDWriteFactory,
    loose: IDWriteTypography,
    /// Of the faces that were used, by where they are.
    formats: HashMap<usize, (Arc<Face>, IDWriteTextFormat)>,
}

impl Pen {
    pub fn new() -> Result<Self> {
        let mut device: Option<ID3D11Device> = None;
        // SAFETY: plain calls that fill `device`, which lives here. Drawn by the processor: nothing is seen on a screen,
        // and a driver of a graphics card is one thing less that may fail.
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_WARP,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )?;
            let device: IDXGIDevice = device.ok_or_else(windows::core::Error::empty)?.cast()?;
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let device = factory.CreateDevice(&device)?;
            let context = device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let letters: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_ISOLATED)?;
            let loose = letters.CreateTypography()?;
            let off = |tag: DWRITE_FONT_FEATURE_TAG| DWRITE_FONT_FEATURE {
                nameTag: tag,
                parameter: 0,
            };
            loose.AddFontFeature(off(DWRITE_FONT_FEATURE_TAG_KERNING))?;
            loose.AddFontFeature(off(DWRITE_FONT_FEATURE_TAG_STANDARD_LIGATURES))?;
            loose.AddFontFeature(off(DWRITE_FONT_FEATURE_TAG_CONTEXTUAL_ALTERNATES))?;
            Ok(Self {
                factory,
                device,
                context,
                letters,
                loose,
                formats: HashMap::new(),
            })
        }
    }

    /// `scale` and `corner`: where the sheet is on the paper.
    pub fn draw(&mut self, sheet: &Sheet, scale: f32, corner: (f32, f32)) -> Result<ID2D1CommandList> {
        // SAFETY: the list and the context live here, and the list is closed after the last command.
        let list = unsafe {
            let list = self.context.CreateCommandList()?;
            self.context.SetTarget(&list);
            self.context.BeginDraw();
            self.context.SetTransform(&Matrix3x2 {
                M11: scale,
                M12: 0.,
                M21: 0.,
                M22: scale,
                M31: corner.0,
                M32: corner.1,
            });
            list
        };
        let drawn = sheet.marks.iter().try_for_each(|mark| self.mark(mark));
        // SAFETY: ends what was begun above, also after a mark that failed.
        unsafe {
            let ended = self.context.EndDraw(None, None);
            self.context.SetTarget(None);
            drawn.and(ended)?;
            list.Close()?;
        }
        Ok(list)
    }

    fn brush(&self, colour: Colour) -> Result<ID2D1SolidColorBrush> {
        let [r, g, b, a] = colour.to_be_bytes().map(|part| f32::from(part) / 255.);
        // SAFETY: the colour is only read during the call.
        unsafe { self.context.CreateSolidColorBrush(&D2D1_COLOR_F { r, g, b, a }, None) }
    }

    fn mark(&mut self, mark: &Mark) -> Result<()> {
        match mark {
            Mark::Text {
                x,
                base,
                text,
                face,
                colour,
            } => {
                let brush = self.brush(*colour)?;
                let (layout, above) = self.layout(text, face)?;
                // SAFETY: a plain call with objects that live here.
                unsafe {
                    self.context.DrawTextLayout(
                        Vector2 { X: *x, Y: base - above },
                        &layout,
                        &brush,
                        D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                    );
                }
            }
            Mark::Fill { points, colour } if points.len() > 2 => {
                let (path, brush) = (self.path(points, true)?, self.brush(*colour)?);
                // SAFETY: as above.
                unsafe { self.context.FillGeometry(&path, &brush, None) };
            }
            Mark::Line {
                points,
                width,
                colour,
                dash,
            } if points.len() > 1 && *width > 0. => {
                let (path, brush) = (self.path(points, false)?, self.brush(*colour)?);
                let style = dash.map(|dash| self.dashes(dash, *width)).transpose()?;
                // SAFETY: as above.
                unsafe { self.context.DrawGeometry(&path, &brush, *width, style.as_ref()) };
            }
            Mark::Picture {
                place,
                seen,
                width,
                height,
                pixels,
            } => self.picture(*place, *seen, (*width, *height), pixels.0.as_ref().as_ref())?,
            Mark::Fill { .. } | Mark::Line { .. } => {}
        }
        Ok(())
    }

    /// With how far the line of the letters is below its upper end.
    fn layout(&mut self, text: &str, face: &Arc<Face>) -> Result<(IDWriteTextLayout, f32)> {
        let format = self.format(face)?;
        let text: Vec<u16> = text.encode_utf16().collect();
        let whole = DWRITE_TEXT_RANGE {
            startPosition: 0,
            length: text.len() as u32,
        };
        // SAFETY: the text and the measures live here, and are only used during the calls.
        unsafe {
            let layout = self.letters.CreateTextLayout(&text, &format, ENDLESS, ENDLESS)?;
            if face.is_loose {
                layout.SetTypography(&self.loose, whole)?;
            }
            if face.spacing != 0. {
                let layout: IDWriteTextLayout1 = layout.cast()?;
                layout.SetCharacterSpacing(0., face.spacing, 0., whole)?;
            }
            let (mut lines, mut count) = ([DWRITE_LINE_METRICS::default()], 0);
            layout.GetLineMetrics(Some(&mut lines), &mut count)?;
            Ok((layout, lines[0].baseline))
        }
    }

    fn format(&mut self, face: &Arc<Face>) -> Result<IDWriteTextFormat> {
        // The face is kept too, so that nothing else can be where it is.
        let key = Arc::as_ptr(face).addr();
        if let Some((_, format)) = self.formats.get(&key) {
            return Ok(format.clone());
        }
        let style = if face.is_italic {
            DWRITE_FONT_STYLE_ITALIC
        } else {
            DWRITE_FONT_STYLE_NORMAL
        };
        // SAFETY: plain calls; the name lives until they return.
        let format = unsafe {
            let format = self.letters.CreateTextFormat(
                &HSTRING::from(&*face.family),
                None,
                DWRITE_FONT_WEIGHT(i32::from(face.weight)),
                style,
                DWRITE_FONT_STRETCH_NORMAL,
                face.size.max(0.1),
                w!(""),
            )?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            format
        };
        self.formats.insert(key, (face.clone(), format.clone()));
        Ok(format)
    }

    fn path(&self, points: &[(f32, f32)], is_filled: bool) -> Result<ID2D1PathGeometry1> {
        let at = |(x, y): (f32, f32)| Vector2 { X: x, Y: y };
        let is_closed = is_filled || points.first() == points.last() && points.len() > 3;
        let rest: Vec<Vector2> = points[1..].iter().copied().map(at).collect();
        let (begin, end) = (
            if is_filled {
                D2D1_FIGURE_BEGIN_FILLED
            } else {
                D2D1_FIGURE_BEGIN_HOLLOW
            },
            if is_closed {
                D2D1_FIGURE_END_CLOSED
            } else {
                D2D1_FIGURE_END_OPEN
            },
        );
        // SAFETY: the points live until the figure is closed.
        unsafe {
            let path = self.factory.CreatePathGeometry()?;
            let sink = path.Open()?;
            sink.BeginFigure(at(points[0]), begin);
            sink.AddLines(&rest);
            sink.EndFigure(end);
            sink.Close()?;
            Ok(path)
        }
    }

    fn dashes(&self, (part, hole): (f32, f32), width: f32) -> Result<ID2D1StrokeStyle> {
        let style = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_FLAT,
            endCap: D2D1_CAP_STYLE_FLAT,
            dashCap: D2D1_CAP_STYLE_FLAT,
            lineJoin: D2D1_LINE_JOIN_MITER,
            miterLimit: 4.,
            dashStyle: D2D1_DASH_STYLE_CUSTOM,
            dashOffset: 0.,
        };
        // SAFETY: both are only read during the call. The numbers are counted in widths of the line.
        unsafe {
            let factory: windows::Win32::Graphics::Direct2D::ID2D1Factory = self.factory.cast()?;
            factory.CreateStrokeStyle(&style, Some(&[part / width, hole / width]))
        }
    }

    fn picture(&self, place: [f32; 4], seen: [f32; 4], size: (u32, u32), pixels: &[u8]) -> Result<()> {
        if size.0 == 0 || size.1 == 0 || pixels.len() != size.0 as usize * size.1 as usize * 4 {
            return Ok(());
        }
        // Direct2D wants colours that are already as faint as they are clear.
        let mut own = pixels.to_vec();
        for [blue, green, red, alpha] in own.as_chunks_mut::<4>().0 {
            for part in [blue, green, red] {
                *part = (u32::from(*part) * u32::from(*alpha)).div_ceil(255).min(255) as u8;
            }
        }
        let about = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.,
            dpiY: 96.,
            ..Default::default()
        };
        let rect = |[left, top, right, bottom]: [f32; 4]| D2D_RECT_F {
            left,
            top,
            right,
            bottom,
        };
        let is_cut = place != seen;
        // SAFETY: `own` has a whole picture of this size, checked above, and is copied during the call.
        unsafe {
            let bitmap = self.context.CreateBitmap(
                D2D_SIZE_U {
                    width: size.0,
                    height: size.1,
                },
                Some(own.as_ptr().cast()),
                size.0 * 4,
                &about,
            )?;
            if is_cut {
                self.context
                    .PushAxisAlignedClip(&rect(seen), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            }
            self.context.DrawBitmap(
                &bitmap,
                Some(&rect(place)),
                1.,
                D2D1_INTERPOLATION_MODE_LINEAR,
                None,
                None,
            );
            if is_cut {
                self.context.PopAxisAlignedClip();
            }
        }
        Ok(())
    }
}
