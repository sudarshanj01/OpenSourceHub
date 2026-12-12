# Decision 014: Completing the 6-System Deep Engineering Batch

- **Date:** 2026-12-12
- **Files:** `transport/ice.rs`, `transport/turn.rs`, `rtp/g722.rs`, `rtp/video.rs`, `rtp/dtls.rs`, `rtp/dsp.rs`, `engine/store.rs`, `tests/live_carrier.rs`

## Why Each System Was Built This Way (Zero Forced C Deps, Opt-In)
1. **Active ICE & Async TURN:** Real STUN Binding connectivity checks (`IceAgent::check_connectivity`) and async `turn::allocate_relay()` for symmetric NATs.
2. **Pure-Rust G.722-style Wideband Codec:** 2-band ADPCM (`16 kHz PCM16 <-> 64 kbps`, PT 9) with zero C dependencies. (`Opus` remains optional to preserve zero-C-compiler installs.)
3. **DTLS-SRTP Framing & Key Export:** `DtlsRecordHeader` + RFC 5705 `EXTRACTOR-dtls_srtp` derivation feeding directly into our RFC 3711 `SrtpContext`.
4. **DSP & Video RTP:** Pure-Rust `NoiseSuppressor`, NLMS `EchoCanceller` (AEC), `VP8` (RFC 7741), and `H.264` NALU/FU-A (RFC 6184) packetizers/depacketizers.
5. **Persistent `FileLocationStore`:** Zero-dep file-backed `LocationStore` surviving restarts out of the box alongside the trait for Redis/PostgreSQL.
6. **Live Carrier Harness:** Env-driven `tests/live_carrier.rs` (`--ignored`) with zero hardcoded credentials for Asterisk, FreePBX, Twilio, and Telnyx.
