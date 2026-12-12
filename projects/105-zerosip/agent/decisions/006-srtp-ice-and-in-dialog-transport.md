# Decision 006: Pure-Rust SRTP (RFC 3711), ICE Candidates (RFC 8445) & In-Dialog Transport

- **Date:** 2026-12-12
- **Files:** `engine/sip-core/Cargo.toml`, `src/rtp/srtp.rs`, `src/transport/ice.rs`, `src/dialog/dialog.rs`

## Why This Decision Was Taken
1. **Zero-C-Compiler SRTP:** Added pure-Rust `aes`, `ctr`, `hmac`, `sha1`, and `base64` crates (zero `libsrtp` / C compiler dependency) to implement real RFC 3711 `AES_CM_128_HMAC_SHA1_80` key derivation, payload encryption/decryption, constant-time HMAC-SHA1-80 verification, 64-packet replay protection, and SDES `a=crypto:` parse/format.
2. **ICE Candidate Foundation:** Added RFC 8445 priority calculation, `host`/`srflx`/`relay` candidate gathering, and SDP `a=candidate:` round-trip parsing/rendering in `transport/ice.rs`.
3. **In-Dialog TCP/TLS Selection:** `Dialog::preferred_transport()` replaces hardcoded `Transport::Udp` in `ACK`, `BYE`, `re-INVITE`, and `REFER` so `sips:` and `;transport=tcp` / `;transport=tls` dialogs advertise the right `Via` transport.
