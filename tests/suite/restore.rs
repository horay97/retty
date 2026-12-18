use std::time::Duration;

use retty_config::{Geometry, SavedPane, SavedSession, SavedWindow, SessionStore};
use retty_model::{Axis, Direction, Effect, SavedNode, SavedTab, SavedTabs, Space, Window};

use crate::fixtures::TempDir;
use crate::support::Suite;

const SPACE: Space = Space { width: 1000, height: 600, min_width: 100, min_height: 100 };

fn pane(cwd: &str) -> SavedNode<SavedPane> {
    SavedNode::Pane(SavedPane { cwd: Some(cwd.into()), contents: None })
}

fn window(tabs: Vec<SavedTab<SavedPane>>) -> SavedWindow {
    SavedWindow {
        geometry: Geometry { position: Some((10, -20)), size: (800.0, 500.5), maximized: false },
        tabs: SavedTabs { active: 0, previous: None, tabs },
    }
}

pub fn register(suite: &mut Suite) {
    suite.area("restore", |suite| {
        suite.test("layout-round-trip", || {
            let (mut model, _) = Window::new(Duration::ZERO);
            model.split(Direction::Right, SPACE);
            model.split(Direction::Down, SPACE);
            model.new_tab();
            model.rename("logs");
            model.select(0);
            let saved = model.saved();
            assert_eq!((saved.active, saved.previous, saved.tabs.len()), (0, Some(1), 2));
            assert_eq!(saved.tabs[0].active, 2, "the last split pane has focus");
            assert_eq!(saved.tabs[1].title.as_deref(), Some("logs"));
            let restored = Window::restore(saved.clone().map(|pane| pane.get()), Duration::ZERO).unwrap();
            assert_eq!(restored.panes.len(), 4);
            assert_eq!(restored.effects.len(), 4);
            assert!(restored.effects.iter().all(|effect| matches!(effect, Effect::Spawn { from: None, .. })));
            let again = restored.window.saved();
            let ids: std::collections::HashMap<_, _> = restored.panes.iter().copied().collect();
            assert_eq!(again.map(|pane| ids[&pane]), saved.map(|pane| pane.get()), "the same layout and focus");
            assert_eq!(restored.window.previous_index(), Some(1));
            assert_eq!(restored.window.active_tab().layout(SPACE).panes.len(), 3);
        });

        suite.test("broken-tabs-left-out", || {
            let broken = [
                SavedNode::Split { axis: Axis::Horizontal, children: vec![SavedNode::Pane(1)], weights: vec![1.0] },
                SavedNode::Split {
                    axis: Axis::Vertical,
                    children: vec![SavedNode::Pane(1), SavedNode::Pane(2)],
                    weights: vec![1.0],
                },
                SavedNode::Split {
                    axis: Axis::Vertical,
                    children: vec![SavedNode::Pane(1), SavedNode::Pane(2)],
                    weights: vec![1.0, f64::NAN],
                },
            ];
            for root in broken.clone() {
                let tabs =
                    SavedTabs { active: 0, previous: None, tabs: vec![SavedTab { title: None, active: 0, root }] };
                assert!(Window::restore(tabs, Duration::ZERO).is_none());
            }
            let mut tabs: Vec<SavedTab<u32>> =
                broken.into_iter().map(|root| SavedTab { title: None, active: 0, root }).collect();
            tabs.insert(1, SavedTab { title: Some("kept".into()), active: 7, root: SavedNode::Pane(9) });
            let restored = Window::restore(SavedTabs { active: 1, previous: Some(0), tabs }, Duration::ZERO).unwrap();
            assert_eq!(restored.window.tabs().len(), 1);
            assert_eq!(restored.window.active_tab().title(), Some("kept"));
            assert_eq!(restored.window.previous_index(), None);
            assert_eq!(restored.panes.iter().map(|(_, saved)| *saved).collect::<Vec<_>>(), [9]);
        });

        suite.test("store-round-trip", || {
            let dir = TempDir::new("session-store");
            let store = SessionStore::new(dir.0.join("retty"));
            assert_eq!(store.load(), (None, None), "nothing saved yet");
            let split = SavedNode::Split {
                axis: Axis::Horizontal,
                children: vec![pane("/tmp"), SavedNode::Pane(SavedPane { cwd: None, contents: Some("pane-1".into()) })],
                weights: vec![0.25, 0.75],
            };
            let session = SavedSession {
                windows: vec![
                    window(vec![SavedTab { title: Some("a \"b\"".into()), active: 1, root: split }]),
                    window(vec![SavedTab { title: None, active: 0, root: pane("/") }]),
                ],
            };
            store.save(&session, &[("pane-1".into(), b"\x00\x01screen".to_vec())]).unwrap();
            assert_eq!(store.load(), (Some(session.clone()), None));
            assert_eq!(store.contents("pane-1").as_deref(), Some(&b"\x00\x01screen"[..]));
            assert_eq!(store.contents("../retty/session.toml"), None, "names stay in the folder");
            store.save(&session, &[]).unwrap();
            assert_eq!(store.contents("pane-1"), None, "contents no longer named are removed");
        });

        suite.test("unreadable-session", || {
            let dir = TempDir::new("session-unreadable");
            std::fs::write(dir.0.join("session.toml"), "windows = 3").unwrap();
            let (session, problem) = SessionStore::new(&dir.0).load();
            assert_eq!(session, None);
            assert!(problem.is_some_and(|problem| problem.contains("session.toml")));
        });
    });
}
