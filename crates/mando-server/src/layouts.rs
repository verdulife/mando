//! Read-only access to the layout catalogue.
//!
//! Layouts are JSON files with `{id, name, areas}`. The built-in ones are
//! embedded in the binary; the user directory adds and overrides them. Writing,
//! deleting and per-device persistence are task T10.
//!
//! Every function takes the user directory as a parameter instead of reading the
//! environment itself, so the whole module is testable without mutating process
//! state.

use crate::assets;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// One entry of `GET /api/layouts`, shaped as the frontend already expects.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LayoutSummary {
    /// Identifier used in URLs and in the device settings.
    pub id: String,
    /// Human readable name shown in the admin panel.
    pub name: String,
}

/// Header of a layout file: enough to list it without shipping the whole body.
#[derive(Debug, Deserialize)]
struct LayoutHeader {
    id: String,
    #[serde(default)]
    name: Option<String>,
}

impl LayoutHeader {
    fn summary(self) -> LayoutSummary {
        LayoutSummary {
            name: self.name.unwrap_or_else(|| self.id.clone()),
            id: self.id,
        }
    }
}

/// The user directory, resolved from the environment.
#[must_use]
pub fn user_directory() -> Option<PathBuf> {
    user_directory_from(
        std::env::var_os("XDG_DATA_HOME").as_deref(),
        std::env::var_os("HOME").as_deref(),
    )
}

/// `$XDG_DATA_HOME/mando/layouts`, or `~/.local/share/mando/layouts` when the
/// variable is unset or empty.
fn user_directory_from(xdg_data_home: Option<&OsStr>, home: Option<&OsStr>) -> Option<PathBuf> {
    let base = xdg_data_home
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            home.filter(|value| !value.is_empty())
                .map(|home| PathBuf::from(home).join(".local").join("share"))
        })?;
    Some(base.join("mando").join("layouts"))
}

/// Built-in layouts on their own, ordered by id.
#[must_use]
pub fn builtin() -> Vec<LayoutSummary> {
    summary_from_pairs(&assets::layout_files())
}

/// The whole catalogue: built-in layouts plus the user directory, deduplicated
/// by id with the built-in one winning, ordered by id.
#[must_use]
pub fn list(user_directory: Option<&Path>) -> Vec<LayoutSummary> {
    let mut catalogue: BTreeMap<String, String> = BTreeMap::new();
    for layout in builtin() {
        catalogue.insert(layout.id, layout.name);
    }
    for layout in summaries_in(user_directory) {
        // A built-in layout keeps its name even if a user file shadows it.
        catalogue.entry(layout.id).or_insert(layout.name);
    }
    catalogue
        .into_iter()
        .map(|(id, name)| LayoutSummary { id, name })
        .collect()
}

/// Raw JSON of the layout `id`, looked up in the user directory first and then
/// in the embedded set.
///
/// `id` is validated before it is used to build a path, so it can never leave
/// the layouts directory.
#[must_use]
pub fn find(user_directory: Option<&Path>, id: &str) -> Option<Vec<u8>> {
    if !is_valid_id(id) {
        return None;
    }
    if let Some(directory) = user_directory {
        if let Ok(bytes) = std::fs::read(directory.join(format!("{id}.json"))) {
            return Some(bytes);
        }
    }
    assets::layout_bytes(id)
}

/// Whether `id` is usable as a file name: `a-z`, `0-9` and dashes only.
#[must_use]
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// Turns embedded `(file name, bytes)` pairs into summaries ordered by id.
fn summary_from_pairs(files: &[(String, Vec<u8>)]) -> Vec<LayoutSummary> {
    files
        .iter()
        .filter_map(|(_, bytes)| header_of(bytes))
        .map(|header| {
            let summary = header.summary();
            (summary.id.clone(), summary)
        })
        .collect::<BTreeMap<_, _>>()
        .into_values()
        .collect()
}

fn header_of(bytes: &[u8]) -> Option<LayoutHeader> {
    serde_json::from_slice(bytes).ok()
}

/// Every readable `.json` layout of the user directory, in directory order.
fn summaries_in(directory: Option<&Path>) -> Vec<LayoutSummary> {
    let Some(directory) = directory else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(directory) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "json")
        })
        .filter_map(|path| std::fs::read(path).ok())
        .filter_map(|bytes| header_of(&bytes))
        .map(LayoutHeader::summary)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn header(id: &str, name: &str) -> Vec<u8> {
        serde_json::json!({ "id": id, "name": name, "areas": [] })
            .to_string()
            .into_bytes()
    }

    /// A directory that removes itself, so a failing assertion leaves no trace.
    struct Scratch {
        path: PathBuf,
    }

    impl Scratch {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "mando-layouts-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&path).expect("scratch directory");
            Self { path }
        }

        fn write(&self, name: &str, bytes: &[u8]) {
            std::fs::write(self.path.join(name), bytes).expect("layout file");
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn builtin_layouts_are_listed_by_id() {
        let layouts = builtin();
        let ids: Vec<&str> = layouts.iter().map(|layout| layout.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "arcade-dpad",
                "arcade-joystick",
                "default",
                "fighter-dpad",
                "fighter-joystick",
                "gameboy-dpad",
                "gameboy-joystick",
                "racing",
                "shooter",
            ]
        );
        let default = layouts
            .iter()
            .find(|layout| layout.id == "default")
            .expect("the default layout");
        assert_eq!(default.name, "Xbox");
    }

    #[test]
    fn a_missing_user_directory_is_not_an_error() {
        assert_eq!(list(None), builtin());
        assert_eq!(
            list(Some(Path::new("/nonexistent/mando-layouts"))),
            builtin()
        );
    }

    #[test]
    fn user_layouts_are_merged_and_ordered_by_id() {
        let scratch = Scratch::new();
        scratch.write("zzz-custom.json", &header("zzz-custom", "Custom"));
        scratch.write("aaa-custom.json", &header("aaa-custom", "Otro"));

        let layouts = list(Some(&scratch.path));
        let ids: Vec<&str> = layouts.iter().map(|layout| layout.id.as_str()).collect();
        assert_eq!(ids.first(), Some(&"aaa-custom"));
        assert_eq!(ids.last(), Some(&"zzz-custom"));
        assert!(ids.contains(&"default"));
        assert_eq!(layouts.len(), builtin().len() + 2);
    }

    #[test]
    fn the_builtin_layout_wins_over_a_user_file_with_the_same_id() {
        let scratch = Scratch::new();
        scratch.write("default.json", &header("default", "Secuestrado"));
        scratch.write("custom.json", &header("custom", "Propio"));

        let layouts = list(Some(&scratch.path));
        let default = layouts
            .iter()
            .find(|layout| layout.id == "default")
            .expect("the default layout");
        assert_eq!(default.name, "Xbox");
        assert_eq!(
            layouts
                .iter()
                .filter(|layout| layout.id == "default")
                .count(),
            1
        );
        assert_eq!(
            layouts
                .iter()
                .find(|layout| layout.id == "custom")
                .expect("the user layout")
                .name,
            "Propio"
        );
    }

    #[test]
    fn broken_and_foreign_files_in_the_user_directory_are_skipped() {
        let scratch = Scratch::new();
        scratch.write("broken.json", b"{ not json");
        scratch.write("notes.txt", b"hola");
        scratch.write("nameless.json", br#"{"areas":[]}"#);

        assert_eq!(list(Some(&scratch.path)), builtin());
    }

    #[test]
    fn a_layout_without_a_name_falls_back_to_its_id() {
        let scratch = Scratch::new();
        scratch.write("plain.json", br#"{"id":"plain","areas":[]}"#);

        let layouts = list(Some(&scratch.path));
        let plain = layouts
            .iter()
            .find(|layout| layout.id == "plain")
            .expect("the user layout");
        assert_eq!(plain.name, "plain");
    }

    #[test]
    fn find_returns_the_embedded_bytes_verbatim() {
        let embedded = find(None, "default").expect("the embedded default layout");
        assert_eq!(
            embedded,
            assets::layout_bytes("default").expect("the embedded default layout")
        );
        let on_disk = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../web/layouts/default.json"
        ))
        .expect("the layout file in the tree");
        assert_eq!(
            embedded, on_disk,
            "the endpoint must return the layout file verbatim"
        );
    }

    #[test]
    fn the_user_directory_wins_over_the_embedded_layout() {
        let scratch = Scratch::new();
        scratch.write("default.json", &header("default", "Propio"));
        assert_eq!(
            find(Some(&scratch.path), "default").expect("the user default layout"),
            header("default", "Propio")
        );
    }

    #[test]
    fn unknown_layouts_are_not_found() {
        assert_eq!(find(None, "does-not-exist"), None);
    }

    #[test]
    fn ids_that_could_traverse_are_rejected_before_touching_the_disk() {
        let scratch = Scratch::new();
        scratch.write("default.json", &header("default", "Propio"));
        for id in [
            "..",
            "../Cargo.toml",
            "..%2fCargo.toml",
            "default/../../Cargo.toml",
            "/etc/passwd",
            "..\\..\\Cargo.toml",
            "Default",
            "default.json",
            "",
            "default ",
        ] {
            assert_eq!(find(Some(&scratch.path), id), None, "{id:?}");
            assert!(!is_valid_id(id), "{id:?}");
        }
    }

    #[test]
    fn valid_ids_use_only_safe_characters() {
        for id in ["default", "arcade-dpad", "a", "x1", "1-2-3"] {
            assert!(is_valid_id(id), "{id}");
        }
    }

    #[test]
    fn the_user_directory_prefers_the_xdg_data_home() {
        assert_eq!(
            user_directory_from(Some(OsStr::new("/data")), Some(OsStr::new("/home/tester"))),
            Some(PathBuf::from("/data/mando/layouts"))
        );
        assert_eq!(
            user_directory_from(Some(OsStr::new("")), Some(OsStr::new("/home/tester"))),
            Some(PathBuf::from("/home/tester/.local/share/mando/layouts"))
        );
        assert_eq!(
            user_directory_from(None, Some(OsStr::new("/home/tester"))),
            Some(PathBuf::from("/home/tester/.local/share/mando/layouts"))
        );
        assert_eq!(user_directory_from(None, None), None);
        assert_eq!(user_directory_from(Some(OsStr::new("")), None), None);
    }

    #[test]
    fn the_real_user_directory_lives_under_a_data_directory() {
        // Reads the environment without mutating it; only the suffix is fixed.
        if let Some(directory) = user_directory() {
            assert!(
                directory.ends_with(Path::new("mando").join("layouts")),
                "{}",
                directory.display()
            );
        }
    }
}
