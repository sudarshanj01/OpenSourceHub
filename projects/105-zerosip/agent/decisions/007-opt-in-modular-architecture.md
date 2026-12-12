# Decision 007: Strictly Opt-In, Zero-Bloat Modular Architecture

- **Date:** 2026-12-12
- **Scope:** Entire ZeroSIP project (`rtp/dsp.rs`, `engine/dispatcher.rs`, and all future modules)

## Core Principle
**ZeroSIP gives users full freedom — never force features they don't need.**
- A simple caller uses 5 lines of code (`UserAgent::new`, `make_call`, `answer`, `hangup`) with **zero** required setup for STUN, SRTP, ICE, rate limiting, trunk dispatching, or conference mixing.
- Power users opt in only to what they need (`VadDetector`, `mix_pcm16_frames`, `SrtpContext`, `IceAgent`, `SipEngine`, `MediaRelaySession`, `TrunkDispatcher`, `RateLimiter`, `EngineMetrics`).
- Zero over-engineering and zero unnecessary C dependencies.
