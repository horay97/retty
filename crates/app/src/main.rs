use std::process::exit;

use retty_app::args::{Parsed, USAGE, parse};
use retty_app::{Config, run};
use retty_config::{Error, Profile, SessionStore, Settings, Store};

fn fail(message: &str) -> ! {
    eprintln!("retty: {message}\n\n{USAGE}");
    exit(2);
}

/// Whether Finder, the Dock, `open` or a desktop launcher started the app,
/// which leaves it in `/` rather than a directory the user chose.
fn launched_from_desktop() -> bool {
    if cfg!(target_os = "macos") {
        std::os::unix::process::parent_id() == 1
    } else {
        std::env::var("GIO_LAUNCHED_DESKTOP_FILE_PID").is_ok_and(|pid| pid == std::process::id().to_string())
    }
}

fn main() {
    if launched_from_desktop()
        && let Some(home) = std::env::home_dir()
    {
        let _ = std::env::set_current_dir(home);
    }
    let args = match parse(std::env::args_os().skip(1)) {
        Ok(Parsed::Start(args)) => args,
        Ok(Parsed::Help) => {
            println!("{USAGE}");
            exit(0);
        }
        Ok(Parsed::Version) => {
            println!("retty {}", env!("RETTY_VERSION"));
            exit(0);
        }
        Err(message) => fail(&message),
    };
    let user = Store::user();
    let store = user.clone().filter(|_| !args.default_settings);
    let (settings, problems) = store.as_ref().map_or_else(|| (Settings::default(), Vec::new()), Store::load);
    let mut reported = Vec::new();
    let mut report = |problem: String| {
        eprintln!("retty: {problem}");
        reported.push(problem);
    };
    if args.verbose {
        match &store {
            Some(store) => eprintln!("retty: settings from {}", store.settings_path().display()),
            None => eprintln!("retty: default settings"),
        }
    }
    for problem in problems {
        report(format!("settings: {problem}"));
    }
    let name = args.profile.as_ref().unwrap_or(&settings.profile);
    let found = match &user {
        Some(user) => user.profile(name),
        None => Profile::builtin(name)
            .map(|profile| (profile.clone(), Vec::new()))
            .ok_or_else(|| Error::NotFound(name.clone())),
    };
    let base = match found {
        Ok((profile, problems)) => {
            for problem in problems {
                report(format!("profile {name}: {problem}"));
            }
            profile
        }
        Err(error) if args.profile.is_some() => fail(&error.to_string()),
        Err(error) => {
            report(format!("{error}; using Simple"));
            Profile::builtin("Simple").cloned().unwrap_or_default()
        }
    };
    let profile = if args.profile.is_some() {
        base
    } else {
        let (profile, problems) = settings.appearance_over(&base);
        for problem in problems {
            report(format!("settings: {problem}"));
        }
        profile
    };
    if args.verbose {
        eprintln!("retty: profile {name}");
    }
    let session = SessionStore::user().filter(|_| store.is_some() && args.command.is_none());
    let (restore, problem) = session.as_ref().map_or((None, None), SessionStore::load);
    if let Some(problem) = problem {
        report(format!("session: {problem}"));
    }
    run(Config {
        command: args.command,
        workdir: args.workdir,
        size: (800.0, 500.0),
        settings,
        profile,
        store,
        problems: reported,
        session,
        restore,
        probe: None,
    });
}
