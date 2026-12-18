use std::time::{Duration, Instant};

use retty_app::layout::Placement;
use retty_app::scrollbar::Scrollbar;
use retty_config::ScrollbarVisibility::{self, Always, Automatic, Hidden};
use retty_terminal::Terminal;

use crate::support::Suite;

const CELL: (u32, u32) = (10, 10);

fn pane(width: u32, height: u32) -> Placement {
    Placement { clip: [0, 0, width, height], origin: (0, 0), size: (width, height), grid: (10, 20) }
}

/// A ten-line terminal with `history` rows of scrollback.
fn terminal(history: usize) -> Terminal {
    let mut terminal = Terminal::new(10, 20, 10_000);
    terminal.advance("line\r\n".repeat(history + 9).as_bytes());
    assert_eq!(terminal.screen().grid.history(), history);
    terminal
}

fn updated(terminal: &Terminal, pane: Placement, cell: (u32, u32), visibility: ScrollbarVisibility) -> Scrollbar {
    let mut scrollbar = Scrollbar::default();
    scrollbar.update(terminal, pane, cell, visibility, Instant::now());
    scrollbar
}

fn thumb(scrollbar: &Scrollbar) -> [u32; 4] {
    scrollbar.draw(Instant::now(), true).unwrap().0
}

pub fn register(suite: &mut Suite) {
    suite.area("scrollbar", |suite| {
        suite.test("hides-without-scrollback-room-or-the-setting", || {
            let shown = |terminal: &Terminal, pane, visibility| {
                updated(terminal, pane, CELL, visibility).draw(Instant::now(), true).is_some()
            };
            let mut scrolled = terminal(90);
            assert!(shown(&scrolled, pane(200, 100), Always));
            assert!(!shown(&scrolled, pane(200, 100), Hidden));
            assert!(!shown(&scrolled, pane(2, 100), Always));
            assert!(!shown(&scrolled, pane(200, 1), Always));
            assert!(!shown(&terminal(0), pane(200, 100), Always));
            scrolled.advance(b"\x1b[?1049h");
            assert!(!shown(&scrolled, pane(200, 100), Always));
        });

        suite.test("thumb-follows-the-viewport", || {
            let mut terminal = terminal(90);
            let mut scrollbar = updated(&terminal, pane(200, 100), CELL, Always);
            assert_eq!(thumb(&scrollbar), [195, 90, 5, 10]);
            assert_eq!(scrollbar.draw(Instant::now(), false), Some(([196, 90, 3, 10], 150, None)));
            for (row, y) in [(0, 0), (45, 45), (89, 89)] {
                terminal.scroll_viewport_to(row);
                scrollbar.update(&terminal, pane(200, 100), CELL, Always, Instant::now());
                assert_eq!(thumb(&scrollbar), [195, y, 5, 10], "row {row}");
            }
        });

        suite.test("thumb-height-is-the-screens-share-within-bounds", || {
            let height = |history, cell| thumb(&updated(&terminal(history), pane(200, 100), cell, Always))[3];
            assert_eq!(height(10, CELL), 50);
            assert_eq!(height(990, CELL), 10);
            assert_eq!(height(990, (10, 80)), 50);
        });

        suite.test("grab-is-the-offset-inside-the-thumb", || {
            let scrollbar = updated(&terminal(90), pane(200, 100), CELL, Always);
            assert_eq!(scrollbar.grab(196.0, 95.5), Some(5));
            assert_eq!(scrollbar.grab(196.0, 90.0), Some(0));
            assert_eq!(scrollbar.grab(196.0, 89.9), None);
            assert_eq!(scrollbar.grab(196.0, 100.0), None);
            assert_eq!(scrollbar.grab(194.9, 95.0), None);
            assert!(scrollbar.at_edge(195.0, 0.0));
            assert!(!scrollbar.at_edge(195.0, 100.0));
            assert!(!scrollbar.at_edge(194.9, 50.0));
        });

        suite.test("dragging-moves-the-viewport-within-the-scrollback", || {
            let mut terminal = terminal(90);
            let mut scrollbar = updated(&terminal, pane(200, 100), CELL, Always);
            let grab = scrollbar.grab(196.0, 95.0).unwrap();
            for (y, row) in [(5.0, 0), (50.0, 45), (-50.0, 0), (200.0, 90)] {
                scrollbar.drag(&mut terminal, y, grab);
                scrollbar.update(&terminal, pane(200, 100), CELL, Always, Instant::now());
                assert_eq!(terminal.viewport_top(), row, "y {y}");
            }
            assert!(terminal.is_viewport_at_bottom());
        });

        suite.test("dragging-within-a-pixel-keeps-the-viewport", || {
            let mut terminal = terminal(990);
            terminal.scroll_viewport_to(500);
            let scrollbar = updated(&terminal, pane(200, 100), CELL, Always);
            assert_eq!(thumb(&scrollbar), [195, 45, 5, 10]);
            let grab = scrollbar.grab(196.0, 50.0).unwrap();
            scrollbar.drag(&mut terminal, 50.7, grab);
            assert_eq!(terminal.viewport_top(), 500);
            scrollbar.drag(&mut terminal, 51.0, grab);
            assert_eq!(terminal.viewport_top(), 506);
        });

        suite.test("automatic-thumb-fades-after-the-viewport-moves", || {
            let start = Instant::now();
            let at = |millis| start + Duration::from_millis(millis);
            let mut terminal = terminal(90);
            let mut scrollbar = Scrollbar::default();
            scrollbar.update(&terminal, pane(200, 100), CELL, Automatic, start);
            assert_eq!(scrollbar.draw(start, false), None);
            terminal.scroll_viewport_to(45);
            scrollbar.update(&terminal, pane(200, 100), CELL, Automatic, start);
            assert_eq!(scrollbar.draw(start, false), Some(([196, 45, 3, 10], 150, Some(at(1000)))));
            let (_, alpha, next) = scrollbar.draw(at(1125), false).unwrap();
            assert_eq!(alpha, 75);
            assert!(next.is_some_and(|next| next > at(1125) && next < at(1250)));
            assert_eq!(scrollbar.draw(at(1250), false), None);
            assert_eq!(scrollbar.draw(at(1250), true), Some(([195, 45, 5, 10], 200, None)));
            scrollbar.update(&terminal, pane(200, 100), CELL, Automatic, at(2000));
            assert_eq!(scrollbar.draw(at(2000), false), None);
            terminal.scroll_viewport_to(0);
            scrollbar.update(&terminal, pane(200, 100), CELL, Automatic, at(2000));
            assert_eq!(scrollbar.draw(at(2000), false).map(|(_, alpha, _)| alpha), Some(150));
        });
    });
}
