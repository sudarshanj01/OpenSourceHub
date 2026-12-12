# ZeroSIP — AI Agent Context (`AGENTS.md`)

> Standard context file for AI coding assistants (Antigravity, Claude Code, Cursor, Codex, Copilot).

## What Is ZeroSIP?
A pure-Rust, zero-C-compiler SIP, SDP, RTP, Voice AI, and scalable Proxy/Media engine (`projects/105-zerosip/engine/`), distributed as:
- **npm:** `zerosip` (`sip-node/`, via `napi-rs`)
- **PyPI:** `zerosip` (`sip-python/`, via `PyO3` + `maturin`)
- **Go:** `github.com/sudarshanj01/OpenSourceHub/projects/105-zerosip/engine/sip-go` (`sip-go/` via `cgo`)
- **C FFI / Java / etc.:** `libsip_ffi.{so,dylib,dll}` + `sip_ffi.h` (`sip-ffi/`)

## Mandatory Rules for Contributors & AI Agents
1. **Strictly Opt-In, Zero Bloat (`decisions/007`):** Simple callers only touch `UserAgent` (5 lines). Never force STUN, SRTP, ICE, TURN, DSP, rate limiters, or relays onto default paths.
2. **Zero Forced C Dependencies:** Keep `sip-core` default builds free of `libopus`, `libsrtp`, ALSA, or `gcc`.
3. **No Global Singletons:** Multiple isolated `UserAgent` and `SipEngine` instances must coexist safely in one process.
4. **Keep `sip-go/sip_ffi.h` Synced:** Whenever `sip-ffi/sip_ffi.h` changes, copy it into `sip-go/sip_ffi.h` (`go get` only downloads the module directory).
5. **OIDC Trusted Publishing Only:** Releases run via root [`.github/workflows/zerosip-release.yml`](../../../.github/workflows/zerosip-release.yml) with `id-token: write` (no `NPM_TOKEN` or PyPI passwords).
6. **Verify Before Pushing:** Always run `cd engine && cargo test --workspace` (must pass with 0 errors and 0 warnings).

## Key Files
- [`../README.md`](../README.md) — Public index & quickstart
- [`../agent.md`](../agent.md) — Full project manual & history
- [`../docs/index.html`](../docs/index.html) — Interactive documentation portal
- [`decisions/`](decisions/) — Architecture Decision Records (`001`–`014`)
