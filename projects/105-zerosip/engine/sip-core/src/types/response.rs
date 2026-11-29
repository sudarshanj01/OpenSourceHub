// ---------------------------------------------------------------------------
// SIP Response (RFC 3261 §7.2)
// ---------------------------------------------------------------------------
//
// A SIP response is sent by a server in reply to a request.
//
// Wire format:
//   SIP/2.0 200 OK\r\n
//   Via: SIP/2.0/UDP 10.0.0.1:5060;branch=z9hG4bK...\r\n
//   From: "Alice" <sip:alice@atlanta.com>;tag=...\r\n
//   ...more headers...\r\n
//   \r\n
//   ...optional body...
//
// Status code classes (same concept as HTTP):
//   1xx — Provisional (100 Trying, 180 Ringing, 183 Session Progress)
//   2xx — Success (200 OK)
//   3xx — Redirection (301 Moved Permanently, 302 Moved Temporarily)
//   4xx — Client Error (400 Bad Request, 401 Unauthorized, 404 Not Found, 408 Request Timeout)
//   5xx — Server Error (500 Server Internal Error, 503 Service Unavailable)
//   6xx — Global Failure (600 Busy Everywhere, 603 Decline)

use super::{SipVersion, Header};

/// A fully parsed SIP response message.
#[derive(Debug, Clone, PartialEq)]
pub struct SipResponse {
    /// SIP version (always SIP/2.0 in practice).
    pub version: SipVersion,
    /// Three-digit status code (100-699).
    pub status_code: u16,
    /// Human-readable reason phrase (e.g., "OK", "Ringing", "Not Found").
    pub reason_phrase: String,
    /// All headers, in the order they appeared in the message.
    pub headers: Vec<Header>,
    /// The message body (empty vec if no body).
    pub body: Vec<u8>,
}

impl SipResponse {
    /// Returns true if this is a provisional response (1xx).
    pub fn is_provisional(&self) -> bool {
        (100..200).contains(&self.status_code)
    }

    /// Returns true if this is a success response (2xx).
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status_code)
    }

    /// Returns true if this is a failure response (3xx-6xx).
    pub fn is_failure(&self) -> bool {
        self.status_code >= 300
    }

    /// Get the Call-ID header value, if present.
    pub fn call_id(&self) -> Option<&str> {
        self.headers.iter().find_map(|h| match h {
            Header::CallId(id) => Some(id.as_str()),
            _ => None,
        })
    }

    /// Parse the SDP body, if present.
    /// Returns Ok(None) if the body is empty.
    pub fn sdp(&self) -> Result<Option<crate::sdp::SessionDescription>, crate::error::ParseError> {
        if self.body.is_empty() {
            Ok(None)
        } else {
            crate::sdp::parse_sdp(&self.body).map(Some)
        }
    }
}

