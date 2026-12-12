# ZeroSIP — Pure-Rust SIP, RTP & Scalable Media Engine

> A zero-C-compiler, memory-safe SIP, SDP, RTP, and Proxy/Media engine written in Rust (`tokio`), with native bindings for **Node.js (`napi-rs`)**, **Python (`PyO3`)**, **Go (`cgo`)**, and **C FFI**.  
> Designed to replace **PJSIP / PJSUA** and eliminate the **Kamailio + RTPEngine** operational split for both real-time Voice AI pipelines and high-concurrency VoIP infrastructure.

---

## 🤝 Open Source & Open Ownership (Maintainers Welcome)

**ZeroSIP is 100% open source and open for community stewardship.**  
If you are a senior engineer, VoIP/telecom architect, or contributor who deeply understands SIP, RTP, NAT traversal, or media engines:

- **You can take control—and even take ownership—of this project.**
- It is completely open to any kind of changes, refactors, feature additions, or architectural improvements.
- **Always make a Pull Request (PR)** with clear descriptions and tests so every change can be reviewed cleanly.

---

## 📦 Install / Distribution

| Language | Package / Source | Install |
| :--- | :--- | :--- |
| **Node.js / TS** | [npmjs.com/package/zerosip](https://www.npmjs.com/package/zerosip) | `npm install zerosip` |
| **Python** | [pypi.org/project/zerosip](https://pypi.org/project/zerosip/) | `pip install zerosip` |
| **Go** | [`engine/sip-go`](engine/sip-go/README.md) | `go get github.com/sudarshanj01/OpenSourceHub/projects/105-zerosip/engine/sip-go@v0.2.2` |
| **Java / C / C++ / Zig** | [`engine/sip-ffi`](engine/sip-ffi/README.md) | Download `libsip_ffi.{so,dylib,dll}` + `sip_ffi.h` from [GitHub Releases](https://github.com/sudarshanj01/OpenSourceHub/releases) |

---

## 🚀 Usage Examples

### Python (`pip install zerosip`)
```python
import sip_python as sip

ua = sip.UserAgent("127.0.0.1:0")
print("Listening on:", ua.local_addr)

# Optional: register with a SIP trunk (auto-refreshes at ~80% of expiry)
# ua.register("sip:sip.provider.com", "sip:alice@sip.provider.com", "alice", "secret", 300)

# Place a call (auto-binds RTP socket + generates SDP offer)
call_key = ua.make_call("sip:bob@127.0.0.1:5060", None)
print("Placed call:", call_key)

while True:
    event = ua.poll_event(100)
    if not event:
        continue

    if event["type"] == "IncomingCall":
        ua.answer(event["call_id"], None)
    elif event["type"] == "CallAnswered":
        ua.send_audio_frame(event["call_id"], bytes([0x7F] * 160), 160)
        ua.send_dtmf(event["call_id"], "5", 160)
        # ua.hold(event["call_id"]) / ua.resume(...) / ua.transfer(..., "sip:carol@...")
        # ua.hangup(event["call_id"])
    elif event["type"] == "AudioFrame":
        print(f"Received {len(event['payload'])} bytes (PT={event['payload_type']})")
    elif event["type"] in ("CallHungUp", "CallFailed"):
        print("Call ended:", event)
        break
```

### Node.js / TypeScript (`npm install zerosip`)
```js
const sip = require('zerosip');

const ua = new sip.NodeUserAgent('127.0.0.1:0');
console.log('Listening on:', ua.localAddr);

const callKey = ua.makeCall('sip:bob@127.0.0.1:5060', null);
console.log('Placed call:', callKey);

const timer = setInterval(() => {
  const event = ua.pollEvent();
  if (!event) return;

  if (event.type === 'IncomingCall') {
    ua.answer(event.callId, null);
  } else if (event.type === 'CallAnswered') {
    ua.sendAudioFrame(event.callId, Buffer.alloc(160, 0x7f), 160);
    ua.sendDtmf(event.callId, '5', 160);
    // ua.hold(event.callId) / ua.resume(event.callId) / ua.transfer(event.callId, 'sip:carol@...')
    setTimeout(() => ua.hangup(event.callId), 2000);
  } else if (event.type === 'AudioFrame') {
    console.log(`Received ${event.payload.length} bytes (PT=${event.payloadType})`);
  } else if (event.type === 'CallHungUp' || event.type === 'CallFailed') {
    console.log('Call ended:', event);
    clearInterval(timer);
  }
}, 10);
```

### Go (`go get`)
First download `libsip_ffi.so` / `.dylib` / `.dll` from [GitHub Releases](https://github.com/sudarshanj01/OpenSourceHub/releases) into `/usr/local/lib` (or pass `CGO_LDFLAGS="-L/path/to/lib"`), then:
```bash
go get github.com/sudarshanj01/OpenSourceHub/projects/105-zerosip/engine/sip-go@v0.2.2
```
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

	for i := 0; i < 200; i++ {
		if ev := ua.PollEvent(); ev != "" {
			fmt.Println("Event:", ev)
		}
		time.Sleep(10 * time.Millisecond)
	}
}
```

### Java (via JNA + `sip-ffi`)
Download `libsip_ffi.so` / `.dylib` / `.dll` from [GitHub Releases](https://github.com/sudarshanj01/OpenSourceHub/releases), add `net.java.dev.jna:jna:5.14.0`, and run:
```java
import com.sun.jna.*;

public class Demo {
    public interface ZeroSip extends Library {
        ZeroSip INSTANCE = Native.load("sip_ffi", ZeroSip.class);

        Pointer sip_ua_new(String bindAddr);
        void sip_ua_free(Pointer ua);
        Pointer sip_ua_make_call(Pointer ua, String targetUri, String sdpPayload);
        int sip_ua_answer(Pointer ua, String callId, String sdpPayload);
        int sip_ua_hangup(Pointer ua, String callId);
        int sip_ua_send_audio_frame(Pointer ua, String callId, byte[] payload, long len, int samplesCount);
        int sip_ua_send_dtmf(Pointer ua, String callId, byte digit, int durationMs);
        Pointer sip_ua_poll_event(Pointer ua);
        void sip_string_free(Pointer s);
    }

    public static void main(String[] args) throws Exception {
        Pointer ua = ZeroSip.INSTANCE.sip_ua_new("127.0.0.1:0");
        Pointer key = ZeroSip.INSTANCE.sip_ua_make_call(ua, "sip:bob@127.0.0.1:5060", null);
        if (key != null) {
            System.out.println("Placed call: " + key.getString(0));
            ZeroSip.INSTANCE.sip_string_free(key);
        }

        for (int i = 0; i < 100; i++) {
            Pointer ev = ZeroSip.INSTANCE.sip_ua_poll_event(ua);
            if (ev != null) {
                System.out.println("Event: " + ev.getString(0));
                ZeroSip.INSTANCE.sip_string_free(ev);
            }
            Thread.sleep(10);
        }
        ZeroSip.INSTANCE.sip_ua_free(ua);
    }
}
```

---

## ✨ What’s Inside

- **`engine/sip-core/`**: Pure-Rust SIP parser/serializer (`nom`), RFC 3261 transactions & dialogs, UDP/TCP/TLS (`tokio-rustls`), DNS SRV (`hickory-resolver`), STUN (`XOR-MAPPED-ADDRESS`), Digest auth (`401`/`407`), SDP negotiation, `RtpSession` wired into `UserAgent` (`AudioFrame`, `send_audio_frame`, `send_pcm_audio`, `send_dtmf`, `cancel`, `hangup`, `hold`, `resume`, `transfer`), `PCMU`/`PCMA` codecs, PCM resampler (`8kHz <-> 16kHz/24kHz/48kHz`), and multi-IP `SipEngine` + `MediaRelaySession` (with live Voice AI audio tap).
- **`engine/sip-node/`**: Node.js / TypeScript native addon (`napi-rs`).
- **`engine/sip-python/`**: Python native extension (`PyO3` + `maturin`).
- **`engine/sip-ffi/` & `engine/sip-go/`**: C ABI shared library and Go `cgo` wrapper.

---

## ⚡ Quickstart (Run Tests)

```bash
cd engine
cargo test --workspace
```

See [`agent.md`](agent.md) for the full architecture audit and v1.0 roadmap.

---

## 📜 License

Released under the [MIT](../../LICENSE) / Apache-2.0 open-source licenses.
