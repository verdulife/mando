//! Layout catalogue: the embedded layouts, the user directory, and the writes
//! that keep the layout editor working.
//!
//! Layouts are JSON files with `{id, name, areas}`. The built-in ones are
//! embedded in the binary; the user directory adds and overrides them.
//!
//! Two rules hold the catalogue together, because the frontend fetches a layout
//! by name and parses the body while it renders:
//!
//! - The catalogue is keyed by the file name, never by the `id` field inside the
//!   file, so an advertised identifier is always one [`find`] can serve.
//! - A user file is served only when it parses as a layout object; a corrupt
//!   override falls back to the embedded layout instead of answering `200` with
//!   a body the browser cannot use.
//!
//! Every function takes the user directory as a parameter instead of reading the
//! environment itself, so the whole module is testable without mutating process
//! state.
//!
//! Writes only ever touch the user directory: an embedded layout is compiled into
//! the binary and cannot be removed or overwritten by a request. Saving a layout
//! whose id matches a built-in one is allowed — it shadows the built-in — and the
//! caller warns about it.

use crate::assets;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

/// One entry of `GET /api/layouts`, shaped as the frontend already expects.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LayoutSummary {
    /// Identifier used in URLs and in the device settings.
    pub id: String,
    /// Human readable name shown in the admin panel.
    pub name: String,
}

/// A layout file that passed validation: exactly what the renderer consumes.
///
/// `areas` must be present because `web/components/grid-engine.js` maps over it,
/// so a body without that list of grid rows fails in the browser even when it is
/// perfectly valid JSON. `name` only feeds the catalogue.
///
/// The `id` field of the file is deliberately not part of this shape: the
/// catalogue keys on the file name (see [`list`]), so a file whose content id
/// differs from its name cannot advertise an identifier that [`find`] would
/// answer with a `404`.
#[derive(Debug, Deserialize)]
struct LayoutBody {
    #[serde(default)]
    name: Option<String>,
    /// CSS grid template rows.
    areas: Option<Vec<String>>,
}

impl LayoutBody {
    /// Whether this is a layout the renderer can actually use.
    fn is_usable(&self) -> bool {
        self.areas.is_some()
    }
}

/// A layout the admin panel asked to save.
///
/// Exactly the fields `web/layout-builder.js` posts, and all three are required:
/// the file name and catalogue key come from `id`, the panel shows `name`, and
/// the renderer iterates `areas`.
#[derive(Debug, Deserialize)]
pub struct LayoutDraft {
    /// Identifier used in URLs; validated before it becomes a path.
    pub id: String,
    /// Human readable name shown in the admin panel.
    pub name: String,
    /// CSS grid template rows, stored verbatim.
    pub areas: Vec<String>,
}

/// A layout edit, addressed by its route: `PUT /api/layouts/{id}`.
///
/// The identifier is deliberately **not** in this body. An edit rewrites the entry
/// the editor opened, and that entry is the one the path names; carrying the id in
/// the body is how a save ends up keyed on something derived from the name, which
/// writes a second entry beside the first instead of updating it.
#[derive(Debug, Deserialize)]
pub struct LayoutEdit {
    /// Human readable name shown in the admin panel; a rename rides on this field.
    pub name: String,
    /// CSS grid template rows, stored verbatim.
    pub areas: Vec<String>,
}

/// A layout as it is written to disk: the same three fields the draft carries.
///
/// The `id` is stored inside the file too, because the editor exports the body
/// verbatim and re-imports it, but the catalogue still keys on the file name.
#[derive(Debug, Serialize)]
struct StoredLayout<'a> {
    id: &'a str,
    name: &'a str,
    areas: &'a [String],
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

/// Whether `id` names one of the embedded layouts.
#[must_use]
pub fn is_builtin(id: &str) -> bool {
    builtin().iter().any(|layout| layout.id == id)
}

/// Saves a layout in the user directory, replacing one with the same id.
///
/// The identifier is validated here as well as in the handler, so no caller can
/// turn it into a path outside `directory`. The file is written whole: the renderer
/// parses the body and a half-written layout would break the phone, so the bytes
/// are produced in memory first.
///
/// The name is validated too, for the same reason the id is checked twice: an entry
/// without a name is one the panel cannot show, and a save that invented a name
/// would be renaming the layout behind the reader's back.
///
/// # Errors
///
/// Returns the validation error for an unusable identifier or a blank name, and the
/// underlying I/O error when the directory or the file cannot be written.
pub fn save(directory: &Path, draft: &LayoutDraft) -> io::Result<()> {
    if !is_valid_id(&draft.id) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "identificador de layout inválido",
        ));
    }
    if !is_valid_name(&draft.name) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "el nombre del layout no puede estar vacío",
        ));
    }
    let contents = serde_json::to_vec_pretty(&StoredLayout {
        id: &draft.id,
        name: &draft.name,
        areas: &draft.areas,
    })
    .map_err(|error| io::Error::other(error.to_string()))?;
    std::fs::create_dir_all(directory)?;
    std::fs::write(directory.join(format!("{}.json", draft.id)), contents)
}

/// Removes the user layout `id`.
///
/// Returns whether a file was removed. Only the user directory is touched, so an
/// embedded layout can never be deleted: the worst that can happen is a `404` for
/// one that has no user file. An identifier that could traverse is refused as if
/// it did not exist.
///
/// # Errors
///
/// Returns the underlying I/O error when the file exists but cannot be removed.
pub fn delete(directory: &Path, id: &str) -> io::Result<bool> {
    if !is_valid_id(id) {
        return Ok(false);
    }
    match std::fs::remove_file(directory.join(format!("{id}.json"))) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// Whether the catalogue can serve `id`.
///
/// This is the rule every layout identifier has to pass before the server
/// remembers it, applies it or hands it out as a default: a layout the catalogue
/// cannot serve makes the frontend fetch a `404` with no `areas`, and
/// `web/components/grid-engine.js` then throws and leaves the pad blank. A user
/// file that shadows a built-in id answers here too, because [`find`] serves the
/// user file first.
#[must_use]
pub fn exists(user_directory: Option<&Path>, id: &str) -> bool {
    find(user_directory, id).is_some()
}

/// Raw JSON of the layout `id`, looked up in the user directory first and then
/// in the embedded set.
///
/// `id` is validated before it is used to build a path, so it can never leave
/// the layouts directory. A user file that does not parse as a layout object is
/// ignored rather than served, so the answer is either a usable layout or [`None`].
#[must_use]
pub fn find(user_directory: Option<&Path>, id: &str) -> Option<Vec<u8>> {
    if !is_valid_id(id) {
        return None;
    }
    if let Some(directory) = user_directory {
        if let Some(bytes) = validated_user_layout(directory, id) {
            return Some(bytes);
        }
    }
    assets::layout_bytes(id)
}

/// The bytes of the user layout `id`, but only when they parse as a layout.
///
/// The frontend calls `res.json()` and renders `config.areas`, so serving a
/// corrupt override would break the page instead of falling back to the
/// built-in layout.
fn validated_user_layout(directory: &Path, id: &str) -> Option<Vec<u8>> {
    let bytes = std::fs::read(directory.join(format!("{id}.json"))).ok()?;
    body_of(&bytes).map(|_| bytes)
}

/// Whether `id` is usable as a file name: `a-z`, `0-9` and dashes only.
#[must_use]
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// Whether `name` is usable as the label of a catalogue entry.
///
/// The name is data now — the identity of a saved layout is the entry the editor
/// opened, not a slug of the field — so a blank one has to be refused instead of
/// being replaced by a placeholder. Substituting a placeholder is what made the
/// save path derive an identifier out of a translated string, and it would silently
/// rename an existing layout the moment someone cleared the field.
#[must_use]
pub fn is_valid_name(name: &str) -> bool {
    !name.trim().is_empty()
}

/// Turns embedded `(file name, bytes)` pairs into summaries ordered by id.
fn summary_from_pairs(files: &[(String, Vec<u8>)]) -> Vec<LayoutSummary> {
    files
        .iter()
        .filter_map(|(file_name, bytes)| summary_of(Path::new(file_name), bytes))
        .map(|summary| (summary.id.clone(), summary))
        .collect::<BTreeMap<_, _>>()
        .into_values()
        .collect()
}

/// The summary of one layout file, keyed by its file name.
///
/// The file name wins over the `id` field inside the file: [`find`] retrieves by
/// file name, so keying on the content id would announce identifiers that later
/// answer `404`. A name that is not a valid id is skipped, because it cannot be
/// addressed through `/api/layouts/{id}` anyway.
fn summary_of(path: &Path, bytes: &[u8]) -> Option<LayoutSummary> {
    let id = path.file_stem()?.to_str()?;
    if !is_valid_id(id) {
        return None;
    }
    let body = body_of(bytes)?;
    Some(LayoutSummary {
        name: body.name.unwrap_or_else(|| id.to_owned()),
        id: id.to_owned(),
    })
}

/// A layout file, if it parses as one the renderer can use.
fn body_of(bytes: &[u8]) -> Option<LayoutBody> {
    let body: LayoutBody = serde_json::from_slice(bytes).ok()?;
    body.is_usable().then_some(body)
}

/// Every readable `.json` layout of the user directory.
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
        .filter_map(|path| {
            let bytes = std::fs::read(&path).ok()?;
            summary_of(&path, &bytes)
        })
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
        // Valid JSON, but not a layout the renderer can use: it has no `areas`.
        scratch.write("not-a-layout.json", br#"{"hello":"world"}"#);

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
    fn a_corrupt_user_override_falls_back_to_the_embedded_layout() {
        // Red while `find` returns the user file without validating it: the
        // browser calls `res.json()` and renders `config.areas`, so an override
        // answered unvalidated breaks the page instead of falling back. The
        // fixture is the scratch directory itself, so this is red in any
        // checkout, no environment needed.
        let scratch = Scratch::new();
        scratch.write("default.json", b"{ not json");

        assert_eq!(
            find(Some(&scratch.path), "default"),
            assets::layout_bytes("default"),
            "a corrupt override must fall back to the built-in layout"
        );
    }

    #[test]
    fn a_user_file_that_is_not_a_layout_object_falls_back_to_the_embedded_one() {
        // Red without the shape check: this body parses as JSON, so a `find`
        // that only read the bytes would serve it, and the renderer fails on a
        // string where it iterates grid rows.
        let scratch = Scratch::new();
        scratch.write(
            "default.json",
            br#"{"id":"default","name":"Roto","areas":"no"}"#,
        );

        assert_eq!(
            find(Some(&scratch.path), "default"),
            assets::layout_bytes("default")
        );
    }

    #[test]
    fn a_corrupt_user_file_without_an_embedded_twin_is_not_found() {
        // Red without validation: the corrupt bytes would be served with `200`.
        // A fallback to the embedded set is not optional here either, because
        // there is nothing to fall back to and the answer has to be a `404`.
        let scratch = Scratch::new();
        scratch.write("custom.json", b"{ not json");

        assert_eq!(find(Some(&scratch.path), "custom"), None);
    }

    #[test]
    fn the_catalogue_keys_on_the_file_name_not_the_content_id() {
        // Red while the catalogue trusts the content id: it announced `other`,
        // which `find`, looking up by file name, answers with a `404`.
        let scratch = Scratch::new();
        scratch.write("custom.json", &header("other", "Otro"));

        let layouts = list(Some(&scratch.path));
        let ids: Vec<&str> = layouts.iter().map(|layout| layout.id.as_str()).collect();
        assert!(ids.contains(&"custom"), "{ids:?}");
        assert!(!ids.contains(&"other"), "{ids:?}");
        assert_eq!(
            find(Some(&scratch.path), "custom"),
            Some(header("other", "Otro"))
        );
        assert_eq!(find(Some(&scratch.path), "other"), None);
    }

    #[test]
    fn user_files_whose_names_are_not_valid_ids_are_skipped() {
        // Red while the file name is not validated: `Mayusculas` and
        // `con espacio` reached the catalogue although their URL form cannot be
        // requested. `bien.json` keeps the skip from being over-broad.
        let scratch = Scratch::new();
        scratch.write("Mayusculas.json", &header("mayusculas", "Mayúsculas"));
        scratch.write("con espacio.json", &header("con-espacio", "Espacio"));
        scratch.write("bien.json", &header("bien", "Bien"));

        let layouts = list(Some(&scratch.path));
        let ids: Vec<&str> = layouts.iter().map(|layout| layout.id.as_str()).collect();
        assert_eq!(ids.iter().filter(|id| **id == "bien").count(), 1);
        assert!(!ids.contains(&"mayusculas"), "{ids:?}");
        assert!(!ids.contains(&"con-espacio"), "{ids:?}");
        assert_eq!(layouts.len(), builtin().len() + 1);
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
