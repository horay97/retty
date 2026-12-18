//! Settings: the app's settings and where they are kept, profiles and the
//! built-in ones, the bundled fonts, and the color schemes.

mod fonts;
mod lenient;
mod profile;
mod scheme;
mod session;
mod settings;
mod store;
mod values;

pub use fonts::{BundledFont, FONTS, ResolvedFont};
pub use profile::{Colors, Effects, Font, FontSource, Profile, Rasterization, Screen};
pub use scheme::Scheme;
pub use session::{Geometry, SavedPane, SavedSession, SavedWindow, SessionStore};
pub use settings::{
    Bell, Clipboard, CursorShape, DateFormat, Keys, Notifications, NotifyWhen, Performance, PrefixKey,
    ScrollbarVisibility, Settings, Shortcut, StatusBar, StatusBarPosition, TabStyle, TabTitle, Tabs, Terminal,
    TimeFormat, Window,
};
pub use store::{Error, ProfileName, Store};
