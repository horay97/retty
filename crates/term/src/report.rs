use std::fmt::Write;

use retty_vt::Params;

use crate::cell::{Color, Flags, Underline};
use crate::modes::{ModeState, Modes};
use crate::screen::Protection;
use crate::terminal::{CursorShape, Terminal};

/// XTGETTCAP answers for what goes beyond the xterm-256color terminfo
/// entry that TERM names. A `None` value is a boolean capability.
const CAPABILITIES: &[(&str, Option<&str>)] = &[
    ("TN", Some("xterm-256color")),
    ("am", None),
    ("Co", Some("256")),
    ("colors", Some("256")),
    ("RGB", Some("8")),
    ("Tc", None),
    ("Su", None),
    ("Smulx", Some("\\E[4:%p1%dm")),
    ("Setulc", Some("\\E[58:2::%p1%{65536}%/%d:%p1%{256}%/%{255}%&%d:%p1%{255}%&%d%;m")),
    ("setrgbf", Some("\\E[38:2:%p1%d:%p2%d:%p3%dm")),
    ("setrgbb", Some("\\E[48:2:%p1%d:%p2%d:%p3%dm")),
    ("Ss", Some("\\E[%p1%d q")),
    ("Se", Some("\x1b[0 q")),
    ("Ms", Some("\\E]52;%p1%s;%p2%s\\007")),
    ("Sync", Some("\\E[?2026%?%p1%{1}%-%tl%eh%;")),
];

bitflags::bitflags! {
    /// The XTCHECKSUM bits, as xterm's code reads them.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
    pub(crate) struct Checksum: u8 {
        const POSITIVE = 1 << 0;
        const NO_ATTRIBUTES = 1 << 1;
        const NO_TRIM = 1 << 2;
        const UNDRAWN = 1 << 3;
        const FULL = 1 << 4;
    }
}

fn attributes(flags: Flags) -> u16 {
    [
        (Flags::PROTECTED, 0x04),
        (Flags::INVISIBLE, 0x08),
        (Flags::INVERSE, 0x20),
        (Flags::BLINK, 0x40),
        (Flags::BOLD, 0x80),
    ]
    .into_iter()
    .filter(|(flag, _)| flags.contains(*flag))
    .map(|(_, value)| value)
    .sum::<u16>()
        + if flags.underline() == Underline::None { 0 } else { 0x10 }
}

/// Attributes xterm does not add but that keep a space from being trimmed.
fn extended(flags: Flags) -> bool {
    flags.intersects(Flags::FAINT | Flags::ITALIC | Flags::STRIKE) || flags.underline() == Underline::Double
}

fn hex_encode(text: &[u8]) -> String {
    text.iter().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02X}");
        out
    })
}

fn hex_decode(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok()).collect()
}

fn sgr_color(code: u8, color: Color) -> String {
    match color {
        Color::Default => String::new(),
        Color::Named(index) if index < 8 => format!(";{}", code - 8 + index),
        Color::Named(index) => format!(";{}", code + 52 + index - 8),
        Color::Indexed(index) => format!(";{code}:5:{index}"),
        Color::Rgb(r, g, b) => format!(";{code}:2::{r}:{g}:{b}"),
    }
}

impl Terminal {
    pub(crate) fn report_primary_attributes(&mut self) {
        if self.modes.contains(Modes::ANSI) {
            self.reply(b"\x1b[?62;1;4c");
        } else {
            self.reply(b"\x1b/Z");
        }
    }

    pub(crate) fn report_cursor_position(&mut self, extended: bool) {
        let screen = self.screen();
        let mut y = screen.cursor.y + 1;
        let mut x = screen.cursor.x + 1;
        if self.modes.contains(Modes::ORIGIN) {
            y = y.saturating_sub(self.margins.top).max(1);
            x = x.saturating_sub(self.margins.left).max(1);
        }
        let reply = if extended { format!("\x1b[?{y};{x};1R") } else { format!("\x1b[{y};{x}R") };
        self.reply(reply);
    }

    /// The host's light or dark appearance, reported under mode 2031.
    pub fn set_dark_theme(&mut self, dark: bool) {
        if self.dark_theme != dark {
            self.dark_theme = dark;
            if self.modes.contains(Modes::COLOR_SCHEME_REPORTS) {
                self.reply(if dark { "\x1b[?997;1n" } else { "\x1b[?997;2n" });
            }
        }
    }

    /// Whether the terminal can be seen, reported under mode 2033.
    pub fn set_visible(&mut self, visible: bool) {
        if self.visible != visible {
            self.visible = visible;
            if self.modes.contains(Modes::VISIBILITY_REPORTS) {
                self.report_visibility();
            }
        }
    }

    pub(crate) fn report_visibility(&mut self) {
        self.reply(if self.visible { "\x1b[?999;1n" } else { "\x1b[?999;2n" });
    }

    pub(crate) fn report_size_in_band(&mut self) {
        let (width, height) = self.cell_pixels;
        let (lines, columns) = (self.lines(), self.columns());
        self.reply(format!("\x1b[48;{lines};{columns};{};{}t", height as usize * lines, width as usize * columns));
    }

    pub(crate) fn report_mode(&mut self, params: &Params, private: bool) {
        if params.is_empty() || params.len() != 1 || params.first_wide() > 0xffff_ffff {
            return;
        }
        let mode = params.first_wide();
        let state = match u16::try_from(mode) {
            Ok(mode) if private => self.set_dec_mode(mode, None),
            Ok(mode) => self.set_ansi_mode(mode, None),
            Err(_) => ModeState::NotRecognized,
        };
        let marker = if private { "?" } else { "" };
        self.reply(format!("\x1b[{marker}{mode};{}$y", state as u8));
    }

    pub(crate) fn report_capabilities(&mut self, request: &str) {
        let mut reply = String::new();
        for hex_name in request.split(';') {
            let Some(name) = hex_decode(hex_name).and_then(|bytes| String::from_utf8(bytes).ok()) else { break };
            let hex_name = hex_name.to_ascii_uppercase();
            let found = CAPABILITIES.iter().find(|(n, _)| *n == name);
            match found {
                Some((_, value)) => {
                    let _ = write!(reply, "\x1bP1+r{hex_name}");
                    if let Some(value) = value {
                        let _ = write!(reply, "={}", hex_encode(value.as_bytes()));
                    }
                    reply.push_str("\x1b\\");
                }
                None => {
                    let _ = write!(reply, "\x1bP0+r{hex_name}\x1b\\");
                }
            }
        }
        self.reply(reply);
    }

    pub(crate) fn report_setting(&mut self, request: &str) {
        let setting = match request {
            "m" => {
                let pen = &self.screen().cursor.pen;
                let mut setting = String::from("0");
                let flags = pen.flags;
                for (flag, code) in [(Flags::BOLD, ";1"), (Flags::FAINT, ";2"), (Flags::ITALIC, ";3")] {
                    if flags.contains(flag) {
                        setting.push_str(code);
                    }
                }
                match flags.underline() {
                    Underline::None => {}
                    Underline::Single => setting.push_str(";4"),
                    style => {
                        let _ = write!(setting, ";4:{}", style as u8);
                    }
                }
                for (flag, code) in [
                    (Flags::BLINK, ";5"),
                    (Flags::INVERSE, ";7"),
                    (Flags::INVISIBLE, ";8"),
                    (Flags::STRIKE, ";9"),
                    (Flags::OVERLINE, ";53"),
                ] {
                    if flags.contains(flag) {
                        setting.push_str(code);
                    }
                }
                setting.push_str(&sgr_color(38, pen.fg));
                setting.push_str(&sgr_color(48, pen.bg));
                if let Some(color) = pen.underline_color {
                    setting.push_str(&sgr_color(58, color));
                }
                setting.push('m');
                Some(setting)
            }
            "\"q" => {
                let screen = self.screen();
                let protected =
                    screen.protection == Protection::Dec && screen.cursor.pen.flags.contains(Flags::PROTECTED);
                Some(format!("{}\"q", u8::from(protected)))
            }
            "r" => Some(format!("{};{}r", self.margins.top + 1, self.margins.bottom + 1)),
            "s" if self.modes.contains(Modes::LEFT_RIGHT_MARGINS) => {
                Some(format!("{};{}s", self.margins.left + 1, self.margins.right + 1))
            }
            " q" => {
                let style = self.cursor_style;
                let shape = style.shape.unwrap_or_default();
                let steady = match shape {
                    CursorShape::Block => 2,
                    CursorShape::Underline => 4,
                    CursorShape::Bar => 6,
                };
                let value = match style.blink {
                    None if style.shape.is_none_or(|s| s == CursorShape::Block) => 0,
                    None => steady - 1,
                    Some(blink) => steady - u8::from(blink),
                };
                Some(format!("{value} q"))
            }
            _ => None,
        };
        let reply = match setting {
            Some(setting) => format!("\x1bP1$r{setting}\x1b\\"),
            None => String::from("\x1bP0$r\x1b\\"),
        };
        self.reply(reply);
    }

    /// DECRQCRA: xterm's checksum of a rectangle of the screen, in the
    /// variant XTCHECKSUM selected.
    pub(crate) fn report_checksum(&mut self, params: &Params) {
        if params.len() > 6 {
            return;
        }
        let (lines, columns) = (self.lines(), self.columns());
        let origin = self.modes.contains(Modes::ORIGIN);
        let (top_margin, left_margin) = if origin { (self.margins.top, self.margins.left) } else { (0, 0) };
        let limit = |i: usize, default: usize, margin: usize, max: usize| {
            let value = usize::from(params.get(i));
            (if value == 0 { default } else { value } + margin).clamp(1, max)
        };
        let top = limit(2, 1, top_margin, lines);
        let left = limit(3, 1, left_margin, columns);
        let bottom = limit(4, lines, top_margin, lines);
        let right = limit(5, columns, left_margin, columns);
        let sum = if top > bottom || left > right { 0 } else { self.checksum(top - 1..bottom, left - 1..right) };
        let id = params.get(0);
        self.reply(format!("\x1bP{id}!~{sum:04X}\x1b\\"));
    }

    fn checksum(&self, rows: std::ops::Range<usize>, columns: std::ops::Range<usize>) -> u16 {
        let flags = self.checksum;
        let screen = self.screen();
        let mut sum: u16 = 0;
        let mut first = true;
        let mut text = String::new();
        for y in rows {
            let row = screen.grid.row(y);
            for x in columns.clone() {
                let cell = row.cell(x);
                let mut value = if cell.is_spacer() {
                    if flags.contains(Checksum::FULL) {
                        continue;
                    }
                    0x1b
                } else if !cell.is_written() {
                    if !flags.intersects(Checksum::NO_TRIM | Checksum::UNDRAWN) {
                        continue;
                    }
                    0x20
                } else {
                    text.clear();
                    self.push_content(cell.content, &mut text);
                    let base = text.chars().next().map_or(0, u32::from);
                    if flags.contains(Checksum::FULL) {
                        base as u16
                    } else {
                        match base {
                            0x7f | 0xff => 0,
                            0x20..=0x7e | 0x80..=0x9f | 0xa1..=0xfe => (base & 0x7f) as u16,
                            _ => 0x1b,
                        }
                    }
                };
                if !flags.contains(Checksum::NO_ATTRIBUTES) {
                    value = value.wrapping_add(attributes(cell.flags));
                }
                if flags.contains(Checksum::NO_TRIM) {
                    sum = sum.wrapping_add(value);
                    if !flags.contains(Checksum::FULL) && cell.content.grapheme_id().is_some() {
                        for c in text.chars().skip(1) {
                            sum = sum.wrapping_add(u32::from(c) as u16);
                        }
                    }
                } else if first || value != 0x20 || extended(cell.flags) {
                    sum = sum.wrapping_add(value);
                }
                first = flags.contains(Checksum::NO_TRIM);
            }
            if !flags.contains(Checksum::NO_TRIM) {
                first = false;
            }
        }
        if flags.contains(Checksum::POSITIVE) { sum } else { sum.wrapping_neg() }
    }
}
