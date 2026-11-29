# sdp/ — Module Wiki

> SDP (Session Description Protocol, RFC 4566) parser and types.
> **Status: Complete.** ✅

---

## Overview

SDP is the protocol used to negotiate the media session parameters (codecs, IP addresses, ports, direction) within a SIP call. It travels as the **body** of SIP INVITE and 200 OK messages.

---

## Files

| File | Purpose |
|------|---------|
| `parser.rs` | nom-based SDP parser + serializer + `parse_sdp()` entry point |
| `types.rs` | `SessionDescription`, `MediaDescription`, `RtpMap` structs |

---

## Type Structure

```rust
SessionDescription {
    origin: String,                        // o= line
    session_name: String,                  // s= line
    connection: Option<ConnectionData>,    // c= line (session-level)
    attributes: Vec<(String, Option<String>)>,  // a= lines
    media_descriptions: Vec<MediaDescription>,
}

MediaDescription {
    media_type: String,     // "audio" | "video"
    port: u16,
    protocol: String,       // "RTP/AVP"
    formats: Vec<String>,   // payload types: ["0", "101"]
    connection: Option<ConnectionData>,
    attributes: Vec<(String, Option<String>)>,  // rtpmap, fmtp, direction
}
```

---

## Key Methods

| Method | Description |
|--------|-------------|
| `parse_sdp(bytes)` | Parse raw bytes into `SessionDescription` |
| `sdp.to_bytes()` | Serialize `SessionDescription` back to wire format |
| `media.rtpmaps()` | Extract all rtpmap attributes |
| `media.effective_address(session)` | Resolve media IP (falls back to session-level `c=` if no media-level `c=`) |
| `media.direction()` | Parse `a=sendrecv` / `a=sendonly` / `a=recvonly` / `a=inactive` |
| `media.port_zero_hold()` | `true` if port is 0 (legacy hold mechanism) |

---

## Example SDP

```
v=0
o=- 314159 314159 IN IP4 192.0.2.1
s=SIP Call
c=IN IP4 192.0.2.1
t=0 0
m=audio 40000 RTP/AVP 0 101
a=rtpmap:0 PCMU/8000
a=rtpmap:101 telephone-event/8000
a=fmtp:101 0-16
a=sendrecv
```

---

## Hold / Resume SDP Changes

| State | SDP Change |
|-------|-----------|
| Hold (local) | `a=sendonly` or `m=audio 0` (port zero) |
| Resume | `a=sendrecv` |
| Hold (remote) | Receive `a=recvonly` or `a=inactive` |

---

## Tests

- `test_parse_basic_sdp`
- `test_multiple_media_descriptions`
- `test_media_direction`
- `test_port_zero_hold`
- `test_rtpmap_extraction`
- `test_effective_address`
- `test_roundtrip_serialization`
- `test_sdp_with_opus_codec`
- `test_session_level_attributes`
- `test_sdp_missing_origin_fails`

---

*Last updated: 2026-08-12 — SDP parser, serializer, direction, hold, and codec negotiation all complete.*
