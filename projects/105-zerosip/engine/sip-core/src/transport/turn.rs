// ---------------------------------------------------------------------------
// transport/turn.rs — Lightweight RFC 8656 TURN Allocate Framing
// ---------------------------------------------------------------------------
//
// Strictly opt-in pure-Rust helper for symmetric NAT / firewall relay fallback.
// Zero external C/Rust dependencies.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

const TURN_ALLOCATE_REQUEST: u16 = 0x0003;
const TURN_ALLOCATE_SUCCESS: u16 = 0x0103;
const STUN_MAGIC_COOKIE: u32 = 0x2112_A442;
const ATTR_REQUESTED_TRANSPORT: u16 = 0x0019;
const ATTR_XOR_RELAYED_ADDRESS: u16 = 0x0016;
const ATTR_XOR_MAPPED_ADDRESS: u16 = 0x0020;
const ATTR_LIFETIME: u16 = 0x000D;
const TRANSPORT_UDP: u8 = 17;

/// Parsed result of an RFC 8656 TURN Allocate Success response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnAllocation {
    pub relayed_addr: SocketAddr,
    pub mapped_addr: Option<SocketAddr>,
    pub lifetime_secs: u32,
}

/// Build an RFC 8656 TURN Allocate Request requesting UDP relay transport.
pub fn build_allocate_request(tx_id: [u8; 12]) -> Vec<u8> {
    let mut pkt = Vec::with_capacity(28);
    pkt.extend_from_slice(&TURN_ALLOCATE_REQUEST.to_be_bytes());
    pkt.extend_from_slice(&8u16.to_be_bytes()); // single 8-byte attribute
    pkt.extend_from_slice(&STUN_MAGIC_COOKIE.to_be_bytes());
    pkt.extend_from_slice(&tx_id);

    // REQUESTED-TRANSPORT attribute (UDP = 17, 3 reserved bytes = 0)
    pkt.extend_from_slice(&ATTR_REQUESTED_TRANSPORT.to_be_bytes());
    pkt.extend_from_slice(&4u16.to_be_bytes());
    pkt.extend_from_slice(&[TRANSPORT_UDP, 0, 0, 0]);
    pkt
}

/// Parse an RFC 8656 TURN Allocate Success response into a `TurnAllocation`.
pub fn parse_allocate_response(data: &[u8], expected_tx_id: &[u8; 12]) -> Option<TurnAllocation> {
    if data.len() < 20 {
        return None;
    }
    let msg_type = u16::from_be_bytes([data[0], data[1]]);
    let msg_len = u16::from_be_bytes([data[2], data[3]]) as usize;
    let cookie = u32::from_be_bytes([data[4], data[5], data[6], data[7]]);
    if msg_type != TURN_ALLOCATE_SUCCESS || cookie != STUN_MAGIC_COOKIE {
        return None;
    }
    if &data[8..20] != expected_tx_id || data.len() < 20 + msg_len {
        return None;
    }

    let mut offset = 20;
    let end = 20 + msg_len;
    let mut relayed_addr = None;
    let mut mapped_addr = None;
    let mut lifetime_secs = 600u32;

    while offset + 4 <= end {
        let attr_type = u16::from_be_bytes([data[offset], data[offset + 1]]);
        let attr_len = u16::from_be_bytes([data[offset + 2], data[offset + 3]]) as usize;
        offset += 4;
        if offset + attr_len > end {
            break;
        }
        let val = &data[offset..offset + attr_len];
        match attr_type {
            ATTR_XOR_RELAYED_ADDRESS => relayed_addr = parse_xor_ipv4(val),
            ATTR_XOR_MAPPED_ADDRESS => mapped_addr = parse_xor_ipv4(val),
            ATTR_LIFETIME if val.len() >= 4 => {
                lifetime_secs = u32::from_be_bytes([val[0], val[1], val[2], val[3]]);
            }
            _ => {}
        }
        offset += (attr_len + 3) & !3;
    }

    Some(TurnAllocation {
        relayed_addr: relayed_addr?,
        mapped_addr,
        lifetime_secs,
    })
}

/// Async TURN client opening a UDP socket and requesting a relay allocation (RFC 8656).
pub async fn allocate_relay(
    turn_server: SocketAddr,
    timeout: std::time::Duration,
) -> Result<(tokio::net::UdpSocket, TurnAllocation), std::io::Error> {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};

    let socket = tokio::net::UdpSocket::bind("0.0.0.0:0").await?;
    let mut h1 = RandomState::new().build_hasher();
    h1.write_u16(socket.local_addr()?.port());
    let a = h1.finish().to_be_bytes();
    let mut h2 = RandomState::new().build_hasher();
    h2.write_u32(std::process::id());
    let b = h2.finish().to_be_bytes();
    let mut tx_id = [0u8; 12];
    tx_id[0..8].copy_from_slice(&a);
    tx_id[8..12].copy_from_slice(&b[0..4]);

    let req = build_allocate_request(tx_id);
    socket.send_to(&req, turn_server).await?;

    let mut buf = [0u8; 512];
    let (n, _) = tokio::time::timeout(timeout, socket.recv_from(&mut buf))
        .await
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::TimedOut, "TURN allocate timed out"))??;

    let alloc = parse_allocate_response(&buf[..n], &tx_id)
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidData, "Invalid TURN response"))?;
    Ok((socket, alloc))
}

fn parse_xor_ipv4(val: &[u8]) -> Option<SocketAddr> {
    if val.len() < 8 || val[1] != 0x01 {
        return None;
    }
    let port = u16::from_be_bytes([val[2], val[3]]) ^ ((STUN_MAGIC_COOKIE >> 16) as u16);
    let cookie = STUN_MAGIC_COOKIE.to_be_bytes();
    let ip = Ipv4Addr::new(
        val[4] ^ cookie[0],
        val[5] ^ cookie[1],
        val[6] ^ cookie[2],
        val[7] ^ cookie[3],
    );
    Some(SocketAddr::new(IpAddr::V4(ip), port))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode_xor_addr(attr_type: u16, addr: SocketAddr) -> Vec<u8> {
        let mut out = Vec::with_capacity(12);
        out.extend_from_slice(&attr_type.to_be_bytes());
        out.extend_from_slice(&8u16.to_be_bytes());
        out.push(0);
        out.push(0x01);
        let xor_port = addr.port() ^ ((STUN_MAGIC_COOKIE >> 16) as u16);
        out.extend_from_slice(&xor_port.to_be_bytes());
        if let IpAddr::V4(v4) = addr.ip() {
            let cookie = STUN_MAGIC_COOKIE.to_be_bytes();
            let o = v4.octets();
            for i in 0..4 {
                out.push(o[i] ^ cookie[i]);
            }
        }
        out
    }

    #[test]
    fn test_turn_allocate_request_and_response() {
        let tx_id = [9u8; 12];
        let req = build_allocate_request(tx_id);
        assert_eq!(req.len(), 28);
        assert_eq!(u16::from_be_bytes([req[0], req[1]]), TURN_ALLOCATE_REQUEST);

        let relay: SocketAddr = "203.0.113.99:55000".parse().unwrap();
        let mapped: SocketAddr = "198.51.100.7:41234".parse().unwrap();
        let mut body = Vec::new();
        body.extend_from_slice(&encode_xor_addr(ATTR_XOR_RELAYED_ADDRESS, relay));
        body.extend_from_slice(&encode_xor_addr(ATTR_XOR_MAPPED_ADDRESS, mapped));
        body.extend_from_slice(&ATTR_LIFETIME.to_be_bytes());
        body.extend_from_slice(&4u16.to_be_bytes());
        body.extend_from_slice(&300u32.to_be_bytes());

        let mut resp = Vec::with_capacity(20 + body.len());
        resp.extend_from_slice(&TURN_ALLOCATE_SUCCESS.to_be_bytes());
        resp.extend_from_slice(&(body.len() as u16).to_be_bytes());
        resp.extend_from_slice(&STUN_MAGIC_COOKIE.to_be_bytes());
        resp.extend_from_slice(&tx_id);
        resp.extend_from_slice(&body);

        let alloc = parse_allocate_response(&resp, &tx_id).unwrap();
        assert_eq!(alloc.relayed_addr, relay);
        assert_eq!(alloc.mapped_addr, Some(mapped));
        assert_eq!(alloc.lifetime_secs, 300);
    }
}
