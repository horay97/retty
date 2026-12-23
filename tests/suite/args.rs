use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;

use retty_app::args::{Args, Parsed, parse};

use crate::support::Suite;

fn parsed(args: &[&str]) -> Result<Parsed, String> {
    parse(args.iter().map(OsString::from))
}

fn workdir(args: &[&str]) -> Option<PathBuf> {
    match parsed(args) {
        Ok(Parsed::Start(args)) => args.workdir,
        other => panic!("{args:?} gave {other:?}"),
    }
}

pub fn register(suite: &mut Suite) {
    suite.area("args", |suite| {
        suite.test("directory", || {
            assert_eq!(workdir(&["/tmp"]), Some("/tmp".into()));
            assert_eq!(workdir(&["."]), Some(".".into()));
            assert_eq!(workdir(&["--verbose", "My Folder"]), Some("My Folder".into()));
            assert_eq!(workdir(&[]), None);
        });

        suite.test("workdir-forms", || {
            assert_eq!(workdir(&["--workdir", "/tmp"]), Some("/tmp".into()));
            assert_eq!(workdir(&["--workdir=/tmp"]), Some("/tmp".into()));
            assert_eq!(workdir(&["--workdir=a=b"]), Some("a=b".into()));
            let raw = OsString::from_vec(b"--workdir=/tmp/\xff".to_vec());
            match parse([raw].into_iter()) {
                Ok(Parsed::Start(args)) => {
                    assert_eq!(args.workdir, Some(OsString::from_vec(b"/tmp/\xff".to_vec()).into()))
                }
                other => panic!("{other:?}"),
            }
        });

        suite.test("directory-before-command", || {
            let expected = Args {
                workdir: Some("/tmp".into()),
                command: Some(vec!["ls".into(), "/var".into()]),
                ..Args::default()
            };
            assert_eq!(parsed(&["/tmp", "-e", "ls", "/var"]), Ok(Parsed::Start(expected)));
        });

        suite.test("rejected", || {
            assert_eq!(parsed(&["/a", "/b"]), Err("unexpected argument /b".into()));
            assert_eq!(parsed(&["--workdir", "/a", "/b"]), Err("unexpected argument /b".into()));
            assert_eq!(parsed(&["--bogus"]), Err("unknown option --bogus".into()));
            assert_eq!(parsed(&["--workdir"]), Err("--workdir needs a value".into()));
            assert_eq!(parsed(&["-e"]), Err("-e needs a command".into()));
        });

        suite.test("help-and-version", || {
            assert_eq!(parsed(&["/tmp", "--help", "--bogus"]), Ok(Parsed::Help));
            assert_eq!(parsed(&["-v"]), Ok(Parsed::Version));
        });
    });
}
