#![no_main]

use libfuzzer_sys::fuzz_target;
use retty_tests::trace::Trace;

fuzz_target!(|data: &[u8]| {
    let Some((&cut, bytes)) = data.split_first() else { return };
    let split = usize::from(cut) * bytes.len() / 255;
    let trace = || if cut & 7 == 1 { Trace::vt52() } else { Trace::default() };
    let mut whole = trace();
    let mut fragmented = trace();
    whole.feed(bytes);
    fragmented.feed(&bytes[..split]);
    for part in bytes[split..].chunks(1 + usize::from(cut % 17)) {
        fragmented.feed(part);
    }
    assert_eq!(whole.events, fragmented.events);
    let tail = b"\x80\x80\x80m\x1b\\\x18\x1b[0mX";
    assert_eq!(whole.feed(tail).events, fragmented.feed(tail).events);
});
