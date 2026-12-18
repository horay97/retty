use crate::PaneId;

/// The width of the line between two panes, in pixels.
pub const BORDER: u32 = 1;

/// How a split lays out its children: side by side, or stacked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Axis {
    Horizontal,
    Vertical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

impl Direction {
    pub fn axis(self) -> Axis {
        match self {
            Self::Left | Self::Right => Axis::Horizontal,
            Self::Up | Self::Down => Axis::Vertical,
        }
    }

    /// Whether the direction points towards the start of its axis.
    pub fn backwards(self) -> bool {
        matches!(self, Self::Left | Self::Up)
    }
}

/// An area in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    pub fn new(x: u32, y: u32, width: u32, height: u32) -> Self {
        Self { x, y, width, height }
    }

    pub fn contains(&self, x: u32, y: u32) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }

    fn start(&self, axis: Axis) -> u32 {
        match axis {
            Axis::Horizontal => self.x,
            Axis::Vertical => self.y,
        }
    }

    fn length(&self, axis: Axis) -> u32 {
        match axis {
            Axis::Horizontal => self.width,
            Axis::Vertical => self.height,
        }
    }

    fn end(&self, axis: Axis) -> u32 {
        self.start(axis) + self.length(axis)
    }

    /// Whether the two overlap across `axis`.
    fn overlaps_across(&self, other: &Self, axis: Axis) -> bool {
        let across = match axis {
            Axis::Horizontal => Axis::Vertical,
            Axis::Vertical => Axis::Horizontal,
        };
        self.start(across) < other.end(across) && other.start(across) < self.end(across)
    }
}

/// The area panes are laid out in and the smallest a pane may get, in
/// pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Space {
    pub width: u32,
    pub height: u32,
    pub min_width: u32,
    pub min_height: u32,
}

impl Space {
    fn minimum(self, axis: Axis) -> u32 {
        match axis {
            Axis::Horizontal => self.min_width,
            Axis::Vertical => self.min_height,
        }
    }

    fn along(self, axis: Axis) -> u32 {
        match axis {
            Axis::Horizontal => self.width,
            Axis::Vertical => self.height,
        }
    }

    fn with(self, axis: Axis, length: u32) -> Self {
        match axis {
            Axis::Horizontal => Self { width: length, ..self },
            Axis::Vertical => Self { height: length, ..self },
        }
    }
}

/// The line between two children of a split, which can be dragged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Border {
    pub rect: Rect,
    /// The split's axis: a horizontal split's borders are vertical lines.
    pub axis: Axis,
    split: Vec<usize>,
    index: usize,
}

impl Border {
    /// Where the line is across its axis: an x for a horizontal split's
    /// border, a y for a vertical one's.
    pub fn line(&self) -> u32 {
        match self.axis {
            Axis::Horizontal => self.rect.x,
            Axis::Vertical => self.rect.y,
        }
    }

    /// Whether `other` is the same border, wherever it is now.
    pub fn same(&self, other: &Self) -> bool {
        self.split == other.split && self.index == other.index
    }
}

/// Where each pane and border of a tree is.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Layout {
    pub panes: Vec<(PaneId, Rect)>,
    pub borders: Vec<Border>,
}

impl Layout {
    pub fn pane(&self, pane: PaneId) -> Option<Rect> {
        self.panes.iter().find(|(id, _)| *id == pane).map(|(_, rect)| *rect)
    }

    pub fn pane_at(&self, x: u32, y: u32) -> Option<PaneId> {
        self.panes.iter().find(|(_, rect)| rect.contains(x, y)).map(|(id, _)| *id)
    }

    /// The border within `tolerance` pixels of the point, the nearest if
    /// several are.
    pub fn border_at(&self, x: u32, y: u32, tolerance: u32) -> Option<&Border> {
        self.borders
            .iter()
            .filter_map(|border| {
                let (along, across) = match border.axis {
                    Axis::Horizontal => (y, x),
                    Axis::Vertical => (x, y),
                };
                let rect = border.rect;
                let (start, length, line) = match border.axis {
                    Axis::Horizontal => (rect.y, rect.height, rect.x),
                    Axis::Vertical => (rect.x, rect.width, rect.y),
                };
                let distance = across.abs_diff(line);
                (along >= start && along < start + length && distance <= tolerance).then_some((distance, border))
            })
            .min_by_key(|(distance, _)| *distance)
            .map(|(_, border)| border)
    }

    /// The pane next to `pane` towards `direction`; of several, the one
    /// earliest in `recent`.
    pub fn neighbor(&self, pane: PaneId, direction: Direction, recent: &[PaneId]) -> Option<PaneId> {
        let from = self.pane(pane)?;
        let axis = direction.axis();
        let rank = |id: &PaneId| recent.iter().position(|recent| recent == id).unwrap_or(usize::MAX);
        self.panes
            .iter()
            .filter(|(id, rect)| {
                let touching = if direction.backwards() {
                    rect.end(axis) + BORDER == from.start(axis)
                } else {
                    from.end(axis) + BORDER == rect.start(axis)
                };
                *id != pane && touching && rect.overlaps_across(&from, axis)
            })
            .min_by_key(|(id, _)| rank(id))
            .map(|(id, _)| *id)
    }
}

/// Panes split side by side or stacked, any number deep.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Pane(PaneId),
    Split(Split),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Split {
    pub axis: Axis,
    pub children: Vec<Node>,
    /// The children's shares of the split's length.
    pub weights: Vec<f64>,
}

/// Where a closed pane was, to put it back beside `neighbor`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Placement {
    pub(crate) neighbor: PaneId,
    pub(crate) axis: Axis,
    pub(crate) before: bool,
}

impl Node {
    /// The panes in reading order.
    pub fn panes(&self) -> Vec<PaneId> {
        let mut panes = Vec::new();
        self.collect(&mut panes);
        panes
    }

    fn collect(&self, panes: &mut Vec<PaneId>) {
        match self {
            Self::Pane(id) => panes.push(*id),
            Self::Split(split) => split.children.iter().for_each(|child| child.collect(panes)),
        }
    }

    pub fn contains(&self, pane: PaneId) -> bool {
        self.path(pane).is_some()
    }

    pub fn layout(&self, space: Space) -> Layout {
        let mut layout = Layout::default();
        let area = Rect::new(0, 0, space.width.max(1), space.height.max(1));
        self.lay_out(area, space, &mut Vec::new(), &mut layout);
        layout
    }

    fn lay_out(&self, area: Rect, space: Space, path: &mut Vec<usize>, layout: &mut Layout) {
        let split = match self {
            Self::Pane(id) => return layout.panes.push((*id, area)),
            Self::Split(split) => split,
        };
        let sizes = split.allocate(area.length(split.axis), space);
        let mut position = area.start(split.axis);
        for (index, (child, &size)) in split.children.iter().zip(&sizes).enumerate() {
            let (rect, border) = match split.axis {
                Axis::Horizontal => (
                    Rect::new(position, area.y, size, area.height),
                    Rect::new(position + size, area.y, BORDER, area.height),
                ),
                Axis::Vertical => (
                    Rect::new(area.x, position, area.width, size),
                    Rect::new(area.x, position + size, area.width, BORDER),
                ),
            };
            path.push(index);
            child.lay_out(rect, space, path, layout);
            path.pop();
            if index + 1 < sizes.len() {
                layout.borders.push(Border { rect: border, axis: split.axis, split: path.clone(), index });
            }
            position += size + BORDER;
        }
    }

    fn path(&self, pane: PaneId) -> Option<Vec<usize>> {
        match self {
            Self::Pane(id) => (*id == pane).then(Vec::new),
            Self::Split(split) => split.children.iter().enumerate().find_map(|(index, child)| {
                child.path(pane).map(|mut path| {
                    path.insert(0, index);
                    path
                })
            }),
        }
    }

    fn at(&self, path: &[usize]) -> &Self {
        path.iter().fold(self, |node, &index| match node {
            Self::Split(split) => &split.children[index],
            Self::Pane(_) => node,
        })
    }

    fn at_mut(&mut self, path: &[usize]) -> &mut Self {
        path.iter().fold(self, |node, &index| match node {
            Self::Split(split) => &mut split.children[index],
            Self::Pane(_) => node,
        })
    }

    /// The space the node at `path` gets.
    fn space_at(&self, path: &[usize], space: Space) -> Space {
        let mut space = space;
        let mut node = self;
        for &index in path {
            let Self::Split(split) = node else { break };
            space = space.with(split.axis, split.allocate(space.along(split.axis), space)[index]);
            node = &split.children[index];
        }
        space
    }

    /// The least length the node needs along `axis`.
    fn minimum(&self, axis: Axis, space: Space) -> u32 {
        match self {
            Self::Pane(_) => space.minimum(axis),
            Self::Split(split) => {
                let minimums = split.children.iter().map(|child| child.minimum(axis, space));
                if split.axis == axis {
                    minimums.sum::<u32>() + BORDER * (split.children.len() as u32 - 1)
                } else {
                    minimums.max().unwrap_or(0)
                }
            }
        }
    }

    /// Whether every pane in the node keeps its minimum when the node is
    /// `length` long along `axis`.
    fn fits(&self, axis: Axis, length: u32, space: Space) -> bool {
        match self {
            Self::Pane(_) => length >= space.minimum(axis),
            Self::Split(split) if split.axis == axis => {
                let sizes = split.allocate(length, space);
                split.children.iter().zip(sizes).all(|(child, size)| child.fits(axis, size, space))
            }
            Self::Split(split) => split.children.iter().all(|child| child.fits(axis, length, space)),
        }
    }

    /// Splits `pane` in two along `direction`'s axis and puts `new` on that
    /// side of it. Fails when both halves cannot keep their minimum.
    pub fn split(&mut self, pane: PaneId, direction: Direction, new: PaneId, space: Space) -> bool {
        let Some(path) = self.path(pane) else { return false };
        let axis = direction.axis();
        if self.space_at(&path, space).along(axis) < space.minimum(axis) * 2 + BORDER {
            return false;
        }
        let pair = if direction.backwards() {
            [Self::Pane(new), Self::Pane(pane)]
        } else {
            [Self::Pane(pane), Self::Pane(new)]
        };
        if let Some((&index, parent_path)) = path.split_last() {
            let length = self.space_at(parent_path, space).along(axis);
            if let Self::Split(parent) = self.at_mut(parent_path)
                && parent.axis == axis
            {
                let mut sizes = parent.allocate(length, space);
                if sizes.contains(&0) {
                    return false;
                }
                let target = sizes[index] - BORDER;
                let first = target / 2;
                sizes.splice(index..=index, [first, target - first]);
                parent.children.splice(index..=index, pair);
                parent.weights = sizes.into_iter().map(f64::from).collect();
                return true;
            }
        }
        *self.at_mut(&path) = Self::Split(Split { axis, children: pair.into(), weights: vec![0.5, 0.5] });
        true
    }

    /// Where `pane` sits, to reopen it beside the same neighbor.
    pub(crate) fn placement(&self, pane: PaneId) -> Option<Placement> {
        let path = self.path(pane)?;
        let (&index, parent_path) = path.split_last()?;
        let Self::Split(parent) = self.at(parent_path) else { return None };
        let before = index == 0;
        let side = parent.children[if before { 1 } else { index - 1 }].panes();
        let neighbor = if before { side[0] } else { side[side.len() - 1] };
        Some(Placement { neighbor, axis: parent.axis, before })
    }

    /// Removes `pane`, giving its space to its siblings. Fails when it is
    /// the only pane or not in the tree.
    pub fn remove(&mut self, pane: PaneId) -> bool {
        let Some(path) = self.path(pane) else { return false };
        let Some((&index, parent_path)) = path.split_last() else { return false };
        let parent = self.at_mut(parent_path);
        let Self::Split(split) = parent else { return false };
        split.children.remove(index);
        split.weights.remove(index);
        if split.children.len() == 1 {
            *parent = split.children.remove(0);
        } else {
            let sum: f64 = split.weights.iter().sum();
            if sum > 0.0 {
                split.weights.iter_mut().for_each(|weight| *weight /= sum);
            }
        }
        true
    }

    /// Moves the border on `pane`'s side towards `direction` by `delta`
    /// pixels: the one after it, or before it when it is last.
    pub fn resize(&mut self, pane: PaneId, direction: Direction, delta: u32, space: Space) -> bool {
        let Some(mut path) = self.path(pane) else { return false };
        let axis = direction.axis();
        while let Some((&index, parent_path)) = path.split_last() {
            if let Self::Split(split) = self.at(parent_path)
                && split.axis == axis
            {
                let border = if index + 1 == split.children.len() { index - 1 } else { index };
                let change = if direction.backwards() { -i64::from(delta) } else { i64::from(delta) };
                return self.move_border(parent_path, border, change, space, false);
            }
            path.pop();
        }
        false
    }

    /// Drags `border` by `delta` pixels, as far as the panes' minimums let
    /// it go.
    pub fn drag(&mut self, border: &Border, delta: i64, space: Space) -> bool {
        self.move_border(&border.split, border.index, delta, space, true)
    }

    fn move_border(&mut self, path: &[usize], index: usize, delta: i64, space: Space, clamp: bool) -> bool {
        let space = self.space_at(path, space);
        let Self::Split(split) = self.at_mut(path) else { return false };
        if index + 1 >= split.children.len() || delta == 0 {
            return false;
        }
        let axis = split.axis;
        let sizes = split.allocate(space.along(axis), space);
        if sizes.contains(&0) {
            return false;
        }
        let fits = |change: i64| {
            let (first, second) = (i64::from(sizes[index]) + change, i64::from(sizes[index + 1]) - change);
            first >= 0
                && second >= 0
                && split.children[index].fits(axis, first as u32, space)
                && split.children[index + 1].fits(axis, second as u32, space)
        };
        let mut change = delta;
        if !fits(change) {
            if !clamp || !fits(0) {
                return false;
            }
            let (mut low, mut high) = (0, delta.unsigned_abs());
            while low < high {
                let middle = (low + high).div_ceil(2);
                if fits(delta.signum() * middle as i64) {
                    low = middle;
                } else {
                    high = middle - 1;
                }
            }
            change = delta.signum() * low as i64;
            if change == 0 {
                return false;
            }
        }
        let mut weights: Vec<f64> = sizes.iter().map(|&size| f64::from(size)).collect();
        weights[index] += change as f64;
        weights[index + 1] -= change as f64;
        split.weights = weights;
        true
    }
}

impl Split {
    /// The children's lengths when the split is `length` long: their
    /// shares, except that a child that would get less than its minimum
    /// gets the minimum and the rest share what is left. The last
    /// flexible child takes the rounding.
    fn allocate(&self, length: u32, space: Space) -> Vec<u32> {
        let count = self.children.len();
        let available = length.saturating_sub(BORDER * (count as u32).saturating_sub(1));
        let minimums: Vec<u32> = self.children.iter().map(|child| child.minimum(self.axis, space)).collect();
        let mut fixed = vec![false; count];
        let mut space = available;
        let mut sum: f64 = self.weights.iter().sum();
        if minimums.iter().sum::<u32>() <= available {
            let mut changed = true;
            while changed {
                changed = false;
                for index in 0..count {
                    let share = f64::from(space) * self.weights[index] / if sum > 0.0 { sum } else { 1.0 };
                    if !fixed[index] && share < f64::from(minimums[index]) {
                        fixed[index] = true;
                        changed = true;
                        space -= minimums[index];
                        sum -= self.weights[index];
                    }
                }
            }
        }
        let last = fixed.iter().rposition(|fixed| !fixed);
        let mut sizes = vec![0; count];
        let mut remaining = space;
        for index in 0..count {
            if fixed[index] {
                sizes[index] = minimums[index];
            } else if Some(index) != last {
                let share = f64::from(space) * self.weights[index] / if sum > 0.0 { sum } else { 1.0 };
                let size = ((share + 1e-9).floor().max(0.0) as u32).min(remaining);
                sizes[index] = size;
                remaining -= size;
            }
        }
        match last {
            Some(last) => sizes[last] = remaining,
            None => sizes[count - 1] += remaining,
        }
        sizes
    }
}
