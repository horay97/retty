//! Selection, mouse reporting, the wheel and the pointer's shape, for the
//! pane under the pointer.

use std::time::{Duration, Instant};

use retty_input::{
    Autoscroll, Behavior, DEFAULT_BEHAVIORS, Drag, Geometry, Mods, MouseAction, MouseButton as Button, MouseEvent,
    MouseOptions, Padding, Press, SurfaceSize,
};
use retty_model::{Action, PaneId};
use retty_terminal::{Modes, MouseTracking, Point};
use winit::event::{ElementState, MouseButton, MouseScrollDelta};
use winit::window::CursorIcon;

use crate::Terminal;

/// The longest gap between the clicks of a double or triple click.
const REPEAT_INTERVAL: Duration = Duration::from_millis(500);
/// How often a drag past the top or bottom edge scrolls a row.
const AUTOSCROLL_INTERVAL: Duration = Duration::from_millis(50);

/// What a held button does until it is released.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Held {
    /// Reported to the pane's program.
    Report(PaneId, Button),
    /// Selects text in the pane.
    Select(PaneId),
    Scrollbar(PaneId, u32),
}

fn button(button: MouseButton) -> Option<Button> {
    match button {
        MouseButton::Left => Some(Button::Left),
        MouseButton::Right => Some(Button::Right),
        MouseButton::Middle => Some(Button::Middle),
        MouseButton::Back => Some(Button::Eight),
        MouseButton::Forward => Some(Button::Nine),
        MouseButton::Other(_) => None,
    }
}

/// The modifier that makes a click open links and a triple click select
/// command output.
fn command() -> Mods {
    if cfg!(target_os = "macos") { Mods::SUPER } else { Mods::CTRL }
}

/// Opens `link` with the system's handler; a path is taken from `directory`.
pub(crate) fn open(link: &str, directory: Option<std::path::PathBuf>) {
    let target = if link.contains("://") || link.starts_with("mailto:") || link.starts_with("file:") {
        link.to_owned()
    } else {
        let path = match link.strip_prefix("~/") {
            Some(rest) => std::env::home_dir().unwrap_or_default().join(rest),
            None => directory.unwrap_or_default().join(link),
        };
        path.to_string_lossy().into_owned()
    };
    let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    let _ = std::process::Command::new(opener)
        .arg(target)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

impl Terminal {
    /// The hyperlink, URL or file path under the pointer in `pane`.
    fn link_at_pointer(&self, pane: PaneId) -> Option<String> {
        let point = self.point_at_pointer(pane)?;
        let entry = self.panes.get(&pane)?;
        let terminal = entry.session.terminal();
        let row = usize::try_from(point.row.checked_sub(terminal.viewport_top())?).ok()?;
        let cell = terminal.viewport_row(row).cell(point.column);
        if let Some(link) = terminal.extra(&cell).and_then(|extra| extra.link.as_ref()) {
            return Some(link.uri.to_string());
        }
        terminal.link_range(point).map(|(start, end)| terminal.text(start, end)).filter(|link| !link.is_empty())
    }

    /// The pointer relative to `pane`'s grid, in texture pixels.
    fn pane_pointer(&self, pane: PaneId) -> Option<(f32, f32)> {
        let (x, y) = self.pointer?;
        let origin = self.panes.get(&pane)?.placement.origin;
        Some((x - origin.0 as f32, y - origin.1 as f32))
    }

    fn surface(&self, pane: PaneId) -> SurfaceSize {
        let cell = self.cell();
        let (lines, columns) = self.panes.get(&pane).map_or((1, 1), |pane| pane.placement.grid);
        SurfaceSize {
            width: columns as u32 * cell.0,
            height: lines as u32 * cell.1,
            cell_width: cell.0,
            cell_height: cell.1,
            padding: Padding::default(),
        }
    }

    /// The cell of `pane` under the pointer, clamped to its grid.
    fn point_at_pointer(&self, pane: PaneId) -> Option<Point> {
        let (x, y) = self.pane_pointer(pane)?;
        let pane = self.panes.get(&pane)?;
        let cell = self.cell();
        let (lines, columns) = pane.placement.grid;
        let column = (x.max(0.0) as u32 / cell.0.max(1)).min(columns as u32 - 1);
        let row = (y.max(0.0) as u32 / cell.1.max(1)).min(lines as u32 - 1);
        let top = pane.session.terminal().viewport_top();
        Some(Point::new(top + u64::from(row), column as usize))
    }

    /// Whether `pane`'s program takes the mouse now: it asked for reports
    /// and Shift is not held to select instead, unless it captures Shift.
    fn reports_mouse(&self, pane: PaneId) -> bool {
        let Some(pane) = self.panes.get(&pane) else { return false };
        let terminal = pane.session.terminal();
        terminal.mouse().tracking != MouseTracking::Off
            && (!self.mods.contains(Mods::SHIFT) || terminal.modes().contains(Modes::MOUSE_SHIFT_CAPTURE))
    }

    fn report(&mut self, pane: PaneId, action: MouseAction, button: Option<Button>) {
        let Some((x, y)) = self.pane_pointer(pane) else { return };
        let size = self.surface(pane);
        let event = MouseEvent { action, button, mods: self.mods, x, y };
        let held = matches!(self.held, Some(Held::Report(..)));
        let Some(pane) = self.panes.get_mut(&pane) else { return };
        let mut options = MouseOptions::from_terminal(&pane.session.terminal(), size);
        options.any_button_pressed = held;
        let mut bytes = Vec::new();
        pane.reporter.encode(&event, options, &mut bytes);
        if !bytes.is_empty() {
            pane.session.write(&bytes);
        }
    }

    /// A button pressed or released over the panes.
    pub(crate) fn mouse_button(&mut self, pressed: MouseButton, state: ElementState, now: Instant) {
        let Some(which) = button(pressed) else { return };
        if matches!(self.held, Some(Held::Scrollbar(..))) {
            if pressed == MouseButton::Left && state == ElementState::Released {
                self.held = None;
                self.hover_scrollbar(self.pane_at_pointer());
            }
            return;
        }
        if state == ElementState::Released {
            match self.held.take() {
                Some(Held::Report(pane, held)) if held == which => self.report(pane, MouseAction::Release, Some(which)),
                Some(Held::Select(pane)) => self.end_selection(pane),
                other => self.held = other,
            }
            self.autoscroll_at = None;
            return;
        }
        let Some(pane) = self.pane_at_pointer() else { return };
        if self.reports_mouse(pane) {
            if let Some(entry) = self.panes.get(&pane) {
                entry.session.terminal().clear_selection();
            }
            self.held = Some(Held::Report(pane, which));
            self.report(pane, MouseAction::Press, Some(which));
            self.update();
            return;
        }
        match pressed {
            MouseButton::Left => {
                if self.mods.is_empty()
                    && let Some((x, y)) = self.pointer
                    && let Some(grab) = self.panes[&pane].scrollbar.grab(x, y)
                {
                    self.held = Some(Held::Scrollbar(pane, grab));
                    self.hover_scrollbar(Some(pane));
                } else {
                    self.hover_scrollbar(None);
                    self.start_selection(pane, now);
                }
            }
            MouseButton::Right => {
                let before = self.model.active_pane();
                if self.model.focus(pane) {
                    self.relayout();
                    self.focus_moved(before);
                }
                self.select_for_menu(pane);
                self.show_menu(pane);
            }
            MouseButton::Middle => {
                let before = self.model.active_pane();
                if self.model.focus(pane) {
                    self.relayout();
                    self.focus_moved(before);
                }
                self.run(Action::PasteSelection, now);
            }
            _ => {}
        }
    }

    fn select_for_menu(&mut self, pane: PaneId) {
        let Some(point) = self.point_at_pointer(pane) else { return };
        let mut terminal = self.panes[&pane].session.terminal();
        if terminal.selection().is_some_and(|selection| selection.contains(point)) {
            return;
        }
        let Some((start, end)) = terminal.word_range(point, point) else { return };
        terminal.select(start, end, true);
        if self.settings.clipboard.copy_on_select {
            let text = terminal.selected_text(self.settings.clipboard.trim_trailing_spaces);
            drop(terminal);
            if !text.is_empty() {
                self.clipboard.set_text(true, text);
            }
        }
    }

    fn start_selection(&mut self, pane: PaneId, now: Instant) {
        let Some(point) = self.point_at_pointer(pane) else { return };
        let Some((x, y)) = self.pane_pointer(pane) else { return };
        let cell = self.cell();
        let link = self.mods.contains(command()).then(|| self.link_at_pointer(pane)).flatten();
        let behaviors = if self.mods.contains(command()) {
            [Behavior::Cell, Behavior::Word, Behavior::Output]
        } else {
            DEFAULT_BEHAVIORS
        };
        let shift = self.mods.contains(Mods::SHIFT);
        let Some(entry) = self.panes.get_mut(&pane) else { return };
        let mut terminal = entry.session.terminal();
        let click = terminal.prompt_click_input(point);
        if shift && terminal.selection().is_some() {
            terminal.extend_selection(point, false);
        } else {
            let press = Press {
                time: Some(now),
                point,
                x: f64::from(x),
                y: f64::from(y),
                max_distance: f64::from(cell.0),
                repeat_interval: REPEAT_INTERVAL,
                behaviors,
            };
            match entry.gesture.press(&terminal, &press) {
                Some(selection) => {
                    terminal.start_selection(selection.start, selection.rectangle);
                    terminal.extend_selection(selection.end, false);
                }
                None => terminal.clear_selection(),
            }
        }
        let single = entry.gesture.click_count() == 1 && !shift;
        drop(terminal);
        if single && let Some(link) = link {
            self.pending_link = Some(link);
        } else if single && !click.is_empty() {
            self.pending_click = Some((pane, point, click));
        }
        self.held = Some(Held::Select(pane));
        self.update();
    }

    /// Extends the selection to the pointer, scrolling when it is past the
    /// top or bottom edge.
    pub(crate) fn drag_selection(&mut self, pane: PaneId, now: Instant) {
        let Some(point) = self.point_at_pointer(pane) else { return };
        let Some((x, y)) = self.pane_pointer(pane) else { return };
        let cell = self.cell();
        let surface = self.surface(pane);
        let rectangle = if cfg!(target_os = "macos") {
            self.mods.contains(Mods::ALT)
        } else {
            self.mods.contains(Mods::CTRL | Mods::ALT)
        };
        let Some(entry) = self.panes.get_mut(&pane) else { return };
        let mut terminal = entry.session.terminal();
        let drag = Drag {
            point,
            x: f64::from(x.max(0.0)),
            y: f64::from(y),
            rectangle,
            geometry: Geometry {
                columns: surface.width / cell.0.max(1),
                cell_width: cell.0,
                padding_left: 0,
                screen_height: surface.height,
            },
        };
        if let Some(selection) = entry.gesture.drag(&terminal, &drag) {
            terminal.start_selection(selection.start, selection.rectangle);
            terminal.extend_selection(selection.end, false);
        }
        let scrolling = entry.gesture.autoscroll(&terminal) != Autoscroll::None;
        drop(terminal);
        if entry.gesture.dragged() {
            self.pending_click = None;
            self.pending_link = None;
        }
        self.autoscroll_at = scrolling.then(|| self.autoscroll_at.unwrap_or(now + AUTOSCROLL_INTERVAL));
        self.update();
    }

    /// Scrolls a selection drag held past the edge by a row.
    pub(crate) fn autoscroll(&mut self, now: Instant) {
        let Some(Held::Select(pane)) = self.held else {
            self.autoscroll_at = None;
            return;
        };
        let rows = match self.panes.get_mut(&pane).map(|entry| entry.gesture.autoscroll(&entry.session.terminal())) {
            Some(Autoscroll::Up) => -1,
            Some(Autoscroll::Down) => 1,
            _ => {
                self.autoscroll_at = None;
                return;
            }
        };
        if let Some(entry) = self.panes.get(&pane) {
            entry.session.terminal().scroll_viewport(rows);
        }
        self.autoscroll_at = Some(now + AUTOSCROLL_INTERVAL);
        self.drag_selection(pane, now);
    }

    fn end_selection(&mut self, pane: PaneId) {
        let point = self.point_at_pointer(pane);
        let trim = self.settings.clipboard.trim_trailing_spaces;
        let Some(entry) = self.panes.get_mut(&pane) else { return };
        let text = {
            let terminal = entry.session.terminal();
            entry.gesture.release(&terminal, point);
            terminal.selection().map(|_| terminal.selected_text(trim)).filter(|text| !text.is_empty())
        };
        if let Some(link) = self.pending_link.take() {
            open(&link, entry.session.current_dir());
            entry.session.terminal().clear_selection();
            return;
        }
        if let Some((pane, _, bytes)) = self.pending_click.take()
            && let Some(entry) = self.panes.get(&pane)
            && text.is_none()
        {
            entry.session.write(&bytes);
        }
        if self.settings.clipboard.copy_on_select
            && let Some(text) = text
        {
            self.clipboard.set_text(true, text);
        }
    }

    pub(crate) fn hover_scrollbar(&mut self, pane: Option<PaneId>) {
        let hovered = pane.filter(|id| {
            self.overlay.is_none()
                && self.mods.is_empty()
                && self.pointer.is_some_and(|(x, y)| self.panes[id].scrollbar.at_edge(x, y))
        });
        if self.scrollbar_hover != hovered {
            self.scrollbar_hover = hovered;
            self.update();
        }
    }

    /// The pointer moved to `pane`, or off the panes.
    pub(crate) fn mouse_moved(&mut self, now: Instant) {
        match self.held {
            Some(Held::Report(pane, button)) => self.report(pane, MouseAction::Motion, Some(button)),
            Some(Held::Select(pane)) => self.drag_selection(pane, now),
            Some(Held::Scrollbar(pane, grab)) => {
                if let Some((_, y)) = self.pointer
                    && let Some(entry) = self.panes.get(&pane)
                    && entry.visible
                {
                    entry.scrollbar.drag(&mut entry.session.terminal(), y, grab);
                    self.update();
                }
            }
            None => {
                let target = self.pane_at_pointer();
                if let Some(pane) = target.filter(|&pane| self.reports_mouse(pane)) {
                    self.hover_scrollbar(None);
                    self.report(pane, MouseAction::Motion, None);
                } else {
                    self.hover_scrollbar(target);
                }
            }
        }
    }

    /// The pointer's shape over a pane: the one its program asked for,
    /// else an arrow while it takes the mouse and an I-beam otherwise.
    pub(crate) fn pane_cursor(&self, pane: PaneId) -> CursorIcon {
        if self.scrollbar_hover == Some(pane)
            && let Some((x, y)) = self.pointer
            && self.panes[&pane].scrollbar.grab(x, y).is_some()
        {
            return CursorIcon::Grab;
        }
        let asked = self.panes.get(&pane).and_then(|entry| {
            let terminal = entry.session.terminal();
            terminal.pointer_shape().and_then(|shape| shape.parse::<CursorIcon>().ok())
        });
        if asked.is_none() && self.mods.contains(command()) && self.link_at_pointer(pane).is_some() {
            return CursorIcon::Pointer;
        }
        asked.unwrap_or(if self.reports_mouse(pane) { CursorIcon::Default } else { CursorIcon::Text })
    }

    /// A trackpad's click stage changed: the first force click of a press
    /// selects the word pressed, and looks up the word under the pointer
    /// when the system's setting asks.
    pub(crate) fn pressure(&mut self, stage: i64) {
        if self.pressure_stage >= 2 {
            return;
        }
        self.pressure_stage = stage;
        if stage != 2 {
            return;
        }
        if let Some(Held::Select(pane)) = self.held
            && let Some(entry) = self.panes.get_mut(&pane)
        {
            let mut terminal = entry.session.terminal();
            if let Some(selection) = entry.gesture.deep_press(&terminal) {
                terminal.start_selection(selection.start, selection.rectangle);
                terminal.extend_selection(selection.end, false);
            }
            drop(terminal);
            self.pending_click = None;
            self.pending_link = None;
            self.autoscroll_at = None;
            self.update();
        }
        #[cfg(target_os = "macos")]
        self.look_up();
    }

    /// Shows the system's definition of the word under the pointer.
    #[cfg(target_os = "macos")]
    fn look_up(&self) {
        if !crate::macos::force_click_looks_up() {
            return;
        }
        let Some(pane) = self.pane_at_pointer() else { return };
        let Some(point) = self.point_at_pointer(pane) else { return };
        let Some(entry) = self.panes.get(&pane) else { return };
        let (text, start, top) = {
            let terminal = entry.session.terminal();
            let Some((start, end)) = terminal.word_range(point, point) else { return };
            (terminal.text(start, end), start, terminal.viewport_top())
        };
        let Some(row) = start.row.checked_sub(top) else { return };
        if text.trim().is_empty() {
            return;
        }
        let cell = self.cell();
        let origin = entry.placement.origin;
        let baseline = self.glyphs.fonts().metrics().baseline;
        let x = origin.0 + start.column as u32 * cell.0;
        let y = origin.1 + row as u32 * cell.1 + baseline;
        let (left, base) = self.to_window(x, y);
        let scale = self.window.scale_factor();
        let window = f64::from(self.window.inner_size().height) / f64::from(self.layout.drawn().1.max(1));
        let size = f64::from(self.font.pixel_size) * window / scale;
        let at = (f64::from(left) / scale, f64::from(base) / scale);
        crate::macos::show_definition(&self.window, &text, &self.profile.font.name, size, at);
    }

    /// A wheel or trackpad scroll. A swipe within about 25 degrees of
    /// horizontal scrolls only across, any other only up or down.
    pub(crate) fn wheel(&mut self, delta: MouseScrollDelta, now: Instant) {
        self.show_pointer();
        let (columns, lines) = match delta {
            MouseScrollDelta::LineDelta(x, y) => {
                let y = if cfg!(target_os = "macos") && y != 0.0 { y.signum() * y.abs().max(1.0) } else { y };
                if f64::from(y) * self.wheel_rest < 0.0 {
                    self.wheel_rest = 0.0;
                }
                (f64::from(x) * 3.0, f64::from(y) * 3.0)
            }
            MouseScrollDelta::PixelDelta(position) => {
                let (size, drawn, cell) = (self.window.inner_size(), self.layout.drawn(), self.cell());
                let cells = |pixels: f64, window: u32, drawn: u32, cell: u32| {
                    pixels * f64::from(drawn) / f64::from(window.max(1)) / f64::from(cell.max(1))
                };
                if position.x.abs() > 0.9 * position.x.hypot(position.y) {
                    (cells(position.x, size.width, drawn.0, cell.0), 0.0)
                } else {
                    (0.0, cells(position.y, size.height, drawn.1, cell.1))
                }
            }
        };
        self.wheel_rest_x += columns;
        let columns = self.wheel_rest_x.trunc() as i64;
        self.wheel_rest_x -= columns as f64;
        if columns != 0 && self.overlay.is_none() && !self.mods.contains(Mods::CTRL) {
            let target = self.pane_at_pointer().unwrap_or_else(|| self.model.active_pane());
            if self.reports_mouse(target) {
                let button = if columns > 0 { Button::Six } else { Button::Seven };
                for _ in 0..columns.unsigned_abs() {
                    self.report(target, MouseAction::Press, Some(button));
                }
            }
        }
        self.wheel_rest += lines;
        let lines = self.wheel_rest.trunc() as i64;
        self.wheel_rest -= lines as f64;
        if lines == 0 {
            return;
        }
        if self.overlay_wheel(lines) {
            return;
        }
        if self.mods.contains(Mods::CTRL) {
            self.wheel_rest = 0.0;
            self.run(if lines > 0 { Action::ZoomIn } else { Action::ZoomOut }, now);
            return;
        }
        let target = self.pane_at_pointer().unwrap_or_else(|| self.model.active_pane());
        if self.reports_mouse(target) {
            let button = if lines > 0 { Button::Four } else { Button::Five };
            for _ in 0..lines.unsigned_abs() {
                self.report(target, MouseAction::Press, Some(button));
            }
            return;
        }
        let Some(pane) = self.panes.get(&target) else { return };
        let arrows = {
            let terminal = pane.session.terminal();
            let modes = terminal.modes();
            (terminal.is_alternate() && modes.contains(Modes::ALTERNATE_SCROLL)).then(|| {
                let arrow: &[u8] = match (lines > 0, modes.contains(Modes::CURSOR_KEYS)) {
                    (true, false) => b"\x1b[A",
                    (true, true) => b"\x1bOA",
                    (false, false) => b"\x1b[B",
                    (false, true) => b"\x1bOB",
                };
                arrow.repeat(lines.unsigned_abs() as usize)
            })
        };
        if let Some(bytes) = arrows {
            pane.session.write(&bytes);
        } else {
            pane.session.terminal().scroll_viewport(-lines);
            self.update();
        }
    }
}
