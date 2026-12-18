use retty_terminal::{ColorSlot, Rgb};

const BASE: usize = 10;
const NAMES: [&str; 3 * BASE] = [
    "Foreground",
    "Background",
    "Color0",
    "Color1",
    "Color2",
    "Color3",
    "Color4",
    "Color5",
    "Color6",
    "Color7",
    "ForegroundIntense",
    "BackgroundIntense",
    "Color0Intense",
    "Color1Intense",
    "Color2Intense",
    "Color3Intense",
    "Color4Intense",
    "Color5Intense",
    "Color6Intense",
    "Color7Intense",
    "ForegroundFaint",
    "BackgroundFaint",
    "Color0Faint",
    "Color1Faint",
    "Color2Faint",
    "Color3Faint",
    "Color4Faint",
    "Color5Faint",
    "Color6Faint",
    "Color7Faint",
];

const fn rgb(r: u8, g: u8, b: u8) -> Rgb {
    Rgb::new(r, g, b)
}

const DEFAULTS: [Rgb; 3 * BASE] = [
    rgb(0x00, 0x00, 0x00),
    rgb(0xff, 0xff, 0xff),
    rgb(0x00, 0x00, 0x00),
    rgb(0xb2, 0x18, 0x18),
    rgb(0x18, 0xb2, 0x18),
    rgb(0xb2, 0x68, 0x18),
    rgb(0x18, 0x18, 0xb2),
    rgb(0xb2, 0x18, 0xb2),
    rgb(0x18, 0xb2, 0xb2),
    rgb(0xb2, 0xb2, 0xb2),
    rgb(0x00, 0x00, 0x00),
    rgb(0xff, 0xff, 0xff),
    rgb(0x68, 0x68, 0x68),
    rgb(0xff, 0x54, 0x54),
    rgb(0x54, 0xff, 0x54),
    rgb(0xff, 0xff, 0x54),
    rgb(0x54, 0x54, 0xff),
    rgb(0xff, 0x54, 0xff),
    rgb(0x54, 0xff, 0xff),
    rgb(0xff, 0xff, 0xff),
    rgb(0x00, 0x00, 0x00),
    rgb(0xff, 0xff, 0xff),
    rgb(0x00, 0x00, 0x00),
    rgb(0x65, 0x00, 0x00),
    rgb(0x00, 0x65, 0x00),
    rgb(0x65, 0x5e, 0x00),
    rgb(0x00, 0x00, 0x65),
    rgb(0x65, 0x00, 0x65),
    rgb(0x00, 0x65, 0x65),
    rgb(0x65, 0x65, 0x65),
];

const SCHEMES: &[(&str, &str)] = &[
    ("retty", include_str!("../../../assets/color-schemes/retty.colorscheme")),
    ("CatppuccinMocha", include_str!("../../../assets/color-schemes/CatppuccinMocha.colorscheme")),
    ("CatppuccinMacchiato", include_str!("../../../assets/color-schemes/CatppuccinMacchiato.colorscheme")),
    ("CatppuccinFrappe", include_str!("../../../assets/color-schemes/CatppuccinFrappe.colorscheme")),
    ("CatppuccinLatte", include_str!("../../../assets/color-schemes/CatppuccinLatte.colorscheme")),
    ("Dracula", include_str!("../../../assets/color-schemes/Dracula.colorscheme")),
    ("GruvboxDark", include_str!("../../../assets/color-schemes/GruvboxDark.colorscheme")),
    ("GruvboxLight", include_str!("../../../assets/color-schemes/GruvboxLight.colorscheme")),
    ("GruvboxMaterial", include_str!("../../../assets/color-schemes/GruvboxMaterial.colorscheme")),
    ("Nord", include_str!("../../../assets/color-schemes/Nord.colorscheme")),
    ("OneDark", include_str!("../../../assets/color-schemes/OneDark.colorscheme")),
    ("OneLight", include_str!("../../../assets/color-schemes/OneLight.colorscheme")),
    ("TokyoNight", include_str!("../../../assets/color-schemes/TokyoNight.colorscheme")),
    ("TokyoNightStorm", include_str!("../../../assets/color-schemes/TokyoNightStorm.colorscheme")),
    ("TokyoNightMoon", include_str!("../../../assets/color-schemes/TokyoNightMoon.colorscheme")),
    ("TokyoNightDay", include_str!("../../../assets/color-schemes/TokyoNightDay.colorscheme")),
    ("RosePine", include_str!("../../../assets/color-schemes/RosePine.colorscheme")),
    ("RosePineMoon", include_str!("../../../assets/color-schemes/RosePineMoon.colorscheme")),
    ("RosePineDawn", include_str!("../../../assets/color-schemes/RosePineDawn.colorscheme")),
    ("KanagawaWave", include_str!("../../../assets/color-schemes/KanagawaWave.colorscheme")),
    ("KanagawaDragon", include_str!("../../../assets/color-schemes/KanagawaDragon.colorscheme")),
    ("EverforestDark", include_str!("../../../assets/color-schemes/EverforestDark.colorscheme")),
    ("EverforestLight", include_str!("../../../assets/color-schemes/EverforestLight.colorscheme")),
    ("Monokai", include_str!("../../../assets/color-schemes/Monokai.colorscheme")),
    ("MonokaiPro", include_str!("../../../assets/color-schemes/MonokaiPro.colorscheme")),
    ("AyuDark", include_str!("../../../assets/color-schemes/AyuDark.colorscheme")),
    ("AyuMirage", include_str!("../../../assets/color-schemes/AyuMirage.colorscheme")),
    ("GitHubDark", include_str!("../../../assets/color-schemes/GitHubDark.colorscheme")),
    ("GitHubLight", include_str!("../../../assets/color-schemes/GitHubLight.colorscheme")),
    ("Nightfox", include_str!("../../../assets/color-schemes/Nightfox.colorscheme")),
    ("NightOwl", include_str!("../../../assets/color-schemes/NightOwl.colorscheme")),
    ("TomorrowNight", include_str!("../../../assets/color-schemes/TomorrowNight.colorscheme")),
    ("MaterialOcean", include_str!("../../../assets/color-schemes/MaterialOcean.colorscheme")),
    ("FlexokiDark", include_str!("../../../assets/color-schemes/FlexokiDark.colorscheme")),
    ("VSCodeDark", include_str!("../../../assets/color-schemes/VSCodeDark.colorscheme")),
    ("Solarized", include_str!("../../../assets/color-schemes/Solarized.colorscheme")),
    ("SolarizedLight", include_str!("../../../assets/color-schemes/SolarizedLight.colorscheme")),
    ("Tango", include_str!("../../../assets/color-schemes/Tango.colorscheme")),
    ("WhiteOnBlack", include_str!("../../../assets/color-schemes/WhiteOnBlack.colorscheme")),
    ("BlackOnWhite", include_str!("../../../assets/color-schemes/BlackOnWhite.colorscheme")),
    ("GreenOnBlack", include_str!("../../../assets/color-schemes/GreenOnBlack.colorscheme")),
];

/// A `.colorscheme` color scheme: the default colors, the eight colors, and
/// their intense and faint variants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scheme {
    table: [Rgb; 3 * BASE],
}

impl Default for Scheme {
    fn default() -> Self {
        Self { table: DEFAULTS }
    }
}

impl Scheme {
    /// The names of the bundled schemes, in the settings' order.
    pub fn names() -> impl Iterator<Item = &'static str> {
        SCHEMES.iter().map(|(name, _)| *name)
    }

    /// The bundled scheme called `name`.
    pub fn bundled(name: &str) -> Option<Self> {
        SCHEMES.iter().find(|(bundled, _)| *bundled == name).map(|(_, text)| Self::parse(text))
    }

    /// Reads a scheme file. A color left out takes its plain variant, and
    /// one that does not parse takes the default.
    pub fn parse(text: &str) -> Self {
        let mut table = DEFAULTS;
        for (index, name) in NAMES.iter().enumerate() {
            table[index] = match entry(text, name) {
                None => table[index % BASE],
                Some(value) => color(value).unwrap_or(DEFAULTS[index]),
            };
        }
        Self { table }
    }

    pub fn foreground(&self) -> Rgb {
        self.table[0]
    }

    pub fn background(&self) -> Rgb {
        self.table[1]
    }

    /// The palette slots the scheme sets: the default colors and the first
    /// sixteen palette entries.
    pub fn slots(&self) -> impl Iterator<Item = (ColorSlot, Rgb)> + '_ {
        let palette = (0..8u8).flat_map(move |i| {
            [
                (ColorSlot::Indexed(i), self.table[2 + usize::from(i)]),
                (ColorSlot::Indexed(i + 8), self.table[12 + usize::from(i)]),
            ]
        });
        [(ColorSlot::Foreground, self.foreground()), (ColorSlot::Background, self.background())]
            .into_iter()
            .chain(palette)
    }
}

/// The `Color` value of the `[name]` section.
fn entry<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let mut inside = false;
    for line in text.lines().map(str::trim) {
        if let Some(section) = line.strip_prefix('[').and_then(|line| line.strip_suffix(']')) {
            inside = section == name;
        } else if inside
            && let Some((key, value)) = line.split_once('=')
            && key.trim() == "Color"
        {
            return Some(value.trim());
        }
    }
    None
}

fn color(value: &str) -> Option<Rgb> {
    let mut parts = value.split(',').map(str::trim).filter(|part| !part.is_empty());
    let mut channel = || parts.next()?.parse::<i64>().ok().map(|c| c.clamp(0, 255) as u8);
    Some(Rgb::new(channel()?, channel()?, channel()?))
}
