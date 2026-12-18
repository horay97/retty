use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;
use std::time::Instant;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use retty_terminal::{Clipboard, ClipboardData, ClipboardPolicy, KittyClipboard, Terminator};

const MAX_CLIPBOARD_REPLY: usize = 64 * 1024;
const TEXT: &str = "text/plain";

/// Session state outside the terminal, shared by the UI and I/O threads.
pub(crate) struct Host {
    /// Input waiting for the I/O thread.
    pub(crate) input: Vec<u8>,
    pub(crate) clipboard: Box<dyn Clipboard + Send>,
    pub(crate) kitty: KittyClipboard,
    pub(crate) policy: ClipboardPolicy,
    pub(crate) command: Option<(Instant, String)>,
    pub(crate) cwd: Option<PathBuf>,
    pub(crate) activity: bool,
}

impl Host {
    pub(crate) fn new(clipboard: Box<dyn Clipboard + Send>) -> Self {
        Self {
            input: Vec::new(),
            clipboard,
            kitty: KittyClipboard::default(),
            policy: ClipboardPolicy { enabled: true, allow_read: false },
            command: None,
            cwd: None,
            activity: false,
        }
    }

    /// OSC 52: writes `data` to each target in `selection`, or answers a
    /// query from the first target that exists.
    pub(crate) fn osc52(&mut self, selection: &str, data: Option<&[u8]>, terminator: Terminator) -> Vec<u8> {
        if !self.policy.enabled || (data.is_none() && !self.policy.allow_read) {
            return Vec::new();
        }
        let targets = if selection.is_empty() { "c" } else { selection };
        for target in targets.chars() {
            let primary = match target {
                'c' | 's' => false,
                'p' if self.clipboard.has_primary() => true,
                _ => continue,
            };
            let Some(data) = data else {
                let text = self.clipboard.read(primary).remove(TEXT).unwrap_or_default();
                let encoded = STANDARD.encode(text);
                if encoded.len() > MAX_CLIPBOARD_REPLY {
                    return Vec::new();
                }
                let end = if terminator == Terminator::Bel { "\x07" } else { "\x1b\\" };
                return format!("\x1b]52;{target};{encoded}{end}").into_bytes();
            };
            self.clipboard.write(primary, ClipboardData::from([(TEXT.to_owned(), data.to_vec())]));
        }
        Vec::new()
    }

    pub(crate) fn kitty_clipboard(&mut self, request: &str, terminator: Terminator) -> Vec<u8> {
        self.kitty.handle(request, terminator, self.policy, self.clipboard.as_mut())
    }
}

/// The directory an OSC 7 URL names, when it is on this host.
pub(crate) fn local_directory(url: &str) -> Option<PathBuf> {
    let (host, path) = match url.split_once("://") {
        Some((_, rest)) => rest.find('/').map_or((rest, ""), |slash| rest.split_at(slash)),
        None => ("", url),
    };
    if !host.is_empty() && !host.eq_ignore_ascii_case("localhost") && !host.eq_ignore_ascii_case(&hostname()) {
        return None;
    }
    let path = &path[..path.find(['?', '#']).unwrap_or(path.len())];
    path.starts_with('/').then(|| PathBuf::from(OsString::from_vec(percent_decode(path))))
}

fn hostname() -> String {
    rustix::system::uname().nodename().to_string_lossy().into_owned()
}

fn percent_decode(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| char::from(b).to_digit(16);
        if bytes[i] == b'%'
            && let (Some(high), Some(low)) =
                (bytes.get(i + 1).and_then(|&b| hex(b)), bytes.get(i + 2).and_then(|&b| hex(b)))
        {
            out.push((high * 16 + low) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    out
}
