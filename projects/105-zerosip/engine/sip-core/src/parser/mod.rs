// ---------------------------------------------------------------------------
// parser/mod.rs — top-level SIP message parser
// ---------------------------------------------------------------------------
//
// This is the public API of the parser module. It provides three entry points:
//
//   parse_request(bytes)  → Result<SipRequest, ParseError>
//   parse_response(bytes) → Result<SipResponse, ParseError>
//   parse_message(bytes)  → Result<SipMessage, ParseError>  (auto-detects type)
//
// RUST CONCEPT — Result<T, E>:
//   Every public parse function returns `Result`. The caller MUST handle the error
//   case — the compiler won't let you ignore it. This is fundamentally different
//   from C, where a parse function might return NULL (which you can forget to check)
//   or write to a buffer without bounds checking. Here, malformed input is a
//   compile-time-enforced concern, not a runtime surprise.
//
// RUST CONCEPT — modules and visibility:
//   Sub-modules (common, uri, headers, request, response) are `pub(crate)` by
//   default — visible within this crate but not to external consumers. The only
//   public API is what we explicitly `pub use` or `pub fn` here.

pub(crate) mod common;
pub(crate) mod uri;
pub(crate) mod headers;
pub(crate) mod request;
pub(crate) mod response;

use crate::error::ParseError;
use crate::types::{
    SipMessage,
    SipRequest, SipResponse,
    Header,
};
use self::common::header_value;
use self::headers::parse_header_by_name;
use self::request::parse_request_line;
use self::response::parse_status_line;

/// Split a raw SIP message into three parts:
///   1. The first line (Request-Line or Status-Line)
///   2. The headers section (everything between first line and blank line)
///   3. The body (everything after the blank line)
///
/// The boundary between headers and body is a blank line: CRLF CRLF.
fn split_message(input: &[u8]) -> Result<(&[u8], Vec<Header>, Vec<u8>), ParseError> {
    // Find the first line (terminated by CRLF)
    let first_line_end = find_crlf(input)
        .ok_or_else(|| ParseError::MalformedMessage("no CRLF found in message".into()))?;

    let first_line = &input[..first_line_end];
    let after_first_line = skip_crlf(&input[first_line_end..]);

    // Parse headers until we hit a blank line (CRLF immediately after a CRLF)
    let mut headers = Vec::new();
    let mut remaining = after_first_line;

    loop {
        // Check for blank line (end of headers)
        if remaining.is_empty() {
            break;
        }
        if remaining.starts_with(b"\r\n") || remaining.starts_with(b"\n") {
            remaining = skip_crlf(remaining);
            break;
        }

        // Parse header name: everything before ':'
        let colon_pos = remaining
            .iter()
            .position(|&b| b == b':')
            .ok_or_else(|| {
                ParseError::InvalidHeader("header line without colon".into())
            })?;

        let name = std::str::from_utf8(&remaining[..colon_pos])
            .map_err(|_| ParseError::InvalidHeader("non-UTF8 header name".into()))?
            .trim();

        // Parse header value: everything after ':' until CRLF (handling line folding)
        let value_start = &remaining[colon_pos + 1..];
        // Skip optional whitespace after ':'
        let value_start = skip_optional_whitespace(value_start);

        match header_value(value_start) {
            Ok((after_value, value)) => {
                let header = parse_header_by_name(name, &value);
                headers.push(header);
                // Skip the CRLF that terminates this header line
                remaining = skip_crlf(after_value);
            }
            Err(_) => {
                // If header_value fails, take everything to the next CRLF as raw value
                let line_end = find_crlf(value_start).unwrap_or(value_start.len());
                let value = std::str::from_utf8(&value_start[..line_end])
                    .unwrap_or("")
                    .trim()
                    .to_string();
                headers.push(Header::Other {
                    name: name.to_string(),
                    value,
                });
                remaining = if line_end < value_start.len() {
                    skip_crlf(&value_start[line_end..])
                } else {
                    &[]
                };
            }
        }
    }

    // Remaining bytes are the body
    let body = remaining.to_vec();

    Ok((first_line, headers, body))
}

/// Find the position of the first CRLF (or bare LF).
fn find_crlf(input: &[u8]) -> Option<usize> {
    for i in 0..input.len() {
        if input[i] == b'\n' {
            if i > 0 && input[i - 1] == b'\r' {
                return Some(i - 1);
            }
            return Some(i);
        }
    }
    None
}

/// Skip past a CRLF (or bare LF) at the current position.
fn skip_crlf(input: &[u8]) -> &[u8] {
    if input.starts_with(b"\r\n") {
        &input[2..]
    } else if input.starts_with(b"\n") {
        &input[1..]
    } else {
        input
    }
}

/// Skip optional leading whitespace (SP/HTAB).
fn skip_optional_whitespace(input: &[u8]) -> &[u8] {
    let mut i = 0;
    while i < input.len() && (input[i] == b' ' || input[i] == b'\t') {
        i += 1;
    }
    &input[i..]
}

/// Parse a complete SIP request from raw bytes.
///
/// # Example
/// ```
/// use sip_core::parser::parse_request;
/// use sip_core::types::Method;
///
/// let raw = b"INVITE sip:bob@biloxi.com SIP/2.0\r\n\
///             Via: SIP/2.0/UDP pc33.atlanta.com;branch=z9hG4bK776\r\n\
///             To: <sip:bob@biloxi.com>\r\n\
///             From: \"Alice\" <sip:alice@atlanta.com>;tag=1928301774\r\n\
///             Call-ID: a84b4c76e66710@pc33.atlanta.com\r\n\
///             CSeq: 314159 INVITE\r\n\
///             Max-Forwards: 70\r\n\
///             Content-Length: 0\r\n\
///             \r\n";
///
/// let request = parse_request(raw).unwrap();
/// assert_eq!(request.method, Method::Invite);
/// ```
pub fn parse_request(input: &[u8]) -> Result<SipRequest, ParseError> {
    if input.is_empty() {
        return Err(ParseError::Incomplete("empty input".into()));
    }

    let (first_line, headers, body) = split_message(input)?;

    // Parse the request line
    let (_, (method, uri, version)) = parse_request_line(first_line)
        .map_err(|e| ParseError::MalformedMessage(format!("invalid request line: {}", e)))?;

    // Determine actual body based on Content-Length if present
    let content_length = headers.iter().find_map(|h| match h {
        Header::ContentLength(len) => Some(*len as usize),
        _ => None,
    });

    let actual_body = match content_length {
        Some(len) => {
            if body.len() >= len {
                body[..len].to_vec()
            } else {
                body
            }
        }
        None => body,
    };

    Ok(SipRequest {
        method,
        uri,
        version,
        headers,
        body: actual_body,
    })
}

/// Parse a complete SIP response from raw bytes.
///
/// # Example
/// ```
/// use sip_core::parser::parse_response;
///
/// let raw = b"SIP/2.0 200 OK\r\n\
///             Via: SIP/2.0/UDP pc33.atlanta.com;branch=z9hG4bK776\r\n\
///             To: <sip:bob@biloxi.com>;tag=a6c85cf\r\n\
///             From: \"Alice\" <sip:alice@atlanta.com>;tag=1928301774\r\n\
///             Call-ID: a84b4c76e66710@pc33.atlanta.com\r\n\
///             CSeq: 314159 INVITE\r\n\
///             Content-Length: 0\r\n\
///             \r\n";
///
/// let response = parse_response(raw).unwrap();
/// assert_eq!(response.status_code, 200);
/// assert_eq!(response.reason_phrase, "OK");
/// ```
pub fn parse_response(input: &[u8]) -> Result<SipResponse, ParseError> {
    if input.is_empty() {
        return Err(ParseError::Incomplete("empty input".into()));
    }

    let (first_line, headers, body) = split_message(input)?;

    // Parse the status line
    let (_, (version, status_code, reason_phrase)) = parse_status_line(first_line)
        .map_err(|e| ParseError::MalformedMessage(format!("invalid status line: {}", e)))?;

    // Determine actual body based on Content-Length if present
    let content_length = headers.iter().find_map(|h| match h {
        Header::ContentLength(len) => Some(*len as usize),
        _ => None,
    });

    let actual_body = match content_length {
        Some(len) => {
            if body.len() >= len {
                body[..len].to_vec()
            } else {
                body
            }
        }
        None => body,
    };

    Ok(SipResponse {
        version,
        status_code,
        reason_phrase,
        headers,
        body: actual_body,
    })
}

/// Parse a SIP message (auto-detect request vs response).
///
/// Heuristic: if the first bytes are "SIP/", it's a response. Otherwise, it's a request.
/// This is reliable because SIP request lines always start with a method name (which
/// is always an uppercase ASCII token like "INVITE"), while response lines always
/// start with "SIP/2.0".
pub fn parse_message(input: &[u8]) -> Result<SipMessage, ParseError> {
    if input.is_empty() {
        return Err(ParseError::Incomplete("empty input".into()));
    }

    if input.starts_with(b"SIP/") {
        parse_response(input).map(SipMessage::Response)
    } else {
        parse_request(input).map(SipMessage::Request)
    }
}

// ===========================================================================
// Integration tests — realistic SIP messages
// ===========================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::*;

    // -----------------------------------------------------------------------
    // Test 1: Valid INVITE request (realistic, based on RFC 3261 §24.1)
    // -----------------------------------------------------------------------
    #[test]
    fn test_parse_valid_invite_request() {
        let raw = b"INVITE sip:bob@biloxi.com SIP/2.0\r\n\
Via: SIP/2.0/UDP pc33.atlanta.com;branch=z9hG4bK776asdhds\r\n\
Max-Forwards: 70\r\n\
To: Bob <sip:bob@biloxi.com>\r\n\
From: Alice <sip:alice@atlanta.com>;tag=1928301774\r\n\
Call-ID: a84b4c76e66710@pc33.atlanta.com\r\n\
CSeq: 314159 INVITE\r\n\
Contact: <sip:alice@pc33.atlanta.com>\r\n\
Content-Type: application/sdp\r\n\
Content-Length: 142\r\n\
\r\n\
v=0\r\n\
o=alice 53655765 2353687637 IN IP4 pc33.atlanta.com\r\n\
s=-\r\n\
c=IN IP4 pc33.atlanta.com\r\n\
t=0 0\r\n\
m=audio 3456 RTP/AVP 0 1 3\r\n\
a=rtpmap:0 PCMU/8000\r\n";

        let request = parse_request(raw).expect("should parse valid INVITE");

        // Verify method
        assert_eq!(request.method, Method::Invite);

        // Verify Request-URI
        assert_eq!(request.uri.user, Some("bob".to_string()));
        assert_eq!(request.uri.host, "biloxi.com");

        // Verify version
        assert_eq!(request.version, SipVersion::two_dot_zero());

        // Verify Via header
        let via = request.headers.iter().find_map(|h| match h {
            Header::Via(v) => Some(v),
            _ => None,
        });
        assert!(via.is_some(), "Via header should be present");
        let via = via.unwrap();
        assert_eq!(via.transport, Transport::Udp);
        assert_eq!(via.host, "pc33.atlanta.com");
        assert_eq!(via.branch, Some("z9hG4bK776asdhds".to_string()));

        // Verify Max-Forwards
        let mf = request.headers.iter().find_map(|h| match h {
            Header::MaxForwards(v) => Some(*v),
            _ => None,
        });
        assert_eq!(mf, Some(70));

        // Verify Call-ID
        assert_eq!(
            request.call_id(),
            Some("a84b4c76e66710@pc33.atlanta.com")
        );

        // Verify CSeq
        let cseq = request.cseq().expect("CSeq should be present");
        assert_eq!(cseq.sequence, 314159);
        assert_eq!(cseq.method, Method::Invite);

        // Verify Content-Length
        assert_eq!(request.content_length(), Some(142));

        // Verify body is present and has the right size
        assert_eq!(request.body.len(), 142);
        assert!(request.body.starts_with(b"v=0"));
    }

    // -----------------------------------------------------------------------
    // Test 2: Valid 200 OK response
    // -----------------------------------------------------------------------
    #[test]
    fn test_parse_valid_200_ok_response() {
        let raw = b"SIP/2.0 200 OK\r\n\
Via: SIP/2.0/UDP pc33.atlanta.com;branch=z9hG4bK776asdhds;received=192.0.2.1\r\n\
To: Bob <sip:bob@biloxi.com>;tag=a6c85cf\r\n\
From: Alice <sip:alice@atlanta.com>;tag=1928301774\r\n\
Call-ID: a84b4c76e66710@pc33.atlanta.com\r\n\
CSeq: 314159 INVITE\r\n\
Contact: <sip:bob@192.0.2.4>\r\n\
Content-Type: application/sdp\r\n\
Content-Length: 0\r\n\
\r\n";

        let response = parse_response(raw).expect("should parse valid 200 OK");

        assert_eq!(response.status_code, 200);
        assert_eq!(response.reason_phrase, "OK");
        assert_eq!(response.version, SipVersion::two_dot_zero());
        assert!(response.is_success());
        assert!(!response.is_provisional());
        assert!(!response.is_failure());

        // Verify To header has a tag (added by responder)
        let to = response.headers.iter().find_map(|h| match h {
            Header::To(addr) => Some(addr),
            _ => None,
        });
        assert!(to.is_some());
        assert_eq!(to.unwrap().tag, Some("a6c85cf".to_string()));

        // Verify the Via has the "received" parameter
        let via = response.headers.iter().find_map(|h| match h {
            Header::Via(v) => Some(v),
            _ => None,
        });
        assert!(via.is_some());
        let via = via.unwrap();
        let received = via
            .parameters
            .iter()
            .find(|(k, _)| k == "received")
            .map(|(_, v)| v.clone())
            .flatten();
        assert_eq!(received, Some("192.0.2.1".to_string()));

        // Empty body
        assert!(response.body.is_empty());
    }

    // -----------------------------------------------------------------------
    // Test 3: Auto-detect request vs response
    // -----------------------------------------------------------------------
    #[test]
    fn test_parse_message_auto_detect() {
        let request_raw = b"BYE sip:alice@atlanta.com SIP/2.0\r\n\
Via: SIP/2.0/UDP 192.0.2.4;branch=z9hG4bKnashds10\r\n\
From: Bob <sip:bob@biloxi.com>;tag=a6c85cf\r\n\
To: Alice <sip:alice@atlanta.com>;tag=1928301774\r\n\
Call-ID: a84b4c76e66710@pc33.atlanta.com\r\n\
CSeq: 231 BYE\r\n\
Content-Length: 0\r\n\
\r\n";

        let msg = parse_message(request_raw).expect("should parse BYE request");
        match msg {
            SipMessage::Request(req) => {
                assert_eq!(req.method, Method::Bye);
            }
            _ => panic!("Expected Request, got Response"),
        }

        let response_raw = b"SIP/2.0 180 Ringing\r\n\
Via: SIP/2.0/UDP pc33.atlanta.com;branch=z9hG4bK776\r\n\
To: <sip:bob@biloxi.com>;tag=xyz\r\n\
From: <sip:alice@atlanta.com>;tag=1928301774\r\n\
Call-ID: a84b4c76e66710@pc33.atlanta.com\r\n\
CSeq: 314159 INVITE\r\n\
Content-Length: 0\r\n\
\r\n";

        let msg = parse_message(response_raw).expect("should parse 180 Ringing");
        match msg {
            SipMessage::Response(resp) => {
                assert_eq!(resp.status_code, 180);
                assert!(resp.is_provisional());
            }
            _ => panic!("Expected Response, got Request"),
        }
    }

    // -----------------------------------------------------------------------
    // Test 4: Malformed input — missing required CRLF separator
    // -----------------------------------------------------------------------
    #[test]
    fn test_malformed_no_crlf() {
        let raw = b"INVITE sip:bob@biloxi.com SIP/2.0";
        let result = parse_request(raw);
        assert!(result.is_err(), "Should fail on message with no CRLF");
        match result.unwrap_err() {
            ParseError::MalformedMessage(_) => {} // expected
            other => panic!("Expected MalformedMessage, got {:?}", other),
        }
    }

    // -----------------------------------------------------------------------
    // Test 5: Malformed input — empty input
    // -----------------------------------------------------------------------
    #[test]
    fn test_malformed_empty_input() {
        let result = parse_request(b"");
        assert!(result.is_err());
        match result.unwrap_err() {
            ParseError::Incomplete(_) => {} // expected
            other => panic!("Expected Incomplete, got {:?}", other),
        }
    }

    // -----------------------------------------------------------------------
    // Test 6: Malformed input — garbage data
    // -----------------------------------------------------------------------
    #[test]
    fn test_malformed_garbage() {
        let raw = b"this is not a sip message at all\r\n\r\n";
        let result = parse_request(raw);
        // Should fail because the request line doesn't parse, not panic
        assert!(result.is_err());
    }

    // -----------------------------------------------------------------------
    // Test 7: Malformed input — invalid status code
    // -----------------------------------------------------------------------
    #[test]
    fn test_malformed_response_bad_status() {
        let raw = b"SIP/2.0 abc NotANumber\r\n\
Call-ID: test@test\r\n\
\r\n";
        let result = parse_response(raw);
        assert!(result.is_err());
    }

    // -----------------------------------------------------------------------
    // Test 8: OPTIONS request (keep-alive ping, common in production)
    // -----------------------------------------------------------------------
    #[test]
    fn test_parse_options_request() {
        let raw = b"OPTIONS sip:carol@chicago.com SIP/2.0\r\n\
Via: SIP/2.0/TCP proxy.chicago.com:5060;branch=z9hG4bK2d4790.1\r\n\
Max-Forwards: 70\r\n\
To: <sip:carol@chicago.com>\r\n\
From: Alice <sip:alice@atlanta.com>;tag=1234\r\n\
Call-ID: options-check-12345@atlanta.com\r\n\
CSeq: 1 OPTIONS\r\n\
Content-Length: 0\r\n\
\r\n";

        let request = parse_request(raw).expect("should parse OPTIONS request");
        assert_eq!(request.method, Method::Options);

        // Verify Via uses TCP
        let via = request.headers.iter().find_map(|h| match h {
            Header::Via(v) => Some(v),
            _ => None,
        });
        assert_eq!(via.unwrap().transport, Transport::Tcp);
    }

    // -----------------------------------------------------------------------
    // Test 9: Truncated message (header section cut off)
    // -----------------------------------------------------------------------
    #[test]
    fn test_truncated_headers() {
        // Message ends mid-header, no blank line to terminate headers
        let raw = b"INVITE sip:bob@biloxi.com SIP/2.0\r\n\
Via: SIP/2.0/UDP pc33.atlanta.com;branch=z9hG4bK776\r\n\
Call-ID: test@test\r\n";

        // This should parse what it can — we have a valid request line and some headers
        // The lack of a blank line means the parser treats remaining input as headers
        let result = parse_request(raw);
        // This should succeed with the headers it found, just no body
        assert!(result.is_ok());
        let request = result.unwrap();
        assert_eq!(request.method, Method::Invite);
        assert!(request.body.is_empty());
    }

    // -----------------------------------------------------------------------
    // Test 10: Request with unknown/extension headers
    // -----------------------------------------------------------------------
    #[test]
    fn test_unknown_headers_preserved() {
        let raw = b"INVITE sip:bob@biloxi.com SIP/2.0\r\n\
Via: SIP/2.0/UDP pc33.atlanta.com;branch=z9hG4bK776\r\n\
X-Custom-Header: custom-value-123\r\n\
P-Asserted-Identity: <sip:alice@atlanta.com>\r\n\
Call-ID: test@test\r\n\
CSeq: 1 INVITE\r\n\
Content-Length: 0\r\n\
\r\n";

        let request = parse_request(raw).expect("should parse with unknown headers");

        // Find the custom headers
        let custom_headers: Vec<_> = request
            .headers
            .iter()
            .filter_map(|h| match h {
                Header::Other { name, value } => Some((name.as_str(), value.as_str())),
                _ => None,
            })
            .collect();

        assert!(custom_headers
            .iter()
            .any(|(n, v)| *n == "X-Custom-Header" && *v == "custom-value-123"));
        assert!(custom_headers
            .iter()
            .any(|(n, _)| *n == "P-Asserted-Identity"));
    }

    // -----------------------------------------------------------------------
    // Test 11: Response categories
    // -----------------------------------------------------------------------
    #[test]
    fn test_response_categories() {
        let make_response = |code: u16, reason: &str| -> SipResponse {
            let raw = format!(
                "SIP/2.0 {} {}\r\n\
                 Via: SIP/2.0/UDP x;branch=z9hG4bK1\r\n\
                 Call-ID: test@test\r\n\
                 CSeq: 1 INVITE\r\n\
                 From: <sip:a@b>;tag=1\r\n\
                 To: <sip:c@d>\r\n\
                 Content-Length: 0\r\n\
                 \r\n",
                code, reason
            );
            parse_response(raw.as_bytes()).unwrap()
        };

        let trying = make_response(100, "Trying");
        assert!(trying.is_provisional());
        assert!(!trying.is_success());

        let ok = make_response(200, "OK");
        assert!(ok.is_success());
        assert!(!ok.is_provisional());

        let not_found = make_response(404, "Not Found");
        assert!(not_found.is_failure());
        assert!(!not_found.is_success());

        let busy = make_response(600, "Busy Everywhere");
        assert!(busy.is_failure());
    }
}
