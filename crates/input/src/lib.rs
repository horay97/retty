mod encode;
mod focus;
mod gesture;
mod key;
mod mouse;
mod paste;

pub use encode::{KeyOptions, KittyFlags, OptionAsAlt, encode_key};
pub use focus::encode_focus;
pub use gesture::{Autoscroll, Behavior, DEFAULT_BEHAVIORS, Drag, Geometry, GestureSelection, Press, SelectionGesture};
pub use key::{Action, Key, KeyEvent, Mods};
pub use mouse::{MouseAction, MouseButton, MouseEvent, MouseOptions, MouseReporter, Padding, SurfaceSize};
pub use paste::{encode_paste, paste_is_safe};
