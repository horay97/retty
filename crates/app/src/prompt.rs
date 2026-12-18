//! Status bar prompts and confirmations.

use retty_model::{Action, PaneId, TabId};
use retty_session::{SearchResult, SearchStatus};
use retty_terminal::SearchMode;
use winit::keyboard::NamedKey;

use retty_input::Mods;

use crate::Terminal;
use crate::keys::{word_end, word_start};
use crate::status::Prompt;

/// What the status bar's prompt is for.
pub(crate) enum Asking {
    Rename,
    /// Finding text in a pane.
    Find(PaneId),
}

/// What a confirmation asks to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Confirm {
    Pane(PaneId),
    Tab(TabId),
    Window,
    App,
    /// A paste into a pane that could run commands on its own.
    Paste(PaneId),
}

fn mode_tag(mode: SearchMode) -> &'static str {
    match mode {
        SearchMode::Regex => "[.*]",
        SearchMode::IgnoreCase => "[aa]",
        SearchMode::Exact => "[Aa]",
    }
}

fn next_mode(mode: SearchMode) -> SearchMode {
    match mode {
        SearchMode::Regex => SearchMode::IgnoreCase,
        SearchMode::IgnoreCase => SearchMode::Exact,
        SearchMode::Exact => SearchMode::Regex,
    }
}

impl Terminal {
    fn ask(&mut self, asking: Asking, label: String, text: String, note: String) {
        self.close_prompt();
        self.prompt = Some(Prompt { label, cursor: text.chars().count(), anchor: None, text, note });
        self.asking = Some(asking);
        self.compose_bar();
    }

    pub(crate) fn begin_rename(&mut self) {
        let text = self.tab_title(self.model.active_tab());
        self.ask(Asking::Rename, "rename-tab".into(), text, String::new());
    }

    pub(crate) fn begin_find(&mut self) {
        let pane = self.model.active_pane();
        let note = mode_tag(self.search_mode).to_owned();
        self.ask(Asking::Find(pane), "search".into(), String::new(), note);
    }

    pub(crate) fn ask_paste(&mut self, pane: PaneId, bytes: Vec<u8>, lines: usize) {
        if self.confirming().is_some() {
            return;
        }
        let detail = if lines == 1 {
            "1 line may run as a command.".to_owned()
        } else {
            format!("{lines} lines may run as commands.")
        };
        self.close_prompt();
        self.show_confirmation(Confirm::Paste(pane), &detail);
        self.paste = Some(bytes);
    }

    /// The programs other than an idle shell that `panes` run.
    pub(crate) fn running(&self, panes: &[PaneId]) -> Vec<String> {
        panes
            .iter()
            .filter_map(|pane| self.panes.get(pane))
            .filter(|pane| pane.session.has_running_process())
            .map(|pane| {
                pane.session.foreground_process_name().filter(|name| !name.is_empty()).unwrap_or("a process".into())
            })
            .collect()
    }

    /// Asks before `closing` ends programs that still run: a pane or tab
    /// only when it cannot be reopened or `confirm_close` is set, the window
    /// always. Closing the last pane or tab closes the window, so it asks as
    /// the window does.
    /// Returns whether it asked.
    pub(crate) fn ask_close(&mut self, closing: Confirm) -> bool {
        let tabs = &self.settings.tabs;
        let skip = tabs.undo_close_seconds > 0 && !tabs.confirm_close;
        let last_tab = self.model.tabs().len() == 1;
        let closing = match closing {
            Confirm::Pane(pane) if last_tab && self.model.tab_of(pane).is_some_and(|tab| tab.panes() == [pane]) => {
                Confirm::Window
            }
            Confirm::Tab(_) if last_tab => Confirm::Window,
            closing => closing,
        };
        let panes: Vec<PaneId> = match closing {
            Confirm::Pane(_) | Confirm::Tab(_) if skip => return false,
            Confirm::Pane(pane) => vec![pane],
            Confirm::Tab(id) => {
                self.model.tabs().iter().find(|tab| tab.id() == id).map_or_default(retty_model::Tab::panes)
            }
            Confirm::Window | Confirm::App => self.panes.keys().copied().collect(),
            Confirm::Paste(_) => return false,
        };
        let running = self.running(&panes);
        self.ask_running(closing, &running)
    }

    /// Asks before quitting ends the `running` programs of every window.
    pub(crate) fn ask_running(&mut self, closing: Confirm, running: &[String]) -> bool {
        let detail = match running {
            [] => return false,
            [name] => {
                let name: String = name.chars().filter(|c| !c.is_control()).collect();
                format!("{name} is still running.")
            }
            all => format!("{} processes are still running.", all.len()),
        };
        self.close_prompt();
        self.show_confirmation(closing, &detail);
        self.window.focus_window();
        true
    }

    /// Ends the prompt; a search stops and its pane returns to its output.
    fn close_prompt(&mut self) {
        if let Some(Asking::Find(pane)) = self.asking.take()
            && let Some(entry) = self.panes.get_mut(&pane)
        {
            entry.session.cancel_search();
            entry.view.search = None;
            entry.session.terminal().scroll_viewport_to_bottom();
        }
        if self.prompt.take().is_some() {
            self.relayout();
        }
    }

    /// Runs an editing action on the open prompt rather than on the pane;
    /// returns whether it did.
    pub(crate) fn prompt_action(&mut self, action: Action) -> bool {
        let Some(prompt) = &mut self.prompt else { return false };
        match action {
            Action::Paste | Action::PasteSelection => {
                if let Some(text) = self.clipboard.text(action == Action::PasteSelection) {
                    self.edit(None, &text);
                }
            }
            Action::SelectAll => {
                prompt.anchor = Some(0);
                prompt.cursor = prompt.text.chars().count();
                self.compose_bar();
            }
            Action::Copy => {
                if let Some(selected) = prompt.selection() {
                    let text = prompt.text.chars().skip(selected.start).take(selected.len()).collect();
                    self.clipboard.set_text(false, text);
                }
            }
            _ => return false,
        }
        true
    }

    /// Edits the prompt with a key press, or with typed text when `named`
    /// is `None`.
    pub(crate) fn edit(&mut self, named: Option<NamedKey>, text: &str) {
        let shift = self.mods.contains(retty_input::Mods::SHIFT);
        match (&self.asking, named) {
            (_, Some(NamedKey::Escape)) => return self.close_prompt(),
            (Some(Asking::Rename), Some(NamedKey::Enter)) => {
                let title = self.prompt.as_ref().map_or_default(|prompt| prompt.text.clone());
                self.model.rename(&title);
                return self.close_prompt();
            }
            (Some(Asking::Find(_)), Some(NamedKey::Enter)) => return self.run_find(shift),
            (Some(Asking::Find(_)), Some(NamedKey::Tab)) => {
                self.search_mode = next_mode(self.search_mode);
                return self.run_find(false);
            }
            _ => {}
        }
        let Some(prompt) = &mut self.prompt else { return };
        let mut chars: Vec<char> = prompt.text.chars().collect();
        let held = self.mods & (Mods::SHIFT | Mods::CTRL | Mods::ALT | Mods::SUPER);
        let mac = cfg!(target_os = "macos");
        let line = mac && held == Mods::SUPER;
        let word = held == if mac { Mods::ALT } else { Mods::CTRL };
        let typed = text.chars().any(|char| !char.is_control());
        let moves = matches!(named, Some(NamedKey::ArrowLeft | NamedKey::ArrowRight | NamedKey::Home | NamedKey::End));
        let deletes = matches!(named, Some(NamedKey::Backspace | NamedKey::Delete));
        let mut done = false;
        if typed || moves || deletes {
            let selected = prompt.selection().filter(|selected| selected.end <= chars.len());
            prompt.anchor = None;
            match (selected, named) {
                (None, _) => {}
                (Some(selected), Some(NamedKey::ArrowLeft)) if held.is_empty() => {
                    prompt.cursor = selected.start;
                    done = true;
                }
                (Some(selected), Some(NamedKey::ArrowRight)) if held.is_empty() => {
                    prompt.cursor = selected.end;
                    done = true;
                }
                (Some(_), _) if moves => {}
                (Some(selected), _) => {
                    chars.drain(selected.clone());
                    prompt.cursor = selected.start;
                    done = deletes;
                }
            }
        }
        let cursor = prompt.cursor.min(chars.len());
        match named {
            _ if done => {}
            Some(NamedKey::Backspace) if line => {
                chars.drain(..cursor);
                prompt.cursor = 0;
            }
            Some(NamedKey::Backspace) if word => {
                let start = word_start(&chars, cursor);
                chars.drain(start..cursor);
                prompt.cursor = start;
            }
            Some(NamedKey::ArrowLeft) if line => prompt.cursor = 0,
            Some(NamedKey::ArrowRight) if line => prompt.cursor = chars.len(),
            Some(NamedKey::ArrowLeft) if word => prompt.cursor = word_start(&chars, cursor),
            Some(NamedKey::ArrowRight) if word => prompt.cursor = word_end(&chars, cursor),
            Some(NamedKey::Backspace) if cursor > 0 => {
                chars.remove(cursor - 1);
                prompt.cursor = cursor - 1;
            }
            Some(NamedKey::Delete) if cursor < chars.len() => {
                chars.remove(cursor);
            }
            Some(NamedKey::ArrowLeft) => prompt.cursor = cursor.saturating_sub(1),
            Some(NamedKey::ArrowRight) => prompt.cursor = (cursor + 1).min(chars.len()),
            Some(NamedKey::Home) => prompt.cursor = 0,
            Some(NamedKey::End) => prompt.cursor = chars.len(),
            _ => {
                let typed: Vec<char> = text.chars().filter(|char| !char.is_control()).collect();
                prompt.cursor = cursor + typed.len();
                chars.splice(cursor..cursor, typed);
            }
        }
        let text: String = chars.into_iter().collect();
        let changed = text != prompt.text;
        prompt.text = text;
        if changed && matches!(self.asking, Some(Asking::Find(_))) {
            self.run_find(false);
        } else {
            self.compose_bar();
        }
    }

    /// Searches the pane for the prompt's text, or steps to the next match
    /// towards newer output when `newer`, else towards older.
    fn run_find(&mut self, newer: bool) {
        let Some(Asking::Find(pane)) = self.asking else { return };
        let text = self.prompt.as_ref().map_or_default(|prompt| prompt.text.clone());
        let Some(entry) = self.panes.get_mut(&pane) else { return self.close_prompt() };
        if text.is_empty() {
            entry.session.cancel_search();
            entry.view.search = None;
        } else {
            entry.session.find(&text, self.search_mode, newer);
        }
        let tag = mode_tag(self.search_mode);
        if let Some(prompt) = &mut self.prompt {
            tag.clone_into(&mut prompt.note);
        }
        self.compose_bar();
        self.update();
    }

    /// Shows a search's result: highlights and scrolls to its match and
    /// reports its position in the prompt.
    pub(crate) fn search_result(&mut self, pane: PaneId, result: &SearchResult) {
        if !matches!(self.asking, Some(Asking::Find(asked)) if asked == pane) {
            return;
        }
        let Some(entry) = self.panes.get_mut(&pane) else { return };
        entry.view.search = result.current;
        if let Some(found) = result.current {
            let mut terminal = entry.session.terminal();
            let top = terminal.viewport_top();
            let lines = terminal.lines() as u64;
            if found.start.row < top || found.end.row >= top + lines {
                terminal.scroll_viewport_to(found.start.row.saturating_sub(lines / 3));
            }
        }
        let status = match result.status {
            SearchStatus::Searching => "searching".to_owned(),
            SearchStatus::NoMatch => "no match".to_owned(),
            SearchStatus::NoMoreMatches => "no more matches".to_owned(),
            SearchStatus::InvalidRegex => "invalid regex".to_owned(),
            SearchStatus::Ready if result.total > 0 => format!("{}/{}", result.index, result.total),
            SearchStatus::Ready => String::new(),
        };
        let tag = mode_tag(self.search_mode);
        if let Some(prompt) = &mut self.prompt {
            prompt.note = if status.is_empty() { tag.to_owned() } else { format!("{tag} {status}") };
        }
        self.compose_bar();
        self.update();
    }
}
