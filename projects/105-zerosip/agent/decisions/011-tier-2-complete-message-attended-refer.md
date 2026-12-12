# Decision 011: Completing Tier 2 (SIP MESSAGE, Attended Transfer, SUBSCRIBE & Codec Metadata)

- **Date:** 2026-12-12
- **Files:** `src/agent/ua.rs`, `src/dialog/dialog.rs`, `src/rtp/codec.rs`, `sip-node`, `sip-python`, `sip-ffi`

## Why This Decision Was Taken
Completes Tier 2 while preserving the zero-C-compiler & opt-in architecture (Decision 007):
1. **`SIP MESSAGE` (RFC 3428) & `SUBSCRIBE`:** Enables instant messaging/SMS and presence acks across Rust, Node.js, Python, and C FFI (`MessageReceived` escaped in C FFI JSON).
2. **Attended Transfer (`Replaces`, RFC 3891):** `Dialog::create_attended_refer()` constructs the standard `Refer-To: <uri?Replaces=...>` header.
3. **Codec Negotiation Metadata (`CodecKind`):** Recognizes `PCMU`, `PCMA`, `G722`, `Opus`, and `telephone-event` clock rates & payload types without pulling `libopus` C builds.
