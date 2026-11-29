# 🤖 Project Manual & Master Architecture Plan: ZeroSIP (`agent.md`)

> **ZeroSIP** (`projects/105-zerosip/`) — A pure-Rust, zero-C-compiler, multi-language SIP, SDP, RTP, and scalable Proxy/Media engine designed to replace **PJSIP / PJSUA** and eliminate the **Kamailio + RTPEngine** operational split.  
> **Status:** `🔄 IN_PROGRESS` (Planning & v1.0 Architecture Phase)

---

## 🎯 1. Why ZeroSIP Exists (Problem Discovery)

### Pain Point 1: PJSIP / PJSUA C-Toolchain & Binding Nightmare
- **Build & ABI Fragility**: PJSIP/PJSUA2 relies on an archaic C/C++ Makefile build system (`./configure && make dep && make`), `-fPIC` static linking headaches, and brittle SWIG/C++ native addons that break on Python or Node.js major upgrades.
- **GC & Threading Crashes**: Bridging PJSIP's internal C worker threads into Python's GIL/GC or Node.js's single-threaded libuv event loop frequently causes segfaults, out-of-order destructor crashes, and deadlocks.
- **Licensing & Footprint**: GPLv2+ vs. commercial licensing friction and heavy C/C++ memory/binary overhead.

### Pain Point 2: PJSIP's Global Singleton & Single-Process Wall
- PJSUA2 enforces **one `pj::Endpoint` singleton per OS process**. You cannot run isolated multi-tenant SIP stacks or bind independent multi-IP user agents inside one Python or Node.js process without spawning heavyweight `multiprocessing` / `cluster` workers.

### Pain Point 3: The Kamailio + RTPEngine Split
- To scale beyond single-UA limits (multi-IP binding, 10k+ concurrent calls, NAT/TLS termination, RTP relaying/transcoding), teams are forced to stitch together **Kamailio** (arcane `kamailio.cfg` scripting in C) + **RTPEngine** (separate C daemon over the NG control protocol) + **FreeSWITCH / PJSUA** (media/app logic).
- For modern **Voice AI / LLM** pipelines, this multi-process IPC chain adds unnecessary hops, latency, and failure domains instead of streaming PCM audio directly over async channels/WebSockets.

### The ZeroSIP Value Proposition
1. **Zero C Compiler Required**: `pip install zerosip` and `npm install zerosip` ship prebuilt native wheels/addons (`PyO3` + `napi-rs`).
2. **Zero Global Singletons**: Spin up multiple isolated `SipEngine` / `UserAgent` instances per process, bound to different IPs, ports, and transports.
3. **Unified Signaling + Media + Scale**: One memory-safe Rust (`tokio`) runtime covering both **PJSUA-style endpoint SDK** and **Kamailio/RTPEngine-style multi-IP routing, RTP relay, forking, and direct PCM streaming**.

---

## 📦 2. Distribution Model (Library / SDK — No Hosting Docker Required)

Unlike hosted web apps in OpenSourceHub, **ZeroSIP** is primarily a **multi-language library & embeddable engine** distributed via package registries:
- **npm**: `zerosip` (Node.js / TypeScript via `napi-rs`)
- **PyPI**: `zerosip` (Python via `PyO3` + `maturin`)
- **crates.io**: `zerosip-core` (Pure-Rust engine)
- **Go**: `zerosip-go` (cgo wrapper over `sip-ffi`)

*(Note: Because ZeroSIP is an installable library/SDK rather than a hosted SaaS portal, `docker-compose.yml` and `Dockerfile` are intentionally omitted unless a standalone SIP/Media server binary or docs site is added later.)*

---

## 🛠️ 3. Target Tech Stack (Latest Stable — Verified Nov 2026)

- **Rust MSRV**: `1.85+` (Edition 2021/2024)
- **Async Runtime**: `tokio` `1.54+`
- **SIP Parser**: `nom` `7.x` (zero-copy ABNF combinators)
- **TLS / Crypto**: `rustls` `0.23.46+` + `tokio-rustls` `0.26+`
- **DNS SRV/NAPTR**: `hickory-resolver` `0.24+`
- **Python Bindings**: `pyo3` `0.30.1+` + `maturin` (`abi3` prebuilt wheels)
- **Node.js Bindings**: `napi-rs` `v3.x` + `@napi-rs/cli` (async `Promise` + ThreadsafeFunction events)
- **C ABI / Go**: `sip-ffi` (`extern "C"`) + `sip-go` (`cgo`)

---

## 🔍 4. Honest Codebase Audit: What Is Done vs. What Is Left

*(Grounded in the actual code in [`engine/`](engine/), superseding optimistic claims in [`engine/WIKI.md`](engine/WIKI.md). Keep both files in sync as milestones land.)*

### ✅ Already Implemented & Passing (`98/98` lib unit tests in `sip-core`)
- **SIP Parser & Serializer** ([`sip-core/src/parser/`](engine/sip-core/src/parser/), [`sip-core/src/types/`](engine/sip-core/src/types/)): Request/Response parsing, compact headers, `Header::Other` preservation, serialization.
- **RFC 3261 Transactions & Dialogs** ([`sip-core/src/transaction/`](engine/sip-core/src/transaction/), [`sip-core/src/dialog/`](engine/sip-core/src/dialog/)): INVITE & Non-INVITE client/server state machines, dialog & CSeq tracking.
- **Transports** ([`sip-core/src/transport/`](engine/sip-core/src/transport/)): UDP, TCP, TLS (`tokio-rustls`), DNS SRV (`hickory-resolver`).
- **Digest Auth**: MD5 `WWW-Authenticate` / `Authorization` (`qop=auth`).
- **SDP Parser**: Session/media descriptions, `rtpmap`, `fmtp`, direction attributes.
- **Standalone RTP Primitives** ([`sip-core/src/rtp/`](engine/sip-core/src/rtp/)): RTP packet parse/serialize, RTCP RR, jitter buffer, RFC 4733 DTMF payload, G.711 µ-law (`PCMU`) encode/decode, standalone `RtpSession`.
- **Basic `UserAgent` & Initial Bindings**: `make_call`, `answer`, `reject`, `register`, `hangup`, `hold`, `resume`, `transfer` in `ua.rs`; initial wrappers in `sip-python`, `sip-node`, `sip-ffi`, `sip-go`.

### ❌ Gaps, Bugs & Missing Capabilities Blocking v1.0
1. **Broken Integration Test**: [`engine/sip-core/tests/e2e.rs`](engine/sip-core/tests/e2e.rs) fails to compile (`use sip_core::...` vs package name `sip-core-2026`).
2. **Media Not Wired Into `UserAgent`**: `RtpSession` is completely disconnected from `UserAgent`—no per-call RTP socket/port allocation, no SDP offer/answer negotiation, `hold()`/`resume()` hardcode `127.0.0.1` and port `8000`, and no audio frame I/O or `send_dtmf` methods on `UserAgent`.
3. **Missing Codecs**: Only `PCMU` exists in [`codec.rs`](engine/sip-core/src/rtp/codec.rs); `PCMA` (A-law), `Opus`, and PCM resampling are not implemented.
4. **SIP Trunk & NAT Interop Gaps**:
   - `hangup()` falls back to port `5060` without honoring `Record-Route` / `Route` sets or TCP/TLS transport selection.
   - Missing `CANCEL` (aborting outgoing ringing calls), `407 Proxy-Authenticate` on `INVITE`, automatic `REGISTER` refresh timers, and Session Timers (RFC 4028).
   - No STUN / TURN / ICE-lite, `rport` (RFC 3581), symmetric RTP, or SRTP / DTLS-SRTP.
5. **Binding Parity & Blocking Calls**:
   - `sip-node` and `sip-ffi` only expose `makeCall`, `answer`, `reject`, `register`, `pollEvent` (missing `hangup`, `cancel`, `hold`, `resume`, `transfer`, `sendDtmf`, audio streams) and use `runtime.block_on` instead of async Promises/callbacks.
6. **No Scale / Kamailio + RTPEngine Layer Yet**:
   - No multi-IP / multi-listener `SipEngine` pool, no stateful/stateless SIP proxy & registrar router, and no RTP relay / media forking / transcoding worker pool.

---

## 🗺️ 5. Master Roadmap to ZeroSIP v1.0

### Phase A: Stabilize Workspace & Modernize Dependencies
- Fix `sip-core/tests/e2e.rs` and clear all compiler warnings.
- Standardize crate/package names (`zerosip-core`, `zerosip`).
- Upgrade `tokio` (`1.54+`), `rustls` (`0.23.46+`), `pyo3` (`0.30.1+`), and `napi-rs` (`v3`).

### Phase B: Full PJSUA Parity (Signaling + Media + NAT)
1. **Wire `RtpSession` + SDP Negotiation into `UserAgent`**:
   - Dynamic RTP/RTCP port allocator (configurable port range, e.g., `10000–20000`).
   - Automatic SDP offer/answer codec & address/port negotiation.
   - Expose `send_audio_frame`, incoming PCM/RTP async stream, and `send_dtmf` on `UserAgent`.
2. **Codecs & Audio Pipeline**:
   - Implement G.711 A-law (`PCMA`), `Opus`, and sample-rate conversion (`8kHz <-> 16kHz <-> 48kHz`) for Voice AI / PSTN bridging.
3. **NAT Traversal & Media Security**:
   - RFC 3581 `rport`, STUN client, symmetric RTP, ICE-lite, and SRTP / DTLS-SRTP.
4. **Carrier & PBX Signaling Completeness**:
   - `CANCEL`, `407 Proxy-Authenticate` on `INVITE`, `Record-Route` / `Route` set handling, automatic `REGISTER` refresh, and RFC 4028 Session Timers.

### Phase C: Built-In Scale Layer (Kamailio + RTPEngine Replacement)
1. **Multi-Instance, Multi-IP Engine (`SipEngine`)**:
   - Zero global singletons; bind multiple IPs, ports, and transports (UDP/TCP/TLS/WSS) in one process.
2. **Programmable SIP Proxy / Registrar / B2BUA Mode**:
   - Stateless & stateful SIP routing, load-balancing/failover across trunks, and programmable routing hooks in Python/Node.js/Rust (no `kamailio.cfg`).
3. **Embedded Media Relay & Forking Pool (RTPEngine-style)**:
   - High-throughput RTP relay/bridging across NATs/IPs, media transcoding, and **zero-copy RTP-to-PCM/WebSocket forking** for real-time Voice AI agents.

### Phase D: Language Binding Parity & Prebuilt CI/CD
- Expose uniform async APIs (`makeCall`, `answer`, `reject`, `hangup`, `cancel`, `hold`, `resume`, `transfer`, `sendDtmf`, audio streams, and proxy/relay hooks) across **Node.js**, **Python (`asyncio`)**, **Go**, and **C FFI**.
- Configure GitHub Actions matrix (`maturin` + `@napi-rs/cli`) to publish prebuilt binaries for Linux (`x64`/`arm64`), macOS (`arm64`/`x64`), and Windows (`x64`) so `npm install zerosip` and `pip install zerosip` work with zero compilation.

---

## 📁 6. Directory Layout

```text
projects/105-zerosip/
├── agent.md              # This master manual, audit & architecture plan
├── .gitignore
└── engine/               # Cargo workspace
    ├── Cargo.toml
    ├── README.md
    ├── WIKI.md           # Synced module/phase reference
    ├── sip-core/         # Pure-Rust SIP/SDP/RTP/Proxy/Media engine
    ├── sip-python/       # PyO3 + maturin Python bindings
    ├── sip-node/         # napi-rs Node.js/TypeScript bindings
    ├── sip-ffi/          # C ABI shared library
    └── sip-go/           # Go cgo wrapper
```
