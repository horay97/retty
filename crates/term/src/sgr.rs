use retty_vt::Params;

use crate::cell::{Color, Flags, Underline};
use crate::intern::{Extra, Interner};
use crate::screen::Pen;

/// Applies SGR parameters to `pen`.
pub(crate) fn apply(pen: &mut Pen, params: &Params, extras: &mut Interner<Extra>) {
    let mut extra_changed = false;
    let mut i = 0;
    while i < params.len() {
        let group = params.group(i);
        let p = group[0];
        if matches!(p, 38 | 48 | 58) {
            let (color, used) = extended_color(params, i);
            i += used;
            if let Some(color) = color {
                match p {
                    38 => pen.fg = color,
                    48 => pen.bg = color,
                    _ => {
                        pen.underline_color = Some(color);
                        extra_changed = true;
                    }
                }
            }
            i += 1;
            continue;
        }
        match p {
            0 => {
                let had_extra = pen.underline_color.is_some();
                pen.reset_style(extras);
                extra_changed |= had_extra;
            }
            1 => pen.flags.insert(Flags::BOLD),
            2 => pen.flags.insert(Flags::FAINT),
            3 => pen.flags.insert(Flags::ITALIC),
            4 => match group {
                [_] => pen.flags.set_underline(Underline::Single),
                [_, style] => pen.flags.set_underline(Underline::from_sgr(*style).unwrap_or(Underline::Single)),
                _ => {}
            },
            5 | 6 => pen.flags.insert(Flags::BLINK),
            7 => pen.flags.insert(Flags::INVERSE),
            8 => pen.flags.insert(Flags::INVISIBLE),
            9 => pen.flags.insert(Flags::STRIKE),
            21 => pen.flags.set_underline(Underline::Double),
            22 => pen.flags.remove(Flags::BOLD | Flags::FAINT),
            23 => pen.flags.remove(Flags::ITALIC),
            24 => pen.flags.set_underline(Underline::None),
            25 => pen.flags.remove(Flags::BLINK),
            27 => pen.flags.remove(Flags::INVERSE),
            28 => pen.flags.remove(Flags::INVISIBLE),
            29 => pen.flags.remove(Flags::STRIKE),
            30..=37 => pen.fg = Color::Named((p - 30) as u8),
            39 => pen.fg = Color::Default,
            40..=47 => pen.bg = Color::Named((p - 40) as u8),
            49 => pen.bg = Color::Default,
            53 => pen.flags.insert(Flags::OVERLINE),
            55 => pen.flags.remove(Flags::OVERLINE),
            59 => {
                extra_changed |= pen.underline_color.take().is_some();
            }
            90..=97 => pen.fg = Color::Named((p - 90 + 8) as u8),
            100..=107 => pen.bg = Color::Named((p - 100 + 8) as u8),
            _ => {}
        }
        i += 1;
    }
    if extra_changed {
        pen.update_extra(extras);
    }
}

/// Parses the color after SGR 38, 48 or 58 at group `i`, in either the
/// `;`-separated or the `:`-separated form. Returns the color and how many
/// following groups it used.
fn extended_color(params: &Params, i: usize) -> (Option<Color>, usize) {
    let group = params.group(i);
    if group.len() > 1 {
        let color = match group {
            [_, 2, r, g, b] | [_, 2, _, r, g, b] => rgb(*r, *g, *b),
            [_, 5, index] => indexed(*index),
            _ => None,
        };
        return (color, 0);
    }
    let rest = params.len() - i - 1;
    match params.get(i + 1) {
        2 if rest >= 4 => (rgb(params.get(i + 2), params.get(i + 3), params.get(i + 4)), 4),
        5 if rest >= 2 => (indexed(params.get(i + 2)), 2),
        _ => (None, 0),
    }
}

/// A component above 255 leaves the color unchanged, as in xterm.
fn rgb(r: u16, g: u16, b: u16) -> Option<Color> {
    Some(Color::Rgb(r.try_into().ok()?, g.try_into().ok()?, b.try_into().ok()?))
}

fn indexed(index: u16) -> Option<Color> {
    Some(Color::Indexed(index.try_into().ok()?))
}
