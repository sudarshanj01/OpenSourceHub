# auth/ — Module Wiki

> RFC 2617 / RFC 3261 §22 Digest Authentication.
> **Status: Complete.** ✅

---

## Overview

SIP uses HTTP Digest Authentication to protect REGISTER and INVITE requests. When a server rejects a request with `401 Unauthorized` or `407 Proxy Auth Required`, it includes a `WWW-Authenticate` header containing a challenge. The UA must then re-send the request with an `Authorization` header containing the computed digest response.

---

## Files

| File | Purpose |
|------|---------|
| `digest.rs` | Parse `WWW-Authenticate`, compute `Authorization` response |

---

## Challenge → Response Flow

```
UA → REGISTER sip:registrar                        → Server
UA ← 401 Unauthorized                              ← Server
       WWW-Authenticate: Digest realm="...",
                         nonce="...",
                         algorithm=MD5,
                         qop="auth"

UA → REGISTER sip:registrar                        → Server
       Authorization: Digest username="...",
                      realm="...",
                      nonce="...",
                      uri="...",
                      response="<MD5 hash>",
                      qop=auth, nc=00000001,
                      cnonce="..."

UA ← 200 OK                                        ← Server
```

---

## Implementation Details

```rust
// Parse WWW-Authenticate header
let challenge = parse_digest_challenge(header_value)?;

// Compute Authorization response
let response = calculate_digest(
    &challenge,
    username,
    password,
    method,      // e.g. "REGISTER"
    uri,         // e.g. "sip:registrar.example.com"
)?;

// Build Authorization header value
let auth_header = build_authorization_header(&challenge, &response, username, uri, nc, cnonce);
```

---

## Digest Algorithm

```
HA1 = MD5(username:realm:password)
HA2 = MD5(method:uri)
response = MD5(HA1:nonce:nc:cnonce:qop:HA2)
```

- Algorithm: MD5 only (SHA-256 not currently implemented)
- qop: `auth` supported (`auth-int` not implemented)
- Automatic nonce reuse with incrementing `nc` (nonce count)

---

## Tests

- `test_calculate_digest` — verifies MD5 response against RFC 2617 test vector
- `test_parse_www_authenticate` — verifies header parsing

---

*Last updated: 2026-08-12 — Digest Auth (MD5, qop=auth) complete.*
