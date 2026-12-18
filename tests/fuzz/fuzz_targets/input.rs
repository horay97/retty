#![no_main]

use libfuzzer_sys::fuzz_target;
use retty_input::{
    Action, Key, KeyEvent, KeyOptions, KittyFlags, Mods, MouseAction, MouseButton, MouseEvent, MouseOptions,
    MouseReporter, OptionAsAlt, SurfaceSize, encode_key, encode_paste, paste_is_safe,
};
use retty_terminal::{MouseEncoding, MouseTracking};
use retty_tests::trace::{Event, Trace};

const KEYS: [Key; 176] = [
    Key::Unidentified,
    Key::Backquote,
    Key::Backslash,
    Key::BracketLeft,
    Key::BracketRight,
    Key::Comma,
    Key::Digit0,
    Key::Digit1,
    Key::Digit2,
    Key::Digit3,
    Key::Digit4,
    Key::Digit5,
    Key::Digit6,
    Key::Digit7,
    Key::Digit8,
    Key::Digit9,
    Key::Equal,
    Key::IntlBackslash,
    Key::IntlRo,
    Key::IntlYen,
    Key::KeyA,
    Key::KeyB,
    Key::KeyC,
    Key::KeyD,
    Key::KeyE,
    Key::KeyF,
    Key::KeyG,
    Key::KeyH,
    Key::KeyI,
    Key::KeyJ,
    Key::KeyK,
    Key::KeyL,
    Key::KeyM,
    Key::KeyN,
    Key::KeyO,
    Key::KeyP,
    Key::KeyQ,
    Key::KeyR,
    Key::KeyS,
    Key::KeyT,
    Key::KeyU,
    Key::KeyV,
    Key::KeyW,
    Key::KeyX,
    Key::KeyY,
    Key::KeyZ,
    Key::Minus,
    Key::Period,
    Key::Quote,
    Key::Semicolon,
    Key::Slash,
    Key::AltLeft,
    Key::AltRight,
    Key::Backspace,
    Key::CapsLock,
    Key::ContextMenu,
    Key::ControlLeft,
    Key::ControlRight,
    Key::Enter,
    Key::MetaLeft,
    Key::MetaRight,
    Key::ShiftLeft,
    Key::ShiftRight,
    Key::Space,
    Key::Tab,
    Key::Convert,
    Key::KanaMode,
    Key::NonConvert,
    Key::Delete,
    Key::End,
    Key::Help,
    Key::Home,
    Key::Insert,
    Key::PageDown,
    Key::PageUp,
    Key::ArrowDown,
    Key::ArrowLeft,
    Key::ArrowRight,
    Key::ArrowUp,
    Key::NumLock,
    Key::Numpad0,
    Key::Numpad1,
    Key::Numpad2,
    Key::Numpad3,
    Key::Numpad4,
    Key::Numpad5,
    Key::Numpad6,
    Key::Numpad7,
    Key::Numpad8,
    Key::Numpad9,
    Key::NumpadAdd,
    Key::NumpadBackspace,
    Key::NumpadClear,
    Key::NumpadClearEntry,
    Key::NumpadComma,
    Key::NumpadDecimal,
    Key::NumpadDivide,
    Key::NumpadEnter,
    Key::NumpadEqual,
    Key::NumpadMemoryAdd,
    Key::NumpadMemoryClear,
    Key::NumpadMemoryRecall,
    Key::NumpadMemoryStore,
    Key::NumpadMemorySubtract,
    Key::NumpadMultiply,
    Key::NumpadParenLeft,
    Key::NumpadParenRight,
    Key::NumpadSubtract,
    Key::NumpadSeparator,
    Key::NumpadUp,
    Key::NumpadDown,
    Key::NumpadRight,
    Key::NumpadLeft,
    Key::NumpadBegin,
    Key::NumpadHome,
    Key::NumpadEnd,
    Key::NumpadInsert,
    Key::NumpadDelete,
    Key::NumpadPageUp,
    Key::NumpadPageDown,
    Key::Escape,
    Key::F1,
    Key::F2,
    Key::F3,
    Key::F4,
    Key::F5,
    Key::F6,
    Key::F7,
    Key::F8,
    Key::F9,
    Key::F10,
    Key::F11,
    Key::F12,
    Key::F13,
    Key::F14,
    Key::F15,
    Key::F16,
    Key::F17,
    Key::F18,
    Key::F19,
    Key::F20,
    Key::F21,
    Key::F22,
    Key::F23,
    Key::F24,
    Key::F25,
    Key::Fn,
    Key::FnLock,
    Key::PrintScreen,
    Key::ScrollLock,
    Key::Pause,
    Key::BrowserBack,
    Key::BrowserFavorites,
    Key::BrowserForward,
    Key::BrowserHome,
    Key::BrowserRefresh,
    Key::BrowserSearch,
    Key::BrowserStop,
    Key::Eject,
    Key::LaunchApp1,
    Key::LaunchApp2,
    Key::LaunchMail,
    Key::MediaPlayPause,
    Key::MediaSelect,
    Key::MediaStop,
    Key::MediaTrackNext,
    Key::MediaTrackPrevious,
    Key::Power,
    Key::Sleep,
    Key::AudioVolumeDown,
    Key::AudioVolumeMute,
    Key::AudioVolumeUp,
    Key::WakeUp,
    Key::Copy,
    Key::Cut,
    Key::Paste,
];

fn complete(bytes: &[u8]) -> bool {
    let mut trace = Trace::default();
    trace.feed(bytes).feed(b"Z");
    trace.events.iter().all(|e| matches!(e, Event::Print(_) | Event::Execute(_) | Event::Csi { .. }))
        && matches!(trace.events.last(), Some(Event::Print(text)) if text.ends_with('Z'))
}

fuzz_target!(|data: &[u8]| {
    let [a, b, c, d, e, rest @ ..] = data else { return };
    let text = String::from_utf8_lossy(&rest[..rest.len().min(4096)]);
    let mods = Mods::from_bits_truncate(u16::from(*a) | u16::from(*e) << 8);
    let key = KEYS[usize::from(*d) % KEYS.len()];
    let action = [Action::Press, Action::Release, Action::Repeat][usize::from(*c) % 3];
    let event = KeyEvent {
        key,
        action,
        mods,
        consumed_mods: Mods::from_bits_truncate(u16::from(*c >> 2)),
        composing: *c & 128 != 0,
        text: &text,
        unshifted: key.codepoint(),
    };
    let options = KeyOptions {
        cursor_key_application: *e & 1 != 0,
        keypad_key_application: *e & 2 != 0,
        backarrow_key_mode: *e & 4 != 0,
        ignore_keypad_with_numlock: *e & 8 != 0,
        alt_esc_prefix: *e & 16 != 0,
        modify_other_keys_state_2: *e & 32 != 0,
        kitty_flags: KittyFlags::from_bits_truncate(*b),
        option_as_alt: [OptionAsAlt::Neither, OptionAsAlt::Both, OptionAsAlt::Left, OptionAsAlt::Right]
            [usize::from(*d >> 6)],
        vt52: *e & 64 != 0 && *b & 32 != 0,
        linefeed: *e & 128 != 0,
        keyboard_locked: *b & 64 != 0 && *b & 128 != 0,
    };
    let mut out = Vec::new();
    encode_key(&event, options, &mut out);
    if action == Action::Release && !options.kitty_flags.contains(KittyFlags::REPORT_EVENTS) {
        assert!(out.is_empty());
    }
    if options.keyboard_locked {
        assert!(out.is_empty());
    }
    if !options.kitty_flags.is_empty() && !options.keyboard_locked && !text.chars().any(char::is_control) {
        assert!(complete(&out), "{key:?} {options:?} sent {out:?}");
    }
    let mut reporter = MouseReporter::default();
    let tracking =
        [MouseTracking::Off, MouseTracking::Click, MouseTracking::Drag, MouseTracking::Motion, MouseTracking::X10]
            [usize::from(*a) % 5];
    let encoding =
        [MouseEncoding::Sgr, MouseEncoding::X10, MouseEncoding::Utf8, MouseEncoding::Urxvt, MouseEncoding::SgrPixels]
            [usize::from(*b) % 5];
    let size = SurfaceSize {
        width: 800,
        height: 480,
        cell_width: 1 + u32::from(*c % 32),
        cell_height: 1 + u32::from(*b % 48),
        ..SurfaceSize::default()
    };
    out.clear();
    for p in rest.chunks_exact(3).take(64) {
        let event = MouseEvent {
            action: [MouseAction::Press, MouseAction::Motion, MouseAction::Release][usize::from(p[0] % 3)],
            button: Some([MouseButton::Left, MouseButton::Right, MouseButton::Middle][usize::from(p[0] / 3 % 3)]),
            x: f32::from(p[1]) * 4. - 20.,
            y: f32::from(p[2]) * 3. - 20.,
            mods,
        };
        let start = out.len();
        reporter.encode(&event, MouseOptions { tracking, encoding, size, any_button_pressed: p[0] & 1 == 0 }, &mut out);
        if matches!(encoding, MouseEncoding::Sgr | MouseEncoding::Urxvt | MouseEncoding::SgrPixels) {
            assert!(complete(&out[start..]), "{encoding:?} sent {:?}", &out[start..]);
        }
    }
    if tracking == MouseTracking::Off {
        assert!(out.is_empty());
    }
    for bracketed in [false, true] {
        out.clear();
        encode_paste(&text, bracketed, &mut out);
        let body = if bracketed {
            out.strip_prefix(b"\x1b[200~").unwrap().strip_suffix(b"\x1b[201~").unwrap()
        } else {
            out.as_slice()
        };
        assert_eq!(body.len(), text.len());
        assert!(!body.contains(&0));
        if paste_is_safe(&text, bracketed) {
            assert!(!text.contains("\x1b[201~"));
            assert!(bracketed || !body.iter().any(|b| matches!(b, b'\r' | b'\n')));
        }
    }
});
