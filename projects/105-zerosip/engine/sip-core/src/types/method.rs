// ---------------------------------------------------------------------------
// SIP Methods (RFC 3261 §7.1)
// ---------------------------------------------------------------------------
//
// A SIP "method" is the verb in a request — what action the sender wants.
// The core methods defined in RFC 3261 are below. The spec is extensible,
// so we include an `Extension(String)` variant for methods we don't know about.
//
// RUST CONCEPT — Enums:
//   Rust enums are much more powerful than Java/C enums. Each variant can carry
//   different data (like `Extension(String)` below). Combined with `match`
//   (pattern matching), the compiler ensures you handle every possible variant
//   — no "default" case needed, and if you add a new variant later, every
//   match statement that doesn't handle it becomes a compile error.

use std::fmt;

/// SIP request methods as defined in RFC 3261 and common extensions.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Method {
    /// Initiates a session (call setup). The most important method in SIP.
    Invite,
    /// Confirms receipt of a final response to INVITE. Part of the 3-way handshake.
    Ack,
    /// Terminates an established dialog (hangs up a call).
    Bye,
    /// Cancels a pending INVITE (before a final response is received).
    Cancel,
    /// Registers a user's contact address with a registrar server.
    Register,
    /// Queries the capabilities of a server (often used as a keep-alive/ping).
    Options,
    /// Any method not in the core RFC — SIP is extensible by design.
    /// Examples: SUBSCRIBE, NOTIFY, PUBLISH, INFO, UPDATE, REFER, MESSAGE, PRACK
    Extension(String),
}

impl Method {
    /// Parse a method name from a string slice.
    /// SIP methods are case-sensitive per RFC 3261, and always uppercase by convention.
    pub fn from_str(s: &str) -> Self {
        match s {
            "INVITE" => Method::Invite,
            "ACK" => Method::Ack,
            "BYE" => Method::Bye,
            "CANCEL" => Method::Cancel,
            "REGISTER" => Method::Register,
            "OPTIONS" => Method::Options,
            _ => Method::Extension(s.to_string()),
        }
    }

    /// Returns the canonical string representation of this method.
    pub fn as_str(&self) -> &str {
        match self {
            Method::Invite => "INVITE",
            Method::Ack => "ACK",
            Method::Bye => "BYE",
            Method::Cancel => "CANCEL",
            Method::Register => "REGISTER",
            Method::Options => "OPTIONS",
            Method::Extension(s) => s.as_str(),
        }
    }
}

/// Display formats the method as its string name — useful for logging and serialization.
impl fmt::Display for Method {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}
