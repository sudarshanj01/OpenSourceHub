// ---------------------------------------------------------------------------
// parser/request.rs — SIP Request-Line parser
// ---------------------------------------------------------------------------
//
// Parses the first line of a SIP request:
//   Method SP Request-URI SP SIP-Version CRLF
//
// Example:
//   INVITE sip:bob@biloxi.com SIP/2.0\r\n

use nom::{
    IResult,
    bytes::complete::{tag, take_while1, take_until},
};

use crate::types::{Method, SipUri, SipVersion};
use super::common::sp_or_htab1;
use super::uri::sip_uri;

/// Parse the SIP-Version: "SIP/major.minor"
pub fn sip_version(input: &[u8]) -> IResult<&[u8], SipVersion> {
    let (input, _) = tag(b"SIP/")(input)?;
    let (input, major_bytes) = take_while1(|b: u8| b.is_ascii_digit())(input)?;
    let major: u8 = std::str::from_utf8(major_bytes)
        .map_err(|_| {
            nom::Err::Error(nom::error::Error::new(input, nom::error::ErrorKind::Digit))
        })?
        .parse()
        .map_err(|_| {
            nom::Err::Error(nom::error::Error::new(input, nom::error::ErrorKind::Digit))
        })?;

    let (input, _) = tag(b".")(input)?;
    let (input, minor_bytes) = take_while1(|b: u8| b.is_ascii_digit())(input)?;
    let minor: u8 = std::str::from_utf8(minor_bytes)
        .map_err(|_| {
            nom::Err::Error(nom::error::Error::new(input, nom::error::ErrorKind::Digit))
        })?
        .parse()
        .map_err(|_| {
            nom::Err::Error(nom::error::Error::new(input, nom::error::ErrorKind::Digit))
        })?;

    Ok((input, SipVersion { major, minor }))
}

/// Parse a SIP Request-Line: `METHOD uri SIP/2.0`
///
/// Returns (remaining_bytes, (method, uri, version)).
/// Does NOT consume the trailing CRLF — the caller handles that.
pub fn parse_request_line(input: &[u8]) -> IResult<&[u8], (Method, SipUri, SipVersion)> {
    // Parse method (a token: INVITE, BYE, etc.)
    let (input, method_str) = super::common::token(input)?;
    let method = Method::from_str(method_str);

    // Skip space(s) between method and URI
    let (input, _) = sp_or_htab1(input)?;

    // Parse the Request-URI. We need to figure out where the URI ends.
    // In the request line, the URI is terminated by a space before "SIP/".
    // Strategy: take everything up to " SIP/" and parse that as a URI.
    let (input, uri_bytes) = take_until(" SIP/")(input)?;
    let (_, uri) = sip_uri(uri_bytes)?;

    // Skip space before version
    let (input, _) = sp_or_htab1(input)?;

    // Parse SIP version
    let (input, version) = sip_version(input)?;

    Ok((input, (method, uri, version)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Scheme;

    #[test]
    fn test_parse_request_line_invite() {
        let line = b"INVITE sip:bob@biloxi.com SIP/2.0\r\n";
        let (rest, (method, uri, version)) = parse_request_line(line).unwrap();
        assert_eq!(method, Method::Invite);
        assert_eq!(uri.scheme, Scheme::Sip);
        assert_eq!(uri.user, Some("bob".to_string()));
        assert_eq!(uri.host, "biloxi.com");
        assert_eq!(version, SipVersion { major: 2, minor: 0 });
        assert_eq!(rest, b"\r\n");
    }

    #[test]
    fn test_parse_request_line_register() {
        let line = b"REGISTER sip:registrar.example.com SIP/2.0\r\n";
        let (_, (method, uri, _)) = parse_request_line(line).unwrap();
        assert_eq!(method, Method::Register);
        assert_eq!(uri.user, None);
        assert_eq!(uri.host, "registrar.example.com");
    }

    #[test]
    fn test_parse_sip_version() {
        let (_, version) = sip_version(b"SIP/2.0").unwrap();
        assert_eq!(version, SipVersion { major: 2, minor: 0 });
    }
}
