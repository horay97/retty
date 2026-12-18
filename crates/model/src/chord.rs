use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A key with modifiers held, as a shortcut is written: `Ctrl+Shift+T`,
/// `Super+Up` or `Alt+1`. `Super` is the Command key on macOS; `Cmd`,
/// `Meta`, `Option` and `Control` are read as their equivalents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Chord {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub super_key: bool,
    pub key: ChordKey,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ChordKey {
    /// The character the key types without modifiers, lowercase.
    Char(char),
    Named(NamedKey),
    /// A function key, F1 to F35.
    Function(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NamedKey {
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Home,
    End,
    Insert,
    Delete,
    Backspace,
    Tab,
    Enter,
    Escape,
    Space,
}

const NAMES: [(NamedKey, &str); 15] = [
    (NamedKey::Up, "Up"),
    (NamedKey::Down, "Down"),
    (NamedKey::Left, "Left"),
    (NamedKey::Right, "Right"),
    (NamedKey::PageUp, "PageUp"),
    (NamedKey::PageDown, "PageDown"),
    (NamedKey::Home, "Home"),
    (NamedKey::End, "End"),
    (NamedKey::Insert, "Insert"),
    (NamedKey::Delete, "Delete"),
    (NamedKey::Backspace, "Backspace"),
    (NamedKey::Tab, "Tab"),
    (NamedKey::Enter, "Enter"),
    (NamedKey::Escape, "Escape"),
    (NamedKey::Space, "Space"),
];

impl Chord {
    pub fn new(key: ChordKey) -> Self {
        Self { ctrl: false, alt: false, shift: false, super_key: false, key }
    }
}

impl FromStr for Chord {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let (mods, key) = match text.strip_suffix("++") {
            Some(mods) => (mods, "+"),
            None if text.trim() == "+" => ("", "+"),
            None => text.rsplit_once('+').unwrap_or(("", text)),
        };
        let key = key.trim();
        let key = if let Some((named, _)) = NAMES.iter().find(|(_, name)| name.eq_ignore_ascii_case(key)) {
            ChordKey::Named(*named)
        } else if key.eq_ignore_ascii_case("return") {
            ChordKey::Named(NamedKey::Enter)
        } else if key.eq_ignore_ascii_case("esc") {
            ChordKey::Named(NamedKey::Escape)
        } else if key.eq_ignore_ascii_case("ins") {
            ChordKey::Named(NamedKey::Insert)
        } else if let Some(number) = key.strip_prefix(['F', 'f']).and_then(|n| n.parse::<u8>().ok())
            && (1..=35).contains(&number)
        {
            ChordKey::Function(number)
        } else {
            let mut chars = key.chars();
            match (chars.next(), chars.next()) {
                (Some(char), None) if !char.is_control() && !char.is_whitespace() => {
                    ChordKey::Char(char.to_lowercase().next().unwrap_or(char))
                }
                _ => return Err(format!("not a key: {key:?}")),
            }
        };
        let mut chord = Self::new(key);
        for modifier in mods.split('+').map(str::trim).filter(|modifier| !modifier.is_empty()) {
            let held = match modifier.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => &mut chord.ctrl,
                "alt" | "option" | "opt" => &mut chord.alt,
                "shift" => &mut chord.shift,
                "super" | "cmd" | "command" | "meta" => &mut chord.super_key,
                _ => return Err(format!("not a modifier: {modifier:?}")),
            };
            *held = true;
        }
        Ok(chord)
    }
}

impl fmt::Display for Chord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (held, name) in [(self.ctrl, "Ctrl"), (self.alt, "Alt"), (self.shift, "Shift"), (self.super_key, "Super")] {
            if held {
                write!(f, "{name}+")?;
            }
        }
        match self.key {
            ChordKey::Char(char) => {
                let mut upper = char.to_uppercase();
                match (upper.next(), upper.next()) {
                    (Some(shown), None) if shown.to_lowercase().eq([char]) => write!(f, "{shown}"),
                    _ => write!(f, "{char}"),
                }
            }
            ChordKey::Named(named) => {
                let name = NAMES.iter().find(|(key, _)| *key == named).map_or("", |(_, name)| name);
                f.write_str(name)
            }
            ChordKey::Function(number) => write!(f, "F{number}"),
        }
    }
}

impl Serialize for Chord {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Chord {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer)?.parse().map_err(serde::de::Error::custom)
    }
}
