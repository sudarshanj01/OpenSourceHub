# transaction/ — Module Wiki

> RFC 3261 Transaction state machines and TransactionManager.
> **Status: Complete.** ✅

---

## Overview

A SIP **transaction** is a sequence of SIP messages that form an atomic unit — typically one request plus all associated responses, ending in a final response. RFC 3261 defines four state machines:

| Machine | For | State Sequence |
|---------|-----|----------------|
| INVITE Client | Outgoing calls | Calling → Proceeding → Terminated (or Completed) |
| INVITE Server | Incoming calls | Proceeding → Confirmed → Terminated |
| Non-INVITE Client | REGISTER, OPTIONS, BYE, etc. | Trying → Proceeding → Completed → Terminated |
| Non-INVITE Server | Receiving REGISTER, BYE etc. | Trying → Proceeding → Completed → Terminated |

---

## Files

| File | Purpose |
|------|---------|
| `key.rs` | `TransactionKey` — uniquely identifies a transaction by (branch, method) |
| `client.rs` | INVITE + Non-INVITE client state machines with retransmission timers |
| `server.rs` | INVITE + Non-INVITE server state machines |
| `manager.rs` | `TransactionManager` — routes messages to the correct transaction |

---

## TransactionKey

Transactions are identified by the top `Via` branch parameter + method:

```rust
pub struct TransactionKey {
    pub branch: String,   // z9hG4bK... (RFC 3261 magic cookie prefix)
    pub method: Method,
}
```

---

## TransactionManager API

```rust
let (manager, event_rx) = TransactionManager::new(transport);

// Send a new request (creates a client transaction)
let key = manager.send_request(request, dest_addr).await?;

// Send a response to an incoming server transaction
manager.send_response(&key, response).await?;

// Receive events (responses to outgoing, or requests from incoming)
while let Some(event) = event_rx.recv().await {
    match event {
        TransactionEvent::Response(key, response) => { ... }
        TransactionEvent::Request(key, request)   => { ... }
    }
}
```

---

## Retransmission Timers

Per RFC 3261:

| Timer | Duration | Purpose |
|-------|----------|---------|
| Timer A | 500ms initial, doubles each retry (max 4s) | INVITE retransmission interval (UDP) |
| Timer B | 32s | INVITE transaction timeout |
| Timer E | 500ms initial, doubles (max T2=4s) | Non-INVITE retransmission interval |
| Timer F | 32s | Non-INVITE transaction timeout |

---

## Tests

All 4 state machine variants are fully unit tested:
- `test_invite_calling_to_proceeding_on_1xx`
- `test_invite_calling_to_terminated_on_2xx`
- `test_invite_calling_to_completed_on_error`
- `test_invite_retransmission_on_timer`
- `test_invite_full_flow_ringing_then_ok`
- `test_non_invite_trying_to_completed_on_200`
- `test_non_invite_trying_to_proceeding_on_1xx`
- `test_non_invite_error_response`
- `test_invite_server_proceeding_to_terminated_on_2xx`
- `test_invite_server_ack_transitions_to_confirmed`
- `test_invite_server_provisional_then_error`
- `test_non_invite_server_flow`
- `test_request_retransmit_sends_last_response`
- `test_transaction_manager_client_request_flow`

---

*Last updated: 2026-08-12 — All 4 RFC 3261 state machines complete and tested.*
