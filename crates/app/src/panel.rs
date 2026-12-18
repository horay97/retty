//! Boxes drawn inside the screen over the panes: menus, the keybindings
//! help, About, confirmations and the settings problems. Each is laid out
//! as rectangles to fill and blocks of text, each block written as escape
//! sequences for a small terminal.

use std::fmt::Write;

use retty_terminal::Rgb;

use crate::status::Palette;

/// A row of a panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    Heading(String),
    /// Something to choose, with its key on the right.
    Item {
        label: String,
        hint: String,
        enabled: bool,
    },
    /// A key and what it does.
    Binding {
        key: String,
        desc: String,
    },
    Text(String),
    Separator,
}

impl Row {
    pub fn item(label: impl Into<String>, hint: impl Into<String>) -> Self {
        Self::Item { label: label.into(), hint: hint.into(), enabled: true }
    }

    pub fn binding(key: impl Into<String>, desc: impl Into<String>) -> Self {
        Self::Binding { key: key.into(), desc: desc.into() }
    }

    pub fn selectable(&self) -> bool {
        matches!(self, Self::Item { enabled: true, .. })
    }
}

/// The font's cell and the width of a hairline, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Metrics {
    pub cell: (u32, u32),
    pub line: u32,
    /// Device pixels per logical pixel.
    pub scale: f32,
}

/// Something in a panel that reacts to the pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Row(usize),
    Link(usize),
    Close,
    Cancel,
    Confirm,
}

/// Text drawn on a terminal of `size` lines and columns whose top left
/// corner is at `origin`, showing only what falls in `clip`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub origin: (u32, u32),
    pub size: (usize, usize),
    pub clip: [u32; 4],
    pub bytes: Vec<u8>,
}

/// A laid out panel, in pixels of the screen.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Scene {
    pub rect: [u32; 4],
    /// Rectangles filled in RGBA, in order, under the text.
    pub fills: Vec<([u32; 4], [u8; 4])>,
    pub blocks: Vec<Block>,
    /// Where the logo goes.
    pub logo: Option<[u32; 4]>,
    pub targets: Vec<(Target, [u32; 4])>,
}

impl Scene {
    pub fn target_at(&self, x: u32, y: u32) -> Option<Target> {
        self.targets.iter().find(|(_, rect)| contains(*rect, x, y)).map(|(target, _)| *target)
    }

    pub fn contains(&self, x: u32, y: u32) -> bool {
        contains(self.rect, x, y)
    }

    /// A box with a hairline border.
    fn frame(&mut self, rect: [u32; 4], line: u32, palette: &Palette) {
        self.fills.push((rect, rgba(palette.border, u8::MAX)));
        self.fills.push((inset(rect, line), rgba(palette.base, u8::MAX)));
    }

    fn button(
        &mut self,
        target: Target,
        label: &str,
        rect: [u32; 4],
        hovered: Option<Target>,
        metrics: Metrics,
        palette: &Palette,
    ) {
        let (border, fg, hover) = if target == Target::Confirm {
            (palette.danger, palette.danger, palette.danger_hover)
        } else {
            (palette.border, palette.body, palette.hover)
        };
        let face = if hovered == Some(target) { hover } else { palette.base };
        self.fills.push((rect, rgba(border, u8::MAX)));
        self.fills.push((inset(rect, metrics.line), rgba(face, u8::MAX)));
        let left = rect[0] + rect[2].saturating_sub(text_width(label) as u32 * metrics.cell.0) / 2;
        let mut text = Text::new();
        text.at(0, 0, label, Style::plain(fg));
        self.blocks.push(text.block((left, rect[1]), (1, text_width(label)), rect));
        self.targets.push((target, rect));
    }
}

/// The links About shows.
pub const LINKS: [&str; 2] = ["https://github.com/Swordfish90/cool-retro-term", "https://github.com/jorgen/yat"];

const BACKDROP: [u8; 4] = [0, 0, 0, 0xa0];

/// Columns between a label and its hint.
const GAP: usize = 3;

fn contains([left, top, width, height]: [u32; 4], x: u32, y: u32) -> bool {
    x >= left && x < left + width && y >= top && y < top + height
}

fn inset([x, y, width, height]: [u32; 4], by: u32) -> [u32; 4] {
    [x + by, y + by, width.saturating_sub(2 * by), height.saturating_sub(2 * by)]
}

fn rgba(color: Rgb, alpha: u8) -> [u8; 4] {
    [color.r, color.g, color.b, alpha]
}

fn text_width(text: &str) -> usize {
    text.chars().count()
}

fn fit(text: &str, columns: usize) -> String {
    if text_width(text) <= columns {
        return text.to_owned();
    }
    let mut cut: String = text.chars().take(columns.saturating_sub(1)).collect();
    if columns > 0 {
        cut.push('…');
    }
    cut
}

#[derive(Debug, Clone, Copy)]
struct Style {
    fg: Rgb,
    underline: bool,
}

impl Style {
    fn plain(fg: Rgb) -> Self {
        Self { fg, underline: false }
    }
}

struct Text(String);

impl Text {
    fn new() -> Self {
        Self(String::from("\x1b[0m\x1b[?25l\x1b[?7l\x1b[2J"))
    }

    fn at(&mut self, line: usize, column: usize, text: &str, style: Style) {
        let Rgb { r, g, b } = style.fg;
        let underline = if style.underline { ";4" } else { "" };
        let _ = write!(self.0, "\x1b[{};{}H\x1b[0;38;2;{r};{g};{b}{underline}m", line + 1, column + 1);
        self.0.push_str(text);
    }

    fn block(self, origin: (u32, u32), size: (usize, usize), clip: [u32; 4]) -> Block {
        Block { origin, size: (size.0.max(1), size.1.max(1)), clip, bytes: self.0.into_bytes() }
    }
}

/// Where a box of `size` pixels goes in `area`: at `at`, moved in to fit.
fn clamp_in(at: (u32, u32), size: (u32, u32), area: [u32; 4]) -> (u32, u32) {
    let x = at.0.clamp(area[0], (area[0] + area[2]).saturating_sub(size.0).max(area[0]));
    let y = at.1.clamp(area[1], (area[1] + area[3]).saturating_sub(size.1).max(area[1]));
    (x, y)
}

fn centered(size: (u32, u32), area: [u32; 4]) -> (u32, u32) {
    (area[0] + area[2].saturating_sub(size.0) / 2, area[1] + area[3].saturating_sub(size.1) / 2)
}

/// A menu of `rows` opened at `anchor` in `area`, with the row `hovered`
/// lit.
pub fn menu(
    rows: &[Row],
    hovered: Option<usize>,
    anchor: (u32, u32),
    area: [u32; 4],
    metrics: Metrics,
    palette: &Palette,
) -> Scene {
    let ((cell_width, line_height), line) = (metrics.cell, metrics.line);
    let pad = cell_width / 2;
    let separator = (line_height * 2 / 5).max(2);
    let longest = |field: fn(&Row) -> Option<&String>| rows.iter().filter_map(field).map(|text| text_width(text)).max();
    let labels = longest(|row| if let Row::Item { label, .. } = row { Some(label) } else { None }).unwrap_or(0);
    let hints = longest(|row| if let Row::Item { hint, .. } = row { Some(hint) } else { None }).unwrap_or(0);
    let columns = if hints > 0 { labels + GAP + hints } else { labels };
    let width = columns as u32 * cell_width + 2 * pad + 2 * line;
    let height =
        rows.iter().map(|row| if *row == Row::Separator { separator } else { line_height }).sum::<u32>() + 2 * line;
    let (x, y) = clamp_in(anchor, (width, height), area);
    let mut scene = Scene { rect: [x, y, width, height], ..Scene::default() };
    scene.frame(scene.rect, line, palette);
    let inner = inset(scene.rect, line);
    let mut top = y + line;
    let mut segment: Option<(u32, Text, usize)> = None;
    let flush = |scene: &mut Scene, segment: &mut Option<(u32, Text, usize)>| {
        if let Some((start, text, lines)) = segment.take() {
            scene.blocks.push(text.block((inner[0] + pad, start), (lines, columns), inner));
        }
    };
    for (index, row) in rows.iter().enumerate() {
        if let Row::Item { label, hint, enabled } = row {
            scene.targets.push((Target::Row(index), [x, top, width, line_height]));
            if *enabled && hovered == Some(index) {
                scene.fills.push(([inner[0], top, inner[2], line_height], rgba(palette.hover, u8::MAX)));
            }
            let (_, text, lines) = segment.get_or_insert_with(|| (top, Text::new(), 0));
            text.at(*lines, 0, label, Style::plain(if *enabled { palette.body } else { palette.flag_dim }));
            if !hint.is_empty() {
                text.at(*lines, columns - text_width(hint), hint, Style::plain(palette.flag_dim));
            }
            *lines += 1;
            top += line_height;
        } else {
            flush(&mut scene, &mut segment);
            let rule =
                [inner[0] + pad, top + (separator - line.min(separator)) / 2, inner[2].saturating_sub(2 * pad), line];
            scene.fills.push((rule, rgba(palette.border, u8::MAX)));
            top += separator;
        }
    }
    flush(&mut scene, &mut segment);
    scene
}

/// How far a listing scrolled, and how far it can.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Listing {
    pub offset: usize,
    /// The largest offset.
    pub last: usize,
    /// The rows shown whole at once.
    pub page: usize,
}

/// A dialog listing `rows` under `title` from the row `offset`, centered
/// in `area` over a darkened backdrop.
pub fn listing(
    title: &str,
    rows: &[Row],
    offset: usize,
    area: [u32; 4],
    metrics: Metrics,
    palette: &Palette,
) -> (Scene, Listing) {
    let ((cell_width, line_height), line) = (metrics.cell, metrics.line);
    let pad = cell_width;
    let heading = line_height + pad / 2;
    let content = rows.len() as u32 * line_height;
    let height = (heading * 2 + content + 2 * pad).min(area[3].saturating_sub(4 * pad));
    let room = height.saturating_sub(2 * pad + 2 * heading);
    let footer = if content > room { "↑↓ scroll · any other key to dismiss" } else { "Press any key to dismiss" };
    let bindings =
        || rows.iter().filter_map(|row| if let Row::Binding { key, desc } = row { Some((key, desc)) } else { None });
    let keys = bindings().map(|(key, _)| text_width(key)).max().unwrap_or(0).max(6);
    let descs = bindings().map(|(_, desc)| text_width(desc)).max().unwrap_or(0).max(20);
    let texts = rows
        .iter()
        .map(|row| match row {
            Row::Heading(text) => text_width(text),
            Row::Text(text) => text_width(text) + 1,
            _ => 0,
        })
        .max()
        .unwrap_or(0);
    let columns = (keys + 1 + descs).max(texts).max(text_width(title).max(text_width(footer)) + 2);
    let width = (columns as u32 * cell_width + 4 * pad).min(area[2].saturating_sub(4 * pad));
    let (x, y) = centered((width, height), area);
    let mut scene = Scene { rect: [x, y, width, height], ..Scene::default() };
    scene.fills.push((area, BACKDROP));
    scene.frame(scene.rect, line, palette);
    let inner = inset(scene.rect, line);
    let columns = (width.saturating_sub(2 * pad) / cell_width.max(1)) as usize;
    let page = ((room / line_height.max(1)) as usize).max(1);
    let last = rows.len().saturating_sub(page);
    let offset = offset.min(last);
    let muted = Style::plain(palette.flag_dim);

    let mut text = Text::new();
    text.at(0, 0, &fit(title, columns.saturating_sub(1)), Style::plain(palette.bright));
    if offset > 0 {
        text.at(0, columns.saturating_sub(1), "▲", muted);
    }
    scene.blocks.push(text.block((x + pad, y + pad), (1, columns), inner));

    let shown = room.div_ceil(line_height.max(1)) as usize;
    let mut text = Text::new();
    for (index, row) in rows.iter().skip(offset).take(shown).enumerate() {
        match row {
            Row::Heading(heading) => text.at(index, 0, &fit(heading, columns), Style::plain(palette.accent)),
            Row::Binding { key, desc } => {
                text.at(index, 1, &fit(key, keys), Style::plain(palette.flag));
                text.at(index, 2 + keys, &fit(desc, columns.saturating_sub(2 + keys)), Style::plain(palette.body));
            }
            Row::Text(body) => text.at(index, 1, &fit(body, columns.saturating_sub(1)), Style::plain(palette.body)),
            Row::Item { .. } | Row::Separator => {}
        }
    }
    let top = y + pad + heading;
    let clip = [x + pad, top, width.saturating_sub(2 * pad), room];
    scene.blocks.push(text.block((x + pad, top), (shown, columns), clip));

    let mut text = Text::new();
    text.at(0, 0, &fit(footer, columns.saturating_sub(1)), muted);
    if offset < last {
        text.at(0, columns.saturating_sub(1), "▼", muted);
    }
    let bottom = (y + height).saturating_sub(pad + line_height);
    scene.blocks.push(text.block((x + pad, bottom), (1, columns), inner));
    (scene, Listing { offset, last, page })
}

pub fn confirmation(
    question: &str,
    detail: &str,
    label: &str,
    hovered: Option<Target>,
    area: [u32; 4],
    metrics: Metrics,
    palette: &Palette,
) -> Scene {
    let (pad, line_height) = metrics.cell;
    let prompt = format!("{question} {detail}");
    let span = |text: &str| text_width(text) as u32 * pad;
    let split = span(&prompt) + 4 * pad > area[2];
    let lines: &[&str] = if split { &[question, detail] } else { &[&prompt] };
    let buttons = span("Cancel") + span(label) + 7 * pad;
    let content = lines.iter().map(|text| span(text)).max().unwrap_or(0);
    let width = (content + 4 * pad).max(buttons).min(area[2]);
    let height = ((lines.len() as u32 + 2) * line_height + 3 * pad).min(area[3]);
    let (x, y) = centered((width, height), area);
    let mut scene = Scene { rect: [x, y, width, height], ..Scene::default() };
    scene.fills.push((area, BACKDROP));
    scene.frame(scene.rect, metrics.line, palette);
    let inner = inset(scene.rect, pad);
    let columns = (inner[2] / pad.max(1)) as usize;
    for (row, line) in lines.iter().enumerate() {
        let line = fit(line, columns);
        let left = x + (width - span(&line)) / 2;
        let mut text = Text::new();
        text.at(0, 0, &line, Style::plain(palette.body));
        scene.blocks.push(text.block((left, inner[1] + row as u32 * line_height), (1, text_width(&line)), inner));
    }
    let top = inner[1] + inner[3].saturating_sub(line_height);
    let button = |label: &str| (span(label) + 2 * pad).min(inner[2].saturating_sub(pad) / 2);
    let cancel = [inner[0], top, button("Cancel"), line_height];
    let confirm = [inner[0] + inner[2] - button(label), top, button(label), line_height];
    scene.button(Target::Cancel, "Cancel", cancel, hovered, metrics, palette);
    scene.button(Target::Confirm, label, confirm, hovered, metrics, palette);
    scene
}

/// About: the name, the logo when there is room, the credits, the links
/// and a Close button, with `hovered` lit.
pub fn about(version: &str, hovered: Option<Target>, area: [u32; 4], metrics: Metrics, palette: &Palette) -> Scene {
    let ((cell_width, line_height), line) = (metrics.cell, metrics.line);
    let pad = cell_width;
    let width = (56 * cell_width).min(area[2].saturating_sub(4 * pad));
    let height = (24 * line_height).min(area[3].saturating_sub(4 * pad));
    let (x, y) = centered((width, height), area);
    let mut scene = Scene { rect: [x, y, width, height], ..Scene::default() };
    scene.fills.push((area, BACKDROP));
    scene.frame(scene.rect, line, palette);
    let inner = inset(scene.rect, pad);
    let columns = (inner[2] / cell_width.max(1)) as usize;
    let centered_line = |scene: &mut Scene, top: u32, text: &str, style: Style| {
        let text = fit(text, columns);
        let span = text_width(&text) as u32 * cell_width;
        let left = inner[0] + inner[2].saturating_sub(span) / 2;
        let mut block = Text::new();
        block.at(0, 0, &text, style);
        scene.blocks.push(block.block((left, top), (1, text_width(&text)), inner));
        [left, top, span, line_height]
    };

    centered_line(&mut scene, inner[1], "retty", Style::plain(palette.bright));

    let label = "Close";
    let span = text_width(label) as u32 * cell_width + 2 * pad;
    let button =
        [(x + width).saturating_sub(pad + span), (y + height).saturating_sub(pad + line_height), span, line_height];
    scene.button(Target::Close, label, button, hovered, metrics, palette);

    let credits = [version, "", "A horay97 & AI production", "inspired by", "cool-retro-term and the yat project"];
    let words = (credits.len() + LINKS.len()) as u32 * line_height;
    let mut top = inner[1] + line_height + pad / 2;
    let room = button[1].saturating_sub(pad / 2 + top);
    if height.saturating_sub(4 * pad + 2 * line_height + words) >= 3 * line_height {
        let item = room.saturating_sub(words + pad);
        let side = ((256.0 * metrics.scale) as u32).min(item).min(inner[2]);
        scene.logo = Some([inner[0] + (inner[2] - side) / 2, top + (item - side) / 2, side, side]);
        top += item + pad / 2;
    }
    for credit in credits {
        if !credit.is_empty() {
            centered_line(&mut scene, top, credit, Style::plain(palette.body));
        }
        top += line_height;
    }
    top += pad / 2;
    for (index, link) in LINKS.iter().enumerate() {
        let lit = hovered == Some(Target::Link(index));
        let style = Style { underline: lit, ..Style::plain(if lit { palette.bright } else { palette.body }) };
        let rect = centered_line(&mut scene, top, link.trim_start_matches("https://"), style);
        scene.targets.push((Target::Link(index), rect));
        top += line_height;
    }
    scene
}

/// The next row from `from` that can be chosen, stepping by `step`.
pub fn step(rows: &[Row], from: Option<usize>, step: isize) -> Option<usize> {
    let count = rows.len() as isize;
    if count == 0 {
        return None;
    }
    let mut index = from.map_or(if step > 0 { -1 } else { count }, |index| index as isize);
    for _ in 0..count {
        index = (index + step).rem_euclid(count);
        if rows[index as usize].selectable() {
            return Some(index as usize);
        }
    }
    None
}
