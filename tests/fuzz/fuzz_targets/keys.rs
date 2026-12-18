#![no_main]

use libfuzzer_sys::fuzz_target;
use retty_model::{Action, Chord, Direction, Key, Mode, Outcome, PREFIX_TIMEOUT, Prefix};
use std::time::{Duration, Instant};

const ACTIONS: [Action; 6] =
    [Action::NewTab, Action::SplitRight, Action::ClosePane, Action::ResizeMode, Action::Find, Action::ZoomIn];
const DIRECTIONS: [Direction; 4] = [Direction::Left, Direction::Right, Direction::Up, Direction::Down];

fuzz_target!(|data: &[u8]| {
    let Some((&split, data)) = data.split_first() else { return };
    let (text, presses) = data.split_at(usize::from(split).min(data.len()));
    let text = String::from_utf8_lossy(text);
    for line in text.lines() {
        if let Ok(chord) = line.parse::<Chord>() {
            let shown = chord.to_string();
            assert_eq!(shown.parse::<Chord>(), Ok(chord), "{line:?} shown as {shown:?}");
        }
    }

    let mut chars = text.chars().filter(|c| !c.is_control());
    let Some(prefix_key) = chars.next() else { return };
    let bindings: Vec<(char, Action)> = chars.take(8).zip(ACTIONS.iter().copied().cycle()).collect();
    let mut prefix = Prefix::new(prefix_key, bindings.clone());
    let start = Instant::now();
    let mut now = start;
    for pair in presses.chunks_exact(2).take(64) {
        let (kind, value) = (pair[0], pair[1]);
        now += Duration::from_millis(u64::from(kind >> 3) * 100);
        if kind & 7 == 7 {
            prefix.begin_resize();
            continue;
        }
        let key = match kind & 7 {
            0 => Key::Char(prefix_key),
            1 => Key::Char(char::from(b'0' + value % 10)),
            2 => Key::Char(bindings.get(usize::from(value) % bindings.len().max(1)).map_or('x', |b| b.0)),
            3 => Key::Char(char::from(value)),
            4 => Key::Arrow(DIRECTIONS[usize::from(value % 4)]),
            5 => Key::Modifier,
            _ => Key::Other,
        };
        let before = prefix.mode(now);
        let outcome = prefix.press(key, now);
        let after = prefix.mode(now);
        match outcome {
            Outcome::Run(Action::ResizeMode) => panic!("resize mode ran as an action"),
            Outcome::SelectTab(index) => assert!(index < 9 && before == Mode::Waiting),
            Outcome::Pass => assert!(before == Mode::Normal && key != Key::Char(prefix_key)),
            _ => {}
        }
        if before == Mode::Normal {
            assert_eq!(after == Mode::Waiting, key == Key::Char(prefix_key));
        }
        assert_eq!(prefix.deadline().is_some(), after == Mode::Waiting);
        if after == Mode::Waiting {
            assert_eq!(prefix.mode(prefix.deadline().unwrap()), Mode::Normal);
            assert!(prefix.deadline().unwrap() <= now + PREFIX_TIMEOUT);
        }
    }
});
