#![no_main]

use libfuzzer_sys::fuzz_target;
use retty_config::{Profile, SavedSession, Scheme, Settings};
use retty_model::Window;
use retty_terminal::Rgb;
use std::time::Duration;

fuzz_target!(|data: &[u8]| {
    let Ok(s) = std::str::from_utf8(&data[..data.len().min(4096)]) else { return };
    assert_eq!(Scheme::parse(s).slots().count(), 18);
    if let [r, g, b, ..] = *data {
        let first = format!("[Foreground]\nColor={r},{g},{b}\n{s}");
        assert_eq!(Scheme::parse(&first).foreground(), Rgb::new(r, g, b));
    }
    let (settings, _) = Settings::parse(s);
    let serialized = settings.to_toml();
    let (reloaded, errors) = Settings::parse(&serialized);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(reloaded.to_toml(), serialized);
    if let Ok((profile, _)) = Profile::parse(s) {
        let saved = profile.to_toml();
        let (round, errors) = Profile::parse(&saved).unwrap();
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(round.to_toml(), saved);
        settings.appearance_over(&profile);
    }
    if let Ok(session) = toml::from_str::<SavedSession>(s) {
        for window in session.windows {
            if let Some(restored) = Window::restore(window.tabs, Duration::ZERO) {
                let w = restored.window;
                assert!(w.active_tab().contains(w.active_pane()));
                assert!(Window::restore(w.saved(), Duration::ZERO).is_some());
            }
        }
    }
});
