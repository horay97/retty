#![expect(unsafe_code, reason = "fontconfig's calls are unsafe")]

use std::ffi::{CStr, CString};
use std::ptr::{NonNull, null_mut};

use fontconfig_sys::constants::{FC_CHARSET, FC_FAMILY};
use fontconfig_sys::{
    FcCharSet, FcCharSetHasChar, FcConfigSubstitute, FcDefaultSubstitute, FcFontSet, FcFontSetDestroy, FcFontSort,
    FcMatchPattern, FcPatternAddString, FcPatternCreate, FcPatternDestroy, FcPatternGetCharSet, FcPatternGetString,
    FcResultMatch, FcResultNoMatch,
};

/// The fonts fontconfig falls back to from a family, best first, sorted
/// once.
pub(crate) struct Fallbacks(NonNull<FcFontSet>);

impl Fallbacks {
    pub(crate) fn new(family: &str) -> Option<Self> {
        let family = CString::new(family).ok()?;
        // SAFETY: the pattern is created, filled, sorted against and
        // destroyed here; the sorted set is owned by the result.
        unsafe {
            let pattern = FcPatternCreate();
            if pattern.is_null() {
                return None;
            }
            FcPatternAddString(pattern, FC_FAMILY.as_ptr(), family.as_ptr().cast());
            FcConfigSubstitute(null_mut(), pattern, FcMatchPattern);
            FcDefaultSubstitute(pattern);
            let mut result = FcResultNoMatch;
            let fonts = FcFontSort(null_mut(), pattern, 0, null_mut(), &raw mut result);
            FcPatternDestroy(pattern);
            NonNull::new(fonts).map(Self)
        }
    }

    /// The family of the first font that has `c`.
    pub(crate) fn family_for(&self, c: char) -> Option<String> {
        // SAFETY: the set lives as long as `self`, and the charsets and
        // strings read from its patterns are borrowed for this call only.
        unsafe {
            let set = self.0.as_ref();
            let count = usize::try_from(set.nfont).ok()?;
            for &font in std::slice::from_raw_parts(set.fonts, count) {
                let mut charset: *mut FcCharSet = null_mut();
                if FcPatternGetCharSet(font, FC_CHARSET.as_ptr(), 0, &raw mut charset) != FcResultMatch
                    || FcCharSetHasChar(charset, u32::from(c)) == 0
                {
                    continue;
                }
                let mut family = null_mut();
                if FcPatternGetString(font, FC_FAMILY.as_ptr(), 0, &raw mut family) == FcResultMatch {
                    return Some(CStr::from_ptr(family.cast()).to_string_lossy().into_owned());
                }
            }
        }
        None
    }
}

impl Drop for Fallbacks {
    fn drop(&mut self) {
        // SAFETY: the set came from `FcFontSort` and is destroyed once.
        unsafe { FcFontSetDestroy(self.0.as_ptr()) };
    }
}
