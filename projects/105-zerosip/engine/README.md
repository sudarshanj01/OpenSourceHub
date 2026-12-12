# ZeroSIP — Pure-Rust SIP, RTP & Voice AI Media Engine

A zero-C-compiler, memory-safe SIP, SDP, RTP, and scalable Proxy/Media engine written in Rust (`tokio`), with native packages for **Python (`PyO3`)**, **Node.js (`napi-rs`)**, **Go (`cgo`)**, and **C FFI**.

- **No PJSIP / C++ build pain** — prebuilt wheels & native addons (`pip install zerosip` / `npm install zerosip`).
- **No global singletons** — run multiple isolated `UserAgent` or multi-IP `SipEngine` instances in one process.
- **Headless-first for Voice AI & VoIP** — direct RTP frames, `PCMU`/`PCMA`, and built-in `8 kHz ↔ 16/24/48 kHz` PCM resampling.
- **Kamailio + RTPEngine foundations** — multi-IP `SipEngine` registrar/proxy router and bidirectional `MediaRelaySession` with live audio tapping.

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

---

## Quickstart (Python)

```python
import time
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
        # Send encoded PCMU audio or 16kHz PCM (auto-resampled to 8kHz)
        ua.send_audio_frame(event["call_id"], bytes([0x7F] * 160), 160)
        ua.send_dtmf(event["call_id"], "5", 160)
    elif event["type"] == "AudioFrame":
        print(f"Got {len(event['payload'])} RTP bytes (PT={event['payload_type']})")
    elif event["type"] in ("CallHungUp", "CallFailed"):
        break
```

---

## What’s Included (`v0.2.x` Alpha/Beta)

- **SIP Signaling & Security**: `nom` parser/serializer, RFC 3261 transactions & symmetric dialogs (`Record-Route` → `Route`), UDP/TCP/TLS (`tokio-rustls`), DNS SRV (`hickory-resolver`), `401`/`407` Digest auth, `REGISTER` auto-refresh, `CANCEL` (`487`), `REFER` transfer, re-INVITE hold/resume, RFC 3581 `rport`, RFC 5389 STUN client.
- **Media & Voice AI**: Wired `RtpSession`, automatic SDP offer/answer, `PCMU` + `PCMA` codecs, `8 kHz ↔ 16/24/48 kHz` PCM resampler, RFC 4733 DTMF, `AudioFrame` events.
- **Scale Layer (Rust core)**: Multi-IP `SipEngine` (registrar + proxy forwarder) and `MediaRelaySession` (symmetric RTP relay + live `RelayAudioTap`).

*(Roadmap before `v1.0`: live carrier trunk interop, `SRTP`/`DTLS-SRTP`, pure-Rust `Opus`, and native async `asyncio`/`Promise` wrappers.)*

---

## Open Source & Contributions

Source code, architecture notes, and PRs: https://github.com/sudarshanj01/OpenSourceHub/tree/main/projects/105-zerosip  
ZeroSIP is open source and welcomes senior SIP/RTP contributors and PRs.  
Licensed under **MIT OR Apache-2.0**.
