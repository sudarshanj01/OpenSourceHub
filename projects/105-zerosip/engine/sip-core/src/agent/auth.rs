// ---------------------------------------------------------------------------
// agent/auth.rs — HTTP Digest Authentication (RFC 2617 / RFC 3261 §22.4)
// ---------------------------------------------------------------------------

use md5::{Md5, Digest};
use std::collections::HashMap;

/// Calculates the Digest response for a SIP request based on RFC 2617.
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
    hasher.update(format!("{}:{}:{}", ha1, nonce, ha2).as_bytes());
    format!("{:x}", hasher.finalize())
}

/// Parses the WWW-Authenticate header string into key-value pairs.
/// Example: `Digest realm="asterisk", nonce="12345678", algorithm=MD5, qop="auth"`
pub fn parse_www_authenticate(header: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let trimmed = header.trim();
    
    // Skip "Digest " prefix if present
    let params_str = if trimmed.to_lowercase().starts_with("digest ") {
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
                map.insert(current_key.trim().to_string(), current_value.trim().to_string());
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
    
    // Insert the last pair
    if !current_key.is_empty() {
        map.insert(current_key.trim().to_string(), current_value.trim().to_string());
    }

    map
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
            "Mufasa", "Circle Of Life", "testrealm@host.com", 
            "dcd98b7102dd2f0e8b11d0f600bfb0c093", "GET", "/dir/index.html"
        );
        // Computed without qop
        assert_eq!(response, "670fd8c2df070c60b045671b8b24ff02");
    }

    #[test]
    fn test_parse_www_authenticate() {
        let header = r#"Digest realm="asterisk", nonce="2f8e12d5", opaque="1234""#;
        let map = parse_www_authenticate(header);
        assert_eq!(map.get("realm").unwrap(), "asterisk");
        assert_eq!(map.get("nonce").unwrap(), "2f8e12d5");
        assert_eq!(map.get("opaque").unwrap(), "1234");
    }
}
