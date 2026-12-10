//! Behaviour tests for a second Mando on a port that is already taken, and for
//! a server started on a session that cannot show a tray icon.
//!
//! Every test drives the real binary in a scratch session: `HOME`,
//! `XDG_CONFIG_HOME`, `XDG_DATA_HOME` and `XDG_RUNTIME_DIR` point inside a
//! temporary directory the test removes, and the session bus is unset, so no
//! test writes to the real user's configuration and none depends on a desktop.
//!
//! Processes are killed by the `Child` handle that owns them, never by name.

#![cfg(target_os = "linux")]

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// How long a freshly started server may take to answer `/health`.
const STARTUP: Duration = Duration::from_secs(20);

fn binary() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_mando"))
}

/// A scratch session outside the worktree, removed when the test ends.
struct Session {
    root: PathBuf,
}

impl Session {
    fn new(label: &str) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let unique = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "mando-second-instance-{label}-{}-{unique}",
            std::process::id()
        ));
        for directory in ["home", "config", "data", "runtime"] {
            std::fs::create_dir_all(root.join(directory)).expect("create the scratch session");
        }
        Self { root }
    }

    fn join(&self, relative: &str) -> PathBuf {
        self.root.join(relative)
    }

    /// The environment of a session with no bus and no desktop: `XDG_RUNTIME_DIR`
    /// has no `bus` socket, which is what a headless run or a bare TTY looks
    /// like.
    fn command(&self) -> Command {
        let mut command = Command::new(binary());
        command
            .env_clear()
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .env("LC_ALL", "C.UTF-8")
            .env("HOME", self.join("home"))
            .env("XDG_CONFIG_HOME", self.join("config"))
            .env("XDG_DATA_HOME", self.join("data"))
            .env("XDG_RUNTIME_DIR", self.join("runtime"))
            .env("MANDO_LOG", "info")
            .env_remove("DBUS_SESSION_BUS_ADDRESS")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// A port nothing listens on right now.
fn free_port() -> u16 {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a free port");
    let port = listener.local_addr().expect("the bound address").port();
    drop(listener);
    port
}

/// One loopback request, no client crate.
fn get(port: u16, path: &str) -> Option<String> {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_millis(500)).ok()?;
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("set a read timeout");
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: localhost:{port}\r\nConnection: close\r\n\r\n"
    )
    .ok()?;
    let mut raw = String::new();
    stream.read_to_string(&mut raw).ok()?;
    let (_, body) = raw.split_once("\r\n\r\n")?;
    Some(body.to_owned())
}

/// Waits until the server answers `/health` as this binary's server.
fn wait_for_health(port: u16) -> Option<String> {
    let deadline = Instant::now() + STARTUP;
    while Instant::now() < deadline {
        if let Some(body) = get(port, "/health")
            && body.contains("\"protocol\"")
        {
            return Some(body);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    None
}

/// Starts `mando serve --port PORT` in `session`.
fn spawn_serve(session: &Session, port: u16) -> Child {
    session
        .command()
        .args(["serve", "--port", &port.to_string()])
        .spawn()
        .expect("the binary must run")
}

/// Stops a server by the handle that owns it and returns what it printed.
fn stop(mut child: Child) -> Output {
    let _ = child.kill();
    child.wait_with_output().expect("the child must be reaped")
}

#[test]
fn a_second_instance_says_where_the_first_one_is_and_exits_zero() {
    // Red environment: removing the `/health` check (or treating a taken port as
    // a failure) makes the second run exit non-zero with the transport error, so
    // a user who starts Mando twice — from the autostart entry and by hand — is
    // told something failed when nothing did. Asking `/health` and ignoring the
    // answer makes the sentence disagree with the server that answered.
    let session = Session::new("already-running");
    let port = free_port();
    let first = spawn_serve(&session, port);
    let health = wait_for_health(port).expect("the first instance must serve /health");
    assert!(health.contains("\"status\":\"ok\""), "{health}");

    let second = session
        .command()
        .args(["serve", "--port", &port.to_string()])
        .output()
        .expect("the second instance must run");

    let report = stdout(&second);
    let errors = stderr(&second);
    assert!(
        second.status.success(),
        "a second instance must exit 0: {report}\n{errors}"
    );
    assert_eq!(
        report.trim(),
        format!(
            "Mando ya está en marcha en http://localhost:{port}/: no hace falta arrancarlo otra vez."
        ),
        "the sentence must name the running server and nothing else: {report}"
    );
    assert!(
        !errors.contains("no se pudo servir"),
        "a second instance must not print a transport error: {errors}"
    );

    // The first instance is untouched: the check never takes the port away.
    assert!(
        wait_for_health(port).is_some(),
        "the running server must keep answering"
    );

    let stopped = stop(first);
    let log = format!("{}{}", stdout(&stopped), stderr(&stopped));
    assert!(
        log.contains("servidor escuchando"),
        "the first instance must have served: {log}"
    );
}

#[test]
fn a_port_taken_by_another_program_keeps_the_error_it_always_printed() {
    // Red environment: classifying any `200 OK` (or any answer at all) as Mando
    // turns a port held by something else into a polite exit 0, and the user
    // never learns that the port is someone else's.
    let session = Session::new("someone-else");
    // Bound once, on a port the kernel chooses: asking for a free port and binding it
    // afterwards is a race this machine loses about one run in four, and it is the
    // test — not the binary — that would then fail with `AddrInUse`.
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("hold the port");
    let port = listener.local_addr().expect("the held port").port();
    listener
        .set_nonblocking(true)
        .expect("poll the fake server");
    let serving = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    let keep_serving = std::sync::Arc::clone(&serving);
    let answer = std::thread::spawn(move || {
        while keep_serving.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let mut buffer = [0_u8; 1024];
                    let _ = stream.read(&mut buffer);
                    let body = r#"{"greeting":"hola"}"#;
                    let _ = write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(_) => break,
            }
        }
    });

    let output = session
        .command()
        .args(["serve", "--port", &port.to_string()])
        .output()
        .expect("the binary must run");
    serving.store(false, Ordering::Relaxed);
    answer.join().expect("the fake server must end");

    let report = stdout(&output);
    let errors = stderr(&output);
    assert!(
        !output.status.success(),
        "a foreign program on the port must still fail: {report}\n{errors}"
    );
    assert!(
        errors.contains("no se pudo servir en"),
        "the transport error must survive: {errors}"
    );
    assert!(
        !report.contains("ya está en marcha"),
        "something that is not Mando must never be called Mando: {report}"
    );
}

#[test]
fn the_server_serves_on_a_session_that_has_no_tray() {
    // Red environment: making the tray a requirement (propagating its error, or
    // waiting for a StatusNotifierWatcher before binding) leaves a headless
    // machine, a bare WM or a GNOME without the extension with a process that
    // never answers `/health`. The tray is an addition; its absence is a log
    // line.
    let session = Session::new("no-tray");
    let port = free_port();
    let server = spawn_serve(&session, port);

    let health = wait_for_health(port);
    let stopped = stop(server);
    let log = format!("{}{}", stdout(&stopped), stderr(&stopped));

    assert!(
        health.is_some(),
        "the server must serve without a tray: {log}"
    );
    assert!(
        log.contains("sin bandeja"),
        "the missing tray must be reported, not swallowed: {log}"
    );
    assert!(
        log.contains("servidor escuchando"),
        "the server must have bound its port: {log}"
    );
}

/// Red environment: the flag disappears and the bar shows two Mando icons again, each
/// answering only one of the two buttons. The Omarchy panel draws its own helmet, so a
/// shell running it needs the tray off; a shell without one still wants it, which is why
/// this is a switch and not a removal.
#[test]
fn serve_can_be_asked_not_to_register_a_tray_icon() {
    let help = Command::new(binary())
        .args(["serve", "--help"])
        .output()
        .expect("the binary runs");
    let text = String::from_utf8_lossy(&help.stdout);
    assert!(
        text.contains("--no-tray"),
        "serve must offer a way to keep the bar down to one icon:\n{text}"
    );
}
