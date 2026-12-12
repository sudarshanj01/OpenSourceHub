# ZeroSIP for Node.js (`zerosip`)

A zero-C-compiler, memory-safe, pure-Rust SIP, SDP, RTP, and Voice AI media engine packaged for Node.js & TypeScript via `napi-rs`.

- **No PJSIP / C++ build headaches** — prebuilt native addons (`index.d.ts` included).
- **No global singletons** — create multiple isolated `NodeUserAgent` instances per process.
- **Headless-first for Voice AI & VoIP** — direct RTP audio frames and built-in `8 kHz ↔ 16/24/48 kHz` PCM resampling.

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

// Poll events (IncomingCall, CallRinging, CallAnswered, AudioFrame, CallHungUp, CallFailed, Registered)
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

---

## API Highlights (`NodeUserAgent`)

- **Calling & Dialog Control**: `makeCall`, `makeCallWithAuth` (`401`/`407` Digest), `answer`, `reject`, `hangup`, `cancel`, `hold`, `resume`, `transfer` (`REFER`)
- **Registration**: `register` (with automatic refresh at ~80% of expiry)
- **Media & DTMF**: `sendAudioFrame`, `sendPcmAudio` (auto-resamples to 8 kHz PCMU/PCMA), `sendDtmf` (RFC 4733)
- **Events**: `pollEvent()` returning typed `SipUserAgentEvent` objects (including `AudioFrame`)
- **Parsers**: `parseRequest`, `parseResponse`, `parseSdp`
- **TypeScript**: Ships with full [`index.d.ts`](index.d.ts) definitions.

---

## Status & Open Source

Currently **`v0.2.x` (Alpha/Beta)**: core SIP/SDP/RTP/NAT foundations are implemented and tested; live carrier interop, `SRTP`/`DTLS-SRTP`, pure-Rust `Opus`, and native async `Promise` wrappers are on the roadmap.

Source code & PRs: https://github.com/sudarshanj01/OpenSourceHub/tree/main/projects/105-zerosip  
Licensed under **MIT OR Apache-2.0**.
