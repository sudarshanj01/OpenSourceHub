// ---------------------------------------------------------------------------
// auth/digest.rs — RFC 2617 / RFC 3261 §22 Digest Authentication
// ---------------------------------------------------------------------------

use md5::{Digest, Md5};
use crate::error::ParseError;

/// A parsed challenge from a `WWW-Authenticate` or `Proxy-Authenticate` header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DigestChallenge {
    pub realm: String,
    pub nonce: String,
    pub opaque: Option<String>,
    pub algorithm: Option<String>,
    pub qop: Option<String>,
    pub is_proxy: bool,
}

impl DigestChallenge {
    /// Parse a challenge string from a `WWW-Authenticate: Digest ...` or `Proxy-Authenticate: Digest ...` header.
    pub fn parse(header_val: &str, is_proxy: bool) -> Result<Self, ParseError> {
        let val = header_val.trim();
        let auth_str = if let Some(stripped) = val.strip_prefix("Digest ") {
            stripped
        } else if let Some(stripped) = val.strip_prefix("digest ") {
            stripped
        } else {
            val
        };

        let mut realm = None;
        let mut nonce = None;
        let mut opaque = None;
        let mut algorithm = None;
        let mut qop = None;

        for pair in auth_str.split(',') {
            let pair = pair.trim();
            if let Some((k, v)) = pair.split_once('=') {
                let key = k.trim().to_lowercase();
                let value = v.trim().trim_matches('"').to_string();
                match key.as_str() {
                    "realm" => realm = Some(value),
                    "nonce" => nonce = Some(value),
                    "opaque" => opaque = Some(value),
                    "algorithm" => algorithm = Some(value),
                    "qop" => qop = Some(value),
                    _ => {}
                }
            }
        }

        Ok(DigestChallenge {
            realm: realm.ok_or_else(|| ParseError::MalformedMessage("Digest challenge missing realm".into()))?,
            nonce: nonce.ok_or_else(|| ParseError::MalformedMessage("Digest challenge missing nonce".into()))?,
            opaque,
            algorithm,
            qop,
            is_proxy,
        })
    }
}

/// Client credentials used to solve a Digest challenge.
#[derive(Debug, Clone)]
pub struct DigestCredentials {
    pub username: String,
    pub password: String,
}

/// Resulting Authorization header value calculated for a request.
#[derive(Debug, Clone)]
pub struct DigestResponse {
    pub header_name: String, // "Authorization" or "Proxy-Authorization"
    pub header_value: String,
}

impl DigestChallenge {
    /// Calculate the Digest authorization response string for a given method, URI, and credentials.
    pub fn build_response(
        &self,
        credentials: &DigestCredentials,
        method: &str,
        uri: &str,
        nc: u32,
        cnonce: &str,
    ) -> DigestResponse {
        // HA1 = MD5(username:realm:password)
        let ha1_str = format!("{}:{}:{}", credentials.username, self.realm, credentials.password);
        let ha1 = hex_md5(&ha1_str);

        // HA2 = MD5(method:digestURI)
        let ha2_str = format!("{}:{}", method, uri);
        let ha2 = hex_md5(&ha2_str);

        let nc_str = format!("{:08x}", nc);

        // Response calculation
        let response_hash = if let Some(ref qop) = self.qop {
            // RFC 2617 with qop: MD5(HA1:nonce:nc:cnonce:qop:HA2)
            let raw = format!("{}:{}:{}:{}:{}:{}", ha1, self.nonce, nc_str, cnonce, qop, ha2);
            hex_md5(&raw)
        } else {
            // Legacy RFC 2069 without qop: MD5(HA1:nonce:HA2)
            let raw = format!("{}:{}:{}", ha1, self.nonce, ha2);
            hex_md5(&raw)
        };

        let mut header_value = format!(
            "Digest username=\"{}\", realm=\"{}\", nonce=\"{}\", uri=\"{}\", response=\"{}\"",
            credentials.username, self.realm, self.nonce, uri, response_hash
        );

        if let Some(ref algorithm) = self.algorithm {
            header_value.push_str(&format!(", algorithm={}", algorithm));
        }

        if let Some(ref opaque) = self.opaque {
            header_value.push_str(&format!(", opaque=\"{}\"", opaque));
        }

        if let Some(ref qop) = self.qop {
            header_value.push_str(&format!(", qop={}, nc={}, cnonce=\"{}\"", qop, nc_str, cnonce));
        }

        let header_name = if self.is_proxy {
            "Proxy-Authorization".to_string()
        } else {
            "Authorization".to_string()
        };

        DigestResponse {
            header_name,
            header_value,
        }
    }
}

fn hex_md5(input: &str) -> String {
    let mut hasher = Md5::new();
    hasher.update(input.as_bytes());
    format!("{:x}", hasher.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_digest_challenge() {
        let header = r#"Digest realm="sip.example.com", nonce="4f8a12bc", qop="auth", opaque="5ccc10b""#;
        let challenge = DigestChallenge::parse(header, false).unwrap();

        assert_eq!(challenge.realm, "sip.example.com");
        assert_eq!(challenge.nonce, "4f8a12bc");
        assert_eq!(challenge.qop, Some("auth".to_string()));
        assert_eq!(challenge.opaque, Some("5ccc10b".to_string()));
        assert!(!challenge.is_proxy);
    }

    #[test]
    fn test_build_digest_response_rfc2617() {
        let challenge = DigestChallenge {
            realm: "atlanta.com".to_string(),
            nonce: "84a477f185d5ea058745037828c2fe5e".to_string(),
            opaque: None,
            algorithm: None,
            qop: Some("auth".to_string()),
            is_proxy: false,
        };

        let creds = DigestCredentials {
            username: "chris".to_string(),
            password: "secretpassword".to_string(),
        };

        let resp = challenge.build_response(&creds, "REGISTER", "sip:atlanta.com", 1, "0a4f113b");

        assert_eq!(resp.header_name, "Authorization");
        assert!(resp.header_value.contains(r#"username="chris""#));
        assert!(resp.header_value.contains(r#"realm="atlanta.com""#));
        assert!(resp.header_value.contains(r#"nonce="84a477f185d5ea058745037828c2fe5e""#));
        assert!(resp.header_value.contains(r#"uri="sip:atlanta.com""#));
        assert!(resp.header_value.contains("nc=00000001"));
        assert!(resp.header_value.contains(r#"cnonce="0a4f113b""#));
    }
}
