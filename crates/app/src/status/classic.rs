//! Classic tabs. The same buttons occupy points in the macOS title bar
//! and terminal columns in the Linux tab bar.

use std::ops::Range;

use retty_config::{StatusBar, TabTitle};
use retty_model::{Tab, TabId, Window};
use retty_terminal::unicode::{WidthEffect, char_width, cluster_width, is_cluster_boundary, is_prepend, width_effect};

use super::{Composed, Line, Palette, Style, last_part};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Click {
    Select(TabId),
    Scroll(TabId),
    Close(TabId),
    New,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Button {
    pub span: Range<usize>,
    pub label: String,
    pub click: Click,
    pub active: bool,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Event {
    Click(Click),
    Press(TabId, f64),
    Drag(Option<f64>),
    Release(Option<f64>),
}

#[derive(Debug, Clone, Copy)]
pub struct Drag {
    pub tab: TabId,
    start: f64,
    moved: bool,
    /// The tab to move past and the edge at which to show the insertion mark.
    pub target: Option<(TabId, usize)>,
}

impl Drag {
    pub fn new(tab: TabId, start: f64) -> Self {
        Self { tab, start, moved: false, target: None }
    }

    /// The pointer is in title bar points or terminal columns, or outside the bar.
    pub fn update(&mut self, buttons: &[Button], x: Option<f64>, threshold: f64) {
        self.moved |= x.is_none_or(|x| (x - self.start).abs() >= threshold);
        self.target = x.filter(|_| self.moved).and_then(|x| self.destination(buttons, x));
    }

    pub fn clicked(&self) -> bool {
        !self.moved
    }

    fn destination(&self, buttons: &[Button], x: f64) -> Option<(TabId, usize)> {
        let tabs = spans(buttons);
        let source = tabs.iter().position(|(id, _)| *id == self.tab)?;
        let mut target = None;
        for (i, (id, span)) in tabs.into_iter().enumerate() {
            let middle = span.start as f64 + span.len() as f64 / 2.0;
            if i < source && x <= middle {
                return Some((id, span.start));
            }
            if i > source && x >= middle {
                target = Some((id, span.end));
            }
        }
        target
    }
}

/// Each tab shown, with the span of all its buttons.
pub fn spans(buttons: &[Button]) -> Vec<(TabId, Range<usize>)> {
    let mut spans: Vec<(TabId, Range<usize>)> = Vec::new();
    for button in buttons {
        let (Click::Select(id) | Click::Close(id)) = button.click else { continue };
        match spans.last_mut() {
            Some((last, span)) if *last == id => span.end = button.span.end,
            _ => spans.push((id, button.span.clone())),
        }
    }
    spans
}

/// The tab under `x`, in title bar points or terminal columns.
pub fn tab_at(buttons: &[Button], x: f64) -> Option<TabId> {
    spans(buttons).into_iter().find(|(_, span)| span.contains(&(x as usize))).map(|(id, _)| id)
}

/// Nothing for a tab alone. Keeps the current tab in view, with arrows to
/// reach tabs beyond either end.
pub fn buttons(
    window: &Window,
    settings: &StatusBar,
    width: usize,
    icon: usize,
    title: impl Fn(&Tab) -> (String, bool),
) -> Vec<Button> {
    let tabs = window.tabs();
    if tabs.len() < 2 {
        return Vec::new();
    }
    let (modifier, tail) = if cfg!(target_os = "macos") { ("⌘", icon * 4 / 3) } else { ("Alt+", 2 * icon) };
    let active = window.active_index();
    let room = width.saturating_sub(icon);
    let minimum = 4 * icon;
    let arrows = room >= 4 * icon && tabs.len() * minimum > room;
    let edge = if arrows { icon } else { 0 };
    let strip = room - 2 * edge;
    let count = tabs.len().min((strip / minimum).max(1));
    let first = active.saturating_sub(count / 2).min(tabs.len() - count);
    let mut buttons = Vec::new();
    let mut push = |span: Range<usize>, label: String, click, active| {
        if !span.is_empty() {
            buttons.push(Button { span, label, click, active });
        }
    };
    if first > 0 {
        push(0..edge, "‹".into(), Click::Scroll(tabs[first - 1].id()), false);
    }
    for i in 0..count {
        let index = first + i;
        let tab = &tabs[index];
        let (mut text, activity) = title(tab);
        text.retain(|c| !c.is_control());
        let name = match settings.tab_title {
            TabTitle::Full => &text,
            TabTitle::LastPart => last_part(&text),
        };
        let mark = if settings.tab_flags && activity { "• " } else { "" };
        let start = edge + i * strip / count;
        let end = edge + (i + 1) * strip / count;
        let close = if end - start >= 3 * icon { start + icon } else { start };
        let numbered = settings.tab_numbers && index < 9 && end - start >= 3 * icon + tail;
        let shortcut = if numbered { end - tail } else { end };
        let label = format!("{mark}{name}");
        let label = label.trim_start_matches(|c| !is_cluster_boundary(" ", c)).trim_end_matches(is_prepend);
        push(start..close, "×".into(), Click::Close(tab.id()), index == active);
        push(close..shortcut, label.to_owned(), Click::Select(tab.id()), index == active);
        push(shortcut..end, format!("{modifier}{}", index + 1), Click::Select(tab.id()), index == active);
    }
    if first + count < tabs.len() {
        push(room - edge..room, "›".into(), Click::Scroll(tabs[first + count].id()), false);
    }
    push(room..width, "+".into(), Click::New, false);
    buttons
}

/// `text` split into the cells mode 2027 prints it in: the terminal joins
/// no Latin-1 character to a cluster and drops what it cannot place.
fn clusters(text: &str) -> Vec<String> {
    let mut clusters: Vec<String> = Vec::new();
    for c in text.chars() {
        match clusters.last_mut() {
            Some(last) if c > '\u{ff}' && !is_cluster_boundary(last, c) => {
                if width_effect(last.chars().next_back().unwrap_or(' '), c) != WidthEffect::Ignore {
                    last.push(c);
                }
            }
            _ if char_width(c) == Some(0) => {}
            _ => clusters.push(c.to_string()),
        }
    }
    clusters
}

/// Mode 2027 makes the one-line terminal advance by the same grapheme
/// widths we use to place the buttons. Only the `hovered` tab shows its
/// close button.
pub fn draw(buttons: &[Button], hovered: Option<TabId>, palette: &Palette, columns: usize) -> Composed {
    let mut line = Line { out: String::from("\x1b[?25l\x1b[?2027h\x1b[H"), columns, used: 0 };
    let mut starts = Vec::new();
    for button in buttons {
        let bg = if button.active { palette.hover } else { palette.last };
        let fg = if button.active { palette.bright } else { palette.body };
        line.fill(button.span.start, palette.base, fg);
        let width = button.span.len();
        let mut used = 0;
        let mut label = String::new();
        starts.clear();
        let hidden = matches!(button.click, Click::Close(id) if Some(id) != hovered);
        let mut clusters = clusters(if hidden { "" } else { &button.label }).into_iter().peekable();
        while let Some(cluster) = clusters.next() {
            let size = usize::from(cluster_width(&cluster));
            if used + size + usize::from(clusters.peek().is_some()) > width {
                while let Some(&(start, size)) = starts.last()
                    && !is_cluster_boundary(&label[start..], '…')
                {
                    label.truncate(start);
                    used -= size;
                    starts.pop();
                }
                label.push('…');
                used += 1;
                break;
            }
            starts.push((label.len(), size));
            label.push_str(&cluster);
            used += size;
        }
        let start = button.span.start + (width - used) / 2;
        line.fill(start, bg, fg);
        line.write(&label, used, Style { fg, bg, underline: None });
        line.fill(button.span.end, bg, fg);
    }
    line.fill(columns, palette.base, palette.body);
    line.out.push_str("\x1b[?2027l");
    Composed { bytes: line.out.into_bytes(), tabs: Vec::new(), chips: 0, prompt: None }
}
