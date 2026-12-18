#![no_main]

use libfuzzer_sys::fuzz_target;
use retty_tests::{
    encode::{base64, png},
    term::T,
};

fuzz_target!(|data: &[u8]| {
    let mut t = T::new(24, 8);
    t.term.set_cell_pixels(8, 16);
    let mut jobs = vec![];
    let image = base64(&png(4, 4, [80, 90, 120, 255]));
    for &b in data.iter().take(160) {
        let id = 1 + b / 64;
        let size = 1 + b / 16;
        match b % 13 {
            0 | 1 => {
                t.apc(format!("a=T,t=d,f=32,s=1,v=1,i={id},C=1;{}", base64(&[b, 100, 150, 255])));
            }
            2 => {
                t.apc(format!("a=p,i={id},p={size},c={size},r=1"));
            }
            3 => {
                t.apc(format!("a=d,d=I,i={id}"));
                assert!(
                    t.placements().iter().all(|p| p.source != retty_terminal::Source::Kitty || p.id != u32::from(id))
                );
            }
            4 => t.feed(format!("\x1b]1337;File=inline=1;doNotMoveCursor=1;width={size};height=1:{image}\x07")),
            5 => {
                if let Some(job) = t.term.next_decode_job() {
                    jobs.push(job);
                }
            }
            6 => {
                if !jobs.is_empty() {
                    let job = jobs.swap_remove(usize::from(size) % jobs.len());
                    let result = if b & 128 == 0 { job.decode() } else { None };
                    t.term.finish_decode(job.id(), result);
                }
            }
            7 => t.feed(if b & 128 == 0 { "\x1b[?1049h" } else { "\x1b[?1049l" }),
            8 => t.resize(usize::from(size), usize::from(id)),
            9 => t.term.set_cell_pixels(u32::from(size), u32::from(id)),
            10 => t.feed("\x1b[2J\x1b[3J"),
            11 => t.feed("\x1bPq#1;2;100;0;0!8~\x1b\\"),
            _ => t.feed("\n\n\n\x1bM"),
        }
        for p in t.placements() {
            let (w, h) = p.size(t.term.cell_pixels());
            assert!(w.is_finite() && h.is_finite());
            assert_eq!(p.image.data().len(), p.image.width() as usize * p.image.height() as usize * 4);
        }
    }
    while let Some(job) = t.term.next_decode_job() {
        jobs.push(job);
    }
    for job in jobs.into_iter().rev() {
        t.term.finish_decode(job.id(), job.decode());
    }
    assert!(t.placements().iter().all(|p| !p.is_pending()));
});
