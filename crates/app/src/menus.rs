//! The menus: their titles and items, shared by the macOS menu bar and the
//! one drawn in the screen elsewhere.

use std::fmt::Write;
use std::ops::Range;

use retty_model::Action;

use crate::status::Palette;

/// A menu's entries: an action, or a line between groups.
pub type Entries = &'static [Option<Action>];

pub const MENUS: [(&str, Entries); 5] = [
    (
        "File",
        &[
            Some(Action::NewWindow),
            Some(Action::NewTab),
            Some(Action::CloseTab),
            Some(Action::CloseWindow),
            Some(Action::ReopenClosed),
            Some(Action::RenameTab),
        ],
    ),
    (
        "Edit",
        &[
            Some(Action::Copy),
            Some(Action::Paste),
            Some(Action::PasteSelection),
            Some(Action::SelectAll),
            None,
            Some(Action::Find),
            Some(Action::ClearScrollback),
            Some(Action::CopyLastOutput),
        ],
    ),
    ("View", &[Some(Action::Fullscreen), None, Some(Action::ZoomIn), Some(Action::ZoomOut), Some(Action::ZoomReset)]),
    (
        "Pane",
        &[
            Some(Action::SplitUp),
            Some(Action::SplitDown),
            Some(Action::SplitLeft),
            Some(Action::SplitRight),
            None,
            Some(Action::ClosePane),
            Some(Action::NextPane),
            Some(Action::PreviousPane),
        ],
    ),
    ("Help", &[Some(Action::ShowKeybindings)]),
];

/// The entries of the menu at `index` in the screen's menu bar, which also
/// holds what the macOS app menu does.
pub fn entries(index: usize) -> Vec<Option<Action>> {
    let Some((title, entries)) = MENUS.get(index) else { return Vec::new() };
    let extra: Entries = match *title {
        "File" => &[None, Some(Action::Quit)],
        "Edit" => &[None, Some(Action::Settings)],
        "View" => &[None, Some(Action::ToggleMenuBar)],
        "Help" => &[Some(Action::About)],
        _ => &[],
    };
    entries.iter().chain(extra).copied().collect()
}

/// The menu bar's line of `columns`, with the menu at `open` lit, and the
/// columns each title takes.
pub fn compose(open: Option<usize>, palette: &Palette, columns: usize) -> (Vec<u8>, Vec<Range<usize>>) {
    let mut out = String::from("\x1b[?25l\x1b[H");
    let mut spans = Vec::new();
    let mut column = 1;
    let paint = |out: &mut String, fg: retty_terminal::Rgb, bg: retty_terminal::Rgb| {
        let _ = write!(out, "\x1b[0;38;2;{};{};{};48;2;{};{};{}m", fg.r, fg.g, fg.b, bg.r, bg.g, bg.b);
    };
    paint(&mut out, palette.body, palette.base);
    out.push_str(&" ".repeat(columns));
    out.push_str("\x1b[H ");
    for (index, (title, _)) in MENUS.iter().enumerate() {
        let width = title.chars().count() + 2;
        if column + width > columns {
            break;
        }
        if open == Some(index) {
            paint(&mut out, palette.dark, palette.bright);
        } else {
            paint(&mut out, palette.body, palette.base);
        }
        let _ = write!(out, " {title} ");
        spans.push(column..column + width);
        column += width;
    }
    (out.into_bytes(), spans)
}
