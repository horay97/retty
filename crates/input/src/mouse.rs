use std::fmt::Write as _;

use retty_terminal::{MouseEncoding, MouseTracking, Terminal};

use crate::key::Mods;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum MouseAction {
    #[default]
    Press,
    Release,
    Motion,
}

/// Buttons 4 to 7 are the scroll wheel directions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    Four,
    Five,
    Six,
    Seven,
    Eight,
    Nine,
    Ten,
    Eleven,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MouseEvent {
    pub action: MouseAction,
    /// `None` for motion with no button held.
    pub button: Option<MouseButton>,
    pub mods: Mods,
    /// Position in surface pixels, from the top left of the surface.
    pub x: f32,
    pub y: f32,
}

/// Pixel sizes of the surface, its cells and its padding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SurfaceSize {
    pub width: u32,
    pub height: u32,
    pub cell_width: u32,
    pub cell_height: u32,
    pub padding: Padding,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Padding {
    pub top: u32,
    pub bottom: u32,
    pub left: u32,
    pub right: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MouseOptions {
    pub tracking: MouseTracking,
    pub encoding: MouseEncoding,
    pub size: SurfaceSize,
    /// A button is held, counting the one this event presses. Motion
    /// outside the surface is reported only while one is.
    pub any_button_pressed: bool,
}

impl MouseOptions {
    pub fn from_terminal(terminal: &Terminal, size: SurfaceSize) -> Self {
        let mouse = terminal.mouse();
        Self { tracking: mouse.tracking, encoding: mouse.encoding, size, any_button_pressed: false }
    }
}

/// Encodes mouse reports, remembering the last reported cell so that
/// motion within one cell is reported once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MouseReporter {
    last_cell: Option<(u32, u32)>,
}

impl MouseReporter {
    /// Appends the report for a mouse event, if the program asked for one.
    pub fn encode(&mut self, event: &MouseEvent, options: MouseOptions, out: &mut Vec<u8>) {
        if !should_report(event, options.tracking) {
            return;
        }
        let size = options.size;
        if event.action != MouseAction::Release && outside(event, size) {
            let motion = matches!(options.tracking, MouseTracking::Drag | MouseTracking::Motion);
            if !motion || !options.any_button_pressed {
                return;
            }
        }
        let cell = cell(event, size);
        if event.action == MouseAction::Motion
            && options.encoding != MouseEncoding::SgrPixels
            && self.last_cell == Some(cell)
        {
            return;
        }
        self.last_cell = Some(cell);

        let Some(code) = button_code(event, options) else { return };
        let (x, y) = cell;
        let final_byte = if event.action == MouseAction::Release { 'm' } else { 'M' };
        let mut s = String::new();
        match options.encoding {
            MouseEncoding::X10 => {
                if x > 222 || y > 222 {
                    return;
                }
                out.extend_from_slice(b"\x1b[M");
                out.extend([32 + code, 33 + x as u8, 33 + y as u8]);
                return;
            }
            MouseEncoding::Utf8 => {
                s.push_str("\x1b[M");
                for value in [32 + u32::from(code), x + 33, y + 33] {
                    s.push(char::from_u32(value).unwrap_or(char::REPLACEMENT_CHARACTER));
                }
            }
            MouseEncoding::Sgr => {
                let _ = write!(s, "\x1b[<{code};{};{}{final_byte}", x + 1, y + 1);
            }
            MouseEncoding::Urxvt => {
                let _ = write!(s, "\x1b[{};{};{}M", 32 + u16::from(code), x + 1, y + 1);
            }
            MouseEncoding::SgrPixels => {
                let px = (f64::from(event.x) - f64::from(size.padding.left)).round() as i32;
                let py = (f64::from(event.y) - f64::from(size.padding.top)).round() as i32;
                let _ = write!(s, "\x1b[<{code};{px};{py}{final_byte}");
            }
        }
        out.extend_from_slice(s.as_bytes());
    }
}

fn should_report(event: &MouseEvent, tracking: MouseTracking) -> bool {
    match tracking {
        MouseTracking::Off => false,
        MouseTracking::X10 => {
            event.action == MouseAction::Press
                && matches!(event.button, Some(MouseButton::Left | MouseButton::Middle | MouseButton::Right))
        }
        MouseTracking::Click => event.action != MouseAction::Motion,
        MouseTracking::Drag => event.button.is_some(),
        MouseTracking::Motion => true,
    }
}

fn button_code(event: &MouseEvent, options: MouseOptions) -> Option<u8> {
    let sgr = matches!(options.encoding, MouseEncoding::Sgr | MouseEncoding::SgrPixels);
    let mut code = match event.button {
        None => 3,
        Some(_) if event.action == MouseAction::Release && !sgr => 3,
        Some(button) => match button {
            MouseButton::Left => 0,
            MouseButton::Middle => 1,
            MouseButton::Right => 2,
            MouseButton::Four => 64,
            MouseButton::Five => 65,
            MouseButton::Six => 66,
            MouseButton::Seven => 67,
            MouseButton::Eight => 128,
            MouseButton::Nine => 129,
            MouseButton::Ten | MouseButton::Eleven => return None,
        },
    };
    if options.tracking != MouseTracking::X10 {
        code += 4 * u8::from(event.mods.contains(Mods::SHIFT))
            + 8 * u8::from(event.mods.contains(Mods::ALT))
            + 16 * u8::from(event.mods.contains(Mods::CTRL));
    }
    if event.action == MouseAction::Motion {
        code += 32;
    }
    Some(code)
}

fn outside(event: &MouseEvent, size: SurfaceSize) -> bool {
    let (x, y) = (f64::from(event.x), f64::from(event.y));
    x < 0.0 || y < 0.0 || x > f64::from(size.width) || y > f64::from(size.height)
}

fn cell(event: &MouseEvent, size: SurfaceSize) -> (u32, u32) {
    let padding = size.padding;
    let width = size.width.saturating_sub(padding.left + padding.right);
    let height = size.height.saturating_sub(padding.top + padding.bottom);
    let columns = (width / size.cell_width).max(1);
    let rows = (height / size.cell_height).max(1);
    let x = (f64::from(event.x) - f64::from(padding.left)).max(0.0);
    let y = (f64::from(event.y) - f64::from(padding.top)).max(0.0);
    let column = (x / f64::from(size.cell_width)) as u32;
    let row = (y / f64::from(size.cell_height)) as u32;
    (column.min(columns - 1), row.min(rows - 1))
}
