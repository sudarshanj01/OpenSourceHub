// ---------------------------------------------------------------------------
// transaction/ — RFC 3261 Transaction State Machines
// ---------------------------------------------------------------------------
//
// A SIP "transaction" is the fundamental unit of SIP interaction:
//   Client sends Request → Server sends one or more Responses
//
// RFC 3261 §17 defines four transaction types, each with its own state machine:
//   1. INVITE Client Transaction (ICT) — §17.1.1
//   2. Non-INVITE Client Transaction (NICT) — §17.1.2
//   3. INVITE Server Transaction (IST) — §17.2.1
//   4. Non-INVITE Server Transaction (NIST) — §17.2.2
//
// Why separate INVITE from non-INVITE?
//   INVITE establishes a dialog (a call). It uses a 3-way handshake:
//     INVITE → (provisional 1xx) → final response (2xx) → ACK
//   Non-INVITE is simpler: Request → Response. No ACK needed.
//
// RUST CONCEPT — enums as state machines:
//   Rust enums are perfect for modeling finite state machines. Each variant
//   is a state, and the `match` expression ensures all states are handled.
//   The compiler prevents "impossible" transitions at compile time.
//
// ARCHITECTURE:
//   Transactions sit BETWEEN transport and application:
//     Transport (UDP) → Transaction layer → Application/Dialog layer
//   They handle retransmissions, timeout detection, and response matching.

pub mod client;
pub mod server;
pub mod key;
pub mod manager;

pub use client::{ClientTransaction, ClientTransactionEvent};
pub use server::{ServerTransaction, ServerTransactionEvent};
pub use key::TransactionKey;
pub use manager::{TransactionManager, TransactionManagerEvent};

