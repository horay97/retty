use crate::params::Params;
use crate::utf8::{self, Decoder, REPLACEMENT, Step};

const ESC: u32 = 0x1b;
const CAN: u32 = 0x18;
const SUB: u32 = 0x1a;
const BEL: u32 = 0x07;
const DEL: u32 = 0x7f;

/// How an OSC string ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Terminator {
    Bel,
    St,
}

/// The kind of an SOS, PM or APC string.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StringKind {
    Sos,
    Pm,
    Apc,
}

/// The collected parts of an escape, CSI or DCS sequence.
#[derive(Debug, Clone)]
pub struct Sequence {
    params: Params,
    intermediate: Option<u8>,
    prefix: Option<u8>,
    ignored: bool,
}

impl Sequence {
    fn new() -> Self {
        Self { params: Params::new(), intermediate: None, prefix: None, ignored: false }
    }

    fn clear(&mut self) {
        self.params.clear();
        self.intermediate = None;
        self.prefix = None;
        self.ignored = false;
    }

    pub fn params(&self) -> &Params {
        &self.params
    }

    /// The intermediate byte (0x20..=0x2f), if any.
    pub fn intermediate(&self) -> Option<u8> {
        self.intermediate
    }

    /// The private-marker byte (`<`, `=`, `>` or `?`), if any.
    pub fn prefix(&self) -> Option<u8> {
        self.prefix
    }

    fn collect(&mut self, byte: u8) {
        if byte >= 0x3c {
            self.prefix = Some(byte);
        } else if self.intermediate.is_some() {
            self.ignored = true;
        } else {
            self.intermediate = Some(byte);
        }
    }

    #[inline]
    fn param(&mut self, byte: u8) {
        match byte {
            b'0'..=b'9' => self.params.push_digit(byte - b'0'),
            b';' => self.params.next_param(),
            _ => self.params.next_subparam(),
        }
    }

    fn dispatchable(&self) -> bool {
        !self.ignored && !self.params.overflowed()
    }
}

/// Receives what the parser recognises. Every method has an empty default.
///
/// String payloads arrive in pieces whose boundaries depend on how the input
/// was split; only their concatenation is meaningful.
#[allow(unused_variables)]
pub trait Handler {
    /// Whether to parse ANSI sequences (true) or VT52 ones (false).
    fn ansi_mode(&self) -> bool {
        true
    }
    fn print(&mut self, c: char) {}
    /// A run of printable ASCII (0x20..=0x7e).
    fn print_ascii(&mut self, text: &str) {
        text.chars().for_each(|c| self.print(c));
    }
    fn execute(&mut self, byte: u8) {}
    fn esc_dispatch(&mut self, seq: &Sequence, final_byte: u8) {}
    fn csi_dispatch(&mut self, seq: &Sequence, final_byte: u8) {}
    fn dcs_hook(&mut self, seq: &Sequence, final_byte: u8) {}
    fn dcs_put(&mut self, data: &str) {}
    fn dcs_unhook(&mut self) {}
    fn osc_start(&mut self) {}
    fn osc_put(&mut self, data: &str) {}
    fn osc_end(&mut self, terminator: Terminator) {}
    fn string_start(&mut self, kind: StringKind) {}
    fn string_put(&mut self, data: &str) {}
    fn string_end(&mut self) {}
    /// CAN or SUB aborted an OSC, DCS or SOS/PM/APC string.
    fn cancel_string(&mut self) {}
    fn vt52_dispatch(&mut self, final_char: char) {}
    fn vt52_cursor(&mut self, row: char, column: char) {}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Ground,
    Escape,
    EscapeIntermediate,
    CsiEntry,
    CsiParam,
    CsiIntermediate,
    CsiIgnore,
    DcsEntry,
    DcsParam,
    DcsIntermediate,
    DcsPassthrough,
    DcsIgnore,
    OscString,
    String,
    Vt52Escape,
    Vt52Row,
    Vt52Column(char),
}

/// A streaming parser for UTF-8 terminal output.
///
/// Input may be split anywhere, including inside UTF-8 sequences; the
/// handler sees the same calls apart from how payload runs are chunked.
#[derive(Debug, Clone)]
pub struct Parser {
    state: State,
    seq: Sequence,
    decoder: Decoder,
    osc_pending: bool,
}

impl Default for Parser {
    fn default() -> Self {
        Self::new()
    }
}

impl Parser {
    pub fn new() -> Self {
        Self { state: State::Ground, seq: Sequence::new(), decoder: Decoder::default(), osc_pending: false }
    }

    /// True while the parser is inside a sequence or string.
    pub fn in_sequence(&self) -> bool {
        self.state != State::Ground || self.decoder.is_pending()
    }

    pub fn advance<H: Handler>(&mut self, handler: &mut H, bytes: &[u8]) {
        let mut i = 0;
        while i < bytes.len() {
            i += self.step(handler, &bytes[i..]);
        }
    }

    fn step<H: Handler>(&mut self, handler: &mut H, rest: &[u8]) -> usize {
        let byte = rest[0];
        if self.decoder.is_pending() {
            return match self.decoder.push(byte) {
                Step::Pending => 1,
                Step::Char(c) => {
                    self.char(handler, c);
                    1
                }
                Step::Invalid { consumed } => {
                    self.char(handler, REPLACEMENT);
                    usize::from(consumed)
                }
            };
        }

        let run = match self.state {
            State::Ground => {
                let run = ascii_run(rest, |b| (0x20..=0x7e).contains(&b));
                if run == 0 {
                    if byte == 0x1b
                        && handler.ansi_mode()
                        && let Some(len) = self.complete_csi(handler, rest)
                    {
                        return len;
                    }
                    if let Some((c, len)) = utf8::sequence_len(rest)
                        && u32::from(c) >= 0xa0
                    {
                        handler.print(c);
                        return len;
                    }
                }
                run
            }
            State::CsiEntry | State::CsiParam | State::DcsEntry | State::DcsParam => {
                let run = ascii_run(rest, |b| (0x30..=0x3b).contains(&b));
                if run > 0 {
                    rest[..run].iter().for_each(|&b| self.seq.param(b));
                    self.state = match self.state {
                        State::CsiEntry => State::CsiParam,
                        State::DcsEntry => State::DcsParam,
                        state => state,
                    };
                    return run;
                }
                0
            }
            State::OscString => text_run(rest, |b| (0x20..=0x7f).contains(&b)),
            State::DcsPassthrough => text_run(rest, |b| b <= 0x7e && !is_string_break(b)),
            State::String => text_run(rest, |b| !is_string_break(b)),
            State::DcsIgnore => ascii_run(rest, |b| !is_string_break(b)),
            _ => 0,
        };
        if run > 0 {
            let text = std::str::from_utf8(&rest[..run]).unwrap_or_default();
            match self.state {
                State::Ground => handler.print_ascii(text),
                State::OscString => handler.osc_put(text),
                State::DcsPassthrough => handler.dcs_put(text),
                State::String => handler.string_put(text),
                _ => {}
            }
            return run;
        }

        if self.state == State::String && (0x80..=0x9f).contains(&byte) {
            if byte == 0x9c {
                self.enter(handler, State::Ground);
            } else {
                handler.cancel_string();
                self.state = State::Ground;
                self.seq.clear();
            }
            return 1;
        }
        if byte < 0x80 {
            self.char(handler, char::from(byte));
        } else if let Step::Invalid { .. } = self.decoder.start(byte) {
            self.char(handler, REPLACEMENT);
        }
        1
    }

    /// Parses a CSI sequence that lies entirely within `rest` in one pass.
    /// Returns `None`, having dispatched nothing, for anything unusual; the
    /// state machine then handles the sequence byte by byte.
    fn complete_csi<H: Handler>(&mut self, handler: &mut H, rest: &[u8]) -> Option<usize> {
        if rest.get(1) != Some(&b'[') {
            return None;
        }
        self.seq.clear();
        let mut i = 2;
        if let Some(&byte) = rest.get(i)
            && (0x3c..=0x3f).contains(&byte)
        {
            self.seq.collect(byte);
            i += 1;
        }
        while let Some(&byte) = rest.get(i)
            && (0x30..=0x3b).contains(&byte)
        {
            self.seq.param(byte);
            i += 1;
        }
        while let Some(&byte) = rest.get(i)
            && (0x20..=0x2f).contains(&byte)
        {
            self.seq.collect(byte);
            i += 1;
        }
        let final_byte = *rest.get(i)?;
        if !(0x40..=0x7e).contains(&final_byte) {
            return None;
        }
        self.osc_pending = false;
        if self.seq.dispatchable() {
            handler.csi_dispatch(&self.seq, final_byte);
        }
        Some(i + 1)
    }

    fn char<H: Handler>(&mut self, handler: &mut H, c: char) {
        let code = u32::from(c);
        if self.state == State::Ground && ((0x20..0x7f).contains(&code) || code >= 0xa0) {
            handler.print(c);
        } else if handler.ansi_mode() {
            self.ansi(handler, c);
        } else {
            self.vt52(handler, c);
        }
    }

    fn enter<H: Handler>(&mut self, handler: &mut H, state: State) {
        match self.state {
            State::DcsPassthrough => handler.dcs_unhook(),
            State::OscString => handler.osc_end(Terminator::Bel),
            State::String => handler.string_end(),
            _ => {}
        }
        self.state = state;
    }

    fn ansi<H: Handler>(&mut self, handler: &mut H, c: char) {
        let code = u32::from(c);
        match code {
            ESC if self.state == State::OscString => {
                self.osc_pending = true;
                self.state = State::Escape;
            }
            ESC => {
                self.osc_pending = false;
                self.enter(handler, State::Escape);
                self.seq.clear();
            }
            0x80..=0x9f => {}
            CAN | SUB => {
                if matches!(self.state, State::OscString | State::String | State::DcsPassthrough | State::DcsIgnore) {
                    handler.cancel_string();
                    self.state = State::Ground;
                    self.seq.clear();
                } else {
                    handler.execute(code as u8);
                    self.enter(handler, State::Ground);
                }
            }
            _ => self.ansi_state(handler, c),
        }
    }

    fn ansi_state<H: Handler>(&mut self, handler: &mut H, c: char) {
        let code = u32::from(c);
        let byte = code as u8;
        let control = code <= 0x1f;
        match self.state {
            State::Ground => {
                if control {
                    handler.execute(byte);
                }
            }
            State::Escape => self.escape(handler, c),
            State::EscapeIntermediate => match code {
                0x30..=0x7e => {
                    if self.seq.dispatchable() {
                        handler.esc_dispatch(&self.seq, byte);
                    }
                    self.state = State::Ground;
                }
                0x20..=0x2f => self.seq.collect(byte),
                _ if control => handler.execute(byte),
                _ => {}
            },
            State::CsiEntry | State::CsiParam | State::CsiIntermediate => match code {
                0x40..=0x7e => {
                    if self.seq.dispatchable() {
                        handler.csi_dispatch(&self.seq, byte);
                    }
                    self.state = State::Ground;
                }
                0x30..=0x3b if self.state != State::CsiIntermediate => {
                    self.seq.param(byte);
                    self.state = State::CsiParam;
                }
                0x3c..=0x3f if self.state == State::CsiEntry => {
                    self.seq.collect(byte);
                    self.state = State::CsiParam;
                }
                0x30..=0x3f => self.state = State::CsiIgnore,
                0x20..=0x2f => {
                    self.seq.collect(byte);
                    self.state = State::CsiIntermediate;
                }
                _ if control => handler.execute(byte),
                _ => {}
            },
            State::CsiIgnore => match code {
                0x40..=0x7e => self.state = State::Ground,
                _ if control => handler.execute(byte),
                _ => {}
            },
            State::DcsEntry | State::DcsParam | State::DcsIntermediate => match code {
                0x40..=0x7e => {
                    if self.seq.dispatchable() {
                        handler.dcs_hook(&self.seq, byte);
                        self.state = State::DcsPassthrough;
                    } else {
                        self.state = State::DcsIgnore;
                    }
                }
                0x30..=0x3b if self.state != State::DcsIntermediate => {
                    self.seq.param(byte);
                    self.state = State::DcsParam;
                }
                0x3c..=0x3f if self.state == State::DcsEntry => {
                    self.seq.collect(byte);
                    self.state = State::DcsParam;
                }
                0x30..=0x3f => self.state = State::DcsIgnore,
                0x20..=0x2f => {
                    self.seq.collect(byte);
                    self.state = State::DcsIntermediate;
                }
                _ => {}
            },
            State::DcsPassthrough => {
                if code != DEL {
                    handler.dcs_put(c.encode_utf8(&mut [0; 4]));
                }
            }
            State::OscString => {
                if code == BEL {
                    self.enter(handler, State::Ground);
                } else if !control {
                    handler.osc_put(c.encode_utf8(&mut [0; 4]));
                }
            }
            State::String => handler.string_put(c.encode_utf8(&mut [0; 4])),
            State::DcsIgnore | State::Vt52Escape | State::Vt52Row | State::Vt52Column(_) => {}
        }
    }

    fn escape<H: Handler>(&mut self, handler: &mut H, c: char) {
        let code = u32::from(c);
        let byte = code as u8;
        if std::mem::take(&mut self.osc_pending) {
            if c == '\\' {
                handler.osc_end(Terminator::St);
            }
            self.seq.clear();
        }
        match code {
            0x5b => {
                self.state = State::CsiEntry;
                self.seq.clear();
            }
            0x30..=0x4f | 0x51..=0x57 | 0x59..=0x5a | 0x5c | 0x60..=0x7e => {
                if self.seq.dispatchable() {
                    handler.esc_dispatch(&self.seq, byte);
                }
                self.state = State::Ground;
            }
            0x20..=0x2f => {
                self.seq.collect(byte);
                self.state = State::EscapeIntermediate;
            }
            0x5d => {
                handler.osc_start();
                self.state = State::OscString;
            }
            0x50 => {
                self.state = State::DcsEntry;
                self.seq.clear();
            }
            0x58 | 0x5e | 0x5f => {
                handler.string_start(match byte {
                    0x58 => StringKind::Sos,
                    0x5e => StringKind::Pm,
                    _ => StringKind::Apc,
                });
                self.state = State::String;
            }
            _ if code <= 0x1f => handler.execute(byte),
            _ => {}
        }
    }

    fn vt52<H: Handler>(&mut self, handler: &mut H, c: char) {
        let code = u32::from(c);
        match code {
            CAN | SUB => {
                handler.execute(code as u8);
                self.enter(handler, State::Ground);
            }
            ESC => self.enter(handler, State::Vt52Escape),
            0..=0x1f => handler.execute(code as u8),
            _ => match self.state {
                State::Vt52Escape => match c {
                    'Y' => self.state = State::Vt52Row,
                    ' '..='\x7f' => {
                        handler.vt52_dispatch(c);
                        self.state = State::Ground;
                    }
                    _ => {}
                },
                State::Vt52Row => self.state = State::Vt52Column(c),
                State::Vt52Column(row) => {
                    handler.vt52_cursor(row, c);
                    self.state = State::Ground;
                }
                _ => {}
            },
        }
    }
}

fn is_string_break(byte: u8) -> bool {
    matches!(u32::from(byte), CAN | SUB | ESC)
}

fn ascii_run(bytes: &[u8], allowed: impl Fn(u8) -> bool) -> usize {
    bytes.iter().position(|&b| !allowed(b)).unwrap_or(bytes.len())
}

fn text_run(bytes: &[u8], ascii_allowed: impl Fn(u8) -> bool) -> usize {
    let mut i = 0;
    while let Some(&byte) = bytes.get(i) {
        if byte < 0x80 {
            if !ascii_allowed(byte) {
                break;
            }
            i += 1;
        } else {
            match utf8::sequence_len(&bytes[i..]) {
                Some((c, len)) if u32::from(c) >= 0xa0 => i += len,
                _ => break,
            }
        }
    }
    i
}
