# transport/ — Module Wiki

> Async network transports for SIP signaling.
> **Status: UDP + TCP + TLS all complete. DNS SRV resolution complete.** ✅

---

## Files

| File | Purpose | Status |
|------|---------|--------|
| `udp.rs` | UDP transport (`UdpTransport`) | ✅ Complete |
| `tcp.rs` | TCP transport (`TcpTransport`) | ✅ Complete |
| `tls.rs` | TLS transport (`TlsTransport`) for `sips:` URIs | ✅ Complete |
| `dns.rs` | DNS SRV resolution (RFC 3263) via hickory-resolver | ✅ Complete |

---

## DNS Resolution (`dns.rs`)

Implements RFC 3263 to resolve a SIP URI to a list of `SocketAddr` targets:

1. If a port is already in the URI → use A/AAAA record directly (no SRV lookup)
2. If no port → query `_sip._udp.<host>` (or `_sips._tcp`) SRV records
3. Sort by SRV priority and weight
4. Fall back to A/AAAA record if no SRV records found

```rust
let resolver = DnsResolver::new().await?;
let addrs = resolver.resolve_sip_target(&host, port, scheme, transport).await?;
```

---

## UDP Transport (`udp.rs`)

```rust
let (tx, rx) = UdpTransport::bind("127.0.0.1:5060").await?;
tx.send(message.to_bytes(), dest_addr).await?;
let (raw_bytes, from_addr) = rx.recv().await?;
```

- Non-blocking async tokio UDP socket
- Malformed messages logged and ignored (no crash)
- Verified by `test_udp_send_receive_request`, `test_udp_send_receive_response`, `test_udp_malformed_data_ignored`

---

## TCP Transport (`tcp.rs`)

```rust
let tcp = TcpTransport::connect("127.0.0.1:5060").await?;
tcp.send(message.to_bytes()).await?;
```

- Async tokio TcpStream
- Length-delimited framing via `Content-Length` header

---

## TLS Transport (`tls.rs`)

```rust
let tls = TlsTransport::connect("sip.carrier.com:5061").await?;
tls.send(message.to_bytes()).await?;
```

- Uses `tokio-rustls` with `rustls-native-certs` for system certificate trust
- Automatically selected when URI scheme is `sips:`

---

*Last updated: 2026-08-12 — UDP, TCP, TLS, and DNS SRV all complete.*
