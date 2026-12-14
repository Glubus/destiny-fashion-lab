//! Who a request comes from, for rate limits and view counts.

use std::{
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    sync::Arc,
};

use axum::{
    extract::ConnectInfo,
    http::{HeaderMap, Request},
};
use tower_governor::{GovernorError, key_extractor::KeyExtractor};

/// A trusted proxy setting that is no address or network.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("`{text}` is not an address")]
    Address {
        text: String,
        #[source]
        source: std::net::AddrParseError,
    },
    #[error("`{text}` has no network prefix length after the `/`")]
    Prefix { text: String },
    #[error("`{text}` has a prefix longer than {max} bits")]
    PrefixTooLong { text: String, max: u8 },
}

/// A network of addresses: `10.0.0.0/8`, `fd00::/8`, or one address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Cidr {
    network: IpAddr,
    prefix: u8,
}

impl Cidr {
    fn contains(self, ip: IpAddr) -> bool {
        match (self.network, ip.to_canonical()) {
            (IpAddr::V4(network), IpAddr::V4(ip)) => {
                let mask = u32::MAX
                    .checked_shl(32 - u32::from(self.prefix))
                    .unwrap_or(0);
                u32::from(network) & mask == u32::from(ip) & mask
            }
            (IpAddr::V6(network), IpAddr::V6(ip)) => {
                let mask = u128::MAX
                    .checked_shl(128 - u32::from(self.prefix))
                    .unwrap_or(0);
                u128::from(network) & mask == u128::from(ip) & mask
            }
            _ => false,
        }
    }
}

impl std::str::FromStr for Cidr {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self, Error> {
        let (address, prefix) = match text.trim().split_once('/') {
            Some((address, prefix)) => (address, Some(prefix)),
            None => (text.trim(), None),
        };
        let network: IpAddr = address.parse().map_err(|source| Error::Address {
            text: text.to_owned(),
            source,
        })?;
        let longest = if network.is_ipv4() { 32 } else { 128 };
        let prefix = match prefix {
            Some(prefix) => {
                let prefix = prefix.parse::<u8>().map_err(|_| Error::Prefix {
                    text: text.to_owned(),
                })?;
                if prefix > longest {
                    return Err(Error::PrefixTooLong {
                        text: text.to_owned(),
                        max: longest,
                    });
                }
                prefix
            }
            None => longest,
        };
        Ok(Self { network, prefix })
    }
}

/// The connection's peer, unless it is a trusted proxy: then the right-most
/// `X-Forwarded-For` entry, the address the proxy saw (entries to its left
/// are the client's own claims). Any other peer may send what header it
/// likes, so its header is ignored.
#[derive(Debug, Clone)]
pub struct ClientIp {
    trusted_proxies: Arc<[Cidr]>,
}

impl ClientIp {
    /// # Errors
    /// The first of `networks` that is no address or CIDR network.
    pub fn new(networks: &[String]) -> Result<Self, Error> {
        let trusted_proxies = networks
            .iter()
            .map(|network| network.parse())
            .collect::<Result<Arc<[Cidr]>, _>>()?;
        Ok(Self { trusted_proxies })
    }

    /// The client of a request from `peer` carrying `headers`.
    #[must_use]
    pub fn of(&self, peer: Option<IpAddr>, headers: &HeaderMap) -> IpAddr {
        let Some(peer) = peer else {
            // Only in-process tests have no peer; they are one client.
            return IpAddr::V4(Ipv4Addr::UNSPECIFIED);
        };
        if !self.trusted_proxies.iter().any(|net| net.contains(peer)) {
            return peer;
        }
        headers
            .get_all("x-forwarded-for")
            .iter()
            .filter_map(|value| value.to_str().ok())
            .next_back()
            .and_then(|value| value.rsplit(',').next())
            .and_then(|entry| entry.trim().parse().ok())
            .unwrap_or(peer)
    }

    /// The network standing for `ip`: an IPv6 client is its /64, the
    /// smallest network an ISP hands out.
    #[must_use]
    pub fn bucket(ip: IpAddr) -> IpAddr {
        match ip.to_canonical() {
            IpAddr::V6(v6) => IpAddr::V6(Ipv6Addr::from(u128::from(v6) & (u128::MAX << 64))),
            v4 => v4,
        }
    }
}

/// The peer of a request served with connect info.
#[must_use]
pub fn peer<T>(req: &Request<T>) -> Option<IpAddr> {
    req.extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|peer| peer.0.ip())
}

impl KeyExtractor for ClientIp {
    type Key = IpAddr;

    fn extract<T>(&self, req: &Request<T>) -> Result<Self::Key, GovernorError> {
        Ok(Self::bucket(self.of(peer(req), req.headers())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(values: &[&str]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for value in values {
            headers.append("x-forwarded-for", value.parse().expect("header value"));
        }
        headers
    }

    #[test]
    fn believes_the_header_of_trusted_proxies_only() {
        let client = ClientIp::new(&["172.18.0.0/24".into(), "fd00::/8".into()]).expect("networks");
        let ip = |text: &str| -> IpAddr { text.parse().expect("address") };
        let spoofed = headers(&["6.6.6.6, 7.7.7.7", "203.0.113.9"]);

        // A trusted proxy's right-most entry is the client.
        assert_eq!(
            client.of(Some(ip("172.18.0.2")), &spoofed),
            ip("203.0.113.9")
        );
        assert_eq!(client.of(Some(ip("fd00::5")), &spoofed), ip("203.0.113.9"));
        // Any other peer, on the same Docker network or not, is itself.
        assert_eq!(
            client.of(Some(ip("172.19.0.2")), &spoofed),
            ip("172.19.0.2")
        );
        assert_eq!(
            client.of(Some(ip("198.51.100.1")), &spoofed),
            ip("198.51.100.1")
        );
        // A proxy that sent nothing usable stands for itself.
        let proxy = ip("172.18.0.2");
        assert_eq!(client.of(Some(proxy), &HeaderMap::new()), proxy);
        assert_eq!(client.of(Some(proxy), &headers(&["unknown"])), proxy);
        // No trusted network: no header is believed.
        let none = ClientIp::new(&[]).expect("no networks");
        assert_eq!(none.of(Some(proxy), &spoofed), proxy);
    }

    #[test]
    fn parses_networks() {
        let cidr = |text: &str| text.parse::<Cidr>();
        let ip = |text: &str| -> IpAddr { text.parse().expect("address") };
        assert!(cidr("10.0.0.0/8").expect("v4").contains(ip("10.255.0.1")));
        assert!(!cidr("10.0.0.0/8").expect("v4").contains(ip("11.0.0.1")));
        assert!(cidr("0.0.0.0/0").expect("all").contains(ip("8.8.8.8")));
        let single = cidr("192.0.2.7").expect("single");
        assert!(single.contains(ip("192.0.2.7")));
        assert!(!single.contains(ip("192.0.2.8")));
        assert!(cidr("::ffff:10.0.0.1/128").is_ok());
        assert!(matches!(cidr(""), Err(Error::Address { .. })));
        assert!(matches!(cidr("nope"), Err(Error::Address { .. })));
        assert!(matches!(cidr("10.0.0.0/x"), Err(Error::Prefix { .. })));
        assert!(matches!(cidr("10.0.0.0/"), Err(Error::Prefix { .. })));
        assert!(matches!(
            cidr("10.0.0.0/33"),
            Err(Error::PrefixTooLong { max: 32, .. })
        ));
        assert!(matches!(
            cidr("::/129"),
            Err(Error::PrefixTooLong { max: 128, .. })
        ));
    }

    #[test]
    fn counts_ipv6_clients_by_their_64() {
        let bucket = |ip: &str| ClientIp::bucket(ip.parse().expect("address"));
        assert_eq!(bucket("2001:db8:1:2::1"), bucket("2001:db8:1:2:ffff::7"));
        assert_ne!(bucket("2001:db8:1:2::1"), bucket("2001:db8:1:3::1"));
        assert_eq!(bucket("::ffff:203.0.113.9"), bucket("203.0.113.9"));
    }
}
