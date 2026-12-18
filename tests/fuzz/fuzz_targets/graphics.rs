#![no_main]

use libfuzzer_sys::fuzz_target;
use retty_tests::encode::base64;
use retty_tests::term::T;

fn terminal() -> T {
    let mut t = T::new(40, 8);
    t.set_history(16);
    t.term.set_cell_pixels(8, 16);
    t
}

fn sixel(bytes: &[u8]) {
    let mut t = terminal();
    t.feed([b"\x1bPq".as_slice(), bytes, b"\x1b\\"].concat());
    for p in t.placements() {
        assert!((1..=16384).contains(&p.image.width()) && (1..=16384).contains(&p.image.height()));
        assert_eq!(p.image.data().len(), p.image.width() as usize * p.image.height() as usize * 4);
    }
    let body: Vec<u8> = bytes.iter().copied().filter(|b| (0x20..0x7f).contains(b)).collect();
    let mut t = terminal();
    t.feed([b"\x1bPq".as_slice(), &body, b"\x18"].concat());
    assert!(t.placements().is_empty());
    t.feed([b"\x1bPq".as_slice(), &body, b"\x1b\\"].concat());
    assert!(t.placements().len() <= 1);
}

fn chunked_kitty(control: u8, bytes: &[u8]) {
    let width = bytes.len() / 4;
    if width == 0 {
        return;
    }
    let pixels = &bytes[..width * 4];
    let keys = format!("a=T,t=d,i=1,p=1,C=1,f=32,s={width},v=1");
    let mut whole = terminal();
    whole.feed(format!("\x1b_G{keys};{}\x1b\\", base64(pixels)));
    let mut fragmented = terminal();
    let parts: Vec<&[u8]> = pixels.chunks(1 + usize::from(control >> 2)).collect();
    for (index, part) in parts.iter().enumerate() {
        let more = index + 1 < parts.len();
        let prefix = if index == 0 { format!("{keys},") } else { String::new() };
        fragmented.feed(format!("\x1b_G{prefix}m={};{}\x1b\\", u8::from(more), base64(part)));
        assert!(!more || fragmented.placements().is_empty());
    }
    assert_eq!(whole.term.take_replies(), fragmented.term.take_replies());
    assert_eq!(whole.term.take_events(), fragmented.term.take_events());
    assert_eq!(whole.placements().len(), 1);
    assert_eq!(fragmented.placements().len(), 1);
    assert_eq!(whole.placements()[0].image.data(), fragmented.placements()[0].image.data());
    fragmented.apc("a=d,d=I,i=1");
    assert!(fragmented.placements().is_empty());
}

fn commands(bytes: &[u8]) {
    let mut t = terminal();
    let (params, payload) = match bytes.iter().position(|&b| b == b';') {
        Some(split) => (&bytes[..split], &bytes[split + 1..]),
        None => (bytes, [].as_slice()),
    };
    t.feed([b"\x1b_G".as_slice(), params, b",t=d;", payload, b"\x1b\\"].concat());
    t.apc("a=p,i=1,c=2,r=2");
    t.feed([b"\x1b]1337;File=".as_slice(), bytes, b"\x07"].concat());
    while let Some(job) = t.term.next_decode_job() {
        let image = job.decode();
        t.term.finish_decode(job.id(), image);
    }
    t.feed("\x1b[2;6r\x1b[3;1H\x1b[L\x1b[M\x1bM\x1b[6;1H\n\x1b[r\x1b[8;1H\n\n\n");
    t.resize(23, 5);
    t.term.set_cell_pixels(5, 9);
    t.feed("\x1b[?1049h\x1b[?1049l\x1b[2J");
    t.apc("a=d,d=A");
}

fuzz_target!(|data: &[u8]| {
    let Some((&control, bytes)) = data.split_first() else { return };
    if bytes.len() > 4096 {
        return;
    }
    match control % 3 {
        0 => sixel(bytes),
        1 => chunked_kitty(control, bytes),
        _ => commands(bytes),
    }
});
