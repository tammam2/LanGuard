mod game_scan;
mod ping;
mod service;

pub use game_scan::scan_local_games_once;
pub use service::{
    refresh_lobby_now, send_discovery_beacon_once, send_transfer_control, spawn_discovery_and_ping,
};

use serde::{Deserialize, Serialize};
use socket2::{Domain, Protocol, Socket, Type};
use std::net::{Ipv4Addr, SocketAddrV4};
use tokio::net::UdpSocket;

pub const DISCOVERY_PORT: u16 = 45454;
pub const PING_PORT: u16 = 45455;

#[derive(Debug, Serialize, Deserialize)]
pub struct TransferControlPacket {
    pub kind: String,        // "xfer_ctrl"
    pub transfer_id: String,
    pub action: String,      // "pause" | "resume" | "cancel"
}

pub(super) fn create_reusable_udp(bind_ip: Ipv4Addr, port: u16) -> anyhow::Result<UdpSocket> {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    socket.set_reuse_address(true)?;
    socket.set_broadcast(true)?;
    socket.set_nonblocking(true)?;
    let addr = SocketAddrV4::new(bind_ip, port);
    socket.bind(&addr.into())?;
    let std_sock: std::net::UdpSocket = socket.into();
    Ok(UdpSocket::from_std(std_sock)?)
}

/// Compute directed subnet broadcast IPv4 (e.g. 192.168.43.15 / 24 -> 192.168.43.255)
/// so broadcasts go strictly out the real Wi-Fi/Ethernet interface and bypass Radmin/ProtonVPN.
pub fn compute_subnet_broadcast(ip_str: &str, prefix: u8) -> Option<Ipv4Addr> {
    let ip: Ipv4Addr = ip_str.parse().ok()?;
    let ip_u32 = u32::from(ip);
    let mask = if prefix == 0 {
        0u32
    } else if prefix >= 32 {
        u32::MAX
    } else {
        !0u32 << (32 - prefix)
    };
    Some(Ipv4Addr::from(ip_u32 | !mask))
}

#[cfg(test)]
mod tests {
    use super::compute_subnet_broadcast;
    use std::net::Ipv4Addr;

    #[test]
    fn compute_subnet_broadcast_handles_common_prefixes() {
        assert_eq!(
            compute_subnet_broadcast("192.168.43.15", 24),
            Some(Ipv4Addr::new(192, 168, 43, 255))
        );
        assert_eq!(
            compute_subnet_broadcast("10.0.5.9", 16),
            Some(Ipv4Addr::new(10, 0, 255, 255))
        );
        assert_eq!(
            compute_subnet_broadcast("192.168.1.42", 32),
            Some(Ipv4Addr::new(192, 168, 1, 42))
        );
        assert_eq!(
            compute_subnet_broadcast("192.168.1.42", 0),
            Some(Ipv4Addr::new(255, 255, 255, 255))
        );
        assert_eq!(compute_subnet_broadcast("not-an-ip", 24), None);
    }
}
