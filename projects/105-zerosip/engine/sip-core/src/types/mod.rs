// ---------------------------------------------------------------------------
// types/ — all the data structures that represent a parsed SIP message
// ---------------------------------------------------------------------------
//
// These are "dumb" data containers with no parsing logic. The parser module
// constructs them; consumers read them. This separation keeps the types
// reusable (e.g., you might construct a SipRequest programmatically to SEND
// a message, not just to represent one you parsed).

mod method;
mod uri;
mod header;
mod request;
mod response;
mod serialize;

// Re-export everything so consumers can write `use sip_core::types::Method`
// instead of `use sip_core::types::method::Method`.
pub use method::Method;
pub use uri::{SipUri, Scheme};
pub use header::*;
pub use request::SipRequest;
pub use response::SipResponse;

/// SIP version — almost always "SIP/2.0" in practice, but we parse and store
/// the actual numbers for correctness.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SipVersion {
    pub major: u8,
    pub minor: u8,
}

impl SipVersion {
    /// The standard SIP/2.0 version used by RFC 3261.
    pub fn two_dot_zero() -> Self {
        SipVersion { major: 2, minor: 0 }
    }
}

impl std::fmt::Display for SipVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SIP/{}.{}", self.major, self.minor)
    }
}

/// A parsed SIP message — either a request or a response.
///
/// This enum is the top-level return type of the "parse any message" function.
/// Rust enums are "tagged unions" — they can hold different data for each variant,
/// and the compiler ensures you handle both cases when pattern matching.
#[derive(Debug, Clone, PartialEq)]
pub enum SipMessage {
    Request(SipRequest),
    Response(SipResponse),
}
