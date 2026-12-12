# ZeroSIP

Pure-Rust, zero-C-compiler SIP, SDP, RTP, Voice AI, and scalable Proxy/Media engine with prebuilt bindings for **Node.js**, **Python**, **Go**, and **C FFI (Java, C, C++, Zig, Ruby, C#)**.

📖 **[Open the Live Interactive Documentation](https://sudarshanj01.github.io/OpenSourceHub/)** *(fallback instant preview: [htmlpreview](https://htmlpreview.github.io/?https://github.com/sudarshanj01/OpenSourceHub/blob/main/projects/105-zerosip/docs/index.html) · source: [`docs/index.html`](docs/index.html))*

---

## Install

| Language | Install | Link |
| :--- | :--- | :--- |
| **Node.js / TS** | `npm install zerosip` | [npmjs.com/package/zerosip](https://www.npmjs.com/package/zerosip) |
| **Python** | `pip install zerosip` | [pypi.org/project/zerosip](https://pypi.org/project/zerosip/) |
| **Go** | `go get github.com/sudarshanj01/OpenSourceHub/projects/105-zerosip/engine/sip-go@v0.2.3` | [`engine/sip-go/README.md`](engine/sip-go/README.md) |
| **Java / C / C++ / Zig** | Download `libsip_ffi.{so,dylib,dll}` + `sip_ffi.h` | [GitHub Releases](https://github.com/sudarshanj01/OpenSourceHub/releases) · [`engine/sip-ffi/README.md`](engine/sip-ffi/README.md) |

---

## Core Principle: Strictly Opt-In

Simple callers only touch `UserAgent` (5 lines of code). Every advanced feature is opt-in:

- **Default:** SIP calling (`INVITE`, `re-INVITE`, `ACK`, `BYE`, `CANCEL`, `REFER`, `REGISTER` auto-refresh), symmetric dialogs (`Record-Route` → `Route`), in-dialog TCP/TLS `Via`, Digest `qop="auth"`, `OPTIONS`/`UPDATE`/`PRACK`/`SUBSCRIBE`/`NOTIFY`, `PCMU`/`PCMA`, `8 ↔ 16/24/48 kHz` resampling, RFC 4733 DTMF.
- **Opt-In:** `STUN` + outbound IP, `ICE` connectivity checks, async `TURN` allocate, pure-Rust `SRTP` (RFC 3711) & `DTLS-SRTP` key export, `G.722` wideband codec, `JitterBuffer` + PLC, `VadDetector`, `NoiseSuppressor`, NLMS `EchoCanceller` (AEC), `mix_pcm16_frames`, `VP8`/`H.264` video RTP, `SIP MESSAGE`, attended `REFER` (`Replaces`), `AsyncUserAgent` / `zerosip_async.py`.
- **Opt-In Scale Layer:** Multi-IP `SipEngine`, symmetric `MediaRelay` + Voice AI audio tap, `TrunkDispatcher`, per-IP `RateLimiter`, `EngineMetrics` (Prometheus), `LocationStore` trait + `FileLocationStore`, `CallTraceBuffer`.

---

## Verify & Test

```bash
cd engine
cargo test --workspace   # 148 tests passed, 0 warnings, 0 errors

# Optional live carrier test (Asterisk / FreePBX / Twilio / Telnyx):
ZEROSIP_CARRIER_URI=sip:sip.provider.com \
ZEROSIP_AOR=sip:alice@sip.provider.com \
ZEROSIP_CARRIER_USER=alice \
ZEROSIP_CARRIER_PASS=secret \
ZEROSIP_TARGET_URI=sip:echo@sip.provider.com \
cargo test -p sip-core-2026 --test live_carrier -- --ignored --nocapture
```

---

## Open Source & Contributions

ZeroSIP is open source under **MIT OR Apache-2.0**.  
Senior SIP/RTP engineers and contributors are welcome to take control or ownership of this project — please submit all changes via **Pull Request (PR)**.

See [`docs/index.html`](docs/index.html) for full docs, [`agent.md`](agent.md) for project context, and [`agent/decisions/`](agent/decisions/) for all architectural decisions (`001`–`014`).
