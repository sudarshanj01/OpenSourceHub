# sip-python — Crate Wiki

> Python PyO3 bindings for `sip-core`.
> **Status: 100% Complete. Published to PyPI as `sip-python v0.1.0`.** ✅

---

## Installation

```bash
pip install sip-python
```

Or build locally from source:
```bash
pip install maturin
cd sip-python
pip install .
```

---

## Full Python API

### Parsing Functions
```python
import sip_python

req = sip_python.parse_request(raw_bytes)   # → SipRequest
resp = sip_python.parse_response(raw_bytes) # → SipResponse
sdp = sip_python.parse_sdp(raw_bytes)       # → SessionDescription
```

### SipRequest Properties
```python
req.method      # str — e.g. "INVITE"
req.uri         # str — e.g. "sip:bob@biloxi.com"
req.call_id     # str
req.to_bytes()  # bytes
```

### SipResponse Properties
```python
resp.status_code    # int — e.g. 200
resp.reason_phrase  # str — e.g. "OK"
resp.call_id        # str
resp.is_success()   # bool
```

### SessionDescription Properties
```python
sdp.codecs          # list[str] — e.g. ["PCMU", "opus"]
sdp.address         # str | None — remote media IP
sdp.direction       # str — "sendrecv" | "sendonly" | "recvonly" | "inactive"
sdp.to_bytes()      # bytes
```

### PythonUserAgent Class
```python
ua = sip_python.PythonUserAgent("0.0.0.0:0")

ua.local_addr                                               # str
ua.make_call(target_uri: str, sdp: bytes | None) → str      # transaction key
ua.answer(call_id: str, sdp: bytes | None)
ua.hangup(call_id: str)
ua.reject(call_id: str, status_code: int)
ua.hold(call_id: str)
ua.resume(call_id: str)
ua.transfer(call_id: str, target_uri: str)
ua.register(registrar, aor, username, password, expiry)
ua.poll_event() → dict | None                               # non-blocking
```

### Event Dict Shapes (from poll_event)
```python
{ "type": "IncomingCall",        "call_id": ..., "from": ..., "to": ..., "sdp": bytes|None }
{ "type": "CallRinging",         "call_id": ... }
{ "type": "CallAnswered",        "call_id": ... }
{ "type": "CallHungUp",          "call_id": ... }
{ "type": "CallFailed",          "call_id": ..., "code": int, "reason": str }
{ "type": "Registered",          "aor": ... }
{ "type": "RegistrationFailed",  "aor": ..., "code": int, "reason": str }
```

---

## Type Stubs

Full type stubs (`sip_python.pyi`) ship with the package for IDE autocomplete in VS Code, PyCharm, etc.

---

## Architecture

```
Python app
    ↓  import sip_python
sip_python.so  (PyO3 compiled Rust cdylib)
    ↓  Rust FFI (GIL released during blocking calls)
sip-core-2026  (pure Rust protocol engine)
    ↓  tokio async runtime (hidden from Python)
UDP/TCP/TLS network sockets
```

---

## Verified Tests

| Test | Result |
|------|--------|
| `test_sip.py` — parse request, parse response, parse SDP, UA creation, makeCall | ✅ Pass |
| `pip install .` from source | ✅ Pass |

---

*Last updated: 2026-08-12 — Full feature complete. Published as `sip-python v0.1.0` on PyPI.*
