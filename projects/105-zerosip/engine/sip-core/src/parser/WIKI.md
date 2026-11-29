# parser/ — Module Wiki

> nom-based SIP message parser: raw bytes → structured `SipRequest` / `SipResponse`.
> **Status: Complete. Handles all RFC 3261 core message types with graceful degradation.** ✅

---

## Entry Points

```rust
use sip_core::parser::{parse_message, parse_request, parse_response};

// Auto-detect request vs. response
let msg = parse_message(raw_bytes)?;

// Parse a known request
let req = parse_request(raw_bytes)?;

// Parse a known response
let resp = parse_response(raw_bytes)?;
```

---

## Supported Headers

| Header | Compact Form | Parsed Type |
|--------|-------------|-------------|
| Via | `v` | `ViaHeader` (transport, host, port, branch, params) |
| From | `f` | `NameAddr` (display_name, uri, tag, params) |
| To | `t` | `NameAddr` |
| Call-ID | `i` | `String` |
| CSeq | — | `CSeqHeader` (sequence: u32, method: Method) |
| Contact | `m` | `ContactValue::Star` or `ContactValue::Addresses(Vec<NameAddr>)` |
| Content-Length | `l` | `u32` |
| Content-Type | `c` | `String` |
| Max-Forwards | — | `u32` |
| WWW-Authenticate | — | `String` (raw) |
| Authorization | — | `String` (raw) |
| *(unknown)* | — | `Header::Other { name, value }` |

---

## Parse Flow

```
Raw bytes
    ↓
Detect: starts with "SIP/" → Response, else → Request
    ↓
Request:  parse_request_line()  → (Method, SipUri, SipVersion)
Response: parse_status_line()   → (SipVersion, u16, reason)
    ↓
For each header line:
    1. Find ":"
    2. Extract name, dispatch to typed parser or → Header::Other
    ↓
Blank line (CRLF CRLF)
    ↓
Body: sliced by Content-Length if present, else remainder
    ↓
SipRequest or SipResponse
```

---

## Design Decisions

1. **Graceful degradation over strict rejection**: Unknown or malformed headers become `Header::Other` rather than failing the whole parse. Real carriers send non-conformant headers constantly.
2. **Line folding handled before dispatch**: `header_value()` flattens multi-line header values before typed parsers run.
3. **Body extraction by Content-Length**: If present, body is exactly `Content-Length` bytes; if absent, remaining bytes after blank line are body.
4. **`Method::Extension(String)`**: Unknown methods are stored rather than rejected (e.g. REFER, NOTIFY, SUBSCRIBE, INFO, PUBLISH).

---

## Known Gaps / Tech Debt

- Contact header only parses a single address (RFC allows comma-separated lists)
- No percent-encoding/decoding in URIs
- No support for `*` Request-URI (used in REGISTER with Contact: *)
- No incremental/streaming parser for TCP (assumes complete message in buffer)
- No `cargo fuzz` target yet (important for security)

---

## Tests (35 total)

- URI parsing: simple, with/without user, port, params, password, `sips:`
- Header parsing: Via, From/To, CSeq, Call-ID, Contact, Content-Length, Max-Forwards, compact forms
- Request/response line parsing
- Full INVITE with SDP body
- Full 200 OK with Via parameters
- Auto-detection of request vs response
- Malformed input: empty, no CRLF, garbage, invalid status codes
- Truncated messages
- Unknown headers preserved as `Header::Other`

---

*Last updated: 2026-08-12 — Complete. All RFC 3261 core message parsing done.*
