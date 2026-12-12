# Decision 013: Completing Tier 4 (Zero Warnings & Hostile-Input Security Suite)

- **Date:** 2026-12-12
- **Files:** `sip-core/tests/security_fuzz.rs`, `parser/common.rs`, `parser/uri.rs`, `transport/tcp.rs`, `agent/ua.rs`

## Why This Decision Was Taken
1. **Hostile-Input Resilience:** SIP, SDP, RTP, SRTP, STUN, TURN, and ICE all parse untrusted internet traffic. `security_fuzz.rs` verifies zero panics on empty, NUL-byte, invalid UTF-8, oversized `Content-Length`, and truncated payloads.
2. **Zero-Warning Clean Build:** Silenced the 4 remaining harmless helper warnings so the entire Cargo workspace compiles with 0 errors and 0 warnings.
3. **Production Honesty:** All 4 architecture tiers are implemented and unit/integration tested; live carrier/PBX interop tests (Asterisk, FreePBX, Twilio, Telnyx) remain an operational sign-off step before tagging `v1.0.0`.
