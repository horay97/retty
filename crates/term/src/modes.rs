use bitflags::bitflags;

bitflags! {
    /// Switches set by SM/RM, DECSET/DECRST and a few escape sequences.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct Modes: u32 {
        /// IRM, ANSI mode 4.
        const INSERT = 1 << 0;
        /// LNM, ANSI mode 20: line feed also returns the carriage.
        const LINEFEED = 1 << 1;
        /// DECCKM, mode 1.
        const CURSOR_KEYS = 1 << 2;
        /// DECANM, mode 2: cleared for VT52 mode.
        const ANSI = 1 << 3;
        /// DECCOLM, mode 3.
        const COLUMNS_132 = 1 << 4;
        /// DECSCNM, mode 5.
        const REVERSE_VIDEO = 1 << 5;
        /// DECOM, mode 6.
        const ORIGIN = 1 << 6;
        /// DECAWM, mode 7.
        const WRAP = 1 << 7;
        /// DECTCEM, mode 25.
        const CURSOR_VISIBLE = 1 << 8;
        /// Mode 40: allow DECCOLM.
        const ALLOW_132 = 1 << 9;
        /// Mode 45.
        const REVERSE_WRAP = 1 << 10;
        /// Mode 1045.
        const REVERSE_WRAP_EXTENDED = 1 << 11;
        /// DECBKM, mode 67: backarrow sends BS.
        const BACKARROW_BS = 1 << 12;
        /// DECLRMM, mode 69.
        const LEFT_RIGHT_MARGINS = 1 << 13;
        /// DECSDM, mode 80: sixel images do not scroll.
        const SIXEL_DISPLAY = 1 << 14;
        /// Mode 1004.
        const FOCUS_EVENTS = 1 << 15;
        /// Mode 1007: the wheel sends arrows on the alternate screen.
        const ALTERNATE_SCROLL = 1 << 16;
        /// Mode 1035: the keypad ignores Num Lock.
        const NUMLOCK_KEYPAD = 1 << 17;
        /// Mode 2004.
        const BRACKETED_PASTE = 1 << 18;
        /// Mode 2027.
        const GRAPHEME_CLUSTERS = 1 << 19;
        /// Mode 2031.
        const COLOR_SCHEME_REPORTS = 1 << 20;
        /// Mode 2033.
        const VISIBILITY_REPORTS = 1 << 21;
        /// Mode 2048.
        const RESIZE_REPORTS = 1 << 22;
        /// Mode 5522.
        const PASTE_EVENTS = 1 << 23;
        /// DECKPAM/DECKPNM.
        const APP_KEYPAD = 1 << 24;
        /// XTSHIFTESCAPE: Shift-clicks go to the program.
        const MOUSE_SHIFT_CAPTURE = 1 << 25;
        /// Mode 47, 1047 or 1049 is on.
        const ALTERNATE_SCREEN = 1 << 26;
        /// KAM, ANSI mode 2: the keyboard is locked.
        const KEYBOARD_LOCKED = 1 << 27;
        /// SRM, ANSI mode 12: set means no local echo.
        const SEND_RECEIVE = 1 << 28;
        /// DECSCLM, mode 4: smooth scrolling, kept only to report it.
        const SMOOTH_SCROLL = 1 << 29;
        /// Mode 1036: Alt prefixes the key's text with ESC.
        const ALT_ESC_PREFIX = 1 << 30;
        /// Mode 1039: xterm's `altSendsEscape`, kept only to report it.
        const ALT_SENDS_ESCAPE = 1 << 31;
    }
}

impl Default for Modes {
    fn default() -> Self {
        Self::ANSI
            | Self::WRAP
            | Self::CURSOR_VISIBLE
            | Self::ALTERNATE_SCROLL
            | Self::NUMLOCK_KEYPAD
            | Self::SEND_RECEIVE
            | Self::ALT_ESC_PREFIX
    }
}

/// Which mouse events the program asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MouseTracking {
    #[default]
    Off,
    /// Mode 9: presses only, without modifiers.
    X10,
    /// Mode 1000: presses and releases.
    Click,
    /// Mode 1002: also motion while a button is held.
    Drag,
    /// Mode 1003: all motion.
    Motion,
}

impl MouseTracking {
    fn mode(self) -> u16 {
        match self {
            Self::Off => 0,
            Self::X10 => 9,
            Self::Click => 1000,
            Self::Drag => 1002,
            Self::Motion => 1003,
        }
    }
}

/// How mouse reports are encoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MouseEncoding {
    #[default]
    X10,
    /// Mode 1005.
    Utf8,
    /// Mode 1006.
    Sgr,
    /// Mode 1015.
    Urxvt,
    /// Mode 1016.
    SgrPixels,
}

impl MouseEncoding {
    fn mode(self) -> u16 {
        match self {
            Self::X10 => 0,
            Self::Utf8 => 1005,
            Self::Sgr => 1006,
            Self::Urxvt => 1015,
            Self::SgrPixels => 1016,
        }
    }

    fn from_mode(mode: u16) -> Option<Self> {
        Some(match mode {
            1005 => Self::Utf8,
            1006 => Self::Sgr,
            1015 => Self::Urxvt,
            1016 => Self::SgrPixels,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mouse {
    pub tracking: MouseTracking,
    pub encoding: MouseEncoding,
}

impl Mouse {
    pub(crate) fn is_tracking(self, mode: u16) -> bool {
        self.tracking != MouseTracking::Off && self.tracking.mode() == mode
    }

    pub(crate) fn set_tracking(&mut self, mode: u16, on: bool) {
        self.tracking = match (mode, on) {
            (9, true) => MouseTracking::X10,
            (1000, true) => MouseTracking::Click,
            (1002, true) => MouseTracking::Drag,
            (1003, true) => MouseTracking::Motion,
            _ => MouseTracking::Off,
        };
    }

    pub(crate) fn is_encoding(self, mode: u16) -> bool {
        self.encoding.mode() == mode
    }

    pub(crate) fn set_encoding(&mut self, mode: u16, on: bool) {
        if on {
            self.encoding = MouseEncoding::from_mode(mode).unwrap_or_default();
        } else if self.is_encoding(mode) {
            self.encoding = MouseEncoding::X10;
        }
    }
}

/// The DECRQM answer for a mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeState {
    NotRecognized = 0,
    Set = 1,
    Reset = 2,
    PermanentlyReset = 4,
}

impl From<bool> for ModeState {
    fn from(on: bool) -> Self {
        if on { Self::Set } else { Self::Reset }
    }
}
