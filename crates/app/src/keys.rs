use retty_input::{Key, Mods};
use retty_model::{Chord, ChordKey, Direction, Key as PrefixKey, NamedKey as Named};
use winit::keyboard::{KeyCode, NamedKey};

/// The key at `code`. A keypad key that the layout turned into a
/// navigation key (Num Lock off) becomes that keypad navigation key.
pub(crate) fn key(code: KeyCode, named: Option<NamedKey>) -> Key {
    let keypad = matches!(
        code,
        KeyCode::Numpad0
            | KeyCode::Numpad1
            | KeyCode::Numpad2
            | KeyCode::Numpad3
            | KeyCode::Numpad4
            | KeyCode::Numpad5
            | KeyCode::Numpad6
            | KeyCode::Numpad7
            | KeyCode::Numpad8
            | KeyCode::Numpad9
            | KeyCode::NumpadDecimal
    );
    if keypad && let Some(named) = named {
        let navigation = match named {
            NamedKey::ArrowUp => Some(Key::NumpadUp),
            NamedKey::ArrowDown => Some(Key::NumpadDown),
            NamedKey::ArrowLeft => Some(Key::NumpadLeft),
            NamedKey::ArrowRight => Some(Key::NumpadRight),
            NamedKey::Home => Some(Key::NumpadHome),
            NamedKey::End => Some(Key::NumpadEnd),
            NamedKey::PageUp => Some(Key::NumpadPageUp),
            NamedKey::PageDown => Some(Key::NumpadPageDown),
            NamedKey::Insert => Some(Key::NumpadInsert),
            NamedKey::Delete => Some(Key::NumpadDelete),
            NamedKey::Clear => Some(Key::NumpadBegin),
            _ => None,
        };
        if let Some(navigation) = navigation {
            return navigation;
        }
    }
    match code {
        KeyCode::Backquote => Key::Backquote,
        KeyCode::Backslash => Key::Backslash,
        KeyCode::BracketLeft => Key::BracketLeft,
        KeyCode::BracketRight => Key::BracketRight,
        KeyCode::Comma => Key::Comma,
        KeyCode::Digit0 => Key::Digit0,
        KeyCode::Digit1 => Key::Digit1,
        KeyCode::Digit2 => Key::Digit2,
        KeyCode::Digit3 => Key::Digit3,
        KeyCode::Digit4 => Key::Digit4,
        KeyCode::Digit5 => Key::Digit5,
        KeyCode::Digit6 => Key::Digit6,
        KeyCode::Digit7 => Key::Digit7,
        KeyCode::Digit8 => Key::Digit8,
        KeyCode::Digit9 => Key::Digit9,
        KeyCode::Equal => Key::Equal,
        KeyCode::IntlBackslash => Key::IntlBackslash,
        KeyCode::IntlRo => Key::IntlRo,
        KeyCode::IntlYen => Key::IntlYen,
        KeyCode::KeyA => Key::KeyA,
        KeyCode::KeyB => Key::KeyB,
        KeyCode::KeyC => Key::KeyC,
        KeyCode::KeyD => Key::KeyD,
        KeyCode::KeyE => Key::KeyE,
        KeyCode::KeyF => Key::KeyF,
        KeyCode::KeyG => Key::KeyG,
        KeyCode::KeyH => Key::KeyH,
        KeyCode::KeyI => Key::KeyI,
        KeyCode::KeyJ => Key::KeyJ,
        KeyCode::KeyK => Key::KeyK,
        KeyCode::KeyL => Key::KeyL,
        KeyCode::KeyM => Key::KeyM,
        KeyCode::KeyN => Key::KeyN,
        KeyCode::KeyO => Key::KeyO,
        KeyCode::KeyP => Key::KeyP,
        KeyCode::KeyQ => Key::KeyQ,
        KeyCode::KeyR => Key::KeyR,
        KeyCode::KeyS => Key::KeyS,
        KeyCode::KeyT => Key::KeyT,
        KeyCode::KeyU => Key::KeyU,
        KeyCode::KeyV => Key::KeyV,
        KeyCode::KeyW => Key::KeyW,
        KeyCode::KeyX => Key::KeyX,
        KeyCode::KeyY => Key::KeyY,
        KeyCode::KeyZ => Key::KeyZ,
        KeyCode::Minus => Key::Minus,
        KeyCode::Period => Key::Period,
        KeyCode::Quote => Key::Quote,
        KeyCode::Semicolon => Key::Semicolon,
        KeyCode::Slash => Key::Slash,
        KeyCode::AltLeft => Key::AltLeft,
        KeyCode::AltRight => Key::AltRight,
        KeyCode::Backspace => Key::Backspace,
        KeyCode::CapsLock => Key::CapsLock,
        KeyCode::ContextMenu => Key::ContextMenu,
        KeyCode::ControlLeft => Key::ControlLeft,
        KeyCode::ControlRight => Key::ControlRight,
        KeyCode::Enter => Key::Enter,
        KeyCode::ShiftLeft => Key::ShiftLeft,
        KeyCode::ShiftRight => Key::ShiftRight,
        KeyCode::Space => Key::Space,
        KeyCode::Tab => Key::Tab,
        KeyCode::Convert => Key::Convert,
        KeyCode::KanaMode => Key::KanaMode,
        KeyCode::NonConvert => Key::NonConvert,
        KeyCode::Delete => Key::Delete,
        KeyCode::End => Key::End,
        KeyCode::Help => Key::Help,
        KeyCode::Home => Key::Home,
        KeyCode::Insert => Key::Insert,
        KeyCode::PageDown => Key::PageDown,
        KeyCode::PageUp => Key::PageUp,
        KeyCode::ArrowDown => Key::ArrowDown,
        KeyCode::ArrowLeft => Key::ArrowLeft,
        KeyCode::ArrowRight => Key::ArrowRight,
        KeyCode::ArrowUp => Key::ArrowUp,
        KeyCode::NumLock => Key::NumLock,
        KeyCode::Numpad0 => Key::Numpad0,
        KeyCode::Numpad1 => Key::Numpad1,
        KeyCode::Numpad2 => Key::Numpad2,
        KeyCode::Numpad3 => Key::Numpad3,
        KeyCode::Numpad4 => Key::Numpad4,
        KeyCode::Numpad5 => Key::Numpad5,
        KeyCode::Numpad6 => Key::Numpad6,
        KeyCode::Numpad7 => Key::Numpad7,
        KeyCode::Numpad8 => Key::Numpad8,
        KeyCode::Numpad9 => Key::Numpad9,
        KeyCode::NumpadAdd => Key::NumpadAdd,
        KeyCode::NumpadBackspace => Key::NumpadBackspace,
        KeyCode::NumpadClear => Key::NumpadClear,
        KeyCode::NumpadClearEntry => Key::NumpadClearEntry,
        KeyCode::NumpadComma => Key::NumpadComma,
        KeyCode::NumpadDecimal => Key::NumpadDecimal,
        KeyCode::NumpadDivide => Key::NumpadDivide,
        KeyCode::NumpadEnter => Key::NumpadEnter,
        KeyCode::NumpadEqual => Key::NumpadEqual,
        KeyCode::NumpadMemoryAdd => Key::NumpadMemoryAdd,
        KeyCode::NumpadMemoryClear => Key::NumpadMemoryClear,
        KeyCode::NumpadMemoryRecall => Key::NumpadMemoryRecall,
        KeyCode::NumpadMemoryStore => Key::NumpadMemoryStore,
        KeyCode::NumpadMemorySubtract => Key::NumpadMemorySubtract,
        KeyCode::NumpadMultiply => Key::NumpadMultiply,
        KeyCode::NumpadParenLeft => Key::NumpadParenLeft,
        KeyCode::NumpadParenRight => Key::NumpadParenRight,
        KeyCode::NumpadSubtract => Key::NumpadSubtract,
        KeyCode::Escape => Key::Escape,
        KeyCode::F1 => Key::F1,
        KeyCode::F2 => Key::F2,
        KeyCode::F3 => Key::F3,
        KeyCode::F4 => Key::F4,
        KeyCode::F5 => Key::F5,
        KeyCode::F6 => Key::F6,
        KeyCode::F7 => Key::F7,
        KeyCode::F8 => Key::F8,
        KeyCode::F9 => Key::F9,
        KeyCode::F10 => Key::F10,
        KeyCode::F11 => Key::F11,
        KeyCode::F12 => Key::F12,
        KeyCode::F13 => Key::F13,
        KeyCode::F14 => Key::F14,
        KeyCode::F15 => Key::F15,
        KeyCode::F16 => Key::F16,
        KeyCode::F17 => Key::F17,
        KeyCode::F18 => Key::F18,
        KeyCode::F19 => Key::F19,
        KeyCode::F20 => Key::F20,
        KeyCode::F21 => Key::F21,
        KeyCode::F22 => Key::F22,
        KeyCode::F23 => Key::F23,
        KeyCode::F24 => Key::F24,
        KeyCode::F25 => Key::F25,
        KeyCode::Fn => Key::Fn,
        KeyCode::FnLock => Key::FnLock,
        KeyCode::PrintScreen => Key::PrintScreen,
        KeyCode::ScrollLock => Key::ScrollLock,
        KeyCode::Pause => Key::Pause,
        KeyCode::BrowserBack => Key::BrowserBack,
        KeyCode::BrowserFavorites => Key::BrowserFavorites,
        KeyCode::BrowserForward => Key::BrowserForward,
        KeyCode::BrowserHome => Key::BrowserHome,
        KeyCode::BrowserRefresh => Key::BrowserRefresh,
        KeyCode::BrowserSearch => Key::BrowserSearch,
        KeyCode::BrowserStop => Key::BrowserStop,
        KeyCode::Eject => Key::Eject,
        KeyCode::LaunchApp1 => Key::LaunchApp1,
        KeyCode::LaunchApp2 => Key::LaunchApp2,
        KeyCode::LaunchMail => Key::LaunchMail,
        KeyCode::MediaPlayPause => Key::MediaPlayPause,
        KeyCode::MediaSelect => Key::MediaSelect,
        KeyCode::MediaStop => Key::MediaStop,
        KeyCode::MediaTrackNext => Key::MediaTrackNext,
        KeyCode::MediaTrackPrevious => Key::MediaTrackPrevious,
        KeyCode::Power => Key::Power,
        KeyCode::Sleep => Key::Sleep,
        KeyCode::AudioVolumeDown => Key::AudioVolumeDown,
        KeyCode::AudioVolumeMute => Key::AudioVolumeMute,
        KeyCode::AudioVolumeUp => Key::AudioVolumeUp,
        KeyCode::WakeUp => Key::WakeUp,
        KeyCode::Copy => Key::Copy,
        KeyCode::Cut => Key::Cut,
        KeyCode::Paste => Key::Paste,
        KeyCode::SuperLeft => Key::MetaLeft,
        KeyCode::SuperRight => Key::MetaRight,
        _ => Key::Unidentified,
    }
}

/// The shortcut a key press makes: a named key, or the character the key
/// types without modifiers.
pub(crate) fn chord(named: Option<NamedKey>, unshifted: Option<char>, mods: Mods) -> Option<Chord> {
    let key = match named {
        Some(named) => ChordKey::Named(match named {
            NamedKey::ArrowUp => Named::Up,
            NamedKey::ArrowDown => Named::Down,
            NamedKey::ArrowLeft => Named::Left,
            NamedKey::ArrowRight => Named::Right,
            NamedKey::PageUp => Named::PageUp,
            NamedKey::PageDown => Named::PageDown,
            NamedKey::Home => Named::Home,
            NamedKey::End => Named::End,
            NamedKey::Insert => Named::Insert,
            NamedKey::Delete => Named::Delete,
            NamedKey::Backspace => Named::Backspace,
            NamedKey::Tab => Named::Tab,
            NamedKey::Enter => Named::Enter,
            NamedKey::Escape => Named::Escape,
            NamedKey::Space => Named::Space,
            other => return function(other).map(|number| with_mods(ChordKey::Function(number), mods)),
        }),
        None => ChordKey::Char(unshifted?.to_lowercase().next()?),
    };
    Some(with_mods(key, mods))
}

fn with_mods(key: ChordKey, mods: Mods) -> Chord {
    Chord {
        ctrl: mods.contains(Mods::CTRL),
        alt: mods.contains(Mods::ALT),
        shift: mods.contains(Mods::SHIFT),
        super_key: mods.contains(Mods::SUPER),
        key,
    }
}

fn function(named: NamedKey) -> Option<u8> {
    const KEYS: [NamedKey; 24] = [
        NamedKey::F1,
        NamedKey::F2,
        NamedKey::F3,
        NamedKey::F4,
        NamedKey::F5,
        NamedKey::F6,
        NamedKey::F7,
        NamedKey::F8,
        NamedKey::F9,
        NamedKey::F10,
        NamedKey::F11,
        NamedKey::F12,
        NamedKey::F13,
        NamedKey::F14,
        NamedKey::F15,
        NamedKey::F16,
        NamedKey::F17,
        NamedKey::F18,
        NamedKey::F19,
        NamedKey::F20,
        NamedKey::F21,
        NamedKey::F22,
        NamedKey::F23,
        NamedKey::F24,
    ];
    KEYS.iter().position(|key| *key == named).map(|index| index as u8 + 1)
}

/// The key press as the prefix sees it.
pub(crate) fn prefix_key(named: Option<NamedKey>, text: &str) -> PrefixKey {
    match named {
        Some(NamedKey::ArrowUp) => PrefixKey::Arrow(Direction::Up),
        Some(NamedKey::ArrowDown) => PrefixKey::Arrow(Direction::Down),
        Some(NamedKey::ArrowLeft) => PrefixKey::Arrow(Direction::Left),
        Some(NamedKey::ArrowRight) => PrefixKey::Arrow(Direction::Right),
        Some(
            NamedKey::Shift
            | NamedKey::Control
            | NamedKey::Alt
            | NamedKey::AltGraph
            | NamedKey::Super
            | NamedKey::Meta
            | NamedKey::Hyper
            | NamedKey::CapsLock
            | NamedKey::Fn,
        ) => PrefixKey::Modifier,
        _ => {
            let mut chars = text.chars();
            match (chars.next(), chars.next()) {
                (Some(char), None) if !char.is_control() => PrefixKey::Char(char),
                _ => PrefixKey::Other,
            }
        }
    }
}

/// What a key does instead of its encoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Editing {
    Send(&'static [u8]),
    /// Scrolls the primary screen by pages; negative scrolls back.
    Pages(i64),
    Top,
    Bottom,
}

/// The editing a key press makes, on macOS when `mac`: on macOS
/// Option+Left/Right move by words, Cmd+Left/Right to the line's ends and
/// Cmd+Backspace deletes the line, whatever the encoding; Shift+Return sends
/// LF and Ctrl+Backspace ^W in the legacy encoding, `legacy`, only. Cmd on
/// macOS, Shift elsewhere, with Page Up/Down, Home and End scroll the
/// primary screen.
pub fn editing(key: Key, mods: Mods, legacy: bool, alternate: bool, mac: bool) -> Option<Editing> {
    let mods = mods & (Mods::SHIFT | Mods::CTRL | Mods::ALT | Mods::SUPER);
    let only = |held: Mods| mods == held;
    let scroll = if mac { Mods::SUPER } else { Mods::SHIFT };
    if !alternate && only(scroll) {
        match key {
            Key::PageUp => return Some(Editing::Pages(-1)),
            Key::PageDown => return Some(Editing::Pages(1)),
            Key::Home => return Some(Editing::Top),
            Key::End => return Some(Editing::Bottom),
            _ => {}
        }
    }
    let bytes: &'static [u8] = match key {
        Key::Backspace if mac && only(Mods::SUPER) => b"\x15",
        Key::ArrowLeft if mac && only(Mods::ALT) => b"\x1bb",
        Key::ArrowRight if mac && only(Mods::ALT) => b"\x1bf",
        Key::ArrowLeft if mac && only(Mods::SUPER) => b"\x01",
        Key::ArrowRight if mac && only(Mods::SUPER) => b"\x05",
        _ if !legacy => return None,
        Key::Enter if only(Mods::SHIFT) => b"\n",
        Key::Backspace if mods.contains(Mods::CTRL) && !mods.intersects(Mods::ALT | Mods::SUPER) => b"\x17",
        _ => return None,
    };
    Some(Editing::Send(bytes))
}

/// Where the word before `cursor` starts.
pub fn word_start(chars: &[char], cursor: usize) -> usize {
    let spaces = chars[..cursor].iter().rev().take_while(|c| !c.is_alphanumeric()).count();
    let word = chars[..cursor - spaces].iter().rev().take_while(|c| c.is_alphanumeric()).count();
    cursor - spaces - word
}

/// Where the word after `cursor` ends.
pub fn word_end(chars: &[char], cursor: usize) -> usize {
    let spaces = chars[cursor..].iter().take_while(|c| !c.is_alphanumeric()).count();
    let word = chars[cursor + spaces..].iter().take_while(|c| c.is_alphanumeric()).count();
    cursor + spaces + word
}
