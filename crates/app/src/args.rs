//! The command line.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;

pub const USAGE: &str = "\
usage: retty [options] [DIR] [-e command [args...]]

  DIR, --workdir DIR   start the shell in DIR
  --profile NAME       start with this profile instead of the saved appearance
  --default-settings   ignore the saved settings, without changing them
  --verbose            report where the settings come from
  -v, --version        print the version
  -h, --help           print this help
  -e command [args]    run command instead of the shell; the arguments after
                       it are its own";

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Args {
    pub profile: Option<String>,
    pub workdir: Option<PathBuf>,
    pub default_settings: bool,
    pub verbose: bool,
    pub command: Option<Vec<OsString>>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Parsed {
    Start(Args),
    Help,
    Version,
}

/// Reads the arguments after the program's name.
///
/// # Errors
///
/// The message to report for an unknown option, a missing value or a second
/// directory.
pub fn parse(mut args: impl Iterator<Item = OsString>) -> Result<Parsed, String> {
    let mut parsed = Args::default();
    while let Some(arg) = args.next() {
        let mut value = |option: &str| args.next().ok_or_else(|| format!("{option} needs a value"));
        let bytes = arg.as_bytes();
        match arg.to_str() {
            Some("--profile") => parsed.profile = Some(value("--profile")?.to_string_lossy().into_owned()),
            Some("--workdir") => parsed.workdir = Some(value("--workdir")?.into()),
            Some("--default-settings") => parsed.default_settings = true,
            Some("--verbose") => parsed.verbose = true,
            Some("-v" | "--version") => return Ok(Parsed::Version),
            Some("-h" | "--help") => return Ok(Parsed::Help),
            Some("-e") => {
                let command: Vec<OsString> = args.by_ref().collect();
                if command.is_empty() {
                    return Err("-e needs a command".into());
                }
                parsed.command = Some(command);
            }
            _ if let Some(dir) = bytes.strip_prefix(b"--workdir=") => {
                parsed.workdir = Some(OsStr::from_bytes(dir).into());
            }
            _ if bytes.starts_with(b"-") => return Err(format!("unknown option {}", arg.to_string_lossy())),
            _ if parsed.workdir.is_some() => return Err(format!("unexpected argument {}", arg.to_string_lossy())),
            _ => parsed.workdir = Some(arg.into()),
        }
    }
    Ok(Parsed::Start(parsed))
}
