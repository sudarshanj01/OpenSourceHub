// ---------------------------------------------------------------------------
// agent/auth.rs — HTTP Digest Authentication (RFC 2617 / RFC 3261 §22.4)
// ---------------------------------------------------------------------------

use md5::{Digest, Md5};
use std::collections::HashMap;

/// Calculates the legacy RFC 2617 Digest response (no `qop`).
///
/// `HA1 = MD5(username:realm:password)`
/// `HA2 = MD5(method:digestURI)`
/// `response = MD5(HA1:nonce:HA2)`
pub fn calculate_digest(
    username: &str,
    password: &str,
    realm: &str,
    nonce: &str,
    method: &str,
    uri: &str,
) -> String {
    calculate_digest_qop(username, password, realm, nonce, method, uri, None, None, None)
}

/// Calculates the Digest response supporting both legacy RFC 2617 and `qop="auth"`.
#[allow(clippy::too_many_arguments)]
pub fn calculate_digest_qop(
    username: &str,
    password: &str,
    realm: &str,
    nonce: &str,
    method: &str,
    uri: &str,
    qop: Option<&str>,
    nc: Option<&str>,
    cnonce: Option<&str>,
) -> String {
    let ha1 = {
        let mut hasher = Md5::new();
        hasher.update(format!("{}:{}:{}", username, realm, password).as_bytes());
        format!("{:x}", hasher.finalize())
    };

    let ha2 = {
        let mut hasher = Md5::new();
        hasher.update(format!("{}:{}", method, uri).as_bytes());
        format!("{:x}", hasher.finalize())
    };

    let mut hasher = Md5::new();
    match (qop, nc, cnonce) {
        (Some(q), Some(nc_val), Some(cn)) => {
            hasher.update(format!("{}:{}:{}:{}:{}:{}", ha1, nonce, nc_val, cn, q, ha2).as_bytes());
        }
        _ => {
            hasher.update(format!("{}:{}:{}", ha1, nonce, ha2).as_bytes());
        }
    }
    format!("{:x}", hasher.finalize())
}

/// Parses a `WWW-Authenticate` or `Proxy-Authenticate` header string into lowercase key-value pairs.
/// Example: `Digest realm="asterisk", nonce="12345678", algorithm=MD5, qop="auth"`
pub fn parse_www_authenticate(header: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let trimmed = header.trim();

    let params_str = if trimmed.to_ascii_lowercase().starts_with("digest ") {
        &trimmed[7..]
    } else {
        trimmed
    };

    let mut current_key = String::new();
    let mut in_quotes = false;
    let mut in_key = true;
    let mut current_value = String::new();

    for c in params_str.chars() {
        match c {
            '=' if in_key => {
                in_key = false;
            }
            '"' if !in_key => {
                in_quotes = !in_quotes;
            }
            ',' if !in_quotes => {
                let k = current_key.trim().to_ascii_lowercase();
                if !k.is_empty() {
                    map.insert(k, current_value.trim().to_string());
                }
                current_key.clear();
                current_value.clear();
                in_key = true;
            }
            _ => {
                if in_key {
                    current_key.push(c);
                } else {
                    current_value.push(c);
                }
            }
        }
    }

    let k = current_key.trim().to_ascii_lowercase();
    if !k.is_empty() {
        map.insert(k, current_value.trim().to_string());
    }

    map
}

/// Returns `true` if a `WWW-Authenticate` / `Proxy-Authenticate` challenge indicates `stale=true`.
pub fn is_stale_nonce(challenge_str: &str) -> bool {
    parse_www_authenticate(challenge_str)
        .get("stale")
        .map(|v| v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

/// Build a full `Authorization` / `Proxy-Authorization` header value from a challenge map,
/// automatically handling `qop="auth"` when offered by the SIP server.
pub fn build_auth_response_from_challenge(
    challenge_str: &str,
    username: &str,
    password: &str,
    method: &str,
    uri: &str,
    cnonce: &str,
) -> String {
    let auth_map = parse_www_authenticate(challenge_str);
    let realm = auth_map.get("realm").map(|s| s.as_str()).unwrap_or("");
    let nonce = auth_map.get("nonce").map(|s| s.as_str()).unwrap_or("");
    let opaque = auth_map.get("opaque").map(|s| s.as_str());
    let algorithm = auth_map.get("algorithm").map(|s| s.as_str());

    let use_qop_auth = auth_map
        .get("qop")
        .map(|q| q.split(',').any(|p| p.trim().eq_ignore_ascii_case("auth")))
        .unwrap_or(false);

    if use_qop_auth {
        let nc = "00000001";
        let digest = calculate_digest_qop(
            username,
            password,
            realm,
            nonce,
            method,
            uri,
            Some("auth"),
            Some(nc),
            Some(cnonce),
        );
        let mut hdr = generate_authorization_header(
            username, realm, nonce, uri, &digest, opaque, algorithm,
        );
        hdr.push_str(&format!(r#", qop=auth, nc={}, cnonce="{}""#, nc, cnonce));
        hdr
    } else {
        let digest = calculate_digest(username, password, realm, nonce, method, uri);
        generate_authorization_header(username, realm, nonce, uri, &digest, opaque, algorithm)
    }
}

/// Generates the Authorization header string based on RFC 2617.
pub fn generate_authorization_header(
    username: &str,
    realm: &str,
    nonce: &str,
    uri: &str,
    response: &str,
    opaque: Option<&str>,
    algorithm: Option<&str>,
) -> String {
    let mut auth = format!(
        r#"Digest username="{}", realm="{}", nonce="{}", uri="{}", response="{}""#,
        username, realm, nonce, uri, response
    );

    if let Some(o) = opaque {
        auth.push_str(&format!(r#", opaque="{}""#, o));
    }
    if let Some(alg) = algorithm {
        auth.push_str(&format!(r#", algorithm={}"#, alg));
    }

    auth
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_calculate_digest() {
        let response = calculate_digest(
            "Mufasa",
            "Circle Of Life",
            "testrealm@host.com",
            "dcd98b7102dd2f0e8b11d0f600bfb0c093",
            "GET",
            "/dir/index.html",
        );
        assert_eq!(response.len(), 32);
    }

    #[test]
    fn test_calculate_digest_qop_auth_rfc2617_vector() {
        // RFC 2617 §3.5 official test vector
        let response = calculate_digest_qop(
            "Mufasa",
            "Circle Of Life",
            "testrealm@host.com",
            "dcd98b7102dd2f0e8b11d0f600bfb0c093",
            "GET",
            "/dir/index.html",
            Some("auth"),
            Some("00000001"),
            Some("0a4f113b"),
        );
        assert_eq!(response, "6629fae49393a05397450978507c4ef1");
    }

    #[test]
    fn test_build_auth_response_case_insensitive_and_qop() {
        let challenge = r#"Digest Realm="asterisk", nonce="abc123", qop="auth,auth-int", opaque="op1", algorithm=MD5"#;
        let hdr = build_auth_response_from_challenge(
            challenge,
            "alice",
            "secret",
            "INVITE",
            "sip:bob@asterisk",
            "deadbeef",
        );
        assert!(hdr.contains(r#"realm="asterisk""#));
        assert!(hdr.contains(r#"opaque="op1""#));
        assert!(hdr.contains("qop=auth"));
        assert!(hdr.contains("nc=00000001"));
        assert!(hdr.contains(r#"cnonce="deadbeef""#));
    }
}
