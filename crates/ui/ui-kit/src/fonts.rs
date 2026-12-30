//! The fonts of the interface.

/// For menus, tabs and the status bar.
const TEXT: &str = if cfg!(windows) { "Segoe UI" } else { "DejaVu Sans" };
/// For the text itself.
pub const MONO: &str = if cfg!(windows) { "Consolas" } else { "DejaVu Sans Mono" };
/// Of the interface, in pixels.
const SIZE: f32 = 12.;

pub fn text() -> &'static str {
    crate::host::font().unwrap_or(TEXT)
}

pub fn size() -> f32 {
    SIZE * crate::host::size()
}
