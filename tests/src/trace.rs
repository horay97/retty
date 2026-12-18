use retty_vt::{Handler, Parser, Sequence, StringKind, Terminator};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Print(String),
    Execute(u8),
    Esc {
        intermediate: Option<u8>,
        final_byte: u8,
    },
    Csi {
        prefix: Option<u8>,
        intermediate: Option<u8>,
        params: Vec<Vec<u16>>,
        given: bool,
        first_wide: u64,
        final_byte: u8,
    },
    DcsHook {
        prefix: Option<u8>,
        intermediate: Option<u8>,
        params: Vec<Vec<u16>>,
        final_byte: u8,
    },
    DcsPut(String),
    DcsUnhook,
    OscStart,
    OscPut(String),
    OscEnd(Terminator),
    StringStart(StringKind),
    StringPut(String),
    StringEnd,
    Cancel,
    Vt52(char),
    Vt52Cursor(char, char),
}

pub struct Trace {
    pub parser: Parser,
    pub events: Vec<Event>,
    pub ansi: bool,
}

impl Default for Trace {
    fn default() -> Self {
        Self { parser: Parser::new(), events: Vec::new(), ansi: true }
    }
}

struct Recorder<'a> {
    events: &'a mut Vec<Event>,
    ansi: bool,
}

impl Recorder<'_> {
    fn text(&mut self, make: fn(String) -> Event, text: &str) {
        let merged = match (self.events.last_mut(), make(String::new())) {
            (Some(Event::Print(last)), Event::Print(_))
            | (Some(Event::DcsPut(last)), Event::DcsPut(_))
            | (Some(Event::OscPut(last)), Event::OscPut(_))
            | (Some(Event::StringPut(last)), Event::StringPut(_)) => {
                last.push_str(text);
                true
            }
            _ => false,
        };
        if !merged {
            self.events.push(make(text.to_owned()));
        }
    }
}

fn groups(seq: &Sequence) -> Vec<Vec<u16>> {
    seq.params().iter().map(<[u16]>::to_vec).collect()
}

impl Handler for Recorder<'_> {
    fn ansi_mode(&self) -> bool {
        self.ansi
    }
    fn print(&mut self, c: char) {
        self.text(Event::Print, c.encode_utf8(&mut [0; 4]));
    }
    fn print_ascii(&mut self, text: &str) {
        self.text(Event::Print, text);
    }
    fn execute(&mut self, byte: u8) {
        self.events.push(Event::Execute(byte));
    }
    fn esc_dispatch(&mut self, seq: &Sequence, final_byte: u8) {
        self.events.push(Event::Esc { intermediate: seq.intermediate(), final_byte });
    }
    fn csi_dispatch(&mut self, seq: &Sequence, final_byte: u8) {
        self.events.push(Event::Csi {
            prefix: seq.prefix(),
            intermediate: seq.intermediate(),
            params: groups(seq),
            given: !seq.params().is_empty(),
            first_wide: seq.params().first_wide(),
            final_byte,
        });
    }
    fn dcs_hook(&mut self, seq: &Sequence, final_byte: u8) {
        self.events.push(Event::DcsHook {
            prefix: seq.prefix(),
            intermediate: seq.intermediate(),
            params: groups(seq),
            final_byte,
        });
    }
    fn dcs_put(&mut self, data: &str) {
        self.text(Event::DcsPut, data);
    }
    fn dcs_unhook(&mut self) {
        self.events.push(Event::DcsUnhook);
    }
    fn osc_start(&mut self) {
        self.events.push(Event::OscStart);
    }
    fn osc_put(&mut self, data: &str) {
        self.text(Event::OscPut, data);
    }
    fn osc_end(&mut self, terminator: Terminator) {
        self.events.push(Event::OscEnd(terminator));
    }
    fn string_start(&mut self, kind: StringKind) {
        self.events.push(Event::StringStart(kind));
    }
    fn string_put(&mut self, data: &str) {
        self.text(Event::StringPut, data);
    }
    fn string_end(&mut self) {
        self.events.push(Event::StringEnd);
    }
    fn cancel_string(&mut self) {
        self.events.push(Event::Cancel);
    }
    fn vt52_dispatch(&mut self, final_char: char) {
        self.events.push(Event::Vt52(final_char));
    }
    fn vt52_cursor(&mut self, row: char, column: char) {
        self.events.push(Event::Vt52Cursor(row, column));
    }
}

impl Trace {
    pub fn vt52() -> Self {
        Self { ansi: false, ..Self::default() }
    }

    pub fn feed(&mut self, bytes: impl AsRef<[u8]>) -> &mut Self {
        let mut recorder = Recorder { events: &mut self.events, ansi: self.ansi };
        self.parser.advance(&mut recorder, bytes.as_ref());
        self
    }

    pub fn of(bytes: impl AsRef<[u8]>) -> Vec<Event> {
        let mut trace = Self::default();
        trace.feed(bytes);
        trace.events
    }

    pub fn split(bytes: &[u8], cuts: &[usize]) -> Vec<Event> {
        let mut trace = Self::default();
        let mut start = 0;
        for &cut in cuts {
            let cut = cut.clamp(start, bytes.len());
            trace.feed(&bytes[start..cut]);
            start = cut;
        }
        trace.feed(&bytes[start..]);
        trace.events
    }
}
