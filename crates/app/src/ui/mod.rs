//! The settings window: egui drawn on the terminal window's GPU device.

mod pages;
pub(crate) mod painter;

use std::sync::Arc;
use std::time::{Duration, Instant};

use retty_config::{Keys, Profile, Settings, Store};
use retty_input::Mods;
use retty_model::Action;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{Key as LogicalKey, NamedKey};
use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;
use winit::window::Window;

use crate::ui::pages::Editor;
use crate::ui::painter::Painter;
use crate::{Gpu, Snapshot};

/// What a key press in the settings window asks of the app.
pub(crate) enum Request {
    Close,
    Run(Action),
}

pub(crate) struct SettingsWindow {
    pub(crate) window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    context: egui::Context,
    state: egui_winit::State,
    painter: Painter,
    editor: Editor,
    mods: Mods,
    /// The shortcuts last applied, for those that close the window.
    keys: Keys,
    /// Where the probe's pointer is, in points.
    pointer: egui::Pos2,
    /// When egui asked to be drawn again.
    pub(crate) repaint_at: Option<Instant>,
}

impl SettingsWindow {
    pub(crate) fn open(event_loop: &ActiveEventLoop, gpu: &Gpu, store: Option<Store>, settings: &Settings) -> Self {
        let attributes = Window::default_attributes()
            .with_title("retty Settings")
            .with_inner_size(LogicalSize::new(760.0, 600.0))
            .with_min_inner_size(LogicalSize::new(560.0, 360.0));
        let window = Arc::new(event_loop.create_window(attributes).expect("a settings window"));
        let surface = gpu.instance.create_surface(Arc::clone(&window)).expect("a surface for the settings window");
        let config = Gpu::surface_config(&window, &surface, &gpu.adapter);
        surface.configure(&gpu.device, &config);
        let context = egui::Context::default();
        #[cfg(target_os = "macos")]
        if let Some(font) = retty_config::FONTS.iter().find(|font| font.name == "JETBRAINS_MONO")
            && let Ok(data) = std::fs::read(crate::assets::dir().join("fonts").join(font.path))
        {
            let mut fonts = egui::FontDefinitions::default();
            fonts.font_data.insert(font.name.to_owned(), Arc::new(egui::FontData::from_owned(data)));
            for family in fonts.families.values_mut() {
                family.push(font.name.to_owned());
            }
            context.set_fonts(fonts);
        }
        let state = egui_winit::State::new(
            context.clone(),
            egui::ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            window.theme(),
            Some(gpu.device.limits().max_texture_dimension_2d as usize),
        );
        let painter = Painter::new(&gpu.device, config.format);
        window.request_redraw();
        Self {
            window,
            surface,
            config,
            context,
            state,
            painter,
            editor: Editor::new(store, settings),
            mods: Mods::empty(),
            keys: settings.keys.clone(),
            pointer: egui::Pos2::ZERO,
            repaint_at: None,
        }
    }

    /// Takes a window event; returns what it asks of the app.
    pub(crate) fn event(&mut self, gpu: &Gpu, event: &WindowEvent) -> Option<Request> {
        match event {
            WindowEvent::Resized(size) => {
                (self.config.width, self.config.height) = (size.width.max(1), size.height.max(1));
                self.surface.configure(&gpu.device, &self.config);
                self.window.request_redraw();
            }
            WindowEvent::ModifiersChanged(modifiers) => self.mods = crate::mods(*modifiers),
            WindowEvent::KeyboardInput { event, is_synthetic: false, .. } if event.state == ElementState::Pressed => {
                let named = match &event.logical_key {
                    LogicalKey::Named(named) => Some(*named),
                    _ => None,
                };
                let unshifted = match event.key_without_modifiers() {
                    LogicalKey::Character(text) => text.chars().next(),
                    _ => None,
                };
                if let Some(action) = self.editor.recording {
                    if named == Some(NamedKey::Escape) && self.mods.is_empty() {
                        self.editor.recording = None;
                    } else if !matches!(
                        named,
                        Some(NamedKey::Shift | NamedKey::Control | NamedKey::Alt | NamedKey::Super | NamedKey::Meta)
                    ) && let Some(chord) = crate::keys::chord(named, unshifted, self.mods)
                    {
                        self.editor.recording = None;
                        self.editor.recorded = Some((action, Some(chord)));
                    }
                    self.window.request_redraw();
                    return None;
                }
                let chord = crate::keys::chord(named, unshifted, self.mods);
                let action = chord.and_then(|chord| self.keys.action(&chord));
                match action {
                    Some(Action::ClosePane | Action::CloseTab | Action::CloseWindow | Action::Settings) => {
                        return Some(Request::Close);
                    }
                    Some(Action::Quit) => return Some(Request::Run(Action::Quit)),
                    _ => {}
                }
            }
            _ => {}
        }
        if self.state.on_window_event(&self.window, event).repaint {
            self.window.request_redraw();
        }
        None
    }

    /// Draws the pages over `settings` and the appearance `profile`, and
    /// returns them changed when they were.
    pub(crate) fn draw(&mut self, gpu: &Gpu, settings: &Settings, profile: &Profile) -> Option<(Settings, Profile)> {
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.surface.configure(&gpu.device, &self.config);
                self.window.request_redraw();
                return None;
            }
            _ => return None,
        };
        let (encoder, changed) = self.paint(gpu, &frame.texture, settings, profile);
        gpu.queue.submit([encoder.finish()]);
        self.window.pre_present_notify();
        gpu.queue.present(frame);
        changed
    }

    /// The window as `draw` shows it, for probes.
    pub(crate) fn snapshot(&mut self, gpu: &Gpu, settings: &Settings, profile: &Profile) -> Snapshot {
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("settings snapshot"),
            size: wgpu::Extent3d { width: self.config.width, height: self.config.height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.config.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let (encoder, _) = self.paint(gpu, &texture, settings, profile);
        crate::read_back(gpu, encoder, &texture)
    }

    /// Adds an event as if the window had it, for probes; `position` is
    /// in physical pixels.
    pub(crate) fn probe(&mut self, position: Option<(f64, f64)>, button: Option<bool>) {
        let scale = self.window.scale_factor() as f32;
        if let Some((x, y)) = position {
            self.pointer = egui::pos2(x as f32 / scale, y as f32 / scale);
        }
        let event = match button {
            Some(pressed) => egui::Event::PointerButton {
                pos: self.pointer,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            },
            None => egui::Event::PointerMoved(self.pointer),
        };
        self.state.egui_input_mut().events.push(event);
        self.window.request_redraw();
    }

    fn paint(
        &mut self,
        gpu: &Gpu,
        target: &wgpu::Texture,
        settings: &Settings,
        profile: &Profile,
    ) -> (wgpu::CommandEncoder, Option<(Settings, Profile)>) {
        if self.keys != settings.keys {
            self.keys.clone_from(&settings.keys);
        }
        let input = self.state.take_egui_input(&self.window);
        let (mut new_settings, mut new_profile) = (settings.clone(), profile.clone());
        let output = self.context.run_ui(input, |ui| self.editor.show(ui, &mut new_settings, &mut new_profile));
        self.state.handle_platform_output(&self.window, output.platform_output);
        self.repaint_at = output
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .map(|viewport| viewport.repaint_delay)
            .filter(|delay| *delay < Duration::from_secs(3600))
            .map(|delay| Instant::now() + delay);
        let primitives = self.context.tessellate(output.shapes, output.pixels_per_point);
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let [r, g, b, _] =
            self.context.global_style().visuals.panel_fill.to_array().map(|channel| f64::from(channel) / 255.0);
        self.painter.paint(
            &gpu.device,
            &gpu.queue,
            &mut encoder,
            &view,
            [target.width(), target.height()],
            output.pixels_per_point,
            &primitives,
            &output.textures_delta,
            Some(wgpu::Color { r, g, b, a: 1.0 }),
        );
        if new_profile != *profile || new_settings.profile != settings.profile {
            new_settings.set_appearance(self.editor.base(), &new_profile);
        }
        let changed = new_settings != *settings || new_profile != *profile;
        (encoder, changed.then_some((new_settings, new_profile)))
    }
}
