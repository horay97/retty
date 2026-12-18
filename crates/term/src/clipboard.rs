use std::collections::hash_map::RandomState;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::hash::BuildHasher;

use crate::Terminator;
use crate::codec::base64_encode;

const CHUNK: usize = 4096;
const MAX_WRITE: usize = 64 * 1024 * 1024;
const MAX_GRANTS: usize = 32;
const MAX_ID: usize = 512;

/// Clipboard contents by MIME type.
pub type ClipboardData = BTreeMap<String, Vec<u8>>;

/// The system clipboard and primary selection, as the host provides them.
pub trait Clipboard {
    fn read(&mut self, primary: bool) -> ClipboardData;
    fn write(&mut self, primary: bool, data: ClipboardData);

    /// Whether there is a primary selection; OSC 52 skips it when not.
    fn has_primary(&self) -> bool {
        true
    }
}

/// What a program may do with the clipboard through OSC 5522.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClipboardPolicy {
    pub enabled: bool,
    /// Reads without a paste grant.
    pub allow_read: bool,
}

#[derive(Debug, Default)]
struct Write {
    primary: bool,
    id: String,
    data: BTreeMap<String, Vec<u8>>,
    mime: String,
    pending: Vec<u8>,
    aliases: HashMap<String, String>,
    size: usize,
}

/// Kitty's clipboard protocol, OSC 5522: chunked multi-type reads and
/// writes, and read grants handed out with paste events.
#[derive(Debug, Default)]
pub struct KittyClipboard {
    write: Option<Write>,
    grants: VecDeque<String>,
    random: RandomState,
    issued: u64,
}

impl KittyClipboard {
    /// Handles one OSC 5522 request and returns the replies.
    pub fn handle(
        &mut self,
        request: &str,
        terminator: Terminator,
        policy: ClipboardPolicy,
        clipboard: &mut dyn Clipboard,
    ) -> Vec<u8> {
        let mut out = Vec::new();
        let (metadata, payload) = request.split_once(';').unwrap_or((request, ""));
        let mut meta: HashMap<&str, String> = HashMap::new();
        for record in metadata.split(':') {
            let Some((key, value)) = record.split_once('=') else { return out };
            meta.insert(key, value.to_owned());
        }
        let kind = meta.get("type").map_or("", String::as_str).to_owned();
        let write_packet = kind == "wdata" || kind == "walias";
        for key in ["mime", "name", "pw"] {
            let Some(value) = meta.get_mut(key) else { continue };
            let Some(decoded) = decode_text(value.as_bytes()) else {
                if write_packet {
                    self.finish_write("EINVAL", terminator, &mut out);
                }
                return out;
            };
            *value = decoded;
        }
        let id: String = meta.get("id").map_or_else(String::new, |id| {
            id.chars().take(MAX_ID).filter(|c| c.is_ascii_alphanumeric() || "-_+.".contains(*c)).collect()
        });
        if !policy.enabled {
            if write_packet && self.write.is_some() {
                self.finish_write("EPERM", terminator, &mut out);
            } else if kind == "write" {
                self.write = None;
                send(&mut out, &header("write", "EPERM", &id, false), terminator, &[]);
            } else if kind == "read" {
                send(&mut out, &header("read", "EPERM", &id, false), terminator, &[]);
            }
            return out;
        }
        let primary = meta.get("loc").is_some_and(|loc| loc == "primary");
        let mime = meta.get("mime").cloned().unwrap_or_default();
        match kind.as_str() {
            "read" => {
                let Some(decoded) = decode_text(payload.as_bytes()) else { return out };
                let mut mimes: Vec<&str> = Vec::new();
                for requested in decoded.split_whitespace() {
                    if !mimes.contains(&requested) {
                        mimes.push(requested);
                    }
                }
                let reads_data = mimes.iter().any(|&mime| mime != ".");
                if reads_data && !policy.allow_read {
                    let named = meta.get("name").is_some_and(|name| !name.is_empty());
                    let pw = meta.get("pw").map_or("", String::as_str);
                    if !(named && self.take_grant(pw)) {
                        send(&mut out, &header("read", "EPERM", &id, false), terminator, &[]);
                        return out;
                    }
                }
                let data = clipboard.read(primary);
                send(&mut out, &header("read", "OK", &id, primary), terminator, &[]);
                for requested in mimes {
                    let field = format!("{}:mime={}", header("read", "DATA", &id, false), b64(requested.as_bytes()));
                    if requested == "." {
                        send(&mut out, &field, terminator, listing(&data).as_bytes());
                        continue;
                    }
                    let mut bytes = data.get(requested).map_or(&[][..], Vec::as_slice);
                    if bytes.is_empty() && requested.starts_with("text/plain") {
                        bytes = data.get("text/plain").map_or(&[][..], Vec::as_slice);
                    }
                    for chunk in bytes.chunks(CHUNK) {
                        send(&mut out, &field, terminator, chunk);
                    }
                }
                send(&mut out, &header("read", "DONE", &id, false), terminator, &[]);
            }
            "write" => self.write = Some(Write { primary, id, ..Write::default() }),
            "walias" | "wdata" => {
                let Some(write) = self.write.as_mut() else { return out };
                let status = match kind.as_str() {
                    "walias" => write.alias(&mime, payload.as_bytes()),
                    _ if mime.is_empty() => Some(write.commit(clipboard)),
                    _ => write.data(mime, payload.as_bytes()),
                };
                if let Some(status) = status {
                    self.finish_write(status, terminator, &mut out);
                }
            }
            _ => {}
        }
        out
    }

    /// Tells a program that wants paste events (mode 5522) that the user
    /// pasted, granting it one read of the clipboard.
    pub fn paste_event(&mut self, primary: bool, clipboard: &mut dyn Clipboard) -> Vec<u8> {
        self.issued += 1;
        let token = format!("{:016x}{:016x}", self.random.hash_one(self.issued), self.random.hash_one(!self.issued));
        if self.grants.len() >= MAX_GRANTS {
            self.grants.pop_front();
        }
        let pw = format!(":pw={}", b64(token.as_bytes()));
        self.grants.push_back(token);
        let data = clipboard.read(primary);
        let mut out = Vec::new();
        send(&mut out, &format!("{}{pw}", header("read", "OK", "", primary)), Terminator::St, &[]);
        let field = format!("{}:mime={}{pw}", header("read", "DATA", "", false), b64(b"."));
        send(&mut out, &field, Terminator::St, listing(&data).as_bytes());
        send(&mut out, &format!("{}{pw}", header("read", "DONE", "", false)), Terminator::St, &[]);
        out
    }

    fn take_grant(&mut self, pw: &str) -> bool {
        let Some(index) = self.grants.iter().position(|grant| grant == pw) else { return false };
        self.grants.remove(index);
        true
    }

    fn finish_write(&mut self, status: &str, terminator: Terminator, out: &mut Vec<u8>) {
        if let Some(write) = self.write.take() {
            send(out, &header("write", status, &write.id, false), terminator, &[]);
        }
    }
}

impl Write {
    /// Each returns the status that ends the write, if it ended.
    fn alias(&mut self, mime: &str, payload: &[u8]) -> Option<&'static str> {
        let Some(aliases) = decode_text(payload).filter(|_| !mime.is_empty()) else { return Some("EINVAL") };
        for alias in aliases.split_whitespace() {
            self.aliases.insert(alias.to_owned(), mime.to_owned());
        }
        None
    }

    fn data(&mut self, mime: String, payload: &[u8]) -> Option<&'static str> {
        if mime != self.mime {
            if !self.pending.is_empty() {
                return Some("EINVAL");
            }
            self.data.insert(mime.clone(), Vec::new());
            self.mime = mime;
        }
        self.pending.extend_from_slice(payload);
        let complete = self.pending.len() & !3;
        let padded_early = complete > 0 && complete < self.pending.len() && self.pending[complete - 1] == b'=';
        let target = self.data.entry(self.mime.clone()).or_default();
        let before = target.len();
        if !decode_base64(&self.pending[..complete], target) || padded_early {
            return Some("EINVAL");
        }
        self.size += target.len() - before;
        self.pending.drain(..complete);
        (self.size > MAX_WRITE).then_some("EFBIG")
    }

    fn commit(&mut self, clipboard: &mut dyn Clipboard) -> &'static str {
        if !self.pending.is_empty() {
            return "EINVAL";
        }
        let mut data = self.data.clone();
        for (alias, target) in &self.aliases {
            if let Some(bytes) = self.data.get(target) {
                data.insert(alias.clone(), bytes.clone());
            }
        }
        clipboard.write(self.primary, data);
        "DONE"
    }
}

fn b64(data: &[u8]) -> String {
    base64_encode(data, true)
}

fn header(kind: &str, status: &str, id: &str, primary: bool) -> String {
    let mut header = format!("type={kind}:status={status}");
    if primary {
        header.push_str(":loc=primary");
    }
    if !id.is_empty() {
        header.push_str(":id=");
        header.push_str(id);
    }
    header
}

fn send(out: &mut Vec<u8>, metadata: &str, terminator: Terminator, payload: &[u8]) {
    out.extend_from_slice(b"\x1b]5522;");
    out.extend_from_slice(metadata.as_bytes());
    if !payload.is_empty() {
        out.push(b';');
        out.extend_from_slice(b64(payload).as_bytes());
    }
    out.extend_from_slice(if terminator == Terminator::Bel { b"\x07" } else { b"\x1b\\" });
}

fn listing(data: &ClipboardData) -> String {
    if data.is_empty() {
        return String::new();
    }
    let mut listing = data.keys().map(String::as_str).collect::<Vec<_>>().join(" ");
    listing.push('\n');
    listing
}

fn sextet(c: u8) -> Option<u32> {
    Some(u32::from(match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        _ => return None,
    }))
}

/// Strict padded base64, appended to `out`; padding only ends the input.
fn decode_base64(input: &[u8], out: &mut Vec<u8>) -> bool {
    if !input.len().is_multiple_of(4) {
        return false;
    }
    out.reserve(input.len() / 4 * 3);
    for (index, group) in input.chunks(4).enumerate() {
        let mut bits = 0;
        let mut padding = 0;
        for (j, &c) in group.iter().enumerate() {
            let value = if c == b'=' && j >= 2 {
                padding += 1;
                0
            } else if padding > 0 {
                return false;
            } else {
                let Some(value) = sextet(c) else { return false };
                value
            };
            bits = bits << 6 | value;
        }
        if padding > 0 && (index + 1) * 4 < input.len() {
            return false;
        }
        let bytes = bits.to_be_bytes();
        out.extend_from_slice(&bytes[1..4 - padding]);
    }
    true
}

fn decode_text(input: &[u8]) -> Option<String> {
    let mut out = Vec::new();
    if !decode_base64(input, &mut out) {
        return None;
    }
    String::from_utf8(out).ok()
}
