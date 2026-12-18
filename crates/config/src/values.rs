//! Field types for settings that only accept part of their type's range.

use retty_terminal::Rgb;
use serde::{Deserialize, Deserializer, Serializer};

macro_rules! ranged {
    ($($name:ident: $type:ty = $min:literal ..= $max:literal;)*) => {$(
        pub(crate) fn $name<'de, D: Deserializer<'de>>(deserializer: D) -> Result<$type, D::Error> {
            let value = <$type>::deserialize(deserializer)?;
            if ($min..=$max).contains(&value) {
                Ok(value)
            } else {
                Err(serde::de::Error::custom(format!("{value} is outside {}..={}", $min, $max)))
            }
        }
    )*};
}

ranged! {
    percent: u8 = 0 ..= 100;
    font_width: u8 = 50 ..= 150;
    font_size: u8 = 6 ..= 60;
    margin: u8 = 0 ..= 40;
    radius: u8 = 0 ..= 120;
    quality: u8 = 25 ..= 100;
    frame_skip: u8 = 1 ..= 5;
    scrollback: u32 = 0 ..= 1_000_000;
    undo_timeout: u32 = 0 ..= 300;
    tab_width: u32 = 0 ..= 200;
    seconds: u32 = 0 ..= 86_400;
}

/// A color as `#rrggbb`.
pub(crate) mod hex {
    use super::{Deserialize, Deserializer, Rgb, Serializer};

    #[allow(clippy::trivially_copy_pass_by_ref)]
    pub(crate) fn serialize<S: Serializer>(color: &Rgb, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b))
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Rgb, D::Error> {
        let text = String::deserialize(deserializer)?;
        parse(&text).ok_or_else(|| serde::de::Error::custom(format!("not a #rrggbb color: {text}")))
    }

    fn parse(text: &str) -> Option<Rgb> {
        let digits = text.strip_prefix('#').filter(|digits| digits.len() == 6 && digits.is_ascii())?;
        let channel = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).ok();
        Some(Rgb::new(channel(0)?, channel(2)?, channel(4)?))
    }
}
