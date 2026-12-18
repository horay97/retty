use std::time::{Duration, Instant};

use retty_model::{
    Action, Axis, Chord, ChordKey, Direction, Effect, Key, Mode, NamedKey, Node, Outcome, PREFIX_TIMEOUT, PaneId,
    Prefix, Rect, Space, Window,
};

use crate::support::Suite;

const KEEP: Duration = Duration::from_secs(60);

fn space(width: u32, height: u32) -> Space {
    Space { width, height, min_width: 100, min_height: 100 }
}

fn wide() -> Space {
    space(800, 500)
}

fn spawned(effects: &[Effect]) -> PaneId {
    match effects {
        [Effect::Spawn { pane, .. }] => *pane,
        other => panic!("expected one spawn, got {other:?}"),
    }
}

fn window() -> (Window, PaneId) {
    let (window, effects) = Window::new(KEEP);
    assert!(matches!(effects[..], [Effect::Spawn { from: None, .. }]));
    let first = spawned(&effects);
    (window, first)
}

fn split(window: &mut Window, direction: Direction) -> PaneId {
    let from = window.active_pane();
    let effects = window.split(direction, wide());
    assert_eq!(effects, [Effect::Spawn { pane: spawned(&effects), from: Some(from) }]);
    spawned(&effects)
}

fn new_tab(window: &mut Window) -> PaneId {
    spawned(&window.new_tab())
}

fn rects(window: &Window, space: Space) -> Vec<Rect> {
    let layout = window.active_tab().layout(space);
    window.active_tab().panes().iter().map(|&pane| layout.pane(pane).unwrap()).collect()
}

fn press(prefix: &mut Prefix, keys: &[Key], now: Instant) -> Vec<Outcome> {
    keys.iter().map(|&key| prefix.press(key, now)).collect()
}

pub fn register(suite: &mut Suite) {
    suite.area("model", |suite| {
        suite.test("split-lays-panes-side-by-side", || {
            let (mut window, first) = window();
            let second = split(&mut window, Direction::Right);
            assert_eq!(window.active_pane(), second);
            assert_eq!(window.active_tab().panes(), [first, second]);
            assert_eq!(rects(&window, wide()), [Rect::new(0, 0, 399, 500), Rect::new(400, 0, 400, 500)]);
            let layout = window.active_tab().layout(wide());
            assert_eq!(layout.borders.len(), 1);
            assert_eq!((layout.borders[0].rect, layout.borders[0].axis), (Rect::new(399, 0, 1, 500), Axis::Horizontal));
            split(&mut window, Direction::Right);
            assert_eq!(
                rects(&window, wide()),
                [Rect::new(0, 0, 399, 500), Rect::new(400, 0, 199, 500), Rect::new(600, 0, 200, 500)],
                "the same axis shares the split pane's space instead of nesting"
            );
            assert!(matches!(window.active_tab().root(), Node::Split(split) if split.children.len() == 3));
        });

        suite.test("split-direction-places-the-new-pane", || {
            for (direction, axis, first) in [
                (Direction::Left, Axis::Horizontal, true),
                (Direction::Right, Axis::Horizontal, false),
                (Direction::Up, Axis::Vertical, true),
                (Direction::Down, Axis::Vertical, false),
            ] {
                let (mut window, original) = window();
                let new = split(&mut window, direction);
                let expected = if first { [new, original] } else { [original, new] };
                assert_eq!(window.active_tab().panes(), expected, "{direction:?}");
                assert!(
                    matches!(window.active_tab().root(), Node::Split(split) if split.axis == axis),
                    "{direction:?}"
                );
            }
        });

        suite.test("split-keeps-the-minimum", || {
            let (mut window, _) = window();
            assert_eq!(spawned(&window.split(Direction::Right, space(250, 500))), window.active_pane());
            assert!(window.split(Direction::Right, space(250, 500)).is_empty(), "125 pixels cannot halve");
            assert!(window.split(Direction::Down, space(250, 150)).is_empty());
            assert_eq!(window.active_tab().panes().len(), 2);
        });

        suite.test("layout-gives-small-panes-their-minimum", || {
            let (mut window, _) = window();
            split(&mut window, Direction::Right);
            split(&mut window, Direction::Right);
            assert_eq!(
                rects(&window, space(320, 100)),
                [Rect::new(0, 0, 118, 100), Rect::new(119, 0, 100, 100), Rect::new(220, 0, 100, 100)]
            );
            assert_eq!(rects(&window, space(200, 100)).iter().map(|rect| rect.width).sum::<u32>(), 198, "squeezed");
        });

        suite.test("focus-follows-recent-use", || {
            let (mut window, first) = window();
            let second = split(&mut window, Direction::Right);
            let third = split(&mut window, Direction::Right);
            assert!(window.focus(first) && window.focus(second));
            assert!(!window.focus(second), "already focused");
            assert!(window.close_pane(second, Instant::now()).is_empty());
            assert_eq!(window.active_pane(), first, "back to the pane focused before");
            assert!(window.cycle(1));
            assert_eq!(window.active_pane(), third);
            assert!(window.cycle(1));
            assert_eq!(window.active_pane(), first, "wraps around");
            assert!(window.cycle(-1));
            assert_eq!(window.active_pane(), third);
        });

        suite.test("focus-towards-prefers-the-recent-neighbor", || {
            let (mut window, left) = window();
            let top = split(&mut window, Direction::Right);
            let bottom = split(&mut window, Direction::Down);
            assert!(window.focus(left));
            assert!(window.focus_towards(Direction::Right, wide()));
            assert_eq!(window.active_pane(), bottom);
            assert!(window.focus(top) && window.focus(left));
            assert!(window.focus_towards(Direction::Right, wide()));
            assert_eq!(window.active_pane(), top);
            assert!(window.focus_towards(Direction::Down, wide()));
            assert_eq!(window.active_pane(), bottom);
            assert!(!window.focus_towards(Direction::Right, wide()), "nothing there");
            assert!(window.focus_towards(Direction::Left, wide()));
            assert_eq!(window.active_pane(), left);
        });

        suite.test("resize-moves-the-nearest-border", || {
            let (mut window, first) = window();
            split(&mut window, Direction::Right);
            assert!(window.resize(Direction::Right, 20, wide()));
            assert_eq!(rects(&window, wide())[0].width, 419, "the last pane moves the border before it");
            assert!(window.focus(first) && window.resize(Direction::Left, 20, wide()));
            assert_eq!(rects(&window, wide())[0].width, 399);
            assert!(!window.resize(Direction::Down, 20, wide()), "no split that way");
            assert!(!window.resize(Direction::Right, 400, wide()), "would squeeze the other pane");
            assert_eq!(rects(&window, wide())[0].width, 399);
        });

        suite.test("drag-stops-at-the-minimum", || {
            let (mut window, _) = window();
            split(&mut window, Direction::Right);
            split(&mut window, Direction::Down);
            let layout = window.active_tab().layout(wide());
            let border = layout.border_at(400, 100, 3).unwrap().clone();
            assert_eq!(border.axis, Axis::Horizontal);
            assert_eq!(layout.border_at(400, 251, 3).map(|border| border.axis), Some(Axis::Horizontal), "nearest");
            assert_eq!(layout.border_at(401, 250, 3).map(|border| border.axis), Some(Axis::Vertical), "nearest");
            assert_eq!(layout.border_at(600, 250, 3).map(|border| border.axis), Some(Axis::Vertical));
            assert!(layout.border_at(410, 100, 3).is_none());
            assert!(window.drag(&border, 1000, wide()));
            assert_eq!(rects(&window, wide())[0].width, 699);
            assert!(!window.drag(&border, 10, wide()), "already there");
            assert!(window.drag(&border, -1000, wide()));
            assert_eq!(rects(&window, wide())[0].width, 100);
        });

        suite.test("tabs-reorder-keeps-focus-splits-and-saved-order", || {
            let (mut window, first) = window();
            window.rename("one");
            let second = new_tab(&mut window);
            let split_pane = split(&mut window, Direction::Right);
            window.rename("two");
            let third = new_tab(&mut window);
            window.rename("three");
            let ids: Vec<_> = window.tabs().iter().map(|tab| tab.id()).collect();
            let order = |w: &Window| w.tabs().iter().map(|t| t.title().unwrap().to_owned()).collect::<Vec<_>>();
            assert!(window.move_tab(ids[0], ids[2]));
            assert_eq!(order(&window), ["two", "three", "one"]);
            assert_eq!((window.active_pane(), window.previous_index()), (third, Some(0)));
            assert!(window.move_tab(ids[2], ids[1]));
            assert_eq!(order(&window), ["three", "two", "one"]);
            assert_eq!((window.active_index(), window.previous_index()), (0, Some(1)));
            assert_eq!(window.active_pane(), third);
            assert_eq!(window.tabs()[1].panes(), [second, split_pane]);
            assert_eq!(window.tabs()[2].panes(), [first]);
            let saved = window.saved();
            let restored = Window::restore(saved, KEEP).unwrap().window;
            assert_eq!(order(&restored), order(&window));
            assert_eq!((restored.active_index(), restored.previous_index()), (0, Some(1)));
            assert_eq!(restored.tabs()[1].panes().len(), 2);
            assert!(!window.move_tab(ids[1], ids[1]));
            window.close_tab(1, Instant::now());
            assert!(!window.move_tab(ids[1], ids[2]));
            assert!(!window.move_tab(ids[2], ids[1]));
            assert!(window.reopen(wide()));
            assert_eq!(window.active_pane(), split_pane);
            assert_eq!(order(&window), ["three", "two", "one"]);
        });

        suite.test("tabs-select-rename-and-close", || {
            let (mut window, _) = window();
            let first = window.active_tab().id();
            new_tab(&mut window);
            let second = window.active_tab().id();
            new_tab(&mut window);
            let third = window.active_tab().id();
            assert!(window.previous_tab());
            assert_eq!(window.active_tab().id(), second);
            assert!(window.last_tab());
            assert_eq!(window.active_tab().id(), third);
            assert!(window.next_tab());
            assert_eq!(window.active_tab().id(), first, "wraps around");
            assert!(!window.select(99) && !window.select(0));
            window.rename("  work  ");
            assert_eq!(window.active_tab().title(), Some("work"));
            window.rename(" ");
            assert_eq!(window.active_tab().title(), None);

            let now = Instant::now();
            assert!(window.close_tab(1, now).is_empty());
            assert_eq!(window.tabs().iter().map(|tab| tab.id()).collect::<Vec<_>>(), [first, third]);
            assert_eq!(window.active_tab().id(), first);
            assert!(window.last_tab(), "the previous tab is still open");
            assert!(window.close_active_tab(now).is_empty());
            assert_eq!(window.active_tab().id(), first, "the closed tab was the last one");
            new_tab(&mut window);
            let fourth = window.active_tab().id();
            assert!(window.close_tab(0, now).is_empty());
            assert_eq!(window.active_tab().id(), fourth);
            assert!(!window.last_tab(), "the previous tab was closed");
            assert_eq!(window.close_active_tab(now), [Effect::CloseWindow]);
            assert_eq!(window.tabs().len(), 1);
        });

        suite.test("new-tab-inherits-from-the-active-pane", || {
            let (mut window, first) = window();
            let second = split(&mut window, Direction::Down);
            assert!(window.focus(first));
            let effects = window.new_tab();
            assert_eq!(effects, [Effect::Spawn { pane: spawned(&effects), from: Some(first) }]);
            assert!(window.focus(second));
            assert_eq!(window.active_index(), 0, "focusing a pane selects its tab");
        });

        suite.test("reopen-tab-where-it-was", || {
            let (mut window, _) = window();
            let middle_pane = new_tab(&mut window);
            window.rename("middle");
            let middle = window.active_tab().id();
            new_tab(&mut window);
            let last = window.active_tab().id();
            assert!(window.select(1));
            assert!(!window.can_reopen());
            assert!(window.close_active_tab(Instant::now()).is_empty(), "the session is kept");
            assert_eq!((window.tabs().len(), window.active_tab().id()), (2, last));
            assert!(window.is_closed(middle_pane) && window.sessions().contains(&middle_pane));
            assert!(window.reopen(wide()));
            assert_eq!((window.tabs().len(), window.active_index()), (3, 1));
            assert_eq!(window.active_tab().id(), middle);
            assert_eq!(window.active_tab().title(), Some("middle"));
            assert_eq!(window.tabs()[2].id(), last);
            assert!(window.last_tab());
            assert_eq!(window.active_tab().id(), last);
            assert!(!window.can_reopen() && !window.reopen(wide()));
        });

        suite.test("reopen-pane-restores-the-layout", || {
            let (mut window, _) = window();
            split(&mut window, Direction::Right);
            let closed = split(&mut window, Direction::Down);
            assert!(window.resize(Direction::Up, 30, wide()));
            let before = window.active_tab().clone();
            assert!(window.close_pane(closed, Instant::now()).is_empty());
            assert_ne!(window.active_pane(), closed);
            assert!(window.reopen(wide()));
            assert_eq!(window.active_tab().root(), before.root());
            assert_eq!(window.active_pane(), closed);
        });

        suite.test("reopen-pane-beside-its-neighbor", || {
            let (mut window, first) = window();
            let closed = split(&mut window, Direction::Right);
            window.close_pane(closed, Instant::now());
            let newest = split(&mut window, Direction::Down);
            assert!(window.reopen(wide()));
            assert_eq!(window.active_tab().panes(), [first, closed, newest]);
            assert_eq!(window.active_pane(), closed);

            let (mut window, first) = self::window();
            let closed = split(&mut window, Direction::Right);
            window.close_pane(closed, Instant::now());
            let below = split(&mut window, Direction::Down);
            assert!(window.reopen(space(180, 600)), "too narrow to split, so stacked");
            assert_eq!(window.active_tab().panes(), [first, closed, below]);
            assert!(matches!(window.active_tab().root(), Node::Split(split) if split.axis == Axis::Vertical));
        });

        suite.test("reopen-skips-what-does-not-fit", || {
            let (mut window, _) = window();
            new_tab(&mut window);
            let closed_tab = window.active_tab().id();
            new_tab(&mut window);
            let now = Instant::now();
            window.close_tab(1, now);
            let pane = split(&mut window, Direction::Right);
            window.close_pane(pane, now);
            split(&mut window, Direction::Down);
            let tab = window.active_tab().id();
            assert!(window.reopen(space(150, 150)));
            assert_eq!((window.tabs().len(), window.active_tab().id()), (3, closed_tab));
            assert!(window.can_reopen());
            assert!(window.reopen(wide()));
            assert_eq!((window.active_tab().id(), window.active_pane()), (tab, pane));
            assert_eq!(window.active_tab().panes().len(), 3);
            assert!(!window.can_reopen());
        });

        suite.test("reopen-newest-first-until-expired", || {
            let (mut window, _) = window();
            new_tab(&mut window);
            let second = window.active_tab().id();
            let pane = split(&mut window, Direction::Right);
            let now = Instant::now();
            window.close_pane(pane, now);
            window.close_active_tab(now + Duration::from_secs(1));
            assert_eq!(window.next_expiry(), Some(now + KEEP));
            assert!(window.expire(now + KEEP - Duration::from_millis(1)).is_empty());
            assert!(window.reopen(wide()));
            assert_eq!((window.active_tab().id(), window.active_tab().panes().len()), (second, 1));
            assert_eq!(window.expire(now + KEEP), [Effect::Release(pane)]);
            assert!(!window.reopen(wide()) && window.next_expiry().is_none());
        });

        suite.test("keep-zero-ends-closed-sessions", || {
            let (mut window, _) = window();
            let pane = split(&mut window, Direction::Right);
            let tab_pane = new_tab(&mut window);
            let now = Instant::now();
            window.close_pane(pane, now);
            window.close_active_tab(now);
            let mut released = window.set_keep(Duration::ZERO);
            released.sort_by_key(|effect| format!("{effect:?}"));
            let mut expected = [Effect::Release(pane), Effect::Release(tab_pane)];
            expected.sort_by_key(|effect| format!("{effect:?}"));
            assert_eq!(released, expected);
            assert!(!window.can_reopen());

            let other = split(&mut window, Direction::Down);
            assert_eq!(window.close_pane(other, now), [Effect::Release(other)]);
            let tab_pane = new_tab(&mut window);
            assert_eq!(window.close_active_tab(now), [Effect::Release(tab_pane)]);
            assert!(!window.reopen(wide()));
        });

        suite.test("exited-panes-are-not-kept", || {
            let (mut window, first) = window();
            let second = split(&mut window, Direction::Right);
            assert!(window.exited(second).is_empty());
            assert_eq!(window.active_tab().panes(), [first]);
            assert!(!window.can_reopen());
            let closed = split(&mut window, Direction::Right);
            window.close_pane(closed, Instant::now());
            assert!(window.exited(closed).is_empty());
            assert!(!window.can_reopen(), "its session ended");
            assert_eq!(window.exited(first), [Effect::CloseWindow]);
        });

        suite.test("exited-panes-leave-closed-tabs", || {
            let (mut window, _) = window();
            let first = new_tab(&mut window);
            let second = split(&mut window, Direction::Right);
            window.close_active_tab(Instant::now());
            assert!(window.exited(first).is_empty());
            assert!(window.reopen(wide()));
            assert_eq!(window.active_tab().panes(), [second]);
            window.close_active_tab(Instant::now());
            window.exited(second);
            assert!(!window.can_reopen());
            assert_eq!(window.tabs().len(), 1);
        });

        suite.test("closed-pane-outlives-its-tab", || {
            let (mut window, _) = window();
            let kept = new_tab(&mut window);
            window.rename("work");
            let tab = window.active_tab().id();
            let exiting = split(&mut window, Direction::Right);
            let now = Instant::now();
            window.close_pane(kept, now);
            assert!(window.exited(exiting).is_empty());
            assert_eq!(window.tabs().len(), 1, "the tab has no pane left");
            assert!(window.sessions().contains(&kept));
            assert!(window.reopen(wide()));
            assert_eq!((window.active_tab().id(), window.active_index()), (tab, 1));
            assert_eq!((window.active_tab().panes(), window.active_tab().title()), (vec![kept], Some("work")));

            let exiting = split(&mut window, Direction::Right);
            window.close_pane(kept, now);
            window.exited(exiting);
            assert_eq!(window.expire(now + KEEP), [Effect::Release(kept)]);
            assert!(!window.can_reopen());
        });

        suite.test("expired-tab-leaves-its-closed-pane", || {
            let (mut window, _) = window();
            let kept = new_tab(&mut window);
            let sibling = split(&mut window, Direction::Right);
            let now = Instant::now();
            window.close_pane(kept, now);
            assert!(window.set_keep(Duration::from_millis(50)).is_empty());
            window.close_active_tab(now);
            assert_eq!(window.expire(now + Duration::from_millis(50)), [Effect::Release(sibling)]);
            assert!(window.can_reopen());
            assert!(window.reopen(wide()));
            assert_eq!((window.tabs().len(), window.active_tab().panes()), (2, vec![kept]));
        });

        suite.test("chords-read-and-write", || {
            for (text, written) in [
                ("Ctrl+Shift+T", "Ctrl+Shift+T"),
                ("cmd+option+w", "Alt+Super+W"),
                ("Meta+Up", "Super+Up"),
                ("Control+,", "Ctrl+,"),
                ("Super++", "Super++"),
                ("+", "+"),
                ("Shift+Ins", "Shift+Insert"),
                ("F11", "F11"),
                ("Alt+Return", "Alt+Enter"),
                ("Ctrl+esc", "Ctrl+Escape"),
                ("ctrl+shift+é", "Ctrl+Shift+É"),
                ("Alt+µ", "Alt+µ"),
                ("Alt+ß", "Alt+ß"),
            ] {
                let chord: Chord = text.parse().unwrap_or_else(|error| panic!("{text}: {error}"));
                assert_eq!(chord.to_string(), written, "{text}");
                assert_eq!(written.parse::<Chord>(), Ok(chord), "{written}");
            }
            let chord: Chord = "Ctrl+A".parse().unwrap();
            assert_eq!((chord.ctrl, chord.alt, chord.shift, chord.super_key), (true, false, false, false));
            assert_eq!(chord.key, ChordKey::Char('a'));
            assert_eq!("Shift+PageUp".parse::<Chord>().unwrap().key, ChordKey::Named(NamedKey::PageUp));
            for bad in ["", "Ctrl+", "Hyper+A", "Ctrl+AB", "F0", "F36", "Ctrl+ "] {
                assert!(bad.parse::<Chord>().is_err(), "{bad:?}");
            }
        });

        suite.test("prefix-runs-bindings", || {
            let now = Instant::now();
            let mut prefix = Prefix::new('`', [('c', Action::NewTab), ('r', Action::ResizeMode)]);
            assert_eq!(press(&mut prefix, &[Key::Char('a'), Key::Other], now), [Outcome::Pass, Outcome::Pass]);
            let run = |prefix: &mut Prefix, key| press(prefix, &[Key::Char('`'), key], now);
            assert_eq!(run(&mut prefix, Key::Char('c')), [Outcome::Taken, Outcome::Run(Action::NewTab)]);
            assert_eq!(run(&mut prefix, Key::Char('3'))[1], Outcome::SelectTab(2));
            assert_eq!(run(&mut prefix, Key::Char('`'))[1], Outcome::Run(Action::LastTab));
            assert_eq!(run(&mut prefix, Key::Arrow(Direction::Up))[1], Outcome::Run(Action::FocusUp));
            assert_eq!(run(&mut prefix, Key::Char('z'))[1], Outcome::Taken, "unbound keys are swallowed");
            assert_eq!(prefix.mode(now), Mode::Normal);
            assert_eq!(
                press(&mut prefix, &[Key::Char('`'), Key::Modifier, Key::Char('c')], now),
                [Outcome::Taken, Outcome::Taken, Outcome::Run(Action::NewTab)],
                "a modifier on its own keeps waiting"
            );
        });

        suite.test("prefix-times-out", || {
            let now = Instant::now();
            let mut prefix = Prefix::new('`', [('c', Action::NewTab)]);
            prefix.press(Key::Char('`'), now);
            assert_eq!((prefix.mode(now), prefix.deadline()), (Mode::Waiting, Some(now + PREFIX_TIMEOUT)));
            assert_eq!(prefix.mode(now + PREFIX_TIMEOUT), Mode::Normal);
            assert_eq!(prefix.press(Key::Char('c'), now + PREFIX_TIMEOUT), Outcome::Pass);
            prefix.press(Key::Char('`'), now);
            prefix.cancel();
            assert_eq!(prefix.press(Key::Char('c'), now), Outcome::Pass);
        });

        suite.test("prefix-resize-mode", || {
            let now = Instant::now();
            let mut prefix = Prefix::new('`', [('r', Action::ResizeMode)]);
            assert_eq!(press(&mut prefix, &[Key::Char('`'), Key::Char('r')], now), [Outcome::Taken, Outcome::Taken]);
            assert_eq!(prefix.mode(now + Duration::from_secs(10)), Mode::Resizing, "no timeout");
            assert_eq!(
                press(&mut prefix, &[Key::Arrow(Direction::Left), Key::Modifier, Key::Arrow(Direction::Down)], now),
                [Outcome::Run(Action::ResizeLeft), Outcome::Taken, Outcome::Run(Action::ResizeDown)]
            );
            assert_eq!(press(&mut prefix, &[Key::Char('q'), Key::Char('q')], now), [Outcome::Taken, Outcome::Pass]);
            prefix.begin_resize();
            assert_eq!(prefix.mode(now), Mode::Resizing);
        });
    });
}
