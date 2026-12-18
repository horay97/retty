use bitflags::bitflags;
use serde::{Deserialize, Serialize};

/// A cell color as the program selected it; resolving it to RGB is up to
/// the palette in use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Color {
    #[default]
    Default,
    /// One of the 16 ANSI colors selected by SGR 30–37, 40–47, 90–97 or 100–107.
    Named(u8),
    /// An entry of the 256-color palette selected by SGR 38;5 or 48;5.
    Indexed(u8),
    Rgb(u8, u8, u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum Underline {
    #[default]
    None = 0,
    Single = 1,
    Double = 2,
    Curly = 3,
    Dotted = 4,
    Dashed = 5,
}

impl Underline {
    pub fn from_sgr(style: u16) -> Option<Self> {
        Some(match style {
            0 => Self::None,
            1 => Self::Single,
            2 => Self::Double,
            3 => Self::Curly,
            4 => Self::Dotted,
            5 => Self::Dashed,
            _ => return None,
        })
    }
}

bitflags! {
    /// Text attributes and per-cell state.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
    pub struct Flags: u16 {
        const BOLD = 1 << 0;
        const FAINT = 1 << 1;
        const ITALIC = 1 << 2;
        const BLINK = 1 << 3;
        const INVERSE = 1 << 4;
        const INVISIBLE = 1 << 5;
        const STRIKE = 1 << 6;
        const OVERLINE = 1 << 7;
        /// Protected from selective erase (DECSCA or SPA).
        const PROTECTED = 1 << 8;
        const UNDERLINE = 0b111 << 9;
        /// The cell was written by the program rather than left blank.
        const WRITTEN = 1 << 12;
        /// The first half of a two-column character.
        const WIDE = 1 << 13;
        /// The second half of a two-column character.
        const SPACER = 1 << 14;
        /// A blank left at the end of a row when a wide character wrapped.
        const SPACER_HEAD = 1 << 15;

        const STYLE = Self::BOLD.bits() | Self::FAINT.bits() | Self::ITALIC.bits() | Self::BLINK.bits()
            | Self::INVERSE.bits() | Self::INVISIBLE.bits() | Self::STRIKE.bits() | Self::OVERLINE.bits()
            | Self::UNDERLINE.bits();
    }
}

impl Flags {
    pub fn underline(self) -> Underline {
        Underline::from_sgr((self.bits() & Self::UNDERLINE.bits()) >> 9).unwrap_or_default()
    }

    pub fn set_underline(&mut self, style: Underline) {
        *self = Self::from_bits_retain((self.bits() & !Self::UNDERLINE.bits()) | ((style as u16) << 9));
    }
}

/// What a cell holds: a single scalar value or an interned grapheme cluster.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Content(u32);

impl Content {
    const GRAPHEME_BASE: u32 = 0x11_0000;
    pub const BLANK: Self = Self(' ' as u32);

    pub fn char(c: char) -> Self {
        Self(c as u32)
    }

    pub(crate) fn grapheme(id: u32) -> Self {
        Self(Self::GRAPHEME_BASE + id)
    }

    pub fn as_char(self) -> Option<char> {
        char::from_u32(self.0).filter(|_| self.0 < Self::GRAPHEME_BASE)
    }

    pub(crate) fn grapheme_id(self) -> Option<u32> {
        self.0.checked_sub(Self::GRAPHEME_BASE)
    }
}

/// Underline color and hyperlink of a cell, interned per terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ExtraId(pub(crate) u16);

impl ExtraId {
    pub const NONE: Self = Self(0);

    pub fn is_none(self) -> bool {
        self.0 == 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Cell {
    pub content: Content,
    pub fg: Color,
    pub bg: Color,
    pub flags: Flags,
    pub extra: ExtraId,
}

impl Default for Cell {
    fn default() -> Self {
        Self::BLANK
    }
}

impl Cell {
    pub const BLANK: Self = Self {
        content: Content::BLANK,
        fg: Color::Default,
        bg: Color::Default,
        flags: Flags::empty(),
        extra: ExtraId::NONE,
    };

    /// A blank cell that keeps a background color, as erase operations leave.
    pub fn erased(bg: Color) -> Self {
        Self { bg, ..Self::BLANK }
    }

    pub fn is_spacer(&self) -> bool {
        self.flags.contains(Flags::SPACER)
    }

    pub fn is_wide(&self) -> bool {
        self.flags.contains(Flags::WIDE)
    }

    pub fn is_written(&self) -> bool {
        self.flags.contains(Flags::WRITTEN)
    }

    pub fn is_blank(&self) -> bool {
        !self.is_spacer() && self.content.as_char().is_none_or(char::is_whitespace)
    }

    /// Turns either half of a split wide character into a plain blank.
    pub(crate) fn unwiden(&mut self) {
        self.content = Content::BLANK;
        self.flags.remove(Flags::WIDE | Flags::SPACER | Flags::WRITTEN);
    }
}

const _: () = assert!(size_of::<Cell>() == 16);
