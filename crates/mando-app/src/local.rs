//! The loopback HTTP calls Mando makes to itself.
//!
//! Two callers need them and neither may drag a client crate into the binary:
//! the startup check that decides whether another instance already answers on the
//! port ([`crate::instance`]), and the tray icon, which reads the pads the server
//! is driving and writes their settings back ([`crate::tray`]). Both talk to
//! `127.0.0.1` over plain HTTP with `Connection: close`, so one request is one read
//! up to the end of the stream and the JSON is parsed with the same `serde_json`
//! the rest of the tree uses.

use anyhow::{Context, Result, anyhow};
use serde::{Deserialize, Serialize};
use std::net::Ipv4Addr;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// How long one call may take, connecting, writing and reading included.
///
/// Both endpoints are on the loopback and answer in microseconds. The deadline
/// exists so a wedged listener cannot hold the startup check or the tray open; it
/// is deliberately shorter than the second the user would notice.
const DEADLINE: Duration = Duration::from_millis(900);

/// Body of `/health`, the answer that tells this program from anything else.
#[derive(Debug, Clone, Deserialize)]
pub struct Health {
    /// Always `ok` when a Mando answered.
    pub status: String,
    /// Wire protocol revision that server speaks with the browser.
    pub protocol: u32,
}

/// One pad the server is driving right now, as `/api/clients` reports it.
///
/// Only the fields the tray shows are declared: the rest of the document the panel
/// reads (addresses, counters, device details) is ignored, so a field added there
/// never breaks the tray.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Client {
    /// 1-based position in the roster: the number a person reads.
    pub number: u8,
    /// Stable identity of this connection, which the settings routes take.
    pub player_id: u8,
    /// Whether this device wants key feedback sounds.
    pub sound_enabled: bool,
    /// Whether this device wants haptic feedback.
    pub vibration_enabled: bool,
    /// Layout identifier this device is using.
    pub layout: String,
    /// Custom name the panel stored for this device, when it has one.
    pub name: Option<String>,
}

/// One entry of the layout catalogue, as `/api/layouts` reports it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Layout {
    /// Identifier used in URLs and in the device settings.
    pub id: String,
    /// Human readable name shown in the admin panel.
    pub name: String,
}

/// A partial write of one client's settings.
///
/// Absent fields are not sent at all: the server treats a missing key as "leave it
/// alone", so a toggle for sound can never clear the layout a device is holding.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Patch {
    /// Whether this device wants key feedback sounds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sound_enabled: Option<bool>,
    /// Whether this device wants haptic feedback.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vibration_enabled: Option<bool>,
    /// Layout identifier, which the server refuses when the catalogue lacks it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout: Option<String>,
}

/// `GET /health` on the server that serves `port`.
pub async fn health(port: u16) -> Result<Health> {
    let body = request(port, "GET", "/health", None).await?;
    serde_json::from_str(&body).with_context(|| format!("respuesta de /health: {body}"))
}

/// The pads the server that serves `port` is driving, in roster order.
pub async fn clients(port: u16) -> Result<Vec<Client>> {
    let body = request(port, "GET", "/api/clients", None).await?;
    serde_json::from_str(&body).with_context(|| format!("respuesta de /api/clients: {body}"))
}

/// The layouts the catalogue can serve right now.
pub async fn layouts(port: u16) -> Result<Vec<Layout>> {
    let body = request(port, "GET", "/api/layouts", None).await?;
    serde_json::from_str(&body).with_context(|| format!("respuesta de /api/layouts: {body}"))
}

/// Writes one client's settings and waits for the server to accept them.
///
/// The answer is not the new state: the caller that needs one asks
/// [`clients`] again, which is the only way to know the change was stored.
pub async fn set_client(port: u16, player_id: u8, patch: &Patch) -> Result<()> {
    let body = serde_json::to_string(patch).context("serializando los ajustes de un mando")?;
    let route = format!("/api/clients/{player_id}/settings");
    request(port, "POST", &route, Some(&body)).await.map(|_| ())
}

/// One request with `Connection: close`, returning the body of a `200`.
async fn request(port: u16, method: &str, path: &str, body: Option<&str>) -> Result<String> {
    let mut stream =
        tokio::time::timeout(DEADLINE, TcpStream::connect((Ipv4Addr::LOCALHOST, port)))
            .await
            .map_err(|_| anyhow!("127.0.0.1:{port} no aceptó la conexión en {DEADLINE:?}"))?
            .map_err(|error| anyhow!("no se pudo conectar a 127.0.0.1:{port}: {error}"))?;

    let mut head = format!(
        "{method} {path} HTTP/1.1\r\nHost: localhost:{port}\r\nConnection: close\r\nContent-Length: {}\r\n",
        body.map_or(0, str::len)
    );
    if body.is_some() {
        head.push_str("Content-Type: application/json\r\n");
    }
    head.push_str("\r\n");
    let mut request = head.into_bytes();
    if let Some(body) = body {
        request.extend_from_slice(body.as_bytes());
    }

    let exchange = async {
        stream.write_all(&request).await?;
        stream.flush().await?;
        let mut raw = Vec::new();
        stream.read_to_end(&mut raw).await?;
        Ok::<Vec<u8>, std::io::Error>(raw)
    };
    let raw = tokio::time::timeout(DEADLINE, exchange)
        .await
        .map_err(|_| anyhow!("127.0.0.1:{port} no terminó de responder a {path} en {DEADLINE:?}"))?
        .map_err(|error| anyhow!("127.0.0.1:{port} no respondió a {path}: {error}"))?;

    body_of(&raw).with_context(|| format!("respuesta inesperada de 127.0.0.1:{port}{path}"))
}

/// The body of a `200` answer, or an error naming what came back instead.
fn body_of(raw: &[u8]) -> Result<String> {
    let text = String::from_utf8_lossy(raw);
    let (head, body) = text
        .split_once("\r\n\r\n")
        .ok_or_else(|| anyhow!("no llegaron las cabeceras HTTP"))?;
    let status = head.lines().next().unwrap_or_default();
    let code = status.split(' ').nth(1).unwrap_or_default();
    if !status.starts_with("HTTP/1.") || code != "200" {
        return Err(anyhow!("no es una respuesta HTTP 200: «{status}»"));
    }
    Ok(body.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering;

    /// A listener that answers every request with this test's bytes, for as long
    /// as the guard lives.
    struct Fake {
        port: u16,
        stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    }

    impl Fake {
        fn answer(label: &str, answer: Vec<u8>) -> Self {
            let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
                .unwrap_or_else(|error| panic!("{label}: {error}"));
            listener
                .set_nonblocking(true)
                .expect("poll the fake server");
            let port = listener.local_addr().expect("the bound address").port();
            let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
            let keep_serving = std::sync::Arc::clone(&stop);
            std::thread::spawn(move || {
                while keep_serving.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            let mut buffer = [0_u8; 2048];
                            let _ = std::io::Read::read(&mut stream, &mut buffer);
                            let _ = std::io::Write::write_all(&mut stream, &answer);
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(10));
                        }
                        Err(_) => break,
                    }
                }
            });
            Self { port, stop }
        }
    }

    impl Drop for Fake {
        fn drop(&mut self) {
            self.stop.store(false, Ordering::Relaxed);
            // Wakes the accept loop so the thread notices the flag.
            let _ = std::net::TcpStream::connect((Ipv4Addr::LOCALHOST, self.port));
        }
    }

    /// One `200` answer with `body`, the way the server writes it.
    fn response(body: &str) -> Vec<u8> {
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .into_bytes()
    }

    #[tokio::test]
    async fn the_health_body_is_parsed_as_the_server_writes_it() {
        // Red if the request or the parse stops matching what axum answers: the
        // startup check would then never recognise a running Mando, and every
        // second start would end in the transport error again.
        let fake = Fake::answer(
            "health",
            response(r#"{"status":"ok","version":"0.1.0","port":7355,"protocol":7}"#),
        );
        let health = health(fake.port).await.expect("a Mando answer");
        assert_eq!(health.status, "ok");
        assert_eq!(health.protocol, 7);
    }

    #[tokio::test]
    async fn the_pad_list_is_read_from_the_clients_document() {
        // Red if the camelCase fields stop being read: the tray would name a pad
        // by the wrong number, or address a toggle to the wrong identity, and the
        // menu would list a pad whose controls change nothing.
        let fake = Fake::answer(
            "clients",
            response(
                r#"[{"number":2,"playerId":5,"remoteAddress":"10.0.0.2","buttonsCount":0,"axesCount":0,"soundEnabled":false,"vibrationEnabled":true,"layout":"arcade-dpad","name":"iPhone de Ana"},{"number":1,"playerId":1,"remoteAddress":"10.0.0.3","buttonsCount":1,"axesCount":0,"soundEnabled":true,"vibrationEnabled":false,"layout":"default","name":null}]"#,
            ),
        );
        let pads = clients(fake.port).await.expect("a Mando answer");
        assert_eq!(pads.len(), 2);
        assert_eq!((pads[0].number, pads[0].player_id), (2, 5));
        assert!(!pads[0].sound_enabled);
        assert!(pads[0].vibration_enabled);
        assert_eq!(pads[0].layout, "arcade-dpad");
        assert_eq!(pads[0].name.as_deref(), Some("iPhone de Ana"));
        assert_eq!(pads[1].name, None);
    }

    #[tokio::test]
    async fn the_catalogue_is_read_as_identifiers_and_names() {
        // Red if the tray stops reading the catalogue: its layout submenu would be
        // empty and a layout could not be handed to a pad from the menu.
        let fake = Fake::answer(
            "layouts",
            response(
                r#"[{"id":"default","name":"Predeterminado"},{"id":"racing","name":"Carreras"}]"#,
            ),
        );
        let layouts = layouts(fake.port).await.expect("a Mando answer");
        assert_eq!(layouts.len(), 2);
        assert_eq!(layouts[1].id, "racing");
        assert_eq!(layouts[1].name, "Carreras");
    }

    #[tokio::test]
    async fn one_toggle_posts_a_patch_with_only_the_field_it_touches() {
        // Red if the patch carries every field: a click on «Sonido» would send
        // `layout: null` as well and the server would clear the layout the device
        // is holding, or refuse the whole patch.
        let recorded = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a free port");
        listener
            .set_nonblocking(true)
            .expect("poll the fake server");
        let port = listener.local_addr().expect("the bound address").port();
        let seen = std::sync::Arc::clone(&recorded);
        std::thread::spawn(move || {
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            while std::time::Instant::now() < deadline {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let mut buffer = [0_u8; 4096];
                        let read = std::io::Read::read(&mut stream, &mut buffer).unwrap_or(0);
                        let text = String::from_utf8_lossy(&buffer[..read]).into_owned();
                        if let Some(seen) = seen.lock().ok().as_mut() {
                            **seen = text;
                        }
                        let _ = std::io::Write::write_all(
                            &mut stream,
                            b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
                        );
                        return;
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => return,
                }
            }
        });

        set_client(
            port,
            5,
            &Patch {
                sound_enabled: Some(false),
                ..Patch::default()
            },
        )
        .await
        .expect("the fake server accepts the write");

        let request = recorded.lock().expect("the recorded request").clone();
        assert!(
            request.starts_with("POST /api/clients/5/settings HTTP/1.1\r\n"),
            "{request}"
        );
        assert!(
            request.contains("Content-Type: application/json"),
            "the server refuses a body it cannot read: {request}"
        );
        assert!(
            request.ends_with(r#"{"soundEnabled":false}"#),
            "only the field the click touched may travel: {request}"
        );
    }

    #[tokio::test]
    async fn an_answer_that_is_not_http_200_is_a_failure() {
        // Red if any bytes from the port are accepted: something that is not this
        // program would be reported as Mando and the second instance would exit 0
        // over a port it does not own.
        let fake = Fake::answer(
            "not-found",
            b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
        );
        let error = health(fake.port).await.expect_err("a 404 is not /health");
        let text = format!("{error:#}");
        assert!(text.contains("no es una respuesta HTTP 200"), "{text}");
    }

    #[tokio::test]
    async fn a_port_nobody_listens_on_fails_instead_of_hanging() {
        // Red if the calls lose their deadline: the tray task would block for
        // ever on a server that is going away and never refresh again.
        let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a free port");
        let port = listener.local_addr().expect("the bound address").port();
        drop(listener);
        assert!(health(port).await.is_err());
    }
}
