// ---------------------------------------------------------------------------
// parser/common.rs — shared parsing utilities
// ---------------------------------------------------------------------------
//
// These are the low-level building blocks that the header, URI, and message
// parsers all share. They handle the lexical tokens defined in RFC 3261 §25:
// whitespace, CRLF, tokens, quoted strings, etc.
//
// RUST CONCEPT — IResult:
//   Every nom parser returns `IResult<Input, Output>`, which is:
//     Ok((remaining_input, parsed_output))  — success, with the unparsed remainder
//     Err(nom::Err::Error(e))               — recoverable parse failure
//     Err(nom::Err::Failure(e))             — unrecoverable parse failure
//     Err(nom::Err::Incomplete(needed))     — need more data (streaming mode only)
//
//   We use "complete" mode (nom::bytes::complete, etc.) which means "I have all
//   the data" — Incomplete is never returned. This is correct for UDP (each
//   datagram is a complete message) and acceptable for Phase 1 TCP work.

use nom::{
    IResult,
    branch::alt,
    bytes::complete::{tag, take_while, take_while1},
    combinator::{opt, recognize},
    sequence::pair,
};

/// Matches CRLF (\r\n) — the standard SIP line terminator per RFC 3261.
///
/// We also accept bare LF (\n) for robustness — many real-world SIP implementations
/// (especially those behind NAT or proxied through WebSocket) send bare LF.
/// The spec says CRLF, but being lenient on input is a pragmatic choice.
pub fn crlf(input: &[u8]) -> IResult<&[u8], &[u8]> {
    alt((tag(b"\r\n"), tag(b"\n")))(input)
}

/// Matches one or more spaces (SP) or horizontal tabs (HTAB).
pub fn sp_or_htab1(input: &[u8]) -> IResult<&[u8], &[u8]> {
    take_while1(|b| b == b' ' || b == b'\t')(input)
}

/// Matches zero or more spaces (SP) or horizontal tabs (HTAB).
pub fn sp_or_htab0(input: &[u8]) -> IResult<&[u8], &[u8]> {
    take_while(|b| b == b' ' || b == b'\t')(input)
}

/// Linear White Space (LWS) — RFC 3261 §25.
///
/// LWS = [*WSP CRLF] 1*WSP
///
/// This handles "header line folding": a CRLF followed by at least one space/tab
/// is treated as a continuation of the previous line. This is how long header
/// values can span multiple lines on the wire.
///
/// Example (the Via value continues on the second line):
///   Via: SIP/2.0/UDP
///        10.0.0.1:5060;branch=z9hG4bK
pub fn lws(input: &[u8]) -> IResult<&[u8], &[u8]> {
    recognize(pair(opt(crlf), sp_or_htab1))(input)
}

/// Separating White Space (SWS) — optional LWS, used around delimiters.
/// Returns empty slice if no whitespace is present.
pub fn sws(input: &[u8]) -> IResult<&[u8], &[u8]> {
    // SWS = [LWS] — zero or more whitespace
    alt((lws, take_while(|_| false)))(input)
}

/// Header-colon (HCOLON): the separator between a header name and its value.
///
/// HCOLON = *( SP / HTAB ) ":" SWS
///
/// Allows optional whitespace before and after the colon:
///   "Via: ..." and "Via : ..." and "Via:..." are all valid.
#[allow(dead_code)]
pub fn hcolon(input: &[u8]) -> IResult<&[u8], ()> {
    let (input, _) = sp_or_htab0(input)?;
    let (input, _) = tag(b":")(input)?;
    let (input, _) = sws(input)?;
    Ok((input, ()))
}

/// Checks if a byte is a valid SIP "token" character.
///
/// token-char = alphanum / "-" / "." / "!" / "%" / "*" / "_" / "+" / "`" / "'" / "~"
///
/// Tokens are used for method names, header names, parameter names, etc.
pub fn is_token_char(b: u8) -> bool {
    b.is_ascii_alphanumeric()
        || b == b'-'
        || b == b'.'
        || b == b'!'
        || b == b'%'
        || b == b'*'
        || b == b'_'
        || b == b'+'
        || b == b'`'
        || b == b'\''
        || b == b'~'
}

/// Parses a SIP token (one or more token characters).
///
/// Returns the token as a UTF-8 string. SIP tokens are always ASCII, so
/// this conversion never fails.
pub fn token(input: &[u8]) -> IResult<&[u8], &str> {
    let (input, bytes) = take_while1(is_token_char)(input)?;
    // SAFETY: token chars are always valid ASCII, which is valid UTF-8.
    let s = std::str::from_utf8(bytes)
        .map_err(|_| nom::Err::Error(nom::error::Error::new(input, nom::error::ErrorKind::Char)))?;
    Ok((input, s))
}

/// Parses a quoted string: `"..."` with support for escaped characters (`\"`).
///
/// The returned string has the surrounding quotes and escape backslashes removed.
pub fn quoted_string(input: &[u8]) -> IResult<&[u8], String> {
    let (input, _) = tag(b"\"")(input)?;

    let mut result = String::new();
    let mut remaining = input;

    loop {
        if remaining.is_empty() {
            return Err(nom::Err::Error(nom::error::Error::new(
                remaining,
                nom::error::ErrorKind::Char,
            )));
        }
        match remaining[0] {
            b'"' => {
                // End of quoted string
                return Ok((&remaining[1..], result));
            }
            b'\\' => {
                // Quoted-pair: backslash followed by any character
                if remaining.len() < 2 {
                    return Err(nom::Err::Error(nom::error::Error::new(
                        remaining,
                        nom::error::ErrorKind::Char,
                    )));
                }
                result.push(remaining[1] as char);
                remaining = &remaining[2..];
            }
            other => {
                result.push(other as char);
                remaining = &remaining[1..];
            }
        }
    }
}

/// Parses the content of a single header value line: everything up to CRLF,
/// handling line folding (CRLF followed by whitespace = continuation).
///
/// Returns the raw header value as a string with folding whitespace collapsed
/// to a single space.
pub fn header_value(input: &[u8]) -> IResult<&[u8], String> {
    let mut result = String::new();
    let mut remaining = input;

    loop {
        // Take characters until we hit \r or \n
        let (rest, chunk) = take_while(|b: u8| b != b'\r' && b != b'\n')(remaining)?;

        if let Ok(s) = std::str::from_utf8(chunk) {
            result.push_str(s);
        }

        // Try to match CRLF
        match crlf(rest) {
            Ok((after_crlf, _)) => {
                // Check if the next char is SP or HTAB (line folding)
                if !after_crlf.is_empty()
                    && (after_crlf[0] == b' ' || after_crlf[0] == b'\t')
                {
                    // Line folding: replace CRLF + whitespace with single space
                    result.push(' ');
                    let (after_ws, _) = sp_or_htab1(after_crlf)?;
                    remaining = after_ws;
                } else {
                    // Not folding — this is the end of the header value.
                    // Don't consume the CRLF here; the caller handles line termination.
                    return Ok((rest, result.trim_end().to_string()));
                }
            }
            Err(_) => {
                // No CRLF found — we're at end of input
                return Ok((rest, result.trim_end().to_string()));
            }
        }
    }
}

/// Parse a semicolon-separated parameter: `;name=value` or `;name`
pub fn semi_param(input: &[u8]) -> IResult<&[u8], (String, Option<String>)> {
    let (input, _) = sws(input)?;
    let (input, _) = tag(b";")(input)?;
    let (input, _) = sws(input)?;
    let (input, name) = token(input)?;
    let name = name.to_string();

    // Try to parse "=value"
    match tag::<&[u8], &[u8], nom::error::Error<&[u8]>>(b"=")(input) {
        Ok((input, _)) => {
            // Value can be a token or a quoted string
            match quoted_string(input) {
                Ok((input, val)) => Ok((input, (name, Some(val)))),
                Err(_) => {
                    let (input, val) = token(input)?;
                    Ok((input, (name, Some(val.to_string()))))
                }
            }
        }
        Err(_) => Ok((input, (name, None))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_crlf_standard() {
        let (rest, _) = crlf(b"\r\nhello").unwrap();
        assert_eq!(rest, b"hello");
    }

    #[test]
    fn test_crlf_bare_lf() {
        let (rest, _) = crlf(b"\nhello").unwrap();
        assert_eq!(rest, b"hello");
    }

    #[test]
    fn test_token_basic() {
        let (rest, tok) = token(b"INVITE ").unwrap();
        assert_eq!(tok, "INVITE");
        assert_eq!(rest, b" ");
    }

    #[test]
    fn test_quoted_string() {
        let (rest, s) = quoted_string(b"\"hello world\" more").unwrap();
        assert_eq!(s, "hello world");
        assert_eq!(rest, b" more");
    }

    #[test]
    fn test_quoted_string_with_escape() {
        let (rest, s) = quoted_string(b"\"he said \\\"hi\\\"\" end").unwrap();
        assert_eq!(s, "he said \"hi\"");
        assert_eq!(rest, b" end");
    }

    #[test]
    fn test_header_value_simple() {
        let (rest, val) = header_value(b"SIP/2.0/UDP 10.0.0.1\r\nNext").unwrap();
        assert_eq!(val, "SIP/2.0/UDP 10.0.0.1");
        assert_eq!(rest, b"\r\nNext");
    }

    #[test]
    fn test_header_value_with_folding() {
        let (rest, val) = header_value(b"SIP/2.0/UDP\r\n 10.0.0.1\r\nNext").unwrap();
        assert_eq!(val, "SIP/2.0/UDP 10.0.0.1");
        assert_eq!(rest, b"\r\nNext");
    }

    #[test]
    fn test_semi_param_with_value() {
        let (_, (name, val)) = semi_param(b";transport=tcp").unwrap();
        assert_eq!(name, "transport");
        assert_eq!(val, Some("tcp".to_string()));
    }

    #[test]
    fn test_semi_param_without_value() {
        let (_, (name, val)) = semi_param(b";lr").unwrap();
        assert_eq!(name, "lr");
        assert_eq!(val, None);
    }
}
