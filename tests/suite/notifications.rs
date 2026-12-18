use std::time::Duration;

use retty_app::notify::{Seen, command_body, notify_command, notify_program, pane_label};
use retty_config::NotifyWhen;
use retty_terminal::NotifyWhen as Occasion;

use crate::support::Suite;

const SHOWN: Seen = Seen { tab_active: true, pane_active: true, window_focused: true, window_visible: true };

pub fn register(suite: &mut Suite) {
    suite.area("notifications", |suite| {
        suite.test("short-commands-stay-quiet", || {
            let long = Duration::from_secs(10);
            assert!(!notify_command(NotifyWhen::Always, 10, Duration::from_millis(9_999), Seen::default()));
            assert!(notify_command(NotifyWhen::Always, 10, long, SHOWN));
            assert!(notify_command(NotifyWhen::Always, 0, Duration::ZERO, SHOWN));
            assert!(
                notify_command(NotifyWhen::Always, u32::MAX, Duration::from_secs(86_400), SHOWN),
                "the threshold stops at a day"
            );
        });

        suite.test("command-policy", || {
            let long = Duration::from_secs(60);
            let other_tab = Seen { tab_active: false, ..SHOWN };
            let unfocused = Seen { window_focused: false, ..SHOWN };
            let minimized = Seen { window_visible: false, ..SHOWN };
            let other_pane = Seen { pane_active: false, ..SHOWN };
            assert!(!notify_command(NotifyWhen::Never, 0, long, Seen::default()));
            assert!(notify_command(NotifyWhen::Always, 0, long, SHOWN));
            assert!(!notify_command(NotifyWhen::Inactive, 0, long, other_tab));
            assert!(notify_command(NotifyWhen::Inactive, 0, long, unfocused));
            assert!(!notify_command(NotifyWhen::Hidden, 0, long, SHOWN));
            assert!(!notify_command(NotifyWhen::Hidden, 0, long, other_pane), "a split beside it is in view");
            for seen in [other_tab, unfocused, minimized] {
                assert!(notify_command(NotifyWhen::Hidden, 0, long, seen), "{seen:?}");
            }
        });

        suite.test("program-occasion", || {
            let other_pane = Seen { pane_active: false, ..SHOWN };
            let unfocused = Seen { window_focused: false, ..SHOWN };
            let minimized = Seen { window_visible: false, ..SHOWN };
            assert!(notify_program(Occasion::Always, SHOWN));
            assert!(!notify_program(Occasion::Unfocused, SHOWN));
            assert!(notify_program(Occasion::Unfocused, other_pane));
            assert!(notify_program(Occasion::Unfocused, unfocused));
            assert!(!notify_program(Occasion::Invisible, unfocused), "an unfocused window is still in view");
            assert!(!notify_program(Occasion::Invisible, other_pane));
            assert!(notify_program(Occasion::Invisible, minimized));
            assert!(notify_program(Occasion::Invisible, Seen { tab_active: false, ..SHOWN }));
        });

        suite.test("command-text", || {
            assert_eq!(pane_label(None, 0, 1), "retty — Tab 1 · Pane 2");
            assert_eq!(pane_label(Some("build"), 3, 0), "retty — build · Pane 1");
            let elapsed = Duration::from_millis(12_900);
            assert_eq!(command_body("make", Some(0), elapsed), "make — finished in 12s");
            assert_eq!(command_body("make", Some(2), elapsed), "make — failed (exit 2) in 12s");
            assert_eq!(command_body("make", None, elapsed), "make — finished (exit status unknown) in 12s");
        });
    });
}
