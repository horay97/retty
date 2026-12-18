/// A character set that can be designated into G0–G3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Charset {
    #[default]
    Ascii,
    /// DEC Special Graphics, designated with `0`.
    DecSpecial,
    /// United Kingdom, designated with `A`: `#` prints as `£`.
    British,
}

impl Charset {
    pub fn from_designator(final_byte: u8) -> Option<Self> {
        match final_byte {
            b'B' => Some(Self::Ascii),
            b'0' => Some(Self::DecSpecial),
            b'A' => Some(Self::British),
            _ => None,
        }
    }

    pub fn map(self, c: char) -> char {
        match self {
            Self::British if c == '#' => '£',
            Self::Ascii | Self::British => c,
            Self::DecSpecial => match c {
                '\x5f'..='\x7e' => DEC_SPECIAL[c as usize - 0x5f],
                _ => c,
            },
        }
    }
}

const DEC_SPECIAL: [char; 32] = [
    ' ', '◆', '▒', '␉', '␌', '␍', '␊', '°', '±', '␤', '␋', '┘', '┐', '┌', '└', '┼', '⎺', '⎻', '─', '⎼', '⎽', '├', '┤',
    '┴', '┬', '│', '≤', '≥', 'π', '≠', '£', '·',
];

/// The G0–G3 designations and which of them GL currently invokes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Charsets {
    pub slots: [Charset; 4],
    pub gl: u8,
    pub single_shift: Option<u8>,
}

impl Charsets {
    /// Whether printing can skip charset mapping.
    pub fn is_identity(&self) -> bool {
        self.single_shift.is_none() && self.slots[usize::from(self.gl)] == Charset::Ascii
    }

    /// Maps `c` through the set in use, consuming a pending single shift.
    pub fn map(&mut self, c: char) -> char {
        let slot = self.single_shift.take().unwrap_or(self.gl);
        if c > '\x7f' {
            return c;
        }
        self.slots[usize::from(slot)].map(c)
    }

    pub fn current(&self) -> Charset {
        self.slots[usize::from(self.single_shift.unwrap_or(self.gl))]
    }
}
