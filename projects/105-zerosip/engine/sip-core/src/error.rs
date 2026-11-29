// ---------------------------------------------------------------------------
// Error types for sip-core
// ---------------------------------------------------------------------------
//
// Rust's error handling philosophy: functions that can fail return
// `Result<SuccessType, ErrorType>`. There are no exceptions, no nulls-that-crash,
// and the compiler FORCES you to handle the error case. This is the single
// biggest safety win over C for parsing untrusted network input.
//
// `thiserror` is a derive macro that auto-implements the `std::error::Error`
// trait and the `Display` trait for our error enum. Each `#[error("...")]`
// attribute becomes the Display implementation for that variant.

use thiserror::Error;

/// Errors that can occur when parsing a SIP message from raw bytes.
///
/// These are returned as the `Err` variant of `Result` — the parser will
/// NEVER panic on malformed input, which is the whole point of doing this in
/// Rust instead of C.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum ParseError {
    /// The input ended before a complete message could be parsed.
    /// In a streaming context (TCP), this means "wait for more data."
    #[error("incomplete message: {0}")]
    Incomplete(String),

    /// The SIP method in the request line is not recognized.
    #[error("invalid method: {0}")]
    InvalidMethod(String),

    /// The SIP URI could not be parsed.
    #[error("invalid URI: {0}")]
    InvalidUri(String),

    /// The SIP-Version field (should be "SIP/2.0") is malformed.
    #[error("invalid SIP version: {0}")]
    InvalidVersion(String),

    /// The status code in a response is out of range or non-numeric.
    #[error("invalid status code: {0}")]
    InvalidStatusCode(String),

    /// A header value could not be parsed into its expected structured type.
    #[error("invalid header: {0}")]
    InvalidHeader(String),

    /// A required header (e.g., Via, From, To, Call-ID, CSeq) is missing.
    /// RFC 3261 §8.1.1 mandates these in every SIP message.
    #[error("missing required header: {0}")]
    MissingRequiredHeader(String),

    /// The message body is malformed (e.g., Content-Length doesn't match).
    #[error("invalid body: {0}")]
    InvalidBody(String),

    /// Catch-all for structural problems (e.g., no CRLF CRLF separator).
    #[error("malformed message: {0}")]
    MalformedMessage(String),
}
