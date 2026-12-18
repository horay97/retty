use retty_app::status::classic::{self, Click};
use retty_app::status::{Content, Palette, Prompt, PromptText, Tab, compose};
use retty_config::{StatusBar, TabStyle, TabTitle};
use retty_terminal::Color;
use retty_tests::term::T;

use crate::support::Suite;

fn tab(title: &str, current: bool, activity: bool, last: bool) -> Tab {
    Tab { title: title.to_owned(), current, activity, last }
}

fn draw(content: &Content, settings: &StatusBar, columns: usize) -> T {
    let mut t = T::new(columns, 1);
    t.feed(compose(content, settings, &Palette::NEUTRAL, columns).bytes);
    t
}

fn line(t: &T) -> String {
    (0..t.columns()).map(|column| t.text(t.at(column, 0))).collect()
}

fn background(t: &T, column: usize) -> Color {
    t.at(column, 0).bg
}

fn rgb(color: retty_terminal::Rgb) -> Color {
    Color::Rgb(color.r, color.g, color.b)
}

pub fn register(suite: &mut Suite) {
    suite.area("status", |suite| {
        suite.test("classic-tabs-controls-and-labels", || {
            let (mut window, _) = retty_model::Window::new(std::time::Duration::ZERO);
            window.new_tab();
            let settings = StatusBar { tab_title: TabTitle::LastPart, ..StatusBar::default() };
            let buttons = classic::buttons(&window, &settings, 49, 3, |tab| {
                ("~/src/端末👩‍💻é".into(), tab.id() != window.active_tab().id())
            });
            let ids: Vec<_> = window.tabs().iter().map(|tab| tab.id()).collect();
            let modifier = if cfg!(target_os = "macos") { "⌘" } else { "Alt+" };
            assert_eq!(buttons.len(), 7);
            assert_eq!(buttons[0].click, Click::Close(ids[0]));
            assert_eq!(buttons[1].label, "• 端末👩‍💻é");
            assert_eq!((buttons[2].label.clone(), buttons[2].click), (format!("{modifier}1"), Click::Select(ids[0])));
            assert_eq!(buttons[4].click, Click::Select(ids[1]));
            assert!(buttons[4].active);
            assert_eq!((buttons[5].label.clone(), buttons[5].click), (format!("{modifier}2"), Click::Select(ids[1])));
            assert_eq!(buttons[6].click, Click::New);
            assert_eq!(classic::spans(&buttons), [(ids[0], 0..23), (ids[1], 23..46)]);
            assert_eq!(
                [0.0, 22.9, 23.0, 46.0].map(|x| classic::tab_at(&buttons, x)),
                [Some(ids[0]), Some(ids[0]), Some(ids[1]), None]
            );
            for (hovered, closes) in [(None, [" ", " "]), (Some(ids[0]), ["×", " "]), (Some(ids[1]), [" ", "×"])] {
                let mut t = T::new(49, 1);
                let composed = classic::draw(&buttons, hovered, &Palette::NEUTRAL, 49);
                assert_eq!(composed.chips, 0);
                t.feed(composed.bytes);
                assert_eq!([1, 24].map(|col| t.text(t.at(col, 0))), closes, "{:?}", line(&t));
                assert!(line(&t).contains(&format!("{modifier}2")), "{:?}", line(&t));
                assert_eq!(t.text(t.at(47, 0)), "+");
                assert_eq!(background(&t, 24), rgb(Palette::NEUTRAL.hover));
            }
        });

        suite.test("classic-tabs-hide-for-one-tab-and-number-nine", || {
            let (mut window, _) = retty_model::Window::new(std::time::Duration::ZERO);
            let numbered = |window: &retty_model::Window, settings: &StatusBar| {
                let buttons = classic::buttons(window, settings, 400, 3, |_| ("sh".into(), false));
                (
                    buttons.len(),
                    buttons.iter().filter(|button| button.label.ends_with(|c: char| c.is_ascii_digit())).count(),
                )
            };
            let settings = StatusBar::default();
            assert_eq!(numbered(&window, &settings), (0, 0));
            for _ in 0..10 {
                window.new_tab();
            }
            assert_eq!(numbered(&window, &settings), (32, 9));
            assert_eq!(numbered(&window, &StatusBar { tab_numbers: false, ..settings }), (23, 0));
        });

        suite.test("classic-tabs-fill-the-bar-with-joining-characters", || {
            let (mut window, _) = retty_model::Window::new(std::time::Duration::ZERO);
            window.new_tab();
            let settings = StatusBar { tab_numbers: false, ..StatusBar::default() };
            for title in [
                "\u{611}",
                "\u{301}\u{200d}x",
                "\u{600}\u{600}-",
                "a\u{1f3fb}",
                "\u{903}x",
                "x\u{600}",
                "a\u{70f}N",
                "a\u{fe0f}b",
            ] {
                let buttons = classic::buttons(&window, &settings, 33, 1, |_| (title.into(), false));
                let mut t = T::new(66, 1);
                t.feed(classic::draw(&buttons, None, &Palette::NEUTRAL, 33).bytes);
                assert_eq!(t.x(), 33, "{title:?}");
            }
        });

        suite.test("classic-tabs-elide-after-a-prepend-character", || {
            let (mut window, _) = retty_model::Window::new(std::time::Duration::ZERO);
            window.new_tab();
            let settings = StatusBar { tab_numbers: false, ..StatusBar::default() };
            for length in 0..40 {
                let title = format!("{}\u{600}\u{600}----------", "a".repeat(length));
                let buttons = classic::buttons(&window, &settings, 25, 1, |_| (title.clone(), false));
                let mut t = T::new(50, 1);
                t.feed(classic::draw(&buttons, None, &Palette::NEUTRAL, 25).bytes);
                assert_eq!(t.x(), 25, "{title:?}");
            }
        });

        suite.test("classic-tabs-overflow", || {
            let (mut window, _) = retty_model::Window::new(std::time::Duration::ZERO);
            for _ in 0..15 {
                window.new_tab();
            }
            window.select(7);
            let settings = StatusBar { tab_flags: false, tab_numbers: false, ..StatusBar::default() };
            for width in 1..220 {
                let buttons = classic::buttons(&window, &settings, width, 3, |_| ("a\x1b[2Jlong title".into(), true));
                assert!(buttons.windows(2).all(|pair| pair[0].span.end <= pair[1].span.start));
                assert_eq!(buttons.last().unwrap().span.end, width);
                assert!(buttons.iter().all(|b| !b.label.contains('\x1b')));
                if width > 3 {
                    assert!(buttons.iter().any(|b| b.active && b.click == Click::Select(window.active_tab().id())));
                }
                if width == 33 {
                    assert_eq!(buttons[0].click, Click::Scroll(window.tabs()[5].id()));
                    assert_eq!(buttons[5].click, Click::Scroll(window.tabs()[8].id()));
                }
                classic::draw(&buttons, None, &Palette::NEUTRAL, width);
            }
        });

        suite.test("classic-tabs-drag-preview-and-cancellation", || {
            let (mut window, _) = retty_model::Window::new(std::time::Duration::ZERO);
            window.new_tab();
            window.new_tab();
            let ids: Vec<_> = window.tabs().iter().map(|tab| tab.id()).collect();
            for unit in [1, 8] {
                let scale = unit as f64;
                let buttons =
                    classic::buttons(&window, &StatusBar::default(), 63 * unit, 3 * unit, |_| ("sh".into(), false));
                let mut drag = classic::Drag::new(ids[1], 29.0 * scale);
                let mut update = |x: Option<f64>| {
                    drag.update(&buttons, x.map(|p| p * scale), 0.5 * scale);
                    (drag.clicked(), drag.target)
                };
                assert_eq!(update(Some(29.3)), (true, None));
                assert_eq!(update(Some(34.0)), (false, None));
                assert_eq!(update(Some(4.0)), (false, Some((ids[0], 0))));
                assert_eq!(update(Some(49.0)), (false, None));
                assert_eq!(update(Some(50.0)), (false, Some((ids[2], 60 * unit))));
                assert_eq!(update(None), (false, None));
                assert_eq!(update(Some(29.0)), (false, None));
                let mut first = classic::Drag::new(ids[0], 8.0 * scale);
                first.update(&buttons, Some(50.0 * scale), 0.5 * scale);
                assert_eq!(first.target, Some((ids[2], 60 * unit)));
                first.update(&buttons, Some(35.0 * scale), 0.5 * scale);
                assert_eq!(first.target, Some((ids[1], 40 * unit)));
            }
        });

        suite.test("tabs-numbers-titles-and-clock", || {
            let content = Content {
                tabs: vec![
                    tab("zsh", false, false, true),
                    tab("vim", true, false, false),
                    tab("top", false, true, false),
                ],
                date: Some("10/12".into()),
                time: Some("19:33".into()),
                ..Content::default()
            };
            let t = draw(&content, &StatusBar::default(), 80);
            let text = line(&t);
            assert!(text.starts_with(" 1:zsh  2:vim  3:top "), "{text:?}");
            assert!(text.ends_with(" 10/12  19:33 "), "{text:?}");
            let palette = Palette::NEUTRAL;
            assert_eq!(background(&t, 0), rgb(palette.last));
            assert_eq!(background(&t, 7), rgb(palette.hover));
            assert_eq!(background(&t, 14), rgb(palette.activity));
            assert_eq!(background(&t, 40), rgb(palette.base));
            assert!((0..80).all(|column| !t.at(column, 0).flags.contains(retty_terminal::Flags::BOLD)));
            let composed = compose(&content, &StatusBar::default(), &Palette::NEUTRAL, 80);
            assert_eq!(composed.tabs, vec![(0..7, 0), (7..14, 1), (14..21, 2)]);
            assert_eq!(composed.chips, 14);
        });

        suite.test("bold-style-marks-flags-in-text", || {
            let settings = StatusBar { active_tab: TabStyle::Bold, tab_numbers: false, ..StatusBar::default() };
            let content = Content {
                tabs: vec![tab("a", false, false, true), tab("b", true, false, false), tab("c", false, true, false)],
                ..Content::default()
            };
            let text = line(&draw(&content, &settings, 40));
            assert!(text.starts_with(" a-  b*  c# "), "{text:?}");
            let quiet = StatusBar { tab_flags: false, ..settings };
            assert!(line(&draw(&content, &quiet, 40)).starts_with(" a  b  c "));
        });

        suite.test("narrow-bar-drops-the-date-then-the-time", || {
            let content = Content {
                tabs: vec![tab("zsh", true, false, false)],
                date: Some("10/12".into()),
                time: Some("19:33".into()),
                ..Content::default()
            };
            let settings = StatusBar::default();
            assert!(line(&draw(&content, &settings, 32)).ends_with(" 10/12  19:33 "));
            let text = line(&draw(&content, &settings, 24));
            assert!(text.ends_with(" 19:33 ") && !text.contains("10/12"), "{text:?}");
            let text = line(&draw(&content, &settings, 16));
            assert!(!text.contains("19:33"), "{text:?}");
        });

        suite.test("crowded-tabs-scroll-to-keep-the-current-one", || {
            let tabs = (0..20).map(|index| tab(&format!("t{index}"), index == 15, false, false)).collect();
            let text = line(&draw(&Content { tabs, ..Content::default() }, &StatusBar::default(), 48));
            assert!(text.contains("16:t15"), "{text:?}");
            assert!(!text.contains("1:t0 "), "{text:?}");
            let tabs = (0..20).map(|index| tab(&format!("t{index}"), index == 15, false, false)).collect();
            let spans =
                compose(&Content { tabs, ..Content::default() }, &StatusBar::default(), &Palette::NEUTRAL, 48).tabs;
            assert!(spans.iter().any(|(_, index)| *index == 15));
            assert!(spans.iter().all(|(columns, _)| columns.end <= 48));
        });

        suite.test("long-titles-are-elided-to-the-width-limit", || {
            let settings = StatusBar { tab_max_width: 12, tab_title: TabTitle::LastPart, ..StatusBar::default() };
            let content = Content { tabs: vec![tab("~/src/retty/crates/", true, false, false)], ..Content::default() };
            let text = line(&draw(&content, &settings, 60));
            assert!(text.starts_with(" 1:crates "), "{text:?}");
            let content = Content { tabs: vec![tab("a-very-long-title", true, false, false)], ..Content::default() };
            let text = line(&draw(&content, &settings, 60));
            assert!(text.starts_with(" 1:a-very-… "), "{text:?}");
        });

        suite.test("prompt-replaces-the-tabs-and-shows-the-cursor", || {
            let content = Content {
                tabs: vec![tab("zsh", true, false, false)],
                prompt: Some(Prompt {
                    label: "rename-tab".into(),
                    text: "build".into(),
                    cursor: 2,
                    anchor: None,
                    note: String::new(),
                }),
                mode: Some("RESIZE"),
                ..Content::default()
            };
            let t = draw(&content, &StatusBar::default(), 50);
            let text = line(&t);
            assert!(text.starts_with(" (rename-tab) build"), "{text:?}");
            assert!(text.ends_with(" RESIZE "), "{text:?}");
            assert!(!text.contains("zsh"));
            assert_eq!(background(&t, 16), rgb(Palette::NEUTRAL.dark));
            assert_eq!(background(&t, 15), rgb(Palette::NEUTRAL.flag));
        });

        suite.test("prompt-selection-is-drawn-inverted", || {
            let prompt =
                Prompt { label: "s".into(), text: "abcd".into(), cursor: 3, anchor: Some(1), note: String::new() };
            assert_eq!(prompt.selection(), Some(1..3));
            assert_eq!(Prompt { anchor: Some(3), ..prompt.clone() }.selection(), None);
            let content = Content { prompt: Some(prompt), ..Content::default() };
            let t = draw(&content, &StatusBar::default(), 30);
            assert!(line(&t).starts_with(" (s) abcd"), "{:?}", line(&t));
            let shades: Vec<_> = (5..10).map(|column| background(&t, column)).collect();
            let (dark, flag) = (rgb(Palette::NEUTRAL.dark), rgb(Palette::NEUTRAL.flag));
            assert_eq!(shades, [flag, dark, dark, dark, flag]);
        });

        suite.test("prompt-reports-where-its-text-is-for-clicks", || {
            let prompt =
                Prompt { label: "s".into(), text: "abcd".into(), cursor: 4, anchor: None, note: String::new() };
            let content = Content { prompt: Some(prompt.clone()), ..Content::default() };
            let shown = compose(&content, &StatusBar::default(), &Palette::NEUTRAL, 30).prompt.expect("a prompt");
            assert_eq!(shown, PromptText { column: 5, first: 0 });
            assert_eq!(
                (shown.index(&prompt, 4), shown.index(&prompt, 5), shown.index(&prompt, 7)),
                (None, Some(0), Some(2))
            );
            let long = Prompt { text: "x".repeat(40), cursor: 40, ..prompt };
            let content = Content { prompt: Some(long), ..Content::default() };
            let shown = compose(&content, &StatusBar::default(), &Palette::NEUTRAL, 30).prompt.expect("a prompt");
            assert_eq!(shown, PromptText { column: 5, first: 17 });
            assert!(compose(&Content::default(), &StatusBar::default(), &Palette::NEUTRAL, 30).prompt.is_none());
        });

        suite.test("prompt-reports-its-cursor-column", || {
            let prompt =
                Prompt { label: "s".into(), text: "a端末b".into(), cursor: 3, anchor: None, note: String::new() };
            let content = Content { prompt: Some(prompt.clone()), ..Content::default() };
            let t = draw(&content, &StatusBar::default(), 30);
            let shown = compose(&content, &StatusBar::default(), &Palette::NEUTRAL, 30).prompt.expect("a prompt");
            assert_eq!(shown.cursor(&prompt), 10);
            assert_eq!(background(&t, 10), rgb(Palette::NEUTRAL.dark), "the cursor is drawn there");
            let long = Prompt { text: "端".repeat(40), cursor: 30, ..prompt };
            let content = Content { prompt: Some(long.clone()), ..Content::default() };
            let t = draw(&content, &StatusBar::default(), 30);
            let shown = compose(&content, &StatusBar::default(), &Palette::NEUTRAL, 30).prompt.expect("a prompt");
            let column = shown.cursor(&long);
            assert!(shown.first > 0 && column < 30, "{shown:?} {column}");
            assert_eq!(background(&t, column), rgb(Palette::NEUTRAL.dark), "a scrolled cursor is drawn there");
            assert_eq!(background(&t, column - 1), rgb(Palette::NEUTRAL.flag));
        });

        suite.test("titles-fill-the-bar-by-their-display-width", || {
            for title in ["\x01", "\x1b[2Jx", "端末の画面", "e\u{301}e\u{301}", "👩‍💻 build"] {
                let content = Content {
                    tabs: vec![tab(title, true, false, false), tab(title, false, true, false)],
                    mode: Some("RESIZE"),
                    time: Some("19:33".into()),
                    ..Content::default()
                };
                for columns in [7, 16, 31] {
                    let mut wide = T::new(3 * columns, 1);
                    wide.feed(compose(&content, &StatusBar::default(), &Palette::NEUTRAL, columns).bytes);
                    assert_eq!(wide.x(), columns, "{title:?} in {columns} columns");
                }
            }
        });

        suite.test("prompt-text-is-placed-and-clicked-by-display-width", || {
            let prompt =
                Prompt { label: "s".into(), text: "端末ab".into(), cursor: 4, anchor: None, note: String::new() };
            let content = Content { prompt: Some(prompt.clone()), ..Content::default() };
            let mut wide = T::new(60, 1);
            let composed = compose(&content, &StatusBar::default(), &Palette::NEUTRAL, 30);
            wide.feed(&composed.bytes);
            assert_eq!(wide.x(), 30);
            let shown = composed.prompt.expect("a prompt");
            assert_eq!(shown, PromptText { column: 5, first: 0 });
            let index = |column| shown.index(&prompt, column);
            assert_eq!(
                [index(5), index(6), index(7), index(8), index(9), index(10)].map(Option::unwrap),
                [0, 0, 1, 1, 2, 3]
            );
            let long = Prompt { text: "界".repeat(30), cursor: 30, ..prompt };
            let content = Content { prompt: Some(long.clone()), ..Content::default() };
            let composed = compose(&content, &StatusBar::default(), &Palette::NEUTRAL, 30);
            let mut wide = T::new(60, 1);
            wide.feed(&composed.bytes);
            assert_eq!(wide.x(), 30);
            assert_eq!(composed.prompt.expect("a prompt"), PromptText { column: 5, first: 19 });
        });

        suite.test("prompt-note-sits-at-the-right-end", || {
            let content = Content {
                prompt: Some(Prompt {
                    label: "search".into(),
                    text: "needle".into(),
                    cursor: 6,
                    anchor: None,
                    note: "[aa] 3/12".into(),
                }),
                time: Some("19:33".into()),
                ..Content::default()
            };
            let text = line(&draw(&content, &StatusBar::default(), 60));
            assert!(text.starts_with(" (search) needle "), "{text:?}");
            assert!(text.ends_with(" [aa] 3/12  19:33 "), "{text:?}");
        });
    });
}
