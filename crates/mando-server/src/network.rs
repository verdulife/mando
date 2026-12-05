//! Which LAN address a phone should be told to open at startup.
//!
//! A host usually has several IPv4 addresses: real wired and wireless ones plus
//! a pile of virtual interfaces from containers, VPNs and VM managers. The
//! selection is a pure function over the interface list, so it is exhaustively
//! testable without depending on the machine that runs the tests; only the
//! enumeration touches the operating system.

use if_addrs::IfAddr;
use std::net::Ipv4Addr;

/// Fallback address when no usable LAN interface exists.
pub const LOOPBACK: &str = "127.0.0.1";

/// One IPv4 address of one interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkEntry {
    /// Interface name, for example `enp3s0`.
    pub name: String,
    /// Dotted quad address of that interface.
    pub address: String,
}

/// Enumerates the non-internal IPv4 addresses of this host.
///
/// Loopback and link-local addresses are skipped, matching what the legacy Bun
/// server got from Node's `internal` flag.
#[must_use]
pub fn network_entries() -> Vec<NetworkEntry> {
    let Ok(interfaces) = if_addrs::get_if_addrs() else {
        return Vec::new();
    };
    interfaces
        .into_iter()
        .filter_map(|interface| match interface.addr {
            IfAddr::V4(address) => Some(NetworkEntry {
                name: interface.name,
                address: address.ip.to_string(),
            }),
            IfAddr::V6(_) => None,
        })
        .filter(is_lan_entry)
        .collect()
}

/// Whether the entry is an address a phone on the same network could reach.
fn is_lan_entry(entry: &NetworkEntry) -> bool {
    entry
        .address
        .parse::<Ipv4Addr>()
        .is_ok_and(|ip| !ip.is_loopback() && !ip.is_link_local())
}

/// The address a browser on the same network should use, or [`LOOPBACK`].
#[must_use]
pub fn local_ip() -> String {
    pick_best_ip(&network_entries())
}

/// The interface [`pick_best_ip`] would pick, name included, or [`None`] when
/// there is nothing to pick.
///
/// The name matters as much as the address: discovery announces `mando.local`
/// on the interface that carries it, so it has to be the same winner the panel
/// shows.
#[must_use]
pub fn pick_best_entry(entries: &[NetworkEntry]) -> Option<&NetworkEntry> {
    let real: Vec<&NetworkEntry> = entries
        .iter()
        .filter(|entry| !is_likely_virtual(&entry.name))
        .collect();
    let candidates = if real.is_empty() {
        entries.iter().collect()
    } else {
        real
    };

    if let Some(entry) = candidates
        .iter()
        .find(|entry| is_wired_or_wireless(&entry.name))
    {
        return Some(entry);
    }
    if let Some(entry) = candidates
        .iter()
        .find(|entry| is_private_ip(&entry.address))
    {
        return Some(entry);
    }
    candidates.first().copied()
}

/// Picks the most likely LAN address out of `entries`.
///
/// Virtual, VPN and container interfaces are dropped first (unless that would
/// leave nothing); then a wired or wireless interface wins, then a private
/// address, then the first candidate. The precedence lives in
/// [`pick_best_entry`]; this is the address-only view of it.
#[must_use]
pub fn pick_best_ip(entries: &[NetworkEntry]) -> String {
    pick_best_entry(entries).map_or_else(|| LOOPBACK.to_owned(), |entry| entry.address.clone())
}

/// Whether the interface name looks like a virtual, VPN or container one.
///
/// Same marker list as the legacy Bun server, plus the Linux tunnels, container
/// bridges and overlay networks it missed: `virbr` for the libvirt bridges, `wg`
/// for `WireGuard`, `tun`/`tap` for point-to-point tunnels, `veth` for container
/// pairs, `br-` for Docker's bridge ids, and `podman`, `cni`, `flannel` and
/// `cali` for the container network plugins.
///
/// A host whose VPN won this filter published an address the phone could not
/// reach, and with it the primary QR code, so the list errs on the side of
/// dropping a name it does not recognise as LAN.
fn is_likely_virtual(name: &str) -> bool {
    const MARKERS: [&str; 19] = [
        "virtual",
        "virbr",
        "vpn",
        "warp",
        "wsl",
        "hyper-v",
        "vmware",
        "virtualbox",
        "docker",
        "zerotier",
        "tailscale",
        "wg",
        "tun",
        "tap",
        "veth",
        "podman",
        "cni",
        "flannel",
        "cali",
    ];
    let name = name.to_lowercase();
    if is_docker_bridge(&name) {
        return true;
    }
    MARKERS.iter().any(|marker| name.contains(marker))
}

/// Whether `name` is a Docker bridge: the `br-` prefix plus exactly twelve hex
/// digits.
///
/// The shape is matched instead of the bare prefix because `br-lan` is what
/// `OpenWrt` and kindred distributions call the legitimate LAN bridge: dropping
/// it would remove the only routable address such a host has and send the
/// primary QR code to a VPN tunnel.
fn is_docker_bridge(name: &str) -> bool {
    name.strip_prefix("br-").is_some_and(|suffix| {
        suffix.len() == 12 && suffix.bytes().all(|byte| byte.is_ascii_hexdigit())
    })
}

/// Whether the interface name looks like a wired or wireless one.
///
/// The legacy Bun server anchored these prefixes with a word boundary, which no
/// real Linux name ever satisfies (`eth0`, `enp3s0` and `wlan0` continue with a
/// digit). Plain prefixes are used here, with `wl` added because that is what
/// modern Linux calls a wireless interface.
fn is_wired_or_wireless(name: &str) -> bool {
    const PREFIXES: [&str; 8] = [
        "wi-fi", "wifi", "wlan", "wireless", "ethernet", "eth", "en", "wl",
    ];
    let name = name.trim().to_lowercase();
    PREFIXES.iter().any(|prefix| name.starts_with(prefix))
}

/// Whether `address` is an RFC 1918 private address.
fn is_private_ip(address: &str) -> bool {
    let Ok(ip) = address.parse::<Ipv4Addr>() else {
        return false;
    };
    ip.is_private()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, address: &str) -> NetworkEntry {
        NetworkEntry {
            name: name.to_owned(),
            address: address.to_owned(),
        }
    }

    #[test]
    fn the_entry_pick_returns_nothing_without_interfaces() {
        // Red if the entry variant invents an entry for an empty list: the
        // loopback fallback is an address, not an interface, so there is nothing
        // to announce on.
        assert_eq!(pick_best_entry(&[]), None);
    }

    #[test]
    fn the_entry_pick_agrees_with_the_address_pick() {
        // Red if the two precedence ladders ever drift apart: the address the
        // admin panel shows and the interface the record is announced on must
        // belong to the same interface, or the phone gets a name pointing at an
        // address the announced interface cannot serve.
        let entries = [
            entry("tailscale0", "10.0.0.2"),
            entry("wg0", "10.8.0.2"),
            entry("docker0", "172.17.0.1"),
            entry("eno1", "192.168.1.42"),
        ];
        let address = pick_best_ip(&entries);
        let winner = pick_best_entry(&entries).expect("a candidate");

        assert_eq!(winner.address, address);
        assert_eq!(winner.name, "eno1");
    }

    #[test]
    fn the_winning_entry_keeps_its_interface_name() {
        // Red if the picked entry loses its name (or reports another interface's
        // address): announcing needs the name, not only the dotted quad.
        let entries = [entry("br0", "203.0.113.7"), entry("wlp2s0", "192.168.1.42")];
        let winner = pick_best_entry(&entries).expect("a candidate");
        assert_eq!(winner.name, "wlp2s0");
        assert_eq!(winner.address, "192.168.1.42");
    }

    #[test]
    fn no_interface_falls_back_to_loopback() {
        assert_eq!(pick_best_ip(&[]), "127.0.0.1");
    }

    #[test]
    fn a_single_interface_is_used_whatever_its_name() {
        assert_eq!(pick_best_ip(&[entry("br0", "203.0.113.7")]), "203.0.113.7");
    }

    #[test]
    fn wired_and_wireless_names_win_over_the_rest() {
        for name in [
            "eth0",
            "enp3s0",
            "eno1",
            "enx001122334455",
            "wlan0",
            "wlp2s0",
            "wifi0",
            "wi-fi0",
            "wireless0",
            "ethernet0",
            "ENP3S0",
        ] {
            let entries = [
                entry("br-1a2b3c", "10.0.0.9"),
                entry(name, "10.0.0.10"),
                entry("tap0", "10.0.0.11"),
            ];
            assert_eq!(pick_best_ip(&entries), "10.0.0.10", "{name}");
            assert!(is_wired_or_wireless(name), "{name}");
        }
    }

    #[test]
    fn non_wired_names_are_not_wired_or_wireless() {
        for name in ["br0", "tap0", "br-1a2b3c", "veth0", "tun0", "wwan0", "ppp0"] {
            assert!(!is_wired_or_wireless(name), "{name}");
        }
    }

    #[test]
    fn virtual_vpn_and_container_interfaces_are_dropped() {
        for name in [
            "virbr0",
            "virtualbox0",
            "vmware0",
            "docker0",
            "docker-br0",
            "wgvpn0",
            "vpn0",
            "warp0",
            "wsl0",
            "hyper-v0",
            "tailscale0",
            "zerotier-one",
            "VIRBR0",
        ] {
            assert!(is_likely_virtual(name), "{name}");
        }
    }

    #[test]
    fn linux_tunnels_bridges_and_container_networks_are_dropped() {
        // Red in any checkout whose marker list is the previous eleven names:
        // `is_likely_virtual` is a pure function, so restoring that list is the
        // only fixture this test needs, and `wg0` is the first case that fails.
        // Before those markers a host with a VPN published the tunnel address,
        // and with it the primary QR code, unreachable from the phone.
        for name in [
            "wg0",
            "tun0",
            "tap0",
            "veth1a2b3c",
            "br-1a2b3c4d5e6f",
            "podman0",
            "cni0",
            "flannel.1",
            "cali0123456789a",
        ] {
            assert!(is_likely_virtual(name), "{name}");
        }
    }

    #[test]
    fn a_legitimate_lan_bridge_is_never_dropped() {
        // Red if `br-` goes back to being a bare substring marker: `br-lan` is
        // the LAN bridge on OpenWrt and kindred systems, so that regression
        // discards the only routable address such a host has.
        for name in ["br0", "br-lan", "bridge0"] {
            assert!(!is_likely_virtual(name), "{name}");
        }
        // A real Docker bridge keeps being recognised by its shape.
        for name in ["br-1a2b3c4d5e6f", "br-02f4b9a7c1de"] {
            assert!(is_likely_virtual(name), "{name}");
        }
    }

    #[test]
    fn an_openwrt_lan_bridge_beats_a_vpn_tunnel() {
        // Red with a bare `br-` marker: `br-lan` is dropped, nothing is left as a
        // real interface, and the first private address becomes the tunnel one
        // (`10.8.0.2`), which the phone cannot reach.
        let entries = [entry("wg0", "10.8.0.2"), entry("br-lan", "192.168.1.42")];
        assert_eq!(pick_best_ip(&entries), "192.168.1.42");
    }

    #[test]
    fn a_vpn_tunnel_never_becomes_the_published_address() {
        // Red with the previous marker list: the LAN hangs off a plain bridge and
        // the VPN is listed first, so the first private address was the tunnel
        // one (`10.8.0.2`) and the phone could not reach the published address.
        let entries = [
            entry("wg0", "10.8.0.2"),
            entry("tun0", "10.9.0.2"),
            entry("br0", "192.168.1.42"),
        ];
        assert_eq!(pick_best_ip(&entries), "192.168.1.42");
    }

    #[test]
    fn a_virtual_interface_never_wins_when_a_real_one_exists() {
        let entries = [
            entry("tailscale0", "10.0.0.2"),
            entry("eth0", "192.168.1.42"),
        ];
        assert_eq!(pick_best_ip(&entries), "192.168.1.42");
    }

    #[test]
    fn private_addresses_win_over_public_ones() {
        let entries = [
            entry("br0", "203.0.113.7"),
            entry("br1", "10.1.2.3"),
            entry("br2", "192.168.0.5"),
            entry("br3", "172.20.0.5"),
        ];
        assert_eq!(pick_best_ip(&entries), "10.1.2.3");
    }

    #[test]
    fn public_addresses_fall_back_to_the_first_candidate() {
        let entries = [entry("br0", "203.0.113.7"), entry("br1", "198.51.100.9")];
        assert_eq!(pick_best_ip(&entries), "203.0.113.7");
    }

    #[test]
    fn virtual_only_machines_still_get_an_address() {
        // Dropping every candidate would leave nothing to show, so the filter
        // gives up and the private-address preference decides.
        let entries = [
            entry("tailscale0", "100.64.0.9"),
            entry("docker0", "172.17.0.1"),
        ];
        assert_eq!(pick_best_ip(&entries), "172.17.0.1");
    }

    #[test]
    fn private_ranges_are_rfc1918_only() {
        for address in ["10.0.0.1", "192.168.1.42", "172.16.0.1", "172.31.255.254"] {
            assert!(is_private_ip(address), "{address}");
        }
        for address in [
            "203.0.113.7",
            "172.15.0.1",
            "172.32.0.1",
            "100.64.0.9",
            "169.254.10.1",
            "192.169.1.1",
            "",
            "not-an-ip",
        ] {
            assert!(!is_private_ip(address), "{address}");
        }
    }

    #[test]
    fn enumeration_never_panics_and_returns_a_usable_address() {
        let entries = network_entries();
        let address = pick_best_ip(&entries);
        assert!(address.parse::<Ipv4Addr>().is_ok(), "{address}");
        for entry in &entries {
            let ip = entry
                .address
                .parse::<Ipv4Addr>()
                .expect("enumeration only reports IPv4 addresses");
            assert!(!ip.is_loopback() && !ip.is_link_local(), "{}", entry.name);
        }
        if entries.is_empty() {
            assert_eq!(address, LOOPBACK);
        } else {
            assert_eq!(address, pick_best_ip(&entries));
        }
    }

    #[test]
    fn loopback_and_link_local_are_not_usable_lan_addresses() {
        let entries = [
            entry("eth0", "192.168.1.42"),
            entry("lo", "127.0.0.1"),
            entry("eth1", "169.254.10.1"),
            entry("eth2", "not-an-ip"),
        ];
        let reachable: Vec<&str> = entries
            .iter()
            .filter(|entry| is_lan_entry(entry))
            .map(|entry| entry.address.as_str())
            .collect();
        assert_eq!(reachable, vec!["192.168.1.42"]);
    }
}
