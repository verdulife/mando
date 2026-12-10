//! Stopping the server from the Omarchy bar: the route, its fence, and the
//! shutdown it reaches.
//!
//! The tray owned the process and stopped it directly. A bar widget is a client, so
//! `POST /api/shutdown` is the only way it can stop Mando, and the same graceful
//! shutdown `SIGTERM` runs — the one that withdraws `mando.local` — is what it must
//! reach. That is what these tests drive: a real listener, a real serve loop, a real
//! socket, and the same publisher fake the discovery tests use, so no test needs a
//! bus, a phone or a `/dev/uinput` node.
//!
//! Every test states, in its own comment, the environment that turns it red.

use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use axum::http::{HeaderMap, HeaderValue, header};
use mando_server::discovery::{Announcement, Publication, Publisher, Reply};
use mando_server::{AppState, StopRefusal, serve_listener_until, stop_refusal};
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpSocket, TcpStream};

/// How long a request may take before the test calls the server absent.
const TIMEOUT: Duration = Duration::from_secs(10);

/// The config and layout directories of one test, outside the worktree.
///
/// Pinned so a test never reads, and never writes, the configuration of whoever
/// runs the suite.
struct Directories {
    path: PathBuf,
    config: PathBuf,
    layouts: PathBuf,
}

impl Directories {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "mando-shutdown-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let config = path.join("config");
        let layouts = path.join("layouts");
        std::fs::create_dir_all(&config).expect("config directory");
        std::fs::create_dir_all(&layouts).expect("layouts directory");
        Self {
            path,
            config,
            layouts,
        }
    }

    fn state(&self, port: u16) -> AppState {
        AppState::new("9.9.9", port)
            .with_config_directory(self.config.clone())
            .with_layouts_directory(self.layouts.clone())
            // Publishable, so the publisher is really asked: a loopback address is
            // refused by `discovery::publish` before it reaches the fake.
            .with_local_ip("192.168.1.42")
    }
}

impl Drop for Directories {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// A publisher that announces nothing, so the serve loop's publish step is the
/// production one without a bus behind it.
struct Fake;

impl Publisher for Fake {
    fn publish<'a>(&'a self, _announcement: &'a Announcement) -> Reply<'a> {
        Box::pin(async { Ok(Publication::nothing()) })
    }
}

/// One HTTP/1.1 exchange over a socket the test owns, so the peer address the
/// server sees is the one the test chose.
async fn exchange(mut stream: TcpStream, request: &str) -> (u16, String) {
    stream
        .write_all(request.as_bytes())
        .await
        .unwrap_or_else(|error| panic!("no se pudo escribir la petición: {error}"));
    // `Connection: close` on every request, so the answer ends with the socket.
    let mut answer = Vec::new();
    tokio::time::timeout(TIMEOUT, stream.read_to_end(&mut answer))
        .await
        .expect("el servidor no cerró la respuesta")
        .expect("no se pudo leer la respuesta");
    let answer = String::from_utf8_lossy(&answer).into_owned();
    let status = answer
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse().ok())
        .unwrap_or_else(|| panic!("no hay estado HTTP en {answer:?}"));
    let body = answer
        .split_once("\r\n\r\n")
        .map(|(_, body)| body.to_owned())
        .unwrap_or_default();
    (status, body)
}

/// A POST of an empty JSON object, as `mando_status.py` sends it.
fn stop_request(port: u16) -> String {
    format!(
        "POST /api/shutdown HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
         Content-Type: application/json\r\nContent-Length: 2\r\n\
         Connection: close\r\n\r\n{{}}"
    )
}

fn get(path: &str, port: u16) -> String {
    format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n")
}

/// A loopback client, retried until the serve loop is accepting.
async fn connect(port: u16) -> TcpStream {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let deadline = tokio::time::Instant::now() + TIMEOUT;
    loop {
        match TcpStream::connect(address).await {
            Ok(stream) => return stream,
            Err(error) if tokio::time::Instant::now() < deadline => {
                let _ = error;
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            Err(error) => panic!("el servidor no escuchaba en {address}: {error}"),
        }
    }
}

/// The stop a test owns, so a server that must keep running during its assertions
/// can still be ended by the test rather than by the process exiting.
fn supervised() -> (
    tokio::sync::watch::Sender<bool>,
    impl std::future::Future<Output = ()> + Send + 'static,
) {
    let (sender, requested) = tokio::sync::watch::channel(false);
    let stopped = async move {
        let mut requested = requested;
        let _ = requested.wait_for(|asked| *asked).await;
    };
    (sender, stopped)
}

async fn health(port: u16) -> (u16, String) {
    exchange(connect(port).await, &get("/health", port)).await
}

#[tokio::test]
async fn a_loopback_post_stops_the_server_through_the_graceful_path() {
    // Red environment: a route that answers `stopping` without resolving the future
    // the serve loop waits on. The answer would arrive and the server would keep
    // serving — the bar would say it stopped Mando while Mando was still there.
    //
    // Green means the route reached the same `with_graceful_shutdown` select
    // `SIGTERM` reaches: the serve future returned on its own, without an error,
    // and the port stopped answering.
    let directories = Directories::new();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let publisher = Fake;
    let serving = serve_listener_until(
        directories.state(port),
        listener,
        &publisher,
        std::future::pending(),
    );

    let asking = async {
        // The server answers before it stops, and the answer is JSON.
        let (status, body) = exchange(connect(port).await, &stop_request(port)).await;
        assert_eq!(status, 200, "{body}");
        let answer: Value = serde_json::from_str(&body).expect("the answer must be JSON");
        assert_eq!(answer["status"], "ok");
        assert_eq!(answer["stopping"], true);
    };

    // A bounded wait, so a route that answers without stopping is a failing test
    // and not a suite that hangs.
    let (served, ()) = tokio::time::timeout(TIMEOUT, async { tokio::join!(serving, asking) })
        .await
        .expect("the stop route did not stop the server");
    served.expect("the server must stop without an error, as a signal stops it");
    assert!(
        TcpStream::connect((Ipv4Addr::LOCALHOST, port))
            .await
            .is_err(),
        "the port answered after the server said it was stopping"
    );
}

#[tokio::test]
async fn a_get_on_the_stop_route_is_refused_and_stops_nothing() {
    // Red environment: register the route with `any` or `get`, and a browser
    // navigation to `http://localhost:7355/api/shutdown` — a bookmark, a link, a
    // reload — stops the server of the person reading the page.
    let directories = Directories::new();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let publisher = Fake;
    let (stop, stopped) = supervised();
    let serving = serve_listener_until(directories.state(port), listener, &publisher, stopped);

    let asking = async {
        let (status, _) = exchange(connect(port).await, &get("/api/shutdown", port)).await;
        assert_eq!(status, 405, "a GET must not reach the stop route");
        // Still serving: the refused method stopped nothing.
        let (status, body) = health(port).await;
        assert_eq!(status, 200, "{body}");
        // And it keeps serving until the stop a supervisor owns is really asked
        // for, so the assertion above cannot pass on a server that was about to die
        // anyway.
        stop.send(true).unwrap();
    };

    let (served, ()) = tokio::join!(serving, asking);
    assert!(served.is_ok(), "the server stopped with an error");
}

#[tokio::test]
async fn a_request_from_another_address_never_stops_the_server() {
    // Red environment: drop the loopback rule, and a phone on the Wi-Fi — or any
    // machine that can reach port 7355 — stops Mando with one request. It is also
    // red on a host with no non-loopback IPv4 address at all, which is stated here
    // rather than skipped: this test needs one interface that is not `lo`.
    let local = mando_server::network::local_ip();
    let address = local
        .parse::<Ipv4Addr>()
        .unwrap_or_else(|error| panic!("no es una dirección: {local:?}: {error}"));
    assert!(
        !address.is_loopback(),
        "this machine has no non-loopback IPv4 address, so the refusal cannot be exercised"
    );

    let directories = Directories::new();
    // The server listens on every interface, as `mando serve` does, so the client
    // can reach it by the LAN address and arrive with a non-loopback source.
    let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let publisher = Fake;
    let (stop, stopped) = supervised();
    let serving = serve_listener_until(directories.state(port), listener, &publisher, stopped);

    let asking = async {
        let socket = TcpSocket::new_v4().unwrap();
        socket.bind(SocketAddr::from((address, 0))).unwrap();
        let stream = socket
            .connect(SocketAddr::from((address, port)))
            .await
            .unwrap_or_else(|error| panic!("no se pudo conectar por {address}: {error}"));
        let (status, body) = exchange(stream, &stop_request(port)).await;
        assert_eq!(status, 403, "{body}");
        let answer: Value = serde_json::from_str(&body).expect("a refusal is still JSON");
        assert!(
            answer["error"]
                .as_str()
                .is_some_and(|text| !text.is_empty()),
            "a refusal says why: {body}"
        );
        // And the server is still there, answered by a local client.
        let (status, body) = health(port).await;
        assert_eq!(status, 200, "{body}");
        // The test's own stop ends the server: only a phantom stop could have ended
        // it before, and a hang is not a passing test.
        stop.send(true).unwrap();
    };

    let (served, ()) = tokio::join!(serving, asking);
    assert!(
        served.is_ok(),
        "the server stopped for a request from {local}"
    );
}

#[test]
fn only_a_local_client_without_a_browser_may_stop_the_server() {
    // Red environment: the three rules of `stop_refusal` are what this pins, and
    // each one is a way in that a loopback-only rule alone would leave open. Red if
    // any of them is dropped, or if an unknown peer is allowed instead of refused.
    let json = || {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        );
        headers
    };
    // A local client is what the bar's helper is.
    let here = SocketAddr::from((Ipv4Addr::LOCALHOST, 5000));
    assert_eq!(stop_refusal(Some(here), &json()), Ok(()));
    // Every loopback address, in both families, and the mapped form a dual-stack
    // socket reports.
    for address in ["[::1]:5000", "[::ffff:127.0.0.1]:5000", "127.0.0.2:5000"] {
        assert_eq!(
            stop_refusal(Some(address.parse().unwrap()), &json()),
            Ok(()),
            "{address} is loopback"
        );
    }
    // The parameters of a JSON content type are part of it, and case does not
    // matter.
    let mut typed = json();
    typed.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("Application/JSON; charset=utf-8"),
    );
    assert_eq!(stop_refusal(Some(here), &typed), Ok(()));

    // Anything that is not this machine.
    for address in ["192.168.1.40:5000", "8.8.8.8:5000", "[2001:db8::1]:5000"] {
        assert_eq!(
            stop_refusal(Some(address.parse().unwrap()), &json()),
            Err(StopRefusal::NotLocal)
        );
    }
    // A request that arrived without a peer at all is refused, not allowed: the
    // rule fails closed.
    assert_eq!(stop_refusal(None, &json()), Err(StopRefusal::NotLocal));

    // A browser: the `Origin` a cross-origin request carries.
    let mut browser = json();
    browser.insert(
        header::ORIGIN,
        HeaderValue::from_static("https://example.com"),
    );
    assert_eq!(
        stop_refusal(Some(here), &browser),
        Err(StopRefusal::Browser)
    );

    // A form, an image, a link: the three types a browser may send without asking
    // this server first.
    for kind in [
        "application/x-www-form-urlencoded",
        "text/plain",
        "multipart/form-data; boundary=x",
    ] {
        let mut form = HeaderMap::new();
        form.insert(header::CONTENT_TYPE, HeaderValue::from_str(kind).unwrap());
        assert_eq!(
            stop_refusal(Some(here), &form),
            Err(StopRefusal::NotJson),
            "{kind} must not reach the stop route"
        );
    }
    // No content type at all, which is what a bare `fetch` posts.
    assert_eq!(
        stop_refusal(Some(here), &HeaderMap::new()),
        Err(StopRefusal::NotJson)
    );

    // The statuses and sentences the route answers with, so the guard is not read
    // one way and answered another.
    assert_eq!(StopRefusal::NotLocal.status().as_u16(), 403);
    assert_eq!(StopRefusal::Browser.status().as_u16(), 403);
    assert_eq!(StopRefusal::NotJson.status().as_u16(), 415);
    assert_ne!(
        StopRefusal::NotJson.message(),
        StopRefusal::NotLocal.message()
    );
}

#[tokio::test]
async fn a_stop_request_without_the_json_content_type_is_refused() {
    // Red environment: the route reads the body without asking what kind it is, and
    // a page can then stop the server with a `<form method=post>` — the one request
    // a browser sends cross-origin without asking this server first.
    let directories = Directories::new();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let publisher = Fake;
    let (stop, stopped) = supervised();
    let serving = serve_listener_until(directories.state(port), listener, &publisher, stopped);

    let asking = async {
        let form = format!(
            "POST /api/shutdown HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
             Content-Type: application/x-www-form-urlencoded\r\nContent-Length: 0\r\n\
             Connection: close\r\n\r\n"
        );
        let (status, _) = exchange(connect(port).await, &form).await;
        assert_eq!(status, 415);
        let (status, body) = health(port).await;
        assert_eq!(status, 200, "{body}");
        stop.send(true).unwrap();
    };

    let (served, ()) = tokio::join!(serving, asking);
    assert!(served.is_ok(), "a form must not stop the server");
}
