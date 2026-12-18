use std::collections::HashMap;
use std::fmt::Write;
use std::sync::Arc;

use retty_vt::Terminator;

use crate::codec::{base64_decode, base64_encode, clean_path, percent_decode, percent_encode_path};
use crate::colors::{ColorSlot, Rgb};
use crate::event::{Event, Notification, NotifyWhen};
use crate::intern::Hyperlink;
use crate::prompt::Repl;
use crate::resize::PromptRedraw;
use crate::terminal::{CursorShape, PromptClick, Terminal};

const POINTER_SHAPES: &[&str] = &[
    "alias",
    "all-scroll",
    "auto",
    "cell",
    "col-resize",
    "context-menu",
    "copy",
    "crosshair",
    "default",
    "e-resize",
    "ew-resize",
    "grab",
    "grabbing",
    "help",
    "move",
    "n-resize",
    "ne-resize",
    "nesw-resize",
    "no-drop",
    "none",
    "not-allowed",
    "ns-resize",
    "nw-resize",
    "nwse-resize",
    "pointer",
    "progress",
    "row-resize",
    "s-resize",
    "se-resize",
    "sw-resize",
    "text",
    "vertical-text",
    "w-resize",
    "wait",
];

/// The X cursor names xterm and foot use, as the CSS names they stand for.
const POINTER_ALIASES: &[(&str, &str)] = &[
    ("left_ptr", "default"),
    ("question_arrow", "help"),
    ("hand", "pointer"),
    ("left_ptr_watch", "progress"),
    ("watch", "wait"),
    ("cross", "crosshair"),
    ("xterm", "text"),
    ("dnd-link", "alias"),
    ("dnd-copy", "copy"),
    ("dnd-move", "move"),
    ("dnd-no-drop", "no-drop"),
    ("crossed_circle", "not-allowed"),
    ("hand1", "grab"),
    ("right_side", "e-resize"),
    ("top_side", "n-resize"),
    ("top_right_corner", "ne-resize"),
    ("top_left_corner", "nw-resize"),
    ("bottom_side", "s-resize"),
    ("bottom_right_corner", "se-resize"),
    ("bottom_left_corner", "sw-resize"),
    ("left_side", "w-resize"),
    ("fleur", "all-scroll"),
];

const MAX_NOTIFICATIONS: usize = 10;
const NOTIFICATION_TEXT: usize = 1024;

/// A kitty OSC 99 notification still receiving chunks.
#[derive(Debug, Clone, Default)]
pub(crate) struct PendingNotification {
    serial: u64,
    title: String,
    body: String,
    application: String,
    urgency: Option<u8>,
    occasion: Option<NotifyWhen>,
    focus: Option<bool>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Notifications {
    pending: HashMap<String, PendingNotification>,
    serial: u64,
}

/// A decimal number no larger than `max`, without sign or spaces.
pub(crate) fn number(text: &str, max: u32) -> Option<u32> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse::<u32>().ok().filter(|&n| n <= max)
}

/// Parses an X11 color specification, `#rgb` hex or a color name.
pub(crate) fn parse_color(text: &str) -> Option<Rgb> {
    if let Some(rest) = text.strip_prefix("rgb:") {
        let parts: Vec<&str> = rest.split('/').collect();
        let [r, g, b] = parts.as_slice() else { return None };
        let channel = |part: &str| -> Option<u8> {
            if part.is_empty() || part.len() > 4 || !part.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            let value = u32::from_str_radix(part, 16).ok()?;
            let max = (1u32 << (4 * part.len())) - 1;
            Some((f64::from(value) * 255.0 / f64::from(max)).round() as u8)
        };
        return Some(Rgb::new(channel(r)?, channel(g)?, channel(b)?));
    }
    if let Some(hex) = text.strip_prefix('#') {
        if hex.is_empty() || hex.len() % 3 != 0 || hex.len() > 12 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let digits = hex.len() / 3;
        let channel = |i: usize| -> Option<u8> {
            let n = u32::from_str_radix(&hex[i * digits..(i + 1) * digits], 16).ok()?;
            Some(((n << (16 - 4 * digits)) >> 8) as u8)
        };
        return Some(Rgb::new(channel(0)?, channel(1)?, channel(2)?));
    }
    if let Some(rest) = text.strip_prefix("rgbi:") {
        let parts: Vec<&str> = rest.split('/').collect();
        let [r, g, b] = parts.as_slice() else { return None };
        let channel = |part: &str| -> Option<u8> {
            let value: f64 = part.parse().ok().filter(|v: &f64| v.is_finite())?;
            Some((value.clamp(0.0, 1.0) * 255.0).round() as u8)
        };
        return Some(Rgb::new(channel(r)?, channel(g)?, channel(b)?));
    }
    named_color(text)
}

fn named_color(name: &str) -> Option<Rgb> {
    let name: String = name.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_ascii_lowercase();
    let index = NAMED_COLORS.binary_search_by(|(n, _)| (*n).cmp(name.as_str())).ok()?;
    let value = NAMED_COLORS[index].1;
    Some(Rgb::new((value >> 16) as u8, (value >> 8) as u8, value as u8))
}

fn terminator_bytes(terminator: Terminator) -> &'static str {
    match terminator {
        Terminator::Bel => "\x07",
        Terminator::St => "\x1b\\",
    }
}

impl Terminal {
    pub(crate) fn osc(&mut self, text: &str, terminator: Terminator) {
        let digits = text.bytes().take_while(u8::is_ascii_digit).count();
        let (number_text, rest) = text.split_at(digits);
        let Ok(command) = number_text.parse::<u32>() else { return };
        let value = match rest.strip_prefix(';') {
            Some(value) => Some(value),
            None if rest.is_empty() => None,
            None => return,
        };
        let argument = value.unwrap_or("");
        match command {
            0 | 2 => {
                if let Some(title) = value {
                    self.set_title(title.to_owned());
                }
            }
            4 | 5 | 10..=19 | 104 | 105 | 110..=119 => self.osc_colors(command, argument, terminator),
            7 => self.report_cwd(argument, false),
            8 => self.osc_hyperlink(value),
            9 => self.osc_conemu(argument),
            21 => self.osc_kitty_colors(argument),
            22 => self.osc_pointer_shape(argument),
            50 => self.osc_profile(argument),
            52 => {
                let Some((selection, data)) = argument.split_once(';') else { return };
                let data = if data == "?" {
                    None
                } else {
                    let Some(decoded) = base64_decode(data.as_bytes()) else { return };
                    Some(decoded)
                };
                self.events.push(Event::Clipboard { selection: selection.to_owned(), data, terminator });
            }
            99 | 777 => self.osc_notification(command, argument),
            133 => self.osc_prompt(argument),
            1337 => self.osc_iterm(argument, terminator),
            5522 => self.events.push(Event::KittyClipboard { request: argument.to_owned(), terminator }),
            _ => {}
        }
    }

    fn report_cwd(&mut self, value: &str, allow_path: bool) {
        if allow_path && value.starts_with('/') {
            let url = format!("file://{}", percent_encode_path(&clean_path(value)));
            self.set_working_directory(url);
            return;
        }
        if let Some(rest) = value.strip_prefix("kitty-shell-cwd://") {
            let Some(slash) = rest.find('/') else { return };
            let (host, path) = rest.split_at(slash);
            let url = format!("file://{host}{}", percent_encode_path(path));
            self.set_working_directory(url);
            return;
        }
        let Some(rest) = value.strip_prefix("file://") else { return };
        let path = rest.find('/').map_or("", |slash| &rest[slash..]);
        let valid = !path.is_empty()
            && value.bytes().all(|b| b > 0x20 && b != 0x7f)
            && !value.contains(['<', '>', '"', '{', '}', '|', '\\', '^', '`']);
        if valid {
            self.set_working_directory(value.to_owned());
        }
    }

    fn set_working_directory(&mut self, url: String) {
        if self.working_directory.as_ref() != Some(&url) {
            self.working_directory = Some(url.clone());
            self.events.push(Event::WorkingDirectory(url));
        }
    }

    fn osc_hyperlink(&mut self, value: Option<&str>) {
        let Some((params, uri)) = value.and_then(|value| value.split_once(';')) else { return };
        let id = params.split(':').find_map(|param| param.strip_prefix("id=")).filter(|id| !id.is_empty());
        let link = (!uri.is_empty()).then(|| Hyperlink { uri: Arc::from(uri), id: id.map(Arc::from) });
        let screen = &mut self.screens[usize::from(self.alternate)];
        screen.cursor.pen.link = link;
        screen.cursor.pen.update_extra(&mut self.extras);
    }

    fn osc_conemu(&mut self, value: &str) {
        let parts: Vec<&str> = value.split(';').collect();
        match number(parts[0], 12).filter(|&n| n > 0) {
            Some(4) => {
                let state = if parts.len() == 1 { Some(0) } else { number(parts[1], 4) };
                let Some(state) = state else { return };
                let has_progress = state != 0 && state != 3 && parts.len() > 2 && !parts[2].is_empty();
                let percent = if has_progress { number(parts[2], 100) } else { None };
                if (has_progress && percent.is_none()) || (state == 1 && percent.is_none()) {
                    return;
                }
                self.events.push(Event::Progress { state: state as u8, percent: percent.map(|p| p as u8) });
            }
            Some(9) if parts.len() > 1 => {
                let mut path = &value[parts[0].len() + 1..];
                if path.len() > 1 && path.starts_with('"') && path.ends_with('"') {
                    path = &path[1..path.len() - 1];
                }
                self.report_cwd(path, true);
            }
            Some(12) => self.osc_prompt("A"),
            None if !value.is_empty() => self.events.push(Event::Notification(Notification {
                title: String::from("retty"),
                body: value.to_owned(),
                urgency: 1,
                occasion: NotifyWhen::Always,
                focus: true,
            })),
            _ => {}
        }
    }

    fn osc_colors(&mut self, command: u32, value: &str, terminator: Terminator) {
        let palette = |command: u32, index: &str| match command {
            4 => number(index, 255 + ColorSlot::SPECIALS as u32).and_then(|n| ColorSlot::from_index(n as usize)),
            _ => number(index, ColorSlot::SPECIALS as u32 - 1).map(|n| ColorSlot::Special(n as u8)),
        };
        match command {
            110..=119 => {
                if let Some(slot) = ColorSlot::dynamic(command - 100) {
                    self.colors.set(slot, None);
                }
                return;
            }
            104 | 105 => {
                if value.is_empty() {
                    let range = if command == 104 { 0..256 } else { 256..256 + ColorSlot::SPECIALS };
                    self.colors.reset_range(range);
                }
                for slot in value.split(';').filter_map(|index| palette(command - 100, index)) {
                    self.colors.set(slot, None);
                }
                return;
            }
            _ => {}
        }
        let mut parts = value.split(';');
        let mut next_dynamic = command;
        loop {
            let slot = if command <= 5 {
                let Some(slot) = parts.next().and_then(|index| palette(command, index)) else { break };
                slot
            } else {
                let Some(slot) = ColorSlot::dynamic(next_dynamic) else { break };
                next_dynamic += 1;
                slot
            };
            let Some(spec) = parts.next() else { break };
            if spec == "?" {
                let fallback = || {
                    matches!(slot, ColorSlot::Cursor | ColorSlot::Special(_))
                        .then(|| self.colors.get(ColorSlot::Foreground))
                        .flatten()
                };
                let Some(color) = self.colors.get(slot).or_else(fallback) else { continue };
                let prefix = match slot {
                    ColorSlot::Indexed(index) => format!("4;{index}"),
                    ColorSlot::Special(index) if command == 4 => format!("4;{}", 256 + usize::from(index)),
                    ColorSlot::Special(index) => format!("5;{index}"),
                    dynamic => dynamic.command().unwrap_or_default().to_string(),
                };
                let reply = format!(
                    "\x1b]{prefix};rgb:{:04x}/{:04x}/{:04x}{}",
                    u32::from(color.r) * 257,
                    u32::from(color.g) * 257,
                    u32::from(color.b) * 257,
                    terminator_bytes(terminator)
                );
                self.reply(reply);
            } else if let Some(color) = parse_color(spec) {
                self.colors.set(slot, Some(color));
            }
        }
    }

    fn osc_kitty_colors(&mut self, value: &str) {
        let mut reply = String::new();
        for field in value.split(';').filter(|field| !field.is_empty()) {
            let (key, spec) = match field.split_once('=') {
                Some((key, spec)) => (key, Some(spec)),
                None => (field, None),
            };
            let slot = match key {
                "foreground" => Some(ColorSlot::Foreground),
                "background" => Some(ColorSlot::Background),
                "cursor" => Some(ColorSlot::Cursor),
                "selection_foreground" => Some(ColorSlot::SelectionForeground),
                "selection_background" => Some(ColorSlot::SelectionBackground),
                _ => number(key, 255).map(|index| ColorSlot::Indexed(index as u8)),
            };
            let Some(slot) = slot else {
                reply.push_str(";unknown=");
                reply.push_str(&base64_encode(key.as_bytes(), false));
                continue;
            };
            match spec {
                Some("?") => {
                    let name = match slot {
                        ColorSlot::Indexed(index) => index.to_string(),
                        _ => key.to_owned(),
                    };
                    reply.push(';');
                    reply.push_str(&name);
                    reply.push('=');
                    if let Some(color) = self.colors.get(slot) {
                        let _ = write!(reply, "rgb:{:02x}/{:02x}/{:02x}", color.r, color.g, color.b);
                    }
                }
                None | Some("") => self.colors.set(slot, None),
                Some(spec) => {
                    if let Some(color) = parse_color(spec) {
                        self.colors.set(slot, Some(color));
                    }
                }
            }
        }
        if !reply.is_empty() {
            self.reply(format!("\x1b]21{reply}\x1b\\"));
        }
    }

    fn osc_pointer_shape(&mut self, value: &str) {
        let (op, names) = match value.as_bytes().first() {
            Some(&op @ (b'>' | b'<' | b'=' | b'?')) => (op, &value[1..]),
            _ => (b'=', value),
        };
        let screen = usize::from(self.alternate);
        if op == b'?' {
            let stack = &self.screens[screen].pointer_shapes;
            let answers: Vec<String> = names
                .split(',')
                .map(|name| {
                    if pointer_shape(name).is_some() {
                        String::from("1")
                    } else if name == "__current__" {
                        stack.last().filter(|s| !s.is_empty()).map_or_else(|| String::from("0"), ToString::to_string)
                    } else if name == "__default__" {
                        String::from("text")
                    } else if name == "__grabbed__" {
                        String::from("default")
                    } else {
                        String::from("0")
                    }
                })
                .collect();
            self.reply(format!("\x1b]22;{}\x1b\\", answers.join(",")));
            return;
        }
        let stack = &mut self.screens[screen].pointer_shapes;
        if op == b'<' {
            stack.pop();
            return;
        }
        for name in names.split(',') {
            let shape = pointer_shape(name);
            if if name.is_empty() { op == b'>' } else { shape.is_none() } {
                continue;
            }
            let entry: Arc<str> = Arc::from(shape.unwrap_or(""));
            if op == b'=' && !stack.is_empty() {
                if let Some(top) = stack.last_mut() {
                    *top = entry;
                }
            } else {
                if stack.len() >= 16 {
                    stack.remove(0);
                }
                stack.push(entry);
            }
        }
    }

    fn osc_profile(&mut self, value: &str) {
        let mut shape = None;
        let mut blink = None;
        for part in value.split(';') {
            if let Some(n) = part.strip_prefix("CursorShape=") {
                shape = number(n, 2).map(|n| match n {
                    0 => CursorShape::Block,
                    1 => CursorShape::Bar,
                    _ => CursorShape::Underline,
                });
            } else if let Some(flag) = part.strip_prefix("BlinkingCursorEnabled=") {
                blink = match flag {
                    "true" | "1" => Some(true),
                    "false" | "0" => Some(false),
                    _ => blink,
                };
            } else if let Some(spec) = part.strip_prefix("CustomCursorColor=")
                && let Some(color) = parse_color(spec)
            {
                self.colors.set(ColorSlot::Cursor, Some(color));
            }
        }
        if shape.is_some() || blink.is_some() {
            if shape.is_some() {
                self.cursor_style.shape = shape;
            }
            if blink.is_some() {
                self.cursor_style.blink = blink;
            }
        }
    }

    fn osc_prompt(&mut self, value: &str) {
        let parts: Vec<&str> = value.split(';').collect();
        let marker = parts[0];
        let new_prompt = marker == "A" || marker == "N";
        if (new_prompt || marker == "L") && self.screen().cursor.x > 0 {
            self.index();
            self.carriage_return();
        }
        if marker != "L" {
            self.prompt_input_to_eol = marker == "I";
        }
        match marker {
            "A" | "N" | "P" => {
                let continuation = parts.iter().any(|part| *part == "k=c" || *part == "k=s");
                if new_prompt {
                    self.prompt_options(&parts);
                }
                self.set_repl(Repl::Prompt, !continuation);
                self.events.push(Event::CommandPrompt);
            }
            "B" | "I" => {
                self.set_repl(Repl::Input, true);
                self.events.push(Event::CommandPrompt);
            }
            "C" => {
                self.set_repl(Repl::Output, true);
                let command = parts
                    .iter()
                    .find_map(|part| part.strip_prefix("cmdline_url="))
                    .map_or_else(String::new, percent_decode);
                self.events.push(Event::CommandStarted { command });
            }
            "D" => {
                self.set_repl(Repl::None, true);
                let exit_code = parts.get(1).and_then(|code| number(code, 255)).map(|code| code as u8);
                self.events.push(Event::CommandFinished { exit_code });
            }
            _ => {}
        }
    }

    fn prompt_options(&mut self, parts: &[&str]) {
        let mut click_events = PromptClick::None;
        let mut line = PromptClick::None;
        for part in parts {
            match *part {
                "redraw=0" => self.prompt_redraw = PromptRedraw::Off,
                "redraw=1" => self.prompt_redraw = PromptRedraw::All,
                "redraw=last" => self.prompt_redraw = PromptRedraw::Last,
                "click_events=1" => click_events = PromptClick::Absolute,
                "click_events=2" => click_events = PromptClick::Relative,
                _ => {
                    if let Some(kind) = part.strip_prefix("cl=")
                        && matches!(kind, "line" | "m" | "v" | "w")
                    {
                        line = PromptClick::Line;
                    }
                }
            }
        }
        if click_events != PromptClick::None {
            self.prompt_click = click_events;
        } else if line != PromptClick::None {
            self.prompt_click = line;
        }
    }

    fn osc_notification(&mut self, command: u32, value: &str) {
        if command == 777 {
            let Some(rest) = value.strip_prefix("notify;") else { return };
            let (title, body) = rest.split_once(';').unwrap_or((rest, ""));
            self.events.push(Event::Notification(Notification {
                title: title.to_owned(),
                body: body.to_owned(),
                urgency: 1,
                occasion: NotifyWhen::Always,
                focus: true,
            }));
            return;
        }
        let Some((metadata, payload)) = value.split_once(';') else { return };
        let mut id = String::from("0");
        let mut kind = "title";
        let mut complete = true;
        let mut encoded = false;
        let mut urgency = None;
        let mut focus = None;
        let mut occasion = None;
        let mut application = String::new();
        for part in metadata.split(':') {
            let (key, argument) = part.split_at_checked(2).unwrap_or((part, ""));
            match key {
                "i=" => {
                    let valid = !argument.is_empty()
                        && argument.len() <= 128
                        && argument.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-.+".contains(&b));
                    if !valid {
                        return;
                    }
                    argument.clone_into(&mut id);
                }
                "p=" => kind = argument,
                "d=" => complete = argument != "0",
                "e=" => encoded = argument == "1",
                "u=" => urgency = number(argument, 2).map(|u| u as u8),
                "f=" => {
                    if let Some(decoded) = base64_decode(argument.as_bytes()) {
                        application = String::from_utf8_lossy(&decoded).chars().take(NOTIFICATION_TEXT).collect();
                    }
                }
                "o=" => {
                    occasion = match argument {
                        "always" => Some(NotifyWhen::Always),
                        "unfocused" => Some(NotifyWhen::Unfocused),
                        "invisible" => Some(NotifyWhen::Invisible),
                        _ => occasion,
                    };
                }
                "a=" => {
                    for action in argument.split(',') {
                        match action {
                            "focus" => focus = Some(true),
                            "-focus" => focus = Some(false),
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
        if kind == "?" {
            self.reply(format!("\x1b]99;i={id}:p=?;p=title,body:a=focus:o=always,unfocused,invisible\x1b\\"));
            return;
        }
        if kind != "title" && kind != "body" {
            return;
        }
        let payload = if encoded {
            let Some(decoded) = base64_decode(payload.as_bytes()) else { return };
            String::from_utf8_lossy(&decoded).into_owned()
        } else {
            payload.to_owned()
        };
        let notifications = &mut self.notifications;
        if !notifications.pending.contains_key(&id) && notifications.pending.len() >= MAX_NOTIFICATIONS {
            let oldest = notifications.pending.iter().min_by_key(|(_, n)| n.serial).map(|(key, _)| key.clone());
            if let Some(oldest) = oldest {
                notifications.pending.remove(&oldest);
            }
        }
        notifications.serial += 1;
        let serial = notifications.serial;
        let state = notifications.pending.entry(id.clone()).or_default();
        if state.serial == 0 {
            state.serial = serial;
        }
        state.urgency = urgency.or(state.urgency);
        state.focus = focus.or(state.focus);
        state.occasion = occasion.or(state.occasion);
        if !application.is_empty() {
            state.application = application;
        }
        let text = if kind == "title" { &mut state.title } else { &mut state.body };
        let room = NOTIFICATION_TEXT.saturating_sub(text.chars().count());
        text.extend(payload.chars().take(room));
        if complete
            && let Some(state) = notifications.pending.remove(&id)
            && (!state.title.is_empty() || !state.body.is_empty())
        {
            let mut title = if state.title.is_empty() { state.body.clone() } else { state.title.clone() };
            if !state.application.is_empty() {
                title = format!("{}: {title}", state.application);
            }
            let body = if state.title.is_empty() { String::new() } else { state.body };
            self.events.push(Event::Notification(Notification {
                title,
                body,
                urgency: state.urgency.unwrap_or(1),
                occasion: state.occasion.unwrap_or_default(),
                focus: state.focus.unwrap_or(true),
            }));
        }
    }

    fn osc_iterm(&mut self, value: &str, terminator: Terminator) {
        if let Some(path) = value.strip_prefix("CurrentDir=") {
            self.report_cwd(path, true);
        } else if let Some(payload) = value.strip_prefix("Copy=:") {
            if payload.is_empty() || payload == "?" {
                return;
            }
            if let Some(data) = base64_decode(payload.as_bytes()) {
                self.events.push(Event::Clipboard { selection: String::from("c"), data: Some(data), terminator });
            }
        } else {
            self.iterm_image(value);
        }
    }
}

#[allow(clippy::unreadable_literal)]
const NAMED_COLORS: &[(&str, u32)] = &[
    ("aliceblue", 0xf0f8ff),
    ("antiquewhite", 0xfaebd7),
    ("aqua", 0x00ffff),
    ("aquamarine", 0x7fffd4),
    ("azure", 0xf0ffff),
    ("beige", 0xf5f5dc),
    ("bisque", 0xffe4c4),
    ("black", 0x000000),
    ("blanchedalmond", 0xffebcd),
    ("blue", 0x0000ff),
    ("blueviolet", 0x8a2be2),
    ("brown", 0xa52a2a),
    ("burlywood", 0xdeb887),
    ("cadetblue", 0x5f9ea0),
    ("chartreuse", 0x7fff00),
    ("chocolate", 0xd2691e),
    ("coral", 0xff7f50),
    ("cornflowerblue", 0x6495ed),
    ("cornsilk", 0xfff8dc),
    ("crimson", 0xdc143c),
    ("cyan", 0x00ffff),
    ("darkblue", 0x00008b),
    ("darkcyan", 0x008b8b),
    ("darkgoldenrod", 0xb8860b),
    ("darkgray", 0xa9a9a9),
    ("darkgreen", 0x006400),
    ("darkgrey", 0xa9a9a9),
    ("darkkhaki", 0xbdb76b),
    ("darkmagenta", 0x8b008b),
    ("darkolivegreen", 0x556b2f),
    ("darkorange", 0xff8c00),
    ("darkorchid", 0x9932cc),
    ("darkred", 0x8b0000),
    ("darksalmon", 0xe9967a),
    ("darkseagreen", 0x8fbc8f),
    ("darkslateblue", 0x483d8b),
    ("darkslategray", 0x2f4f4f),
    ("darkslategrey", 0x2f4f4f),
    ("darkturquoise", 0x00ced1),
    ("darkviolet", 0x9400d3),
    ("deeppink", 0xff1493),
    ("deepskyblue", 0x00bfff),
    ("dimgray", 0x696969),
    ("dimgrey", 0x696969),
    ("dodgerblue", 0x1e90ff),
    ("firebrick", 0xb22222),
    ("floralwhite", 0xfffaf0),
    ("forestgreen", 0x228b22),
    ("fuchsia", 0xff00ff),
    ("gainsboro", 0xdcdcdc),
    ("ghostwhite", 0xf8f8ff),
    ("gold", 0xffd700),
    ("goldenrod", 0xdaa520),
    ("gray", 0x808080),
    ("green", 0x008000),
    ("greenyellow", 0xadff2f),
    ("grey", 0x808080),
    ("honeydew", 0xf0fff0),
    ("hotpink", 0xff69b4),
    ("indianred", 0xcd5c5c),
    ("indigo", 0x4b0082),
    ("ivory", 0xfffff0),
    ("khaki", 0xf0e68c),
    ("lavender", 0xe6e6fa),
    ("lavenderblush", 0xfff0f5),
    ("lawngreen", 0x7cfc00),
    ("lemonchiffon", 0xfffacd),
    ("lightblue", 0xadd8e6),
    ("lightcoral", 0xf08080),
    ("lightcyan", 0xe0ffff),
    ("lightgoldenrodyellow", 0xfafad2),
    ("lightgray", 0xd3d3d3),
    ("lightgreen", 0x90ee90),
    ("lightgrey", 0xd3d3d3),
    ("lightpink", 0xffb6c1),
    ("lightsalmon", 0xffa07a),
    ("lightseagreen", 0x20b2aa),
    ("lightskyblue", 0x87cefa),
    ("lightslategray", 0x778899),
    ("lightslategrey", 0x778899),
    ("lightsteelblue", 0xb0c4de),
    ("lightyellow", 0xffffe0),
    ("lime", 0x00ff00),
    ("limegreen", 0x32cd32),
    ("linen", 0xfaf0e6),
    ("magenta", 0xff00ff),
    ("maroon", 0x800000),
    ("mediumaquamarine", 0x66cdaa),
    ("mediumblue", 0x0000cd),
    ("mediumorchid", 0xba55d3),
    ("mediumpurple", 0x9370db),
    ("mediumseagreen", 0x3cb371),
    ("mediumslateblue", 0x7b68ee),
    ("mediumspringgreen", 0x00fa9a),
    ("mediumturquoise", 0x48d1cc),
    ("mediumvioletred", 0xc71585),
    ("midnightblue", 0x191970),
    ("mintcream", 0xf5fffa),
    ("mistyrose", 0xffe4e1),
    ("moccasin", 0xffe4b5),
    ("navajowhite", 0xffdead),
    ("navy", 0x000080),
    ("oldlace", 0xfdf5e6),
    ("olive", 0x808000),
    ("olivedrab", 0x6b8e23),
    ("orange", 0xffa500),
    ("orangered", 0xff4500),
    ("orchid", 0xda70d6),
    ("palegoldenrod", 0xeee8aa),
    ("palegreen", 0x98fb98),
    ("paleturquoise", 0xafeeee),
    ("palevioletred", 0xdb7093),
    ("papayawhip", 0xffefd5),
    ("peachpuff", 0xffdab9),
    ("peru", 0xcd853f),
    ("pink", 0xffc0cb),
    ("plum", 0xdda0dd),
    ("powderblue", 0xb0e0e6),
    ("purple", 0x800080),
    ("red", 0xff0000),
    ("rosybrown", 0xbc8f8f),
    ("royalblue", 0x4169e1),
    ("saddlebrown", 0x8b4513),
    ("salmon", 0xfa8072),
    ("sandybrown", 0xf4a460),
    ("seagreen", 0x2e8b57),
    ("seashell", 0xfff5ee),
    ("sienna", 0xa0522d),
    ("silver", 0xc0c0c0),
    ("skyblue", 0x87ceeb),
    ("slateblue", 0x6a5acd),
    ("slategray", 0x708090),
    ("slategrey", 0x708090),
    ("snow", 0xfffafa),
    ("springgreen", 0x00ff7f),
    ("steelblue", 0x4682b4),
    ("tan", 0xd2b48c),
    ("teal", 0x008080),
    ("thistle", 0xd8bfd8),
    ("tomato", 0xff6347),
    ("turquoise", 0x40e0d0),
    ("violet", 0xee82ee),
    ("wheat", 0xf5deb3),
    ("white", 0xffffff),
    ("whitesmoke", 0xf5f5f5),
    ("yellow", 0xffff00),
    ("yellowgreen", 0x9acd32),
];

/// The CSS name of a pointer shape, given by that name or an X alias.
fn pointer_shape(name: &str) -> Option<&str> {
    POINTER_SHAPES
        .iter()
        .find(|&&shape| shape == name)
        .or_else(|| POINTER_ALIASES.iter().find(|(alias, _)| *alias == name).map(|(_, shape)| shape))
        .copied()
}
