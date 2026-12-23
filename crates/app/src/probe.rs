use std::sync::mpsc;
use std::time::Duration;

use retty_model::PaneId;
use retty_render::Text;
use winit::dpi::PhysicalPosition;
use winit::event::MouseScrollDelta;

use crate::{Keyboard, Terminal, Wake, layout::Placement};

#[derive(Debug)]
pub struct State {
    pub tabs: usize,
    pub active: PaneId,
    pub scale: (f64, f64),
    pub cell: (u32, u32),
    pub panes: Vec<PaneState>,
    pub focused: bool,
    pub confirming: Option<String>,
    /// The cursor last given to the input method, in window pixels.
    pub ime: Option<[u32; 4]>,
    pub pointer_hidden: bool,
    /// The frames started so far, each with a [`crate::FrameStage::Started`].
    pub frames: u64,
}

#[derive(Debug)]
pub struct PaneState {
    pub id: PaneId,
    pub pid: Option<u32>,
    pub visible: bool,
    pub placement: Placement,
    pub drawn: (usize, usize),
    pub grid: (usize, usize),
    pub frame: String,
    pub selected: Option<String>,
    pub found: bool,
    pub images: usize,
    pub scroll: u64,
    pub title: String,
    /// The cursor's column and line on the screen.
    pub cursor: (usize, usize),
    pub progress: Option<crate::progress::Bar>,
}

impl Keyboard {
    pub fn inspect(&self) -> Option<State> {
        let (send, receive) = mpsc::channel();
        self.0.send_event(Wake::Inspect(send)).ok()?;
        receive.recv_timeout(Duration::from_secs(5)).ok()
    }

    pub fn scroll(&self, lines: f32) -> bool {
        self.0.send_event(Wake::Wheel(MouseScrollDelta::LineDelta(0.0, lines))).is_ok()
    }

    /// Answers the open confirmation as Return or Esc would.
    pub fn answer(&self, yes: bool) -> bool {
        self.0.send_event(Wake::Answer(yes)).is_ok()
    }

    /// A trackpad's click stage: 2 is a force click.
    pub fn pressure(&self, stage: i64) -> bool {
        self.0.send_event(Wake::Pressure(stage)).is_ok()
    }

    /// A wheel tilted across by `columns` notches.
    pub fn tilt(&self, columns: f32) -> bool {
        self.0.send_event(Wake::Wheel(MouseScrollDelta::LineDelta(columns, 0.0))).is_ok()
    }

    /// A trackpad swipe of `x` by `y` window pixels.
    pub fn swipe(&self, x: f64, y: f64) -> bool {
        self.0.send_event(Wake::Wheel(MouseScrollDelta::PixelDelta(PhysicalPosition::new(x, y)))).is_ok()
    }

    pub fn paste(&self, text: String) -> bool {
        self.0.send_event(Wake::Paste(text)).is_ok()
    }

    pub fn resize(&self, width: u32, height: u32) -> bool {
        self.0.send_event(Wake::WindowSize(width, height)).is_ok()
    }
}

impl Terminal {
    pub(super) fn probe_state(&self) -> State {
        let panes = self
            .panes
            .iter()
            .map(|(&id, pane)| {
                let mut frame = String::new();
                for cell in pane.frame.cells() {
                    match &cell.text {
                        Text::Char(c) => frame.push(*c),
                        Text::Cluster(s) => frame.push_str(s),
                        Text::Shaped(shaped) => frame.push(shaped.text),
                        Text::None => frame.push(' '),
                    }
                }
                let term = pane.session.terminal();
                PaneState {
                    id,
                    pid: pane.session.pid(),
                    visible: pane.visible,
                    placement: pane.placement,
                    drawn: (pane.frame.lines(), pane.frame.columns()),
                    grid: (term.lines(), term.columns()),
                    frame,
                    selected: term.selection().map(|_| term.selected_text(false)),
                    found: pane.view.search.is_some(),
                    images: pane.frame.images().len(),
                    scroll: term.screen().top() - term.viewport_top(),
                    title: term.title().to_owned(),
                    cursor: (term.screen().cursor.x, term.screen().cursor.y),
                    progress: pane.progress.bar(std::time::Instant::now()),
                }
            })
            .collect();
        let size = self.window.inner_size();
        let drawn = self.layout.drawn();
        State {
            scale: (f64::from(size.width) / f64::from(drawn.0), f64::from(size.height) / f64::from(drawn.1)),
            tabs: self.model.tabs().len(),
            active: self.model.active_pane(),
            cell: self.cell(),
            panes,
            focused: self.window.has_focus(),
            confirming: self.confirming().map(|closing| format!("{closing:?}")),
            ime: self.ime_area,
            pointer_hidden: self.pointer_hidden,
            frames: self.frames,
        }
    }
}
