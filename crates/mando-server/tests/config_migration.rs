//! The config file says which shape it is in, and an old one is migrated on load.
//!
//! Every fixture here is a file Mando really wrote, byte for byte, in one of the
//! two shapes that existed before the file carried a version. Loading one must end
//! equivalent — nothing lost: names, remembered layouts, language, sound,
//! vibration and the layout default — must rewrite it in the current shape, and
//! must keep what it replaced as a backup beside it.
//!
//! All directories live under the system temp directory and are removed by the
//! scratch type, so a failing assertion leaves nothing behind.

use mando_server::config::{
    AtomicWriter, CURRENT_VERSION, ConfigStore, ConfigWriter, FILE_NAME, LEGACY_VERSION,
    backup_path,
};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// The first shape: one layout per device, no global defaults, no version.
const FIRST_SHAPE: &str =
    "default_layout = \"racing\"\n\n[devices]\n3f2a91c0d4e5b607 = \"shooter\"\n";

/// The second shape: a device grew a name and the global defaults arrived beside
/// `default_layout`. Still no version.
const SECOND_SHAPE: &str = r#"default_layout = "shooter"
language = "en"
sound_enabled = false
vibration_enabled = false

[devices]
"3f2a91c0d4e5b607" = "racing"

[devices."8a1c55d0e29b7f34"]
layout = "fighter-dpad"
name = "Salón"

[devices."c0ffee1234567890"]
name = "Cocina"
"#;

/// A directory that removes itself, so a failing assertion leaves no trace.
struct Scratch {
    path: PathBuf,
}

impl Scratch {
    fn new(label: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "mando-migration-{label}-{}-{}",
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

    fn backup(&self, version: u32) -> String {
        std::fs::read_to_string(backup_path(&self.path, version)).unwrap_or_default()
    }

    /// The names of the entries of the directory, sorted.
    fn entries(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.path)
            .expect("the directory")
            .filter_map(Result::ok)
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// A writer that records what it was asked to write, and writes it for real.
#[derive(Debug, Clone, Default)]
struct Recording {
    written: Arc<Mutex<Vec<String>>>,
}

impl ConfigWriter for Recording {
    fn write(&self, directory: &Path, contents: &str) -> io::Result<()> {
        self.written.lock().unwrap().push(contents.to_owned());
        AtomicWriter.write(directory, contents)
    }
}

impl Recording {
    fn count(&self) -> usize {
        self.written.lock().unwrap().len()
    }
}

#[test]
fn the_first_shape_migrates_and_keeps_every_value() {
    // Red environment: treat a file with no `version` as already current and it is
    // never rewritten, so every later migration has no way to know which shape it
    // is looking at; drop the backup and the only copy of the user's settings is
    // whatever the migration happened to write.
    let scratch = Scratch::new("first-shape");
    scratch.write(FIRST_SHAPE);

    let store = ConfigStore::load(Some(scratch.path.clone()));

    assert_eq!(store.default_layout(), "racing");
    assert_eq!(store.layout_for("3f2a91c0d4e5b607"), Some("shooter"));
    assert_eq!(store.name_for("3f2a91c0d4e5b607"), None);
    // The defaults that key never had: the file predates them.
    assert_eq!(store.language(), "es-ES");
    assert!(store.sound_enabled());
    assert!(store.vibration_enabled());
    assert_eq!(store.config().device_count(), 1);

    let migrated = scratch.contents();
    assert!(
        migrated.starts_with(&format!("version = {CURRENT_VERSION}\n")),
        "the migrated file must lead with its version: {migrated}"
    );
    assert!(
        migrated.contains("default_layout = \"racing\""),
        "{migrated}"
    );
    assert!(
        migrated.contains("3f2a91c0d4e5b607 = \"shooter\""),
        "{migrated}"
    );
    assert_eq!(scratch.backup(LEGACY_VERSION), FIRST_SHAPE);
    assert_eq!(
        scratch.entries(),
        vec![
            FILE_NAME.to_owned(),
            format!("{FILE_NAME}.v{LEGACY_VERSION}.bak"),
        ]
    );
}

#[test]
fn the_second_shape_migrates_and_keeps_names_layouts_language_and_switches() {
    // Red environment: a migration that only stamps the version and re-serializes
    // the current struct loses the entry that carries a name and no layout, or
    // reverts the language and the two switches because it reads them with the
    // built-in defaults instead of the values the file holds.
    let scratch = Scratch::new("second-shape");
    scratch.write(SECOND_SHAPE);

    let store = ConfigStore::load(Some(scratch.path.clone()));

    assert_eq!(store.default_layout(), "shooter");
    assert_eq!(store.language(), "en");
    assert!(!store.sound_enabled());
    assert!(!store.vibration_enabled());
    assert_eq!(store.layout_for("3f2a91c0d4e5b607"), Some("racing"));
    assert_eq!(store.name_for("3f2a91c0d4e5b607"), None);
    assert_eq!(store.layout_for("8a1c55d0e29b7f34"), Some("fighter-dpad"));
    assert_eq!(store.name_for("8a1c55d0e29b7f34"), Some("Salón"));
    // A device that only ever got a name keeps it, with no layout invented for it.
    assert_eq!(store.layout_for("c0ffee1234567890"), None);
    assert_eq!(store.name_for("c0ffee1234567890"), Some("Cocina"));
    assert_eq!(store.config().device_count(), 3);

    let migrated = scratch.contents();
    assert!(
        migrated.starts_with(&format!("version = {CURRENT_VERSION}\n")),
        "{migrated}"
    );
    for expected in [
        "default_layout = \"shooter\"",
        "language = \"en\"",
        "sound_enabled = false",
        "vibration_enabled = false",
        "name = \"Salón\"",
        "name = \"Cocina\"",
        "layout = \"fighter-dpad\"",
        "3f2a91c0d4e5b607 = \"racing\"",
    ] {
        assert!(
            migrated.contains(expected),
            "missing «{expected}»: {migrated}"
        );
    }
    assert_eq!(scratch.backup(LEGACY_VERSION), SECOND_SHAPE);
}

#[test]
fn a_migrated_file_is_not_migrated_again() {
    // Red environment: migrate whenever the file parses — or forget to write the
    // version — and every start rewrites the config and replaces the backup with
    // the result of the previous migration.
    for (label, fixture, devices) in [
        ("again-first", FIRST_SHAPE, 1),
        ("again-second", SECOND_SHAPE, 3),
    ] {
        let scratch = Scratch::new(label);
        scratch.write(fixture);
        let _ = ConfigStore::load(Some(scratch.path.clone()));
        let migrated = scratch.contents();
        let backup = scratch.backup(LEGACY_VERSION);

        let recorder = Recording::default();
        let store = ConfigStore::load_with(Some(scratch.path.clone()), Arc::new(recorder.clone()));

        assert_eq!(
            recorder.count(),
            0,
            "a file already in the current shape must not be written: {label}"
        );
        assert_eq!(scratch.contents(), migrated, "the file must not move");
        assert_eq!(
            scratch.backup(LEGACY_VERSION),
            backup,
            "the backup must stay the original, not the last rewritten file"
        );
        // And the second load reads the same settings the first one migrated.
        assert_eq!(store.config().device_count(), devices);
    }
}

#[test]
fn a_file_from_a_newer_mando_is_read_and_never_rewritten() {
    // Red environment: migrate on any version that is not the current one and an
    // older Mando downgrades a newer file, dropping the keys it does not know on
    // the way — the one way to lose settings nobody asked it to touch.
    let scratch = Scratch::new("newer");
    let future = format!(
        "version = {}\ndefault_layout = \"racing\"\nlanguage = \"en\"\nfuture_setting = \"algo\"\n",
        CURRENT_VERSION + 7
    );
    scratch.write(&future);

    let recorder = Recording::default();
    let mut store = ConfigStore::load_with(Some(scratch.path.clone()), Arc::new(recorder.clone()));

    assert_eq!(store.default_layout(), "racing");
    assert_eq!(store.language(), "en");
    assert_eq!(recorder.count(), 0, "a newer file is never rewritten");
    assert_eq!(scratch.contents(), future);
    assert!(
        !backup_path(&scratch.path, LEGACY_VERSION).exists()
            && !backup_path(&scratch.path, CURRENT_VERSION + 7).exists(),
        "nothing was migrated, so no backup was taken: {:?}",
        scratch.entries()
    );

    // Saving is refused instead of silently downgrading the file.
    assert!(
        store
            .update_defaults(mando_server::config::DefaultsChange {
                layout: Some("shooter".to_owned()),
                ..mando_server::config::DefaultsChange::default()
            })
            .is_err()
    );
    assert_eq!(recorder.count(), 0);
    assert_eq!(scratch.contents(), future);
}

/// Writes its temporary file and fails the rename, which is exactly the pair a
/// crash between them leaves behind.
#[derive(Debug)]
struct RenameThatFails;

impl ConfigWriter for RenameThatFails {
    fn write(&self, directory: &Path, contents: &str) -> io::Result<()> {
        let temporary = directory.join(".config.toml.crash.tmp");
        let half = contents.len() / 2;
        std::fs::write(&temporary, &contents[..half])?;
        Err(io::Error::other("el rename falló"))
    }
}

#[test]
fn a_crash_mid_write_leaves_a_readable_file() {
    // Red environment: rewrite the config in place instead of through a temporary
    // file and a rename, and the crash leaves half a TOML file — the next start
    // falls back to the defaults and every device loses its layout.
    let scratch = Scratch::new("crash");
    scratch.write(SECOND_SHAPE);

    let store = ConfigStore::load_with(Some(scratch.path.clone()), Arc::new(RenameThatFails));

    // The failed migration still gives the running process its settings.
    assert_eq!(store.name_for("8a1c55d0e29b7f34"), Some("Salón"));
    assert_eq!(store.language(), "en");
    // The file is untouched and still whole, so the next start reads it.
    assert_eq!(scratch.contents(), SECOND_SHAPE);
    let recovered = ConfigStore::load(Some(scratch.path.clone()));
    assert_eq!(recovered.name_for("8a1c55d0e29b7f34"), Some("Salón"));
    assert_eq!(
        recovered.layout_for("8a1c55d0e29b7f34"),
        Some("fighter-dpad")
    );
    // The attempt that failed backed the original up before it tried, and the
    // successful one kept that same copy.
    assert_eq!(scratch.backup(LEGACY_VERSION), SECOND_SHAPE);
    assert!(
        scratch
            .contents()
            .starts_with(&format!("version = {CURRENT_VERSION}\n")),
        "the second start completes the migration: {}",
        scratch.contents()
    );
}
