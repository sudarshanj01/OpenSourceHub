# Decision 008: Opt-In SRTP SDES Offer Builder, G.711 Transcoding & 1k-Task Scale Test

- **Date:** 2026-12-12
- **Files:** `src/rtp/codec.rs`, `src/agent/ua.rs`, `src/engine/mod.rs`

## Why This Decision Was Taken
1. **Opt-In SRTP Offer (`UserAgent::build_srtp_offer`):** Per Decision 007, plain RTP stays the zero-config default. Callers needing encrypted carrier trunks explicitly generate an `RTP/SAVP` SDES offer + `SrtpContext` via `build_srtp_offer()`.
2. **Zero-Dep G.711 Transcoding (`transcode_g711_payload`):** Reuses existing pure-Rust `PCMU`/`PCMA` tables so relays can bridge US (`PCMU`) and EU/India (`PCMA`) endpoints with no C libraries.
3. **Concurrency Verification:** Added `test_sip_engine_1000_concurrent_registrations` confirming 1,000 concurrent Tokio registrations & lookups complete cleanly with zero deadlocks.
