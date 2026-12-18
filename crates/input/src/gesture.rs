use std::time::{Duration, Instant};

use retty_terminal::{Point, Terminal};

/// What a click selects, and by what unit the drag that follows extends it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Behavior {
    /// Selects nothing on press, then cells as the pointer crosses them.
    #[default]
    Cell,
    /// The link or word under the pointer.
    Word,
    Line,
    /// The command output marked by OSC 133.
    Output,
}

/// Single, double and triple click.
pub const DEFAULT_BEHAVIORS: [Behavior; 3] = [Behavior::Cell, Behavior::Word, Behavior::Line];

/// Which way a drag past the top or bottom edge should scroll the viewport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Autoscroll {
    #[default]
    None,
    Up,
    Down,
}

/// A selection for the caller to apply; `start` is at the anchor side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GestureSelection {
    pub start: Point,
    pub end: Point,
    pub rectangle: bool,
}

impl GestureSelection {
    fn new((start, end): (Point, Point)) -> Self {
        Self { start, end, rectangle: false }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Press {
    /// `None` when the platform gives no time; every press is then a single click.
    pub time: Option<Instant>,
    pub point: Point,
    /// Position in surface pixels.
    pub x: f64,
    pub y: f64,
    /// How far from the first press a repeat may land, usually a cell width.
    pub max_distance: f64,
    pub repeat_interval: Duration,
    pub behaviors: [Behavior; 3],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drag {
    pub point: Point,
    pub x: f64,
    pub y: f64,
    pub rectangle: bool,
    pub geometry: Geometry,
}

/// Pixel sizes the drag threshold and autoscroll edges are measured in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Geometry {
    pub columns: u32,
    pub cell_width: u32,
    pub padding_left: u32,
    pub screen_height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Anchor {
    point: Point,
    alternate: bool,
    /// The grid's width at the press: reflow moves the text under the point.
    columns: usize,
}

/// Interprets press, drag and release of the primary button as text
/// selection: counts double and triple clicks and decides which cells a
/// drag covers. The caller applies the selections it returns.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SelectionGesture {
    anchor: Option<Anchor>,
    count: u8,
    time: Option<Instant>,
    behavior: Behavior,
    x: f64,
    y: f64,
    dragged: bool,
    autoscroll: Autoscroll,
}

impl SelectionGesture {
    /// 1 to 3 while a click sequence is live, 0 otherwise.
    pub fn click_count(&self) -> u8 {
        self.count
    }

    pub fn behavior(&self) -> Behavior {
        self.behavior
    }

    /// The pointer left the pressed cell, or a drag selected something, so
    /// the release is not a plain click.
    pub fn dragged(&self) -> bool {
        self.dragged
    }

    /// Where the last drag asked the viewport to scroll. While it is not
    /// `None` the caller scrolls one row on a timer and drags again; a
    /// gesture whose anchor is gone is reset and stops it.
    pub fn autoscroll(&mut self, terminal: &Terminal) -> Autoscroll {
        if self.count > 0 && self.anchor(terminal).is_none() {
            self.reset();
        }
        self.autoscroll
    }

    /// Abandons the click sequence, for when mouse reporting takes over or
    /// the pointer is lost. A resize that reflows the grid ends it too.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    fn anchor(&self, terminal: &Terminal) -> Option<Point> {
        let anchor = self.anchor?;
        let live = anchor.alternate == terminal.is_alternate()
            && anchor.columns == terminal.columns()
            && terminal.search_rows().contains(&anchor.point.row);
        live.then_some(anchor.point)
    }

    /// Records a press; returns what it selects, or `None` to clear the selection.
    pub fn press(&mut self, terminal: &Terminal, press: &Press) -> Option<GestureSelection> {
        if !(self.count > 0 && self.repeat(terminal, press)) {
            self.anchor =
                Some(Anchor { point: press.point, alternate: terminal.is_alternate(), columns: terminal.columns() });
            self.count = 1;
            self.behavior = press.behaviors[0];
            self.x = press.x;
            self.y = press.y;
            self.time = press.time;
            self.dragged = false;
            self.autoscroll = Autoscroll::None;
        }
        let point = press.point;
        let range = match self.behavior {
            Behavior::Cell => None,
            Behavior::Word => terminal.link_range(point).or_else(|| terminal.word_range(point, point)),
            Behavior::Line => terminal.trim_range(terminal.line_range(point)),
            Behavior::Output => terminal.output_range(point),
        };
        range.map(GestureSelection::new)
    }

    fn repeat(&mut self, terminal: &Terminal, press: &Press) -> bool {
        let in_time = press
            .time
            .zip(self.time)
            .and_then(|(time, previous)| time.checked_duration_since(previous))
            .is_some_and(|since| since <= press.repeat_interval);
        let distance = (press.x - self.x).hypot(press.y - self.y);
        if !in_time || distance > press.max_distance || self.anchor(terminal).is_none() {
            self.count = 0;
            self.behavior = Behavior::Cell;
            self.anchor = None;
            return false;
        }
        self.time = press.time;
        self.dragged = false;
        self.autoscroll = Autoscroll::None;
        self.count = (self.count + 1).min(3);
        self.behavior = press.behaviors[usize::from(self.count - 1)];
        true
    }

    /// Records a drag; returns the selection from the anchor to the pointer,
    /// or `None` when there is none.
    pub fn drag(&mut self, terminal: &Terminal, drag: &Drag) -> Option<GestureSelection> {
        if self.count == 0 {
            return None;
        }
        let click = self.anchor(terminal)?;
        if drag.point != click {
            self.dragged = true;
        }
        let bottom = f64::from(drag.geometry.screen_height);
        self.autoscroll = if drag.y <= 1.0 {
            Autoscroll::Up
        } else if drag.y > bottom - 1.0 {
            Autoscroll::Down
        } else {
            Autoscroll::None
        };
        let selection = match self.behavior {
            Behavior::Cell => cell_drag(terminal, click, drag, self.x as u32, drag.x as u32),
            Behavior::Word => word_drag(terminal, click, drag.point),
            Behavior::Line => Some(line_drag(terminal, click, drag.point)),
            Behavior::Output => output_drag(terminal, click, drag.point),
        };
        if self.behavior == Behavior::Cell && selection.is_some() {
            self.dragged = true;
        }
        selection
    }

    /// Records the release at `point`, or off the grid when `None`. The click
    /// count survives so the next press can repeat it.
    pub fn release(&mut self, terminal: &Terminal, point: Option<Point>) {
        if self.count == 0 {
            return;
        }
        if point.is_none() || point != self.anchor(terminal) {
            self.dragged = true;
        }
        self.autoscroll = Autoscroll::None;
    }

    /// A force click during the press: selects the word under the anchor and
    /// ends the gesture.
    pub fn deep_press(&mut self, terminal: &Terminal) -> Option<GestureSelection> {
        let click = self.anchor(terminal)?;
        self.reset();
        self.dragged = true;
        terminal.word_range(click, click).map(GestureSelection::new)
    }
}

/// Cells count as selected once the pointer passes 60% of their width
/// toward them; a rectangle compares columns only.
fn cell_drag(terminal: &Terminal, click: Point, drag: &Drag, click_x: u32, drag_x: u32) -> Option<GestureSelection> {
    let geometry = drag.geometry;
    if geometry.columns == 0 || geometry.cell_width == 0 {
        return None;
    }
    let rectangle = drag.rectangle;
    let target = drag.point;
    let threshold = (f64::from(geometry.cell_width) * 0.6).round() as u32;
    let max_x = geometry.columns.saturating_mul(geometry.cell_width) - 1;
    let fraction = |x: u32| x.saturating_sub(geometry.padding_left).min(max_x) % geometry.cell_width;
    let (click_fraction, drag_fraction) = (fraction(click_x), fraction(drag_x));
    let same = target == click;
    let backward = if same || (rectangle && target.column == click.column) {
        drag_fraction < click_fraction
    } else if rectangle {
        target.column < click.column
    } else {
        target < click
    };
    let include_click = if backward { click_fraction >= threshold } else { click_fraction < threshold };
    let include_drag = if backward { drag_fraction < threshold } else { drag_fraction >= threshold };

    let columns = terminal.columns();
    let rows = terminal.search_rows();
    let left = |p: Point| {
        if rectangle {
            Point::new(p.row, p.column.saturating_sub(1))
        } else if p.column > 0 {
            Point::new(p.row, p.column - 1)
        } else if p.row > rows.start {
            Point::new(p.row - 1, columns - 1)
        } else {
            p
        }
    };
    let right = |p: Point| {
        if rectangle {
            Point::new(p.row, (p.column + 1).min(columns - 1))
        } else if p.column + 1 < columns {
            Point::new(p.row, p.column + 1)
        } else if p.row + 1 < rows.end {
            Point::new(p.row + 1, 0)
        } else {
            p
        }
    };
    let start = match (include_click, backward) {
        (true, _) => click,
        (false, true) => left(click),
        (false, false) => right(click),
    };
    let end = match (include_drag, backward) {
        (true, _) => target,
        (false, true) => right(target),
        (false, false) => left(target),
    };
    let empty = (!include_click
        && (same || end == click || (rectangle && (target.column == click.column || end.column == click.column))))
        || (!include_drag && (start == target || (rectangle && start.column == target.column)));
    (!empty).then_some(GestureSelection { start, end, rectangle })
}

fn word_drag(terminal: &Terminal, click: Point, target: Point) -> Option<GestureSelection> {
    let first = terminal.word_range(click, target)?;
    let current = terminal.word_range(target, click)?;
    let range = if target < click { (current.0, first.1) } else { (first.0, current.1) };
    Some(GestureSelection::new(range))
}

/// Line by line; a blank line is selected whole rather than dropped.
fn line_drag(terminal: &Terminal, click: Point, target: Point) -> GestureSelection {
    let line = |point: Point| {
        let range = terminal.line_range(point);
        terminal.trim_range(range).unwrap_or(range)
    };
    let (current, mut range) = (line(target), line(click));
    if target < click {
        range.0 = current.0;
    } else {
        range.1 = current.1;
    }
    GestureSelection::new(range)
}

fn output_drag(terminal: &Terminal, click: Point, target: Point) -> Option<GestureSelection> {
    let mut range = terminal.output_range(click)?;
    if let Some(current) = terminal.output_range(target) {
        if target < click {
            range.0 = current.0;
        } else {
            range.1 = current.1;
        }
    }
    Some(GestureSelection::new(range))
}
