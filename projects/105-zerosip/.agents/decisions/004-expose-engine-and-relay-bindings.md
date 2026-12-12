# Decision 004: Exposing `SipEngine` & `MediaRelay` in Node.js and Python Bindings

- **Date:** 2026-12-12
- **Files:** `engine/sip-node/src/lib.rs`, `index.d.ts`, `engine/sip-python/src/lib.rs`, `sip_python.pyi`

## Why This Decision Was Taken
Previously, the Kamailio-style `SipEngine` (multi-IP registrar/proxy) and RTPEngine-style `MediaRelaySession` (bidirectional symmetric RTP relay + Voice AI audio tap) existed only in Rust (`sip-core`). Exposing `NodeSipEngine`/`NodeMediaRelay` and `SipEngine`/`MediaRelay` lets Python and Node.js applications spin up isolated multi-IP SIP listeners, location tables, and live RTP relays with zero external daemons or global singletons.
