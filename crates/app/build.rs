use std::process::Command;

/// Sets `RETTY_VERSION`: the package version, with the commit from
/// `git describe` unless this is a clean checkout of its release tag.
fn main() {
    let version = env!("CARGO_PKG_VERSION");
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    for path in [".git/HEAD", ".git/index", ".git/refs/tags", "crates", "Cargo.toml"] {
        println!("cargo:rerun-if-changed={root}/{path}");
    }
    let git = |args: &[&str]| {
        let output = Command::new("git").arg("-C").arg(root).args(args).output().ok()?;
        output.status.success().then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
    };
    let release =
        git(&["describe", "--tags", "--exact-match", "--dirty"]).is_some_and(|tag| tag == format!("v{version}"));
    let full = match git(&["describe", "--always", "--dirty", "--exclude=*"]) {
        Some(commit) if !release => format!("{version} ({commit})"),
        _ => version.to_owned(),
    };
    println!("cargo:rustc-env=RETTY_VERSION={full}");
}
