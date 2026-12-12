# ZeroSIP C ABI (`sip-ffi`) — Java, C, C++, Zig, Ruby, C#

Prebuilt shared library exposing **ZeroSIP**'s pure-Rust SIP, SDP, RTP, and Voice AI media engine through a stable C ABI ([`sip_ffi.h`](sip_ffi.h)).

Download the binary for your OS from the latest [GitHub Release](https://github.com/sudarshanj01/OpenSourceHub/releases):
- **Linux (`x64`):** `libsip_ffi.so`
- **macOS (`arm64`):** `libsip_ffi.dylib`
- **Windows (`x64`):** `sip_ffi.dll`
- **Header:** `sip_ffi.h`

---

## Java Example (JNA)

Add JNA (`net.java.dev.jna:jna:5.14.0`) and place `libsip_ffi.so` / `libsip_ffi.dylib` / `sip_ffi.dll` on your library path:

```java
import com.sun.jna.*;

public interface ZeroSip extends Library {
    ZeroSip INSTANCE = Native.load("sip_ffi", ZeroSip.class);

    Pointer sip_ua_new(String bindAddr);
    void sip_ua_free(Pointer ua);
    Pointer sip_ua_make_call(Pointer ua, String targetUri, String sdpPayload);
    int sip_ua_answer(Pointer ua, String callId, String sdpPayload);
    int sip_ua_reject(Pointer ua, String callId, short statusCode);
    int sip_ua_hangup(Pointer ua, String callId);
    int sip_ua_cancel(Pointer ua, String callId);
    int sip_ua_hold(Pointer ua, String callId);
    int sip_ua_resume(Pointer ua, String callId);
    int sip_ua_transfer(Pointer ua, String callId, String targetUri);
    int sip_ua_send_audio_frame(Pointer ua, String callId, byte[] payload, long len, int samplesCount);
    int sip_ua_send_pcm_audio(Pointer ua, String callId, short[] pcmSamples, long len, int sampleRate);
    int sip_ua_send_dtmf(Pointer ua, String callId, byte digit, int durationMs);
    Pointer sip_ua_poll_event(Pointer ua);
    void sip_string_free(Pointer s);
}
```

## C Example

```c
#include "sip_ffi.h"
#include <stdio.h>

int main(void) {
    SipUserAgent* ua = sip_ua_new("127.0.0.1:0");
    if (!ua) return 1;

    char* key = sip_ua_make_call(ua, "sip:bob@127.0.0.1:5060", NULL);
    if (key) {
        printf("Placed call: %s\n", key);
        sip_string_free(key);
    }

    sip_ua_free(ua);
    return 0;
}
```

Compile:
```bash
gcc main.c -I. -L. -lsip_ffi -Wl,-rpath,. -o zerosip_demo
```

---

## Memory Safety Note
- Free every `SipUserAgent*` with `sip_ua_free()`.
- Free every string returned by `sip_ua_make_call()` / `sip_ua_poll_event()` with `sip_string_free()`.
- All JSON event strings are escaped against SIP header injection.
