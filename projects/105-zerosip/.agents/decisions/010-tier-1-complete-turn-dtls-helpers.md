# Decision 010: Completing Tier 1 (TURN Framing, DTLS-SRTP SDP Helpers & Stale-Nonce Check)

- **Date:** 2026-12-12
- **Files:** `src/transport/turn.rs`, `src/rtp/srtp.rs`, `src/agent/auth.rs`

## Why This Decision Was Taken
Closes the final Tier 1 checklist items cleanly with zero new dependencies and strict opt-in modularity (Decision 007):
1. **TURN Allocate Framing (`transport/turn.rs`):** RFC 8656 UDP relay allocation request/response parsing (`XOR-RELAYED-ADDRESS`, `XOR-MAPPED-ADDRESS`, `LIFETIME`).
2. **DTLS-SRTP SDP Detection & Fingerprint Helper (`rtp/srtp.rs`):** Ready for WebRTC gateways alongside our full RFC 3711 SDES `SRTP` crypto implementation.
3. **Stale-Nonce Helper (`agent/auth.rs`):** `is_stale_nonce()` lets callers cleanly distinguish expired nonces from wrong passwords.
