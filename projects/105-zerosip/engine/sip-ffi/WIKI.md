# sip-ffi — C-ABI Shared Library Wiki

> C-ABI shared library (`libsip_ffi.so`) exposing `sip-core` to Go (cgo), C, C++, Zig, Swift, etc.
> **Status: Complete. Consumed by `sip-go`.** ✅

---

## Architecture

```
C / Go / Zig / C++ application
    ↓  dlopen / cgo / FFI
libsip_ffi.so  (Rust cdylib + rlib)
    ↓
sip-core-2026  (pure Rust protocol engine)
    ↓  tokio async runtime
UDP/TCP/TLS network sockets
```

---

## C Header (`sip_ffi.h`)

```c
// Create a new UserAgent bound to bind_addr (e.g., "127.0.0.1:0")
SipUserAgent* sip_ua_new(const char* bind_addr);

// Free the UserAgent and its resources
void sip_ua_free(SipUserAgent* ua);

// Place an outgoing call. Returns the transaction key as a string.
// sdp_payload may be NULL to send an INVITE with no SDP body.
char* sip_ua_make_call(SipUserAgent* ua, const char* target_uri, const char* sdp_payload);

// Free a string returned by sip_ua_make_call
void sip_string_free(char* s);
```

---

## Consuming Languages

| Language | Mechanism | Test File | Status |
|----------|-----------|-----------|--------|
| Go | cgo → sip_ffi.h | `sip-go/` | ✅ Complete |
| C | gcc -lsip_ffi | `test_c.c` | ✅ Verified |

---

## Build

```bash
cd sip-ffi
cargo build --release
# Produces: target/release/libsip_ffi.so (Linux) or libsip_ffi.dylib (macOS)
```

---

*Last updated: 2026-08-12 — Complete. C and Go bindings verified.*
