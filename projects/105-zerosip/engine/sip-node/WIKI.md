# sip-node — Node.js napi-rs Wiki

> Node.js native add-on (`sip_node.node`) bindings for `sip-core` via `napi-rs`.
> **Status: 100% Complete. Published to npm as `sip-node-2026 v0.1.1`.** ✅

---

## Installation

```bash
npm install sip-node-2026
```

---

## Full JavaScript API

### Parsing Functions
```javascript
const sip = require('sip-node-2026');

sip.parseRequest(buffer: Buffer)   → JsSipRequest  { method, uri, callId, toBytes() }
sip.parseResponse(buffer: Buffer)  → JsSipResponse { statusCode, reasonPhrase, callId, isSuccess(), toBytes() }
sip.parseSdp(buffer: Buffer)       → JsSessionDescription { codecs, address, toBytes() }
```

### UserAgent Class
```javascript
const ua = new sip.NodeUserAgent("0.0.0.0:0");

ua.localAddr                                          // string — bound address
ua.makeCall(targetUri, sdp?)                          // string — transaction key
ua.answer(callId, sdp?)                               // void
ua.reject(callId, statusCode)                         // void
ua.register(registrar, aor, username, password, expiry) // void
ua.pollEvent()                                        // object | null — non-blocking
```

### Event Object Shapes (from pollEvent)
```javascript
{ type: "IncomingCall",        callId, from, to, sdp? }
{ type: "CallRinging",         callId }
{ type: "CallAnswered",        callId }
{ type: "CallHungUp",          callId }
{ type: "CallFailed",          callId, code, reason }
{ type: "Registered",          aor }
{ type: "RegistrationFailed",  aor, code, reason }
```

### Event Loop Pattern
```javascript
const ua = new sip.NodeUserAgent("0.0.0.0:0");
ua.makeCall("sip:music@iptel.org", sdpBuffer);

setInterval(() => {
    const event = ua.pollEvent();
    if (!event) return;
    if (event.type === "CallAnswered") {
        console.log("Call answered!", event.callId);
        setTimeout(() => process.exit(0), 5000);
    }
}, 50);
```

---

## TypeScript Support

Full types are shipped in `index.d.ts`. Works out of the box with TypeScript projects.

---

## Architecture

```
JavaScript app
    ↓  require('sip-node-2026')
sip_node.node  (napi-rs compiled Rust cdylib)
    ↓  Rust FFI
sip-core-2026  (pure Rust protocol engine)
    ↓  tokio async runtime (hidden from JS)
UDP/TCP/TLS network sockets
```

---

## Verified Tests

| Test | Result |
|------|--------|
| `test_node.js` — request parsing, UA creation, makeCall | ✅ Pass |
| `test_e2e.js` — two-UA in-process call flow | ✅ Pass |
| Live call to `sip:music@iptel.org` — ringing + answered + hung up | ✅ Pass |

---

*Last updated: 2026-08-12 — Full feature complete. Published as `sip-node-2026 v0.1.1` on npm.*
