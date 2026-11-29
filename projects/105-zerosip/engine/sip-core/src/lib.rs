// ---------------------------------------------------------------------------
// sip-core: the heart of the SIP protocol engine
// ---------------------------------------------------------------------------
//
// This crate contains ALL protocol logic. It is pure Rust with zero
// language-specific code — no Python, no Node, no FFI concerns.
//
// Module structure:
//
//   types/       — Data types: Method, SipUri, Header, Request, Response
//   parser/      — nom-based parser: raw bytes → structured types
//   error        — Error types for the entire crate
//   transport/   — async UDP/TCP/TLS via tokio
//   transaction/ — RFC 3261 transaction state machines & TransactionManager
//   sdp/         — SDP body parsing & codec negotiation
//   dialog/      — RFC 3261 dialog tracking for established calls
//   auth/        — RFC 2617 / RFC 3261 §22 Digest Authentication
//   agent/       — High-level UserAgent engine for making and receiving calls
//   rtp/         — RFC 3550 RTP/RTCP Real-Time Audio Transport

pub mod error;
pub mod types;
pub mod parser;
pub mod transport;
pub mod transaction;
pub mod sdp;
pub mod dialog;
pub mod auth;
pub mod agent;
pub mod rtp;
pub mod engine;
