#![expect(unsafe_code, reason = "CoreFoundation, CoreGraphics and CoreText calls are unsafe")]

use std::ffi::c_void;
use std::ptr::NonNull;

use fontique::Blob;
use objc2_core_foundation::{
    CFAllocator, CFAllocatorContext, CFArray, CFData, CFNumber, CFRetained, CGAffineTransform, CGPoint,
};
use objc2_core_graphics::{CGBitmapContextCreate, CGColorSpace, CGContext, CGImageAlphaInfo, CGImageByteOrderInfo};
use objc2_core_text::{CTFont, CTFontDescriptor, CTFontManagerCreateFontDescriptorsFromData};
use read_fonts::TableProvider;

/// Where a face's font comes from, for CoreText.
pub(crate) struct Source {
    pub(crate) blob: Blob<u8>,
    pub(crate) index: u32,
    /// Variation axis tags with their values' bits.
    pub(crate) variations: Vec<(u32, u32)>,
}

/// The CoreText font for `source` at `size` pixels, sharing the blob's
/// bytes, at the face's variation or else the default instance, since
/// CoreText lists a variable font's named instances as its faces. `None`
/// when CoreText's face is not the one asked for.
pub(crate) fn font(source: &Source, size: f32) -> Option<CFRetained<CTFont>> {
    unsafe extern "C-unwind" fn release(_: *mut c_void, info: *mut c_void) {
        // SAFETY: `info` is the box made below, and CoreFoundation calls this
        // once, when the data is freed.
        drop(unsafe { Box::from_raw(info.cast::<Blob<u8>>()) });
    }
    let bytes = source.blob.data();
    let face = read_fonts::FontRef::from_index(bytes, source.index).ok()?;
    let length = bytes.len().try_into().ok()?;
    let info = Box::into_raw(Box::new(source.blob.clone()));
    let mut context = CFAllocatorContext {
        version: 0,
        info: info.cast(),
        retain: None,
        release: None,
        copyDescription: None,
        allocate: None,
        reallocate: None,
        deallocate: Some(release),
        preferredSize: None,
    };
    // SAFETY: the context outlives the call, and the allocator only frees
    // the box that keeps the bytes alive for as long as the data lasts.
    let data = unsafe {
        let Some(owner) = CFAllocator::new(None, &raw mut context) else {
            drop(Box::from_raw(info));
            return None;
        };
        CFData::with_bytes_no_copy(None, bytes.as_ptr(), length, Some(&owner))?
    };
    // SAFETY: the data is valid, and the array holds font descriptors.
    let descriptors: CFRetained<CFArray<CTFontDescriptor>> =
        unsafe { CFRetained::cast_unchecked(CTFontManagerCreateFontDescriptorsFromData(&data)) };
    let mut descriptor = descriptors.get(usize::try_from(source.index).ok()?)?;
    let axes = face.fvar().ok().and_then(|fvar| fvar.axes().ok());
    for axis in axes.into_iter().flatten() {
        let tag = u32::from_be_bytes(axis.axis_tag().to_be_bytes());
        let value = source.variations.iter().find(|&&(axis, _)| axis == tag);
        let value = value.map_or(axis.default_value().to_f32(), |&(_, value)| f32::from_bits(value));
        let tag = CFNumber::new_i64(i64::from(tag));
        // SAFETY: the axis is a number, as CoreText expects.
        descriptor = unsafe { descriptor.copy_with_variation(&tag, f64::from(value)) };
    }
    // SAFETY: a null matrix is the identity.
    let font = unsafe { CTFont::with_font_descriptor(&descriptor, f64::from(size), std::ptr::null()) };
    let glyphs = face.maxp().ok()?.num_glyphs();
    // SAFETY: the font is valid.
    (usize::try_from(unsafe { font.glyph_count() }) == Ok(usize::from(glyphs))).then_some(font)
}

struct Glyph {
    font: CFRetained<CTFont>,
    id: u16,
    x: f32,
    y: f32,
    skew: f32,
    bold: Option<f32>,
}

/// Glyphs drawn by CoreText with font smoothing, which darkens their edges,
/// as macOS draws text.
#[derive(Default)]
pub(crate) struct Glyphs(Vec<Glyph>);

impl Glyphs {
    /// Adds `glyph` with its pen at `x` and baseline at `y` in slot pixels,
    /// slanted by `skew` and drawn again `bold` pixels to the right.
    pub(crate) fn add(&mut self, font: &CFRetained<CTFont>, glyph: u32, x: f32, y: f32, skew: f32, bold: Option<f32>) {
        if let Ok(glyph) = u16::try_from(glyph) {
            self.0.push(Glyph { font: font.clone(), id: glyph, x, y, skew, bold });
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Draws the glyphs white on black and adds their coverage
    /// to the `width` × `height` `mask`.
    pub(crate) fn draw(&self, mask: &mut [u8], width: u32, height: u32) {
        if self.0.is_empty() {
            return;
        }
        let (w, h) = (width as usize, height as usize);
        let mut pixels = vec![0u8; w * h * 4];
        let info = CGImageAlphaInfo::NoneSkipFirst.0 | CGImageByteOrderInfo::Order32Little.0;
        let space = CGColorSpace::new_device_rgb();
        // SAFETY: the pixels hold `height` rows of `width` four-byte pixels
        // and outlive the context.
        let Some(context) =
            (unsafe { CGBitmapContextCreate(pixels.as_mut_ptr().cast(), w, h, 8, w * 4, space.as_deref(), info) })
        else {
            return;
        };
        CGContext::set_should_antialias(Some(&context), true);
        CGContext::set_allows_font_smoothing(Some(&context), true);
        CGContext::set_should_smooth_fonts(Some(&context), true);
        CGContext::set_rgb_fill_color(Some(&context), 1.0, 1.0, 1.0, 1.0);
        for glyph in &self.0 {
            for x in std::iter::once(glyph.x).chain(glyph.bold.map(|shift| glyph.x + shift)) {
                let matrix = CGAffineTransform {
                    a: 1.0,
                    b: 0.0,
                    c: f64::from(glyph.skew),
                    d: 1.0,
                    tx: f64::from(x),
                    ty: f64::from(height as f32 - glyph.y),
                };
                CGContext::set_text_matrix(Some(&context), matrix);
                let origin = CGPoint { x: 0.0, y: 0.0 };
                // SAFETY: one glyph and one position, drawn into a live context.
                unsafe { glyph.font.draw_glyphs(NonNull::from(&glyph.id), NonNull::from(&origin), 1, &context) };
            }
        }
        drop(context);
        for (coverage, pixel) in mask.iter_mut().zip(pixels.as_chunks::<4>().0) {
            *coverage = (*coverage).max(pixel[1]);
        }
    }
}
