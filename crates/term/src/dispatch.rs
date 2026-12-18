use retty_vt::{Handler, Sequence, StringKind, Terminator};

use crate::cell::Flags;
use crate::charset::Charset;
use crate::event::Event;
use crate::grid::RowFlags;
use crate::modes::{ModeState, Modes};
use crate::report::Checksum;
use crate::screen::Protection;
use crate::terminal::{CursorShape, CursorStyle, Terminal};

const OSC_LIMIT: usize = 64 * 1024;
const OSC_PAYLOAD_LIMIT: usize = 16 * 1024 * 1024;
const DCS_LIMIT: usize = 4096;
const APC_LIMIT: usize = 64 * 1024 * 1024;

/// What a DCS sequence being received will do when it ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Dcs {
    /// XTGETTCAP.
    Capabilities,
    /// DECRQSS.
    Setting,
    Sixel,
}

/// Buffers for OSC, DCS and APC strings being received.
#[derive(Debug, Clone, Default)]
pub(crate) struct Strings {
    pub osc: String,
    pub osc_discard: bool,
    pub dcs: Option<Dcs>,
    pub dcs_data: String,
    pub sixel: Option<Box<crate::graphics::Sixel>>,
    pub apc: Option<String>,
    pub apc_discard: bool,
}

impl Handler for Terminal {
    fn ansi_mode(&self) -> bool {
        self.modes.contains(Modes::ANSI)
    }

    fn print(&mut self, c: char) {
        Terminal::print(self, c);
    }

    fn print_ascii(&mut self, text: &str) {
        self.print_str(text);
    }

    fn execute(&mut self, byte: u8) {
        match byte {
            0x07 => self.events.push(Event::Bell),
            0x08 => self.cursor_left(1),
            0x09 => self.tab(1),
            0x0a..=0x0c => {
                self.linefeed();
                if self.prompt_input_to_eol {
                    self.prompt_input_to_eol = false;
                    self.set_repl(crate::prompt::Repl::Output, true);
                }
            }
            0x0d => self.carriage_return(),
            0x0e => self.screen_mut().charsets.gl = 1,
            0x0f => self.screen_mut().charsets.gl = 0,
            _ => {}
        }
    }

    fn esc_dispatch(&mut self, seq: &Sequence, final_byte: u8) {
        match seq.intermediate() {
            None => self.esc(final_byte),
            Some(slot @ b'('..=b'+') => {
                if let Some(charset) = Charset::from_designator(final_byte) {
                    let slot = usize::from(slot - b'(');
                    for screen in &mut self.screens {
                        screen.charsets.slots[slot] = charset;
                    }
                }
            }
            Some(b'#') => match final_byte {
                b'3' => self.set_line_size(RowFlags::DOUBLE_WIDTH | RowFlags::DOUBLE_HEIGHT_TOP),
                b'4' => self.set_line_size(RowFlags::DOUBLE_WIDTH | RowFlags::DOUBLE_HEIGHT_BOTTOM),
                b'5' => self.set_line_size(RowFlags::empty()),
                b'6' => self.set_line_size(RowFlags::DOUBLE_WIDTH),
                b'8' => self.screen_alignment(),
                _ => {}
            },
            _ => {}
        }
    }

    fn csi_dispatch(&mut self, seq: &Sequence, final_byte: u8) {
        let params = seq.params();
        if params.has_subparams() && !(final_byte == b'm' && seq.prefix().is_none() && seq.intermediate().is_none()) {
            return;
        }
        if let Some(prefix) = seq.prefix() {
            self.csi_private(seq, prefix, final_byte);
            return;
        }
        if let Some(intermediate) = seq.intermediate() {
            self.csi_intermediate(seq, intermediate, final_byte);
            return;
        }
        let most = match final_byte {
            b'@' | b'A'..=b'G' | b'I'..=b'M' | b'P' | b'S' | b'T' | b'X' | b'Z' | b'`' | b'a' | b'b' | b'd' | b'e' => 1,
            b'H' | b'f' | b'r' => 2,
            _ => usize::MAX,
        };
        if params.len() > most {
            return;
        }
        let p = usize::from(params.get(0));
        let q = usize::from(params.get(1));
        match final_byte {
            b'm' => {
                let screen = &mut self.screens[usize::from(self.alternate)];
                crate::sgr::apply(&mut screen.cursor.pen, params, &mut self.extras);
            }
            b'@' => self.insert_blanks(p.max(1)),
            b'A' => self.cursor_up(p),
            b'B' | b'e' => self.cursor_down(p),
            b'C' | b'a' => self.cursor_right(p),
            b'D' => self.cursor_left(p),
            b'E' => self.cursor_next_line(p),
            b'F' => self.cursor_previous_line(p),
            b'G' | b'`' => self.set_cursor_column(p),
            b'H' | b'f' => self.set_cursor(p, q),
            b'I' => self.tab(p),
            b'J' => self.erase_display(p as u16, false),
            b'K' => self.erase_line(p as u16, false),
            b'L' => self.insert_lines(p.max(1), true),
            b'M' => self.delete_lines(p.max(1), true),
            b'P' => self.delete_chars(p.max(1)),
            b'S' => self.scroll_up(p),
            b'T' => self.scroll_down(p),
            b'W' => match p {
                0 => self.set_tab(true),
                2 => self.set_tab(false),
                5 => self.clear_tabs(),
                _ => {}
            },
            b'X' => self.erase_chars(p),
            b'Z' => self.back_tab(p),
            b'b' => self.repeat_last(p),
            b'c' if p == 0 => self.report_primary_attributes(),
            b'd' => self.set_cursor_row(p),
            b'g' => match p {
                0 => self.set_tab(false),
                3 => self.clear_tabs(),
                _ => {}
            },
            b'h' | b'l' => {
                for group in params.iter() {
                    self.set_ansi_mode(group[0], Some(final_byte == b'h'));
                }
            }
            b'n' => match p {
                5 => self.reply(b"\x1b[0n"),
                6 => self.report_cursor_position(false),
                _ => {}
            },
            b'r' => self.set_top_bottom_margins(p, q),
            b's' => {
                if self.modes.contains(Modes::LEFT_RIGHT_MARGINS) {
                    if params.len() <= 2 {
                        self.set_left_right_margins(p, q);
                    }
                } else if p == 0 {
                    self.save_cursor();
                }
            }
            b't' => self.window_operation(params),
            b'u' if p == 0 => self.restore_cursor(),
            b'x' if p <= 1 => self.reply(format!("\x1b[{};1;1;112;112;1;0x", p + 2)),
            _ => {}
        }
    }

    fn dcs_hook(&mut self, seq: &Sequence, final_byte: u8) {
        self.strings.dcs = None;
        self.strings.dcs_data.clear();
        if final_byte != b'q' || seq.prefix().is_some() {
            return;
        }
        match seq.intermediate() {
            None => {
                self.strings.dcs = Some(Dcs::Sixel);
                self.begin_sixel(seq.params());
            }
            Some(b'+') => self.strings.dcs = Some(Dcs::Capabilities),
            Some(b'$') => self.strings.dcs = Some(Dcs::Setting),
            _ => {}
        }
    }

    fn dcs_put(&mut self, data: &str) {
        match self.strings.dcs {
            Some(Dcs::Sixel) => self.put_sixel(data.as_bytes()),
            Some(_) => {
                if self.strings.dcs_data.len() + data.len() <= DCS_LIMIT && data.bytes().all(|b| b <= 0x7e) {
                    self.strings.dcs_data.push_str(data);
                } else {
                    self.strings.dcs = None;
                }
            }
            None => {}
        }
    }

    fn dcs_unhook(&mut self) {
        let data = std::mem::take(&mut self.strings.dcs_data);
        match self.strings.dcs.take() {
            Some(Dcs::Capabilities) => self.report_capabilities(&data),
            Some(Dcs::Setting) => self.report_setting(&data),
            Some(Dcs::Sixel) => self.end_sixel(),
            None => {}
        }
    }

    fn osc_start(&mut self) {
        self.strings.osc.clear();
        self.strings.osc_discard = false;
    }

    fn osc_put(&mut self, data: &str) {
        if self.strings.osc_discard {
            return;
        }
        let osc = &mut self.strings.osc;
        osc.push_str(data);
        let header = match osc.strip_prefix("52;") {
            Some(rest) => Some(rest.find(';').map_or(0, |end| end + 4)),
            None => osc
                .strip_prefix("1337;File=")
                .or_else(|| osc.strip_prefix("1337;Copy="))
                .map(|rest| rest.find(':').map_or(0, |end| end + 11)),
        };
        let limit = header.map_or(OSC_LIMIT, |header| header + OSC_PAYLOAD_LIMIT);
        if osc.len() > limit {
            self.strings.osc_discard = true;
            osc.clear();
        }
    }

    fn osc_end(&mut self, terminator: Terminator) {
        let osc = std::mem::take(&mut self.strings.osc);
        if !self.strings.osc_discard && !osc.is_empty() {
            self.osc(&osc, terminator);
        }
        self.strings.osc = osc;
        self.strings.osc.clear();
    }

    fn string_start(&mut self, kind: StringKind) {
        self.strings.apc = (kind == StringKind::Apc).then(String::new);
        self.strings.apc_discard = false;
    }

    fn string_put(&mut self, data: &str) {
        if self.strings.apc_discard {
            return;
        }
        if let Some(apc) = &mut self.strings.apc {
            if apc.len() + data.len() > APC_LIMIT {
                self.strings.apc_discard = true;
                apc.clear();
            } else {
                apc.push_str(data);
            }
        }
    }

    fn string_end(&mut self) {
        if let Some(apc) = self.strings.apc.take()
            && !self.strings.apc_discard
            && let Some(command) = apc.strip_prefix('G')
        {
            self.kitty_graphics(command);
        }
    }

    fn cancel_string(&mut self) {
        self.strings.dcs = None;
        self.strings.dcs_data.clear();
        self.strings.sixel = None;
        self.strings.apc = None;
    }

    fn vt52_dispatch(&mut self, final_char: char) {
        match final_char {
            'A' => self.cursor_up(1),
            'B' => self.cursor_down(1),
            'C' => self.cursor_right(1),
            'D' => self.cursor_left(1),
            'F' => self.set_and_use_charset(Charset::DecSpecial),
            'G' => self.set_and_use_charset(Charset::Ascii),
            'H' => self.set_cursor(1, 1),
            'I' => self.reverse_index(),
            'J' => self.erase_display(0, false),
            'K' => self.erase_line(0, false),
            'Z' => self.report_primary_attributes(),
            '<' => self.modes.insert(Modes::ANSI),
            '=' => self.modes.insert(Modes::APP_KEYPAD),
            '>' => self.modes.remove(Modes::APP_KEYPAD),
            _ => {}
        }
    }

    fn vt52_cursor(&mut self, row: char, column: char) {
        let row = (u32::from(row) as usize).saturating_sub(31);
        let column = (u32::from(column) as usize).saturating_sub(31);
        self.set_cursor(row, column);
    }
}

impl Terminal {
    fn esc(&mut self, final_byte: u8) {
        match final_byte {
            b'D' => self.index(),
            b'E' => {
                self.linefeed_and_return();
            }
            b'H' => self.set_tab(true),
            b'M' => self.reverse_index(),
            b'V' => self.set_protection(Protection::Iso),
            b'W' => self.set_protection(Protection::Off),
            b'Z' => self.report_primary_attributes(),
            b'c' => {
                self.full_reset();
                self.clear_history();
            }
            b'n' => self.screen_mut().charsets.gl = 2,
            b'o' => self.screen_mut().charsets.gl = 3,
            b'N' => self.screen_mut().charsets.single_shift = Some(2),
            b'O' => self.screen_mut().charsets.single_shift = Some(3),
            b'6' => self.back_index(),
            b'7' => self.save_cursor(),
            b'8' => self.restore_cursor(),
            b'9' => self.forward_index(),
            b'=' => self.modes.insert(Modes::APP_KEYPAD),
            b'>' => self.modes.remove(Modes::APP_KEYPAD),
            _ => {}
        }
    }

    fn linefeed_and_return(&mut self) {
        self.index();
        self.carriage_return();
    }

    fn set_and_use_charset(&mut self, charset: Charset) {
        let charsets = &mut self.screen_mut().charsets;
        charsets.slots[0] = charset;
        charsets.gl = 0;
    }

    pub(crate) fn set_protection(&mut self, protection: Protection) {
        let screen = self.screen_mut();
        screen.cursor.pen.flags.set(Flags::PROTECTED, protection != Protection::Off);
        if protection != Protection::Off {
            screen.protection = protection;
        }
    }

    fn csi_intermediate(&mut self, seq: &Sequence, intermediate: u8, final_byte: u8) {
        let params = seq.params();
        let p = params.get(0);
        match (intermediate, final_byte) {
            (b' ', b'q') if params.len() <= 1 => {
                if p <= 6 {
                    let shape = match p {
                        0 => None,
                        1 | 2 => Some(CursorShape::Block),
                        3 | 4 => Some(CursorShape::Underline),
                        _ => Some(CursorShape::Bar),
                    };
                    let blink = (p != 0).then_some(p % 2 == 1);
                    self.cursor_style = CursorStyle { shape, blink };
                }
            }
            (b'"', b'q') if params.len() == 1 && p <= 2 => {
                self.set_protection(if p == 1 { Protection::Dec } else { Protection::Off });
            }
            (b'$', b'p') => self.report_mode(params, false),
            (b'\'', b'}') => self.insert_columns(usize::from(p)),
            (b'\'', b'~') => self.delete_columns(usize::from(p)),
            (b'*', b'y') => self.report_checksum(params),
            (b'#', b'y') if params.len() <= 1 => self.checksum = Checksum::from_bits_truncate(p as u8),
            (b'#', b'P') => {
                for n in (0..params.len().max(1)).map(|i| params.get(i)) {
                    self.color_stack.push(&self.colors, usize::from(n));
                }
            }
            (b'#', b'Q') => {
                for n in (0..params.len().max(1)).map(|i| params.get(i)) {
                    self.color_stack.pop(&mut self.colors, usize::from(n));
                }
            }
            (b'#', b'R') => self.reply(self.color_stack.report()),
            (b'!', b'p') if params.is_empty() => self.soft_reset(),
            _ => {}
        }
    }

    fn csi_private(&mut self, seq: &Sequence, prefix: u8, final_byte: u8) {
        let params = seq.params();
        let p = params.get(0);
        let q = params.get(1);
        let single = params.len() == 1;
        if let Some(intermediate) = seq.intermediate() {
            if prefix == b'?' && intermediate == b'$' && final_byte == b'p' {
                self.report_mode(params, true);
            }
            return;
        }
        match (prefix, final_byte) {
            (b'?', b'h' | b'l' | b's' | b'r') => {
                for group in params.iter() {
                    self.process_mode(group[0], final_byte);
                }
            }
            (b'?', b'J') => self.erase_display(p, true),
            (b'?', b'K') => self.erase_line(p, true),
            (b'?', b'S') => self.report_graphics_attribute(p, q),
            (b'?', b'n') if single => match p {
                996 => self.reply(if self.dark_theme { "\x1b[?997;1n" } else { "\x1b[?997;2n" }),
                998 => self.report_visibility(),
                6 => self.report_cursor_position(true),
                _ => {}
            },
            (b'?', b'W') if single && p == 5 => self.reset_tabs(),
            (b'?', b'm') if single && p == 4 => self.reply(format!("\x1b[>4;{}m", self.modify_other_keys)),
            (b'>', b'm') if p == 4 && params.len() <= 2 && q <= 2 => self.modify_other_keys = q as u8,
            (b'>', b's') if single && p <= 1 => self.modes.set(Modes::MOUSE_SHIFT_CAPTURE, p == 1),
            (b'>', b'c') => self.reply(b"\x1b[>1;115;0c"),
            (b'>', b'q') => self.reply(format!("\x1bP>|retty {}\x1b\\", self.version)),
            (b'=', b'c') => self.reply(b"\x1bP!|7E4B4445\x1b\\"),
            (_, b'u') => self.keyboard_flags_request(prefix, params),
            _ => {}
        }
    }

    fn keyboard_flags_request(&mut self, prefix: u8, params: &retty_vt::Params) {
        let p = params.get(0);
        let q = params.get(1);
        let single = params.len() == 1;
        let stack = &mut self.screens[usize::from(self.alternate)].keyboard_flags;
        let flags = (p & 31) as u8;
        match prefix {
            b'?' if single && p == 0 => {
                let current = stack.last().copied().unwrap_or(0);
                self.reply(format!("\x1b[?{current}u"));
            }
            b'>' if single => {
                if stack.len() == 32 {
                    stack.remove(0);
                }
                stack.push(flags);
            }
            b'<' if single => {
                let pop = usize::from(p.max(1));
                stack.truncate(stack.len().saturating_sub(pop));
                if stack.is_empty() {
                    stack.push(0);
                }
            }
            b'=' if params.len() <= 2 => {
                if let Some(top) = stack.last_mut() {
                    match q {
                        0 | 1 => *top = flags,
                        2 => *top |= flags,
                        3 => *top &= !flags,
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    fn window_operation(&mut self, params: &retty_vt::Params) {
        let p = params.get(0);
        let q = params.get(1);
        match p {
            8 if params.len() <= 3 => {
                let columns = if params.len() == 3 { params.get(2) } else { 0 };
                self.events.push(Event::ResizeRequest { rows: q, columns });
            }
            14 => {
                let (width, height) = self.cell_pixels;
                self.reply(format!("\x1b[4;{};{}t", height as usize * self.lines(), width as usize * self.columns()));
            }
            16 => self.reply(format!("\x1b[6;{};{}t", self.cell_pixels.1, self.cell_pixels.0)),
            18 | 19 => self.reply(format!("\x1b[{};{};{}t", p - 10, self.lines(), self.columns())),
            22 if q != 1 => {
                if self.title_stack.len() == 10 {
                    self.title_stack.remove(0);
                }
                self.title_stack.push(self.title.clone());
            }
            23 if q != 1 => {
                if let Some(title) = self.title_stack.pop() {
                    self.set_title(title);
                }
            }
            _ => {}
        }
    }

    pub(crate) fn set_title(&mut self, title: String) {
        self.title.clone_from(&title);
        self.events.push(Event::TitleChanged(title));
    }

    fn process_mode(&mut self, mode: u16, action: u8) {
        let action = match (mode, action) {
            (1048, b's') => b'h',
            (1048, b'r') => b'l',
            _ => action,
        };
        match action {
            b'h' | b'l' => {
                self.set_dec_mode(mode, Some(action == b'h'));
            }
            b's' => {
                if let state @ (ModeState::Set | ModeState::Reset) = self.set_dec_mode(mode, None) {
                    self.saved_modes.insert(mode, state == ModeState::Set);
                }
            }
            b'r' => {
                if let Some(&on) = self.saved_modes.get(&mode) {
                    self.set_dec_mode(mode, Some(on));
                }
            }
            _ => {}
        }
    }

    /// Sets an ANSI mode when `set` is given; returns its state either way.
    pub(crate) fn set_ansi_mode(&mut self, mode: u16, set: Option<bool>) -> ModeState {
        let flag = match mode {
            2 => Modes::KEYBOARD_LOCKED,
            4 => Modes::INSERT,
            12 => Modes::SEND_RECEIVE,
            20 => Modes::LINEFEED,
            1 | 5 | 7 | 10 | 11 | 13..=19 => return ModeState::PermanentlyReset,
            _ => return ModeState::NotRecognized,
        };
        if let Some(on) = set {
            self.modes.set(flag, on);
        }
        self.modes.contains(flag).into()
    }

    /// Sets a DEC private mode when `set` is given; returns its state either way.
    pub(crate) fn set_dec_mode(&mut self, mode: u16, set: Option<bool>) -> ModeState {
        let simple = match mode {
            1 => Some(Modes::CURSOR_KEYS),
            2 => Some(Modes::ANSI),
            4 => Some(Modes::SMOOTH_SCROLL),
            5 => Some(Modes::REVERSE_VIDEO),
            7 => Some(Modes::WRAP),
            25 => Some(Modes::CURSOR_VISIBLE),
            40 => Some(Modes::ALLOW_132),
            45 => Some(Modes::REVERSE_WRAP),
            66 => Some(Modes::APP_KEYPAD),
            67 => Some(Modes::BACKARROW_BS),
            1004 => Some(Modes::FOCUS_EVENTS),
            1007 => Some(Modes::ALTERNATE_SCROLL),
            1035 => Some(Modes::NUMLOCK_KEYPAD),
            1036 => Some(Modes::ALT_ESC_PREFIX),
            1039 => Some(Modes::ALT_SENDS_ESCAPE),
            1045 => Some(Modes::REVERSE_WRAP_EXTENDED),
            2004 => Some(Modes::BRACKETED_PASTE),
            2027 => Some(Modes::GRAPHEME_CLUSTERS),
            2031 => Some(Modes::COLOR_SCHEME_REPORTS),
            5522 => Some(Modes::PASTE_EVENTS),
            _ => None,
        };
        if let Some(flag) = simple {
            if let Some(on) = set {
                self.modes.set(flag, on);
            }
            return self.modes.contains(flag).into();
        }
        let on = set == Some(true);
        let change = set.is_some();
        match mode {
            3 => {
                if change && self.modes.contains(Modes::ALLOW_132) {
                    self.set_columns_mode(on);
                }
                self.modes.contains(Modes::COLUMNS_132).into()
            }
            6 => {
                if change {
                    self.modes.set(Modes::ORIGIN, on);
                    self.set_cursor(1, 1);
                }
                self.modes.contains(Modes::ORIGIN).into()
            }
            12 => {
                if change {
                    self.cursor_style.blink = Some(on);
                }
                (self.cursor_style.blink == Some(true)).into()
            }
            47 => {
                if change {
                    self.switch_screen(on);
                }
                self.alternate.into()
            }
            69 => {
                if change {
                    self.modes.set(Modes::LEFT_RIGHT_MARGINS, on);
                    if on {
                        for screen in &mut self.screens {
                            screen.grid.remove_row_flags(RowFlags::DOUBLE);
                        }
                    }
                    self.margins.left = 0;
                    self.margins.right = self.columns() - 1;
                }
                self.modes.contains(Modes::LEFT_RIGHT_MARGINS).into()
            }
            80 => {
                if change {
                    self.modes.set(Modes::SIXEL_DISPLAY, on);
                }
                self.modes.contains(Modes::SIXEL_DISPLAY).into()
            }
            9 | 1000 | 1002 | 1003 => {
                if change {
                    self.mouse.set_tracking(mode, on);
                }
                self.mouse.is_tracking(mode).into()
            }
            1001 => {
                if change && !on {
                    self.mouse.set_tracking(0, false);
                }
                ModeState::PermanentlyReset
            }
            117 => ModeState::PermanentlyReset,
            1005 | 1006 | 1015 | 1016 => {
                if change {
                    self.mouse.set_encoding(mode, on);
                }
                self.mouse.is_encoding(mode).into()
            }
            1047 => {
                if change {
                    if !on {
                        self.erase_alternate();
                    }
                    self.switch_screen(on);
                }
                self.alternate.into()
            }
            1048 => {
                if change {
                    if on {
                        self.save_cursor();
                    } else {
                        self.restore_cursor();
                    }
                }
                ModeState::Set
            }
            1049 => {
                if on {
                    self.save_cursor();
                    self.switch_screen(true);
                    self.erase_alternate();
                    self.free_unplaced_images(1);
                } else if change {
                    self.switch_screen(false);
                    self.restore_cursor();
                }
                self.alternate.into()
            }
            2026 => {
                if change && self.synchronized != on {
                    self.synchronized = on;
                    self.events.push(Event::SynchronizedOutput(on));
                }
                self.synchronized.into()
            }
            2033 => {
                if change {
                    self.modes.set(Modes::VISIBILITY_REPORTS, on);
                    if on {
                        self.report_visibility();
                    }
                }
                self.modes.contains(Modes::VISIBILITY_REPORTS).into()
            }
            2048 => {
                if change {
                    self.modes.set(Modes::RESIZE_REPORTS, on);
                    if on {
                        self.report_size_in_band();
                    }
                }
                self.modes.contains(Modes::RESIZE_REPORTS).into()
            }
            _ => ModeState::NotRecognized,
        }
    }

    fn erase_alternate(&mut self) {
        let lines = self.lines();
        let alternate = &mut self.screens[1];
        alternate.erase_rows(0..lines, false);
        alternate.cursor.pending_wrap = false;
        alternate.placements.clear();
    }
}
