//! Publishing `mando.local` through the system Avahi daemon over D-Bus.
//!
//! Mando never speaks multicast DNS itself: the desktop already runs a
//! responder, so this module asks that daemon to publish one host name and one
//! service (ADR 0003). Discovery is a convenience, so every failure here is
//! non-fatal: the caller keeps serving the IP address and the QR code.
//!
//! The publisher is a trait so the interesting paths — no bus, no daemon, no
//! permission, a name already taken — are reachable in tests without a bus.

use std::future::Future;
use std::net::Ipv4Addr;
use std::pin::Pin;

use tracing::{debug, warn};
use zbus::Connection;
use zbus::zvariant::OwnedObjectPath;

/// Service instance name published for this machine.
pub const INSTANCE: &str = "mando";

/// Service type published for the HTTP server.
pub const SERVICE_TYPE: &str = "_http._tcp";

/// Host name published for this machine.
pub const HOST_NAME: &str = "mando.local";

/// Bus name the `Avahi` daemon owns on the system bus.
const AVAHI_SERVICE: &str = "org.freedesktop.Avahi";

/// Interface of the object that groups records.
const ENTRY_GROUP_INTERFACE: &str = "org.freedesktop.Avahi.EntryGroup";

/// Value the `Avahi` interface argument takes to mean every interface.
const IF_UNSPEC: i32 = -1;

/// Value the `Avahi` protocol argument takes to mean IPv4.
const PROTO_INET: i32 = 0;

/// `Avahi` publishing flags: zero lets the daemon rename a clashing service
/// instead of refusing to publish it.
const FLAGS_NONE: u32 = 0;

/// `Avahi` publishing flag asking for no reverse (PTR) record.
///
/// The daemon already owns the reverse record of this address, pointing at the
/// machine's real host name; claiming it for `mando.local` is a name collision
/// and makes the whole group fail to publish.
const FLAGS_NO_REVERSE: u32 = 16;

/// `Avahi` server state meaning the daemon is up and publishing.
const SERVER_RUNNING: i32 = 2;

/// What gets published: the LAN address behind `mando.local`, the HTTP port and
/// the interface that carries them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Announcement {
    /// LAN address the host name resolves to.
    pub address: Ipv4Addr,
    /// Port the service points at.
    pub port: u16,
    /// Interface that owns [`Self::address`], or [`None`] when it is unknown and
    /// the daemon may announce on every interface.
    pub interface: Option<String>,
}

impl Announcement {
    /// Announces `address:port` under the names Mando always publishes.
    #[must_use]
    pub const fn new(address: Ipv4Addr, port: u16) -> Self {
        Self {
            address,
            port,
            interface: None,
        }
    }

    /// Announces on `interface` only.
    #[must_use]
    pub fn with_interface(mut self, interface: Option<&str>) -> Self {
        self.interface = interface.map(ToOwned::to_owned);
        self
    }

    /// Service instance name, always [`INSTANCE`].
    #[must_use]
    pub const fn instance(&self) -> &'static str {
        INSTANCE
    }

    /// Service type, always [`SERVICE_TYPE`].
    #[must_use]
    pub const fn service_type(&self) -> &'static str {
        SERVICE_TYPE
    }

    /// Host name a phone resolves, always [`HOST_NAME`].
    #[must_use]
    pub const fn hostname(&self) -> &'static str {
        HOST_NAME
    }

    /// `host:port` pair `/api/status` reports as `mdns`.
    #[must_use]
    pub fn endpoint(&self) -> String {
        format!("{HOST_NAME}:{}", self.port)
    }

    /// Whether the address can be published at all.
    ///
    /// A loopback address is never published: a phone that resolves the host
    /// name to `127.0.0.1` reaches itself, not this machine.
    #[must_use]
    pub fn is_publishable(&self) -> bool {
        !self.address.is_loopback() && !self.address.is_unspecified()
    }
}

/// Why discovery is not available.
///
/// Always a convenience failure: the server keeps serving the primary IP and QR
/// path without a published name.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// No system bus: the container, the session or the machine has no
    /// `org.freedesktop.Avahi` to talk to.
    #[error("no hay bus de sistema: {source}")]
    SystemBus {
        /// Underlying D-Bus error.
        #[source]
        source: zbus::Error,
    },
    /// The bus answered, but publishing failed: no daemon, no permission, or a
    /// name the daemon refused.
    #[error("Avahi rechazó la publicación en {step}: {source}")]
    Avahi {
        /// `Avahi` call that failed.
        step: &'static str,
        /// Underlying D-Bus error.
        #[source]
        source: zbus::Error,
    },
    /// The daemon is on the bus but not ready to publish.
    #[error("el servicio de Avahi no está en marcha")]
    NotRunning,
    /// The address selected for this machine cannot be published.
    #[error("la dirección de LAN es de loopback: mando.local apuntaría al propio móvil")]
    Loopback,
}

/// Boxed future, so [`Publisher`] stays object safe and the router can take a
/// `&dyn Publisher`.
pub type Reply<'a> = Pin<Box<dyn Future<Output = Result<Publication, Error>> + Send + 'a>>;

/// Publishes one announcement, or explains why it could not.
pub trait Publisher: Send + Sync {
    /// Publishes `announcement` and hands back what withdraws it again.
    fn publish<'a>(&'a self, announcement: &'a Announcement) -> Reply<'a>;
}

/// Handle to a published record.
///
/// Dropping it closes the connection the record was published on, which makes
/// the daemon withdraw it. Call [`Publication::release`] to withdraw it while
/// the process keeps running.
pub struct Publication {
    /// The live entry group, or `None` for a publication this process does not
    /// own.
    live: Option<Live>,
}

/// A record that is live on the daemon and can be withdrawn by this process.
struct Live {
    /// Bus connection the group lives on.
    connection: Connection,
    /// D-Bus path of the entry group.
    group: OwnedObjectPath,
}

impl Publication {
    /// A publication this process does not own, so there is nothing to withdraw.
    ///
    /// A test publisher, or an embedder that publishes through its own
    /// responder, reports success with this.
    #[must_use]
    pub const fn nothing() -> Self {
        Self { live: None }
    }

    /// Withdraws the record from the network.
    ///
    /// # Errors
    ///
    /// Returns the D-Bus error when the daemon cannot be reached or refuses to
    /// free the group.
    pub async fn release(self) -> Result<(), Error> {
        let Some(live) = self.live else {
            return Ok(());
        };
        call_entry_group(&live.connection, &live.group, "Free", &()).await
    }
}

impl std::fmt::Debug for Publication {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Publication")
            .field("live", &self.live.is_some())
            .finish()
    }
}

/// Publishes `announcement` through `publisher`, or explains why not.
///
/// # Errors
///
/// Returns [`Error::Loopback`] for an address that only points at the caller, or
/// whatever the publisher reports.
pub async fn publish(
    publisher: &dyn Publisher,
    announcement: &Announcement,
) -> Result<Publication, Error> {
    if !announcement.is_publishable() {
        return Err(Error::Loopback);
    }
    publisher.publish(announcement).await
}

/// Whether this machine can publish at all.
///
/// Creates an empty entry group and frees it again, which proves the bus
/// answers and the daemon lets this user publish, without announcing anything.
///
/// # Errors
///
/// Returns the D-Bus error that prevented the round trip, or
/// [`Error::NotRunning`] when the daemon is not ready.
pub async fn probe() -> Result<(), Error> {
    let connection = connect(None).await?;
    let server = ServerProxy::new(&connection)
        .await
        .map_err(|source| Error::Avahi {
            step: "Server",
            source,
        })?;
    if server.get_state().await.map_err(|source| Error::Avahi {
        step: "GetState",
        source,
    })? != SERVER_RUNNING
    {
        return Err(Error::NotRunning);
    }
    let group = server
        .entry_group_new()
        .await
        .map_err(|source| Error::Avahi {
            step: "EntryGroupNew",
            source,
        })?;
    call_entry_group(&connection, &group, "Free", &()).await
}

/// Which interface index the daemon should publish on.
///
/// `None` means "every interface", which is what an unusable lookup falls back
/// to so publication still succeeds: a record on the wrong interface is noise,
/// no record at all is a lost convenience.
fn choose_interface(lookup: Option<i32>) -> Option<i32> {
    lookup.filter(|index| *index >= 0)
}

/// Asks Avahi which index carries `name`, warning when it cannot say.
///
/// Avahi answers `No such device` for a name it does not know, which is the
/// moment to fall back to every interface instead of failing the whole group.
async fn resolve_interface(server: &ServerProxy<'_>, name: Option<&str>) -> i32 {
    let Some(name) = name else {
        return IF_UNSPEC;
    };

    let index = choose_interface(server.get_network_interface_index_by_name(name).await.ok());
    if index.is_none() {
        warn!(
            interface = name,
            "Avahi no conoce la interfaz; se publica mando.local en todas"
        );
    }
    index.unwrap_or(IF_UNSPEC)
}

/// The real publisher: Avahi on the system bus.
#[derive(Debug, Clone, Default)]
pub struct Avahi {
    /// Explicit bus address; `None` means the system bus that
    /// `DBUS_SYSTEM_BUS_ADDRESS` points at.
    address: Option<String>,
}

impl Avahi {
    /// Publisher for the system bus.
    #[must_use]
    pub const fn new() -> Self {
        Self { address: None }
    }

    /// Publisher pointed at an explicit D-Bus address.
    ///
    /// Used to prove the failure paths (an unreachable bus) without touching the
    /// process environment, and by containers that know their bus address.
    #[must_use]
    pub fn at(address: impl Into<String>) -> Self {
        Self {
            address: Some(address.into()),
        }
    }
}

impl Publisher for Avahi {
    fn publish<'a>(&'a self, announcement: &'a Announcement) -> Reply<'a> {
        Box::pin(publish_with_avahi(self.address.as_deref(), announcement))
    }
}

/// Publishes one host name and one service on a fresh entry group.
async fn publish_with_avahi(
    address: Option<&str>,
    announcement: &Announcement,
) -> Result<Publication, Error> {
    let connection = connect(address).await?;
    let server = ServerProxy::new(&connection)
        .await
        .map_err(|source| Error::Avahi {
            step: "Server",
            source,
        })?;
    if server.get_state().await.map_err(|source| Error::Avahi {
        step: "GetState",
        source,
    })? != SERVER_RUNNING
    {
        return Err(Error::NotRunning);
    }

    // Both records go on the interface that actually carries the address: the
    // daemon would otherwise advertise the HTTP service on loopback and on every
    // VPN interface too, which a phone can resolve by mistake.
    let interface_index = resolve_interface(&server, announcement.interface.as_deref()).await;

    let group = server
        .entry_group_new()
        .await
        .map_err(|source| Error::Avahi {
            step: "EntryGroupNew",
            source,
        })?;

    // Both records go into the same group: the address makes `mando.local`
    // resolve, the service makes it discoverable, and committing publishes the
    // pair atomically.
    let published = async {
        call_entry_group(
            &connection,
            &group,
            "AddAddress",
            &(
                interface_index,
                PROTO_INET,
                FLAGS_NO_REVERSE,
                HOST_NAME,
                announcement.address.to_string(),
            ),
        )
        .await?;
        let txt: Vec<Vec<u8>> = Vec::new();
        call_entry_group(
            &connection,
            &group,
            "AddService",
            &(
                interface_index,
                PROTO_INET,
                FLAGS_NONE,
                INSTANCE,
                SERVICE_TYPE,
                "",
                HOST_NAME,
                announcement.port,
                txt,
            ),
        )
        .await?;
        call_entry_group(&connection, &group, "Commit", &()).await
    }
    .await;

    match published {
        Ok(()) => {
            debug!(
                group = %group,
                endpoint = %announcement.endpoint(),
                "mando.local publicado"
            );
            Ok(Publication {
                live: Some(Live { connection, group }),
            })
        }
        Err(error) => {
            // Nothing was announced, so the group is dropped rather than left
            // behind half filled.
            let _ = call_entry_group(&connection, &group, "Free", &()).await;
            Err(error)
        }
    }
}

/// Connects to the system bus, or to `address` when one is given.
async fn connect(address: Option<&str>) -> Result<Connection, Error> {
    let builder = match address {
        Some(address) => zbus::connection::Builder::address(address),
        None => zbus::connection::Builder::system(),
    }
    .map_err(|source| Error::SystemBus { source })?;
    builder
        .build()
        .await
        .map_err(|source| Error::SystemBus { source })
}

/// Calls one method on the entry group at `group`.
///
/// The call is written out instead of generated from a proxy trait because
/// `AddService` takes nine arguments, and a proxy method of that shape is over
/// the argument limit the workspace lints enforce.
async fn call_entry_group(
    connection: &Connection,
    group: &OwnedObjectPath,
    member: &'static str,
    body: &(impl serde::Serialize + zbus::zvariant::DynamicType),
) -> Result<(), Error> {
    connection
        .call_method(
            Some(AVAHI_SERVICE),
            group.as_str(),
            Some(ENTRY_GROUP_INTERFACE),
            member,
            body,
        )
        .await
        .map(|_reply| ())
        .map_err(|source| Error::Avahi {
            step: member,
            source,
        })
}

/// The daemon itself: state and entry group creation.
#[zbus::proxy(
    interface = "org.freedesktop.Avahi.Server",
    default_service = "org.freedesktop.Avahi",
    default_path = "/"
)]
trait Server {
    /// Current daemon state, one of the `Avahi` server states.
    fn get_state(&self) -> zbus::Result<i32>;

    /// New, empty entry group waiting to be filled and committed.
    fn entry_group_new(&self) -> zbus::Result<OwnedObjectPath>;

    /// Index the daemon knows the interface `name` by.
    fn get_network_interface_index_by_name(&self, name: &str) -> zbus::Result<i32>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_known_interface_index_is_used_as_answered() {
        // Red if the resolved index is discarded or mangled: the record would go
        // back to every interface, which is the defect this task fixes.
        assert_eq!(choose_interface(Some(1)), Some(1));
        assert_eq!(choose_interface(Some(2)), Some(2));
        assert_eq!(choose_interface(Some(0)), Some(0));
    }

    #[test]
    fn an_unusable_lookup_degrades_to_every_interface() {
        // Red if a failed lookup or a negative index is passed through: Avahi
        // rejects the record and the whole group, so discovery would disappear
        // instead of degrading. `No such device` is what Avahi answers for a name
        // it does not know.
        assert_eq!(choose_interface(None), None);
        assert_eq!(choose_interface(Some(-1)), None);
    }
}
