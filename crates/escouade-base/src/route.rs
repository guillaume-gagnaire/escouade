//! The address this machine would send from toward another, asked of the system's routing without a socket bound
//! anywhere (ESC-77). Under Windows the Firewall asks « Autoriser l'accès » of a program bound outside the loopback, once
//! per path of program: the old way, a UDP socket bound on `0.0.0.0` then connected, asked it of every test binary.
//! Windows: `GetBestRoute2` of IP Helper, no socket at all. Elsewhere: a UDP socket connected without an explicit bind
//! (the system picks the source address; nothing is sent).

use std::net::{IpAddr, Ipv4Addr};

/// The address the system would send from toward `to`, or `None` without a route (no network). Nothing is sent, and
/// under Windows no socket is made.
pub fn source_toward(to: IpAddr) -> Option<IpAddr> {
    imp::source_toward(to)
}

/// The IPv4 gateway of the default route (the box), as the system's routing table says it, or `None` (no network, no
/// default route, a route without a gateway). ESC-91: NAT-PMP asks it, not a `.1` guessed from the machine's address
/// (a Freebox is at `.254`). Windows: the next hop of `GetBestRoute2` toward the Internet; Linux: `/proc/net/route`;
/// macOS: `route -n get default`.
pub fn default_gateway_v4() -> Option<Ipv4Addr> {
    imp::default_gateway_v4().filter(|g| !g.is_unspecified() && !g.is_loopback())
}

/// The gateway of the default route in `/proc/net/route` (Linux): the lowest metric among the routes to `0.0.0.0/0`
/// that have a gateway (flag `RTF_GATEWAY`). Its addresses are hexadecimal, in the host's (little-endian) order.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn proc_net_route_gateway(table: &str) -> Option<Ipv4Addr> {
    const RTF_GATEWAY: u32 = 0x2;
    table
        .lines()
        .skip(1)
        .filter_map(|line| {
            let f: Vec<&str> = line.split_whitespace().collect();
            let destination = u32::from_str_radix(f.get(1)?, 16).ok()?;
            let gateway = u32::from_str_radix(f.get(2)?, 16).ok()?;
            let flags = u32::from_str_radix(f.get(3)?, 16).ok()?;
            let metric: u32 = f.get(6)?.parse().ok()?;
            let mask = u32::from_str_radix(f.get(7)?, 16).ok()?;
            (destination == 0 && mask == 0 && flags & RTF_GATEWAY != 0 && gateway != 0)
                .then(|| (metric, Ipv4Addr::from(gateway.to_le_bytes())))
        })
        .min_by_key(|(metric, _)| *metric)
        .map(|(_, gateway)| gateway)
}

/// The gateway in what `route -n get default` prints (macOS): its line `gateway: 192.168.1.254`.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn route_get_gateway(out: &str) -> Option<Ipv4Addr> {
    out.lines()
        .filter_map(|line| line.trim().strip_prefix("gateway:"))
        .find_map(|g| g.trim().parse().ok())
}

#[cfg(windows)]
mod imp {
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
    use windows_sys::Win32::NetworkManagement::IpHelper::{GetBestRoute2, MIB_IPFORWARD_ROW2};
    use windows_sys::Win32::Networking::WinSock::{
        AF_INET, AF_INET6, IN6_ADDR, IN6_ADDR_0, IN_ADDR, IN_ADDR_0, SOCKADDR_IN, SOCKADDR_IN6,
        SOCKADDR_INET,
    };

    pub fn source_toward(to: IpAddr) -> Option<IpAddr> {
        let (_, source) = best_route(to)?;
        // SAFETY: the family says which member the system wrote; every member is plain bytes.
        unsafe {
            match source.si_family {
                AF_INET => Some(IpAddr::V4(Ipv4Addr::from(
                    source.Ipv4.sin_addr.S_un.S_addr.to_ne_bytes(),
                ))),
                AF_INET6 => Some(IpAddr::V6(Ipv6Addr::from(source.Ipv6.sin6_addr.u.Byte))),
                _ => None,
            }
        }
    }

    pub fn default_gateway_v4() -> Option<Ipv4Addr> {
        // TEST-NET-1: never reached, only routed; the route toward it is the default one.
        let (route, _) = best_route(IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1)))?;
        // SAFETY: the family says which member the system wrote; every member is plain bytes.
        unsafe {
            (route.NextHop.si_family == AF_INET)
                .then(|| Ipv4Addr::from(route.NextHop.Ipv4.sin_addr.S_un.S_addr.to_ne_bytes()))
        }
    }

    /// The route the system takes toward `to`, and the source address it would send from.
    fn best_route(to: IpAddr) -> Option<(MIB_IPFORWARD_ROW2, SOCKADDR_INET)> {
        let destination = match to {
            IpAddr::V4(v4) => SOCKADDR_INET {
                Ipv4: SOCKADDR_IN {
                    sin_family: AF_INET,
                    sin_addr: IN_ADDR {
                        S_un: IN_ADDR_0 {
                            S_addr: u32::from_ne_bytes(v4.octets()),
                        },
                    },
                    ..Default::default()
                },
            },
            IpAddr::V6(v6) => SOCKADDR_INET {
                Ipv6: SOCKADDR_IN6 {
                    sin6_family: AF_INET6,
                    sin6_addr: IN6_ADDR {
                        u: IN6_ADDR_0 { Byte: v6.octets() },
                    },
                    ..Default::default()
                },
            },
        };
        let mut route = MIB_IPFORWARD_ROW2::default();
        let mut source = SOCKADDR_INET::default();
        // SAFETY: every pointer is to a live value of the right type; no interface nor source is imposed (null, 0), and
        // the system fills `route` and `source`.
        let error = unsafe {
            GetBestRoute2(
                std::ptr::null(),
                0,
                std::ptr::null(),
                &destination,
                0,
                &mut route,
                &mut source,
            )
        };
        (error == 0).then_some((route, source))
    }
}

#[cfg(not(windows))]
mod imp {
    use socket2::{Domain, Protocol, Socket, Type};
    use std::net::{IpAddr, Ipv4Addr, SocketAddr};

    #[cfg(target_os = "linux")]
    pub fn default_gateway_v4() -> Option<Ipv4Addr> {
        super::proc_net_route_gateway(&std::fs::read_to_string("/proc/net/route").ok()?)
    }

    #[cfg(target_os = "macos")]
    pub fn default_gateway_v4() -> Option<Ipv4Addr> {
        let out = std::process::Command::new("/sbin/route")
            .args(["-n", "get", "default"])
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output()
            .ok()?;
        super::route_get_gateway(&String::from_utf8_lossy(&out.stdout))
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    pub fn default_gateway_v4() -> Option<Ipv4Addr> {
        None
    }

    pub fn source_toward(to: IpAddr) -> Option<IpAddr> {
        let to = SocketAddr::new(to, 9);
        let socket = Socket::new(Domain::for_address(to), Type::DGRAM, Some(Protocol::UDP)).ok()?;
        socket.connect(&to.into()).ok()?;
        Some(socket.local_addr().ok()?.as_socket()?.ip())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{Ipv4Addr, Ipv6Addr};

    #[test]
    fn the_loopback_is_reached_from_the_loopback() {
        assert_eq!(
            source_toward(Ipv4Addr::LOCALHOST.into()),
            Some(Ipv4Addr::LOCALHOST.into())
        );
        // IPv6 may be off on the machine: then no route, never another address.
        if let Some(ip) = source_toward(Ipv6Addr::LOCALHOST.into()) {
            assert_eq!(ip, IpAddr::from(Ipv6Addr::LOCALHOST));
        }
    }

    #[test]
    fn the_internet_is_reached_from_an_address_of_this_machine() {
        // TEST-NET-1: never reached, only routed. No network: no route.
        let Some(ip) = source_toward(Ipv4Addr::new(192, 0, 2, 1).into()) else {
            return;
        };
        assert!(ip.is_ipv4(), "{ip}");
        assert!(!ip.is_unspecified() && !ip.is_loopback(), "{ip}");
    }

    #[test]
    fn the_default_gateway_is_an_address_of_the_machines_network() {
        // No network, or a route without a gateway: none, never the unspecified one nor the loopback.
        let Some(gateway) = default_gateway_v4() else {
            return;
        };
        assert!(
            !gateway.is_unspecified() && !gateway.is_loopback(),
            "{gateway}"
        );
        assert_ne!(
            source_toward(gateway.into()),
            Some(IpAddr::V4(gateway)),
            "the gateway is not the machine itself"
        );
    }

    #[test]
    fn the_default_gateway_is_read_from_proc_net_route() {
        // A WSL-like table: the default route through 172.28.144.1 (metric 0) wins over a second one (metric 600).
        let table =
            "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\n\
            eth0\t00000000\t01901CAC\t0003\t0\t0\t0\t00000000\t0\t0\t0\n\
            eth0\t00901CAC\t00000000\t0001\t0\t0\t0\t00F0FFFF\t0\t0\t0\n\
            wlan0\t00000000\tFE01A8C0\t0003\t0\t0\t600\t00000000\t0\t0\t0\n";
        assert_eq!(
            proc_net_route_gateway(table),
            Some(Ipv4Addr::new(172, 28, 144, 1))
        );
        // Only on-link routes: no gateway.
        let on_link = "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\n\
            eth0\t0001A8C0\t00000000\t0001\t0\t0\t0\t00FFFFFF\n";
        assert_eq!(proc_net_route_gateway(on_link), None);
    }

    #[test]
    fn the_default_gateway_is_read_from_route_get() {
        let out = "   route to: default\ndestination: default\n       mask: default\n    gateway: 192.168.1.254\n  interface: en0\n";
        assert_eq!(
            route_get_gateway(out),
            Some(Ipv4Addr::new(192, 168, 1, 254))
        );
        assert_eq!(
            route_get_gateway("route: writing to routing socket: not in table\n"),
            None
        );
    }
}
