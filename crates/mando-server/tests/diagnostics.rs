//! `GET /api/diagnostics`: the panel's view of the checks `mando doctor` prints.
//!
//! The promise these tests hold is not "the route answers something" but "it
//! answers what the terminal answers": the same facts produce the same checks, in
//! the same words, through both renderers, and nothing on this path can change the
//! machine. Each test states, in its own comment, the environment that turns it red.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use mando_server::diagnostics::{self, Facts, PortProbe, PortState, Source, UINPUT_DEVICE};
use mando_server::firewall::{Answer, Machine, PortAccess};
use mando_server::{AppState, Shared};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tower::ServiceExt;

/// The port a test server serves on. The route reports the server's own port, and a
/// stated machine ignores the bind either way.
const PORT: u16 = 7411;

/// How long the route may take to answer one request.
const TIMEOUT: Duration = Duration::from_secs(15);

/// A machine whose firewall programs answer what a test wrote, and which records
/// every call it receives.
#[derive(Debug, Default)]
struct Scripted {
    installed: Vec<&'static str>,
    answers: BTreeMap<&'static str, Answer>,
    calls: Mutex<Vec<String>>,
}

impl Scripted {
    fn with(mut self, call: &'static str, answer: Answer) -> Self {
        let program = call.split_whitespace().next().expect("a program name");
        if !self.installed.contains(&program) {
            self.installed.push(program);
        }
        self.answers.insert(call, answer);
        self
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().expect("the call log").clone()
    }
}

impl Machine for Scripted {
    fn has(&self, program: &str) -> bool {
        self.installed.contains(&program)
    }

    fn run(&self, program: &str, args: &[&str]) -> Answer {
        let call = format!("{program} {}", args.join(" "));
        let call = call.trim_end().to_owned();
        self.calls.lock().expect("the call log").push(call.clone());
        self.answers
            .get(call.as_str())
            .cloned()
            .unwrap_or_else(|| Answer::failed(format!("no se encontró «{call}»")))
    }

    fn read(&self, _path: &str) -> Option<String> {
        None
    }
}

/// A source that answers facts a test states instead of reading this machine.
#[derive(Debug)]
struct Stated {
    facts: Mutex<Facts>,
}

impl Stated {
    fn new(facts: Facts) -> Self {
        Self {
            facts: Mutex::new(facts),
        }
    }
}

impl Source for Stated {
    fn observe(&self, _probe: PortProbe) -> Facts {
        self.facts.lock().expect("the stated facts").clone()
    }
}

/// The facts of a machine that can run Mando, with the server holding the port.
fn healthy() -> Facts {
    Facts {
        port: PORT,
        port_state: PortState::Served,
        module_loaded: true,
        device_present: true,
        device_refused: None,
        discovery: Ok(()),
        firewall: PortAccess::NoFirewall,
        autostart: None,
    }
}

/// A router over a stated source, and its shared state.
fn router(source: Arc<dyn Source>) -> (axum::Router, Shared) {
    mando_server::router_with_state(AppState::new("test", PORT).with_diagnostics_source(source))
}

/// One `GET /api/diagnostics`, waiting for a finished report.
///
/// The route never makes a request wait for the checks: the first call starts the
/// run and answers `running`, and this asks again until the answer is `ready`, which
/// is exactly what the panel does.
async fn diagnose(app: &axum::Router) -> Value {
    let deadline = std::time::Instant::now() + TIMEOUT;
    loop {
        let request = Request::builder()
            .uri("/api/diagnostics")
            .body(Body::empty())
            .unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(response.into_body(), 64 * 1024)
            .await
            .unwrap();
        let body: Value = serde_json::from_slice(&bytes).unwrap();
        if body["state"] == "ready" {
            return body;
        }
        assert_eq!(
            body["state"], "running",
            "the route answers running or ready and nothing else: {body}"
        );
        assert!(
            std::time::Instant::now() < deadline,
            "the checks never finished: {body}"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn the_route_answers_the_very_checks_the_terminal_prints() {
    // Red environment: a second verdict behind the panel's route, or a route that
    // builds its own JSON — the two would drift the first time a sentence changed,
    // and the report a user pastes would disagree with the one `doctor` printed.
    let facts = healthy();
    let (app, _shared) = router(Arc::new(Stated::new(facts.clone())));
    let body = diagnose(&app).await;

    assert_eq!(body["port"], PORT);
    let checks = diagnostics::report(&facts);
    assert_eq!(
        body["checks"],
        serde_json::to_value(&checks).expect("the checks serialize"),
        "the route serves the shared verdicts, not a copy of them"
    );
    assert_eq!(
        body["text"].as_str(),
        Some(diagnostics::render_text(&checks).as_str()),
        "the text the panel copies is the text the terminal prints"
    );
    assert_eq!(
        body["checks"][0]["outcome"], "ok",
        "the outcome travels as a word the panel can colour: {body}"
    );
    assert!(
        body["checks"][0]["detail"].as_str().is_some(),
        "every check carries its sentence: {body}"
    );
}

#[tokio::test]
async fn a_check_that_changes_reaches_the_panel_without_a_restart() {
    // Red environment: a report cached for the process lifetime. A user who installs
    // the udev rule and opens the panel would still read the old failure, which is
    // the one thing a diagnosis section cannot do.
    let healthy = healthy();
    let mut broken = healthy.clone();
    broken.module_loaded = false;
    broken.device_present = false;
    broken.device_refused = Some("Permission denied (os error 13)".into());
    let stated = Arc::new(Stated::new(healthy));
    let (app, _shared) = router(Arc::clone(&stated) as Arc<dyn Source>);

    let before = diagnose(&app).await;
    assert_eq!(before["checks"][0]["outcome"], "ok", "{before}");

    *stated.facts.lock().unwrap() = broken;
    // The freshness window that keeps the panel's poll from starting a run per poll
    // is five seconds; a reopened modal is what this waits out.
    tokio::time::sleep(Duration::from_millis(5100)).await;

    let after = diagnose(&app).await;
    assert_eq!(after["checks"][0]["outcome"], "fail", "{after}");
    assert_eq!(
        after["text"]
            .as_str()
            .map(|text| text.ends_with(diagnostics::BLOCKING)),
        Some(true),
        "a blocking report says so in the text it copies: {after}"
    );
}

#[tokio::test]
async fn the_panel_path_asks_read_only_questions_and_never_escalates() {
    // Red environment: make the panel's checks open the port, install the udev rule or
    // run a fix. This drives the *real* observation — the same probe the terminal
    // runs — over a machine whose firewall records every call, and refuses any call
    // that is not a query, any escalation, and any program beyond the two the probe
    // is allowed to ask.
    let machine = Arc::new(Scripted::default().with(
        "ufw status",
        Answer::succeeded("Status: active\n\nTo   Action   From\n22/tcp   ALLOW   Anywhere\n"),
    ));
    let source: Arc<dyn Source> = Arc::new(diagnostics::Host::new(
        Arc::clone(&machine) as Arc<dyn Machine>
    ));
    let (app, _shared) = router(source);
    let body = diagnose(&app).await;

    assert_eq!(body["state"], "ready", "{body}");
    assert_eq!(
        body["checks"].as_array().map(Vec::len),
        Some(7),
        "the panel shows every check the terminal prints: {body}"
    );
    // The port check is about the server's own port, so no test ever binds it.
    assert_eq!(body["checks"][4]["detail"], "7411 en uso por este servidor");
    assert_eq!(body["checks"][5]["outcome"], "fail", "{body}");

    let calls = machine.calls();
    for call in &calls {
        assert!(
            call == "ufw status",
            "the panel's diagnosis runs no other program: «{call}»"
        );
        for forbidden in ["sudo", "pkexec", "allow", "deny", "delete", "reload"] {
            assert!(
                !call.contains(forbidden),
                "«{call}» runs `{forbidden}` from the panel path"
            );
        }
    }
}

#[test]
fn the_checks_module_cannot_start_a_process() {
    // Red environment: move `udev::fix` or `firewall::fix` into the shared module so the
    // panel can call it. The two fixes belong to a terminal, and the cheapest proof is
    // that the module they would have to reach through owns no way to run a program at
    // all: the only programs the panel's diagnosis asks for are the read-only queries
    // of `crate::firewall`, covered by the test above.
    // The test module at the end of the file is not part of it: it starts processes to
    // name a scratch directory, and it never reaches a running server.
    let source = include_str!("../src/diagnostics.rs");
    let production = source
        .split("#[cfg(test)]")
        .next()
        .expect("the file has a production part");
    for forbidden in [
        "std::process",
        "Command::new",
        "pkexec",
        "std::fs::write",
        "remove_file",
        "remove_dir",
    ] {
        assert!(
            !production.contains(forbidden),
            "the checks are read-only: «{forbidden}» cannot live in diagnostics.rs"
        );
    }
    assert!(
        !UINPUT_DEVICE.is_empty(),
        "the device node is one constant for the whole program"
    );
}

#[tokio::test]
async fn the_route_is_read_and_nothing_else() {
    // Red environment: accept a write on the diagnosis route — a page that can POST
    // the checks is a page one step away from POSTing a fix.
    let (app, _shared) = router(Arc::new(Stated::new(healthy())));
    for method in ["POST", "PUT", "DELETE", "PATCH"] {
        let request = Request::builder()
            .method(method)
            .uri("/api/diagnostics")
            .body(Body::empty())
            .unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(
            response.status(),
            StatusCode::METHOD_NOT_ALLOWED,
            "{method} /api/diagnostics must not exist"
        );
    }
}
