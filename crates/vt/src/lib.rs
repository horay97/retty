//! A streaming parser for the control sequences terminals receive.
//!
//! The state machine follows the DEC ANSI parser model, extended with
//! subparameters, VT52 mode and xterm's string handling. UTF-8 is decoded on
//! the fly; printable ASCII and string payloads are passed through as
//! borrowed slices of the input.

mod params;
mod parser;
mod utf8;

pub use params::{MAX_PARAMS, MAX_SUBPARAMS, MAX_VALUE, Params};
pub use parser::{Handler, Parser, Sequence, StringKind, Terminator};
