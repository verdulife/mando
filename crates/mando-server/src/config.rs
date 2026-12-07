//! Persisted settings: the global defaults and what each device chose last.
//!
//! The file lives at `$XDG_CONFIG_HOME/mando/config.toml`, falling back to
//! `~/.config/mando/config.toml`, and holds the global defaults and what each
//! device chose last:
//!
//! ```toml
//! default_layout = "default"
//! language = "es-ES"
//! sound_enabled = true
//! vibration_enabled = true
//!
//! [devices]
//! "3f2a91c0d4e5b607" = "racing"
//!
//! [devices."8a1c55d0e29b7f34"]
//! layout = "shooter"
//! name = "Salón"
//! ```
//!
//! The four top-level keys are the global defaults: what a device that remembers
//! nothing receives when it connects, and the language the admin panel speaks.
//! Every one of them is optional, so a file written before they existed loads
//! unchanged and keeps working: `es-ES`, sound and vibration on, and the layout
//! the file already names.
//!
//! A device that never got a custom name keeps the original short form, so an
//! existing file loads unchanged and stays byte-identical until its owner renames
//! it. A device that has a name grows into the table form: a name is added
//! *beside* the layout instead of replacing it, which is why a rename can never
//! lose the layout that device chose.
//!
//! A device is identified by the fingerprint of the three fields its browser
//! reports ([`crate::session::fingerprint`]), never by the user agent itself:
//! the file is a preferences file, not a log of who connected.
//!
//! The file says which shape it is in. Every file written before this build
//! carries no `version` key at all, and that absence is [`LEGACY_VERSION`]: the
//! shape with a bare layout per device, or the one where a name and the global
//! defaults arrived. Reading those with serde defaults was enough while nothing
//! had to be rewritten — and not enough as soon as a migration has to change a
//! value, because nothing recorded which values a file already had. A load that
//! finds an older version rewrites the file in the current shape, atomically, and
//! keeps what it replaced in a backup beside it ([`backup_path`]); the first
//! backup of a version is never overwritten, so the original survives every later
//! start. A file written by a *newer* Mando is read and never rewritten: this
//! build cannot understand the keys it does not know, and dropping them would be
//! the one way to lose settings it was never asked about.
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

/// Version of the file format this build writes.
pub const CURRENT_VERSION: u32 = 2;

/// The version a file without a `version` key was written with.
///
/// Both historical shapes carry no version at all: the one whose device entries
/// were a bare layout string, and the one where a device grew a name and the four
/// global defaults appeared beside `default_layout`. They are the same version
/// because nothing distinguishes them in the file and nothing has to: the current
/// shape parses all of it.
pub const LEGACY_VERSION: u32 = 1;

/// Where a migrated file keeps the copy of what it replaced.
///
/// One backup per source version, named after it, so the next migration does not
/// overwrite the original with an intermediate result: `config.toml.v1.bak` is
/// the file this machine had before Mando ever rewrote it.
#[must_use]
pub fn backup_path(directory: &Path, version: u32) -> PathBuf {
    directory.join(format!("{FILE_NAME}.v{version}.bak"))
}

/// Layout handed to a device the file knows nothing about.
pub const DEFAULT_LAYOUT: &str = "default";

/// Language the admin panel speaks when nothing else is stored.
pub const DEFAULT_LANGUAGE: &str = "es-ES";

/// The languages the panel is translated into.
///
/// A closed set: a value outside it is refused by the settings route and
/// normalised to [`DEFAULT_LANGUAGE`] when it is read from a file, because the
/// dictionary has no third column to fall back to.
pub const LANGUAGES: [&str; 2] = [DEFAULT_LANGUAGE, "en"];

/// Whether `language` is one of [`LANGUAGES`].
#[must_use]
pub fn supports_language(language: &str) -> bool {
    LANGUAGES.contains(&language)
}

/// Everything the file holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    /// Version of the file format this file is in.
    ///
    /// First field on purpose: the serializer writes the keys in the order they
    /// are declared, and a version has to be the first thing a human reads.
    #[serde(default = "legacy_version")]
    version: u32,
    /// Layout for a device that has none remembered.
    #[serde(default = "default_layout_name")]
    default_layout: String,
    /// Language of the admin panel.
    #[serde(default = "default_language_name")]
    language: String,
    /// Whether a device that remembers nothing gets key feedback sounds.
    #[serde(default = "enabled")]
    sound_enabled: bool,
    /// Whether a device that remembers nothing gets haptic feedback.
    #[serde(default = "enabled")]
    vibration_enabled: bool,
    /// Fingerprint of a device mapped to what it chose and how it is called.
    #[serde(default)]
    devices: BTreeMap<String, DeviceEntry>,
}

/// The values a device that remembers nothing receives.
///
/// Read once per connection, at the moment the client joins: a default changed
/// while a pad is on screen only affects the next one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Defaults {
    /// Layout the device renders.
    pub layout: String,
    /// Whether it starts with key feedback sounds on.
    pub sound_enabled: bool,
    /// Whether it starts with haptic feedback on.
    pub vibration_enabled: bool,
}

impl Defaults {
    /// The built-in defaults, with the layout named by the caller.
    #[must_use]
    pub fn with_layout(layout: &str) -> Self {
        Self {
            layout: layout.to_owned(),
            sound_enabled: true,
            vibration_enabled: true,
        }
    }
}

/// What one write of the global settings asks to change.
///
/// Every field is optional: the panel sends only what the user touched, and a
/// field the patch omits keeps its stored value.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DefaultsChange {
    /// Language the panel speaks, from [`LANGUAGES`].
    pub language: Option<String>,
    /// Global default for key feedback sounds.
    pub sound_enabled: Option<bool>,
    /// Global default for haptic feedback.
    pub vibration_enabled: Option<bool>,
    /// Layout handed to a device with none remembered.
    pub layout: Option<String>,
}

/// What the file remembers about one device.
///
/// Kept as an untagged enum so both spellings load: the short `"racing"` an older
/// file wrote, and the table that appears once a device has a name. Serializing
/// picks the short one whenever there is no name, so the file does not grow for
/// devices that never got renamed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
enum DeviceEntry {
    /// The layout alone, the spelling every file had before names existed.
    Layout(String),
    /// The layout and/or the custom name of this device.
    Settings(DeviceSettings),
}

/// The table form of a device entry.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct DeviceSettings {
    /// The layout this device chose, when it chose one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    layout: Option<String>,
    /// The name its owner gave it in the panel, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
}

impl DeviceEntry {
    /// The layout this device chose, if any.
    fn layout(&self) -> Option<&str> {
        match self {
            Self::Layout(layout) => Some(layout),
            Self::Settings(settings) => settings.layout.as_deref(),
        }
    }

    /// The custom name of this device, if it has one.
    fn name(&self) -> Option<&str> {
        match self {
            Self::Layout(_) => None,
            Self::Settings(settings) => settings.name.as_deref(),
        }
    }

    /// Replaces the layout, keeping the name.
    fn set_layout(&mut self, layout: String) {
        match self {
            Self::Layout(current) => *current = layout,
            Self::Settings(settings) => settings.layout = Some(layout),
        }
    }

    /// Removes the layout, keeping the name.
    fn clear_layout(&mut self) {
        match self {
            Self::Layout(layout) => layout.clear(),
            Self::Settings(settings) => settings.layout = None,
        }
    }

    /// Replaces the name, keeping the layout.
    fn set_name(&mut self, name: Option<String>) {
        let layout = self.layout().map(ToOwned::to_owned);
        *self = Self::Settings(DeviceSettings { layout, name });
    }

    /// Collapses the entry into the shortest spelling it can have.
    ///
    /// [`None`] means the entry carries nothing and must not stay in the file.
    fn normalized(self) -> Option<Self> {
        let (layout, name) = match self {
            Self::Layout(layout) => (Some(layout), None),
            Self::Settings(settings) => (settings.layout, settings.name),
        };
        // An empty string is absence, never a value: an entry that carries nothing
        // must leave the file instead of turning into `key = ""`.
        let layout = layout.filter(|layout| !layout.is_empty());
        let name = name.filter(|name| !name.is_empty());
        match (layout, name) {
            (Some(layout), None) => Some(Self::Layout(layout)),
            (None, None) => None,
            (layout, name) => Some(Self::Settings(DeviceSettings { layout, name })),
        }
    }
}

/// The version an absent `version` key means.
const fn legacy_version() -> u32 {
    LEGACY_VERSION
}

/// The layout name an absent `default_layout` key means.
fn default_layout_name() -> String {
    DEFAULT_LAYOUT.to_owned()
}

/// The language an absent `language` key means.
fn default_language_name() -> String {
    DEFAULT_LANGUAGE.to_owned()
}

/// The value an absent switch means: both feedbacks are on in a fresh install.
const fn enabled() -> bool {
    true
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: CURRENT_VERSION,
            default_layout: default_layout_name(),
            language: default_language_name(),
            sound_enabled: enabled(),
            vibration_enabled: enabled(),
            devices: BTreeMap::new(),
        }
    }
}

/// What a parsed file said: the settings, and the shape they came from.
struct Parsed {
    /// The settings, normalised and in the current shape.
    config: Config,
    /// The version the file claimed, [`LEGACY_VERSION`] when it carried none.
    source_version: u32,
}

impl Config {
    /// Parses a config file.
    ///
    /// An empty `default_layout` is normalised to [`DEFAULT_LAYOUT`] instead of
    /// being kept: it would otherwise be requested as `/api/layouts/` and answer
    /// `404`, leaving the phone with no layout at all.
    ///
    /// A `language` the dictionary cannot speak is normalised to
    /// [`DEFAULT_LANGUAGE`] for the same class of reason: the panel would have no
    /// column to read and would fall back anyway, so the file is not left claiming
    /// a setting that cannot be applied. The rest of the file is kept.
    ///
    /// In memory the version is always [`CURRENT_VERSION`], whatever the file
    /// said: a migration whose write fails still leaves the process reading the
    /// settings it understood, and the version the file claimed only decides
    /// whether it has to be written back.
    fn from_toml(text: &str) -> Result<Parsed, toml::de::Error> {
        let mut config: Self = toml::from_str(text)?;
        let source_version = config.version;
        config.version = CURRENT_VERSION;
        if config.default_layout.is_empty() {
            config.default_layout = default_layout_name();
        }
        if !supports_language(&config.language) {
            config.language = default_language_name();
        }
        Ok(Parsed {
            config,
            source_version,
        })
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

    /// The language of the admin panel.
    #[must_use]
    pub fn language(&self) -> &str {
        &self.language
    }

    /// Whether a device that remembers nothing gets key feedback sounds.
    #[must_use]
    pub const fn sound_enabled(&self) -> bool {
        self.sound_enabled
    }

    /// Whether a device that remembers nothing gets haptic feedback.
    #[must_use]
    pub const fn vibration_enabled(&self) -> bool {
        self.vibration_enabled
    }

    /// The values a device that remembers nothing receives.
    #[must_use]
    pub fn defaults(&self) -> Defaults {
        Defaults {
            layout: self.default_layout.clone(),
            sound_enabled: self.sound_enabled,
            vibration_enabled: self.vibration_enabled,
        }
    }

    /// Applies one change to the global defaults.
    fn apply_defaults(&mut self, change: DefaultsChange) -> bool {
        let before = (
            self.default_layout.clone(),
            self.language.clone(),
            self.sound_enabled,
            self.vibration_enabled,
        );
        if let Some(layout) = change.layout {
            self.default_layout = layout;
        }
        if let Some(language) = change.language {
            self.language = language;
        }
        if let Some(enabled) = change.sound_enabled {
            self.sound_enabled = enabled;
        }
        if let Some(enabled) = change.vibration_enabled {
            self.vibration_enabled = enabled;
        }
        before
            != (
                self.default_layout.clone(),
                self.language.clone(),
                self.sound_enabled,
                self.vibration_enabled,
            )
    }

    /// The layout remembered for `fingerprint`, if any.
    #[must_use]
    pub fn layout_for(&self, fingerprint: &str) -> Option<&str> {
        self.devices.get(fingerprint).and_then(DeviceEntry::layout)
    }

    /// The custom name remembered for `fingerprint`, if any.
    #[must_use]
    pub fn name_for(&self, fingerprint: &str) -> Option<&str> {
        self.devices.get(fingerprint).and_then(DeviceEntry::name)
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
        std::fs::create_dir_all(directory)?;
        replace(&directory.join(FILE_NAME), contents)
    }
}

/// Writes `contents` to `path` through a temporary file beside it, renamed into
/// place.
///
/// The same rule as [`AtomicWriter`], applied to the backup a migration writes:
/// a backup with half of a config file in it is worse than no backup, because the
/// next migration would keep it as if it were the original.
fn replace(path: &Path, contents: &str) -> io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let name = path.file_name().map_or_else(
        || FILE_NAME.to_owned(),
        |name| name.to_string_lossy().into_owned(),
    );
    let directory = path
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
    let temporary = directory.join(format!(
        ".{name}.{}-{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let written =
        std::fs::write(&temporary, contents).and_then(|()| std::fs::rename(&temporary, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    written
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
    /// Whether a save may rewrite the file.
    ///
    /// False when the file was written by a newer Mando: this build understood
    /// what it could and must not throw away the keys it did not recognise.
    writable: bool,
}

impl ConfigStore {
    /// Loads the file of `directory`, or the defaults when there is none.
    ///
    /// A file from an older version is migrated here, before anything reads the
    /// settings: the rewrite happens once, on load, and every later start finds a
    /// file it does not have to touch.
    #[must_use]
    pub fn load(directory: Option<PathBuf>) -> Self {
        Self::load_with(directory, Arc::new(AtomicWriter))
    }

    /// Loads the file of `directory`, writing through `writer`.
    #[must_use]
    pub fn load_with(directory: Option<PathBuf>, writer: Arc<dyn ConfigWriter>) -> Self {
        let loaded = if let Some(directory) = directory.as_deref() {
            read(directory, writer.as_ref())
        } else {
            warn!("sin directorio de configuración: se usan los valores por defecto");
            LoadedFile {
                config: Config::default(),
                writable: true,
            }
        };
        Self {
            directory,
            config: loaded.config,
            writer,
            writable: loaded.writable,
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

    /// The language of the admin panel.
    #[must_use]
    pub fn language(&self) -> &str {
        self.config.language()
    }

    /// Whether a device that remembers nothing gets key feedback sounds.
    #[must_use]
    pub const fn sound_enabled(&self) -> bool {
        self.config.sound_enabled()
    }

    /// Whether a device that remembers nothing gets haptic feedback.
    #[must_use]
    pub const fn vibration_enabled(&self) -> bool {
        self.config.vibration_enabled()
    }

    /// The values a device that remembers nothing receives.
    #[must_use]
    pub fn defaults(&self) -> Defaults {
        self.config.defaults()
    }

    /// Applies one change to the global defaults and writes the file.
    ///
    /// The write is all or nothing: a failure restores the previous values in
    /// memory and returns the error, so a panel that was answered with an error is
    /// not running on a setting the file does not hold. A change that asks for what
    /// is already there does not touch the disk.
    ///
    /// # Errors
    ///
    /// Returns the write error of the config file.
    pub fn update_defaults(&mut self, change: DefaultsChange) -> io::Result<bool> {
        let previous = self.config.clone();
        if !self.config.apply_defaults(change) {
            return Ok(false);
        }
        match self.save() {
            Ok(()) => Ok(true),
            Err(error) => {
                self.config = previous;
                Err(error)
            }
        }
    }

    /// The layout remembered for `fingerprint`, if any.
    #[must_use]
    pub fn layout_for(&self, fingerprint: &str) -> Option<&str> {
        self.config.layout_for(fingerprint)
    }

    /// The custom name remembered for `fingerprint`, if any.
    #[must_use]
    pub fn name_for(&self, fingerprint: &str) -> Option<&str> {
        self.config.name_for(fingerprint)
    }

    /// How many devices the file remembers, by name or by layout.
    #[must_use]
    pub fn device_count(&self) -> usize {
        self.config.device_count()
    }

    /// Forgets every remembered device and writes the file.
    ///
    /// A device's entry carries its custom name and the layout it chose, and nothing
    /// else lives in it: this forgets exactly those two things for every device the
    /// file knows. The global defaults, the layout catalogue and the backup a
    /// migration kept stay untouched — this forgets memory, not configuration.
    ///
    /// Returns how many devices were forgotten. The write is all or nothing: a
    /// failure puts the entries back, so a panel answered with an error is not running
    /// on memory that says every device is gone.
    ///
    /// # Errors
    ///
    /// Returns the write error of the config file.
    pub fn forget_devices(&mut self) -> io::Result<usize> {
        let forgotten = self.config.devices.len();
        if forgotten == 0 {
            return Ok(0);
        }
        let devices = std::mem::take(&mut self.config.devices);
        match self.save() {
            Ok(()) => Ok(forgotten),
            Err(error) => {
                self.config.devices = devices;
                Err(error)
            }
        }
    }

    /// Restores the values a fresh install has and writes the file.
    ///
    /// That is every global default — the language, both feedbacks and the default
    /// layout — plus every remembered device, which is what [`Self::forget_devices`]
    /// does. Layouts the user created are files in the layouts directory, not entries
    /// in this one, and neither reset can reach them.
    ///
    /// Returns how many devices were forgotten. A write that fails restores the whole
    /// previous configuration in memory, so the process never serves factory defaults
    /// that the file does not hold.
    ///
    /// # Errors
    ///
    /// Returns the write error of the config file.
    pub fn reset_to_factory(&mut self) -> io::Result<usize> {
        let previous = self.config.clone();
        let forgotten = previous.devices.len();
        if previous == Config::default() {
            return Ok(0);
        }
        self.config = Config::default();
        match self.save() {
            Ok(()) => Ok(forgotten),
            Err(error) => {
                self.config = previous;
                Err(error)
            }
        }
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
    /// touches the disk until the admin actually changes something. A custom name
    /// the device already has is kept: the two settings live in the same entry,
    /// and choosing a layout must never erase the name.
    pub fn remember_layout(&mut self, fingerprint: &str, layout: &str) -> io::Result<()> {
        if fingerprint.is_empty() || self.config.layout_for(fingerprint) == Some(layout) {
            return Ok(());
        }
        let mut entry = self
            .config
            .devices
            .remove(fingerprint)
            .unwrap_or_else(|| DeviceEntry::Settings(DeviceSettings::default()));
        entry.set_layout(layout.to_owned());
        if let Some(entry) = entry.normalized() {
            self.config.devices.insert(fingerprint.to_owned(), entry);
        }
        self.save()
    }

    /// Remembers `name` for `fingerprint`, or forgets it when it is [`None`], and
    /// writes the file.
    ///
    /// An empty string is the same as [`None`]: a device with a blank name must
    /// fall back to the automatic one instead of storing whitespace. The layout is
    /// kept, which is the whole point of a name living beside it: renaming a phone
    /// must not send it back to the default layout.
    pub fn remember_name(&mut self, fingerprint: &str, name: Option<&str>) -> io::Result<()> {
        let name = name.map(str::trim).filter(|name| !name.is_empty());
        if fingerprint.is_empty() || self.config.name_for(fingerprint) == name {
            return Ok(());
        }
        let mut entry = self
            .config
            .devices
            .remove(fingerprint)
            .unwrap_or_else(|| DeviceEntry::Settings(DeviceSettings::default()));
        entry.set_name(name.map(ToOwned::to_owned));
        if let Some(entry) = entry.normalized() {
            self.config.devices.insert(fingerprint.to_owned(), entry);
        }
        self.save()
    }

    /// Forgets the layout remembered for `fingerprint` and writes the file.
    ///
    /// Returns the layout that was dropped. The entry is gone from memory even
    /// when the write fails, so a stale value cannot make the server warn on every
    /// connection of that device; the failure is returned to be logged. A custom
    /// name this device has is kept: only the layout went stale.
    fn forget_layout(&mut self, fingerprint: &str) -> io::Result<Option<String>> {
        let Some(mut entry) = self.config.devices.remove(fingerprint) else {
            return Ok(None);
        };
        let layout = entry.layout().map(ToOwned::to_owned);
        entry.clear_layout();
        if let Some(entry) = entry.normalized() {
            self.config.devices.insert(fingerprint.to_owned(), entry);
        }
        self.save()?;
        Ok(layout)
    }

    /// Writes the in-memory settings, when the environment named a file.
    ///
    /// A file written by a newer Mando is never rewritten, and the attempt is an
    /// error rather than a silent success: the caller has to be able to say that
    /// the change was not stored instead of promising a setting the file does not
    /// hold.
    fn save(&self) -> io::Result<()> {
        let Some(directory) = self.directory.clone() else {
            return Ok(());
        };
        if !self.writable {
            warn!(
                path = %directory.join(FILE_NAME).display(),
                "la configuración la escribió una versión más nueva de Mando: no se reescribe"
            );
            return Err(io::Error::other(
                "la configuración la escribió una versión más nueva de Mando: no se reescribe, \
                 para no perder los ajustes que esta versión no entiende",
            ));
        }
        let contents = self
            .config
            .to_toml()
            .map_err(|error| io::Error::other(error.to_string()))?;
        self.writer.write(&directory, &contents)
    }
}

/// What [`read`] decided: the settings to run with, and whether the file may be
/// written again.
struct LoadedFile {
    config: Config,
    writable: bool,
}

/// Reads and validates the file of `directory`, migrating it when it is old.
///
/// Every failure mode logs exactly one warning and returns the defaults: this is
/// the only place the server decides that a broken file is survivable. A file
/// that parses but is not in the current shape is rewritten in place through
/// `writer`, after its previous contents have been kept as a backup; a failure of
/// that write is a warning, not a reason to refuse to start.
fn read(directory: &Path, writer: &dyn ConfigWriter) -> LoadedFile {
    let defaults = LoadedFile {
        config: Config::default(),
        writable: true,
    };
    let path = directory.join(FILE_NAME);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            warn!(
                path = %path.display(),
                "no hay configuración guardada: se usan los valores por defecto"
            );
            return defaults;
        }
        Err(error) => {
            warn!(
                path = %path.display(),
                %error,
                "configuración ilegible: se usan los valores por defecto"
            );
            return defaults;
        }
    };
    if text.trim().is_empty() {
        warn!(
            path = %path.display(),
            "configuración vacía: se usan los valores por defecto"
        );
        return defaults;
    }
    match Config::from_toml(&text) {
        Ok(parsed) => {
            if parsed.source_version > CURRENT_VERSION {
                warn!(
                    path = %path.display(),
                    version = parsed.source_version,
                    "la configuración la escribió una versión más nueva de Mando: se lee, pero no se reescribe"
                );
                return LoadedFile {
                    config: parsed.config,
                    writable: false,
                };
            }
            if parsed.source_version < CURRENT_VERSION {
                migrate(
                    directory,
                    &text,
                    parsed.source_version,
                    &parsed.config,
                    writer,
                );
            }
            LoadedFile {
                config: parsed.config,
                writable: true,
            }
        }
        Err(error) => {
            warn!(
                path = %path.display(),
                %error,
                "configuración ilegible: se usan los valores por defecto"
            );
            defaults
        }
    }
}

/// Rewrites a file from an older version in the current shape, keeping a backup.
///
/// The backup comes first and it is what makes the rewrite safe to attempt: the
/// previous file is exactly what the user had, and a failed rewrite leaves it in
/// place. The first backup of a version is never replaced, so a second start that
/// finds a file the first one could not write still points at the original.
fn migrate(
    directory: &Path,
    original: &str,
    source_version: u32,
    config: &Config,
    writer: &dyn ConfigWriter,
) {
    let backup = backup_path(directory, source_version);
    if !backup.exists()
        && let Err(error) = replace(&backup, original)
    {
        warn!(
            path = %backup.display(),
            %error,
            "no se pudo guardar la copia de la configuración anterior: no se migra el archivo"
        );
        return;
    }
    let contents = match config.to_toml() {
        Ok(contents) => contents,
        Err(error) => {
            warn!(
                %error,
                "no se pudo escribir la configuración migrada: se usa en memoria y el archivo sigue como estaba"
            );
            return;
        }
    };
    match writer.write(directory, &contents) {
        Ok(()) => tracing::info!(
            path = %backup.display(),
            from = source_version,
            to = CURRENT_VERSION,
            "configuración migrada: la copia de la versión anterior queda en ese archivo"
        ),
        Err(error) => warn!(
            path = %directory.join(FILE_NAME).display(),
            %error,
            "no se pudo escribir la configuración migrada: se usa en memoria y el archivo sigue como estaba"
        ),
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
        store.remember_name("", Some("Salón")).expect("ignored");

        assert_eq!(store.layout_for(""), None);
        assert_eq!(store.name_for(""), None);
        assert_eq!(store.config().device_count(), 0);
        assert!(!scratch.file().exists());
    }

    #[test]
    fn the_short_form_a_file_had_before_names_still_loads() {
        // Red environment: parse every `devices` value as a table and the file this
        // server itself wrote before names existed stops loading: the device loses
        // its layout and returns to the default on its next connection.
        let scratch = Scratch::new();
        scratch.write("default_layout = \"default\"\n\n[devices]\n6edbb434c3973303 = \"racing\"\n");

        let store = ConfigStore::load(Some(scratch.path.clone()));

        assert_eq!(store.layout_for("6edbb434c3973303"), Some("racing"));
        assert_eq!(
            store.name_for("6edbb434c3973303"),
            None,
            "a layout alone means no custom name"
        );
        assert_eq!(store.config().device_count(), 1);
    }

    #[test]
    fn a_name_and_a_layout_round_trip_together() {
        // Red environment: store one field per device and the second save drops the
        // first, which is exactly the reconnect this task has to survive.
        let scratch = Scratch::new();
        let mut store = ConfigStore::load(Some(scratch.path.clone()));
        store
            .remember_layout("abc123", "racing")
            .expect("the layout");
        store
            .remember_name("abc123", Some("Salón"))
            .expect("the name");

        let reloaded = ConfigStore::load(Some(scratch.path.clone()));
        assert_eq!(reloaded.layout_for("abc123"), Some("racing"));
        assert_eq!(reloaded.name_for("abc123"), Some("Salón"));

        let contents = scratch.contents();
        assert!(contents.contains(r#"layout = "racing""#), "{contents}");
        assert!(contents.contains(r#"name = "Salón""#), "{contents}");
    }

    #[test]
    fn adding_a_name_does_not_drop_the_layout() {
        // Red environment: write the name in place of the entry, or forget the
        // layout while building the table, and a rename sends the phone back to the
        // default layout the admin had already changed.
        let scratch = Scratch::new();
        let mut store = ConfigStore::load(Some(scratch.path.clone()));
        store.remember_layout("abc", "racing").expect("the layout");
        store.remember_name("abc", Some("Salón")).expect("the name");

        assert_eq!(store.layout_for("abc"), Some("racing"));
        assert_eq!(store.name_for("abc"), Some("Salón"));

        // And choosing a layout after the rename keeps the name: the two settings
        // live beside each other, never one over the other.
        store.remember_layout("abc", "shooter").expect("a layout");
        assert_eq!(store.name_for("abc"), Some("Salón"));
        let reloaded = ConfigStore::load(Some(scratch.path.clone()));
        assert_eq!(reloaded.name_for("abc"), Some("Salón"));
        assert_eq!(reloaded.layout_for("abc"), Some("shooter"));
    }

    #[test]
    fn a_renamed_device_does_not_rewrite_the_entries_of_the_others() {
        // Red environment: serialize every entry as a table and a rename stops the
        // file being byte-identical for the devices that never got a name; red as
        // well if the writer emits a table before a value and the file splits.
        let scratch = Scratch::new();
        scratch.write(
            "default_layout = \"default\"\n\n[devices]\naaa111 = \"racing\"\nzzz999 = \"shooter\"\n",
        );
        let mut store = ConfigStore::load(Some(scratch.path.clone()));
        store
            .remember_name("mmm555", Some("Salón"))
            .expect("the name");

        let contents = scratch.contents();
        assert!(contents.contains(r#"aaa111 = "racing""#), "{contents}");
        assert!(contents.contains(r#"zzz999 = "shooter""#), "{contents}");
        assert!(contents.contains("[devices."), "{contents}");
        assert!(contents.contains(r#"name = "Salón""#), "{contents}");

        let reloaded = ConfigStore::load(Some(scratch.path.clone()));
        assert_eq!(reloaded.layout_for("aaa111"), Some("racing"));
        assert_eq!(reloaded.layout_for("zzz999"), Some("shooter"));
        assert_eq!(reloaded.name_for("mmm555"), Some("Salón"));
        assert_eq!(reloaded.layout_for("mmm555"), None);
    }

    #[test]
    fn clearing_the_name_leaves_the_layout_and_an_empty_entry_is_removed() {
        // Red environment: keep an entry with no fields, or drop the whole entry on
        // a clear, and the phone either loses its layout or leaves a blank table
        // behind in a file a human has to read.
        let scratch = Scratch::new();
        let mut store = ConfigStore::load(Some(scratch.path.clone()));
        store.remember_layout("abc", "racing").expect("the layout");
        store.remember_name("abc", Some("Salón")).expect("the name");

        store.remember_name("abc", None).expect("the clear");
        assert_eq!(store.name_for("abc"), None);
        assert_eq!(store.layout_for("abc"), Some("racing"));
        assert!(
            scratch.contents().contains(r#"abc = "racing""#),
            "a nameless device goes back to the short form: {}",
            scratch.contents()
        );

        // A device that only had a name leaves the file entirely when it is cleared,
        // and a whitespace-only name never creates one.
        store.remember_name("def", Some("Sala")).expect("the name");
        assert_eq!(store.config().device_count(), 2);
        store.remember_name("def", Some("   ")).expect("the clear");
        assert_eq!(store.name_for("def"), None);
        assert_eq!(store.config().device_count(), 1);
    }

    #[test]
    fn a_corrupt_device_entry_does_not_take_the_server_down() {
        // Red environment: propagate the parse error from `read` and one hand-edited
        // entry keeps the whole server from starting, taking every other device's
        // layout with it.
        let scratch = Scratch::new();
        scratch.write("default_layout = \"default\"\n\n[devices]\nabc = 42\n");

        let mut store = ConfigStore::load(Some(scratch.path.clone()));
        assert_eq!(store.default_layout(), DEFAULT_LAYOUT);
        assert_eq!(store.layout_for("abc"), None);

        // The file is recoverable by the next save instead of poison for ever.
        store
            .remember_name("abc", Some("Salón"))
            .expect("a clean save");
        let reloaded = ConfigStore::load(Some(scratch.path.clone()));
        assert_eq!(reloaded.name_for("abc"), Some("Salón"));
    }

    #[test]
    fn the_global_defaults_round_trip_through_the_file() {
        // Red environment: write the new keys into memory only, or serialize them
        // after `[devices]`, and the reload answers the built-in values — the panel
        // would show a language and two switches that a restart forgets.
        let scratch = Scratch::new();
        let mut store = ConfigStore::load(Some(scratch.path.clone()));

        assert!(
            store
                .update_defaults(DefaultsChange {
                    language: Some("en".to_owned()),
                    sound_enabled: Some(false),
                    vibration_enabled: Some(false),
                    layout: Some("racing".to_owned()),
                })
                .expect("the config file")
        );

        let reloaded = ConfigStore::load(Some(scratch.path.clone()));
        assert_eq!(reloaded.language(), "en");
        assert!(!reloaded.sound_enabled());
        assert!(!reloaded.vibration_enabled());
        assert_eq!(reloaded.default_layout(), "racing");

        // And a new device reads them as one value.
        assert_eq!(
            reloaded.defaults(),
            Defaults {
                layout: "racing".to_owned(),
                sound_enabled: false,
                vibration_enabled: false,
            }
        );

        let contents = scratch.contents();
        for line in [
            r#"language = "en""#,
            "sound_enabled = false",
            "vibration_enabled = false",
            r#"default_layout = "racing""#,
        ] {
            assert!(contents.contains(line), "{line} is missing from {contents}");
        }
        // The values have to come before the tables, or the file stops being TOML.
        let devices = contents.find("[devices]").unwrap_or(contents.len());
        assert!(
            contents.find("sound_enabled").unwrap_or(usize::MAX) < devices,
            "every global default must be written above the device tables: {contents}"
        );
    }

    #[test]
    fn a_file_without_the_new_keys_loads_with_spanish_and_both_feedback_on() {
        // This is the compatibility promise for every install that predates the
        // settings modal. Red environment: make the new fields required (or default
        // them to `false`) and this file either fails to load or hands a new device
        // a silent, still pad.
        let scratch = Scratch::new();
        let original = "default_layout = \"racing\"\n\n[devices]\nabc = \"shooter\"\n";
        scratch.write(original);

        let store = ConfigStore::load(Some(scratch.path.clone()));

        assert_eq!(store.language(), DEFAULT_LANGUAGE);
        assert!(store.sound_enabled());
        assert!(store.vibration_enabled());
        assert_eq!(store.default_layout(), "racing");
        assert_eq!(store.layout_for("abc"), Some("shooter"));

        // The file of an older install is migrated once, and what it held is kept
        // beside it: a load that dropped the previous contents would turn the first
        // start after an upgrade into the only chance to read them.
        let migrated = scratch.contents();
        assert!(
            migrated.contains(&format!("version = {CURRENT_VERSION}")),
            "the migrated file must say which shape it is in: {migrated}"
        );
        assert!(
            migrated.contains("abc = \"shooter\""),
            "a device without a name keeps the short form: {migrated}"
        );
        assert_eq!(
            std::fs::read_to_string(backup_path(&scratch.path, LEGACY_VERSION))
                .expect("the previous file is kept as a backup"),
            original
        );
    }

    #[test]
    fn a_language_the_dictionary_cannot_speak_falls_back_to_spanish() {
        // Red environment: keep whatever the file says and the panel asks the
        // module for a column that does not exist, so every string on screen is a
        // bare key.
        let scratch = Scratch::new();
        scratch.write("language = \"fr\"\n");

        let store = ConfigStore::load(Some(scratch.path.clone()));
        assert_eq!(store.language(), DEFAULT_LANGUAGE);
    }

    #[test]
    fn a_failed_write_of_the_global_defaults_keeps_the_previous_values() {
        // Red environment: apply the change before saving without restoring it on a
        // failure and the panel is served a default the file never held — the next
        // restart silently undoes what the answer promised.
        let scratch = Scratch::new();
        let mut store = ConfigStore::load(Some(scratch.path.clone()));
        store
            .update_defaults(DefaultsChange {
                language: Some("en".to_owned()),
                ..DefaultsChange::default()
            })
            .expect("the first save");
        let previous = scratch.contents();

        let recorder = RecordingWriter {
            fails: true,
            ..RecordingWriter::default()
        };
        let mut failing = ConfigStore::load_with(Some(scratch.path.clone()), Arc::new(recorder));
        assert!(
            failing
                .update_defaults(DefaultsChange {
                    sound_enabled: Some(false),
                    ..DefaultsChange::default()
                })
                .is_err()
        );

        assert_eq!(scratch.contents(), previous, "the file must not change");
        assert!(failing.sound_enabled(), "the memory goes back as well");
        assert_eq!(failing.language(), "en");
    }

    #[test]
    fn a_change_that_asks_for_what_is_already_there_does_not_touch_the_file() {
        let scratch = Scratch::new();
        let recorder = RecordingWriter::default();
        let mut store =
            ConfigStore::load_with(Some(scratch.path.clone()), Arc::new(recorder.clone()));

        assert!(
            !store
                .update_defaults(DefaultsChange {
                    language: Some(DEFAULT_LANGUAGE.to_owned()),
                    sound_enabled: Some(true),
                    vibration_enabled: Some(true),
                    layout: Some(DEFAULT_LAYOUT.to_owned()),
                })
                .expect("no write needed")
        );
        assert!(recorder.written.lock().unwrap().is_empty());
        assert!(!scratch.file().exists());
    }

    /// A file with two remembered devices, a name, and settings that are not the
    /// ones a fresh install has.
    const SETTLED: &str = r#"version = 2
default_layout = "racing"
language = "en"
sound_enabled = false
vibration_enabled = false

[devices]
"3f2a91c0d4e5b607" = "shooter"

[devices."8a1c55d0e29b7f34"]
layout = "fighter-dpad"
name = "Salón"
"#;

    #[test]
    fn forgetting_the_devices_keeps_every_other_setting() {
        // Red if forgetting devices also resets a default or a name survives: the
        // panel's two buttons would stop being two acts, and the smaller one would
        // destroy settings nobody asked it to touch.
        let scratch = Scratch::new();
        scratch.write(SETTLED);
        let mut store = ConfigStore::load(Some(scratch.path.clone()));

        assert_eq!(store.forget_devices().expect("the file is writable"), 2);

        let contents = scratch.contents();
        assert!(!contents.contains("devices."), "{contents}");
        assert!(!contents.contains("Salón"), "{contents}");
        assert!(
            contents.contains(r#"default_layout = "racing""#),
            "{contents}"
        );
        assert!(contents.contains(r#"language = "en""#), "{contents}");
        assert!(contents.contains("sound_enabled = false"), "{contents}");
        assert!(contents.contains("vibration_enabled = false"), "{contents}");

        let reloaded = ConfigStore::load(Some(scratch.path.clone()));
        assert_eq!(reloaded.device_count(), 0);
        assert_eq!(reloaded.name_for("8a1c55d0e29b7f34"), None);
        assert_eq!(reloaded.layout_for("3f2a91c0d4e5b607"), None);
        assert_eq!(reloaded.language(), "en");
    }

    #[test]
    fn the_factory_reset_gives_back_what_a_fresh_install_has() {
        // Red if the reset forgets the devices but leaves the language, a feedback or
        // the default layout behind: the panel would promise "valores de fábrica" and
        // the next device would receive this machine's old choices.
        let scratch = Scratch::new();
        scratch.write(SETTLED);
        let mut store = ConfigStore::load(Some(scratch.path.clone()));

        assert_eq!(store.reset_to_factory().expect("the file is writable"), 2);

        assert_eq!(store.device_count(), 0);
        assert_eq!(store.language(), DEFAULT_LANGUAGE);
        assert!(store.sound_enabled());
        assert!(store.vibration_enabled());
        assert_eq!(store.default_layout(), DEFAULT_LAYOUT);

        let reloaded = ConfigStore::load(Some(scratch.path.clone()));
        assert_eq!(reloaded.language(), DEFAULT_LANGUAGE);
        assert_eq!(reloaded.device_count(), 0);
        assert_eq!(reloaded.default_layout(), DEFAULT_LAYOUT);
    }

    #[test]
    fn a_reset_whose_write_fails_leaves_the_file_and_the_memory_alone() {
        // Red environment: a reset that writes first and forgets after, or one that
        // keeps the change in memory when the file refuses it. The panel would answer
        // an error while the server ran on factory values no file holds, and the next
        // connection would receive settings nobody saved.
        let scratch = Scratch::new();
        scratch.write(SETTLED);
        let failing = RecordingWriter {
            fails: true,
            ..RecordingWriter::default()
        };
        let mut store = ConfigStore::load_with(Some(scratch.path.clone()), Arc::new(failing));

        assert!(store.forget_devices().is_err());
        assert_eq!(scratch.contents(), SETTLED, "the file must not change");
        assert_eq!(store.device_count(), 2, "the memory goes back as well");

        assert!(store.reset_to_factory().is_err());
        assert_eq!(scratch.contents(), SETTLED, "the file must not change");
        assert_eq!(store.language(), "en");
        assert_eq!(store.device_count(), 2);
    }

    #[test]
    fn a_reset_that_has_nothing_to_do_does_not_touch_the_file() {
        let scratch = Scratch::new();
        let recorder = RecordingWriter::default();
        let mut store =
            ConfigStore::load_with(Some(scratch.path.clone()), Arc::new(recorder.clone()));

        assert_eq!(store.forget_devices().expect("nothing to do"), 0);
        assert_eq!(store.reset_to_factory().expect("nothing to do"), 0);
        assert!(recorder.written.lock().unwrap().is_empty());
        assert!(!scratch.file().exists());
    }
}
