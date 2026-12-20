use std::fmt;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use serde::{Deserialize, Serialize};

use crate::ContractError;

pub const DEFAULT_PROXY_PORT: u16 = 8888;
pub const DEFAULT_CONTROL_PIPE_NAME: &str = r"\\.\pipe\NetShieldWin-Control";
pub const DEFAULT_PROXY_OVERRIDE: &str = "localhost;127.0.0.1;::1;*.discord.com;*.discord.gg;*.discord.media;*.discordapp.com;*.discordapp.net;*.teamspeak.com;*.myteamspeak.com;*.steampowered.com;*.steamcontent.com;*.steamserver.net;*.riotgames.com;*.battle.net;*.spotify.com;*.scdn.co;<local>";

/// Typ-sichere Loopback-Adresse, die ausschließlich `127.0.0.1:<port>` zulässt.
/// Das Binden an `0.0.0.0` oder externe Interfaces ist auf Typ-Ebene ausgeschlossen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct LoopbackAddr {
    port: u16,
}

impl LoopbackAddr {
    pub const IP: Ipv4Addr = Ipv4Addr::LOCALHOST;

    pub const fn new(port: u16) -> Self {
        Self { port }
    }

    /// Ephemerer Port (`127.0.0.1:0`) — ideal für automatisierte Tests.
    pub const fn ephemeral() -> Self {
        Self { port: 0 }
    }

    pub const fn port(self) -> u16 {
        self.port
    }

    pub const fn to_socket_addr(self) -> SocketAddr {
        SocketAddr::new(IpAddr::V4(Self::IP), self.port)
    }

    pub fn to_host_port(self) -> String {
        format!("127.0.0.1:{}", self.port)
    }

    /// Konvertiert eine `SocketAddr` nur dann, wenn sie exakt `127.0.0.1` ist.
    pub fn try_from_socket_addr(addr: SocketAddr) -> Result<Self, ContractError> {
        match addr.ip() {
            IpAddr::V4(ip) if ip == Ipv4Addr::LOCALHOST => Ok(Self { port: addr.port() }),
            other => Err(ContractError::InvalidAddress(format!(
                "Es ist ausschließlich 127.0.0.1 zulässig, erhalten: {other}"
            ))),
        }
    }
}

impl Default for LoopbackAddr {
    fn default() -> Self {
        Self::new(DEFAULT_PROXY_PORT)
    }
}

impl fmt::Display for LoopbackAddr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "127.0.0.1:{}", self.port)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv6Addr;

    #[test]
    fn loopback_addr_accepts_only_127_0_0_1() {
        let ok = LoopbackAddr::try_from_socket_addr(SocketAddr::new(
            IpAddr::V4(Ipv4Addr::LOCALHOST),
            9090,
        ))
        .unwrap();
        assert_eq!(ok.port(), 9090);
        assert_eq!(ok.to_host_port(), "127.0.0.1:9090");

        let unspecified = SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 8888);
        assert!(LoopbackAddr::try_from_socket_addr(unspecified).is_err());

        let lan = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 10)), 8888);
        assert!(LoopbackAddr::try_from_socket_addr(lan).is_err());

        let ipv6 = SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), 8888);
        assert!(LoopbackAddr::try_from_socket_addr(ipv6).is_err());
    }
}
