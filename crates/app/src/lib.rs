//! The application: a window of tabs of split panes, each running a
//! program, drawn through the CRT effects of a profile.

mod apply;
pub mod args;
mod assets;
mod bell;
mod clipboard;
pub mod keys;
pub mod layout;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
mod menu;
pub mod menus;
mod mouse;
pub mod notify;
mod overlay;
mod pane;
pub mod panel;
#[cfg(feature = "bench")]
pub mod probe;
pub mod progress;
mod prompt;
mod restore;
pub mod scrollbar;
mod size_label;
pub mod status;
mod ui;

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use retty_config::{
    BundledFont, DateFormat, FontSource, Performance, Profile, ResolvedFont, SavedSession, SessionStore, Settings,
    StatusBarPosition, Store, TimeFormat,
};
use retty_font::Fonts;
use retty_input::{Action as KeyAction, Key, KeyEvent, KeyOptions, Mods, encode_key};
use retty_model::{Action, Border, ChordKey, Direction, Effect, Mode, Outcome, PaneId, Prefix, Space, TabId};
use retty_render::{
    Crt, CursorShape, Effects, Fills, Glyphs, Paint, Rasterization, Renderer, Rgb, Screen, Sprites, View,
};
use retty_session::{Command, Options};
use retty_terminal::ColorSlot;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalPosition, LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, Ime, MouseButton, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{Key as LogicalKey, KeyCode, ModifiersKeyState, ModifiersState, NamedKey, PhysicalKey};
use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;
#[cfg(not(target_os = "macos"))]
use winit::window::Fullscreen;
use winit::window::{CursorIcon, Window, WindowId};

use crate::clipboard::SystemClipboard;
use crate::layout::{BarSide, Layout, Placement};
use crate::mouse::Held;
use crate::overlay::{Layer, Overlay};
use crate::pane::Pane;
use crate::prompt::{Asking, Confirm};
use crate::size_label::SizeLabel;
use crate::status::classic::{self, Click, Event as TabEvent};
use crate::status::{Content, Palette, Prompt};

/// How far a resize binding moves a border, in virtual pixels.
const RESIZE_STEP: u32 = 20;
/// How near a border the pointer grabs it, in virtual pixels.
const BORDER_REACH: u32 = 3;
/// How dark an inactive pane is made.
const DIM: u8 = 89;
/// How long a pane takes to darken or lighten when the focus moves.
const DIM_FADE: Duration = Duration::from_millis(120);
const BELL_RISE: Duration = Duration::from_millis(60);
const BELL_FLASH: Duration = Duration::from_millis(200);
const BELL_GUARD: Duration = Duration::from_millis(500);
const FRAME: Duration = Duration::from_millis(16);
/// The progress bar's height in virtual pixels.
const PROGRESS_HEIGHT: f32 = 3.0;
const BLINK: Duration = Duration::from_millis(500);

/// What the sessions' threads and a probe tell the event loop.
#[derive(Debug)]
pub(crate) enum Wake {
    Output(PaneId),
    Title(PaneId, String),
    Exited(PaneId),
    Activity(PaneId),
    Bell(PaneId),
    Progress(PaneId, u8, Option<u8>),
    /// CSI 8 t: a program asks for this many lines and columns.
    Resize(PaneId, u16, u16),
    Search(PaneId, retty_session::SearchResult),
    Notice(PaneId, notify::Notice),
    /// A click on the notification with this key.
    Notified(u64),
    Key(Key, String),
    Pointer(f64, f64),
    Text(String),
    Button(MouseButton, bool),
    Run(Action),
    Snapshot(f32),
    #[cfg(feature = "bench")]
    Inspect(std::sync::mpsc::Sender<probe::State>),
    #[cfg(feature = "bench")]
    Paste(String),
    #[cfg(feature = "bench")]
    Wheel(winit::event::MouseScrollDelta),
    #[cfg(feature = "bench")]
    Answer(bool),
    #[cfg(feature = "bench")]
    Pressure(i64),
    #[cfg(feature = "bench")]
    WindowSize(u32, u32),
    Settings,
    /// The computer woke from sleep.
    Woke,
    /// A menu item was chosen.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Menu(Action),
    #[cfg(target_os = "macos")]
    TabBar(WindowId, TabEvent),
    /// A window left full screen.
    #[cfg(target_os = "macos")]
    ExitedFullScreen,
    /// Opens a window, in this directory when given.
    NewWindow(Option<PathBuf>),
    /// Quits, asking first in this window, else the active one, when
    /// programs run in any.
    AskQuit(Option<WindowId>),
    Quit,
}

/// How to run the window.
pub struct Config {
    /// The first pane's program and its arguments; the user's shell when
    /// `None`.
    pub command: Option<Vec<OsString>>,
    /// The directory the first pane starts in; the app's when `None`.
    pub workdir: Option<PathBuf>,
    /// The window's size in logical pixels.
    pub size: (f64, f64),
    pub settings: Settings,
    /// The appearance: the settings' profile with their changes to it.
    pub profile: Profile,
    /// Where changes to the settings are saved; nowhere when `None`.
    pub store: Option<Store>,
    /// What was wrong with the saved settings and profile, shown at start.
    pub problems: Vec<String>,
    /// Where the windows are kept between runs; they are not when `None`.
    pub session: Option<SessionStore>,
    /// The windows to open in place of a new one.
    pub restore: Option<SavedSession>,
    pub probe: Option<Probe>,
}

impl std::fmt::Debug for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config")
            .field("command", &self.command)
            .field("workdir", &self.workdir)
            .field("size", &self.size)
            .field("settings", &self.settings)
            .field("profile", &self.profile)
            .field("store", &self.store)
            .field("problems", &self.problems)
            .field("session", &self.session)
            .field("restore", &self.restore)
            .finish_non_exhaustive()
    }
}

/// Hooks a benchmark drives the window with.
pub struct Probe {
    /// Runs on its own thread once the program started.
    pub driver: Box<dyn FnOnce(Keyboard) + Send>,
    /// Runs on the event loop when a frame starts and once it is submitted.
    pub frame: Box<dyn FnMut(FrameStage)>,
    /// Receives the frames [`Keyboard::snapshot`] asks for.
    pub snapshot: Box<dyn FnMut(Snapshot)>,
}

/// A frame read back from the GPU, as RGBA rows from the top.
#[derive(Debug, Clone)]
pub struct Snapshot {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameStage {
    Started,
    Submitted,
    #[cfg(feature = "bench")]
    Focus(bool),
}

impl std::fmt::Debug for Probe {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Probe").finish_non_exhaustive()
    }
}

/// Types into the active pane as the keyboard would.
#[derive(Debug, Clone)]
pub struct Keyboard(EventLoopProxy<Wake>);

impl Keyboard {
    /// Presses `key`, which produces `text`. Returns false once the window
    /// is gone.
    pub fn press(&self, key: Key, text: &str) -> bool {
        self.0.send_event(Wake::Key(key, text.to_owned())).is_ok()
    }

    /// Runs `action` as its shortcut would.
    pub fn run(&self, action: Action) -> bool {
        self.0.send_event(Wake::Run(action)).is_ok()
    }

    /// Enters `text` as an input method commits it: into the prompt when
    /// one is open, else to the active pane.
    pub fn type_text(&self, text: &str) -> bool {
        self.0.send_event(Wake::Text(text.to_owned())).is_ok()
    }

    /// Moves the pointer to `x`, `y` in the window's physical pixels.
    pub fn move_pointer(&self, x: f64, y: f64) -> bool {
        self.0.send_event(Wake::Pointer(x, y)).is_ok()
    }

    pub fn left_button(&self, pressed: bool) -> bool {
        self.0.send_event(Wake::Button(MouseButton::Left, pressed)).is_ok()
    }

    pub fn right_button(&self, pressed: bool) -> bool {
        self.0.send_event(Wake::Button(MouseButton::Right, pressed)).is_ok()
    }

    /// Asks for a frame drawn with the effects' clock at `time` seconds.
    pub fn snapshot(&self, time: f32) -> bool {
        self.0.send_event(Wake::Snapshot(time)).is_ok()
    }

    pub fn quit(&self) {
        let _ = self.0.send_event(Wake::Quit);
    }
}

struct Gpu {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
}

/// A window: its tabs and panes and how they are drawn.
struct Terminal {
    window: Arc<Window>,
    gpu: Gpu,
    proxy: EventLoopProxy<Wake>,
    glyphs: Glyphs,
    renderer: Renderer,
    /// Pane backgrounds, drawn before the grids.
    under: Fills,
    /// Lines between panes and the shade over inactive ones.
    over: Fills,
    /// The open panel's rectangles, over the bars.
    panel: Fills,
    model: retty_model::Window,
    panes: HashMap<PaneId, Pane>,
    prefix: Prefix,
    /// The first pane's program, until it starts.
    first: Option<Command>,
    store: Option<Store>,
    mods: Mods,
    focused: bool,
    /// Another window covers this one.
    occluded: bool,
    bell: bell::Bell,
    /// Keys whose press ran an action, so their release is not sent.
    taken: HashSet<KeyCode>,
    /// The pointer in pixels of the texture the grids are drawn into.
    pointer: Option<(f32, f32)>,
    /// Typing hid the pointer, until the mouse is used.
    pointer_hidden: bool,
    /// The border being dragged.
    dragging: Option<Border>,
    /// The cursor last given to the input method, in window pixels.
    ime_area: Option<[u32; 4]>,
    frame_probe: Option<Box<dyn FnMut(FrameStage)>>,
    #[cfg(feature = "bench")]
    frames: u64,
    snapshot_probe: Option<Box<dyn FnMut(Snapshot)>>,
    profile: Profile,
    settings: Settings,
    font: ResolvedFont,
    effects: Effects,
    crt: Option<Crt>,
    layout: Layout,
    started: Instant,
    /// The panes changed since the CRT last drew them.
    changed: bool,
    /// Whether the window was in full screen when last styled.
    fullscreen: bool,
    next_tick: Option<Instant>,
    /// The last tab closed.
    closed: bool,
    /// The window closed because its programs ended, so it is not kept.
    ended: bool,
    /// The saved panes still to start.
    restoring: HashMap<PaneId, restore::Restoring>,
    bar: Bar,
    menu_bar: MenuStrip,
    /// Tabs whose programs wrote since they were last shown.
    activity: HashSet<TabId>,
    /// The line being edited in the status bar.
    prompt: Option<Prompt>,
    /// What the prompt is for.
    asking: Option<Asking>,
    /// The paste waiting for its confirmation.
    paste: Option<Vec<u8>>,
    /// How the next search matches.
    search_mode: retty_terminal::SearchMode,
    clipboard: SystemClipboard,
    held: Option<Held>,
    /// When a selection dragged past an edge next scrolls.
    autoscroll_at: Option<Instant>,
    scrollbar_hover: Option<PaneId>,
    scrollbar_at: Option<Instant>,
    /// What a click on a prompt sends the shell, unless it becomes a drag.
    pending_click: Option<(PaneId, retty_terminal::Point, Vec<u8>)>,
    /// What a Cmd- or Ctrl-click opens, unless it becomes a drag.
    pending_link: Option<String>,
    /// Wheel movement not yet a whole line.
    wheel_rest: f64,
    /// Wheel movement across not yet a whole column.
    wheel_rest_x: f64,
    /// The trackpad's click stage reached during the left button's press.
    pressure_stage: i64,
    /// A selection shown briefly for copied output, and when it is cleared.
    flash: Option<(PaneId, Instant)>,
    /// A probe moves the pointer, so the system's pointer is ignored.
    probe_pointer: bool,
    overlay: Option<Overlay>,
    size_label: SizeLabel,
    /// When each pane last rang its bell.
    bells: HashMap<PaneId, Instant>,
    bell_at: Option<Instant>,
    /// When a progress bar next moves or goes away.
    progress_at: Option<Instant>,
    /// Panes fading to their dim since the focus moved: the alpha each
    /// started from, and when.
    fades: HashMap<PaneId, (f32, Instant)>,
    /// The panes drawn in the last frame.
    drawn: Vec<PaneId>,
    /// The files dropped since the last time the event loop waited.
    dropped: Vec<PathBuf>,
    /// The pane files being dragged over the window would go to.
    drop_target: Option<PaneId>,
    /// When the cursor's blink last started over, shown.
    cursor_epoch: Instant,
    /// When the cursor or blinking text next turns on or off.
    blink_at: Option<Instant>,
    /// When the last frame started, and when output may draw the next.
    drawn_at: Option<Instant>,
    redraw_at: Option<Instant>,
}

/// The menu bar drawn in the screen, as a one-line terminal.
struct MenuStrip {
    layer: Layer,
    line: Vec<u8>,
    /// The columns of each menu's title.
    titles: Vec<std::ops::Range<usize>>,
}

/// The status bar, drawn as a one-line terminal.
struct Bar {
    /// Where the bar is; `None` while hidden.
    rect: Option<[u32; 4]>,
    /// The line up to the chips, from the bar's left edge.
    layer: Layer,
    /// The chips, moved right to end at the bar's right edge.
    right: Layer,
    /// What the terminal shows.
    line: Vec<u8>,
    /// When the clock and the program names are next looked at.
    next_tick: Option<Instant>,
    /// The columns of each tab shown, with the tab's index.
    tabs: Vec<(std::ops::Range<usize>, usize)>,
    buttons: Vec<classic::Button>,
    /// The classic tab under the pointer in a drawn bar.
    hover: Option<TabId>,
    drag: Option<classic::Drag>,
    #[cfg(target_os = "macos")]
    titlebar: Option<macos::TabBar>,
    /// Where an open prompt's text is shown.
    prompt: Option<status::PromptText>,
}

/// The white over a pane `elapsed` after its bell, as alpha: up to 35%
/// easing out, then back to none easing in.
fn bell_flash(elapsed: Duration) -> u8 {
    let (time, rise, flash) = (elapsed.as_secs_f32(), BELL_RISE.as_secs_f32(), BELL_FLASH.as_secs_f32());
    let peak = 0.35 * 255.0;
    let alpha = if time < rise {
        let rest = 1.0 - time / rise;
        peak * (1.0 - rest * rest)
    } else if time < flash {
        let done = (time - rise) / (flash - rise);
        peak * (1.0 - done * done)
    } else {
        0.0
    };
    alpha.round() as u8
}

/// The alpha `now` of a dim that started at `from` at `at`, heading to `to`.
fn fade(from: f32, to: f32, at: Instant, now: Instant) -> f32 {
    let done = (now.duration_since(at).as_secs_f32() / DIM_FADE.as_secs_f32()).min(1.0);
    from + (to - from) * done
}

/// `paths` quoted for a POSIX shell and joined with spaces.
pub fn shell_quoted(paths: &[PathBuf]) -> String {
    let quoted: Vec<String> =
        paths.iter().map(|path| format!("'{}'", path.to_string_lossy().replace('\'', r"'\''"))).collect();
    quoted.join(" ")
}

/// Whether something blinking from `epoch` shows at `now`, and when that
/// next changes.
fn blink_phase(epoch: Instant, now: Instant) -> (bool, Instant) {
    let halves = now.duration_since(epoch).as_millis() / BLINK.as_millis();
    let next = epoch + BLINK * u32::try_from(halves + 1).unwrap_or(u32::MAX);
    (halves.is_multiple_of(2), next)
}

/// The pixels of `texture` once `encoder` has drawn them, as RGBA.
fn read_back(gpu: &Gpu, mut encoder: wgpu::CommandEncoder, texture: &wgpu::Texture) -> Snapshot {
    let (width, height, format) = (texture.width(), texture.height(), texture.format());
    let device = &gpu.device;
    let row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("snapshot"),
        size: u64::from(row * height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None },
        },
        wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
    );
    gpu.queue.submit([encoder.finish()]);
    buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    let swap = matches!(format, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb);
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    if let Ok(data) = buffer.slice(..).get_mapped_range() {
        for line in data.chunks(row as usize) {
            for &[r, g, b, a] in line[..(width * 4) as usize].as_chunks::<4>().0 {
                rgba.extend_from_slice(&if swap { [b, g, r, a] } else { [r, g, b, a] });
            }
        }
    }
    Snapshot { width, height, rgba }
}

struct App {
    proxy: EventLoopProxy<Wake>,
    config: Config,
    terminals: Vec<Terminal>,
    /// The window that last had the keyboard.
    active: Option<WindowId>,
    settings: Option<ui::SettingsWindow>,
    notifier: Option<notify::Notifier>,
    /// When changed settings are saved.
    save_at: Option<Instant>,
    saver: Option<restore::Saver>,
    /// When the session is next saved in case the app does not end well.
    checkpoint_at: Option<Instant>,
    #[cfg(target_os = "macos")]
    menu: Option<menu::MenuBar>,
    /// The settings window has the keyboard.
    settings_focused: bool,
}

const SAVE_DELAY: Duration = Duration::from_millis(500);
const CHECKPOINT: Duration = Duration::from_secs(30);

impl App {
    /// The window that last had the keyboard, else the first.
    fn active_index(&self) -> usize {
        self.terminals.iter().position(|terminal| Some(terminal.window.id()) == self.active).unwrap_or(0)
    }

    fn active(&mut self) -> Option<&mut Terminal> {
        let index = self.active_index();
        self.terminals.get_mut(index)
    }

    fn holding(&mut self, pane: PaneId) -> Option<&mut Terminal> {
        self.terminals.iter_mut().find(|terminal| terminal.panes.contains_key(&pane))
    }

    fn open(&mut self, event_loop: &ActiveEventLoop, workdir: Option<PathBuf>, restore: Option<restore::Restore>) {
        let Some(active) = self.terminals.get(self.active_index()) else { return };
        let size = active.window.inner_size().to_logical::<f64>(active.window.scale_factor());
        let workdir = workdir.or_else(|| {
            let inherit = restore.is_none() && active.settings.tabs.inherit_directory;
            inherit.then(|| active.panes.get(&active.model.active_pane())?.session.current_dir()).flatten()
        });
        let mut config = Config {
            command: None,
            workdir,
            size: (size.width, size.height),
            settings: active.settings.clone(),
            profile: active.profile.clone(),
            store: active.store.clone(),
            problems: Vec::new(),
            session: None,
            restore: None,
            probe: None,
        };
        let terminal = Terminal::new(event_loop, &self.proxy, &mut config, Some(&active.gpu), restore);
        self.active = Some(terminal.window.id());
        terminal.window.focus_window();
        self.terminals.push(terminal);
    }

    /// Lets menu shortcuts take keys unless the settings window has the
    /// keyboard, which reads them itself.
    #[cfg_attr(not(target_os = "macos"), allow(clippy::unused_self))]
    fn menu_shortcuts(&self) {
        #[cfg(target_os = "macos")]
        if let (Some(menu), Some(terminal)) = (&self.menu, self.terminals.first()) {
            menu.set_shortcuts(&terminal.settings.keys, !(self.settings.is_some() && self.settings_focused));
        }
    }

    fn menu(&mut self, event_loop: &ActiveEventLoop, action: Action) {
        let closes = matches!(action, Action::CloseWindow | Action::CloseTab | Action::ClosePane);
        if self.settings.is_some() && self.settings_focused && closes {
            self.settings = None;
            self.menu_shortcuts();
            return;
        }
        match action {
            Action::Settings => self.user_event(event_loop, Wake::Settings),
            action => {
                if let Some(terminal) = self.active() {
                    terminal.run(action, Instant::now());
                }
            }
        }
    }

    fn save(&mut self) {
        self.save_at = None;
        if let Some(terminal) = self.terminals.first() {
            terminal.save();
        }
    }

    fn quit(&mut self, event_loop: &ActiveEventLoop, asking: Option<WindowId>) {
        let asking = asking.or(self.active).or_else(|| self.terminals.first().map(|terminal| terminal.window.id()));
        let running: Vec<String> = self
            .terminals
            .iter()
            .flat_map(|terminal| terminal.running(&terminal.panes.keys().copied().collect::<Vec<_>>()))
            .collect();
        let terminal = self.terminals.iter_mut().find(|terminal| Some(terminal.window.id()) == asking);
        if !terminal.is_some_and(|terminal| terminal.ask_running(Confirm::App, &running)) {
            event_loop.exit();
        }
    }
}

/// Loads the profile's font, drawn at `scale` device pixels per logical
/// pixel unless it is a pixel font, which is drawn at its own size.
fn fonts(profile: &Profile, font_size: u8, scale: f32) -> (Fonts, ResolvedFont) {
    let system = profile.font.source == FontSource::System;
    let bundled = if system {
        &BundledFont::SYSTEM
    } else {
        BundledFont::for_profile(&profile.font.name, profile.font.rasterization)
    };
    let fallback = bundled.fallback.and_then(|name| retty_config::FONTS.iter().find(|font| font.name == name));
    let load = |size: f32| {
        let mut fonts = Fonts::new(size, true);
        if system {
            if !fonts.set_family(&profile.font.name) {
                eprintln!("retty: no system font {}; using the system's monospace font", profile.font.name);
            }
            return fonts;
        }
        if let Some(family) = register(&mut fonts, bundled.path) {
            fonts.set_family(&family);
        }
        if let Some(family) = fallback.and_then(|fallback| register(&mut fonts, fallback.path)) {
            fonts.set_fallback_family(&family);
        }
        fonts
    };
    let base_width = if bundled.low_resolution {
        let metrics = load(bundled.pixel_size as f32).metrics();
        bundled.measured_width(metrics.ascent + metrics.descent, metrics.cell_width as f32)
    } else {
        bundled.base_width
    };
    let font = bundled.resolve(font_size, profile.font.width, profile.font.line_spacing, base_width);
    let scale = if font.low_resolution { 1.0 } else { scale };
    let mut fonts = load(font.pixel_size * scale);
    fonts.set_size(font.pixel_size * scale, font.line_spacing * scale);
    (fonts, font)
}

/// Adds the bundled font file at `path` and returns its family.
fn register(fonts: &mut Fonts, path: &str) -> Option<String> {
    match std::fs::read(assets::dir().join("fonts").join(path)) {
        Ok(data) => fonts.register(data).into_iter().next(),
        Err(error) => {
            eprintln!("retty: cannot read the font {path}: {error}");
            None
        }
    }
}

fn glyphs(fonts: Fonts, font: &ResolvedFont, profile: &Profile) -> Glyphs {
    let sprites = Sprites { geometric: profile.font.box_drawing, powerline: profile.font.powerline };
    let mut glyphs = Glyphs::new(fonts, !font.low_resolution, sprites);
    glyphs.set_variants(!font.low_resolution);
    glyphs
}

fn fraction(percent: u8) -> f32 {
    f32::from(percent) / 100.0
}

fn effects(profile: &Profile, performance: &Performance) -> Effects {
    let (colors, screen, effects) = (&profile.colors, &profile.screen, &profile.effects);
    Effects {
        font_color: colors.font,
        background_color: colors.background,
        frame_color: screen.frame_color,
        custom_colors: profile.custom_colors(),
        saturation: fraction(colors.saturation),
        contrast: fraction(colors.contrast),
        chroma: fraction(colors.chroma),
        brightness: fraction(screen.brightness),
        ambient_light: fraction(screen.ambient_light),
        bloom: fraction(effects.bloom),
        bloom_quality: fraction(performance.bloom_quality),
        burn_in: fraction(effects.burn_in),
        static_noise: fraction(effects.static_noise),
        glowing_line: fraction(effects.glow_line),
        jitter: fraction(effects.jitter),
        horizontal_sync: fraction(effects.horizontal_sync),
        flickering: fraction(effects.flicker),
        rgb_shift: fraction(effects.rgb_shift),
        screen_curvature: fraction(screen.curvature),
        screen_radius: f32::from(screen.radius),
        frame_size: fraction(screen.frame_size),
        frame_shininess: fraction(screen.frame_shininess),
        rasterization: match profile.font.rasterization {
            retty_config::Rasterization::None => Rasterization::None,
            retty_config::Rasterization::Scanlines => Rasterization::Scanlines,
            retty_config::Rasterization::Pixels => Rasterization::Pixels,
            retty_config::Rasterization::Subpixels => Rasterization::Subpixels,
            retty_config::Rasterization::Modern => Rasterization::Modern,
        },
        window_opacity: fraction(screen.opacity),
        window_scaling: fraction(performance.texture_quality),
    }
}

/// Where the bar is drawn in a window of `tabs` tabs.
fn bar_side(settings: &Settings, tabs: usize) -> Option<BarSide> {
    match settings.status_bar.position {
        _ if settings.status_bar.classic_tabs => (!cfg!(target_os = "macos") && tabs > 1).then_some(BarSide::Top),
        StatusBarPosition::Top => Some(BarSide::Top),
        StatusBarPosition::Bottom => Some(BarSide::Bottom),
        StatusBarPosition::Hidden => None,
    }
}

fn layout(
    window: &Window,
    font: &ResolvedFont,
    profile: &Profile,
    settings: &Settings,
    cell: (u32, u32),
    tabs: usize,
    limit: u32,
) -> Layout {
    let size = window.inner_size().to_logical::<f32>(window.scale_factor());
    let scale = window.scale_factor() as f32;
    Layout::new(
        (size.width, size.height),
        scale,
        limit,
        font,
        profile.margin_pixels(),
        fraction(settings.performance.texture_quality),
        fraction(settings.performance.burn_in_quality),
        bar_side(settings, tabs).map(|side| (side, cell.1)),
        (settings.window.menu_bar && window.fullscreen().is_none()).then_some(cell.1),
    )
}

/// The first pane's program: `-e`'s command, or else what any pane runs.
fn command(config: &Config) -> Command {
    let mut command = match config.command.as_deref() {
        Some([program, args @ ..]) => Command::new(program).args(args),
        _ => shell(&config.settings),
    };
    command.cwd.clone_from(&config.workdir);
    command
}

/// The program a new pane runs: the settings' command, or the user's
/// login shell.
fn shell(settings: &Settings) -> Command {
    if let Some(line) = &settings.terminal.command {
        return Command::new("/bin/sh").args(["-c", line]);
    }
    let program = std::env::var_os("SHELL")
        .filter(|shell| !shell.is_empty())
        .map_or_else(|| PathBuf::from("/bin/bash"), PathBuf::from);
    let mut command = Command::new(program);
    if cfg!(target_os = "macos") {
        command = command.args(["-i", "-l"]);
    }
    command.integration = settings.terminal.shell_integration.then(|| assets::dir().join("shell-integration"));
    command
}

impl Gpu {
    /// A surface for `window`, on the device of `shared` when given so
    /// windows share one device.
    fn new(window: &Arc<Window>, shared: Option<&Gpu>) -> Self {
        let instance = shared.map_or_else(
            || wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle()),
            |gpu| gpu.instance.clone(),
        );
        let surface = instance.create_surface(Arc::clone(window)).expect("a surface for the window");
        let (adapter, device, queue) = if let Some(gpu) = shared {
            (gpu.adapter.clone(), gpu.device.clone(), gpu.queue.clone())
        } else {
            let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                compatible_surface: Some(&surface),
                ..wgpu::RequestAdapterOptions::default()
            }))
            .expect("a GPU adapter");
            let required_limits = wgpu::Limits {
                max_texture_dimension_2d: adapter.limits().max_texture_dimension_2d,
                ..wgpu::Limits::default()
            };
            let (device, queue) = pollster::block_on(
                adapter.request_device(&wgpu::DeviceDescriptor { required_limits, ..Default::default() }),
            )
            .expect("a GPU device");
            (adapter, device, queue)
        };
        let config = Self::surface_config(window, &surface, &adapter);
        surface.configure(&device, &config);
        Self { instance, adapter, surface, device, queue, config }
    }

    fn surface_config(
        window: &Window,
        surface: &wgpu::Surface<'_>,
        adapter: &wgpu::Adapter,
    ) -> wgpu::SurfaceConfiguration {
        let size = window.inner_size();
        let mut config =
            surface.get_default_config(adapter, size.width.max(1), size.height.max(1)).expect("a supported surface");
        let capabilities = surface.get_capabilities(adapter);
        if let Some(&format) = capabilities.formats.iter().find(|format| !format.has_srgb_suffix()) {
            config.format = format;
        }
        #[cfg(target_os = "macos")]
        if capabilities.color_spaces(config.format).contains(wgpu::SurfaceColorSpaces::PASS_THROUGH) {
            config.color_space = wgpu::SurfaceColorSpace::PassThrough;
        }
        config.present_mode = wgpu::PresentMode::Fifo;
        config
    }

    fn resize(&mut self, width: u32, height: u32) {
        (self.config.width, self.config.height) = (width.max(1), height.max(1));
        self.surface.configure(&self.device, &self.config);
    }

    /// Lets the window show through where frames are not opaque, when the
    /// surface can.
    fn set_translucent(&mut self, translucent: bool) {
        let modes = self.surface.get_capabilities(&self.adapter).alpha_modes;
        let mode = [wgpu::CompositeAlphaMode::PreMultiplied, wgpu::CompositeAlphaMode::Inherit]
            .into_iter()
            .find(|mode| translucent && modes.contains(mode))
            .unwrap_or(modes[0]);
        if mode != self.config.alpha_mode {
            self.config.alpha_mode = mode;
            self.surface.configure(&self.device, &self.config);
        }
    }
}

impl Terminal {
    fn new(
        event_loop: &ActiveEventLoop,
        proxy: &EventLoopProxy<Wake>,
        config: &mut Config,
        shared: Option<&Gpu>,
        restore: Option<restore::Restore>,
    ) -> Self {
        let mut attributes = Window::default_attributes()
            .with_title("retty")
            .with_transparent(config.profile.screen.opacity < 100)
            .with_inner_size(LogicalSize::new(config.size.0, config.size.1));
        if let Some(geometry) = restore.as_ref().map(|restore| restore.geometry) {
            attributes = attributes
                .with_inner_size(LogicalSize::new(geometry.size.0, geometry.size.1))
                .with_maximized(geometry.maximized);
            if let Some((x, y)) = geometry.position {
                attributes = attributes.with_position(LogicalPosition::new(x, y));
            }
        }
        #[cfg(target_os = "linux")]
        {
            use winit::platform::wayland::WindowAttributesExtWayland;
            attributes = attributes.with_name("retty", "retty");
        }
        let window = Arc::new(event_loop.create_window(attributes).expect("a window"));
        window.set_ime_allowed(true);
        let gpu = Gpu::new(&window, shared);
        let (profile, settings) = (config.profile.clone(), config.settings.clone());
        let (fonts, font) = fonts(&profile, settings.font_size, window.scale_factor() as f32);
        let glyphs = glyphs(fonts, &font, &profile);
        let effects = effects(&profile, &settings.performance);
        let direct = effects.direct() && layout::unscaled(&font, window.scale_factor() as f32);
        let crt = (!direct).then(|| Crt::new(&gpu.device, &gpu.queue, gpu.config.format));
        let format = if crt.is_some() { retty_render::crt::FORMAT } else { gpu.config.format };
        let renderer = Renderer::new(&gpu.device, format);
        let bar_grid = renderer.grid(&gpu.device);
        let right_grid = renderer.grid(&gpu.device);
        let menu_grid = renderer.grid(&gpu.device);
        let keep = Duration::from_secs(u64::from(settings.tabs.undo_close_seconds));
        let restored = restore.and_then(|restore| retty_model::Window::restore(restore.tabs, keep));
        let (model, effects_to_apply, restoring) = if let Some(restored) = restored {
            (restored.window, restored.effects, restored.panes.into_iter().collect())
        } else {
            let (model, effects) = retty_model::Window::new(keep);
            (model, effects, HashMap::new())
        };
        let limit = gpu.device.limits().max_texture_dimension_2d;
        let layout = layout(&window, &font, &profile, &settings, glyphs.atlas().cell(), model.tabs().len(), limit);
        let (frame_probe, snapshot_probe) = config
            .probe
            .take()
            .map(|probe| {
                let keyboard = Keyboard(proxy.clone());
                std::thread::spawn(move || (probe.driver)(keyboard));
                (probe.frame, probe.snapshot)
            })
            .unzip();
        let mut terminal = Self {
            under: renderer.fills(&gpu.device),
            over: renderer.fills(&gpu.device),
            panel: renderer.fills(&gpu.device),
            prefix: Prefix::new(settings.keys.prefix, settings.keys.prefix_bound()),
            first: Some(command(config)),
            store: config.store.take(),
            bell: bell::Bell::new(&window),
            window,
            gpu,
            proxy: proxy.clone(),
            glyphs,
            renderer,
            model,
            panes: HashMap::new(),
            mods: Mods::empty(),
            focused: true,
            occluded: false,
            taken: HashSet::new(),
            pointer: None,
            pointer_hidden: false,
            dragging: None,
            ime_area: None,
            frame_probe,
            #[cfg(feature = "bench")]
            frames: 0,
            snapshot_probe,
            profile,
            settings,
            font,
            effects,
            crt,
            layout,
            started: Instant::now(),
            changed: true,
            fullscreen: false,
            next_tick: None,
            closed: false,
            ended: false,
            restoring,
            bar: Bar {
                rect: None,
                layer: Layer::new(bar_grid),
                right: Layer::new(right_grid),
                line: Vec::new(),
                next_tick: None,
                tabs: Vec::new(),
                buttons: Vec::new(),
                hover: None,
                drag: None,
                #[cfg(target_os = "macos")]
                titlebar: None,
                prompt: None,
            },
            menu_bar: MenuStrip { layer: Layer::new(menu_grid), line: Vec::new(), titles: Vec::new() },
            activity: HashSet::new(),
            prompt: None,
            asking: None,
            paste: None,
            search_mode: retty_terminal::SearchMode::IgnoreCase,
            clipboard: SystemClipboard::default(),
            held: None,
            autoscroll_at: None,
            scrollbar_hover: None,
            scrollbar_at: None,
            pending_click: None,
            pending_link: None,
            wheel_rest: 0.0,
            wheel_rest_x: 0.0,
            pressure_stage: 0,
            flash: None,
            probe_pointer: false,
            overlay: None,
            size_label: SizeLabel::default(),
            bells: HashMap::new(),
            bell_at: None,
            progress_at: None,
            fades: HashMap::new(),
            drawn: Vec::new(),
            dropped: Vec::new(),
            drop_target: None,
            cursor_epoch: Instant::now(),
            blink_at: None,
            drawn_at: None,
            redraw_at: None,
        };
        terminal.style_window();
        terminal.apply(effects_to_apply);
        let problems = std::mem::take(&mut config.problems);
        if !problems.is_empty() {
            terminal.show_problems(problems);
        }
        terminal
    }

    fn cell(&self) -> (u32, u32) {
        self.glyphs.atlas().cell()
    }

    /// Makes the window translucent as the profile's opacity asks, and on
    /// macOS runs its title bar on from the screen.
    fn style_window(&mut self) {
        self.fullscreen = self.window.fullscreen().is_some();
        let translucent = self.effects.window_opacity < 1.0;
        self.gpu.set_translucent(translucent);
        self.window.set_transparent(translucent);
        #[cfg(target_os = "macos")]
        {
            let color = self.effects.titlebar_color(self.profile.scheme().background());
            let linear = color.map(|c| if c <= 0.040_45 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) });
            let luminance = 0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2];
            let light = (luminance + 0.05) / 0.05 > 1.05 / (luminance + 0.05);
            self.window.set_theme(Some(if light { winit::window::Theme::Light } else { winit::window::Theme::Dark }));
            self.bar.titlebar = None;
            self.bar.titlebar =
                macos::style_window(&self.window, color, translucent, light, self.settings.status_bar.classic_tabs);
            self.bar.buttons.clear();
        }
    }

    fn space(&self) -> Space {
        self.layout.space(self.cell())
    }

    /// Redraws the panes and the screen.
    fn update(&mut self) {
        self.changed = true;
        self.window.request_redraw();
    }

    /// Like [`Self::update`], but at most once a refresh, so a pane that
    /// writes all the time does not hold the main thread waiting for the display.
    fn output(&mut self) {
        self.changed = true;
        let next = self.drawn_at.map(|at| at + self.refresh());
        match next {
            Some(at) if at > Instant::now() => {
                self.redraw_at.get_or_insert(at);
            }
            _ => self.window.request_redraw(),
        }
    }

    fn refresh(&self) -> Duration {
        let refresh = self.window.current_monitor().and_then(|monitor| monitor.refresh_rate_millihertz());
        Duration::from_secs_f64(1.0 / refresh.map_or(60.0, |millihertz| f64::from(millihertz) / 1000.0).max(1.0))
    }

    /// Does what a change to the model asks, then lays the panes out anew.
    fn apply(&mut self, effects: Vec<Effect>) {
        if bar_side(&self.settings, self.model.tabs().len()).is_some() != self.layout.bar.is_some() {
            self.layout = self.new_layout();
        }
        for effect in effects {
            match effect {
                Effect::Spawn { pane, from } => self.spawn(pane, from),
                Effect::Release(pane) => drop(self.panes.remove(&pane)),
                Effect::CloseWindow => self.closed = true,
            }
        }
        self.relayout();
    }

    fn new_layout(&self) -> Layout {
        let limit = self.gpu.device.limits().max_texture_dimension_2d;
        layout(&self.window, &self.font, &self.profile, &self.settings, self.cell(), self.model.tabs().len(), limit)
    }

    fn spawn(&mut self, id: PaneId, from: Option<PaneId>) {
        let (space, cell) = (self.space(), self.cell());
        let rect = self.model.tab_of(id).and_then(|tab| tab.layout(space).pane(id));
        let placement = rect.map_or(
            Placement {
                clip: [0; 4],
                origin: self.layout.origin,
                size: self.layout.area,
                grid: self.layout.grid(cell),
            },
            |rect| self.layout.place(rect, space, cell),
        );
        let mut command = self.first.take().unwrap_or_else(|| shell(&self.settings));
        let restoring = self.restoring.remove(&id);
        if let Some(cwd) = restoring.as_ref().and_then(|restoring| restoring.cwd.clone()) {
            command.cwd = Some(cwd);
        }
        command.environment.insert("TERM_PROGRAM".into(), "retty".into());
        command.environment.insert("TERM_PROGRAM_VERSION".into(), env!("CARGO_PKG_VERSION").into());
        if command.cwd.is_none() && self.settings.tabs.inherit_directory {
            command.cwd = from.and_then(|from| self.panes.get(&from)).and_then(|pane| pane.session.current_dir());
        }
        let options = Options {
            lines: placement.grid.0,
            columns: placement.grid.1,
            history: self.settings.terminal.scrollback_lines as usize,
            cell,
        };
        let grid = self.renderer.grid(&self.gpu.device);
        let pane = Pane::spawn(
            id,
            &self.proxy,
            options,
            self.profile.scheme().slots(),
            &command,
            grid,
            placement,
            self.clipboard.clone(),
            restoring.and_then(|restoring| restoring.contents).as_deref(),
        );
        pane.session.set_clipboard_policy(self.clipboard_policy());
        self.panes.insert(id, pane);
    }

    /// Places the active tab's panes, hides the others' and names the
    /// window after the active pane.
    fn relayout(&mut self) {
        let (space, cell) = (self.space(), self.cell());
        let tab = self.model.active_tab();
        let shown: HashMap<PaneId, Placement> =
            tab.layout(space).panes.iter().map(|&(id, rect)| (id, self.layout.place(rect, space, cell))).collect();
        for (id, pane) in &mut self.panes {
            let placement = shown.get(id);
            if placement.is_some() != pane.visible {
                pane.visible = placement.is_some();
                pane.session.set_visible(pane.visible);
                if !pane.visible {
                    pane.session.rearm_activity();
                }
            }
            if let Some(placement) = placement {
                pane.place(*placement);
            }
        }
        self.activity.remove(&tab.id());
        self.window.set_title(&self.window_title(tab));
        self.compose_bar();
        self.update();
    }

    /// A tab's name: the one the user gave it, or else its active pane's
    /// program.
    fn tab_title(&self, tab: &retty_model::Tab) -> String {
        let pane = self.panes.get(&tab.active());
        tab.title()
            .map(str::to_owned)
            .or_else(|| pane.and_then(|pane| pane.program.clone()))
            .unwrap_or_else(|| "sh".to_owned())
    }

    /// The window's title for `tab`: the name the user gave it, or else the
    /// title its active pane's program set, or the tab's name.
    fn window_title(&self, tab: &retty_model::Tab) -> String {
        let pane = self.panes.get(&tab.active());
        tab.title()
            .map(str::to_owned)
            .or_else(|| pane.and_then(|pane| pane.title.clone()))
            .unwrap_or_else(|| self.tab_title(tab))
    }

    /// The status bar's colors: the scheme's, or neutral for tinted profiles.
    fn palette(&self) -> Palette {
        if self.profile.custom_colors() {
            return Palette::NEUTRAL;
        }
        let scheme = self.profile.scheme();
        let color = |index| {
            scheme
                .slots()
                .find(|(slot, _)| *slot == ColorSlot::Indexed(index))
                .map_or(scheme.foreground(), |(_, color)| color)
        };
        Palette::of_scheme(scheme.foreground(), scheme.background(), color(1), color(3), color(6))
    }

    /// Writes the menu bar anew, with the open menu's title lit.
    fn compose_menu_bar(&mut self) {
        let Some(rect) = self.layout.menu else {
            if self.menu_bar.layer.rect.take().is_some() {
                self.update();
            }
            return;
        };
        let columns = (rect[2] / self.cell().0.max(1)).max(1) as usize;
        let open = match self.overlay.as_ref().map(|overlay| overlay.kind) {
            Some(overlay::Kind::BarMenu(index)) => Some(index),
            _ => None,
        };
        let (line, titles) = menus::compose(open, &self.palette(), columns);
        self.menu_bar.titles = titles;
        if Some(rect) != self.menu_bar.layer.rect || line != self.menu_bar.line {
            self.menu_bar.layer.show(&line, (1, columns), rect);
            self.menu_bar.line = line;
            self.update();
        }
    }

    fn tab_buttons(&self, width: usize, icon: usize) -> Vec<classic::Button> {
        classic::buttons(&self.model, &self.settings.status_bar, width, icon, |tab| {
            (self.window_title(tab), self.activity.contains(&tab.id()))
        })
    }

    /// Writes the status bar or classic tabs anew, and redraws if they changed.
    fn compose_bar(&mut self) {
        self.compose_menu_bar();
        let now = Instant::now();
        let mode = match self.prefix.mode(now) {
            Mode::Resizing => Some("RESIZE"),
            Mode::Waiting | Mode::Normal => None,
        };
        let cell = self.cell();
        let overlay = (mode == Some("RESIZE") || self.prompt.is_some()).then(|| {
            let (width, height) = self.layout.drawn();
            [0, height.saturating_sub(cell.1), width, cell.1]
        });
        let classic = self.settings.status_bar.classic_tabs;
        if !classic || overlay.is_some() || self.confirming().is_some() {
            self.cancel_tab_drag();
        }
        let rect = self.layout.bar.or(overlay);
        if classic || rect.is_some() {
            self.bar.next_tick.get_or_insert(now);
        } else {
            self.bar.next_tick = None;
        }
        #[cfg(target_os = "macos")]
        // Keep the AppKit button receiving the drag alive across title changes.
        if self.bar.drag.is_none()
            && let Some(titlebar) = &self.bar.titlebar
        {
            let buttons = self.tab_buttons(titlebar.width(), 24);
            if buttons != self.bar.buttons {
                titlebar.show(&buttons);
                self.bar.buttons = buttons;
            }
        }
        let Some(rect) = rect else {
            if self.bar.rect.take().is_some() {
                self.bar.layer.rect = None;
                self.bar.right.rect = None;
                self.update();
            }
            return;
        };
        let columns = (rect[2] / cell.0.max(1)).max(1) as usize;
        let composed = if classic && overlay.is_none() {
            self.bar.buttons = self.tab_buttons(columns, 3);
            self.bar.hover = self.hovered_tab();
            classic::draw(&self.bar.buttons, self.bar.hover, &self.palette(), columns)
        } else {
            if self.layout.bar.is_some() {
                self.bar.buttons.clear();
            }
            if classic {
                let content = Content { mode, prompt: self.prompt.clone(), ..Content::default() };
                status::compose(&content, &self.settings.status_bar, &self.palette(), columns)
            } else {
                self.status_line(mode, columns)
            }
        };
        self.bar.tabs = composed.tabs;
        self.bar.prompt = composed.prompt;
        if Some(rect) != self.bar.rect || composed.bytes != self.bar.line {
            let [x, y, width, height] = rect;
            let spare = width.saturating_sub(columns as u32 * cell.0);
            let split = (columns - composed.chips) as u32 * cell.0;
            let (line, size) = (&composed.bytes, (1, columns));
            self.bar.layer.place(line, size, (x, y), [x, y, split, height]);
            let chips = [x + spare + split, y, width - spare - split, height];
            self.bar.right.place(line, size, (x + spare, y), chips);
            self.bar.rect = Some(rect);
            self.bar.line = composed.bytes;
            self.update();
        }
    }

    fn status_line(&self, mode: Option<&'static str>, columns: usize) -> status::Composed {
        let (active, last) = (self.model.active_index(), self.model.previous_index());
        let tabs = self
            .model
            .tabs()
            .iter()
            .enumerate()
            .map(|(index, tab)| status::Tab {
                title: self.tab_title(tab),
                current: index == active,
                activity: self.activity.contains(&tab.id()),
                last: Some(index) == last,
            })
            .collect();
        let clock = jiff::ZonedDateTime::now();
        let date = match self.settings.status_bar.date {
            DateFormat::DayMonth => Some("%d/%m"),
            DateFormat::MonthDay => Some("%m/%d"),
            DateFormat::Iso => Some("%Y-%m-%d"),
            DateFormat::Weekday => Some("%a %-d %b"),
            DateFormat::Off => None,
        };
        let time = match self.settings.status_bar.time {
            TimeFormat::Hours24 => Some("%H:%M"),
            TimeFormat::Hours12 => Some("%-I:%M %p"),
            TimeFormat::Off => None,
        };
        let content = Content {
            tabs,
            mode,
            prompt: self.prompt.clone(),
            date: date.map(|format| clock.strftime(format).to_string()),
            time: time.map(|format| clock.strftime(format).to_string()),
        };
        status::compose(&content, &self.settings.status_bar, &self.palette(), columns)
    }

    fn run(&mut self, action: Action, now: Instant) {
        if self.confirming().is_some() || self.prompt_action(action) {
            return;
        }
        let before = self.model.active_pane();
        let space = self.space();
        let effects = match action {
            Action::NewTab => self.model.new_tab(),
            Action::ClosePane if self.ask_close(Confirm::Pane(before)) => Vec::new(),
            Action::ClosePane => self.model.close_pane(before, now),
            Action::CloseTab if self.ask_close(Confirm::Tab(self.model.active_tab().id())) => Vec::new(),
            Action::CloseTab => self.model.close_active_tab(now),
            Action::CloseWindow if self.ask_close(Confirm::Window) => Vec::new(),
            Action::CloseWindow => vec![Effect::CloseWindow],
            Action::Quit => {
                let _ = self.proxy.send_event(Wake::AskQuit(Some(self.window.id())));
                Vec::new()
            }
            Action::NewWindow => {
                let _ = self.proxy.send_event(Wake::NewWindow(None));
                Vec::new()
            }
            Action::ReopenClosed => {
                self.model.reopen(space);
                Vec::new()
            }
            Action::NextTab => {
                self.model.next_tab();
                Vec::new()
            }
            Action::PreviousTab => {
                self.model.previous_tab();
                Vec::new()
            }
            Action::LastTab => {
                self.model.last_tab();
                Vec::new()
            }
            Action::SplitLeft => self.model.split(Direction::Left, space),
            Action::SplitRight => self.model.split(Direction::Right, space),
            Action::SplitUp => self.model.split(Direction::Up, space),
            Action::SplitDown => self.model.split(Direction::Down, space),
            Action::NextPane | Action::PreviousPane => {
                self.model.cycle(if action == Action::NextPane { 1 } else { -1 });
                Vec::new()
            }
            Action::FocusLeft | Action::FocusRight | Action::FocusUp | Action::FocusDown => {
                self.model.focus_towards(direction(action), space);
                Vec::new()
            }
            Action::ResizeLeft | Action::ResizeRight | Action::ResizeUp | Action::ResizeDown => {
                self.model.resize(direction(action), RESIZE_STEP, space);
                Vec::new()
            }
            Action::ResizeMode => {
                self.prefix.begin_resize();
                Vec::new()
            }
            Action::RenameTab => {
                self.begin_rename();
                Vec::new()
            }
            Action::Find => {
                self.begin_find();
                Vec::new()
            }
            Action::ShowKeybindings => {
                self.show_help();
                Vec::new()
            }
            Action::About => {
                self.show_about();
                Vec::new()
            }
            Action::ZoomIn | Action::ZoomOut | Action::ZoomReset => {
                self.zoom(action);
                Vec::new()
            }
            Action::Fullscreen => {
                #[cfg(target_os = "macos")]
                macos::toggle_fullscreen(&self.window);
                #[cfg(not(target_os = "macos"))]
                {
                    let fullscreen = self.window.fullscreen().is_none().then_some(Fullscreen::Borderless(None));
                    self.window.set_fullscreen(fullscreen);
                }
                Vec::new()
            }
            Action::SendPrefix => {
                if let Some(pane) = self.panes.get(&before) {
                    pane.session.write(self.prefix.key().encode_utf8(&mut [0; 4]).as_bytes());
                }
                Vec::new()
            }
            Action::ClearScrollback => {
                if let Some(pane) = self.panes.get(&before) {
                    pane.session.clear_scrollback();
                }
                Vec::new()
            }
            Action::PreviousPrompt | Action::NextPrompt => {
                if let Some(pane) = self.panes.get(&before) {
                    let mut terminal = pane.session.terminal();
                    let top = terminal.viewport_top();
                    let row = if action == Action::PreviousPrompt {
                        terminal.previous_prompt(top)
                    } else {
                        terminal.next_prompt(top + 1)
                    };
                    if let Some(row) = row {
                        terminal.scroll_viewport_to(row);
                    }
                }
                Vec::new()
            }
            Action::Copy => {
                self.copy(before);
                Vec::new()
            }
            Action::Paste | Action::PasteSelection => {
                self.paste(before, action == Action::PasteSelection);
                Vec::new()
            }
            Action::SelectAll => {
                if let Some(pane) = self.panes.get(&before) {
                    pane.session.terminal().select_all();
                }
                Vec::new()
            }
            Action::CopyLastOutput => {
                self.copy_last_output(before, now);
                Vec::new()
            }
            Action::Settings => {
                let _ = self.proxy.send_event(Wake::Settings);
                Vec::new()
            }
            Action::ToggleMenuBar => {
                self.settings.window.menu_bar = !self.settings.window.menu_bar;
                self.resize();
                self.save();
                Vec::new()
            }
        };
        self.apply(effects);
        self.focus_moved(before);
    }

    /// Copies the selection, or without one the command line or output the
    /// shell marked last.
    fn copy(&mut self, pane: PaneId) {
        let trim = self.settings.clipboard.trim_trailing_spaces;
        let Some(entry) = self.panes.get(&pane) else { return };
        let text = entry.session.terminal().selected_text(trim);
        if !text.is_empty() {
            self.clipboard.set_text(false, text);
        }
    }

    /// Whether copying in `pane` has anything to copy.
    pub(crate) fn can_copy(&self, pane: PaneId) -> bool {
        self.panes.get(&pane).is_some_and(|entry| {
            let terminal = entry.session.terminal();
            terminal.selection().is_some() || !terminal.selected_text(false).is_empty()
        })
    }

    /// Selects the last command's output, copies it and clears the
    /// selection a moment later.
    fn copy_last_output(&mut self, pane: PaneId, now: Instant) {
        let Some(entry) = self.panes.get(&pane) else { return };
        {
            let mut terminal = entry.session.terminal();
            if terminal.is_alternate() {
                return;
            }
            let Some((start, end)) = terminal.last_output_rows() else { return };
            let columns = terminal.columns();
            terminal.select(retty_terminal::Point::new(start, 0), retty_terminal::Point::new(end, columns), false);
        }
        self.copy(pane);
        self.flash = Some((pane, now + Duration::from_millis(600)));
        self.update();
    }

    /// Pastes the clipboard or the selection into `pane`, asking first when
    /// the text could run commands on its own.
    fn paste(&mut self, pane: PaneId, primary: bool) {
        let Some(entry) = self.panes.get(&pane) else { return };
        let modes = entry.session.terminal().modes();
        if modes.contains(retty_terminal::Modes::PASTE_EVENTS) {
            entry.session.send_paste_event(primary);
            return;
        }
        if let Some(text) = self.clipboard.text(primary) {
            self.paste_text(pane, &text);
        }
    }

    /// Pastes `text` into `pane`, asking first when it is not safe.
    fn paste_text(&mut self, pane: PaneId, text: &str) {
        let Some(entry) = self.panes.get(&pane) else { return };
        let modes = entry.session.terminal().modes();
        let bracketed = modes.contains(retty_terminal::Modes::BRACKETED_PASTE);
        let mut bytes = Vec::new();
        retty_input::encode_paste(text, bracketed, &mut bytes);
        if retty_input::paste_is_safe(text, bracketed) {
            self.send_paste(pane, &bytes);
            return;
        }
        self.ask_paste(pane, bytes, text.lines().count());
    }

    fn send_paste(&self, pane: PaneId, bytes: &[u8]) {
        if let Some(entry) = self.panes.get(&pane) {
            {
                let mut terminal = entry.session.terminal();
                terminal.clear_selection();
                terminal.scroll_viewport_to_bottom();
            }
            entry.session.write(bytes);
        }
    }

    /// Tells the panes that gained and lost focus since `before` was active,
    /// and fades their dim where both are shown.
    fn focus_moved(&mut self, before: PaneId) {
        let after = self.model.active_pane();
        if after != before && matches!(self.confirming(), Some(Confirm::Pane(_) | Confirm::Tab(_) | Confirm::Paste(_)))
        {
            self.close_overlay();
        }
        if after != before
            && let Some(pane) = self.panes.get_mut(&after)
        {
            pane.program = pane.session.foreground_process_name();
        }
        let shown = self.model.active_tab().panes();
        if after != before && shown.contains(&before) {
            let now = Instant::now();
            for (pane, was) in [(before, 0.0), (after, f32::from(DIM))] {
                if self.drawn.contains(&pane) {
                    let from = self.fades.get(&pane).map_or(was, |&(from, at)| fade(from, was, at, now));
                    self.fades.insert(pane, (from, now));
                }
            }
            self.update();
        }
        if after != before && self.focused {
            for (pane, focused) in [(before, false), (after, true)] {
                if let Some(pane) = self.panes.get(&pane) {
                    pane.report_focus(focused);
                }
            }
        }
    }

    fn tab_event(&mut self, event: TabEvent) {
        if self.confirming().is_some() || self.prompt.is_some() {
            self.cancel_tab_drag();
            return;
        }
        match event {
            TabEvent::Press(id, x) => self.bar.drag = Some(classic::Drag::new(id, x)),
            TabEvent::Drag(x) | TabEvent::Release(x) => {
                let Some(mut drag) = self.bar.drag else { return };
                let previous = drag.target;
                let threshold = if self.layout.bar.is_some() { 0.5 } else { 4.0 };
                drag.update(&self.bar.buttons, x, threshold);
                if matches!(event, TabEvent::Release(_)) {
                    self.cancel_tab_drag();
                    if drag.clicked() {
                        self.select_tab_id(drag.tab);
                    } else if let Some((target, _)) = drag.target {
                        self.model.move_tab(drag.tab, target);
                    }
                    self.compose_bar();
                } else {
                    self.bar.drag = Some(drag);
                    if drag.target != previous {
                        self.mark_tab_drop();
                    }
                }
            }
            TabEvent::Click(Click::New) => self.run(Action::NewTab, Instant::now()),
            TabEvent::Click(Click::Select(id) | Click::Scroll(id)) => self.select_tab_id(id),
            TabEvent::Click(Click::Close(id)) => {
                let closing = Confirm::Tab(id);
                if self.model.tabs().iter().any(|tab| tab.id() == id) && !self.ask_close(closing) {
                    self.confirmed(closing);
                }
            }
        }
    }

    fn cancel_tab_drag(&mut self) {
        if self.bar.drag.take().is_some_and(|drag| drag.target.is_some()) {
            self.mark_tab_drop();
        }
    }

    fn mark_tab_drop(&mut self) {
        #[cfg(target_os = "macos")]
        if let Some(titlebar) = &self.bar.titlebar {
            titlebar.mark(self.bar.drag.and_then(|drag| drag.target).map(|(_, edge)| edge));
            return;
        }
        self.update();
    }

    fn select_tab_id(&mut self, id: TabId) {
        if let Some(index) = self.model.tabs().iter().position(|tab| tab.id() == id) {
            self.select_tab(index);
        }
    }

    fn select_tab(&mut self, index: usize) {
        let before = self.model.active_pane();
        if self.model.select(index) {
            self.relayout();
            self.focus_moved(before);
        }
    }

    fn zoom(&mut self, action: Action) {
        let size = self.settings.font_size;
        let next = match action {
            Action::ZoomIn => size + 1,
            Action::ZoomOut => size - 1,
            _ => Settings::DEFAULT_FONT_SIZE,
        };
        if next == size || !Settings::FONT_SIZE.contains(&next) {
            return;
        }
        self.settings.font_size = next;
        self.restyle(true, false);
        self.save();
    }

    fn save(&self) {
        if let Some(store) = &self.store
            && let Err(error) = store.save(&self.settings)
        {
            eprintln!("retty: cannot save the settings: {error}");
        }
    }

    fn resize(&mut self) {
        self.cancel_tab_drag();
        if self.window.fullscreen().is_some() != self.fullscreen {
            self.style_window();
        }
        let size = self.window.inner_size();
        self.gpu.resize(size.width, size.height);
        self.layout = self.new_layout();
        let before = self.panes.get(&self.model.active_pane()).map(|pane| pane.placement.grid);
        self.relayout();
        let after = self.panes.get(&self.model.active_pane()).map(|pane| pane.placement.grid);
        if before.is_some() && before != after {
            self.show_size(Instant::now());
        }
        self.place_overlay();
    }

    /// Seconds since the window opened, the clock of the effects.
    fn time(&self) -> f32 {
        self.started.elapsed().as_secs_f32()
    }

    fn screen(&self) -> Screen {
        let size = self.window.inner_size().to_logical::<f32>(self.window.scale_factor());
        Screen {
            window: (size.width, size.height),
            scale: self.window.scale_factor() as f32,
            virtual_size: self.layout.virtual_size,
            capture: self.layout.capture,
            native: self.layout.native,
            burn_in: self.layout.burn_in,
            font_scaling: f32::from(self.settings.font_size) / 32.0,
        }
    }

    /// When something next changes on its own: the effects, every few
    /// frames of the display while any moves with time, or a closed pane
    /// or tab that can no longer be reopened.
    fn wake_at(&self) -> Option<Instant> {
        [
            self.next_tick,
            self.model.next_expiry(),
            self.bar.next_tick,
            self.prefix.deadline(),
            self.autoscroll_at,
            self.scrollbar_at,
            self.flash.map(|(_, at)| at),
            self.size_label.wake_at(Instant::now()),
            self.blink_at,
            self.bell_at,
            self.progress_at,
            self.redraw_at,
            (!self.fades.is_empty()).then(|| Instant::now() + FRAME),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    fn schedule(&mut self, now: Instant) {
        self.next_tick = (self.crt.is_some() && self.effects.animated())
            .then(|| now + self.refresh() * u32::from(self.settings.performance.effects_frame_skip));
    }

    fn tick(&mut self, now: Instant) {
        if self.size_label.active() {
            self.window.request_redraw();
        }
        if self.blink_at.is_some_and(|at| at <= now) {
            self.blink_at = None;
            self.update();
        }
        if self.scrollbar_at.is_some_and(|at| at <= now) {
            self.scrollbar_at = None;
            self.update();
        }
        if self.bell_at.is_some_and(|at| at <= now) {
            self.bell_at = None;
            self.update();
        }
        if self.progress_at.is_some_and(|at| at <= now) {
            self.progress_at = None;
            self.update();
        }
        self.bells.retain(|_, at| now.duration_since(*at) < BELL_GUARD);
        if !self.fades.is_empty() {
            self.update();
            self.fades.retain(|_, (_, at)| now.duration_since(*at) < DIM_FADE + FRAME);
        }
        if self.autoscroll_at.is_some_and(|at| at <= now) {
            self.autoscroll(now);
        }
        if let Some((pane, at)) = self.flash
            && at <= now
        {
            self.flash = None;
            if let Some(entry) = self.panes.get(&pane) {
                entry.session.terminal().clear_selection();
                self.update();
            }
        }
        if self.next_tick.is_some_and(|tick| tick <= now) {
            self.next_tick = None;
            self.window.request_redraw();
        }
        let effects = self.model.expire(now);
        if !effects.is_empty() {
            self.apply(effects);
        }
        if self.prefix.deadline().is_some_and(|deadline| deadline <= now) {
            self.prefix.cancel();
            self.compose_bar();
        }
        if self.bar.next_tick.is_some_and(|tick| tick <= now) {
            self.bar.next_tick = Some(now + Duration::from_secs(1));
            for tab in self.model.tabs() {
                if let Some(pane) = self.panes.get_mut(&tab.active()) {
                    pane.program = pane.session.foreground_process_name();
                }
            }
            let title = self.window_title(self.model.active_tab());
            if self.window.title() != title {
                self.window.set_title(&title);
            }
            self.compose_bar();
        }
    }

    fn redraw(&mut self) {
        if let Some(probe) = &mut self.frame_probe {
            probe(FrameStage::Started);
        }
        #[cfg(feature = "bench")]
        {
            self.frames += 1;
        }
        self.drawn_at = Some(Instant::now());
        self.redraw_at = None;
        if self.changed {
            self.place_ime();
        }
        let (texture, suboptimal) = match self.gpu.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture) => (texture, false),
            wgpu::CurrentSurfaceTexture::Suboptimal(texture) => (texture, true),
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.resize();
                return;
            }
            wgpu::CurrentSurfaceTexture::Timeout => {
                self.window.request_redraw();
                return;
            }
            _ => return,
        };
        let view = texture.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let encoder = self.draw(&view, self.time());
        self.gpu.queue.submit([encoder.finish()]);
        if let Some(probe) = &mut self.frame_probe {
            probe(FrameStage::Submitted);
        }
        self.window.pre_present_notify();
        self.gpu.queue.present(texture);
        if suboptimal {
            let size = self.window.inner_size();
            self.gpu.resize(size.width, size.height);
        }
        self.schedule(Instant::now());
    }

    /// Tells the input method where text goes: the prompt's cursor while
    /// one is open, otherwise the active pane's when its output is shown.
    fn place_ime(&mut self) {
        let cell = self.cell();
        let at = if let (Some(rect), Some(shown), Some(prompt)) = (self.bar.rect, self.bar.prompt, &self.prompt) {
            Some((rect[0] + shown.cursor(prompt) as u32 * cell.0, rect[1]))
        } else {
            self.panes.get(&self.model.active_pane()).and_then(|pane| {
                let terminal = pane.session.terminal();
                terminal.is_viewport_at_bottom().then(|| {
                    let cursor = &terminal.screen().cursor;
                    let (x, y) = (cursor.x.min(terminal.columns() - 1) as u32, cursor.y as u32);
                    (pane.placement.origin.0 + x * cell.0, pane.placement.origin.1 + y * cell.1)
                })
            })
        };
        let Some((x, y)) = at else { return };
        let ((left, top), (right, bottom)) = (self.to_window(x, y), self.to_window(x + cell.0, y + cell.1));
        let area = [left, top, right.saturating_sub(left).max(1), bottom.saturating_sub(top).max(1)];
        if self.ime_area != Some(area) {
            self.ime_area = Some(area);
            self.window.set_ime_cursor_area(PhysicalPosition::new(left, top), PhysicalSize::new(area[2], area[3]));
        }
    }

    /// Where the window shows the texture's pixel at `x`, `y`, in the
    /// window's physical pixels.
    fn to_window(&self, x: u32, y: u32) -> (u32, u32) {
        let (size, drawn) = (self.window.inner_size(), self.layout.drawn());
        let mut uv = (x as f32 / drawn.0.max(1) as f32, y as f32 / drawn.1.max(1) as f32);
        if self.crt.is_some() {
            uv = retty_render::crt::undistort(&self.effects, &self.screen(), uv);
        }
        ((uv.0 * size.width as f32).round().max(0.0) as u32, (uv.1 * size.height as f32).round().max(0.0) as u32)
    }

    /// Records a frame at `time` into `target`, a texture of the window's
    /// size in the surface format.
    fn draw(&mut self, target: &wgpu::TextureView, time: f32) -> wgpu::CommandEncoder {
        let screen = self.screen();
        let mut encoder = self.gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let size = (self.gpu.config.width, self.gpu.config.height);
        let scale = self.window.scale_factor() as f32;
        let Some(crt) = &mut self.crt else {
            self.draw_panes(&mut encoder, target, size);
            self.size_label.draw(&self.gpu, &mut encoder, target, size, scale, Instant::now());
            return encoder;
        };
        crt.configure(&self.gpu.device, &self.gpu.queue, &self.effects, &screen, time);
        let changed = std::mem::take(&mut self.changed);
        if changed && let Some(capture) = crt.capture() {
            let capture = capture.clone();
            self.draw_panes(&mut encoder, &capture, self.layout.drawn());
        }
        if let Some(crt) = &mut self.crt {
            crt.render(&self.gpu.queue, &mut encoder, target, time, changed);
        }
        self.size_label.draw(&self.gpu, &mut encoder, target, size, scale, Instant::now());
        encoder
    }

    /// Draws the active tab's panes into `target` of `size` pixels.
    fn draw_panes(&mut self, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, size: (u32, u32)) {
        let tab = self.model.active_tab();
        let shown = tab.panes();
        let active = tab.active();
        let split = shown.len() > 1;
        let scale = if self.font.low_resolution { 1.0 } else { self.window.scale_factor() as f32 };
        let default_shape = match self.settings.terminal.cursor_shape {
            retty_config::CursorShape::Block => CursorShape::Block,
            retty_config::CursorShape::Bar => CursorShape::Bar,
            retty_config::CursorShape::Underline => CursorShape::Underline,
        };
        let mut paints = Vec::with_capacity(shown.len());
        let now = Instant::now();
        let (text_on, text_flip) = blink_phase(self.started, now);
        let (cursor_on, cursor_flip) = blink_phase(self.cursor_epoch, now);
        let cell = self.cell();
        let visibility = self.settings.terminal.scrollbar_visibility;
        self.blink_at = None;
        self.scrollbar_at = None;
        for id in &shown {
            let Some(pane) = self.panes.get_mut(id) else { continue };
            pane.session.take_output();
            let mut terminal = pane.session.terminal();
            pane.view.frozen = terminal.is_synchronized();
            let cursor = self.focused && *id == active;
            let blinks = cursor && terminal.cursor_style().blink.unwrap_or(self.settings.terminal.cursor_blink);
            pane.view.cursor_visible = cursor && (!blinks || cursor_on);
            pane.view.blink_visible = text_on;
            if self.profile.font.ligatures {
                pane.frame.update_ligatures(&mut terminal, &pane.view, &mut self.glyphs);
            } else {
                pane.frame.update(&mut terminal, &pane.view);
            }
            pane.scrollbar.update(&terminal, pane.placement, cell, visibility, now);
            let flips = [blinks.then_some(cursor_flip), pane.frame.blinks().then_some(text_flip)];
            self.blink_at = flips.into_iter().flatten().chain(self.blink_at).min();
            paints.push((
                *id,
                Paint {
                    cursor_shape: terminal.cursor_style().shape.unwrap_or(default_shape),
                    cursor_color: terminal.colors().get(ColorSlot::Cursor),
                    scale,
                    origin: pane.placement.origin,
                    clip: split.then_some(pane.placement.clip),
                    text_offset: 0,
                },
            ));
        }
        let Gpu { device, queue, .. } = &self.gpu;
        for _ in 0..2 {
            let generation = self.glyphs.generation();
            for (id, paint) in &paints {
                if let Some(pane) = self.panes.get_mut(id) {
                    let (grid, frame) = (&mut pane.grid, &pane.frame);
                    self.renderer.prepare(device, queue, encoder, grid, frame, &mut self.glyphs, paint, size);
                }
            }
            let overlay =
                self.overlay.iter_mut().flat_map(|overlay| overlay.layers.iter_mut().chain(&mut overlay.logo));
            let centered = ((self.font.line_spacing.max(0.0) as u32).div_ceil(2) as f32 * scale).round() as u32;
            let bar = [&mut self.bar.layer, &mut self.bar.right].into_iter().map(|layer| (layer, true));
            let others = std::iter::once(&mut self.menu_bar.layer).chain(overlay);
            for (layer, status) in bar.chain(others.map(|layer| (layer, false))) {
                let Some(rect) = layer.rect else { continue };
                if status {
                    layer.frame.update_labels(&mut layer.terminal, &mut self.glyphs);
                } else {
                    layer.frame.update(&mut layer.terminal, &View::default());
                }
                let paint = Paint {
                    cursor_shape: CursorShape::Block,
                    cursor_color: None,
                    scale,
                    origin: layer.origin,
                    clip: Some(rect),
                    text_offset: if status { centered } else { 0 },
                };
                let (grid, frame) = (&mut layer.grid, &layer.frame);
                self.renderer.prepare(device, queue, encoder, grid, frame, &mut self.glyphs, &paint, size);
            }
            if self.glyphs.generation() == generation {
                break;
            }
        }
        let background = self.panes.get(&active).map_or(Rgb::new(0, 0, 0), |pane| pane.grid.background());
        let mut under = Vec::new();
        let mut over = Vec::new();
        if split {
            let space = self.space();
            for id in &shown {
                let Some(pane) = self.panes.get(id) else { continue };
                if pane.grid.background() != background {
                    under.push((pane.placement.clip, rgba(pane.grid.background(), u8::MAX)));
                }
            }
            let line = rgba(self.line_color(), u8::MAX);
            for border in self.model.active_tab().layout(space).borders {
                over.push((self.layout.line(border.rect, space), line));
            }
        }
        self.progress_at = None;
        let thickness = (PROGRESS_HEIGHT * self.layout.unit.1).round().max(1.0) as u32;
        for id in &shown {
            let Some(pane) = self.panes.get(id) else { continue };
            if let Some(bar) = pane.progress.bar(now) {
                let [x, y, width, _] = pane.placement.clip;
                let (start, end) = (
                    (bar.start * width as f32).round() as u32,
                    ((bar.start + bar.width) * width as f32).round() as u32,
                );
                let palette = self.palette();
                let color = match bar.look {
                    progress::Look::Normal => rgba(palette.flag, 230),
                    progress::Look::Error => rgba(palette.danger, 230),
                    progress::Look::Paused => rgba(palette.flag_dim, 140),
                };
                if end > start {
                    over.push(([x + start, y, end - start, thickness], color));
                }
                let next = if bar.moving { Some(now + FRAME) } else { pane.progress.expires() };
                self.progress_at = next.into_iter().chain(self.progress_at).min();
            }
            if let Some((rect, opacity, next)) = pane.scrollbar.draw(now, self.scrollbar_hover == Some(*id)) {
                over.push((rect, rgba(self.palette().bright, opacity)));
                self.scrollbar_at = next.into_iter().chain(self.scrollbar_at).min();
            }
            let target = if *id == active || !split { 0.0 } else { f32::from(DIM) };
            let alpha = self.fades.get(id).map_or(target, |&(from, at)| fade(from, target, at, now));
            if alpha.round() > 0.0 {
                over.push((pane.placement.clip, [0, 0, 0, alpha.round() as u8]));
            }
        }
        self.drawn.clone_from(&shown);
        if let Some(pane) = self.drop_target.and_then(|id| self.panes.get(&id)) {
            over.push((pane.placement.clip, [u8::MAX, u8::MAX, u8::MAX, 38]));
        }
        self.bell_at = None;
        for id in &shown {
            if self.settings.bell.visual
                && let (Some(pane), Some(at)) = (self.panes.get(id), self.bells.get(id))
                && now < *at + BELL_FLASH
            {
                self.bell_at = Some(now + FRAME);
                let alpha = bell_flash(now.duration_since(*at));
                if alpha > 0 {
                    over.push((pane.placement.clip, [u8::MAX, u8::MAX, u8::MAX, alpha]));
                }
            }
        }
        for rect in [self.bar.rect, self.menu_bar.layer.rect].into_iter().flatten() {
            over.push((rect, rgba(self.palette().base, u8::MAX)));
        }
        if self.prompt.is_some()
            && let (Some(left), Some(right)) = (self.bar.layer.rect, self.bar.right.rect)
        {
            let end = left[0] + left[2];
            over.push(([end, left[1], right[0].saturating_sub(end), left[3]], rgba(self.palette().flag, u8::MAX)));
        }
        self.renderer.prepare_fills(device, queue, &mut self.under, under, size);
        self.renderer.prepare_fills(device, queue, &mut self.over, over, size);
        let panel = self.overlay.iter().flat_map(|overlay| overlay.scene.fills.iter().copied());
        let marker = self.bar.drag.and_then(|drag| {
            let (_, edge) = drag.target?;
            let [left, top, _, height] = self.layout.bar?;
            let cell = self.cell().0;
            let width = (cell / 5).max(1);
            let x = left + (edge as u32 * cell).saturating_sub(width / 2);
            Some(([x, top, width, height], rgba(self.palette().bright, u8::MAX)))
        });
        self.renderer.prepare_fills(device, queue, &mut self.panel, marker.into_iter().chain(panel), size);
        let mut pass = Renderer::pass(encoder, target, background);
        self.renderer.draw_fills(&mut pass, &self.under, size);
        for id in &shown {
            if let Some(pane) = self.panes.get(id) {
                self.renderer.draw(&mut pass, &pane.grid);
            }
        }
        self.renderer.draw_fills(&mut pass, &self.over, size);
        for layer in [&self.bar.layer, &self.bar.right, &self.menu_bar.layer] {
            if layer.rect.is_some() {
                self.renderer.draw(&mut pass, &layer.grid);
            }
        }
        self.renderer.draw_fills(&mut pass, &self.panel, size);
        for layer in self.overlay.iter().flat_map(|overlay| overlay.layers.iter().chain(&overlay.logo)) {
            if layer.rect.is_some() {
                self.renderer.draw(&mut pass, &layer.grid);
            }
        }
    }

    /// The color of the lines between panes: a fifth of the way from the
    /// scheme's background to its text, or dark grey for tinted profiles.
    fn line_color(&self) -> Rgb {
        if self.profile.custom_colors() {
            return Rgb::new(0x3a, 0x3a, 0x3a);
        }
        let scheme = self.profile.scheme();
        let (text, background) = (scheme.foreground(), scheme.background());
        let mix = |text: u8, background: u8| {
            (f32::from(background) + (f32::from(text) - f32::from(background)) * 0.2).round() as u8
        };
        Rgb::new(mix(text.r, background.r), mix(text.g, background.g), mix(text.b, background.b))
    }

    /// Draws a frame at `time` off screen and reads it back.
    fn snapshot(&mut self, time: f32) -> Snapshot {
        let (width, height, format) = (self.gpu.config.width, self.gpu.config.height, self.gpu.config.format);
        let device = self.gpu.device.clone();
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("snapshot"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        self.changed = true;
        let encoder = self.draw(&texture.create_view(&wgpu::TextureViewDescriptor::default()), time);
        let snapshot = read_back(&self.gpu, encoder, &texture);
        self.changed = true;
        self.window.request_redraw();
        snapshot
    }

    fn key(&mut self, event: &winit::event::KeyEvent) {
        let PhysicalKey::Code(code) = event.physical_key else { return };
        if event.state == ElementState::Pressed {
            self.restart_blink();
        }
        if event.state == ElementState::Released && self.taken.remove(&code) {
            return;
        }
        let named = match &event.logical_key {
            LogicalKey::Named(named) => Some(*named),
            _ => None,
        };
        let text = event.text.as_deref().filter(|text| !text.chars().all(char::is_control)).unwrap_or("");
        let unshifted = match event.key_without_modifiers() {
            LogicalKey::Character(text) => text.chars().next(),
            _ => None,
        };
        if event.state == ElementState::Pressed && self.bar.drag.is_some() && named == Some(NamedKey::Escape) {
            self.cancel_tab_drag();
            self.taken.insert(code);
            return;
        }
        if event.state == ElementState::Pressed && self.overlay_key(named, Instant::now()) {
            self.taken.insert(code);
            return;
        }
        if event.state == ElementState::Pressed && self.prompt.is_some() {
            let action = keys::chord(named, unshifted, self.mods).and_then(|chord| self.settings.keys.action(&chord));
            if !action.is_some_and(|action| self.prompt_action(action)) {
                let command = cfg!(target_os = "macos") && self.mods.contains(Mods::SUPER);
                self.edit(named, if command || action.is_some() { "" } else { text });
            }
            self.taken.insert(code);
            return;
        }
        if event.state == ElementState::Pressed && self.shortcut(named, text, unshifted) {
            self.taken.insert(code);
            return;
        }
        if event.state == ElementState::Pressed && self.edit_key(keys::key(code, named)) {
            self.taken.insert(code);
            return;
        }
        let mut consumed = Mods::empty();
        if !text.is_empty() {
            consumed |= self.mods & Mods::SHIFT;
            if unshifted
                .is_some_and(|c| !text.starts_with(c) && !text.starts_with(c.to_uppercase().next().unwrap_or(c)))
            {
                consumed |= self.mods & Mods::ALT;
            }
        }
        self.send_key(&KeyEvent {
            action: match (event.state, event.repeat) {
                (ElementState::Released, _) => KeyAction::Release,
                (ElementState::Pressed, true) => KeyAction::Repeat,
                (ElementState::Pressed, false) => KeyAction::Press,
            },
            key: keys::key(code, named),
            mods: self.mods,
            consumed_mods: consumed,
            composing: false,
            text,
            unshifted,
        });
    }

    /// Runs what a key press is bound to, through the prefix or a
    /// shortcut. Returns whether it was taken.
    fn shortcut(&mut self, named: Option<winit::keyboard::NamedKey>, text: &str, unshifted: Option<char>) -> bool {
        let now = Instant::now();
        match self.prefix.press(keys::prefix_key(named, text), now) {
            Outcome::Pass => {}
            Outcome::Taken => {
                self.compose_bar();
                return true;
            }
            Outcome::Run(action) => {
                self.run(action, now);
                self.compose_bar();
                return true;
            }
            Outcome::SelectTab(index) => {
                self.select_tab(index);
                return true;
            }
        }
        let Some(chord) = keys::chord(named, unshifted, self.mods) else { return false };
        if let Some(action) = self.settings.keys.action(&chord) {
            self.run(action, now);
            return true;
        }
        let tab_key = if cfg!(target_os = "macos") { chord.super_key } else { chord.alt };
        let others = chord.ctrl || chord.shift || if cfg!(target_os = "macos") { chord.alt } else { chord.super_key };
        if let ChordKey::Char(digit @ '1'..='9') = chord.key
            && tab_key
            && !others
        {
            self.select_tab(digit as usize - '1' as usize);
            return true;
        }
        false
    }

    /// The pane dropped files go to: the one under the pointer, else the
    /// active one; none while a prompt or a panel takes the input.
    fn drop_pane(&self) -> Option<PaneId> {
        if self.prompt.is_some() || self.overlay.is_some() {
            return None;
        }
        Some(self.pane_at_pointer().unwrap_or_else(|| self.model.active_pane()))
    }

    fn hover_files(&mut self, hovering: bool) {
        let target = if hovering { self.drop_pane() } else { None };
        if target != self.drop_target {
            self.drop_target = target;
            self.update();
        }
    }

    /// Pastes the paths of the files dropped together, quoted for a shell.
    fn drop_files(&mut self) {
        let paths = std::mem::take(&mut self.dropped);
        self.hover_files(false);
        if let Some(pane) = self.drop_pane() {
            self.paste_text(pane, &shell_quoted(&paths));
        }
    }

    /// Does what was confirmed, without asking again.
    pub(crate) fn confirmed(&mut self, closing: Confirm) {
        let paste = self.paste.take();
        self.close_overlay();
        let before = self.model.active_pane();
        let now = Instant::now();
        let effects = match closing {
            Confirm::Paste(pane) => {
                if let Some(bytes) = paste {
                    self.send_paste(pane, &bytes);
                }
                return;
            }
            Confirm::Pane(pane) => self.model.close_pane(pane, now),
            Confirm::Tab(id) => {
                let Some(index) = self.model.tabs().iter().position(|tab| tab.id() == id) else { return };
                self.model.close_tab(index, now)
            }
            Confirm::Window => vec![Effect::CloseWindow],
            Confirm::App => {
                let _ = self.proxy.send_event(Wake::Quit);
                Vec::new()
            }
        };
        self.apply(effects);
        self.focus_moved(before);
        self.compose_bar();
    }

    /// Resizes the window so the pane gets `lines` and `columns` (0 keeps
    /// one, and at least 10 by 40), when the settings let programs and the
    /// pane is alone in the active tab of a window that is not fullscreen.
    fn resize_to_grid(&mut self, pane: PaneId, lines: u16, columns: u16) {
        let tab = self.model.active_tab();
        if !self.settings.window.allow_resize
            || tab.active() != pane
            || tab.panes().len() != 1
            || self.window.fullscreen().is_some()
        {
            return;
        }
        let Some(entry) = self.panes.get(&pane) else { return };
        let (now_lines, now_columns) = entry.placement.grid;
        let size = self.window.inner_size();
        let (drawn, cell) = (self.layout.drawn(), self.cell());
        let step = |target: u16, minimum: u16, now: usize, cell: u32, window: u32, drawn: u32| {
            if target == 0 {
                return window;
            }
            let cells = f64::from(target.max(minimum)) - now as f64;
            let pixels = cells * f64::from(cell) * f64::from(window) / f64::from(drawn.max(1));
            (f64::from(window) + pixels).ceil().max(1.0) as u32
        };
        let width = step(columns, 40, now_columns, cell.0, size.width, drawn.0);
        let height = step(lines, 10, now_lines, cell.1, size.height, drawn.1);
        if (width, height) != (size.width, size.height) {
            let _ = self.window.request_inner_size(winit::dpi::PhysicalSize::new(width, height));
        }
    }

    /// Flashes the pane and beeps as the settings ask, at most once in
    /// `BELL_GUARD`, unless the pane is closed and waiting to be reopened.
    fn bell(&mut self, pane: PaneId, now: Instant) {
        if self.model.is_closed(pane) || self.bells.get(&pane).is_some_and(|at| now.duration_since(*at) < BELL_GUARD) {
            return;
        }
        self.bells.insert(pane, now);
        if self.settings.bell.visual {
            self.update();
        }
        if self.settings.bell.audible {
            self.bell.ring();
        }
    }

    /// Sends or scrolls as `keys::editing` says for `key`; returns
    /// whether it did.
    fn edit_key(&mut self, key: Key) -> bool {
        let Some(pane) = self.panes.get(&self.model.active_pane()) else { return false };
        let mut terminal = pane.session.terminal();
        let legacy = terminal.keyboard_flags() == 0;
        let mac = cfg!(target_os = "macos");
        let Some(editing) = keys::editing(key, self.mods, legacy, terminal.is_alternate(), mac) else { return false };
        match editing {
            keys::Editing::Send(bytes) => {
                terminal.scroll_viewport_to_bottom();
                terminal.clear_selection();
                drop(terminal);
                pane.session.write(bytes);
            }
            keys::Editing::Pages(pages) => {
                let lines = terminal.lines() as i64;
                terminal.scroll_viewport(pages * lines);
            }
            keys::Editing::Top => terminal.scroll_viewport_to(0),
            keys::Editing::Bottom => terminal.scroll_viewport_to_bottom(),
        }
        self.changed = true;
        self.window.request_redraw();
        true
    }

    fn send_key(&mut self, key: &KeyEvent) {
        let Some(pane) = self.panes.get(&self.model.active_pane()) else { return };
        let mut bytes = Vec::new();
        {
            let mut terminal = pane.session.terminal();
            encode_key(key, KeyOptions::from_terminal(&terminal), &mut bytes);
            if !bytes.is_empty() {
                terminal.scroll_viewport_to_bottom();
                terminal.clear_selection();
            }
        }
        pane.session.write(&bytes);
        if key.action != KeyAction::Release && !key.text.is_empty() && !bytes.is_empty() {
            self.hide_pointer();
        }
    }

    fn write(&mut self, bytes: &[u8]) {
        if self.confirming().is_some() {
            return;
        }
        if self.prompt.is_some() {
            self.edit(None, &String::from_utf8_lossy(bytes));
            return;
        }
        if let Some(pane) = self.panes.get(&self.model.active_pane()) {
            pane.session.write(bytes);
            self.hide_pointer();
        }
    }

    fn hide_pointer(&mut self) {
        if self.settings.terminal.hide_pointer_while_typing && !self.pointer_hidden {
            self.pointer_hidden = true;
            self.window.set_cursor_visible(false);
        }
    }

    fn show_pointer(&mut self) {
        if self.pointer_hidden {
            self.pointer_hidden = false;
            self.window.set_cursor_visible(true);
        }
    }

    /// Shows the cursor and starts its blink over, as typing and focus do.
    fn restart_blink(&mut self) {
        self.cursor_epoch = Instant::now();
        if self.blink_at.is_some() {
            self.update();
        }
    }

    fn focus(&mut self, focused: bool) {
        self.show_pointer();
        self.focused = focused;
        if !focused {
            self.cancel_tab_drag();
            self.scrollbar_hover = None;
            if matches!(self.held, Some(Held::Scrollbar(..))) {
                self.held = None;
            }
        }
        self.cursor_epoch = Instant::now();
        if let Some(pane) = self.panes.get(&self.model.active_pane()) {
            pane.report_focus(focused);
        }
        self.update();
    }

    /// The pane shown at the pointer.
    fn pane_at_pointer(&self) -> Option<PaneId> {
        let (x, y) = self.pointer?;
        let (x, y) = (x as u32, y as u32);
        self.model.active_tab().panes().into_iter().find(|id| {
            self.panes.get(id).is_some_and(|pane| {
                let [left, top, width, height] = pane.placement.clip;
                x >= left && x < left + width && y >= top && y < top + height
            })
        })
    }

    /// The menu whose title in the menu bar is under the pointer.
    fn menu_at_pointer(&self) -> Option<usize> {
        let (x, y) = self.pointer?;
        let [left, top, width, height] = self.menu_bar.layer.rect?;
        let (x, y) = (x as u32, y as u32);
        if x < left || x >= left + width || y < top || y >= top + height {
            return None;
        }
        let column = ((x - left) / self.cell().0.max(1)) as usize;
        self.menu_bar.titles.iter().position(|columns| columns.contains(&column))
    }

    /// The pointer's fractional column in the drawn bar.
    fn bar_position(&self) -> Option<f64> {
        let (x, y) = self.pointer?;
        let [left, top, width, height] = self.bar.rect?;
        let (x, y) = (x - left as f32, y - top as f32);
        if !(0.0..width as f32).contains(&x) || !(0.0..height as f32).contains(&y) {
            return None;
        }
        Some(f64::from(x) / f64::from(self.cell().0.max(1)))
    }

    /// The classic tab under the pointer in a drawn bar.
    fn hovered_tab(&self) -> Option<TabId> {
        self.layout.bar?;
        classic::tab_at(&self.bar.buttons, self.bar_position()?)
    }

    fn hover_tabs(&mut self) {
        let hover = self.hovered_tab();
        if hover != self.bar.hover {
            self.bar.hover = hover;
            self.compose_bar();
        }
    }

    /// The tab or tab control under the pointer in a drawn bar.
    fn tab_at_pointer(&self) -> Option<TabEvent> {
        let x = self.bar_position()?;
        let column = x as usize;
        if self.settings.status_bar.classic_tabs {
            self.layout.bar?;
            let button = self.bar.buttons.iter().find(|button| button.span.contains(&column))?;
            return Some(match button.click {
                Click::Select(id) => TabEvent::Press(id, x),
                click => TabEvent::Click(click),
            });
        }
        let (_, index) = self.bar.tabs.iter().find(|(columns, _)| columns.contains(&column))?;
        Some(TabEvent::Click(Click::Select(self.model.tabs()[*index].id())))
    }

    /// Moves the prompt's cursor to the character under the pointer.
    /// Returns whether the pointer is on the prompt's text.
    fn click_prompt(&mut self) -> bool {
        let shown = self.bar.prompt.zip(self.bar_position()).zip(self.prompt.as_ref());
        let Some(index) = shown.and_then(|((shown, x), prompt)| shown.index(prompt, x as usize)) else {
            return false;
        };
        let Some(prompt) = &mut self.prompt else { return false };
        prompt.cursor = index.min(prompt.text.chars().count());
        prompt.anchor = None;
        self.compose_bar();
        true
    }

    /// The border within reach of the pointer.
    fn border_at_pointer(&self) -> Option<Border> {
        let (x, y) = self.pointer?;
        let (x, y) = self.layout.to_space(x, y);
        let (x, y) = (u32::try_from(x).ok()?, u32::try_from(y).ok()?);
        self.model.active_tab().layout(self.space()).border_at(x, y, BORDER_REACH).cloned()
    }

    fn pointer_moved(&mut self, x: f64, y: f64) {
        self.show_pointer();
        let size = self.window.inner_size();
        let drawn = self.layout.drawn();
        let mut uv = ((x / f64::from(size.width.max(1))) as f32, (y / f64::from(size.height.max(1))) as f32);
        if self.crt.is_some() {
            uv = retty_render::crt::distort(&self.effects, &self.screen(), uv);
        }
        let (x, y) = (uv.0 * drawn.0 as f32, uv.1 * drawn.1 as f32);
        self.pointer = Some((x, y));
        if self.bar.drag.is_some() && self.layout.bar.is_some() {
            self.tab_event(TabEvent::Drag(self.bar_position()));
            return;
        }
        if let Some(border) = self.dragging.clone() {
            let (x, y) = self.layout.to_space(x, y);
            let at = match border.axis {
                retty_model::Axis::Horizontal => x,
                retty_model::Axis::Vertical => y,
            };
            let space = self.space();
            if self.model.drag(&border, at - i64::from(border.line()), space) {
                self.dragging =
                    self.model.active_tab().layout(space).borders.into_iter().find(|moved| moved.same(&border));
                self.relayout();
            }
            return;
        }
        if self.confirming().is_none() {
            self.mouse_moved(Instant::now());
        }
        self.hover_tabs();
        self.overlay_hover();
        let icon = match self.border_at_pointer().map(|border| border.axis) {
            _ if self.held.is_some() => return,
            _ if self.pointer_in_overlay()
                || self.overlay.as_ref().is_some_and(|overlay| {
                    !matches!(overlay.kind, overlay::Kind::Menu(_) | overlay::Kind::BarMenu(_))
                }) =>
            {
                CursorIcon::Default
            }
            Some(retty_model::Axis::Horizontal) => CursorIcon::ColResize,
            Some(retty_model::Axis::Vertical) => CursorIcon::RowResize,
            None => match self.pane_at_pointer() {
                Some(pane) if self.tab_at_pointer().is_none() => self.pane_cursor(pane),
                _ => CursorIcon::Default,
            },
        };
        self.window.set_cursor(icon);
    }

    fn click(&mut self, button: MouseButton, state: ElementState) {
        self.show_pointer();
        let now = Instant::now();
        if button == MouseButton::Left && state == ElementState::Released {
            self.pressure_stage = 0;
        }
        if button == MouseButton::Left
            && state == ElementState::Released
            && self.bar.drag.is_some()
            && self.layout.bar.is_some()
        {
            self.tab_event(TabEvent::Release(self.bar_position()));
            return;
        }
        if state == ElementState::Released && self.dragging.take().is_some() {
            return;
        }
        if state == ElementState::Pressed
            && button == MouseButton::Left
            && self.held.is_none()
            && self.confirming().is_none()
            && let Some(index) = self.menu_at_pointer()
        {
            self.toggle_bar_menu(index);
            return;
        }
        if state == ElementState::Pressed
            && (self.held.is_none() || self.confirming().is_some())
            && self.overlay_press(button == MouseButton::Left, now)
        {
            return;
        }
        if state == ElementState::Pressed && button == MouseButton::Left && self.held.is_none() {
            if self.click_prompt() {
                return;
            }
            if let Some(event) = self.tab_at_pointer() {
                self.tab_event(event);
                return;
            }
            if let Some(border) = self.border_at_pointer() {
                self.dragging = Some(border);
                return;
            }
            let before = self.model.active_pane();
            if let Some(pane) = self.pane_at_pointer()
                && self.model.focus(pane)
            {
                self.relayout();
                self.focus_moved(before);
            }
        }
        self.mouse_button(button, state, now);
    }
}

fn direction(action: Action) -> Direction {
    match action {
        Action::FocusLeft | Action::ResizeLeft | Action::SplitLeft => Direction::Left,
        Action::FocusRight | Action::ResizeRight | Action::SplitRight => Direction::Right,
        Action::FocusUp | Action::ResizeUp | Action::SplitUp => Direction::Up,
        _ => Direction::Down,
    }
}

fn rgba(color: Rgb, alpha: u8) -> [u8; 4] {
    [color.r, color.g, color.b, alpha]
}

fn mods(modifiers: winit::event::Modifiers) -> Mods {
    let state = modifiers.state();
    let mut mods = Mods::empty();
    for (held, flag) in [
        (ModifiersState::SHIFT, Mods::SHIFT),
        (ModifiersState::CONTROL, Mods::CTRL),
        (ModifiersState::ALT, Mods::ALT),
        (ModifiersState::SUPER, Mods::SUPER),
    ] {
        mods.set(flag, state.contains(held));
    }
    let right = |key: ModifiersKeyState, left: ModifiersKeyState| {
        key == ModifiersKeyState::Pressed && left != ModifiersKeyState::Pressed
    };
    mods.set(Mods::SHIFT_RIGHT, right(modifiers.rshift_state(), modifiers.lshift_state()));
    mods.set(Mods::CTRL_RIGHT, right(modifiers.rcontrol_state(), modifiers.lcontrol_state()));
    mods.set(Mods::ALT_RIGHT, right(modifiers.ralt_state(), modifiers.lalt_state()));
    mods.set(Mods::SUPER_RIGHT, right(modifiers.rsuper_state(), modifiers.lsuper_state()));
    mods
}

impl ApplicationHandler<Wake> for App {
    fn new_events(&mut self, _event_loop: &ActiveEventLoop, cause: StartCause) {
        let now = Instant::now();
        for terminal in &mut self.terminals {
            if terminal.redraw_at.is_some_and(|at| at <= now) {
                terminal.redraw_at = None;
                terminal.window.request_redraw();
            }
        }
        if let StartCause::ResumeTimeReached { .. } = cause {
            let now = Instant::now();
            for terminal in &mut self.terminals {
                terminal.tick(now);
            }
            if self.save_at.is_some_and(|at| at <= now) {
                self.save();
            }
            if self.checkpoint_at.is_some_and(|at| at <= now) {
                self.checkpoint_at = Some(now + CHECKPOINT);
                if let Some(saver) = &mut self.saver {
                    saver.save(&self.terminals, true);
                }
            }
            if let Some(settings) = &mut self.settings
                && settings.repaint_at.is_some_and(|at| at <= now)
            {
                settings.repaint_at = None;
                settings.window.request_redraw();
            }
        }
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        if self.save_at.is_some() {
            self.save();
        }
        if let Some(saver) = &mut self.saver
            && !self.terminals.is_empty()
        {
            saver.save(&self.terminals, false);
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.terminals.is_empty() {
            return;
        }
        for terminal in &mut self.terminals {
            if !terminal.dropped.is_empty() {
                terminal.drop_files();
            }
        }
        if self.terminals.iter().any(|terminal| terminal.closed) {
            if self.save_at.is_some() {
                self.save();
            }
            if let Some(saver) = &mut self.saver
                && self.terminals.iter().all(|terminal| terminal.closed)
            {
                saver.save(&self.terminals, false);
            }
            self.terminals.retain(|terminal| !terminal.closed);
            if self.terminals.is_empty() {
                event_loop.exit();
                return;
            }
        }
        let terminals = self.terminals.iter().filter_map(Terminal::wake_at);
        let settings = self.settings.as_ref().and_then(|settings| settings.repaint_at);
        let wake = terminals.chain([settings, self.save_at, self.checkpoint_at].into_iter().flatten()).min();
        event_loop.set_control_flow(wake.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.notifier.is_some() {
            return;
        }
        self.notifier = Some(notify::Notifier::new(self.proxy.clone()));
        let store = self.config.session.take();
        let contents = self.config.settings.tabs.restore_scrollback;
        let mut windows = self.config.restore.take().map_or_default(|session| session.windows).into_iter();
        let read = |window| store.as_ref().map(|store| restore::Restore::read(window, store, contents));
        let first = windows.next().and_then(read);
        #[cfg(target_os = "macos")]
        let mut launched = macos::launched_folders().into_iter();
        #[cfg(target_os = "macos")]
        if self.config.workdir.is_none() {
            self.config.workdir = launched.next();
        }
        let terminal = Terminal::new(event_loop, &self.proxy, &mut self.config, None, first);
        let first = terminal.window.id();
        self.terminals.push(terminal);
        self.active = Some(first);
        for window in windows {
            let restore = read(window);
            self.open(event_loop, None, restore);
        }
        if let Some(terminal) = self.terminals.first() {
            self.active = Some(first);
            terminal.window.focus_window();
        }
        self.saver = store.map(restore::Saver::new);
        #[cfg(target_os = "macos")]
        {
            self.menu = Some(menu::MenuBar::new(self.proxy.clone(), &self.config.settings.keys));
            macos::install(self.proxy.clone());
            for folder in launched {
                self.open(event_loop, Some(folder), None);
            }
        }
        self.checkpoint_at = self.saver.as_ref().map(|_| Instant::now() + CHECKPOINT);
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, wake: Wake) {
        match wake {
            Wake::Output(pane) => {
                if let Some(terminal) = self.holding(pane)
                    && terminal.panes.get(&pane).is_some_and(|pane| pane.visible)
                {
                    terminal.output();
                }
            }
            Wake::Title(pane, title) => {
                if let Some(terminal) = self.holding(pane) {
                    if let Some(pane) = terminal.panes.get_mut(&pane) {
                        pane.title = Some(title);
                    }
                    terminal.relayout();
                }
            }
            Wake::Exited(pane) => {
                if let Some(terminal) = self.holding(pane) {
                    let before = terminal.model.active_pane();
                    terminal.panes.remove(&pane);
                    let effects = terminal.model.exited(pane);
                    terminal.apply(effects);
                    terminal.ended = terminal.closed;
                    terminal.focus_moved(before);
                }
            }
            Wake::Bell(pane) => {
                if let Some(terminal) = self.holding(pane) {
                    terminal.bell(pane, Instant::now());
                }
            }
            Wake::Progress(pane, state, percent) => {
                if let Some(terminal) = self.holding(pane)
                    && let Some(entry) = terminal.panes.get_mut(&pane)
                {
                    entry.progress.report(state, percent, Instant::now());
                    terminal.update();
                }
            }
            Wake::Notice(pane, notice) => {
                let post = self.holding(pane).and_then(|terminal| terminal.notice(pane, notice));
                if let (Some(post), Some(notifier)) = (post, &mut self.notifier) {
                    notifier.post(&post);
                }
            }
            Wake::Notified(key) => {
                if let Some(pane) = self.notifier.as_mut().and_then(|notifier| notifier.clicked(key))
                    && let Some(terminal) = self.holding(pane)
                {
                    terminal.show_pane(pane);
                }
            }
            Wake::Resize(pane, lines, columns) => {
                if let Some(terminal) = self.holding(pane) {
                    terminal.resize_to_grid(pane, lines, columns);
                }
            }
            Wake::Activity(pane) => {
                if let Some(terminal) = self.holding(pane) {
                    let tab = terminal.model.tab_of(pane).map(retty_model::Tab::id);
                    if let Some(tab) = tab.filter(|tab| *tab != terminal.model.active_tab().id()) {
                        terminal.activity.insert(tab);
                        terminal.compose_bar();
                    }
                }
            }
            Wake::Search(pane, result) => {
                if let Some(terminal) = self.holding(pane) {
                    terminal.search_result(pane, &result);
                }
            }
            Wake::Quit => event_loop.exit(),
            Wake::AskQuit(window) => self.quit(event_loop, window),
            Wake::NewWindow(workdir) => self.open(event_loop, workdir, None),
            Wake::Menu(action) => self.menu(event_loop, action),
            #[cfg(target_os = "macos")]
            Wake::TabBar(id, event) => {
                if let Some(terminal) = self.terminals.iter_mut().find(|terminal| terminal.window.id() == id)
                    && terminal.bar.titlebar.is_some()
                {
                    terminal.tab_event(event);
                }
            }
            Wake::Woke => {
                for terminal in &mut self.terminals {
                    terminal.compose_bar();
                    terminal.resize();
                    terminal.update();
                }
            }
            #[cfg(target_os = "macos")]
            Wake::ExitedFullScreen => {
                for terminal in &mut self.terminals {
                    if terminal.window.fullscreen().is_some() != terminal.fullscreen {
                        terminal.resize();
                    }
                }
            }
            Wake::Settings => {
                if let Some(settings) = &self.settings {
                    settings.window.focus_window();
                } else if let Some(terminal) = self.active() {
                    let store = terminal.store.clone();
                    let settings = ui::SettingsWindow::open(event_loop, &terminal.gpu, store, &terminal.settings);
                    self.settings = Some(settings);
                }
            }
            Wake::Run(Action::CloseWindow) if self.settings.is_some() => self.settings = None,
            wake => self.probe(wake),
        }
    }

    fn window_event(&mut self, _event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let index = self.active_index();
        if let Some(settings) = &mut self.settings
            && settings.window.id() == id
        {
            let Some(terminal) = self.terminals.get(index) else { return };
            let request = match event {
                WindowEvent::CloseRequested => Some(ui::Request::Close),
                WindowEvent::Focused(focused) => {
                    self.settings_focused = focused;
                    settings.event(&terminal.gpu, &event)
                }
                WindowEvent::RedrawRequested => {
                    if let Some((new, profile)) = settings.draw(&terminal.gpu, &terminal.settings, &terminal.profile) {
                        for terminal in &mut self.terminals {
                            terminal.apply_settings(new.clone(), profile.clone());
                        }
                        self.save_at.get_or_insert_with(|| Instant::now() + SAVE_DELAY);
                        settings.window.request_redraw();
                        self.menu_shortcuts();
                    }
                    None
                }
                event => settings.event(&terminal.gpu, &event),
            };
            match request {
                Some(ui::Request::Close) => {
                    self.settings = None;
                    self.menu_shortcuts();
                }
                Some(ui::Request::Run(action)) => self.terminals[index].run(action, Instant::now()),
                None => {}
            }
            self.menu_shortcuts();
            return;
        }
        let Some(terminal) = self.terminals.iter_mut().find(|terminal| terminal.window.id() == id) else { return };
        match event {
            WindowEvent::CloseRequested => terminal.run(Action::CloseWindow, Instant::now()),
            WindowEvent::Resized(_) => terminal.resize(),
            WindowEvent::ScaleFactorChanged { .. } => terminal.restyle(true, false),
            WindowEvent::RedrawRequested => terminal.redraw(),
            WindowEvent::ModifiersChanged(modifiers) => terminal.mods = mods(modifiers),
            WindowEvent::KeyboardInput { event, is_synthetic: false, .. } => terminal.key(&event),
            WindowEvent::Ime(Ime::Commit(text)) => terminal.write(text.as_bytes()),
            WindowEvent::Focused(focused) => {
                #[cfg(feature = "bench")]
                if self.settings.is_none()
                    && let Some(probe) = &mut terminal.frame_probe
                {
                    probe(FrameStage::Focus(focused));
                }
                terminal.focus(focused);
                if focused {
                    self.active = Some(id);
                }
            }
            WindowEvent::Occluded(occluded) => {
                terminal.occluded = occluded;
                if !occluded {
                    terminal.update();
                }
            }
            WindowEvent::HoveredFile(_) => terminal.hover_files(true),
            WindowEvent::HoveredFileCancelled => terminal.hover_files(false),
            WindowEvent::DroppedFile(path) => terminal.dropped.push(path),
            WindowEvent::CursorMoved { .. }
            | WindowEvent::CursorLeft { .. }
            | WindowEvent::MouseInput { .. }
            | WindowEvent::MouseWheel { .. }
                if terminal.probe_pointer => {}
            WindowEvent::CursorMoved { position, .. } => terminal.pointer_moved(position.x, position.y),
            WindowEvent::CursorLeft { .. } => {
                terminal.pointer = None;
                if terminal.layout.bar.is_some() {
                    terminal.cancel_tab_drag();
                }
                terminal.hover_tabs();
                terminal.hover_scrollbar(None);
            }
            WindowEvent::MouseInput { state, button, .. } => terminal.click(button, state),
            WindowEvent::MouseWheel { delta, .. } => terminal.wheel(delta, Instant::now()),
            WindowEvent::TouchpadPressure { stage, .. } => terminal.pressure(stage),
            _ => {}
        }
    }
}

impl App {
    /// What a benchmark's keyboard asks of the active window.
    fn probe(&mut self, wake: Wake) {
        let index = self.active_index();
        let settings = &mut self.settings;
        let Some(terminal) = self.terminals.get_mut(index) else { return };
        let snapshot = match wake {
            Wake::Run(action) => {
                terminal.run(action, Instant::now());
                None
            }
            Wake::Text(text) => {
                terminal.write(text.as_bytes());
                None
            }
            Wake::Pointer(x, y) if let Some(settings) = settings => {
                settings.probe(Some((x, y)), None);
                None
            }
            Wake::Button(MouseButton::Left, pressed) if let Some(settings) = settings => {
                settings.probe(None, Some(pressed));
                None
            }
            Wake::Snapshot(_) if let Some(settings) = settings => {
                Some(settings.snapshot(&terminal.gpu, &terminal.settings, &terminal.profile))
            }
            Wake::Pointer(x, y) => {
                terminal.probe_pointer = true;
                terminal.pointer_moved(x, y);
                None
            }
            Wake::Button(button, pressed) => {
                let state = if pressed { ElementState::Pressed } else { ElementState::Released };
                terminal.click(button, state);
                None
            }
            Wake::Snapshot(time) => Some(terminal.snapshot(time)),
            #[cfg(feature = "bench")]
            Wake::Inspect(sender) => {
                let _ = sender.send(terminal.probe_state());
                None
            }
            #[cfg(feature = "bench")]
            Wake::Paste(text) => {
                terminal.paste_text(terminal.model.active_pane(), &text);
                None
            }
            #[cfg(feature = "bench")]
            Wake::Wheel(delta) => {
                terminal.wheel(delta, Instant::now());
                None
            }
            #[cfg(feature = "bench")]
            Wake::Pressure(stage) => {
                terminal.pressure(stage);
                None
            }
            #[cfg(feature = "bench")]
            Wake::Answer(yes) => {
                terminal.overlay_key(Some(if yes { NamedKey::Enter } else { NamedKey::Escape }), Instant::now());
                None
            }
            #[cfg(feature = "bench")]
            Wake::WindowSize(width, height) => {
                let _ = terminal.window.request_inner_size(LogicalSize::new(width, height));
                None
            }
            Wake::Key(key, text) => {
                let unshifted = text.chars().next();
                for action in [KeyAction::Press, KeyAction::Release] {
                    terminal.send_key(&KeyEvent { action, key, text: &text, unshifted, ..KeyEvent::default() });
                }
                None
            }
            _ => None,
        };
        if let Some(snapshot) = snapshot
            && let Some(probe) = self.terminals.iter_mut().find_map(|terminal| terminal.snapshot_probe.as_mut())
        {
            probe(snapshot);
        }
    }
}

/// Quits without asking on SIGTERM or SIGHUP, as when the session ends,
/// saving what is open; a second one ends the process at once.
fn quit_on_signals(proxy: EventLoopProxy<Wake>) {
    use signal_hook::consts::{SIGHUP, SIGTERM};
    let Ok(mut signals) = signal_hook::iterator::Signals::new([SIGTERM, SIGHUP]) else { return };
    std::thread::spawn(move || {
        let mut signals = signals.forever();
        if signals.next().is_some() {
            let _ = proxy.send_event(Wake::Quit);
        }
        if signals.next().is_some() {
            std::process::exit(1);
        }
    });
}

/// Tells the windows when logind says the computer woke.
#[cfg(target_os = "linux")]
fn wake_on_resume(proxy: EventLoopProxy<Wake>) {
    std::thread::spawn(move || {
        let Ok(bus) = zbus::blocking::Connection::system() else { return };
        let login = zbus::blocking::Proxy::new(
            &bus,
            "org.freedesktop.login1",
            "/org/freedesktop/login1",
            "org.freedesktop.login1.Manager",
        );
        let Ok(signals) = login.and_then(|login| login.receive_signal("PrepareForSleep")) else { return };
        for message in signals {
            if message.body().deserialize::<bool>().is_ok_and(|sleeping| !sleeping) {
                let _ = proxy.send_event(Wake::Woke);
            }
        }
    });
}

/// Opens a window and runs until the last window closes or the app quits.
///
/// # Panics
///
/// When there is no window system or GPU to draw with.
pub fn run(config: Config) {
    let event_loop = EventLoop::<Wake>::with_user_event().build().expect("an event loop");
    quit_on_signals(event_loop.create_proxy());
    #[cfg(target_os = "linux")]
    wake_on_resume(event_loop.create_proxy());
    #[cfg(target_os = "macos")]
    macos::disable_window_extras();
    #[cfg(target_os = "macos")]
    macos::accept_folders();
    let mut app = App {
        proxy: event_loop.create_proxy(),
        config,
        terminals: Vec::new(),
        active: None,
        settings: None,
        notifier: None,
        save_at: None,
        saver: None,
        checkpoint_at: None,
        #[cfg(target_os = "macos")]
        menu: None,
        settings_focused: false,
    };
    event_loop.run_app(&mut app).expect("the event loop to run");
}
