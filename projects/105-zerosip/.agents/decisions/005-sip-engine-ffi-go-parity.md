# Decision 005: `SipEngine` C ABI & Go Parity

- **Date:** 2026-12-12
- **Files:** `engine/sip-ffi/src/lib.rs`, `engine/sip-ffi/sip_ffi.h`, `engine/sip-go/sip.go`, `engine/sip-go/sip_ffi.h`

## Why This Decision Was Taken
Completes parity for `SipEngine` across all 4 language bindings (Python, Node.js, C FFI/Java, and Go). Every C ABI function validates null pointers and UTF-8, avoids panics across `extern "C"`, and allocates strings freed via `sip_string_free()`.
