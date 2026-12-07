//! What already answers on the port Mando is about to serve on.
//!
//! Starting Mando twice — from the autostart entry and by hand, or from two
//! terminal tabs — used to end in `Address already in use`, which is true, useless
//! and looks like a failure. Nothing failed: the thing the user asked for is
//! already there. This module asks `/health` before binding, and only accepts an
//! answer that is this program speaking this protocol version.

use crate::local;
use mando_core::PROTOCOL_VERSION;
use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use tokio::net::TcpListener;

/// What the startup check found on the port.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Occupant {
    /// Nothing listens there: this process serves as always.
    Free,
    /// Another Mando, answering with this protocol version.
    Mando,
    /// Anything else, including a Mando this build cannot talk to.
    Other,
}

/// The one sentence a second instance prints, naming the server that is already
/// running.
#[must_use]
pub fn already_running(port: u16) -> String {
    format!(
        "Mando ya está en marcha en http://localhost:{port}/: no hace falta arrancarlo otra vez."
    )
}

/// Classifies what holds `port` without ever taking it away from the occupant.
///
/// The bind is the first question because it is the exact one `serve` asks: to the
/// same wildcard address, so loopback and LAN behave alike. Only a port that is
/// really taken is then asked over HTTP, and any other bind failure (a privileged
/// port, a missing capability) is left for `serve` to report in its own words.
pub async fn occupant(port: u16) -> Occupant {
    let address = SocketAddr::from((Ipv4Addr::UNSPECIFIED, port));
    match TcpListener::bind(address).await {
        Ok(listener) => {
            drop(listener);
            Occupant::Free
        }
        Err(error) if error.kind() == io::ErrorKind::AddrInUse => identify(port).await,
        Err(_) => Occupant::Free,
    }
}

/// Whether the program on `port` answers `/health` as this Mando.
async fn identify(port: u16) -> Occupant {
    match local::health(port).await {
        Ok(health) if health.status == "ok" && health.protocol == PROTOCOL_VERSION => {
            Occupant::Mando
        }
        // A different protocol version, a different document, an HTTP error or no
        // answer at all: none of them is *this* Mando, so the port stays foreign.
        Ok(_) | Err(_) => Occupant::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// A listener that answers every request with this test's bytes.
    struct Fake {
        port: u16,
        stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    }

    impl Fake {
        fn answer(answer: Vec<u8>) -> Self {
            let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
                .expect("the fake server binds a port");
            listener
                .set_nonblocking(true)
                .expect("poll the fake server");
            let port = listener.local_addr().expect("the bound address").port();
            let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
            let keep_serving = std::sync::Arc::clone(&stop);
            std::thread::spawn(move || {
                while keep_serving.load(std::sync::atomic::Ordering::Relaxed) {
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
            self.stop.store(false, std::sync::atomic::Ordering::Relaxed);
            let _ = std::net::TcpStream::connect((Ipv4Addr::LOCALHOST, self.port));
        }
    }

    /// The answer axum gives for `/health`, with `protocol` as this test states it.
    fn health_answer(protocol: u32) -> Vec<u8> {
        let body =
            format!(r#"{{"status":"ok","version":"0.1.0","port":7355,"protocol":{protocol}}}"#);
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .into_bytes()
    }

    fn free_port() -> u16 {
        let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a free port");
        let port = listener.local_addr().expect("the bound address").port();
        drop(listener);
        port
    }

    #[tokio::test]
    async fn a_port_nothing_listens_on_is_free() {
        // Red if the check reports an occupied port whenever the bind fails for
        // any reason, or reports Mando without asking: a machine where nothing
        // runs would never start the server.
        assert_eq!(occupant(free_port()).await, Occupant::Free);
    }

    #[tokio::test]
    async fn a_server_that_speaks_this_protocol_is_mando() {
        // Red if the check requires more than `/health` says (a version string
        // that changes every release) or accepts anything: the double start is
        // either never recognised or always is.
        let fake = Fake::answer(health_answer(PROTOCOL_VERSION));
        assert_eq!(occupant(fake.port).await, Occupant::Mando);
    }

    #[tokio::test]
    async fn another_protocol_version_is_not_this_mando() {
        // Red if the protocol is ignored: an incompatible Mando — whose panel and
        // WebSocket this browser generation cannot drive — would be reported as
        // "already running" and the user would be sent to a server that does not
        // speak their protocol.
        let fake = Fake::answer(health_answer(PROTOCOL_VERSION + 1));
        assert_eq!(occupant(fake.port).await, Occupant::Other);
    }

    #[tokio::test]
    async fn another_program_that_answers_http_is_not_mando() {
        // Red if any `200 OK` is accepted: an unrelated local web server would
        // make Mando exit 0 and never start.
        let body = r#"{"greeting":"hola"}"#;
        let fake = Fake::answer(
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .into_bytes(),
        );
        assert_eq!(occupant(fake.port).await, Occupant::Other);
    }

    #[tokio::test]
    async fn a_port_held_by_something_that_never_answers_is_not_mando() {
        // Red if the probe waits for ever or defaults to Mando: a port held by a
        // non-HTTP service would either hang the start or be called Mando.
        let fake = Fake::answer(Vec::new());
        assert_eq!(occupant(fake.port).await, Occupant::Other);
    }

    #[test]
    fn the_second_instance_names_the_url_it_found() {
        // Red if the sentence loses the URL or the port: the user cannot tell
        // which server is already running, and the message is the whole feature.
        let sentence = already_running(7400);
        assert!(sentence.contains("http://localhost:7400/"), "{sentence}");
        assert!(sentence.contains("ya está en marcha"), "{sentence}");
    }
}
