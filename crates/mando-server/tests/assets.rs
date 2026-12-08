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

/// Red environment: the game exists in the tree but nothing serves it, or the route
/// answers the panel instead. The demo is what turns "the pads work" into something a
/// person can see, so an address nobody can type would leave it unreachable.
#[tokio::test]
async fn the_demo_game_is_served_at_its_own_address() {
    for path in ["/demo", "/pixel-brawl.html"] {
        let reply = get(path).await;
        assert_eq!(reply.status, StatusCode::OK, "{path}");
        assert!(
            reply.content_type_starts_with("text/html"),
            "{path} must be a page, not an asset of another kind"
        );
        assert!(
            reply.text().contains("PIXEL BRAWL"),
            "{path} must serve the game itself"
        );
    }

    // And the panel points at it, so it is reachable without knowing the file name.
    let panel = get("/admin").await;
    assert_eq!(panel.status, StatusCode::OK);
    let body = panel.text();
    assert!(
        body.contains("href=\"/demo\""),
        "the header must link to the demo"
    );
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
            && body.contains("data-i18n-aria-label=\"header.addAria\""),
        "the header must carry the connect control, named for what it adds through the dictionary"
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
        empty.contains("data-i18n=\"empty.title\""),
        "the empty state must say, through the dictionary, that no device is connected"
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
/// version and the source link in a footer: the first assertion fails because the
/// header still carries `app-version`, and the `settings-version` assertion fails
/// because the version lived nowhere else. Green only when the header holds, left
/// to right, the title and then the source pill after the status chip, and the
/// version has moved to the foot of the settings modal — which
/// [`the_settings_modal_carries_the_three_controls_and_the_foot_mark`] pins.
#[tokio::test]
async fn admin_header_carries_the_source_pill_and_never_the_version() {
    let reply = get("/admin").await;

    assert_eq!(reply.status, StatusCode::OK);
    let body = reply.text();

    // The header, left to right: the title, and on the right the status chip, the
    // settings control and the link to the source. The version is not here any
    // more: it is at the foot of the settings modal.
    let header_start = body.find("<header").expect("the panel needs a header");
    let header_end = body.find("</header>").expect("the header must close") + "</header>".len();
    let header = &body[header_start..header_end];

    assert!(
        !header.contains("app-version"),
        "the header must carry no version: it lives at the foot of the settings modal"
    );
    assert!(
        !body.contains("id=\"app-version\""),
        "the version element must have moved into the modal, not been renamed in place"
    );
    assert!(
        body.contains("_status.version") && body.contains("t('settings.version'"),
        "the version must come from /api/status into the modal's foot, never from the markup"
    );
    assert!(
        !body.contains("t('status.version'"),
        "the status sheet gave the version up: the modal foot is its only home"
    );
    assert!(
        !body.contains("v0.1.0"),
        "the version must not be hardcoded in the panel"
    );
    assert!(
        !body.contains("<footer"),
        "no page-level footer may come back: the mark and the version live in the modal"
    );

    // The source pill sits last, behind a divider: everything to its left acts on
    // the app, it only points at the repository. Red before the header was
    // reordered, when the pill led the group.
    let link_at = header
        .find("https://github.com/verdulife/mando")
        .expect("the header must link to the project");
    let chip_at = header
        .find("id=\"status-chip\"")
        .expect("the header must carry the status chip");
    let gear_at = header
        .find("id=\"settings-button\"")
        .expect("the header must carry the settings control");
    assert!(
        chip_at < gear_at && gear_at < link_at,
        "the header reads status, settings, then the source pill"
    );
    let divider_at = header
        .find("w-px h-6 bg-panel-border")
        .expect("a divider must separate the app's actions from the source pill");
    assert!(
        divider_at < link_at,
        "the divider must sit between the app's actions and the source pill"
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
        tag.contains("data-i18n-aria-label=\"header.source\""),
        "the visible label may be short, so the link names what it opens, from the dictionary"
    );
    assert!(
        !tag.contains("rounded-full") && !tag.contains("border-panel-border"),
        "the source link is bare text: the header stopped wearing pills"
    );
    // And nothing may put a pill back at runtime: `setServerState` rewrites the
    // chip's classes on every change, so the markup alone proves nothing.
    assert!(
        !body.contains("px-3 py-1.5 bg-panel border border-panel-border rounded-full"),
        "no script may restore the pill on the status chip"
    );

    // The pill is now the last thing in the header, so its extent is its own
    // anchor and not the distance to the status chip.
    let pill_end = link_at + header[link_at..].find("</a>").expect("the pill must close");
    let pill = &header[link_at..pill_end];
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

    // The shape is written from the pad count, on the grid container itself. A lone
    // pad takes the whole area instead of half of an empty second column.
    for marker in [
        "style.setProperty('--cols'",
        "style.setProperty('--rows'",
        "classList.toggle('is-scrollable'",
        "_pads.size",
        "count === 1 ? 1 : 2",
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

    // Filled from the one fetch the load already makes, plus the pad map. The
    // version is not one of these rows any more: the sheet says the address, the
    // mDNS name and how many pads are on, and the running version has one home at
    // the foot of the settings modal — which
    // [`the_status_sheet_no_longer_carries_the_version`] pins.
    for marker in [
        "renderStatusTooltip",
        "_status.localIp",
        "_status.mdns",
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
        button.contains("data-i18n=\"header.add\""),
        "the control must show its label, from the dictionary"
    );
    assert!(
        button.contains(">+<") && button.contains("aria-hidden=\"true\""),
        "the + is decorative once the word is there, or a screen reader says it twice"
    );
    assert!(
        button.contains("data-i18n-aria-label=\"header.addAria\""),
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
            "t('device.info')",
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
            "tooltipRow(t('device.platform')",
            "tooltipRow(t('common.address')",
            "t('device.pending')",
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
            "button.title = t(hintKey)",
            "button.setAttribute('aria-label', t(labelKey))",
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

/// Red in the tree this test was written against, where the layout control opened a
/// miniature picker of its own: `openLayoutPicker` in `layout-builder.js`, a
/// `#layout-picker-grid` of `data-layout-id` cards inside `#layout-dialog`, and a
/// second entry to the editor hidden behind a button in that dialog. Green only
/// when the card's control hands the device straight to the editor
/// (`openLayoutEditor` → `window.openBuilder(…, device)`) and not one piece of the
/// picker is left in either served file.
#[tokio::test]
async fn admin_layout_control_opens_the_editor_and_the_picker_is_gone() {
    let page = get("/admin").await;
    assert_eq!(page.status, StatusCode::OK);
    let body = page.text();

    // Renaming is gone from the panel. The server keeps the setting and the tests
    // that cover it; no card drives it any more, and no card builds a select.
    for gone in [
        "editName",
        "startRename",
        "saveName",
        "'Cambiar el nombre del dispositivo'",
        "entry.label.replaceWith(input)",
        "maxLength = 24",
        "JSON.stringify({ name: value })",
        "'Nombre del dispositivo'",
        "layoutSelect",
    ] {
        assert!(
            !body.contains(gone),
            "the pencil, the field and the old select are gone: {gone} is still there"
        );
    }
    // The only two selects on the page belong to the settings modal: the card's
    // control opens the editor, and nothing on a card offers a list.
    assert_eq!(
        body.matches("<select").count(),
        2,
        "the card must build no select; the settings modal carries exactly two"
    );
    for id in ["id=\"settings-language\"", "id=\"settings-layout\""] {
        assert!(body.contains(id), "the settings modal carries {id}");
    }

    // The control is still a button that announces what it opens, and what it opens
    // is the editor, carrying the pad it belongs to so the editor can mark that
    // pad's layout and offer it back.
    must_carry(
        &body,
        "the card's layout control must open the editor",
        &[
            "window.openBuilder",
            "'aria-haspopup', 'dialog'",
            "async function openLayoutEditor(entry)",
            "const device = { playerId: entry.playerId, layout: entry.layout }",
            "window.openBuilder(null, device)",
            "window.openBuilder({ ...data, id: entry.layout }, device)",
            "() => openLayoutEditor(entry)",
        ],
    );

    // The picker is gone from the panel and from the module that used to draw it:
    // its dialog, its grid of cards, the attribute the cards were found by and the
    // miniature those cards existed to show.
    let editor = get("/layout-builder.js").await;
    assert_eq!(editor.status, StatusCode::OK);
    assert!(
        editor.content_type_starts_with("text/javascript"),
        "the panel loads the editor as a module: {}",
        editor.content_type
    );
    let editor = editor.text();
    for gone in [
        "openLayoutPicker",
        "layout-picker-grid",
        "layout-picker-close",
        "layout-picker-builder",
        "layout-dialog",
        "layout-choice",
        "layout-mini",
        "data-layout-id",
    ] {
        assert!(
            !body.contains(gone),
            "the miniature picker is gone: {gone} is still served by /admin"
        );
        assert!(
            !editor.contains(gone),
            "the miniature picker is gone: {gone} is still served by /layout-builder.js"
        );
    }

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

    // The ids the panel and its tests query keep working. The picker's own ids are
    // deliberately not in this list: they went away with the picker.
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

/// Red in the tree this test was written against, where the editor was a header, a
/// name row, the palette as a bar above the grid, and a footer: nothing listed the
/// saved layouts, nothing drew the control being worked on, and the grid was the
/// only band between the two ends. Green only when the editor builds five bands —
/// header, saved layouts, grid, a stage over the palette, footer — and the sheet
/// lays the three middle ones out as 13rem / free / 13rem, with only the two
/// sidebars scrolling and the stage drawn by the same factory the grid uses.
#[tokio::test]
async fn the_editor_is_five_bands_and_three_zones_between_them() {
    let editor = get("/layout-builder.js").await;
    assert_eq!(editor.status, StatusCode::OK);
    let editor = editor.text();

    // The five bands, by the ids the module creates and the classes the sheet
    // styles: one panel, the two ends, and the three zones in between. The right
    // sidebar is the palette from top to bottom: there is no stage above it.
    must_carry(
        &editor,
        "the editor must build five bands",
        &[
            "builder-dialog",
            "builder-body",
            "builder-side-left",
            "builder-zone-grid",
            "builder-side-right",
            "'builder-layouts'",
            "'builder-preview'",
            "'builder-palette'",
            "'builder-new-layout'",
            "'builder-use-device'",
            "t('builder.cancel')",
            "t('builder.save')",
            "t('builder.use')",
            "right.append(palette)",
        ],
    );

    // The stage is gone: its box, its caption, the function that drew it and the
    // hint it shipped with. What pointed at it is gone too — the palette rows are
    // the controls, so nothing has to draw them a second time.
    for gone in [
        "builder-stage",
        "builder-stage-label",
        "builder-stage-hint",
        "function renderStage",
        "pointedCode",
        "Selecciona un control para verlo aquí.",
    ] {
        assert!(
            !editor.contains(gone),
            "the right sidebar is the palette and nothing else: {gone} is still there"
        );
    }

    // The zone grid and the two scrolling sidebars are the sheet's, not inline
    // styling: one row of three columns, 13rem on each side.
    let sheet = get("/styles.css").await;
    assert_eq!(sheet.status, StatusCode::OK);
    let css = sheet.text();
    let body_rule = rule(&css, ".builder-body");
    assert!(
        body_rule.contains("grid-template-columns:13rem minmax(0,1fr) 13rem"),
        "the middle of the editor is three columns, the sidebars 13rem each: {body_rule}"
    );
    assert!(
        rule(&css, ".builder-side-left").contains("overflow-y:auto"),
        "the list of saved layouts must scroll on its own"
    );
    assert!(
        rule(&css, ".builder-palette").contains("overflow-y:auto"),
        "the palette must scroll under the stage"
    );
    assert!(
        !rule(&css, ".builder-body").contains("overflow"),
        "the three zones do not scroll as a whole: each one takes its own"
    );
    for class in [
        ".builder-dialog",
        ".builder-zone-grid",
        ".builder-side-right",
    ] {
        assert!(
            css.contains(&format!("{class}{{")),
            "the served sheet must carry the editor's zones: {class} is missing"
        );
    }
    assert!(
        !css.contains(".builder-stage"),
        "the stage's rules are gone with it: .builder-stage is still served"
    );
}

/// Red in the tree this test was written against, where every palette entry was a
/// chip that said a code and nothing else: the control being dragged was an
/// abstraction, and the drag image was the chip. Green only when each entry draws
/// the control it is — the same `createComponent` the grid uses per area, at a
/// size that fits a row, with the code and the Spanish name beside it and the real
/// drawing as the drag image.
#[tokio::test]
async fn the_palette_draws_the_control_it_offers() {
    let editor = get("/layout-builder.js").await;
    assert_eq!(editor.status, StatusCode::OK);
    let editor = editor.text();

    must_carry(
        &editor,
        "a palette row must be the real control",
        &[
            "function paletteRow(code)",
            "const control = createComponent(code)",
            "row.setAttribute('data-palette-code', code)",
            "builder-palette-entry",
            "builder-palette-drawing",
            "builder-palette-canvas",
            "builder-palette-code",
            "builder-palette-name",
            "e.dataTransfer.setDragImage(drawing",
        ],
    );
    // The name is beside the drawing, from the same table the tooltips use, so a
    // control can still be found by name.
    assert!(
        editor.contains("name.textContent = t(TITLES[code] || code)"),
        "the row must keep the name beside the drawing, through the dictionary"
    );
    // The chip — a box whose only content was the code — is gone.
    assert!(
        !editor.contains("btn.textContent = code"),
        "the palette no longer builds text chips: that is the abstraction replaced"
    );

    let sheet = get("/styles.css").await;
    assert_eq!(sheet.status, StatusCode::OK);
    let css = sheet.text();
    let drawing = rule(&css, ".builder-palette-drawing");
    assert!(
        drawing.contains("width:72px") && drawing.contains("height:45px"),
        "the drawing sits in a row-sized box: {drawing}"
    );
    let canvas = rule(&css, ".builder-palette-canvas");
    assert!(
        canvas.contains("width:120px") && canvas.contains("height:75px"),
        "the real component is built at a readable size and then scaled: {canvas}"
    );
    assert!(
        canvas.contains("transform-origin:0 0"),
        "the row draws the component scaled from its top-left corner: {canvas}"
    );
}

/// Red in the tree this test was written against, where the palette carried an
/// eraser (`Borrar área`) and an area could not be deleted from itself. Green only
/// when the eraser is gone and the three ways in — the control on the corner of the
/// selection, a double-click on an area, and the Delete key while one is
/// selected — reach the same code, which clears the area and nothing else.
#[tokio::test]
async fn deleting_belongs_to_the_selection_and_the_palette_has_no_eraser() {
    let editor = get("/layout-builder.js").await;
    assert_eq!(editor.status, StatusCode::OK);
    let editor = editor.text();

    must_carry(
        &editor,
        "the selection owns its delete control",
        &[
            "function clearRect(rect)",
            "function deleteSelection()",
            "'builder-delete-area'",
            "t('builder.deleteArea')",
            "cell.addEventListener('dblclick'",
            "event.key !== 'Delete'",
            "event.preventDefault()",
        ],
    );
    // The Delete key must never steal the key from the name field.
    assert!(
        editor.contains("event.target instanceof HTMLInputElement"),
        "the Delete key belongs to the grid only when the field does not have it"
    );
    // The eraser is gone from the palette, not moved somewhere else in it.
    for gone in ["'Borrar área'", "eraser", "applyCode('--')"] {
        assert!(
            !editor.contains(gone),
            "the palette no longer carries a way to erase: {gone} is still there"
        );
    }

    let sheet = get("/styles.css").await;
    assert_eq!(sheet.status, StatusCode::OK);
    let css = sheet.text();
    assert!(
        css.contains(".builder-delete{"),
        "the corner control needs its own rule: .builder-delete is missing"
    );
}

/// Red in the tree this test was written against, where the composition box took
/// the shape of its column (2:1 from twelve columns by six rows) and the modal
/// grew to the height of the left sidebar, leaving a hole under the grid. Green
/// only when the box keeps 16:9 whatever the column gives it, the drawing is fitted
/// inside and centred vertically in it, and the middle row takes the height the box
/// asks for instead of the height of the catalogue.
#[tokio::test]
async fn the_composition_frame_is_sixteen_by_nine_and_the_modal_hugs_it() {
    let editor = get("/layout-builder.js").await;
    assert_eq!(editor.status, StatusCode::OK);
    let editor = editor.text();

    must_carry(
        &editor,
        "the frame must keep its proportion and drive the height",
        &[
            "const FRAME_RATIO = 16 / 9",
            "frame.style.width = `${width}px`",
            "frame.style.height = `${height}px`",
            "bodyEl.style.height = `${height + padY}px`",
            "top:${Math.floor((outerHeight - drawnVisual) / 2)}px",
        ],
    );

    let sheet = get("/styles.css").await;
    assert_eq!(sheet.status, StatusCode::OK);
    let css = sheet.text();
    let frame = rule(&css, ".builder-frame");
    assert!(
        frame.contains("aspect-ratio:16/9"),
        "the composition box is 16:9 even before the script measures it: {frame}"
    );
    assert!(
        frame.contains("margin:auto"),
        "the box is centred in the space between the header and the footer: {frame}"
    );
}

/// Red in the tree this test was written against, where the overlay centred the
/// dialog with `align-items: center` and no padding: a dialog as tall as the
/// window sat flush against the top edge and covered the panel's own header. Green
/// only when the overlay keeps a real margin around it, the dialog is centred by
/// its own auto margins, and the height the script asks for leaves that margin
/// twice over.
#[tokio::test]
async fn the_editor_floats_centred_with_a_margin_around_it() {
    let editor = get("/layout-builder.js").await;
    assert_eq!(editor.status, StatusCode::OK);
    let editor = editor.text();

    must_carry(
        &editor,
        "the overlay must keep its margin",
        &[
            "const OUTER_MARGIN = 24",
            "padding:${OUTER_MARGIN}px",
            "overflow:auto",
            "window.innerHeight - 2 * OUTER_MARGIN",
        ],
    );

    let sheet = get("/styles.css").await;
    assert_eq!(sheet.status, StatusCode::OK);
    let css = sheet.text();
    let dialog = rule(&css, ".builder-dialog");
    assert!(
        dialog.contains("margin:auto"),
        "the dialog centres itself in the margin instead of touching the edge: {dialog}"
    );
    assert!(
        dialog.contains("max-height:100%"),
        "the dialog never grows past the space the margin leaves: {dialog}"
    );
}

/// Red in the tree this test was written against, where every palette row carried
/// the component in its resting ink — a `mando-button` at 25 % opacity — so half
/// the entries read as watermarks. Green only when the row's own presentation lifts
/// that ink for the drawings inside `.builder-palette-drawing`, and only there: the
/// grid keeps the component's restraint.
#[tokio::test]
async fn the_palette_draws_its_controls_at_full_ink() {
    let sheet = get("/styles.css").await;
    assert_eq!(sheet.status, StatusCode::OK);
    let css = sheet.text();

    let labels = rule(&css, ".builder-palette-drawing .mando-btn");
    assert!(
        labels.contains("color:var(--color-text)"),
        "a button's label must read at full ink in the palette: {labels}"
    );
    let faces = rule(&css, ".builder-palette-drawing .face-btn-ref");
    assert!(
        faces.contains("opacity:1"),
        "the face letters must read at full ink in the palette: {faces}"
    );
    // The grid is not the palette: nothing outside `.builder-palette-drawing` may
    // be repainted, and the component's own resting ink stays what it is.
    assert!(
        css.contains("color:#e5e5e540"),
        "the component keeps its own resting ink; only the palette row lifts it"
    );
}

/// Finds one rule of the served sheet by its selector and returns it, selector
/// included: the sheet is minified, so a rule is the text up to its closing brace.
fn rule<'a>(css: &'a str, selector: &str) -> &'a str {
    let at = css
        .find(&format!("{selector}{{"))
        .unwrap_or_else(|| panic!("the served sheet must carry {selector}"));
    &css[at..at + css[at..].find('}').expect("the rule closes")]
}

/// Red in the tree this test was written against, where the grid filled whatever
/// width the centre column had: at 1440px the drawing was 922×443 against the
/// 1056×507 the editor used to have, and the components are not fluid inside —
/// the joystick's dot, the face letters, the d-pad bars and the SELECT/START icons
/// are fixed pixels — so the same code drew a different picture (a stick became a
/// big empty box with a dot in it). Green only when the drawing is built at the
/// width the editor always used and scaled as a whole to the column it sits in,
/// with the pointer arithmetic following the painted box instead of the layout
/// width.
#[tokio::test]
async fn the_grid_drawing_is_scaled_to_the_column_it_sits_in() {
    let editor = get("/layout-builder.js").await;
    assert_eq!(editor.status, StatusCode::OK);
    let editor = editor.text();

    must_carry(
        &editor,
        "the grid must keep the editor's own drawing size",
        &[
            "const GRID_WIDTH = 1060",
            "const scale = Math.min(1, width / GRID_WIDTH)",
            "transform:scale(${scale});transform-origin:top left",
            "const drawnHeight = Math.round(GRID_WIDTH * 0.48)",
            "container.id = 'builder-grid'",
        ],
    );
    // A cell is as wide as the painted box says, not as wide as the unscaled
    // drawing: otherwise a resize lands on the wrong column.
    assert!(
        editor.contains("const cellW = bbox.width / 12") && editor.contains("bbox.height / 6"),
        "the resize must measure the painted grid, which is the scaled one"
    );
}

/// Red in the tree this test was written against, where the editor knew nothing
/// about the catalogue and nothing about a device: it opened on whatever layout it
/// was handed, it could only save, and patching a device was the card's job. Green
/// only when the editor reads `/api/layouts` into its left sidebar, says in words
/// which layout the device uses and which one it is editing, starts an empty one,
/// and gives the layout to the device through the settings route with its action
/// disabled while the device is already on it.
#[tokio::test]
async fn the_editor_lists_the_catalogue_and_gives_one_layout_to_the_device() {
    let editor = get("/layout-builder.js").await;
    assert_eq!(editor.status, StatusCode::OK);
    let editor = editor.text();

    // The left sidebar: the catalogue read on every opening, one entry per layout,
    // the device's layout and the edited one said in words.
    must_carry(
        &editor,
        "the editor must list the saved layouts",
        &[
            "fetch('/api/layouts')",
            "t('builder.inUse')",
            "t('builder.editing')",
            "builder-layout-entry",
            "data-builder-layout",
            "aria-current",
            "t('builder.new')",
        ],
    );
    // Choosing an entry loads its body from the route the device itself loads.
    assert!(
        editor.contains("fetch(`/api/layouts/${encodeURIComponent(id)}`)"),
        "a chosen layout must be read from /api/layouts/:id, the route the phone uses"
    );

    // Giving this layout to the device: the settings route the card already uses,
    // disabled with nothing to give or when the device is already on it.
    must_carry(
        &editor,
        "the footer must give the layout to the device",
        &[
            "fetch(`/api/clients/${host.playerId}/settings`",
            "body: JSON.stringify({ layout: model.id })",
            "button.disabled = !host || !model.id || model.id === host.layout",
        ],
    );

    // Everything the editor already did keeps working unchanged: import, export,
    // the drop of a palette chip, the code applied to the selected area, and the
    // save that asks the panel to repaint. The save's own identity rule has its test
    // below (`the_editor_saves_an_opened_layout_under_its_own_identity`).
    must_carry(
        &editor,
        "the editor's own actions must survive the three zones",
        &[
            "t('builder.import')",
            "t('builder.export')",
            "JSON.parse(text)",
            "new Blob(",
            "function applyCode(code)",
            "e.dataTransfer.setData('text/plain', code)",
            "model.areas = matrixToAreas(m)",
            "JSON.stringify(draft)",
            "window._refreshLayouts",
        ],
    );
}

/// Red in the tree this change fixes, where the save path built the identifier out
/// of the name field (`name.toLowerCase()…`) and posted it in the body: the panel
/// opened `default`, named `Xbox`, and saving wrote `xbox.json` — a second entry
/// beside the one that was open, which stayed untouched. Green only when a save
/// that has an identity addresses it in the path and the only derived identifier
/// belongs to a layout that has never been saved.
#[tokio::test]
async fn the_editor_saves_an_opened_layout_under_its_own_identity() {
    let editor = get("/layout-builder.js").await;
    assert_eq!(editor.status, StatusCode::OK);
    let editor = editor.text();

    // An opened layout is rewritten where it lives: the id travels in the path, so
    // a save cannot invent a second entry out of the name.
    must_carry(
        &editor,
        "an opened layout must be saved under its own identity",
        &[
            "const creating = !model.id",
            "`/api/layouts/${encodeURIComponent(model.id)}`",
            "method: creating ? 'POST' : 'PUT'",
            "creating ? { id: derivedId(name), name, areas: model.areas } : { name, areas: model.areas }",
        ],
    );
    // The name is data, and it is never turned into an identifier for a layout that
    // already has one: that derivation is what created the copies.
    assert!(
        !editor.contains("const id = name.toLowerCase()"),
        "the save path must not derive the identity from the name field"
    );
    // The editor holds a catalogue entry's identity, not the `id` the file carries
    // inside: the catalogue keys on the file name.
    must_carry(
        &editor,
        "a chosen entry keeps the catalogue's identity",
        &["model.id = id\n", "layout.id === data.id) ? data.id : ''"],
    );
    let page = get("/admin").await;
    assert_eq!(page.status, StatusCode::OK);
    must_carry(
        &page.text(),
        "the card hands the editor the entry it opened",
        &["window.openBuilder({ ...data, id: entry.layout }, device)"],
    );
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
            "badge.setAttribute('aria-label', t('card.padNumber', { number }))",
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

/// Red in the tree this test was written against, where the settings modal was a
/// shell that said its settings had not been decided yet: no language control, no
/// toggles and no layout control. It is red on `settings-language`, again on the two
/// toggles that must reuse the cards' icons, and again on the select over the
/// catalogue.
///
/// Green only when the modal carries the three controls, each with an accessible
/// name, the language offered as `Español (España)` and `English`, and everything
/// read from and written to the one settings route — immediately, without a reload.
#[tokio::test]
async fn the_settings_modal_carries_the_three_controls() {
    let page = get("/admin").await;
    assert_eq!(page.status, StatusCode::OK);
    let body = page.text();

    let dialog = settings_dialog(&body);

    must_carry(
        dialog,
        "the modal must carry the three controls",
        &[
            "id=\"settings-language\"",
            "id=\"settings-sound\"",
            "id=\"settings-vibration\"",
            "id=\"settings-layout\"",
        ],
    );
    for locale in ["es-ES", "en"] {
        let option = format!("<option value=\"{locale}\"");
        assert!(
            dialog.contains(&option),
            "the language select must offer {locale}: {dialog}"
        );
    }
    // The two endonyms are displayed, never translated: a language names itself,
    // which is why both locale columns carry the same two labels.
    for suffix in ["es", "en"] {
        let attribute = format!("data-i18n=\"language.{suffix}\"");
        assert!(
            dialog.contains(&attribute),
            "the language select must read its option from the dictionary: {attribute} is missing"
        );
    }
    let dictionary = get("/i18n.js").await;
    assert_eq!(dictionary.status, StatusCode::OK);
    let dictionary = dictionary.text();
    for label in ["Español (España)", "English"] {
        assert_eq!(
            dictionary.matches(label).count(),
            2,
            "{label} is an endonym: it must read the same in both columns"
        );
    }

    // The toggles are the cards' controls moved into the dialog: one shared icon
    // per control, an accessible name, and `aria-pressed` as the state a screen
    // reader announces.
    for marker in [
        "document.getElementById('settings-sound').innerHTML = SOUND_ICON",
        "document.getElementById('settings-vibration').innerHTML = VIBRATION_ICON",
        "'aria-pressed'",
    ] {
        assert!(
            body.contains(marker),
            "the modal's toggles must be the cards' own controls: {marker} is missing"
        );
    }
    // Their accessible names come from the same dictionary keys the cards use, so
    // one name describes one control wherever it appears.
    for key in [
        "card.sound",
        "card.vibration",
        "card.soundHint",
        "card.vibrationHint",
    ] {
        assert!(
            body.contains(&format!("t('{key}')")),
            "the modal must name the toggles from the dictionary: {key} is unused"
        );
    }

    // The layout select is filled from the catalogue the panel already fetches, and
    // the value it starts on is the global default the settings route reports.
    must_carry(
        &body,
        "the layout control must be a select over the catalogue",
        &["_settings.defaultLayout", "settings.language"],
    );

    // Everything applies immediately: the modal reads and writes the one settings
    // route, and the language it receives is applied through the dictionary module.
    for marker in [
        "fetch('/api/settings')",
        "method: 'POST'",
        "setLocale(",
        "applyTranslations(",
    ] {
        assert!(
            body.contains(marker),
            "the modal must read and write the settings route: {marker} is missing"
        );
    }
}

/// Red in the tree this test was written against, where the version lived in the
/// header and the settings modal had no foot at all. Green only when the dialog
/// closes with the product's mark and the running version, the header carries no
/// version, and the panel has no page-level footer either.
#[tokio::test]
async fn the_settings_modal_carries_the_mark_and_the_version_at_its_foot() {
    let page = get("/admin").await;
    assert_eq!(page.status, StatusCode::OK);
    let body = page.text();
    let dialog = settings_dialog(&body);

    let language_at = dialog
        .find("id=\"settings-language\"")
        .expect("the language control");
    let mark_at = dialog
        .find("id=\"settings-mark\"")
        .expect("the foot must carry the mark");
    let version_at = dialog
        .find("id=\"settings-version\"")
        .expect("the foot must carry the version");
    assert!(
        language_at < mark_at && mark_at < version_at,
        "the foot reads mark then version, below the controls"
    );

    let mark_tag_at = dialog[..mark_at]
        .rfind("<img")
        .expect("the mark must be an image");
    let mark_tag_end = mark_at + dialog[mark_at..].find('>').expect("the mark's tag opens");
    assert!(
        dialog[mark_tag_at..mark_tag_end].contains("/logo.svg"),
        "the mark is the product's own artwork"
    );
    assert!(
        body.contains("t('settings.version'"),
        "the version at the foot goes through the dictionary like every other string"
    );
    // The header gave the version up, and the page did not grow a footer instead.
    let header_end = body.find("</header>").expect("the header must close");
    assert!(
        !body[..header_end].contains("app-version"),
        "the header must carry no version: the modal foot has it"
    );
    assert!(
        !body.contains("<footer"),
        "no page-level footer may come back"
    );
}

/// The settings modal reports the port and the firewall state, and offers the
/// command only as something to copy.
///
/// Red in the tree this test was written against, where the modal said nothing about
/// the firewall: the panel could show a server "online" while every phone was
/// dropped at the socket. Green only when the section exists between the layout
/// control and the foot, is painted from `/api/firewall`, and carries no privileged
/// execution of its own — the page never escalates, the user runs the command.
#[tokio::test]
async fn the_settings_modal_reports_the_firewall_and_never_escalates() {
    let page = get("/admin").await;
    assert_eq!(page.status, StatusCode::OK);
    let body = page.text();
    let dialog = settings_dialog(&body);

    must_carry(
        dialog,
        "the modal must carry the firewall section",
        &[
            "id=\"settings-firewall\"",
            "id=\"settings-firewall-state\"",
            "id=\"settings-firewall-hint\"",
            "id=\"settings-firewall-rule\"",
            "id=\"settings-firewall-command\"",
            "id=\"settings-firewall-copy\"",
        ],
    );

    // It sits below the controls and above the foot that closes the modal.
    let layout_at = dialog
        .find("id=\"settings-layout\"")
        .expect("the layout control");
    let firewall_at = dialog
        .find("id=\"settings-firewall\"")
        .expect("the firewall section");
    let mark_at = dialog
        .find("id=\"settings-mark\"")
        .expect("the foot must carry the mark");
    assert!(
        layout_at < firewall_at && firewall_at < mark_at,
        "the firewall section belongs between the controls and the foot"
    );

    // The state comes from the server and nowhere else, and every word of it goes
    // through the dictionary.
    must_carry(
        &body,
        "the section must read the firewall route and translate what it says",
        &[
            "fetch('/api/firewall')",
            "FIREWALL_WORDS",
            "FIREWALL_HINTS",
            "_firewall.port",
            "_firewall.command",
        ],
    );
    let dictionary = get("/i18n.js").await;
    assert_eq!(dictionary.status, StatusCode::OK);
    let dictionary = dictionary.text();
    for key in [
        "settings.firewall",
        "settings.firewallAllowed",
        "settings.firewallBlocked",
        "settings.firewallNone",
        "settings.firewallUnknown",
        "settings.firewallAllowedHint",
        "settings.firewallBlockedHint",
        "settings.firewallNoneHint",
        "settings.firewallUnknownHint",
        "settings.firewallFix",
        "settings.firewallCopy",
        "settings.firewallPanelNote",
    ] {
        assert!(
            dictionary.contains(&format!("'{key}'")),
            "the firewall section needs {key} in the dictionary"
        );
    }

    // The one action is a clipboard write. Nothing in the panel path can run a
    // privileged command: the command is shown as text for the person to run.
    assert!(
        body.contains("navigator.clipboard.writeText(command)"),
        "copying is the whole action the panel offers"
    );
    for forbidden in ["pkexec", "sudo", "child_process", "execSync", "eval("] {
        assert!(
            !body.contains(forbidden),
            "the panel must never run «{forbidden}»: it reports, it does not escalate"
        );
    }
}

/// The settings modal diagnoses the machine with the checks the terminal prints.
///
/// Red in the tree this test was written against, where the modal carried the four
/// settings and the firewall and nothing else: `mando doctor` was the only way to know
/// why Mando could not run. Green only when the section exists between the firewall and
/// the foot, reads the one diagnostics route, offers the report as text to copy, and
/// says it is working while a slow check runs.
#[tokio::test]
async fn the_settings_modal_diagnoses_the_machine() {
    let page = get("/admin").await;
    assert_eq!(page.status, StatusCode::OK);
    let body = page.text();
    let dialog = settings_dialog(&body);

    must_carry(
        dialog,
        "the modal must carry the diagnosis section",
        &[
            "id=\"settings-diagnostics\"",
            "id=\"settings-diagnostics-list\"",
            "id=\"settings-diagnostics-status\"",
            "id=\"settings-diagnostics-copy\"",
        ],
    );

    // The checks come from the one route, and the panel paints what it serves.
    must_carry(
        &body,
        "the section must read the diagnostics route and paint its checks",
        &[
            "fetch('/api/diagnostics')",
            "_diagnostics.checks",
            "_diagnostics.state",
            "OUTCOME_WORDS",
            "check.detail",
        ],
    );
    // A slow check must not freeze the dialog: the panel asks again instead of
    // waiting inside one request.
    must_carry(
        &body,
        "the section must show that it is working and ask again",
        &[
            "setTimeout(",
            "settings.diagnosticsRunning",
            "DIAGNOSTICS_LIMIT",
        ],
    );
    assert!(
        body.contains("navigator.clipboard.writeText(report.text)"),
        "the whole report is copied as the terminal prints it"
    );

    let dictionary = get("/i18n.js").await;
    assert_eq!(dictionary.status, StatusCode::OK);
    let dictionary = dictionary.text();
    for key in [
        "settings.diagnostics",
        "settings.diagnosticsCopy",
        "settings.diagnosticsRunning",
        "settings.diagnosticsReady",
        "settings.diagnosticsBlocking",
        "settings.diagnosticsFailed",
        "settings.diagnosticsNote",
        "diagnostics.ok",
        "diagnostics.warn",
        "diagnostics.fail",
    ] {
        assert!(
            dictionary.contains(&format!("'{key}'")),
            "the diagnosis needs {key} in the dictionary"
        );
    }
}

/// The settings modal offers the two resets as two acts, and asks before each.
///
/// Red in the tree this test was written against, where the panel had no way to forget
/// a device or a language at all. Green only when both buttons exist below the
/// diagnosis, each calls its own route behind a native confirmation that names the
/// loss, and nothing on the page runs a privileged command.
#[tokio::test]
async fn the_settings_modal_offers_two_resets_and_asks_first() {
    let page = get("/admin").await;
    assert_eq!(page.status, StatusCode::OK);
    let body = page.text();
    let dialog = settings_dialog(&body);

    must_carry(
        dialog,
        "the modal must carry the two resets apart",
        &[
            "id=\"settings-reset\"",
            "id=\"settings-forget\"",
            "id=\"settings-factory\"",
            "id=\"settings-reset-status\"",
        ],
    );

    // Above the foot, below the firewall and the diagnosis: the order a reader follows.
    let firewall_at = dialog
        .find("id=\"settings-firewall\"")
        .expect("the firewall section");
    let diagnostics_at = dialog
        .find("id=\"settings-diagnostics\"")
        .expect("the diagnosis section");
    let reset_at = dialog.find("id=\"settings-reset\"").expect("the reset");
    let mark_at = dialog
        .find("id=\"settings-mark\"")
        .expect("the foot must carry the mark");
    assert!(
        firewall_at < diagnostics_at && diagnostics_at < reset_at && reset_at < mark_at,
        "the diagnosis and the resets belong between the firewall and the foot"
    );

    must_carry(
        &body,
        "each reset must ask first and call its own route",
        &[
            "window.confirm(",
            "'/api/devices/forget'",
            "'/api/settings/reset'",
            "settings.forgetConfirm",
            "settings.factoryConfirm",
        ],
    );

    let dictionary = get("/i18n.js").await;
    assert_eq!(dictionary.status, StatusCode::OK);
    let dictionary = dictionary.text();
    for key in [
        "settings.reset",
        "settings.resetBody",
        "settings.forget",
        "settings.forgetConfirm",
        "settings.forgetDone",
        "settings.factory",
        "settings.factoryConfirm",
        "settings.factoryDone",
        "settings.resetFailed",
    ] {
        assert!(
            dictionary.contains(&format!("'{key}'")),
            "the resets need {key} in the dictionary"
        );
    }

    // The sentences name the commands; the page never runs one.
    for forbidden in ["pkexec", "sudo", "child_process", "execSync", "eval("] {
        assert!(
            !body.contains(forbidden),
            "the panel must never run «{forbidden}»: it reports, it does not escalate"
        );
    }
}

/// The status sheet under the chip stopped carrying the version.
///
/// Red in the tree this test was written against, where the sheet listed the
/// address, the mDNS name, the running version and the pad count: the version had
/// two homes, the sheet and the foot of the settings modal, and the header's promise
/// to show it nowhere else was only half kept. Green only when the sheet is the
/// address, the mDNS name and the pads, and `paintVersion` is the one reader of
/// `_status.version`.
#[tokio::test]
async fn the_status_sheet_no_longer_carries_the_version() {
    let page = get("/admin").await;
    assert_eq!(page.status, StatusCode::OK);
    let body = page.text();

    let start = body
        .find("function renderStatusTooltip()")
        .expect("the panel needs the sheet's renderer");
    let sheet = &body[start
        ..start
            + body[start..]
                .find("data-ready', 'true')")
                .expect("the sheet ends")];

    for marker in ["_status.localIp", "_status.mdns", "_pads.size"] {
        assert!(
            sheet.contains(marker),
            "the sheet still says the address, the mDNS name and the pad count: {marker} is missing"
        );
    }
    assert!(
        !sheet.contains("version"),
        "the status sheet must not carry the version any more: {sheet}"
    );

    // One home for the number, and it is the modal's foot.
    assert!(
        body.contains("t('settings.version'"),
        "the modal's foot must still print the running version"
    );

    // And the dictionary cannot hand the sheet a word it no longer uses, so a
    // leftover key never looks like permission to put the row back.
    let dictionary = get("/i18n.js").await;
    assert_eq!(dictionary.status, StatusCode::OK);
    assert!(
        !dictionary.text().contains("'status.version'"),
        "the panel stopped using status.version: the dictionary must not carry it"
    );
}

/// The phone app speaks the language the panel chose, from the same dictionary.
///
/// Red in the tree this test was written against, where `index.html` carried no
/// dictionary at all and `mando-gamepad.js` hardcoded `Conectando...`,
/// `Conectado`, `Desconectado. Reconectando...` and `Error de conexión`: the panel
/// was translated and the pad in the hand was not, which is the half-finished job
/// this task closes. Green only when the page reads the stored language before the
/// pad defines its words, the component asks the dictionary for every sentence it
/// shows, and both columns carry the four `phone.*` keys.
#[tokio::test]
async fn the_phone_speaks_the_language_the_server_stores() {
    let page = get("/").await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(
        page.content_type_starts_with("text/html"),
        "the phone gets a page: {}",
        page.content_type
    );
    let body = page.text();

    // The page carries the dictionary and takes the language from the server, from
    // the same route the panel writes.
    must_carry(
        &body,
        "the phone must take the language from the server",
        &[
            "import { loadStoredLocale } from '/i18n.js'",
            "await loadStoredLocale()",
        ],
    );

    // Before the pad defines its words: the components below run in order, so the
    // status chip starts in the right language instead of correcting itself.
    let language_at = body
        .find("loadStoredLocale")
        .expect("the page reads the stored language");
    let component_at = body
        .find("/components/mando-gamepad.js")
        .expect("the page loads the pad");
    assert!(
        language_at < component_at,
        "the language must be read before the pad component runs"
    );

    // Every sentence the pad shows is a key, and no Spanish literal survives in it.
    let component = get("/components/mando-gamepad.js").await;
    assert_eq!(component.status, StatusCode::OK);
    let component = component.text();
    must_carry(
        &component,
        "the touch app must read its words from the dictionary",
        &[
            "import { t } from '../i18n.js'",
            "t('phone.connecting')",
            "setStatus('phone.connecting')",
            "setStatus('phone.disconnected')",
            "setStatus('phone.error')",
            "this._statusEl.textContent = t(key)",
        ],
    );
    for literal in [
        "'Conectando...'",
        "'Conectado'",
        "'Desconectado. Reconectando...'",
        "'Error de conexión'",
    ] {
        assert!(
            !component.contains(literal),
            "{literal} still lives in the component instead of the dictionary"
        );
    }

    // One dictionary, not two: both columns carry the four keys, and they really
    // are two languages of the same sentences.
    let dictionary = get("/i18n.js").await;
    assert_eq!(dictionary.status, StatusCode::OK);
    let dictionary = dictionary.text();
    for key in [
        "phone.connecting",
        "phone.connected",
        "phone.disconnected",
        "phone.error",
    ] {
        assert_eq!(
            dictionary.matches(&format!("'{key}'")).count(),
            2,
            "{key} must exist in both columns, or one locale paints a bare key"
        );
    }
    for sentence in [
        "'phone.connected': 'Conectado'",
        "'phone.connected': 'Connected'",
        "'phone.disconnected': 'Desconectado. Reconectando...'",
        "'phone.disconnected': 'Disconnected. Reconnecting...'",
    ] {
        assert!(
            dictionary.contains(sentence),
            "the phone's sentences must be translated, not copied: {sentence} is missing"
        );
    }
}

/// The settings dialog as served: its opening tag to its own `</dialog>`.
fn settings_dialog(body: &str) -> &str {
    let start = body
        .find("id=\"settings-dialog\"")
        .expect("the panel needs the settings modal");
    let end = start
        + body[start..]
            .find("</dialog>")
            .expect("the modal must close");
    &body[start..end]
}

/// The panel is translated, and this is the proof that it is translated *whole*:
/// one dictionary module, two locales, the same keys in both, and every
/// user-facing string of the panel and the editor reached through a key that exists
/// in both.
///
/// Red environment: leave one Spanish literal in `admin.html`, `layout-builder.js`
/// or the preview component and the key it should have used is missing from the
/// panel's markers, so the `data-i18n` scan finds the text node instead; delete one
/// entry from `en` and the key sets stop matching; drop the fallback line and the
/// third assertion fails.
#[tokio::test]
async fn the_panel_is_translated_by_one_dictionary_with_two_matching_locales() {
    let module = get("/i18n.js").await;
    assert_eq!(module.status, StatusCode::OK);
    assert!(
        module.content_type_starts_with("text/javascript"),
        "the dictionary is a module: {}",
        module.content_type
    );
    let source = module.text();

    let spanish = dictionary_keys(&source, "es-ES");
    let english = dictionary_keys(&source, "en");
    assert!(
        spanish.len() >= 60,
        "the panel carries a real dictionary, not a stub: {} keys",
        spanish.len()
    );
    assert_eq!(
        spanish, english,
        "both locales must carry exactly the same keys, or one of them paints a bare key"
    );
    assert!(
        source.contains("DICTIONARY[DEFAULT_LOCALE][key]"),
        "a missing key must fall back to es-ES, never to the key itself"
    );

    // Every key the panel uses exists in both columns. The scan covers the two
    // served files that build the panel and the preview it embeds.
    let page = get("/admin").await;
    assert_eq!(page.status, StatusCode::OK);
    let page = page.text();
    let builder = get("/layout-builder.js").await;
    assert_eq!(builder.status, StatusCode::OK);
    let builder = builder.text();

    let mut used: Vec<String> = Vec::new();
    for attribute in [
        "data-i18n=\"",
        "data-i18n-title=\"",
        "data-i18n-aria-label=\"",
        "data-i18n-html=\"",
    ] {
        used.extend(keys_after(&page, attribute));
    }
    used.extend(keys_after(&page, "t('"));
    used.extend(keys_after(&builder, "t('"));
    assert!(
        used.len() >= 40,
        "the panel must go through the dictionary: only {} keys are used",
        used.len()
    );
    used.sort();
    used.dedup();
    for key in &used {
        assert!(
            spanish.contains(key),
            "{key} is used by the panel and missing from the dictionary"
        );
    }

    // The literal the dictionary replaced is gone from the markup: one home per
    // string is what makes a second locale possible.
    for literal in [
        "Ningún dispositivo conectado.",
        "Añadir un dispositivo",
        "Ajustes de Mando",
        "Cargando QR...",
    ] {
        assert!(
            !page.contains(literal),
            "{literal:?} still lives in the markup instead of the dictionary"
        );
    }
}

/// The keys of one locale block of `web/i18n.js`, read line by line.
///
/// The dictionary is written one key per line, four spaces in, inside a block that
/// opens with `  '<locale>': {` and closes at the next `  }`: a shape a person can
/// review and a test can read without a JavaScript engine.
fn dictionary_keys(source: &str, locale: &str) -> Vec<String> {
    let head = format!("  '{locale}': {{");
    let start = source
        .find(&head)
        .unwrap_or_else(|| panic!("the dictionary must carry {locale}"))
        + head.len();
    let rest = &source[start..];
    let end = rest.find("\n  }").expect("the locale block must close");
    let mut keys: Vec<String> = rest[..end]
        .lines()
        .filter_map(|line| {
            let rest = line.strip_prefix("    '")?;
            let key = rest.split("':").next()?;
            Some(key.to_owned())
        })
        .collect();
    keys.sort();
    keys.dedup();
    keys
}

/// Every `key` that follows `marker` in `source`, up to the closing quote.
///
/// The call has to start a word: `createElement('div')` also contains `t('`, and a
/// `createElement` is not a dictionary lookup.
fn keys_after(source: &str, marker: &str) -> Vec<String> {
    let mut keys = Vec::new();
    let mut rest = source;
    while let Some(at) = rest.find(marker) {
        let boundary = rest[..at]
            .chars()
            .next_back()
            .is_none_or(|before| !(before.is_alphanumeric() || before == '_' || before == '$'));
        let after = &rest[at + marker.len()..];
        if !boundary {
            rest = after;
            continue;
        }
        if let Some(end) = after.find('\'') {
            let key = &after[..end];
            if !key.is_empty()
                && key
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
            {
                keys.push(key.to_owned());
            }
        }
        rest = &after[after.find('\'').unwrap_or(after.len())..];
        if rest.is_empty() {
            break;
        }
    }
    keys
}
