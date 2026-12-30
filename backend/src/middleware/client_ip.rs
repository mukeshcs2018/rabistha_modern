use std::{
    convert::Infallible,
    net::{IpAddr, SocketAddr},
};

use axum::{
    extract::{ConnectInfo, FromRequestParts, connect_info::MockConnectInfo},
    http::{HeaderMap, header::HeaderName, request::Parts},
};

pub const CF_CONNECTING_IP_HEADER: HeaderName = HeaderName::from_static("cf-connecting-ip");

/// Extracts `ConnectInfo<SocketAddr>` when present (live listener or `MockConnectInfo`), yielding `None` in direct `oneshot` calls.
#[derive(Debug, Clone, Copy)]
pub struct OptionalConnectInfo(pub Option<ConnectInfo<SocketAddr>>);

impl<S> FromRequestParts<S> for OptionalConnectInfo
where
    S: Send + Sync,
{
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        if let Some(info) = parts.extensions.get::<ConnectInfo<SocketAddr>>() {
            return Ok(Self(Some(*info)));
        }
        if let Some(MockConnectInfo(addr)) = parts.extensions.get::<MockConnectInfo<SocketAddr>>() {
            return Ok(Self(Some(ConnectInfo(*addr))));
        }
        Ok(Self(None))
    }
}

/// Resolves client IP while trusting `CF-Connecting-IP` only when configured behind loopback proxy.
#[must_use]
pub fn resolve_client_ip(
    headers: &HeaderMap,
    connect_info: Option<&ConnectInfo<SocketAddr>>,
    trust_proxy_ip: bool,
) -> Option<IpAddr> {
    let peer_ip = connect_info.map(|ConnectInfo(addr)| addr.ip());

    if trust_proxy_ip
        && peer_ip.is_none_or(|ip| ip.is_loopback())
        && let Some(forwarded) = headers
            .get(&CF_CONNECTING_IP_HEADER)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.trim().parse::<IpAddr>().ok())
    {
        return Some(forwarded);
    }

    peer_ip
}

#[cfg(test)]
mod tests {
    use std::net::{Ipv4Addr, SocketAddrV4};

    use axum::http::HeaderValue;

    use super::*;

    #[test]
    fn trusts_cf_connecting_ip_only_from_loopback_when_enabled() {
        let mut headers = HeaderMap::new();
        headers.insert(
            CF_CONNECTING_IP_HEADER,
            HeaderValue::from_static("203.0.113.10"),
        );

        let loopback = ConnectInfo(SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 5000)));
        assert_eq!(
            resolve_client_ip(&headers, Some(&loopback), true),
            Some(IpAddr::V4(Ipv4Addr::new(203, 0, 113, 10)))
        );

        assert_eq!(
            resolve_client_ip(&headers, Some(&loopback), false),
            Some(IpAddr::V4(Ipv4Addr::LOCALHOST))
        );

        let public_peer = ConnectInfo(SocketAddr::V4(SocketAddrV4::new(
            Ipv4Addr::new(198, 51, 100, 2),
            5000,
        )));
        assert_eq!(
            resolve_client_ip(&headers, Some(&public_peer), true),
            Some(IpAddr::V4(Ipv4Addr::new(198, 51, 100, 2)))
        );
    }
}
