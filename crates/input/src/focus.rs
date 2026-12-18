/// Appends the focus report that mode 1004 asks for.
pub fn encode_focus(focused: bool, out: &mut Vec<u8>) {
    out.extend_from_slice(if focused { b"\x1b[I" } else { b"\x1b[O" });
}
