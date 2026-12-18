use std::time::{Duration, Instant};

use retty_input::{
    Action, Autoscroll, Behavior, DEFAULT_BEHAVIORS, Drag, Geometry, GestureSelection, Key, KeyEvent, KeyOptions,
    KittyFlags, Mods, MouseAction, MouseButton, MouseEvent, MouseOptions, MouseReporter, OptionAsAlt, Press,
    SelectionGesture, SurfaceSize, encode_focus, encode_key, encode_paste, paste_is_safe,
};
use retty_terminal::{MouseEncoding, MouseTracking};
use retty_tests::term::T;

use crate::fixtures::*;
use crate::key_table::ROWS;
use crate::support::Suite;

fn encode(event: KeyEvent, options: KeyOptions) -> String {
    let mut out = Vec::new();
    encode_key(&event, options, &mut out);
    String::from_utf8(out).expect("encoded keys are UTF-8")
}

fn kitty(event: KeyEvent, options: KeyOptions) -> String {
    assert!(!options.kitty_flags.is_empty());
    encode(event, options)
}

fn legacy(event: KeyEvent, options: KeyOptions) -> String {
    assert!(options.kitty_flags.is_empty());
    encode(event, options)
}

fn size() -> SurfaceSize {
    SurfaceSize { width: 1000, height: 1000, cell_width: 1, cell_height: 1, ..SurfaceSize::default() }
}

fn mouse(action: MouseAction, button: Option<MouseButton>, x: f32, y: f32) -> MouseEvent {
    MouseEvent { action, button, x, y, ..MouseEvent::default() }
}

fn options(tracking: MouseTracking, encoding: MouseEncoding) -> MouseOptions {
    MouseOptions { tracking, encoding, size: size(), any_button_pressed: false }
}

fn report(event: MouseEvent, options: MouseOptions) -> Vec<u8> {
    let mut out = Vec::new();
    MouseReporter::default().encode(&event, options, &mut out);
    out
}

fn reported(event: MouseEvent, tracking: MouseTracking) -> bool {
    !report(event, options(tracking, MouseEncoding::Sgr)).is_empty()
}

fn paste(text: &str, bracketed: bool) -> String {
    let mut out = Vec::new();
    encode_paste(text, bracketed, &mut out);
    String::from_utf8(out).expect("pasted text stays UTF-8")
}

fn press(setup: &str, event: KeyEvent<'static>) -> String {
    let mut t = T::new(80, 24);
    t.feed(setup);
    encode(event, KeyOptions { option_as_alt: OptionAsAlt::Both, ..KeyOptions::from_terminal(&t.term) })
}

fn key(key: Key, mods: Mods, text: &'static str) -> KeyEvent<'static> {
    KeyEvent { key, mods, text, unshifted: key.codepoint(), ..KeyEvent::default() }
}

fn gesture_terminal(columns: usize, rows: usize, text: &str) -> T {
    let mut t = T::new(columns, rows);
    t.feed(text);
    t
}

fn press_at(t: &T, x: usize, y: usize, time: Option<Instant>) -> Press {
    Press {
        time,
        point: t.point(x, y),
        x: x as f64,
        y: y as f64,
        max_distance: 1.0,
        repeat_interval: Duration::MAX,
        behaviors: DEFAULT_BEHAVIORS,
    }
}

fn drag_at(t: &T, x: usize, y: usize, xpos: f64, ypos: f64) -> Drag {
    Drag {
        point: t.point(x, y),
        x: xpos,
        y: ypos,
        rectangle: false,
        geometry: Geometry { columns: 5, cell_width: 10, padding_left: 0, screen_height: 100 },
    }
}

fn selected(t: &T, start: (usize, usize), end: (usize, usize)) -> Option<GestureSelection> {
    Some(GestureSelection { start: t.point(start.0, start.1), end: t.point(end.0, end.1), rectangle: false })
}

/// A click and drag on a 10x5 grid of 10 px cells with 5 px padding; x
/// positions are in fractional cells.
fn drag_cells(click: (f64, usize), drag: (f64, usize), rectangle: bool) -> Option<GestureSelection> {
    let t = T::new(10, 5);
    let pixel = |x: f64| (x * 10.0).floor() + 5.0;
    let mut gesture = SelectionGesture::default();
    let press = Press { x: pixel(click.0), ..press_at(&t, click.0 as usize, click.1, Some(Instant::now())) };
    gesture.press(&t.term, &press);
    let drag = Drag {
        rectangle,
        geometry: Geometry { columns: 10, cell_width: 10, padding_left: 5, screen_height: 110 },
        ..drag_at(&t, drag.0 as usize, drag.1, pixel(drag.0), 50.0)
    };
    gesture.drag(&t.term, &drag)
}

pub fn register(suite: &mut Suite) {
    suite.area("input", |suite| {
        suite.area("key", |suite| {
            suite.test("kitty: plain text", || {
                let out = kitty(
                    KeyEvent { key: Key::KeyA, mods: Mods::empty(), text: "abcd", ..KeyEvent::default() },
                    KeyOptions { kitty_flags: KittyFlags::DISAMBIGUATE, ..KeyOptions::default() },
                );
                assert_eq!(out, "abcd");
            });
            suite.test("kitty: repeat with just disambiguate", || {
                let out = kitty(
                    KeyEvent {
                        key: Key::KeyA,
                        action: Action::Repeat,
                        mods: Mods::empty(),
                        text: "a",
                        ..KeyEvent::default()
                    },
                    KeyOptions { kitty_flags: KittyFlags::DISAMBIGUATE, ..KeyOptions::default() },
                );
                assert_eq!(out, "a");
            });
            suite.test("kitty: enter, backspace, tab", || {
                {
                    let out = kitty(
                        KeyEvent { key: Key::Enter, mods: Mods::empty(), text: "", ..KeyEvent::default() },
                        KeyOptions { kitty_flags: KittyFlags::DISAMBIGUATE, ..KeyOptions::default() },
                    );
                    assert_eq!(out, "\r");
                }
                {
                    let out = kitty(
                        KeyEvent { key: Key::Backspace, mods: Mods::empty(), text: "", ..KeyEvent::default() },
                        KeyOptions {
                            kitty_flags: KittyFlags::DISAMBIGUATE,
                            backarrow_key_mode: false,
                            ..KeyOptions::default()
                        },
                    );
                    assert_eq!(out, "\x7f");
                }
                {
                    let out = kitty(
                        KeyEvent { key: Key::Backspace, mods: Mods::empty(), text: "", ..KeyEvent::default() },
                        KeyOptions {
                            kitty_flags: KittyFlags::DISAMBIGUATE,
                            backarrow_key_mode: true,
                            ..KeyOptions::default()
                        },
                    );
                    assert_eq!(out, "\x7f");
                }
                {
                    let out = kitty(
                        KeyEvent { key: Key::Tab, mods: Mods::empty(), text: "", ..KeyEvent::default() },
                        KeyOptions { kitty_flags: KittyFlags::DISAMBIGUATE, ..KeyOptions::default() },
                    );
                    assert_eq!(out, "\t");
                }
                {
                    let out = kitty(
                        KeyEvent {
                            action: Action::Release,
                            key: Key::Enter,
                            mods: Mods::empty(),
                            text: "",
                            ..KeyEvent::default()
                        },
                        KeyOptions {
                            kitty_flags: KittyFlags::DISAMBIGUATE | KittyFlags::REPORT_EVENTS,
                            ..KeyOptions::default()
                        },
                    );
                    assert_eq!(out, "");
                }
                {
                    let out = kitty(
                        KeyEvent {
                            action: Action::Release,
                            key: Key::Backspace,
                            mods: Mods::empty(),
                            text: "",
                            ..KeyEvent::default()
                        },
                        KeyOptions {
                            kitty_flags: KittyFlags::DISAMBIGUATE | KittyFlags::REPORT_EVENTS,
                            ..KeyOptions::default()
                        },
                    );
                    assert_eq!(out, "");
                }
                {
                    let out = kitty(
                        KeyEvent {
                            action: Action::Release,
                            key: Key::Tab,
                            mods: Mods::empty(),
                            text: "",
                            ..KeyEvent::default()
                        },
                        KeyOptions {
                            kitty_flags: KittyFlags::DISAMBIGUATE | KittyFlags::REPORT_EVENTS,
                            ..KeyOptions::default()
                        },
                    );
                    assert_eq!(out, "");
                }
                {
                    let out = kitty(
                        KeyEvent {
                            action: Action::Release,
                            key: Key::Enter,
                            mods: Mods::empty(),
                            text: "",
                            ..KeyEvent::default()
                        },
                        KeyOptions {
                            kitty_flags: KittyFlags::DISAMBIGUATE | KittyFlags::REPORT_EVENTS | KittyFlags::REPORT_ALL,
                            ..KeyOptions::default()
                        },
                    );
                    assert_eq!(out, "\x1b[13;1:3u");
                }
                {
                    let out = kitty(
                        KeyEvent {
                            action: Action::Release,
                            key: Key::Backspace,
                            mods: Mods::empty(),
                            text: "",
                            ..KeyEvent::default()
                        },
                        KeyOptions {
                            kitty_flags: KittyFlags::DISAMBIGUATE | KittyFlags::REPORT_EVENTS | KittyFlags::REPORT_ALL,
                            ..KeyOptions::default()
                        },
                    );
                    assert_eq!(out, "\x1b[127;1:3u");
                }
                {
                    let out = kitty(
                        KeyEvent {
                            action: Action::Release,
                            key: Key::Tab,
                            mods: Mods::empty(),
                            text: "",
                            ..KeyEvent::default()
                        },
                        KeyOptions {
                            kitty_flags: KittyFlags::DISAMBIGUATE | KittyFlags::REPORT_EVENTS | KittyFlags::REPORT_ALL,
                            ..KeyOptions::default()
                        },
                    );
                    assert_eq!(out, "\x1b[9;1:3u");
                }
            });
            suite.test("kitty: shift+backspace emits CSI u", || {
                let out = kitty(
                    KeyEvent { key: Key::Backspace, mods: Mods::SHIFT, text: "", ..KeyEvent::default() },
                    KeyOptions { kitty_flags: KittyFlags::DISAMBIGUATE, ..KeyOptions::default() },
                );
                assert_eq!(out, "\x1b[127;2u");
            });
            suite.test("kitty: alt+backspace emits CSI u", || {
                let out = kitty(
                    KeyEvent {
                        key: Key::Backspace,
                        mods: Mods::ALT,
                        consumed_mods: Mods::ALT,
                        text: "",
                        ..KeyEvent::default()
                    },
                    KeyOptions { kitty_flags: KittyFlags::DISAMBIGUATE, ..KeyOptions::default() },
                );
                assert_eq!(out, "\x1b[127;3u");
            });
            suite.test("kitty: shift+enter emits CSI u", || {
                let out = kitty(
                    KeyEvent { key: Key::Enter, mods: Mods::SHIFT, text: "", ..KeyEvent::default() },
                    KeyOptions { kitty_flags: KittyFlags::DISAMBIGUATE, ..KeyOptions::default() },
                );
                assert_eq!(out, "\x1b[13;2u");
            });
            suite.test("kitty: shift+tab emits CSI u", || {
                let out = kitty(
                    KeyEvent { key: Key::Tab, mods: Mods::SHIFT, text: "", ..KeyEvent::default() },
                    KeyOptions { kitty_flags: KittyFlags::DISAMBIGUATE, ..KeyOptions::default() },
                );
                assert_eq!(out, "\x1b[9;2u");
            });
            suite.test("kitty: enter with all flags", || {
                let out = kitty(
                    KeyEvent { key: Key::Enter, mods: Mods::empty(), text: "", ..KeyEvent::default() },
                    KeyOptions {
                        kitty_flags: KittyFlags::DISAMBIGUATE
                            | KittyFlags::REPORT_EVENTS
                            | KittyFlags::REPORT_ALTERNATES
                            | KittyFlags::REPORT_ALL
                            | KittyFlags::REPORT_ASSOCIATED,
                        ..KeyOptions::default()
                    },
                );
                assert_eq!(&out[1..], "[13u");
            });
            suite.test("kitty: ctrl with all flags", || {
                let out = kitty(
                    KeyEvent { key: Key::ControlLeft, mods: Mods::CTRL, text: "", ..KeyEvent::default() },
                    KeyOptions {
                        kitty_flags: KittyFlags::DISAMBIGUATE
                            | KittyFlags::REPORT_EVENTS
                            | KittyFlags::REPORT_ALTERNATES
                            | KittyFlags::REPORT_ALL
                            | KittyFlags::REPORT_ASSOCIATED,
                        ..KeyOptions::default()
                    },
                );
                assert_eq!(&out[1..], "[57442;5u");
            });
            suite.test("kitty: ctrl release with ctrl mod set", || {
                let out = kitty(
                    KeyEvent {
                        action: Action::Release,
                        key: Key::ControlLeft,
                        mods: Mods::CTRL,
                        text: "",
                        ..KeyEvent::default()
                    },
                    KeyOptions {
                        kitty_flags: KittyFlags::DISAMBIGUATE
                            | KittyFlags::REPORT_EVENTS
                            | KittyFlags::REPORT_ALTERNATES
                            | KittyFlags::REPORT_ALL
                            | KittyFlags::REPORT_ASSOCIATED,
                        ..KeyOptions::default()
                    },
                );
                assert_eq!(&out[1..], "[57442;5:3u");
            });
            suite.test("kitty: delete", || {
                let out = kitty(
                    KeyEvent { key: Key::Delete, mods: Mods::empty(), text: "\x7F", ..KeyEvent::default() },
                    KeyOptions { kitty_flags: KittyFlags::DISAMBIGUATE, ..KeyOptions::default() },
                );
                assert_eq!(out, "\x1b[3~");
            });
            suite.test("kitty: composing with no modifier", || {
                let out = kitty(
                    KeyEvent { key: Key::KeyA, mods: Mods::SHIFT, composing: true, ..KeyEvent::default() },
                    KeyOptions { kitty_flags: KittyFlags::DISAMBIGUATE, ..KeyOptions::default() },
                );
                assert_eq!(out, "");
            });
            suite.test("kitty: composing with modifier", || {
                let out = kitty(
                    KeyEvent { key: Key::ShiftLeft, mods: Mods::SHIFT, composing: true, ..KeyEvent::default() },
                    KeyOptions {
                        kitty_flags: KittyFlags::DISAMBIGUATE | KittyFlags::REPORT_ALL,
                        ..KeyOptions::default()
                    },
                );
                assert_eq!(out, "\x1b[57441;2u");
            });
            suite.test("kitty: composed text with report all", || {
                let out = kitty(
                    KeyEvent { key: Key::Unidentified, mods: Mods::empty(), text: "û", ..KeyEvent::default() },
                    KeyOptions {
                        kitty_flags: KittyFlags::DISAMBIGUATE
                            | KittyFlags::REPORT_EVENTS
                            | KittyFlags::REPORT_ALTERNATES
                            | KittyFlags::REPORT_ALL
                            | KittyFlags::REPORT_ASSOCIATED,
                        ..KeyOptions::default()
                    },
                );
                assert_eq!(out, "û");
            });
            suite.test("kitty: text fallback on repeat", || {
                let out = kitty(
                    KeyEvent {
                        action: Action::Repeat,
                        key: Key::Unidentified,
                        mods: Mods::SHIFT,
                        text: "!",
                        ..KeyEvent::default()
                    },
                    KeyOptions {
                        kitty_flags: KittyFlags::DISAMBIGUATE
                            | KittyFlags::REPORT_EVENTS
                            | KittyFlags::REPORT_ALTERNATES
                            | KittyFlags::REPORT_ASSOCIATED,
                        ..KeyOptions::default()
                    },
                );
                assert_eq!(out, "!");
            });
            suite.test("kitty: shift+a on US keyboard", || {
                let out = kitty(
                    KeyEvent {
                        key: Key::KeyA,
                        mods: Mods::SHIFT,
                        text: "A",
                        unshifted: char::from_u32(97),
                        ..KeyEvent::default()
                    },
                    KeyOptions {
                        kitty_flags: KittyFlags::DISAMBIGUATE | KittyFlags::REPORT_ALTERNATES,
                        ..KeyOptions::default()
                    },
                );
                assert_eq!(out, "\x1b[97:65;2u");
            });
            suite.test("kitty: matching unshifted codepoint", || {
                let out = kitty(
                    KeyEvent {
                        key: Key::KeyA,
                        mods: Mods::SHIFT,
                        text: "A",
                        unshifted: char::from_u32(65),
                        ..KeyEvent::default()
                    },
                    KeyOptions {
                        kitty_flags: KittyFlags::DISAMBIGUATE | KittyFlags::REPORT_ALTERNATES,
                        ..KeyOptions::default()
                    },
                );
                assert_eq!(out, "\x1b[65::97;2u");
            });
            suite.test("kitty: report alternates with caps", || {
                let out = kitty(
                    KeyEvent {
                        key: Key::KeyJ,
                        mods: Mods::CAPS_LOCK,
                        text: "J",
                        unshifted: char::from_u32(106),
                        ..KeyEvent::default()
                    },
                    KeyOptions {
                        kitty_flags: KittyFlags::DISAMBIGUATE
                            | KittyFlags::REPORT_ALL
                            | KittyFlags::REPORT_ALTERNATES
                            | KittyFlags::REPORT_ASSOCIATED,
                        ..KeyOptions::default()
                    },
                );
                assert_eq!(out, "\x1b[106;65;74u");
            });
            suite.test("kitty: report alternates colon (shift+';')", || {
                let out = kitty(
                    KeyEvent {
                        key: Key::Semicolon,
                        mods: Mods::SHIFT,
                        text: ":",
                        unshifted: Some(';'),
                        ..KeyEvent::default()
                    },
                    KeyOptions {
                        kitty_flags: KittyFlags::DISAMBIGUATE
                            | KittyFlags::REPORT_ALL
                            | KittyFlags::REPORT_ALTERNATES
                            | KittyFlags::REPORT_ASSOCIATED,
                        ..KeyOptions::default()
                    },
                );
                assert_eq!(out, "\x1b[59:58;2;58u");
            });
            suite.test("kitty: report alternates with ru layout", || {
                let out = kitty(
                    KeyEvent {
                        key: Key::Semicolon,
                        mods: Mods::empty(),
                        text: "ч",
                        unshifted: char::from_u32(1095),
                        ..KeyEvent::default()
                    },
                    KeyOptions {
                        kitty_flags: KittyFlags::DISAMBIGUATE
                            | KittyFlags::REPORT_ALL
                            | KittyFlags::REPORT_ALTERNATES
                            | KittyFlags::REPORT_ASSOCIATED,
                        ..KeyOptions::default()
                    },
                );
                assert_eq!(out, "\x1b[1095::59;;1095u");
            });
            suite.test("kitty: report alternates with ru layout shifted", || {
                let out = kitty(
                    KeyEvent {
                        key: Key::Semicolon,
                        mods: Mods::SHIFT,
                        text: "Ч",
                        unshifted: char::from_u32(1095),
                        ..KeyEvent::default()
                    },
                    KeyOptions {
                        kitty_flags: KittyFlags::DISAMBIGUATE
                            | KittyFlags::REPORT_ALL
                            | KittyFlags::REPORT_ALTERNATES
                            | KittyFlags::REPORT_ASSOCIATED,
                        ..KeyOptions::default()
                    },
                );
                assert_eq!(out, "\x1b[1095:1063:59;2;1063u");
            });
            suite.test("kitty: report alternates with ru layout caps lock", || {
                let out = kitty(
                    KeyEvent {
                        key: Key::Semicolon,
                        mods: Mods::CAPS_LOCK,
                        text: "Ч",
                        unshifted: char::from_u32(1095),
                        ..KeyEvent::default()
                    },
                    KeyOptions {
                        kitty_flags: KittyFlags::DISAMBIGUATE
                            | KittyFlags::REPORT_ALL
                            | KittyFlags::REPORT_ALTERNATES
                            | KittyFlags::REPORT_ASSOCIATED,
                        ..KeyOptions::default()
                    },
                );
                assert_eq!(out, "\x1b[1095::59;65;1063u");
            });
            suite.test("kitty: report alternates with hu layout release", || {
                let out = kitty(
                    KeyEvent {
                        action: Action::Release,
                        key: Key::BracketLeft,
                        mods: Mods::CTRL,
                        text: "",
                        unshifted: char::from_u32(337),
                        ..KeyEvent::default()
                    },
                    KeyOptions {
                        kitty_flags: KittyFlags::DISAMBIGUATE
                            | KittyFlags::REPORT_ALL
                            | KittyFlags::REPORT_ALTERNATES
                            | KittyFlags::REPORT_ASSOCIATED
                            | KittyFlags::REPORT_EVENTS,
                        ..KeyOptions::default()
                    },
                );
                assert_eq!(&out[1..], "[337::91;5:3u");
            });
            suite.test("kitty: up arrow with utf8", || {
                let out = kitty(
                    KeyEvent { key: Key::ArrowUp, mods: Mods::empty(), text: "\u{1e}", ..KeyEvent::default() },
                    KeyOptions { kitty_flags: KittyFlags::DISAMBIGUATE, ..KeyOptions::default() },
                );
                assert_eq!(out, "\x1b[A");
            });
            suite.test("kitty: shift+tab", || {
                let out = kitty(
                    KeyEvent { key: Key::Tab, mods: Mods::SHIFT, text: "", ..KeyEvent::default() },
                    KeyOptions {
                        kitty_flags: KittyFlags::DISAMBIGUATE | KittyFlags::REPORT_ALTERNATES,
                        ..KeyOptions::default()
                    },
                );
                assert_eq!(out, "\x1b[9;2u");
            });
            suite.test("kitty: left shift", || {
                let out = kitty(
                    KeyEvent { key: Key::ShiftLeft, mods: Mods::empty(), text: "", ..KeyEvent::default() },
                    KeyOptions {
                        kitty_flags: KittyFlags::DISAMBIGUATE | KittyFlags::REPORT_ALTERNATES,
                        ..KeyOptions::default()
                    },
                );
                assert_eq!(out, "");
            });
            suite.test("kitty: left shift with report all", || {
                let out = kitty(
                    KeyEvent { key: Key::ShiftLeft, mods: Mods::empty(), text: "", ..KeyEvent::default() },
                    KeyOptions {
                        kitty_flags: KittyFlags::DISAMBIGUATE | KittyFlags::REPORT_ALL,
                        ..KeyOptions::default()
                    },
                );
                assert_eq!(out, "\x1b[57441u");
            });
            suite.test("kitty: report associated with alt text on macOS with option", || {
                if !cfg!(target_os = "macos") {
                    return;
                }
                let out = kitty(
                    KeyEvent {
                        key: Key::KeyW,
                        mods: Mods::ALT,
                        text: "∑",
                        unshifted: char::from_u32(119),
                        ..KeyEvent::default()
                    },
                    KeyOptions {
                        kitty_flags: KittyFlags::DISAMBIGUATE
                            | KittyFlags::REPORT_ALL
                            | KittyFlags::REPORT_ALTERNATES
                            | KittyFlags::REPORT_ASSOCIATED,
                        option_as_alt: OptionAsAlt::Neither,
                        ..KeyOptions::default()
                    },
                );
                assert_eq!(out, "\x1b[119;3;8721u");
            });
            suite.test("kitty: report associated with alt text on macOS with alt", || {
                if !cfg!(target_os = "macos") {
                    return;
                }
                {
                    let out = kitty(
                        KeyEvent {
                            key: Key::KeyW,
                            mods: Mods::ALT,
                            text: "∑",
                            unshifted: char::from_u32(119),
                            ..KeyEvent::default()
                        },
                        KeyOptions {
                            kitty_flags: KittyFlags::DISAMBIGUATE
                                | KittyFlags::REPORT_ALL
                                | KittyFlags::REPORT_ALTERNATES
                                | KittyFlags::REPORT_ASSOCIATED,
                            option_as_alt: OptionAsAlt::Both,
                            ..KeyOptions::default()
                        },
                    );
                    assert_eq!(out, "\x1b[119;3u");
                }
                {
                    let out = kitty(
                        KeyEvent {
                            key: Key::KeyW,
                            mods: Mods::empty(),
                            text: "∑",
                            unshifted: char::from_u32(119),
                            ..KeyEvent::default()
                        },
                        KeyOptions {
                            kitty_flags: KittyFlags::DISAMBIGUATE
                                | KittyFlags::REPORT_ALL
                                | KittyFlags::REPORT_ALTERNATES
                                | KittyFlags::REPORT_ASSOCIATED,
                            option_as_alt: OptionAsAlt::Both,
                            ..KeyOptions::default()
                        },
                    );
                    assert_eq!(out, "\x1b[119;;8721u");
                }
            });
            suite.test("kitty: report associated with modifiers", || {
                let out = kitty(
                    KeyEvent {
                        key: Key::KeyJ,
                        mods: Mods::CTRL,
                        text: "j",
                        unshifted: char::from_u32(106),
                        ..KeyEvent::default()
                    },
                    KeyOptions {
                        kitty_flags: KittyFlags::DISAMBIGUATE
                            | KittyFlags::REPORT_ALL
                            | KittyFlags::REPORT_ALTERNATES
                            | KittyFlags::REPORT_ASSOCIATED,
                        ..KeyOptions::default()
                    },
                );
                assert_eq!(out, "\x1b[106;5u");
            });
            suite.test("kitty: report associated", || {
                let out = kitty(
                    KeyEvent {
                        key: Key::KeyJ,
                        mods: Mods::SHIFT,
                        text: "J",
                        unshifted: char::from_u32(106),
                        ..KeyEvent::default()
                    },
                    KeyOptions {
                        kitty_flags: KittyFlags::DISAMBIGUATE
                            | KittyFlags::REPORT_ALL
                            | KittyFlags::REPORT_ALTERNATES
                            | KittyFlags::REPORT_ASSOCIATED,
                        ..KeyOptions::default()
                    },
                );
                assert_eq!(out, "\x1b[106:74;2;74u");
            });
            suite.test("kitty: report associated on release", || {
                let out = kitty(
                    KeyEvent {
                        action: Action::Release,
                        key: Key::KeyJ,
                        mods: Mods::SHIFT,
                        text: "J",
                        unshifted: char::from_u32(106),
                        ..KeyEvent::default()
                    },
                    KeyOptions {
                        kitty_flags: KittyFlags::DISAMBIGUATE
                            | KittyFlags::REPORT_ALL
                            | KittyFlags::REPORT_ALTERNATES
                            | KittyFlags::REPORT_ASSOCIATED
                            | KittyFlags::REPORT_EVENTS,
                        ..KeyOptions::default()
                    },
                );
                assert_eq!(&out[1..], "[106:74;2:3u");
            });
            suite.test("kitty: alternates omit control characters", || {
                let out = kitty(
                    KeyEvent { key: Key::Delete, mods: Mods::empty(), text: "\u{7f}", ..KeyEvent::default() },
                    KeyOptions {
                        kitty_flags: KittyFlags::DISAMBIGUATE | KittyFlags::REPORT_ALTERNATES | KittyFlags::REPORT_ALL,
                        ..KeyOptions::default()
                    },
                );
                assert_eq!(out, "\x1b[3~");
            });
            suite.test("kitty: enter with utf8 (dead key state)", || {
                let out = kitty(
                    KeyEvent { key: Key::Enter, text: "A", unshifted: char::from_u32(0x0D), ..KeyEvent::default() },
                    KeyOptions {
                        kitty_flags: KittyFlags::DISAMBIGUATE | KittyFlags::REPORT_ALTERNATES | KittyFlags::REPORT_ALL,
                        ..KeyOptions::default()
                    },
                );
                assert_eq!(out, "A");
            });
            suite.test("kitty: keypad number", || {
                let out = kitty(
                    KeyEvent { key: Key::Numpad1, mods: Mods::empty(), text: "1", ..KeyEvent::default() },
                    KeyOptions {
                        kitty_flags: KittyFlags::DISAMBIGUATE
                            | KittyFlags::REPORT_EVENTS
                            | KittyFlags::REPORT_ALTERNATES
                            | KittyFlags::REPORT_ALL
                            | KittyFlags::REPORT_ASSOCIATED,
                        ..KeyOptions::default()
                    },
                );
                assert_eq!(&out[1..], "[57400;;49u");
            });
            suite.test("kitty: backspace with utf8 (dead key state)", || {
                let out = kitty(
                    KeyEvent { key: Key::Backspace, text: "A", unshifted: char::from_u32(0x0D), ..KeyEvent::default() },
                    KeyOptions {
                        kitty_flags: KittyFlags::DISAMBIGUATE
                            | KittyFlags::REPORT_EVENTS
                            | KittyFlags::REPORT_ALTERNATES
                            | KittyFlags::REPORT_ALL
                            | KittyFlags::REPORT_ASSOCIATED,
                        ..KeyOptions::default()
                    },
                );
                assert_eq!(out, "");
            });
            suite.test("legacy: backspace with utf8 (dead key state)", || {
                let out = legacy(
                    KeyEvent { key: Key::Backspace, text: "A", unshifted: char::from_u32(0x0D), ..KeyEvent::default() },
                    KeyOptions { ..KeyOptions::default() },
                );
                assert_eq!(out, "");
            });
            suite.test("kitty: backspace (DECBKM reset) (report_all: true)", || {
                let out = kitty(
                    KeyEvent { key: Key::Backspace, ..KeyEvent::default() },
                    KeyOptions {
                        kitty_flags: KittyFlags::DISAMBIGUATE
                            | KittyFlags::REPORT_EVENTS
                            | KittyFlags::REPORT_ALTERNATES
                            | KittyFlags::REPORT_ALL
                            | KittyFlags::REPORT_ASSOCIATED,
                        backarrow_key_mode: false,
                        ..KeyOptions::default()
                    },
                );
                assert_eq!(out, "\x1b[127u");
            });
            suite.test("kitty: backspace (DECBKM set) (report_all: true)", || {
                let out = kitty(
                    KeyEvent { key: Key::Backspace, ..KeyEvent::default() },
                    KeyOptions {
                        kitty_flags: KittyFlags::DISAMBIGUATE
                            | KittyFlags::REPORT_EVENTS
                            | KittyFlags::REPORT_ALTERNATES
                            | KittyFlags::REPORT_ALL
                            | KittyFlags::REPORT_ASSOCIATED,
                        backarrow_key_mode: true,
                        ..KeyOptions::default()
                    },
                );
                assert_eq!(out, "\x1b[127u");
            });
            suite.test("legacy: enter with utf8 (dead key state)", || {
                let out = legacy(
                    KeyEvent { key: Key::Enter, text: "A", unshifted: char::from_u32(0x0D), ..KeyEvent::default() },
                    KeyOptions { ..KeyOptions::default() },
                );
                assert_eq!(out, "A");
            });
            suite.test("legacy: esc with utf8 (dead key state)", || {
                let out = legacy(
                    KeyEvent { key: Key::Escape, text: "A", unshifted: char::from_u32(0x0D), ..KeyEvent::default() },
                    KeyOptions { ..KeyOptions::default() },
                );
                assert_eq!(out, "A");
            });
            suite.test("legacy: alt+escape with modify other state 2", || {
                {
                    let out = legacy(
                        KeyEvent { key: Key::Escape, mods: Mods::ALT, ..KeyEvent::default() },
                        KeyOptions { ..KeyOptions::default() },
                    );
                    assert_eq!(out, "\x1b\x1b");
                }
                {
                    let out = legacy(
                        KeyEvent { key: Key::Escape, mods: Mods::ALT, ..KeyEvent::default() },
                        KeyOptions { modify_other_keys_state_2: true, ..KeyOptions::default() },
                    );
                    assert_eq!(out, "\x1b[27;3;27~");
                }
            });
            suite.test("legacy: ctrl+shift+minus (underscore on US)", || {
                let out = legacy(
                    KeyEvent { key: Key::Minus, mods: Mods::CTRL | Mods::SHIFT, text: "_", ..KeyEvent::default() },
                    KeyOptions { ..KeyOptions::default() },
                );
                assert_eq!(out, "\x1F");
            });
            suite.test("legacy: ctrl+alt+c", || {
                let out = legacy(
                    KeyEvent { key: Key::KeyC, mods: Mods::CTRL | Mods::ALT, text: "c", ..KeyEvent::default() },
                    KeyOptions { ..KeyOptions::default() },
                );
                assert_eq!(out, "\x1b\x03");
            });
            suite.test("legacy: alt+c", || {
                let out = legacy(
                    KeyEvent { key: Key::KeyC, text: "c", mods: Mods::ALT, ..KeyEvent::default() },
                    KeyOptions { alt_esc_prefix: true, option_as_alt: OptionAsAlt::Both, ..KeyOptions::default() },
                );
                assert_eq!(out, "\x1Bc");
            });
            suite.test("legacy: alt+e only unshifted", || {
                let out = legacy(
                    KeyEvent { key: Key::KeyE, unshifted: Some('e'), mods: Mods::ALT, ..KeyEvent::default() },
                    KeyOptions { alt_esc_prefix: true, option_as_alt: OptionAsAlt::Both, ..KeyOptions::default() },
                );
                assert_eq!(out, "\x1Be");
            });
            suite.test("legacy: alt+unicode only unshifted", || {
                let out = legacy(
                    KeyEvent { key: Key::Unidentified, unshifted: Some('界'), mods: Mods::ALT, ..KeyEvent::default() },
                    KeyOptions { alt_esc_prefix: true, option_as_alt: OptionAsAlt::Both, ..KeyOptions::default() },
                );
                assert_eq!(out, "\x1B界");
            });
            suite.test("legacy: alt+unicode without unshifted", || {
                let out = legacy(
                    KeyEvent { key: Key::Unidentified, text: "😀", mods: Mods::ALT, ..KeyEvent::default() },
                    KeyOptions { alt_esc_prefix: true, option_as_alt: OptionAsAlt::Both, ..KeyOptions::default() },
                );
                assert_eq!(out, "\x1B😀");
            });
            suite.test("legacy: alt+x macos", || {
                if !cfg!(target_os = "macos") {
                    return;
                }
                let out = legacy(
                    KeyEvent {
                        key: Key::KeyC,
                        text: "≈",
                        unshifted: Some('c'),
                        mods: Mods::ALT,
                        ..KeyEvent::default()
                    },
                    KeyOptions { alt_esc_prefix: true, option_as_alt: OptionAsAlt::Both, ..KeyOptions::default() },
                );
                assert_eq!(out, "\x1Bc");
            });
            suite.test("legacy: shift+alt+. macos", || {
                if !cfg!(target_os = "macos") {
                    return;
                }
                let out = legacy(
                    KeyEvent {
                        key: Key::Period,
                        text: ">",
                        unshifted: Some('.'),
                        mods: Mods::ALT | Mods::SHIFT,
                        ..KeyEvent::default()
                    },
                    KeyOptions { alt_esc_prefix: true, option_as_alt: OptionAsAlt::Both, ..KeyOptions::default() },
                );
                assert_eq!(out, "\x1B>");
            });
            suite.test("legacy: alt+ф", || {
                let out = legacy(
                    KeyEvent { key: Key::KeyF, text: "ф", mods: Mods::ALT, ..KeyEvent::default() },
                    KeyOptions { alt_esc_prefix: true, option_as_alt: OptionAsAlt::Both, ..KeyOptions::default() },
                );
                assert_eq!(out, "\x1Bф");
            });
            suite.test("legacy: ctrl+c", || {
                let out = legacy(
                    KeyEvent { key: Key::KeyC, mods: Mods::CTRL, text: "c", ..KeyEvent::default() },
                    KeyOptions { ..KeyOptions::default() },
                );
                assert_eq!(out, "\x03");
            });
            suite.test("legacy: ctrl+space", || {
                let out = legacy(
                    KeyEvent { key: Key::Space, mods: Mods::CTRL, text: " ", ..KeyEvent::default() },
                    KeyOptions { ..KeyOptions::default() },
                );
                assert_eq!(out, "\x00");
            });
            suite.test("legacy: ctrl+shift+backspace", || {
                let out = legacy(
                    KeyEvent { key: Key::Backspace, mods: Mods::CTRL | Mods::SHIFT, ..KeyEvent::default() },
                    KeyOptions { ..KeyOptions::default() },
                );
                assert_eq!(out, "\x08");
            });
            suite.test("legacy: backspace (DECBKM reset)", || {
                let out = legacy(
                    KeyEvent { key: Key::Backspace, mods: Mods::empty(), ..KeyEvent::default() },
                    KeyOptions { backarrow_key_mode: false, ..KeyOptions::default() },
                );
                assert_eq!(out, "\x7f");
            });
            suite.test("legacy: backspace (DECBKM reset, with ctrl)", || {
                let out = legacy(
                    KeyEvent { key: Key::Backspace, mods: Mods::CTRL, ..KeyEvent::default() },
                    KeyOptions { backarrow_key_mode: false, ..KeyOptions::default() },
                );
                assert_eq!(out, "\x08");
            });
            suite.test("legacy: backspace (DECBKM set)", || {
                let out = legacy(
                    KeyEvent { key: Key::Backspace, mods: Mods::empty(), ..KeyEvent::default() },
                    KeyOptions { backarrow_key_mode: true, ..KeyOptions::default() },
                );
                assert_eq!(out, "\x08");
            });
            suite.test("legacy: backspace (DECBKM set, with ctrl)", || {
                let out = legacy(
                    KeyEvent { key: Key::Backspace, mods: Mods::CTRL, ..KeyEvent::default() },
                    KeyOptions { backarrow_key_mode: true, ..KeyOptions::default() },
                );
                assert_eq!(out, "\x7f");
            });
            suite.test("legacy: ctrl+shift+char with modify other state 2", || {
                let out = legacy(
                    KeyEvent { key: Key::KeyH, mods: Mods::CTRL | Mods::SHIFT, text: "H", ..KeyEvent::default() },
                    KeyOptions { modify_other_keys_state_2: true, ..KeyOptions::default() },
                );
                assert_eq!(out, "\x1b[27;6;72~");
            });
            suite.test("legacy: ctrl+char with modify other state 2", || {
                let out = legacy(
                    KeyEvent { key: Key::KeyP, mods: Mods::CTRL, text: "p", ..KeyEvent::default() },
                    KeyOptions { modify_other_keys_state_2: true, ..KeyOptions::default() },
                );
                assert_eq!(out, "\x1b[27;5;112~");
            });
            suite.test("legacy: ctrl+char without modify other state 2", || {
                let out = legacy(
                    KeyEvent { key: Key::KeyP, mods: Mods::CTRL, text: "p", ..KeyEvent::default() },
                    KeyOptions { ..KeyOptions::default() },
                );
                assert_eq!(out, "\x10");
            });
            suite.test("legacy: ctrl+shift+char with modify other state 2 and consumed mods", || {
                let out = legacy(
                    KeyEvent {
                        key: Key::KeyH,
                        mods: Mods::CTRL | Mods::SHIFT,
                        consumed_mods: Mods::SHIFT,
                        text: "H",
                        ..KeyEvent::default()
                    },
                    KeyOptions { modify_other_keys_state_2: true, ..KeyOptions::default() },
                );
                assert_eq!(out, "\x1b[27;6;72~");
            });
            suite.test("legacy: alt+digit with modify other state 2", || {
                let out = legacy(
                    KeyEvent {
                        key: Key::Digit8,
                        mods: Mods::ALT,
                        consumed_mods: Mods::empty(),
                        text: "8",
                        ..KeyEvent::default()
                    },
                    KeyOptions {
                        modify_other_keys_state_2: true,
                        option_as_alt: OptionAsAlt::Both,
                        ..KeyOptions::default()
                    },
                );
                assert_eq!(out, "\x1b[27;3;56~");
            });
            suite.test("legacy: ctrl maps i, m and [ to their C0 bytes", || {
                {
                    let out = legacy(
                        KeyEvent { key: Key::KeyI, mods: Mods::CTRL, text: "i", ..KeyEvent::default() },
                        KeyOptions { ..KeyOptions::default() },
                    );
                    assert_eq!(out, "\t");
                }
                {
                    let out = legacy(
                        KeyEvent { key: Key::KeyM, mods: Mods::CTRL, text: "m", ..KeyEvent::default() },
                        KeyOptions { ..KeyOptions::default() },
                    );
                    assert_eq!(out, "\r");
                }
                {
                    let out = legacy(
                        KeyEvent { key: Key::BracketLeft, mods: Mods::CTRL, text: "[", ..KeyEvent::default() },
                        KeyOptions { ..KeyOptions::default() },
                    );
                    assert_eq!(out, "\x1b");
                }
                {
                    let out = legacy(
                        KeyEvent {
                            key: Key::Digit2,
                            mods: Mods::CTRL | Mods::SHIFT,
                            text: "@",
                            unshifted: Some('2'),
                            ..KeyEvent::default()
                        },
                        KeyOptions { ..KeyOptions::default() },
                    );
                    assert_eq!(out, "\x1b[64;5u");
                }
            });
            suite.test("legacy: ctrl+shift+letter ascii", || {
                let out = legacy(
                    KeyEvent {
                        key: Key::KeyM,
                        mods: Mods::CTRL | Mods::SHIFT,
                        text: "M",
                        unshifted: Some('m'),
                        ..KeyEvent::default()
                    },
                    KeyOptions { ..KeyOptions::default() },
                );
                assert_eq!(out, "\x1b[109;6u");
            });
            suite.test("legacy: shift+function key should use all mods", || {
                let out = legacy(
                    KeyEvent {
                        key: Key::ArrowUp,
                        mods: Mods::SHIFT,
                        consumed_mods: Mods::SHIFT,
                        ..KeyEvent::default()
                    },
                    KeyOptions { ..KeyOptions::default() },
                );
                assert_eq!(out, "\x1b[1;2A");
            });
            suite.test("legacy: keypad enter", || {
                let out = legacy(
                    KeyEvent {
                        key: Key::NumpadEnter,
                        mods: Mods::empty(),
                        consumed_mods: Mods::empty(),
                        ..KeyEvent::default()
                    },
                    KeyOptions { ..KeyOptions::default() },
                );
                assert_eq!(out, "\r");
            });
            suite.test("legacy: keypad 1", || {
                let out = legacy(
                    KeyEvent {
                        key: Key::Numpad1,
                        mods: Mods::empty(),
                        consumed_mods: Mods::empty(),
                        text: "1",
                        ..KeyEvent::default()
                    },
                    KeyOptions { ..KeyOptions::default() },
                );
                assert_eq!(out, "1");
            });
            suite.test("legacy: keypad 1 with modify other state 2", || {
                {
                    let out = legacy(
                        KeyEvent { key: Key::Numpad1, mods: Mods::CTRL, text: "1", ..KeyEvent::default() },
                        KeyOptions { modify_other_keys_state_2: true, ..KeyOptions::default() },
                    );
                    assert_eq!(out, "1");
                }
                {
                    let out = legacy(
                        KeyEvent { key: Key::Numpad1, mods: Mods::CTRL, text: "1", ..KeyEvent::default() },
                        KeyOptions {
                            keypad_key_application: true,
                            modify_other_keys_state_2: true,
                            ..KeyOptions::default()
                        },
                    );
                    assert_eq!(out, "\x1bO5q");
                }
            });
            suite.test("legacy: keypad 1 with application keypad", || {
                let out = legacy(
                    KeyEvent {
                        key: Key::Numpad1,
                        mods: Mods::empty(),
                        consumed_mods: Mods::empty(),
                        text: "1",
                        ..KeyEvent::default()
                    },
                    KeyOptions { keypad_key_application: true, ..KeyOptions::default() },
                );
                assert_eq!(out, "\x1bOq");
            });
            suite.test("legacy: keypad 1 with application keypad and numlock", || {
                let out = legacy(
                    KeyEvent {
                        key: Key::Numpad1,
                        mods: Mods::NUM_LOCK,
                        consumed_mods: Mods::empty(),
                        text: "1",
                        ..KeyEvent::default()
                    },
                    KeyOptions { keypad_key_application: true, ..KeyOptions::default() },
                );
                assert_eq!(out, "\x1bOq");
            });
            suite.test("legacy: keypad 1 with application keypad and numlock ignore", || {
                let out = legacy(
                    KeyEvent {
                        key: Key::Numpad1,
                        mods: Mods::empty(),
                        consumed_mods: Mods::empty(),
                        text: "1",
                        ..KeyEvent::default()
                    },
                    KeyOptions {
                        keypad_key_application: true,
                        ignore_keypad_with_numlock: true,
                        ..KeyOptions::default()
                    },
                );
                assert_eq!(out, "1");
            });
            suite.test("legacy: f1", || {
                {
                    let out = legacy(
                        KeyEvent {
                            key: Key::F1,
                            mods: Mods::CTRL,
                            consumed_mods: Mods::empty(),
                            ..KeyEvent::default()
                        },
                        KeyOptions { ..KeyOptions::default() },
                    );
                    assert_eq!(out, "\x1b[1;5P");
                }
                {
                    let out = legacy(
                        KeyEvent {
                            key: Key::F2,
                            mods: Mods::CTRL,
                            consumed_mods: Mods::empty(),
                            ..KeyEvent::default()
                        },
                        KeyOptions { ..KeyOptions::default() },
                    );
                    assert_eq!(out, "\x1b[1;5Q");
                }
                {
                    let out = legacy(
                        KeyEvent {
                            key: Key::F3,
                            mods: Mods::CTRL,
                            consumed_mods: Mods::empty(),
                            ..KeyEvent::default()
                        },
                        KeyOptions { ..KeyOptions::default() },
                    );
                    assert_eq!(out, "\x1b[13;5~");
                }
                {
                    let out = legacy(
                        KeyEvent {
                            key: Key::F4,
                            mods: Mods::CTRL,
                            consumed_mods: Mods::empty(),
                            ..KeyEvent::default()
                        },
                        KeyOptions { ..KeyOptions::default() },
                    );
                    assert_eq!(out, "\x1b[1;5S");
                }
                {
                    let out = legacy(
                        KeyEvent {
                            key: Key::F5,
                            mods: Mods::CTRL,
                            consumed_mods: Mods::empty(),
                            ..KeyEvent::default()
                        },
                        KeyOptions { ..KeyOptions::default() },
                    );
                    assert_eq!(out, "\x1b[15;5~");
                }
            });
            suite.test("legacy: left_shift+tab", || {
                let out = legacy(
                    KeyEvent { key: Key::Tab, mods: Mods::SHIFT, ..KeyEvent::default() },
                    KeyOptions { ..KeyOptions::default() },
                );
                assert_eq!(out, "\x1b[Z");
            });
            suite.test("legacy: right_shift+tab", || {
                let out = legacy(
                    KeyEvent { key: Key::Tab, mods: Mods::SHIFT | Mods::SHIFT_RIGHT, ..KeyEvent::default() },
                    KeyOptions { ..KeyOptions::default() },
                );
                assert_eq!(out, "\x1b[Z");
            });
            suite.test("legacy: hu layout ctrl+ő sends proper codepoint", || {
                let out = legacy(
                    KeyEvent {
                        key: Key::BracketLeft,
                        mods: Mods::CTRL,
                        text: "ő",
                        unshifted: char::from_u32(337),
                        ..KeyEvent::default()
                    },
                    KeyOptions { ..KeyOptions::default() },
                );
                assert_eq!(&out[1..], "[337;5u");
            });
            suite.test("legacy: backspace with DEL utf8 (DECBKM reset)", || {
                let out = legacy(
                    KeyEvent {
                        key: Key::Backspace,
                        text: "\u{7f}",
                        unshifted: char::from_u32(0x08),
                        ..KeyEvent::default()
                    },
                    KeyOptions { backarrow_key_mode: false, ..KeyOptions::default() },
                );
                assert_eq!(out, "\x7F");
            });
            suite.test("legacy: backspace with DEL utf8 (DECBKM set)", || {
                let out = legacy(
                    KeyEvent {
                        key: Key::Backspace,
                        text: "\u{7f}",
                        unshifted: char::from_u32(0x08),
                        ..KeyEvent::default()
                    },
                    KeyOptions { backarrow_key_mode: true, ..KeyOptions::default() },
                );
                assert_eq!(out, "\x08");
            });
            suite.test("kitty: text fallback on release", || {
                for all in [KittyFlags::empty(), KittyFlags::REPORT_ALL] {
                    let flags = KittyFlags::DISAMBIGUATE
                        | KittyFlags::REPORT_EVENTS
                        | KittyFlags::REPORT_ALTERNATES
                        | KittyFlags::REPORT_ASSOCIATED
                        | all;
                    let out = kitty(
                        KeyEvent {
                            action: Action::Release,
                            key: Key::Unidentified,
                            mods: Mods::SHIFT,
                            text: "!",
                            ..KeyEvent::default()
                        },
                        KeyOptions { kitty_flags: flags, ..KeyOptions::default() },
                    );
                    assert_eq!(out, "");
                }
            });
            suite.test("kitty: associated text drops control characters", || {
                let flags = KittyFlags::DISAMBIGUATE | KittyFlags::REPORT_ALL | KittyFlags::REPORT_ASSOCIATED;
                let event = KeyEvent {
                    key: Key::KeyA,
                    mods: Mods::SHIFT,
                    text: "A\n",
                    unshifted: Some('a'),
                    ..KeyEvent::default()
                };
                assert_eq!(kitty(event, KeyOptions { kitty_flags: flags, ..KeyOptions::default() }), "\x1b[97;2;65u");
                let event = KeyEvent { text: "\n", ..event };
                assert_eq!(kitty(event, KeyOptions { kitty_flags: flags, ..KeyOptions::default() }), "\x1b[97;2u");
            });
            suite.test("legacy: alt+unicode", || {
                for (text, c) in [("é", 'é'), ("ő", 'ő'), ("界", '界'), ("😀", '😀')] {
                    let out = legacy(
                        KeyEvent {
                            key: Key::Unidentified,
                            text,
                            unshifted: Some(c),
                            mods: Mods::ALT,
                            ..KeyEvent::default()
                        },
                        KeyOptions { alt_esc_prefix: true, option_as_alt: OptionAsAlt::Both, ..KeyOptions::default() },
                    );
                    assert_eq!(out, format!("\x1b{text}"));
                }
            });
            suite.test("legacy: ctrl+alt+shift+backspace", || {
                let event =
                    KeyEvent { key: Key::Backspace, mods: Mods::CTRL | Mods::ALT | Mods::SHIFT, ..KeyEvent::default() };
                assert_eq!(legacy(event, KeyOptions::default()), "\x1b\x08");
                assert_eq!(
                    legacy(event, KeyOptions { modify_other_keys_state_2: true, ..KeyOptions::default() }),
                    "\x1b[27;8;127~"
                );
            });
            suite.test("legacy: alt+digit with modify other state 2 and macos-option-as-alt = false", || {
                if !cfg!(target_os = "macos") {
                    return;
                }
                let out = legacy(
                    KeyEvent {
                        key: Key::Digit8,
                        mods: Mods::ALT,
                        consumed_mods: Mods::ALT,
                        text: "[",
                        ..KeyEvent::default()
                    },
                    KeyOptions {
                        modify_other_keys_state_2: true,
                        option_as_alt: OptionAsAlt::Neither,
                        ..KeyOptions::default()
                    },
                );
                assert_eq!(out, "[");
            });
            for (key, code) in [
                (Key::F13, 25),
                (Key::F14, 26),
                (Key::F15, 28),
                (Key::F16, 29),
                (Key::F17, 31),
                (Key::F18, 32),
                (Key::F19, 33),
                (Key::F20, 34),
                (Key::F21, 42),
                (Key::F22, 43),
                (Key::F23, 44),
                (Key::F24, 45),
                (Key::F25, 46),
                (Key::Help, 28),
                (Key::ContextMenu, 29),
            ] {
                suite.test(format!("legacy: f13 through f25, help and context menu/{key:?}"), move || {
                    assert_eq!(
                        legacy(KeyEvent { key, ..KeyEvent::default() }, KeyOptions::default()),
                        format!("\x1b[{code}~")
                    );
                    let ctrl = KeyEvent { key, mods: Mods::CTRL, ..KeyEvent::default() };
                    assert_eq!(
                        legacy(ctrl, KeyOptions { modify_other_keys_state_2: true, ..KeyOptions::default() }),
                        format!("\x1b[{code};5~")
                    );
                });
            }
            suite.test("legacy: super-only on macOS with text", || {
                if !cfg!(target_os = "macos") {
                    return;
                }
                assert_eq!(
                    legacy(
                        KeyEvent { key: Key::KeyB, text: "b", mods: Mods::SUPER, ..KeyEvent::default() },
                        KeyOptions::default()
                    ),
                    ""
                );
            });
            suite.test("legacy: super and other mods on macOS with text", || {
                if !cfg!(target_os = "macos") {
                    return;
                }
                assert_eq!(
                    legacy(
                        KeyEvent { key: Key::KeyB, text: "B", mods: Mods::SUPER | Mods::SHIFT, ..KeyEvent::default() },
                        KeyOptions::default()
                    ),
                    ""
                );
            });
            for (name, key, text, unshifted, mods, expected) in [
                ("normal ctrl c", Key::Unidentified, "c", 'c', Mods::CTRL, "\x03"),
                ("normal ctrl c, right control", Key::Unidentified, "c", 'c', Mods::CTRL | Mods::CTRL_RIGHT, "\x03"),
                ("alt should be allowed", Key::Unidentified, "c", 'c', Mods::ALT | Mods::CTRL, "\x1b\x03"),
                ("no ctrl does nothing", Key::Unidentified, "c", 'c', Mods::empty(), "c"),
                ("shifted non-character", Key::Unidentified, "_", '-', Mods::CTRL | Mods::SHIFT, "\x1f"),
                ("caps ascii letter", Key::Unidentified, "C", 'c', Mods::CTRL | Mods::CAPS_LOCK, "\x03"),
                ("shift does not generate ctrl seq", Key::Unidentified, "C", 'c', Mods::SHIFT, "C"),
                (
                    "shift ctrl does not generate ctrl seq",
                    Key::Unidentified,
                    "C",
                    'c',
                    Mods::SHIFT | Mods::CTRL,
                    "\x1b[99;6u",
                ),
                ("russian ctrl c", Key::KeyC, "с", 'с', Mods::CTRL, "\x03"),
                ("russian shifted ctrl c", Key::KeyC, "с", 'с', Mods::CTRL | Mods::SHIFT, "\x1b[1089;6u"),
                ("russian alt ctrl c", Key::KeyC, "с", 'с', Mods::CTRL | Mods::ALT, "\x1b\x03"),
                ("right ctrl c", Key::KeyC, "с", 'c', Mods::CTRL | Mods::CTRL_RIGHT, "\x03"),
            ] {
                suite.test(format!("ctrlseq: {name}"), move || {
                    let event = KeyEvent { key, text, unshifted: Some(unshifted), mods, ..KeyEvent::default() };
                    assert_eq!(legacy(event, KeyOptions::default()), expected);
                });
            }
            for &(name, key, mods, text, action, flags, expected) in ROWS {
                suite.test(format!("kitty-table/{name}"), move || {
                    let mut t = T::new(80, 24);
                    t.feed(format!("\x1b[={flags}u"));
                    let options = KeyOptions { option_as_alt: OptionAsAlt::Both, ..KeyOptions::from_terminal(&t.term) };
                    let shifted = !text.is_empty()
                        && text.chars().all(|c| !c.is_control())
                        && key.codepoint().is_some_and(|c| !text.starts_with(c));
                    let event = KeyEvent {
                        action,
                        key,
                        mods,
                        consumed_mods: if shifted { mods & Mods::SHIFT } else { Mods::empty() },
                        text,
                        unshifted: key.codepoint(),
                        ..KeyEvent::default()
                    };
                    let mut out = Vec::new();
                    encode_key(&event, options, &mut out);
                    let number = name.split(' ').next().unwrap();
                    let expected = SPEC.iter().find(|(row, _)| *row == number).map_or(expected, |(_, bytes)| bytes);
                    assert_eq!(String::from_utf8_lossy(&out), expected, "{action:?}");
                });
            }
        });

        suite.area("mouse", |suite| {
            use MouseAction::{Motion, Press, Release};
            use MouseButton::{Left, Middle, Right};
            suite.test("shouldReport: none mode never reports", || {
                for action in [Press, Release, Motion] {
                    assert!(!reported(mouse(action, Some(Left), 0.0, 0.0), MouseTracking::Off));
                }
            });
            suite.test("shouldReport: x10 reports only left/middle/right press", || {
                for button in [Left, Middle, Right] {
                    assert!(reported(mouse(Press, Some(button), 0.0, 0.0), MouseTracking::X10));
                }
                assert!(!reported(mouse(Release, Some(Left), 0.0, 0.0), MouseTracking::X10));
                assert!(!reported(mouse(Motion, Some(Left), 0.0, 0.0), MouseTracking::X10));
                assert!(!reported(mouse(Press, Some(MouseButton::Four), 0.0, 0.0), MouseTracking::X10));
                assert!(!reported(mouse(Press, None, 0.0, 0.0), MouseTracking::X10));
            });
            suite.test("shouldReport: normal reports press and release but not motion", || {
                assert!(reported(mouse(Press, Some(Left), 0.0, 0.0), MouseTracking::Click));
                assert!(reported(mouse(Release, Some(Left), 0.0, 0.0), MouseTracking::Click));
                assert!(!reported(mouse(Motion, Some(Left), 0.0, 0.0), MouseTracking::Click));
            });
            suite.test("shouldReport: button mode requires a button", || {
                for action in [Press, Release, Motion] {
                    assert!(reported(mouse(action, Some(Left), 0.0, 0.0), MouseTracking::Drag));
                    assert!(!reported(mouse(action, None, 0.0, 0.0), MouseTracking::Drag));
                }
            });
            suite.test("shouldReport: any mode reports everything", || {
                for action in [Press, Release, Motion] {
                    assert!(reported(mouse(action, Some(Left), 0.0, 0.0), MouseTracking::Motion));
                }
                assert!(reported(mouse(Motion, None, 0.0, 0.0), MouseTracking::Motion));
            });
            suite.test("x10 press left", || {
                let event =
                    MouseEvent { mods: Mods::SHIFT | Mods::ALT | Mods::CTRL, ..mouse(Press, Some(Left), 0.0, 0.0) };
                assert_eq!(report(event, options(MouseTracking::X10, MouseEncoding::X10)), b"\x1b[M\x20\x21\x21");
            });
            suite.test("x10 ignores release", || {
                assert_eq!(
                    report(mouse(Release, Some(Left), 0.0, 0.0), options(MouseTracking::X10, MouseEncoding::X10)),
                    b""
                );
            });
            suite.test("normal ignores motion", || {
                assert_eq!(
                    report(mouse(Motion, Some(Left), 0.0, 0.0), options(MouseTracking::Click, MouseEncoding::Sgr)),
                    b""
                );
            });
            suite.test("button mode requires button", || {
                assert_eq!(
                    report(mouse(Motion, None, 0.0, 0.0), options(MouseTracking::Drag, MouseEncoding::Sgr)),
                    b""
                );
            });
            suite.test("sgr release keeps button identity", || {
                assert_eq!(
                    report(mouse(Release, Some(Right), 4.0, 5.0), options(MouseTracking::Motion, MouseEncoding::Sgr)),
                    b"\x1b[<2;5;6m"
                );
            });
            suite.test("sgr motion with no button", || {
                assert_eq!(
                    report(mouse(Motion, None, 1.0, 2.0), options(MouseTracking::Motion, MouseEncoding::Sgr)),
                    b"\x1b[<35;2;3M"
                );
            });
            suite.test("urxvt with modifiers", || {
                let event =
                    MouseEvent { mods: Mods::SHIFT | Mods::ALT | Mods::CTRL, ..mouse(Press, Some(Left), 2.0, 3.0) };
                assert_eq!(report(event, options(MouseTracking::Motion, MouseEncoding::Urxvt)), b"\x1b[60;3;4M");
            });
            suite.test("utf8 encodes large coordinates", || {
                let out =
                    report(mouse(Press, Some(Left), 300.0, 400.0), options(MouseTracking::Motion, MouseEncoding::Utf8));
                assert_eq!(out, "\x1b[M\u{20}\u{14d}\u{1b1}".as_bytes());
            });
            suite.test("utf8 encodes extended mouse buttons", || {
                let out = report(
                    mouse(Press, Some(MouseButton::Eight), 2.0, 3.0),
                    options(MouseTracking::Motion, MouseEncoding::Utf8),
                );
                assert_eq!(out, "\x1b[M\u{a0}#$".as_bytes());
            });
            suite.test("x10 coordinate limit", || {
                assert_eq!(
                    report(mouse(Press, Some(Left), 223.0, 0.0), options(MouseTracking::X10, MouseEncoding::X10)),
                    b""
                );
            });
            for (button, code) in
                [(MouseButton::Four, 64), (MouseButton::Five, 65), (MouseButton::Six, 66), (MouseButton::Seven, 67)]
            {
                suite.test(format!("sgr wheel button mappings/{button:?}"), move || {
                    let out = report(
                        mouse(Press, Some(button), 0.0, 0.0),
                        options(MouseTracking::Motion, MouseEncoding::Sgr),
                    );
                    assert_eq!(out, format!("\x1b[<{code};1;1M").as_bytes());
                });
            }
            suite.test("urxvt release uses legacy button 3 encoding", || {
                assert_eq!(
                    report(mouse(Release, Some(Right), 2.0, 3.0), options(MouseTracking::Motion, MouseEncoding::Urxvt)),
                    b"\x1b[35;3;4M"
                );
            });
            suite.test("unsupported button is ignored", || {
                assert_eq!(
                    report(
                        mouse(Press, Some(MouseButton::Ten), 1.0, 1.0),
                        options(MouseTracking::Motion, MouseEncoding::Sgr)
                    ),
                    b""
                );
            });
            suite.test("sgr pixels uses terminal-space cursor coordinates", || {
                assert_eq!(
                    report(
                        mouse(Press, Some(Left), 10.0, 20.0),
                        options(MouseTracking::Motion, MouseEncoding::SgrPixels)
                    ),
                    b"\x1b[<0;10;20M"
                );
            });
            suite.test("sgr pixels release keeps button identity", || {
                assert_eq!(
                    report(
                        mouse(Release, Some(Right), 10.0, 20.0),
                        options(MouseTracking::Motion, MouseEncoding::SgrPixels)
                    ),
                    b"\x1b[<2;10;20m"
                );
            });
            suite.test("position exactly at viewport boundary is encoded in final cell", || {
                let size =
                    SurfaceSize { width: 10, height: 10, cell_width: 2, cell_height: 2, ..SurfaceSize::default() };
                let options = MouseOptions { size, ..options(MouseTracking::Motion, MouseEncoding::Sgr) };
                assert_eq!(report(mouse(Press, Some(Left), 10.0, 10.0), options), b"\x1b[<0;5;5M");
            });
            suite.test("outside viewport motion with no pressed button is ignored", || {
                assert_eq!(
                    report(mouse(Motion, Some(Left), -1.0, -1.0), options(MouseTracking::Motion, MouseEncoding::Sgr)),
                    b""
                );
            });
            suite.test("outside viewport motion with pressed button is reported", || {
                let options =
                    MouseOptions { any_button_pressed: true, ..options(MouseTracking::Motion, MouseEncoding::Sgr) };
                assert_eq!(report(mouse(Motion, Some(Left), -1.0, -1.0), options), b"\x1b[<32;1;1M");
            });
            suite.test("motion is deduped by last cell except sgr pixels", || {
                let mut reporter = MouseReporter::default();
                let event = mouse(Motion, Some(Left), 5.0, 6.0);
                let mut out = Vec::new();
                reporter.encode(&event, options(MouseTracking::Motion, MouseEncoding::Sgr), &mut out);
                assert!(!out.is_empty());
                out.clear();
                reporter.encode(&event, options(MouseTracking::Motion, MouseEncoding::Sgr), &mut out);
                assert!(out.is_empty());
                reporter.encode(&event, options(MouseTracking::Motion, MouseEncoding::SgrPixels), &mut out);
                assert!(!out.is_empty());
            });
        });

        suite.area("paste", |suite| {
            suite.test("isSafe", || {
                for text in ["hello", "hello\tworld"] {
                    assert!(paste_is_safe(text, false));
                }
                for text in
                    ["hello\n", "hello\nworld", "he\x1b[201~llo", "hello\r", "hello\rworld", "hello\r\nworld", "\r"]
                {
                    assert!(!paste_is_safe(text, false));
                }
            });
            suite.test("isSafeWith", || {
                for text in ["hello", "hello\nworld", "hello\rworld", "hello\r\nworld"] {
                    assert!(paste_is_safe(text, true));
                }
                for text in ["he\x1b[201~llo", "hello\n\x1b[201~"] {
                    assert!(!paste_is_safe(text, true));
                }
            });
            for (name, text, bracketed, expected) in [
                ("encodeWriter bracketed", "hel\x1blo\nworld", true, "\x1b[200~hel lo\nworld\x1b[201~"),
                ("encodeWriter unbracketed", "hel\x00lo\r\nworld", false, "hel lo\r\rworld"),
                ("encodeWriter empty bracketed", "", true, "\x1b[200~\x1b[201~"),
                ("encodeWriter empty unbracketed", "", false, ""),
                (
                    "encodeWriter chunks",
                    "line one\nline\x1btwo\nline three\n",
                    true,
                    "\x1b[200~line one\nline two\nline three\n\x1b[201~",
                ),
                ("encode bracketed", "hello", true, "\x1b[200~hello\x1b[201~"),
                ("encode unbracketed no newlines", "hello", false, "hello"),
                ("encode unbracketed newlines", "hello\nworld", false, "hello\rworld"),
                ("encode unbracketed windows-stye newline", "hello\r\nworld", false, "hello\r\rworld"),
                (
                    "encode strip unsafe bytes mutable bracketed",
                    "hel\x1blo\x00world",
                    true,
                    "\x1b[200~hel lo world\x1b[201~",
                ),
                ("encode strip unsafe bytes mutable unbracketed", "hel\x03lo", false, "hel lo"),
                ("encode strip multiple unsafe bytes", "\x00\x08\x7f", true, "\x1b[200~   \x1b[201~"),
                ("keeps tab and non-ASCII", "a\tb界\u{85}", false, "a\tb界\u{85}"),
                (
                    "strips every line discipline control",
                    "\x00\x03\x04\x05\x08\x0f\x11\x12\x13\x15\x16\x17\x1a\x1b\x1c\x7f",
                    false,
                    "                ",
                ),
                (
                    "keeps other controls",
                    "\x01\x02\x06\x07\x0b\x0c\x0e\x10\x14\x18\x19\x1d\x1e\x1f",
                    false,
                    "\x01\x02\x06\x07\x0b\x0c\x0e\x10\x14\x18\x19\x1d\x1e\x1f",
                ),
            ] {
                suite.test(name, move || assert_eq!(paste(text, bracketed), expected));
            }
        });

        suite.area("modes", |suite| {
            for (k, expected) in [
                (Key::ArrowUp, "\x1b[A"),
                (Key::ArrowDown, "\x1b[B"),
                (Key::ArrowRight, "\x1b[C"),
                (Key::ArrowLeft, "\x1b[D"),
                (Key::Enter, "\r"),
                (Key::NumpadEnter, "\r"),
                (Key::Tab, "\t"),
                (Key::Escape, "\x1b"),
                (Key::Backspace, "\x7f"),
                (Key::Insert, "\x1b[2~"),
                (Key::Delete, "\x1b[3~"),
                (Key::Home, "\x1b[H"),
                (Key::End, "\x1b[F"),
                (Key::PageUp, "\x1b[5~"),
                (Key::PageDown, "\x1b[6~"),
                (Key::F1, "\x1bOP"),
                (Key::F3, "\x1bOR"),
                (Key::F5, "\x1b[15~"),
                (Key::F12, "\x1b[24~"),
            ] {
                suite.test(format!("default/{k:?}"), move || {
                    assert_eq!(press("", key(k, Mods::empty(), "")), expected);
                    let release = KeyEvent { action: Action::Release, ..key(k, Mods::empty(), "") };
                    assert_eq!(press("", release), "");
                });
            }
            for (name, setup, event, expected) in [
                ("application-cursor", "\x1b[?1h", key(Key::ArrowUp, Mods::empty(), ""), "\x1bOA"),
                ("application-cursor-home", "\x1b[?1h", key(Key::Home, Mods::empty(), ""), "\x1bOH"),
                ("application-cursor-modified", "\x1b[?1h", key(Key::ArrowUp, Mods::CTRL, ""), "\x1b[1;5A"),
                ("linefeed-enter", "\x1b[20h", key(Key::Enter, Mods::empty(), "\r"), "\r\n"),
                ("linefeed-numpad-enter", "\x1b[20h", key(Key::NumpadEnter, Mods::empty(), "\r"), "\r\n"),
                ("linefeed-reset", "\x1b[20h\x1b[20l", key(Key::Enter, Mods::empty(), "\r"), "\r"),
                ("linefeed-kitty", "\x1b[20h\x1b[>1u", key(Key::Enter, Mods::empty(), "\r"), "\r"),
                ("vt52-up", "\x1b[?2l", key(Key::ArrowUp, Mods::empty(), ""), "\x1bA"),
                ("vt52-left", "\x1b[?2l", key(Key::ArrowLeft, Mods::empty(), ""), "\x1bD"),
                ("vt52-application-cursor", "\x1b[?1h\x1b[?2l", key(Key::ArrowDown, Mods::empty(), ""), "\x1bB"),
                ("vt52-pf1", "\x1b[?2l", key(Key::F1, Mods::empty(), ""), "\x1bP"),
                ("vt52-pf4", "\x1b[?2l", key(Key::F4, Mods::empty(), ""), "\x1bS"),
                ("vt52-back-tab", "\x1b[?2l", key(Key::Tab, Mods::SHIFT, ""), "\t"),
                ("vt52-keypad", "\x1b[?1035l\x1b=\x1b[?2l", key(Key::Numpad1, Mods::empty(), "1"), "\x1b?q"),
                ("vt52-keypad-enter", "\x1b[?1035l\x1b[?2l\x1b=", key(Key::NumpadEnter, Mods::empty(), "\r"), "\x1b?M"),
                ("vt52-exit", "\x1b[?2l\x1b<", key(Key::ArrowUp, Mods::empty(), ""), "\x1b[A"),
                ("keyboard-locked", "\x1b[2h", key(Key::KeyA, Mods::empty(), "a"), ""),
                ("keyboard-locked-function", "\x1b[2h", key(Key::ArrowUp, Mods::empty(), ""), ""),
                ("keyboard-unlocked", "\x1b[2h\x1b[2l", key(Key::KeyA, Mods::empty(), "a"), "a"),
                ("keyboard-unlocked-by-full-reset", "\x1b[2h\x1bc", key(Key::KeyA, Mods::empty(), "a"), "a"),
                ("backarrow-reset", "\x1b[?67l", key(Key::Backspace, Mods::empty(), ""), "\x7f"),
                ("backarrow-set", "\x1b[?67h", key(Key::Backspace, Mods::empty(), ""), "\x08"),
                ("backarrow-set-ctrl", "\x1b[?67h", key(Key::Backspace, Mods::CTRL, ""), "\x7f"),
                ("backarrow-set-shift", "\x1b[?67h", key(Key::Backspace, Mods::SHIFT, ""), "\x7f"),
                ("backarrow-set-alt", "\x1b[?67h", key(Key::Backspace, Mods::ALT, ""), "\x1b\x7f"),
                ("backarrow-set-kitty", "\x1b[?67h\x1b[=1u", key(Key::Backspace, Mods::empty(), ""), "\x7f"),
                ("backarrow-kept-by-soft-reset", "\x1b[?67h\x1b[!p", key(Key::Backspace, Mods::empty(), ""), "\x08"),
                ("backarrow-cleared-by-full-reset", "\x1b[?67h\x1bc", key(Key::Backspace, Mods::empty(), ""), "\x7f"),
                ("keypad-default-ignores-deckpam", "\x1b=", key(Key::Numpad1, Mods::empty(), "1"), "1"),
                ("keypad-numeric", "\x1b>\x1b[?1035l", key(Key::Numpad1, Mods::empty(), "1"), "1"),
                ("keypad-application-decnkm", "\x1b[?66h\x1b[?1035l", key(Key::Numpad1, Mods::empty(), "1"), "\x1bOq"),
                ("keypad-application-0", "\x1b=\x1b[?1035l", key(Key::Numpad0, Mods::empty(), "0"), "\x1bOp"),
                ("keypad-application-9", "\x1b=\x1b[?1035l", key(Key::Numpad9, Mods::empty(), "9"), "\x1bOy"),
                (
                    "keypad-application-decimal",
                    "\x1b=\x1b[?1035l",
                    key(Key::NumpadDecimal, Mods::empty(), "."),
                    "\x1bOn",
                ),
                ("keypad-application-divide", "\x1b=\x1b[?1035l", key(Key::NumpadDivide, Mods::empty(), "/"), "\x1bOo"),
                (
                    "keypad-application-multiply",
                    "\x1b=\x1b[?1035l",
                    key(Key::NumpadMultiply, Mods::empty(), "*"),
                    "\x1bOj",
                ),
                (
                    "keypad-application-subtract",
                    "\x1b=\x1b[?1035l",
                    key(Key::NumpadSubtract, Mods::empty(), "-"),
                    "\x1bOm",
                ),
                ("keypad-application-add", "\x1b=\x1b[?1035l", key(Key::NumpadAdd, Mods::empty(), "+"), "\x1bOk"),
                ("keypad-application-enter", "\x1b=\x1b[?1035l", key(Key::NumpadEnter, Mods::empty(), "\r"), "\x1bOM"),
                ("keypad-application-ctrl", "\x1b=\x1b[?1035l", key(Key::Numpad1, Mods::CTRL, "1"), "\x1bO5q"),
                ("keypad-application-kitty", "\x1b=\x1b[?1035l\x1b[=1u", key(Key::Numpad1, Mods::empty(), "1"), "1"),
                (
                    "keypad-full-reset-restores-1035",
                    "\x1b[?1035l\x1bc\x1b=",
                    key(Key::Numpad1, Mods::empty(), "1"),
                    "1",
                ),
                ("alt-esc-prefix-default", "", key(Key::KeyB, Mods::ALT, "b"), "\x1bb"),
                ("alt-esc-prefix-reset", "\x1b[?1036l", key(Key::KeyB, Mods::ALT, "b"), "b"),
                ("alt-esc-prefix-full-reset", "\x1b[?1036l\x1bc", key(Key::KeyB, Mods::ALT, "b"), "\x1bb"),
                ("modify-other-keys-1", "\x1b[>4;1m", key(Key::KeyC, Mods::CTRL, "c"), "\x03"),
                ("modify-other-keys-2", "\x1b[>4;2m", key(Key::KeyC, Mods::CTRL, "c"), "\x1b[27;5;99~"),
                ("modify-other-keys-2-shift-tab", "\x1b[>4;2m", key(Key::Tab, Mods::SHIFT, ""), "\x1b[27;2;9~"),
                ("kitty-disambiguate", "\x1b[>1u", key(Key::KeyA, Mods::CTRL, "a"), "\x1b[97;5u"),
                ("kitty-popped", "\x1b[>1u\x1b[<u", key(Key::Escape, Mods::empty(), ""), "\x1b"),
                ("kitty-alternate-screen", "\x1b[>1u\x1b[?1049h", key(Key::KeyA, Mods::CTRL, "a"), "\x01"),
            ] {
                suite.test(name, move || assert_eq!(press(setup, event), expected));
            }
            suite.test("focus", || {
                let mut out = Vec::new();
                encode_focus(true, &mut out);
                encode_focus(false, &mut out);
                assert_eq!(out, b"\x1b[I\x1b[O");
            });
            for (name, setup, tracking, encoding) in [
                ("off", "", MouseTracking::Off, MouseEncoding::X10),
                ("x10", "\x1b[?9h", MouseTracking::X10, MouseEncoding::X10),
                ("normal-sgr", "\x1b[?1000h\x1b[?1006h", MouseTracking::Click, MouseEncoding::Sgr),
                ("button-utf8", "\x1b[?1002h\x1b[?1005h", MouseTracking::Drag, MouseEncoding::Utf8),
                ("any-pixels", "\x1b[?1003h\x1b[?1016h", MouseTracking::Motion, MouseEncoding::SgrPixels),
                ("x10-replaced", "\x1b[?9h\x1b[?1000h", MouseTracking::Click, MouseEncoding::X10),
                ("x10-reset", "\x1b[?9h\x1b[?9l", MouseTracking::Off, MouseEncoding::X10),
                (
                    "later-encoding-wins",
                    "\x1b[?1000h\x1b[?1006h\x1b[?1015h",
                    MouseTracking::Click,
                    MouseEncoding::Urxvt,
                ),
                ("reset-other-keeps", "\x1b[?1000h\x1b[?1006h\x1b[?1015l", MouseTracking::Click, MouseEncoding::Sgr),
            ] {
                suite.test(format!("mouse/{name}"), move || {
                    let mut t = T::new(80, 24);
                    t.feed(setup);
                    let options = MouseOptions::from_terminal(&t.term, size());
                    assert_eq!((options.tracking, options.encoding), (tracking, encoding));
                });
            }
            suite.test("mouse/x10-mode-report", || {
                let mut t = T::new(80, 24);
                t.feed("\x1b[?9$p\x1b[?9h\x1b[?9$p");
                assert_eq!(t.replies(), "\x1b[?9;2$y\x1b[?9;1$y");
            });
            suite.test("key-encoding-flags-stack", || {
                let mut s = K::new();
                let flags = |s: &mut K, expected: u8| assert_eq!(s.query("\x1b[?u"), format!("\x1b[?{expected}u"));
                flags(&mut s, 0);
                s.feed("\x1b[=9u");
                flags(&mut s, 9);
                s.feed("\x1b[=3;2u");
                flags(&mut s, 11);
                s.feed("\x1b[=6;3u");
                flags(&mut s, 9);
                s.reset();
                flags(&mut s, 0);
                s.feed("\x1b[>3u");
                flags(&mut s, 3);
                s.feed("\x1b[=15u");
                flags(&mut s, 15);
                s.feed("\x1b[>2u");
                flags(&mut s, 2);
                s.feed("\x1b[<u");
                flags(&mut s, 15);
                for _ in 0..10 {
                    s.feed("\x1b[<u");
                    flags(&mut s, 0);
                }
                s.reset();
                for i in 1..16 {
                    s.feed(format!("\x1b[>{i}u"));
                }
                flags(&mut s, 15);
                s.feed("\x1b[<u");
                flags(&mut s, 14);
                s.feed("\x1b[<u");
                flags(&mut s, 13);
            });
        });

        suite.area("gesture", |suite| {
            suite.test("drag selection logic", || {
                for (click, drag, start, end) in [
                    ((3.0, 3), (3.9, 3), (3, 3), (3, 3)),
                    ((3.0, 3), (5.9, 3), (3, 3), (5, 3)),
                    ((3.0, 3), (5.0, 3), (3, 3), (4, 3)),
                    ((3.9, 3), (5.9, 3), (4, 3), (5, 3)),
                    ((3.9, 3), (5.0, 3), (4, 3), (4, 3)),
                    ((3.9, 3), (3.0, 3), (3, 3), (3, 3)),
                    ((5.9, 3), (3.0, 3), (5, 3), (3, 3)),
                    ((5.9, 3), (3.9, 3), (5, 3), (4, 3)),
                    ((5.0, 3), (3.0, 3), (4, 3), (3, 3)),
                    ((5.0, 3), (3.9, 3), (4, 3), (4, 3)),
                    ((9.9, 2), (0.0, 4), (0, 3), (9, 3)),
                    ((0.0, 4), (9.9, 2), (9, 3), (0, 3)),
                    ((3.0, 3), (3.6, 3), (3, 3), (3, 3)),
                    ((3.6, 3), (3.0, 3), (3, 3), (3, 3)),
                ] {
                    let t = T::new(10, 5);
                    assert_eq!(drag_cells(click, drag, false), selected(&t, start, end), "{click:?} -> {drag:?}");
                }
                for (click, drag) in [
                    ((3.0, 3), (3.1, 3)),
                    ((3.8, 3), (3.9, 3)),
                    ((3.9, 3), (4.0, 3)),
                    ((3.1, 3), (3.0, 3)),
                    ((3.9, 3), (3.8, 3)),
                    ((4.0, 3), (3.9, 3)),
                    ((3.0, 3), (3.5, 3)),
                    ((3.5, 3), (3.0, 3)),
                ] {
                    assert_eq!(drag_cells(click, drag, false), None, "{click:?} -> {drag:?}");
                }
            });
            suite.test("rectangle drag selection logic", || {
                for (click, drag, start, end) in [
                    ((3.0, 2), (3.9, 4), (3, 2), (3, 4)),
                    ((3.0, 2), (5.9, 4), (3, 2), (5, 4)),
                    ((3.0, 2), (5.0, 4), (3, 2), (4, 4)),
                    ((3.9, 2), (5.9, 4), (4, 2), (5, 4)),
                    ((3.9, 2), (5.0, 4), (4, 2), (4, 4)),
                    ((3.9, 2), (3.0, 4), (3, 2), (3, 4)),
                    ((5.9, 2), (3.0, 4), (5, 2), (3, 4)),
                    ((5.9, 2), (3.9, 4), (5, 2), (4, 4)),
                    ((5.0, 2), (3.0, 4), (4, 2), (3, 4)),
                    ((5.0, 2), (3.9, 4), (4, 2), (4, 4)),
                    ((9.9, 2), (0.0, 4), (9, 2), (0, 4)),
                    ((0.0, 4), (9.9, 2), (0, 4), (9, 2)),
                ] {
                    let t = T::new(10, 5);
                    let expected = selected(&t, start, end).map(|s| GestureSelection { rectangle: true, ..s });
                    assert_eq!(drag_cells(click, drag, true), expected, "{click:?} -> {drag:?}");
                }
                for (click, drag) in [
                    ((3.0, 2), (3.1, 4)),
                    ((3.8, 2), (3.9, 4)),
                    ((3.9, 2), (4.0, 4)),
                    ((3.1, 2), (3.0, 4)),
                    ((3.9, 2), (3.8, 4)),
                    ((4.0, 2), (3.9, 4)),
                ] {
                    assert_eq!(drag_cells(click, drag, true), None, "{click:?} -> {drag:?}");
                }
            });
            suite.test("a resize that changes the columns ends the gesture", || {
                let mut t = gesture_terminal(20, 5, "alpha beta gamma delta");
                let mut gesture = SelectionGesture::default();
                gesture.press(&t.term, &press_at(&t, 15, 0, Some(Instant::now())));
                assert!(gesture.drag(&t.term, &drag_at(&t, 17, 0, 175.0, 5.0)).is_some());
                t.resize(10, 5);
                assert_eq!(gesture.drag(&t.term, &drag_at(&t, 2, 1, 25.0, 15.0)), None);
                assert_eq!(gesture.autoscroll(&t.term), retty_input::Autoscroll::None);
                assert_eq!(gesture.click_count(), 0);
            });
            suite.test("press records initial click", || {
                let t = T::new(5, 5);
                let mut gesture = SelectionGesture::default();
                assert_eq!(gesture.press(&t.term, &press_at(&t, 1, 2, Some(Instant::now()))), None);
                assert_eq!((gesture.click_count(), gesture.dragged()), (1, false));
            });
            suite.test("press returns standard click selections", || {
                let t = gesture_terminal(20, 5, "alpha beta\r\none two");
                let mut gesture = SelectionGesture::default();
                let event = press_at(&t, 1, 0, Some(Instant::now()));
                assert_eq!(gesture.press(&t.term, &event), None);
                assert_eq!(gesture.press(&t.term, &event), selected(&t, (0, 0), (4, 0)));
                assert_eq!(gesture.press(&t.term, &event), selected(&t, (0, 0), (9, 0)));
            });
            suite.test("double click selects a link", || {
                let t = gesture_terminal(40, 5, "see https://example.com/a now");
                let mut gesture = SelectionGesture::default();
                let event = press_at(&t, 12, 0, Some(Instant::now()));
                gesture.press(&t.term, &event);
                assert_eq!(gesture.press(&t.term, &event), selected(&t, (4, 0), (24, 0)));
            });
            suite.test("press behaviors choose press and drag behavior", || {
                let t = gesture_terminal(20, 5, "alpha beta\r\none two\r\nthree four");
                let mut gesture = SelectionGesture::default();
                let event = Press {
                    behaviors: [Behavior::Cell, Behavior::Line, Behavior::Word],
                    ..press_at(&t, 1, 0, Some(Instant::now()))
                };
                gesture.press(&t.term, &event);
                assert_eq!(gesture.behavior(), Behavior::Cell);
                assert_eq!(gesture.press(&t.term, &event), selected(&t, (0, 0), (9, 0)));
                assert_eq!(gesture.behavior(), Behavior::Line);
                assert_eq!(gesture.drag(&t.term, &drag_at(&t, 2, 2, 20.0, 50.0)), selected(&t, (0, 0), (9, 2)));
            });
            suite.test("output behavior selects and drags semantic output", || {
                let t = gesture_terminal(
                    10,
                    6,
                    "\x1b]133;C\x07out1\r\n\x1b]133;A\x07$ \x1b]133;B\x07cmd\r\n\x1b]133;C\x07out2",
                );
                let mut gesture = SelectionGesture::default();
                let event = Press {
                    behaviors: [Behavior::Output, Behavior::Word, Behavior::Line],
                    ..press_at(&t, 1, 0, Some(Instant::now()))
                };
                assert_eq!(gesture.press(&t.term, &event), selected(&t, (0, 0), (3, 0)));
                assert_eq!(gesture.behavior(), Behavior::Output);
                assert_eq!(gesture.drag(&t.term, &drag_at(&t, 1, 2, 10.0, 50.0)), selected(&t, (0, 0), (3, 2)));
            });
            suite.test("drag returns selection and records autoscroll", || {
                let t = T::new(5, 5);
                let mut gesture = SelectionGesture::default();
                gesture.press(&t.term, &Press { x: 10.0, ..press_at(&t, 1, 1, Some(Instant::now())) });
                assert_eq!(gesture.drag(&t.term, &drag_at(&t, 3, 1, 39.0, 50.0)), selected(&t, (1, 1), (3, 1)));
                assert_eq!(gesture.autoscroll(&t.term), Autoscroll::None);
                assert!(gesture.dragged());
                gesture.drag(&t.term, &drag_at(&t, 3, 1, 39.0, 1.0));
                assert_eq!(gesture.autoscroll(&t.term), Autoscroll::Up);
                gesture.drag(&t.term, &drag_at(&t, 3, 1, 39.0, 100.0));
                assert_eq!(gesture.autoscroll(&t.term), Autoscroll::Down);
            });
            suite.test("drag clamps unrepresentable positions", || {
                let t = T::new(5, 5);
                let mut gesture = SelectionGesture::default();
                gesture.press(&t.term, &Press { x: 10.0, ..press_at(&t, 1, 1, Some(Instant::now())) });
                assert_eq!(
                    gesture.drag(&t.term, &drag_at(&t, 1, 1, f64::INFINITY, 50.0)),
                    selected(&t, (1, 1), (1, 1))
                );
                assert_eq!(gesture.drag(&t.term, &drag_at(&t, 1, 1, f64::NAN, 50.0)), None);
            });
            suite.test("drag saturates overflowing geometry", || {
                let t = T::new(5, 5);
                let mut gesture = SelectionGesture::default();
                gesture.press(&t.term, &press_at(&t, 1, 1, Some(Instant::now())));
                let mut drag = drag_at(&t, 1, 1, 10.0, 50.0);
                drag.geometry.columns = u32::MAX;
                drag.geometry.cell_width = u32::MAX;
                assert_eq!(gesture.drag(&t.term, &drag), None);
            });
            suite.test("drag rejects empty geometry", || {
                let t = T::new(5, 5);
                let mut gesture = SelectionGesture::default();
                gesture.press(&t.term, &press_at(&t, 1, 1, Some(Instant::now())));
                let mut drag = drag_at(&t, 1, 1, 10.0, 50.0);
                drag.geometry.columns = 0;
                drag.geometry.cell_width = 0;
                assert_eq!(gesture.drag(&t.term, &drag), None);
            });
            suite.test("release clears autoscroll and records drag", || {
                let t = T::new(5, 5);
                let mut gesture = SelectionGesture::default();
                gesture.press(&t.term, &press_at(&t, 1, 1, Some(Instant::now())));
                gesture.drag(&t.term, &drag_at(&t, 1, 1, 10.0, 1.0));
                assert_eq!(gesture.autoscroll(&t.term), Autoscroll::Up);
                assert!(!gesture.dragged());
                gesture.release(&t.term, Some(t.point(2, 1)));
                assert_eq!(gesture.autoscroll(&t.term), Autoscroll::None);
                assert!(gesture.dragged());
            });
            suite.test("release in the pressed cell is a click", || {
                let t = T::new(5, 5);
                let mut gesture = SelectionGesture::default();
                gesture.press(&t.term, &press_at(&t, 1, 1, Some(Instant::now())));
                gesture.release(&t.term, Some(t.point(1, 1)));
                assert!(!gesture.dragged());
                gesture.press(&t.term, &press_at(&t, 1, 1, None));
                gesture.release(&t.term, None);
                assert!(gesture.dragged());
            });
            suite.test("release with invalidated click records drag", || {
                let mut t = T::new(5, 5);
                let mut gesture = SelectionGesture::default();
                gesture.press(&t.term, &press_at(&t, 1, 1, Some(Instant::now())));
                t.feed("\x1b[?1049h");
                gesture.release(&t.term, Some(t.point(1, 1)));
                assert!(gesture.dragged());
                assert_eq!(gesture.autoscroll(&t.term), Autoscroll::None);
            });
            suite.test("same-cell threshold selection records drag", || {
                let t = T::new(5, 5);
                let mut gesture = SelectionGesture::default();
                gesture.press(&t.term, &Press { x: 10.0, ..press_at(&t, 1, 1, Some(Instant::now())) });
                assert!(!gesture.dragged());
                assert_eq!(gesture.drag(&t.term, &drag_at(&t, 1, 1, 19.0, 50.0)), selected(&t, (1, 1), (1, 1)));
                assert!(gesture.dragged());
            });
            suite.test("drag without press returns null", || {
                let t = T::new(5, 5);
                let mut gesture = SelectionGesture::default();
                assert_eq!(gesture.drag(&t.term, &drag_at(&t, 1, 1, 10.0, 50.0)), None);
                assert_eq!(gesture.autoscroll(&t.term), Autoscroll::None);
            });
            suite.test("drag autoscroll edge boundaries", || {
                let t = T::new(5, 5);
                let mut gesture = SelectionGesture::default();
                gesture.press(&t.term, &Press { x: 10.0, ..press_at(&t, 1, 1, Some(Instant::now())) });
                for (y, expected) in
                    [(1.0, Autoscroll::Up), (1.1, Autoscroll::None), (99.0, Autoscroll::None), (99.1, Autoscroll::Down)]
                {
                    gesture.drag(&t.term, &drag_at(&t, 2, 1, 20.0, y));
                    assert_eq!(gesture.autoscroll(&t.term), expected, "{y}");
                }
            });
            suite.test("autoscroll continues the drag on the row scrolled in", || {
                let t = gesture_terminal(5, 3, "1111\r\n2222\r\n3333\r\n4444\r\n5555");
                let mut gesture = SelectionGesture::default();
                gesture.press(&t.term, &Press { x: 10.0, ..press_at(&t, 1, 0, Some(Instant::now())) });
                gesture.drag(&t.term, &drag_at(&t, 3, 2, 39.0, 100.0));
                assert_eq!(gesture.autoscroll(&t.term), Autoscroll::Down);
                let below = Drag {
                    point: retty_terminal::Point::new(t.point(3, 2).row + 1, 3),
                    ..drag_at(&t, 3, 2, 39.0, 100.0)
                };
                assert_eq!(
                    gesture.drag(&t.term, &below),
                    Some(GestureSelection { start: t.point(1, 0), end: below.point, rectangle: false })
                );
                assert_eq!(gesture.autoscroll(&t.term), Autoscroll::Down);
            });
            suite.test("autoscroll stops with invalidated click", || {
                let mut t = T::new(5, 5);
                let mut gesture = SelectionGesture::default();
                gesture.press(&t.term, &Press { x: 10.0, ..press_at(&t, 1, 1, Some(Instant::now())) });
                gesture.drag(&t.term, &drag_at(&t, 2, 1, 20.0, 1.0));
                t.feed("\x1b[?1049h");
                assert_eq!(gesture.autoscroll(&t.term), Autoscroll::None);
                assert_eq!(gesture.click_count(), 0);
            });
            suite.test("autoscroll stops when the anchor leaves history", || {
                let mut t = T::new(5, 2);
                t.set_history(1);
                let mut gesture = SelectionGesture::default();
                gesture.press(&t.term, &press_at(&t, 1, 0, Some(Instant::now())));
                gesture.drag(&t.term, &drag_at(&t, 2, 1, 20.0, 100.0));
                t.feed("\r\n\r\n\r\n\r\n");
                assert_eq!(gesture.autoscroll(&t.term), Autoscroll::None);
                assert_eq!(gesture.click_count(), 0);
            });
            suite.test("deep press selects word and consumes drag", || {
                let t = gesture_terminal(20, 5, "alpha beta");
                let mut gesture = SelectionGesture::default();
                gesture.press(&t.term, &press_at(&t, 1, 0, Some(Instant::now())));
                gesture.drag(&t.term, &drag_at(&t, 1, 0, 10.0, 1.0));
                assert_eq!(gesture.autoscroll(&t.term), Autoscroll::Up);
                assert_eq!(gesture.deep_press(&t.term), selected(&t, (0, 0), (4, 0)));
                assert_eq!(gesture.click_count(), 0);
                assert!(gesture.dragged());
                assert_eq!(gesture.autoscroll(&t.term), Autoscroll::None);
                assert_eq!(gesture.drag(&t.term, &drag_at(&t, 7, 0, 70.0, 50.0)), None);
                gesture.release(&t.term, Some(t.point(7, 0)));
                assert!(gesture.dragged());
            });
            suite.test("drag with invalidated click returns null", || {
                let mut t = T::new(5, 5);
                let mut gesture = SelectionGesture::default();
                gesture.press(&t.term, &Press { x: 10.0, ..press_at(&t, 1, 1, Some(Instant::now())) });
                gesture.drag(&t.term, &drag_at(&t, 2, 1, 20.0, 1.0));
                t.feed("\x1b[?1049h");
                assert_eq!(gesture.drag(&t.term, &drag_at(&t, 2, 1, 20.0, 50.0)), None);
            });
            for (name, text, press, drag, start, end) in [
                ("double-click drag selects by word", "alpha beta gamma", 1, 7, (0, 0), (9, 0)),
                ("double-click drag selects by word backwards", "alpha beta gamma", 7, 1, (0, 0), (9, 0)),
                ("double-click drag on empty cell selects nearest word", "alpha beta", 1, 15, (0, 0), (9, 0)),
            ] {
                suite.test(name, move || {
                    let t = gesture_terminal(20, 5, text);
                    let mut gesture = SelectionGesture::default();
                    let time = Some(Instant::now());
                    gesture.press(&t.term, &press_at(&t, press, 0, time));
                    gesture.press(&t.term, &press_at(&t, press, 0, time));
                    assert_eq!(
                        gesture.drag(&t.term, &drag_at(&t, drag, 0, drag as f64 * 10.0, 50.0)),
                        selected(&t, start, end)
                    );
                });
            }
            for (name, text, press, drag, end) in [
                ("triple-click drag selects by line", "alpha beta\r\none two\r\nthree four", (1, 0), (2, 2), (9, 2)),
                (
                    "triple-click drag selects by line backwards",
                    "alpha beta\r\none two\r\nthree four",
                    (2, 2),
                    (1, 0),
                    (9, 2),
                ),
                ("triple-click drag extends selection through blank line", "alpha beta", (1, 0), (2, 1), (19, 1)),
            ] {
                suite.test(name, move || {
                    let t = gesture_terminal(20, 5, text);
                    let mut gesture = SelectionGesture::default();
                    let time = Some(Instant::now());
                    for _ in 0..3 {
                        gesture.press(&t.term, &press_at(&t, press.0, press.1, time));
                    }
                    let drag = drag_at(&t, drag.0, drag.1, drag.0 as f64 * 10.0, 50.0);
                    assert_eq!(gesture.drag(&t.term, &drag), selected(&t, (0, 0), end));
                });
            }
            suite.test("repeat increments click count", || {
                let t = T::new(5, 5);
                let mut gesture = SelectionGesture::default();
                let time = Some(Instant::now());
                gesture.press(&t.term, &press_at(&t, 1, 1, time));
                gesture.press(&t.term, &press_at(&t, 1, 1, time));
                assert_eq!(gesture.click_count(), 2);
            });
            suite.test("repeat clamps at triple click", || {
                let t = T::new(5, 5);
                let mut gesture = SelectionGesture::default();
                let time = Some(Instant::now());
                for _ in 0..4 {
                    gesture.press(&t.term, &press_at(&t, 1, 1, time));
                }
                assert_eq!(gesture.click_count(), 3);
            });
            suite.test("null initial time stays single click", || {
                let t = T::new(5, 5);
                let mut gesture = SelectionGesture::default();
                gesture.press(&t.term, &press_at(&t, 1, 1, None));
                gesture.press(&t.term, &press_at(&t, 1, 1, Some(Instant::now())));
                assert_eq!(gesture.click_count(), 1);
                gesture.press(&t.term, &press_at(&t, 1, 1, Some(Instant::now())));
                assert_eq!(gesture.click_count(), 2);
            });
            suite.test("null repeat time stays single click", || {
                let t = T::new(5, 5);
                let mut gesture = SelectionGesture::default();
                gesture.press(&t.term, &press_at(&t, 1, 1, Some(Instant::now())));
                gesture.press(&t.term, &press_at(&t, 1, 1, None));
                assert_eq!(gesture.click_count(), 1);
                gesture.press(&t.term, &press_at(&t, 1, 1, Some(Instant::now())));
                assert_eq!(gesture.click_count(), 1);
            });
            suite.test("distant press resets click count", || {
                let t = T::new(5, 5);
                let mut gesture = SelectionGesture::default();
                let time = Some(Instant::now());
                gesture.press(&t.term, &press_at(&t, 1, 1, time));
                gesture.press(&t.term, &press_at(&t, 4, 1, time));
                assert_eq!(gesture.click_count(), 1);
                gesture.press(&t.term, &press_at(&t, 4, 1, time));
                assert_eq!(gesture.click_count(), 2);
            });
            suite.test("press distance is measured in pixels", || {
                for (offsets, count) in [
                    (vec![(0.0, 0.0), (4.0, 0.0)], 1),
                    (vec![(0.0, 0.0), (0.9, 0.0)], 2),
                    (vec![(0.0, 0.0), (1.1, 0.0)], 1),
                    (vec![(0.0, 0.0), (0.6, 0.6)], 2),
                    (vec![(0.0, 0.0), (0.8, 0.8)], 1),
                    (vec![(4.0, 0.0), (4.0, 0.0), (0.0, 0.0)], 1),
                ] {
                    let t = gesture_terminal(10, 5, "abc def");
                    let mut gesture = SelectionGesture::default();
                    let time = Some(Instant::now());
                    for &(dx, dy) in &offsets {
                        let press = Press {
                            x: 15.0 + dx * 10.0,
                            y: 10.0 + dy * 10.0,
                            max_distance: 10.0,
                            ..press_at(&t, 1, 0, time)
                        };
                        gesture.press(&t.term, &press);
                    }
                    assert_eq!(gesture.click_count(), count, "{offsets:?}");
                }
            });
            suite.test("expired repeat resets click count", || {
                let t = T::new(5, 5);
                let mut gesture = SelectionGesture::default();
                let time = Instant::now();
                let event = Press { repeat_interval: Duration::from_millis(500), ..press_at(&t, 1, 1, Some(time)) };
                gesture.press(&t.term, &event);
                gesture.press(&t.term, &Press { time: Some(time + Duration::from_millis(500)), ..event });
                assert_eq!(gesture.click_count(), 2);
                gesture.press(&t.term, &Press { time: Some(time + Duration::from_millis(1001)), ..event });
                assert_eq!(gesture.click_count(), 1);
            });
            suite.test("backwards repeat time resets click count", || {
                let t = T::new(5, 5);
                let mut gesture = SelectionGesture::default();
                let now = Instant::now();
                let (earlier, later) = (now + Duration::from_secs(1), now + Duration::from_secs(2));
                gesture.press(&t.term, &press_at(&t, 1, 1, Some(later)));
                gesture.press(&t.term, &press_at(&t, 1, 1, Some(earlier)));
                assert_eq!(gesture.click_count(), 1);
                gesture.press(&t.term, &press_at(&t, 1, 1, Some(later)));
                assert_eq!(gesture.click_count(), 2);
            });
            suite.test("screen switch resets click count", || {
                let mut t = T::new(5, 5);
                let mut gesture = SelectionGesture::default();
                let time = Some(Instant::now());
                gesture.press(&t.term, &press_at(&t, 1, 1, time));
                t.feed("\x1b[?1049h");
                gesture.press(&t.term, &press_at(&t, 1, 1, time));
                assert_eq!(gesture.click_count(), 1);
                gesture.press(&t.term, &press_at(&t, 1, 1, time));
                assert_eq!(gesture.click_count(), 2);
                t.feed("\x1b[?1049l");
                gesture.press(&t.term, &press_at(&t, 1, 1, time));
                assert_eq!(gesture.click_count(), 1);
            });
            suite.test("reset ends the click sequence", || {
                let t = T::new(5, 5);
                let mut gesture = SelectionGesture::default();
                let time = Some(Instant::now());
                gesture.press(&t.term, &press_at(&t, 1, 1, time));
                gesture.reset();
                assert_eq!(gesture.click_count(), 0);
                assert_eq!(gesture.drag(&t.term, &drag_at(&t, 3, 1, 39.0, 50.0)), None);
                gesture.press(&t.term, &press_at(&t, 1, 1, time));
                assert_eq!(gesture.click_count(), 1);
            });
        });
    });
}

/// Rows of the key table whose bytes follow the protocol text instead: keypad
/// digits produce text, so `disambiguate` alone sends them as text, and
/// `report alternates` only changes keys already sent as escape codes.
const SPEC: &[(&str, &str)] = &[("555", "0"), ("569", "A")];
