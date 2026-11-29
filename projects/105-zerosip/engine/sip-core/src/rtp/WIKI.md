# rtp/ — Module Wiki

> RFC 3550 RTP/RTCP audio transport and RFC 4733 DTMF generation.
> **Status: Complete.** ✅

---

## Files

| File | Purpose | Status |
|------|---------|--------|
| `packet.rs` | RTP packet serialization / deserialization | ✅ Complete |
| `rtcp.rs` | RTCP Receiver Report encode/decode | ✅ Complete |
| `codec.rs` | G.711 PCMU/PCMA encode/decode | ✅ Complete |
| `jitter.rs` | Jitter buffer (reorder, hold, release) | ✅ Complete |
| `session.rs` | RTP session: send/receive + DTMF dispatch | ✅ Complete |
| `dtmf.rs` | RFC 4733 DTMF payload generation | ✅ Complete |

---

## RTP Packet Structure (`packet.rs`)

```
 0                   1                   2                   3
 0 1 2 3 4 5 6 7 8 9 0 1 2 3 4 5 6 7 8 9 0 1 2 3 4 5 6 7 8 9 0 1
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
|V=2|P|X|  CC   |M|     PT      |       sequence number         |
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
|                           timestamp                           |
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
|           synchronization source (SSRC) identifier           |
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
|                            payload                            |
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
```

---

## DTMF (`dtmf.rs`)

Implements RFC 4733. The `create_dtmf_payload(digit, duration, end)` function converts a character (`'0'`–`'9'`, `'*'`, `'#'`) into a binary 4-byte payload.

```
 0                   1                   2                   3
 0 1 2 3 4 5 6 7 8 9 0 1 2 3 4 5 6 7 8 9 0 1 2 3 4 5 6 7 8 9 0 1
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
|  event code   |E R| volume    |          duration             |
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
```

- **Payload type:** 101 (hardcoded, standard for telephone-event)
- **Volume:** 10 dBm0 (fixed)
- **Used by:** `UserAgent::send_dtmf(call_id, digit, duration_ms)` and `RtpSession::send_dtmf()`

---

## Codec (`codec.rs`)

| Codec | Payload Type | Sample Rate | Description |
|-------|-------------|-------------|-------------|
| PCMU (G.711 µ-law) | 0 | 8 kHz | North American standard |
| PCMA (G.711 A-law) | 8 | 8 kHz | European standard |

Both codecs encode 16-bit linear PCM samples to/from 8-bit compressed bytes.

---

## RTP Session (`session.rs`)

```rust
let session = RtpSession::new(local_addr, ssrc, payload_type).await?;
session.send_audio(pcm_samples, dest_addr).await?;
session.send_dtmf('5', 160, dest_addr).await?;
let packet = session.recv().await?;
```

---

## Jitter Buffer (`jitter.rs`)

Stores out-of-order RTP packets by sequence number and releases them in order when a configurable depth is reached. Handles duplicate detection and late-packet dropping.

---

*Last updated: 2026-08-12 — DTMF (RFC 4733), jitter buffer, G.711 codec all complete.*
