//! The grid size shown in the middle of the window for a moment after it
//! changes, over the screen in the system's font.

use std::time::{Duration, Instant};

use egui::{Color32, FontFamily, FontId, LayerId, Pos2, Rect, ViewportId, vec2};

use crate::ui::painter::Painter;

const SHOWN: Duration = Duration::from_secs(1);
const FADE: Duration = Duration::from_millis(200);
const OPACITY: f32 = 0.5;
const FRAME: Duration = Duration::from_millis(16);

#[derive(Default)]
pub(crate) struct SizeLabel {
    text: String,
    /// When it began to fade in, and when the size last changed.
    shown: Option<(Instant, Instant)>,
    ui: Option<(egui::Context, Painter)>,
}

fn context() -> egui::Context {
    let context = egui::Context::default();
    let system = cfg!(target_os = "macos").then(|| std::fs::read("/System/Library/Fonts/SFNS.ttf").ok()).flatten();
    if let Some(bytes) = system {
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert("system".into(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
        if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
            family.insert(0, "system".into());
        }
        context.set_fonts(fonts);
    }
    context
}

impl SizeLabel {
    pub(crate) fn show(&mut self, text: String, now: Instant) {
        let appeared = match self.shown {
            Some((appeared, _)) if self.opacity(now) > 0.0 => appeared,
            _ => now,
        };
        self.text = text;
        self.shown = Some((appeared, now));
    }

    pub(crate) fn active(&self) -> bool {
        self.shown.is_some()
    }

    fn opacity(&self, now: Instant) -> f32 {
        let Some((appeared, changed)) = self.shown else { return 0.0 };
        let since = now.saturating_duration_since(changed);
        let rise = now.saturating_duration_since(appeared).as_secs_f32() / FADE.as_secs_f32();
        let fall = 1.0 - since.saturating_sub(SHOWN).as_secs_f32() / FADE.as_secs_f32();
        OPACITY * rise.min(fall).clamp(0.0, 1.0)
    }

    /// When it next needs a frame drawn.
    pub(crate) fn wake_at(&self, now: Instant) -> Option<Instant> {
        let (appeared, changed) = self.shown?;
        if now < appeared + FADE || (now >= changed + SHOWN && now < changed + SHOWN + FADE) {
            Some(now + FRAME)
        } else {
            (now < changed + SHOWN).then_some(changed + SHOWN)
        }
    }

    /// Draws it over `target`, a texture of `size` pixels at `scale` pixels
    /// per point.
    pub(crate) fn draw(
        &mut self,
        gpu: &crate::Gpu,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        size: (u32, u32),
        scale: f32,
        now: Instant,
    ) {
        let opacity = self.opacity(now);
        if opacity <= 0.0 {
            if self.shown.is_some_and(|(_, changed)| now >= changed + SHOWN + FADE) {
                self.shown = None;
            }
            return;
        }
        let (context, painter) =
            self.ui.get_or_insert_with(|| (context(), Painter::new(&gpu.device, gpu.config.format)));
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(size.0 as f32 / scale, size.1 as f32 / scale));
        let mut input = egui::RawInput { screen_rect: Some(screen), ..egui::RawInput::default() };
        input.viewports.entry(ViewportId::ROOT).or_default().native_pixels_per_point = Some(scale);
        let alpha = (opacity * 255.0).round() as u8;
        let text = self.text.clone();
        let output = context.run_ui(input, |ui| {
            let painter = ui.ctx().layer_painter(LayerId::background());
            let galley = painter.layout_no_wrap(text.clone(), FontId::proportional(13.0), Color32::WHITE);
            let rect = Rect::from_center_size(screen.center(), galley.size() * 2.0);
            painter.rect_filled(rect, 5.0, Color32::from_black_alpha(alpha));
            painter.galley_with_override_text_color(
                rect.center() - galley.size() / 2.0,
                galley,
                Color32::from_white_alpha(alpha),
            );
        });
        let primitives = context.tessellate(output.shapes, output.pixels_per_point);
        painter.paint(
            &gpu.device,
            &gpu.queue,
            encoder,
            target,
            [size.0, size.1],
            output.pixels_per_point,
            &primitives,
            &output.textures_delta,
            None,
        );
    }
}
