use crate::Rasterization;

/// A font that ships with the app.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BundledFont {
    /// The name profiles refer to it by.
    pub name: &'static str,
    /// The name shown in the settings.
    pub text: &'static str,
    /// The file, relative to the bundled fonts directory.
    pub path: &'static str,
    /// The width of a cell relative to half its height, before measuring.
    pub base_width: f32,
    /// The size a low-resolution font is drawn at.
    pub pixel_size: u32,
    /// A pixel font, drawn at its own size and scaled up.
    pub low_resolution: bool,
    /// The font that draws what this one lacks.
    pub fallback: Option<&'static str>,
}

const fn font(
    name: &'static str,
    text: &'static str,
    path: &'static str,
    base_width: f32,
    pixel_size: u32,
    low_resolution: bool,
    fallback: Option<&'static str>,
) -> BundledFont {
    BundledFont { name, text, path, base_width, pixel_size, low_resolution, fallback }
}

const UNSCII_8: Option<&str> = Some("UNSCII_8_SCALED");
const UNSCII_16: Option<&str> = Some("UNSCII_16_SCALED");

/// The bundled fonts, in the settings' order.
pub const FONTS: &[BundledFont] = &[
    font("TERMINESS_SCALED", "Terminess", "terminus/TerminessNerdFontMono-Regular.ttf", 1.0, 12, true, None),
    font("PRO_FONT_SCALED", "Pro Font", "profont/ProFontWindows.ttf", 1.0, 12, true, UNSCII_16),
    font(
        "BIGBLUE_TERMINAL_SCALED",
        "BigBlue Terminal",
        "bigblue-terminal/BigBlueTerm437NerdFontMono-Regular.ttf",
        1.0,
        12,
        true,
        None,
    ),
    font("EXCELSIOR_SCALED", "Fixedsys Excelsior", "fixedsys-excelsior/FSEX301-L2.ttf", 1.0, 16, true, UNSCII_16),
    font("GREYBEARD_SCALED", "Greybeard", "greybeard/Greybeard-16px.ttf", 1.0, 16, true, UNSCII_16),
    font("COMMODORE_PET_SCALED", "Commodore PET", "pet-me/PetMe.ttf", 0.5, 8, true, UNSCII_8),
    font("GOHU_11_SCALED", "Gohu 11", "gohu/GohuFont11NerdFontMono-Regular.ttf", 1.0, 11, true, None),
    font("COZETTE_SCALED", "Cozette", "cozette/CozetteVector.ttf", 1.0, 13, true, None),
    font("UNSCII_8_SCALED", "Unscii 8", "unscii/unscii-8.ttf", 0.5, 8, true, UNSCII_8),
    font("UNSCII_8_THIN_SCALED", "Unscii 8 Thin", "unscii/unscii-8-thin.ttf", 0.5, 8, true, UNSCII_8),
    font("UNSCII_16_SCALED", "Unscii 16", "unscii/unscii-16-full.ttf", 1.0, 16, true, UNSCII_16),
    font("APPLE_II_SCALED", "Apple ][", "apple2/PrintChar21.ttf", 0.5, 8, true, UNSCII_8),
    font("ATARI_400_SCALED", "Atari 400-800", "atari-400-800/AtariClassic-Regular.ttf", 0.5, 8, true, UNSCII_8),
    font("COMMODORE_64_SCALED", "Commodore 64", "pet-me/PetMe64.ttf", 0.5, 8, true, UNSCII_8),
    font("IBM_EGA_8x8", "IBM EGA 8x8", "oldschool-pc-fonts/PxPlus_IBM_EGA_8x8.ttf", 0.5, 8, true, UNSCII_8),
    font("IBM_VGA_8x16", "IBM VGA 8x16", "oldschool-pc-fonts/PxPlus_IBM_VGA_8x16.ttf", 1.0, 16, true, UNSCII_16),
    font("TERMINESS", "Terminess", "terminus/TerminessNerdFontMono-Regular.ttf", 1.0, 32, false, None),
    font("HACK", "Hack", "hack/HackNerdFontMono-Regular.ttf", 1.0, 32, false, None),
    font("FIRA_CODE", "Fira Code", "fira-code/FiraCodeNerdFontMono-Regular.ttf", 1.0, 32, false, None),
    font("IOSEVKA", "Iosevka", "iosevka/IosevkaTermNerdFontMono-Regular.ttf", 1.0, 32, false, None),
    font(
        "JETBRAINS_MONO",
        "JetBrains Mono",
        "jetbrains-mono/JetBrainsMonoNerdFontMono-Regular.ttf",
        1.0,
        32,
        false,
        None,
    ),
    font("IBM_3278", "IBM 3278", "ibm-3278/3270NerdFontMono-Regular.ttf", 1.0, 32, false, None),
    font(
        "SOURCE_CODE_PRO",
        "Source Code Pro",
        "source-code-pro/SauceCodeProNerdFontMono-Regular.ttf",
        1.0,
        32,
        false,
        None,
    ),
    font(
        "DEPARTURE_MONO_SCALED",
        "Departure Mono",
        "departure-mono/DepartureMonoNerdFontMono-Regular.otf",
        1.0,
        11,
        true,
        None,
    ),
    font("OPENDYSLEXIC", "OpenDyslexic", "opendyslexic/OpenDyslexicMNerdFontMono-Regular.otf", 1.0, 32, false, None),
];

/// The size text is drawn at and how it is scaled to the window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedFont {
    /// The pixel size the font is drawn at.
    pub pixel_size: f32,
    /// The pixels between lines, at that size.
    pub line_spacing: f32,
    /// Logical pixels per drawn pixel, vertically.
    pub screen_scaling: f32,
    /// The horizontal scaling relative to the vertical one.
    pub font_width: f32,
    pub low_resolution: bool,
}

impl BundledFont {
    /// How a system font is sized: a modern font of the usual width.
    pub const SYSTEM: BundledFont = font("", "", "", 1.0, 32, false, None);

    /// The font a profile draws with: the one named `name`, or the first
    /// that suits `rasterization` when that one does not.
    pub fn for_profile(name: &str, rasterization: Rasterization) -> &'static BundledFont {
        let suits = |font: &&BundledFont| font.low_resolution == (rasterization != Rasterization::Modern);
        FONTS
            .iter()
            .filter(suits)
            .find(|font| font.name == name)
            .or_else(|| FONTS.iter().find(suits))
            .unwrap_or(&FONTS[0])
    }

    pub fn find(name: &str) -> Option<&'static BundledFont> {
        FONTS.iter().find(|font| font.name == name)
    }

    /// The base width a low-resolution font gets from its measured cell, so
    /// that the cell is half as wide as it is high: `height` is the font's
    /// ascent and descent at its pixel size and `advance` the width of `M`.
    pub fn measured_width(&self, height: f32, advance: f32) -> f32 {
        if height <= 0.0 || advance <= 0.0 { self.base_width } else { (0.5 * height / advance).clamp(0.25, 2.0) }
    }

    pub fn resolve(&self, font_size: u8, font_width: u8, line_spacing: u8, base_width: f32) -> ResolvedFont {
        let target = f32::from(font_size);
        let font_width = base_width * (f32::from(font_width) / 100.0);
        let line_spacing = f32::from(line_spacing) / 100.0;
        let target_spacing = (target * line_spacing).round();
        let native = self.pixel_size as f32;
        let native_spacing = (native * line_spacing).round();
        if self.low_resolution {
            let native_height = native + native_spacing;
            ResolvedFont {
                pixel_size: native,
                line_spacing: native_spacing,
                screen_scaling: if native_height > 0.0 { (target + target_spacing) / native_height } else { 1.0 },
                font_width,
                low_resolution: true,
            }
        } else {
            ResolvedFont {
                pixel_size: target,
                line_spacing: target_spacing,
                screen_scaling: 1.0,
                font_width,
                low_resolution: false,
            }
        }
    }
}
