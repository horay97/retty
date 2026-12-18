#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
}

/// An entry of the dynamic palette that OSC 4, 5, 10–19, 21 and 104–119 address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColorSlot {
    Indexed(u8),
    /// OSC 5: the bold, underline, blink, reverse and italic text colors.
    Special(u8),
    Foreground,
    Background,
    Cursor,
    PointerForeground,
    PointerBackground,
    TektronixForeground,
    TektronixBackground,
    SelectionBackground,
    TektronixCursor,
    SelectionForeground,
}

impl ColorSlot {
    pub const SPECIALS: usize = 5;
    /// OSC 10 to 19, in order.
    const DYNAMIC: [Self; 10] = [
        Self::Foreground,
        Self::Background,
        Self::Cursor,
        Self::PointerForeground,
        Self::PointerBackground,
        Self::TektronixForeground,
        Self::TektronixBackground,
        Self::SelectionBackground,
        Self::TektronixCursor,
        Self::SelectionForeground,
    ];
    const FIRST_DYNAMIC: usize = 256 + Self::SPECIALS;
    pub const COUNT: usize = Self::FIRST_DYNAMIC + Self::DYNAMIC.len();

    pub fn index(self) -> usize {
        match self {
            Self::Indexed(i) => usize::from(i),
            Self::Special(i) => 256 + usize::from(i),
            dynamic => Self::FIRST_DYNAMIC + Self::DYNAMIC.iter().position(|&slot| slot == dynamic).unwrap_or(0),
        }
    }

    pub fn from_index(index: usize) -> Option<Self> {
        match index {
            0..=255 => Some(Self::Indexed(index as u8)),
            256..Self::FIRST_DYNAMIC => Some(Self::Special((index - 256) as u8)),
            _ => Self::DYNAMIC.get(index - Self::FIRST_DYNAMIC).copied(),
        }
    }

    /// The slot OSC `command` (10 to 19) sets.
    pub fn dynamic(command: u32) -> Option<Self> {
        Self::DYNAMIC.get(usize::try_from(command.checked_sub(10)?).ok()?).copied()
    }

    /// The OSC command of a dynamic color, or None for the palette.
    pub fn command(self) -> Option<u32> {
        Self::DYNAMIC.iter().position(|&slot| slot == self).map(|i| 10 + i as u32)
    }
}

/// The colors of the scheme in use, with the program's overrides on top.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Colors {
    defaults: [Option<Rgb>; ColorSlot::COUNT],
    overrides: Palette,
    generation: u64,
}

impl Default for Colors {
    fn default() -> Self {
        let mut defaults = [None; ColorSlot::COUNT];
        for (i, slot) in defaults.iter_mut().take(256).enumerate() {
            *slot = Some(xterm_color(i as u8));
        }
        defaults[ColorSlot::Foreground.index()] = Some(Rgb::new(0xff, 0xff, 0xff));
        defaults[ColorSlot::Background.index()] = Some(Rgb::new(0, 0, 0));
        Self { defaults, overrides: [None; ColorSlot::COUNT], generation: 0 }
    }
}

impl Colors {
    pub fn get(&self, slot: ColorSlot) -> Option<Rgb> {
        self.overrides[slot.index()].or(self.defaults[slot.index()])
    }

    /// Whether the program changed `slot`.
    pub fn is_overridden(&self, slot: ColorSlot) -> bool {
        self.overrides[slot.index()].is_some()
    }

    /// Changes whenever any color does, so renderers can cache.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn set_default(&mut self, slot: ColorSlot, color: Option<Rgb>) {
        self.defaults[slot.index()] = color;
        self.generation += 1;
    }

    pub(crate) fn set(&mut self, slot: ColorSlot, color: Option<Rgb>) {
        self.overrides[slot.index()] = color;
        self.generation += 1;
    }

    pub(crate) fn reset_all(&mut self) {
        self.overrides = [None; ColorSlot::COUNT];
        self.generation += 1;
    }

    /// Resets the palette entries in `range` of slot indexes.
    pub(crate) fn reset_range(&mut self, range: std::ops::Range<usize>) {
        self.overrides[range].fill(None);
        self.generation += 1;
    }
}

type Palette = [Option<Rgb>; ColorSlot::COUNT];

/// xterm's XTPUSHCOLORS stack: ten slots of saved overrides, filled up to
/// `used`, with `last` the most ever used.
#[derive(Debug, Clone, Default)]
pub(crate) struct ColorStack {
    slots: [Option<Box<Palette>>; 10],
    used: usize,
    last: usize,
}

impl ColorStack {
    /// Saves into slot `n`, or pushes when `n` is 0.
    pub(crate) fn push(&mut self, colors: &Colors, n: usize) {
        let slot = if n == 0 { self.used } else { n - 1 };
        let Some(saved) = self.slots.get_mut(slot) else { return };
        *saved = Some(Box::new(colors.overrides));
        self.used = slot + 1;
        self.last = self.last.max(self.used);
    }

    /// Restores slot `n`, or pops when `n` is 0.
    pub(crate) fn pop(&mut self, colors: &mut Colors, n: usize) {
        let Some(slot) = (if n == 0 { self.used.checked_sub(1) } else { Some(n - 1) }) else { return };
        let Some(Some(saved)) = self.slots.get(slot) else { return };
        colors.overrides = **saved;
        colors.generation += 1;
        self.used = slot;
    }

    pub(crate) fn report(&self) -> String {
        format!("\x1b[?{};{}#Q", self.used, self.last)
    }
}

/// The standard xterm value of a 256-color palette entry.
pub fn xterm_color(index: u8) -> Rgb {
    const ANSI: [Rgb; 16] = [
        Rgb::new(0x00, 0x00, 0x00),
        Rgb::new(0xcd, 0x00, 0x00),
        Rgb::new(0x00, 0xcd, 0x00),
        Rgb::new(0xcd, 0xcd, 0x00),
        Rgb::new(0x00, 0x00, 0xee),
        Rgb::new(0xcd, 0x00, 0xcd),
        Rgb::new(0x00, 0xcd, 0xcd),
        Rgb::new(0xe5, 0xe5, 0xe5),
        Rgb::new(0x7f, 0x7f, 0x7f),
        Rgb::new(0xff, 0x00, 0x00),
        Rgb::new(0x00, 0xff, 0x00),
        Rgb::new(0xff, 0xff, 0x00),
        Rgb::new(0x5c, 0x5c, 0xff),
        Rgb::new(0xff, 0x00, 0xff),
        Rgb::new(0x00, 0xff, 0xff),
        Rgb::new(0xff, 0xff, 0xff),
    ];
    match index {
        0..16 => ANSI[usize::from(index)],
        16..232 => {
            let i = index - 16;
            let level = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
            Rgb::new(level(i / 36), level(i / 6 % 6), level(i % 6))
        }
        _ => {
            let v = 8 + (index - 232) * 10;
            Rgb::new(v, v, v)
        }
    }
}
