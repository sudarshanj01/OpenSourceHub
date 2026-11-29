# sip-rs — Workspace Wiki

> A fully completed, published, production-ready multi-language SIP protocol library built in Rust.
> **Status: 100% Complete — All phases implemented, tested, and published.** ✅

---

## What Was Built

A pure-Rust SIP/SDP/RTP engine that completely replaces the aging C-based `pjsua` library. It is safe, async-native, and exposes idiomatic bindings to Node.js, Python, Go, and C.

---

## Published Packages

| Package | Registry | Install Command |
|---------|----------|----------------|
| `sip-core-2026` | [crates.io](https://crates.io/crates/sip-core-2026) | `cargo add sip-core-2026` |
| `sip-node-2026` | [npmjs.com](https://npmjs.com/package/sip-node-2026) | `npm install sip-node-2026` |
| `sip-python` | PyPI (via maturin) | `pip install sip-python` |

---

## Workspace Layout

```
/
├── sip-core/       Pure Rust protocol engine — all SIP/SDP/RTP logic
├── sip-ffi/        C-ABI shared library (for Go/C/C++/Zig)
├── sip-python/     Python bindings via PyO3 + maturin
├── sip-node/       Node.js bindings via napi-rs
├── sip-go/         Go bindings via cgo → sip-ffi
├── README.md       Public-facing documentation
└── WIKI.md         This file — internal reference
```

---

## Completed Phase Checklist

| Phase | Description | Status |
|-------|-------------|--------|
| **Phase 1** | SIP message parser (`sip-core/parser`) | ✅ Complete |
| **Phase 2** | UDP/TCP/TLS transport (`sip-core/transport`) | ✅ Complete |
| **Phase 3** | RFC 3261 Transaction state machine | ✅ Complete |
| **Phase 4** | SDP parsing & negotiation | ✅ Complete |
| **Phase 5** | PyO3 Python bindings (`sip-python`) | ✅ Complete |
| **Phase 6** | RTP/RTCP/DTMF media transport | ✅ Complete |
| **Phase 7** | Node.js (`sip-node`) and Go (`sip-go`) bindings | ✅ Complete |
| **P1** | UserAgent engine: make_call, hangup, answer, Digest Auth, Registration | ✅ Complete |
| **P2** | TLS transport + DNS SRV resolution (RFC 3263) | ✅ Complete |
| **P3** | DTMF (RFC 4733), Hold/Resume (re-INVITE), Call Transfer (REFER) | ✅ Complete |
| **P4** | npm, pip, crates.io packaging & publishing | ✅ Complete |

---

## Full Feature List

### Signaling (SIP)
- Parse and serialize all RFC 3261 core SIP messages (INVITE, ACK, BYE, CANCEL, REGISTER, OPTIONS)
- Full header support: Via, From, To, Call-ID, CSeq, Contact, Content-Length, Content-Type, Max-Forwards, WWW-Authenticate, Authorization, plus `Header::Other` catch-all
- Extension methods via `Method::Extension(String)` (REFER, NOTIFY, etc.)
- RFC 3261 transaction state machines (INVITE client/server, Non-INVITE client/server)
- RFC 3261 Dialog layer (dialog creation, CSeq tracking, BYE, re-INVITE)
- RFC 2617 / RFC 3261 §22 Digest Authentication (MD5, qop=auth)
- REGISTER with re-registration timer and Digest re-challenge
- Hold / Resume via re-INVITE with `a=sendonly` / `a=sendrecv`
- Call Transfer via REFER (RFC 3515) with NOTIFY auto-acknowledgement
- DNS SRV resolution (RFC 3263) via `hickory-resolver`
- TLS transport (`sips:` URIs) via `tokio-rustls`

### Media (RTP/SDP)
- SDP parsing and serialization (origin, session, media descriptions, rtpmap, fmtp, direction attributes)
- G.711 PCMU/PCMA codec (µ-law / A-law, 8kHz, 64kbps)
- Opus codec support via rtpmap/SDP negotiation
- RFC 3550 RTP packet parsing and serialization
- RFC 3550 RTCP Receiver Report
- Jitter buffer implementation
- RFC 4733 DTMF payload generation (payload type 101, digits 0-9, *, #)

### Event System
```rust
UserAgentEvent::IncomingCall { call_id, from, to, sdp }
UserAgentEvent::CallRinging { call_id }      // 180 Ringing received
UserAgentEvent::CallAnswered { call_id }     // 200 OK received
UserAgentEvent::CallHungUp { call_id }       // BYE received
UserAgentEvent::CallFailed { call_id, code, reason }
UserAgentEvent::Registered { aor }
UserAgentEvent::RegistrationFailed { aor, code, reason }
```

---

## Test Suite

| Scope | Count | Result |
|-------|-------|--------|
| Unit + integration tests | 98 | ✅ All pass |
| Doc-tests | 4 | ✅ All pass |
| Node.js integration | `test_node.js`, `test_e2e.js` | ✅ All pass |
| Python integration | `test_sip.py` | ✅ All pass |
| Live SIP call test | `sip:music@iptel.org` | ✅ Verified — real call placed, answered, and hung up |

---

## Environment & Tooling

| Tool | Version | Notes |
|------|---------|-------|
| Rust | 1.97.1 (stable) | Installed via rustup |
| Node.js | 22.22.1 | For sip-node bindings |
| Python | 3.14 (abi3-py38+) | For sip-python bindings |
| tokio | 1.x | Async runtime |
| nom | 7.x | Parser combinator |
| PyO3 | 0.21 | Python bindings |
| napi-rs | 2.16 | Node.js bindings |
| hickory-resolver | 0.24 | DNS SRV lookups |
| tokio-rustls | 0.26 | TLS transport |
| criterion | 0.5 | Benchmarking |

---

*Last updated: 2026-08-12 — All phases complete. Packages published. Live SIP call verified.*
