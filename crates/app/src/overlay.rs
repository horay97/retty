//! The panels over the panes: the context menu, the menu bar's menus, the
//! keybindings help, About, close confirmations and the settings problems.

use std::time::Instant;

use retty_model::{Action, Chord, ChordKey, NamedKey as Named, PaneId};
use retty_render::{Frame, Grid};
use winit::keyboard::NamedKey;

use crate::Terminal;
use crate::panel::{self, Listing, Metrics, Row, Scene, Target};
use crate::prompt::Confirm;

const LOGO: &[u8] = include_bytes!("../../../assets/icons/512x512/retty.png");

/// A small terminal drawn into the screen over the panes.
pub(crate) struct Layer {
    pub(crate) terminal: retty_terminal::Terminal,
    pub(crate) frame: Frame,
    pub(crate) grid: Grid,
    /// Where its top left corner is drawn.
    pub(crate) origin: (u32, u32),
    /// What of it is drawn; `None` while hidden.
    pub(crate) rect: Option<[u32; 4]>,
}

impl Layer {
    pub(crate) fn new(grid: Grid) -> Self {
        Self {
            terminal: retty_terminal::Terminal::new(1, 1, 0),
            frame: Frame::default(),
            grid,
            origin: (0, 0),
            rect: None,
        }
    }

    /// Shows `bytes` drawn on a terminal of `size` lines and columns.
    pub(crate) fn show(&mut self, bytes: &[u8], size: (usize, usize), rect: [u32; 4]) {
        self.place(bytes, size, (rect[0], rect[1]), rect);
    }

    /// Shows `bytes` drawn on a terminal of `size` lines and columns at
    /// `origin`, showing what falls in `clip`.
    pub(crate) fn place(&mut self, bytes: &[u8], size: (usize, usize), origin: (u32, u32), clip: [u32; 4]) {
        if (self.terminal.lines(), self.terminal.columns()) != size {
            self.terminal.resize(size.0, size.1);
        }
        self.terminal.advance(bytes);
        self.origin = origin;
        self.rect = Some(clip);
    }

    /// Shows the logo filling `rect`, in cells of `cell` pixels.
    fn show_logo(&mut self, rect: [u32; 4], cell: (u32, u32)) {
        let size = (rect[3].div_ceil(cell.1.max(1)) as usize, rect[2].div_ceil(cell.0.max(1)) as usize);
        self.terminal = retty_terminal::Terminal::new(size.0.max(1), size.1.max(1), 0);
        self.terminal.set_cell_pixels(cell.0, cell.1);
        let image = retty_terminal::base64_encode(LOGO, true);
        let (width, height) = (rect[2], rect[3]);
        self.terminal.advance(
            format!("\x1b[?25l\x1b]1337;File=inline=1;width={width}px;height={height}px;doNotMoveCursor=1:{image}\x07")
                .as_bytes(),
        );
        while let Some(job) = self.terminal.next_decode_job() {
            self.terminal.finish_decode(job.id(), job.decode());
        }
        self.origin = (rect[0], rect[1]);
        self.rect = Some(rect);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Help,
    About,
    Confirm(Confirm),
    Problems,
    /// The context menu of a pane.
    Menu(PaneId),
    /// A menu of the menu bar, by its index in it.
    BarMenu(usize),
}

pub(crate) struct Overlay {
    pub(crate) kind: Kind,
    title: String,
    rows: Vec<Row>,
    /// What each row runs, for a menu.
    actions: Vec<Option<Action>>,
    /// The menu row lit by the pointer or the arrow keys.
    selected: Option<usize>,
    hovered: Option<Target>,
    offset: usize,
    listing: Option<Listing>,
    /// Where a menu opened, in texture pixels.
    anchor: (f32, f32),
    pub(crate) scene: Scene,
    pub(crate) layers: Vec<Layer>,
    pub(crate) logo: Option<Layer>,
}

/// How a chord reads on this platform: with the modifier symbols on macOS.
pub(crate) fn shortcut_text(chord: &Chord) -> String {
    if !cfg!(target_os = "macos") {
        return chord.to_string();
    }
    let mut text = String::new();
    for (held, symbol) in [(chord.ctrl, '⌃'), (chord.alt, '⌥'), (chord.shift, '⇧'), (chord.super_key, '⌘')] {
        if held {
            text.push(symbol);
        }
    }
    let key = match chord.key {
        ChordKey::Named(Named::Up) => "↑",
        ChordKey::Named(Named::Down) => "↓",
        ChordKey::Named(Named::Left) => "←",
        ChordKey::Named(Named::Right) => "→",
        ChordKey::Named(Named::PageUp) => "⇞",
        ChordKey::Named(Named::PageDown) => "⇟",
        ChordKey::Named(Named::Home) => "↖",
        ChordKey::Named(Named::End) => "↘",
        ChordKey::Named(Named::Delete) => "⌦",
        ChordKey::Named(Named::Backspace) => "⌫",
        ChordKey::Named(Named::Tab) => "⇥",
        ChordKey::Named(Named::Enter) => "↩",
        ChordKey::Named(Named::Escape) => "⎋",
        key => return text + &Chord::new(key).to_string(),
    };
    text + key
}

/// The sections of the help after the prefix bindings, and their actions.
const SECTIONS: [(&str, &[Action]); 4] = [
    (
        "WINDOWS / TABS",
        &[
            Action::NewWindow,
            Action::NewTab,
            Action::ClosePane,
            Action::CloseTab,
            Action::CloseWindow,
            Action::ReopenClosed,
            Action::RenameTab,
            Action::NextTab,
            Action::PreviousTab,
            Action::LastTab,
            Action::SplitLeft,
            Action::SplitRight,
            Action::SplitUp,
            Action::SplitDown,
            Action::NextPane,
            Action::PreviousPane,
            Action::FocusLeft,
            Action::FocusRight,
            Action::FocusUp,
            Action::FocusDown,
            Action::ResizeLeft,
            Action::ResizeRight,
            Action::ResizeUp,
            Action::ResizeDown,
            Action::ResizeMode,
        ],
    ),
    (
        "EDIT",
        &[
            Action::Copy,
            Action::Paste,
            Action::PasteSelection,
            Action::SelectAll,
            Action::Find,
            Action::ClearScrollback,
            Action::PreviousPrompt,
            Action::NextPrompt,
            Action::CopyLastOutput,
            Action::Settings,
        ],
    ),
    ("VIEW", &[Action::ZoomIn, Action::ZoomOut, Action::ZoomReset, Action::Fullscreen, Action::ToggleMenuBar]),
    ("APP", &[Action::ShowKeybindings, Action::About, Action::SendPrefix, Action::Quit]),
];

/// The prefix bindings in the order the help lists them.
const PREFIX_ORDER: [Action; 9] = [
    Action::NewTab,
    Action::SplitRight,
    Action::SplitDown,
    Action::ClosePane,
    Action::NextPane,
    Action::ResizeMode,
    Action::RenameTab,
    Action::SendPrefix,
    Action::ShowKeybindings,
];

impl Terminal {
    fn hint(&self, action: Action) -> String {
        self.settings.keys.shortcuts.get(&action).and_then(|shortcut| shortcut.0.as_ref()).map_or_else(
            || {
                self.settings
                    .keys
                    .prefix_bound()
                    .find(|(_, bound)| *bound == action)
                    .map_or_else(String::new, |(key, _)| format!("{} {key}", self.settings.keys.prefix))
            },
            shortcut_text,
        )
    }

    fn metrics(&self) -> Metrics {
        let scale = if self.font.low_resolution { 1.0 } else { self.window.scale_factor() as f32 };
        Metrics { cell: self.cell(), line: (scale.round() as u32).max(1), scale }
    }

    fn open_overlay(&mut self, kind: Kind, title: &str, rows: Vec<Row>, actions: Vec<Option<Action>>) {
        let (layers, logo) =
            self.overlay.take().map_or_else(Default::default, |overlay| (overlay.layers, overlay.logo));
        self.overlay = Some(Overlay {
            kind,
            title: title.to_owned(),
            rows,
            actions,
            selected: None,
            hovered: None,
            offset: 0,
            listing: None,
            anchor: self.pointer.unwrap_or_default(),
            scene: Scene::default(),
            layers,
            logo,
        });
        self.place_overlay();
    }

    pub(crate) fn close_overlay(&mut self) {
        self.paste = None;
        if self.overlay.take().is_some() {
            self.compose_menu_bar();
            self.update();
        }
    }

    /// Lays the panel out and writes it anew.
    pub(crate) fn place_overlay(&mut self) {
        let metrics = self.metrics();
        let palette = self.palette();
        let (width, height) = self.layout.drawn();
        let area = [0, 0, width, height];
        let Some(overlay) = &mut self.overlay else { return };
        let scene = match overlay.kind {
            Kind::Menu(_) | Kind::BarMenu(_) => {
                let anchor = (overlay.anchor.0 as u32, overlay.anchor.1 as u32);
                panel::menu(&overlay.rows, overlay.selected, anchor, area, metrics, &palette)
            }
            Kind::Help | Kind::Problems => {
                let (scene, listing) =
                    panel::listing(&overlay.title, &overlay.rows, overlay.offset, area, metrics, &palette);
                overlay.offset = listing.offset;
                overlay.listing = Some(listing);
                scene
            }
            Kind::About => {
                let version = format!("v{}", env!("RETTY_VERSION"));
                panel::about(&version, overlay.hovered, area, metrics, &palette)
            }
            Kind::Confirm(closing) => {
                let (question, label) = match closing {
                    Confirm::Pane(_) => ("Close pane?", "Close"),
                    Confirm::Tab(_) => ("Close tab?", "Close"),
                    Confirm::Window => ("Close window?", "Close"),
                    Confirm::App => ("Quit retty?", "Quit"),
                    Confirm::Paste(_) => ("Paste?", "Paste"),
                };
                panel::confirmation(question, &overlay.title, label, overlay.hovered, area, metrics, &palette)
            }
        };
        while overlay.layers.len() < scene.blocks.len() {
            overlay.layers.push(Layer::new(self.renderer.grid(&self.gpu.device)));
        }
        for (index, layer) in overlay.layers.iter_mut().enumerate() {
            match scene.blocks.get(index) {
                Some(block) => layer.place(&block.bytes, block.size, block.origin, block.clip),
                None => layer.rect = None,
            }
        }
        match scene.logo {
            Some(rect) if overlay.logo.as_ref().is_none_or(|logo| logo.rect != Some(rect)) => {
                let mut logo = Layer::new(self.renderer.grid(&self.gpu.device));
                logo.show_logo(rect, metrics.cell);
                overlay.logo = Some(logo);
            }
            Some(_) => {}
            None => overlay.logo = None,
        }
        overlay.scene = scene;
        self.compose_menu_bar();
        self.update();
    }

    /// Shows the active pane's grid size for a moment.
    pub(crate) fn show_size(&mut self, now: Instant) {
        if !self.settings.window.show_size {
            return;
        }
        let Some(pane) = self.panes.get(&self.model.active_pane()) else { return };
        let (lines, columns) = pane.placement.grid;
        self.size_label.show(format!("{columns}x{lines}"), now);
        self.window.request_redraw();
    }

    /// The help's rows: the prefix bindings, then the shortcuts by section.
    fn help_rows(&self) -> Vec<Row> {
        let keys = &self.settings.keys;
        let prefix = keys.prefix;
        let bound = |action: Action| keys.prefix_bindings.get(&action).and_then(|key| key.0);
        let mut rows = vec![Row::Heading(format!("PREFIX ({prefix}) then…")), Row::binding(prefix, "Last tab")];
        let others = keys
            .prefix_bound()
            .map(|(_, action)| action)
            .filter(|action| !PREFIX_ORDER.contains(action) && *action != Action::PreviousPane);
        for action in PREFIX_ORDER.into_iter().chain(others) {
            match action {
                Action::NextPane => {
                    match (bound(Action::NextPane), bound(Action::PreviousPane)) {
                        (Some(next), Some(previous)) => {
                            rows.push(Row::binding(format!("{next} / {previous}"), "Next / previous pane"));
                        }
                        (next, previous) => {
                            rows.extend(next.map(|key| Row::binding(key, Action::NextPane.help())));
                            rows.extend(previous.map(|key| Row::binding(key, Action::PreviousPane.help())));
                        }
                    }
                    rows.push(Row::binding("↑ ↓ ← →", "Select pane by direction"));
                }
                Action::ClosePane => rows.extend(bound(action).map(|key| Row::binding(key, "Close active pane"))),
                _ => rows.extend(bound(action).map(|key| Row::binding(key, action.help()))),
            }
            if action == Action::NewTab {
                rows.push(Row::binding("1 – 9", "Select tab by number"));
            }
        }
        let mac = cfg!(target_os = "macos");
        for (section, actions) in SECTIONS {
            let mut entries = Vec::new();
            for &action in actions {
                let hidden = mac && matches!(action, Action::Fullscreen | Action::ToggleMenuBar);
                let chord = keys.shortcuts.get(&action).and_then(|shortcut| shortcut.0.as_ref());
                if let Some(chord) = chord.filter(|_| !hidden) {
                    entries.push(Row::binding(shortcut_text(chord), action.help()));
                }
                match action {
                    Action::CloseTab => {
                        entries.push(Row::binding(if mac { "⌘ 1 – 9" } else { "Alt 1 – 9" }, "Select tab by number"));
                    }
                    Action::Find if chord.is_some() => {
                        entries.push(Row::binding("⏎ / ⇧ ⏎", "Next / previous match (in find)"));
                        entries.push(Row::binding("⇥", "Cycle find mode: regex / no-case / case"));
                    }
                    _ => {}
                }
            }
            if !entries.is_empty() {
                rows.push(Row::Heading(section.to_owned()));
                rows.extend(entries);
            }
        }
        rows
    }

    pub(crate) fn show_help(&mut self) {
        let rows = self.help_rows();
        self.open_overlay(Kind::Help, "Keybindings", rows, Vec::new());
    }

    pub(crate) fn show_about(&mut self) {
        self.open_overlay(Kind::About, "", Vec::new(), Vec::new());
    }

    pub(crate) fn show_confirmation(&mut self, closing: Confirm, detail: &str) {
        self.dragging = None;
        self.pending_click = None;
        self.pending_link = None;
        self.autoscroll_at = None;
        self.hover_scrollbar(None);
        self.open_overlay(Kind::Confirm(closing), detail, Vec::new(), Vec::new());
    }

    pub(crate) fn confirming(&self) -> Option<Confirm> {
        match self.overlay.as_ref()?.kind {
            Kind::Confirm(closing) => Some(closing),
            _ => None,
        }
    }

    /// Lists what was wrong with the saved settings and profile.
    pub(crate) fn show_problems(&mut self, problems: Vec<String>) {
        let mut rows = vec![Row::Heading("These values were left at their defaults:".into())];
        rows.extend(problems.into_iter().map(Row::Text));
        self.open_overlay(Kind::Problems, "Settings", rows, Vec::new());
    }

    /// Opens the context menu of `pane` at the pointer.
    pub(crate) fn show_menu(&mut self, pane: PaneId) {
        let copyable = self.can_copy(pane);
        let mut rows = Vec::new();
        let mut actions = Vec::new();
        for entry in [
            Some(Action::Copy),
            Some(Action::Paste),
            Some(Action::SelectAll),
            None,
            Some(Action::SplitRight),
            Some(Action::SplitDown),
            None,
            Some(Action::Find),
            Some(Action::ClearScrollback),
            None,
            Some(Action::ClosePane),
        ] {
            rows.push(match entry {
                Some(action) => Row::Item {
                    label: action.label().to_owned(),
                    hint: self.hint(action),
                    enabled: action != Action::Copy || copyable,
                },
                None => Row::Separator,
            });
            actions.push(entry);
        }
        self.open_overlay(Kind::Menu(pane), "", rows, actions);
    }

    /// Opens the menu bar's menu at `index` under its title, or closes it
    /// when it is open.
    pub(crate) fn toggle_bar_menu(&mut self, index: usize) {
        if self.overlay.as_ref().is_some_and(|overlay| overlay.kind == Kind::BarMenu(index)) {
            self.close_overlay();
        } else {
            self.show_bar_menu(index);
        }
    }

    fn show_bar_menu(&mut self, index: usize) {
        let (Some(rect), Some(title)) = (self.menu_bar.layer.rect, self.menu_bar.titles.get(index)) else { return };
        let anchor = ((rect[0] + title.start as u32 * self.cell().0) as f32, (rect[1] + rect[3]) as f32);
        let copyable = self.can_copy(self.model.active_pane());
        let entries = crate::menus::entries(index);
        let rows = entries
            .iter()
            .map(|entry| match entry {
                Some(action) => Row::Item {
                    label: action.label().to_owned(),
                    hint: self.hint(*action),
                    enabled: *action != Action::Copy || copyable,
                },
                None => Row::Separator,
            })
            .collect();
        self.open_overlay(Kind::BarMenu(index), "", rows, entries);
        if let Some(overlay) = &mut self.overlay {
            overlay.anchor = anchor;
        }
        self.place_overlay();
    }

    /// What of the panel is under the pointer.
    fn overlay_target(&self) -> Option<Target> {
        let (overlay, (x, y)) = (self.overlay.as_ref()?, self.pointer?);
        overlay.scene.target_at(x as u32, y as u32)
    }

    /// Whether the pointer is over the open panel's box.
    pub(crate) fn pointer_in_overlay(&self) -> bool {
        let (Some(overlay), Some((x, y))) = (&self.overlay, self.pointer) else { return false };
        overlay.scene.contains(x as u32, y as u32)
    }

    fn choose(&mut self, row: usize, now: Instant) {
        let Some(overlay) = self.overlay.take() else { return };
        self.compose_menu_bar();
        self.update();
        let Some(Some(action)) = overlay.actions.get(row).filter(|_| overlay.rows[row].selectable()) else { return };
        if let Kind::Menu(pane) = overlay.kind {
            let before = self.model.active_pane();
            if self.model.focus(pane) {
                self.relayout();
                self.focus_moved(before);
            }
        }
        self.run(*action, now);
    }

    /// A key while a panel is open; returns whether the panel took it.
    pub(crate) fn overlay_key(&mut self, named: Option<NamedKey>, now: Instant) -> bool {
        let Some(overlay) = &mut self.overlay else { return false };
        if matches!(named, Some(NamedKey::Shift | NamedKey::Control | NamedKey::Alt | NamedKey::Super)) {
            return true;
        }
        match overlay.kind {
            Kind::BarMenu(index) if matches!(named, Some(NamedKey::ArrowLeft | NamedKey::ArrowRight)) => {
                let count = crate::menus::MENUS.len();
                let next = if named == Some(NamedKey::ArrowLeft) { index + count - 1 } else { index + 1 } % count;
                self.show_bar_menu(next);
            }
            Kind::Menu(_) | Kind::BarMenu(_) => match named {
                Some(NamedKey::Escape) => self.close_overlay(),
                Some(NamedKey::Enter) => {
                    if let Some(row) = overlay.selected {
                        self.choose(row, now);
                    }
                }
                Some(NamedKey::ArrowDown) => {
                    overlay.selected = panel::step(&overlay.rows, overlay.selected, 1);
                    self.place_overlay();
                }
                Some(NamedKey::ArrowUp) => {
                    overlay.selected = panel::step(&overlay.rows, overlay.selected, -1);
                    self.place_overlay();
                }
                _ => {}
            },
            Kind::About => {
                if named == Some(NamedKey::Escape) {
                    self.close_overlay();
                }
            }
            Kind::Confirm(closing) => match named {
                Some(NamedKey::Escape) => self.close_overlay(),
                Some(NamedKey::Enter) => self.confirmed(closing),
                _ => {}
            },
            Kind::Help | Kind::Problems => {
                let Listing { offset, last, page } = overlay.listing.unwrap_or(Listing { offset: 0, last: 0, page: 1 });
                let step = page.saturating_sub(1).max(1);
                let to = match named.filter(|_| last > 0) {
                    Some(NamedKey::ArrowDown) => offset + 1,
                    Some(NamedKey::ArrowUp) => offset.saturating_sub(1),
                    Some(NamedKey::PageDown) => offset + step,
                    Some(NamedKey::PageUp) => offset.saturating_sub(step),
                    Some(NamedKey::Home) => 0,
                    Some(NamedKey::End) => last,
                    _ => {
                        self.close_overlay();
                        return true;
                    }
                };
                overlay.offset = to;
                self.place_overlay();
            }
        }
        true
    }

    /// A press while a panel is open; returns whether the panel took it.
    pub(crate) fn overlay_press(&mut self, left: bool, now: Instant) -> bool {
        let Some(overlay) = &self.overlay else { return false };
        match (overlay.kind, self.overlay_target()) {
            (Kind::Menu(_) | Kind::BarMenu(_), Some(Target::Row(row))) if left => self.choose(row, now),
            (Kind::About, Some(Target::Close)) | (Kind::Confirm(_), Some(Target::Cancel)) if left => {
                self.close_overlay();
            }
            (Kind::About, Some(Target::Link(index))) if left => crate::mouse::open(panel::LINKS[index], None),
            (Kind::Confirm(closing), Some(Target::Confirm)) if left => self.confirmed(closing),
            (Kind::About | Kind::Confirm(_), _) => {}
            _ => self.close_overlay(),
        }
        true
    }

    /// Lights what of the panel is under the pointer.
    pub(crate) fn overlay_hover(&mut self) {
        if let (Some(Kind::BarMenu(open)), Some(index)) =
            (self.overlay.as_ref().map(|overlay| overlay.kind), self.menu_at_pointer())
            && index != open
        {
            self.show_bar_menu(index);
            return;
        }
        let target = self.overlay_target();
        let Some(overlay) = &mut self.overlay else { return };
        let changed = match overlay.kind {
            Kind::Menu(_) | Kind::BarMenu(_) => {
                let row = match target {
                    Some(Target::Row(row)) => Some(row).filter(|&row| overlay.rows[row].selectable()),
                    _ => None,
                };
                std::mem::replace(&mut overlay.selected, row) != row
            }
            Kind::About | Kind::Confirm(_) => std::mem::replace(&mut overlay.hovered, target) != target,
            Kind::Help | Kind::Problems => false,
        };
        if changed {
            self.place_overlay();
        }
    }

    /// Scrolls a listing by `lines`; returns whether a panel took the wheel.
    pub(crate) fn overlay_wheel(&mut self, lines: i64) -> bool {
        let Some(overlay) = &mut self.overlay else { return false };
        if matches!(overlay.kind, Kind::Help | Kind::Problems) {
            overlay.offset = overlay.offset.saturating_add_signed(-lines as isize);
            self.place_overlay();
        }
        true
    }
}
