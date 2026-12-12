# 🤖 Project Manual & Master Architecture Plan: ZeroSIP (`agent.md`)

> **ZeroSIP** (`projects/105-zerosip/`) — A pure-Rust, zero-C-compiler, multi-language SIP, SDP, RTP, and scalable Proxy/Media engine designed to replace **PJSIP / PJSUA** and eliminate the **Kamailio + RTPEngine** operational split.  
> **Status:** `🔄 IN_PROGRESS` (Core Engine + Full Binding Parity Complete — Awaiting Live Trunk / Packaging Verification)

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

### ✅ Already Implemented & Verified in Workspace
- **SIP Parser & Serializer** ([`sip-core/src/parser/`](engine/sip-core/src/parser/), [`sip-core/src/types/`](engine/sip-core/src/types/)): Request/Response parsing, compact headers, `Header::Other` preservation, serialization.
- **RFC 3261 Transactions & Symmetric Dialogs** ([`sip-core/src/transaction/`](engine/sip-core/src/transaction/), [`sip-core/src/dialog/`](engine/sip-core/src/dialog/)): Client & server dialogs (`from_client_response` & `from_server_request`), `Record-Route` → `Route` set preservation/reversal on `ACK`/`re-INVITE`/`REFER`/`BYE`, `Content-Type: application/sdp` on re-INVITE.
- **Transports & NAT** ([`sip-core/src/transport/`](engine/sip-core/src/transport/)): UDP, TCP, TLS (`tokio-rustls`), DNS SRV (`hickory-resolver`), RFC 3581 `rport`, RFC 5389 STUN Binding client (`stun.rs`) with OS-seeded transaction IDs.
- **Digest Auth & Auto-Refresh**: MD5 `WWW-Authenticate` (`401`) & `Proxy-Authenticate` (`407`) on `REGISTER` and `INVITE` (`make_call_with_auth`), plus automatic `REGISTER` refresh timer at ~80% of expiry.
- **SDP + Real Wired Media (`RtpSession`)** ([`sip-core/src/agent/ua.rs`](engine/sip-core/src/agent/ua.rs), [`sip-core/src/rtp/`](engine/sip-core/src/rtp/)): Per-call RTP socket binding, SDP offer/answer negotiation, atomic sequence/timestamp counters, `AudioFrame` events, `send_audio_frame`, `send_pcm_audio` (with pure-Rust `8kHz ↔ 16/24/48kHz` resampling), `send_dtmf`, `PCMU` + `PCMA` codecs, `cancel` (outgoing & incoming `487`), DNS-backed `hangup`, `hold`/`resume`/`transfer` by `call_id`.
- **Scale Layer** ([`sip-core/src/engine/mod.rs`](engine/sip-core/src/engine/mod.rs)): Multi-instance, multi-IP `SipEngine` (no global singletons), built-in registrar/location table, proxy `forward_request()`, and `MediaRelaySession` (bidirectional symmetric RTP relay + live `RelayAudioTap` for Voice AI).
- **Full Binding Parity & Security Hardening**:
  - `sip-node` (`src/lib.rs` + `index.d.ts`) and `sip-python` (`src/lib.rs` + `sip_python.pyi`) expose uniform call, auth, hold/resume/transfer, DTMF, and audio methods.
  - `sip-ffi` (`src/lib.rs` + `sip_ffi.h`) and `sip-go` (`sip.go`) expose the full C ABI & Go API with JSON escaping (prevents header injection) and NUL-safe `CString` handling.
  - Cross-platform release CI workflow added at [`engine/.github/workflows/release.yml`](engine/.github/workflows/release.yml).

### ⏳ Remaining Before Public v1.0 Tag
- Live carrier/trunk interop testing (Twilio/Telnyx/Asterisk) & `SRTP` / `DTLS-SRTP` media encryption.
- Optional pure-Rust `Opus` codec integration (avoiding `libopus` C build dependency).
- Async Promise / `asyncio` non-blocking wrappers on `sip-node` / `sip-python` (currently `block_on` per call).
- Publishing prebuilt binaries from CI to npm (`zerosip`), PyPI (`zerosip`), and crates.io (`zerosip-core`).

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

---

## 🧭 7. Architecture, Security & Release Decisions Log (Dec 2026)

### Published Packages & Live Channels (`v0.2.3`)
- **npm:** `https://www.npmjs.com/package/zerosip` (`npm install zerosip`) — ships prebuilt `linux-x64-gnu`, `darwin-arm64`, and `win32-x64-msvc` `.node` addons + `index.d.ts`.
- **PyPI:** `https://pypi.org/project/zerosip/` (`pip install zerosip`) — ships prebuilt wheels for Linux, macOS, and Windows.
- **Go:** `go get github.com/sudarshanj01/OpenSourceHub/projects/105-zerosip/engine/sip-go@v0.2.3` (monorepo tag `projects/105-zerosip/engine/sip-go/v0.2.x`).
- **C FFI / Java / C++ / Zig / Ruby / C#:** Prebuilt `libsip_ffi.so`, `libsip_ffi.dylib`, `sip_ffi.dll`, and `sip_ffi.h` attached automatically to GitHub Releases.

### Key Engineering & CI/CD Decisions (Why We Did It This Way)
1. **Tokenless OIDC Trusted Publishing for Both PyPI & npm:**
   - GitHub/npm deprecated 2FA-bypass classic tokens in July 2026.
   - [`.github/workflows/zerosip-release.yml`](../../.github/workflows/zerosip-release.yml) lives at the **repo root** (required by GitHub Actions), uses `id-token: write`, Node `24`, `npm publish --provenance --access public`, and `pypa/gh-action-pypi-publish@release/v1`.
2. **Prebuilt Binaries Per OS:**
   - Even though users install via npm/PyPI/Go, `sip-core` compiles to native Rust machine code (`ELF` / `Mach-O` / `PE`). GitHub Actions builds Ubuntu, macOS (`macos-latest`, since `macos-14` was retired), and Windows automatically so end users need **zero compilers**.
3. **Why `sip-python/pyproject.toml` uses `readme = "../README.md"`:**
   - `maturin` rejects README paths outside the Cargo workspace root (`projects/105-zerosip/engine`).
4. **Why `sip_ffi.h` is bundled inside `sip-go/`:**
   - `go get` only downloads the module directory (`sip-go/`), not sibling folders (`../sip-ffi/`). Keep `sip-go/sip_ffi.h` synced with `sip-ffi/sip_ffi.h` whenever the C ABI changes.
5. **Pure-Rust, Zero-C-Compiler Principle:**
   - `PCMA` and `8 kHz ↔ 16/24/48 kHz` resampling are implemented in pure Rust; `Opus` must remain optional or pure-Rust so installs never require `libopus` / `gcc` / `cmake`.
6. **Open Ownership:**
   - Per [`README.md`](README.md), ZeroSIP is open for senior SIP/RTP engineers to take control or ownership via Pull Requests (PRs).

### Critical Bugs Caught & Fixed (with Root Causes)
- **`ViaHeader::to_wire_string()` dropped `self.branch`** ([`serialize.rs`](engine/sip-core/src/types/serialize.rs)): In-dialog `ACK`/`BYE`/`re-INVITE`/`REFER` went out without `;branch=...` and were silently dropped by peers. Fixed to emit `;branch=<val>` whenever absent from `parameters`.
- **`UserAgent::answer()` kept caller's `Contact:` header** ([`ua.rs`](engine/sip-core/src/agent/ua.rs)): `200 OK` contained caller's `Contact` before callee's own, causing the caller to send `BYE` to itself. Fixed by stripping incoming `Contact`/`Content-Type`/`Content-Length` before appending callee headers.
- **`hangup()` swallowed send errors** ([`ua.rs`](engine/sip-core/src/agent/ua.rs)): Changed `let _ = send_request(...)` to propagate errors.
- **`sip-ffi` C-ABI safety & JSON injection** ([`sip-ffi/src/lib.rs`](engine/sip-ffi/src/lib.rs)): Replaced `CString::new().unwrap()` UB with NUL-sanitized `match` and added `escape_json()` for all SIP header values in `sip_ua_poll_event()`.
- **`TransactionManager::send_request()` panic** ([`manager.rs`](engine/sip-core/src/transaction/manager.rs)): Now returns `Err(InvalidInput)` when an outgoing request lacks a `Via` branch.
- **Python stub mismatch** ([`sip_python.pyi`](engine/sip-python/sip_python.pyi)): Aligned `codecs`, `address`, and `direction` as `@property` getters matching `sip-python/src/lib.rs`.
- **Predictable IDs**: Replaced sequential `rand_id()` and hardcoded STUN `tx_id` with OS-seeded `RandomState` entropy.

### Verified Live Test Evidence
- **`npm install zerosip`** tested in `/home/savera/Downloads/zerosip-npm-test`: installed in 3s, 0 vulnerabilities, 3 OS binaries bundled.
- **Local E2E call**: `IncomingCall` → `CallAnswered` → `sendAudioFrame` (`PCMU`) → `sendPcmAudio` (`16 kHz → 8 kHz`) → `sendDtmf` (`5`, PT `101`) → `hangup` → `CallHungUp` verified (`test_user_agent_real_audio_call`).
- **Real internet call (`sip:music@iptel.org`, zero credentials)**: Reached `CallAnswered` (`200 OK`). RTP audio did not arrive yet because binding `0.0.0.0:0` behind home NAT put `0.0.0.0` in the SDP instead of a STUN-discovered public IP.

### Next Priorities for `v1.0`
1. Wire STUN-discovered public IP + outbound local IP detection into SDP `c=` line (fixes `0.0.0.0` on live internet calls like `sip:music@iptel.org`).
2. Add `SRTP` / `DTLS-SRTP` media encryption for carrier trunks & WebRTC.
3. Add non-blocking JS `Promise` / Python `asyncio` wrappers on top of `sip-node` / `sip-python`.
4. Optional pure-Rust `Opus` codec & 1,000+ concurrent call load test.
