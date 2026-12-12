# Decision 012: Completing Tier 3 (Pluggable `LocationStore` Trait & Bounded `CallTraceBuffer`)

- **Date:** 2026-12-12
- **File:** `engine/sip-core/src/engine/store.rs`

## Why This Decision Was Taken
Keeps `sip-core` 100% zero-dependency (never forcing Redis/PostgreSQL drivers onto simple callers per Decision 007) while giving large-scale deployments clean extension points:
- `LocationStore` trait (with default `InMemoryLocationStore`) for active-active multi-node `usrloc` clustering.
- `CallTraceBuffer` bounded ring-buffer for leak-free call observability alongside `EngineMetrics` Prometheus export.
