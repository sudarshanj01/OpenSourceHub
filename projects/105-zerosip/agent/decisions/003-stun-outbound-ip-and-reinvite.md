# Decision 003: Outbound/STUN IP Advertising & In-Dialog `re-INVITE` Handling

- **Date:** 2026-12-12
- **Files:** `engine/sip-core/src/agent/ua.rs`, `sip-node`, `sip-python`

## Why This Decision Was Taken
1. **`0.0.0.0` SDP Live-Call Failure:** Testing `sip:music@iptel.org` over the public internet reached `200 OK` but received zero RTP audio because binding `0.0.0.0:0` leaked `c=IN IP4 0.0.0.0` into SDP. Added `set_public_ip()`, `discover_public_ip(stun_server)`, and zero-packet OS routing lookup (`advertised_ip_for()`).
2. **Mid-Dialog `re-INVITE` Bug:** Testing `hold()`/`resume()` revealed `handle_tm_event` treated in-dialog `re-INVITE`s as new calls (sending `180 Ringing` + duplicate `IncomingCall`). It now replies directly with `200 OK` and updated SDP direction (`recvonly`/`inactive`/`sendrecv`).
