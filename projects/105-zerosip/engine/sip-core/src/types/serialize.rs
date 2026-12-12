// ---------------------------------------------------------------------------
// Serialization: SIP types → wire-format bytes
// ---------------------------------------------------------------------------
//
// This module implements the reverse of parsing: turning structured SIP types
// back into the byte sequences that go on the wire. This is needed before we
// can send any SIP messages over a transport (Phase 2).
//
// RUST CONCEPT — the `Display` trait vs custom serialization:
//   We COULD implement `std::fmt::Display` for everything, but Display is
//   meant for human-readable output. Instead we provide explicit `to_bytes()`
//   methods that produce the exact wire format per RFC 3261. These are then
//   also used by Display implementations for convenience.
//
// IMPORTANT: serialization always uses CRLF (\r\n), never bare LF.
// We are lenient on INPUT (accept bare LF) but strict on OUTPUT.

use std::fmt::Write;

use super::header::*;
use super::Header;

// ---------------------------------------------------------------------------
// NameAddr serialization
// ---------------------------------------------------------------------------
impl NameAddr {
    /// Serialize this name-addr to wire format.
    ///
    /// Examples:
    ///   `"Alice" <sip:alice@atlanta.com>;tag=1928301774`
    ///   `<sip:bob@biloxi.com>`
    pub fn to_wire_string(&self) -> String {
        let mut s = String::new();
        if let Some(ref dn) = self.display_name {
            write!(s, "\"{}\" ", dn).unwrap();
        }
        write!(s, "<{}>", self.uri).unwrap();
        if let Some(ref tag) = self.tag {
            write!(s, ";tag={}", tag).unwrap();
        }
        for (key, value) in &self.parameters {
            if key.eq_ignore_ascii_case("tag") {
                continue; // already emitted above
            }
            match value {
                Some(v) => write!(s, ";{}={}", key, v).unwrap(),
                None => write!(s, ";{}", key).unwrap(),
            }
        }
        s
    }
}

// ---------------------------------------------------------------------------
// ViaHeader serialization
// ---------------------------------------------------------------------------
impl ViaHeader {
    /// Serialize this Via header to wire format.
    ///
    /// Example: `SIP/2.0/UDP 10.0.0.1:5060;branch=z9hG4bK776`
    pub fn to_wire_string(&self) -> String {
        let mut s = format!("{}/{} {}", self.protocol, self.transport, self.host);
        if let Some(port) = self.port {
            write!(s, ":{}", port).unwrap();
        }
        let mut has_branch = false;
        for (key, value) in &self.parameters {
            if key.eq_ignore_ascii_case("branch") {
                has_branch = true;
            }
            match value {
                Some(v) => write!(s, ";{}={}", key, v).unwrap(),
                None => write!(s, ";{}", key).unwrap(),
            }
        }
        if !has_branch {
            if let Some(ref b) = self.branch {
                write!(s, ";branch={}", b).unwrap();
            }
        }
        s
    }
}

// ---------------------------------------------------------------------------
// Header serialization
// ---------------------------------------------------------------------------
impl Header {
    /// Serialize this header to a complete header line (name: value), WITHOUT
    /// the trailing CRLF. The caller appends CRLF.
    pub fn to_wire_string(&self) -> String {
        match self {
            Header::Via(via) => format!("Via: {}", via.to_wire_string()),
            Header::From(addr) => format!("From: {}", addr.to_wire_string()),
            Header::To(addr) => format!("To: {}", addr.to_wire_string()),
            Header::CallId(id) => format!("Call-ID: {}", id),
            Header::CSeq(cseq) => format!("CSeq: {} {}", cseq.sequence, cseq.method),
            Header::Contact(ContactValue::Star) => "Contact: *".to_string(),
            Header::Contact(ContactValue::Addresses(addrs)) => {
                let addrs_str: Vec<String> = addrs.iter()
                    .map(|a| a.to_wire_string())
                    .collect();
                format!("Contact: {}", addrs_str.join(", "))
            }
            Header::ContentLength(len) => format!("Content-Length: {}", len),
            Header::ContentType(ct) => format!("Content-Type: {}", ct),
            Header::MaxForwards(mf) => format!("Max-Forwards: {}", mf),
            Header::WwwAuthenticate(auth) => format!("WWW-Authenticate: {}", auth),
            Header::Authorization(auth) => format!("Authorization: {}", auth),
            Header::Other { name, value } => format!("{}: {}", name, value),
        }
    }
}

// ---------------------------------------------------------------------------
// SipRequest serialization
// ---------------------------------------------------------------------------
use super::request::SipRequest;

impl SipRequest {
    /// Serialize this request to the wire-format bytes that go on the network.
    ///
    /// Format:
    /// ```text
    /// METHOD Request-URI SIP/2.0\r\n
    /// Header1: value1\r\n
    /// Header2: value2\r\n
    /// \r\n
    /// body-bytes
    /// ```
    ///
    /// Content-Length is automatically set to match the actual body length.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut buf = String::new();

        // Request line
        writeln!(buf, "{} {} {}\r", self.method, self.uri, self.version).unwrap();

        // Headers — emit all except Content-Length (we recalculate it)
        for header in &self.headers {
            match header {
                Header::ContentLength(_) => {
                    // Skip — we'll emit the correct Content-Length below
                }
                _ => {
                    write!(buf, "{}\r\n", header.to_wire_string()).unwrap();
                }
            }
        }

        // Always emit Content-Length as the last header (matches body length)
        write!(buf, "Content-Length: {}\r\n", self.body.len()).unwrap();

        // Blank line separating headers from body
        write!(buf, "\r\n").unwrap();

        // Combine the text part with the binary body
        let mut bytes = buf.into_bytes();
        bytes.extend_from_slice(&self.body);
        bytes
    }
}

// ---------------------------------------------------------------------------
// SipResponse serialization
// ---------------------------------------------------------------------------
use super::response::SipResponse;

impl SipResponse {
    /// Serialize this response to wire-format bytes.
    ///
    /// Format:
    /// ```text
    /// SIP/2.0 200 OK\r\n
    /// Header1: value1\r\n
    /// \r\n
    /// body-bytes
    /// ```
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut buf = String::new();

        // Status line
        writeln!(buf, "{} {} {}\r", self.version, self.status_code, self.reason_phrase).unwrap();

        // Headers — emit all except Content-Length
        for header in &self.headers {
            match header {
                Header::ContentLength(_) => {}
                _ => {
                    write!(buf, "{}\r\n", header.to_wire_string()).unwrap();
                }
            }
        }

        // Always emit correct Content-Length
        write!(buf, "Content-Length: {}\r\n", self.body.len()).unwrap();

        // Blank line
        write!(buf, "\r\n").unwrap();

        let mut bytes = buf.into_bytes();
        bytes.extend_from_slice(&self.body);
        bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::*;
    use crate::parser;

    // Test round-trip: parse → serialize → parse gives same result
    #[test]
    fn test_roundtrip_invite_request() {
        let original = b"INVITE sip:bob@biloxi.com SIP/2.0\r\n\
Via: SIP/2.0/UDP pc33.atlanta.com;branch=z9hG4bK776asdhds\r\n\
Max-Forwards: 70\r\n\
To: Bob <sip:bob@biloxi.com>\r\n\
From: Alice <sip:alice@atlanta.com>;tag=1928301774\r\n\
Call-ID: a84b4c76e66710@pc33.atlanta.com\r\n\
CSeq: 314159 INVITE\r\n\
Contact: <sip:alice@pc33.atlanta.com>\r\n\
Content-Type: application/sdp\r\n\
Content-Length: 11\r\n\
\r\n\
hello world";

        // Parse the original
        let request = parser::parse_request(original).expect("parse original");

        // Serialize back to bytes
        let serialized = request.to_bytes();

        // Parse the serialized version
        let reparsed = parser::parse_request(&serialized).expect("parse serialized");

        // Core fields should match
        assert_eq!(request.method, reparsed.method);
        assert_eq!(request.uri.host, reparsed.uri.host);
        assert_eq!(request.uri.user, reparsed.uri.user);
        assert_eq!(request.call_id(), reparsed.call_id());
        assert_eq!(request.body, reparsed.body);
        assert_eq!(request.content_length(), Some(11));
        assert_eq!(reparsed.content_length(), Some(11));
    }

    #[test]
    fn test_roundtrip_200_ok_response() {
        let original = b"SIP/2.0 200 OK\r\n\
Via: SIP/2.0/UDP pc33.atlanta.com;branch=z9hG4bK776asdhds\r\n\
To: Bob <sip:bob@biloxi.com>;tag=a6c85cf\r\n\
From: Alice <sip:alice@atlanta.com>;tag=1928301774\r\n\
Call-ID: a84b4c76e66710@pc33.atlanta.com\r\n\
CSeq: 314159 INVITE\r\n\
Contact: <sip:bob@192.0.2.4>\r\n\
Content-Length: 0\r\n\
\r\n";

        let response = parser::parse_response(original).expect("parse original");
        let serialized = response.to_bytes();
        let reparsed = parser::parse_response(&serialized).expect("parse serialized");

        assert_eq!(response.status_code, reparsed.status_code);
        assert_eq!(response.reason_phrase, reparsed.reason_phrase);
        assert_eq!(response.call_id(), reparsed.call_id());
        assert_eq!(response.body, reparsed.body);
    }

    #[test]
    fn test_serialize_via_header() {
        let via = ViaHeader {
            protocol: "SIP/2.0".to_string(),
            transport: Transport::Udp,
            host: "10.0.0.1".to_string(),
            port: Some(5060),
            branch: Some("z9hG4bK776".to_string()),
            parameters: vec![
                ("branch".to_string(), Some("z9hG4bK776".to_string())),
                ("rport".to_string(), None),
            ],
        };
        let s = via.to_wire_string();
        assert!(s.contains("SIP/2.0/UDP"));
        assert!(s.contains("10.0.0.1:5060"));
        assert!(s.contains(";branch=z9hG4bK776"));
        assert!(s.contains(";rport"));
    }

    #[test]
    fn test_serialize_name_addr_with_display_name() {
        let addr = NameAddr {
            display_name: Some("Alice".to_string()),
            uri: SipUri {
                scheme: Scheme::Sip,
                user: Some("alice".to_string()),
                password: None,
                host: "atlanta.com".to_string(),
                port: None,
                parameters: vec![],
                headers: vec![],
            },
            tag: Some("1928301774".to_string()),
            parameters: vec![("tag".to_string(), Some("1928301774".to_string()))],
        };
        let s = addr.to_wire_string();
        assert_eq!(s, "\"Alice\" <sip:alice@atlanta.com>;tag=1928301774");
    }

    #[test]
    fn test_serialize_content_length_auto_corrected() {
        // Create a request with wrong Content-Length — serialization should fix it
        let request = SipRequest {
            method: Method::Invite,
            uri: SipUri {
                scheme: Scheme::Sip,
                user: Some("bob".to_string()),
                password: None,
                host: "biloxi.com".to_string(),
                port: None,
                parameters: vec![],
                headers: vec![],
            },
            version: SipVersion::two_dot_zero(),
            headers: vec![
                Header::ContentLength(999), // wrong! body is 5 bytes
                Header::CallId("test@test".to_string()),
                Header::CSeq(CSeqHeader {
                    sequence: 1,
                    method: Method::Invite,
                }),
            ],
            body: b"hello".to_vec(),
        };

        let bytes = request.to_bytes();
        let reparsed = parser::parse_request(&bytes).expect("should parse");
        assert_eq!(reparsed.content_length(), Some(5)); // auto-corrected
        assert_eq!(reparsed.body, b"hello");
    }
}
