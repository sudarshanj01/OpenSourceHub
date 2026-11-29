// ---------------------------------------------------------------------------
// transport/dns.rs — SIP DNS SRV Resolution (RFC 3263)
// ---------------------------------------------------------------------------
//
// When routing SIP requests to a domain, a UA should use DNS SRV records to
// discover the correct IP and port of the SIP proxies for that domain.
//
// RFC 3263 rules implemented here:
// 1. If Target URI contains a port, just do an A/AAAA lookup for the host.
// 2. If no port, check Transport. If TLS, do SRV for `_sips._tcp.<domain>`.
// 3. Otherwise do SRV for `_sip._udp.<domain>` (and technically `_sip._tcp`).
// 4. Fallback to A/AAAA lookup if SRV fails.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use hickory_resolver::{TokioAsyncResolver, config::{ResolverConfig, ResolverOpts}};
use hickory_resolver::lookup::SrvLookup;
use crate::types::{Scheme, Transport};

/// SIP DNS Resolver encapsulating hickory-resolver
pub struct DnsResolver {
    resolver: Arc<TokioAsyncResolver>,
}

impl DnsResolver {
    pub fn new() -> Self {
        let resolver = TokioAsyncResolver::tokio(ResolverConfig::default(), ResolverOpts::default());
        Self {
            resolver: Arc::new(resolver),
        }
    }

    /// Resolve a SIP target domain to a list of SocketAddrs using RFC 3263 logic.
    pub async fn resolve_sip_target(
        &self,
        domain: &str,
        explicit_port: Option<u16>,
        scheme: Scheme,
        transport: Option<Transport>,
    ) -> Result<Vec<SocketAddr>, String> {
        let is_secure = scheme == Scheme::Sips;
        let mut addresses = Vec::new();

        // 1. If a port is explicitly provided, skip SRV and just do A/AAAA
        if let Some(port) = explicit_port {
            if let Ok(ip_response) = self.resolver.lookup_ip(domain).await {
                for ip in ip_response.iter() {
                    addresses.push(SocketAddr::new(ip, port));
                }
            }
            if addresses.is_empty() {
                return Err(format!("DNS A/AAAA lookup failed for domain with explicit port: {}", domain));
            }
            return Ok(addresses);
        }

        // 2. Determine SRV target based on scheme and transport
        let transport_proto = match transport {
            Some(Transport::Udp) => "udp",
            Some(Transport::Tcp) => "tcp",
            Some(Transport::Tls) => "tcp", // SIPS is TCP
            _ => if is_secure { "tcp" } else { "udp" },
        };
        
        let srv_prefix = if is_secure { "_sips" } else { "_sip" };
        let srv_query = format!("{}._{}.{}", srv_prefix, transport_proto, domain);

        // 3. Perform SRV Lookup
        if let Ok(srv_response) = self.resolver.srv_lookup(srv_query.as_str()).await {
            let mut srv_records: Vec<_> = srv_response.iter().collect();
            // Sort by priority (lower is better), then weight (higher is better)
            srv_records.sort_by(|a, b| {
                a.priority().cmp(&b.priority())
                    .then_with(|| b.weight().cmp(&a.weight()))
            });

            for record in srv_records {
                let target = record.target(); // This is a Name
                let port = record.port();
                
                // Resolve A/AAAA for the SRV target
                // Target is an absolute DNS name, so it ends with a dot. Hickory handles this.
                if let Ok(ip_response) = self.resolver.lookup_ip(target.clone()).await {
                    for ip in ip_response.iter() {
                        addresses.push(SocketAddr::new(ip, port));
                    }
                }
            }
        }

        // 4. Fallback to A/AAAA lookup on the base domain if SRV yields nothing
        if addresses.is_empty() {
            if let Ok(ip_response) = self.resolver.lookup_ip(domain).await {
                let default_port = if is_secure { 5061 } else { 5060 };
                for ip in ip_response.iter() {
                    addresses.push(SocketAddr::new(ip, default_port));
                }
            }
        }

        if addresses.is_empty() {
            Err(format!("DNS SRV/A resolution failed for SIP domain: {}", domain))
        } else {
            Ok(addresses)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Scheme, Transport};

    // Note: Since this queries real DNS, we test with well-known domains.
    // In a pure hermetic CI, we would mock the resolver, but for this library 
    // we just test against google.com or similar, or skip if no network.
    
    #[tokio::test]
    async fn test_fallback_a_record() {
        let resolver = DnsResolver::new();
        // example.com doesn't have SIP SRV records, so it should fallback to A
        let addrs = resolver.resolve_sip_target("example.com", None, Scheme::Sip, None).await.unwrap();
        assert!(!addrs.is_empty());
        assert_eq!(addrs[0].port(), 5060);
    }
}
