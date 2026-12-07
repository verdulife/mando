//! The published-version probe: the one check that leaves this machine.
//!
//! Everything here runs against a loopback stub or a loopback stall, so the suite
//! never asks GitHub. What is exercised is the real program invocation and the real
//! cache: the two things that break when this check is written carelessly.
//!
//! The clients the product uses are `curl` and `wget`, and a machine without either
//! is a machine whose `doctor` says "no se pudo comprobar" — which is why these tests
//! say so and stop instead of passing silently.

use mando_server::update::{
    CACHE_FILE, LatestRelease, RELEASE_REPOSITORY, ReleaseProbe, default_endpoint, numbers,
};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// What a loopback stub does with the connection it accepts.
#[derive(Debug, Clone, Copy)]
enum Behaviour {
    /// Answer this body with `200 OK`, as the release API would.
    Answer(&'static str),
    /// Read the request and never answer, which is what a proxy that eats the
    /// request looks like from here.
    Stall,
}

/// A stub on loopback, answering until it is dropped.
#[derive(Debug)]
struct Stub {
    port: u16,
    running: Arc<AtomicBool>,
    held: Arc<Mutex<Vec<TcpStream>>>,
    thread: Option<JoinHandle<()>>,
}

impl Stub {
    fn start(behaviour: Behaviour) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a loopback port");
        listener
            .set_nonblocking(true)
            .expect("a non-blocking listener");
        let port = listener.local_addr().expect("the bound address").port();
        let running = Arc::new(AtomicBool::new(true));
        let held = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::clone(&running);
        let holding = Arc::clone(&held);
        let thread = std::thread::spawn(move || {
            while stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _peer)) => {
                        let mut request = [0_u8; 1024];
                        let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
                        let _ = stream.read(&mut request);
                        match behaviour {
                            Behaviour::Stall => {
                                // Hold the socket open with nothing to say: this is
                                // the case the deadline exists for.
                                holding.lock().expect("the held sockets").push(stream);
                            }
                            Behaviour::Answer(body) => {
                                let response = format!(
                                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\
                                     Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                                    body.len()
                                );
                                let _ = stream.write_all(response.as_bytes());
                                let _ = stream.flush();
                            }
                        }
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(5)),
                }
            }
        });
        Self {
            port,
            running,
            held,
            thread: Some(thread),
        }
    }

    fn endpoint(&self) -> String {
        format!("http://127.0.0.1:{}/releases/latest", self.port)
    }
}

impl Drop for Stub {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        self.held.lock().expect("the held sockets").clear();
    }
}

/// A scratch directory outside the worktree, removed when the test ends.
struct Scratch {
    path: PathBuf,
}

impl Scratch {
    fn new(label: &str) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let unique = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "mando-update-check-{label}-{}-{unique}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).expect("create the scratch directory");
        Self { path }
    }

    fn cache(&self) -> PathBuf {
        self.path.join("cache").join("mando").join(CACHE_FILE)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// Fails loudly on a machine with neither client instead of passing without a check.
fn a_client_exists() {
    let curl = std::process::Command::new("curl")
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success());
    let wget = std::process::Command::new("wget")
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success());
    assert!(
        curl || wget,
        "the published-version check reads its answer through «curl» or «wget»: install \
         one of them to run this test"
    );
}

/// The prose of `install.sh`, so the repository can be compared with it.
fn installer() -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../install.sh")
            .as_path(),
    )
    .expect("install.sh at the repository root")
}

#[test]
fn the_check_watches_the_repository_the_installer_downloads() {
    // Red environment: a fork, or a renamed repository, leaving the check watching a
    // project the installer does not download from. The user would be told about a
    // release `install.sh` cannot fetch, which is worse than being told nothing —
    // and the same promise `crates/mando-app/tests/release.rs` makes about the
    // workflow and the installer.
    let script = installer();
    let line = script
        .lines()
        .find(|line| line.contains("UPSTREAM_REPOSITORY="))
        .expect("install.sh names the repository it downloads from");
    assert!(
        line.contains(RELEASE_REPOSITORY),
        "the check and the installer must name the same repository: «{}» vs «{RELEASE_REPOSITORY}»",
        line.trim()
    );
    assert!(
        default_endpoint().contains(RELEASE_REPOSITORY),
        "the endpoint is built from that one constant: {}",
        default_endpoint()
    );
}

#[test]
fn a_published_answer_is_read_through_the_real_client_and_kept() {
    // Red environment: a probe that cannot read the API's answer, or one that reads it
    // and forgets it. The second half is what makes `doctor` affordable at login.
    a_client_exists();
    let stub = Stub::start(Behaviour::Answer(r#"{"tag_name": "v0.9.9"}"#));
    let scratch = Scratch::new("published");
    let cache = scratch.cache();

    let probe = ReleaseProbe::at(stub.endpoint(), Some(cache.clone()));
    assert_eq!(probe.latest(), Ok("v0.9.9".to_owned()));
    assert_eq!(
        std::fs::read_to_string(&cache).expect("the answer is kept"),
        "v0.9.9\n"
    );

    // The second run answers from the cache: the stub is not asked again, and the
    // probe still knows the version the first run read.
    let again = ReleaseProbe::at("http://127.0.0.1:1/unreachable", Some(cache));
    assert_eq!(again.latest(), Ok("v0.9.9".to_owned()));
}

#[test]
fn a_malformed_answer_is_unknown_and_is_not_kept() {
    // Red environment: caching an answer nobody could read, or reporting a body that
    // is not a release as a version. An offline machine would then stay wrong — and
    // "wrong" here is a red line about a machine that is fine.
    a_client_exists();
    let stub = Stub::start(Behaviour::Answer("<html>captive portal</html>"));
    let scratch = Scratch::new("malformed");
    let cache = scratch.cache();

    let probe = ReleaseProbe::at(stub.endpoint(), Some(cache.clone()));
    let answer = probe.latest();
    assert!(
        answer.is_err(),
        "a captive portal is not a release: {answer:?}"
    );
    assert!(
        !cache.is_file(),
        "a failure is never kept: the next run must ask again"
    );
}

#[test]
fn a_stalled_endpoint_is_cut_off_at_the_deadline() {
    // Red environment: a probe with no deadline of its own. A proxy that accepts the
    // connection and never answers would hold `mando doctor` open for as long as the
    // client's own flag allows — and one client's flag is not the promise: the budget
    // is `doctor`'s, not curl's.
    a_client_exists();
    let stub = Stub::start(Behaviour::Stall);
    let scratch = Scratch::new("stalled");
    let budget = Duration::from_millis(200);

    let probe = ReleaseProbe::at(stub.endpoint(), Some(scratch.cache())).with_timeout(budget);
    let started = Instant::now();
    let answer = probe.latest();
    let elapsed = started.elapsed();

    assert!(answer.is_err(), "nothing can answer here: {answer:?}");
    assert!(
        elapsed < Duration::from_secs(2),
        "the check must give up inside its budget ({budget:?}), and it took {elapsed:?}"
    );
    assert!(
        answer
            .as_ref()
            .err()
            .is_some_and(|reason| reason.contains("no respondió")),
        "the reason names what happened: {answer:?}"
    );
}

#[test]
fn a_tag_is_compared_by_its_numbers_not_by_its_text() {
    // Red if versions are compared as strings: `0.10.0` would read as older than
    // `0.9.0`, and the check would tell a user on the newest release to update.
    assert!(numbers("0.10.0") > numbers("0.9.0"));
    assert_eq!(numbers("v0.2.0"), Some((0, 2, 0)));
}
