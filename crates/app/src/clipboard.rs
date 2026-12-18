//! The system clipboard, and a primary selection: the platform's where it
//! has one, otherwise one kept by the app for middle-click and Paste
//! Selection.

use std::sync::{Arc, Mutex, PoisonError};

use retty_terminal::{Clipboard, ClipboardData};

const TEXT: &str = "text/plain";

#[derive(Default)]
struct Stores {
    /// The app's primary selection.
    selection: ClipboardData,
    /// What the app last put on the system clipboard, with the types the
    /// platform clipboard does not keep, while its text is still there.
    written: ClipboardData,
}

/// Shared by every pane of the app, so a selection made in one pastes in
/// another.
#[derive(Clone, Default)]
pub(crate) struct SystemClipboard {
    stores: Arc<Mutex<Stores>>,
}

fn text_data(text: String) -> ClipboardData {
    ClipboardData::from([(TEXT.to_owned(), text.into_bytes())])
}

impl SystemClipboard {
    pub(crate) fn text(&mut self, primary: bool) -> Option<String> {
        let data = self.read(primary);
        data.get(TEXT).map(|bytes| String::from_utf8_lossy(bytes).into_owned()).filter(|text| !text.is_empty())
    }

    pub(crate) fn set_text(&mut self, primary: bool, text: String) {
        self.write(primary, text_data(text));
    }

    fn stores(&self) -> std::sync::MutexGuard<'_, Stores> {
        self.stores.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Clipboard for SystemClipboard {
    fn read(&mut self, primary: bool) -> ClipboardData {
        if primary {
            #[cfg(all(unix, not(target_os = "macos")))]
            {
                use arboard::GetExtLinux;
                let text = arboard::Clipboard::new()
                    .and_then(|mut board| board.get().clipboard(arboard::LinuxClipboardKind::Primary).text());
                if let Ok(text) = text {
                    return text_data(text);
                }
            }
            return self.stores().selection.clone();
        }
        let Ok(text) = arboard::Clipboard::new().and_then(|mut board| board.get_text()) else {
            return ClipboardData::new();
        };
        let stores = self.stores();
        if stores.written.get(TEXT).is_some_and(|written| *written == text.as_bytes()) {
            return stores.written.clone();
        }
        text_data(text)
    }

    fn write(&mut self, primary: bool, data: ClipboardData) {
        let text = data.get(TEXT).map_or_default(|bytes| String::from_utf8_lossy(bytes).into_owned());
        if primary {
            #[cfg(all(unix, not(target_os = "macos")))]
            {
                use arboard::SetExtLinux;
                let _ = arboard::Clipboard::new().and_then(|mut board| {
                    board.set().clipboard(arboard::LinuxClipboardKind::Primary).text(text.clone())
                });
            }
            self.stores().selection = data;
            return;
        }
        if arboard::Clipboard::new().and_then(|mut board| board.set_text(text)).is_ok() {
            self.stores().written = data;
        }
    }
}
