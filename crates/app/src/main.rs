use std::ffi::OsString;
use std::path::PathBuf;
use std::process::exit;

use retty_app::{Config, run};
use retty_config::{Error, Profile, SessionStore, Settings, Store};

const USAGE: &str = "\
usage: retty [options] [-e command [args...]]

  --profile NAME       start with this profile instead of the saved appearance
  --workdir DIR        start the shell in DIR
  --default-settings   ignore the saved settings, without changing them
  --verbose            report where the settings come from
  -v, --version        print the version
  -h, --help           print this help
  -e command [args]    run command instead of the shell; the arguments after
                       it are its own";

#[derive(Default)]
struct Args {
    profile: Option<String>,
    workdir: Option<PathBuf>,
    default_settings: bool,
    verbose: bool,
    command: Option<Vec<OsString>>,
}

fn parse(mut args: impl Iterator<Item = OsString>) -> Args {
    let mut parsed = Args::default();
    while let Some(arg) = args.next() {
        let mut value = |option: &str| args.next().unwrap_or_else(|| fail(&format!("{option} needs a value")));
        match arg.to_str() {
            Some("--profile") => parsed.profile = Some(value("--profile").to_string_lossy().into_owned()),
            Some("--workdir") => parsed.workdir = Some(value("--workdir").into()),
            Some("--default-settings") => parsed.default_settings = true,
            Some("--verbose") => parsed.verbose = true,
            Some("-v" | "--version") => {
                println!("retty {}", env!("RETTY_VERSION"));
                exit(0);
            }
            Some("-h" | "--help") => {
                println!("{USAGE}");
                exit(0);
            }
            Some("-e") => {
                let command: Vec<OsString> = args.by_ref().collect();
                if command.is_empty() {
                    fail("-e needs a command");
                }
                parsed.command = Some(command);
            }
            _ => fail(&format!("unknown option {}", arg.to_string_lossy())),
        }
    }
    parsed
}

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
    let args = parse(std::env::args_os().skip(1));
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
