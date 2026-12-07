//! The published-version check as the terminal prints it: `mando doctor`'s eighth
//! line, from a stub instead of the real network.
//!
//! The binary is the real one. The only thing stated is where the check asks — the
//! `MANDO_RELEASE_URL` the probe accepts — so these tests prove the terminal path,
//! the shared sentence and the cache without a single packet leaving the machine.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

/// The port nothing listens on, for the "no se pudo comprobar" case.
///
/// A closed loopback port answers `ECONNREFUSED` at once, so the run is fast and the
/// answer is deterministic on any machine, with or without a network.
const CLOSED: &str = "http://127.0.0.1:1/releases/latest";

/// A loopback stub that answers every request with the same release body.
#[derive(Debug)]
struct Stub {
    port: u16,
    hits: Arc<AtomicU32>,
    running: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Stub {
    fn start(body: &'static str) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a loopback port");
        listener
            .set_nonblocking(true)
            .expect("a non-blocking listener");
        let port = listener.local_addr().expect("the bound address").port();
        let running = Arc::new(AtomicBool::new(true));
        let hits = Arc::new(AtomicU32::new(0));
        let stop = Arc::clone(&running);
        let counted = Arc::clone(&hits);
        let thread = std::thread::spawn(move || {
            while stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _peer)) => {
                        counted.fetch_add(1, Ordering::Relaxed);
                        let mut request = [0_u8; 1024];
                        let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
                        let _ = stream.read(&mut request);
                        let response = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\
                             Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = stream.write_all(response.as_bytes());
                        let _ = stream.flush();
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(5)),
                }
            }
        });
        Self {
            port,
            hits,
            running,
            thread: Some(thread),
        }
    }

    fn endpoint(&self) -> String {
        format!("http://127.0.0.1:{}/releases/latest", self.port)
    }

    fn hits(&self) -> u32 {
        self.hits.load(Ordering::Relaxed)
    }
}

impl Drop for Stub {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// A scratch directory outside the worktree, removed when the test ends.
struct Scratch {
    root: PathBuf,
}

impl Scratch {
    fn new(label: &str) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let unique = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "mando-update-terminal-{label}-{}-{unique}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).expect("create the scratch directory");
        Self { root }
    }

    fn join(&self, relative: &str) -> PathBuf {
        self.root.join(relative)
    }

    /// `mando doctor` in a session of its own: no configuration of the real user is
    /// read, and the version check is pointed where the test says.
    fn doctor(&self, endpoint: &str) -> Output {
        for directory in ["home", "config", "data", "cache"] {
            std::fs::create_dir_all(self.join(directory)).expect("create the scratch session");
        }
        Command::new(env!("CARGO_BIN_EXE_mando"))
            .args(["doctor", "--port", "7491"])
            .env_clear()
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .env("LC_ALL", "C.UTF-8")
            .env("HOME", self.join("home"))
            .env("XDG_CONFIG_HOME", self.join("config"))
            .env("XDG_DATA_HOME", self.join("data"))
            .env("XDG_CACHE_HOME", self.join("cache"))
            .env("MANDO_RELEASE_URL", endpoint)
            .env_remove("DBUS_SESSION_BUS_ADDRESS")
            .output()
            .expect("mando doctor must run")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// The check lines `mando doctor` printed, in order.
fn lines(output: &Output) -> Vec<String> {
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|line| line.starts_with('['))
        .map(ToOwned::to_owned)
        .collect()
}

/// The version line, which is the last check the terminal prints.
fn version_line(output: &Output) -> String {
    let lines = lines(output);
    assert_eq!(
        lines.len(),
        8,
        "mando doctor prints every check, the published version last: {lines:#?}"
    );
    lines
        .last()
        .cloned()
        .expect("the version line is the last one")
}

#[test]
fn a_newer_published_release_is_the_last_line_and_never_a_failure() {
    // Red environment: the terminal path reporting an available update as `FAIL` —
    // `mando doctor` would exit non-zero and `install.sh`, whose gate is
    // `doctor --probe-pad`, would be told a working machine is broken — or naming a
    // version it never read.
    let stub = Stub::start(r#"{"tag_name": "v9.9.9"}"#);
    let scratch = Scratch::new("newer");
    let output = scratch.doctor(&stub.endpoint());

    let line = version_line(&output);
    assert!(
        line.starts_with("[WARN] versión:"),
        "a published update is a warning: {line}"
    );
    assert!(
        line.contains("9.9.9"),
        "the line names the published version: {line}"
    );
    assert!(
        line.contains(env!("CARGO_PKG_VERSION")),
        "the line names the version this binary is: {line}"
    );
    assert!(
        !String::from_utf8_lossy(&output.stdout).contains("[FAIL] versión"),
        "no reason to make doctor fail: {}",
        String::from_utf8_lossy(&output.stdout)
    );
}

#[test]
fn an_offline_machine_reads_a_warning_and_nothing_goes_red() {
    // Red environment: an air-gapped machine, or one whose proxy eats the request,
    // seeing a red line or a non-zero exit *because of this check*. Nothing about such
    // a machine is broken, and the report it copies has to say so.
    let scratch = Scratch::new("offline");
    let output = scratch.doctor(CLOSED);

    let line = version_line(&output);
    assert!(
        line.starts_with("[WARN] versión:"),
        "being offline is never a failure: {line}"
    );
    assert!(
        line.contains("no se pudo comprobar"),
        "the line says what happened: {line}"
    );
    assert!(
        line.contains("sin conexión"),
        "the line says being offline costs nothing: {line}"
    );
    assert!(
        !scratch.join("cache/mando/latest-release").exists(),
        "a failure is never cached"
    );
}

#[test]
fn the_answer_is_kept_so_the_next_run_does_not_ask_again() {
    // Red environment: a check that asks GitHub at every login. The second run must
    // answer from the cache — the stub counts its connections — because a program
    // that starts at login cannot spend the same question twice.
    let stub = Stub::start(r#"{"tag_name": "v9.9.9"}"#);
    let scratch = Scratch::new("cached");

    let first = scratch.doctor(&stub.endpoint());
    assert!(
        version_line(&first).contains("9.9.9"),
        "the first run reads the stub: {}",
        String::from_utf8_lossy(&first.stdout)
    );
    assert_eq!(stub.hits(), 1, "one question, one answer");

    let second = scratch.doctor("http://127.0.0.1:1/unreachable");
    assert!(
        version_line(&second).contains("9.9.9"),
        "the second run answers from the cache, not from the network: {}",
        String::from_utf8_lossy(&second.stdout)
    );
    assert_eq!(stub.hits(), 1, "the cache is what answered the second run");
    assert!(
        Path::new(&scratch.join("cache/mando/latest-release")).is_file(),
        "the answer is a file a user can delete, under the cache directory"
    );
}
