// ---------------------------------------------------------------------------
// parser/response.rs — SIP Status-Line parser
// ---------------------------------------------------------------------------
//
// Parses the first line of a SIP response:
//   SIP-Version SP Status-Code SP Reason-Phrase CRLF
//
// Example:
//   SIP/2.0 200 OK\r\n
//   SIP/2.0 180 Ringing\r\n
//   SIP/2.0 404 Not Found\r\n

use nom::{
    IResult,
    bytes::complete::take_while1,
};

use crate::types::SipVersion;
use super::common::sp_or_htab1;
use super::request::sip_version;

/// Parse a SIP Status-Line: `SIP/2.0 200 OK`
///
/// Returns (remaining_bytes, (version, status_code, reason_phrase)).
/// Does NOT consume the trailing CRLF — the caller handles that.
pub fn parse_status_line(input: &[u8]) -> IResult<&[u8], (SipVersion, u16, String)> {
    // Parse SIP version
    let (input, version) = sip_version(input)?;

    // Skip space
    let (input, _) = sp_or_htab1(input)?;

    // Parse 3-digit status code
    let (input, code_bytes) = take_while1(|b: u8| b.is_ascii_digit())(input)?;
    let status_code: u16 = std::str::from_utf8(code_bytes)
        .map_err(|_| {
            nom::Err::Error(nom::error::Error::new(input, nom::error::ErrorKind::Digit))
        })?
        .parse()
        .map_err(|_| {
            nom::Err::Error(nom::error::Error::new(input, nom::error::ErrorKind::Digit))
        })?;

    // Skip space
    let (input, _) = sp_or_htab1(input)?;

    // Reason phrase: everything up to CRLF (or end of input)
    let (input, reason_bytes) =
        take_while1(|b: u8| b != b'\r' && b != b'\n')(input)?;
    let reason_phrase = std::str::from_utf8(reason_bytes)
        .map_err(|_| {
            nom::Err::Error(nom::error::Error::new(input, nom::error::ErrorKind::Char))
        })?
        .trim()
        .to_string();

    Ok((input, (version, status_code, reason_phrase)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_200_ok() {
        let line = b"SIP/2.0 200 OK\r\n";
        let (rest, (version, code, reason)) = parse_status_line(line).unwrap();
        assert_eq!(version, SipVersion { major: 2, minor: 0 });
        assert_eq!(code, 200);
        assert_eq!(reason, "OK");
        assert_eq!(rest, b"\r\n");
    }

    #[test]
    fn test_parse_180_ringing() {
        let (_, (_, code, reason)) = parse_status_line(b"SIP/2.0 180 Ringing\r\n").unwrap();
        assert_eq!(code, 180);
        assert_eq!(reason, "Ringing");
    }

    #[test]
    fn test_parse_404() {
        let (_, (_, code, reason)) = parse_status_line(b"SIP/2.0 404 Not Found\r\n").unwrap();
        assert_eq!(code, 404);
        assert_eq!(reason, "Not Found");
    }

    #[test]
    fn test_parse_100_trying() {
        let (_, (_, code, reason)) = parse_status_line(b"SIP/2.0 100 Trying\r\n").unwrap();
        assert_eq!(code, 100);
        assert_eq!(reason, "Trying");
    }
}
