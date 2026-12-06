//! Persisted settings: the default layout and what each device chose last.
//!
//! The file lives at `$XDG_CONFIG_HOME/mando/config.toml`, falling back to
//! `~/.config/mando/config.toml`, and holds two things:
//!
//! ```toml
//! default_layout = "default"
//!
//! [devices]
//! "3f2a91c0d4e5b607" = "racing"
//! ```
//!
//! A device is identified by the fingerprint of the three fields its browser
//! reports ([`crate::session::fingerprint`]), never by the user agent itself:
//! the file is a preferences file, not a log of who connected.
//!
//! Loading never fails. A missing, empty, unreadable or corrupt file logs one
//! Spanish warning and falls back to the defaults, because a broken preferences
//! file must not keep the server from starting.
//!
//! Saving is atomic: the new contents go to a temporary file in the same
//! directory and are renamed over the old one, so a crash leaves either the
//! previous file or the new one, never half of each. [`ConfigWriter`] is the
//! seam that lets a test prove it, and the directory is a parameter instead of
//! being read from the environment inside the logic, like the user layouts
//! directory.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tracing::warn;

/// Name of the file inside the config directory.
pub const FILE_NAME: &str = "config.toml";

/// Layout handed to a device the file knows nothing about.
pub const DEFAULT_LAYOUT: &str = "default";

/// Everything the file holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    /// Layout for a device that has none remembered.
    #[serde(default = "default_layout_name")]
    default_layout: String,
    /// Fingerprint of a device mapped to the layout its owner chose.
    #[serde(default)]
    devices: BTreeMap<String, String>,
}

/// The layout name an absent `default_layout` key means.
fn default_layout_name() -> String {
    DEFAULT_LAYOUT.to_owned()
}

impl Default for Config {
    fn default() -> Self {
        Self {
            default_layout: default_layout_name(),
            devices: BTreeMap::new(),
        }
    }
}

impl Config {
    /// Parses a config file.
    ///
    /// An empty `default_layout` is normalised to [`DEFAULT_LAYOUT`] instead of
    /// being kept: it would otherwise be requested as `/api/layouts/` and answer
    /// `404`, leaving the phone with no layout at all.
    fn from_toml(text: &str) -> Result<Self, toml::de::Error> {
        let mut config: Self = toml::from_str(text)?;
        if config.default_layout.is_empty() {
            config.default_layout = default_layout_name();
        }
        Ok(config)
    }

    /// Renders the file.
    fn to_toml(&self) -> Result<String, toml::ser::Error> {
        toml::to_string(self)
    }

    /// The layout for a device without a remembered one.
    #[must_use]
    pub fn default_layout(&self) -> &str {
        &self.default_layout
    }

    /// The layout remembered for `fingerprint`, if any.
    #[must_use]
    pub fn layout_for(&self, fingerprint: &str) -> Option<&str> {
        self.devices.get(fingerprint).map(String::as_str)
    }

    /// How many devices the file remembers.
    #[must_use]
    pub fn device_count(&self) -> usize {
        self.devices.len()
    }
}

/// How the file is written.
///
/// A production run uses [`AtomicWriter`]. A test installs its own to prove that
/// a failed save leaves the previous file untouched.
pub trait ConfigWriter: std::fmt::Debug + Send + Sync {
    /// Writes `contents` as the config file of `directory`, creating it if needed.
    fn write(&self, directory: &Path, contents: &str) -> io::Result<()>;
}

/// Writes to a temporary file next to the target and renames it into place.
///
/// `rename` within one directory is atomic on every filesystem Mando targets, so
/// a reader sees the old file or the new one. A failed write removes its own
/// temporary file instead of leaving debris beside the config.
#[derive(Debug, Clone, Copy, Default)]
pub struct AtomicWriter;

impl ConfigWriter for AtomicWriter {
    fn write(&self, directory: &Path, contents: &str) -> io::Result<()> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        std::fs::create_dir_all(directory)?;
        let target = directory.join(FILE_NAME);
        let temporary = directory.join(format!(
            ".{FILE_NAME}.{}-{}.tmp",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let written = std::fs::write(&temporary, contents)
            .and_then(|()| std::fs::rename(&temporary, &target));
        if written.is_err() {
            let _ = std::fs::remove_file(&temporary);
        }
        written
    }
}

/// The config directory, resolved from the environment.
#[must_use]
pub fn directory() -> Option<PathBuf> {
    directory_from(
        std::env::var_os("XDG_CONFIG_HOME").as_deref(),
        std::env::var_os("HOME").as_deref(),
    )
}

/// `$XDG_CONFIG_HOME/mando`, or `~/.config/mando` when the variable is unset or
/// empty.
fn directory_from(xdg_config_home: Option<&OsStr>, home: Option<&OsStr>) -> Option<PathBuf> {
    let base = xdg_config_home
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            home.filter(|value| !value.is_empty())
                .map(|home| PathBuf::from(home).join(".config"))
        })?;
    Some(base.join("mando"))
}

/// What the config remembers for one device, once the catalogue rule has been
/// applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Remembered {
    /// This device never chose a layout.
    Nothing,
    /// The layout this device chose, and the catalogue can still serve it.
    Layout(String),
    /// This device chose a layout the catalogue can no longer serve. The entry has
    /// been dropped, so the next connection does not warn again.
    Gone,
}

/// The loaded settings, and the file they came from.
///
/// The in-memory copy is what the running server reads, so a save that fails
/// still gives the device its layout for this session; the failure is returned
/// to be logged, and the file keeps its previous contents.
#[derive(Debug)]
pub struct ConfigStore {
    directory: Option<PathBuf>,
    config: Config,
    writer: Arc<dyn ConfigWriter>,
}

impl ConfigStore {
    /// Loads the file of `directory`, or the defaults when there is none.
    #[must_use]
    pub fn load(directory: Option<PathBuf>) -> Self {
        Self::load_with(directory, Arc::new(AtomicWriter))
    }

    /// Loads the file of `directory`, writing through `writer`.
    #[must_use]
    pub fn load_with(directory: Option<PathBuf>, writer: Arc<dyn ConfigWriter>) -> Self {
        let config = if let Some(directory) = directory.as_deref() {
            read(directory)
        } else {
            warn!("sin directorio de configuración: se usan los valores por defecto");
            Config::default()
        };
        Self {
            directory,
            config,
            writer,
        }
    }

    /// The directory the file lives in, when the environment named one.
    #[must_use]
    pub fn directory(&self) -> Option<&Path> {
        self.directory.as_deref()
    }

    /// The settings in memory.
    #[must_use]
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// The layout for a device without a remembered one.
    #[must_use]
    pub fn default_layout(&self) -> &str {
        self.config.default_layout()
    }

    /// The layout remembered for `fingerprint`, if any.
    #[must_use]
    pub fn layout_for(&self, fingerprint: &str) -> Option<&str> {
        self.config.layout_for(fingerprint)
    }

    /// Applies the catalogue rule to the default layout.
    ///
    /// A default the catalogue cannot serve would leave every phone asking for a
    /// layout that answers `404`, and the renderer throws before drawing anything:
    /// the pad is blank. Such a value falls back to the built-in default with a
    /// single Spanish warning.
    ///
    /// The file is not rewritten: the user has to fix a value they typed, and the
    /// next save carries the corrected default anyway. Returns whether it fell back.
    pub fn validate_default_layout(&mut self, known: impl Fn(&str) -> bool) -> bool {
        if known(self.config.default_layout()) {
            return false;
        }
        warn!(
            layout = %self.config.default_layout(),
            "el layout por defecto no existe: se usa el integrado"
        );
        self.config.default_layout = default_layout_name();
        true
    }

    /// The layout this device chose, but only while the catalogue can serve it.
    ///
    /// A layout whose file disappeared — the admin deleted it — must not be
    /// applied: the phone would remove its current layout and fetch a `404`.
    /// Instead the entry is dropped from the file, so the next connection of this
    /// device falls back to the default without warning again.
    pub fn remembered_layout(
        &mut self,
        fingerprint: &str,
        known: impl Fn(&str) -> bool,
    ) -> Remembered {
        let Some(layout) = self.config.layout_for(fingerprint).map(ToOwned::to_owned) else {
            return Remembered::Nothing;
        };
        if known(&layout) {
            return Remembered::Layout(layout);
        }
        warn!(
            layout = %layout,
            "el layout recordado para este dispositivo ya no existe: se usa el integrado"
        );
        if let Err(error) = self.forget_layout(fingerprint) {
            warn!(%error, "no se pudo limpiar el layout recordado");
        }
        Remembered::Gone
    }

    /// Remembers `layout` for `fingerprint` and writes the file.
    ///
    /// A device that already has this layout is not written again, so nothing
    /// touches the disk until the admin actually changes something.
    pub fn remember_layout(&mut self, fingerprint: &str, layout: &str) -> io::Result<()> {
        if fingerprint.is_empty() || self.config.layout_for(fingerprint) == Some(layout) {
            return Ok(());
        }
        self.config
            .devices
            .insert(fingerprint.to_owned(), layout.to_owned());
        self.save()
    }

    /// Forgets the layout remembered for `fingerprint` and writes the file.
    ///
    /// Returns the layout that was dropped. The entry is gone from memory even
    /// when the write fails, so a stale value cannot make the server warn on every
    /// connection of that device; the failure is returned to be logged.
    fn forget_layout(&mut self, fingerprint: &str) -> io::Result<Option<String>> {
        let Some(layout) = self.config.devices.remove(fingerprint) else {
            return Ok(None);
        };
        self.save()?;
        Ok(Some(layout))
    }

    /// Writes the in-memory settings, when the environment named a file.
    fn save(&self) -> io::Result<()> {
        let Some(directory) = self.directory.clone() else {
            return Ok(());
        };
        let contents = self
            .config
            .to_toml()
            .map_err(|error| io::Error::other(error.to_string()))?;
        self.writer.write(&directory, &contents)
    }
}

/// Reads and validates the file of `directory`.
///
/// Every failure mode logs exactly one warning and returns the defaults: this is
/// the only place the server decides that a broken file is survivable.
fn read(directory: &Path) -> Config {
    let path = directory.join(FILE_NAME);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            warn!(
                path = %path.display(),
                "no hay configuración guardada: se usan los valores por defecto"
            );
            return Config::default();
        }
        Err(error) => {
            warn!(
                path = %path.display(),
                %error,
                "configuración ilegible: se usan los valores por defecto"
            );
            return Config::default();
        }
    };
    if text.trim().is_empty() {
        warn!(
            path = %path.display(),
            "configuración vacía: se usan los valores por defecto"
        );
        return Config::default();
    }
    match Config::from_toml(&text) {
        Ok(config) => config,
        Err(error) => {
            warn!(
                path = %path.display(),
                %error,
                "configuración ilegible: se usan los valores por defecto"
            );
            Config::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// A directory that removes itself, so a failing assertion leaves no trace.
    struct Scratch {
        path: PathBuf,
    }

    impl Scratch {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "mando-config-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&path).expect("scratch directory");
            Self { path }
        }

        fn file(&self) -> PathBuf {
            self.path.join(FILE_NAME)
        }

        fn write(&self, contents: &str) {
            std::fs::write(self.file(), contents).expect("config file");
        }

        fn contents(&self) -> String {
            std::fs::read_to_string(self.file()).expect("config file")
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    /// A writer that keeps what it was asked to write, or refuses to.
    #[derive(Debug, Clone, Default)]
    struct RecordingWriter {
        written: Arc<Mutex<Vec<String>>>,
        fails: bool,
    }

    impl ConfigWriter for RecordingWriter {
        fn write(&self, directory: &Path, contents: &str) -> io::Result<()> {
            if self.fails {
                return Err(io::Error::other("el disco está lleno"));
            }
            self.written.lock().unwrap().push(contents.to_owned());
            AtomicWriter.write(directory, contents)
        }
    }

    #[test]
    fn the_directory_prefers_the_xdg_config_home() {
        assert_eq!(
            directory_from(Some(OsStr::new("/cfg")), Some(OsStr::new("/home/tester"))),
            Some(PathBuf::from("/cfg/mando"))
        );
        assert_eq!(
            directory_from(Some(OsStr::new("")), Some(OsStr::new("/home/tester"))),
            Some(PathBuf::from("/home/tester/.config/mando"))
        );
        assert_eq!(
            directory_from(None, Some(OsStr::new("/home/tester"))),
            Some(PathBuf::from("/home/tester/.config/mando"))
        );
        assert_eq!(directory_from(None, None), None);
        assert_eq!(directory_from(Some(OsStr::new("")), None), None);
    }

    #[test]
    fn what_is_saved_is_what_loads_back() {
        // Red while `remember_layout` keeps the map in memory only: the second
        // `load` reads the file this one never wrote and answers `None`.
        let scratch = Scratch::new();
        let mut store = ConfigStore::load(Some(scratch.path.clone()));
        store
            .remember_layout("3f2a91c0d4e5b607", "racing")
            .expect("the config file");

        let reloaded = ConfigStore::load(Some(scratch.path.clone()));
        assert_eq!(reloaded.layout_for("3f2a91c0d4e5b607"), Some("racing"));
        assert_eq!(reloaded.default_layout(), DEFAULT_LAYOUT);
        assert_eq!(reloaded.config().device_count(), 1);
    }

    #[test]
    fn the_file_is_toml_with_a_default_layout_and_a_device_map() {
        let scratch = Scratch::new();
        let mut store = ConfigStore::load(Some(scratch.path.clone()));
        store.remember_layout("abc123", "shooter").expect("saved");

        let contents = scratch.contents();
        assert!(
            contents.contains(r#"default_layout = "default""#),
            "{contents}"
        );
        assert!(contents.contains("[devices]"), "{contents}");
        assert!(contents.contains(r#"abc123 = "shooter""#), "{contents}");
    }

    #[test]
    fn a_missing_file_is_not_an_error() {
        // Red while a missing file is an error instead of a default: a first run
        // would never start. The warning it logs is asserted in
        // `tests/warnings.rs`, which owns log capture.
        let scratch = Scratch::new();
        let store = ConfigStore::load(Some(scratch.path.clone()));
        assert_eq!(store.default_layout(), DEFAULT_LAYOUT);
        assert!(store.directory().is_some());
        assert_eq!(store.config().device_count(), 0);
    }

    #[test]
    fn a_corrupt_file_falls_back_to_the_defaults() {
        // Red while a parse error propagates: the server refuses to start
        // because one hand-edited file is wrong.
        let scratch = Scratch::new();
        scratch.write("default_layout = [esto no es toml");

        let store = ConfigStore::load(Some(scratch.path.clone()));

        assert_eq!(store.default_layout(), DEFAULT_LAYOUT);
        assert_eq!(store.layout_for("whatever"), None);
    }

    #[test]
    fn an_empty_file_is_not_a_broken_start() {
        let scratch = Scratch::new();
        scratch.write("\n\n");

        let store = ConfigStore::load(Some(scratch.path.clone()));
        assert_eq!(store.default_layout(), DEFAULT_LAYOUT);
    }

    #[test]
    fn a_file_without_a_default_layout_uses_the_built_in_one() {
        let scratch = Scratch::new();
        scratch.write("[devices]\nabc = \"racing\"\n");

        let store = ConfigStore::load(Some(scratch.path.clone()));
        assert_eq!(store.default_layout(), DEFAULT_LAYOUT);
        assert_eq!(store.layout_for("abc"), Some("racing"));
    }

    #[test]
    fn an_empty_default_layout_is_normalised() {
        let scratch = Scratch::new();
        scratch.write("default_layout = \"\"\n");

        let store = ConfigStore::load(Some(scratch.path.clone()));
        assert_eq!(store.default_layout(), DEFAULT_LAYOUT);
    }

    #[test]
    fn a_failing_save_leaves_the_previous_file_intact() {
        // Red while `remember_layout` writes straight to the final path: the
        // half-written or clobbered file is what a crash mid-save would leave.
        let scratch = Scratch::new();
        let mut store = ConfigStore::load(Some(scratch.path.clone()));
        store
            .remember_layout("3f2a91c0d4e5b607", "racing")
            .expect("the first save");
        let previous = scratch.contents();

        let recorder = RecordingWriter {
            fails: true,
            ..RecordingWriter::default()
        };
        let mut failing = ConfigStore::load_with(Some(scratch.path.clone()), Arc::new(recorder));
        assert!(
            failing
                .remember_layout("3f2a91c0d4e5b607", "shooter")
                .is_err()
        );

        assert_eq!(scratch.contents(), previous, "the file must not change");
        let reloaded = ConfigStore::load(Some(scratch.path.clone()));
        assert_eq!(reloaded.layout_for("3f2a91c0d4e5b607"), Some("racing"));
        // The session still honours what the admin chose, even unsaved.
        assert_eq!(failing.layout_for("3f2a91c0d4e5b607"), Some("shooter"));
        assert_eq!(
            std::fs::read_dir(&scratch.path)
                .expect("the directory")
                .count(),
            1,
            "the failed save must not leave its temporary file behind"
        );
    }

    #[test]
    fn saving_the_same_layout_again_does_not_touch_the_file() {
        let scratch = Scratch::new();
        let recorder = RecordingWriter::default();
        let mut store =
            ConfigStore::load_with(Some(scratch.path.clone()), Arc::new(recorder.clone()));

        store.remember_layout("abc", "racing").expect("first");
        store.remember_layout("abc", "racing").expect("second");

        assert_eq!(recorder.written.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_named_directory_writes_through_the_atomic_writer() {
        let scratch = Scratch::new();
        let mut store = ConfigStore::load(Some(scratch.path.clone()));
        store.remember_layout("abc", "racing").expect("saved");

        let entries: Vec<String> = std::fs::read_dir(&scratch.path)
            .expect("the directory")
            .filter_map(Result::ok)
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries, vec![FILE_NAME.to_owned()]);
    }

    #[test]
    fn a_save_replaces_the_file_by_renaming_a_temporary_one() {
        // Red environment: write the new contents over the target in place
        // (`std::fs::write(target, …)`) and the inode stays the same, which is
        // exactly the half-written file a crash would leave.
        use std::os::unix::fs::MetadataExt;

        let scratch = Scratch::new();
        let mut store = ConfigStore::load(Some(scratch.path.clone()));
        store.remember_layout("a", "racing").expect("first save");
        let before = std::fs::metadata(scratch.file()).expect("the file").ino();

        store.remember_layout("b", "shooter").expect("second save");

        let after = std::fs::metadata(scratch.file()).expect("the file").ino();
        assert_ne!(
            before, after,
            "the config file must be replaced by a rename, never rewritten in place"
        );
        let reloaded = ConfigStore::load(Some(scratch.path.clone()));
        assert_eq!(reloaded.layout_for("a"), Some("racing"));
        assert_eq!(reloaded.layout_for("b"), Some("shooter"));
    }

    #[test]
    fn a_failed_rename_removes_its_temporary_file() {
        // Red environment: drop the `remove_file` from the error path of
        // `AtomicWriter::write` and the failed save leaves `.config.toml.…tmp`
        // beside the config, which the next reader would see as debris.
        let scratch = Scratch::new();
        // A directory where the file should be makes the rename fail after the
        // temporary file has been written.
        std::fs::create_dir(scratch.file()).expect("a directory in the way");

        let result = AtomicWriter.write(&scratch.path, "default_layout = \"default\"\n");

        assert!(result.is_err(), "the rename cannot succeed");
        let entries: Vec<String> = std::fs::read_dir(&scratch.path)
            .expect("the directory")
            .filter_map(Result::ok)
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries, vec![FILE_NAME.to_owned()], "{entries:?}");
    }

    #[test]
    fn without_a_directory_the_settings_live_in_memory_only() {
        let mut store = ConfigStore::load(None);
        assert_eq!(store.default_layout(), DEFAULT_LAYOUT);
        assert!(store.directory().is_none());

        store.remember_layout("abc", "racing").expect("memory only");
        assert_eq!(store.layout_for("abc"), Some("racing"));
    }

    #[test]
    fn a_remembered_layout_the_catalogue_cannot_serve_is_dropped() {
        // Red environment: return the stored layout without asking the catalogue
        // and this answers `Layout("borrado")`, which the phone renders as a blank
        // pad because `/api/layouts/borrado` is a `404`.
        let scratch = Scratch::new();
        let mut store = ConfigStore::load(Some(scratch.path.clone()));
        store.remember_layout("abc", "borrado").expect("saved");

        assert_eq!(
            store.remembered_layout("abc", |_| true),
            Remembered::Layout("borrado".to_owned())
        );
        assert_eq!(store.remembered_layout("abc", |_| false), Remembered::Gone);
        // Dropped in memory and on disk, so the next connection does not warn.
        assert_eq!(store.layout_for("abc"), None);
        assert_eq!(
            ConfigStore::load(Some(scratch.path.clone())).layout_for("abc"),
            None
        );
        assert_eq!(
            store.remembered_layout("abc", |_| false),
            Remembered::Nothing
        );
    }

    #[test]
    fn an_unknown_default_layout_falls_back_and_keeps_the_file() {
        // Red environment: trust the file's `default_layout` and this stays
        // `no-existe`, which every new client is handed at startup.
        let scratch = Scratch::new();
        scratch.write("default_layout = \"no-existe\"\n");
        let mut store = ConfigStore::load(Some(scratch.path.clone()));

        assert!(store.validate_default_layout(|id| id == DEFAULT_LAYOUT));
        assert_eq!(store.default_layout(), DEFAULT_LAYOUT);
        // A default the catalogue serves is left alone.
        assert!(!store.validate_default_layout(|_| true));
        // The file keeps what the user typed: it is theirs to fix, and the warning
        // says so again on the next start.
        assert!(scratch.contents().contains("no-existe"));
    }

    #[test]
    fn an_empty_fingerprint_is_never_remembered() {
        let scratch = Scratch::new();
        let mut store = ConfigStore::load(Some(scratch.path.clone()));

        store.remember_layout("", "racing").expect("ignored");

        assert_eq!(store.layout_for(""), None);
        assert_eq!(store.config().device_count(), 0);
        assert!(!scratch.file().exists());
    }
}
