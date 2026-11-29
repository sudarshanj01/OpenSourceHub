// ---------------------------------------------------------------------------
// transaction/client.rs — Client Transaction State Machines (RFC 3261 §17.1)
// ---------------------------------------------------------------------------
//
// Two state machines:
//   1. INVITE Client Transaction (ICT) — 3-way handshake with retransmission
//   2. Non-INVITE Client Transaction (NICT) — simple request/response
//
// RUST CONCEPT — enum state machines:
//   Each state is an enum variant. Transitions are methods that consume the
//   old state and return the new state. The compiler ensures exhaustive handling.

use std::time::{Duration, Instant};
use crate::types::{SipRequest, SipResponse, Method};
use super::key::TransactionKey;

// ---------------------------------------------------------------------------
// Timer constants from RFC 3261 §17.1
// ---------------------------------------------------------------------------

/// T1: RTT estimate. Default 500ms. Controls initial retransmit interval.
const T1: Duration = Duration::from_millis(500);
/// T2: Maximum retransmit interval. 4 seconds for non-INVITE, not used for INVITE.
const T2: Duration = Duration::from_secs(4);
/// Timer B: INVITE transaction timeout. 64*T1 = 32 seconds.
const TIMER_B: Duration = Duration::from_millis(500 * 64);
/// Timer D: Wait time after completed for retransmit absorption. >32s for UDP.
const TIMER_D: Duration = Duration::from_secs(32);
/// Timer F: Non-INVITE transaction timeout. 64*T1 = 32 seconds.
const TIMER_F: Duration = Duration::from_millis(500 * 64);
/// Timer K: Wait time for response retransmit absorption. T4 = 5s.
const TIMER_K: Duration = Duration::from_secs(5);

// ---------------------------------------------------------------------------
// INVITE Client Transaction (ICT) — RFC 3261 §17.1.1
// ---------------------------------------------------------------------------
//
// State diagram:
//   Calling ──(1xx)──→ Proceeding ──(2xx)──→ Terminated
//      │                    │
//      │                (3xx-6xx)
//      │                    │
//      └──(3xx-6xx)──→ Completed ──(Timer D)──→ Terminated
//
// In Calling: retransmit INVITE at doubling intervals (T1, 2*T1, 4*T1...)
// In Proceeding: no retransmission (server acknowledged with 1xx)
// In Completed: send ACK for error responses, absorb retransmits for Timer D

/// States of an INVITE client transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InviteClientState {
    /// Initial state. INVITE has been sent. Retransmitting at increasing intervals.
    Calling,
    /// A provisional response (1xx) has been received. Waiting for final response.
    Proceeding,
    /// A final error response (3xx-6xx) was received. ACK sent. Absorbing retransmits.
    Completed,
    /// Transaction is finished. Can be garbage collected.
    Terminated,
}

/// States of a non-INVITE client transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NonInviteClientState {
    /// Request has been sent. Retransmitting at increasing intervals.
    Trying,
    /// A provisional response (1xx) has been received.
    Proceeding,
    /// A final response (2xx-6xx) was received. Absorbing retransmits.
    Completed,
    /// Transaction is finished.
    Terminated,
}

/// Events that a client transaction emits to the application layer.
#[derive(Debug, Clone)]
pub enum ClientTransactionEvent {
    /// A provisional response (1xx) was received.
    ProvisionalResponse(SipResponse),
    /// A final success response (2xx) was received. Transaction is done.
    SuccessResponse(SipResponse),
    /// A final error response (3xx-6xx) was received.
    ErrorResponse(SipResponse),
    /// The transaction timed out with no final response (Timer B or F expired).
    Timeout,
    /// The request should be (re)transmitted by the transport layer.
    SendRequest(SipRequest),
}

/// A client-side SIP transaction (either INVITE or non-INVITE).
///
/// This struct manages the state machine, retransmission timers, and
/// produces events for the application layer.
pub struct ClientTransaction {
    /// Unique identifier for this transaction.
    pub key: TransactionKey,
    /// The original request.
    request: SipRequest,
    /// Whether this is an INVITE transaction.
    is_invite: bool,
    /// Current state (stored as a generic enum for simplicity).
    invite_state: Option<InviteClientState>,
    non_invite_state: Option<NonInviteClientState>,
    /// When the transaction was created.
    created_at: Instant,
    /// Current retransmission interval (doubles each time, capped at T2 for non-INVITE).
    retransmit_interval: Duration,
    /// When the next retransmission is due.
    next_retransmit: Instant,
    /// The last response received (if any).
    last_response: Option<SipResponse>,
}

impl ClientTransaction {
    /// Create a new client transaction for the given request.
    ///
    /// Returns the transaction and an initial event (SendRequest) to trigger
    /// the first transmission.
    pub fn new(request: SipRequest) -> (Self, ClientTransactionEvent) {
        let key = TransactionKey::from_request(&request)
            .expect("Request must have Via with branch for transaction");
        let is_invite = request.method == Method::Invite;
        let now = Instant::now();

        let (invite_state, non_invite_state) = if is_invite {
            (Some(InviteClientState::Calling), None)
        } else {
            (None, Some(NonInviteClientState::Trying))
        };

        let txn = ClientTransaction {
            key,
            request: request.clone(),
            is_invite,
            invite_state,
            non_invite_state,
            created_at: now,
            retransmit_interval: T1,
            next_retransmit: now + T1,
            last_response: None,
        };

        (txn, ClientTransactionEvent::SendRequest(request))
    }

    /// Process a received response. Returns events for the application layer.
    pub fn on_response(&mut self, response: SipResponse) -> Vec<ClientTransactionEvent> {
        let mut events = Vec::new();
        let code = response.status_code;

        if self.is_invite {
            self.on_invite_response(response, code, &mut events);
        } else {
            self.on_non_invite_response(response, code, &mut events);
        }

        events
    }

    /// Check if any timers have fired. Returns events if so.
    pub fn on_timer_tick(&mut self) -> Vec<ClientTransactionEvent> {
        let mut events = Vec::new();
        let now = Instant::now();

        if self.is_invite {
            self.on_invite_timer(now, &mut events);
        } else {
            self.on_non_invite_timer(now, &mut events);
        }

        events
    }

    /// Returns true if the transaction has reached a terminal state.
    pub fn is_terminated(&self) -> bool {
        if self.is_invite {
            self.invite_state == Some(InviteClientState::Terminated)
        } else {
            self.non_invite_state == Some(NonInviteClientState::Terminated)
        }
    }

    // --- INVITE client transaction logic ---

    fn on_invite_response(
        &mut self,
        response: SipResponse,
        code: u16,
        events: &mut Vec<ClientTransactionEvent>,
    ) {
        let state = self.invite_state.as_ref().cloned();
        match state {
            Some(InviteClientState::Calling) => {
                if (100..200).contains(&code) {
                    self.invite_state = Some(InviteClientState::Proceeding);
                    events.push(ClientTransactionEvent::ProvisionalResponse(response));
                } else if (200..300).contains(&code) {
                    // 2xx to INVITE: transaction terminates, dialog layer handles ACK
                    self.invite_state = Some(InviteClientState::Terminated);
                    events.push(ClientTransactionEvent::SuccessResponse(response));
                } else if code >= 300 {
                    self.invite_state = Some(InviteClientState::Completed);
                    self.last_response = Some(response.clone());
                    events.push(ClientTransactionEvent::ErrorResponse(response));
                }
            }
            Some(InviteClientState::Proceeding) => {
                if (100..200).contains(&code) {
                    events.push(ClientTransactionEvent::ProvisionalResponse(response));
                } else if (200..300).contains(&code) {
                    self.invite_state = Some(InviteClientState::Terminated);
                    events.push(ClientTransactionEvent::SuccessResponse(response));
                } else if code >= 300 {
                    self.invite_state = Some(InviteClientState::Completed);
                    self.last_response = Some(response.clone());
                    events.push(ClientTransactionEvent::ErrorResponse(response));
                }
            }
            Some(InviteClientState::Completed) => {
                // Absorb retransmitted responses; re-send ACK
            }
            _ => {}
        }
    }

    fn on_invite_timer(
        &mut self,
        now: Instant,
        events: &mut Vec<ClientTransactionEvent>,
    ) {
        match self.invite_state {
            Some(InviteClientState::Calling) => {
                // Check Timer B (overall timeout)
                if now.duration_since(self.created_at) >= TIMER_B {
                    self.invite_state = Some(InviteClientState::Terminated);
                    events.push(ClientTransactionEvent::Timeout);
                    return;
                }
                // Check retransmission timer (only for unreliable transports like UDP)
                if now >= self.next_retransmit {
                    events.push(ClientTransactionEvent::SendRequest(self.request.clone()));
                    self.retransmit_interval *= 2; // Double the interval
                    self.next_retransmit = now + self.retransmit_interval;
                }
            }
            Some(InviteClientState::Completed) => {
                // Timer D: transition to Terminated
                if now.duration_since(self.created_at) >= TIMER_D {
                    self.invite_state = Some(InviteClientState::Terminated);
                }
            }
            _ => {}
        }
    }

    // --- Non-INVITE client transaction logic ---

    fn on_non_invite_response(
        &mut self,
        response: SipResponse,
        code: u16,
        events: &mut Vec<ClientTransactionEvent>,
    ) {
        let state = self.non_invite_state.as_ref().cloned();
        match state {
            Some(NonInviteClientState::Trying) | Some(NonInviteClientState::Proceeding) => {
                if (100..200).contains(&code) {
                    self.non_invite_state = Some(NonInviteClientState::Proceeding);
                    events.push(ClientTransactionEvent::ProvisionalResponse(response));
                } else if (200..300).contains(&code) {
                    self.non_invite_state = Some(NonInviteClientState::Completed);
                    events.push(ClientTransactionEvent::SuccessResponse(response));
                } else if code >= 300 {
                    self.non_invite_state = Some(NonInviteClientState::Completed);
                    events.push(ClientTransactionEvent::ErrorResponse(response));
                }
            }
            Some(NonInviteClientState::Completed) => {
                // Absorb retransmitted responses
            }
            _ => {}
        }
    }

    fn on_non_invite_timer(
        &mut self,
        now: Instant,
        events: &mut Vec<ClientTransactionEvent>,
    ) {
        match self.non_invite_state {
            Some(NonInviteClientState::Trying) | Some(NonInviteClientState::Proceeding) => {
                // Check Timer F (overall timeout)
                if now.duration_since(self.created_at) >= TIMER_F {
                    self.non_invite_state = Some(NonInviteClientState::Terminated);
                    events.push(ClientTransactionEvent::Timeout);
                    return;
                }
                // Retransmission (doubles, capped at T2)
                if now >= self.next_retransmit {
                    events.push(ClientTransactionEvent::SendRequest(self.request.clone()));
                    self.retransmit_interval = std::cmp::min(
                        self.retransmit_interval * 2,
                        T2,
                    );
                    self.next_retransmit = now + self.retransmit_interval;
                }
            }
            Some(NonInviteClientState::Completed) => {
                // Timer K: transition to Terminated
                if now.duration_since(self.created_at) >= TIMER_K {
                    self.non_invite_state = Some(NonInviteClientState::Terminated);
                }
            }
            _ => {}
        }
    }
}

// ===========================================================================
// Tests
// ===========================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::*;

    fn make_invite_request() -> SipRequest {
        crate::parser::parse_request(
            b"INVITE sip:bob@biloxi.com SIP/2.0\r\n\
Via: SIP/2.0/UDP pc33.atlanta.com;branch=z9hG4bK776\r\n\
Call-ID: txn-test@pc33\r\n\
CSeq: 1 INVITE\r\n\
From: <sip:alice@atlanta.com>;tag=1\r\n\
To: <sip:bob@biloxi.com>\r\n\
Max-Forwards: 70\r\n\
Content-Length: 0\r\n\
\r\n"
        ).unwrap()
    }

    fn make_options_request() -> SipRequest {
        crate::parser::parse_request(
            b"OPTIONS sip:bob@biloxi.com SIP/2.0\r\n\
Via: SIP/2.0/UDP pc33.atlanta.com;branch=z9hG4bK-opt-1\r\n\
Call-ID: opt-test@pc33\r\n\
CSeq: 1 OPTIONS\r\n\
From: <sip:alice@atlanta.com>;tag=1\r\n\
To: <sip:bob@biloxi.com>\r\n\
Content-Length: 0\r\n\
\r\n"
        ).unwrap()
    }

    fn make_response(code: u16, reason: &str, branch: &str, method: &str) -> SipResponse {
        let raw = format!(
            "SIP/2.0 {} {}\r\n\
Via: SIP/2.0/UDP pc33.atlanta.com;branch={}\r\n\
Call-ID: txn-test@pc33\r\n\
CSeq: 1 {}\r\n\
From: <sip:alice@atlanta.com>;tag=1\r\n\
To: <sip:bob@biloxi.com>;tag=resp1\r\n\
Content-Length: 0\r\n\
\r\n", code, reason, branch, method
        );
        crate::parser::parse_response(raw.as_bytes()).unwrap()
    }

    // --- INVITE Client Transaction tests ---

    #[test]
    fn test_invite_calling_to_proceeding_on_1xx() {
        let (mut txn, initial) = ClientTransaction::new(make_invite_request());
        assert!(matches!(initial, ClientTransactionEvent::SendRequest(_)));
        assert_eq!(txn.invite_state, Some(InviteClientState::Calling));

        let ringing = make_response(180, "Ringing", "z9hG4bK776", "INVITE");
        let events = txn.on_response(ringing);
        assert_eq!(events.len(), 1);
        assert!(matches!(events[0], ClientTransactionEvent::ProvisionalResponse(_)));
        assert_eq!(txn.invite_state, Some(InviteClientState::Proceeding));
    }

    #[test]
    fn test_invite_calling_to_terminated_on_2xx() {
        let (mut txn, _) = ClientTransaction::new(make_invite_request());
        let ok = make_response(200, "OK", "z9hG4bK776", "INVITE");
        let events = txn.on_response(ok);
        assert!(matches!(events[0], ClientTransactionEvent::SuccessResponse(_)));
        assert_eq!(txn.invite_state, Some(InviteClientState::Terminated));
        assert!(txn.is_terminated());
    }

    #[test]
    fn test_invite_calling_to_completed_on_error() {
        let (mut txn, _) = ClientTransaction::new(make_invite_request());
        let busy = make_response(486, "Busy Here", "z9hG4bK776", "INVITE");
        let events = txn.on_response(busy);
        assert!(matches!(events[0], ClientTransactionEvent::ErrorResponse(_)));
        assert_eq!(txn.invite_state, Some(InviteClientState::Completed));
    }

    #[test]
    fn test_invite_proceeding_to_terminated_on_2xx() {
        let (mut txn, _) = ClientTransaction::new(make_invite_request());
        // Go to Proceeding first
        let ringing = make_response(180, "Ringing", "z9hG4bK776", "INVITE");
        txn.on_response(ringing);
        assert_eq!(txn.invite_state, Some(InviteClientState::Proceeding));

        // Then 200 OK
        let ok = make_response(200, "OK", "z9hG4bK776", "INVITE");
        let events = txn.on_response(ok);
        assert!(matches!(events[0], ClientTransactionEvent::SuccessResponse(_)));
        assert!(txn.is_terminated());
    }

    #[test]
    fn test_invite_full_flow_ringing_then_ok() {
        let (mut txn, initial) = ClientTransaction::new(make_invite_request());
        assert!(matches!(initial, ClientTransactionEvent::SendRequest(_)));

        // 100 Trying
        let trying = make_response(100, "Trying", "z9hG4bK776", "INVITE");
        let events = txn.on_response(trying);
        assert_eq!(events.len(), 1);
        assert_eq!(txn.invite_state, Some(InviteClientState::Proceeding));

        // 180 Ringing
        let ringing = make_response(180, "Ringing", "z9hG4bK776", "INVITE");
        let events = txn.on_response(ringing);
        assert_eq!(events.len(), 1);
        assert_eq!(txn.invite_state, Some(InviteClientState::Proceeding));

        // 200 OK
        let ok = make_response(200, "OK", "z9hG4bK776", "INVITE");
        let events = txn.on_response(ok);
        assert!(matches!(events[0], ClientTransactionEvent::SuccessResponse(_)));
        assert!(txn.is_terminated());
    }

    // --- Non-INVITE Client Transaction tests ---

    #[test]
    fn test_non_invite_trying_to_completed_on_200() {
        let (mut txn, _) = ClientTransaction::new(make_options_request());
        assert_eq!(txn.non_invite_state, Some(NonInviteClientState::Trying));

        let ok = make_response(200, "OK", "z9hG4bK-opt-1", "OPTIONS");
        let events = txn.on_response(ok);
        assert!(matches!(events[0], ClientTransactionEvent::SuccessResponse(_)));
        assert_eq!(txn.non_invite_state, Some(NonInviteClientState::Completed));
    }

    #[test]
    fn test_non_invite_trying_to_proceeding_on_1xx() {
        let (mut txn, _) = ClientTransaction::new(make_options_request());
        let trying = make_response(100, "Trying", "z9hG4bK-opt-1", "OPTIONS");
        let events = txn.on_response(trying);
        assert!(matches!(events[0], ClientTransactionEvent::ProvisionalResponse(_)));
        assert_eq!(txn.non_invite_state, Some(NonInviteClientState::Proceeding));
    }

    #[test]
    fn test_non_invite_error_response() {
        let (mut txn, _) = ClientTransaction::new(make_options_request());
        let not_found = make_response(404, "Not Found", "z9hG4bK-opt-1", "OPTIONS");
        let events = txn.on_response(not_found);
        assert!(matches!(events[0], ClientTransactionEvent::ErrorResponse(_)));
        assert_eq!(txn.non_invite_state, Some(NonInviteClientState::Completed));
    }

    // --- Timer tests ---

    #[test]
    fn test_invite_retransmission_on_timer() {
        let (mut txn, _) = ClientTransaction::new(make_invite_request());
        // Force the next_retransmit to be in the past
        txn.next_retransmit = Instant::now() - Duration::from_millis(1);
        let events = txn.on_timer_tick();
        assert_eq!(events.len(), 1);
        assert!(matches!(events[0], ClientTransactionEvent::SendRequest(_)));
    }

    #[test]
    fn test_transaction_key_matches() {
        let (txn, _) = ClientTransaction::new(make_invite_request());
        assert_eq!(txn.key.branch, "z9hG4bK776");
        assert_eq!(txn.key.method, Method::Invite);
    }
}
