# ZeroSIP for Go (`sip-go`)

Idiomatic Go bindings for **ZeroSIP** — a pure-Rust SIP, SDP, RTP, and Voice AI media engine backed by `sip-ffi` (no PJSIP/C++ build headaches).

---

## Installation

### 1. Download the prebuilt `libsip_ffi` binary
Grab the binary for your OS from the latest [GitHub Release](https://github.com/sudarshanj01/OpenSourceHub/releases):
- **Linux:** `libsip_ffi.so` → place in `/usr/local/lib` (and run `sudo ldconfig`), or set `CGO_LDFLAGS="-L/path/to/lib"`
- **macOS:** `libsip_ffi.dylib` → place in `/usr/local/lib`, or set `CGO_LDFLAGS="-L/path/to/lib"`
- **Windows:** `sip_ffi.dll` → place next to your executable or in `PATH`

### 2. Install the Go module
```bash
go get github.com/sudarshanj01/OpenSourceHub/projects/105-zerosip/engine/sip-go@v1.0.0
```

---

## Quickstart

```go
package main

import (
	"fmt"
	"log"
	"time"

	sip "github.com/sudarshanj01/OpenSourceHub/projects/105-zerosip/engine/sip-go"
)

func main() {
	ua, err := sip.NewUserAgent("127.0.0.1:0")
	if err != nil {
		log.Fatal(err)
	}
	defer ua.Close()

	key, err := ua.MakeCall("sip:bob@127.0.0.1:5060", "")
	if err != nil {
		log.Fatal(err)
	}
	fmt.Println("Placed call:", key)

	for i := 0; i < 100; i++ {
		if ev := ua.PollEvent(); ev != "" {
			fmt.Println("Event:", ev)
		}
		time.Sleep(10 * time.Millisecond)
	}
}
```

---

## API
- `NewUserAgent(bindAddr)` / `Close()`
- `MakeCall(targetUri, sdp)` · `Answer(callID, sdp)` · `Reject(callID, statusCode)` · `Hangup(callID)` · `Cancel(callID)`
- `Hold(callID)` · `Resume(callID)` · `Transfer(callID, targetUri)` · `Register(registrar, aor, user, pass, expiry)`
- `SendAudioFrame(callID, payload, samplesCount)` · `SendPcmAudio(callID, pcmSamples, sampleRate)` · `SendDTMF(callID, digit, durationMs)`
- `PollEvent()` → JSON string (escaped against SIP header injection) or `""`
