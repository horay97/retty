pub(crate) const REPLACEMENT: char = '\u{FFFD}';

/// Incremental UTF-8 decoder that replaces each maximal invalid subpart with
/// U+FFFD, as the WHATWG encoding standard specifies.
#[derive(Debug, Default, Clone)]
pub(crate) struct Decoder {
    code_point: u32,
    needed: u8,
    lower: u8,
    upper: u8,
}

pub(crate) enum Step {
    Pending,
    Char(char),
    Invalid { consumed: bool },
}

impl Decoder {
    pub(crate) fn is_pending(&self) -> bool {
        self.needed != 0
    }

    pub(crate) fn start(&mut self, lead: u8) -> Step {
        let (needed, bits, lower, upper) = match lead {
            0xc2..=0xdf => (1, lead & 0x1f, 0x80, 0xbf),
            0xe0 => (2, lead & 0x0f, 0xa0, 0xbf),
            0xed => (2, lead & 0x0f, 0x80, 0x9f),
            0xe1..=0xef => (2, lead & 0x0f, 0x80, 0xbf),
            0xf0 => (3, lead & 0x07, 0x90, 0xbf),
            0xf4 => (3, lead & 0x07, 0x80, 0x8f),
            0xf1..=0xf3 => (3, lead & 0x07, 0x80, 0xbf),
            _ => return Step::Invalid { consumed: true },
        };
        self.needed = needed;
        self.code_point = u32::from(bits);
        self.lower = lower;
        self.upper = upper;
        Step::Pending
    }

    pub(crate) fn push(&mut self, byte: u8) -> Step {
        if !(self.lower..=self.upper).contains(&byte) {
            self.needed = 0;
            return Step::Invalid { consumed: false };
        }
        self.lower = 0x80;
        self.upper = 0xbf;
        self.code_point = self.code_point << 6 | u32::from(byte & 0x3f);
        self.needed -= 1;
        if self.needed > 0 {
            return Step::Pending;
        }
        Step::Char(char::from_u32(self.code_point).unwrap_or(REPLACEMENT))
    }
}

/// Length of the complete, valid UTF-8 sequence at the start of `bytes`.
pub(crate) fn sequence_len(bytes: &[u8]) -> Option<(char, usize)> {
    let len = match bytes.first()? {
        0xc2..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf4 => 4,
        _ => return None,
    };
    let text = std::str::from_utf8(bytes.get(..len)?).ok()?;
    text.chars().next().map(|c| (c, len))
}
