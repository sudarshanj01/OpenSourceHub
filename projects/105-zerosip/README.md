# ZeroSIP — Pure-Rust SIP, RTP & Scalable Media Engine

> A zero-C-compiler, memory-safe SIP, SDP, RTP, and Proxy/Media engine written in Rust (`tokio`), with native bindings for **Node.js (`napi-rs`)**, **Python (`PyO3`)**, **Go (`cgo`)**, and **C FFI**.  
> Designed to replace **PJSIP / PJSUA** and eliminate the **Kamailio + RTPEngine** operational split for both real-time Voice AI pipelines and high-concurrency VoIP infrastructure.

---

## 🤝 Open Source & Open Ownership (Maintainers Welcome)

**ZeroSIP is 100% open source and open for community stewardship.**  
If you are a senior engineer, VoIP/telecom architect, or contributor who deeply understands SIP, RTP, NAT traversal, or media engines:

- **You can take control—and even take ownership—of this project.**
- It is completely open to any kind of changes, refactors, feature additions, or architectural improvements.
- **Always make a Pull Request (PR)** with clear descriptions and tests so every change can be reviewed cleanly.

---

## 📦 Install / Distribution

| Language | Package / Source | Install |
| :--- | :--- | :--- |
| **Node.js / TS** | [npmjs.com/package/zerosip](https://www.npmjs.com/package/zerosip) | `npm install zerosip` |
| **Python** | [pypi.org/project/zerosip](https://pypi.org/project/zerosip/) | `pip install zerosip` |
| **Go** | [`engine/sip-go`](engine/sip-go/README.md) | `go get github.com/sudarshanj01/OpenSourceHub/projects/105-zerosip/engine/sip-go@v0.2.2` |
| **Java / C / C++ / Zig** | [`engine/sip-ffi`](engine/sip-ffi/README.md) | Download `libsip_ffi.{so,dylib,dll}` + `sip_ffi.h` from [GitHub Releases](https://github.com/sudarshanj01/OpenSourceHub/releases) |

---

## ✨ What’s Inside

- **`engine/sip-core/`**: Pure-Rust SIP parser/serializer (`nom`), RFC 3261 transactions & dialogs, UDP/TCP/TLS (`tokio-rustls`), DNS SRV (`hickory-resolver`), STUN (`XOR-MAPPED-ADDRESS`), Digest auth (`401`/`407`), SDP negotiation, `RtpSession` wired into `UserAgent` (`AudioFrame`, `send_audio_frame`, `send_pcm_audio`, `send_dtmf`, `cancel`, `hangup`, `hold`, `resume`, `transfer`), `PCMU`/`PCMA` codecs, PCM resampler (`8kHz <-> 16kHz/24kHz/48kHz`), and multi-IP `SipEngine` + `MediaRelaySession` (with live Voice AI audio tap).
- **`engine/sip-node/`**: Node.js / TypeScript native addon (`napi-rs`).
- **`engine/sip-python/`**: Python native extension (`PyO3` + `maturin`).
- **`engine/sip-ffi/` & `engine/sip-go/`**: C ABI shared library and Go `cgo` wrapper.

---

## ⚡ Quickstart (Run Tests)

```bash
cd engine
cargo test --workspace
```

See [`agent.md`](agent.md) for the full architecture audit and v1.0 roadmap.

---

## 📜 License

Released under the [MIT](../../LICENSE) / Apache-2.0 open-source licenses.
