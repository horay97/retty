use std::ffi::{OsStr, OsString};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex, Once};
use std::time::{Duration, Instant};

use retty_pty::{Command, Environment, ExitStatus, Pty, WindowSize};
use retty_session::{Options, SearchStatus, Session, SessionEvent};
use retty_terminal::{Clipboard, ClipboardData, ClipboardPolicy, Point, Repl, SearchMode, Terminal};

use crate::fixtures::TempDir;
use crate::support::Suite;

const TIMEOUT: Duration = Duration::from_secs(10);
const CHILD: &str = env!("CARGO_BIN_EXE_pty_child");
const INTEGRATION: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/shell-integration");

pub fn register(suite: &mut Suite) {
    suite.area("session", |suite| {
        suite.area("process", process);
        suite.area("close", close);
        suite.area("terminal", terminal);
        suite.area("integration", integration);
        suite.area("shell", shell);
    });
}

fn process(suite: &mut Suite) {
    for (name, fail_first) in [("fresh-start", false), ("retry-after-failure", true)] {
        suite.test(format!("startup-failure-and-recovery/{name}"), move || {
            let mut t = Fixture::new(8, 40);
            let dir = TempDir::new(&format!("startup-{name}"));
            if fail_first {
                let missing = dir.0.join("missing-shell");
                assert!(!t.session.run(&Command::new(&missing)));
                assert_eq!(t.session.pid(), None);
                assert!(t.shows("Unable to start "), "{}", t.contents());
                let warning = format!("Unable to start terminal shell \"{}\" - ", missing.display());
                assert!(logs().iter().any(|line| line.starts_with(&warning)));
            }
            assert!(t.script("printf '\\033[32mrecovered\\033[0m\\n'"));
            assert_eq!(t.exit(), ExitStatus::Code(0));
            assert!(t.shows("recovered"));
        });
    }

    let idle = |name: &str| {
        let dir = TempDir::new(&format!("idle-{name}"));
        let shell = dir.0.join("sh");
        std::fs::copy(CHILD, &shell).unwrap();
        (dir, shell.to_string_lossy().into_owned())
    };
    for (name, program, args, running) in [
        ("idle-shell", "", &["gate"][..], false),
        ("direct-program", CHILD, &["gate"], true),
        ("shell-exec", "/bin/sh", &["-c", "exec \"$0\" gate", CHILD], true),
        ("shell-child", "/bin/sh", &["-c", "\"$0\" gate; :", CHILD], true),
        ("shell-subshell-child", "/bin/sh", &["-c", "( \"$0\" gate; : ); :", CHILD], true),
        ("shell-child-shell", "/bin/sh", &["-c", "/bin/sh -c 'stty -onlcr; echo READY; read x'; :"], true),
    ] {
        suite.test(format!("running-process/{name}"), move || {
            let (_dir, shell) = idle(name);
            let program = if program.is_empty() { shell.as_str() } else { program };
            let mut t = Fixture::new(8, 40);
            assert!(t.run(program, args));
            t.wait("READY", |t| t.shows("READY"));
            assert_eq!(t.session.has_running_process(), running);
        });
    }

    suite.test("reads-output-after-exit", || {
        for word in ["first", "second"] {
            let command = command("/bin/sh", &["-c", &format!("printf '{word}\\n'")]);
            let pty =
                Pty::spawn(&command, WindowSize { rows: 8, columns: 40, ..WindowSize::default() }, |_| {}).unwrap();
            let mut output = Vec::new();
            let mut buffer = [0; 256];
            let deadline = Instant::now() + TIMEOUT;
            let status = loop {
                let status = pty.wait_timeout(Duration::from_millis(5));
                while let Ok(n @ 1..) = pty.read(&mut buffer) {
                    output.extend_from_slice(&buffer[..n]);
                }
                if let Some(status) = status {
                    break status;
                }
                assert!(Instant::now() < deadline, "no exit");
            };
            assert_eq!(status, ExitStatus::Code(0));
            assert_eq!(output, format!("{word}\r\n").as_bytes());
        }
    });

    suite.test("input-and-repeated-run", || {
        let mut t = Fixture::new(8, 40);
        assert!(t.script("stty -echo; printf 'READY\\n'; IFS= read -r line; printf '<%s>\\n' \"$line\""));
        t.wait("READY", |t| t.shows("READY"));
        let pid = t.session.pid();
        assert!(t.script("exit 9"));
        assert_eq!(t.session.pid(), pid);
        t.session.write("界 payload\n".as_bytes());
        assert_eq!(t.exit(), ExitStatus::Code(0));
        assert!(t.shows("<界 payload>"), "{}", t.contents());
    });

    suite.test("resize-reaches-child", || {
        let mut t = Fixture::new(8, 40);
        assert!(t.run(CHILD, &["size"]));
        t.wait("READY", |t| t.shows("READY"));
        t.session.write(b"s");
        t.wait("first size", |t| t.shows("SIZE:8 40 0 0"));
        t.session.set_cell_size(10, 20);
        t.session.resize(12, 60);
        t.session.write(b"q");
        assert_eq!(t.exit(), ExitStatus::Code(0));
        assert!(t.shows("SIZE:12 60 600 240"), "{}", t.contents());
    });

    suite.test("working-directory-and-environment", || {
        let dir = TempDir::new("session-cwd");
        let mut t = Fixture::new(8, 200);
        let mut command =
            command("/bin/sh", &["-c", "pwd -P; printf '%s|%s|%s\\n' \"$TERM\" \"$COLORTERM\" \"$WINDOWID\""]);
        command.cwd = Some(dir.0.clone());
        assert!(t.session.run(&command));
        assert_eq!(t.exit(), ExitStatus::Code(0));
        assert!(t.shows(&dir.0.to_string_lossy()), "{}", t.contents());
        assert!(t.shows("xterm-256color|truecolor|0"));
    });

    suite.test("recreate-after-exit", || {
        for i in 0..3 {
            let mut t = Fixture::new(8, 40);
            assert!(t.script(&format!("printf 'session-{i}\\n'; exit {i}")));
            assert_eq!(t.exit(), ExitStatus::Code(i));
            assert!(t.shows(&format!("session-{i}")));
            assert!(!t.session.has_running_process());
        }
    });

    for (name, size) in [("64KiB", 64 * 1024), ("1MiB", 1024 * 1024)] {
        suite.test(format!("slow-reader-preserves-queued-input/{name}"), move || {
            let mut t = Fixture::new(8, 40);
            assert!(t.run(CHILD, &["read", &size.to_string()]));
            t.wait("READY", |t| t.shows("READY"));
            let bytes: Vec<u8> = (0..size).map(|i: usize| ((i * 37 + i / 251) & 255) as u8).collect();
            for chunk in bytes.chunks(8191) {
                t.session.write(chunk);
            }
            assert_eq!(t.exit(), ExitStatus::Code(0));
            assert!(t.shows(&format!("HASH:{:016x}", fnv(&bytes))), "{}", t.contents());
        });
    }

    suite.test("concurrent-exits", || {
        let mut sessions: Vec<Fixture> = (0..6).map(|_| Fixture::new(8, 40)).collect();
        for t in &mut sessions {
            assert!(t.run(CHILD, &["gate"]));
        }
        for t in &mut sessions {
            t.wait("READY", |t| t.shows("READY"));
        }
        for (i, t) in sessions.iter().enumerate() {
            t.session.write(&[b'A' + i as u8]);
        }
        for (i, t) in sessions.iter_mut().enumerate() {
            assert_eq!(t.exit(), ExitStatus::Code(0));
            assert!(t.shows(&format!("EXIT:{}", char::from(b'A' + i as u8))), "{}", t.contents());
        }
    });

    for (name, directory, problem, exit, ending) in [
        ("missing-directory", "missing", "does not exist", "exit 3", "exited with code 3"),
        ("file-as-directory", "file", "is not a directory", "kill -9 $$", "terminated by signal 9"),
        ("unsearchable-directory", "locked", "is not accessible", "kill -15 $$", "terminated by signal 15"),
    ] {
        suite.test(format!("startup-logs/{name}"), move || {
            let root = TempDir::new(&format!("logs-{name}"));
            let requested = root.0.join(directory);
            match directory {
                "file" => drop(std::fs::File::create(&requested).unwrap()),
                "locked" => {
                    std::fs::create_dir(&requested).unwrap();
                    std::fs::set_permissions(&requested, std::fs::Permissions::from_mode(0o400)).unwrap();
                }
                _ => {}
            }
            let mut t = Fixture::new(8, 200);
            let mut command = command("/bin/sh", &["-c", &format!("pwd -P; {exit}")]);
            command.cwd = Some(requested.clone());
            assert!(t.session.run(&command));
            let pid = t.session.pid().unwrap();
            t.exit();
            let _ = std::fs::set_permissions(&requested, std::fs::Permissions::from_mode(0o700));
            let home = std::env::home_dir().unwrap();
            let logs = logs();
            let expected = [
                format!("Working directory \"{}\" {problem}; using \"{}\"", requested.display(), home.display()),
                format!("Started \"/bin/sh\" (pid {pid}) in \"{}\" at 200x8", home.display()),
                format!("Process {pid} {ending}"),
            ];
            for line in expected {
                assert!(logs.contains(&line), "missing log {line:?}");
            }
            assert!(t.shows(&home.canonicalize().unwrap().to_string_lossy()), "{}", t.contents());
        });
    }
}

fn close(suite: &mut Suite) {
    suite.test("with-queued-input", || {
        let mut t = Fixture::new(8, 40);
        assert!(t.run(CHILD, &["hold"]));
        t.wait("READY", |t| t.shows("READY"));
        t.session.write(&vec![b'x'; 2 * 1024 * 1024]);
        let pid = t.session.pid().unwrap();
        drop(t);
        wait_gone(pid, Duration::from_secs(5));
    });

    for (name, ignore) in [("hangup", false), ("ignores-hangup", true)] {
        suite.test(format!("foreground-descendant/{name}"), move || {
            let mut t = Fixture::new(8, 40);
            assert!(t.run(CHILD, &["tree", if ignore { "ignore" } else { "default" }]));
            t.wait("TREE", |t| t.shows("TREE:"));
            let contents = t.contents();
            let descendant: i32 =
                contents.split("TREE:").nth(1).unwrap().lines().next().unwrap().trim().parse().unwrap();
            let guard = Kill(descendant);
            assert!(t.session.has_running_process());
            let pid = t.session.pid().unwrap();
            drop(t);
            wait_gone(pid, Duration::from_secs(5));
            if ignore {
                std::thread::sleep(Duration::from_millis(500));
                assert!(alive(descendant));
            } else {
                wait_gone(descendant as u32, Duration::from_secs(3));
                std::mem::forget(guard);
            }
        });
    }

    for (name, ignore) in [("hangup", false), ("force-kill", true)] {
        suite.test(format!("during-output/{name}"), move || {
            let mut t = Fixture::new(8, 40);
            let trap = if ignore { "trap '' HUP; " } else { "" };
            assert!(t.script(&format!("{trap}while :; do printf 'active output\\n'; done")));
            t.wait("output", |t| t.shows("active output"));
            let pid = t.session.pid().unwrap();
            drop(t);
            wait_gone(pid, Duration::from_secs(5));
            let logs = logs();
            assert!(logs.contains(&format!("Sending SIGHUP to process {pid}")));
            let killed = format!("Process {pid} did not exit within 2000 ms of SIGHUP; sending SIGKILL");
            assert_eq!(logs.contains(&killed), ignore);
        });
    }
}

fn terminal(suite: &mut Suite) {
    suite.test("clear-scrollback-refreshes-search", || {
        let mut t = Fixture::new(8, 40);
        t.session.terminal().advance(format!("needle\r\n{}", "\r\n".repeat(10)).as_bytes());
        assert!(t.session.terminal().screen().grid.history() > 0);
        let done = |total: usize| {
            move |t: &mut Fixture| {
                t.last_search().is_some_and(|result| result.status != SearchStatus::Searching && result.total == total)
            }
        };
        t.session.find("needle", SearchMode::Exact, true);
        t.wait("one match", done(1));
        std::thread::sleep(Duration::from_millis(100));
        t.pump();
        assert!(done(1)(&mut t));
        t.session.clear_scrollback();
        t.wait("no match", done(0));
    });

    for (name, setup, read, cleared) in [
        ("prompt", "\x1b]133;A\x07$ \x1b]133;B\x07", "<\\f>", true),
        ("running", "\x1b]133;C\x07out", "<x>", true),
        ("alternate-screen", "\x1b[?1049h\x1b]133;A\x07$ \x1b]133;B\x07", "<x>", false),
    ] {
        suite.test(format!("clear-scrollback-form-feed/{name}"), move || {
            let mut t = Fixture::new(8, 40);
            assert!(t.script(
                "stty raw -echo; printf 'READY\\n'; c=$(dd bs=1 count=1 2>/dev/null | od -An -c | tr -d ' '); printf '<%s>\\n' \"$c\""
            ));
            t.wait("READY", |t| t.shows("READY"));
            t.session.terminal().advance(format!("{}{setup}", "\r\n".repeat(10)).as_bytes());
            let history = t.session.terminal().primary().grid.history();
            assert!(history > 0);
            t.session.clear_scrollback();
            assert_eq!(t.session.terminal().primary().grid.history(), if cleared { 0 } else { history });
            t.session.write(b"x");
            assert_eq!(t.exit(), ExitStatus::Code(0));
            assert!(t.shows(read), "{}", t.contents());
        });
    }

    suite.test("restore-then-run", || {
        let source = Fixture::new(8, 40);
        source.session.terminal().advance(b"restored\r\n");
        let dump = source.session.snapshot(usize::MAX);
        assert!(!dump.is_empty());
        let mut t = Fixture::new(8, 40);
        t.session.restore(&dump).unwrap();
        assert!(t.script("printf 'continued\\n'"));
        assert_eq!(t.exit(), ExitStatus::Code(0));
        assert!(t.shows("continued"));
        assert!(t.shows("restored"));
    });

    suite.test("osc7-names-local-directories-only", || {
        let mut t = Fixture::new(8, 40);
        assert!(t.script(
            "printf '\\033]7;file://elsewhere.invalid/tmp\\033\\\\'; printf '\\033]7;file://localhost/x%%20y\\033\\\\'; printf '\\033]7;file:///z\\007'"
        ));
        t.exit();
        let directories: Vec<_> = t
            .seen
            .iter()
            .filter_map(|event| match event {
                SessionEvent::WorkingDirectory(path) => Some(path.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(directories, [PathBuf::from("/x y"), PathBuf::from("/z")]);
    });

    for (name, enabled) in [("enabled", true), ("disabled", false)] {
        suite.test(format!("osc52-write/{name}"), move || {
            let mut t = Fixture::new(8, 40);
            t.session.set_clipboard_policy(ClipboardPolicy { enabled, allow_read: false });
            assert!(t.script("printf '\\033]52;c;aGk=\\007'"));
            t.exit();
            let text = t.board.read(false).remove("text/plain");
            assert_eq!(text, enabled.then(|| b"hi".to_vec()));
        });
    }

    suite.test("osc52-read-reply", || {
        let mut t = Fixture::new(8, 40);
        t.board.write(false, ClipboardData::from([("text/plain".to_owned(), b"hi".to_vec())]));
        t.session.set_clipboard_policy(ClipboardPolicy { enabled: true, allow_read: true });
        assert!(t.script(
            "stty raw -echo; printf '\\033]52;c;?\\007'; r=$(dd bs=1 count=12 2>/dev/null | tr -d '\\033\\007'); printf '<%s>\\n' \"$r\""
        ));
        t.exit();
        assert!(t.shows("<]52;c;aGk=>"), "{}", t.contents());
    });

    suite.test("synchronized-output-holds-frames-up-to-a-second", || {
        let mut t = Fixture::new(8, 40);
        let start = Instant::now();
        assert!(t.script("printf '\\033[?2026hheld'; sleep 5"));
        t.wait("held text", |t| t.shows("held"));
        t.pump();
        assert!(!t.seen.contains(&SessionEvent::Output) || start.elapsed() >= Duration::from_millis(900));
        t.wait("output", |t| t.seen.contains(&SessionEvent::Output));
        assert!(start.elapsed() >= Duration::from_millis(900), "{:?}", start.elapsed());
    });

    suite.test("activity-once-until-rearmed", || {
        let mut t = Fixture::new(8, 40);
        assert!(t.run(CHILD, &["size"]));
        t.wait("READY", |t| t.shows("READY"));
        t.session.write(b"s");
        t.wait("size", |t| t.shows("SIZE:"));
        assert_eq!(t.count(|event| *event == SessionEvent::Activity), 1);
        t.session.rearm_activity();
        t.session.write(b"q");
        t.exit();
        assert_eq!(t.count(|event| *event == SessionEvent::Activity), 2);
    });
}

fn integration(suite: &mut Suite) {
    let script = format!("{INTEGRATION}/bash/retty.bash");
    let home = env(&[("HOME", "/home/u")]);
    let bash = env(&[
        ("HOME", "/home/u"),
        ("ENV", &script),
        ("RETTY_BASH_INJECT", "1"),
        ("HISTFILE", "/home/u/.bash_history"),
        ("RETTY_BASH_UNEXPORT_HISTFILE", "1"),
    ]);
    let mut flags = bash.clone();
    flags.insert("RETTY_BASH_INJECT".into(), "1 --norc --noprofile".into());
    flags.insert("RETTY_BASH_RCFILE".into(), "/rc".into());
    let zsh = format!("{INTEGRATION}/zsh");
    let mut rows: Vec<IntegrationCase> = vec![
        (
            "zsh".into(),
            INTEGRATION,
            "/bin/zsh",
            vec!["-i", "-l"],
            home.clone(),
            Some((vec!["-i", "-l"], env(&[("HOME", "/home/u"), ("ZDOTDIR", &zsh)]))),
        ),
        (
            "zsh-zdotdir".into(),
            INTEGRATION,
            "zsh",
            vec![],
            env(&[("ZDOTDIR", "/z")]),
            Some((vec![], env(&[("ZDOTDIR", &zsh), ("RETTY_ZSH_ZDOTDIR", "/z")]))),
        ),
        (
            "bash".into(),
            INTEGRATION,
            "/opt/bin/bash",
            vec!["-i", "-l"],
            home.clone(),
            Some((vec!["--posix", "-i", "-l"], bash.clone())),
        ),
        (
            "bash-login-long".into(),
            INTEGRATION,
            "/opt/bin/bash",
            vec!["--login"],
            home.clone(),
            Some((vec!["--posix", "--login"], bash)),
        ),
        (
            "bash-flags".into(),
            INTEGRATION,
            "/opt/bin/bash",
            vec!["--norc", "--noprofile", "--rcfile", "/rc"],
            home.clone(),
            Some((vec!["--posix"], flags)),
        ),
        (
            "bash-env-histfile".into(),
            INTEGRATION,
            "/opt/bin/bash",
            vec![],
            env(&[("ENV", "/e"), ("HISTFILE", "/h")]),
            Some((
                vec!["--posix"],
                env(&[("ENV", &script), ("RETTY_BASH_ENV", "/e"), ("RETTY_BASH_INJECT", "1"), ("HISTFILE", "/h")]),
            )),
        ),
        ("other-shell".into(), INTEGRATION, "/bin/sh", vec![], home.clone(), None),
        ("disabled".into(), "", "/bin/zsh", vec![], home.clone(), None),
        ("missing-scripts".into(), "/nonexistent", "/bin/zsh", vec![], home.clone(), None),
    ];
    for arguments in
        [&["-c", "ls"][..], &["-ic", "ls"], &["script.sh"], &["--posix"], &["--rcfile"], &["--", "x"], &["-"]]
    {
        rows.push((
            format!("bash-not-interactive {}", arguments.join(" ")),
            INTEGRATION,
            "/opt/bin/bash",
            arguments.to_vec(),
            home.clone(),
            None,
        ));
    }
    if cfg!(target_os = "macos") {
        rows.push(("apple-bash".into(), INTEGRATION, "/bin/bash", vec!["-i"], home.clone(), None));
    }
    for (name, directory, program, arguments, environment, expected) in rows {
        suite.test(format!("arguments/{name}"), move || {
            let mut args: Vec<OsString> = arguments.iter().map(OsString::from).collect();
            let mut actual = environment.clone();
            let applied =
                retty_pty::apply_shell_integration(Path::new(directory), Path::new(program), &mut args, &mut actual);
            let (expected_args, expected_env) = expected.clone().unwrap_or((arguments.clone(), environment));
            assert_eq!(applied, expected.is_some());
            assert_eq!(args, expected_args.iter().map(OsString::from).collect::<Vec<_>>());
            assert_eq!(actual, expected_env);
        });
    }
}

/// Name, scripts directory, program, arguments and environment, then the
/// arguments and environment expected when the integration applies.
type IntegrationCase =
    (String, &'static str, &'static str, Vec<&'static str>, Environment, Option<(Vec<&'static str>, Environment)>);

fn shell(suite: &mut Suite) {
    let shells = [("zsh", integration_shell("zsh")), ("bash", integration_shell("bash"))];
    let rc = |shell: &str| if shell == "zsh" { ".zshrc" } else { ".bashrc" };

    for (shell, program) in shells.clone() {
        let (files, command, expected): (Vec<(&str, &str)>, &str, &str) = if shell == "zsh" {
            (
                vec![(".zshenv", "export RT_ENV=env\n"), (".zshrc", "PS1='$ '\nexport RT_RC=rc\n")],
                "echo \"$RT_ENV-$RT_RC-$ZDOTDIR-${RETTY_ZSH_ZDOTDIR-unset}\" é",
                "env-rc-%1-unset é",
            )
        } else {
            (
                vec![(".bashrc", "PS1='$ '\nexport RT_RC=rc\n")],
                "echo \"x-$RT_RC-${ENV-unset}-${RETTY_BASH_INJECT-unset}-$(set -o | grep -c 'posix *on')-$HISTFILE\" é",
                "x-rc-unset-unset-0-%1/.bash_history é",
            )
        };
        suite.optional(format!("end-to-end/{shell}"), program.is_some(), move || {
            let mut s = Shell::new(&format!("e2e-{shell}"), &program.unwrap(), shell, &files, 200);
            s.wait_prompt();
            assert!(s.t.seen.iter().any(|event| matches!(event, SessionEvent::WorkingDirectory(_))));
            s.t.session.write(format!("{command}\n").as_bytes());
            s.t.wait("command", |t| !t.completed().is_empty());
            assert_eq!(s.t.completed(), [(command.to_owned(), Some(0))]);
            let expected = expected.replace("%1", &s.home.0.to_string_lossy());
            s.t.wait("output", |t| t.shows(&expected));
            s.wait_prompt();
            s.t.session.write(b"abcdef");
            s.t.wait("typed input", |t| t.session.terminal().screen().cursor.x == 8);
            let input = {
                let terminal = s.t.session.terminal();
                let screen = terminal.screen();
                terminal.prompt_click_input(Point::new(screen.top() + screen.cursor.y as u64, 4))
            };
            assert_eq!(input, b"\x1b[D".repeat(4));
            s.t.session.write(&input);
            s.t.wait("cursor moved", |t| t.session.terminal().screen().cursor.x == 4);
        });
    }

    for (shell, program) in shells.clone() {
        for (name, command, status, output) in [
            ("missing", "-f-this-command-must-not-exist", 127, ""),
            ("false", "false", 1, ""),
            ("exit-status", "(exit 42)", 42, ""),
            ("bell-in-command", "printf '%s\x07%s\\n' a b", 0, "ab"),
        ] {
            let program = program.clone();
            suite.optional(format!("command-status/{shell}-{name}"), program.is_some(), move || {
                let mut s = Shell::new(
                    &format!("status-{shell}-{name}"),
                    program.as_ref().unwrap(),
                    shell,
                    &[(rc(shell), "PS1='$ '\n")],
                    200,
                );
                s.wait_prompt();
                s.t.session.write(format!("{}\n", command.replace('\x07', "\x16\x07")).as_bytes());
                s.t.wait("command", |t| !t.completed().is_empty());
                assert_eq!(s.t.completed(), [(command.to_owned(), Some(status))]);
                if !output.is_empty() {
                    s.t.wait("output", |t| t.lines().iter().any(|line| line == output));
                }
                s.run_command("echo next", 0);
            });
        }
    }

    for (shell, program) in shells.clone() {
        for (action, kept) in [("ctrl-l", true), ("clear", false), ("clear-buffer", false)] {
            let program = program.clone();
            suite.optional(format!("clear/{shell}-{action}"), program.is_some(), move || {
                let mut s = Shell::new(
                    &format!("clear-{shell}-{action}"),
                    program.as_ref().unwrap(),
                    shell,
                    &[(rc(shell), "PS1='$ '\n")],
                    40,
                );
                s.run_command("echo marker", 0);
                s.wait_prompt();
                match action {
                    "ctrl-l" => s.t.session.write(b"\x0c"),
                    "clear" => s.run_command("clear", 0),
                    _ => s.t.session.clear_scrollback(),
                }
                s.t.wait("prompt at the top", |t| {
                    let history = t.session.terminal().screen().grid.history();
                    t.lines().get(history).is_some_and(|line| line == "$")
                });
                assert_eq!(s.t.lines().iter().any(|line| line == "marker"), kept, "{}", s.t.contents());
                s.run_command("echo next", 0);
            });
        }
    }

    for (shell, program) in shells.clone() {
        suite.optional(format!("nounset/{shell}"), program.is_some(), move || {
            let mut s = Shell::new(
                &format!("nounset-{shell}"),
                program.as_ref().unwrap(),
                shell,
                &[(rc(shell), "PS1='$ '\nset -u\n")],
                200,
            );
            s.run_command("true", 0);
            s.run_command("false", 1);
            assert_eq!(s.t.completed().len(), 2);
        });
    }

    for (shell, program) in shells.clone() {
        suite.optional(format!("interrupted-startup/{shell}"), program.is_some(), move || {
            let program = program.unwrap();
            if shell == "bash" && bash_version(&program) < 501 {
                return;
            }
            let rc_text = "PS1='$ '\nsh -c 'echo pre-start; exec sleep 100'\n";
            let mut s = Shell::new(&format!("interrupted-{shell}"), &program, shell, &[(rc(shell), rc_text)], 200);
            s.t.wait("rc file", |t| t.shows("pre-start"));
            s.t.session.write(b"\x03");
            s.wait_prompt();
            s.run_command("echo ok1", 0);
            s.run_command("echo ok2", 0);
            assert_eq!(s.t.completed().len(), 2);
            assert!(!s.t.shows("FUNCNEST"));
        });
    }

    let zsh = shells[0].1.clone();
    suite.optional("resize-redraw/zsh", zsh.is_some(), move || {
        let rc_text = "PS1='left>'\nRPS1='<right'\nZLE_RPROMPT_INDENT=0\n";
        let mut s = Shell::new("resize-zsh", &zsh.unwrap(), "zsh", &[(".zshrc", rc_text)], 60);
        s.wait_prompt();
        s.t.session.write(b"echo $COLUMNS");
        s.t.wait("typed command", |t| t.shows("left>echo $COLUMNS"));
        s.t.session.resize(10, 40);
        let line = format!("left>echo $COLUMNS{}<right", " ".repeat(40 - 18 - 6));
        s.t.wait("redrawn prompt", |t| {
            let text = t.contents();
            t.lines().contains(&line) && text.matches("left>").count() == 1 && text.matches("<right").count() == 1
        });
        s.t.session.write(b"\r");
        s.t.wait("command", |t| !t.completed().is_empty());
        assert_eq!(s.t.completed(), [("echo $COLUMNS".to_owned(), Some(0))]);
        s.t.wait("output", |t| {
            let lines = t.lines();
            lines
                .iter()
                .position(|row| *row == line)
                .is_some_and(|at| lines.get(at + 1).is_some_and(|next| next == "40"))
        });
    });

    for (shell, program) in shells {
        suite.optional(format!("directory-encoding/{shell}"), program.is_some(), move || {
            let mut s = Shell::new(
                &format!("encoding-{shell}"),
                program.as_ref().unwrap(),
                shell,
                &[(rc(shell), "PS1='$ '\n")],
                200,
            );
            let dir = s.home.0.join("dir with spaces é 🐱 %41 #?");
            std::fs::create_dir_all(&dir).unwrap();
            s.run_command(&format!("cd '{}'", dir.display()), 0);
            s.t.wait("cwd report", |t| {
                t.seen.iter().rev().find_map(|event| match event {
                    SessionEvent::WorkingDirectory(path) => Some(path == &dir),
                    _ => None,
                }) == Some(true)
            });
        });
    }
}

struct Fixture {
    session: Session,
    events: Receiver<SessionEvent>,
    seen: Vec<SessionEvent>,
    board: Board,
}

impl Fixture {
    fn new(lines: usize, columns: usize) -> Self {
        install_logger();
        let (sender, events) = channel();
        let board = Board::default();
        let options = Options { lines, columns, ..Options::default() };
        let session = Session::new(options, Box::new(board.clone()), move |event| {
            let _ = sender.send(event);
        });
        Self { session, events, seen: Vec::new(), board }
    }

    fn run(&mut self, program: &str, args: &[&str]) -> bool {
        self.session.run(&command(program, args))
    }

    fn script(&mut self, script: &str) -> bool {
        self.run("/bin/sh", &["-c", script])
    }

    fn pump(&mut self) {
        self.seen.extend(self.events.try_iter());
    }

    fn wait(&mut self, what: &str, mut done: impl FnMut(&mut Self) -> bool) {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            self.pump();
            if done(self) {
                return;
            }
            assert!(Instant::now() < deadline, "timed out waiting for {what}; screen:\n{}", self.contents());
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn exit(&mut self) -> ExitStatus {
        self.wait("exit", |t| t.seen.iter().any(|event| matches!(event, SessionEvent::Exited(_))));
        self.seen
            .iter()
            .find_map(|event| match event {
                SessionEvent::Exited(status) => Some(*status),
                _ => None,
            })
            .unwrap()
    }

    fn count(&mut self, matches: impl Fn(&SessionEvent) -> bool) -> usize {
        self.pump();
        self.seen.iter().filter(|event| matches(event)).count()
    }

    fn completed(&self) -> Vec<(String, Option<u8>)> {
        self.seen
            .iter()
            .filter_map(|event| match event {
                SessionEvent::CommandCompleted { command, exit_code, .. } => Some((command.clone(), *exit_code)),
                _ => None,
            })
            .collect()
    }

    fn last_search(&self) -> Option<&retty_session::SearchResult> {
        self.seen.iter().rev().find_map(|event| match event {
            SessionEvent::Search(result) => Some(result),
            _ => None,
        })
    }

    /// Every row of history and screen, without trailing blanks.
    fn lines(&self) -> Vec<String> {
        rows(&self.session.terminal()).into_iter().map(|(text, _)| text).collect()
    }

    /// History and screen as text, rows joined where they wrapped.
    fn contents(&self) -> String {
        let mut text = String::new();
        for (row, wrapped) in rows(&self.session.terminal()) {
            text.push_str(&row);
            if !wrapped {
                text.push('\n');
            }
        }
        text
    }

    fn shows(&self, text: &str) -> bool {
        self.contents().contains(text)
    }
}

fn rows(terminal: &Terminal) -> Vec<(String, bool)> {
    let grid = &terminal.screen().grid;
    (0..grid.history() + grid.lines())
        .map(|line| {
            let row = grid.line(line);
            let mut text = String::new();
            for column in 0..grid.columns() {
                let cell = row.cell(column);
                if cell.is_spacer() {
                    continue;
                }
                if cell.is_written() {
                    terminal.push_content(cell.content, &mut text);
                } else {
                    text.push(' ');
                }
            }
            if row.is_wrapped() { (text, true) } else { (text.trim_end().to_owned(), false) }
        })
        .collect()
}

/// A shell started with the integration scripts in a fresh home directory.
struct Shell {
    t: Fixture,
    home: TempDir,
}

impl Shell {
    fn new(name: &str, program: &Path, shell: &str, files: &[(&str, &str)], columns: usize) -> Self {
        let home = TempDir::new(name);
        for (file, text) in files {
            std::fs::write(home.0.join(file), text).unwrap();
        }
        let mut command = Command::new(program).args(["-i"]);
        for name in ["ZDOTDIR", "ENV", "HISTFILE"] {
            command.environment.remove(OsStr::new(name));
        }
        command.environment.insert("HOME".into(), home.0.clone().into());
        command.environment.insert("TERM_PROGRAM".into(), "retty".into());
        if shell == "zsh" {
            command.environment.insert("ZDOTDIR".into(), home.0.clone().into());
        }
        command.integration = Some(INTEGRATION.into());
        let mut t = Fixture::new(10, columns);
        assert!(t.session.run(&command));
        Self { t, home }
    }

    fn wait_prompt(&mut self) {
        self.t.wait("prompt", |t| t.session.terminal().repl() == Repl::Input);
    }

    fn run_command(&mut self, command: &str, status: u8) {
        self.wait_prompt();
        let before = self.t.completed().len();
        self.t.session.write(format!("{command}\n").as_bytes());
        self.t.wait(command, |t| t.completed().len() > before);
        assert_eq!(self.t.completed().last(), Some(&(command.to_owned(), Some(status))));
        self.wait_prompt();
    }
}

/// zsh, or a bash that is not Apple's 3.2.
fn integration_shell(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let found = std::env::split_paths(&path).map(|dir| dir.join(name)).find(|candidate| candidate.is_file());
    if name == "zsh" {
        return found;
    }
    found
        .into_iter()
        .chain(["/opt/homebrew/bin/bash", "/usr/local/bin/bash"].map(PathBuf::from))
        .filter(|candidate| candidate.is_file())
        .find(|candidate| {
            !cfg!(target_os = "macos") || candidate.canonicalize().is_ok_and(|path| path != Path::new("/bin/bash"))
        })
}

fn bash_version(program: &Path) -> u32 {
    let output = std::process::Command::new(program)
        .args(["-c", "echo $(( BASH_VERSINFO[0] * 100 + BASH_VERSINFO[1] ))"])
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).trim().parse().unwrap_or(0)
}

fn command(program: &str, args: &[&str]) -> Command {
    Command::new(program).args(args)
}

fn env(pairs: &[(&str, &str)]) -> Environment {
    pairs.iter().map(|&(key, value)| (key.into(), value.into())).collect()
}

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3))
}

fn alive(pid: i32) -> bool {
    // SAFETY: signal 0 only checks that the process exists.
    unsafe { libc::kill(pid, 0) == 0 }
}

fn wait_gone(pid: u32, timeout: Duration) {
    let deadline = Instant::now() + timeout;
    while alive(pid as i32) {
        assert!(Instant::now() < deadline, "process {pid} still running");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Kills a process the test started indirectly, when the test ends.
struct Kill(i32);

impl Drop for Kill {
    fn drop(&mut self) {
        // SAFETY: sends a signal.
        unsafe { libc::kill(self.0, libc::SIGKILL) };
    }
}

#[derive(Clone, Default)]
struct Board(Arc<Mutex<[ClipboardData; 2]>>);

impl Clipboard for Board {
    fn read(&mut self, primary: bool) -> ClipboardData {
        self.0.lock().unwrap()[usize::from(primary)].clone()
    }

    fn write(&mut self, primary: bool, data: ClipboardData) {
        self.0.lock().unwrap()[usize::from(primary)] = data;
    }
}

static LOGS: Mutex<Vec<String>> = Mutex::new(Vec::new());

struct Logger;

impl log::Log for Logger {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.level() <= log::Level::Info
    }

    fn log(&self, record: &log::Record<'_>) {
        LOGS.lock().unwrap().push(record.args().to_string());
    }

    fn flush(&self) {}
}

fn install_logger() {
    static INSTALL: Once = Once::new();
    INSTALL.call_once(|| {
        let _ = log::set_logger(&Logger);
        log::set_max_level(log::LevelFilter::Info);
    });
}

fn logs() -> Vec<String> {
    LOGS.lock().unwrap().clone()
}
