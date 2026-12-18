#![no_main]

use libfuzzer_sys::fuzz_target;
use retty_app::status::{Composed, Content, Palette, Prompt, Tab, classic, compose};
use retty_config::{StatusBar, TabStyle, TabTitle};
use retty_model::Window;
use retty_tests::term::T;
use std::ops::Range;
use std::time::Duration;

fn drawn(composed: &Composed, columns: usize) {
    let mut t = T::new(3 * columns + 8, 1);
    t.feed(&composed.bytes);
    assert_eq!(t.x(), columns, "the bar took {} of {columns} columns", t.x());
    let mut narrow = T::new(columns, 1);
    narrow.feed(&composed.bytes);
    assert_eq!(narrow.history(), 0);
}

fn ordered(spans: impl Iterator<Item = Range<usize>>, columns: usize) {
    let mut end = 0;
    for span in spans {
        assert!(end <= span.start && span.start <= span.end && span.end <= columns, "{span:?} after {end}");
        end = span.end;
    }
}

fuzz_target!(|data: &[u8]| {
    let [columns, flags, style, cursor, anchor, rest @ ..] = data else { return };
    let text = String::from_utf8_lossy(&rest[..rest.len().min(2048)]);
    let parts: Vec<&str> = text.split('\n').collect();
    let columns = 1 + usize::from(*columns);
    let settings = StatusBar {
        active_tab: [TabStyle::Filled, TabStyle::Inverted, TabStyle::Underline, TabStyle::Bold]
            [usize::from(*style % 4)],
        tab_numbers: flags & 1 != 0,
        tab_flags: flags & 2 != 0,
        tab_title: if flags & 4 != 0 { TabTitle::LastPart } else { TabTitle::Full },
        tab_max_width: u32::from(*style >> 2),
        ..StatusBar::default()
    };
    let tabs: Vec<Tab> = parts
        .iter()
        .take(24)
        .enumerate()
        .map(|(i, title)| Tab {
            title: (*title).to_owned(),
            current: i == usize::from(*cursor) % parts.len().min(24),
            activity: (anchor >> (i % 8)) & 1 != 0,
            last: i == usize::from(*anchor) % parts.len().min(24),
        })
        .collect();
    let prompt = (flags & 8 != 0).then(|| Prompt {
        label: parts[0].to_owned(),
        text: parts.get(1).copied().unwrap_or_default().to_owned(),
        cursor: usize::from(*cursor),
        anchor: (flags & 16 != 0).then_some(usize::from(*anchor)),
        note: parts.get(2).copied().unwrap_or_default().to_owned(),
    });
    let content = Content {
        tabs,
        mode: (flags & 32 != 0).then_some("RESIZE"),
        prompt,
        date: (flags & 64 != 0).then(|| "16/12".to_owned()),
        time: (flags & 128 != 0).then(|| "12:34".to_owned()),
    };
    let composed = compose(&content, &settings, &Palette::NEUTRAL, columns);
    drawn(&composed, columns);
    ordered(composed.tabs.iter().map(|(span, _)| span.clone()), columns);
    assert!(composed.chips <= columns);
    if let Some(shown) = composed.prompt {
        assert!(shown.column <= columns);
    }

    let (mut window, _) = Window::new(Duration::ZERO);
    for _ in 1..parts.len().min(24) {
        window.new_tab();
    }
    window.select(usize::from(*cursor) % window.tabs().len());
    let titles: Vec<_> = window.tabs().iter().map(|tab| tab.id()).zip(&parts).collect();
    let title = |tab: &retty_model::Tab| {
        let text = titles.iter().find(|(id, _)| *id == tab.id()).map_or("", |(_, text)| **text);
        (text.to_owned(), flags & 2 != 0)
    };
    let icon = 1 + usize::from(*style % 4);
    let buttons = classic::buttons(&window, &settings, columns, icon, title);
    ordered(buttons.iter().map(|button| button.span.clone()), columns);
    let hovered = classic::tab_at(&buttons, f64::from(*anchor));
    drawn(&classic::draw(&buttons, hovered, &Palette::NEUTRAL, columns), columns);
});
