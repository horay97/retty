#![no_main]

use libfuzzer_sys::fuzz_target;
use retty_tests::term::T;

fuzz_target!(|data: &[u8]| {
    let [op, x, y, body @ ..] = data else { return };
    let body = &body[..body.len().min(4096)];
    let mut t = T::new(12, 4);
    t.feed("\x1b[31mab界\x1b[0m\r\n\x1b]8;;u\x07link\x1b]8;;\x07\r\n👩‍💻\r\n");
    let mut saved = t.term.snapshot(100);
    let pos = usize::from(u16::from_le_bytes([*x, if *op < 128 { 0 } else { *y }])) % saved.len();
    match op % 5 {
        0 => saved.truncate(pos),
        1 => {
            for (a, b) in saved[pos..].iter_mut().zip(body) {
                *a ^= b;
            }
        }
        2 => {
            saved.truncate(5);
            saved.extend(body);
        }
        3 => saved = body.to_vec(),
        _ => {
            t.feed(body);
            saved = t.term.snapshot(100);
        }
    }
    let mut target = T::new(usize::from(x % 64) + 1, usize::from(y % 16) + 1);
    target.feed("keep\r\n");
    let before = target.term.snapshot(100);
    let text = target.contents();
    if target.term.restore(&saved).is_err() {
        assert_eq!(target.term.snapshot(100), before);
        assert_eq!(target.contents(), text);
    } else {
        target.feed("\x1b[0mcontinued\r\n");
        target.resize(1 + usize::from(y % 36), 4);
        let canonical = target.term.snapshot(100);
        T::new(10, 4).term.restore(&canonical).unwrap();
    }
});
