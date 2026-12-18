use std::fmt::Write as _;

use bitflags::bitflags;
use retty_terminal::{Modes, Terminal};

use crate::key::{Action, Key, KeyEvent, Mods};

bitflags! {
    /// Kitty keyboard protocol progressive enhancement flags.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
    pub struct KittyFlags: u8 {
        const DISAMBIGUATE = 1 << 0;
        const REPORT_EVENTS = 1 << 1;
        const REPORT_ALTERNATES = 1 << 2;
        const REPORT_ALL = 1 << 3;
        const REPORT_ASSOCIATED = 1 << 4;
    }
}

/// Which macOS Option keys act as Alt instead of composing characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum OptionAsAlt {
    #[default]
    Neither,
    Both,
    Left,
    Right,
}

impl OptionAsAlt {
    fn applies(self, mods: Mods) -> bool {
        match self {
            Self::Neither => false,
            Self::Both => true,
            Self::Left => !mods.contains(Mods::ALT_RIGHT),
            Self::Right => mods.contains(Mods::ALT_RIGHT),
        }
    }
}

/// Terminal modes and settings that change how keys are encoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct KeyOptions {
    /// DECCKM, mode 1.
    pub cursor_key_application: bool,
    /// DECKPAM, or mode 66.
    pub keypad_key_application: bool,
    /// DECBKM, mode 67: Backspace sends BS instead of DEL.
    pub backarrow_key_mode: bool,
    /// Mode 1035.
    pub ignore_keypad_with_numlock: bool,
    /// Mode 1036: Alt prefixes the text with ESC.
    pub alt_esc_prefix: bool,
    /// xterm `modifyOtherKeys` at level 2.
    pub modify_other_keys_state_2: bool,
    pub kitty_flags: KittyFlags,
    pub option_as_alt: OptionAsAlt,
    /// DECANM reset: cursor, PF and keypad keys send VT52 sequences.
    pub vt52: bool,
    /// LNM, ANSI mode 20: Return sends CR LF.
    pub linefeed: bool,
    /// KAM, ANSI mode 2: keys send nothing.
    pub keyboard_locked: bool,
}

impl KeyOptions {
    /// The options the terminal's modes select. `option_as_alt` is a
    /// setting, not terminal state, and stays at its default.
    pub fn from_terminal(terminal: &Terminal) -> Self {
        let modes = terminal.modes();
        Self {
            cursor_key_application: modes.contains(Modes::CURSOR_KEYS),
            keypad_key_application: modes.contains(Modes::APP_KEYPAD),
            backarrow_key_mode: modes.contains(Modes::BACKARROW_BS),
            ignore_keypad_with_numlock: modes.contains(Modes::NUMLOCK_KEYPAD),
            alt_esc_prefix: modes.contains(Modes::ALT_ESC_PREFIX),
            modify_other_keys_state_2: terminal.modify_other_keys() == 2,
            kitty_flags: KittyFlags::from_bits_truncate(terminal.keyboard_flags()),
            option_as_alt: OptionAsAlt::Neither,
            vt52: !modes.contains(Modes::ANSI),
            linefeed: modes.contains(Modes::LINEFEED),
            keyboard_locked: modes.contains(Modes::KEYBOARD_LOCKED),
        }
    }
}

/// Appends the bytes a key event sends to the program, if any.
pub fn encode_key(event: &KeyEvent, options: KeyOptions, out: &mut Vec<u8>) {
    if options.keyboard_locked {
        return;
    }
    if options.kitty_flags.is_empty() {
        legacy(event, options, out);
    } else {
        kitty(event, options, out);
    }
}

fn is_control(c: char) -> bool {
    c < ' ' || c == '\x7f'
}

fn is_control_text(text: &str) -> bool {
    text.len() == 1 && text.chars().next().is_some_and(is_control)
}

struct KittyEntry {
    code: u32,
    final_byte: u8,
    modifier: bool,
}

fn kitty_entry(key: Key) -> Option<KittyEntry> {
    let (code, final_byte, modifier) = match key {
        Key::Escape => (27, b'u', false),
        Key::Enter => (13, b'u', false),
        Key::Tab => (9, b'u', false),
        Key::Backspace => (127, b'u', false),
        Key::Insert => (2, b'~', false),
        Key::Delete => (3, b'~', false),
        Key::ArrowLeft => (1, b'D', false),
        Key::ArrowRight => (1, b'C', false),
        Key::ArrowUp => (1, b'A', false),
        Key::ArrowDown => (1, b'B', false),
        Key::PageUp => (5, b'~', false),
        Key::PageDown => (6, b'~', false),
        Key::Home => (1, b'H', false),
        Key::End => (1, b'F', false),
        Key::CapsLock => (57358, b'u', true),
        Key::ScrollLock => (57359, b'u', false),
        Key::NumLock => (57360, b'u', true),
        Key::PrintScreen => (57361, b'u', false),
        Key::Pause => (57362, b'u', false),
        Key::F1 => (1, b'P', false),
        Key::F2 => (1, b'Q', false),
        Key::F3 => (13, b'~', false),
        Key::F4 => (1, b'S', false),
        Key::F5 => (15, b'~', false),
        Key::F6 => (17, b'~', false),
        Key::F7 => (18, b'~', false),
        Key::F8 => (19, b'~', false),
        Key::F9 => (20, b'~', false),
        Key::F10 => (21, b'~', false),
        Key::F11 => (23, b'~', false),
        Key::F12 => (24, b'~', false),
        Key::F13 => (57376, b'u', false),
        Key::F14 => (57377, b'u', false),
        Key::F15 => (57378, b'u', false),
        Key::F16 => (57379, b'u', false),
        Key::F17 => (57380, b'u', false),
        Key::F18 => (57381, b'u', false),
        Key::F19 => (57382, b'u', false),
        Key::F20 => (57383, b'u', false),
        Key::F21 => (57384, b'u', false),
        Key::F22 => (57385, b'u', false),
        Key::F23 => (57386, b'u', false),
        Key::F24 => (57387, b'u', false),
        Key::F25 => (57388, b'u', false),
        Key::Numpad0 => (57399, b'u', false),
        Key::Numpad1 => (57400, b'u', false),
        Key::Numpad2 => (57401, b'u', false),
        Key::Numpad3 => (57402, b'u', false),
        Key::Numpad4 => (57403, b'u', false),
        Key::Numpad5 => (57404, b'u', false),
        Key::Numpad6 => (57405, b'u', false),
        Key::Numpad7 => (57406, b'u', false),
        Key::Numpad8 => (57407, b'u', false),
        Key::Numpad9 => (57408, b'u', false),
        Key::NumpadDecimal => (57409, b'u', false),
        Key::NumpadDivide => (57410, b'u', false),
        Key::NumpadMultiply => (57411, b'u', false),
        Key::NumpadSubtract => (57412, b'u', false),
        Key::NumpadAdd => (57413, b'u', false),
        Key::NumpadEnter => (57414, b'u', false),
        Key::NumpadEqual => (57415, b'u', false),
        Key::NumpadSeparator => (57416, b'u', false),
        Key::NumpadLeft => (57417, b'u', false),
        Key::NumpadRight => (57418, b'u', false),
        Key::NumpadUp => (57419, b'u', false),
        Key::NumpadDown => (57420, b'u', false),
        Key::NumpadPageUp => (57421, b'u', false),
        Key::NumpadPageDown => (57422, b'u', false),
        Key::NumpadHome => (57423, b'u', false),
        Key::NumpadEnd => (57424, b'u', false),
        Key::NumpadInsert => (57425, b'u', false),
        Key::NumpadDelete => (57426, b'u', false),
        Key::NumpadBegin => (57427, b'u', false),
        Key::ShiftLeft => (57441, b'u', true),
        Key::ShiftRight => (57447, b'u', true),
        Key::ControlLeft => (57442, b'u', true),
        Key::ControlRight => (57448, b'u', true),
        Key::MetaLeft => (57444, b'u', true),
        Key::MetaRight => (57450, b'u', true),
        Key::AltLeft => (57443, b'u', true),
        Key::AltRight => (57449, b'u', true),
        _ => return None,
    };
    Some(KittyEntry { code, final_byte, modifier })
}

fn kitty(event: &KeyEvent, options: KeyOptions, out: &mut Vec<u8>) {
    let flags = options.kitty_flags;
    if event.action == Action::Release {
        if !flags.contains(KittyFlags::REPORT_EVENTS) {
            return;
        }
        if !flags.contains(KittyFlags::REPORT_ALL) && matches!(event.key, Key::Enter | Key::Backspace | Key::Tab) {
            return;
        }
    }
    let binding = event.effective_mods().binding();
    let entry = kitty_entry(event.key)
        .or_else(|| event.unshifted.map(|c| KittyEntry { code: u32::from(c), final_byte: b'u', modifier: false }));

    if event.composing {
        if !entry.as_ref().is_some_and(|entry| entry.modifier) {
            return;
        }
    } else {
        if !event.text.is_empty() && matches!(event.key, Key::Enter | Key::Backspace) && !is_control_text(event.text) {
            if event.key == Key::Enter {
                out.extend_from_slice(event.text.as_bytes());
            }
            return;
        }
        if !flags.contains(KittyFlags::REPORT_ALL) {
            if binding.is_empty() {
                match event.key {
                    Key::Enter => return out.push(b'\r'),
                    Key::Tab => return out.push(b'\t'),
                    Key::Backspace => return out.push(0x7f),
                    _ => {}
                }
            }
            if !event.text.is_empty()
                && binding.is_empty()
                && (event.action == Action::Press || !flags.contains(KittyFlags::REPORT_EVENTS))
                && !event.text.chars().any(is_control)
            {
                return out.extend_from_slice(event.text.as_bytes());
            }
        }
    }

    let Some(entry) = entry else {
        if event.action != Action::Release {
            out.extend_from_slice(event.text.as_bytes());
        }
        return;
    };
    if entry.modifier && !flags.contains(KittyFlags::REPORT_ALL) {
        return;
    }

    let mods = KittyMods::from(event.mods);
    let mut sequence = KittySequence {
        key: entry.code,
        final_byte: entry.final_byte,
        mods,
        event: if flags.contains(KittyFlags::REPORT_EVENTS) { Some(event.action) } else { None },
        alternates: [None, None],
        text: "",
    };
    if flags.contains(KittyFlags::REPORT_ALTERNATES) && char::from_u32(sequence.key).is_none_or(|c| !is_control(c)) {
        let mut chars = event.text.chars();
        let base = event.key.codepoint().map(u32::from);
        if let Some(first) = chars.next().map(u32::from) {
            if first != sequence.key && mods.contains(KittyMods::SHIFT) {
                sequence.alternates[0] = Some(first);
            }
            let single = chars.next().is_none();
            if let Some(base) = base
                && base != sequence.key
                && first != base
                && single
            {
                sequence.alternates[1] = Some(base);
            }
        } else if let Some(base) = base
            && base != sequence.key
        {
            sequence.alternates[1] = Some(base);
        }
    }
    if flags.contains(KittyFlags::REPORT_ASSOCIATED) && event.action != Action::Release {
        let alt_prevents_text = !cfg!(target_os = "macos") || options.option_as_alt.applies(event.mods);
        if !mods.prevents_text(alt_prevents_text) {
            sequence.text = event.text;
        }
    }
    sequence.encode(out);
}

bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    struct KittyMods: u8 {
        const SHIFT = 1 << 0;
        const ALT = 1 << 1;
        const CTRL = 1 << 2;
        const SUPER = 1 << 3;
        const HYPER = 1 << 4;
        const META = 1 << 5;
        const CAPS_LOCK = 1 << 6;
        const NUM_LOCK = 1 << 7;
    }
}

impl From<Mods> for KittyMods {
    fn from(mods: Mods) -> Self {
        [
            (Mods::SHIFT, Self::SHIFT),
            (Mods::ALT, Self::ALT),
            (Mods::CTRL, Self::CTRL),
            (Mods::SUPER, Self::SUPER),
            (Mods::CAPS_LOCK, Self::CAPS_LOCK),
            (Mods::NUM_LOCK, Self::NUM_LOCK),
        ]
        .into_iter()
        .filter(|(from, _)| mods.contains(*from))
        .fold(Self::empty(), |all, (_, to)| all | to)
    }
}

impl KittyMods {
    fn prevents_text(self, alt_prevents_text: bool) -> bool {
        (self.contains(Self::ALT) && alt_prevents_text)
            || self.intersects(Self::CTRL | Self::SUPER | Self::HYPER | Self::META)
    }

    fn param(self) -> u16 {
        u16::from(self.bits()) + 1
    }
}

/// `CSI code:alternates ; modifiers:event ; text u` and its special forms.
struct KittySequence<'a> {
    key: u32,
    final_byte: u8,
    mods: KittyMods,
    event: Option<Action>,
    alternates: [Option<u32>; 2],
    text: &'a str,
}

impl KittySequence<'_> {
    fn encode(&self, out: &mut Vec<u8>) {
        let mut s = String::new();
        let mods = self.mods.param();
        let event = match self.event {
            Some(Action::Repeat) => Some(2),
            Some(Action::Release) => Some(3),
            _ => None,
        };
        if self.final_byte != b'u' && self.final_byte != b'~' {
            let final_byte = char::from(self.final_byte);
            if let Some(action) = self.event {
                let event = match action {
                    Action::Press => 1,
                    Action::Repeat => 2,
                    Action::Release => 3,
                };
                let _ = write!(s, "\x1b[1;{mods}:{event}{final_byte}");
            } else if mods > 1 {
                let _ = write!(s, "\x1b[1;{mods}{final_byte}");
            } else {
                let _ = write!(s, "\x1b[{final_byte}");
            }
            return out.extend_from_slice(s.as_bytes());
        }
        let _ = write!(s, "\x1b[{}", self.key);
        match self.alternates {
            [Some(shifted), Some(base)] => {
                let _ = write!(s, ":{shifted}:{base}");
            }
            [Some(shifted), None] => {
                let _ = write!(s, ":{shifted}");
            }
            [None, Some(base)] => {
                let _ = write!(s, "::{base}");
            }
            [None, None] => {}
        }
        let mut emitted = true;
        if let Some(event) = event {
            let _ = write!(s, ";{mods}:{event}");
        } else if mods > 1 {
            let _ = write!(s, ";{mods}");
        } else {
            emitted = false;
        }
        for (i, c) in self.text.chars().filter(|&c| !is_control(c)).enumerate() {
            if i == 0 {
                s.push_str(if emitted { ";" } else { ";;" });
            } else {
                s.push(':');
            }
            let _ = write!(s, "{}", u32::from(c));
        }
        s.push(char::from(self.final_byte));
        out.extend_from_slice(s.as_bytes());
    }
}

fn legacy(event: &KeyEvent, options: KeyOptions, out: &mut Vec<u8>) {
    let binding = event.effective_mods().binding();
    if event.action == Action::Release || event.composing {
        return;
    }
    if let Some(sequence) = function_key(event.key, event.mods, options) {
        let text_wins = !event.text.is_empty()
            && matches!(event.key, Key::Backspace | Key::Enter | Key::Escape)
            && !is_control_text(event.text);
        if !text_wins {
            return out.extend_from_slice(sequence.as_bytes());
        }
        if event.key == Key::Backspace {
            return;
        }
    }

    if options.modify_other_keys_state_2
        && let Some(sequence) = modify_other_keys(event, options)
    {
        return out.extend_from_slice(sequence.as_bytes());
    }

    if let Some(byte) = ctrl_seq(event.key, event.text, event.unshifted, event.mods) {
        if binding.contains(Mods::ALT) {
            out.push(0x1b);
        }
        return out.push(byte);
    }

    if event.text.is_empty() {
        legacy_alt_prefix(event, binding, options, out);
        return;
    }

    let legacy_text = event
        .unshifted
        .or_else(|| event.text.chars().next())
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "`-=[]\\;',./".contains(c));
    if event.mods.contains(Mods::CTRL)
        && !(legacy_text && event.mods.binding() - Mods::ALT == Mods::CTRL)
        && let Some(sequence) = csi_u(event)
    {
        return out.extend_from_slice(sequence.as_bytes());
    }

    if legacy_alt_prefix(event, binding, options, out) {
        return;
    }
    if cfg!(target_os = "macos") && event.mods.contains(Mods::SUPER) {
        return;
    }
    out.extend_from_slice(event.text.as_bytes());
}

/// xterm's `ModifyOtherKeys` at level 2: `CSI 27 ; mods ; code ~` for a
/// single character typed with modifiers.
fn modify_other_keys(event: &KeyEvent, options: KeyOptions) -> Option<String> {
    let mut chars = event.text.chars();
    let c = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    let mut mods = event.mods.binding();
    if cfg!(target_os = "macos") && !options.option_as_alt.applies(event.mods) {
        mods.remove(Mods::ALT);
    }
    let modify = ('\x40'..='\x7f').contains(&c) || !(mods - Mods::SHIFT).is_empty() || c == ' ';
    (modify && !mods.is_empty()).then(|| format!("\x1b[27;{};{}~", mods.xterm_param(), u32::from(c)))
}

/// fixterms `CSI code ; mods u` for Ctrl with a single character.
fn csi_u(event: &KeyEvent) -> Option<String> {
    let mut chars = event.text.chars();
    let mut c = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    let mut mods = event.mods & (Mods::SHIFT | Mods::ALT | Mods::CTRL);
    if c.is_ascii_uppercase() && mods.contains(Mods::SHIFT) {
        c = c.to_ascii_lowercase();
    }
    if event.unshifted != Some(c) {
        mods.remove(Mods::SHIFT);
    }
    Some(format!("\x1b[{};{}u", u32::from(c), mods.xterm_param()))
}

fn legacy_alt_prefix(event: &KeyEvent, binding: Mods, options: KeyOptions, out: &mut Vec<u8>) -> bool {
    if !binding.contains(Mods::ALT) || !options.alt_esc_prefix {
        return false;
    }
    let macos = cfg!(target_os = "macos");
    if macos && !options.option_as_alt.applies(event.mods) {
        return false;
    }
    let unshifted = event.unshifted.filter(|c| *c != '\0');
    let value = if event.text.len() == 1 {
        event.text.to_owned()
    } else if macos && let Some(c) = unshifted {
        c.to_string()
    } else if !event.text.is_empty() {
        event.text.to_owned()
    } else if let Some(c) = unshifted {
        c.to_string()
    } else {
        return false;
    };
    out.push(0x1b);
    out.extend_from_slice(value.as_bytes());
    true
}

/// The C0 byte Ctrl with this key sends, as Kitty maps it.
fn ctrl_seq(key: Key, text: &str, unshifted: Option<char>, mods: Mods) -> Option<u8> {
    if !mods.contains(Mods::CTRL) {
        return None;
    }
    let mut unset = mods.binding() - Mods::ALT;
    let mut c = if text.len() == 1 {
        text.as_bytes()[0]
    } else {
        let byte = key.codepoint().filter(char::is_ascii_lowercase).and_then(|c| u8::try_from(c).ok())?;
        if unset != Mods::CTRL {
            return None;
        }
        byte
    };
    if unset.contains(Mods::SHIFT) && !c.is_ascii_uppercase() && c != b'@' {
        unset.remove(Mods::SHIFT);
    }
    if c.is_ascii_uppercase()
        && let Some(byte) = unshifted.filter(|c| *c != '\0').and_then(|c| u8::try_from(c).ok())
    {
        c = byte;
    }
    if unset != Mods::CTRL {
        return None;
    }
    Some(match c {
        b' ' | b'2' | b'@' => 0,
        b'/' | b'7' | b'_' => 31,
        b'0' => 48,
        b'1' => 49,
        b'3' | b'[' => 27,
        b'4' | b'\\' => 28,
        b'5' | b']' => 29,
        b'6' | b'^' | b'~' => 30,
        b'8' | b'?' => 127,
        b'9' => 57,
        b'a'..=b'z' => c - b'a' + 1,
        _ => return None,
    })
}

/// Enter and Escape as kitty's legacy C0 table has them: only Alt changes
/// them, with an ESC prefix. Super, or modifyOtherKeys, use xterm's form.
fn c0_key(plain: &str, code: u16, mods: Mods, other: bool) -> String {
    if mods.is_empty() {
        plain.to_owned()
    } else if other || mods.contains(Mods::SUPER) {
        format!("\x1b[27;{};{code}~", mods.xterm_param())
    } else if mods.contains(Mods::ALT) {
        format!("\x1b{plain}")
    } else {
        plain.to_owned()
    }
}

/// xterm's PC-style function keys: cursor, editing, function and keypad keys.
fn function_key(key: Key, mods: Mods, options: KeyOptions) -> Option<String> {
    let mods = mods.binding();
    let m = mods.xterm_param();
    let modified = !mods.is_empty();
    let other = options.modify_other_keys_state_2;
    let keypad_application = !options.ignore_keypad_with_numlock && options.keypad_key_application;
    let cursor = |c: char| {
        Some(if modified {
            format!("\x1b[1;{m}{c}")
        } else if options.cursor_key_application {
            format!("\x1bO{c}")
        } else {
            format!("\x1b[{c}")
        })
    };
    let tilde = |n: u16| Some(if modified { format!("\x1b[{n};{m}~") } else { format!("\x1b[{n}~") });
    let ss3 = |c: char, n: u16| Some(if modified { format!("\x1b[{n};{m}{c}") } else { format!("\x1bO{c}") });
    let keypad = |c: char, normal: &str| {
        Some(if !keypad_application {
            normal.to_owned()
        } else if options.vt52 {
            format!("\x1b?{c}")
        } else if modified {
            format!("\x1bO{m}{c}")
        } else {
            format!("\x1bO{c}")
        })
    };
    let other_keys = |code: u16| format!("\x1b[27;{m};{code}~");
    let enter = if options.linefeed { "\r\n" } else { "\r" };
    if options.vt52 {
        let c = match key {
            Key::ArrowUp | Key::NumpadUp => Some('A'),
            Key::ArrowDown | Key::NumpadDown => Some('B'),
            Key::ArrowRight | Key::NumpadRight => Some('C'),
            Key::ArrowLeft | Key::NumpadLeft => Some('D'),
            Key::F1 => Some('P'),
            Key::F2 => Some('Q'),
            Key::F3 => Some('R'),
            Key::F4 => Some('S'),
            _ => None,
        };
        if let Some(c) = c {
            return Some(format!("\x1b{c}"));
        }
    }
    match key {
        Key::ArrowUp | Key::NumpadUp => cursor('A'),
        Key::ArrowDown | Key::NumpadDown => cursor('B'),
        Key::ArrowRight | Key::NumpadRight => cursor('C'),
        Key::ArrowLeft | Key::NumpadLeft => cursor('D'),
        Key::NumpadBegin => cursor('E'),
        Key::Home | Key::NumpadHome => cursor('H'),
        Key::End | Key::NumpadEnd => cursor('F'),
        Key::Insert | Key::NumpadInsert => tilde(2),
        Key::Delete | Key::NumpadDelete => tilde(3),
        Key::PageUp | Key::NumpadPageUp => tilde(5),
        Key::PageDown | Key::NumpadPageDown => tilde(6),
        Key::F1 => ss3('P', 1),
        Key::F2 => ss3('Q', 1),
        Key::F3 => Some(if modified { format!("\x1b[13;{m}~") } else { String::from("\x1bOR") }),
        Key::F4 => ss3('S', 1),
        Key::F5 => tilde(15),
        Key::F6 => tilde(17),
        Key::F7 => tilde(18),
        Key::F8 => tilde(19),
        Key::F9 => tilde(20),
        Key::F10 => tilde(21),
        Key::F11 => tilde(23),
        Key::F12 => tilde(24),
        Key::F13 => tilde(25),
        Key::F14 => tilde(26),
        Key::F15 | Key::Help => tilde(28),
        Key::F16 | Key::ContextMenu => tilde(29),
        Key::F17 => tilde(31),
        Key::F18 => tilde(32),
        Key::F19 => tilde(33),
        Key::F20 => tilde(34),
        Key::F21 => tilde(42),
        Key::F22 => tilde(43),
        Key::F23 => tilde(44),
        Key::F24 => tilde(45),
        Key::F25 => tilde(46),
        Key::Numpad0 => keypad('p', "0"),
        Key::Numpad1 => keypad('q', "1"),
        Key::Numpad2 => keypad('r', "2"),
        Key::Numpad3 => keypad('s', "3"),
        Key::Numpad4 => keypad('t', "4"),
        Key::Numpad5 => keypad('u', "5"),
        Key::Numpad6 => keypad('v', "6"),
        Key::Numpad7 => keypad('w', "7"),
        Key::Numpad8 => keypad('x', "8"),
        Key::Numpad9 => keypad('y', "9"),
        Key::NumpadDecimal => keypad('n', "."),
        Key::NumpadDivide => keypad('o', "/"),
        Key::NumpadMultiply => keypad('j', "*"),
        Key::NumpadSubtract => keypad('m', "-"),
        Key::NumpadAdd => keypad('k', "+"),
        Key::NumpadEnter if !keypad_application => Some(c0_key(enter, 13, mods, other)),
        Key::NumpadEnter => keypad('M', enter),
        Key::Backspace => Some(if mods.is_empty() {
            String::from(if options.backarrow_key_mode { "\x08" } else { "\x7f" })
        } else if mods == Mods::CTRL {
            String::from(if options.backarrow_key_mode { "\x7f" } else { "\x08" })
        } else if other {
            other_keys(127)
        } else {
            let byte = if mods.contains(Mods::CTRL) { "\x08" } else { "\x7f" };
            if mods.contains(Mods::ALT) { format!("\x1b{byte}") } else { byte.to_owned() }
        }),
        Key::Tab => Some(match mods {
            m if m.is_empty() => String::from("\t"),
            m if other || m.contains(Mods::SUPER) || m.contains(Mods::SHIFT | Mods::CTRL | Mods::ALT) => other_keys(9),
            m if m.contains(Mods::SHIFT) && !options.vt52 => {
                format!("{}\x1b[Z", if m.contains(Mods::ALT) { "\x1b" } else { "" })
            }
            m if m.contains(Mods::ALT) => String::from("\x1b\t"),
            _ => String::from("\t"),
        }),
        Key::Enter => Some(c0_key(enter, 13, mods, other)),
        Key::Escape => Some(c0_key("\x1b", 27, mods, other)),
        _ => None,
    }
}
