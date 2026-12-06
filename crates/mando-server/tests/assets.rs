//! Embedded static files and the QR endpoint: what the browser really gets.

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use mando_server::{AppState, router};
use std::collections::BTreeMap;
use std::path::Path;
use tower::ServiceExt;

const MAX_BODY: usize = 1024 * 1024;

struct Reply {
    status: StatusCode,
    content_type: String,
    cache_control: String,
    body: Vec<u8>,
}
impl Reply {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    fn content_type_starts_with(&self, prefix: &str) -> bool {
        self.content_type.starts_with(prefix)
    }
}

async fn get(path: &str) -> Reply {
    let app = router(AppState::new("test", 7355));
    let response = app
        .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
        .await
        .unwrap();

    let status = response.status();
    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    let cache_control = response
        .headers()
        .get(header::CACHE_CONTROL)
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
        cache_control,
        body,
    }
}

#[tokio::test]
async fn serves_assets_with_no_cache() {
    // Red environment: drop the `Cache-Control` header and a browser that cached
    // the sheet heuristically keeps the old one after a binary upgrade, so the
    // panel looks unchanged until the user thinks of a hard reload.
    for path in ["/styles.css", "/admin", "/sw.js"] {
        let reply = get(path).await;
        assert_eq!(reply.status, StatusCode::OK, "{path}");
        assert_eq!(
            reply.cache_control, "no-cache",
            "{path} must be revalidated, not cached heuristically"
        );
    }
}

#[tokio::test]
async fn index_serves_the_real_frontend() {
    let reply = get("/").await;

    assert_eq!(reply.status, StatusCode::OK);
    assert!(reply.content_type_starts_with("text/html"));
    assert!(
        reply.text().contains("mando-gamepad"),
        "index.html must be the webapp, not a placeholder"
    );
}

#[tokio::test]
async fn admin_serves_the_admin_panel() {
    let reply = get("/admin").await;

    assert_eq!(reply.status, StatusCode::OK);
    assert!(reply.content_type_starts_with("text/html"));
}

/// Red in the tree this test was written against, where `/admin` was a grid of
/// four cards: a status card listing the IP, the port, the pad backend and the
/// pad count, a separate card to connect a device, and no modal at all. It is red
/// there on the first assertion — there is no `<dialog>` — and it is red again on
/// the list of fields the header is no longer allowed to show, because the status
/// card carried them. Green only when the panel is device-first: one `+` control
/// that opens the connect modal, and a chip that says nothing but whether the
/// server answers.
///
/// Red again when the panel is refined: the empty state offers its own way to
/// connect, and the artwork draws the eight D-pad and face buttons as buttons
/// instead of clipped outlines. The empty-state block is red while its button does
/// not exist, and the artwork is red while its `<mask>` and `mask="url(…)"`
/// remain. The header itself is covered by
/// [`admin_header_carries_the_version_and_the_source_pill`].
#[tokio::test]
async fn admin_serves_the_device_first_panel() {
    let reply = get("/admin").await;

    assert_eq!(reply.status, StatusCode::OK);
    let body = reply.text();

    // The `+` control and the modal it opens. The accessible name says what it
    // adds; the visible word is the short one.
    assert!(
        body.contains("id=\"connect-button\"")
            && body.contains("aria-label=\"Añadir un dispositivo\""),
        "the header must carry the connect control, named for what it adds"
    );
    assert!(
        body.contains("<dialog id=\"connect-dialog\"") && body.contains("id=\"connect-close\""),
        "connecting a device must live behind a native modal with its own close button"
    );

    // The chip: a dot and one word, with nothing else in it.
    let chip_start = body
        .find("id=\"status-chip\"")
        .expect("the header must carry the status chip");
    let chip = &body[chip_start..chip_start + 400.min(body.len() - chip_start)];
    assert!(
        chip.contains("id=\"status-dot\""),
        "the chip must draw a dot"
    );
    assert!(
        chip.contains("id=\"status-server\""),
        "the chip must carry the online/offline word"
    );
    for forbidden in [
        "status-ip",
        "status-port",
        "status-vigem",
        "status-controllers",
    ] {
        assert!(
            !body.contains(forbidden),
            "the header must never show the address, the port, the pad backend or the pad count: {forbidden} is still there"
        );
    }

    // The ids the script queries must survive the restructure.
    for id in [
        "id=\"clients-list\"",
        "id=\"clients-empty\"",
        "id=\"qr-code\"",
        "id=\"url-list\"",
    ] {
        assert!(body.contains(id), "the panel needs {id}");
    }

    // The empty state is the whole page when nothing is connected, so it carries
    // its own way into the dialog instead of pointing at the `+` in the header.
    let empty_start = body
        .find("id=\"clients-empty\"")
        .expect("the panel needs the empty state");
    let empty = &body[empty_start..empty_start + 700.min(body.len() - empty_start)];
    assert!(
        empty.contains("id=\"connect-empty\""),
        "the empty state must offer the button that opens the connect dialog"
    );
    assert!(
        empty.contains("Ningún dispositivo conectado"),
        "the empty state must say, in Spanish, that no device is connected"
    );

    // The QR and the URLs are fetched when the modal opens, so no timer stands in
    // for them any more.
    assert!(
        !body.contains("setInterval"),
        "the ten-second status poll must be gone: the push channel reports the state"
    );

    // The eight controls the artwork drew as hollow symbols. The preview paints
    // them by id, so both halves matter: the ids stay, and the mask that clipped
    // their stroke away does not.
    let artwork = get("/preview/gamepad.svg").await;
    assert_eq!(artwork.status, StatusCode::OK);
    let artwork = artwork.text();
    for id in [
        "DUp", "DRight", "DDown", "DLeft", "BTop", "BRight", "BBottom", "BLeft",
    ] {
        assert!(
            artwork.contains(&format!("id=\"{id}\"")),
            "the preview paints the {id} control by that id"
        );
    }
    assert!(
        !artwork.contains("<mask") && !artwork.contains("mask=\"url("),
        "the D-pad and the face buttons must be drawn as buttons, so the artwork must carry no mask"
    );
}

/// Red in the tree this test was written against, where the panel carried the
/// version and the source link in a footer: the first assertion fails because
/// `app-version` is not inside `<header>`, and the footer assertion fails because
/// the `<footer>` element still exists. Green only when the header holds, left to
/// right, the title with the running version and then the source pill before the
/// status chip, and the page has no footer at all.
#[tokio::test]
async fn admin_header_carries_the_version_and_the_source_pill() {
    let reply = get("/admin").await;

    assert_eq!(reply.status, StatusCode::OK);
    let body = reply.text();

    // The header, left to right: the title followed by the running version, and on
    // the right the link to the source before the status chip. The version is read
    // from `/api/status`, so the number never lives in the markup.
    let header_start = body.find("<header").expect("the panel needs a header");
    let header_end = body.find("</header>").expect("the header must close") + "</header>".len();
    let header = &body[header_start..header_end];

    assert!(
        header.contains("id=\"app-version\""),
        "the header must carry the element the running version is written into"
    );
    assert!(
        body.contains("status.version"),
        "the version must come from /api/status, never from the markup"
    );
    assert!(
        !body.contains("v0.1.0"),
        "the version must not be hardcoded in the panel"
    );
    assert!(
        !body.contains("<footer"),
        "the footer must be gone: the version and the source link live in the header"
    );

    // The source pill, before the status chip, with the Octocat mark inline.
    let link_at = header
        .find("https://github.com/verdulife/mando")
        .expect("the header must link to the project");
    let chip_at = header
        .find("id=\"status-chip\"")
        .expect("the header must carry the status chip");
    assert!(
        link_at < chip_at,
        "the source pill must sit before the status chip"
    );

    let tag_at = header
        .rfind("<a ")
        .expect("the source link must be an anchor");
    let tag_end = tag_at + header[tag_at..].find('>').expect("the anchor must open") + 1;
    let tag = &header[tag_at..tag_end];
    assert!(
        tag.contains("rel=\"noreferrer\""),
        "the link keeps rel=noreferrer"
    );
    assert!(
        tag.contains("target=\"_blank\""),
        "the link opens in a new tab"
    );
    assert!(
        tag.contains("aria-label=\"Abrir el repositorio"),
        "the visible label may be short, so the link names what it opens"
    );
    assert!(
        tag.contains("rounded-full"),
        "the source link is a pill, like the status chip"
    );

    let pill = &header[link_at..chip_at];
    for mark in [
        "<svg",
        "viewBox=\"0 0 24 24\"",
        "fill=\"currentColor\"",
        "aria-hidden=\"true\"",
        "focusable=\"false\"",
        "d=\"M12 .297c-6.63",
    ] {
        assert!(
            pill.contains(mark),
            "the pill must draw the official mark inline: {mark} is missing"
        );
    }
}

#[tokio::test]
async fn stylesheet_is_served_as_css() {
    let reply = get("/styles.css").await;

    assert_eq!(reply.status, StatusCode::OK);
    assert!(reply.content_type_starts_with("text/css"));
    assert!(
        reply.body.len() > 1000,
        "the served sheet must be the compiled build, not a stub"
    );
    // `bg-panel` is a Tailwind utility used by `web/admin.html`; `web/index.html`
    // has no class attributes (its markup lives in the components), so the
    // admin panel is the scanned source that proves the CLI compiled utilities.
    assert!(
        reply.text().contains(".bg-panel"),
        "the compiled sheet must define the utilities the HTML uses"
    );
}

#[tokio::test]
async fn unknown_paths_are_not_found() {
    for path in ["/nope", "/nope.txt"] {
        let reply = get(path).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{path} must 404");
    }
}

#[tokio::test]
async fn parent_segments_never_escape_the_web_directory() {
    for path in [
        "/../Cargo.toml",
        "/layouts/../../Cargo.toml",
        "/..%2fCargo.toml",
        "/layouts%2f..%2f..%2fCargo.toml",
    ] {
        let reply = get(path).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{path} must 404");
        assert!(
            !reply.text().contains("[workspace]"),
            "{path} must not leak the manifest"
        );
    }
}

/// The served tree must never contain a dependency tree.
///
/// The exclusion cannot be proven by a fixture created while a test runs:
/// `rust-embed` fixes the embedded set at compile time, so a directory created
/// afterwards is invisible to it and the assertion would pass with the
/// `#[exclude]` removed. The guard is structural instead: `build.rs` fails the
/// build when `web/node_modules` exists, so the only environment that turns this
/// test red is one where the directory was created before compiling.
///
/// Reachable from a clean checkout:
///
/// ```sh
/// mkdir -p web/node_modules/pkg   # build fails, and this assertion fails too
/// ```
///
/// `web/build-css.sh` installs the CSS engine in `.css-engine/`, outside the
/// embedded tree, so a clean checkout has no `web/node_modules`.
#[test]
fn the_web_tree_contains_no_dependency_directory() {
    let node_modules = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/node_modules");
    assert!(
        !node_modules.exists(),
        "{} must not exist: a dependency tree inside web/ is embedded into the \
         binary and served to every device",
        node_modules.display()
    );
    assert!(
        mando_server::assets::get("node_modules/tailwindcss/package.json").is_none(),
        "the embedded set must never contain a dependency tree"
    );
}

#[tokio::test]
async fn qr_defaults_to_localhost_and_the_configured_port() {
    let reply = get("/api/qr").await;

    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(reply.content_type, "image/svg+xml");
    assert!(reply.text().starts_with("<svg"));
}

#[tokio::test]
async fn qr_encodes_the_requested_url() {
    let default = get("/api/qr").await;
    let reply = get("/api/qr?url=http://10.0.0.5:7355/").await;

    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(reply.content_type, "image/svg+xml");
    assert!(reply.text().starts_with("<svg"));
    assert_ne!(
        reply.body, default.body,
        "the requested URL must change the encoded code"
    );
}

/// Red when `web/preview/` or the preview component stops being embedded or
/// served: the panel fetches these two exact paths to draw every pad, and a `404`
/// leaves the cards blank. Red in the base tree, where `web/preview/` and
/// `web/components/mando-preview.js` do not exist yet and both extensions are
/// already allowed, so the only thing that changed is the files themselves.
#[tokio::test]
async fn the_panel_can_fetch_the_artwork_and_the_component_of_the_preview() {
    let artwork = get("/preview/gamepad.svg").await;

    assert_eq!(artwork.status, StatusCode::OK);
    assert_eq!(artwork.content_type, "image/svg+xml");
    let body = artwork.text();
    assert!(
        body.trim_start().starts_with("<svg"),
        "the browser injects this inline, so it must start at the element"
    );
    assert!(
        body.contains("id=\"BBottom\"") && body.contains("id=\"LeftStick\""),
        "the preview paints the artwork by these ids"
    );

    let component = get("/components/mando-preview.js").await;
    assert_eq!(component.status, StatusCode::OK);
    assert!(component.content_type_starts_with("text/javascript"));
    assert!(
        component
            .text()
            .contains("customElements.define('mando-preview'"),
        "the panel asks for the element this file defines"
    );
}

/// The `CODE: 'target'` entries of the preview component's mapping table.
fn button_targets(source: &str) -> BTreeMap<String, String> {
    const MARKER: &str = "const BUTTON_TARGETS = {";
    let start = source
        .find(MARKER)
        .expect("el componente declara la tabla de destinos")
        + MARKER.len();
    let rest = &source[start..];
    let body = &rest[..rest.find('}').expect("la tabla de destinos termina")];
    body.split(',')
        .filter_map(|entry| {
            let (code, target) = entry.split_once(':')?;
            Some((
                code.trim().to_owned(),
                target.trim().trim_matches('\'').to_owned(),
            ))
        })
        .collect()
}

/// The `REF: 'code'` entries of the preview component's face-button alias map.
fn canonical_codes(source: &str) -> BTreeMap<String, String> {
    const MARKER: &str = "const CANONICAL_CODES = {";
    let Some(start) = source.find(MARKER) else {
        return BTreeMap::new();
    };
    let rest = &source[start + MARKER.len()..];
    let body = &rest[..rest.find('}').expect("el mapa de alias termina")];
    body.split(',')
        .filter_map(|entry| {
            let (reference, code) = entry.split_once(':')?;
            Some((
                reference.trim().to_owned(),
                code.trim().trim_matches('\'').to_owned(),
            ))
        })
        .collect()
}

/// One file of the frontend, read from the tree the binary embeds.
fn frontend(relative: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../web")
        .join(relative);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("no se pudo leer {}: {error}", path.display()))
}

/// The `CODE: { type: "kind" }` entries of the catalogue the layout builder draws
/// its palette from.
///
/// One entry per line, which is the shape `web/layouts/diccionario.js` has: a line
/// this parser cannot read is a line that changed shape, so it fails loudly
/// instead of leaving a code unaudited.
fn catalogue(source: &str) -> BTreeMap<String, String> {
    let mut entries = BTreeMap::new();
    for line in source.lines() {
        let Some((code, rest)) = line.split_once(": {") else {
            continue;
        };
        let Some(kind) = rest.split_once("type: \"").map(|(_, tail)| tail) else {
            continue;
        };
        let Some(kind) = kind.split_once('"').map(|(kind, _)| kind) else {
            continue;
        };
        let code = code.trim();
        if code.is_empty()
            || !code
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        {
            continue;
        }
        entries.insert(code.to_owned(), kind.to_owned());
    }
    assert!(
        entries.len() > 10,
        "el diccionario tiene que declarar el catálogo entero: {entries:?}"
    );
    entries
}

/// The layout codes one catalogue entry can put on the wire.
///
/// A `button` sends its own code, because `grid-engine.js` names the component
/// after the code of the cell. The four pad containers dispatch the refs
/// `mando-pad` renders. `dpad` sends `dpadVert`/`dpadHorz`, which the session turns
/// into the four directions before anything else sees them. A joystick sends axes,
/// which reach the preview as axes and never as buttons.
fn emitted_codes(code: &str, kind: &str) -> Vec<String> {
    let refs: &[&str] = match kind {
        "ab" => &["A", "B"],
        "abx" => &["A", "B", "X"],
        "abxy" => &["A", "B", "X", "Y"],
        "dpad" => &["UP", "DOWN", "LEFT", "RIGHT"],
        "button" => return vec![code.to_owned()],
        _ => &[],
    };
    refs.iter()
        .map(|reference| (*reference).to_owned())
        .collect()
}

/// Red when the preview only understands one of the two families: the shipped
/// layouts use the pad containers (`AB`, `AX`, `AY`), and `mando-pad` dispatches
/// the refs it renders — `A`, `B`, `X`, `Y` — while a layout the builder wrote
/// places `mando-button`s, which send the catalogue codes `BA`/`BB`/`BX`/`BY`.
/// Both spellings have to name the same element of the drawing.
#[tokio::test]
async fn the_preview_lights_a_face_button_sent_as_a_pad_reference() {
    let component = get("/components/mando-preview.js").await;
    assert_eq!(component.status, StatusCode::OK);
    let source = component.text();
    let mapping = button_targets(&source);
    let aliases = canonical_codes(&source);

    // The artwork's geometry: BTop is Y, BRight is B, BBottom is A, BLeft is X.
    for (code, reference, target) in [
        ("BA", "A", "BBottom"),
        ("BB", "B", "BRight"),
        ("BX", "X", "BLeft"),
        ("BY", "Y", "BTop"),
    ] {
        assert_eq!(
            aliases.get(reference).map(String::as_str),
            Some(code),
            "la referencia {reference} tiene que plegarse al código canónico {code}"
        );
        assert_eq!(
            mapping.get(code).map(String::as_str),
            Some(target),
            "{code} tiene que encender {target}"
        );
    }
    assert_eq!(
        mapping.len(),
        16,
        "un código por elemento del dibujo: {mapping:?}"
    );
    assert_eq!(mapping.get("UP").map(String::as_str), Some("DUp"));
    assert_eq!(mapping.get("R3").map(String::as_str), Some("RStickOutline"));
}

/// Red in the tree this test was written against, where `BUTTON_TARGETS` gave one
/// element two codes — `BA` and `A` both `BBottom`, and the three other face
/// buttons the same. `_paint` walks the table in order and paints every entry from
/// its own code, so the unheld alias that follows a held one repaints the element
/// off: pressing `BA` painted `BBottom` and then `A` cleared it, which is why a
/// face button on a layout the builder wrote lit nothing. Green only when every
/// element of the drawing is named by exactly one code of the table and the other
/// family is folded in before the lookup.
#[tokio::test]
async fn the_preview_names_one_element_per_code() {
    let component = get("/components/mando-preview.js").await;
    assert_eq!(component.status, StatusCode::OK);
    let source = component.text();
    let mapping = button_targets(&source);
    let aliases = canonical_codes(&source);

    let mut claimed: BTreeMap<&str, &str> = BTreeMap::new();
    for (code, target) in &mapping {
        if let Some(previous) = claimed.insert(target.as_str(), code.as_str()) {
            panic!(
                "{target} lo encienden {previous} y {code}: el orden de la tabla decidiría \
                 la imagen y el código que llega después apagaría el que se está pulsando"
            );
        }
    }

    // An alias folds a reference into the table, so it cannot also be a key of the
    // table and it cannot name an element nobody paints.
    for (reference, code) in &aliases {
        assert!(
            !mapping.contains_key(reference),
            "{reference} está en las dos tablas: se plegaría dos veces"
        );
        assert!(
            mapping.contains_key(code),
            "{reference} se pliega a {code}, que la tabla no conoce"
        );
    }
    assert_eq!(
        aliases.len(),
        4,
        "las cuatro referencias del pad: {aliases:?}"
    );
}

/// The audit of every button code a layout can produce, as a test.
///
/// The panel lights the drawing from the code it receives, so a code with no
/// target is a button that does nothing and says nothing: that is how `BA`/`BX`
/// were dead. This walks the catalogue the layout builder draws its palette from,
/// expands each entry into the codes it can actually put on the wire, and checks
/// every one of them against the preview's tables and the artwork's ids. Red when
/// a code the catalogue declares has no element, when the preview paints an id the
/// artwork does not carry, or when a shipped layout names a token the catalogue
/// does not declare.
#[tokio::test]
async fn every_button_code_the_layouts_can_emit_lights_an_element_of_the_preview() {
    let component = get("/components/mando-preview.js").await;
    assert_eq!(component.status, StatusCode::OK);
    let source = component.text();
    let mapping = button_targets(&source);
    let aliases = canonical_codes(&source);
    let artwork = get("/preview/gamepad.svg").await.text();

    // The full table: every code a layout can produce, and the element it lights.
    // The four references are the refs `mando-pad` dispatches; the rest are
    // catalogue codes.
    let expected = [
        ("A", "BBottom"),
        ("B", "BRight"),
        ("X", "BLeft"),
        ("Y", "BTop"),
        ("BA", "BBottom"),
        ("BB", "BRight"),
        ("BX", "BLeft"),
        ("BY", "BTop"),
        ("LB", "L1"),
        ("RB", "R1"),
        ("LT", "L2"),
        ("RT", "R2"),
        ("SE", "LMeta"),
        ("ST", "RMeta"),
        ("UP", "DUp"),
        ("DOWN", "DDown"),
        ("LEFT", "DLeft"),
        ("RIGHT", "DRight"),
        ("L3", "LStickOutline"),
        ("R3", "RStickOutline"),
    ];

    let catalogue = catalogue(&frontend("layouts/diccionario.js"));
    let mut audited: BTreeMap<String, String> = BTreeMap::new();
    for (code, kind) in &catalogue {
        for emitted in emitted_codes(code, kind) {
            let canonical = aliases
                .get(&emitted)
                .cloned()
                .unwrap_or_else(|| emitted.clone());
            let element = mapping.get(&canonical).unwrap_or_else(|| {
                panic!("el código {emitted} ({code}: {kind}) no enciende nada en la vista previa")
            });
            assert!(
                artwork.contains(&format!("id=\"{element}\"")),
                "{emitted} se pinta en {element}, que el dibujo no tiene"
            );
            audited.insert(emitted, element.clone());
        }
    }
    let documented: BTreeMap<String, String> = expected
        .iter()
        .map(|(code, element)| ((*code).to_owned(), (*element).to_owned()))
        .collect();
    assert_eq!(audited, documented, "la tabla del catálogo entero");

    // The table lights nothing else: an element for a code no layout can emit is
    // a code that never arrives, not an extra target.
    for code in mapping.keys() {
        assert!(
            audited.keys().any(|emitted| emitted == code),
            "{code} está en la tabla y ningún layout lo emite"
        );
    }

    // Every token of every shipped layout is a catalogue entry, so nothing that
    // ships renders as an empty cell silently.
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/layouts");
    let mut layouts = 0;
    for entry in std::fs::read_dir(&dir).expect("the shipped layouts are in web/layouts") {
        let path = entry.expect("readable entry").path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        layouts += 1;
        let body = std::fs::read_to_string(&path).expect("readable layout");
        let layout: serde_json::Value = serde_json::from_str(&body).expect("a layout is JSON");
        for row in layout["areas"].as_array().expect("a layout has areas") {
            for token in row.as_str().expect("a row is a string").split_whitespace() {
                assert!(
                    token == "--" || catalogue.contains_key(token),
                    "{} nombra {token}, que el catálogo no declara",
                    path.display()
                );
            }
        }
    }
    assert_eq!(layouts, 9, "los nueve layouts que se entregan");
}

/// Red in the tree this test was written against: the page was capped at
/// `max-w-7xl`, the preview at `max-w-[560px]`, and the grid was two fixed Tailwind
/// column classes with intrinsic row height, so a single pad took half of a capped
/// container and the page — not the grid — was what scrolled. Green only when the
/// grid owns everything the header leaves and its shape is written from the pad
/// count as `--cols`/`--rows`.
///
/// The three places that must carry no cap are checked where they are written: the
/// page container in the markup, the card and the preview in the script that builds
/// them. The QR image keeps its own `max-w-[260px]` inside the dialog, which is not
/// one of them.
#[tokio::test]
async fn admin_grid_fills_the_window_and_follows_the_pad_count() {
    let reply = get("/admin").await;

    assert_eq!(reply.status, StatusCode::OK);
    let body = reply.text();

    let page = body.find("<body").expect("the panel needs a body");
    let container_at = page
        + body[page..]
            .find("<div")
            .expect("the page needs its container");
    let container_end = container_at + body[container_at..].find('>').expect("the div opens");
    let container = &body[container_at..container_end];
    assert!(
        container.contains("h-full") && container.contains("w-full"),
        "the page container must fill the window: {container}"
    );
    let mut places = vec!["the page container", container];
    for marker in ["card.className", "preview.className"] {
        let at = body.find(marker).expect("the panel builds its cards");
        let line = &body[at..at + body[at..].find('\n').expect("the statement ends")];
        places.push(marker);
        places.push(line);
    }
    for pair in places.chunks(2) {
        assert!(
            !pair[1].contains("max-w-"),
            "{} must not cap its width: {}",
            pair[0],
            pair[1]
        );
    }

    // The shape is written from the pad count, on the grid container itself.
    for marker in [
        "style.setProperty('--cols'",
        "style.setProperty('--rows'",
        "classList.toggle('is-scrollable'",
        "_pads.size",
    ] {
        assert!(
            body.contains(marker),
            "the panel must derive the grid shape from the pad map: {marker} is missing"
        );
    }

    // The grid consumes them: a variable column and row count, a fixed height, and
    // scrolling only in the scrollable state.
    let sheet = get("/styles.css").await;
    assert_eq!(sheet.status, StatusCode::OK);
    let css = sheet.text();
    for rule in [
        "grid-template-columns:repeat(var(--cols,2), minmax(0, 1fr))",
        "grid-template-rows:repeat(var(--rows,1), minmax(0, 1fr))",
        "grid-auto-rows:minmax(20rem,1fr)",
        "overflow:hidden",
        "overflow-y:auto",
    ] {
        assert!(
            css.contains(rule),
            "the served sheet must size the grid from the custom properties: {rule} is missing"
        );
    }

    // The drawing fills the box it is given, so a fixed-height cell cannot be
    // pushed open by a width-scaled image.
    let component = get("/components/mando-preview.js").await;
    assert_eq!(component.status, StatusCode::OK);
    let component = component.text();
    for rule in ["min-height: 0", "width: 100%", "height: 100%"] {
        assert!(
            component.contains(rule),
            "the preview must fill its box: {rule} is missing"
        );
    }
}

/// Red in the tree this test was written against: the status pill had no
/// `aria-describedby`, no tooltip element existed, and the connect control was a
/// bare `+` circle. Green only when the pill names a tooltip that ships empty and
/// is filled from the status fetched on load plus the pad map, the reveal is plain
/// CSS, and the connect control keeps the mark but also says `Añadir`.
#[tokio::test]
async fn admin_status_pill_describes_itself_with_a_tooltip() {
    let reply = get("/admin").await;

    assert_eq!(reply.status, StatusCode::OK);
    let body = reply.text();

    // The pill is the trigger: focusable, and it is described by the tooltip.
    let chip_at = body
        .find("id=\"status-chip\"")
        .expect("the panel needs the status pill");
    let chip_tag_end = chip_at + body[chip_at..].find('>').expect("the pill opens");
    let chip_tag = &body[chip_at..chip_tag_end];
    assert!(
        chip_tag.contains("aria-describedby=\"status-details\""),
        "the pill must name the element that describes it"
    );
    assert!(
        chip_tag.contains("tabindex=\"0\""),
        "the pill must be reachable by keyboard, or the panel is mouse-only"
    );

    // The tooltip is declared as one, hidden from the tree as a duplicate, and it
    // ships empty: a placeholder here would show up as a lie while the fetch fails.
    let tip_at = body
        .find("id=\"status-details\"")
        .expect("the panel needs the tooltip");
    let tip_tag_end = tip_at + body[tip_at..].find('>').expect("the tooltip opens") + 1;
    let tip_tag = &body[tip_at..tip_tag_end];
    assert!(tip_tag.contains("role=\"tooltip\""), "{tip_tag}");
    assert!(
        tip_tag.contains("aria-hidden=\"true\""),
        "the tooltip must not be read twice: {tip_tag}"
    );
    assert!(
        body[tip_tag_end..].trim_start().starts_with("</div>"),
        "the tooltip must ship empty; its values come from /api/status and the pad map"
    );

    // Filled from the one fetch the load already makes, plus the pad map.
    for marker in [
        "renderStatusTooltip",
        "_status.localIp",
        "_status.mdns",
        "_status.version",
        "_pads.size",
        "removeAttribute('data-ready')",
    ] {
        assert!(
            body.contains(marker),
            "the tooltip must be fed from the status and the pad map: {marker} is missing"
        );
    }

    // Revealed by CSS only: below the pill, right-aligned, out of the layout, no
    // pointer, and animated rather than abrupt.
    let sheet = get("/styles.css").await;
    assert_eq!(sheet.status, StatusCode::OK);
    let css = sheet.text();
    for rule in [
        ".status-tooltip{",
        ".status-tooltip:before{",
        "position:absolute",
        "pointer-events:none",
        "opacity:0",
        "visibility:hidden",
        "transition:opacity",
        "#status-wrap[data-ready=true]:hover .status-tooltip",
        "#status-wrap[data-ready=true]:focus-within .status-tooltip",
    ] {
        assert!(
            css.contains(rule),
            "the served sheet must style the tooltip: {rule} is missing"
        );
    }

    // The connect control: the mark, the visible word, and a name that says what it
    // adds instead of a bare `Añadir`.
    let button_at = body
        .find("<button id=\"connect-button\"")
        .expect("the header must carry the connect control");
    let button_end = button_at
        + body[button_at..]
            .find("</button>")
            .expect("the button closes");
    let button = &body[button_at..button_end];
    assert!(
        button.contains(">Añadir<"),
        "the control must show its label"
    );
    assert!(
        button.contains(">+<") && button.contains("aria-hidden=\"true\""),
        "the + is decorative once the word is there, or a screen reader says it twice"
    );
    assert!(
        button.contains("aria-label=\"Añadir un dispositivo\""),
        "the accessible name must say what it adds, not just the verb"
    );
}

/// Red in the tree this test was written against, where `web/fonts/` had just been
/// added but nothing declared the face: `/fonts/orbitron-600.woff2` was already
/// served (the asset table maps `woff2`), yet the stylesheet carried no
/// `@font-face` and the title asked for no family, so the browser fell back
/// silently. Green only when the subset is served as a font, the declaration points
/// at it, the title is the one place that asks for it, and the licence travels with
/// the file.
#[tokio::test]
async fn the_wordmark_font_is_served_and_only_the_title_uses_it() {
    let font = get("/fonts/orbitron-600.woff2").await;

    assert_eq!(font.status, StatusCode::OK);
    assert!(
        font.content_type_starts_with("font/woff2"),
        "a font served with another type is not applied: {}",
        font.content_type
    );
    assert!(
        font.body.len() > 4096,
        "a plausible subset, not a stub: {} bytes",
        font.body.len()
    );
    assert_eq!(
        &font.body[..4],
        b"wOF2",
        "browsers only accept the WOFF2 container"
    );

    // The face is declared once, pointing at that file, swapped in rather than
    // blocking the first paint, and limited to latin so a stray glyph stays on the
    // system stack instead of pulling another family.
    let sheet = get("/styles.css").await;
    assert_eq!(sheet.status, StatusCode::OK);
    let css = sheet.text();
    for rule in [
        "@font-face",
        "/fonts/orbitron-600.woff2",
        "font-display:swap",
        "unicode-range:",
    ] {
        assert!(
            css.contains(rule),
            "the served sheet must declare the face: {rule} is missing"
        );
    }

    // The wordmark only: the title asks for the family, and nothing else in the
    // panel does — the body text, the buttons and the tooltip stay in the sans.
    let page = get("/admin").await;
    assert_eq!(page.status, StatusCode::OK);
    let page = page.text();
    let title_at = page.find("<h1").expect("the panel needs its title");
    let title = &page[title_at..title_at + 200];
    assert!(
        title.contains("font-orbitron") && title.contains("font-semibold"),
        "the title must use the wordmark face at weight 600"
    );
    assert_eq!(
        page.matches("font-orbitron").count(),
        1,
        "the face is for the wordmark only; a second use is a running-text choice"
    );

    // The OFL requires the licence to travel with the face. It is not served — the
    // asset table has no `txt` mapping and `src/assets.rs` is outside this slice —
    // so the check is on the file that sits in `web/` and is embedded in the binary
    // with the rest of the tree.
    let licence = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/fonts/OFL.txt"),
    )
    .expect("the licence must ship next to the font");
    assert!(licence.contains("SIL Open Font License"));
    assert!(
        licence.contains("Reserved Font Name"),
        "the reserved-name note is part of what OFL 1.1 requires to travel"
    );
}

/// Red in the tree this test was written against: `--color-accent` was the flat
/// `#3b82f6` and the filled buttons painted themselves with it, so a white label
/// sat on a single hue. Green only when the palette exposes the steel ramp and every
/// filled accent surface takes one shared gradient whose lightest stop still carries
/// a white label.
///
/// The worst case is measured, not assumed: white on `#5d6972` is 5.63:1 and on
/// `#3f4a51` is 9.09:1, so the lightest stop the fill is allowed to reach is
/// `#5d6972`. The ramp's own `#8f9ba4` measures 2.84:1 with white and is therefore
/// reserved for the helmet mark, which carries no text.
#[tokio::test]
async fn the_accent_fill_is_a_gradient_a_label_can_sit_on() {
    let sheet = get("/styles.css").await;

    assert_eq!(sheet.status, StatusCode::OK);
    let css = sheet.text();
    for token in [
        "--color-accent-deep:#3f4a51",
        "--color-accent-mid:#6d7a84",
        "--color-accent-light:#8f9ba4",
        "--color-accent:#6d7a84",
    ] {
        assert!(
            css.contains(token),
            "the palette must expose the steel ramp as tokens: {token} is missing"
        );
    }

    // One rule carries the gradient, so no filled surface can drift from it.
    let at = css
        .find(".accent-fill{")
        .expect("the filled accent surfaces share one rule");
    let rule = &css[at..at + css[at..].find('}').expect("the rule closes")];
    assert!(
        rule.contains("linear-gradient(135deg"),
        "the fill must be the gradient: {rule}"
    );
    let deep = rule
        .find("var(--color-accent-deep)")
        .expect("the gradient starts at the deep end");
    let light = rule
        .find("#5d6972")
        .expect("the gradient ends at the text-safe light stop");
    assert!(
        deep < light,
        "the gradient must run from the deep end to the light one: {rule}"
    );
    assert!(
        !rule.contains("--color-accent-light"),
        "the ramp's light tone must never sit behind a label: {rule}"
    );

    // The panel asks for it and no longer fills with the flat accent.
    let page = get("/admin").await;
    assert_eq!(page.status, StatusCode::OK);
    let page = page.text();
    assert!(
        page.contains("accent-fill"),
        "the panel's filled buttons must take the shared gradient"
    );
    assert_eq!(
        page.matches("bg-accent").count(),
        0,
        "a filled accent must be the gradient; `bg-accent` is the flat colour again"
    );
}

/// Asserts that every marker is present, naming the piece of the card it belongs
/// to. The tests below read the served files the way the browser does, so each
/// marker is a string the code is really written with.
fn must_carry(source: &str, what: &str, markers: &[&str]) {
    for marker in markers {
        assert!(source.contains(marker), "{what}: {marker} is missing");
    }
}

/// Red in the tree this test was written against, where the card was a headline
/// with a pencil: nothing was called `squircle` and nothing described the device.
/// Red again when the identity was one gradient for every pad and the name sat
/// beside it. Green only when each pad's squircle takes its own soft tone from the
/// eight-tone palette, the name is gone from that row, and the info control reports
/// the platform and the address and nothing else.
///
/// There is no browser in the suite, so this is an assertion on what `/admin` and
/// `/styles.css` serve: the same markers the code is written with. The behaviour
/// they describe over a real connection is pinned by `tests/admin.rs`.
#[tokio::test]
async fn admin_card_identity_is_a_squircle_and_the_tooltip_describes_the_device() {
    let page = get("/admin").await;
    assert_eq!(page.status, StatusCode::OK);
    let body = page.text();

    // The identity: a squircle — a rounded square, not a circle — carrying the
    // player number in that pad's own colour, so two devices never share one.
    assert!(
        body.contains("`squircle squircle--${"),
        "the card's identity must be a squircle in the pad's own colour"
    );
    assert!(
        !body.contains("squircle accent-fill"),
        "one shared gradient for every pad is exactly what the palette replaced"
    );
    assert!(
        body.contains("badge.textContent = String(number)"),
        "the squircle carries the roster number and nothing else"
    );
    assert!(
        body.contains("badge.setAttribute('role', 'img')"),
        "a number alone is not a name: the squircle has to say what it is"
    );

    // The name is out of that row: the identity is the number, and nothing else.
    assert!(
        !body.contains("nameLine"),
        "the device name must not be printed beside the squircle"
    );

    // The info control, and the tooltip it points at.
    must_carry(
        &body,
        "the card needs its info control",
        &[
            "'Información del dispositivo'",
            "card-info",
            "card-tooltip",
            "setAttribute('role', 'tooltip')",
            "aria-describedby",
        ],
    );

    // What the tooltip says: the platform the browser reported and the address the
    // server sees. `/api/clients` is the only route that carries the details.
    must_carry(
        &body,
        "the info tooltip must report the platform and the address",
        &[
            "fetch('/api/clients')",
            "summary.deviceInfo",
            "detail.platform",
            "tooltipRow('Plataforma'",
            "tooltipRow('Dirección'",
            "aún no ha enviado sus datos",
        ],
    );
    for dropped in [
        "tooltipRow('Nombre'",
        "tooltipRow('Layout'",
        "tooltipRow('iOS'",
        "maxTouchPoints",
        "isIOS",
    ] {
        assert!(
            !body.contains(dropped),
            "the tooltip keeps the platform and the address; {dropped} must be gone"
        );
    }
    // A field the server has nothing for is left out instead of printed blank.
    assert!(
        body.contains("if (detail && detail.platform)"),
        "empty fields must be skipped, not printed blank"
    );

    // The squircle is sized and rounded by one rule, the palette gives it a tone per
    // slot with dark ink on top, and the panel is revealed by hover and by keyboard
    // focus, never moved by the pointer.
    let sheet = get("/styles.css").await;
    assert_eq!(sheet.status, StatusCode::OK);
    let css = sheet.text();
    for rule in [
        ".squircle{",
        ".card-info:hover .card-tooltip",
        ".card-info:focus-within .card-tooltip",
    ] {
        assert!(
            css.contains(rule),
            "the served sheet must carry the card's new rules: {rule} is missing"
        );
    }
    // Eight tones, one per slot, cycling past eight pads, with the dark ink the
    // palette's contrast depends on.
    for slot in 1..=8 {
        let rule = format!(".squircle--{slot}{{--pad:var(--color-pad-{slot})");
        assert!(
            css.contains(&rule),
            "the palette must define slot {slot}: {rule} is missing"
        );
    }
    assert!(
        css.contains("border-radius:34%"),
        "the squircle is a rounded square, not a circle: border-radius:34% is missing"
    );
    assert!(
        css.contains(".squircle{") && css.contains("color:#0a0a0a"),
        "the numeral must be dark ink: white is unreadable on every one of the eight tones"
    );
    assert!(
        !css.contains(".squircle{--tw-gradient") && !css.contains("squircle.accent-fill"),
        "the squircle takes a flat palette tone, not the shared gradient"
    );
}

/// Red in the tree this test was written against, where sound and vibration were
/// checkboxes with a visible word beside them and the state was a tick. Green only
/// when both are icon-only buttons with an accessible name, a tooltip that explains
/// them, and one shared icon whose shape — a wave or a slash — says whether they
/// are on, so the state does not rest on colour.
#[tokio::test]
async fn admin_card_accessories_are_icons_that_draw_their_state() {
    let page = get("/admin").await;
    assert_eq!(page.status, StatusCode::OK);
    let body = page.text();

    must_carry(
        &body,
        "the accessory controls are icons that draw their state",
        &[
            "aria-pressed",
            "button.title = hint",
            "button.setAttribute('aria-label', label)",
            "class=\"icon-on\"",
            "class=\"icon-off\"",
            "toggle-icon",
        ],
    );
    // No visible word on them: the drawing is the protagonist.
    assert!(
        !body.contains("caption('Sonido')") && !body.contains("caption('Vibración')"),
        "sound and vibration must carry no visible text"
    );
    assert!(
        !body.contains("function caption("),
        "the caption helper existed only for the two text labels of the accessories"
    );

    // The sheet shows one of the two groups the shared icon carries, so the two
    // states are different drawings and not two colours.
    let sheet = get("/styles.css").await;
    assert_eq!(sheet.status, StatusCode::OK);
    let css = sheet.text();
    for rule in [
        ".toggle-icon .icon-on{display:none}",
        "[aria-pressed=true]>.toggle-icon .icon-on{display:block}",
        "[aria-pressed=true]>.toggle-icon .icon-off{display:none}",
    ] {
        assert!(
            css.contains(rule),
            "the served sheet must switch the shapes: {rule} is missing"
        );
    }
}

/// Red in the tree this test was written against, where the layout control was a
/// select and the card carried a pencil: there was no dialog, no miniature and no
/// picker module. Green only when the control opens a native modal, the modal
/// offers one card per layout drawn by the grid engine the phone uses, the layout
/// in use is marked, and the pencil and the select are gone.
#[tokio::test]
async fn admin_card_opens_the_layout_picker_and_the_old_controls_are_gone() {
    let page = get("/admin").await;
    assert_eq!(page.status, StatusCode::OK);
    let body = page.text();

    // Renaming is gone from the panel. The server keeps the setting and the tests
    // that cover it; no card drives it any more, and nothing builds a select.
    for gone in [
        "editName",
        "startRename",
        "saveName",
        "'Cambiar el nombre del dispositivo'",
        "entry.label.replaceWith(input)",
        "maxLength = 24",
        "JSON.stringify({ name: value })",
        "'Nombre del dispositivo'",
        "<select",
        "<option",
        "layoutSelect",
    ] {
        assert!(
            !body.contains(gone),
            "the pencil, the field and the old select are gone: {gone} is still there"
        );
    }

    // The layout control is a button that opens a native modal, and that modal has
    // its own ways out plus the editor as its secondary action.
    must_carry(
        &body,
        "the layout control must open a dialog",
        &[
            "<dialog id=\"layout-dialog\"",
            "id=\"layout-picker-grid\"",
            "id=\"layout-picker-close\"",
            "id=\"layout-picker-builder\"",
            "window.openLayoutPicker",
            "'aria-haspopup', 'dialog'",
        ],
    );

    // The picker itself: the real grid engine, one card per layout, the one in use
    // marked, a choice reported back, and the editor reachable from there.
    let picker = get("/layout-builder.js").await;
    assert_eq!(picker.status, StatusCode::OK);
    assert!(
        picker.content_type_starts_with("text/javascript"),
        "the panel loads the picker as a module: {}",
        picker.content_type
    );
    let picker = picker.text();
    assert!(
        picker.contains("import { buildLayout } from './components/grid-engine.js'"),
        "the miniature must reuse the grid engine, not a second representation"
    );
    must_carry(
        &picker,
        "the picker must draw the real layout",
        &[
            "export function openLayoutPicker",
            "window.openLayoutPicker = openLayoutPicker",
            "showModal()",
            "dialog.close()",
            "buildLayout(config)",
            "scaleMiniatures",
            "setAttribute('data-layout-id', layout.id)",
            "aria-current",
            "style.transform = `scale(",
            "onBuild",
            ".layout-mini",
        ],
    );

    // The live channel keeps its three messages and its one-way rule, and a change
    // the server could not write still says so on the card.
    must_carry(
        &body,
        "the live stream and its notices must survive the redesign",
        &[
            "message.type === 'pads'",
            "message.type === 'pad'",
            "message.type === 'gone'",
            "applyPad(",
            "removePad(",
            "showCardNotice",
            "data.layoutNotice",
            "notice.setAttribute('role', 'status')",
        ],
    );

    // The ids the panel and its tests query keep working.
    for id in [
        "id=\"clients-list\"",
        "id=\"clients-empty\"",
        "id=\"qr-code\"",
        "id=\"url-list\"",
        "id=\"connect-dialog\"",
    ] {
        assert!(body.contains(id), "the panel still needs {id}");
    }
}

/// Red in the tree this test was written against, where the squircle was painted
/// from `playerId`: with ids 1, 2, 3 and 5 on screen a person read 1, 2, 3, 5.
/// Green only when the squircle's text, its palette slot and its accessible name
/// come from `number`, an open card repaints that number from a live `pad`, and
/// the map of cards stays keyed by the stable `playerId`.
#[tokio::test]
async fn admin_card_numbers_by_roster_position_and_keys_cards_by_player_id() {
    let page = get("/admin").await;
    assert_eq!(page.status, StatusCode::OK);
    let body = page.text();

    // The number is the position, and every visible reading of it comes from there.
    must_carry(
        &body,
        "the squircle is painted from the roster position",
        &[
            "function paintNumber(badge, number)",
            "squircle--${((number - 1) % 8) + 1}",
            "badge.textContent = String(number)",
            "badge.setAttribute('aria-label', `Mando ${number}`)",
            "paintNumber(badge, pad.number)",
        ],
    );

    // A disconnect renumbers the pads behind it, so an open panel repaints from the
    // `pad` it already receives instead of keeping the number it drew at connect.
    must_carry(
        &body,
        "a live pad message must correct a stale number",
        &[
            "if (entry.number !== pad.number)",
            "paintNumber(entry.badge, pad.number)",
        ],
    );
    assert!(
        !body.contains("pad.playerId - 1"),
        "the palette slot must follow the position, not the stable identifier"
    );

    // The card map is the identity: the stream addresses a pad by `playerId`, so a
    // renumbering never moves a card to another key.
    must_carry(
        &body,
        "the map of cards is keyed by player id",
        &[
            "_pads.get(pad.playerId)",
            "_pads.set(pad.playerId, entry)",
            "_pads.delete(playerId)",
        ],
    );
}
