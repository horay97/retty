use retty_input::{MouseReporter, SelectionGesture, encode_focus};
use retty_model::PaneId;
use retty_render::{Frame, Grid, View};
use retty_session::{Command, Options, Session, SessionEvent};
use retty_terminal::{Modes, Rgb};
use winit::event_loop::EventLoopProxy;

use crate::Wake;
use crate::clipboard::SystemClipboard;
use crate::layout::Placement;
use crate::notify::Notice;
use crate::progress::Progress;
use crate::scrollbar::Scrollbar;

/// A pane's session and what is drawn of it.
pub(crate) struct Pane {
    pub(crate) session: Session,
    pub(crate) frame: Frame,
    pub(crate) view: View,
    pub(crate) grid: Grid,
    /// The title its program set.
    pub(crate) title: Option<String>,
    /// The name of the program in the foreground.
    pub(crate) program: Option<String>,
    pub(crate) placement: Placement,
    pub(crate) scrollbar: Scrollbar,
    pub(crate) progress: Progress,
    /// Whether its tab is the window's active one.
    pub(crate) visible: bool,
    pub(crate) gesture: SelectionGesture,
    pub(crate) reporter: MouseReporter,
}

impl Pane {
    /// Starts `command` in a pane of `placement`, with the default colors
    /// of `scheme`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn spawn(
        id: PaneId,
        proxy: &EventLoopProxy<Wake>,
        options: Options,
        scheme: impl Iterator<Item = (retty_terminal::ColorSlot, Rgb)>,
        command: &Command,
        grid: Grid,
        placement: Placement,
        clipboard: SystemClipboard,
        contents: Option<&[u8]>,
    ) -> Self {
        let proxy = proxy.clone();
        let mut session = Session::new(options, Box::new(clipboard), move |event| {
            let wake = match event {
                SessionEvent::Output => Wake::Output(id),
                SessionEvent::Title(title) => Wake::Title(id, title),
                SessionEvent::Exited(_) => Wake::Exited(id),
                SessionEvent::Activity => Wake::Activity(id),
                SessionEvent::Bell => Wake::Bell(id),
                SessionEvent::Progress { state, percent } => Wake::Progress(id, state, percent),
                SessionEvent::ResizeRequest { rows, columns } => Wake::Resize(id, rows, columns),
                SessionEvent::Search(result) => Wake::Search(id, result),
                SessionEvent::Notification(notification) => Wake::Notice(id, Notice::Program(notification)),
                SessionEvent::CommandCompleted { command, exit_code, elapsed } => {
                    Wake::Notice(id, Notice::Command { command, exit_code, elapsed })
                }
                _ => return,
            };
            let _ = proxy.send_event(wake);
        });
        {
            let mut terminal = session.terminal();
            for (slot, color) in scheme {
                terminal.colors_mut().set_default(slot, Some(color));
            }
        }
        if let Some(contents) = contents
            && let Err(error) = session.restore(contents)
        {
            eprintln!("retty: cannot restore a pane's contents: {error}");
        }
        session.run(command);
        Self {
            session,
            frame: Frame::default(),
            view: View::default(),
            grid,
            title: None,
            program: command.program.file_name().map(|name| name.to_string_lossy().into_owned()),
            placement,
            scrollbar: Scrollbar::default(),
            progress: Progress::default(),
            visible: true,
            gesture: SelectionGesture::default(),
            reporter: MouseReporter::default(),
        }
    }

    /// Moves the pane, resizing its terminal when its grid changes.
    pub(crate) fn place(&mut self, placement: Placement) {
        if placement.grid != self.placement.grid {
            self.session.resize(placement.grid.0, placement.grid.1);
        }
        self.placement = placement;
    }

    /// Tells the program the pane gained or lost focus, if it asked to know.
    pub(crate) fn report_focus(&self, focused: bool) {
        if self.session.terminal().modes().contains(Modes::FOCUS_EVENTS) {
            let mut bytes = Vec::new();
            encode_focus(focused, &mut bytes);
            self.session.write(&bytes);
        }
    }
}
