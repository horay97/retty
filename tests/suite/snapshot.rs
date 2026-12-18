use proptest::collection::vec;
use proptest::prelude::*;
use retty_terminal::{Color, Extra, Flags, RowFlags, SnapshotError, Terminal};
use retty_tests::term::T;

use crate::support::Suite;

pub fn register(suite: &mut Suite) {
    suite.area("snapshot", |suite| {
        let samples = [
            "plain text\r\n",
            "one\r\ntwo\r\nthree\r\n",
            "\x1b[1;3;38;2;12;34;56;48;5;42mstyled\x1b[0m\r\n",
            "界é🙂終\r\n",
            "\x1b[4:3;58;2;10;20;30munderline\x1b[0m\r\n",
            "\x1b]8;;https://example.com\x07link\x1b]8;;\x07 after\r\n",
            "\x1b]133;A\x07prompt\x1b]133;B\x07input\r\n\x1b]133;C\x07output\r\n\x1b]133;D;0\x07",
            "\x1b[44mab\x1b[K\x1b[0m\r\nplain\x1b[43m  \x1b[0m\r\n",
            "\x1b[?2027hab👩\u{200d}💻\r\nx\u{301}y\r\n",
        ];
        for (i, sample) in samples.into_iter().enumerate() {
            for (columns, lines) in [(5, 3), (10, 3), (40, 3), (5, 10), (10, 10), (40, 10)] {
                suite.test(format!("round trip/sample {i} {lines}x{columns}"), move || {
                    let mut source = T::new(columns, lines);
                    source.feed(sample);
                    let saved = source.term.snapshot(usize::MAX);
                    let target = restored(&saved, columns, lines);
                    assert_eq!(target.contents(), source.contents());
                    let count = kept(&source);
                    assert_eq!(kept(&target), count);
                    assert_eq!(cells(&target.term, count), cells(&source.term, count));
                    assert_eq!(target.term.snapshot(usize::MAX), saved);
                });
            }
        }
        suite.test("line limit", || {
            let mut source = T::new(20, 3);
            source.feed("one\r\ntwo\r\nthree\r\nfour\r\nfive\r\n");
            assert_eq!(restored(&source.term.snapshot(2), 20, 3).contents(), "four\nfive");
        });
        suite.test("many rows", many_rows);
        for (name, bytes, expected) in [
            ("no shell integration", "output\r\nunfinished prompt", "output"),
            ("output below the cursor", "one\r\ntwo\r\nthree\x1b[H", "one\ntwo\nthree"),
            ("output below the cursor row", "one\r\ntwo\r\nthree\r\nfour\x1b[2;1H", "one\ntwo\nthree\nfour"),
            ("blank rows below the cursor", "one\r\n\r\n\r\nfour\x1b[H", "one\n\n\nfour"),
            ("only the cursor row", "one\r\ntwo\x1b[2;1H", "one"),
            ("primary screen", "primary\r\n\x1b[?1049halternate\r\n", "primary"),
        ] {
            suite.test(format!("keeps/{name}"), move || {
                let mut source = T::new(80, 24);
                source.feed(bytes);
                assert_eq!(restored(&source.term.snapshot(usize::MAX), 80, 24).contents(), expected);
            });
        }
        for (name, columns, bytes, expected) in [
            ("running partial output", 20, "\x1b]133;A\x07$ \x1b]133;B\x07build\r\n\x1b]133;C\x07build complete", "$ build\nbuild complete"),
            ("running after newline", 20, "\x1b]133;A\x07$ \x1b]133;B\x07ls\r\n\x1b]133;C\x07a\r\nb\r\n", "$ ls\na\nb"),
            ("wrapped prompt", 8, "output\r\n\x1b]133;A\x07$ prompt that wraps\x1b]133;B\x07", "output"),
            ("wrapped prompt with input", 8, "output\r\n\x1b]133;A\x07$ prompt\x1b]133;B\x07 typed input", "output"),
            ("wrapped input cursor moved up", 8, "output\r\n\x1b]133;A\x07$ \x1b]133;B\x07echo a long command\x1b[2A", "output"),
            ("wrapped prompt cursor moved up", 8, "output\r\n\x1b]133;A\x07$ prompt that wraps\x1b]133;B\x07 typed\x1b[3;1H", "output"),
            ("prompt after unterminated output", 8, "foo\x1b]133;P;k=i\x07$ \x1b]133;B\x07echo", "foo"),
            ("wrapped prompt after unterminated output", 8, "foo\x1b]133;P;k=i\x07$ prompt wraps\x1b]133;B\x07", "foo"),
            ("wrapped prompt after wrapped output", 8, "abcdefghij\x1b]133;P;k=i\x07$ prompt wraps\x1b]133;B\x07", "abcdefghij"),
            ("two line prompt", 20, "output\r\n\x1b]133;A\x07user@host\r\n\x1b]133;P;k=s\x07$ \x1b]133;B\x07", "output"),
            ("finished then prompt", 20, "\x1b]133;A\x07$ \x1b]133;B\x07echo hi\r\n\x1b]133;C\x07hi\r\n\x1b]133;D;0\x07\x1b]133;A\x07$ \x1b]133;B\x07", "$ echo hi\nhi"),
            ("cursor on earlier prompt", 20, "\x1b]133;A\x07$ \x1b]133;B\x07echo hi\r\n\x1b]133;C\x07hi\r\n\x1b]133;D;0\x07\x1b]133;A\x07$ \x1b]133;B\x07\x1b[1;1H", "$ echo hi\nhi"),
        ] {
            suite.test(format!("marked prompt/{name}"), move || {
                let mut source = T::new(columns, 6);
                source.feed(bytes);
                assert_eq!(restored(&source.term.snapshot(usize::MAX), columns, 6).contents(), expected);
            });
        }
        for (name, history, bytes, expected) in [
            ("no history input", 0, "output\r\n\x1b]133;A\x07$ \x1b]133;B\x07echo a long command that wraps", ""),
            ("bounded history input", 1, &*format!("output\r\n\x1b]133;A\x07$ \x1b]133;B\x07{}", "x".repeat(120)), ""),
            ("no history prompt", 0, "output\r\n\x1b]133;A\x07$ a prompt that wraps over rows", ""),
            ("input start kept", 0, "output\r\n\x1b]133;A\x07p1\r\np2\r\n$ \x1b]133;B\x07echo a long", ""),
            ("multiline prompt rows kept", 0, "output\r\n\x1b]133;A\x07p1\r\np2\r\np3\r\n$ \x1b]133;B\x07echo", ""),
            ("prompt without start mark", 0, "\x1b]133;C\x07out1\r\nout2\r\n$ \x1b]133;B\x07echo", "out1\nout2"),
            ("prompt kept", 0, "output\r\n\x1b]133;A\x07$ \x1b]133;B\x07echo", "output"),
            ("input mark only", 0, "one\r\ntwo\r\n$ \x1b]133;B\x07echo", "one\ntwo"),
            ("input mark only with history", 5, "one\r\ntwo\r\nthree\r\nfour\r\n$ \x1b]133;B\x07echo", "one\ntwo\nthree\nfour"),
            ("input mark after a finished prompt scrolled out", 0, "\x1b]133;A\x07$ \x1b]133;B\x07\r\n\x1b]133;C\x07out\r\n\x1b]133;D;0\x07one\r\ntwo\r\n$ \x1b]133;B\x07echo", "one\ntwo"),
        ] {
            let bytes = bytes.to_owned();
            suite.test(format!("prompt scrolled out/{name}"), move || {
                let mut source = T::new(8, 3);
                source.set_history(history);
                source.feed(&bytes);
                assert_eq!(restored(&source.term.snapshot(usize::MAX), 8, 3).contents(), expected);
            });
        }
        suite.test("prompt within a row ends it", prompt_ends_row);
        suite.test("prompt inside a wide character ends the row before it", prompt_inside_wide);
        suite.test("wide cluster at the line end", wide_cluster_at_end);
        suite.test("restored output continues", output_continues);
        suite.test("background rows below the cursor", background_below_cursor);
        for (name, bytes, lines) in [
            ("history and screen", "ABCDEFGHIJKL\r\nh1\r\nh2\r\nh3\r\nh4\r\nh5\r\nh6\r\nMNOPQRSTUVWX\r\n", 6),
            ("screen only", "ABCDEFGHIJKL\r\nMNOPQRSTUVWX\r\n", 6),
            ("wrapped", "abcdefghijklmnopqrstuvwxyz0123\r\nnext\r\n", 6),
            ("wide", "ab界界界界界界\r\n", 6),
            ("overflows the screen", "ABCDEFGHIJKLMNOPQRST\r\nUVWXYZ\r\n", 3),
        ] {
            suite.test(format!("narrower restore reflows/{name}"), move || reflows(bytes, lines, 20, 5));
        }
        for (name, bytes, lines) in [
            ("screen", "ABCDEFGHIJ\r\nnext\r\n", 6),
            ("history", "ABCDEFGHIJKLMNOPQRST\r\nab\r\ncd\r\nef\r\n", 4),
            ("wide", "ab界界界界\r\nnext\r\n", 6),
            ("unwrapped", "abc\r\nde\r\n", 6),
        ] {
            suite.test(format!("wider restore reflows/{name}"), move || reflows(bytes, lines, 5, 12));
        }
        for (name, bytes, history, expected) in [
            ("one line", "abcdefghijklmnopqrstuvwxyz\r\n", 1, "abcdefghijklmnopqrstuvwxyz"),
            ("no history", "abcdefghijklmnopqrstuvwxyz\r\n", 0, "abcdefghijklmnopqrstuvwxyz"),
            ("drops the oldest", "one\r\ntwo\r\nthree\r\nfour\r\n", 1, "two\nthree\nfour"),
        ] {
            suite.test(format!("wider and shorter restore reflows before the history limit/{name}"), move || {
                let mut source = T::new(4, 9);
                source.feed(bytes);
                let mut target = T::new(40, 3);
                target.set_history(history);
                target.term.restore(&source.term.snapshot(usize::MAX)).unwrap();
                assert_eq!(target.columns(), 40);
                assert_eq!(target.term.primary().grid.max_history(), history);
                assert_eq!(target.contents(), expected);
                assert_eq!(target.x(), 0);
                assert_eq!(target.row_text(target.history() + target.y()).trim(), "");
            });
        }
        for history in [0, 2] {
            suite.test(format!("wider and shorter restore keeps rejoined screen rows/history {history}"), move || {
                let line = "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ!@";
                let mut source = T::new(4, 17);
                source.feed(format!("{line}\r\n"));
                let mut target = T::new(80, 10);
                target.set_history(history);
                target.term.restore(&source.term.snapshot(usize::MAX)).unwrap();
                assert_eq!(target.term.primary().grid.max_history(), history);
                assert_eq!(target.contents(), line);
            });
        }
        for width in [5, 3, 12] {
            suite.test(format!("restore ends a wrapped row/width {width}"), move || {
                let mut source = T::new(5, 4);
                source.feed("one\r\nABCDEFGH");
                let mut target = restored(&source.term.snapshot(usize::MAX), width, 4);
                target.feed("next");
                assert_eq!(target.contents(), "one\nABCDE\nnext");
            });
        }
        for (name, columns, bytes) in [("wrapped last row", 1, " a"), ("spacer head on the last row", 2, "界é🙂")] {
            suite.test(format!("saves what it restores/{name}"), move || {
                let mut source = T::new(columns, 1);
                source.feed(bytes);
                let saved = source.term.snapshot(usize::MAX);
                assert_eq!(restored(&saved, columns, 1).term.snapshot(usize::MAX), saved);
            });
        }
        suite.test("invalid snapshots leave the terminal alone", invalid);
        suite.test("restore is canonical when rows end in unwritten cells", || {
            let cases: [(usize, usize, &[&str]); 2] = [
                (22, 2, &[
                    "\r\n", "界é🙂", "\x1b[2A", "界é🙂界é🙂", " aa    ", "\x1b[1;4:3;38;2;1;2;3;58;5;9maaaa\x1b[0m",
                    "\x1b[2A", "\x1b]133;A\x07$ \x1b]133;B\x07", "\r\n", "\x1b[2A", "\x1b]133;C\x07", "\x1b]133;C\x07",
                    " ", "\x1b]133;A\x07$ \x1b]133;B\x07", "\x1b]133;C\x07",
                ]),
                (7, 5, &[
                    "\x1b]8;id=x;https://example.com/a\x07a\x1b]8;;\x07", "\x1b]133;A\x07$ \x1b]133;B\x07", " ", "a", "a",
                    "\x1b]133;A\x07$ \x1b]133;B\x07", "\x1b[42m\x1b[K\x1b[0m", "  a aa", "界é🙂", "\x1b[2A", "界é🙂",
                    "\x1b[2A", "\x1b[?2027h👩\u{200d}💻",
                ]),
            ];
            for (columns, lines, segments) in cases {
                canonical((columns, lines, segments.iter().map(|&s| s.to_owned()).collect(), 1)).unwrap();
            }
        });
        suite.property("restore is canonical", 256, workload, canonical);
        suite.property("arbitrary bytes restore or fail", 1024, garbage, garbage_never_panics);
    });
}

fn restored(saved: &[u8], columns: usize, lines: usize) -> T {
    let mut target = T::new(columns, lines);
    target.term.restore(saved).expect("a valid snapshot");
    target
}

/// Rows above the cursor, the ones a snapshot without a prompt keeps.
fn kept(t: &T) -> usize {
    t.history() + t.y()
}

type SavedCell = (String, Color, Color, Flags, Option<Extra>);

fn cells(term: &Terminal, count: usize) -> Vec<(RowFlags, Vec<SavedCell>)> {
    let grid = &term.primary().grid;
    (0..count)
        .map(|index| {
            let row = grid.line(index);
            let cells = (0..row.len())
                .map(|x| {
                    let cell = row.cell(x);
                    let mut text = String::new();
                    term.push_content(cell.content, &mut text);
                    (text, cell.fg, cell.bg, cell.flags, term.extra(&cell).cloned())
                })
                .collect();
            (row.flags, cells)
        })
        .collect()
}

fn many_rows() {
    let mut source = Terminal::new(8, 30, 512);
    let mut expected = String::new();
    for i in 0..500 {
        let row = format!("{i}{}", if i % 2 == 1 { " 界é" } else { " plain" });
        source.advance(format!("{row}\r\n").as_bytes());
        expected.push_str(&row);
        expected.push('\n');
    }
    let saved = source.snapshot(usize::MAX);
    let mut target = T { term: Terminal::new(8, 30, 512) };
    target.term.restore(&saved).unwrap();
    assert_eq!(target.contents(), expected.trim());
    assert_eq!(kept(&target), 500);
    assert_eq!(target.term.snapshot(usize::MAX), saved);
}

fn prompt_ends_row() {
    let mut source = T::new(8, 6);
    source.feed("foo\x1b]133;P;k=i\x07$ prompt wraps\x1b]133;B\x07");
    let mut target = restored(&source.term.snapshot(usize::MAX), 8, 6);
    target.feed("bar");
    assert_eq!(target.contents(), "foo\nbar");
    let flags = target.term.primary().grid.line(0).flags;
    assert!(!flags.intersects(RowFlags::PROMPT_START | RowFlags::INPUT_START | RowFlags::WRAPPED));
}

fn prompt_inside_wide() {
    let mut source = T::new(8, 6);
    source.feed("ab\x1b]133;P\x07\ra\u{754c}");
    let target = restored(&source.term.snapshot(usize::MAX), 8, 6);
    assert_eq!(target.contents(), "a");
}

fn wide_cluster_at_end() {
    for bytes in [
        "\x1b[?2027hab👩\u{200d}💻\r\n",
        "ab👩\u{200d}💻\r\n",
        "\x1b[?2027hab❤\u{fe0f}\r\n",
        "ab界\r\n",
        "\x1b[?2027hab👩\u{200d}💻\x1b[s\x1b[5Gcd\x1b[u\r\n",
    ] {
        let mut source = T::new(10, 3);
        source.feed(bytes);
        assert!(source.at(3, 0).is_spacer(), "{bytes:?}");
        let mut target = restored(&source.term.snapshot(usize::MAX), 10, 3);
        assert_eq!(target.contents(), source.contents());
        assert_eq!(cells(&target.term, 1), cells(&source.term, 1));
        target.feed("\x1b[1;5HX");
        assert_eq!(target.text(target.at(4, 0)), "X");
        assert!(target.at(3, 0).is_spacer());
    }
}

fn output_continues() {
    let mut source = T::new(10, 4);
    source.feed("\x1b[4:3;58;2;10;20;30m界é\x1b[0m\r\nsecond\r\n");
    let mut target = restored(&source.term.snapshot(usize::MAX), 10, 4);
    for t in [&mut source, &mut target] {
        t.feed("continued\r\n");
        t.resize(6, 4);
        t.feed("last\r\n");
    }
    assert_eq!(target.contents(), source.contents());
    assert_eq!(target.term.snapshot(usize::MAX), source.term.snapshot(usize::MAX));
}

fn background_below_cursor() {
    let mut source = T::new(10, 5);
    source.feed("top\r\n\x1b[4;1H\x1b[42m\x1b[K\x1b[0m\x1b[2;1H");
    let target = restored(&source.term.snapshot(usize::MAX), 10, 5);
    assert_eq!(target.row_text(0).trim(), "top");
    assert_eq!(cells(&target.term, 4), cells(&source.term, 4));
    assert_eq!(target.y(), 4);
}

/// Restoring output saved at `from` columns into `to` columns matches
/// resizing the live terminal.
fn reflows(bytes: &str, lines: usize, from: usize, to: usize) {
    let mut source = T::new(from, lines);
    source.feed(bytes);
    let mut reference = T::new(from, lines);
    reference.feed(bytes);
    reference.resize(to, lines);
    let target = restored(&source.term.snapshot(usize::MAX), to, lines);
    assert_eq!(target.columns(), to);
    assert_eq!(target.contents(), reference.contents());
    assert_eq!(target.history(), reference.history());
    assert_eq!(target.y(), reference.y());
    assert_eq!(target.x(), 0);
    assert_eq!(target.term.snapshot(usize::MAX), reference.term.snapshot(usize::MAX));
}

fn invalid() {
    let mut source = T::new(80, 24);
    source.feed("\x1b[31msaved\x1b[0m 界\r\n");
    let valid = source.term.snapshot(usize::MAX);
    let mut cases: Vec<(Vec<u8>, SnapshotError)> = vec![
        (Vec::new(), SnapshotError::NotASnapshot),
        (b"RTS".to_vec(), SnapshotError::NotASnapshot),
        (b"RTSB".to_vec(), SnapshotError::NotASnapshot),
        (b"KCDP\x05\x00".to_vec(), SnapshotError::NotASnapshot),
    ];
    for flags in [0xe0, 0x80] {
        let mut malformed = valid.clone();
        let spacer = malformed.windows(3).position(|bytes| bytes == [0x80, 0xa0, 0x01]).unwrap();
        malformed[spacer + 1] = flags;
        cases.push((malformed, SnapshotError::Corrupt));
    }
    let mut version = valid.clone();
    version[4] = 2;
    cases.push((version, SnapshotError::UnsupportedVersion(2)));
    for len in 5..valid.len() {
        cases.push((valid[..len].to_vec(), SnapshotError::Corrupt));
    }
    for (bytes, error) in cases {
        let mut t = T::new(80, 24);
        t.feed("\x1b[31mkeep\r\nprompt");
        let before = t.term.snapshot(usize::MAX);
        assert_eq!(t.term.restore(&bytes), Err(error), "{bytes:?}");
        assert_eq!(t.contents(), "keep\nprompt");
        assert_eq!(t.cursor(), (6, 1));
        assert_eq!(t.term.snapshot(usize::MAX), before);
    }
}

fn segment() -> impl Strategy<Value = String> {
    prop_oneof![
        "[a-z ]{1,12}",
        (1..4usize).prop_map(|n| "界é🙂".repeat(n)),
        Just("\x1b[?2027h👩\u{200d}💻".to_owned()),
        "[a-z]{1,6}".prop_map(|text| format!("\x1b[1;4:3;38;2;1;2;3;58;5;9m{text}\x1b[0m")),
        "[a-z]{1,6}".prop_map(|text| format!("\x1b]8;id=x;https://example.com/{text}\x07{text}\x1b]8;;\x07")),
        Just("\x1b[42m\x1b[K\x1b[0m".to_owned()),
        Just("\x1b]133;A\x07$ \x1b]133;B\x07".to_owned()),
        Just("\x1b]133;C\x07".to_owned()),
        Just("\x1b[2A".to_owned()),
        Just("\r\n".to_owned()),
    ]
}

fn workload() -> impl Strategy<Value = (usize, usize, Vec<String>, usize)> {
    (1..30usize, 1..8usize, vec(segment(), 0..60), 1..30usize)
}

/// A restored snapshot saves the same snapshot, and restored terminals
/// stay equal through more output and a resize.
fn canonical((columns, lines, segments, width): (usize, usize, Vec<String>, usize)) -> Result<(), TestCaseError> {
    let mut source = Terminal::new(lines, columns, 64);
    source.advance(segments.concat().as_bytes());
    let mut first = T { term: Terminal::new(lines, columns, 128) };
    let saved = source.snapshot(usize::MAX);
    first.term.restore(&saved).map_err(|e| TestCaseError::fail(e.to_string()))?;
    prop_assert_eq!(first.term.snapshot(usize::MAX), saved.clone());
    let mut second = T { term: Terminal::new(lines, columns, 128) };
    second.term.restore(&saved).map_err(|e| TestCaseError::fail(e.to_string()))?;
    prop_assert_eq!(second.term.snapshot(usize::MAX), saved);
    for t in [&mut first, &mut second] {
        t.feed("\x1b[0mcontinued\r\n");
        t.resize(width, 5);
    }
    prop_assert_eq!(first.contents(), second.contents());
    prop_assert_eq!(first.term.snapshot(usize::MAX), second.term.snapshot(usize::MAX));
    Ok(())
}

fn garbage() -> impl Strategy<Value = (Vec<u8>, usize, u8)> {
    (vec(any::<u8>(), 0..64), 0..4096usize, any::<u8>())
}

/// Bytes flipped in a valid snapshot or appended to its header either
/// restore or are rejected without changing the terminal.
fn garbage_never_panics((bytes, offset, value): (Vec<u8>, usize, u8)) -> Result<(), TestCaseError> {
    let mut source = T::new(12, 4);
    source.feed("\x1b[31mab界\x1b[0m\r\n\x1b]8;;u\x07link\x1b]8;;\x07\r\n\x1b[?2027h👩\u{200d}💻x\r\n");
    let mut flipped = source.term.snapshot(usize::MAX);
    let at = offset % flipped.len();
    flipped[at] ^= value;
    let mut appended = b"RTSB\x01".to_vec();
    appended.extend(&bytes);
    for input in [flipped, appended] {
        let mut t = T::new(12, 4);
        t.feed("keep");
        if t.term.restore(&input).is_err() {
            prop_assert_eq!(t.contents(), "keep");
        } else {
            t.feed("\x1b[0mafter\r\n");
            t.resize(5, 3);
        }
    }
    Ok(())
}
