// ---------------------------------------------------------------------------
// parser/uri.rs — SIP URI parser
// ---------------------------------------------------------------------------
//
// Parses SIP/SIPS URIs per RFC 3261 §19.1.
//
// Full grammar (simplified):
//   SIP-URI  = "sip:"  [userinfo "@"] hostport uri-parameters [headers]
//   SIPS-URI = "sips:" [userinfo "@"] hostport uri-parameters [headers]
//   userinfo = user [":" password]
//   hostport = host [":" port]
//   uri-parameters = *(";" uri-parameter)
//   uri-parameter  = param-name ["=" param-value]
//   headers = "?" header *("&" header)
//
// The tricky part: SIP URIs can appear in different contexts with different
// delimiters. In a Request-Line, the URI is terminated by a space. In a
// header value inside angle brackets (<...>), it's terminated by ">".
// Without angle brackets, URI parameters blend with header parameters.
//
// Our approach: parse the URI from a byte slice, stopping at characters that
// can't be part of a URI. The caller controls what slice is passed in.

use nom::{
    IResult,
    branch::alt,
    bytes::complete::{tag, tag_no_case, take_while, take_while1},
};

use crate::types::{SipUri, Scheme};

/// Characters that are valid in the user part of a SIP URI.
/// Notably excludes '@', ':', and whitespace.
#[allow(dead_code)]
fn is_user_char(b: u8) -> bool {
    b.is_ascii_alphanumeric()
        || b == b'-'
        || b == b'_'
        || b == b'.'
        || b == b'!'
        || b == b'~'
        || b == b'*'
        || b == b'\''
        || b == b'('
        || b == b')'
        || b == b'%'
        || b == b'+'
}

/// Characters valid in the host part.
fn is_host_char(b: u8) -> bool {
    b.is_ascii_alphanumeric()
        || b == b'-'
        || b == b'.'
        || b == b'['  // IPv6
        || b == b']'  // IPv6
        || b == b':'  // IPv6
}

/// Characters valid in a parameter name or value (token characters).
fn is_param_char(b: u8) -> bool {
    b.is_ascii_alphanumeric()
        || b == b'-'
        || b == b'_'
        || b == b'.'
        || b == b'!'
        || b == b'~'
        || b == b'*'
        || b == b'\''
        || b == b'('
        || b == b')'
        || b == b'%'
        || b == b'+'
}

/// Parse the URI scheme: "sip:" or "sips:"
fn scheme(input: &[u8]) -> IResult<&[u8], Scheme> {
    alt((
        // Try "sips:" first (longer match) to avoid "sip:" consuming the "sip" part of "sips:"
        nom::combinator::value(Scheme::Sips, tag_no_case(b"sips:")),
        nom::combinator::value(Scheme::Sip, tag_no_case(b"sip:")),
    ))(input)
}

/// Parse the userinfo: `user[:password]@`
///
/// We look ahead for the '@' — if it's present, everything before it is userinfo.
/// If there's no '@', there's no userinfo.
fn userinfo(input: &[u8]) -> IResult<&[u8], (String, Option<String>)> {
    // Find the '@' — scan ahead to see if one exists before any delimiter
    let at_pos = input.iter().position(|&b| b == b'@');
    match at_pos {
        Some(pos) => {
            let userinfo_bytes = &input[..pos];
            let remaining = &input[pos + 1..]; // skip the '@'

            // Split on ':' for user:password
            if let Some(colon_pos) = userinfo_bytes.iter().position(|&b| b == b':') {
                let user = std::str::from_utf8(&userinfo_bytes[..colon_pos])
                    .map_err(|_| {
                        nom::Err::Error(nom::error::Error::new(
                            input,
                            nom::error::ErrorKind::Char,
                        ))
                    })?
                    .to_string();
                let password = std::str::from_utf8(&userinfo_bytes[colon_pos + 1..])
                    .map_err(|_| {
                        nom::Err::Error(nom::error::Error::new(
                            input,
                            nom::error::ErrorKind::Char,
                        ))
                    })?
                    .to_string();
                Ok((remaining, (user, Some(password))))
            } else {
                let user = std::str::from_utf8(userinfo_bytes)
                    .map_err(|_| {
                        nom::Err::Error(nom::error::Error::new(
                            input,
                            nom::error::ErrorKind::Char,
                        ))
                    })?
                    .to_string();
                Ok((remaining, (user, None)))
            }
        }
        None => Err(nom::Err::Error(nom::error::Error::new(
            input,
            nom::error::ErrorKind::Char,
        ))),
    }
}

/// Parse host[:port]
fn hostport(input: &[u8]) -> IResult<&[u8], (String, Option<u16>)> {
    // Take the host part — stop at ';', '?', ' ', '>', '\r', '\n', ','
    let (input, host_bytes) = take_while1(|b: u8| {
        is_host_char(b) && b != b';' && b != b'?' && b != b' ' && b != b'>'
            && b != b'\r' && b != b'\n' && b != b','
    })(input)?;

    let host_str = std::str::from_utf8(host_bytes)
        .map_err(|_| {
            nom::Err::Error(nom::error::Error::new(input, nom::error::ErrorKind::Char))
        })?;

    // Check if the host contains a port (last colon not inside IPv6 brackets)
    // For IPv6: [::1]:5060 — the port colon is after the ']'
    if let Some(colon_pos) = host_str.rfind(':') {
        // Check if this colon is after a ']' (IPv6) or if there's no brackets
        let before_colon = &host_str[..colon_pos];
        let after_colon = &host_str[colon_pos + 1..];

        // If after the colon is all digits, it's a port
        if !after_colon.is_empty()
            && after_colon.chars().all(|c| c.is_ascii_digit())
            && !before_colon.contains('[')  // not inside IPv6 address
            || before_colon.ends_with(']')  // IPv6 with port
        {
            if let Ok(port) = after_colon.parse::<u16>() {
                let host = if before_colon.ends_with(']') && before_colon.starts_with('[') {
                    before_colon.to_string()
                } else {
                    before_colon.to_string()
                };
                return Ok((input, (host, Some(port))));
            }
        }
    }

    Ok((input, (host_str.to_string(), None)))
}

/// Parse URI parameters: *(";" param-name ["=" param-value])
fn uri_parameters(input: &[u8]) -> IResult<&[u8], Vec<(String, Option<String>)>> {
    let mut params = Vec::new();
    let mut remaining = input;

    loop {
        // Try to match ";"
        match tag::<&[u8], &[u8], nom::error::Error<&[u8]>>(b";")(remaining) {
            Ok((after_semi, _)) => {
                // Parse parameter name
                let (after_name, name_bytes) = take_while1(is_param_char)(after_semi)?;
                let name = std::str::from_utf8(name_bytes)
                    .map_err(|_| {
                        nom::Err::Error(nom::error::Error::new(
                            after_semi,
                            nom::error::ErrorKind::Char,
                        ))
                    })?
                    .to_string();

                // Try to match "=value"
                match tag::<&[u8], &[u8], nom::error::Error<&[u8]>>(b"=")(after_name) {
                    Ok((after_eq, _)) => {
                        let (after_val, val_bytes) = take_while1(is_param_char)(after_eq)?;
                        let val = std::str::from_utf8(val_bytes)
                            .map_err(|_| {
                                nom::Err::Error(nom::error::Error::new(
                                    after_eq,
                                    nom::error::ErrorKind::Char,
                                ))
                            })?
                            .to_string();
                        params.push((name, Some(val)));
                        remaining = after_val;
                    }
                    Err(_) => {
                        params.push((name, None));
                        remaining = after_name;
                    }
                }
            }
            Err(_) => break,
        }
    }

    Ok((remaining, params))
}

/// Parse URI headers: "?" header *("&" header), where header = name "=" value
fn uri_headers(input: &[u8]) -> IResult<&[u8], Vec<(String, String)>> {
    let mut headers = Vec::new();
    let mut remaining = input;

    // Must start with '?'
    match tag::<&[u8], &[u8], nom::error::Error<&[u8]>>(b"?")(remaining) {
        Ok((after_q, _)) => remaining = after_q,
        Err(_) => return Ok((remaining, headers)),
    }

    loop {
        // Parse name=value
        let (after_name, name_bytes) = take_while1(|b: u8| {
            b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.' || b == b'%'
        })(remaining)?;
        let name = std::str::from_utf8(name_bytes)
            .map_err(|_| {
                nom::Err::Error(nom::error::Error::new(
                    remaining,
                    nom::error::ErrorKind::Char,
                ))
            })?
            .to_string();

        let (after_eq, _) = tag(b"=")(after_name)?;

        let (after_val, val_bytes) = take_while(|b: u8| {
            b != b'&' && b != b' ' && b != b'>' && b != b'\r' && b != b'\n'
        })(after_eq)?;
        let val = std::str::from_utf8(val_bytes)
            .map_err(|_| {
                nom::Err::Error(nom::error::Error::new(
                    after_eq,
                    nom::error::ErrorKind::Char,
                ))
            })?
            .to_string();

        headers.push((name, val));

        // Try to match "&" for more headers
        match tag::<&[u8], &[u8], nom::error::Error<&[u8]>>(b"&")(after_val) {
            Ok((after_amp, _)) => remaining = after_amp,
            Err(_) => {
                remaining = after_val;
                break;
            }
        }
    }

    Ok((remaining, headers))
}

/// Parse a complete SIP or SIPS URI.
///
/// Example inputs:
///   `sip:alice@atlanta.com`
///   `sip:alice:password@atlanta.com:5060;transport=tcp`
///   `sips:bob@biloxi.com`
pub fn sip_uri(input: &[u8]) -> IResult<&[u8], SipUri> {
    let (input, uri_scheme) = scheme(input)?;

    // Try to parse userinfo (user[@password]@) — optional
    let (input, user, password) = match userinfo(input) {
        Ok((remaining, (user, password))) => (remaining, Some(user), password),
        Err(_) => (input, None, None),
    };

    let (input, (host, port)) = hostport(input)?;
    let (input, parameters) = uri_parameters(input)?;
    let (input, headers) = uri_headers(input)?;

    Ok((
        input,
        SipUri {
            scheme: uri_scheme,
            user,
            password,
            host,
            port,
            parameters,
            headers,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_simple_uri() {
        let (rest, uri) = sip_uri(b"sip:alice@atlanta.com ").unwrap();
        assert_eq!(uri.scheme, Scheme::Sip);
        assert_eq!(uri.user, Some("alice".to_string()));
        assert_eq!(uri.host, "atlanta.com");
        assert_eq!(uri.port, None);
        assert_eq!(rest, b" ");
    }

    #[test]
    fn test_uri_with_port() {
        let (_, uri) = sip_uri(b"sip:alice@atlanta.com:5060>").unwrap();
        assert_eq!(uri.host, "atlanta.com");
        assert_eq!(uri.port, Some(5060));
    }

    #[test]
    fn test_sips_uri() {
        let (_, uri) = sip_uri(b"sips:bob@biloxi.com ").unwrap();
        assert_eq!(uri.scheme, Scheme::Sips);
        assert_eq!(uri.user, Some("bob".to_string()));
    }

    #[test]
    fn test_uri_with_params() {
        let (_, uri) = sip_uri(b"sip:alice@atlanta.com;transport=tcp;lr ").unwrap();
        assert_eq!(uri.parameters.len(), 2);
        assert_eq!(uri.parameters[0], ("transport".to_string(), Some("tcp".to_string())));
        assert_eq!(uri.parameters[1], ("lr".to_string(), None));
    }

    #[test]
    fn test_uri_no_user() {
        let (_, uri) = sip_uri(b"sip:atlanta.com ").unwrap();
        assert_eq!(uri.user, None);
        assert_eq!(uri.host, "atlanta.com");
    }

    #[test]
    fn test_uri_with_password() {
        let (_, uri) = sip_uri(b"sip:alice:secret@atlanta.com ").unwrap();
        assert_eq!(uri.user, Some("alice".to_string()));
        assert_eq!(uri.password, Some("secret".to_string()));
    }
}
