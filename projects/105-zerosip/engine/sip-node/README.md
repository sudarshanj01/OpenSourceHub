# ZeroSIP for Node.js (`zerosip`)

A zero-C-compiler, memory-safe, pure-Rust **SIP, SDP, RTP, Voice AI, and scalable Proxy/Media engine** packaged for Node.js & TypeScript via `napi-rs`.

- **No PJSIP / C++ build headaches** — prebuilt native addons for Linux, macOS, and Windows (`index.d.ts` included).
- **No global singletons** — create multiple isolated `NodeUserAgent` or multi-IP `SipEngine` instances in one process.
- **Strictly opt-in, zero bloat** — basic calling takes 5 lines; enable STUN, ICE, TURN, SRTP/DTLS, DSP, rate limits, and relays only when you need them.
- **Headless-first for Voice AI & VoIP** — no ALSA/sound card required; direct RTP frames and built-in `8 kHz ↔ 16/24/48 kHz` PCM resampling.

> **Full Documentation Portal (AWS-style docs):** [Open ZeroSIP Developer Guide](https://htmlpreview.github.io/?https://github.com/sudarshanj01/OpenSourceHub/blob/main/projects/105-zerosip/docs/index.html)

---

## Installation

```bash
npm install zerosip
```

---

## Quickstart

```js
const sip = require('zerosip');

const ua = new sip.NodeUserAgent('127.0.0.1:0');
console.log('UserAgent listening on:', ua.localAddr);

// Place an outgoing call (auto-binds RTP socket and generates SDP offer)
const callKey = ua.makeCall('sip:bob@127.0.0.1:5060', null);
console.log('Call transaction key:', callKey);

// Poll events (IncomingCall, CallRinging, CallAnswered, AudioFrame, MessageReceived, CallHungUp, CallFailed, Registered)
const timer = setInterval(() => {
  const event = ua.pollEvent();
  if (!event) return;

  if (event.type === 'IncomingCall') {
    ua.answer(event.callId, null);
  } else if (event.type === 'CallAnswered') {
    // Send 20ms G.711 PCMU audio frame or wideband 16kHz PCM (auto-resampled to 8kHz)
    ua.sendAudioFrame(event.callId, Buffer.alloc(160, 0x7f), 160);
    ua.sendDtmf(event.callId, '5', 160);
    setTimeout(() => ua.hangup(event.callId), 2000);
  } else if (event.type === 'AudioFrame') {
    console.log(`Received ${event.payload.length} RTP bytes (PT=${event.payloadType})`);
  } else if (event.type === 'CallHungUp' || event.type === 'CallFailed') {
    clearInterval(timer);
  }
}, 10);
```

### Opt-In EventEmitter Wrapper (`zerosip/async`)

```js
const { AsyncUserAgent } = require('zerosip/async');

const ua = new AsyncUserAgent('0.0.0.0:0').start();
ua.on('IncomingCall', (e) => ua.answer(e.callId, null));
ua.on('AudioFrame', (e) => console.log('RTP bytes:', e.payload.length));
```

---

## Complete Feature Set (`v1.0.x`)

### SIP Signaling & Security (Default)
- `INVITE`, `180 Ringing`, `200 OK`, `ACK`, `BYE`, `CANCEL` (`487`), `REFER` (blind & RFC 3891 attended `Replaces`), `REGISTER` (auto-refresh at ~80% of expiry)
- Symmetric dialogs (`Record-Route` → `Route` preservation/reversal), in-dialog TCP/TLS `Via` selection
- Digest Authentication (`401`/`407`, legacy + `qop="auth"`, `is_stale_nonce`) via `makeCallWithAuth`
- `OPTIONS` keepalive & auto-reply `200 OK` (`Allow`), `UPDATE`, `PRACK`, `SUBSCRIBE`, `NOTIFY`, `Session-Expires` (RFC 4028)
- `SIP MESSAGE` (RFC 3428 SMS/IM) via `sendMessage` / `MessageReceived`
- Parsers: `parseRequest`, `parseResponse`, `parseSdp`

### Media, Codecs, Video & Voice AI DSP
- **Audio (default):** `PCMU`, `PCMA`, `PCMU↔PCMA` transcoding, `8 ↔ 16/24/48 kHz` PCM16 resampling (`sendAudioFrame`, `sendPcmAudio`), RFC 4733 DTMF (`sendDtmf`)
- **Wideband & DSP (opt-in, pure Rust):** `G.722`-style wideband codec (PT 9), adaptive `JitterBuffer` (`u16` wrap fix, PLC, telemetry), `VadDetector`, `NoiseSuppressor`, NLMS `EchoCanceller` (AEC), `mix_pcm16_frames`
- **Video RTP (opt-in, pure Rust):** `VP8` (RFC 7741) and `H.264` FU-A (RFC 6184) packetizers/depacketizers
- **Opus:** Kept optional (`CodecKind::Opus` metadata included) to avoid requiring a C `libopus` compiler

### NAT Traversal & Media Encryption (Opt-In)
- Zero-packet outbound local IP auto-detection (avoids advertising `0.0.0.0`) + RFC 5389 `STUN` (`discover_public_ip`, `set_public_ip`)
- RFC 8445 `ICE` connectivity checks & RFC 8656 async `TURN` relay allocation
- Pure-Rust `SRTP` (RFC 3711 AES-128-CM + constant-time HMAC-SHA1-80 + 64-packet anti-replay) & `DTLS-SRTP` key export (RFC 5705 / 5764)

### Scale Layer — Kamailio + RTPEngine Replacement (Opt-In)
- Multi-IP `SipEngine` (no global singletons), registrar/location table, stateful proxy forwarder
- Bidirectional symmetric `MediaRelaySession` with live `RelayAudioTap` for Voice AI / recording
- `TrunkDispatcher` (priority round-robin + failover), per-IP `RateLimiter`, `EngineMetrics` (Prometheus text), `LocationStore` / `FileLocationStore`, and `CallTraceBuffer`

---

## Documentation, Other Languages & Contributions

- **Interactive Docs:** https://htmlpreview.github.io/?https://github.com/sudarshanj01/OpenSourceHub/blob/main/projects/105-zerosip/docs/index.html
- **TypeScript Definitions:** Ships with [`index.d.ts`](index.d.ts)
- **Other Languages:** Python (`pip install zerosip`), Go (`sip-go`), and C FFI (`libsip_ffi.{so,dylib,dll}` + `sip_ffi.h`) on [GitHub Releases](https://github.com/sudarshanj01/OpenSourceHub/releases)
- **Source Code & PRs:** https://github.com/sudarshanj01/OpenSourceHub/tree/main/projects/105-zerosip

*(Note: Automated tests pass locally—148 tests including unit, E2E audio, hostile-input fuzzing, and C ABI checks. Run `tests/live_carrier.rs` with your own trunk credentials before paid production traffic.)*

Licensed under **MIT OR Apache-2.0**.
