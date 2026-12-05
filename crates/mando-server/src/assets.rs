//! Browser frontend embedded in the binary.
//!
//! The webapp lives in `web/`, a verbatim copy of the legacy `src/public/`
//! tree, and is embedded with `rust-embed`: no bundler, no filesystem reads in
//! a release build. In a debug build (tests included) `rust-embed` reads
//! `web/` from disk, so editing a file needs no rebuild.

use rust_embed::RustEmbed;

/// Extensions the webapp uses, with the `Content-Type` they are served as.
///
/// Anything outside this list is not served, matching the Bun server.
const CONTENT_TYPES: [(&str, &str); 12] = [
    ("html", "text/html; charset=utf-8"),
    ("json", "application/json; charset=utf-8"),
    ("js", "text/javascript; charset=utf-8"),
    ("css", "text/css; charset=utf-8"),
    ("png", "image/png"),
    ("svg", "image/svg+xml"),
    ("ico", "image/x-icon"),
    ("woff2", "font/woff2"),
    ("woff", "font/woff"),
    ("ttf", "font/ttf"),
    ("otf", "font/otf"),
    ("eot", "application/vnd.ms-fontobject"),
];

/// The `web/` directory compiled into the binary.
///
/// `node_modules` is excluded because a dependency tree must never reach a
/// device: in a release it would be embedded, and in a debug build it would be
/// readable. The exclusion is only defence in depth, because `rust-embed` fixes
/// the embedded set while compiling and cannot see a directory created later;
/// the real guarantee is `build.rs`, which fails the build when
/// `web/node_modules` exists. `web/build-css.sh` installs the Tailwind engine in
/// `.css-engine/` for exactly this reason.
#[derive(RustEmbed)]
#[folder = "../../web"]
#[exclude = "node_modules/**"]
struct Embedded;

/// A file ready to be sent to the browser.
#[derive(Debug)]
pub struct Asset {
    /// Raw bytes of the file.
    pub bytes: Vec<u8>,
    /// Value for the `Content-Type` header.
    pub content_type: &'static str,
}

/// Looks up the asset at `path`, relative to `web/` (for example `styles.css`
/// or `components/mando-pad.js`).
///
/// Returns [`None`] for a path that leaves `web/` or whose extension the webapp
/// does not use. A path containing a `..` segment is rejected before the
/// embedded file set is consulted at all.
#[must_use]
pub fn get(path: &str) -> Option<Asset> {
    if has_parent_segment(path) {
        return None;
    }
    let content_type = content_type_of(path)?;
    let file = Embedded::get(path)?;
    Some(Asset {
        bytes: file.data.into_owned(),
        content_type,
    })
}

/// Whether any segment of `path` is `..`, which would escape `web/`.
fn has_parent_segment(path: &str) -> bool {
    path.split(['/', '\\']).any(|segment| segment == "..")
}

/// Every embedded layout file, as `(file name, raw bytes)` pairs ordered by
/// file name.
///
/// Only `layouts/*.json` is considered: the layout catalogue is read from the
/// embedded set, never from the filesystem.
#[must_use]
pub fn layout_files() -> Vec<(String, Vec<u8>)> {
    Embedded::iter()
        .filter(|path| is_layout_path(path))
        .filter_map(|path| {
            let bytes = Embedded::get(&path)?.data.into_owned();
            Some((path.into_owned(), bytes))
        })
        .collect()
}

/// Raw bytes of the embedded layout `id`, or [`None`] when it does not exist.
#[must_use]
pub fn layout_bytes(id: &str) -> Option<Vec<u8>> {
    Embedded::get(&format!("layouts/{id}.json")).map(|file| file.data.into_owned())
}

/// Whether `path` is a layout file: `layouts/<name>.json`, no subdirectories.
fn is_layout_path(path: &str) -> bool {
    path.strip_prefix("layouts/").is_some_and(|name| {
        !name.contains('/')
            && std::path::Path::new(name)
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("json"))
    })
}

/// `Content-Type` for the extension of the last segment of `path`.
fn content_type_of(path: &str) -> Option<&'static str> {
    let file_name = path.rsplit('/').next()?;
    let (_, extension) = file_name.rsplit_once('.')?;
    let extension = extension.to_ascii_lowercase();
    CONTENT_TYPES
        .iter()
        .find(|(known, _)| *known == extension)
        .map(|(_, content_type)| *content_type)
}
