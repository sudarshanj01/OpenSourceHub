// ---------------------------------------------------------------------------
// parser/headers.rs — individual SIP header parsers
// ---------------------------------------------------------------------------
//
// Each well-known header type gets its own parser function. The dispatch
// function `parse_header_by_name` maps a header name (case-insensitive) to
// the appropriate parser, or falls back to storing the raw value for unknown
// headers.
//
// SIP allows "compact form" header names (single-letter abbreviations):
//   v = Via,  f = From,  t = To,  i = Call-ID,  m = Contact,
//   l = Content-Length,  c = Content-Type
// We handle both forms.

use nom::{
    IResult,
    bytes::complete::{tag, tag_no_case, take_while1},
};

use crate::types::{Header, Method};
use crate::types::{ViaHeader, Transport, NameAddr, CSeqHeader, ContactValue};
use super::common::{sp_or_htab0, sp_or_htab1, token, semi_param};
use super::uri::sip_uri;

/// Parse a Via header value.
///
/// Format: SIP/2.0/UDP 10.0.0.1:5060;branch=z9hG4bK776asdhds
///         ^^^^^^^^^^^^^^ ^^^^^^^^^^^^^^^^ ^^^^^^^^^^^^^^^^^^^^^^^
///         sent-protocol    sent-by         parameters
pub fn parse_via_value(input: &[u8]) -> IResult<&[u8], ViaHeader> {
    // Parse "SIP/2.0/" (the protocol part)
    let (input, _) = tag_no_case(b"SIP")(input)?;
    let (input, _) = tag(b"/")(input)?;
    // Take the version (e.g., "2.0")
    let (input, _version) = take_while1(|b: u8| b.is_ascii_digit() || b == b'.')(input)?;
    let (input, _) = tag(b"/")(input)?;

    // Parse transport (UDP, TCP, TLS, etc.)
    let (input, transport_str) = token(input)?;
    let transport = Transport::from_str(transport_str);

    // Skip whitespace before sent-by
    let (input, _) = sp_or_htab1(input)?;

    // Parse sent-by: host[:port]
    let (input, host_bytes) = take_while1(|b: u8| {
        b.is_ascii_alphanumeric() || b == b'.' || b == b'-' || b == b':' || b == b'[' || b == b']'
    })(input)?;
    let host_str = std::str::from_utf8(host_bytes)
        .map_err(|_| {
            nom::Err::Error(nom::error::Error::new(input, nom::error::ErrorKind::Char))
        })?;

    // Split host and port
    let (host, port) = if let Some(colon_pos) = host_str.rfind(':') {
        let after = &host_str[colon_pos + 1..];
        if after.chars().all(|c| c.is_ascii_digit()) && !after.is_empty() {
            let before = &host_str[..colon_pos];
            // Make sure it's not an IPv6 address without brackets
            if !before.contains(':') || before.contains('[') {
                (
                    before.to_string(),
                    after.parse::<u16>().ok(),
                )
            } else {
                (host_str.to_string(), None)
            }
        } else {
            (host_str.to_string(), None)
        }
    } else {
        (host_str.to_string(), None)
    };

    // Parse parameters (;branch=..., ;rport, ;received=..., etc.)
    let mut branch = None;
    let mut parameters = Vec::new();
    let mut remaining = input;

    loop {
        match semi_param(remaining) {
            Ok((rest, (name, value))) => {
                if name.eq_ignore_ascii_case("branch") {
                    branch = value.clone();
                }
                parameters.push((name, value));
                remaining = rest;
            }
            Err(_) => break,
        }
    }

    // Assemble protocol string
    let protocol = "SIP/2.0".to_string();

    Ok((
        remaining,
        ViaHeader {
            protocol,
            transport,
            host,
            port,
            branch,
            parameters,
        },
    ))
}

/// Parse a name-addr (used by From, To, Contact headers).
///
/// Two forms per RFC 3261:
///   name-addr: `"Alice" <sip:alice@atlanta.com>` or `<sip:alice@atlanta.com>`
///   addr-spec: `sip:alice@atlanta.com` (no angle brackets)
///
/// We try name-addr first (more common in real traffic), then fall back to addr-spec.
pub fn parse_name_addr(input: &[u8]) -> IResult<&[u8], NameAddr> {
    let (input, _) = sp_or_htab0(input)?;

    // Try to detect name-addr form (has angle brackets)
    // Look for optional display name, then '<'
    let (input, display_name, uri) = if let Some(lt_pos) = input.iter().position(|&b| b == b'<') {
        // Everything before '<' is the display name (possibly empty)
        let dn_bytes = &input[..lt_pos];
        let dn_str = std::str::from_utf8(dn_bytes)
            .map_err(|_| {
                nom::Err::Error(nom::error::Error::new(
                    input,
                    nom::error::ErrorKind::Char,
                ))
            })?
            .trim();

        let display_name = if dn_str.is_empty() {
            None
        } else {
            // Remove surrounding quotes if present
            let name = if dn_str.starts_with('"') && dn_str.ends_with('"') && dn_str.len() >= 2 {
                dn_str[1..dn_str.len() - 1].to_string()
            } else {
                dn_str.to_string()
            };
            Some(name)
        };

        // Skip '<'
        let after_lt = &input[lt_pos + 1..];

        // Parse the URI up to '>'
        let (after_uri, uri) = sip_uri(after_lt)?;

        // Expect '>'
        let (after_gt, _) = tag(b">")(after_uri)?;

        (after_gt, display_name, uri)
    } else {
        // addr-spec form: bare URI
        let (remaining, uri) = sip_uri(input)?;
        (remaining, None, uri)
    };

    // Parse header-level parameters (;tag=..., etc.)
    let mut tag_value = None;
    let mut parameters = Vec::new();
    let mut remaining = input;

    loop {
        match semi_param(remaining) {
            Ok((rest, (name, value))) => {
                if name.eq_ignore_ascii_case("tag") {
                    tag_value = value.clone();
                }
                parameters.push((name, value));
                remaining = rest;
            }
            Err(_) => break,
        }
    }

    Ok((
        remaining,
        NameAddr {
            display_name,
            uri,
            tag: tag_value,
            parameters,
        },
    ))
}

/// Parse a CSeq header value: `314159 INVITE`
pub fn parse_cseq_value(input: &[u8]) -> IResult<&[u8], CSeqHeader> {
    let (input, _) = sp_or_htab0(input)?;
    let (input, seq_bytes) = take_while1(|b: u8| b.is_ascii_digit())(input)?;
    let sequence: u32 = std::str::from_utf8(seq_bytes)
        .map_err(|_| {
            nom::Err::Error(nom::error::Error::new(input, nom::error::ErrorKind::Digit))
        })?
        .parse()
        .map_err(|_| {
            nom::Err::Error(nom::error::Error::new(input, nom::error::ErrorKind::Digit))
        })?;

    let (input, _) = sp_or_htab1(input)?;
    let (input, method_str) = token(input)?;
    let method = Method::from_str(method_str);

    Ok((input, CSeqHeader { sequence, method }))
}

/// Parse a Contact header value: either `*` or a list of name-addrs.
pub fn parse_contact_value(input: &[u8]) -> IResult<&[u8], ContactValue> {
    let (input, _) = sp_or_htab0(input)?;

    // Check for wildcard
    if let Ok((remaining, _)) = tag::<&[u8], &[u8], nom::error::Error<&[u8]>>(b"*")(input) {
        return Ok((remaining, ContactValue::Star));
    }

    // Parse name-addr(s)
    let (remaining, addr) = parse_name_addr(input)?;
    // For Phase 1, we'll just parse a single contact address.
    // Full spec allows comma-separated list; we'll add that later.
    Ok((remaining, ContactValue::Addresses(vec![addr])))
}

/// Parse a single header line: `HeaderName: HeaderValue`.
///
/// This function dispatches to type-specific parsers for known headers,
/// or stores the raw value for unknown ones.
///
/// IMPORTANT: This parses just the VALUE part — the caller has already
/// separated the header name from the value at the colon.
pub fn parse_header_by_name(name: &str, value: &str) -> Header {
    // Normalize the name to lowercase for matching.
    // SIP header names are case-insensitive per RFC 3261 §7.3.1.
    let name_lower = name.to_lowercase();

    match name_lower.as_str() {
        // Via / v (compact form)
        "via" | "v" => {
            match parse_via_value(value.as_bytes()) {
                Ok((_, via)) => Header::Via(via),
                Err(_) => Header::Other {
                    name: name.to_string(),
                    value: value.to_string(),
                },
            }
        }
        // From / f
        "from" | "f" => {
            match parse_name_addr(value.as_bytes()) {
                Ok((_, addr)) => Header::From(addr),
                Err(_) => Header::Other {
                    name: name.to_string(),
                    value: value.to_string(),
                },
            }
        }
        // To / t
        "to" | "t" => {
            match parse_name_addr(value.as_bytes()) {
                Ok((_, addr)) => Header::To(addr),
                Err(_) => Header::Other {
                    name: name.to_string(),
                    value: value.to_string(),
                },
            }
        }
        // Call-ID / i
        "call-id" | "i" => {
            Header::CallId(value.trim().to_string())
        }
        // CSeq
        "cseq" => {
            match parse_cseq_value(value.as_bytes()) {
                Ok((_, cseq)) => Header::CSeq(cseq),
                Err(_) => Header::Other {
                    name: name.to_string(),
                    value: value.to_string(),
                },
            }
        }
        // Contact / m
        "contact" | "m" => {
            match parse_contact_value(value.as_bytes()) {
                Ok((_, contact)) => Header::Contact(contact),
                Err(_) => Header::Other {
                    name: name.to_string(),
                    value: value.to_string(),
                },
            }
        }
        // Content-Length / l
        "content-length" | "l" => {
            match value.trim().parse::<u32>() {
                Ok(len) => Header::ContentLength(len),
                Err(_) => Header::Other {
                    name: name.to_string(),
                    value: value.to_string(),
                },
            }
        }
        // Content-Type / c
        "content-type" | "c" => {
            Header::ContentType(value.trim().to_string())
        }
        // Max-Forwards
        "max-forwards" => {
            match value.trim().parse::<u32>() {
                Ok(mf) => Header::MaxForwards(mf),
                Err(_) => Header::Other {
                    name: name.to_string(),
                    value: value.to_string(),
                },
            }
        }
        // WWW-Authenticate
        "www-authenticate" => {
            Header::WwwAuthenticate(value.trim().to_string())
        }
        // Authorization
        "authorization" => {
            Header::Authorization(value.trim().to_string())
        }
        // Unknown header — store as-is
        _ => Header::Other {
            name: name.to_string(),
            value: value.to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_via() {
        let via_value = "SIP/2.0/UDP 10.0.0.1:5060;branch=z9hG4bK776";
        let header = parse_header_by_name("Via", via_value);
        match header {
            Header::Via(via) => {
                assert_eq!(via.transport, Transport::Udp);
                assert_eq!(via.host, "10.0.0.1");
                assert_eq!(via.port, Some(5060));
                assert_eq!(via.branch, Some("z9hG4bK776".to_string()));
            }
            other => panic!("Expected Via, got {:?}", other),
        }
    }

    #[test]
    fn test_parse_from() {
        let from_value = "\"Alice\" <sip:alice@atlanta.com>;tag=1928301774";
        let header = parse_header_by_name("From", from_value);
        match header {
            Header::From(addr) => {
                assert_eq!(addr.display_name, Some("Alice".to_string()));
                assert_eq!(addr.uri.user, Some("alice".to_string()));
                assert_eq!(addr.uri.host, "atlanta.com");
                assert_eq!(addr.tag, Some("1928301774".to_string()));
            }
            other => panic!("Expected From, got {:?}", other),
        }
    }

    #[test]
    fn test_parse_cseq() {
        let cseq_value = "314159 INVITE";
        let header = parse_header_by_name("CSeq", cseq_value);
        match header {
            Header::CSeq(cseq) => {
                assert_eq!(cseq.sequence, 314159);
                assert_eq!(cseq.method, Method::Invite);
            }
            other => panic!("Expected CSeq, got {:?}", other),
        }
    }

    #[test]
    fn test_parse_content_length() {
        let header = parse_header_by_name("Content-Length", "142");
        assert_eq!(header, Header::ContentLength(142));
    }

    #[test]
    fn test_parse_max_forwards() {
        let header = parse_header_by_name("Max-Forwards", "70");
        assert_eq!(header, Header::MaxForwards(70));
    }

    #[test]
    fn test_parse_call_id() {
        let header = parse_header_by_name("Call-ID", "a84b4c76e66710@gw1.example.com");
        assert_eq!(
            header,
            Header::CallId("a84b4c76e66710@gw1.example.com".to_string())
        );
    }

    #[test]
    fn test_compact_form() {
        // "v" is the compact form of "Via"
        let via_value = "SIP/2.0/TCP proxy.example.com:5060;branch=z9hG4bK123";
        let header = parse_header_by_name("v", via_value);
        match header {
            Header::Via(via) => {
                assert_eq!(via.transport, Transport::Tcp);
                assert_eq!(via.host, "proxy.example.com");
            }
            other => panic!("Expected Via, got {:?}", other),
        }
    }

    #[test]
    fn test_unknown_header() {
        let header = parse_header_by_name("X-Custom-Header", "some value");
        match header {
            Header::Other { name, value } => {
                assert_eq!(name, "X-Custom-Header");
                assert_eq!(value, "some value");
            }
            other => panic!("Expected Other, got {:?}", other),
        }
    }

    #[test]
    fn test_contact_star() {
        let header = parse_header_by_name("Contact", "*");
        match header {
            Header::Contact(ContactValue::Star) => {}
            other => panic!("Expected Contact(*), got {:?}", other),
        }
    }
}
