#![no_main]

use libfuzzer_sys::fuzz_target;
use retty_terminal::{Clipboard, ClipboardData, ClipboardPolicy, Event, KittyClipboard, Terminator};
use retty_tests::{encode::base64, term::T};

#[derive(Default)]
struct Board([ClipboardData; 2]);
impl Clipboard for Board {
    fn read(&mut self, primary: bool) -> ClipboardData {
        self.0[usize::from(primary)].clone()
    }
    fn write(&mut self, primary: bool, data: ClipboardData) {
        self.0[usize::from(primary)] = data;
    }
}

fuzz_target!(|data: &[u8]| {
    let Some((&op, bytes)) = data.split_first() else { return };
    let bytes = &bytes[..bytes.len().min(8192)];
    let mut t = T::new(16, 3);
    let payload = base64(bytes);
    let osc = format!("\x1b]52;c;{payload}\x07");
    for part in osc.as_bytes().chunks(1 + usize::from(op % 64)) {
        t.feed(part);
    }
    if !bytes.is_empty() {
        assert!(matches!(t.term.take_events().as_slice(),[Event::Clipboard{data:Some(b),..}] if b==bytes));
    }
    let mut board = Board::default();
    let mut kitty = KittyClipboard::default();
    let end = if op & 1 == 0 { Terminator::Bel } else { Terminator::St };
    let policy = ClipboardPolicy { enabled: true, allow_read: false };
    let mime = base64(b"text/plain");
    kitty.handle("type=write", end, policy, &mut board);
    for part in payload.as_bytes().chunks(1 + usize::from(op % 47)) {
        let chunk = std::str::from_utf8(part).unwrap();
        kitty.handle(&format!("type=wdata:mime={mime};{chunk}"), end, policy, &mut board);
        assert!(board.0[0].is_empty());
    }
    kitty.handle("type=wdata", end, policy, &mut board);
    if !bytes.is_empty() {
        assert_eq!(board.0[0]["text/plain"], bytes);
    }
    let grant = String::from_utf8(kitty.paste_event(false, &mut board)).unwrap();
    let pw = grant.split_once(":pw=").unwrap().1.split([';', ':', '\x1b']).next().unwrap();
    let request = format!("type=read:name={mime}:pw={pw};{mime}");
    for expected in ["status=OK", "status=EPERM"] {
        let reply = kitty.handle(&request, end, policy, &mut board);
        assert!(String::from_utf8_lossy(&reply).contains(expected));
    }
    for raw in bytes.split(|&b| b == b'\n').take(32) {
        let enabled = op & 2 == 0;
        let old = board.0.clone();
        let policy = ClipboardPolicy { enabled, allow_read: op & 4 == 0 };
        kitty.handle(&String::from_utf8_lossy(raw), end, policy, &mut board);
        if !enabled {
            assert_eq!(old, board.0);
        }
    }
});
