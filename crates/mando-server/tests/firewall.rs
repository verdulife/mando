//! `GET /api/firewall`: the port Mando serves on and what a firewall does with it.
//!
//! The route answers what `mando doctor` reports, for the panel, and the two must
//! agree: the answer comes from the same probe. Each test states, in its own
//! comment, the environment that turns it red.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use mando_server::firewall::{self, Answer, Machine};
use mando_server::{AppState, firewall::PortAccess};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use tower::ServiceExt;

/// A machine whose programs answer what a test wrote, and which records every
/// call it receives.
#[derive(Debug, Default)]
struct Scripted {
    installed: Vec<String>,
    answers: BTreeMap<&'static str, Answer>,
    calls: Mutex<Vec<String>>,
}

impl Scripted {
    fn with(mut self, call: &'static str, answer: Answer) -> Self {
        let program = call.split_whitespace().next().expect("a program name");
        if !self.installed.iter().any(|known| known == program) {
            self.installed.push(program.to_owned());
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
        self.installed.iter().any(|known| known == program)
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

/// A `ufw` that filters and does not allow 7355.
fn blocked_ufw() -> Scripted {
    Scripted::default().with(
        "ufw status",
        Answer::succeeded("Status: active\n\nTo   Action   From\n22/tcp   ALLOW   Anywhere\n"),
    )
}

/// The body of `/api/firewall` for a server holding `machine`.
async fn report(machine: Arc<Scripted>) -> Value {
    let app = mando_server::router(
        AppState::new("test", 7355).with_firewall_machine(machine as Arc<dyn Machine>),
    );
    let request = Request::builder()
        .uri("/api/firewall")
        .body(Body::empty())
        .unwrap();
    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn the_route_carries_the_port_and_the_three_states_a_machine_can_be_in() {
    // Red environment: hardcode a state, drop the port, or answer only one of the
    // three — the panel would then show a section that is right on one machine and
    // lies on the next two.
    let blocked = report(Arc::new(blocked_ufw())).await;
    assert_eq!(
        blocked,
        json!({
            "port": 7355,
            "state": "blocked",
            "firewall": "ufw",
            "command": "sudo ufw allow 7355/tcp",
        }),
        "a filtered port must arrive with the command that opens it"
    );

    let allowed = report(Arc::new(blocked_ufw().with(
        "ufw status",
        Answer::succeeded("Status: active\n\nTo   Action   From\n7355/tcp   ALLOW   Anywhere\n"),
    )))
    .await;
    assert_eq!(allowed["state"], "allowed");
    assert_eq!(allowed["port"], 7355);
    assert_eq!(allowed["firewall"], "ufw");
    assert!(
        allowed["command"].is_null(),
        "nothing needs running on a machine that already allows the port"
    );

    // No firewall at all: the state says so, and the panel must not claim the port
    // was opened by anything.
    let none = report(Arc::new(Scripted::default())).await;
    assert_eq!(none["state"], "none");
    assert_eq!(none["port"], 7355);
    assert!(none["firewall"].is_null(), "{none}");
    assert!(none["command"].is_null(), "{none}");
}

#[tokio::test]
async fn the_route_answers_the_state_the_probe_reports() {
    // Red if the route and the doctor ever ask different questions: this compares
    // the served body with the probe over the very same machine, so a second
    // implementation inside the handler fails here.
    let machine = Arc::new(blocked_ufw());
    let body = report(Arc::clone(&machine)).await;
    let expected = firewall::probe(machine.as_ref(), 7355);
    assert_eq!(
        expected,
        PortAccess::Blocked {
            firewall: firewall::Firewall::Ufw
        }
    );
    assert_eq!(body["state"], expected.state());
    assert_eq!(
        body["command"].as_str(),
        expected.command(7355).as_deref(),
        "the command the panel copies is the probe's own"
    );
}

#[tokio::test]
async fn the_panel_path_only_ever_runs_a_read_only_query() {
    // Red environment: make the handler (or the probe) open the port itself: this
    // records every program and argument the panel's request caused, and refuses
    // any escalation or any argument that is not a query. A web page that can run a
    // root command is the one thing this product must not have.
    let machine = Arc::new(blocked_ufw());
    let body = report(Arc::clone(&machine)).await;
    assert_eq!(body["state"], "blocked");

    let calls = machine.calls();
    assert_eq!(
        calls,
        vec!["ufw status".to_owned()],
        "the panel's request asks for the status and for nothing else"
    );
    for call in &calls {
        for forbidden in ["sudo", "pkexec", "allow", "deny", "delete", "reload"] {
            assert!(
                !call.contains(forbidden),
                "«{call}» runs `{forbidden}` from the panel path"
            );
        }
    }
}
