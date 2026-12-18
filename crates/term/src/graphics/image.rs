use std::fmt;
use std::io::Cursor;
use std::sync::Arc;

use ::image::imageops::{self, FilterType};
use ::image::{ImageFormat, ImageReader, RgbaImage};

pub(crate) const MAX_DIMENSION: u32 = 16384;
pub(crate) const MAX_PIXELS: u64 = 16 * 1024 * 1024;

/// Decoded RGBA pixels, shared by every placement that shows them.
#[derive(Clone)]
pub struct Image(Arc<Pixels>);

struct Pixels {
    width: u32,
    height: u32,
    opaque: bool,
    data: Vec<u8>,
}

impl Image {
    /// An image from rows of RGBA bytes.
    pub fn new(width: u32, height: u32, data: Vec<u8>) -> Self {
        debug_assert_eq!(data.len(), width as usize * height as usize * 4);
        let opaque = data.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 0xff);
        Self(Arc::new(Pixels { width, height, opaque, data }))
    }

    pub fn width(&self) -> u32 {
        self.0.width
    }

    pub fn height(&self) -> u32 {
        self.0.height
    }

    /// Rows of RGBA bytes, top to bottom.
    pub fn data(&self) -> &[u8] {
        &self.0.data
    }

    /// # Panics
    ///
    /// Outside the image.
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let at = (y as usize * self.0.width as usize + x as usize) * 4;
        self.0.data[at..at + 4].try_into().expect("four bytes")
    }

    /// Whether every pixel is fully opaque.
    pub fn is_opaque(&self) -> bool {
        self.0.opaque
    }

    /// Whether both share the same pixels.
    pub fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    pub(crate) fn bytes(&self) -> u64 {
        u64::from(self.0.width) * u64::from(self.0.height) * 4
    }

    pub(crate) fn key(&self) -> usize {
        Arc::as_ptr(&self.0) as usize
    }

    pub(crate) fn crop(&self, x: u32, y: u32, width: u32, height: u32) -> Self {
        let stride = self.0.width as usize * 4;
        let mut data = Vec::with_capacity(width as usize * height as usize * 4);
        for row in y..y + height {
            let start = row as usize * stride + x as usize * 4;
            data.extend_from_slice(&self.0.data[start..start + width as usize * 4]);
        }
        Self::new(width, height, data)
    }

    pub(crate) fn scale_nearest(&self, width: u32, height: u32) -> Self {
        let stride = self.0.width as usize * 4;
        let mut data = Vec::with_capacity(width as usize * height as usize * 4);
        for y in 0..u64::from(height) {
            let source = (y * u64::from(self.0.height) / u64::from(height)) as usize * stride;
            for x in 0..u64::from(width) {
                let at = source + (x * u64::from(self.0.width) / u64::from(width)) as usize * 4;
                data.extend_from_slice(&self.0.data[at..at + 4]);
            }
        }
        Self::new(width, height, data)
    }

    fn from_rgba(image: RgbaImage) -> Self {
        let (width, height) = image.dimensions();
        Self::new(width, height, image.into_raw())
    }
}

impl fmt::Debug for Image {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Image").field("width", &self.0.width).field("height", &self.0.height).finish_non_exhaustive()
    }
}

pub(crate) fn fits(width: u32, height: u32) -> bool {
    (1..=MAX_DIMENSION).contains(&width)
        && (1..=MAX_DIMENSION).contains(&height)
        && u64::from(width) * u64::from(height) <= MAX_PIXELS
}

/// A PNG's size from its header, without decoding it.
pub(crate) fn png_size(data: &[u8]) -> Option<(u32, u32)> {
    ImageReader::with_format(Cursor::new(data), ImageFormat::Png).into_dimensions().ok()
}

pub(crate) fn decode_png(data: &[u8]) -> Option<Image> {
    let image = ImageReader::with_format(Cursor::new(data), ImageFormat::Png).decode().ok()?;
    Some(Image::from_rgba(image.into_rgba8()))
}

/// The size of an image in any supported format, from its header.
pub(crate) fn image_size(data: &[u8]) -> Option<(u32, u32)> {
    ImageReader::new(Cursor::new(data)).with_guessed_format().ok()?.into_dimensions().ok()
}

/// An inline image waiting to be decoded off the terminal's thread. Its
/// placement shows nothing until [`Terminal::finish_decode`] hands back
/// the result.
///
/// [`Terminal::finish_decode`]: crate::Terminal::finish_decode
#[derive(Clone)]
pub struct DecodeJob {
    pub(crate) id: u32,
    pub(crate) data: Arc<[u8]>,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

impl DecodeJob {
    pub fn id(&self) -> u32 {
        self.id
    }

    /// Decodes the image at the size its placement asked for.
    pub fn decode(&self) -> Option<Image> {
        let image = ImageReader::new(Cursor::new(&*self.data)).with_guessed_format().ok()?.decode().ok()?;
        let mut image = image.into_rgba8();
        if image.dimensions() != (self.width, self.height) {
            image = imageops::resize(&image, self.width, self.height, FilterType::Triangle);
        }
        Some(Image::from_rgba(image))
    }
}

impl fmt::Debug for DecodeJob {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DecodeJob")
            .field("id", &self.id)
            .field("bytes", &self.data.len())
            .field("width", &self.width)
            .field("height", &self.height)
            .finish()
    }
}
