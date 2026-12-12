// ---------------------------------------------------------------------------
// transport/stun.rs — Lightweight RFC 5389 STUN Binding Client for NAT Discovery
// ---------------------------------------------------------------------------

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::Duration;
use tokio::net::UdpSocket;

const STUN_BINDING_REQUEST: u16 = 0x0001;
const STUN_BINDING_RESPONSE: u16 = 0x0101;
const STUN_MAGIC_COOKIE: u32 = 0x2112_A442;
const ATTR_MAPPED_ADDRESS: u16 = 0x0001;
const ATTR_XOR_MAPPED_ADDRESS: u16 = 0x0020;

/// Build a 20-byte RFC 5389 STUN Binding Request with the given 96-bit transaction ID.
pub fn build_binding_request(tx_id: [u8; 12]) -> [u8; 20] {
    let mut pkt = [0u8; 20];
    pkt[0..2].copy_from_slice(&STUN_BINDING_REQUEST.to_be_bytes());
    pkt[2..4].copy_from_slice(&0u16.to_be_bytes()); // message length = 0
    pkt[4..8].copy_from_slice(&STUN_MAGIC_COOKIE.to_be_bytes());
    pkt[8..20].copy_from_slice(&tx_id);
    pkt
}

/// Parse an RFC 5389 STUN Binding Response and extract the mapped public `SocketAddr`.
pub fn parse_binding_response(data: &[u8], expected_tx_id: &[u8; 12]) -> Option<SocketAddr> {
    if data.len() < 20 {
        return None;
    }
    let msg_type = u16::from_be_bytes([data[0], data[1]]);
    let msg_len = u16::from_be_bytes([data[2], data[3]]) as usize;
    let cookie = u32::from_be_bytes([data[4], data[5], data[6], data[7]]);
    if msg_type != STUN_BINDING_RESPONSE || cookie != STUN_MAGIC_COOKIE {
        return None;
    }
    if &data[8..20] != expected_tx_id || data.len() < 20 + msg_len {
        return None;
    }

    let mut offset = 20;
    let end = 20 + msg_len;
    let mut fallback_mapped = None;

    while offset + 4 <= end {
        let attr_type = u16::from_be_bytes([data[offset], data[offset + 1]]);
        let attr_len = u16::from_be_bytes([data[offset + 2], data[offset + 3]]) as usize;
        offset += 4;
        if offset + attr_len > end {
            break;
        }
        let val = &data[offset..offset + attr_len];

        if attr_type == ATTR_XOR_MAPPED_ADDRESS {
            if let Some(addr) = parse_addr_attr(val, true, expected_tx_id) {
                return Some(addr);
            }
        } else if attr_type == ATTR_MAPPED_ADDRESS && fallback_mapped.is_none() {
            fallback_mapped = parse_addr_attr(val, false, expected_tx_id);
        }

        // Attributes are padded to 4-byte boundaries
        let padded = (attr_len + 3) & !3;
        offset += padded;
    }

    fallback_mapped
}

fn parse_addr_attr(val: &[u8], xor: bool, tx_id: &[u8; 12]) -> Option<SocketAddr> {
    if val.len() < 8 {
        return None;
    }
    let family = val[1];
    let raw_port = u16::from_be_bytes([val[2], val[3]]);
    let port = if xor {
        raw_port ^ ((STUN_MAGIC_COOKIE >> 16) as u16)
    } else {
        raw_port
    };

    match family {
        0x01 if val.len() >= 8 => {
            let mut ip_bytes = [val[4], val[5], val[6], val[7]];
            if xor {
                let cookie_bytes = STUN_MAGIC_COOKIE.to_be_bytes();
                for i in 0..4 {
                    ip_bytes[i] ^= cookie_bytes[i];
                }
            }
            Some(SocketAddr::new(IpAddr::V4(Ipv4Addr::from(ip_bytes)), port))
        }
        0x02 if val.len() >= 20 => {
            let mut ip_bytes = [0u8; 16];
            ip_bytes.copy_from_slice(&val[4..20]);
            if xor {
                let cookie_bytes = STUN_MAGIC_COOKIE.to_be_bytes();
                for i in 0..4 {
                    ip_bytes[i] ^= cookie_bytes[i];
                }
                for i in 0..12 {
                    ip_bytes[4 + i] ^= tx_id[i];
                }
            }
            Some(SocketAddr::new(IpAddr::V6(Ipv6Addr::from(ip_bytes)), port))
        }
        _ => None,
    }
}

/// Query a STUN server using an existing bound `UdpSocket` to discover the mapped external address.
pub async fn discover_mapped_addr(
    socket: &UdpSocket,
    stun_server: SocketAddr,
    timeout: Duration,
) -> Result<SocketAddr, std::io::Error> {
    let tx_id = random_tx_id();
    let req = build_binding_request(tx_id);
    socket.send_to(&req, stun_server).await?;

    let mut buf = [0u8; 512];
    let (n, _) = tokio::time::timeout(timeout, socket.recv_from(&mut buf))
        .await
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::TimedOut, "STUN request timed out"))??;

    parse_binding_response(&buf[..n], &tx_id)
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidData, "Invalid STUN response"))
}

fn random_tx_id() -> [u8; 12] {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(1);

    let mut h1 = RandomState::new().build_hasher();
    h1.write_u64(COUNTER.fetch_add(1, Ordering::Relaxed));
    let a = h1.finish().to_be_bytes();
    let mut h2 = RandomState::new().build_hasher();
    h2.write_u64(COUNTER.fetch_add(1, Ordering::Relaxed));
    let b = h2.finish().to_be_bytes();

    let mut id = [0u8; 12];
    id[0..8].copy_from_slice(&a);
    id[8..12].copy_from_slice(&b[0..4]);
    id
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_stun_binding_xor_mapped_roundtrip() {
        let server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let server_addr = server.local_addr().unwrap();

        let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let client_addr = client.local_addr().unwrap();

        tokio::spawn(async move {
            let mut buf = [0u8; 128];
            let (n, peer) = server.recv_from(&mut buf).await.unwrap();
            assert_eq!(n, 20);
            let tx_id = &buf[8..20];

            // Build XOR-MAPPED-ADDRESS response
            let mut resp = Vec::with_capacity(32);
            resp.extend_from_slice(&STUN_BINDING_RESPONSE.to_be_bytes());
            resp.extend_from_slice(&12u16.to_be_bytes()); // attr header (4) + value (8)
            resp.extend_from_slice(&STUN_MAGIC_COOKIE.to_be_bytes());
            resp.extend_from_slice(tx_id);
            resp.extend_from_slice(&ATTR_XOR_MAPPED_ADDRESS.to_be_bytes());
            resp.extend_from_slice(&8u16.to_be_bytes());
            resp.push(0);
            resp.push(0x01); // IPv4
            let xor_port = peer.port() ^ ((STUN_MAGIC_COOKIE >> 16) as u16);
            resp.extend_from_slice(&xor_port.to_be_bytes());
            if let IpAddr::V4(v4) = peer.ip() {
                let octets = v4.octets();
                let cookie = STUN_MAGIC_COOKIE.to_be_bytes();
                for i in 0..4 {
                    resp.push(octets[i] ^ cookie[i]);
                }
            }
            let _ = server.send_to(&resp, peer).await;
        });

        let mapped = discover_mapped_addr(&client, server_addr, Duration::from_secs(1))
            .await
            .unwrap();
        assert_eq!(mapped, client_addr);
    }
}
