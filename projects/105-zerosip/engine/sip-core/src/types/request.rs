// ---------------------------------------------------------------------------
// SIP Request (RFC 3261 §7.1)
// ---------------------------------------------------------------------------
//
// A SIP request is what a client sends to initiate an action.
//
// Wire format:
//   INVITE sip:bob@biloxi.com SIP/2.0\r\n
//   Via: SIP/2.0/UDP 10.0.0.1:5060;branch=z9hG4bK...\r\n
//   From: "Alice" <sip:alice@atlanta.com>;tag=...\r\n
//   ...more headers...\r\n
//   \r\n
//   ...optional body (usually SDP)...

use super::{SipVersion, Header};
use super::method::Method;
use super::uri::SipUri;

/// A fully parsed SIP request message.
///
/// RUST CONCEPT — Vec<u8> for body:
///   The body is stored as `Vec<u8>` (owned byte vector) rather than `String`
///   because SIP bodies can be binary (e.g., ISUP, multipart MIME). SDP happens
///   to be text, but the SIP layer shouldn't assume that.
#[derive(Debug, Clone, PartialEq)]
pub struct SipRequest {
    /// The method (INVITE, BYE, etc.)
    pub method: Method,
    /// The Request-URI — where to send this request.
    pub uri: SipUri,
    /// SIP version (always SIP/2.0 in practice).
    pub version: SipVersion,
    /// All headers, in the order they appeared in the message.
    pub headers: Vec<Header>,
    /// The message body (empty vec if no body).
    pub body: Vec<u8>,
}

impl SipRequest {
    /// Find the first header matching a predicate.
    /// Useful for looking up specific header types.
    pub fn header(&self, pred: impl Fn(&Header) -> bool) -> Option<&Header> {
        self.headers.iter().find(|h| pred(h))
    }

    /// Get the Call-ID header value, if present.
    pub fn call_id(&self) -> Option<&str> {
        self.headers.iter().find_map(|h| match h {
            Header::CallId(id) => Some(id.as_str()),
            _ => None,
        })
    }

    /// Get the CSeq header, if present.
    pub fn cseq(&self) -> Option<&super::CSeqHeader> {
        self.headers.iter().find_map(|h| match h {
            Header::CSeq(cseq) => Some(cseq),
            _ => None,
        })
    }

    /// Get the Content-Length header value, if present.
    pub fn content_length(&self) -> Option<u32> {
        self.headers.iter().find_map(|h| match h {
            Header::ContentLength(len) => Some(*len),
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

