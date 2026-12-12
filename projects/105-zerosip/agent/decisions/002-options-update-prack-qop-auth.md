# Decision 002: Digest `qop="auth"`, `OPTIONS` Keepalive, `UPDATE`, `PRACK` & Session Timers

- **Date:** 2026-12-12
- **Files:** `engine/sip-core/src/agent/auth.rs`, `ua.rs`, `sip-node`, `sip-python`, `sip-ffi`, `sip-go`

## Why This Decision Was Taken
1. **`qop="auth"` Mandatory for Modern Carriers:** Asterisk PJSIP, Kamailio, Twilio, and Telnyx almost always send `qop="auth"` in `401`/`407` challenges. Legacy RFC 2617 `MD5(HA1:nonce:HA2)` alone fails auth on those trunks.
2. **`OPTIONS` Auto-Reply + `send_options()`:** Carriers ping endpoints with `OPTIONS` and mark trunks unreachable if they don't receive `200 OK` with an `Allow` header.
3. **`UPDATE` / `PRACK` / `Session-Expires`:** Prevents early-media call failures and 15–30 minute mid-call drops on real SIP trunks.
4. **Uniform Exposure:** Exposed `send_options` and `set_public_ip` across all 4 language bindings so no binding lags behind `sip-core`.
