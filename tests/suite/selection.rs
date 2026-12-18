use crate::fixtures::*;
use crate::support::Suite;
use retty_tests::term::{T, Wide};

pub fn register(suite: &mut Suite) {
    suite.area("selection", |suite| {
        selections(suite);
        selection_edits(suite);
        suite.test("select-output", || {
            let mut t = T::new(10, 15);
            t.feed(
                "output1\r\noutput1\r\n\x1b]133;A\x07prompt2\r\n\x1b]133;B\x07input2\r\n\
                 \x1b]133;C\x07output2output2output2output2\r\noutput2\r\n\x1b]133;A\x07$ \x1b]133;B\x07input3\r\n\
                 \x1b]133;C\x07output3\r\noutput3\r\noutput3",
            );
            let mut output = |x: usize, y: usize| {
                let Some((start, end)) = t.term.output_range(t.point(x, y)) else { return String::from("<none>") };
                t.term.select(start, end, true);
                t.term.selected_text(false)
            };
            assert_eq!(output(1, 1), "output1\noutput1");
            assert_eq!(output(3, 7), "output2output2output2output2\noutput2");
            assert_eq!(output(2, 10), "output3\noutput3\noutput3");
            assert_eq!(output(1, 8), "<none>");
            assert_eq!(output(5, 8), "<none>");
        });
        suite.test("selection-string-rectangle-basic", || {
            let mut t = T::new(30, 5);
            t.print_string("Lorem ipsum dolor\nsit amet, consectetur\nadipiscing elit, sed do\neiusmod tempor incididunt\nut labore et dolore");
            assert_eq!(selection_string(&mut t, 2, 1, 6, 3, true, true), "t ame\nipisc\nusmod");
        });
        suite.test("selection-string-rectangle-w-eol", || {
            let mut t = T::new(30, 5);
            t.print_string("Lorem ipsum dolor\nsit amet, consectetur\nadipiscing elit, sed do\neiusmod tempor incididunt\nut labore et dolore");
            assert_eq!(selection_string(&mut t, 12, 0, 26, 4, true, true), "dolor\nnsectetur\nlit, sed do\nor incididunt\n dolore");
        });
        suite.test("selection-string-rectangle-more-complex-w-breaks", || {
            let mut t = T::new(30, 8);
            t.print_string("Lorem ipsum dolor\nsit amet, consectetur\nadipiscing elit, sed do\neiusmod tempor incididunt\nut labore et dolore\n\nmagna aliqua. Ut enim\nad minim veniam, quis");
            assert_eq!(selection_string(&mut t, 11, 2, 26, 7, true, true), "elit, sed do\npor incididunt\nt dolore\n\na. Ut enim\nniam, quis");
        });
        suite.test("selection-string-basic", || {
            let mut t = T::new(5, 3);
            t.print_string("1ABCD\n2EFGH\n3IJKL");
            assert_eq!(selection_string(&mut t, 0, 1, 2, 2, true, false), "2EFGH\n3IJ");
        });
        suite.test("selection-string-start-outside-of-written-area", || {
            let mut t = T::new(5, 10);
            t.print_string("1ABCD\n2EFGH\n3IJKL");
            assert_eq!(selection_string(&mut t, 0, 5, 2, 6, true, false), "");
        });
        suite.test("selection-string-end-outside-of-written-area", || {
            let mut t = T::new(5, 10);
            t.print_string("1ABCD\n2EFGH\n3IJKL");
            assert_eq!(selection_string(&mut t, 0, 2, 2, 6, true, false), "3IJKL");
        });
        suite.test("selection-string-trim-space", || {
            let mut t = T::new(5, 3);
            t.print_string("1AB  \n2EFGH\n3IJKL");
            assert_eq!(selection_string(&mut t, 0, 0, 2, 1, true, false), "1AB\n2EF");
            assert_eq!(selection_string(&mut t, 0, 0, 2, 1, false, false), "1AB  \n2EF");
        });
        suite.test("selection-string-trim-empty-line", || {
            let mut t = T::new(5, 5);
            t.print_string("1AB  \n\n2EFGH\n3IJKL");
            assert_eq!(selection_string(&mut t, 0, 0, 2, 2, true, false), "1AB\n\n2EF");
            assert_eq!(selection_string(&mut t, 0, 0, 2, 2, false, false), "1AB  \n\n2EF");
        });
        suite.test("selection-string-soft-wrap", || {
            let mut t = T::new(5, 3);
            t.print_string("1ABCD2EFGH3IJKL");
            assert_eq!(selection_string(&mut t, 0, 1, 2, 2, true, false), "2EFGH3IJ");
        });
        suite.test("selection-string-wide-char", || {
            let text = "1A\u{26a1}";
            let mut t = T::new(5, 3);
            t.print_string(text);
            assert_eq!(selection_string(&mut t, 0, 0, 3, 0, true, false), text);
            assert_eq!(selection_string(&mut t, 0, 0, 2, 0, true, false), text);
            assert_eq!(selection_string(&mut t, 3, 0, 3, 0, true, false), "\u{26a1}");
        });
        suite.test("selection-string-wide-char-with-header", || {
            let text = "1ABC\u{26a1}";
            let mut t = T::new(5, 3);
            t.print_string(text);
            assert_eq!(selection_string(&mut t, 0, 0, 4, 0, true, false), text);
        });
        suite.test("selection-string-empty-with-soft-wrap", || {
            let mut t = T::new(5, 2);
            t.print_string("\u{1f468}");
            t.print_string("      ");
            assert_eq!(selection_string(&mut t, 1, 0, 2, 0, true, false), "\u{1f468}");
        });
        suite.test("selection-string-with-zero-width-joiner", || {
            let text = "\u{1f468}\u{200d}";
            let mut t = T::new(10, 1);
            t.print_string(text);
            assert_eq!(t.codepoint(0, 0), 0x1F468);
            assert_eq!(t.wide(0, 0), Wide::Wide);
            assert_eq!(t.grapheme(0, 0), vec![0x200D]);
            assert_eq!(selection_string(&mut t, 0, 0, 1, 0, true, false), text);
        });
        suite.test("selection-string-multi-page", || {
            let mut t = T::new(10, 3);
            t.print_string("\n".repeat(64));
            t.print_string("123456789\n!@#$%^&*(\n123456789");
            assert_eq!(selection_string(&mut t, 0, 0, 2, 2, true, false), "123456789\n!@#$%^&*(\n123");
        });
        suite.test("select-all", || {
            let mut t = T::new(10, 10);
            t.feed("ABC  DEF\r\n 123\r\n456");
            t.term.select_all();
            assert_eq!(t.term.selected_text(true), "ABC  DEF\n 123\n456");
            t.feed("\r\nFOO\r\n BAR\r\n BAZ\r\n QWERTY\r\n 12345678");
            t.term.select_all();
            assert_eq!(t.term.selected_text(true), "ABC  DEF\n 123\n456\nFOO\n BAR\n BAZ\n QWERTY\n 12345678");
        });
        suite.test("select-line", || {
            expect_clicks(
                10,
                10,
                "ABC  DEF\r\n 123\r\n456",
                3,
                &[(0, 0, "ABC  DEF"), (7, 0, "ABC  DEF"), (3, 0, "ABC  DEF"), (9, 0, "ABC  DEF")],
            );
        });
        suite.test("select-line-across-full-soft-wrap", || {
            expect_clicks(5, 5, "1ABCD2EFGH\r\n3IJKL", 3, &[(2, 1, "1ABCD2EFGH")]);
        });
        suite.test("select-line-across-soft-wrap", || {
            expect_clicks(5, 10, " 12 34012   \r\n 123", 3, &[(1, 0, "12 34012")]);
        });
        suite.test("select-line-across-soft-wrap-ignores-blank-lines", || {
            expect_clicks(
                5,
                10,
                " 12 34012             \r\n 123",
                3,
                &[(1, 0, "12 34012"), (1, 1, "12 34012"), (3, 0, "12 34012")],
            );
        });
        suite.test("select-line-with-scrollback", || {
            expect_clicks(2, 3, "1A\r\n2B\r\n3C\r\n4D\r\n5E", 3, &[(0, 0, "3C"), (0, 2, "5E")]);
        });
        suite.test("select-word", || {
            expect_clicks(
                10,
                10,
                "ABC  DEF\r\n 123\r\n456",
                2,
                &[(0, 0, "ABC"), (2, 0, "ABC"), (1, 0, "ABC"), (3, 0, "  "), (0, 1, " "), (1, 2, "456")],
            );
        });
        suite.test("select-word-at-hard-line-breaks", || {
            for (columns, text, first, second) in [
                (5, "abcde\r\nfghij", "abcde", "fghij"),
                (5, "     \r\n     ", "     ", "     "),
                (1, "a\r\nb", "a", "b"),
                (1, " \r\n ", " ", " "),
            ] {
                for x in 0..columns {
                    expect_clicks(columns, 2, text, 2, &[(x, 0, first), (x, 1, second)]);
                }
            }
        });
        suite.test("select-word-across-soft-wrap-at-right-edge", || {
            for y in 0..2 {
                for x in 0..5 {
                    expect_clicks(5, 3, "abcdefghij\r\nklmno", 2, &[(x, y, "abcdefghij")]);
                }
            }
        });
        suite.test("select-word-wide-characters", || {
            for (text, columns, start, end, expected) in [
                ("日本語", 10, 0, 5, "日本語"),
                ("a日b語c", 10, 0, 6, "a日b語c"),
                (" 日本語 ", 10, 1, 6, "日本語"),
                ("日本語", 4, 0, 5, "日本語"),
                ("日本語", 5, 0, 6, "日本語"),
                ("日本\r\n語文", 4, 0, 3, "日本"),
                ("日本\r\n語文", 4, 4, 7, "語文"),
            ] {
                for offset in start..=end {
                    expect_clicks(columns, 4, text, 2, &[(offset % columns, offset / columns, expected)]);
                }
            }
        });
        suite.test("select-word-across-soft-wrap", || {
            expect_clicks(5, 10, " 1234012\r\n 123", 2, &[(1, 0, "1234012"), (1, 1, "1234012"), (3, 0, "1234012")]);
        });
        suite.test("select-word-whitespace-across-soft-wrap", || {
            expect_clicks(5, 10, "1       1\r\n 123", 2, &[(1, 0, "       "), (1, 1, "       "), (3, 0, "       ")]);
        });
        suite.test("select-word-with-character-boundary", || {
            for boundary in ["'", "\"", "\u{2502}", "`", "|", ":", ";", ",", "(", ")", "[", "]", "{", "}", "<", ">", "$"] {
                let text = format!(" {boundary}abc{boundary} \r\n123");
                let edge = format!(" {boundary}");
                expect_clicks(20, 10, &text, 2, &[(2, 0, "abc"), (4, 0, "abc"), (3, 0, "abc"), (1, 0, &edge)]);
            }
        });
        suite.test("url-regex", || {
            for (input, expected) in [
                ("hello https://example.com world", "https://example.com"),
                ("https://example.com/foo(bar) more", "https://example.com/foo(bar)"),
                ("https://example.com/foo(bar)baz more", "https://example.com/foo(bar)baz"),
                ("Link inside (https://example.com) parens", "https://example.com"),
                ("Link period https://example.com. More text.", "https://example.com"),
                ("Link trailing comma https://example.com, more text.", "https://example.com"),
                ("Link in double quotes \"https://example.com\" and more", "https://example.com"),
                ("Link in single quotes 'https://example.com' and more", "https://example.com"),
                ("some file with https://google.com https://duckduckgo.com links.", "https://google.com"),
                ("and links in it. links https://yahoo.com mailto:test@example.com ssh://1.2.3.4", "https://yahoo.com"),
                ("also match http://example.com non-secure links", "http://example.com"),
                ("match tel://+12123456789 phone numbers", "tel://+12123456789"),
                ("match with query url https://example.com?query=1&other=2 and more text.", "https://example.com?query=1&other=2"),
                ("url with dashes [mode 2027](https://github.com/contour-terminal/terminal-unicode-core) for better unicode support", "https://github.com/contour-terminal/terminal-unicode-core"),
                ("dot.http://example.com", "http://example.com"),
                ("weird characters https://example.com/~user/?query=1&other=2#hash and more", "https://example.com/~user/?query=1&other=2#hash"),
                ("square brackets https://example.com/[foo] and more", "https://example.com/[foo]"),
                ("[13]:TooManyStatements: TempFile#assign_temp_file_to_entity has approx 7 statements [https://example.com/docs/Too-Many-Statements.md]", "https://example.com/docs/Too-Many-Statements.md"),
                ("match ftp://example.com ftp links", "ftp://example.com"),
                ("match file://example.com file links", "file://example.com"),
                ("match ssh://example.com ssh links", "ssh://example.com"),
                ("match git://example.com git links", "git://example.com"),
                ("/tmp/test.txt http://www.google.com", "/tmp/test.txt"),
                ("match tel:+18005551234 tel links", "tel:+18005551234"),
                ("match magnet:?xt=urn:btih:1234567890 magnet links", "magnet:?xt=urn:btih:1234567890"),
                ("match ipfs://QmSomeHashValue ipfs links", "ipfs://QmSomeHashValue"),
                ("match ipns://QmSomeHashValue ipns links", "ipns://QmSomeHashValue"),
                ("match gemini://example.com gemini links", "gemini://example.com"),
                ("match gopher://example.com gopher links", "gopher://example.com"),
                ("match news:comp.infosystems.www.servers.unix news links", "news:comp.infosystems.www.servers.unix"),
                ("/Users/retty.user/code/example.py", "/Users/retty.user/code/example.py"),
                ("/Users/retty.user/code/../example.py", "/Users/retty.user/code/../example.py"),
                ("/Users/retty.user/code/../example.py hello world", "/Users/retty.user/code/../example.py"),
                ("../example.py", "../example.py"),
                ("../example.py ", "../example.py"),
                ("first time ../example.py contributor ", "../example.py"),
                ("[link](/home/user/retty.user/example)", "/home/user/retty.user/example"),
                ("Serving HTTP on :: port 8000 (http://[::]:8000/)", "http://[::]:8000/"),
                ("IPv6 address https://[2001:db8::1]:8080/path", "https://[2001:db8::1]:8080/path"),
                ("IPv6 localhost http://[::1]:3000", "http://[::1]:3000"),
                ("Complex IPv6 https://[2001:db8:85a3:8d3:1319:8a2e:370:7348]:443/", "https://[2001:db8:85a3:8d3:1319:8a2e:370:7348]:443/"),
                ("IPv6 with path https://[2001:db8::1]/path/to/resource", "https://[2001:db8::1]/path/to/resource"),
                ("IPv6 with query https://[2001:db8::1]:8080/api?param=value&other=123", "https://[2001:db8::1]:8080/api?param=value&other=123"),
                ("IPv6 compressed http://[2001:db8::]:80/", "http://[2001:db8::]:80/"),
                ("IPv6 multiple zeros http://[2001:0:0:0:0:0:0:1]", "http://[2001:0:0:0:0:0:0:1]"),
                ("IPv6 link-local https://[fe80::1234:5678:9abc]", "https://[fe80::1234:5678:9abc]"),
                ("IPv6 multicast http://[ff02::1]/stream", "http://[ff02::1]/stream"),
                ("IPv6 in markdown [link](http://[2001:db8::1]/docs)", "http://[2001:db8::1]/docs"),
                ("./spaces-end.   ", "./spaces-end"),
                ("./space middle", "./space middle"),
                ("../test folder/file.txt", "../test folder/file.txt"),
                ("/tmp/test folder/file.txt", "/tmp/test folder/file.txt"),
                ("/tmp/test  folder/file.txt", "/tmp/test"),
                ("diff --git a/src/font/shaper/harfbuzz.zig b/src/font/shaper/harfbuzz.zig", "a/src/font/shaper/harfbuzz.zig"),
                ("/tmp/foo /tmp/bar", "/tmp/foo"),
                ("/tmp/foo.txt /tmp/bar.txt", "/tmp/foo.txt"),
                ("src/config/url.zig", "src/config/url.zig"),
                ("app/folder/file.rb:1", "app/folder/file.rb:1"),
                ("modified:   src/config/url.zig", "src/config/url.zig"),
                ("lib/retty/terminal.zig:42:10", "lib/retty/terminal.zig:42:10"),
                ("some-pkg/src/file.txt more text", "some-pkg/src/file.txt"),
                ("src/foo.c,baz.txt", "src/foo.c"),
                ("~/foo/bar.txt", "~/foo/bar.txt"),
                ("open ~/Documents/notes.md please", "~/Documents/notes.md"),
                ("~/.config/retty/config", "~/.config/retty/config"),
                ("directory: ~/src/retty-org/retty", "~/src/retty-org/retty"),
                ("$HOME/src/config/url.zig", "$HOME/src/config/url.zig"),
                ("project dir: $PWD/src/retty/main.zig", "$PWD/src/retty/main.zig"),
                ("foo/$BAR/baz", "foo/$BAR/baz"),
                (".foo/bar/$VAR", ".foo/bar/$VAR"),
                (".config/retty/config", ".config/retty/config"),
                ("loaded from .local/share/retty/state.db now", ".local/share/retty/state.db"),
                ("../some/where", "../some/where"),
                ("  - shared/src/foo/SomeItem.m:12, shared/src/", "shared/src/foo/SomeItem.m:12"),
                ("foo.local/share", "foo.local/share"),
                ("2024/report.txt", "2024/report.txt"),
                ("./foo bar,baz", "./foo bar"),
                ("/tmp/foo bar,baz", "/tmp/foo bar"),
                ("./.config/retty: Needs upstream (main)", "./.config/retty"),
                ("./Downloads: Operation not permitted", "./Downloads"),
                ("See /etc/hosts.", "/etc/hosts"),
                ("Wrote ./out/report.pdf.", "./out/report.pdf"),
                ("Edit src/config/url.zig.", "src/config/url.zig"),
                ("Loading /usr/share/foo...", "/usr/share/foo"),
                ("Shift+Cmd+click ~/.config/retty/config again.", "~/.config/retty/config"),
                ("Is it in /etc/hosts?", "/etc/hosts"),
                ("Did you edit src/main.zig?", "src/main.zig"),
                ("Edit ./config.toml!", "./config.toml"),
                ("see /etc/hosts; then reload", "/etc/hosts"),
                ("./foo bar! wow", "./foo bar"),
                ("cd ../..", "../.."),
                ("cd ../../..", "../../.."),
                ("ls /tmp/..", "/tmp/.."),
                ("ls ~/.", "~/."),
            ] {
                let start = input.find(expected).expect("expected text is in the input");
                for x in [start, start + expected.len() - 1] {
                    assert_eq!(double_click_at(input, x), expected, "{input} at {x}");
                }
            }
            for (input, x, expected) in [
                ("foo$BAR/baz.txt", 0, "foo"),
                ("foo$BAR/baz.txt", 4, "BAR/baz.txt"),
                ("// foo bar", 3, "foo"),
                ("see foo/bar.", 4, "foo/bar."),
            ] {
                assert_eq!(double_click_at(input, x), expected, "{input} at {x}");
            }
        });
    });
}

fn selections(suite: &mut Suite) {
    suite.test("selection-soft-wrap", || {
        let mut t = T::new(5, 4);
        t.feed("abcdefgh\r\nnext");
        select(&mut t, (0, 0), (2, 1), true);
        assert_eq!(t.term.selected_text(true), "abcdefgh");
        t.term.clear_selection();
        assert!(t.term.selection().is_none());
    });

    type Case = (&'static str, &'static str, (usize, usize), (usize, usize), bool, &'static str);
    let cases: [Case; 15] = [
        ("no-trim", "1AB  \r\n2EFGH\r\n3IJKL", (0, 0), (2, 1), false, "1AB\n2EF"),
        ("trailing-blank-lines", "1AB\r\n2EF", (0, 0), (4, 4), false, "1AB\n2EF"),
        ("blank-middle-line", "1AB\r\n   \r\n2EF", (0, 0), (2, 2), false, "1AB\n\n2EF"),
        ("only-spaces", "1    \r\n2EF", (1, 0), (4, 0), false, "    "),
        ("empty-line", "1AB\r\n\r\n2EFGH", (0, 0), (2, 2), true, "1AB\n\n2EF"),
        ("soft-wrap", "1ABCD2EFGH3IJKL", (0, 1), (2, 2), true, "2EFGH3IJ"),
        ("wide", "1A⚡", (0, 0), (3, 0), true, "1A⚡"),
        ("wide-left-half", "1A⚡", (0, 0), (2, 0), true, "1A⚡"),
        ("wide-right-half", "1A⚡", (3, 0), (3, 0), true, "⚡"),
        ("wide-header", "1ABC⚡", (0, 0), (0, 1), true, "1ABC⚡"),
        ("zwj", "\x1b[?2027h👨\u{200d}", (0, 0), (1, 0), true, "👨\u{200d}"),
        ("combining", "\x1b[?2027he\u{301}x", (0, 0), (0, 0), true, "e\u{301}"),
        ("zwj-then-text", "\x1b[?2027h👩\u{200d}💻ABC", (0, 0), (4, 0), true, "👩\u{200d}💻ABC"),
        ("skin-tone-then-text", "\x1b[?2027h👍🏽AB", (0, 0), (3, 0), true, "👍🏽AB"),
        ("history", "1A\r\n2B\r\n3C\r\n4D\r\n5E\r\n6F\r\n7G", (0, 0), (1, 6), true, "1A\n2B\n3C\n4D\n5E\n6F\n7G"),
    ];
    for (name, input, start, end, trim, expected) in cases {
        suite.test(format!("selection-text/{name}"), move || {
            let mut t = T::new(5, 5);
            t.feed(input);
            select(&mut t, start, end, trim);
            assert_eq!(t.term.selected_text(true), expected);
        });
    }

    for (name, end, expected) in
        [("padded-line", (2, 1), "1AB  \n2EF"), ("trailing-blank-lines", (4, 4), "1AB  \n2EFGH")]
    {
        suite.test(format!("copy-keeps-trailing-spaces/{name}"), move || {
            let mut t = T::new(5, 5);
            t.feed("1AB  \r\n2EFGH");
            select(&mut t, (0, 0), end, false);
            assert_eq!(t.term.selected_text(false), expected);
        });
    }

    suite.test("selection-tracks-scrollback", || {
        let mut t = T::new(8, 3);
        t.feed("one\r\ntwo\r\nthree");
        select(&mut t, (0, 1), (2, 1), true);
        assert_eq!(t.term.selected_text(true), "two");
        t.feed("\r\nfour\r\nfive");
        assert_eq!(t.term.selected_text(true), "two");
    });
}

fn selection_edits(suite: &mut Suite) {
    let cases = [
        ("overwrite-outside", "\x1b[2;1HX", Some("hello")),
        ("overwrite-inside", "\x1b[1;2HX", Some("hXllo")),
        ("erase-inside", "\x1b[1;2H\x1b[X", Some("h llo")),
        ("erase-first-cell", "\x1b[1;1H\x1b[X", Some(" ello")),
        ("erase-last-cell", "\x1b[1;5H\x1b[X", Some("hell")),
        ("erase-line-from-last-cell", "\x1b[1;5H\x1b[K", Some("hell")),
        ("erase-after", "\x1b[1;6H\x1b[X", Some("hello")),
        ("erase-line-after", "\x1b[1;6H\x1b[K", Some("hello")),
        ("erase-screen", "\x1b[2J", Some("")),
        ("soft-reset", "\x1b[!p", Some("hello")),
        ("reset", "\x1bc", None),
    ];
    for (name, command, expected) in cases {
        suite.test(format!("selection-editing/{name}"), move || {
            let mut t = fixture();
            t.feed("hello");
            select(&mut t, (0, 0), (4, 0), true);
            t.feed(command);
            assert_eq!(t.term.selection().is_some(), expected.is_some());
            if let Some(expected) = expected {
                assert_eq!(t.term.selected_text(true), expected);
            }
        });
    }

    let cases = [
        ("dch-before", "\x1b[1;1H\x1b[P", "de"),
        ("dch-inside", "\x1b[1;4H\x1b[P", "ce"),
        ("dch-after", "\x1b[1;5H\x1b[P", "cd"),
        ("dch-other-row", "\x1b[2;1H\x1b[P", "cd"),
        ("ich-before", "\x1b[1;1H\x1b[@", "bc"),
        ("ich-after", "\x1b[1;5H\x1b[@", "cd"),
        ("decdc-before", "\x1b[1;1H\x1b['~", "de"),
        ("decic-before", "\x1b[1;1H\x1b['}", "bc"),
        ("dch-margins-before", "\x1b[?69h\x1b[1;6s\x1b[1;1H\x1b[P", "de"),
        ("ich-margins-before", "\x1b[?69h\x1b[1;6s\x1b[1;1H\x1b[@", "bc"),
        ("su-margins", "\x1b[?69h\x1b[1;6s\x1b[S", "ij"),
        ("wide-second-half-on-start", "\x1b[1;2H界", "d"),
        ("wide-on-end", "\x1b[1;4H界", "c界"),
        ("wide-before", "\x1b[1;1H界", "cd"),
        ("wide-after", "\x1b[1;5H界", "cd"),
    ];
    for (name, command, expected) in cases {
        suite.test(format!("selection-character-editing/{name}"), move || {
            let mut t = fixture();
            t.feed("abcdef\r\nghijkl");
            select(&mut t, (2, 0), (3, 0), true);
            assert_eq!(t.term.selected_text(true), "cd");
            t.feed(command);
            assert!(t.term.selection().is_some());
            assert_eq!(t.term.selected_text(true), expected);
        });
    }

    for (name, column, expected) in [("grapheme-vs16-covered", 1, ""), ("grapheme-vs16-next", 2, "C")] {
        suite.test(format!("selection-covered-by-widening/{name}"), move || {
            let mut t = fixture();
            t.feed("\x1b[?2027h❤BC\x1b[1;2H");
            select(&mut t, (column, 0), (column, 0), true);
            t.feed("\u{fe0f}");
            assert!(t.at(1, 0).is_spacer());
            assert!(t.term.selection().is_some());
            assert_eq!(t.term.selected_text(true), expected);
        });
    }

    for (name, cell, expected) in
        [("old-cell", (19, 0), "❤\u{fe0f}"), ("new-right-half", (1, 1), ""), ("after-new-cells", (2, 1), "Z")]
    {
        suite.test(format!("selection-covered-by-wrapped-widening/{name}"), move || {
            let mut t = fixture();
            t.feed("\x1b[?2027h\x1b[2;1HXYZ\x1b[1;20H❤");
            select(&mut t, cell, cell, true);
            t.feed("\u{fe0f}");
            assert!(t.at(1, 1).is_spacer());
            assert!(t.term.selection().is_some());
            assert_eq!(t.term.selected_text(true), expected);
        });
    }

    suite.test("single-cell-selection-erased", || {
        let mut t = fixture();
        t.feed("hello");
        select(&mut t, (2, 0), (2, 0), true);
        assert_eq!(t.term.selected_text(true), "l");
        t.feed("\x1b[1;3H\x1b[X");
        assert!(t.term.selection().is_some());
        assert_eq!(t.term.selected_text(true), "");
    });

    suite.test("selection-history-eviction", || {
        let mut t = T::new(8, 2);
        t.set_history(8);
        for i in 0..12 {
            t.feed(format!("{}{i}", if i > 0 { "\r\n" } else { "" }));
        }
        let six = (0..t.history() + t.lines()).find(|&line| t.row_text(line).trim() == "6").unwrap();
        select(&mut t, (0, six), (0, six), true);
        assert_eq!(t.term.selected_text(true), "6");
        let (mut shifted, mut evicted) = (false, false);
        for i in 12..32 {
            t.feed(format!("\r\n{i}"));
            let first: usize = t.row_text(0).trim().parse().unwrap();
            if first <= 6 {
                assert_eq!(t.term.selected_text(true), "6");
                shifted |= first > 0;
            } else {
                assert!(t.term.selection().is_none());
                evicted = true;
                break;
            }
        }
        assert!(shifted && evicted);
    });
}
