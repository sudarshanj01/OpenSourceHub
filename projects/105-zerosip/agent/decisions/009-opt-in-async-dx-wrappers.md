# Decision 009: Opt-In Async DX Wrappers (Node EventEmitter & Python asyncio)

- **Date:** 2026-12-12
- **Files:** `engine/sip-node/async.js`, `engine/sip-python/zerosip_async.py`

## Why This Decision Was Taken
Voice AI and web backends run on async event loops (`asyncio` / libuv). Instead of complicating the Rust FFI layer with intrusive callbacks (which risk deadlocks/refcount bugs like PJSIP), we provide thin, strictly opt-in wrappers:
- **Node.js:** `AsyncUserAgent` (`EventEmitter` with `start()`/`stop()` and `.unref()` so scripts exit cleanly).
- **Python:** `next_event()` / `iter_events()` using `asyncio.to_thread()` so polling never stalls the event loop.
- Existing `poll_event()` / `pollEvent()` remains completely untouched.
