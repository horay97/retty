use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use crate::{Profile, Settings, lenient};

/// The settings file and the custom profiles in a directory, by default
/// `$XDG_CONFIG_HOME/retty` or `~/.config/retty`.
#[derive(Debug, Clone)]
pub struct Store {
    dir: PathBuf,
}

/// A profile the store offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileName {
    pub name: String,
    pub builtin: bool,
}

#[derive(Debug)]
pub enum Error {
    /// A name that is empty, has surrounding whitespace, a slash, a
    /// newline, or starts with a dot.
    InvalidName(String),
    /// A built-in profile's name, which a custom profile cannot take.
    Builtin(String),
    NotFound(String),
    Parse(String),
    Io(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidName(name) => {
                write!(f, "{name:?} is not a profile name: use no slashes, newlines or surrounding whitespace")
            }
            Self::Builtin(name) => write!(f, "{name} is a built-in profile; choose a different name"),
            Self::NotFound(name) => write!(f, "there is no profile {name}"),
            Self::Parse(message) => write!(f, "{message}"),
            Self::Io(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl Store {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// The user's store, if their home directory is known.
    pub fn user() -> Option<Self> {
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|dir| dir.is_absolute())
            .or_else(|| std::env::home_dir().map(|home| home.join(".config")))?;
        Some(Self::new(config.join("retty")))
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn settings_path(&self) -> PathBuf {
        self.dir.join("config.toml")
    }

    fn profiles_dir(&self) -> PathBuf {
        self.dir.join("profiles")
    }

    fn profile_path(&self, name: &str) -> PathBuf {
        self.profiles_dir().join(format!("{name}.toml"))
    }

    /// The saved settings, or the defaults when there are none, with a
    /// problem for each value that was left at its default.
    pub fn load(&self) -> (Settings, Vec<String>) {
        match std::fs::read_to_string(self.settings_path()) {
            Ok(text) => Settings::parse(&text),
            Err(error) if error.kind() == io::ErrorKind::NotFound => (Settings::default(), Vec::new()),
            Err(error) => (Settings::default(), vec![format!("{}: {error}", self.settings_path().display())]),
        }
    }

    /// # Errors
    ///
    /// When the file cannot be written.
    pub fn save(&self, settings: &Settings) -> io::Result<()> {
        write_atomically(&self.settings_path(), &settings.to_toml())
    }

    /// The built-in and custom profiles by name, in any case.
    pub fn profile_names(&self) -> Vec<ProfileName> {
        let mut names: Vec<ProfileName> = Profile::builtins()
            .map(|(name, _)| ProfileName { name: name.to_owned(), builtin: true })
            .chain(self.custom_names().map(|name| ProfileName { name, builtin: false }))
            .collect();
        names.sort_by_cached_key(|profile| profile.name.to_lowercase());
        names
    }

    fn custom_names(&self) -> impl Iterator<Item = String> {
        std::fs::read_dir(self.profiles_dir()).into_iter().flatten().flatten().filter_map(|entry| {
            let path = entry.path();
            let name = path.file_stem()?.to_str()?.to_owned();
            (path.extension()? == "toml" && valid_name(&name) && Profile::builtin(&name).is_none()).then_some(name)
        })
    }

    /// The profile called `name`, built-in or custom, with a problem for
    /// each value of a custom one that was left at its default.
    ///
    /// # Errors
    ///
    /// When there is no such profile, or its file cannot be read or is not
    /// TOML.
    pub fn profile(&self, name: &str) -> Result<(Profile, Vec<String>), Error> {
        if let Some(builtin) = Profile::builtin(name) {
            return Ok((builtin.clone(), Vec::new()));
        }
        if !valid_name(name) {
            return Err(Error::InvalidName(name.to_owned()));
        }
        match std::fs::read_to_string(self.profile_path(name)) {
            Ok(text) => Profile::parse(&text),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Err(Error::NotFound(name.to_owned())),
            Err(error) => Err(error.into()),
        }
    }

    /// # Errors
    ///
    /// When the name is not valid or is a built-in profile's, or the file
    /// cannot be written.
    pub fn save_profile(&self, name: &str, profile: &Profile) -> Result<(), Error> {
        if !valid_name(name) {
            return Err(Error::InvalidName(name.to_owned()));
        }
        if Profile::builtin(name).is_some() {
            return Err(Error::Builtin(name.to_owned()));
        }
        std::fs::create_dir_all(self.profiles_dir())?;
        Ok(write_atomically(&self.profile_path(name), &profile.to_toml())?)
    }

    /// # Errors
    ///
    /// When there is no such custom profile or its file cannot be removed.
    pub fn remove_profile(&self, name: &str) -> Result<(), Error> {
        if Profile::builtin(name).is_some() {
            return Err(Error::Builtin(name.to_owned()));
        }
        if !valid_name(name) {
            return Err(Error::InvalidName(name.to_owned()));
        }
        match std::fs::remove_file(self.profile_path(name)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Err(Error::NotFound(name.to_owned())),
            result => Ok(result?),
        }
    }

    /// Saves the profile in `file` as `name`, with a problem for each value
    /// that was left at its default.
    ///
    /// # Errors
    ///
    /// When `file` cannot be read or is not TOML, or the profile cannot be
    /// saved as `name`.
    pub fn import_profile(&self, file: &Path, name: &str) -> Result<Vec<String>, Error> {
        let (profile, problems) = Profile::parse(&std::fs::read_to_string(file)?)?;
        self.save_profile(name, &profile)?;
        Ok(problems)
    }

    /// # Errors
    ///
    /// When there is no such profile or `file` cannot be written.
    pub fn export_profile(&self, name: &str, file: &Path) -> Result<(), Error> {
        let (profile, _) = self.profile(name)?;
        Ok(write_atomically(file, &profile.to_toml())?)
    }
}

impl Profile {
    /// A profile from TOML, with a problem for each value that was left at
    /// its default.
    ///
    /// # Errors
    ///
    /// When `text` is not TOML.
    pub fn parse(text: &str) -> Result<(Self, Vec<String>), Error> {
        let table: toml::Table = text.parse().map_err(|error: toml::de::Error| Error::Parse(error.to_string()))?;
        let mut problems = Vec::new();
        let profile = lenient::read(&table, &mut problems);
        Ok((profile, problems))
    }

    pub fn to_toml(&self) -> String {
        toml::Table::try_from(self).unwrap_or_default().to_string()
    }
}

fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.trim() == name && !name.starts_with('.') && !name.contains(['/', '\\', '\n', '\r', '\0'])
}

/// Writes `text` to `path` through a temporary file beside it, so that a
/// reader never sees part of it.
pub(crate) fn write_atomically(path: &Path, text: &(impl AsRef<[u8]> + ?Sized)) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(format!(".{}.tmp", std::process::id()));
    let temporary = PathBuf::from(temporary);
    std::fs::write(&temporary, text)?;
    std::fs::rename(&temporary, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&temporary);
    })
}
