#![no_main]

use libfuzzer_sys::fuzz_target;
use retty_model::{Direction, Effect, Space, Window};
use std::collections::BTreeSet;
use std::time::{Duration, Instant};

fuzz_target!(|data: &[u8]| {
    let keep = Duration::from_secs(2);
    let mut now = Instant::now();
    let (mut w, _) = Window::new(keep);
    let mut live = BTreeSet::from([w.active_pane()]);
    let mut space = Space { width: 800, height: 500, min_width: 12, min_height: 8 };
    for &byte in data.iter().take(128) {
        let n = usize::from(byte >> 4);
        let dir = [Direction::Left, Direction::Right, Direction::Up, Direction::Down][n % 4];
        let mut effects = vec![];
        match byte % 16 {
            0..=2 => effects = w.split(dir, space),
            3 => effects = w.new_tab(),
            4 => {
                w.focus_towards(dir, space);
            }
            5 => {
                w.resize(dir, 1 + n as u32 * 15, space);
            }
            6 => {
                w.select(n % w.tabs().len());
            }
            7 => effects = w.close_pane(w.active_pane(), now),
            8 => effects = w.close_active_tab(now),
            9 => {
                w.reopen(space);
            }
            10 => {
                now += Duration::from_millis(n as u64 * 260);
                effects = w.expire(now);
            }
            11 => {
                let id = w.sessions()[n % live.len()];
                live.remove(&id);
                effects = w.exited(id);
            }
            12 => {
                space.width = 1 + (n as u32 * 71);
                space.height = 1 + (15 - n as u32) * 37;
            }
            13 => {
                let layout = w.active_tab().layout(space);
                if let Some(b) = layout.borders.get(n % layout.borders.len().max(1)) {
                    w.drag(b, (n as i64 - 8) * 20, space);
                }
            }
            14 => {
                let restored = Window::restore(w.saved(), keep).unwrap();
                assert_eq!(restored.window.active_index(), w.active_index());
                assert_eq!(restored.window.tabs().len(), w.tabs().len());
                assert!(restored.panes.contains(&(restored.window.active_pane(), w.active_pane())));
            }
            _ => {
                w.cycle(if n % 2 == 0 { 1 } else { -1 });
            }
        }
        for e in effects {
            match e {
                Effect::CloseWindow => return,
                Effect::Spawn { pane, .. } => assert!(live.insert(pane)),
                Effect::Release(pane) => assert!(live.remove(&pane)),
            }
        }
        let sessions = w.sessions();
        assert_eq!(sessions.len(), live.len());
        assert_eq!(sessions.into_iter().collect::<BTreeSet<_>>(), live);
        assert!(w.active_index() < w.tabs().len());
        for tab in w.tabs() {
            assert!(tab.contains(tab.active()));
            let layout = tab.layout(space);
            assert_eq!(layout.panes.len(), tab.panes().len());
            for (i, (id, r)) in layout.panes.iter().enumerate() {
                assert!(tab.contains(*id));
                for (_, other) in &layout.panes[..i] {
                    assert!(
                        r.x + r.width <= other.x
                            || other.x + other.width <= r.x
                            || r.y + r.height <= other.y
                            || other.y + other.height <= r.y
                    );
                }
            }
        }
    }
});
