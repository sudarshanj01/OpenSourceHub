# types/ — Module Wiki

> Data structures that represent parsed SIP messages.
> These are "dumb" containers — the parser constructs them, consumers read them.
> **Status: Complete. Includes full serialization (`to_bytes()`).** ✅

---

## Type Hierarchy

```
SipMessage (enum)
├── Request(SipRequest)
│     ├── method: Method
│     ├── uri: SipUri
│     ├── version: SipVersion
│     ├── headers: Vec<Header>
│     └── body: Vec<u8>
└── Response(SipResponse)
      ├── version: SipVersion
      ├── status_code: u16
      ├── reason_phrase: String
      ├── headers: Vec<Header>
      └── body: Vec<u8>

Method (enum)
├── Invite, Ack, Bye, Cancel, Register, Options
└── Extension(String)         ← Used for REFER, NOTIFY, INFO, SUBSCRIBE etc.

SipUri (struct)
├── scheme: Scheme (Sip | Sips)
├── user: Option<String>
├── password: Option<String>
├── host: String
├── port: Option<u16>
├── parameters: Vec<(String, Option<String>)>
└── headers: Vec<(String, String)>

Header (enum)
├── Via(ViaHeader)
├── From(NameAddr)
├── To(NameAddr)
├── CallId(String)
├── CSeq(CSeqHeader)
├── Contact(ContactValue)
├── ContentLength(u32)
├── ContentType(String)
├── MaxForwards(u32)
├── WwwAuthenticate(String)
├── Authorization(String)
└── Other { name: String, value: String }   ← catch-all for unknown headers
```

---

## File Map

| File | Types Defined |
|------|--------------|
| `mod.rs` | `SipVersion`, `SipMessage` |
| `method.rs` | `Method` |
| `uri.rs` | `SipUri`, `Scheme` |
| `header.rs` | `Header`, `ViaHeader`, `Transport`, `NameAddr`, `CSeqHeader`, `ContactValue` |
| `request.rs` | `SipRequest` + convenience accessors |
| `response.rs` | `SipResponse` + convenience accessors |
| `serialize.rs` | `to_bytes()` implementations for all types |

---

## Convenience Accessors

### SipRequest
```rust
req.call_id()           → Option<&str>
req.cseq()              → Option<&CSeqHeader>
req.content_length()    → Option<u32>
req.to_bytes()          → Vec<u8>
```

### SipResponse
```rust
resp.call_id()          → Option<&str>
resp.cseq()             → Option<&CSeqHeader>
resp.is_success()       → bool   (200–299)
resp.is_provisional()   → bool   (100–199)
resp.is_error()         → bool   (300+)
resp.to_bytes()         → Vec<u8>
```

---

## Design Decisions

1. **All fields owned** (`String`, `Vec`) — no lifetimes, freely movable
2. **Parameters as `Vec<(String, Option<String>)>`** — preserves order, allows duplicates (both valid in SIP)
3. **`Header` is an exhaustive enum** — compiler forces all match arms to be updated when new headers are added
4. **Body is `Vec<u8>`** — SIP bodies can be binary (ISUP, MIME); SDP is text but SIP layer shouldn't assume
5. **`WwwAuthenticate` and `Authorization` stored as raw strings** — parsed by `auth/` module on demand

---

## Serialization Tests

- `test_roundtrip_invite_request`
- `test_roundtrip_200_ok_response`
- `test_serialize_via_header`
- `test_serialize_name_addr_with_display_name`
- `test_serialize_content_length_auto_corrected`

---

*Last updated: 2026-08-12 — Complete. All types defined, serializable, with full convenience accessors.*
