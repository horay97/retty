//! The settings pages. Each frame they edit copies of the settings and the
//! appearance the window shows, and what they change is applied at once.

use std::ops::RangeInclusive;

use egui::{Color32, ComboBox, DragValue, Grid, RichText, Slider, TextEdit, Ui};
use retty_config::{
    BundledFont, CursorShape, DateFormat, FONTS, FontSource, NotifyWhen, PrefixKey, Profile, ProfileName,
    Rasterization, Scheme, ScrollbarVisibility, Settings, Shortcut, StatusBarPosition, Store, TabStyle, TabTitle,
    TimeFormat,
};
use retty_model::{Action, Chord};
use retty_terminal::Rgb;

use crate::overlay::shortcut_text;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Profile,
    Screen,
    Terminal,
    Window,
    StatusBar,
    Keys,
    Performance,
}

const PAGES: [(Page, &str); 7] = [
    (Page::Profile, "Profile"),
    (Page::Screen, "Screen"),
    (Page::Terminal, "Terminal"),
    (Page::Window, "Window & Tabs"),
    (Page::StatusBar, "Status Bar"),
    (Page::Keys, "Keys"),
    (Page::Performance, "Performance"),
];

/// The schemes' palette that tints grey levels, which profiles get by
/// having no scheme.
const TINTED: &str = "retty";

pub(crate) struct Editor {
    page: Page,
    store: Option<Store>,
    names: Vec<ProfileName>,
    /// The profile the settings name, without their changes.
    base: (String, Profile),
    new_name: String,
    message: Option<String>,
    filter: String,
    /// The action whose shortcut the next key press sets.
    pub(crate) recording: Option<Action>,
    /// A shortcut pressed while recording, to set on the next frame.
    pub(crate) recorded: Option<(Action, Option<Chord>)>,
    confirm_reset: bool,
}

impl Editor {
    pub(crate) fn new(store: Option<Store>, settings: &Settings) -> Self {
        let mut editor = Self {
            page: Page::Profile,
            store,
            names: Vec::new(),
            base: (String::new(), Profile::default()),
            new_name: String::new(),
            message: None,
            filter: String::new(),
            recording: None,
            recorded: None,
            confirm_reset: false,
        };
        editor.refresh_names();
        editor.base = (settings.profile.clone(), editor.load(&settings.profile).unwrap_or_default());
        editor
    }

    pub(crate) fn base(&self) -> &Profile {
        &self.base.1
    }

    fn refresh_names(&mut self) {
        self.names = match &self.store {
            Some(store) => store.profile_names(),
            None => Profile::builtins().map(|(name, _)| ProfileName { name: name.to_owned(), builtin: true }).collect(),
        };
    }

    fn load(&mut self, name: &str) -> Option<Profile> {
        let found = match &self.store {
            Some(store) => store.profile(name).map(|(profile, _)| profile).map_err(|error| error.to_string()),
            None => Profile::builtin(name).cloned().ok_or_else(|| format!("no profile {name}")),
        };
        found.map_err(|error| self.message = Some(error)).ok()
    }

    pub(crate) fn show(&mut self, ui: &mut Ui, settings: &mut Settings, profile: &mut Profile) {
        if let Some((action, chord)) = self.recorded.take() {
            self.set_shortcut(settings, action, chord);
        }
        egui::Panel::left("pages").resizable(false).exact_size(150.0).show(ui, |ui| {
            ui.add_space(8.0);
            for (page, label) in PAGES {
                if ui.selectable_label(self.page == page, label).clicked() {
                    self.page = page;
                    self.recording = None;
                }
            }
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                ui.add_space(8.0);
                if !self.confirm_reset {
                    self.confirm_reset = ui
                        .button("Reset All Settings…")
                        .on_hover_text("Return every setting to its default; custom profiles are kept")
                        .clicked();
                    return;
                }
                ui.horizontal(|ui| {
                    if ui.button("Reset").clicked() {
                        self.reset_all(settings, profile);
                    }
                    if ui.button("Cancel").clicked() {
                        self.confirm_reset = false;
                    }
                });
                ui.label("Reset every setting to its default?");
            });
        });
        egui::CentralPanel::default_margins().show(ui, |ui| {
            if let Some(message) = &self.message {
                let close = ui
                    .horizontal(|ui| {
                        ui.colored_label(ui.visuals().warn_fg_color, message);
                        ui.small_button("×").clicked()
                    })
                    .inner;
                if close {
                    self.message = None;
                }
                ui.separator();
            }
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| match self.page {
                Page::Profile => self.profile_page(ui, settings, profile),
                Page::Screen => screen_page(ui, profile),
                Page::Terminal => terminal_page(ui, settings),
                Page::Window => window_page(ui, settings),
                Page::StatusBar => status_bar_page(ui, settings),
                Page::Keys => self.keys_page(ui, settings),
                Page::Performance => performance_page(ui, settings),
            });
        });
    }

    fn reset_all(&mut self, settings: &mut Settings, profile: &mut Profile) {
        *settings = Settings::default();
        let name = settings.profile.clone();
        self.choose(settings, profile, &name);
        self.recording = None;
        self.confirm_reset = false;
    }

    fn choose(&mut self, settings: &mut Settings, profile: &mut Profile, name: &str) {
        if let Some(chosen) = self.load(name) {
            name.clone_into(&mut settings.profile);
            settings.appearance.clear();
            *profile = chosen.clone();
            self.base = (name.to_owned(), chosen);
        }
    }

    fn profile_page(&mut self, ui: &mut Ui, settings: &mut Settings, profile: &mut Profile) {
        let changed = *profile != self.base.1;
        let custom = self.names.iter().any(|name| name.name == settings.profile && !name.builtin);
        heading(ui, "Profile");
        ui.horizontal(|ui| {
            let mut chosen = None;
            ComboBox::from_id_salt("profile").selected_text(&settings.profile).width(200.0).show_ui(ui, |ui| {
                for name in &self.names {
                    let label = if name.builtin { name.name.clone() } else { format!("{} (custom)", name.name) };
                    if ui.selectable_label(name.name == settings.profile, label).clicked() {
                        chosen = Some(name.name.clone());
                    }
                }
            });
            if let Some(name) = chosen {
                self.choose(settings, profile, &name);
            }
            if changed {
                ui.label(RichText::new("modified").italics().weak());
            }
        });
        ui.horizontal(|ui| {
            if ui
                .add_enabled(changed, egui::Button::new("Revert"))
                .on_hover_text("Undo the changes to the profile")
                .clicked()
            {
                *profile = self.base.1.clone();
            }
            let save = egui::Button::new("Save to Profile");
            if ui.add_enabled(changed && custom && self.store.is_some(), save).clicked()
                && let Some(store) = &self.store
            {
                match store.save_profile(&settings.profile, profile) {
                    Ok(()) => self.base.1 = profile.clone(),
                    Err(error) => self.message = Some(error.to_string()),
                }
            }
            if ui.add_enabled(custom && self.store.is_some(), egui::Button::new("Delete")).clicked()
                && let Some(store) = &self.store
            {
                match store.remove_profile(&settings.profile) {
                    Ok(()) => {
                        self.refresh_names();
                        let kept = profile.clone();
                        self.choose(settings, profile, "Simple");
                        *profile = kept;
                    }
                    Err(error) => self.message = Some(error.to_string()),
                }
            }
        });
        ui.horizontal(|ui| {
            ui.add(TextEdit::singleline(&mut self.new_name).hint_text("New profile name").desired_width(200.0));
            let name = self.new_name.trim().to_owned();
            let enabled = !name.is_empty() && self.store.is_some();
            if ui.add_enabled(enabled, egui::Button::new("Save as New")).clicked()
                && let Some(store) = &self.store
            {
                match store.save_profile(&name, profile) {
                    Ok(()) => {
                        self.refresh_names();
                        settings.profile.clone_from(&name);
                        settings.appearance.clear();
                        self.base = (name, profile.clone());
                        self.new_name.clear();
                    }
                    Err(error) => self.message = Some(error.to_string()),
                }
            }
            if let Some(store) = &self.store
                && ui.button("Show Folder").clicked()
            {
                crate::mouse::open(&store.dir().display().to_string(), None);
            }
        });
        if self.store.is_none() {
            ui.label(RichText::new("Running with default settings: profiles cannot be saved.").weak());
        }

        heading(ui, "Font");
        let font = &mut profile.font;
        grid(ui, "font", |ui| {
            ui.label("Rasterization");
            ComboBox::from_id_salt("rasterization").selected_text(rasterization_text(font.rasterization)).show_ui(
                ui,
                |ui| {
                    for value in [
                        Rasterization::None,
                        Rasterization::Scanlines,
                        Rasterization::Pixels,
                        Rasterization::Subpixels,
                        Rasterization::Modern,
                    ] {
                        ui.selectable_value(&mut font.rasterization, value, rasterization_text(value));
                    }
                },
            );
            ui.end_row();
            ui.label("Source");
            ui.horizontal(|ui| {
                let before = font.source;
                ui.selectable_value(&mut font.source, FontSource::Bundled, "Bundled");
                ui.selectable_value(&mut font.source, FontSource::System, "System");
                if font.source != before {
                    font.name = match font.source {
                        FontSource::Bundled => BundledFont::for_profile("", font.rasterization).name.to_owned(),
                        FontSource::System => {
                            let families = retty_font::monospace_families();
                            let menlo = families.iter().find(|family| *family == "Menlo");
                            menlo.or(families.first()).cloned().unwrap_or_default()
                        }
                    };
                }
            });
            ui.end_row();
            ui.label("Font");
            if font.source == FontSource::System {
                ComboBox::from_id_salt("font").selected_text(font.name.as_str()).show_ui(ui, |ui| {
                    for family in retty_font::monospace_families() {
                        ui.selectable_value(&mut font.name, family.clone(), family);
                    }
                });
            } else {
                let current = BundledFont::for_profile(&font.name, font.rasterization);
                ComboBox::from_id_salt("font").selected_text(current.text).show_ui(ui, |ui| {
                    let pixel = font.rasterization != Rasterization::Modern;
                    for bundled in FONTS.iter().filter(|bundled| bundled.low_resolution == pixel) {
                        if ui.selectable_label(bundled.name == current.name, bundled.text).clicked() {
                            bundled.name.clone_into(&mut font.name);
                        }
                    }
                });
            }
            ui.end_row();
            slider(ui, "Font size", &mut settings.font_size, Settings::FONT_SIZE, " px");
            slider(ui, "Width", &mut font.width, 50..=150, "%");
            percent(ui, "Line spacing", &mut font.line_spacing);
            ui.label("");
            ui.checkbox(&mut font.box_drawing, "Draw box and block characters to fit the cells");
            ui.end_row();
            ui.label("");
            ui.checkbox(&mut font.powerline, "Draw Powerline symbols to fit the cells");
            ui.end_row();
            ui.label("");
            ui.checkbox(&mut font.ligatures, "Join ligatures such as -> and !=");
            ui.end_row();
        });

        heading(ui, "Colors");
        let colors = &mut profile.colors;
        grid(ui, "colors", |ui| {
            ui.label("Scheme");
            let text = colors.scheme.as_deref().unwrap_or("None: tint from the font color");
            ComboBox::from_id_salt("scheme").selected_text(text).width(200.0).show_ui(ui, |ui| {
                ui.selectable_value(&mut colors.scheme, None, "None: tint from the font color");
                for name in Scheme::names().filter(|name| *name != TINTED) {
                    ui.selectable_value(&mut colors.scheme, Some(name.to_owned()), name);
                }
            });
            ui.end_row();
            let tinted = colors.scheme.is_none();
            ui.label("Font");
            ui.add_enabled_ui(tinted, |ui| color(ui, &mut colors.font));
            ui.end_row();
            ui.label("Background");
            ui.add_enabled_ui(tinted, |ui| color(ui, &mut colors.background));
            ui.end_row();
            percent(ui, "Saturation", &mut colors.saturation);
            percent(ui, "Contrast", &mut colors.contrast);
            percent(ui, "Chroma", &mut colors.chroma);
        });
    }

    fn set_shortcut(&mut self, settings: &mut Settings, action: Action, chord: Option<Chord>) {
        if let Some(chord) = chord
            && let Some(other) = settings.keys.action(&chord).filter(|other| *other != action)
        {
            settings.keys.shortcuts.insert(other, Shortcut(None));
            self.message = Some(format!("{} moved from {}", shortcut_text(&chord), other.label()));
        }
        settings.keys.shortcuts.insert(action, Shortcut(chord));
    }

    fn keys_page(&mut self, ui: &mut Ui, settings: &mut Settings) {
        heading(ui, "Prefix");
        ui.horizontal(|ui| {
            ui.label("Prefix key");
            let mut text = settings.keys.prefix.to_string();
            if ui.add(TextEdit::singleline(&mut text).char_limit(2).desired_width(24.0)).changed()
                && let Some(key) = text.chars().rfind(|key| *key > ' ' && *key != '\u{7f}')
            {
                settings.keys.prefix = key;
            }
            ui.label(RichText::new("then a key from the Prefix column runs its action").weak());
        });
        heading(ui, "Shortcuts");
        ui.horizontal(|ui| {
            ui.add(TextEdit::singleline(&mut self.filter).hint_text("Filter").desired_width(200.0));
            if ui.button("Reset All").clicked() {
                settings.keys = retty_config::Keys::default();
                self.recording = None;
            }
        });
        ui.label(RichText::new("Click a shortcut and press keys to set it; Esc cancels.").weak());
        ui.add_space(4.0);
        let defaults = retty_config::Keys::default();
        let filter = self.filter.to_lowercase();
        Grid::new("keys").num_columns(4).striped(true).spacing([16.0, 6.0]).show(ui, |ui| {
            ui.label(RichText::new("Action").strong());
            ui.label(RichText::new("Shortcut").strong());
            ui.label(RichText::new("Prefix").strong());
            ui.label("");
            ui.end_row();
            for action in Action::ALL {
                if !action.label().to_lowercase().contains(&filter) {
                    continue;
                }
                ui.label(action.label());
                let shortcut = settings.keys.shortcuts.get(&action).copied().unwrap_or(Shortcut(None));
                let recording = self.recording == Some(action);
                let text = if recording {
                    RichText::new("Press keys…").italics()
                } else {
                    match shortcut.0 {
                        Some(chord) => RichText::new(shortcut_text(&chord)).monospace(),
                        None => RichText::new("—").weak(),
                    }
                };
                ui.horizontal(|ui| {
                    let button = ui.add(egui::Button::new(text).selected(recording).min_size([140.0, 0.0].into()));
                    if button.clicked() {
                        self.recording = (!recording).then_some(action);
                    }
                    if shortcut.0.is_some() && ui.small_button("×").on_hover_text("Remove the shortcut").clicked() {
                        settings.keys.shortcuts.insert(action, Shortcut(None));
                    }
                });
                let key = settings.keys.prefix_bindings.get(&action).copied().unwrap_or(PrefixKey(None));
                let mut text = key.0.map_or_default(String::from);
                if ui.add(TextEdit::singleline(&mut text).char_limit(2).desired_width(24.0)).changed() {
                    let key = text.chars().rfind(|key| *key > ' ' && *key != '\u{7f}');
                    settings.keys.prefix_bindings.insert(action, PrefixKey(key));
                }
                let default_shortcut = defaults.shortcuts.get(&action).copied().unwrap_or(Shortcut(None));
                let default_key = defaults.prefix_bindings.get(&action).copied().unwrap_or(PrefixKey(None));
                let changed = shortcut != default_shortcut || key != default_key;
                if ui.add_enabled(changed, egui::Button::new("Reset").small()).clicked() {
                    settings.keys.shortcuts.insert(action, default_shortcut);
                    settings.keys.prefix_bindings.insert(action, default_key);
                }
                ui.end_row();
            }
        });
    }
}

fn heading(ui: &mut Ui, text: &str) {
    ui.add_space(10.0);
    ui.label(RichText::new(text).heading());
    ui.add_space(4.0);
}

fn slider(ui: &mut Ui, label: &str, value: &mut u8, range: RangeInclusive<u8>, suffix: &str) {
    ui.label(label);
    ui.add(Slider::new(value, range).suffix(suffix));
    ui.end_row();
}

fn percent(ui: &mut Ui, label: &str, value: &mut u8) {
    slider(ui, label, value, 0..=100, "%");
}

fn color(ui: &mut Ui, value: &mut Rgb) {
    let mut rgb = [value.r, value.g, value.b];
    if ui.color_edit_button_srgb(&mut rgb).changed() {
        *value = Rgb::new(rgb[0], rgb[1], rgb[2]);
    }
}

fn check(ui: &mut Ui, value: &mut bool, label: &str) {
    ui.label("");
    ui.checkbox(value, label);
    ui.end_row();
}

fn choice<T: PartialEq + Copy>(ui: &mut Ui, label: &str, value: &mut T, options: &[(T, &str)]) {
    ui.label(label);
    let text = options.iter().find(|(option, _)| option == value).map_or("", |(_, text)| text);
    ComboBox::from_id_salt(label).selected_text(text).show_ui(ui, |ui| {
        for (option, text) in options {
            ui.selectable_value(value, *option, *text);
        }
    });
    ui.end_row();
}

fn grid(ui: &mut Ui, id: &str, add: impl FnOnce(&mut Ui)) {
    Grid::new(id).num_columns(2).spacing([16.0, 8.0]).min_col_width(140.0).show(ui, add);
}

fn rasterization_text(value: Rasterization) -> &'static str {
    match value {
        Rasterization::None => "Default",
        Rasterization::Scanlines => "Scanlines",
        Rasterization::Pixels => "Pixels",
        Rasterization::Subpixels => "Subpixels",
        Rasterization::Modern => "Modern",
    }
}

fn screen_page(ui: &mut Ui, profile: &mut Profile) {
    heading(ui, "Screen");
    let screen = &mut profile.screen;
    grid(ui, "screen", |ui| {
        percent(ui, "Brightness", &mut screen.brightness);
        slider(ui, "Base margin", &mut screen.margin, 0..=40, " px");
        slider(ui, "Corner radius", &mut screen.radius, 0..=120, " px");
        percent(ui, "Curvature", &mut screen.curvature);
        percent(ui, "Frame size", &mut screen.frame_size);
        ui.label("Frame color");
        color(ui, &mut screen.frame_color);
        ui.end_row();
        percent(ui, "Frame shininess", &mut screen.frame_shininess);
        percent(ui, "Ambient light", &mut screen.ambient_light);
        percent(ui, "Window opacity", &mut screen.opacity);
    });
    heading(ui, "Effects");
    let effects = &mut profile.effects;
    grid(ui, "effects", |ui| {
        percent(ui, "Bloom", &mut effects.bloom);
        percent(ui, "Burn-in", &mut effects.burn_in);
        percent(ui, "Static noise", &mut effects.static_noise);
        percent(ui, "Jitter", &mut effects.jitter);
        percent(ui, "Glowing line", &mut effects.glow_line);
        percent(ui, "Flicker", &mut effects.flicker);
        percent(ui, "Horizontal sync", &mut effects.horizontal_sync);
        percent(ui, "RGB shift", &mut effects.rgb_shift);
    });
}

fn terminal_page(ui: &mut Ui, settings: &mut Settings) {
    heading(ui, "Terminal");
    let terminal = &mut settings.terminal;
    grid(ui, "terminal", |ui| {
        ui.label("Scrollback lines");
        ui.add(DragValue::new(&mut terminal.scrollback_lines).range(0..=1_000_000).speed(100));
        ui.end_row();
        choice(
            ui,
            "Scrollbar visibility",
            &mut terminal.scrollbar_visibility,
            &[
                (ScrollbarVisibility::Automatic, "Automatic"),
                (ScrollbarVisibility::Always, "Always visible"),
                (ScrollbarVisibility::Hidden, "Hidden"),
            ],
        );
        choice(
            ui,
            "Cursor",
            &mut terminal.cursor_shape,
            &[(CursorShape::Block, "Block"), (CursorShape::Bar, "Bar"), (CursorShape::Underline, "Underline")],
        );
        check(ui, &mut terminal.cursor_blink, "Blink the cursor");
        check(ui, &mut terminal.hide_pointer_while_typing, "Hide the mouse pointer while typing");
        ui.label("Command");
        let mut custom = terminal.command.is_some();
        ui.horizontal(|ui| {
            if ui.checkbox(&mut custom, "Run instead of the login shell").changed() {
                terminal.command = custom.then(String::new);
            }
        });
        ui.end_row();
        if let Some(command) = &mut terminal.command {
            ui.label("");
            ui.add(TextEdit::singleline(command).hint_text("sh -c command line").desired_width(260.0));
            ui.end_row();
        }
        check(ui, &mut terminal.shell_integration, "Shell integration: prompts, output and the directory");
    });
    heading(ui, "Clipboard");
    let clipboard = &mut settings.clipboard;
    grid(ui, "clipboard", |ui| {
        check(ui, &mut clipboard.copy_on_select, "Copy selected text to the selection clipboard");
        check(ui, &mut clipboard.trim_trailing_spaces, "Trim trailing spaces when copying");
        check(ui, &mut clipboard.allow_read, "Let programs read the clipboard (OSC 52)");
    });
}

fn window_page(ui: &mut Ui, settings: &mut Settings) {
    heading(ui, "Window");
    let window = &mut settings.window;
    grid(ui, "window", |ui| {
        if !cfg!(target_os = "macos") {
            check(ui, &mut window.menu_bar, "Show the menu bar");
        }
        check(ui, &mut window.show_size, "Show the grid size while resizing");
        check(ui, &mut window.allow_resize, "Let programs resize the window");
    });
    heading(ui, "Tabs");
    let tabs = &mut settings.tabs;
    grid(ui, "tabs", |ui| {
        check(ui, &mut tabs.inherit_directory, "Open new windows, tabs and panes in the current directory");
        ui.label("Undo close for");
        ui.add(DragValue::new(&mut tabs.undo_close_seconds).range(0..=300).suffix(" s"));
        ui.end_row();
        check(ui, &mut tabs.confirm_close, "Ask before closing running programs, even with undo");
        check(ui, &mut tabs.restore_scrollback, "Restore scrollback on relaunch");
    });
    heading(ui, "Bell");
    let bell = &mut settings.bell;
    grid(ui, "bell", |ui| {
        check(ui, &mut bell.visual, "Flash the screen");
        check(ui, &mut bell.audible, "Play the system sound");
    });
    heading(ui, "Notifications");
    let notifications = &mut settings.notifications;
    grid(ui, "notifications", |ui| {
        choice(
            ui,
            "Notify",
            &mut notifications.when,
            &[
                (NotifyWhen::Hidden, "When the pane is hidden"),
                (NotifyWhen::Inactive, "When the app is inactive"),
                (NotifyWhen::Always, "Always"),
                (NotifyWhen::Never, "Never"),
            ],
        );
        ui.label("For commands longer than");
        ui.add(DragValue::new(&mut notifications.minimum_seconds).range(0..=86_400).suffix(" s"));
        ui.end_row();
    });
}

fn status_bar_page(ui: &mut Ui, settings: &mut Settings) {
    heading(ui, "Status Bar");
    let bar = &mut settings.status_bar;
    grid(ui, "status", |ui| {
        check(ui, &mut bar.classic_tabs, "Use a classic tab bar instead of the status bar");
        if !bar.classic_tabs {
            choice(
                ui,
                "Position",
                &mut bar.position,
                &[
                    (StatusBarPosition::Bottom, "Bottom"),
                    (StatusBarPosition::Top, "Top"),
                    (StatusBarPosition::Hidden, "Hidden"),
                ],
            );
            choice(
                ui,
                "Active tab",
                &mut bar.active_tab,
                &[
                    (TabStyle::Filled, "Filled"),
                    (TabStyle::Inverted, "Inverted"),
                    (TabStyle::Underline, "Underlined"),
                    (TabStyle::Bold, "Bold"),
                ],
            );
        }
        check(ui, &mut bar.tab_numbers, "Number the tabs");
        let flags = if bar.classic_tabs { "Mark tabs with activity" } else { "Mark activity, the last tab and zoom" };
        check(ui, &mut bar.tab_flags, flags);
        choice(
            ui,
            "Tab title",
            &mut bar.tab_title,
            &[(TabTitle::Full, "Full"), (TabTitle::LastPart, "Last part of a path")],
        );
        if bar.classic_tabs {
            return;
        }
        ui.label("Tab width at most");
        ui.add(DragValue::new(&mut bar.tab_max_width).range(0..=200).suffix(" columns"));
        ui.end_row();
        choice(
            ui,
            "Date",
            &mut bar.date,
            &[
                (DateFormat::DayMonth, "31/12"),
                (DateFormat::MonthDay, "12/31"),
                (DateFormat::Iso, "2026-12-31"),
                (DateFormat::Weekday, "Thu 31 Dec"),
                (DateFormat::Off, "Off"),
            ],
        );
        choice(
            ui,
            "Time",
            &mut bar.time,
            &[(TimeFormat::Hours24, "24-hour"), (TimeFormat::Hours12, "12-hour"), (TimeFormat::Off, "Off")],
        );
    });
}

fn performance_page(ui: &mut Ui, settings: &mut Settings) {
    heading(ui, "Performance");
    let performance = &mut settings.performance;
    grid(ui, "performance", |ui| {
        ui.label("Redraw effects every");
        ui.add(Slider::new(&mut performance.effects_frame_skip, 1..=5).suffix(" frames"));
        ui.end_row();
        for (label, value) in [
            ("Texture quality", &mut performance.texture_quality),
            ("Bloom quality", &mut performance.bloom_quality),
            ("Burn-in quality", &mut performance.burn_in_quality),
        ] {
            slider(ui, label, value, 25..=100, "%");
        }
    });
    ui.add_space(8.0);
    ui.label(RichText::new("Lower values draw faster and look softer.").color(Color32::GRAY));
}
