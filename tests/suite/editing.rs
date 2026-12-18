use std::path::PathBuf;

use retty_app::keys::{Editing, editing};
use retty_app::shell_quoted;
use retty_input::{Key, Mods};

use crate::support::Suite;

fn sends(key: Key, mods: Mods, mac: bool) -> Option<&'static [u8]> {
    match editing(key, mods, true, false, mac) {
        Some(Editing::Send(bytes)) => Some(bytes),
        _ => None,
    }
}

pub fn register(suite: &mut Suite) {
    suite.area("editing", |suite| {
        suite.test("shift-return-and-ctrl-backspace", || {
            for mac in [false, true] {
                assert_eq!(sends(Key::Enter, Mods::SHIFT, mac), Some(&b"\n"[..]));
                assert_eq!(sends(Key::Backspace, Mods::CTRL, mac), Some(&b"\x17"[..]));
                assert_eq!(sends(Key::Backspace, Mods::CTRL | Mods::SHIFT, mac), Some(&b"\x17"[..]));
                assert_eq!(sends(Key::Backspace, Mods::CTRL | Mods::NUM_LOCK, mac), Some(&b"\x17"[..]));
                assert_eq!(sends(Key::Enter, Mods::empty(), mac), None, "plain keys are encoded");
                assert_eq!(sends(Key::Enter, Mods::SHIFT | Mods::CTRL, mac), None);
                assert_eq!(sends(Key::Backspace, Mods::ALT, mac), None, "the encoder sends ESC DEL");
            }
        });

        suite.test("mac-word-and-line-keys", || {
            assert_eq!(sends(Key::ArrowLeft, Mods::ALT, true), Some(&b"\x1bb"[..]));
            assert_eq!(sends(Key::ArrowRight, Mods::ALT, true), Some(&b"\x1bf"[..]));
            assert_eq!(sends(Key::ArrowLeft, Mods::SUPER, true), Some(&b"\x01"[..]));
            assert_eq!(sends(Key::ArrowRight, Mods::SUPER, true), Some(&b"\x05"[..]));
            assert_eq!(sends(Key::Backspace, Mods::SUPER, true), Some(&b"\x15"[..]));
            assert_eq!(sends(Key::ArrowLeft, Mods::ALT | Mods::SHIFT, true), None, "Shift keeps the encoding");
            for (key, mods) in
                [(Key::ArrowLeft, Mods::ALT), (Key::ArrowRight, Mods::SUPER), (Key::Backspace, Mods::SUPER)]
            {
                assert_eq!(sends(key, mods, false), None, "{key:?} only on macOS");
            }
        });

        suite.test("shift-return-and-ctrl-backspace-only-in-the-legacy-encoding", || {
            for (key, mods) in [(Key::Enter, Mods::SHIFT), (Key::Backspace, Mods::CTRL)] {
                assert_eq!(editing(key, mods, false, false, true), None, "{key:?} under the kitty protocol");
            }
        });

        suite.test("mac-word-and-line-keys-under-the-kitty-protocol", || {
            for (key, mods, bytes) in [
                (Key::Backspace, Mods::SUPER, &b"\x15"[..]),
                (Key::ArrowLeft, Mods::SUPER, b"\x01"),
                (Key::ArrowRight, Mods::SUPER, b"\x05"),
                (Key::ArrowLeft, Mods::ALT, b"\x1bb"),
                (Key::ArrowRight, Mods::ALT, b"\x1bf"),
            ] {
                assert_eq!(editing(key, mods, false, false, true), Some(Editing::Send(bytes)), "{key:?} {mods:?}");
                assert_eq!(editing(key, mods, false, false, false), None, "{key:?} only on macOS");
            }
            assert_eq!(editing(Key::Backspace, Mods::ALT, false, false, true), None, "the encoder reports it");
        });

        suite.test("prompt-word-boundaries", || {
            use retty_app::keys::{word_end, word_start};
            let chars: Vec<char> = "git commit  --amend".chars().collect();
            assert_eq!(word_start(&chars, chars.len()), 14);
            assert_eq!(word_start(&chars, 14), 4);
            assert_eq!(word_start(&chars, 10), 4);
            assert_eq!(word_start(&chars, 3), 0);
            assert_eq!(word_start(&chars, 0), 0);
            assert_eq!(word_end(&chars, 0), 3);
            assert_eq!(word_end(&chars, 3), 10);
            assert_eq!(word_end(&chars, 10), 19);
            assert_eq!(word_end(&chars, 19), 19);
            let wide: Vec<char> = "名前 ünï".chars().collect();
            assert_eq!((word_start(&wide, 6), word_end(&wide, 0)), (3, 2));
        });

        suite.test("dropped-paths-quoted-for-a-shell", || {
            let paths: Vec<PathBuf> =
                ["/tmp/plain", "/tmp/with space", "/tmp/it's", "/tmp/$HOME `x` \\ \"q\"", "/tmp/ünï"]
                    .map(PathBuf::from)
                    .to_vec();
            let quoted = shell_quoted(&paths);
            assert_eq!(shell_quoted(&paths[..1]), "'/tmp/plain'");
            assert_eq!(shell_quoted(&paths[2..3]), r"'/tmp/it'\''s'");
            let output = std::process::Command::new("/bin/sh")
                .args(["-c", &format!("printf '%s\\n' {quoted}")])
                .output()
                .expect("sh runs");
            let lines: Vec<PathBuf> = String::from_utf8(output.stdout).unwrap().lines().map(PathBuf::from).collect();
            assert_eq!(lines, paths, "the shell reads each path back whole");
        });

        suite.test("scroll-keys-on-the-primary-screen", || {
            for (mac, held) in [(true, Mods::SUPER), (false, Mods::SHIFT)] {
                assert_eq!(editing(Key::PageUp, held, true, false, mac), Some(Editing::Pages(-1)));
                assert_eq!(editing(Key::PageDown, held, false, false, mac), Some(Editing::Pages(1)));
                assert_eq!(editing(Key::Home, held, true, false, mac), Some(Editing::Top));
                assert_eq!(editing(Key::End, held, true, false, mac), Some(Editing::Bottom));
                assert_eq!(editing(Key::PageUp, held, true, true, mac), None, "the alternate screen gets the key");
                assert_eq!(editing(Key::PageUp, held | Mods::CTRL, true, false, mac), None);
                assert_eq!(editing(Key::PageUp, Mods::empty(), true, false, mac), None);
            }
            assert_eq!(editing(Key::PageUp, Mods::SHIFT, true, false, true), None, "Cmd on macOS");
        });
    });
}
