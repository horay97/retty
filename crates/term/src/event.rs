use crate::Terminator;

/// Something the program asked for that the terminal cannot do on its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Bell,
    TitleChanged(String),
    /// OSC 7 and friends: a `file://` URL.
    WorkingDirectory(String),
    /// OSC 9;4: `state` 0 removes the indicator.
    Progress {
        state: u8,
        percent: Option<u8>,
    },
    Notification(Notification),
    /// OSC 52 or OSC 1337 Copy. `data` is `None` for a query.
    Clipboard {
        selection: String,
        data: Option<Vec<u8>>,
        terminator: Terminator,
    },
    /// OSC 5522, passed through as the raw request.
    KittyClipboard {
        request: String,
        terminator: Terminator,
    },
    /// OSC 133 A, B or I: the shell is at a prompt.
    CommandPrompt,
    CommandStarted {
        command: String,
    },
    CommandFinished {
        exit_code: Option<u8>,
    },
    /// CSI 8 t: resize the window to this many rows and columns; 0 keeps one.
    ResizeRequest {
        rows: u16,
        columns: u16,
    },
    /// The scrollback of the primary screen was erased.
    HistoryCleared,
    /// Mode 2026 turned on or off.
    SynchronizedOutput(bool),
    /// The primary or alternate screen became active.
    ScreenSwitched {
        alternate: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Notification {
    pub title: String,
    pub body: String,
    /// 0 low, 1 normal, 2 critical.
    pub urgency: u8,
    /// When to show it.
    pub occasion: NotifyWhen,
    /// Focus the terminal when the notification is clicked.
    pub focus: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NotifyWhen {
    #[default]
    Always,
    Unfocused,
    Invisible,
}
