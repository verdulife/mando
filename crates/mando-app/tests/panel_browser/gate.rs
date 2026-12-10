//! The clock gate the two admin-channel assertions take their dump through.
//!
//! `chrome --headless --dump-dom --virtual-time-budget=N` prints the DOM the moment
//! its **virtual** clock runs out, and Chrome only holds that clock while a resource
//! load is pending. The panel opens its admin channel last — after three sequential
//! fetches — and the channel's handshake and first frame are not resource loads, so
//! the clock runs out while the panel is still connecting and the dump is taken of a
//! page that has booted but is not online yet. That is the flake: the snapshot always
//! races the clock, so it is decided by the runner, not by the panel. It lost one dump
//! in ten on this machine and five out of five on `run 48521040586` and on
//! `48566610366` on `main`. Sampling the same moment again cannot fix it; it only
//! changes the odds.
//!
//! This type makes the panel's own channel decide when the clock may run out. It is a
//! reverse proxy in front of the real server, used only by the assertions that depend
//! on that channel: it forwards every connection byte for byte, except that the
//! panel's document comes back with one extra `<script>` before `</body>`, and it
//! watches the one connection that carries `/ws/admin`. That script issues a request
//! the proxy holds open — **a pending load is exactly what pauses Chrome's virtual
//! clock** — so nothing can expire while the panel is booting. The proxy answers it as
//! soon as the server's first admin frame has crossed it, which is the moment the
//! snapshot exists: Chrome has the frame but, with the clock paused, has not run the
//! tasks that deliver it, so they run first when the clock resumes and the cards are
//! built before the dump is taken. Measured here: the dump goes from racing the
//! socket to always carrying it, one dump per assertion instead of five.
//!
//! The gate is a condition and not a longer wait. A panel whose channel never
//! connects, or whose cards stop being built, produces no frame: the proxy then gives
//! up after [`GATE_DEADLINE`], the dump happens anyway, and the test fails on its own
//! needles with the DOM excerpt in its message. That is why the injected script has no
//! condition of its own: what the page asserts stays in the test, and the gate only
//! waits for the channel.

use std::fmt::Write as _;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// How long the gate holds Chrome's virtual clock open before giving up on the
/// channel. Long enough for a panel on a loaded runner, short enough that a panel
/// that never connects still reaches the dump and its own assertion.
const GATE_DEADLINE: Duration = Duration::from_secs(10);
/// How long one read from a proxied connection may block before it is dropped.
const SOCKET_TIMEOUT: Duration = Duration::from_secs(20);
/// How many bytes of a request head the proxy is willing to read.
const MAX_HEAD: usize = 64 * 1024;
/// Where the injected script talks to the proxy. Namespaced so it cannot collide with
/// a route of the server.
const CONTROL: &str = "/__mando-test-gate__";

/// The response that ends the held request.
const NO_CONTENT: &str =
    "HTTP/1.1 204 No Content\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";

/// A reverse proxy that lets the panel's admin channel say when Chrome's virtual clock
/// may run out.
///
/// See the module documentation for why the dump needs one. One gate serves every dump
/// of a test; each document it serves carries the injected script.
pub(crate) struct Gate {
    port: u16,
    state: Arc<State>,
}

struct State {
    /// The port of the server under test.
    inner: u16,
    /// How many documents the proxy has served (one per `--dump-dom` run).
    documents: AtomicU64,
    /// How many of those saw the admin channel's first frame.
    frames: AtomicU64,
    /// Set when the channel has delivered its first frame, cleared by the next
    /// document: the held request waits for it.
    ready: Mutex<bool>,
    notified: Condvar,
    stop: AtomicBool,
}

impl Gate {
    /// Starts the gate in front of the server listening on `inner`.
    pub(crate) fn start(inner: u16) -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("the gate must bind");
        let port = listener.local_addr().expect("the gate's address").port();
        let state = Arc::new(State {
            inner,
            documents: AtomicU64::new(0),
            frames: AtomicU64::new(0),
            ready: Mutex::new(false),
            notified: Condvar::new(),
            stop: AtomicBool::new(false),
        });
        let accepting = Arc::clone(&state);
        thread::spawn(move || {
            loop {
                let Ok((client, _)) = listener.accept() else {
                    return;
                };
                if accepting.stop.load(Ordering::Relaxed) {
                    return;
                }
                let state = Arc::clone(&accepting);
                thread::spawn(move || {
                    let _ = serve(&state, client);
                });
            }
        });
        Self { port, state }
    }

    /// The address of one page of the server under test, through the gate.
    pub(crate) fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    /// How many documents saw the admin channel deliver a frame.
    pub(crate) fn frames(&self) -> u64 {
        self.state.frames.load(Ordering::Relaxed)
    }

    /// How many documents the proxy has served.
    pub(crate) fn documents(&self) -> u64 {
        self.state.documents.load(Ordering::Relaxed)
    }
}

impl Drop for Gate {
    fn drop(&mut self) {
        self.state.stop.store(true, Ordering::Relaxed);
        // Unblock the accept loop so its thread ends with the test.
        let _ = TcpStream::connect(SocketAddr::from((Ipv4Addr::LOCALHOST, self.port)));
    }
}

fn serve(state: &Arc<State>, mut client: TcpStream) -> io::Result<()> {
    client.set_read_timeout(Some(SOCKET_TIMEOUT))?;
    let head = read_head(&mut client)?;
    let path = request_path(&head).unwrap_or_default();
    if path == format!("{CONTROL}/hold") {
        return hold(state, &mut client);
    }
    let mut upstream = TcpStream::connect(SocketAddr::from((Ipv4Addr::LOCALHOST, state.inner)))?;
    if is_document(path) {
        return forward_document(state, &mut client, &mut upstream, &head);
    }
    // One request per connection unless this is an upgrade. Chrome pools connections,
    // and a kept-alive one would carry the page's next request straight into the
    // tunnel, where this proxy could no longer tell its own control requests apart
    // from the panel's.
    let upgrade = is_upgrade(&head);
    if upgrade {
        forward(&mut upstream, &head)?;
    } else {
        forward(&mut upstream, &single_request(&head))?;
    }
    tunnel(state, client, upstream, upgrade)
}

/// Holds one request until the admin channel has delivered a frame, or until the
/// deadline.
///
/// This is the request that keeps Chrome's virtual clock paused. It is the whole
/// mechanism: with it pending, nothing the panel does can make the dump happen early.
fn hold(state: &Arc<State>, client: &mut TcpStream) -> io::Result<()> {
    let deadline = Instant::now() + GATE_DEADLINE;
    let mut ready = state.ready.lock().expect("the gate's flag");
    loop {
        if *ready {
            break;
        }
        let now = Instant::now();
        if now >= deadline {
            break;
        }
        let (guard, _) = state
            .notified
            .wait_timeout(ready, deadline - now)
            .expect("the gate's wait");
        ready = guard;
    }
    drop(ready);
    let _ = client.write_all(NO_CONTENT.as_bytes());
    client.shutdown(Shutdown::Both)
}

/// Forwards a document whole, so the injected gate can be appended to it.
///
/// Only the panel's own document takes this path: everything else — the assets, the
/// `/api` calls, the admin channel itself — is tunnelled untouched. The response is
/// read to the end, which is why the request is sent with `connection: close`.
fn forward_document(
    state: &State,
    client: &mut TcpStream,
    upstream: &mut TcpStream,
    head: &str,
) -> io::Result<()> {
    state.documents.fetch_add(1, Ordering::Relaxed);
    // A fresh document is a fresh race: its own channel has to deliver its own frame.
    *state.ready.lock().expect("the gate's flag") = false;

    let trimmed = head.trim_end_matches("\r\n\r\n").trim_end();
    forward(upstream, &format!("{trimmed}\r\nConnection: close\r\n\r\n"))?;

    let mut raw = Vec::new();
    upstream.read_to_end(&mut raw)?;
    let Some((head_text, body)) = split_response(&raw) else {
        client.write_all(&raw)?;
        return client.shutdown(Shutdown::Both);
    };
    let injected = inject(&body, SCRIPT);
    let mut rewritten = String::new();
    for (index, line) in head_text
        .trim_end_matches(['\r', '\n'])
        .split("\r\n")
        .enumerate()
    {
        if index == 0 {
            rewritten.push_str(line);
            rewritten.push_str("\r\n");
            continue;
        }
        let name = line
            .split(':')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        if name == "content-length" || name == "transfer-encoding" || name == "connection" {
            continue;
        }
        rewritten.push_str(line);
        rewritten.push_str("\r\n");
    }
    write!(
        rewritten,
        "Content-Length: {}\r\nConnection: close\r\n\r\n",
        injected.len()
    )
    .expect("a String accepts a format");
    client.write_all(rewritten.as_bytes())?;
    client.write_all(injected.as_bytes())?;
    client.shutdown(Shutdown::Both)
}

/// Copies a request head to the server.
fn forward(upstream: &mut TcpStream, head: &str) -> io::Result<()> {
    upstream.set_read_timeout(Some(SOCKET_TIMEOUT))?;
    upstream.write_all(head.as_bytes())
}

/// Copies both directions until either side closes.
///
/// The only connection that matters for the gate is an upgrade: when `watch` is set,
/// the server's answer is read rather than copied blindly, because the end of the
/// handshake is where the panel's snapshot begins — and the first byte of it is the
/// signal the clock is waiting for.
fn tunnel(
    state: &Arc<State>,
    client: TcpStream,
    upstream: TcpStream,
    watch: bool,
) -> io::Result<()> {
    let mut from_client = client.try_clone()?;
    let mut to_server = upstream.try_clone()?;
    let mut from_server = upstream;
    let mut to_client = client;
    for stream in [&from_client, &to_server, &from_server, &to_client] {
        stream.set_read_timeout(None)?;
    }
    let upwards = thread::spawn(move || {
        let _ = io::copy(&mut from_client, &mut to_server);
        let _ = to_server.shutdown(Shutdown::Write);
    });
    let opened = if watch {
        relay_until_first_frame(state, &mut from_server, &mut to_client)
    } else {
        io::copy(&mut from_server, &mut to_client).map(|_| ())
    };
    let _ = to_client.shutdown(Shutdown::Write);
    let _ = upwards.join();
    opened
}

/// Relays the server's answer and, once the handshake's head is behind and one more
/// byte has arrived, ends the hold.
///
/// The head is the `101 Switching Protocols` response; everything after it belongs to
/// the channel, and the first byte of that is the snapshot the panel is about to
/// draw.
fn relay_until_first_frame(
    state: &Arc<State>,
    from_server: &mut TcpStream,
    to_client: &mut TcpStream,
) -> io::Result<()> {
    let mut chunk = [0_u8; 8 * 1024];
    let mut buffer = Vec::new();
    // The handshake's head and the snapshot can arrive in one segment, so the
    // boundary is searched for, not waited for at the end of a read.
    let boundary = loop {
        let read = from_server.read(&mut chunk)?;
        if read == 0 {
            return Ok(());
        }
        buffer.extend_from_slice(&chunk[..read]);
        if let Some(at) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
            break at + 4;
        }
    };
    let mut delivered = buffer.len() > boundary;
    to_client.write_all(&buffer)?;
    if !delivered {
        let read = from_server.read(&mut chunk)?;
        if read == 0 {
            return Ok(());
        }
        to_client.write_all(&chunk[..read])?;
        delivered = true;
    }
    if delivered {
        state.frames.fetch_add(1, Ordering::Relaxed);
        *state.ready.lock().expect("the gate's flag") = true;
        state.notified.notify_all();
    }
    io::copy(from_server, to_client).map(|_| ())
}

/// Reads one request head: everything up to and including the blank line.
fn read_head(client: &mut TcpStream) -> io::Result<String> {
    let mut head = Vec::new();
    let mut byte = [0_u8; 1];
    while head.len() < MAX_HEAD {
        let read = client.read(&mut byte)?;
        if read == 0 {
            break;
        }
        head.push(byte[0]);
        if head.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    Ok(String::from_utf8_lossy(&head).into_owned())
}

/// The path of a request line: the second word of `GET /admin HTTP/1.1`.
fn request_path(head: &str) -> Option<&str> {
    head.lines().next()?.split_whitespace().nth(1)
}

/// Whether the proxy must inject the gate into this document: the panel's own page,
/// and nothing else.
fn is_document(path: &str) -> bool {
    path.split('?').next() == Some("/admin")
}

/// Whether this request is a `WebSocket` upgrade, the one connection whose headers
/// the proxy may not touch.
fn is_upgrade(head: &str) -> bool {
    head.lines().any(|line| {
        let mut parts = line.splitn(2, ':');
        let name = parts.next().unwrap_or_default().trim().to_ascii_lowercase();
        let value = parts.next().unwrap_or_default().trim().to_ascii_lowercase();
        name == "upgrade" || (name == "connection" && value.contains("upgrade"))
    })
}

/// The same request head with `connection: close`, so it is the only one on its
/// connection and the proxy sees every path the page asks for.
fn single_request(head: &str) -> String {
    let trimmed = head.trim_end_matches("\r\n\r\n").trim_end();
    let mut kept = String::new();
    for line in trimmed.lines() {
        let name = line
            .split(':')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        if name == "connection" {
            continue;
        }
        kept.push_str(line);
        kept.push_str("\r\n");
    }
    format!("{kept}Connection: close\r\n\r\n")
}

/// The head and the body of a response.
fn split_response(raw: &[u8]) -> Option<(String, String)> {
    let split = raw.windows(4).position(|window| window == b"\r\n\r\n")? + 4;
    Some((
        String::from_utf8_lossy(&raw[..split]).into_owned(),
        String::from_utf8_lossy(&raw[split..]).into_owned(),
    ))
}

/// Puts the gate script at the end of the document, where every element the panel
/// paints already exists.
fn inject(body: &str, script: &str) -> String {
    match body.rfind("</body>") {
        Some(position) => format!("{}{script}{}", &body[..position], &body[position..]),
        None => format!("{body}{script}"),
    }
}

/// The script the proxy appends to the panel's document.
///
/// One request, held open, and nothing else: it is what stops Chrome's virtual clock,
/// and it is answered by the proxy once the panel's own channel has delivered its
/// first frame. It runs while the document is parsed, before the panel's deferred
/// module, so the hold exists before the boot that opens the channel.
const SCRIPT: &str = "<script>\n\
     /* mando panel test gate: holds Chrome's virtual clock until the admin channel\n   \
        has delivered its first frame. See `tests/panel_browser/gate.rs`. */\n\
     (function () {\n  \
       fetch('/__mando-test-gate__/hold', {cache: 'no-store'}).catch(function () {});\n\
     })();\n\
     </script>\n";
