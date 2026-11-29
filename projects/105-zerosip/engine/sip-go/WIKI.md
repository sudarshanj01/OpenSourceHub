# sip-go — Go Bindings Wiki

> Idiomatic Go package wrapping `sip-ffi` C-ABI via cgo.
> **Status: Complete.** ✅

---

## Architecture

```
Go Application
    ↓  import "github.com/user/sip-go"
sip.go  (cgo bridge)
    ↓  cgo → sip_ffi.h
libsip_ffi.so  (Rust cdylib)
    ↓
sip-core-2026  (pure Rust engine)
```

---

## Usage

```go
import "github.com/user/sip-go"

ua, err := sip.NewUserAgent("127.0.0.1:0")
if err != nil {
    log.Fatal(err)
}
defer ua.Close()

key, err := ua.MakeCall("sip:music@iptel.org", sdpBody)
if err != nil {
    log.Fatal(err)
}
fmt.Println("Call placed:", key)
```

---

## API

| Function | Description |
|----------|-------------|
| `sip.NewUserAgent(bindAddr string)` | Create and bind a UserAgent |
| `ua.Close()` | Free all resources |
| `ua.MakeCall(targetUri, sdp string)` | Place an outgoing call |

---

## Build Requirements

- `libsip_ffi.so` must be compiled first: `cd sip-ffi && cargo build --release`
- Set `LD_LIBRARY_PATH` to include `../sip-ffi/target/release/` or install the `.so` system-wide
- Go 1.18+ required for cgo

---

*Last updated: 2026-08-12 — Complete. Go bindings via cgo verified.*
