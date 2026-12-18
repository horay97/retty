const BRACKETED_START: &[u8] = b"\x1b[200~";
const BRACKETED_END: &[u8] = b"\x1b[201~";

/// Control characters that could act on the shell or the tty line
/// discipline, replaced by spaces when pasted.
fn unsafe_control(byte: u8) -> bool {
    matches!(
        byte,
        0x00 | 0x03 | 0x04 | 0x05 | 0x08 | 0x0f | 0x11 | 0x12 | 0x13 | 0x15 | 0x16 | 0x17 | 0x1a..=0x1c | 0x7f
    )
}

/// Appends pasted text as the program should receive it: inside
/// bracketed paste markers when `bracketed`, otherwise with LF sent as CR.
pub fn encode_paste(text: &str, bracketed: bool, out: &mut Vec<u8>) {
    if bracketed {
        out.extend_from_slice(BRACKETED_START);
    }
    out.extend(text.bytes().map(|byte| match byte {
        b'\n' if !bracketed => b'\r',
        byte if unsafe_control(byte) => b' ',
        byte => byte,
    }));
    if bracketed {
        out.extend_from_slice(BRACKETED_END);
    }
}

/// Whether text can be pasted without asking: it holds no bracketed paste
/// end marker, and no line break unless the paste is bracketed.
pub fn paste_is_safe(text: &str, bracketed: bool) -> bool {
    let marker = text.as_bytes().windows(BRACKETED_END.len()).any(|window| window == BRACKETED_END);
    !marker && (bracketed || !text.contains(['\r', '\n']))
}
