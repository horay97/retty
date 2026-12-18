use proptest::collection::vec;
use proptest::prelude::*;
use retty_terminal::{Color, Flags, RowFlags, Terminal};

use crate::support::Suite;

pub fn register(suite: &mut Suite) {
    suite.area("history", |suite| {
        suite.property("reflow matches the screen writer", 256, workload, reflow_matches_screen);
        suite.property("reflow keeps rows whole within the limit", 256, limited, reflow_within_limit);
        suite.test("dropped rows of a line stay dropped through reflow", dropped_rows);
        suite.test("prompt in history follows reflow", prompt_in_history);
        suite.test("widening pulls part of a line back onto the screen", pull_partial_line);
        suite.test("endless line keeps the limit", endless_line);
        suite.test("wide character at the edge reflows in history", wide_at_edge);
    });
}

type Workload = (usize, Vec<String>, Vec<usize>);

fn segment() -> impl Strategy<Value = String> {
    prop_oneof![
        "[a-z]{1,12}",
        (1..4usize).prop_map(|n| "界漢".repeat(n)),
        "[a-z ]{1,6}".prop_map(|text| format!("\x1b[31m{text}\x1b[0m")),
        Just("\x1b[42m\x1b[K\x1b[0m".to_owned()),
        Just("  ".to_owned()),
    ]
}

fn line() -> impl Strategy<Value = String> {
    (any::<bool>(), vec(segment(), 0..6))
        .prop_map(|(prompt, segments)| format!("{}{}", if prompt { "\x1b]133;A\x07" } else { "" }, segments.concat()))
}

fn workload() -> impl Strategy<Value = Workload> {
    (2..24usize, vec(line(), 5..40), vec(1..24usize, 1..6))
}

/// Rows as text: `.` an unwritten cell, `#` one with a background,
/// `>` a spacer head, `_` a spacer tail, capitals in color; then the row flags.
fn rows(term: &Terminal, count: usize) -> Vec<String> {
    let grid = &term.screen().grid;
    (0..count)
        .map(|index| {
            let row = grid.line(index);
            let cells: String = (0..grid.columns())
                .map(|x| {
                    let cell = row.cell(x);
                    match () {
                        _ if cell.flags.contains(Flags::SPACER_HEAD) => '>',
                        _ if cell.is_spacer() => '_',
                        _ if cell.bg != Color::Default => '#',
                        _ if !cell.is_written() => '.',
                        _ if cell.fg != Color::Default => {
                            cell.content.as_char().map_or('?', |c| c.to_ascii_uppercase())
                        }
                        _ => cell.content.as_char().unwrap_or('?'),
                    }
                })
                .collect();
            format!("{cells} {:?}", row.flags)
        })
        .collect()
}

/// The same output in a short terminal, where most of it is scrollback,
/// and a tall one, where the screen writer reflows all of it.
fn reflow_matches_screen((columns, lines, widths): Workload) -> Result<(), TestCaseError> {
    let mut short = Terminal::new(4, columns, 10_000);
    let mut tall = Terminal::new(2_000, columns, 10_000);
    let bytes = lines.join("\r\n");
    short.advance(bytes.as_bytes());
    tall.advance(bytes.as_bytes());
    let history = short.screen().grid.history();
    prop_assert_eq!(rows(&short, history), rows(&tall, history), "before resizing");
    for width in widths {
        short.resize(4, width);
        tall.resize(2_000, width);
        let history = short.screen().grid.history();
        prop_assert_eq!(rows(&short, history), rows(&tall, history), "at {} columns", width);
    }
    Ok(())
}

fn limited() -> impl Strategy<Value = (usize, Workload)> {
    (0..12usize, workload())
}

fn reflow_within_limit((limit, (columns, lines, widths)): (usize, Workload)) -> Result<(), TestCaseError> {
    let mut term = Terminal::new(3, columns, limit);
    term.advance(lines.join("\r\n").as_bytes());
    for width in widths {
        term.resize(3, width);
        let grid = &term.screen().grid;
        prop_assert!(grid.history() <= limit);
        for index in 0..grid.total() {
            let row = grid.line(index);
            prop_assert!(row.len() <= width, "row {} is {} cells at {} columns", index, row.len(), width);
            prop_assert!(!row.cell(0).is_spacer(), "row {} starts with a spacer tail", index);
            if index + 1 < grid.total() && row.cell(width - 1).flags.contains(Flags::SPACER_HEAD) {
                prop_assert!(row.is_wrapped() && grid.line(index + 1).cell(0).is_wide());
            }
        }
    }
    Ok(())
}

fn text(term: &Terminal) -> Vec<String> {
    let grid = &term.screen().grid;
    (0..grid.total())
        .map(|index| {
            let row = grid.line(index);
            let text: String = row
                .cells()
                .iter()
                .filter(|cell| !cell.is_spacer())
                .map(|cell| cell.content.as_char().unwrap_or(' '))
                .collect();
            format!("{}{}", text.trim_end(), if row.is_wrapped() { "+" } else { "" })
        })
        .collect()
}

fn dropped_rows() {
    let mut term = Terminal::new(2, 4, 3);
    term.advance(b"abcdefghijklmnopqrst\r\n1\r\n2");
    assert_eq!(text(&term), ["ijkl+", "mnop+", "qrst", "1", "2"]);
    term.resize(2, 8);
    assert_eq!(text(&term), ["ijklmnop+", "qrst", "1", "2"]);
    term.resize(2, 3);
    assert_eq!(text(&term), ["lmn+", "opq+", "rst", "1", "2"]);
}

fn prompt_in_history() {
    let mut term = Terminal::new(2, 6, 100);
    term.advance(b"aaaaaaaaa\r\n\x1b]133;A\x07$ \x1b]133;B\x07bbbbbbb\x1b]133;C\x07\r\nout\r\n\r\n");
    let start = |term: &Terminal| {
        let grid = &term.screen().grid;
        (0..grid.total()).filter(|&index| grid.line(index).flags.contains(RowFlags::PROMPT_START)).collect::<Vec<_>>()
    };
    assert_eq!(start(&term), [2]);
    assert_eq!(term.selected_text(false), "\nout");
    term.resize(2, 3);
    assert_eq!(term.selected_text(false), "\nout");
    assert_eq!(start(&term), [3]);
    assert_eq!(text(&term)[3..6], ["$ b+", "bbb+", "bbb"]);
    term.resize(2, 20);
    assert_eq!(start(&term), [1]);
    assert_eq!(text(&term)[..3], ["aaaaaaaaa", "$ bbbbbbb", "out"]);
    assert_eq!(term.selected_text(false), "\nout");
}

fn pull_partial_line() {
    let mut term = Terminal::new(3, 4, 100);
    term.advance(b"1234567890abcdef\r\nx");
    assert_eq!(text(&term), ["1234+", "5678+", "90ab+", "cdef", "x"]);
    term.resize(5, 4);
    assert_eq!(text(&term), ["1234+", "5678+", "90ab+", "cdef", "x"]);
    assert_eq!(term.screen().grid.history(), 0);
    term.resize(5, 8);
    assert_eq!(text(&term), ["12345678+", "90abcdef", "x", "", ""]);
}

fn endless_line() {
    let mut term = Terminal::new(2, 10, 5);
    for _ in 0..10_000 {
        term.advance(b"0123456789");
    }
    assert_eq!(term.screen().grid.history(), 5);
    assert_eq!(text(&term)[..2], ["0123456789+", "0123456789+"]);
    term.resize(2, 4);
    assert_eq!(term.screen().grid.history(), 5);
    assert_eq!(text(&term), ["4567+", "8901+", "2345+", "6789+", "0123+", "4567+", "89"]);
}

fn wide_at_edge() {
    let mut term = Terminal::new(1, 4, 100);
    term.advance("ab界cd\r\nz".as_bytes());
    term.resize(1, 3);
    let grid = &term.screen().grid;
    assert_eq!(text(&term), ["ab+", "界c+", "d", "z"]);
    assert!(grid.line(0).cell(2).flags.contains(Flags::SPACER_HEAD));
    assert!(grid.line(1).cell(0).is_wide());
    term.resize(1, 2);
    assert_eq!(text(&term), ["ab+", "界+", "cd", "z"]);
    term.resize(1, 1);
    assert_eq!(text(&term)[..6], ["a+", "b+", "+", "c+", "d", "z"]);
}
