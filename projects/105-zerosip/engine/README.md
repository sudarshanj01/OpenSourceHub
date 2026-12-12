# ZeroSIP — Pure-Rust SIP, RTP, Voice AI & Scale Engine

A zero-C-compiler, memory-safe **SIP, SDP, RTP, Voice AI, and scalable Proxy/Media engine** written in Rust (`tokio`), with prebuilt packages for **Python (`PyO3`)**, **Node.js (`napi-rs`)**, **Go (`cgo`)**, and **C FFI** (Java, C, C++, Zig, Ruby, C#).

- **No PJSIP / C++ build pain** — prebuilt wheels & native addons (`pip install zerosip` / `npm install zerosip`) for Linux, macOS, and Windows.
- **No global singletons** — run multiple isolated `UserAgent` or multi-IP `SipEngine` instances in one process.
- **Strictly opt-in, zero bloat** — basic calling takes 5 lines; enable STUN, ICE, TURN, SRTP/DTLS, DSP, rate limits, and relays only when needed.
- **Headless-first for Voice AI & VoIP** — no ALSA/sound card required; direct RTP frames, `PCMU`/`PCMA`, and built-in `8 kHz ↔ 16/24/48 kHz` PCM resampling.
- **Kamailio + RTPEngine layer** — multi-IP `SipEngine` registrar/proxy router and bidirectional `MediaRelaySession` with live audio tapping.

> **Full Documentation Portal (AWS-style docs):** [Open ZeroSIP Developer Guide](https://htmlpreview.github.io/?https://github.com/sudarshanj01/OpenSourceHub/blob/main/projects/105-zerosip/docs/index.html)

---

## Installation

### Python
```bash
pip install zerosip
```

### Node.js / TypeScript
```bash
npm install zerosip
```

### Go
```bash
go get github.com/sudarshanj01/OpenSourceHub/projects/105-zerosip/engine/sip-go@v1.0.0
```

---

## Quickstart (Python)

```python
import sip_python as sip

ua = sip.UserAgent("127.0.0.1:0")
print("Listening on:", ua.local_addr)

# Place an outgoing call (auto-binds RTP socket and negotiates SDP)
call_key = ua.make_call("sip:bob@127.0.0.1:5060", None)
print("Call transaction key:", call_key)

while True:
    event = ua.poll_event(100)
    if not event:
        continue
    if event["type"] == "IncomingCall":
        ua.answer(event["call_id"], None)
    elif event["type"] == "CallAnswered":
        cid = event["call_id"]
        # Send encoded PCMU audio or wideband 16kHz PCM (auto-resampled to 8kHz)
        ua.send_audio_frame(cid, bytes([0x7F] * 160), 160)
        ua.send_pcm_audio(cid, [1000] * 320, 16000)
        ua.send_dtmf(cid, "5", 160)
        # ua.hold(cid) / ua.resume(cid) / ua.transfer(cid, "sip:carol@...")
        ua.hangup(cid)
    elif event["type"] == "MessageReceived":
        print("SMS:", event["from"], event["body"])
    elif event["type"] in ("CallHungUp", "CallFailed"):
        break
```

### Opt-In Asyncio Wrapper (`zerosip_async.py`)

```python
import asyncio
import sip_python as sip
from zerosip_async import iter_events

async def main():
    ua = sip.UserAgent("0.0.0.0:0")
    async for event in iter_events(ua):
        if event["type"] == "IncomingCall":
            ua.answer(event["call_id"], None)

asyncio.run(main())
```

---

## Complete Feature Set (`v1.0.x`)

### SIP Signaling & Security (Default)
- `INVITE`, `180 Ringing`, `200 OK`, `ACK`, `BYE`, `CANCEL` (`487`), `REFER` (blind & RFC 3891 attended `Replaces`), `REGISTER` (auto-refresh at ~80% of expiry)
- Symmetric dialogs (`Record-Route` → `Route` preservation/reversal), in-dialog TCP/TLS `Via` selection
- Digest Authentication (`401`/`407`, legacy + `qop="auth"`, `is_stale_nonce`) via `make_call_with_auth`
- `OPTIONS` keepalive & auto-reply `200 OK` (`Allow`), `UPDATE`, `PRACK`, `SUBSCRIBE`, `NOTIFY`, `Session-Expires` (RFC 4028)
- `SIP MESSAGE` (RFC 3428 SMS/IM) via `send_message` / `MessageReceived`
- UDP, TCP, TLS (`tokio-rustls`), and DNS SRV (`hickory-resolver`)

### Media, Codecs, Video & Voice AI DSP
- **Audio (default):** `PCMU`, `PCMA`, `PCMU↔PCMA` transcoding, `8 ↔ 16/24/48 kHz` PCM16 resampling (`send_audio_frame`, `send_pcm_audio`), RFC 4733 DTMF (`send_dtmf`)
- **Wideband & DSP (opt-in, pure Rust):** `G.722`-style wideband codec (PT 9), adaptive `JitterBuffer` (`u16` wrap fix, PLC, telemetry), `VadDetector`, `NoiseSuppressor`, NLMS `EchoCanceller` (AEC), `mix_pcm16_frames`
- **Video RTP (opt-in, pure Rust):** `VP8` (RFC 7741) and `H.264` FU-A (RFC 6184) packetizers/depacketizers
- **Opus:** Kept optional (`CodecKind::Opus` metadata included) to avoid requiring a C `libopus` compiler

### NAT Traversal & Media Encryption (Opt-In)
- Zero-packet outbound local IP auto-detection (avoids advertising `0.0.0.0`) + RFC 5389 `STUN` (`discover_public_ip`, `set_public_ip`)
- RFC 8445 `ICE` connectivity checks & RFC 8656 async `TURN` relay allocation
- Pure-Rust `SRTP` (RFC 3711 AES-128-CM + constant-time HMAC-SHA1-80 + 64-packet anti-replay) & `DTLS-SRTP` key export (RFC 5705 / 5764)

### Scale Layer — Kamailio + RTPEngine Replacement (Opt-In)
- Multi-IP `SipEngine` (no global singletons), registrar/location table, stateful proxy forwarder
- Bidirectional symmetric `MediaRelaySession` with live `RelayAudioTap` for Voice AI / recording
- `TrunkDispatcher` (priority round-robin + failover), per-IP `RateLimiter`, `EngineMetrics` (Prometheus text), `LocationStore` / `FileLocationStore`, and `CallTraceBuffer`

---

## Documentation, Verification & Open Source

- **Interactive Docs:** https://htmlpreview.github.io/?https://github.com/sudarshanj01/OpenSourceHub/blob/main/projects/105-zerosip/docs/index.html
- **C FFI / Multi-Language Binaries:** `libsip_ffi.{so,dylib,dll}` + `sip_ffi.h` on [GitHub Releases](https://github.com/sudarshanj01/OpenSourceHub/releases)
- **Source Code, ADRs & PRs:** https://github.com/sudarshanj01/OpenSourceHub/tree/main/projects/105-zerosip

*(Note: Automated tests pass locally—148 tests including unit, E2E audio, hostile-input fuzzing, and C ABI checks. Run `tests/live_carrier.rs` with your own trunk credentials before paid production traffic.)*

ZeroSIP is open source and welcomes senior SIP/RTP contributors and PRs.  
Licensed under **MIT OR Apache-2.0**.
