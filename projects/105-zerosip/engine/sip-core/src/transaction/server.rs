// ---------------------------------------------------------------------------
// transaction/server.rs — Server Transaction State Machines (RFC 3261 §17.2)
// ---------------------------------------------------------------------------
//
// Two state machines:
//   1. INVITE Server Transaction (IST) — handles incoming INVITE
//   2. Non-INVITE Server Transaction (NIST) — handles other requests

use std::time::{Duration, Instant};
use crate::types::{SipRequest, SipResponse, Method};
use super::key::TransactionKey;

const T1: Duration = Duration::from_millis(500);
/// Timer G: INVITE response retransmit interval (starts at T1, doubles, cap T2).
const T2: Duration = Duration::from_secs(4);
/// Timer H: Wait for ACK after sending final error response. 64*T1.
const TIMER_H: Duration = Duration::from_millis(500 * 64);
/// Timer J: Non-INVITE completed duration. 64*T1.
const TIMER_J: Duration = Duration::from_millis(500 * 64);

/// States of an INVITE server transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InviteServerState {
    /// Request received, provisional response may have been sent.
    Proceeding,
    /// Final response (2xx or 3xx-6xx) has been sent. Waiting for ACK (error) or done (2xx).
    Completed,
    /// ACK received (error response case). Absorbing retransmits.
    Confirmed,
    /// Transaction is finished.
    Terminated,
}

/// States of a non-INVITE server transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NonInviteServerState {
    /// Request received, being processed.
    Trying,
    /// Provisional response has been sent.
    Proceeding,
    /// Final response has been sent. Absorbing retransmits.
    Completed,
    /// Transaction is finished.
    Terminated,
}

/// Events that a server transaction emits to the application layer.
#[derive(Debug, Clone)]
pub enum ServerTransactionEvent {
    /// A new request was received for processing by the application.
    NewRequest(SipRequest),
    /// A retransmitted request was received (no action needed by app).
    RetransmittedRequest,
    /// ACK received for an error response to INVITE.
    AckReceived,
    /// Timer expired — no ACK received for error response.
    Timeout,
    /// The response should be (re)transmitted by the transport layer.
    SendResponse(SipResponse),
}

/// A server-side SIP transaction.
pub struct ServerTransaction {
    pub key: TransactionKey,
    _request: SipRequest,
    is_invite: bool,
    invite_state: Option<InviteServerState>,
    non_invite_state: Option<NonInviteServerState>,
    created_at: Instant,
    last_response: Option<SipResponse>,
    retransmit_interval: Duration,
    next_retransmit: Instant,
}

impl ServerTransaction {
    /// Create a new server transaction from an incoming request.
    pub fn new(request: SipRequest) -> (Self, ServerTransactionEvent) {
        let key = TransactionKey::from_request(&request)
            .expect("Request must have Via with branch");
        let is_invite = request.method == Method::Invite;
        let now = Instant::now();

        let (invite_state, non_invite_state) = if is_invite {
            (Some(InviteServerState::Proceeding), None)
        } else {
            (None, Some(NonInviteServerState::Trying))
        };

        let txn = ServerTransaction {
            key,
            _request: request.clone(),
            is_invite,
            invite_state,
            non_invite_state,
            created_at: now,
            last_response: None,
            retransmit_interval: T1,
            next_retransmit: now + TIMER_H, // placeholder, set properly on send
        };

        (txn, ServerTransactionEvent::NewRequest(request))
    }

    /// Application sends a response through this transaction.
    pub fn send_response(&mut self, response: SipResponse) -> Vec<ServerTransactionEvent> {
        let mut events = Vec::new();
        let code = response.status_code;

        if self.is_invite {
            match self.invite_state {
                Some(InviteServerState::Proceeding) => {
                    if (100..200).contains(&code) {
                        // Provisional — stay in Proceeding
                        events.push(ServerTransactionEvent::SendResponse(response));
                    } else if code >= 200 {
                        // Final response — move to Completed (or Terminated for 2xx)
                        if (200..300).contains(&code) {
                            // 2xx: transaction terminates, dialog handles retransmission
                            self.invite_state = Some(InviteServerState::Terminated);
                        } else {
                            // 3xx-6xx: move to Completed, start retransmit timer
                            self.invite_state = Some(InviteServerState::Completed);
                            self.retransmit_interval = T1;
                            self.next_retransmit = Instant::now() + T1;
                        }
                        self.last_response = Some(response.clone());
                        events.push(ServerTransactionEvent::SendResponse(response));
                    }
                }
                _ => {}
            }
        } else {
            match self.non_invite_state {
                Some(NonInviteServerState::Trying) | Some(NonInviteServerState::Proceeding) => {
                    if (100..200).contains(&code) {
                        self.non_invite_state = Some(NonInviteServerState::Proceeding);
                        events.push(ServerTransactionEvent::SendResponse(response));
                    } else if code >= 200 {
                        self.non_invite_state = Some(NonInviteServerState::Completed);
                        self.last_response = Some(response.clone());
                        events.push(ServerTransactionEvent::SendResponse(response));
                    }
                }
                _ => {}
            }
        }

        events
    }

    /// Process a retransmitted request (same transaction key).
    pub fn on_request_retransmit(&mut self) -> Vec<ServerTransactionEvent> {
        let mut events = Vec::new();

        // Retransmit last response if we have one
        if let Some(ref response) = self.last_response {
            events.push(ServerTransactionEvent::SendResponse(response.clone()));
        }
        events.push(ServerTransactionEvent::RetransmittedRequest);

        events
    }

    /// Process an ACK (only relevant for INVITE server transactions).
    pub fn on_ack(&mut self) -> Vec<ServerTransactionEvent> {
        let mut events = Vec::new();
        if self.is_invite && self.invite_state == Some(InviteServerState::Completed) {
            self.invite_state = Some(InviteServerState::Confirmed);
            events.push(ServerTransactionEvent::AckReceived);
        }
        events
    }

    /// Check timers.
    pub fn on_timer_tick(&mut self) -> Vec<ServerTransactionEvent> {
        let mut events = Vec::new();
        let now = Instant::now();

        if self.is_invite {
            match self.invite_state {
                Some(InviteServerState::Completed) => {
                    // Timer H: timeout waiting for ACK
                    if now.duration_since(self.created_at) >= TIMER_H {
                        self.invite_state = Some(InviteServerState::Terminated);
                        events.push(ServerTransactionEvent::Timeout);
                        return events;
                    }
                    // Timer G: retransmit error response
                    if now >= self.next_retransmit {
                        if let Some(ref response) = self.last_response {
                            events.push(ServerTransactionEvent::SendResponse(response.clone()));
                        }
                        self.retransmit_interval = std::cmp::min(self.retransmit_interval * 2, T2);
                        self.next_retransmit = now + self.retransmit_interval;
                    }
                }
                Some(InviteServerState::Confirmed) => {
                    // Timer I: transition to Terminated (absorb time)
                    // For UDP: T4 = 5 seconds
                    if now.duration_since(self.created_at) >= Duration::from_secs(5) {
                        self.invite_state = Some(InviteServerState::Terminated);
                    }
                }
                _ => {}
            }
        } else {
            match self.non_invite_state {
                Some(NonInviteServerState::Completed) => {
                    // Timer J: transition to Terminated
                    if now.duration_since(self.created_at) >= TIMER_J {
                        self.non_invite_state = Some(NonInviteServerState::Terminated);
                    }
                }
                _ => {}
            }
        }

        events
    }

    pub fn is_terminated(&self) -> bool {
        if self.is_invite {
            self.invite_state == Some(InviteServerState::Terminated)
        } else {
            self.non_invite_state == Some(NonInviteServerState::Terminated)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::*;

    fn make_incoming_invite() -> SipRequest {
        crate::parser::parse_request(
            b"INVITE sip:bob@biloxi.com SIP/2.0\r\n\
Via: SIP/2.0/UDP client.atlanta.com;branch=z9hG4bK-srv-test\r\n\
Call-ID: srv-test@client\r\n\
CSeq: 1 INVITE\r\n\
From: <sip:alice@atlanta.com>;tag=a1\r\n\
To: <sip:bob@biloxi.com>\r\n\
Content-Length: 0\r\n\
\r\n"
        ).unwrap()
    }

    fn make_server_response(code: u16, reason: &str) -> SipResponse {
        let raw = format!(
            "SIP/2.0 {} {}\r\n\
Via: SIP/2.0/UDP client.atlanta.com;branch=z9hG4bK-srv-test\r\n\
Call-ID: srv-test@client\r\n\
CSeq: 1 INVITE\r\n\
From: <sip:alice@atlanta.com>;tag=a1\r\n\
To: <sip:bob@biloxi.com>;tag=b1\r\n\
Content-Length: 0\r\n\
\r\n", code, reason
        );
        crate::parser::parse_response(raw.as_bytes()).unwrap()
    }

    #[test]
    fn test_invite_server_proceeding_to_terminated_on_2xx() {
        let (mut txn, initial) = ServerTransaction::new(make_incoming_invite());
        assert!(matches!(initial, ServerTransactionEvent::NewRequest(_)));
        assert_eq!(txn.invite_state, Some(InviteServerState::Proceeding));

        // Send 200 OK
        let ok = make_server_response(200, "OK");
        let events = txn.send_response(ok);
        assert_eq!(events.len(), 1);
        assert!(matches!(events[0], ServerTransactionEvent::SendResponse(_)));
        assert_eq!(txn.invite_state, Some(InviteServerState::Terminated));
    }

    #[test]
    fn test_invite_server_provisional_then_error() {
        let (mut txn, _) = ServerTransaction::new(make_incoming_invite());

        // Send 180 Ringing (provisional)
        let ringing = make_server_response(180, "Ringing");
        let events = txn.send_response(ringing);
        assert_eq!(events.len(), 1);
        assert_eq!(txn.invite_state, Some(InviteServerState::Proceeding));

        // Send 486 Busy Here (error)
        let busy = make_server_response(486, "Busy Here");
        let events = txn.send_response(busy);
        assert_eq!(events.len(), 1);
        assert_eq!(txn.invite_state, Some(InviteServerState::Completed));
    }

    #[test]
    fn test_invite_server_ack_transitions_to_confirmed() {
        let (mut txn, _) = ServerTransaction::new(make_incoming_invite());

        // Send error response
        let busy = make_server_response(486, "Busy Here");
        txn.send_response(busy);
        assert_eq!(txn.invite_state, Some(InviteServerState::Completed));

        // Receive ACK
        let events = txn.on_ack();
        assert_eq!(events.len(), 1);
        assert!(matches!(events[0], ServerTransactionEvent::AckReceived));
        assert_eq!(txn.invite_state, Some(InviteServerState::Confirmed));
    }

    #[test]
    fn test_request_retransmit_sends_last_response() {
        let (mut txn, _) = ServerTransaction::new(make_incoming_invite());

        // Send 180 Ringing
        let ringing = make_server_response(180, "Ringing");
        txn.send_response(ringing);

        // Send 200 OK
        let ok = make_server_response(200, "OK");
        txn.send_response(ok);

        // Retransmit should send last response
        let events = txn.on_request_retransmit();
        assert!(events.iter().any(|e| matches!(e, ServerTransactionEvent::SendResponse(_))));
    }

    #[test]
    fn test_non_invite_server_flow() {
        let options = crate::parser::parse_request(
            b"OPTIONS sip:bob@biloxi.com SIP/2.0\r\n\
Via: SIP/2.0/UDP x;branch=z9hG4bK-nist-1\r\n\
Call-ID: nist@x\r\n\
CSeq: 1 OPTIONS\r\n\
From: <sip:a@b>;tag=1\r\n\
To: <sip:c@d>\r\n\
Content-Length: 0\r\n\
\r\n"
        ).unwrap();

        let (mut txn, _) = ServerTransaction::new(options);
        assert_eq!(txn.non_invite_state, Some(NonInviteServerState::Trying));

        let ok = crate::parser::parse_response(
            b"SIP/2.0 200 OK\r\n\
Via: SIP/2.0/UDP x;branch=z9hG4bK-nist-1\r\n\
Call-ID: nist@x\r\n\
CSeq: 1 OPTIONS\r\n\
From: <sip:a@b>;tag=1\r\n\
To: <sip:c@d>;tag=2\r\n\
Content-Length: 0\r\n\
\r\n"
        ).unwrap();

        let events = txn.send_response(ok);
        assert_eq!(events.len(), 1);
        assert_eq!(txn.non_invite_state, Some(NonInviteServerState::Completed));
    }
}
