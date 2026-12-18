use std::sync::LazyLock;

use retty_terminal::Rgb;
use serde::{Deserialize, Deserializer, Serialize};

use crate::Scheme;
use crate::values::{font_width, hex, margin, percent, radius};

/// How text is drawn: the low-resolution modes draw bundled pixel fonts at
/// their own size, the modern mode draws outline fonts at the window's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rasterization {
    #[default]
    None,
    Scanlines,
    Pixels,
    Subpixels,
    Modern,
}

/// Where a profile's font comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FontSource {
    #[default]
    Bundled,
    System,
}

/// A look: the font, colors, screen and effects. Values a profile leaves
/// out take the defaults.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Profile {
    pub font: Font,
    pub colors: Colors,
    pub screen: Screen,
    pub effects: Effects,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct Font {
    /// A bundled font's name, or a system font's family.
    pub name: String,
    pub source: FontSource,
    pub rasterization: Rasterization,
    #[serde(deserialize_with = "font_width")]
    pub width: u8,
    #[serde(deserialize_with = "percent")]
    pub line_spacing: u8,
    /// Draws box drawing, blocks and legacy computing mosaics to fit the
    /// cells instead of using the font's.
    pub box_drawing: bool,
    /// Draws the Powerline symbols to fit the cells.
    pub powerline: bool,
    /// Joins the characters a font draws as ligatures, such as `->`.
    pub ligatures: bool,
}

impl Default for Font {
    fn default() -> Self {
        Self {
            name: "TERMINESS_SCALED".to_owned(),
            source: FontSource::Bundled,
            rasterization: Rasterization::None,
            width: 100,
            line_spacing: 10,
            box_drawing: true,
            powerline: true,
            ligatures: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct Colors {
    /// A bundled color scheme; without one, or with `""`, the terminal's
    /// grey levels are tinted from `background` to `font`.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "scheme")]
    pub scheme: Option<String>,
    #[serde(with = "hex")]
    pub font: Rgb,
    #[serde(with = "hex")]
    pub background: Rgb,
    #[serde(deserialize_with = "percent")]
    pub saturation: u8,
    #[serde(deserialize_with = "percent")]
    pub contrast: u8,
    #[serde(deserialize_with = "percent")]
    pub chroma: u8,
}

impl Default for Colors {
    fn default() -> Self {
        Self {
            scheme: None,
            font: Rgb::new(0xff, 0x81, 0x00),
            background: Rgb::new(0, 0, 0),
            saturation: 25,
            contrast: 80,
            chroma: 25,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct Screen {
    #[serde(deserialize_with = "percent")]
    pub brightness: u8,
    #[serde(deserialize_with = "margin")]
    pub margin: u8,
    #[serde(deserialize_with = "radius")]
    pub radius: u8,
    #[serde(deserialize_with = "percent")]
    pub curvature: u8,
    #[serde(deserialize_with = "percent")]
    pub frame_size: u8,
    #[serde(with = "hex")]
    pub frame_color: Rgb,
    #[serde(deserialize_with = "percent")]
    pub frame_shininess: u8,
    #[serde(deserialize_with = "percent")]
    pub ambient_light: u8,
    #[serde(deserialize_with = "percent")]
    pub opacity: u8,
}

impl Default for Screen {
    fn default() -> Self {
        Self {
            brightness: 50,
            margin: 21,
            radius: 27,
            curvature: 30,
            frame_size: 20,
            frame_color: Rgb::new(0xff, 0xff, 0xff),
            frame_shininess: 20,
            ambient_light: 20,
            opacity: 100,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct Effects {
    #[serde(deserialize_with = "percent")]
    pub bloom: u8,
    #[serde(deserialize_with = "percent")]
    pub burn_in: u8,
    #[serde(deserialize_with = "percent")]
    pub static_noise: u8,
    #[serde(deserialize_with = "percent")]
    pub jitter: u8,
    #[serde(deserialize_with = "percent")]
    pub glow_line: u8,
    #[serde(deserialize_with = "percent")]
    pub flicker: u8,
    #[serde(deserialize_with = "percent")]
    pub horizontal_sync: u8,
    #[serde(deserialize_with = "percent")]
    pub rgb_shift: u8,
}

impl Default for Effects {
    fn default() -> Self {
        Self {
            bloom: 55,
            burn_in: 25,
            static_noise: 12,
            jitter: 20,
            glow_line: 20,
            flicker: 10,
            horizontal_sync: 8,
            rgb_shift: 0,
        }
    }
}

/// The palette whose grey levels a profile without a scheme tints.
const CUSTOM_PALETTE: &str = "retty";

fn scheme<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    let name = String::deserialize(deserializer)?;
    if name.is_empty() {
        Ok(None)
    } else if Scheme::names().any(|scheme| scheme == name && scheme != CUSTOM_PALETTE) {
        Ok(Some(name))
    } else {
        Err(serde::de::Error::custom(format!("no color scheme {name}")))
    }
}

#[derive(Deserialize)]
struct Builtins {
    profile: Vec<Builtin>,
}

#[derive(Deserialize)]
struct Builtin {
    name: String,
    #[serde(flatten)]
    profile: Profile,
}

static BUILTINS: LazyLock<Vec<(String, Profile)>> = LazyLock::new(|| {
    let builtins: Builtins = toml::from_str(include_str!("profiles.toml")).expect("the built-in profiles parse");
    builtins.profile.into_iter().map(|builtin| (builtin.name, builtin.profile)).collect()
});

impl Profile {
    /// The built-in profiles, in menu order.
    pub fn builtins() -> impl Iterator<Item = (&'static str, &'static Profile)> {
        BUILTINS.iter().map(|(name, profile)| (name.as_str(), profile))
    }

    /// The built-in profile called `name`, in any case.
    pub fn builtin(name: &str) -> Option<&'static Profile> {
        Self::builtins().find(|(builtin, _)| builtin.eq_ignore_ascii_case(name)).map(|(_, profile)| profile)
    }

    /// Whether the terminal's grey levels are tinted with the profile's
    /// font and background colors rather than taken from a scheme.
    pub fn custom_colors(&self) -> bool {
        self.colors.scheme.is_none()
    }

    /// The palette the terminal starts with.
    pub fn scheme(&self) -> Scheme {
        Scheme::bundled(self.colors.scheme.as_deref().unwrap_or(CUSTOM_PALETTE)).unwrap_or_default()
    }

    /// The margin around the grid in logical pixels, which grows with the
    /// screen's corner radius so that the corners do not cut text.
    pub fn margin_pixels(&self) -> f32 {
        f32::from(self.screen.margin) + (1.0 - std::f32::consts::FRAC_1_SQRT_2) * f32::from(self.screen.radius)
    }
}
