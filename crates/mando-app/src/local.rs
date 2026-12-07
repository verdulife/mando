//! The loopback HTTP calls Mando makes to itself.
//!
//! Two callers need them and neither may drag a client crate into the binary:
//! the startup check that decides whether another instance already answers on the
//! port ([`crate::instance`]), and the tray icon, which reads how many pads are
//! connected ([`crate::tray`]). Both talk to `127.0.0.1` over plain HTTP with
//! `Connection: close`, so one request is one read up to the end of the stream and
//! the JSON is parsed with the same `serde_json` the rest of the tree uses.

use anyhow::{Context, Result, anyhow};
use serde::Deserialize;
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

/// The fields of `/api/status` Mando reads. Everything else is ignored, so a
/// field added to the panel's contract does not break the tray.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// Pads handed to connected devices.
    pub active_controllers: usize,
}

/// `GET /health` on the server that serves `port`.
pub async fn health(port: u16) -> Result<Health> {
    let body = get(port, "/health").await?;
    serde_json::from_str(&body).with_context(|| format!("respuesta de /health: {body}"))
}

/// How many pads the server that serves `port` reports.
pub async fn pads(port: u16) -> Result<usize> {
    let body = get(port, "/api/status").await?;
    let status: Status =
        serde_json::from_str(&body).with_context(|| format!("respuesta de /api/status: {body}"))?;
    Ok(status.active_controllers)
}

/// One `GET` with `Connection: close`, returning the body of a `200`.
async fn get(port: u16, path: &str) -> Result<String> {
    let mut stream =
        tokio::time::timeout(DEADLINE, TcpStream::connect((Ipv4Addr::LOCALHOST, port)))
            .await
            .map_err(|_| anyhow!("127.0.0.1:{port} no aceptó la conexión en {DEADLINE:?}"))?
            .map_err(|error| anyhow!("no se pudo conectar a 127.0.0.1:{port}: {error}"))?;

    let request =
        format!("GET {path} HTTP/1.1\r\nHost: localhost:{port}\r\nConnection: close\r\n\r\n");
    let exchange = async {
        stream.write_all(request.as_bytes()).await?;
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
    async fn the_pad_count_is_read_from_the_status_document() {
        // Red if the camelCase field stops being read: the tray would say no pad
        // is connected while phones are driving them.
        let fake = Fake::answer(
            "status",
            response(r#"{"status":"ok","activeControllers":3,"version":"0.1.0"}"#),
        );
        assert_eq!(pads(fake.port).await.expect("a Mando answer"), 3);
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
