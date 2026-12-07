//! `GET`, `POST`, `PUT` and `DELETE /api/layouts`, and the read route by id.
//!
//! `web/components/mando-gamepad.js` fetches `/api/layouts/{id}` while it renders,
//! `web/admin.html` lists `/api/layouts`, and `web/layout-builder.js` saves with
//! `POST /api/layouts` when it creates a layout and with `PUT /api/layouts/{id}`
//! when it rewrites the one it opened, so these routes are what make the copied
//! frontend work unchanged. Every write test pins the user directory with
//! [`AppState::with_layouts_directory`], so nothing lands in the real data
//! directory of whoever runs the suite.

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use mando_server::{AppState, router};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use tower::ServiceExt;

const MAX_BODY: usize = 256 * 1024;

struct Reply {
    status: StatusCode,
    content_type: String,
    body: Vec<u8>,
}

impl Reply {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).expect("a JSON body")
    }
}

async fn send(app: &axum::Router, method: &str, path: &str, body: Option<&str>) -> Reply {
    let mut request = Request::builder().method(method).uri(path);
    if body.is_some() {
        request = request.header("content-type", "application/json");
    }
    let request = request
        .body(body.map_or_else(Body::empty, |body| Body::from(body.to_owned())))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();

    let status = response.status();
    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    let body = axum::body::to_bytes(response.into_body(), MAX_BODY)
        .await
        .unwrap()
        .to_vec();

    Reply {
        status,
        content_type,
        body,
    }
}

async fn get(path: &str) -> Reply {
    send(&router(AppState::new("test", 7355)), "GET", path, None).await
}

#[tokio::test]
async fn layouts_are_listed_with_id_and_name_sorted_by_id() {
    let reply = get("/api/layouts").await;

    assert_eq!(reply.status, StatusCode::OK);
    assert!(reply.content_type.starts_with("application/json"));
    let layouts = reply.json();
    let entries = layouts.as_array().expect("an array of layouts");
    assert!(
        entries.len() >= 9,
        "the nine built-in layouts must be listed"
    );

    let ids: Vec<&str> = entries
        .iter()
        .map(|entry| entry["id"].as_str().expect("a string id"))
        .collect();
    let mut sorted = ids.clone();
    sorted.sort_unstable();
    assert_eq!(ids, sorted, "the catalogue is ordered by id");

    let default = entries
        .iter()
        .find(|entry| entry["id"] == "default")
        .expect("the default layout");
    assert_eq!(default["name"], "Xbox");
    for entry in entries {
        assert!(entry["id"].is_string(), "{entry}");
        assert!(entry["name"].is_string(), "{entry}");
    }
}

#[tokio::test]
async fn a_layout_is_returned_verbatim() {
    let reply = get("/api/layouts/default").await;

    assert_eq!(reply.status, StatusCode::OK);
    assert!(reply.content_type.starts_with("application/json"));
    let on_disk =
        std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/layouts/default.json"))
            .expect("the layout file in the tree");
    assert_eq!(reply.body, on_disk, "the raw layout file is served");

    let layout = reply.json();
    assert_eq!(layout["id"], "default");
    assert!(layout["areas"].is_array(), "the renderer needs `areas`");
}

#[tokio::test]
async fn an_unknown_layout_is_a_404_with_a_spanish_error() {
    let reply = get("/api/layouts/does-not-exist").await;

    assert_eq!(reply.status, StatusCode::NOT_FOUND);
    assert_eq!(
        reply.json(),
        serde_json::json!({ "error": "Layout no encontrado" })
    );
}

#[tokio::test]
async fn layout_ids_can_never_traverse_out_of_the_directory() {
    for path in [
        "/api/layouts/..%2f..%2fCargo.toml",
        "/api/layouts/..%2fCargo.toml",
        "/api/layouts/../Cargo.toml",
        "/api/layouts/%2e%2e%2f%2e%2e%2fCargo.toml",
    ] {
        let reply = get(path).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{path} must 404");
        assert!(
            !reply.text().contains("[workspace]"),
            "{path} must not read outside the layouts directory"
        );
    }
}

/// A router whose user layouts live in `directory`, so a write never lands in the
/// real data directory.
fn app_with_layouts(directory: &Path) -> axum::Router {
    router(AppState::new("test", 7355).with_layouts_directory(directory.to_path_buf()))
}

/// The six rows the editor always posts, with the bottom-right area changed, so a
/// body is recognisably not the built-in `racing` layout: `RT` became `AB`.
const EDITED_AREAS: &str = r#"[
    "LB LB LB LB SE SE ST ST RB RB RB LT",
    "LB LB LB LB SE SE ST ST RB RB RB LT",
    "LS LS LS LS PD PD PD AY AY AY AY LT",
    "LS LS LS LS PD PD PD AY AY AY AY AB",
    "LS LS LS LS PD PD PD AY AY AY AY AB",
    "LS LS LS LS PD PD PD AY AY AY AY AB"
]"#;

/// The rows above, as the JSON a route answers with.
fn edited_areas() -> Value {
    serde_json::from_str(EDITED_AREAS).expect("the edited rows are JSON")
}

/// The identifiers `GET /api/layouts` advertises, in order.
async fn catalogue_ids(app: &axum::Router) -> Vec<String> {
    send(app, "GET", "/api/layouts", None)
        .await
        .json()
        .as_array()
        .expect("an array of layouts")
        .iter()
        .map(|entry| entry["id"].as_str().expect("a string id").to_owned())
        .collect()
}

/// Every file of the user directory with its bytes, so "untouched" is exact.
fn snapshot(directory: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    std::fs::read_dir(directory)
        .expect("the layouts directory")
        .filter_map(Result::ok)
        .map(|entry| {
            let path = entry.path();
            let name = path
                .file_name()
                .expect("a file name")
                .to_string_lossy()
                .into_owned();
            (name, std::fs::read(&path).expect("a readable layout"))
        })
        .collect()
}

#[tokio::test]
async fn editing_a_catalogue_layout_rewrites_it_and_leaves_one_entry() {
    // Red in the tree this change fixes, twice over: `PUT /api/layouts/{id}` did not
    // exist (the route answered `405`), and the panel saved by deriving an identifier
    // from the name field, so editing the built-in `default` (`name: "Xbox"`) wrote
    // `xbox.json` with `201` and left `default` behind, untouched: two entries where
    // the reader had one. The assertion on the whole identifier list is what catches
    // that second copy, whichever way it is derived.
    let scratch = Scratch::new();
    let app = app_with_layouts(&scratch.path);
    let before = catalogue_ids(&app).await;

    let body = format!(r#"{{"name":"Racing","areas":{EDITED_AREAS}}}"#);
    let updated = send(&app, "PUT", "/api/layouts/racing", Some(&body)).await;
    assert_eq!(updated.status, StatusCode::OK);
    assert_eq!(
        updated.json(),
        serde_json::json!({ "success": true, "id": "racing" })
    );

    assert_eq!(
        catalogue_ids(&app).await,
        before,
        "saving an opened layout must neither add nor remove an entry"
    );
    let served = send(&app, "GET", "/api/layouts/racing", None).await;
    assert_eq!(served.status, StatusCode::OK);
    assert_eq!(served.json()["areas"], edited_areas());

    // The edit landed in the entry it opened, and in nothing else: one file, and it
    // is the one the catalogue serves under `racing`.
    assert!(scratch.path.join("racing.json").is_file());
    assert_eq!(snapshot(&scratch.path).len(), 1);
}

#[tokio::test]
async fn a_new_layout_is_created_once_and_saved_again_into_the_same_entry() {
    // Red in the tree this change fixes: the second save is the one that could not be
    // told apart from the first, because the identity was a slug of the name and the
    // update route answered `405`. A name the slug mangles — `Arcade (D-Pad)` turns
    // into `arcade-d-pad` — created another entry instead of updating the one that
    // was open.
    let scratch = Scratch::new();
    let app = app_with_layouts(&scratch.path);

    let created = send(
        &app,
        "POST",
        "/api/layouts",
        Some(r#"{"id":"mi-layout","name":"Mi Layout","areas":["--"]}"#),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED);
    let after_create = catalogue_ids(&app).await;

    let body = format!(r#"{{"name":"Mi Layout","areas":{EDITED_AREAS}}}"#);
    let updated = send(&app, "PUT", "/api/layouts/mi-layout", Some(&body)).await;
    assert_eq!(updated.status, StatusCode::OK);

    assert_eq!(
        catalogue_ids(&app).await,
        after_create,
        "saving a new layout a second time must not create another entry"
    );
    assert_eq!(
        catalogue_ids(&app)
            .await
            .iter()
            .filter(|id| *id == "mi-layout")
            .count(),
        1
    );
    let served = send(&app, "GET", "/api/layouts/mi-layout", None).await;
    assert_eq!(served.json()["areas"], edited_areas());
    assert_eq!(snapshot(&scratch.path).len(), 1);
}

#[tokio::test]
async fn a_rename_keeps_the_identity_and_stores_the_new_name() {
    // Red in the tree this change fixes: with the identifier derived from the name,
    // renaming an opened layout wrote a new entry (`mi-racing` beside `racing`)
    // instead of storing the name where the layout lives. Red again if an edit can
    // create an entry, or if the name is not stored at all.
    let scratch = Scratch::new();
    let app = app_with_layouts(&scratch.path);
    let before = catalogue_ids(&app).await;

    let body = format!(r#"{{"name":"Mi Racing","areas":{EDITED_AREAS}}}"#);
    assert_eq!(
        send(&app, "PUT", "/api/layouts/racing", Some(&body))
            .await
            .status,
        StatusCode::OK
    );

    // The name is data: it is stored in the entry it was written for, and the route
    // the editor and the phone read answers with it.
    let served = send(&app, "GET", "/api/layouts/racing", None).await;
    assert_eq!(served.json()["name"], "Mi Racing");
    assert_eq!(served.json()["id"], "racing");
    assert_eq!(served.json()["areas"], edited_areas());

    // The identity did not move: no `mi-racing`, and the catalogue is the same list
    // of identifiers it was.
    assert_eq!(catalogue_ids(&app).await, before);
    assert!(!scratch.path.join("mi-racing.json").exists());
    // A built-in identifier keeps the name the binary ships in the catalogue, which
    // is the rule T10 left in place: the shadow serves the new name, the list does
    // not rename what it was compiled with.
    let racing = send(&app, "GET", "/api/layouts", None)
        .await
        .json()
        .as_array()
        .expect("an array of layouts")
        .iter()
        .find(|entry| entry["id"] == "racing")
        .cloned()
        .expect("the racing entry");
    assert_eq!(racing["name"], "Racing");
}

#[tokio::test]
async fn a_rename_of_a_created_layout_is_what_the_catalogue_shows() {
    // The other half of the rename rule, and the one a reader can see in the sidebar:
    // an entry the user created has no shipped name to fall back to, so the stored
    // name is the catalogue's. Red while a save derives the identifier from the name
    // (a rename would create `otro` and leave `mi-layout` as it was) and red while an
    // edit rewrites the name it was given.
    let scratch = Scratch::new();
    let app = app_with_layouts(&scratch.path);
    assert_eq!(
        send(
            &app,
            "POST",
            "/api/layouts",
            Some(r#"{"id":"mi-layout","name":"Uno","areas":["--"]}"#),
        )
        .await
        .status,
        StatusCode::CREATED
    );
    let after_create = catalogue_ids(&app).await;

    let body = format!(r#"{{"name":"Otro nombre","areas":{EDITED_AREAS}}}"#);
    assert_eq!(
        send(&app, "PUT", "/api/layouts/mi-layout", Some(&body))
            .await
            .status,
        StatusCode::OK
    );

    assert_eq!(catalogue_ids(&app).await, after_create);
    let entry = send(&app, "GET", "/api/layouts", None)
        .await
        .json()
        .as_array()
        .expect("an array of layouts")
        .iter()
        .find(|entry| entry["id"] == "mi-layout")
        .cloned()
        .expect("the created entry");
    assert_eq!(entry["name"], "Otro nombre");
    assert!(!scratch.path.join("otro-nombre.json").exists());
}

#[tokio::test]
async fn a_rejected_save_leaves_the_catalogue_byte_identical() {
    // Red in the tree this change fixes: a blank name was accepted (`201`, and the
    // file was written with `"name":""`), and the update route did not exist. Both
    // are refusals now, and a refusal writes nothing: the files and the catalogue
    // body have to come back byte for byte.
    let scratch = Scratch::new();
    scratch.write(
        "mi-layout.json",
        r#"{"id":"mi-layout","name":"Mi Layout","areas":["--"]}"#,
    );
    let app = app_with_layouts(&scratch.path);
    let before = snapshot(&scratch.path);
    let catalogue_before = send(&app, "GET", "/api/layouts", None).await.body;

    // A name that carries nothing is refused instead of being replaced by a
    // placeholder: the identity is the entry, so a blank name would rename it.
    for body in [
        r#"{"name":"","areas":["--"]}"#,
        r#"{"name":"   ","areas":["--"]}"#,
    ] {
        let reply = send(&app, "PUT", "/api/layouts/mi-layout", Some(body)).await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(
            reply.json(),
            serde_json::json!({ "error": "El nombre del layout no puede estar vacío" }),
            "{body}"
        );
    }
    // The create route refuses the same name and writes nothing either.
    let reply = send(
        &app,
        "POST",
        "/api/layouts",
        Some(r#"{"id":"otro","name":" ","areas":["--"]}"#),
    )
    .await;
    assert_eq!(reply.status, StatusCode::BAD_REQUEST);
    assert_eq!(
        reply.json()["error"],
        "El nombre del layout no puede estar vacío"
    );

    // An entry the catalogue cannot serve is not created by an edit, and an
    // identifier that could traverse never becomes a path.
    let body = format!(r#"{{"name":"Otro","areas":{EDITED_AREAS}}}"#);
    let reply = send(&app, "PUT", "/api/layouts/no-existe", Some(&body)).await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND);
    assert_eq!(
        reply.json(),
        serde_json::json!({ "error": "Layout no encontrado" })
    );
    let reply = send(
        &app,
        "PUT",
        "/api/layouts/..%2f..%2fCargo.toml",
        Some(&body),
    )
    .await;
    assert_eq!(reply.status, StatusCode::BAD_REQUEST);
    // Nor by a body that is missing a field or is not JSON at all.
    for body in [
        r#"{"name":"Otro"}"#.to_owned(),
        r#"{"areas":["--"]}"#.to_owned(),
        "not json".to_owned(),
    ] {
        let reply = send(&app, "PUT", "/api/layouts/mi-layout", Some(&body)).await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{body}");
    }

    assert_eq!(
        snapshot(&scratch.path),
        before,
        "a refused save must leave every file exactly as it was"
    );
    assert_eq!(
        send(&app, "GET", "/api/layouts", None).await.body,
        catalogue_before,
        "a refused save must not change what the catalogue advertises"
    );
}

#[tokio::test]
async fn a_saved_layout_is_listed_served_and_deleted() {
    // Red before `POST`/`DELETE /api/layouts` existed: the routes answered
    // `405 METHOD_NOT_ALLOWED`. Nothing else is needed to see it, the request is
    // the frontend's own (`web/layout-builder.js`).
    let scratch = Scratch::new();
    let app = app_with_layouts(&scratch.path);
    let body = r#"{"id":"mi-layout","name":"Mi Layout","areas":["60px 1fr","1fr"]}"#;

    let saved = send(&app, "POST", "/api/layouts", Some(body)).await;
    assert_eq!(saved.status, StatusCode::CREATED);
    assert_eq!(saved.json()["id"], "mi-layout");

    // On disk, in the user directory, exactly as the renderer parses it.
    assert!(scratch.path.join("mi-layout.json").is_file());

    let catalogue = send(&app, "GET", "/api/layouts", None).await.json();
    let entry = catalogue
        .as_array()
        .expect("an array of layouts")
        .iter()
        .find(|entry| entry["id"] == "mi-layout")
        .cloned()
        .expect("the saved layout in the catalogue");
    assert_eq!(entry["name"], "Mi Layout");

    let served = send(&app, "GET", "/api/layouts/mi-layout", None).await;
    assert_eq!(served.status, StatusCode::OK);
    assert_eq!(
        served.json()["areas"],
        serde_json::json!(["60px 1fr", "1fr"])
    );

    let deleted = send(&app, "DELETE", "/api/layouts/mi-layout", None).await;
    assert_eq!(deleted.status, StatusCode::OK);
    assert!(!scratch.path.join("mi-layout.json").exists());

    assert_eq!(
        send(&app, "GET", "/api/layouts/mi-layout", None)
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    let catalogue = send(&app, "GET", "/api/layouts", None).await.json();
    assert!(
        !catalogue
            .as_array()
            .expect("an array of layouts")
            .iter()
            .any(|entry| entry["id"] == "mi-layout"),
        "a deleted layout leaves the catalogue"
    );
}

#[tokio::test]
async fn invalid_ids_missing_fields_and_unknown_layouts_are_rejected() {
    let scratch = Scratch::new();
    let app = app_with_layouts(&scratch.path);

    for body in [
        // A traversal attempt must never become a path.
        r#"{"id":"../Cargo.toml","name":"x","areas":[]}"#,
        r#"{"id":"..%2fCargo.toml","name":"x","areas":[]}"#,
        r#"{"id":"Mayusculas","name":"x","areas":[]}"#,
        r#"{"id":"","name":"x","areas":[]}"#,
        // Required fields, one at a time.
        r#"{"name":"x","areas":[]}"#,
        r#"{"id":"ok","areas":[]}"#,
        r#"{"id":"ok","name":"x"}"#,
        // Not even JSON.
        "not json",
    ] {
        let reply = send(&app, "POST", "/api/layouts", Some(body)).await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{body}");
        assert!(reply.json()["error"].is_string(), "{body}");
    }
    assert!(!scratch.path.join("../Cargo.toml.json").exists());

    // An unknown layout is a `404` on both the read and the delete route.
    assert_eq!(
        send(&app, "DELETE", "/api/layouts/does-not-exist", None)
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        send(&app, "DELETE", "/api/layouts/does-not-exist", None)
            .await
            .json(),
        serde_json::json!({ "error": "Layout no encontrado" })
    );

    // Deleting with an id that could traverse is a `400`, and the file outside the
    // directory is still there.
    for path in [
        "/api/layouts/..%2f..%2fCargo.toml",
        "/api/layouts/..%2fCargo.toml",
    ] {
        let reply = send(&app, "DELETE", path, None).await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{path}");
    }
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.toml");
    assert!(
        std::fs::read_to_string(&workspace)
            .expect("the workspace manifest")
            .contains("[workspace]"),
        "a traversal attempt must never delete a file outside the layouts directory"
    );
}

#[tokio::test]
async fn deleting_an_embedded_layout_is_a_404_and_leaves_it_served() {
    // Red while `DELETE` looks the layout up in the catalogue instead of the user
    // directory: the embedded layout would be answered `200` (or worse, removed).
    let scratch = Scratch::new();
    let app = app_with_layouts(&scratch.path);

    let deleted = send(&app, "DELETE", "/api/layouts/default", None).await;
    assert_eq!(deleted.status, StatusCode::NOT_FOUND);

    let served = send(&app, "GET", "/api/layouts/default", None).await;
    assert_eq!(served.status, StatusCode::OK);
    assert_eq!(served.json()["id"], "default");
    assert!(served.json()["areas"].is_array());
}

#[tokio::test]
async fn a_user_layout_that_shadows_a_builtin_one_is_served_and_deletable() {
    let scratch = Scratch::new();
    let app = app_with_layouts(&scratch.path);

    assert_eq!(
        send(
            &app,
            "POST",
            "/api/layouts",
            Some(r#"{"id":"default","name":"Propio","areas":["1fr"]}"#),
        )
        .await
        .status,
        StatusCode::CREATED
    );

    let served = send(&app, "GET", "/api/layouts/default", None).await;
    assert_eq!(served.json()["name"], "Propio");
    // The catalogue still advertises the built-in name, as it did before T10.
    let catalogue = send(&app, "GET", "/api/layouts", None).await.json();
    let default = catalogue
        .as_array()
        .expect("an array of layouts")
        .iter()
        .find(|entry| entry["id"] == "default")
        .cloned()
        .expect("the default layout");
    assert_eq!(default["name"], "Xbox");

    // Deleting the shadow restores the built-in one: it was never the file that
    // was embedded.
    assert_eq!(
        send(&app, "DELETE", "/api/layouts/default", None)
            .await
            .status,
        StatusCode::OK
    );
    let restored = send(&app, "GET", "/api/layouts/default", None).await;
    assert_eq!(restored.json()["name"], "Xbox");
}

/// A user layout directory under the system temp directory that cleans itself up.
struct Scratch {
    path: PathBuf,
}

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "mando-layouts-http-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&path).expect("scratch directory");
        Self { path }
    }

    fn write(&self, name: &str, contents: &str) {
        std::fs::write(self.path.join(name), contents).expect("layout file");
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

#[test]
fn the_pure_catalogue_merges_the_user_directory_with_the_embedded_one() {
    // The route handlers read the real user directory, which a test must not
    // create; the merging itself is asserted against a scratch directory, so the
    // red state is the code itself: red while the catalogue takes the content id
    // as the key, which the two last assertions below catch.
    let scratch = Scratch::new();
    scratch.write(
        "custom.json",
        r#"{"id":"custom","name":"Propio","areas":[]}"#,
    );
    // The content id says `default`, the file name does not: the catalogue keys
    // on the file name, because that is what `find` looks up.
    scratch.write(
        "mismatch.json",
        r#"{"id":"default","name":"Secuestrado","areas":[]}"#,
    );
    scratch.write("broken.json", "{ not json");

    let builtin = mando_server::layouts::builtin();
    let merged = mando_server::layouts::list(Some(&scratch.path));

    assert_eq!(merged.len(), builtin.len() + 2);
    assert_eq!(
        merged
            .iter()
            .find(|layout| layout.id == "default")
            .map(|layout| layout.name.as_str()),
        Some("Xbox"),
        "the built-in layout wins over a user file that reuses its id"
    );
    assert!(
        merged
            .iter()
            .any(|layout| layout.id == "custom" && layout.name == "Propio")
    );
    assert!(
        merged
            .iter()
            .any(|layout| layout.id == "mismatch" && layout.name == "Secuestrado"),
        "the file name is the catalogue key, so the content id is not advertised"
    );

    assert_eq!(
        mando_server::layouts::find(Some(&scratch.path), "custom"),
        Some(br#"{"id":"custom","name":"Propio","areas":[]}"#.to_vec())
    );
    assert_eq!(
        mando_server::layouts::find(Some(&scratch.path), "../Cargo.toml"),
        None,
        "an id that could traverse is rejected before touching the disk"
    );
}

#[tokio::test]
async fn a_corrupt_user_override_serves_the_builtin_layout() {
    // The page fetches `/api/layouts/default` while rendering and parses the body
    // as JSON; a corrupt override answered verbatim would break the frontend.
    // The reference body is what the server serves with no override at all, so
    // the test asserts the exact bytes a fallback must produce. Red while `find`
    // serves the user file unvalidated: the comparison would return the corrupt
    // bytes instead.
    let served = get("/api/layouts/default").await;
    assert_eq!(served.status, StatusCode::OK);
    let builtin: Value = served.json();
    assert_eq!(builtin["id"], "default");
    assert!(builtin["areas"].is_array(), "the renderer needs `areas`");

    let scratch = Scratch::new();
    scratch.write("default.json", "{ esto no es un layout");

    assert_eq!(
        mando_server::layouts::find(Some(&scratch.path), "default"),
        Some(served.body.clone()),
        "a corrupt override must fall back to the body the server serves without one"
    );
}
