use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The folder holding the bundled `fonts` and the `shell-integration`
/// scripts: the macOS bundle's resources, `share/retty` beside an
/// installed binary's folder, the binary's own folder as the tarball
/// unpacks, or else the source tree's `assets` for a development build.
pub(crate) fn dir() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let binary = std::env::current_exe().and_then(std::fs::canonicalize).ok();
        let near = binary
            .as_deref()
            .and_then(Path::parent)
            .map(|folder| [folder.join("../Resources"), folder.join("../share/retty"), folder.to_path_buf()]);
        near.into_iter()
            .flatten()
            .find(|dir| dir.join("fonts").is_dir())
            .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets"))
    })
}
