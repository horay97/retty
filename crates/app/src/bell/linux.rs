#![expect(unsafe_code, reason = "Xlib is a C library")]

use std::ptr::NonNull;

use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle};
use wayland_protocols::xdg::system_bell::v1::client::xdg_system_bell_v1::XdgSystemBellV1;
use winit::raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
use winit::window::Window;
use x11_dl::xlib::{Display, Xlib};

pub(super) struct Globals;

impl Dispatch<WlRegistry, GlobalListContents> for Globals {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as wayland_client::Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<XdgSystemBellV1, ()> for Globals {
    fn event(
        _: &mut Self,
        _: &XdgSystemBellV1,
        _: <XdgSystemBellV1 as wayland_client::Proxy>::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

/// `XBell` on X11; on Wayland the compositor's `xdg-system-bell`, which not
/// every compositor offers.
pub(super) enum Bell {
    Wayland { connection: Connection, bell: XdgSystemBellV1, _queue: EventQueue<Globals> },
    X11 { xlib: Box<Xlib>, display: NonNull<Display> },
}

impl Bell {
    pub(super) fn new(window: &Window) -> Option<Self> {
        match window.display_handle().ok()?.as_raw() {
            RawDisplayHandle::Wayland(_) => {
                let connection = Connection::connect_to_env().ok()?;
                let (globals, queue) = registry_queue_init::<Globals>(&connection).ok()?;
                let bell = globals.bind::<XdgSystemBellV1, _, _>(&queue.handle(), 1..=1, ()).ok()?;
                Some(Self::Wayland { connection, bell, _queue: queue })
            }
            RawDisplayHandle::Xlib(handle) => {
                let xlib = Xlib::open().ok()?;
                Some(Self::X11 { xlib: Box::new(xlib), display: handle.display?.cast() })
            }
            _ => None,
        }
    }

    pub(super) fn ring(&self) {
        match self {
            Self::Wayland { connection, bell, .. } => {
                bell.ring(None);
                let _ = connection.flush();
            }
            Self::X11 { xlib, display } => unsafe {
                (xlib.XBell)(display.as_ptr(), 0);
                (xlib.XFlush)(display.as_ptr());
            },
        }
    }
}
