//! The status bar: the tabs, the mode, a prompt and the clock in one line
//! of the terminal's font, written as escape sequences for a one-line
//! terminal to draw.

pub mod classic;

use std::fmt::Write;
use std::ops::Range;

use retty_config::{StatusBar, TabStyle, TabTitle};
use retty_terminal::Rgb;

/// The least width of a tab, in columns.
const TAB_MINIMUM: usize = 12;

/// The bar's colors, from the color scheme or neutral greys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub base: Rgb,
    pub border: Rgb,
    pub hover: Rgb,
    pub danger: Rgb,
    pub danger_hover: Rgb,
    pub body: Rgb,
    pub bright: Rgb,
    pub dark: Rgb,
    pub accent: Rgb,
    pub flag: Rgb,
    pub activity: Rgb,
    pub last: Rgb,
    pub flag_dim: Rgb,
    pub segment_dark: Rgb,
    pub segment_lit: Rgb,
}

impl Palette {
    pub const NEUTRAL: Self = Self {
        base: Rgb::new(0x1c, 0x1c, 0x1c),
        border: Rgb::new(0x3a, 0x3a, 0x3a),
        hover: Rgb::new(0x62, 0x62, 0x62),
        danger: Rgb::new(0xff, 0x55, 0x55),
        danger_hover: Rgb::new(0x5a, 0x17, 0x17),
        body: Rgb::new(0xbc, 0xbc, 0xbc),
        bright: Rgb::new(0xee, 0xee, 0xee),
        dark: Rgb::new(0x12, 0x12, 0x12),
        accent: Rgb::new(0xaf, 0x87, 0x5f),
        flag: Rgb::new(0x00, 0xff, 0xd7),
        activity: Rgb::new(0x12, 0x6b, 0x5d),
        last: Rgb::new(0x2d, 0x2d, 0x2d),
        flag_dim: Rgb::new(0x80, 0x80, 0x80),
        segment_dark: Rgb::new(0x62, 0x62, 0x62),
        segment_lit: Rgb::new(0x8a, 0x8a, 0x8a),
    };

    pub fn of_scheme(text: Rgb, background: Rgb, red: Rgb, yellow: Rgb, cyan: Rgb) -> Self {
        let mix = |from: Rgb, to: Rgb, amount: f32| {
            let channel = |from: u8, to: u8| (f32::from(to) + (f32::from(from) - f32::from(to)) * amount).round() as u8;
            Rgb::new(channel(from.r, to.r), channel(from.g, to.g), channel(from.b, to.b))
        };
        let text_at = |amount| mix(text, background, amount);
        Self {
            base: background,
            border: text_at(0.2),
            hover: text_at(0.3),
            danger: red,
            danger_hover: mix(red, background, 0.3),
            body: text_at(0.75),
            bright: text,
            dark: background,
            accent: yellow,
            flag: cyan,
            activity: mix(cyan, background, 0.35),
            last: text_at(0.08),
            flag_dim: text_at(0.5),
            segment_dark: text_at(0.65),
            segment_lit: text_at(0.85),
        }
    }
}

/// A tab as the bar shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tab {
    pub title: String,
    pub current: bool,
    /// Its programs wrote since it was last shown.
    pub activity: bool,
    /// The tab selected before the current one.
    pub last: bool,
}

/// A line being edited in the bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    pub label: String,
    pub text: String,
    /// The cursor, in characters.
    pub cursor: usize,
    /// Where the selection starts, in characters; it runs to the cursor.
    pub anchor: Option<usize>,
    /// Shown at the right end, such as a search's mode and match count.
    pub note: String,
}

impl Prompt {
    /// The selected characters, when any are.
    pub fn selection(&self) -> Option<Range<usize>> {
        let anchor = self.anchor?;
        let range = anchor.min(self.cursor)..anchor.max(self.cursor);
        (!range.is_empty()).then_some(range)
    }
}

/// What the bar shows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Content {
    pub tabs: Vec<Tab>,
    /// A chip such as `RESIZE`.
    pub mode: Option<&'static str>,
    pub prompt: Option<Prompt>,
    pub date: Option<String>,
    pub time: Option<String>,
}

/// One cell's worth of styling.
#[derive(Clone, Copy)]
struct Style {
    fg: Rgb,
    bg: Rgb,
    underline: Option<Rgb>,
}

struct Line {
    out: String,
    columns: usize,
    used: usize,
}

impl Line {
    /// Writes as much of `text` as fits, leaving out the controls the
    /// terminal would not show.
    fn put(&mut self, text: &str, style: Style) {
        let room = self.columns - self.used;
        let (mut shown, mut width) = (String::new(), 0);
        for c in text.chars() {
            let Some(size) = char_width(c) else { continue };
            if width + size > room {
                break;
            }
            if size > 0 || self.used + width > 0 {
                shown.push(c);
                width += size;
            }
        }
        self.write(&shown, width, style);
    }

    fn write(&mut self, text: &str, width: usize, style: Style) {
        if text.is_empty() {
            return;
        }
        self.used += width;
        let (fg, bg) = (style.fg, style.bg);
        let _ = write!(self.out, "\x1b[0;38;2;{};{};{};48;2;{};{};{}", fg.r, fg.g, fg.b, bg.r, bg.g, bg.b);
        if let Some(color) = style.underline {
            let _ = write!(self.out, ";4;58;2;{};{};{}", color.r, color.g, color.b);
        }
        self.out.push('m');
        self.out.push_str(text);
    }

    fn fill(&mut self, until: usize, bg: Rgb, fg: Rgb) {
        let gap = until.saturating_sub(self.used);
        self.put(&" ".repeat(gap), Style { fg, bg, underline: None });
    }
}

/// The columns `c` takes in the bar's terminal, `None` for a control.
fn char_width(c: char) -> Option<usize> {
    retty_terminal::unicode::char_width(c).map(usize::from)
}

fn width(text: &str) -> usize {
    text.chars().filter_map(char_width).sum()
}

/// `text` cut to `width` columns, ending in an ellipsis when cut.
fn elide(text: &str, width: usize) -> String {
    if self::width(text) <= width {
        return text.to_owned();
    }
    if width == 0 {
        return String::new();
    }
    let (mut cut, mut used) = (String::new(), 0);
    for c in text.chars() {
        let size = char_width(c).unwrap_or(0);
        if used + size > width - 1 {
            break;
        }
        used += size;
        cut.push(c);
    }
    cut.push('…');
    cut
}

/// The columns each character of the prompt's text takes, the one under
/// the cursor at least one.
fn widths(prompt: &Prompt) -> Vec<usize> {
    let cursor = prompt.cursor.min(prompt.text.chars().count());
    let size = |(index, c)| char_width(c).unwrap_or(0).max(usize::from(index == cursor));
    prompt.text.chars().enumerate().map(size).collect()
}

/// The last part of a path-like title.
fn last_part(title: &str) -> &str {
    let trimmed = title.trim_end_matches('/');
    match trimmed.rsplit('/').next() {
        Some(part) if !part.is_empty() => part,
        _ => title,
    }
}

/// A composed bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Composed {
    /// Escape sequences that draw the line from the top left corner of a
    /// one-line terminal.
    pub bytes: Vec<u8>,
    /// The columns of each tab shown, with the tab's index.
    pub tabs: Vec<(Range<usize>, usize)>,
    /// The columns the chips take at the right end.
    pub chips: usize,
    /// Where the prompt's text is shown, while a prompt is.
    pub prompt: Option<PromptText>,
}

/// Where a prompt's text sits in the bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PromptText {
    /// The column of the first character shown.
    pub column: usize,
    /// The index of the first character shown, past those scrolled away.
    pub first: usize,
}

impl PromptText {
    /// The character of `prompt` a click on `column` puts the cursor
    /// before, past the text's end when the click is; `None` left of the text.
    pub fn index(self, prompt: &Prompt, column: usize) -> Option<usize> {
        let mut offset = column.checked_sub(self.column)?;
        let widths = widths(prompt);
        for (index, &width) in widths.iter().enumerate().skip(self.first) {
            if offset < width {
                return Some(index);
            }
            offset -= width;
        }
        Some(widths.len().max(self.first) + offset)
    }

    /// The column the cursor of `prompt` is shown at.
    pub fn cursor(self, prompt: &Prompt) -> usize {
        let cursor = prompt.cursor.min(prompt.text.chars().count());
        self.column + widths(prompt).iter().take(cursor).skip(self.first).sum::<usize>()
    }
}

/// The bar's line of `columns` columns.
pub fn compose(content: &Content, settings: &StatusBar, palette: &Palette, columns: usize) -> Composed {
    let mut line = Line { out: String::from("\x1b[?25l\x1b[H"), columns, used: 0 };
    let chip_width = |text: &str| width(text) + 2;
    let mode = content.mode.map_or(0, chip_width);
    let time = content.time.as_deref().map(chip_width).filter(|width| columns >= TAB_MINIMUM + mode + width);
    let time_width = time.unwrap_or(0);
    let date =
        content.date.as_deref().map(chip_width).filter(|width| columns >= TAB_MINIMUM + mode + time_width + width);
    let strip = columns.saturating_sub(mode + time_width + date.unwrap_or(0));
    let (tabs, prompt) = match &content.prompt {
        Some(prompt) => (Vec::new(), Some(draw_prompt(&mut line, prompt, palette, strip))),
        None => (draw_tabs(&mut line, &content.tabs, settings, palette, strip), None),
    };
    line.fill(strip, palette.base, palette.body);
    let chip = |line: &mut Line, text: &str, bg: Rgb| {
        line.put(&format!(" {text} "), Style { fg: palette.dark, bg, underline: None });
    };
    if let Some(text) = content.mode {
        chip(&mut line, text, palette.flag);
    }
    if let (Some(text), Some(_)) = (&content.date, date) {
        chip(&mut line, text, palette.segment_dark);
    }
    if let (Some(text), Some(_)) = (&content.time, time) {
        chip(&mut line, text, palette.segment_lit);
    }
    line.fill(columns, palette.base, palette.body);
    Composed { bytes: line.out.into_bytes(), tabs, chips: columns - strip, prompt }
}

fn draw_prompt(line: &mut Line, prompt: &Prompt, palette: &Palette, width: usize) -> PromptText {
    let style = Style { fg: palette.dark, bg: palette.flag, underline: None };
    let marked = Style { fg: palette.flag, bg: palette.dark, underline: None };
    let start = line.used;
    let note = if prompt.note.is_empty() { String::new() } else { format!(" {} ", elide(&prompt.note, width / 2)) };
    let end = start + width.saturating_sub(self::width(&note));
    line.put(&format!(" ({}) ", prompt.label), style);
    let room = end.saturating_sub(line.used + 1).max(1);
    let chars: Vec<char> = prompt.text.chars().collect();
    let cursor = prompt.cursor.min(chars.len());
    let widths = widths(prompt);
    let under = widths.get(cursor).copied().unwrap_or(1);
    let (mut first, mut before) = (cursor, 0);
    while first > 0 && before + widths[first - 1] + under <= room {
        first -= 1;
        before += widths[first];
    }
    let shown = PromptText { column: line.used, first };
    let selection = prompt.selection().unwrap_or_default();
    let put = |line: &mut Line, index: usize, char: char| {
        line.put(&char.to_string(), if selection.contains(&index) { marked } else { style });
    };
    for (index, &char) in chars.iter().enumerate().take(cursor).skip(first) {
        put(line, index, char);
    }
    let shown_under = chars.get(cursor).copied().filter(|&c| char_width(c).is_some_and(|size| size > 0));
    line.put(&shown_under.unwrap_or(' ').to_string(), marked);
    let rest: usize = widths.iter().skip(cursor + 1).sum();
    let fits = end.saturating_sub(line.used);
    let limit = if rest > fits { fits.saturating_sub(1) } else { rest };
    let mut after = 0;
    for (index, &char) in chars.iter().enumerate().skip(cursor + 1) {
        if after + widths[index] > limit {
            break;
        }
        after += widths[index];
        put(line, index, char);
    }
    if rest > fits && fits > 0 {
        line.put("…", style);
    }
    line.fill(end, palette.flag, palette.dark);
    line.put(&note, style);
    line.fill(start + width, palette.flag, palette.dark);
    shown
}

fn draw_tabs(
    line: &mut Line,
    tabs: &[Tab],
    settings: &StatusBar,
    palette: &Palette,
    width: usize,
) -> Vec<(Range<usize>, usize)> {
    let count = tabs.len();
    let mut spans = Vec::new();
    if count == 0 || width == 0 {
        return spans;
    }
    let visible = count.min((width / TAB_MINIMUM).max(1));
    let current = tabs.iter().position(|tab| tab.current).unwrap_or(0);
    let first = current.saturating_sub(visible / 2).min(count - visible);
    let share = width / visible;
    let budget = if settings.tab_max_width > 0 { share.min(settings.tab_max_width as usize) } else { share };
    let style = settings.active_tab;
    for (index, tab) in tabs.iter().enumerate().skip(first).take(visible) {
        let flag = if tab.current {
            Some('*')
        } else if !settings.tab_flags {
            None
        } else if tab.activity {
            Some('#')
        } else if tab.last {
            Some('-')
        } else {
            None
        };
        let filled = matches!(style, TabStyle::Filled | TabStyle::Inverted);
        let inverted = tab.current && style == TabStyle::Inverted;
        let strong = filled && !inverted && matches!(flag, Some('*' | '#'));
        let lit = tab.current || strong;
        let bg = match flag {
            Some(_) if !filled => palette.base,
            None => palette.base,
            Some('*') if inverted => palette.flag,
            Some('*') => palette.hover,
            Some('#') => palette.activity,
            Some(_) => palette.last,
        };
        let underline = (style == TabStyle::Underline).then_some(flag).flatten().map(|flag| match flag {
            '*' => palette.accent,
            '#' => palette.flag,
            _ => palette.border,
        });
        let number = if settings.tab_numbers { format!("{}", index + 1) } else { String::new() };
        let mark = (style == TabStyle::Bold && settings.tab_flags).then_some(flag).flatten();
        let title = match settings.tab_title {
            TabTitle::Full => tab.title.as_str(),
            TabTitle::LastPart => last_part(&tab.title),
        };
        let fixed = 2 + if number.is_empty() { 0 } else { number.len() + 1 } + usize::from(mark.is_some());
        let title = elide(title, budget.saturating_sub(fixed));
        let plain = Style { fg: palette.body, bg, underline };
        let color = |fg: Rgb| Style { fg: if inverted { palette.dark } else { fg }, ..plain };
        let start = line.used;
        line.put(" ", plain);
        if !number.is_empty() {
            line.put(&number, color(if strong { palette.bright } else { palette.accent }));
            line.put(":", color(if lit { palette.body } else { palette.border }));
        }
        line.put(&title, color(if lit { palette.bright } else { palette.body }));
        if let Some(mark) = mark {
            line.put(&mark.to_string(), color(if mark == '-' { palette.flag_dim } else { palette.flag }));
        }
        line.put(" ", plain);
        spans.push((start..line.used, index));
    }
    spans
}
