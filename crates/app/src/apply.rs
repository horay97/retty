//! Taking new settings while the window is open.

use std::time::Duration;

use retty_config::{Profile, Settings};
use retty_model::Prefix;
use retty_render::{Crt, Frame, Renderer};
use retty_terminal::ClipboardPolicy;

use crate::{Terminal, effects, fonts, glyphs};

impl Terminal {
    /// What programs in the panes may do with the clipboard.
    pub(crate) fn clipboard_policy(&self) -> ClipboardPolicy {
        ClipboardPolicy { enabled: true, allow_read: self.settings.clipboard.allow_read }
    }

    /// Takes `settings` and the appearance `profile` they give, changing
    /// what is shown and the panes as they ask, and saves them.
    pub(crate) fn apply_settings(&mut self, settings: Settings, profile: Profile) {
        let old = std::mem::replace(&mut self.settings, settings);
        let new = &self.settings;
        let font = profile.font != self.profile.font || old.font_size != new.font_size;
        let looks = profile != self.profile || old.performance != new.performance;
        if old.keys != new.keys {
            self.prefix = Prefix::new(new.keys.prefix, new.keys.prefix_bound());
        }
        if old.tabs.undo_close_seconds != new.tabs.undo_close_seconds {
            let keep = Duration::from_secs(u64::from(new.tabs.undo_close_seconds));
            let effects = self.model.set_keep(keep);
            self.apply(effects);
        }
        if old.terminal.scrollback_lines != self.settings.terminal.scrollback_lines {
            for pane in self.panes.values() {
                pane.session.set_history_size(self.settings.terminal.scrollback_lines as usize);
            }
        }
        if old.clipboard.allow_read != self.settings.clipboard.allow_read {
            let policy = self.clipboard_policy();
            for pane in self.panes.values() {
                pane.session.set_clipboard_policy(policy);
            }
        }
        if looks || font {
            let colors = profile.colors != self.profile.colors;
            self.profile = profile;
            self.restyle(font, colors);
        } else {
            self.resize();
        }
        self.style_window();
        self.compose_bar();
        self.update();
    }

    /// Rebuilds the effects, the font when `font` and the panes' colors
    /// when `colors`, and, when the CRT comes or goes, the renderer and
    /// every grid, for the current profile and settings.
    pub(crate) fn restyle(&mut self, font: bool, colors: bool) {
        let (fonts, resolved) = fonts(&self.profile, self.settings.font_size, self.window.scale_factor() as f32);
        self.effects = effects(&self.profile, &self.settings.performance);
        let crt = !(self.effects.direct() && crate::layout::unscaled(&resolved, self.window.scale_factor() as f32));
        let renderer = crt != self.crt.is_some();
        if font || renderer {
            self.glyphs = glyphs(fonts, &resolved, &self.profile);
            self.font = resolved;
            self.bar.layer.frame = Frame::default();
            self.bar.right.frame = Frame::default();
            for pane in self.panes.values_mut() {
                pane.frame = Frame::default();
            }
        }
        if renderer {
            let gpu = &self.gpu;
            self.crt = crt.then(|| Crt::new(&gpu.device, &gpu.queue, gpu.config.format));
            let format = if crt { retty_render::crt::FORMAT } else { gpu.config.format };
            self.renderer = Renderer::new(&gpu.device, format);
            self.under = self.renderer.fills(&gpu.device);
            self.over = self.renderer.fills(&gpu.device);
            self.panel = self.renderer.fills(&gpu.device);
            self.bar.layer.grid = self.renderer.grid(&gpu.device);
            self.bar.right.grid = self.renderer.grid(&gpu.device);
            self.menu_bar.layer.grid = self.renderer.grid(&gpu.device);
            self.menu_bar.layer.frame = Frame::default();
            if let Some(overlay) = &mut self.overlay {
                overlay.layers.clear();
                overlay.logo = None;
            }
            for pane in self.panes.values_mut() {
                pane.grid = self.renderer.grid(&gpu.device);
                pane.frame = Frame::default();
            }
        }
        let (width, height) = self.cell();
        let slots: Vec<_> = self.profile.scheme().slots().collect();
        for pane in self.panes.values_mut() {
            if font || renderer {
                pane.session.set_cell_size(width, height);
            }
            if colors {
                let mut terminal = pane.session.terminal();
                for (slot, color) in &slots {
                    terminal.colors_mut().set_default(*slot, Some(*color));
                }
            }
        }
        self.resize();
    }
}
