//! The address a request came from, for the limits on signing in and registering
//! (docs/051). Behind a proxy every request comes from the proxy, so the address the
//! proxy writes into `X-Forwarded-For` is taken instead, but only from the proxies in
//! `TRUSTED_PROXIES`: anyone else could write any address there.

use axum::{
    extract::{ConnectInfo, FromRequestParts},
    http::request::Parts,
};
use std::convert::Infallible;
use std::net::{IpAddr, SocketAddr};

use crate::AppState;

/// An address or a network: `127.0.0.1`, `172.16.0.0/12`, `::1`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Net {
    addr: IpAddr,
    prefix: u8,
}

impl Net {
    pub fn parse(text: &str) -> Option<Net> {
        let (addr, prefix) = match text.trim().split_once('/') {
            Some((a, p)) => (a.parse::<IpAddr>().ok()?, Some(p.parse::<u8>().ok()?)),
            None => (text.trim().parse::<IpAddr>().ok()?, None),
        };
        let bits = if addr.is_ipv4() { 32 } else { 128 };
        let prefix = prefix.unwrap_or(bits);
        (prefix <= bits).then_some(Net { addr, prefix })
    }

    pub fn contains(&self, ip: IpAddr) -> bool {
        match (self.addr, ip.to_canonical()) {
            (IpAddr::V4(net), IpAddr::V4(ip)) => {
                same_prefix(&net.octets(), &ip.octets(), self.prefix)
            }
            (IpAddr::V6(net), IpAddr::V6(ip)) => {
                same_prefix(&net.octets(), &ip.octets(), self.prefix)
            }
            _ => false,
        }
    }
}

fn same_prefix(a: &[u8], b: &[u8], bits: u8) -> bool {
    let (whole, rest) = (usize::from(bits / 8), bits % 8);
    if a[..whole] != b[..whole] {
        return false;
    }
    rest == 0 || {
        let mask = 0xFFu8 << (8 - rest);
        a[whole] & mask == b[whole] & mask
    }
}

/// The client: the peer, unless it is a trusted proxy; then the nearest address in
/// `forwarded` that is not a trusted proxy, reading from the right (each proxy adds the
/// address it saw at the end).
pub fn client_ip(peer: Option<IpAddr>, forwarded: Option<&str>, trusted: &[Net]) -> Option<IpAddr> {
    let is_trusted = |ip: IpAddr| trusted.iter().any(|n| n.contains(ip));
    let mut nearest = peer?.to_canonical();
    if !is_trusted(nearest) {
        return Some(nearest);
    }
    for hop in forwarded.unwrap_or_default().rsplit(',') {
        let Ok(ip) = hop.trim().parse::<IpAddr>() else {
            break;
        };
        nearest = ip.to_canonical();
        if !is_trusted(nearest) {
            break;
        }
    }
    Some(nearest)
}

/// The client's address as text; `unknown` when the server was not told (tests).
pub struct ClientIp(pub String);

impl FromRequestParts<AppState> for ClientIp {
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Infallible> {
        let peer = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map(|c| c.0.ip());
        let forwarded: Vec<&str> = parts
            .headers
            .get_all("x-forwarded-for")
            .iter()
            .filter_map(|v| v.to_str().ok())
            .collect();
        let forwarded = forwarded.join(",");
        let ip = client_ip(peer, Some(&forwarded), &state.config.trusted_proxies);
        Ok(ClientIp(ip.map_or_else(
            || "unknown".to_string(),
            |ip| ip.to_string(),
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> Option<IpAddr> {
        s.parse().ok()
    }

    #[test]
    fn networks_match_by_prefix() {
        let net = Net::parse("172.16.0.0/12").unwrap();
        assert!(net.contains("172.18.0.1".parse().unwrap()));
        assert!(!net.contains("172.32.0.1".parse().unwrap()));
        assert!(Net::parse("::1").unwrap().contains("::1".parse().unwrap()));
        assert!(Net::parse("127.0.0.1")
            .unwrap()
            .contains("::ffff:127.0.0.1".parse().unwrap()));
        assert_eq!(Net::parse("10.0.0.0/33"), None);
        assert_eq!(Net::parse("nonsense"), None);
    }

    #[test]
    fn forwarded_addresses_count_only_from_trusted_proxies() {
        let trusted = vec![Net::parse("172.16.0.0/12").unwrap()];
        // From the proxy: the address it saw, not what the client wrote before it.
        let via_proxy = client_ip(ip("172.18.0.1"), Some("6.6.6.6, 203.0.113.7"), &trusted);
        assert_eq!(via_proxy, ip("203.0.113.7"));
        // Straight from the internet: the header is the client's own and means nothing.
        let direct = client_ip(ip("203.0.113.7"), Some("1.2.3.4"), &trusted);
        assert_eq!(direct, ip("203.0.113.7"));
        // A proxy that sent no header: the proxy itself.
        assert_eq!(
            client_ip(ip("172.18.0.1"), None, &trusted),
            ip("172.18.0.1")
        );
        assert_eq!(client_ip(None, Some("1.2.3.4"), &trusted), None);
    }
}
