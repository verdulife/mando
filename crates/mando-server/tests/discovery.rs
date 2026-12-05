//! Discovery contract: `mando.local` is published through the system Avahi
//! daemon over D-Bus, never by opening the mDNS port ourselves (ADR 0003).
//!
//! Every test below states the environment that turns it red.

use std::net::Ipv4Addr;
use std::sync::Mutex;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use mando_server::discovery::{Announcement, Avahi, Error, Publication, Publisher, Reply, publish};
use mando_server::{AppState, router_with_discovery};
use serde_json::Value;
use tower::ServiceExt;

const MAX_BODY: usize = 64 * 1024;

/// What the fake publisher reports.
#[derive(Debug, Clone, Copy)]
enum Outcome {
    Published,
    Failed,
}

/// A publisher that answers with a fixed outcome, so the router can be driven
/// through both the success and the failure path without a bus.
struct Fake {
    outcome: Outcome,
}

impl Publisher for Fake {
    fn publish<'a>(&'a self, _announcement: &'a Announcement) -> Reply<'a> {
        Box::pin(async move {
            match self.outcome {
                Outcome::Published => Ok(Publication::nothing()),
                Outcome::Failed => Err(Error::NotRunning),
            }
        })
    }
}

/// A publisher that records what it was asked to announce.
#[derive(Default)]
struct Recorder {
    announced: Mutex<Option<Announcement>>,
}

impl Publisher for Recorder {
    fn publish<'a>(&'a self, announcement: &'a Announcement) -> Reply<'a> {
        let recorded = announcement.clone();
        Box::pin(async move {
            self.announced
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .replace(recorded);
            Ok(Publication::nothing())
        })
    }
}

impl Recorder {
    fn announced(&self) -> Option<Announcement> {
        self.announced
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

async fn status_with(publisher: &dyn Publisher) -> Value {
    let app = AppState::new("9.9.9", 7355).with_local_ip("192.168.1.42");
    let (router, _shared, _publication) = router_with_discovery(app, publisher).await;
    let response = router
        .oneshot(
            Request::builder()
                .uri("/api/status")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), MAX_BODY)
        .await
        .unwrap();
    serde_json::from_slice(&body).unwrap()
}

#[test]
fn an_announcement_formats_the_hostname_and_the_endpoint_for_any_port() {
    // Red if the endpoint forgets the port (the panel would show a URL without
    // one), or if the host name drifts to something a phone cannot resolve, such
    // as the impossible `mando.localhost` of RFC 6761.
    let first = Announcement::new("192.168.1.42".parse().unwrap(), 7355);
    let second = Announcement::new("192.168.1.42".parse().unwrap(), 7399);

    assert_eq!(first.hostname(), "mando.local");
    assert_eq!(first.endpoint(), "mando.local:7355");
    assert_eq!(second.endpoint(), "mando.local:7399");

    // The rest of the record is what Avahi is asked to publish.
    assert_eq!(first.instance(), "mando");
    assert_eq!(first.service_type(), "_http._tcp");
}

#[tokio::test]
async fn a_published_announcement_reaches_api_status() {
    // Red in any checkout where the router ignores the publisher, or reports the
    // published name without the port: the admin panel reads `mdns` to offer
    // `mando.local` beside the primary IP link.
    let json = status_with(&Fake {
        outcome: Outcome::Published,
    })
    .await;

    assert_eq!(json["mdns"], "mando.local:7355");
    assert_eq!(json["localIp"], "192.168.1.42");
}

#[tokio::test]
async fn the_announcement_carries_the_interface_that_holds_the_ip() {
    // Red if the wiring drops the interface name, leaving `interface: None`: the
    // publisher would then announce on every interface, which is what put the
    // record on `lo` and `tailscale0` in the T6 live run.
    let recorder = Recorder::default();
    let app = AppState::new("9.9.9", 7355)
        .with_local_ip("192.168.1.42")
        .with_local_interface("eno1");
    let (router, _shared, _publication) = router_with_discovery(app, &recorder).await;

    let announced = recorder.announced().expect("the router publishes once");
    assert_eq!(announced.interface.as_deref(), Some("eno1"));
    assert_eq!(
        announced.address,
        "192.168.1.42".parse::<Ipv4Addr>().unwrap()
    );
    assert_eq!(announced.endpoint(), "mando.local:7355");

    // The interface never reaches the payload: `/api/status` keeps its shape.
    let response = router
        .oneshot(
            Request::builder()
                .uri("/api/status")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let body = axum::body::to_bytes(response.into_body(), MAX_BODY)
        .await
        .unwrap();
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["mdns"], "mando.local:7355");
    let mut keys: Vec<&str> = json
        .as_object()
        .expect("a status object")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "activeControllers",
            "gamepadClient",
            "localIp",
            "mdns",
            "port",
            "protocol",
            "status",
            "time",
            "version",
        ],
    );
}

#[tokio::test]
async fn a_failed_publication_leaves_mdns_null_and_the_server_answering() {
    // Red if a discovery failure ever becomes fatal, or if `mdns` is filled in
    // even though nothing was published: the phone would get a name that does
    // not resolve.
    let json = status_with(&Fake {
        outcome: Outcome::Failed,
    })
    .await;

    assert!(json["mdns"].is_null());
    assert_eq!(json["status"], "ok");
    assert_eq!(json["port"], 7355);
}

#[tokio::test]
async fn loopback_is_never_published() {
    // Red if the loopback guard disappears: a phone that resolves `mando.local`
    // to `127.0.0.1` reaches itself, not this machine.
    let publisher = Fake {
        outcome: Outcome::Published,
    };
    let loopback = Announcement::new("127.0.0.1".parse().unwrap(), 7355);
    let error = publish(&publisher, &loopback)
        .await
        .expect_err("loopback cannot be published");

    assert!(matches!(error, Error::Loopback), "{error}");
}

#[tokio::test]
async fn an_unreachable_bus_fails_fast_instead_of_hanging() {
    // This is the same code path `DBUS_SYSTEM_BUS_ADDRESS` takes, pointed at a
    // socket that cannot exist. Red on a machine where the D-Bus client retries
    // or blocks (the timeout fires), or where a missing socket panics instead of
    // returning an error.
    let publisher = Avahi::at("unix:path=/nonexistent/does-not-exist");
    let announcement = Announcement::new("192.168.1.42".parse().unwrap(), 7355);

    let result =
        tokio::time::timeout(Duration::from_secs(5), publish(&publisher, &announcement)).await;

    let error = result
        .expect("connecting to a nonexistent bus must not hang")
        .expect_err("a nonexistent bus cannot publish");
    assert!(matches!(error, Error::SystemBus { .. }), "{error}");
}

#[test]
fn discovery_never_opens_a_listening_socket() {
    // Source-level check, on purpose: the property is "this module contains no
    // socket of its own", which a runtime assertion cannot observe on a machine
    // where Avahi is absent anyway. Red if anyone reintroduces a self-hosted
    // responder (an mDNS library, a bound `UdpSocket`, or the mDNS port), which
    // is exactly the collision with `avahi-daemon` that ADR 0003 forbids.
    //
    // zbus opens a unix socket to the bus; that is a client connection, not a
    // listening port, and the forbidden tokens below are all networking APIs.
    const SOURCE: &str = include_str!("../src/discovery.rs");
    const MANIFEST: &str = include_str!("../Cargo.toml");
    for forbidden in [
        "UdpSocket",
        "TcpListener",
        "TcpStream",
        "SocketAddr",
        ".bind(",
        "join_multicast",
        "5353",
    ] {
        assert!(
            !SOURCE.contains(forbidden),
            "discovery.rs must not contain `{forbidden}`; \
             mando publishes through the system Avahi daemon only",
        );
    }

    // The address record must not claim the reverse (PTR) record: the daemon
    // already points it at the machine's real host name, and asking for it makes
    // Avahi answer `CollisionError`, which is how the live run found this. The
    // check is source-level because the collision is only observable on a machine
    // where that address is local, which CI is not.
    let add_address = SOURCE
        .split("\"AddAddress\"")
        .nth(1)
        .expect("the address record is added");
    let address_call = add_address
        .split("\"AddService\"")
        .next()
        .expect("a call comes before the service");
    assert!(
        address_call.contains("FLAGS_NO_REVERSE"),
        "AddAddress must publish without a reverse record",
    );

    // No mDNS crate sneaked into the manifest either.
    for forbidden in ["mdns", "socket2", "async-io"] {
        assert!(
            !MANIFEST.contains(forbidden),
            "mando-server must not depend on `{forbidden}`",
        );
    }
}

#[test]
fn the_resolved_interface_index_reaches_both_dbus_records() {
    // Source-level, like the socket check above. The property is "both records
    // name the interface the LAN address lives on", which no assertion can
    // observe without a daemon. It catches two regressions: either call going
    // back to `IF_UNSPEC` (that is what advertised the service on `lo` and
    // `tailscale0` in the T6 live run), and the fallback ceasing to be
    // `IF_UNSPEC` (an unknown interface name would then make Avahi reject the
    // group, and discovery would vanish instead of degrading to every
    // interface).
    const SOURCE: &str = include_str!("../src/discovery.rs");

    let add_address = slice_between(SOURCE, "\"AddAddress\"", "\"AddService\"");
    let add_service = slice_between(SOURCE, "\"AddService\"", "\"Commit\"");
    for (record, body) in [("AddAddress", add_address), ("AddService", add_service)] {
        assert!(
            body.contains("interface_index"),
            "{record} must publish on the interface resolved from the LAN address",
        );
        assert!(
            !body.contains("IF_UNSPEC"),
            "{record} must not fall back to every interface when the lookup worked",
        );
    }

    assert!(
        SOURCE.contains("unwrap_or(IF_UNSPEC)"),
        "a failed interface lookup must degrade to every interface, not to an error",
    );
}

/// Text between the first `start` and the next `end`.
fn slice_between<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
    source
        .split(start)
        .nth(1)
        .unwrap_or_default()
        .split(end)
        .next()
        .unwrap_or_default()
}
