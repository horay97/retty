use std::collections::BTreeMap;

use retty_model::{Action, Chord};
use serde::{Deserialize, Deserializer, Serialize};

use crate::values::{font_size, frame_skip, quality, scrollback, seconds, tab_width, undo_timeout};
use crate::{Profile, lenient};

/// Everything the app keeps between runs apart from the session: the
/// profile with the changes made to it, and how the app behaves.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct Settings {
    /// The profile the appearance starts from, built-in or custom.
    pub profile: String,
    /// Changes made to the profile's values, in the profile's layout.
    pub appearance: toml::Table,
    /// The target font size in logical pixels.
    #[serde(deserialize_with = "font_size")]
    pub font_size: u8,
    pub terminal: Terminal,
    pub clipboard: Clipboard,
    pub window: Window,
    pub tabs: Tabs,
    pub bell: Bell,
    pub notifications: Notifications,
    pub status_bar: StatusBar,
    pub performance: Performance,
    pub keys: Keys,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            profile: "Simple".to_owned(),
            appearance: toml::Table::new(),
            font_size: Self::DEFAULT_FONT_SIZE,
            terminal: Terminal::default(),
            clipboard: Clipboard::default(),
            window: Window::default(),
            tabs: Tabs::default(),
            bell: Bell::default(),
            notifications: Notifications::default(),
            status_bar: StatusBar::default(),
            performance: Performance::default(),
            keys: Keys::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScrollbarVisibility {
    #[default]
    Automatic,
    Always,
    Hidden,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CursorShape {
    #[default]
    Block,
    Bar,
    Underline,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct Terminal {
    #[serde(deserialize_with = "scrollback")]
    pub scrollback_lines: u32,
    pub scrollbar_visibility: ScrollbarVisibility,
    pub cursor_shape: CursorShape,
    pub cursor_blink: bool,
    /// Hides the mouse pointer from a key press until the mouse is used.
    pub hide_pointer_while_typing: bool,
    /// Runs this through `/bin/sh -c` instead of the login shell.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// Marks prompts and commands in new bash and zsh shells.
    pub shell_integration: bool,
}

impl Default for Terminal {
    fn default() -> Self {
        Self {
            scrollback_lines: 10_000,
            scrollbar_visibility: ScrollbarVisibility::Automatic,
            cursor_shape: CursorShape::Block,
            cursor_blink: false,
            hide_pointer_while_typing: false,
            command: None,
            shell_integration: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct Clipboard {
    /// Copies selected text for middle-click and Paste Selection.
    pub copy_on_select: bool,
    pub trim_trailing_spaces: bool,
    /// Lets programs read the clipboard with OSC 52.
    pub allow_read: bool,
}

impl Default for Clipboard {
    fn default() -> Self {
        Self { copy_on_select: true, trim_trailing_spaces: false, allow_read: false }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct Window {
    /// Shows the menu bar where windows have one (not on macOS).
    pub menu_bar: bool,
    /// Shows the grid size while the window is resized.
    pub show_size: bool,
    /// Lets programs resize the window (CSI 8 t).
    pub allow_resize: bool,
}

impl Default for Window {
    fn default() -> Self {
        Self { menu_bar: !cfg!(target_os = "macos"), show_size: true, allow_resize: false }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct Tabs {
    /// Starts new windows, tabs and panes in the active pane's directory.
    pub inherit_directory: bool,
    /// How long a closed tab or pane keeps running so that it can be
    /// reopened, in seconds; 0 closes at once.
    #[serde(deserialize_with = "undo_timeout")]
    pub undo_close_seconds: u32,
    /// Asks before closing a pane or tab with a running program even when it
    /// can be reopened.
    pub confirm_close: bool,
    /// Restores each pane's scrollback on relaunch.
    pub restore_scrollback: bool,
}

impl Default for Tabs {
    fn default() -> Self {
        Self { inherit_directory: true, undo_close_seconds: 5, confirm_close: false, restore_scrollback: false }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct Bell {
    pub visual: bool,
    pub audible: bool,
}

impl Default for Bell {
    fn default() -> Self {
        Self { visual: true, audible: true }
    }
}

/// When a finished command posts a notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NotifyWhen {
    /// When its pane is hidden or its window is inactive.
    #[default]
    Hidden,
    /// When the app is inactive.
    Inactive,
    Always,
    Never,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct Notifications {
    pub when: NotifyWhen,
    /// Commands that finish sooner do not notify.
    #[serde(deserialize_with = "seconds")]
    pub minimum_seconds: u32,
}

impl Default for Notifications {
    fn default() -> Self {
        Self { when: NotifyWhen::Hidden, minimum_seconds: 10 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StatusBarPosition {
    #[default]
    Bottom,
    Top,
    Hidden,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TabStyle {
    #[default]
    Filled,
    Inverted,
    Underline,
    Bold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TabTitle {
    #[default]
    Full,
    /// The last part of a path.
    LastPart,
}

/// How the status bar shows the date, for 31 December 2026.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DateFormat {
    #[default]
    #[serde(rename = "31/12")]
    DayMonth,
    #[serde(rename = "12/31")]
    MonthDay,
    #[serde(rename = "2026-12-31")]
    Iso,
    #[serde(rename = "Thu 31 Dec")]
    Weekday,
    #[serde(rename = "off")]
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TimeFormat {
    #[default]
    #[serde(rename = "24h")]
    Hours24,
    #[serde(rename = "12h")]
    Hours12,
    #[serde(rename = "off")]
    Off,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct StatusBar {
    /// Replaces the status bar with tabs in the title bar on macOS, or at the top on Linux,
    /// shown once there are two.
    pub classic_tabs: bool,
    pub position: StatusBarPosition,
    pub active_tab: TabStyle,
    pub tab_numbers: bool,
    /// Marks tabs with activity and the last tab.
    pub tab_flags: bool,
    pub tab_title: TabTitle,
    /// The widest a tab gets, in columns; 0 for no limit.
    #[serde(deserialize_with = "tab_width")]
    pub tab_max_width: u32,
    pub date: DateFormat,
    pub time: TimeFormat,
}

impl Default for StatusBar {
    fn default() -> Self {
        Self {
            classic_tabs: true,
            position: StatusBarPosition::Bottom,
            active_tab: TabStyle::Filled,
            tab_numbers: true,
            tab_flags: true,
            tab_title: TabTitle::Full,
            tab_max_width: 0,
            date: DateFormat::DayMonth,
            time: TimeFormat::Hours24,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct Performance {
    /// Draws the animated effects every this many refreshes.
    #[serde(deserialize_with = "frame_skip")]
    pub effects_frame_skip: u8,
    /// The resolution of the CRT passes relative to the window's.
    #[serde(deserialize_with = "quality")]
    pub texture_quality: u8,
    #[serde(deserialize_with = "quality")]
    pub bloom_quality: u8,
    #[serde(deserialize_with = "quality")]
    pub burn_in_quality: u8,
}

impl Default for Performance {
    fn default() -> Self {
        Self { effects_frame_skip: 3, texture_quality: 100, bloom_quality: 50, burn_in_quality: 50 }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct Keys {
    /// The key that starts a prefix binding.
    #[serde(deserialize_with = "key_char")]
    pub prefix: char,
    /// The shortcut for each action, such as `Ctrl+Shift+T`.
    pub shortcuts: BTreeMap<Action, Shortcut>,
    /// The key typed after the prefix for each action.
    pub prefix_bindings: BTreeMap<Action, PrefixKey>,
}

impl Default for Keys {
    fn default() -> Self {
        let prefix_bindings = [
            (Action::NewTab, 'c'),
            (Action::SplitRight, 'h'),
            (Action::SplitDown, 'v'),
            (Action::ClosePane, 'x'),
            (Action::NextPane, 'n'),
            (Action::PreviousPane, 'p'),
            (Action::ResizeMode, 'r'),
            (Action::RenameTab, ','),
            (Action::SendPrefix, 'e'),
            (Action::ShowKeybindings, '?'),
        ];
        let mac = cfg!(target_os = "macos");
        let shortcuts = [
            (Action::NewWindow, if mac { "Super+N" } else { "Ctrl+Shift+N" }),
            (Action::NewTab, if mac { "Super+T" } else { "Ctrl+Shift+T" }),
            (Action::ClosePane, if mac { "Super+W" } else { "" }),
            (Action::CloseTab, if mac { "Alt+Super+W" } else { "Ctrl+Shift+W" }),
            (Action::CloseWindow, if mac { "Shift+Super+W" } else { "" }),
            (Action::ReopenClosed, if mac { "Super+Z" } else { "Ctrl+Shift+Z" }),
            (Action::RenameTab, if mac { "Shift+Super+R" } else { "Ctrl+Shift+R" }),
            (Action::SplitRight, if mac { "Super+D" } else { "" }),
            (Action::SplitDown, if mac { "Shift+Super+D" } else { "" }),
            (Action::Copy, if mac { "Super+C" } else { "Ctrl+Shift+C" }),
            (Action::Paste, if mac { "Super+V" } else { "Ctrl+Shift+V" }),
            (Action::PasteSelection, if mac { "Shift+Super+V" } else { "Shift+Insert" }),
            (Action::SelectAll, if mac { "Super+A" } else { "Ctrl+Shift+A" }),
            (Action::Find, if mac { "Super+F" } else { "Ctrl+Shift+F" }),
            (Action::ClearScrollback, if mac { "Super+K" } else { "Ctrl+Shift+K" }),
            (Action::PreviousPrompt, if mac { "Super+Up" } else { "Ctrl+Shift+Up" }),
            (Action::NextPrompt, if mac { "Super+Down" } else { "Ctrl+Shift+Down" }),
            (Action::CopyLastOutput, if mac { "Shift+Super+Up" } else { "Ctrl+Alt+Shift+Up" }),
            (Action::ZoomIn, if mac { "Super+=" } else { "Ctrl+=" }),
            (Action::ZoomOut, if mac { "Super+-" } else { "Ctrl+-" }),
            (Action::ZoomReset, if mac { "Super+0" } else { "Ctrl+0" }),
            (Action::Fullscreen, if mac { "Ctrl+Super+F" } else { "F11" }),
            (Action::ToggleMenuBar, if mac { "" } else { "Ctrl+Shift+M" }),
            (Action::Settings, if mac { "Super+," } else { "Ctrl+," }),
            (Action::Quit, if mac { "Super+Q" } else { "Ctrl+Shift+Q" }),
        ];
        Self {
            prefix: '`',
            shortcuts: shortcuts.into_iter().map(|(action, chord)| (action, Shortcut(chord.parse().ok()))).collect(),
            prefix_bindings: prefix_bindings.into_iter().map(|(action, key)| (action, PrefixKey(Some(key)))).collect(),
        }
    }
}

impl Keys {
    /// The action bound to `chord`.
    pub fn action(&self, chord: &Chord) -> Option<Action> {
        self.shortcuts.iter().find(|(_, shortcut)| shortcut.0.as_ref() == Some(chord)).map(|(action, _)| *action)
    }

    /// The actions that have a key after the prefix.
    pub fn prefix_bound(&self) -> impl Iterator<Item = (char, Action)> {
        self.prefix_bindings.iter().filter_map(|(action, key)| key.0.map(|key| (key, *action)))
    }
}

/// A shortcut; written as `""`, none leaves the action without one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shortcut(pub Option<Chord>);

impl Serialize for Shortcut {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0.map_or_default(|chord| chord.to_string()))
    }
}

impl<'de> Deserialize<'de> for Shortcut {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        if text.is_empty() {
            return Ok(Self(None));
        }
        text.parse().map(|chord| Self(Some(chord))).map_err(serde::de::Error::custom)
    }
}

/// A key typed after the prefix; written as `""`, none leaves the action
/// without one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrefixKey(pub Option<char>);

impl Serialize for PrefixKey {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0.map_or_default(String::from))
    }
}

impl<'de> Deserialize<'de> for PrefixKey {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        if text.is_empty() {
            return Ok(Self(None));
        }
        printable(&text).map(|key| Self(Some(key))).map_err(serde::de::Error::custom)
    }
}

fn key_char<'de, D: Deserializer<'de>>(deserializer: D) -> Result<char, D::Error> {
    printable(&String::deserialize(deserializer)?).map_err(serde::de::Error::custom)
}

fn printable(text: &str) -> Result<char, String> {
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(key), None) if key > ' ' && key != '\u{7f}' => Ok(key),
        _ => Err(format!("not one printable character: {text:?}")),
    }
}

impl Settings {
    pub const DEFAULT_FONT_SIZE: u8 = 16;
    pub const FONT_SIZE: std::ops::RangeInclusive<u8> = 6..=60;

    /// The appearance: `profile` with the changes in
    /// [`appearance`](Self::appearance), and a problem for each change that
    /// does not apply.
    pub fn appearance_over(&self, profile: &Profile) -> (Profile, Vec<String>) {
        let mut problems = Vec::new();
        let appearance = lenient::read_over(profile, &self.appearance, &mut problems);
        for problem in &mut problems {
            problem.insert_str(0, "appearance.");
        }
        (appearance, problems)
    }

    /// Keeps as the changes to `profile` the values `appearance` has
    /// different from it.
    pub fn set_appearance(&mut self, profile: &Profile, appearance: &Profile) {
        let table = |profile: &Profile| toml::Table::try_from(profile).unwrap_or_default();
        let mut changed = table(appearance);
        without_defaults(&mut changed, &table(profile));
        if profile.colors.scheme.is_some() && appearance.colors.scheme.is_none() {
            let colors = changed.entry("colors").or_insert_with(|| toml::Table::new().into());
            if let Some(colors) = colors.as_table_mut() {
                colors.insert("scheme".to_owned(), "".into());
            }
        }
        self.appearance = changed;
    }

    /// Settings from TOML, with a problem for each value that was left at
    /// its default.
    pub fn parse(text: &str) -> (Self, Vec<String>) {
        let mut problems = Vec::new();
        let settings = match text.parse::<toml::Table>() {
            Ok(table) => lenient::read(&table, &mut problems),
            Err(error) => {
                problems.push(error.to_string());
                Self::default()
            }
        };
        (settings, problems)
    }

    /// The settings as TOML, without the values that are at their
    /// defaults.
    pub fn to_toml(&self) -> String {
        let table = |settings: &Self| toml::Table::try_from(settings).unwrap_or_default();
        let mut changed = table(self);
        without_defaults(&mut changed, &table(&Self::default()));
        changed.to_string()
    }
}

/// Removes the values in `table` that `defaults` has too, and the tables
/// that leaves empty.
pub(crate) fn without_defaults(table: &mut toml::Table, defaults: &toml::Table) {
    table.retain(|key, value| match (value, defaults.get(key)) {
        (toml::Value::Table(inner), Some(toml::Value::Table(default))) => {
            without_defaults(inner, default);
            !inner.is_empty()
        }
        (value, Some(default)) => value != default,
        (toml::Value::Table(inner), None) => !inner.is_empty(),
        _ => true,
    });
}
