//! When to tell the desktop about a pane, and what to say.

use std::collections::HashMap;
use std::time::Duration;

use retty_config::NotifyWhen;
use retty_model::PaneId;
use winit::event_loop::EventLoopProxy;

use crate::Wake;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod mac;

#[cfg(target_os = "linux")]
use linux::Backend;
#[cfg(target_os = "macos")]
use mac::Backend;

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
struct Backend;

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
impl Backend {
    fn new(_proxy: EventLoopProxy<Wake>) -> Option<Self> {
        None
    }

    fn post(&self, _id: &str, _title: &str, _body: &str, _urgency: u8, _clickable: bool) {}
}

const KEPT: usize = 256;

/// Posts desktop notifications and remembers which pane a click on one
/// focuses.
pub(crate) struct Notifier {
    backend: Option<Backend>,
    next: u64,
    targets: HashMap<u64, PaneId>,
}

impl Notifier {
    pub(crate) fn new(proxy: EventLoopProxy<Wake>) -> Self {
        Self { backend: Backend::new(proxy), next: 0, targets: HashMap::new() }
    }

    /// Posts a notification; a click on it focuses its target.
    pub(crate) fn post(&mut self, Post { title, body, urgency, target }: &Post) {
        let Some(backend) = &self.backend else { return };
        self.next += 1;
        if let &Some(pane) = target {
            if self.targets.len() >= KEPT {
                let oldest = self.targets.keys().min().copied();
                oldest.map(|key| self.targets.remove(&key));
            }
            self.targets.insert(self.next, pane);
        }
        let id = format!("retty.{}.{}", std::process::id(), self.next);
        backend.post(&id, title, body, (*urgency).min(2), target.is_some());
    }

    /// The pane a clicked notification focuses.
    pub(crate) fn clicked(&mut self, key: u64) -> Option<PaneId> {
        self.targets.remove(&key)
    }
}

/// The key of a notification this process posted, from its identifier.
#[cfg_attr(not(any(target_os = "linux", target_os = "macos")), allow(dead_code))]
fn key(id: &str) -> Option<u64> {
    let (process, key) = id.strip_prefix("retty.")?.split_once('.')?;
    if process.parse::<u32>().ok()? != std::process::id() {
        return None;
    }
    key.parse().ok()
}

/// A notification to post.
pub(crate) struct Post {
    title: String,
    body: String,
    urgency: u8,
    /// The pane a click on it shows.
    target: Option<PaneId>,
}

/// What a pane tells the desktop about.
#[derive(Debug)]
pub(crate) enum Notice {
    Command { command: String, exit_code: Option<u8>, elapsed: Duration },
    Program(retty_terminal::Notification),
}

/// What the user can see of a pane.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Seen {
    /// Its tab is the one shown.
    pub tab_active: bool,
    /// It is its tab's active pane.
    pub pane_active: bool,
    /// The window has the keyboard.
    pub window_focused: bool,
    /// The window is on screen: not minimized or covered.
    pub window_visible: bool,
}

/// Whether a command that ran for `elapsed` notifies, as the settings say.
pub fn notify_command(when: NotifyWhen, minimum_seconds: u32, elapsed: Duration, seen: Seen) -> bool {
    if elapsed < Duration::from_secs(minimum_seconds.min(86_400).into()) {
        return false;
    }
    match when {
        NotifyWhen::Never => false,
        NotifyWhen::Always => true,
        NotifyWhen::Inactive => !seen.window_focused,
        NotifyWhen::Hidden => !(seen.tab_active && seen.window_focused && seen.window_visible),
    }
}

/// Whether a program's notification shows, as it asked (OSC 99 `o`).
pub fn notify_program(occasion: retty_terminal::NotifyWhen, seen: Seen) -> bool {
    match occasion {
        retty_terminal::NotifyWhen::Always => true,
        retty_terminal::NotifyWhen::Unfocused => !(seen.tab_active && seen.pane_active && seen.window_focused),
        retty_terminal::NotifyWhen::Invisible => !(seen.tab_active && seen.window_visible),
    }
}

/// The notification's title for a pane: its tab's title or number, and the
/// pane's number in the tab.
pub fn pane_label(tab_title: Option<&str>, tab_index: usize, pane_index: usize) -> String {
    let tab = tab_title.map_or_else(|| format!("Tab {}", tab_index + 1), str::to_owned);
    format!("retty — {tab} · Pane {}", pane_index + 1)
}

/// What a finished command says.
pub fn command_body(command: &str, exit_code: Option<u8>, elapsed: Duration) -> String {
    let status = match exit_code {
        None => "finished (exit status unknown)".to_owned(),
        Some(0) => "finished".to_owned(),
        Some(code) => format!("failed (exit {code})"),
    };
    format!("{command} — {status} in {}s", elapsed.as_secs())
}

impl crate::Terminal {
    fn seen(&self, pane: PaneId) -> Seen {
        Seen {
            tab_active: self.model.active_tab().contains(pane),
            pane_active: self.model.active_pane() == pane,
            window_focused: self.focused,
            window_visible: !self.occluded && !self.window.is_minimized().unwrap_or(false),
        }
    }

    /// The notification `notice` posts, if any.
    pub(crate) fn notice(&self, pane: PaneId, notice: Notice) -> Option<Post> {
        if self.model.is_closed(pane) || !self.panes.contains_key(&pane) {
            return None;
        }
        let seen = self.seen(pane);
        match notice {
            Notice::Command { command, exit_code, elapsed } => {
                let settings = &self.settings.notifications;
                notify_command(settings.when, settings.minimum_seconds, elapsed, seen).then(|| Post {
                    title: self.pane_label(pane),
                    body: command_body(&command, exit_code, elapsed),
                    urgency: 1,
                    target: Some(pane),
                })
            }
            Notice::Program(notification) => notify_program(notification.occasion, seen).then(|| Post {
                target: notification.focus.then_some(pane),
                title: notification.title,
                body: notification.body,
                urgency: notification.urgency,
            }),
        }
    }

    fn pane_label(&self, pane: PaneId) -> String {
        let tabs = self.model.tabs();
        let Some(index) = tabs.iter().position(|tab| tab.contains(pane)) else { return String::from("retty") };
        let panes = tabs[index].panes();
        pane_label(tabs[index].title(), index, panes.iter().position(|&each| each == pane).unwrap_or(0))
    }

    /// Shows `pane`, as a click on a notification about it asks.
    pub(crate) fn show_pane(&mut self, pane: PaneId) {
        if self.model.is_closed(pane) || !self.panes.contains_key(&pane) {
            return;
        }
        let before = self.model.active_pane();
        if self.model.focus(pane) {
            self.relayout();
            self.focus_moved(before);
        }
        self.window.set_minimized(false);
        self.window.focus_window();
        self.update();
    }
}
