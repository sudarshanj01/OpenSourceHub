# sip-core — Crate Wiki

> The pure Rust protocol engine. All SIP, SDP, and RTP logic lives here.
> No language-specific code (no Python, Node, Go, FFI concerns).
> **Status: 100% Complete. Published to crates.io as `sip-core-2026 v0.1.1`.** ✅

---

## Module Map

```
src/
├── lib.rs           Crate root — declares all modules
├── error.rs         ParseError enum
├── types/           SIP data structures & serialization (SipRequest, SipResponse, Header, Method, SipUri, etc.)
├── parser/          nom-based parser (raw bytes → structured types)
├── transport/       Async UDP/TCP/TLS socket transports via tokio
├── transaction/     RFC 3261 transaction state machines & TransactionManager
├── sdp/             SDP body parser & types (SessionDescription, parse_sdp, rtpmap, codecs)
├── dialog/          RFC 3261 Dialog layer (Dialog, DialogId, DialogState, create_reinvite, create_refer)
├── auth/            RFC 2617 / RFC 3261 §22 Digest Authentication
├── agent/           High-level UserAgent engine (make_call, hangup, answer, hold, resume, transfer, register)
└── rtp/             RFC 3550 RTP/RTCP audio transport + RFC 4733 DTMF
```

---

## Completed Status

| Module | Feature | Status |
|--------|---------|--------|
| `parser/` | SIP message parser (requests, responses, all core headers) | ✅ Complete |
| `types/` | All data structures with serialization (`to_bytes()`) | ✅ Complete |
| `transport/udp.rs` | Async UDP socket via tokio | ✅ Complete |
| `transport/tcp.rs` | Async TCP socket via tokio | ✅ Complete |
| `transport/tls.rs` | TLS transport via tokio-rustls (for `sips:` URIs) | ✅ Complete |
| `transport/dns.rs` | DNS SRV resolution (RFC 3263) via hickory-resolver | ✅ Complete |
| `transaction/` | RFC 3261 INVITE + Non-INVITE client & server state machines | ✅ Complete |
| `sdp/` | SDP parser, serializer, codec/direction negotiation | ✅ Complete |
| `dialog/` | Dialog creation, CSeq tracking, re-INVITE, REFER | ✅ Complete |
| `auth/` | Digest auth (MD5, qop=auth), re-challenge handling | ✅ Complete |
| `agent/ua.rs` | UserAgent: make_call, answer, hangup, register, hold, resume, transfer | ✅ Complete |
| `rtp/packet.rs` | RFC 3550 RTP packet encode/decode | ✅ Complete |
| `rtp/rtcp.rs` | RFC 3550 RTCP Receiver Report | ✅ Complete |
| `rtp/codec.rs` | G.711 PCMU/PCMA encode/decode | ✅ Complete |
| `rtp/jitter.rs` | Jitter buffer | ✅ Complete |
| `rtp/session.rs` | RTP session: send/receive, DTMF | ✅ Complete |
| `rtp/dtmf.rs` | RFC 4733 DTMF payload generation (payload_type=101) | ✅ Complete |

---

## Test Suite

- **98 unit & integration tests**, all passing
- **4 doc-tests**, all passing
- Coverage: parser, transaction, transport, SDP, RTP, auth, dialog, UserAgent

---

## Module-Level Wikis

- [src/parser/WIKI.md](src/parser/WIKI.md)
- [src/types/WIKI.md](src/types/WIKI.md)
- [src/transport/WIKI.md](src/transport/WIKI.md)
- [src/transaction/WIKI.md](src/transaction/WIKI.md)
- [src/sdp/WIKI.md](src/sdp/WIKI.md)
- [src/dialog/WIKI.md](src/dialog/WIKI.md)
- [src/auth/WIKI.md](src/auth/WIKI.md)
- [src/rtp/WIKI.md](src/rtp/WIKI.md)

---

*Last updated: 2026-08-12 — All phases complete. Published as `sip-core-2026 v0.1.1` on crates.io.*
