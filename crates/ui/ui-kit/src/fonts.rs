//! The fonts of the interface.

/// For menus, tabs and the status bar.
pub const TEXT: &str = if cfg!(windows) { "Segoe UI" } else { "DejaVu Sans" };
/// For the text itself.
pub const MONO: &str = if cfg!(windows) { "Consolas" } else { "DejaVu Sans Mono" };
/// Of the interface, in pixels.
pub const SIZE: f32 = 12.;
