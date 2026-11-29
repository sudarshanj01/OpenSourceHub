# dialog/ — Module Wiki

> RFC 3261 Dialog layer — tracks the established relationship between two SIP endpoints for the lifetime of a call.
> **Status: Complete. Includes re-INVITE (Hold/Resume) and REFER (Transfer).** ✅

---

## What Is a Dialog?

A SIP dialog is a peer-to-peer SIP relationship between two User Agents that persists for some time. It is uniquely identified by the 3-tuple: **(Call-ID, local tag, remote tag)**.

A dialog is created when a 2xx or 1xx response with a `To` tag is received for an INVITE. From that point on, all subsequent in-dialog requests (BYE, re-INVITE, REFER) use the dialog's routing state.

---

## Types

### `DialogId`
```rust
pub struct DialogId {
    pub call_id: String,
    pub local_tag: String,
    pub remote_tag: String,
}
```

### `DialogState`
```rust
pub enum DialogState {
    Early,      // 1xx received, no To tag yet
    Confirmed,  // 2xx received
    Terminated, // BYE sent/received
}
```

### `Dialog`
```rust
pub struct Dialog {
    pub id: DialogId,
    pub state: DialogState,
    pub local_uri: SipUri,
    pub remote_uri: SipUri,
    pub remote_target: SipUri,   // from Contact header
    pub local_seq: u32,
    pub remote_seq: u32,
    // ... route set
}
```

---

## Key Methods

| Method | Description |
|--------|-------------|
| `Dialog::from_response(req, resp)` | Create dialog from a 2xx response to INVITE |
| `dialog.create_ack(resp)` | Build ACK for 2xx response |
| `dialog.create_bye()` | Build BYE request |
| `dialog.create_reinvite(sdp)` | Build re-INVITE (for hold/resume) |
| `dialog.create_refer(target_uri)` | Build REFER request (for transfer) |

---

## Hold / Resume Flow

```
UA → re-INVITE (a=sendonly SDP) → Remote
UA ← 200 OK                     ← Remote
UA → ACK                        → Remote
[Audio paused]

UA → re-INVITE (a=sendrecv SDP) → Remote
UA ← 200 OK                     ← Remote
UA → ACK                        → Remote
[Audio resumed]
```

## Transfer (REFER) Flow

```
UA → REFER (Refer-To: sip:target@host) → Remote
UA ← 202 Accepted                      ← Remote
UA ← NOTIFY (refer event body)         ← Remote
UA → 200 OK (for NOTIFY)               → Remote
```

---

*Last updated: 2026-08-12 — Hold/Resume (re-INVITE) and Transfer (REFER) complete.*
