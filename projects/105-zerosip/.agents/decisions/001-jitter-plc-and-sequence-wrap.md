# Decision 001: JitterBuffer Wrap-Around Fix, PLC & Telemetry

- **Date:** 2026-12-12
- **File:** `engine/sip-core/src/rtp/jitter.rs`

## Why This Decision Was Taken
1. **Sequence Wrap-Around Bug:** The previous `pop()` used `BTreeMap::iter().next()` to skip gaps, which picks the lowest numeric `u16`. When an active call crosses sequence `65535 -> 0` (every ~21 minutes at 50 pps), it would jump incorrectly. Fixed using `min_by_key(|&&seq| seq.wrapping_sub(expected))`.
2. **Packet Loss Concealment (PLC):** Voice AI agents and human callers hear harsh clicks when a single UDP RTP packet drops. Added `pop_with_plc()` returning `JitterFrame::Concealed` (repeating the last good frame or PCMU silence `0xFF`) without breaking existing `pop()` callers.
3. **Observability:** Added `JitterStats` (`received`, `dropped_late`, `concealed`, `gap_skips`, `buffered`) so callers can track packet loss and buffer health.
