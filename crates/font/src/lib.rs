mod atlas;
mod color;
#[cfg(target_os = "macos")]
mod coretext;
mod decoration;
#[cfg(target_os = "linux")]
mod fontconfig;
mod fonts;
mod raster;
mod sprite;

pub use atlas::{Atlas, Entry, Region};
pub use decoration::{Decorations, Line, draw_decorations};
pub use fonts::{Fonts, Metrics, Variant, monospace_families};
pub use raster::{Rendered, Shaped};
pub use sprite::{Sprite, draw_sprite};

/// A coverage map: one byte per pixel, rows from the top.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl Bitmap {
    pub fn new(width: u32, height: u32) -> Self {
        Self { width, height, data: vec![0; (width * height) as usize] }
    }
}

/// Premultiplied RGBA pixels, rows from the top.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColorBitmap {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}
