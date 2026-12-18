use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use crate::Environment;

/// Arranges for bash or zsh to load the shell integration scripts in
/// `directory`, rewriting `arguments` and `environment`. Returns whether it
/// applied; on `false` both are unchanged.
pub fn apply(directory: &Path, program: &Path, arguments: &mut Vec<OsString>, environment: &mut Environment) -> bool {
    if directory.as_os_str().is_empty() {
        return false;
    }
    match program.file_name().and_then(OsStr::to_str) {
        Some("zsh") => zsh(directory, environment),
        Some("bash") => bash(directory, program, arguments, environment),
        _ => false,
    }
}

fn zsh(directory: &Path, environment: &mut Environment) -> bool {
    let zdotdir = directory.join("zsh");
    if !readable(&zdotdir.join(".zshenv")) {
        return false;
    }
    if let Some(previous) = environment.get(OsStr::new("ZDOTDIR")).cloned() {
        environment.insert("RETTY_ZSH_ZDOTDIR".into(), previous);
    }
    environment.insert("ZDOTDIR".into(), zdotdir.into());
    true
}

fn bash(directory: &Path, program: &Path, arguments: &mut Vec<OsString>, environment: &mut Environment) -> bool {
    if cfg!(target_os = "macos") && apple_bash(program, environment) {
        return false;
    }
    let script = directory.join("bash/retty.bash");
    if !readable(&script) {
        return false;
    }
    let mut kept = vec![OsString::from("--posix")];
    let mut inject = String::from("1");
    let mut rcfile = None;
    let mut rest = arguments.iter();
    while let Some(argument) = rest.next() {
        let Some(argument) = argument.to_str() else { return false };
        match argument {
            "--norc" | "--noprofile" => {
                inject.push(' ');
                inject.push_str(argument);
            }
            "--rcfile" | "--init-file" => match rest.next() {
                Some(file) => rcfile = Some(file.clone()),
                None => return false,
            },
            _ if unsupported(argument) => return false,
            _ => kept.push(argument.into()),
        }
    }
    if let Some(previous) = environment.get(OsStr::new("ENV")).cloned() {
        environment.insert("RETTY_BASH_ENV".into(), previous);
    }
    environment.insert("ENV".into(), script.into());
    environment.insert("RETTY_BASH_INJECT".into(), inject.into());
    if let Some(rcfile) = rcfile.filter(|file| !file.is_empty()) {
        environment.insert("RETTY_BASH_RCFILE".into(), rcfile);
    }
    if !environment.contains_key(OsStr::new("HISTFILE")) {
        let home =
            environment.get(OsStr::new("HOME")).map(PathBuf::from).or_else(std::env::home_dir).unwrap_or_default();
        environment.insert("HISTFILE".into(), home.join(".bash_history").into());
        environment.insert("RETTY_BASH_UNEXPORT_HISTFILE".into(), "1".into());
    }
    *arguments = kept;
    true
}

fn unsupported(argument: &str) -> bool {
    argument == "--posix"
        || argument == "--"
        || argument.len() < 2
        || !argument.starts_with('-')
        || (!argument.starts_with("--") && argument.contains('c'))
}

/// Apple's bash 3.2 cannot run the integration script.
fn apple_bash(program: &Path, environment: &Environment) -> bool {
    let path = if program.as_os_str().as_encoded_bytes().contains(&b'/') {
        Some(program.to_owned())
    } else {
        environment
            .get(OsStr::new("PATH"))
            .into_iter()
            .flat_map(std::env::split_paths)
            .map(|dir| dir.join(program))
            .find(|candidate| candidate.is_file())
    };
    path.and_then(|path| path.canonicalize().ok()).is_some_and(|path| path == Path::new("/bin/bash"))
}

fn readable(path: &Path) -> bool {
    std::fs::File::open(path).is_ok_and(|file| file.metadata().is_ok_and(|meta| meta.is_file()))
}
