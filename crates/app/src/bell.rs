//! The system's audible bell.

use winit::window::Window;

#[cfg(target_os = "linux")]
mod linux;

/// Rings the bell of the desktop `window` is on.
pub(crate) struct Bell {
    #[cfg(target_os = "linux")]
    linux: Option<linux::Bell>,
}

impl Bell {
    #[cfg_attr(not(target_os = "linux"), allow(unused_variables))]
    pub(crate) fn new(window: &Window) -> Self {
        Self {
            #[cfg(target_os = "linux")]
            linux: linux::Bell::new(window),
        }
    }

    #[cfg_attr(not(target_os = "linux"), allow(clippy::unused_self))]
    pub(crate) fn ring(&self) {
        #[cfg(target_os = "macos")]
        objc2_app_kit::NSBeep();
        #[cfg(target_os = "linux")]
        if let Some(bell) = &self.linux {
            bell.ring();
        }
    }
}
