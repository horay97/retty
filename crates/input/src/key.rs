use bitflags::bitflags;

/// A physical key, named after its W3C `KeyboardEvent.code` value. It
/// says where the key is on the keyboard, not what the layout makes of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Key {
    #[default]
    Unidentified,
    Backquote,
    Backslash,
    BracketLeft,
    BracketRight,
    Comma,
    Digit0,
    Digit1,
    Digit2,
    Digit3,
    Digit4,
    Digit5,
    Digit6,
    Digit7,
    Digit8,
    Digit9,
    Equal,
    IntlBackslash,
    IntlRo,
    IntlYen,
    KeyA,
    KeyB,
    KeyC,
    KeyD,
    KeyE,
    KeyF,
    KeyG,
    KeyH,
    KeyI,
    KeyJ,
    KeyK,
    KeyL,
    KeyM,
    KeyN,
    KeyO,
    KeyP,
    KeyQ,
    KeyR,
    KeyS,
    KeyT,
    KeyU,
    KeyV,
    KeyW,
    KeyX,
    KeyY,
    KeyZ,
    Minus,
    Period,
    Quote,
    Semicolon,
    Slash,
    AltLeft,
    AltRight,
    Backspace,
    CapsLock,
    ContextMenu,
    ControlLeft,
    ControlRight,
    Enter,
    MetaLeft,
    MetaRight,
    ShiftLeft,
    ShiftRight,
    Space,
    Tab,
    Convert,
    KanaMode,
    NonConvert,
    Delete,
    End,
    Help,
    Home,
    Insert,
    PageDown,
    PageUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    NumLock,
    Numpad0,
    Numpad1,
    Numpad2,
    Numpad3,
    Numpad4,
    Numpad5,
    Numpad6,
    Numpad7,
    Numpad8,
    Numpad9,
    NumpadAdd,
    NumpadBackspace,
    NumpadClear,
    NumpadClearEntry,
    NumpadComma,
    NumpadDecimal,
    NumpadDivide,
    NumpadEnter,
    NumpadEqual,
    NumpadMemoryAdd,
    NumpadMemoryClear,
    NumpadMemoryRecall,
    NumpadMemoryStore,
    NumpadMemorySubtract,
    NumpadMultiply,
    NumpadParenLeft,
    NumpadParenRight,
    NumpadSubtract,
    NumpadSeparator,
    NumpadUp,
    NumpadDown,
    NumpadRight,
    NumpadLeft,
    NumpadBegin,
    NumpadHome,
    NumpadEnd,
    NumpadInsert,
    NumpadDelete,
    NumpadPageUp,
    NumpadPageDown,
    Escape,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    F13,
    F14,
    F15,
    F16,
    F17,
    F18,
    F19,
    F20,
    F21,
    F22,
    F23,
    F24,
    F25,
    Fn,
    FnLock,
    PrintScreen,
    ScrollLock,
    Pause,
    BrowserBack,
    BrowserFavorites,
    BrowserForward,
    BrowserHome,
    BrowserRefresh,
    BrowserSearch,
    BrowserStop,
    Eject,
    LaunchApp1,
    LaunchApp2,
    LaunchMail,
    MediaPlayPause,
    MediaSelect,
    MediaStop,
    MediaTrackNext,
    MediaTrackPrevious,
    Power,
    Sleep,
    AudioVolumeDown,
    AudioVolumeMute,
    AudioVolumeUp,
    WakeUp,
    Copy,
    Cut,
    Paste,
}

impl Key {
    /// The character the key produces on a US layout without modifiers.
    pub fn codepoint(self) -> Option<char> {
        Some(match self {
            Self::KeyA => 'a',
            Self::KeyB => 'b',
            Self::KeyC => 'c',
            Self::KeyD => 'd',
            Self::KeyE => 'e',
            Self::KeyF => 'f',
            Self::KeyG => 'g',
            Self::KeyH => 'h',
            Self::KeyI => 'i',
            Self::KeyJ => 'j',
            Self::KeyK => 'k',
            Self::KeyL => 'l',
            Self::KeyM => 'm',
            Self::KeyN => 'n',
            Self::KeyO => 'o',
            Self::KeyP => 'p',
            Self::KeyQ => 'q',
            Self::KeyR => 'r',
            Self::KeyS => 's',
            Self::KeyT => 't',
            Self::KeyU => 'u',
            Self::KeyV => 'v',
            Self::KeyW => 'w',
            Self::KeyX => 'x',
            Self::KeyY => 'y',
            Self::KeyZ => 'z',
            Self::Digit0 | Self::Numpad0 => '0',
            Self::Digit1 | Self::Numpad1 => '1',
            Self::Digit2 | Self::Numpad2 => '2',
            Self::Digit3 | Self::Numpad3 => '3',
            Self::Digit4 | Self::Numpad4 => '4',
            Self::Digit5 | Self::Numpad5 => '5',
            Self::Digit6 | Self::Numpad6 => '6',
            Self::Digit7 | Self::Numpad7 => '7',
            Self::Digit8 | Self::Numpad8 => '8',
            Self::Digit9 | Self::Numpad9 => '9',
            Self::Semicolon => ';',
            Self::Space => ' ',
            Self::Quote => '\'',
            Self::Comma => ',',
            Self::Backquote => '`',
            Self::Period | Self::NumpadDecimal => '.',
            Self::Slash | Self::NumpadDivide => '/',
            Self::Minus | Self::NumpadSubtract => '-',
            Self::Equal | Self::NumpadEqual => '=',
            Self::BracketLeft => '[',
            Self::BracketRight => ']',
            Self::Backslash => '\\',
            Self::Tab => '\t',
            Self::NumpadMultiply => '*',
            Self::NumpadAdd => '+',
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Action {
    #[default]
    Press,
    Release,
    Repeat,
}

bitflags! {
    /// Modifier state. A `*_RIGHT` flag says the right-hand key of a pair
    /// is the one held.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
    pub struct Mods: u16 {
        const SHIFT = 1 << 0;
        const CTRL = 1 << 1;
        const ALT = 1 << 2;
        const SUPER = 1 << 3;
        const CAPS_LOCK = 1 << 4;
        const NUM_LOCK = 1 << 5;
        const SHIFT_RIGHT = 1 << 6;
        const CTRL_RIGHT = 1 << 7;
        const ALT_RIGHT = 1 << 8;
        const SUPER_RIGHT = 1 << 9;
    }
}

impl Mods {
    /// Shift, Ctrl, Alt and Super, without lock keys or sides.
    #[must_use]
    pub fn binding(self) -> Self {
        self & (Self::SHIFT | Self::CTRL | Self::ALT | Self::SUPER)
    }

    /// The xterm modifier parameter: 1 plus Shift 1, Alt 2, Ctrl 4, Super 8.
    pub fn xterm_param(self) -> u16 {
        1 + u16::from(self.contains(Self::SHIFT))
            + 2 * u16::from(self.contains(Self::ALT))
            + 4 * u16::from(self.contains(Self::CTRL))
            + 8 * u16::from(self.contains(Self::SUPER))
    }
}

/// One key press, repeat or release, as the platform reported it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct KeyEvent<'a> {
    pub action: Action,
    pub key: Key,
    pub mods: Mods,
    /// The modifiers the layout used up to produce `text`.
    pub consumed_mods: Mods,
    /// The key is part of a dead key or input method composition.
    pub composing: bool,
    /// The text the key produced, empty when none.
    pub text: &'a str,
    /// The character the key produces without Shift.
    pub unshifted: Option<char>,
}

impl KeyEvent<'_> {
    /// The modifiers left after taking out those consumed by the text.
    pub fn effective_mods(&self) -> Mods {
        if self.text.is_empty() { self.mods } else { self.mods - self.consumed_mods }
    }
}
