//! The panel address the tray's «Añadir un mando» row opens.
//!
//! The row and «Abrir el panel» used to be two names for one page, which is a lie
//! in a menu. The panel now opens the connect dialog it already has when it is
//! asked with `?connect=1`, and drops the parameter as it reads it, so the modal
//! appears once instead of on every reload of a bookmarked address.
//!
//! What the tree can assert is the served page: this repository has no JavaScript
//! runtime to drive, so the test takes `/admin`'s bytes from the same embedded
//! assets the router answers with and checks that the parameter is read, that the
//! dialog it opens is the one the `+` opens, and that the address is rewritten
//! before anything is shown. The row's own half of the contract — the URL it hands
//! the browser — is a unit test in `src/tray.rs`, because the tray lives inside the
//! binary.

use std::sync::LazyLock;

/// The page exactly as the server serves it.
static PANEL: LazyLock<String> = LazyLock::new(|| {
    let asset = mando_server::assets::get("admin.html").expect("the panel is embedded");
    assert!(
        asset.content_type.starts_with("text/html"),
        "the panel is served as HTML: {}",
        asset.content_type
    );
    String::from_utf8(asset.bytes).expect("the panel is UTF-8")
});

/// Everything from the parameter's handler up to the panel's next function.
///
/// Slicing keeps the assertions about one function from being satisfied by words
/// elsewhere in a thousand-line page.
fn connect_handler() -> &'static str {
    let start = PANEL
        .find("function openConnectFromAddress()")
        .expect("the panel must handle the parameter the tray's row sends");
    let rest = &PANEL[start..];
    let end = rest.find("\n    function ").unwrap_or(rest.len());
    &rest[..end]
}

#[test]
fn the_panel_opens_its_connect_dialog_once_when_it_is_asked_by_address() {
    // Red if the tray's row lands on a page that ignores the parameter (the row
    // then means nothing more than «Abrir el panel»), or if the parameter survives
    // the visit: with `replaceState` gone, a reload — or a bookmark of that address
    // — reopens a modal nobody asked for, which is the difference between "once"
    // and "every time".
    let handler = connect_handler();

    assert!(
        handler.contains("searchParams.get('connect') !== '1'"),
        "the page reads the parameter the tray sends, and only its one value: {handler}"
    );
    assert!(
        handler.contains("searchParams.delete('connect')")
            && handler.contains("history.replaceState("),
        "the parameter is consumed, not left in the address: {handler}"
    );
    assert!(
        handler.find("replaceState").expect("checked above")
            < handler
                .find("openConnectDialog()")
                .expect("the dialog it opens"),
        "the address is rewritten before the dialog opens, so what the browser keeps \
         as the page's address is already plain: {handler}"
    );
}

#[test]
fn the_parameter_opens_the_dialog_the_panel_offers_to_a_person() {
    // Red if the handler grows a dialog of its own: the `+` in the header and the
    // tray's row have to land in the same modal, with the same QR, the same address
    // list and the same close button, or the panel has two connect flows to keep
    // alive.
    assert_eq!(
        PANEL.matches("id=\"connect-dialog\"").count(),
        1,
        "one connect dialog, not two"
    );
    assert!(
        PANEL.contains(
            "document.getElementById('connect-button').addEventListener('click', openConnectDialog)"
        ),
        "the `+` of the header keeps opening that dialog by hand"
    );
    assert!(
        !connect_handler().contains('<'),
        "the handler carries no markup: it cannot be a second dialog"
    );
}
