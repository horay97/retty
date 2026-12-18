use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use fontique::{
    Attributes, Blob, Collection, CollectionOptions, FallbackKey, FamilyId, FontStyle, FontWeight, FontWidth,
    GenericFamily, QueryFamily, QueryFont, QueryStatus, Script, SourceCache,
};
use harfrust::{Font, Tag};

const IGNORED: [char; 3] = ['\u{fe0e}', '\u{fe0f}', '\u{200d}'];

/// The macOS font that draws a placeholder for every character.
const LAST_RESORT: &str = "LastResort";

/// Which face of a family a glyph is drawn in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Variant {
    pub bold: bool,
    pub italic: bool,
}

impl Variant {
    fn index(self) -> usize {
        usize::from(self.bold) | usize::from(self.italic) << 1
    }

    fn attributes(self) -> Attributes {
        let style = if self.italic { FontStyle::Italic } else { FontStyle::Normal };
        let weight = if self.bold { FontWeight::BOLD } else { FontWeight::NORMAL };
        Attributes::new(FontWidth::NORMAL, style, weight)
    }
}

/// The size of a cell and where its text and lines sit, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Metrics {
    pub cell_width: u32,
    pub cell_height: u32,
    /// The baseline, from the top of the cell.
    pub baseline: u32,
    pub ascent: f32,
    pub descent: f32,
    /// The top of an underline, below the baseline.
    pub underline_position: f32,
    pub line_width: f32,
    /// The top of a strikethrough, above the baseline.
    pub strikeout_position: f32,
}

pub(crate) struct Face {
    pub(crate) font: Font,
    pub(crate) embolden: bool,
    pub(crate) skew: f32,
    pub(crate) color: bool,
    #[cfg(target_os = "macos")]
    pub(crate) source: crate::coretext::Source,
}

impl Face {
    pub(crate) fn covers(&self, c: char) -> bool {
        IGNORED.contains(&c) || self.font.charmap().map_unicode(c).is_some()
    }

    pub(crate) fn covers_all(&self, text: &str) -> bool {
        text.chars().all(|c| self.covers(c))
    }
}

#[derive(PartialEq, Eq, Hash)]
struct FaceKey {
    blob: u64,
    index: u32,
    embolden: bool,
    skew: u32,
    variations: Vec<(u32, u32)>,
}

/// The fonts the terminal draws with: a primary family at a pixel size, its
/// bold and italic faces, and the faces that cover what it lacks.
pub struct Fonts {
    collection: Collection,
    cache: SourceCache,
    family: Option<FamilyId>,
    secondary: Option<FamilyId>,
    size: f32,
    line_spacing: f32,
    pub(crate) faces: Vec<Face>,
    loaded: HashMap<FaceKey, usize>,
    primary: [Option<usize>; 4],
    emoji: HashMap<Variant, Option<usize>>,
    fallback: HashMap<(char, Variant, bool), Option<usize>>,
    pub(crate) plans: HashMap<(usize, Option<harfrust::Script>), harfrust::ShapePlan>,
    metrics: Metrics,
    /// The CoreText font of each face drawn so far at the current size.
    #[cfg(target_os = "macos")]
    native: HashMap<usize, Option<objc2_core_foundation::CFRetained<objc2_core_text::CTFont>>>,
    /// The fonts fontconfig falls back to from the primary family, once
    /// looked for.
    #[cfg(target_os = "linux")]
    fallbacks: std::cell::OnceCell<Option<crate::fontconfig::Fallbacks>>,
}

impl std::fmt::Debug for Fonts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Fonts").field("size", &self.size).field("metrics", &self.metrics).finish_non_exhaustive()
    }
}

impl Fonts {
    /// Creates the fonts at `size` pixels, using the system's monospace
    /// family until `set_family` picks another. `system` makes the system's
    /// fonts available for the primary family and as fallback.
    pub fn new(size: f32, system: bool) -> Self {
        let collection = Collection::new(CollectionOptions { shared: false, system_fonts: system });
        let mut fonts = Self {
            collection,
            cache: SourceCache::default(),
            family: None,
            secondary: None,
            size,
            line_spacing: 0.0,
            faces: Vec::new(),
            loaded: HashMap::new(),
            primary: [None; 4],
            emoji: HashMap::new(),
            fallback: HashMap::new(),
            plans: HashMap::new(),
            #[cfg(target_os = "macos")]
            native: HashMap::new(),
            #[cfg(target_os = "linux")]
            fallbacks: std::cell::OnceCell::new(),
            metrics: Metrics {
                cell_width: 1,
                cell_height: 1,
                baseline: 0,
                ascent: 0.0,
                descent: 0.0,
                underline_position: 0.0,
                line_width: 1.0,
                strikeout_position: 0.0,
            },
        };
        fonts.reload();
        fonts
    }

    /// Adds the fonts in `data`, a font file, and returns their families.
    pub fn register(&mut self, data: Vec<u8>) -> Vec<String> {
        let families = self.collection.register_fonts(Blob::new(Arc::new(data)), None);
        let mut names: Vec<String> =
            families.iter().filter_map(|(id, _)| self.collection.family_name(*id).map(str::to_owned)).collect();
        names.dedup();
        self.fallback.clear();
        names
    }

    /// Makes `name` the primary family. Returns false, changing nothing, when
    /// no font has that family.
    pub fn set_family(&mut self, name: &str) -> bool {
        let Some(id) = self.collection.family_id(name) else {
            return false;
        };
        self.family = Some(id);
        #[cfg(target_os = "linux")]
        {
            self.fallbacks = std::cell::OnceCell::new();
        }
        self.reload();
        true
    }

    /// Makes `name` draw what the primary family lacks, before the system's
    /// fonts. Returns false, changing nothing, when no font has that family.
    pub fn set_fallback_family(&mut self, name: &str) -> bool {
        let Some(id) = self.collection.family_id(name) else {
            return false;
        };
        self.secondary = Some(id);
        self.fallback.clear();
        true
    }

    /// Sets the pixel size and the extra pixels between lines.
    pub fn set_size(&mut self, size: f32, line_spacing: f32) {
        self.size = size;
        self.line_spacing = line_spacing;
        self.metrics = self.measure();
        #[cfg(target_os = "macos")]
        self.native.clear();
    }

    pub fn size(&self) -> f32 {
        self.size
    }

    pub fn metrics(&self) -> Metrics {
        self.metrics
    }

    pub(crate) fn face(&self, index: usize) -> &Face {
        &self.faces[index]
    }

    /// The CoreText font of face `index` at the current size.
    #[cfg(target_os = "macos")]
    pub(crate) fn native(
        &mut self,
        index: usize,
    ) -> Option<objc2_core_foundation::CFRetained<objc2_core_text::CTFont>> {
        let size = self.size;
        let faces = &self.faces;
        self.native.entry(index).or_insert_with(|| crate::coretext::font(&faces[index].source, size)).clone()
    }

    fn reload(&mut self) {
        self.primary = [None; 4];
        self.emoji.clear();
        self.fallback.clear();
        for variant in 0..4 {
            let variant = Variant { bold: variant & 1 != 0, italic: variant & 2 != 0 };
            let family = self.family.map_or(QueryFamily::Generic(GenericFamily::Monospace), QueryFamily::Id);
            self.primary[variant.index()] = self.query(&[family], None, variant, |_| true);
        }
        self.metrics = self.measure();
    }

    pub(crate) fn primary(&self, variant: Variant) -> Option<usize> {
        self.primary[variant.index()].or(self.primary[0])
    }

    /// Picks the faces that draw `text`, a grapheme cluster, as runs of
    /// bytes. One face draws the whole cluster when any can, so that a
    /// cluster shapes as a unit.
    pub(crate) fn runs(&mut self, text: &str, variant: Variant) -> Vec<(usize, std::ops::Range<usize>)> {
        let mut candidates = Vec::new();
        let emoji = emoji_presentation(text);
        if emoji {
            candidates.extend(self.emoji(variant));
        }
        candidates.extend(self.primary(variant));
        let mut runs: Vec<(usize, std::ops::Range<usize>)> = Vec::new();
        for (offset, c) in text.char_indices() {
            let end = offset + c.len_utf8();
            if let Some(last) = runs.last_mut()
                && self.faces[last.0].covers(c)
            {
                last.1.end = end;
                continue;
            }
            let face = self.face_for(c, variant, emoji).or_else(|| self.primary(variant));
            let Some(face) = face else { continue };
            if !candidates.contains(&face) {
                candidates.push(face);
            }
            runs.push((face, offset..end));
        }
        if let Some(&whole) = candidates.iter().find(|&&face| self.faces[face].covers_all(text)) {
            return vec![(whole, 0..text.len())];
        }
        runs
    }

    /// The face that draws `c` when the primary one lacks it. Text, unlike
    /// an emoji, takes a color face only when no other has `c`.
    fn face_for(&mut self, c: char, variant: Variant, emoji: bool) -> Option<usize> {
        if let Some(primary) = self.primary(variant)
            && self.faces[primary].covers(c)
        {
            return Some(primary);
        }
        if let Some(&face) = self.fallback.get(&(c, variant, emoji)) {
            return face;
        }
        let face = self.search(c, variant, emoji).or_else(|| if emoji { None } else { self.search(c, variant, true) });
        self.fallback.insert((c, variant, emoji), face);
        face
    }

    /// The first face that has `c`: in the fallback family, the one the
    /// system picks, the one for its script, a monospace or emoji one, or
    /// any other. A color face only when `color`.
    fn search(&mut self, c: char, variant: Variant, color: bool) -> Option<usize> {
        let accept = |face: &Face| face.covers(c) && (color || !face.color);
        let mut face = self.secondary.and_then(|id| self.query(&[QueryFamily::Id(id)], None, variant, accept));
        if face.is_none()
            && let Some(id) = self.system_fallback(c)
        {
            face = self.query(&[QueryFamily::Id(id)], None, variant, accept);
        }
        let script = harfrust::unicode::script(u32::from(c)).tag().to_be_bytes();
        if face.is_none() && !matches!(&script, b"Zyyy" | b"Zinh" | b"Zzzz") {
            let key = FallbackKey::new(Script::from_bytes(script), None);
            face = self.query(&[], Some(key), variant, accept);
        }
        if face.is_none() {
            let generic = [QueryFamily::Generic(GenericFamily::Monospace), QueryFamily::Generic(GenericFamily::Emoji)];
            face = self.query(&generic, None, variant, accept);
        }
        if face.is_none() {
            let ids: Vec<FamilyId> = self.collection.family_ids().collect();
            let all: Vec<_> = ids
                .into_iter()
                .filter(|&id| self.collection.family_name(id).is_some_and(|name| !last_resort(name)))
                .map(QueryFamily::Id)
                .collect();
            face = self.query(&all, None, variant, accept);
        }
        face
    }

    /// The family CoreText draws `c` in after the primary family.
    #[cfg(target_os = "macos")]
    #[expect(unsafe_code, reason = "CoreText's font calls are unsafe")]
    fn system_fallback(&mut self, c: char) -> Option<FamilyId> {
        use objc2_core_foundation::{CFRange, CFString};
        use objc2_core_text::CTFont;
        let base = CFString::from_str(self.family.and_then(|id| self.collection.family_name(id)).unwrap_or("Menlo"));
        let text = CFString::from_str(c.encode_utf8(&mut [0; 4]));
        let range = CFRange { location: 0, length: text.length() };
        // SAFETY: a null matrix is the identity, and the strings and range
        // are valid.
        let name = unsafe { CTFont::with_name(&base, 0.0, std::ptr::null()).for_string(&text, range).family_name() };
        let name = name.to_string();
        if last_resort(&name) { None } else { self.collection.family_id(&name) }
    }

    /// The family fontconfig falls back to for `c` from the primary
    /// family.
    #[cfg(target_os = "linux")]
    fn system_fallback(&mut self, c: char) -> Option<FamilyId> {
        let family = self.family.and_then(|id| self.collection.family_name(id)).unwrap_or("monospace").to_owned();
        let fallbacks = self.fallbacks.get_or_init(|| crate::fontconfig::Fallbacks::new(&family));
        let name = fallbacks.as_ref()?.family_for(c)?;
        if last_resort(&name) { None } else { self.collection.family_id(&name) }
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    #[expect(clippy::unused_self, reason = "only macOS and Linux ask the system")]
    fn system_fallback(&mut self, _: char) -> Option<FamilyId> {
        None
    }

    fn emoji(&mut self, variant: Variant) -> Option<usize> {
        if let Some(&face) = self.emoji.get(&variant) {
            return face;
        }
        let face = self.query(&[QueryFamily::Generic(GenericFamily::Emoji)], None, variant, |_| true);
        self.emoji.insert(variant, face);
        face
    }

    fn query(
        &mut self,
        families: &[QueryFamily<'_>],
        fallback: Option<FallbackKey>,
        variant: Variant,
        accept: impl Fn(&Face) -> bool,
    ) -> Option<usize> {
        let mut found = Vec::new();
        {
            let mut query = self.collection.query(&mut self.cache);
            query.set_families(families.iter().copied());
            if let Some(key) = fallback {
                query.set_fallbacks(key);
            }
            query.set_attributes(variant.attributes());
            query.matches_with(|font| {
                found.push(font.clone());
                QueryStatus::Continue
            });
        }
        found.sort_by_cached_key(|font| slanted(font.blob.data(), font.index) != variant.italic);
        found.into_iter().find_map(|font| {
            let index = self.load(&font)?;
            accept(&self.faces[index]).then_some(index)
        })
    }

    fn load(&mut self, query: &QueryFont) -> Option<usize> {
        let synthesis = query.synthesis;
        let variations: Vec<(u32, u32)> = synthesis
            .variation_settings()
            .map(|(tag, value)| (u32::from_be_bytes(tag.to_bytes()), value.to_bits()))
            .collect();
        let skew = if slanted(query.blob.data(), query.index) { 0.0 } else { synthesis.skew().unwrap_or(0.0) };
        let key = FaceKey {
            blob: query.blob.id(),
            index: query.index,
            embolden: synthesis.embolden(),
            skew: skew.to_bits(),
            variations,
        };
        if let Some(&index) = self.loaded.get(&key) {
            return Some(index);
        }
        let blob: Arc<dyn AsRef<[u8]> + Send + Sync> = Arc::new(query.blob.clone());
        let mut font = Font::new(read_fonts::model::Blob::from(blob), query.index)?;
        if !key.variations.is_empty() {
            let settings = key.variations.iter().map(|&(tag, value)| (Tag::from_u32(tag), f32::from_bits(value)));
            font = font.instance_builder().variations(settings).build();
        }
        let color = !font.color_glyphs().is_empty()
            || font
                .bitmap_strikes()
                .source()
                .is_some_and(|source| source != read_fonts::model::glyph::bitmap::BitmapSource::Ebdt);
        let face = Face {
            font,
            embolden: key.embolden,
            skew: skew.to_radians().tan(),
            color,
            #[cfg(target_os = "macos")]
            source: crate::coretext::Source {
                blob: query.blob.clone(),
                index: query.index,
                variations: key.variations.clone(),
            },
        };
        self.faces.push(face);
        self.loaded.insert(key, self.faces.len() - 1);
        Some(self.faces.len() - 1)
    }

    fn measure(&mut self) -> Metrics {
        let Some(face) = self.primary(Variant::default()) else {
            return self.metrics;
        };
        let font = &self.faces[face].font;
        let size = self.size;
        let global = font.metrics();
        let scale = size / f32::from(global.units_per_em.max(1));
        let nonzero = |line: &Option<read_fonts::model::metrics::LineBox>| {
            line.filter(|line| line.ascender.to_f32() != 0.0 || line.descender.to_f32() != 0.0)
                .map(|line| (line.ascender.to_f32(), line.descender.to_f32()))
        };
        let (ascender, descender) = nonzero(&global.hhea_line)
            .or_else(|| nonzero(&global.typo_line))
            .or_else(|| global.win_line.map(|line| (line.ascender.to_f32(), line.descender.to_f32())))
            .unwrap_or((0.8 / scale * size, -0.2 / scale * size));
        let (ascent, descent) = (fixed(ascender * scale), fixed(-descender * scale));
        let (underline_position, line_width) =
            font.style_metrics().underline.map_or((descent / 2.0, size / 14.0), |line| {
                (fixed(-line.position.to_f32() * scale), fixed(line.thickness.to_f32() * scale))
            });
        let advance = self.face_for('M', Variant::default(), false).map_or(size / 2.0, |face| {
            let font = &self.faces[face].font;
            let glyph = font.charmap().map_unicode('M').unwrap_or_default();
            fixed(font.glyph_metrics().h_advance(glyph) * size / f32::from(font.units_per_em().max(1)))
        });
        Metrics {
            cell_width: (advance.round() as u32).max(1),
            cell_height: (ascent.round() as u32 + descent.round() as u32 + self.line_spacing.max(0.0).round() as u32)
                .max(1),
            baseline: ascent.ceil() as u32,
            ascent,
            descent,
            underline_position,
            line_width: line_width.max(0.0),
            strikeout_position: ascent / 3.0,
        }
    }
}

fn last_resort(family: &str) -> bool {
    family.trim_start_matches('.') == LAST_RESORT
}

/// Whether `text` is drawn as an emoji: selected by VS16, or by default
/// unless VS15 selects text.
fn emoji_presentation(text: &str) -> bool {
    use unicode_properties::{EmojiStatus, UnicodeEmoji};
    text.contains('\u{fe0f}')
        || !text.contains('\u{fe0e}')
            && text.chars().next().is_some_and(|c| {
                matches!(
                    c.emoji_status(),
                    EmojiStatus::EmojiPresentation
                        | EmojiStatus::EmojiPresentationAndModifierBase
                        | EmojiStatus::EmojiPresentationAndEmojiComponent
                        | EmojiStatus::EmojiPresentationAndModifierAndEmojiComponent
                )
            })
}

/// Truncates to the 1/64 pixel that font metrics are measured in.
fn fixed(value: f32) -> f32 {
    (value * 64.0).floor() / 64.0
}

/// The families of the system's fixed-pitch fonts, sorted, found once.
pub fn monospace_families() -> &'static [String] {
    static FAMILIES: OnceLock<Vec<String>> = OnceLock::new();
    FAMILIES.get_or_init(|| {
        let mut collection = Collection::new(CollectionOptions { shared: false, system_fonts: true });
        let ids: Vec<FamilyId> = collection.family_ids().collect();
        let mut families: Vec<String> = ids
            .into_iter()
            .filter_map(|id| collection.family(id))
            .filter(|family| {
                let Some(font) = family.default_font() else { return false };
                font.load(None).is_some_and(|blob| fixed_pitch(blob.as_ref(), font.index()))
            })
            .map(|family| family.name().to_owned())
            .filter(|name| !name.starts_with('.'))
            .collect();
        families.sort_unstable_by_key(|name| name.to_lowercase());
        families.dedup();
        families
    })
}

/// Whether the font's faces lean: flagged italic or oblique, or with an
/// italic angle, which some oblique faces give alone.
fn slanted(data: &[u8], index: u32) -> bool {
    use read_fonts::TableProvider;
    use read_fonts::tables::{head::MacStyle, os2::SelectionFlags};
    let Ok(font) = read_fonts::FontRef::from_index(data, index) else { return false };
    font.os2().is_ok_and(|os2| os2.fs_selection().intersects(SelectionFlags::ITALIC | SelectionFlags::OBLIQUE))
        || font.head().is_ok_and(|head| head.mac_style().contains(MacStyle::ITALIC))
        || font.post().is_ok_and(|post| post.italic_angle().to_f64().abs() >= 1.0)
}

/// Whether the font says it is fixed-pitch, or draws `i`, `M`, `W` and `.`
/// with different glyphs of one width.
fn fixed_pitch(data: &[u8], index: u32) -> bool {
    use read_fonts::TableProvider;
    let Ok(font) = read_fonts::FontRef::from_index(data, index) else { return false };
    if font.post().is_ok_and(|post| post.is_fixed_pitch() != 0) {
        return true;
    }
    let (Ok(cmap), Ok(hmtx)) = (font.cmap(), font.hmtx()) else { return false };
    let glyphs: Option<Vec<_>> = ['i', 'M', 'W', '.'].into_iter().map(|c| cmap.map_codepoint(c)).collect();
    let Some(glyphs) = glyphs.filter(|glyphs| glyphs.iter().all(|glyph| glyph.to_u32() != 0)) else { return false };
    let distinct = glyphs.iter().enumerate().all(|(i, glyph)| !glyphs[..i].contains(glyph));
    let advances: Vec<_> = glyphs.into_iter().map(|glyph| hmtx.advance(glyph)).collect();
    distinct && advances[0].is_some_and(|width| width > 0) && advances.iter().all(|advance| *advance == advances[0])
}
